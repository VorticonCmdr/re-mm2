//! The commentator during a race: which phrase is said, when, and the random numbers it draws.
//!
//! This is race state, not only sound: phrases are picked with the race's own random numbers
//! (`random`, `0x19dc2`), and whether a pick happens at all depends on the pause since the last
//! phrase. Getting it wrong puts every later random choice of the race out of step.

use super::race::SfxEvent;
use crate::rng::Rng;

/// Speech pause and the counters that rotate through the phrases.
#[derive(Clone, Debug, Default)]
pub struct Speech {
    /// No phrases in this race: speech or all sound is off, the small sound set, or a demo. The
    /// pause then never starts, so this changes later draws, as in the original.
    pub off: bool,
    /// `speech_delay` (`0x82cfb`): ticks until the next phrase may start.
    pub delay: u16,
    /// `0x82cf9`: ticks left in which a fall counts as caused by a collision.
    pub since_collision: u16,
    /// Rotating phrase numbers: `0x82cfd`, `0x82cff`, `0x82d11`, `0x82d13`.
    ramp: u16,
    after_collision: u16,
    collision: u16,
    fall: u16,
    /// `0x82d01..0x82d11`: the lap in which each place on the track was last commented on.
    said_in_lap: [u16; 8],
}

/// What a crash phrase depends on.
#[derive(Clone, Copy, Debug)]
pub struct Crash {
    /// The new `car_state`.
    pub state: u16,
    pub on_screen: bool,
    pub x: i16,
    pub y: i16,
    pub track: u16,
    /// `0x82c73`.
    pub water: bool,
    pub race_frame: u32,
}

impl Speech {
    /// `0x10e31`: both pauses count down once per tick.
    pub fn tick(&mut self) {
        self.delay = self.delay.saturating_sub(1) & 0xff;
        self.since_collision = self.since_collision.saturating_sub(1) & 0xff;
    }

    /// `play_speech` (`0x198b2`).
    pub fn say(&mut self, phrase: u16, out: &mut Vec<SfxEvent>) {
        if self.delay == 0 && !self.off {
            self.delay = 0x78;
            out.push(SfxEvent::PlaySpeech(phrase));
        }
    }

    /// `say` for the few places that first cut the pause short.
    pub fn say_now(&mut self, phrase: u16, out: &mut Vec<SfxEvent>) {
        self.delay = 0;
        self.say(phrase, out);
    }

    /// `play_collision_sound` (`0x32067`), the speech half.
    pub fn collision(&mut self, rng: &mut Rng, out: &mut Vec<SfxEvent>) {
        self.since_collision = 0x3c;
        self.collision += (rng.next_u8() as u16 & 3) | 1;
        if self.collision > 0x14 {
            self.collision -= 0x14;
        }
        self.say(self.collision + 0xc9, out);
    }

    /// `play_ramp_sound` (`0x32d14`), the speech half. The caller checked speed and visibility.
    pub fn ramp(&mut self, rng: &mut Rng, out: &mut Vec<SfxEvent>) {
        self.ramp = (self.ramp + ((rng.next_u8() as u16 & 7) | 1)) & 7;
        self.say(self.ramp + 0xb9, out);
    }

    /// `play_random_lap_speech` (`0x3506d`): a car took a wrong way and explodes.
    pub fn wrong_way(&mut self, rng: &mut Rng, out: &mut Vec<SfxEvent>) {
        let phrase = (rng.next_u8() as u16 & 3) + 0xf5;
        self.say(phrase, out);
    }

    fn next_fall(&mut self, rng: &mut Rng) -> u16 {
        self.fall += (rng.next_u8() as u16 & 3) | 1;
        if self.fall >= 0xc {
            self.fall -= 0xc;
        }
        self.fall
    }

    /// `play_crash_sound` (`0x37662`): called on each step of a crash animation.
    // mm2_fn 0x37662  play_crash_sound
    pub fn crash(&mut self, c: Crash, rng: &mut Rng, out: &mut Vec<SfxEvent>) {
        if !c.on_screen {
            return;
        }
        match c.state {
            0x22 | 0x23 if !c.water => {
                if self.delay == 0 {
                    let phrase = self.fall_phrase(c, rng);
                    self.say(phrase, out);
                }
                out.push(SfxEvent::PlaySfx(0x4d));
            }
            0x2f | 0x3c if c.water => {
                let special = c.track > 0xa && c.track < 0x13 && rng.next_u8() & 1 != 0;
                let phrase = if special { 0x119 } else { self.next_fall(rng) + 0xe9 };
                self.say(phrase, out);
                out.push(SfxEvent::PlaySfx(0x86));
            }
            0x2f | 0x3c => out.push(SfxEvent::PlaySfx(0x58)),
            0x43 | 0x35 if c.race_frame as i16 > 0x32 => out.push(SfxEvent::PlaySfx(0x59)),
            _ => {}
        }
    }

    /// `0x37698..0x3781c`. The original compares `y` and `x` in this order.
    fn fall_phrase(&mut self, c: Crash, rng: &mut Rng) -> u16 {
        if self.since_collision != 0 {
            self.after_collision = (self.after_collision + ((rng.next_u8() as u16 & 3) | 1)) & 7;
            return self.after_collision + 0xc1;
        }
        match c.track {
            8 => {
                if rng.next_u8() & 1 == 0 {
                    return 0x126;
                }
            }
            0x28 if (0x19a..=0x3ac).contains(&c.y) && (0x12c..=0x320).contains(&c.x) => {
                return (rng.next_u8() as u16 & 1) + 0x122;
            }
            6 | 0x22 if c.y <= 0x190 => return (rng.next_u8() as u16 & 1) + 0x11e,
            0x12..=0x15 => {
                if rng.next_u8() & 1 != 0 {
                    return (rng.next_u8() as u16 & 1) + 0x11c;
                }
            }
            0x16..=0x18 => return self.next_fall(rng) + 0x10c,
            _ => {}
        }
        self.next_fall(rng) + 0xdd
    }

    /// `play_track_speech` (`0x192b0`): remarks on places of a track, once per lap of car 1.
    pub fn track_remark(
        &mut self,
        track: u16,
        progress: u16,
        lap: u16,
        time_trial: bool,
        race_frame: u32,
        rng: &mut Rng,
        out: &mut Vec<SfxEvent>,
    ) {
        let mut first = |slot: usize| {
            let new = self.said_in_lap[slot] != lap;
            self.said_in_lap[slot] = lap;
            new
        };
        let low = progress & 0xff;
        // 0x198a0: one of four general remarks.
        let general = |rng: &mut Rng| (rng.next_u8() as u16 & 3) + 0xfa;
        let mostly = |rng: &mut Rng, phrase: u16| match (rng.next_u8() as i8) < 0x40 {
            true => general(rng),
            false => phrase,
        };
        let phrase = match track {
            0x22 if progress == 0x224 && first(0) => mostly(rng, 0xf9),
            6 if progress == 0x215 && first(1) => 0x101,
            6 if progress == 0x453 && first(0) => (rng.next_u8() as u16 & 1) + 0xff,
            0x21 if progress == 0x647 && first(0) => (rng.next_u8() as u16 & 1) + 0xff,
            0x1a if low == 0x8e && race_frame & 1 == 0 && first(0) => 0x102,
            5 if progress == 0x57c && first(0) => 0x103,
            5 if progress == 0x96 && !time_trial && first(1) => 0x104,
            0x2f if progress == 0x462 && first(0) => match (rng.next_u8() as i8) < 0x40 {
                true => 0x108,
                false => 0x106,
            },
            0x30 if progress == 0x440 && first(0) => mostly(rng, 0x108),
            0xa if progress == 0x312 && first(0) => 0x10b,
            0xa if progress == 0x676 && first(1) => 0x10a,
            8 if (progress == 0x222 && first(0)) || (progress == 0x66e && first(1)) => mostly(rng, 0x10b),
            0x16 if low == 0x64 && first(0) => 0x118,
            0x12 | 0x14 if low == if track == 0x12 { 0x22 } else { 0x64 } && first(0) => {
                match rng.next_u8() & 3 {
                    0 => general(rng),
                    _ => 0x11a,
                }
            }
            0x19 if low == 0x28 && first(0) => 0x120,
            4 if low == 0x1c && first(0) => 0x124,
            0x2a if (low == 0x30 && first(0)) || (low == 0x78 && first(1)) => {
                (rng.next_u8() as u16 & 1) + 0x140
            }
            9 if low == 0x9c && first(0) => (rng.next_u8() as u16 & 3) + 0x142,
            0x25 => {
                let (slot, now) = match low {
                    0x36 => (0, false),
                    0x40 => (1, true),
                    0x5c => (2, false),
                    0x66 => (3, true),
                    0x88 => (5, true),
                    6 => (6, false),
                    0xe => (7, true),
                    _ => return,
                };
                if !first(slot) {
                    return;
                }
                if now {
                    self.delay = 0;
                    0x147
                } else {
                    0x146
                }
            }
            _ => return,
        };
        self.say(phrase, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_blocks_the_next_for_120_ticks_and_a_blocked_fall_draws_nothing() {
        let (mut s, mut rng, mut out) = (Speech::default(), Rng::new_race(), Vec::new());
        let fall = Crash { state: 0x22, on_screen: true, x: 0, y: 900, track: 48, water: false, race_frame: 100 };
        s.crash(fall, &mut rng, &mut out);
        assert_eq!(s.delay, 0x78);
        let after = rng.state();
        s.crash(fall, &mut rng, &mut out);
        assert_eq!(rng.state(), after);
        assert_eq!(out.iter().filter(|e| matches!(e, SfxEvent::PlaySpeech(_))).count(), 1);
        (0..0x78).for_each(|_| s.tick());
        s.crash(fall, &mut rng, &mut out);
        assert_ne!(rng.state(), after);
    }

    #[test]
    fn a_place_is_only_commented_once_per_lap() {
        let (mut s, mut rng, mut out) = (Speech::default(), Rng::new_race(), Vec::new());
        for lap in [3, 3, 2] {
            s.delay = 0;
            s.track_remark(10, 0x312, lap, false, 0, &mut rng, &mut out);
        }
        assert_eq!(out, vec![SfxEvent::PlaySpeech(0x10b); 2]);
    }
}
