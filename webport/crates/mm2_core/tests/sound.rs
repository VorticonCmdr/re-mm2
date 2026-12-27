//! Tests for the ported sound engine (`src/sound/*`).
//!
//! The mixer tests feed synthetic voices and check the summed u8 PCM against values
//! computed by hand, including the volume-table scaling and the wrapping 8-bit add the
//! original does (`mix_voice_add`, no saturation). The song tests drive a one-channel
//! pattern and assert the player's per-channel state changes exactly as `song-a.cpp` and
//! `docs/file-formats.md` specify, for the effects the game actually uses: 0 (set volume),
//! 6 (sample offset), 9 (vibrato), 0Dh (period slide), 0Eh (volume slide), 12h
//! (speed/tempo) and 14h (no-op).

use mm2_core::fileio::music::{Instrument, Song};
use mm2_core::sound::dispatch::{Dispatch, Routed};
use mm2_core::sound::mixer::{make_volume_table, MixSample, Mixer, PERIOD_CLOCK};
use mm2_core::sound::song::SongState;

// ---------------------------------------------------------------------------
// Mixer
// ---------------------------------------------------------------------------

/// Pick a rate so that `set_period(period)` yields a step of exactly 1.0 (`0x8000`):
/// step = ((CLOCK/period) << 15) / rate, so rate = CLOCK/period makes it 0x8000.
fn unit_step_setup(period: i32) -> (i32, i32) {
    let rate = PERIOD_CLOCK / period;
    (rate, period)
}

#[test]
fn mixer_single_voice_is_table_lookup() {
    // voices = 1, level-64 table is the identity shift (sample -> sample + 128), so the
    // output is just the resampled bytes recentred to unsigned 8-bit.
    let (rate, period) = unit_step_setup(856);
    let mut m = Mixer::new(1, rate);
    m.set_sample(1, MixSample::build(&[10, 20, 30, 40], 4, 4));
    m.play_sample(0, 1, 0, 64, period);
    assert_eq!(m.voice_step(0), 0x8000, "unit step");

    let mut dst = [0x80u8; 4];
    m.mix_chunk(&mut dst);
    // table[64][s] = s + 128 for voices = 1.
    assert_eq!(dst, [138, 148, 158, 168]);
}

#[test]
fn mixer_two_voices_sum_with_scaling() {
    // voices = 2: table[64][s] = (s + 128) / 2. Two voices add (voice 0 store, voice 1 add).
    let (rate, period) = unit_step_setup(856);
    let mut m = Mixer::new(2, rate);
    m.set_sample(1, MixSample::build(&[10, 12, 14, 16], 4, 4));
    m.set_sample(2, MixSample::build(&[20, 22, 24, 26], 4, 4));
    m.play_sample(0, 1, 0, 64, period);
    m.play_sample(1, 2, 0, 64, period);

    let mut dst = [0x80u8; 4];
    m.mix_chunk(&mut dst);
    // i=0: (10+128)/2 + (20+128)/2 = 69 + 74 = 143, etc.
    let expect: [u8; 4] = [
        ((10 + 128) / 2) + ((20 + 128) / 2),
        ((12 + 128) / 2) + ((22 + 128) / 2),
        ((14 + 128) / 2) + ((24 + 128) / 2),
        ((16 + 128) / 2) + ((26 + 128) / 2),
    ];
    assert_eq!(dst, expect);
}

#[test]
fn mixer_add_wraps_without_saturation() {
    // Force overflow: two voices but the level-64 identity table (made for 1 voice), so each
    // voice contributes sample+128. 100 -> 228; 228 + 228 = 456 & 0xff = 200 (wraps).
    let (rate, period) = unit_step_setup(856);
    let mut m = Mixer::new(2, rate);
    m.volume_table = make_volume_table(1); // identity-ish table, no pre-division
    m.set_sample(1, MixSample::build(&[100, 100], 2, 2));
    m.set_sample(2, MixSample::build(&[100, 100], 2, 2));
    m.play_sample(0, 1, 0, 64, period);
    m.play_sample(1, 2, 0, 64, period);

    let mut dst = [0x80u8; 2];
    m.mix_chunk(&mut dst);
    let one = 100i32 + 128; // 228
    let wrapped = ((one + one) & 0xff) as u8; // 200
    assert_eq!(dst, [wrapped, wrapped]);
}

#[test]
fn mixer_advance_wraps_into_loop_segment() {
    // A looping sample [1,2,3,4] with loop_start = 2: seg 0 = [0,4), seg 1 = [2,4). After a
    // chunk long enough to pass the end, the voice is on segment 1 (the loop).
    let (rate, period) = unit_step_setup(856); // step = 1.0
    let mut m = Mixer::new(1, rate);
    m.set_sample(1, MixSample::build(&[1, 2, 3, 4], 2, 4));
    m.play_sample(0, 1, 0, 64, period);
    assert_eq!(m.voice_seg(0), 0);
    let mut dst = [0x80u8; 6]; // consume 6 samples (> length 4)
    m.mix_chunk(&mut dst);
    assert_eq!(m.voice_seg(0), 1, "switched to loop segment");
    // pos after: started 0, +6.0 = 6.0 -> over = 6 - 4 = 2; loop_len = 2 -> 2 % 2 = 0.
    assert_eq!(m.voice_pos(0) >> 15, 0);
}

#[test]
fn mixer_volume_table_is_integer_pow_curve() {
    // Spot-check make_volume_table for voices = 1 at full level: sample s -> s + 128.
    let t = make_volume_table(1);
    assert_eq!(t[32][0], 128); // sample 0
    assert_eq!(t[32][10], 138); // sample +10
    assert_eq!(t[32][0x80], 0); // sample -128 -> 0
    // Level 0 (silence curve, f = 0): every sample collapses to 128.
    assert_eq!(t[0][50], 128);
    assert_eq!(t[0][200], 128);
}

// ---------------------------------------------------------------------------
// Song player
// ---------------------------------------------------------------------------

/// 31 instruments; instrument 1 has volume 0x40 and finetune 0.
fn instruments() -> Vec<Instrument> {
    (0..31)
        .map(|i| Instrument {
            name: format!("inst{i}"),
            fine_tune: 0,
            volume: if i == 0 { 0x40 } else { 0x20 },
        })
        .collect()
}

/// Build a one-channel song whose event stream is `events`. `event_count` is set large so
/// the player never reaches the end during a test (continuous effects don't advance `pos`).
fn song_with(events: Vec<u8>) -> Song {
    Song {
        instruments: instruments(),
        channels: 1,
        loop_byte: 0,
        event_count: 1000,
        events,
        rows: 0,
    }
}

/// A prepared one-channel song state with a mixer + dispatch ready to receive it. Channel 0
/// → software-mixer voice 0; instrument 1 → mixer sample 1 (a long sample for offset tests).
fn harness(events: Vec<u8>) -> (SongState, Mixer, Dispatch) {
    let mut state = SongState::prepare(song_with(events), 0);
    state.set_channel_voice(0, 0);
    state.samples[1] = 1; // instrument 1 -> mixer sample number 1

    let mut mixer = Mixer::new(1, 16000);
    // 0x600-byte ramp sample so a sample-offset up to 0x500 is not clamped.
    let data: Vec<i8> = (0..0x600).map(|i| (i & 0x7f) as i8).collect();
    mixer.set_sample(1, MixSample::build(&data, 0x600, 0x600));

    let mut disp = Dispatch::new();
    disp.map_channel(0, 4, 0); // device 4 (software mixer), voice 0

    (state, mixer, disp)
}

/// Run one player tick against the mixer through the dispatch, at song volume `vol`.
fn tick(state: &mut SongState, mixer: &mut Mixer, disp: &Dispatch, vol: i32) {
    let mut routed = Routed { disp, mixer };
    state.tick(&mut routed, vol);
}

#[test]
fn effect_00_sets_volume() {
    // row: note 1, instrument 1, effect 0, value 0x20.
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x00, 0x20]);
    s.tick = s.speed - 1; // next tick reads the row
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.chan[0].volume, 0x20, "effect 0 set volume to value");
    assert_eq!(s.chan[0].out_volume, 0x20);
}

#[test]
fn effect_06_sets_sample_offset() {
    // row: note 1, instrument 1, effect 6, value 5 -> offset = 5 << 8 = 0x500.
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x06, 0x05]);
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.chan[0].offset, 0x500, "sample offset = value << 8");
    // and it reaches the mixer as pos = offset << 15 (sample long enough, not clamped).
    assert_eq!(m.voice_pos(0), 0x500 << 15);
}

#[test]
fn effect_14_is_no_op() {
    // effect 14h plays the note but does nothing else: volume stays the instrument's volume,
    // unlike effect 0 which would overwrite it.
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x14, 0x20]);
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.chan[0].volume, 0x40, "14h left instrument volume untouched");
    assert_eq!(s.chan[0].period, 856, "note 1, finetune 0 -> period 856");
}

#[test]
fn effect_12_sets_speed_and_tempo() {
    // value <= 0x1f sets speed; above sets tempo (no_tempo == 0).
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x12, 0x03]);
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.speed, 3, "speed set from value <= 0x1f");

    let (mut s2, mut m2, d2) = harness(vec![0x01, 0x01, 0x12, 0x80]);
    s2.tick = s2.speed - 1;
    tick(&mut s2, &mut m2, &d2, 64);
    assert_eq!(s2.tempo, 0x80, "tempo set from value > 0x1f");
}

#[test]
fn effect_0d_slides_period_up_each_tick() {
    // note 13 -> period 428; effect 0Dh value 0x10 adds 16 to the period every in-between
    // tick. speed high so the first tick reads the row and later ticks run continuous effects.
    let (mut s, mut m, d) = harness(vec![0x0d, 0x01, 0x0d, 0x10]);
    s.speed = 20;
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64); // reads row: period = 428
    assert_eq!(s.chan[0].period, 428);
    tick(&mut s, &mut m, &d, 64); // between tick 1
    assert_eq!(s.chan[0].period, 444);
    assert_eq!(s.chan[0].out_period, 444);
    tick(&mut s, &mut m, &d, 64); // between tick 2
    assert_eq!(s.chan[0].period, 460);
}

#[test]
fn effect_0e_slides_volume_down_each_tick() {
    // instrument 1 volume 0x40; effect 0Eh value 0x02 (low nibble) subtracts 2 each tick.
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x0e, 0x02]);
    s.speed = 20;
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64); // reads row: volume = 0x40
    assert_eq!(s.chan[0].volume, 0x40);
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.chan[0].volume, 62);
    tick(&mut s, &mut m, &d, 64);
    assert_eq!(s.chan[0].volume, 60);
}

#[test]
fn effect_09_vibrato_modulates_period() {
    // note 1 -> period 856; effect 9 value 0x4F (speed 4, depth 15). Shallow vibrato uses
    // sine >> 7. vib_pos is read then advanced by speed each tick.
    let (mut s, mut m, d) = harness(vec![0x01, 0x01, 0x09, 0x4f]);
    s.speed = 20;
    s.tick = s.speed - 1;
    tick(&mut s, &mut m, &d, 64); // reads row: period 856, vib_pos 0
    assert_eq!(s.chan[0].period, 856);
    assert_eq!(s.chan[0].vib_pos, 0);
    tick(&mut s, &mut m, &d, 64); // vib_pos 0: sine 0 -> no change; advances to 4
    assert_eq!(s.chan[0].out_period, 856);
    assert_eq!(s.chan[0].vib_pos, 4);
    tick(&mut s, &mut m, &d, 64); // vib_pos 4: sine 97 * 15 >> 7 = 11; advances to 8
    assert_eq!(s.chan[0].out_period, 867);
    assert_eq!(s.chan[0].vib_pos, 8);
}
