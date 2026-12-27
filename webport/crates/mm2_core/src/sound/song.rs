//! The song / tracker player, ported from the byte-exact reference
//! `docs/tools/compiler/recreated/song-a.cpp` (per-tick note/effect engine) and
//! `song-b.cpp` (control, the 8-deep song stack, loader and timer callback).
//!
//! It is a MOD-style player with the game's own effect numbers (see
//! `docs/file-formats.md` "Music and samples"). The event stream of all channels is mixed
//! into one byte stream; when a channel is due it consumes a wait, a note+instrument, or a
//! note+instrument+effect+value. The player advances a sub-tick counter: every `speed`
//! ticks it reads the next row's events, and on the in-between ticks it runs the continuous
//! effects (slides, vibrato, tremolo, retrigger…). It drives voices through a
//! [`SoundSink`] — in the game that is `sound_set_period`/`sound_set_volume`/
//! `sound_play_from`/`sound_change_voice` (sound1.cpp) routing through the channel map to
//! the software [`super::mixer::Mixer`]; the hardware routing itself is REPLACE-BY-PLATFORM.
//!
//! Period/vibrato use the binary's own data tables (`super::tables`).

use super::tables::{PERIOD_TABLE, SINE_TABLE};
use crate::fileio::music::Song;

/// The device-independent voice API the player drives (`sound_set_*` / `sound_play_from` /
/// `sound_change_voice` in sound1.cpp). `ch` is a logical channel; a negative `ch` is the
/// `-1` "no voice" sentinel and must be ignored, exactly as the dispatch layer does.
pub trait SoundSink {
    // mm2_fn 0x47d60  sound_set_period
    fn set_period(&mut self, ch: i32, period: u32);
    // mm2_fn 0x47dc0  sound_set_volume
    fn set_volume(&mut self, ch: i32, vol: u32);
    // mm2_fn 0x47e60  sound_play_from
    fn play_from(&mut self, ch: i32, sample: u32, start: u32, vol: u32, period: u32);
    // mm2_fn 0x47ee0  sound_change_voice
    fn change_voice(&mut self, ch: i32, sample: u32, vol: u32, period: u32);
}

/// One song channel (`struct channel`, 0x2c bytes, song-a.cpp). Field names match.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub wait: u8,
    pub note: u8,
    pub sample: u8,
    pub effect: u8,
    pub param: u8,
    pub new_sample: u8,
    pub last_sample: u8,
    pub finetune: u8,
    pub slide_speed: u8,
    /// 0 update, 1 change voice, 2 play.
    pub action: u8,
    pub volume: i8,
    pub period: i16,
    pub target: i16,
    pub offset: i32,
    pub vib_speed: i16,
    pub vib_depth: i16,
    pub vib_pos: i16,
    pub trem_speed: i16,
    pub trem_depth: i16,
    pub trem_pos: i16,
    pub unused20: i16,
    pub out_volume: i8,
    pub out_period: i16,
    /// Logical voice/channel this song channel plays through; `-1` = none.
    pub voice: i32,
}

impl Channel {
    const fn zeroed() -> Channel {
        Channel {
            wait: 0,
            note: 0,
            sample: 0,
            effect: 0,
            param: 0,
            new_sample: 0,
            last_sample: 0,
            finetune: 0,
            slide_speed: 0,
            action: 0,
            volume: 0,
            period: 0,
            target: 0,
            offset: 0,
            vib_speed: 0,
            vib_depth: 0,
            vib_pos: 0,
            trem_speed: 0,
            trem_depth: 0,
            trem_pos: 0,
            unused20: 0,
            out_volume: 0,
            out_period: 0,
            voice: -1,
        }
    }
}

/// A running song (`struct song`, song-a.cpp): the channels, the current event position
/// and the per-song tempo/mode/sample map. `data` is the parsed [`Song`] being played.
#[derive(Clone)]
pub struct SongState {
    pub chan: [Channel; 32],
    pub pos: u32,
    pub channels: i32,
    pub tick: u8,
    pub speed: u8,
    pub tempo: u8,
    pub no_tempo: u8,
    pub deep_vibrato: u8,
    pub mode: u32,
    /// Mixer sample numbers for instruments 1..=31 (`samples[0]` is always 0).
    pub samples: [i32; 32],
    pub data: Song,
}

impl SongState {
    // mm2_fn 0x4ab50  song_prepare_do: select a song and reset the player.
    pub fn prepare(data: Song, mode: u32) -> SongState {
        let channels = data.channels as i32;
        let mut s = SongState {
            chan: [Channel::zeroed(); 32],
            pos: 0,
            channels,
            tick: 0,
            speed: 6,
            tempo: 125,
            no_tempo: 0,
            deep_vibrato: 0,
            mode,
            samples: [0; 32],
            data,
        };
        for p in s.chan.iter_mut().take(channels.max(0) as usize) {
            *p = Channel::zeroed();
            p.unused20 = 0x40;
        }
        for p in s.chan.iter_mut() {
            p.voice = -1;
        }
        s
    }

    /// Resolve instrument names → mixer sample numbers (`song_start_do`, 0x4b820). `resolve`
    /// is `sound_find_sample`: it returns the 0-based sample index or `<0` if absent.
    // mm2_fn 0x4b820  song_start_do (the sample-map half)
    pub fn start<F: FnMut(&str) -> i32>(&mut self, mut resolve: F) {
        self.samples[0] = 0;
        for i in 0..31 {
            // A parsed SONG always carries 31 instruments; `.get` only guards degenerate /
            // malformed songs from panicking (then that slot resolves to "no sample").
            let s = self.data.instruments.get(i).map_or(-1, |inst| resolve(&inst.name));
            self.samples[i + 1] = if s < 0 { 0 } else { s + 1 };
        }
    }

    /// `song_period_table[finetune][note-1]`, with the table from the binary.
    fn period_of(&self, finetune: u8, note: u8) -> i16 {
        PERIOD_TABLE[finetune as usize][(note - 1) as usize]
    }

    // mm2_fn 0x4acb0  song_read_event: consume the next event for channel `ch` and set up
    // the row's note/sample/effect action.
    fn read_event(&mut self, ch: usize) {
        // Read the event bytes first (needs &self.data), then mutate the channel.
        let p = self.chan[ch];
        let events = &self.data.events;
        let mut pos = self.pos as usize;
        let mut new_wait = p.wait;
        let mut note = p.note;
        let mut new_sample = p.new_sample;
        let mut effect = p.effect;
        let mut param = p.param;

        if p.wait != 0 {
            new_wait = p.wait - 1;
        } else {
            let b = events[pos];
            pos += 1;
            if b & 0x80 != 0 {
                new_wait = b & 0x7f;
                self.pos += 1;
            } else {
                note = b;
                let b2 = events[pos];
                pos += 1;
                if b2 & 0x80 != 0 {
                    new_sample = b2 & 0x7f;
                    self.pos += 2;
                } else {
                    new_sample = b2;
                    effect = events[pos];
                    param = events[pos + 1];
                    self.pos += 4;
                }
            }
        }
        let _ = pos;

        let p = &mut self.chan[ch];
        p.wait = new_wait;
        p.note = note;
        p.new_sample = new_sample;
        p.effect = effect;
        p.param = param;
        p.action = 0;

        if p.new_sample != 0 {
            let ns = p.new_sample;
            p.sample = ns;
            p.last_sample = ns;
            let vol = self.data.instruments[(ns - 1) as usize].volume as i8;
            let ft = self.data.instruments[(ns - 1) as usize].fine_tune;
            let p = &mut self.chan[ch];
            p.volume = vol;
            p.out_volume = vol;
            p.finetune = ft;
            p.offset = 0;
            p.action = 1;
        }

        let p = self.chan[ch];
        if p.note != 0 {
            self.chan[ch].vib_pos = 0;
            self.chan[ch].trem_pos = 0;
            if p.effect == 7 || p.effect == 8 {
                let t = self.period_of(p.finetune, p.note);
                self.chan[ch].target = t;
            } else if p.effect == 0x10 {
                let per = self.period_of(p.finetune, p.note);
                let p = &mut self.chan[ch];
                p.period = per;
                p.action = 0;
            } else {
                if p.effect == 5 {
                    self.chan[ch].finetune = p.param & 0xf;
                }
                if p.effect == 6 {
                    self.chan[ch].offset += (p.param as i32) << 8;
                }
                let ft = self.chan[ch].finetune;
                let per = self.period_of(ft, p.note);
                let p = &mut self.chan[ch];
                p.period = per;
                p.out_period = per;
                p.action = 2;
            }
        }

        let p = &mut self.chan[ch];
        match p.effect {
            0 => {
                p.volume = p.param as i8;
                p.out_volume = p.param as i8;
            }
            0x12 => {
                if p.param > 0x1f && self.no_tempo == 0 {
                    self.tempo = p.param;
                } else {
                    self.speed = p.param;
                }
            }
            3 => {
                let mut v = p.period as i32 - p.param as i32;
                if v < 0x71 {
                    v = 0x71;
                }
                p.period = v as i16;
                p.out_period = v as i16;
            }
            4 => {
                let mut v = p.period as i32 + p.param as i32;
                if v > 0x358 {
                    v = 0x358;
                }
                p.period = v as i16;
                p.out_period = v as i16;
            }
            2 => {
                let mut v = p.volume as i32 - p.param as i32;
                if v < 0 {
                    v = 0;
                }
                p.volume = v as i8;
                p.out_volume = v as i8;
            }
            1 => {
                let mut v = p.volume as i32 + p.param as i32;
                if v > 0x40 {
                    v = 0x40;
                }
                p.volume = v as i8;
                p.out_volume = v as i8;
            }
            _ => {}
        }
    }

    // mm2_fn 0x4af90  song_find_note: first period index not above `period`.
    fn find_note(&self, period: i32, finetune: u8) -> i32 {
        PERIOD_TABLE[finetune as usize]
            .iter()
            .position(|&p| period >= p as i32)
            .map_or(-1, |i| i as i32)
    }

    // mm2_fn 0x4afd0  song_slide_to_note
    fn slide_to_note(&mut self, ch: usize) {
        let p = &mut self.chan[ch];
        if p.target == 0 {
            return;
        }
        if p.period < p.target {
            p.period += p.slide_speed as i16;
            if p.period >= p.target {
                p.period = p.target;
                p.target = 0;
            }
        } else {
            p.period -= p.slide_speed as i16;
            if p.period <= p.target {
                p.period = p.target;
                p.target = 0;
            }
        }
        p.out_period = p.period;
    }

    // mm2_fn 0x4b040  song_tremolo
    fn tremolo(&mut self, ch: usize) {
        let p = &mut self.chan[ch];
        let v = SINE_TABLE[p.trem_pos as usize] as i32 * p.trem_depth as i32;
        p.out_volume = (p.volume as i32 + (v >> 6)) as i8;
        p.trem_pos = (p.trem_pos + p.trem_speed) & 0x3f;
    }

    // mm2_fn 0x4b080  song_vibrato
    fn vibrato(&mut self, ch: usize) {
        let deep = self.deep_vibrato;
        let p = &mut self.chan[ch];
        let v = SINE_TABLE[p.vib_pos as usize] as i32 * p.vib_depth as i32;
        if deep != 0 {
            p.out_period = (p.period as i32 + (v >> 6)) as i16;
        } else {
            p.out_period = (p.period as i32 + (v >> 7)) as i16;
        }
        p.vib_pos = (p.vib_pos + p.vib_speed) & 0x3f;
    }

    // mm2_fn 0x4b0e0  song_volume_slide
    fn volume_slide(&mut self, ch: usize) {
        let p = &mut self.chan[ch];
        if p.param >> 4 != 0 {
            let mut v = p.volume as i32 + (p.param >> 4) as i32;
            if v > 0x40 {
                v = 0x40;
            }
            p.volume = v as i8;
        } else {
            let mut v = p.volume as i32 - (p.param & 0xf) as i32;
            if v < 0 {
                v = 0;
            }
            p.volume = v as i8;
        }
        p.out_volume = p.volume;
    }

    // mm2_fn 0x4b170  song_between_events: the continuous (per-tick) effects.
    fn between_events(&mut self, ch: usize) {
        let effect = self.chan[ch].effect;
        match effect {
            0xb => {
                let p = self.chan[ch];
                match (self.tick % 3) as i32 {
                    0 => self.chan[ch].out_period = p.period,
                    1 => {
                        let n = self.find_note(p.period as i32, p.finetune);
                        if n >= 0 {
                            self.chan[ch].out_period =
                                PERIOD_TABLE[p.finetune as usize][(n + (p.param >> 4) as i32) as usize];
                        }
                    }
                    2 => {
                        let n = self.find_note(p.period as i32, p.finetune);
                        if n >= 0 {
                            self.chan[ch].out_period =
                                PERIOD_TABLE[p.finetune as usize][(n + (p.param & 0xf) as i32) as usize];
                        }
                    }
                    _ => {}
                }
            }
            0xc => {
                let p = &mut self.chan[ch];
                let mut v = p.period as i32 - p.param as i32;
                if v < 0x71 {
                    v = 0x71;
                }
                p.period = v as i16;
                p.out_period = v as i16;
            }
            0xd => {
                let p = &mut self.chan[ch];
                let mut v = p.period as i32 + p.param as i32;
                if v > 0x358 {
                    v = 0x358;
                }
                p.period = v as i16;
                p.out_period = v as i16;
            }
            7 => {
                if self.chan[ch].param != 0 {
                    self.chan[ch].slide_speed = self.chan[ch].param;
                }
                self.slide_to_note(ch);
            }
            9 => {
                let param = self.chan[ch].param;
                if param >> 4 != 0 {
                    self.chan[ch].vib_speed = (param >> 4) as i16;
                }
                if param & 0xf != 0 {
                    self.chan[ch].vib_depth = (param & 0xf) as i16;
                }
                self.vibrato(ch);
            }
            0x13 => {
                let param = self.chan[ch].param;
                if param >> 4 != 0 {
                    self.chan[ch].trem_speed = (param >> 4) as i16;
                }
                if param & 0xf != 0 {
                    self.chan[ch].trem_depth = (param & 0xf) as i16;
                }
                self.tremolo(ch);
            }
            8 => {
                self.slide_to_note(ch);
                self.volume_slide(ch);
            }
            0xa => {
                self.vibrato(ch);
                self.volume_slide(ch); // fallthrough to 0xe in the original
            }
            0xe => {
                self.volume_slide(ch);
            }
            0xf => {
                let p = self.chan[ch];
                if p.param != 0 && self.tick.is_multiple_of(p.param) {
                    self.chan[ch].action = 2;
                }
            }
            0x11 => {
                if self.tick == self.chan[ch].param {
                    self.chan[ch].volume = 0;
                    self.chan[ch].out_volume = 0;
                }
            }
            0x10 => {
                if self.tick == self.chan[ch].param {
                    self.chan[ch].out_period = self.chan[ch].period;
                    self.chan[ch].action = 2;
                }
            }
            _ => {}
        }
    }

    /// Whether the song has finished (reached its end with no pending waits). Mirrors the
    /// end-of-song test at the top of `song_tick` (0x4b3b0); the caller (the player/stack)
    /// decides what to do with the mode. Returns true when the song is over.
    fn at_end(&self) -> bool {
        // `data->length` (+0x450) is the number of event bytes = `event_count`.
        if self.pos < self.data.event_count {
            return false;
        }
        let sum: u32 = (0..self.channels.max(0) as usize)
            .map(|i| self.chan[i].wait as u32)
            .sum();
        sum == 0
    }

    // mm2_fn 0x4b3b0  song_tick: advance the player by one sub-tick, driving `sink`.
    // Returns false when the song ended (the caller applies `mode`, like song_stop/pop).
    pub fn tick<S: SoundSink>(&mut self, sink: &mut S, song_volume: i32) -> bool {
        if self.at_end() {
            return false;
        }

        for i in 0..self.channels.max(0) as usize {
            let p = &mut self.chan[i];
            p.out_volume = p.volume;
            p.out_period = p.period;
        }

        self.tick = self.tick.wrapping_add(1);
        if self.tick >= self.speed {
            self.tick = 0;
            for i in 0..self.channels.max(0) as usize {
                self.read_event(i);
            }
        } else {
            for i in 0..self.channels.max(0) as usize {
                self.between_events(i);
            }
        }

        for i in 0..self.channels.max(0) as usize {
            let p = self.chan[i];
            if p.action != 0 {
                if p.action == 1 {
                    sink.change_voice(
                        p.voice,
                        self.samples[p.sample as usize] as u32,
                        p.out_volume as u32,
                        p.out_period as u32,
                    );
                } else if p.action == 2 {
                    sink.play_from(
                        p.voice,
                        self.samples[p.sample as usize] as u32,
                        p.offset as u32,
                        ((p.out_volume as i32 * song_volume) >> 6) as u32,
                        p.out_period as u32,
                    );
                }
                self.chan[i].action = 0;
            } else {
                sink.set_volume(p.voice, ((song_volume * p.out_volume as i32) >> 6) as u32);
                sink.set_period(p.voice, p.out_period as u32);
            }
        }
        true
    }

    /// Cut every voice of the song: sample 0, volume 0, period `0x71`.
    // mm2_fn 0x4b590  song_silence
    pub fn silence<S: SoundSink>(&self, sink: &mut S) {
        for ch in self.chan.iter().take(self.channels.max(0) as usize) {
            sink.play_from(ch.voice, 0, 0, 0, 0x71);
        }
    }

    /// Assign a logical voice to song channel `ch` (`song-b` `f4ab20`).
    pub fn set_channel_voice(&mut self, ch: usize, voice: i32) {
        if ch < 0x20 {
            self.chan[ch].voice = voice;
        }
    }
}

/// The player control + 8-deep song stack (`song-b.cpp`). Owns the loaded-song table, the
/// master song volume and the running state stack.
pub struct SongPlayer {
    pub volume: i32,
    pub playing: bool,
    /// `song_stop_flag`: the voices still have to be silenced.
    stop: bool,
    /// The running song is the last one; the game never has more than one.
    stack: Vec<SongState>,
    /// Loaded songs, by id (`song_table`).
    pub song_table: Vec<Song>,
}

impl Default for SongPlayer {
    fn default() -> Self {
        SongPlayer::new()
    }
}

impl SongPlayer {
    pub fn new() -> SongPlayer {
        SongPlayer {
            volume: 0,
            playing: false,
            stop: false,
            stack: Vec::new(),
            song_table: Vec::new(),
        }
    }

    // mm2_fn 0x4b780  song_set_volume
    pub fn set_volume(&mut self, v: i32) {
        self.volume = v.clamp(0, 0x40);
    }
    // mm2_fn 0x4b7a0  song_get_volume
    pub fn get_volume(&self) -> i32 {
        self.volume
    }

    /// Depth of the song stack (`song_stack_level`, 0x4b940).
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The running song, if any.
    pub fn current(&mut self) -> Option<&mut SongState> {
        self.stack.last_mut()
    }

    /// Put a loaded song in the place of the running one.
    // mm2_fn 0x4ab50  song_prepare
    pub fn prepare(&mut self, id: usize, mode: u32) -> bool {
        let Some(data) = self.song_table.get(id) else {
            return false;
        };
        let song = SongState::prepare(data.clone(), mode);
        self.stack.pop();
        self.stack.push(song);
        true
    }

    /// Keep the running song under the next one, at most 8 deep.
    // mm2_fn 0x4b8a0  song_push_do
    pub fn push(&mut self) -> bool {
        let Some(song) = self.stack.last().filter(|_| self.stack.len() < 8).cloned() else {
            return false;
        };
        self.stack.push(song);
        true
    }

    // mm2_fn 0x4b8f0  song_pop_do
    pub fn pop(&mut self) -> bool {
        if self.stack.is_empty() {
            return false;
        }
        self.stack.pop();
        true
    }

    // mm2_fn 0x4b7d0  song_stop
    pub fn stop(&mut self) {
        self.playing = false;
        self.stop = true;
    }

    /// Whether a stopped song still has to be silenced; asking clears it.
    pub fn take_stop(&mut self) -> bool {
        std::mem::take(&mut self.stop)
    }

    /// Advance the running song one tick, applying the loop/stop/pop `mode` at the end
    /// (`song_tick`, 0x4b3b0 tail). Does nothing when not playing.
    pub fn tick<S: SoundSink>(&mut self, sink: &mut S) {
        if !self.playing {
            return;
        }
        let vol = self.volume;
        let Some(state) = self.stack.last_mut() else {
            return;
        };
        if state.tick(sink, vol) {
            return;
        }
        // Song ended: apply mode & 3.
        let mode = state.mode & 3;
        match mode {
            0 => self.stop(),
            1 => {
                let loop_start = state.data.loop_byte;
                state.pos = loop_start;
            }
            2 => {
                // song_pop: succeeds only when a song is stacked beneath this one
                // (depth > 0); otherwise the song stops. (Mode 2 is unused by the game.)
                if self.stack.len() > 1 {
                    self.stack.pop();
                } else {
                    self.stop();
                }
            }
            _ => self.stop(),
        }
    }
}
