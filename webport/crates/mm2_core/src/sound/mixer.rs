//! The device-independent software voice mixer, ported from the byte-exact reference
//! `docs/tools/compiler/recreated/mixer.cpp` plus the two hand-written assembly inner
//! loops `mix_voice_first` (0x43de8) and `mix_voice_add` (0x43ec9), which have no `.cpp`
//! and were translated directly from the disassembly.
//!
//! The mixer sums up to 32 voices into one **unsigned 8-bit** PCM buffer (silence ≈ 0x80).
//! Each voice reads signed-8-bit sample bytes through a volume table whose entries are
//! pre-divided by the voice count, so the voices sum with plain **wrapping 8-bit adds**
//! (the original does `ADD byte ptr [EDI],AL` with no saturation). Pitch is an Amiga-style
//! period: the step is `((0x36a040 / period) << 15) / rate` in `.15` fixed point, and the
//! sample position advances by that step per output sample. The hardware DMA/card drivers
//! that consume this buffer are REPLACE-BY-PLATFORM (a Web Audio sink stands in for them).
//!
//! Output is native u8; `Mixer::fill_i16` is the only non-reference helper, converting the
//! u8 buffer to the `i16` the [`crate::platform::Audio`] sink wants (centre 0x80 → 0).

use super::tables::VOL_CURVE_Q16;
use crate::fileio::music::Sample;

/// Amiga period → frequency clock: `rate = 0x36a040 / period` (`= 3_579_968`, the NTSC
/// colour-burst-derived constant the mixer uses, `mixer.cpp`).
pub const PERIOD_CLOCK: i32 = 0x36_a040;
/// Period is clamped to this inclusive range everywhere a period is set (`mixer.cpp`).
pub const PERIOD_MIN: i32 = 113;
pub const PERIOD_MAX: i32 = 856;
/// Loop-extension padding appended after every sample so one mix chunk can overrun the
/// loop end without reading out of bounds (`mixer_extend_loop`, 0x447a0).
pub const LOOP_PAD: usize = 0x400;
/// Maximum number of software-mixed samples (`mixer_samples[384]`, `mixer.cpp`).
pub const MAX_SAMPLES: usize = 384;
/// Maximum voices (`V v[32]` in the mixer state `M`).
pub const MAX_VOICES: usize = 32;

/// Which buffer a voice segment reads from: the shared silence buffer, or sample `i`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Src {
    Silence,
    Sample(usize),
}

/// A prepared sample: signed-8-bit bytes (stored `u8`, since the mixer indexes them
/// unsigned via `XLAT`) followed by the [`LOOP_PAD`] loop extension, plus the two segment
/// spans (`S` struct in `mixer.cpp`: `start[0..2]`/`end[0..2]`, as offsets into `data`).
#[derive(Clone, Debug)]
pub struct MixSample {
    pub data: Vec<u8>,
    start: [usize; 2],
    end: [usize; 2],
}

impl MixSample {
    /// Build from decoded signed samples, mirroring `sound_load_sample_mixer` (0x447e0):
    /// seg 0 is the whole sample; seg 1 is the loop (or, with no loop, a single byte that
    /// repeats the first sample). The [`LOOP_PAD`]-byte tail repeats the loop region so a
    /// mix chunk reading past the end stays in bounds.
    // mm2_fn 0x447a0  mixer_extend_loop  (inlined into the build)
    // mm2_fn 0x447e0  sound_load_sample_mixer  (the device-independent half)
    pub fn build(samples: &[i8], loop_start: usize, count: usize) -> MixSample {
        let mut data: Vec<u8> = samples.iter().take(count).map(|&b| b as u8).collect();
        data.resize(count, 0); // guard: samples shorter than count
        let (src_off, n, start1, end1) = if loop_start == count {
            (0usize, 1usize, count, count + 1)
        } else {
            (loop_start, count - loop_start, loop_start, count)
        };
        for j in 0..LOOP_PAD {
            let b = data[src_off + j % n];
            data.push(b);
        }
        MixSample {
            data,
            start: [0, start1],
            end: [count, end1],
        }
    }

    /// Convenience: build from a parsed [`Sample`] chunk (decoding SPL2 if needed).
    pub fn from_chunk(s: &Sample) -> MixSample {
        let decoded = s.decode();
        MixSample::build(&decoded, s.loop_start as usize, s.length as usize)
    }
}

/// One mixer voice (`V`, 0x1c bytes in `mixer.cpp`). `vol` 0..=64, `seg` 0/1, `pos`/`step`
/// are `.15` fixed point. `src`/`start`/`end` per segment select the sample bytes.
#[derive(Clone, Copy, Debug)]
struct Voice {
    vol: u8,
    seg: u8,
    pos: i32,
    step: i32,
    src: [Src; 2],
    start: [usize; 2],
    end: [usize; 2],
}

impl Voice {
    const fn cleared() -> Voice {
        Voice {
            vol: 0,
            seg: 0,
            pos: 0,
            step: 0,
            src: [Src::Silence, Src::Silence],
            start: [0, 0],
            end: [1, 1],
        }
    }
}

/// The software mixer state (`M`: `n`, `rate`, `tick`, `v[32]`), plus the sample table and
/// the pre-divided volume table it owns.
pub struct Mixer {
    /// Active voice count (`m->n`).
    pub n: usize,
    /// Output sample rate in Hz (`m->rate`, set from the requested quality).
    pub rate: i32,
    /// Fractional timer accumulator (`m->tick`).
    pub tick: i32,
    voices: [Voice; MAX_VOICES],
    samples: Vec<Option<MixSample>>,
    /// All-zero buffer a cleared/invalid voice reads (`silence[0x400]`, BSS → zeros, since
    /// `mixer_init_silence` that would fill it with 0x80 is never called).
    // mm2_fn 0x445f0  mixer_init_silence
    silence: [u8; LOOP_PAD + 1],
    /// 33 volume levels × 256 sample values, pre-divided by the voice count.
    pub volume_table: Box<[[u8; 256]; 33]>,
}

impl Mixer {
    /// Create and initialise the mixer for `n` voices at `rate` Hz (`mixer_init`, 0x442a0).
    pub fn new(n: usize, rate: i32) -> Mixer {
        let n = n.min(MAX_VOICES);
        let mut m = Mixer {
            n,
            rate,
            tick: 0,
            voices: [Voice::cleared(); MAX_VOICES],
            samples: vec![None; MAX_SAMPLES],
            silence: [0u8; LOOP_PAD + 1],
            volume_table: make_volume_table(n.max(1) as i32),
        };
        m.init();
        m
    }

    // mm2_fn 0x442a0  mixer_init
    pub fn init(&mut self) {
        self.tick = 0;
        for c in 0..self.n {
            self.clear_voice(c as i32);
        }
    }

    // mm2_fn 0x44240  mixer_clear_voice
    pub fn clear_voice(&mut self, c: i32) {
        if c < 0 || c as usize >= self.n {
            return;
        }
        self.voices[c as usize] = Voice::cleared();
    }

    /// Install a prepared sample at 1-based number `s` (stored at index `s-1`, like
    /// `mixer_samples[s-1]`). Returns false if out of range.
    pub fn set_sample(&mut self, s: usize, sample: MixSample) -> bool {
        if s == 0 || s > MAX_SAMPLES {
            return false;
        }
        self.samples[s - 1] = Some(sample);
        true
    }

    pub fn has_sample(&self, s: usize) -> bool {
        s.checked_sub(1).and_then(|i| self.samples.get(i)).is_some_and(Option::is_some)
    }

    // mm2_fn 0x449c0  mixer_forget_samples
    pub fn forget_samples(&mut self) {
        for slot in self.samples.iter_mut() {
            *slot = None;
        }
    }

    // mm2_fn 0x442d0  mixer_set_period
    pub fn set_period(&mut self, c: i32, period: i32) {
        if c < 0 || c as usize >= self.n {
            return;
        }
        let period = period.clamp(PERIOD_MIN, PERIOD_MAX);
        self.voices[c as usize].step = ((PERIOD_CLOCK / period) << 15) / self.rate;
    }

    // mm2_fn 0x44330  mixer_set_volume
    pub fn set_volume(&mut self, c: i32, vol: i32) {
        if c < 0 || c as usize >= self.n {
            return;
        }
        self.voices[c as usize].vol = vol.clamp(0, 64) as u8;
    }

    // mm2_fn 0x44360  mixer_change_sample
    // NOTE: the original's `for (i = 1; i < 2; i++)` touches only segment 1 (seg 0 keeps its
    // old sample pointer). Reproduced faithfully, including that quirk.
    pub fn change_sample(&mut self, c: i32, s: i32, _len: i32, _vol: i32) {
        if c < 0 || c as usize >= self.n || s < 0 || s > MAX_SAMPLES as i32 {
            return;
        }
        let c = c as usize;
        let s = s - 1;
        if s < 0 || self.samples[s as usize].is_none() {
            let v = &mut self.voices[c];
            v.vol = 0;
            v.seg = 0;
            v.step = 0;
            v.pos = 0;
            v.src[1] = Src::Silence;
            v.start[1] = 0;
            v.end[1] = 1;
        } else {
            let smp = self.samples[s as usize].as_ref().unwrap();
            let (s1, e1) = (smp.start[1], smp.end[1]);
            let v = &mut self.voices[c];
            v.src[1] = Src::Sample(s as usize);
            v.start[1] = s1;
            v.end[1] = e1;
        }
    }

    // mm2_fn 0x44400  mixer_start_voice
    fn start_voice(&mut self, c: usize, sample: Option<usize>, len: i32, vol: i32, period: i32) {
        if c >= self.n {
            return;
        }
        match sample {
            None => {
                let v = &mut self.voices[c];
                v.vol = 0;
                v.seg = 0;
                v.step = 0;
                v.pos = 0;
                v.src = [Src::Silence; 2];
                v.start = [0, 0];
                v.end = [1, 1];
            }
            Some(idx) => {
                self.set_volume(c as i32, vol);
                self.set_period(c as i32, period);
                let smp = self.samples[idx].as_ref().unwrap();
                let seg0_len = (smp.end[0] - smp.start[0]) as i32;
                let len = if seg0_len < len { seg0_len } else { len };
                let (st, en) = (smp.start, smp.end);
                let v = &mut self.voices[c];
                v.src = [Src::Sample(idx); 2];
                v.start = st;
                v.end = en;
                v.pos = len << 15;
                v.seg = 0;
            }
        }
    }

    // mm2_fn 0x444d0  mixer_play_sample
    pub fn play_sample(&mut self, c: i32, s: i32, len: i32, vol: i32, period: i32) {
        if c >= 0 && (c as usize) < self.n && s >= 0 && s <= MAX_SAMPLES as i32 {
            if s != 0 {
                let idx = (s - 1) as usize;
                let sample = if self.samples[idx].is_some() {
                    Some(idx)
                } else {
                    // mixer_samples[s-1] may be null; start_voice is then given a null ptr
                    None
                };
                // Faithful to the original: it passes the raw pointer (possibly null);
                // start_voice treats null as "silence".
                self.start_voice(c as usize, sample, len, vol, period);
            } else {
                self.start_voice(c as usize, None, len, vol, period);
            }
        }
    }

    // mm2_fn 0x44180  mixer_sample_ms: how long a sample lasts at this period, in ms.
    pub fn sample_ms(&self, s: i32, period: i32) -> i32 {
        if s == 0 {
            return 0;
        }
        if !(1..=MAX_SAMPLES as i32).contains(&s) {
            return -1;
        }
        let period = period.clamp(PERIOD_MIN, PERIOD_MAX);
        let rate = PERIOD_CLOCK / period;
        match &self.samples[(s - 1) as usize] {
            None => -1,
            Some(smp) => (smp.end[0] - smp.start[0]) as i32 * 1000 / rate,
        }
    }

    /// Bytes of the source buffer for a segment, and the segment's base offset.
    fn seg_buffer(&self, v: &Voice, seg: usize) -> (&[u8], usize) {
        match v.src[seg] {
            Src::Silence => (&self.silence, v.start[seg]),
            Src::Sample(i) => (
                self.samples[i].as_ref().map_or(&self.silence[..], |s| &s.data),
                v.start[seg],
            ),
        }
    }

    // mm2_fn 0x43de8  mix_voice_first  (asm) — store the voice into dst.
    // mm2_fn 0x43ec9  mix_voice_add    (asm) — wrapping 8-bit add into dst.
    // Both resample src at `.15` fixed `pos`/`step` and look each sample up in `table`.
    fn mix_voice(&self, i: usize, dst: &mut [u8], add: bool) {
        let v = &self.voices[i];
        let seg = v.seg as usize;
        let (buf, base) = self.seg_buffer(v, seg);
        let table = &self.volume_table[(v.vol >> 1) as usize];
        let mut pos = v.pos as u32;
        let step = v.step as u32;
        let last = buf.len().saturating_sub(1);
        for o in dst.iter_mut() {
            let idx = (base + (pos >> 15) as usize).min(last);
            let val = table[buf[idx] as usize];
            *o = if add { o.wrapping_add(val) } else { val };
            pos = pos.wrapping_add(step);
        }
    }

    // mm2_fn 0x44610  mixer_advance_voice: advance `pos` by `step*n`, wrapping into seg 1.
    fn advance_voice(&mut self, i: usize, n: i32) {
        let v = &mut self.voices[i];
        let mut seg = v.seg as usize;
        let mut pos = (v.pos as u32).wrapping_add((v.step as u32).wrapping_mul(n as u32));
        let seg_len = (v.end[seg] - v.start[seg]) as i32;
        let over = (pos >> 15) as i32 - seg_len;
        if over >= 0 {
            seg = 1;
            let loop_len = (v.end[1] - v.start[1]) as i32;
            pos = (pos & 0x7fff).wrapping_add((over % loop_len) as u32 * 0x8000);
        }
        v.seg = seg as u8;
        v.pos = pos as i32;
    }

    /// Mix exactly `dst.len()` output samples at the current voice state (one `fill_buffer`
    /// chunk): voice 0 stores, the rest add, then every voice advances. Used directly by
    /// tests; [`Mixer::fill_buffer`] drives this between timer ticks.
    pub fn mix_chunk(&mut self, dst: &mut [u8]) {
        let n = dst.len();
        for i in 0..self.n {
            self.mix_voice(i, dst, i != 0);
        }
        for i in 0..self.n {
            self.advance_voice(i, n as i32);
        }
    }

    // mm2_fn 0x44680  mixer_fill_buffer: fill `dst` with u8 PCM, calling `tick_fn` for the
    // next timer divisor whenever the accumulator runs out (the song player tick).
    pub fn fill_buffer<F: FnMut(&mut Mixer) -> i32>(&mut self, dst: &mut [u8], mut tick_fn: F) {
        let count = dst.len() as i32;
        let mut left = count;
        let mut off = 0usize;
        while left > 0 {
            if self.tick <= 0 {
                self.tick += tick_fn(self);
            }
            let mut n = ((self.rate as i64 * self.tick as i64) >> 16) as i32;
            if n == 0 {
                n = 1;
            }
            if n > left {
                n = left;
            }
            self.mix_chunk(&mut dst[off..off + n as usize]);
            left -= n;
            self.tick -= (((n as i64) << 16) / self.rate as i64) as i32;
            off += n as usize;
        }
    }

    /// Fill an `i16` buffer for the platform [`crate::platform::Audio`] sink. The original gives the
    /// card the 8-bit sum. Its silence is not 128: each voice adds 128 divided by the number of
    /// voices, rounded down, which makes 120 for ten.
    pub fn fill_i16<F: FnMut(&mut Mixer) -> i32>(&mut self, out: &mut [i16], tick_fn: F) {
        let silence = (self.n * (128 / self.n.max(1))) as i32;
        let mut u8buf = vec![0x80u8; out.len()];
        self.fill_buffer(&mut u8buf, tick_fn);
        for (o, &b) in out.iter_mut().zip(u8buf.iter()) {
            *o = ((b as i32 - silence) << 8).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
    }

    /// The sample a voice was started with, 0 for none.
    pub fn voice_sample(&self, c: usize) -> usize {
        match self.voices[c].src[0] {
            Src::Sample(i) => i + 1,
            Src::Silence => 0,
        }
    }
    /// Test/inspection accessors for voice state (period step, volume, position, segment).
    pub fn voice_step(&self, c: usize) -> i32 {
        self.voices[c].step
    }
    pub fn voice_vol(&self, c: usize) -> u8 {
        self.voices[c].vol
    }
    pub fn voice_pos(&self, c: usize) -> i32 {
        self.voices[c].pos
    }
    pub fn voice_seg(&self, c: usize) -> u8 {
        self.voices[c].seg
    }
}

// mm2_fn 0x44520  mixer_make_volume_table: 33 levels (0,2,..,64) × 256 sample values.
// The original computes `(char)(((signed char)i * pow(level/64,0.6)) + 128) / voices)` in
// float; we reproduce the `pow` curve from the precomputed Q16 table [`VOL_CURVE_Q16`] and
// do the rest in integer so the crate's `clippy::float_arithmetic` deny holds. Integer
// division truncates toward zero, matching the C `float`→`char` cast.
pub fn make_volume_table(voices: i32) -> Box<[[u8; 256]; 33]> {
    let voices = voices.max(1);
    let mut table = Box::new([[0u8; 256]; 33]);
    for (level, row) in table.iter_mut().enumerate() {
        let fq = VOL_CURVE_Q16[level]; // Q16 of pow(level*2/64, 0.6)
        for (i, cell) in row.iter_mut().enumerate() {
            let s = i as u8 as i8 as i32; // signed sample value -128..=127
            // Q16 of (s*f + 128), then / (voices) and drop the Q16 scale, truncating.
            let num = s * fq + (128 << 16);
            *cell = (num / (voices * 65536)) as u8;
        }
    }
    table
}
