//! Two small pieces of the sound library: the pace of the song player and the steps of a fade.

/// The divisor the song timer callback (`song_timer_callback`, `0x4b5d0`) returns to the PIT
/// to schedule the *next* player tick, from the running song's `tempo`:
/// `0x7d0000 / (tempo * 50)`. In DOS this is a PIT reload value; the web scheduler reads it
/// as "ticks apart in PIT units" to pace player ticks off the audio clock.
// mm2_fn 0x4b5d0  (tempo path)
#[inline]
pub fn song_tick_divisor(tempo: u8) -> i32 {
    0x007d_0000 / (tempo as i32 * 50)
}

/// The divisor `song_timer_callback` returns when it does **not** advance the player (no song
/// running, or the stop flag just fired): the fixed idle reload `0x51e`.
// mm2_fn 0x4b5d0
pub const SONG_IDLE_DIVISOR: i32 = 0x51e;

/// The sequence of song-volume values `song_fade_volume` (`0x487d0`) writes while ramping
/// from the current volume `base` to `target` over `time` (same units the DOS code steps in
/// `55`-unit increments). The DOS routine interleaves a `timer_wait_tick` between writes;
/// here only the *values* are produced (one per `timer_wait_tick` in DOS), and pacing is the
/// platform clock's job.
///
/// `target` is clamped to `0..=0x40` first (exactly as the original). The loop runs
/// `i = 0, 55, 110, …` while `i < time`, writing `base + (target-base) * i / time`
/// (integer division, so the first value is always `base`), and finally writes the exact
/// `target`. A non-positive `time` yields just `[target]` (the loop body never runs, so the
/// `/ time` is never evaluated — matching the DOS control flow, which never divides by 0).
// mm2_fn 0x487d0
pub fn fade_volume_steps(base: i32, target: i32, time: i32) -> Vec<i32> {
    let target = target.clamp(0, 0x40);
    let diff = target - base;
    let mut out = Vec::new();
    let mut i = 0i32;
    while i < time {
        out.push(base + diff * i / time);
        i += 55;
    }
    out.push(target);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_tick_divisor_matches_idle_at_default_tempo() {
        // Default tempo 125 → 0x7d0000 / 6250 = 1310 = 0x51e = the idle reload.
        assert_eq!(song_tick_divisor(125), SONG_IDLE_DIVISOR);
        assert_eq!(song_tick_divisor(125), 0x51e);
        // Faster tempo → smaller divisor → ticks closer together.
        assert!(song_tick_divisor(250) < song_tick_divisor(125));
        assert_eq!(song_tick_divisor(250), 0x007d_0000 / (250 * 50));
    }

    #[test]
    fn fade_volume_steps_ramp_up() {
        // base 0 → target 64 over time 220: i = 0,55,110,165 then final 64.
        let v = fade_volume_steps(0, 64, 220);
        assert_eq!(v, vec![0, 16, 32, 48, 64]);
        // Each intermediate value is base + diff*i/time (integer division).
        assert_eq!(v[0], 0); // i = 0 always reproduces base
        assert_eq!(*v.last().unwrap(), 64); // ends exactly on target
    }

    #[test]
    fn fade_volume_steps_ramp_down_and_clamp() {
        // Downward ramp 64 → 0.
        let v = fade_volume_steps(64, 0, 220);
        assert_eq!(v, vec![64, 48, 32, 16, 0]);
        // Target clamps to 0..=0x40 before computing.
        assert_eq!(*fade_volume_steps(0, 1000, 110).last().unwrap(), 0x40);
        assert_eq!(*fade_volume_steps(0x40, -5, 110).last().unwrap(), 0);
    }

    #[test]
    fn fade_volume_steps_zero_time_is_instant() {
        // time <= 0: loop body never runs (no divide-by-zero), only the final target.
        assert_eq!(fade_volume_steps(10, 30, 0), vec![30]);
        assert_eq!(fade_volume_steps(10, 30, -7), vec![30]);
    }
}
