//! What the menus' [`RaceSetup`] adds to a race: the players' keys, the demo, the recorded
//! run of a time trial and the bonus race; and the [`RaceOutcome`] at the end.

use super::bonus::Bonus;
use super::race::RaceScene;
use crate::front::{RaceOutcome, RaceSetup};
use crate::platform::{Assets, InputState};
use crate::sim::player_keys::{read_controls, read_trial_controls};
use crate::sim::race::{run_frame_with, Race};
use crate::sim::rounds::Rules;

const ESCAPE: u8 = 0x01;
/// The keys that end a demo (`0x14240`): Escape, Enter and the arrows.
const DEMO_KEYS: [u8; 6] = [ESCAPE, 0x1c, 0xa8, 0xb0, 0xad, 0xab];

/// What became of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// The race went on by one tick; it may have ended (`Race::continue_race`).
    Run,
    /// The race ended without another tick.
    Over { escaped: bool },
}

#[derive(Default)]
pub struct Extra {
    pub bonus: Option<Bonus>,
    /// `0x82bf7`: frames left of a demo.
    demo: Option<u16>,
    tape: Option<Tape>,
}

impl Extra {
    pub fn new(setup: &RaceSetup, race: &mut Race, host: &impl Assets) -> Self {
        Extra {
            bonus: setup.bonus.then(|| Bonus::start(race, host)),
            demo: setup.demo_frames,
            tape: setup.time_trial.then(|| Tape::new(setup.ghost.as_deref(), setup.last_pair)),
        }
    }
}

/// The memory of a time trial from `0x81733` on: the recorded run and the one being recorded lie one
/// behind the other. The original does not stop at the end of the first, so a recorded run that
/// fills its 512 pairs goes on with the keys of the player at the wheel.
struct Tape {
    memory: [u8; 0x810],
    /// `ghost_loaded` (`0x8172d`).
    ghost: bool,
}

/// Places in [`Tape::memory`]: the pair in use, the ticks left of it and its keys, the pairs.
const PLAY_AT: usize = 0;
const PLAY_LEFT: usize = 2;
const PLAY_KEYS: usize = 3;
const PLAY: usize = 4;
/// `0x81b39`, `0x81b3b`.
const RECORD_AT: usize = 0x406;
const RECORD: usize = 0x408;

impl Tape {
    /// As `race_setup` leaves it (`0x18cd2`). It does not clear the last pair of the recording,
    /// `last_pair`.
    fn new(ghost: Option<&[u8]>, last_pair: [u8; 2]) -> Self {
        let mut memory = [0; 0x810];
        if let Some(data) = ghost {
            let n = data.len().min(0x400);
            memory[PLAY..PLAY + n].copy_from_slice(&data[..n]);
        }
        memory[PLAY_AT..PLAY_AT + 2].fill(0xff);
        memory[RECORD_AT..RECORD + 0x3fe].fill(0xff);
        memory[RECORD + 0x3fe..RECORD + 0x400].copy_from_slice(&last_pair);
        Tape { memory, ghost: ghost.is_some() }
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.memory[at], self.memory[at + 1]])
    }

    fn set_word(&mut self, at: usize, value: u16) {
        self.memory[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    /// `play_recorded_controls` (`0x35c26`): pairs of keys and the ticks they were held.
    // mm2_fn 0x35c26
    fn play(&mut self) -> u8 {
        if self.word(PLAY_AT) == 0xffff {
            self.memory[PLAY_KEYS] = self.memory[PLAY];
            self.memory[PLAY_LEFT] = self.memory[PLAY + 1];
            self.set_word(PLAY_AT, 0);
        }
        let keys = self.memory[PLAY_KEYS];
        self.memory[PLAY_LEFT] = self.memory[PLAY_LEFT].wrapping_sub(1);
        if self.memory[PLAY_LEFT] == 0 {
            let at = self.word(PLAY_AT) + 1;
            let pair = |n| self.memory.get(PLAY + at as usize * 2 + n).copied().unwrap_or(0);
            let (next, left) = (pair(0), pair(1));
            // 0xff is the end: no key any more.
            self.set_word(PLAY_AT, if next == 0xff { at - 1 } else { at });
            self.memory[PLAY_KEYS] = if next == 0xff { 0 } else { next };
            self.memory[PLAY_LEFT] = left;
        }
        keys
    }

    /// `record_controls` (`0x35bc0`).
    // mm2_fn 0x35bc0
    fn record(&mut self, keys: u8) {
        let at = self.word(RECORD_AT);
        let next = match at {
            0xffff => 0,
            0x200..=0x7fff => return,
            _ => {
                let pair = RECORD + at as usize * 2;
                if self.memory[pair] == keys && self.memory[pair + 1] != 0xff {
                    self.memory[pair + 1] += 1;
                    return;
                }
                at + 1
            }
        };
        self.set_word(RECORD_AT, next);
        // One pair goes past the end; it is not saved.
        let pair = RECORD + next as usize * 2;
        self.memory[pair] = keys;
        self.memory[pair + 1] = 1;
    }

    fn recording(&self) -> Vec<u8> {
        self.memory[RECORD..RECORD + 0x400].to_vec()
    }
}

impl RaceScene {
    /// One tick of the race with everything around it.
    pub fn tick(&mut self, input: &InputState) -> Tick {
        let mut keys = self.read_keys(input);
        if let Some(left) = &mut self.extra.demo {
            // 0x14226
            *left = left.wrapping_sub(1);
            if *left == 0 || DEMO_KEYS.iter().any(|&k| input.key(k)) || !input.has_keyboard && input.controls[0].bits != 0 {
                return Tick::Over { escaped: false };
            }
        }
        // 0x14106: before the start countdown takes the keys away.
        if let Some(tape) = &mut self.extra.tape {
            if tape.ghost {
                keys.controls[2].bits = tape.play();
            }
            tape.record(keys.controls[0].bits);
        }
        if let Some(bonus) = &mut self.extra.bonus {
            if bonus.before(&mut self.race, &mut keys) {
                self.race.race_frame = self.race.race_frame.wrapping_add(1); // 0x14bb1
                return Tick::Over { escaped: false };
            }
        }
        run_frame_with(&mut self.race, &mut self.seams, &mut self.clock, &keys, 1);
        self.frames = self.frames.saturating_add(1);
        if let Some(bonus) = &mut self.extra.bonus {
            let [time_up, signs, targets] = bonus.after(&mut self.race);
            self.seams.queue.bonus(&time_up, &signs, &targets);
        }
        Tick::Run
    }

    /// `read_controls` (`0x151ce`). Without a keyboard the host's control sets are used as they are.
    fn read_keys(&self, input: &InputState) -> InputState {
        if !input.has_keyboard {
            return *input;
        }
        let s = &self.setup;
        match (s.against_cpu, s.time_trial) {
            (true, _) => read_controls(input, 1, s.control_sets),
            (_, true) => read_trial_controls(input, s.turn, s.control_sets),
            _ => read_controls(input, s.num_players, s.control_sets),
        }
    }

    /// What the menus learn about the race.
    pub fn outcome(&mut self, escaped: bool) -> RaceOutcome {
        let memory = self.seams.track.as_mut().map(|t| {
            t.keep_map();
            std::mem::take(&mut t.memory)
        });
        let race = &mut self.race;
        // The race ends before the last round is scored (`0x14206`); the menus want it scored.
        let mut round = race.round;
        if race.car_count > 1 && round.round_over != 0 {
            round.round_over = 0x2bd;
            let rules = Rules { players: race.car_count, team_mode: race.team_mode, ..Rules::default() };
            round.update_round_score(&rules, &mut race.cars);
        }
        RaceOutcome {
            escaped,
            order: race.finish.order,
            places: race.finish.places,
            result: round.race_result,
            scores: round.player_scores,
            team_score: round.team_score,
            early_win: race.finish.early_win != 0,
            bonus_won: self.extra.bonus.is_some() && Bonus::won(race),
            race_time: race.finish.clock,
            best_lap: race.finish.best_lap,
            recording: self.extra.tape.as_ref().map(Tape::recording),
            random: race.rng.state(),
            memory: memory.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_run_plays_back_the_same_keys() {
        let keys: Vec<u8> = (0..900u32).map(|n| if n < 300 { 0x10 } else { (n / 7 % 3) as u8 * 4 }).collect();
        let mut first = Tape::new(None, [0; 2]);
        keys.iter().for_each(|&k| first.record(k));
        let mut second = Tape::new(Some(&first.recording()), [0; 2]);
        assert!(keys.iter().all(|&k| second.play() == k));
        assert!((0..600).all(|_| second.play() == 0), "nothing is pressed after the end");
    }

    #[test]
    fn past_a_full_recording_the_ghost_copies_the_player() {
        let mut first = Tape::new(None, [0; 2]);
        (0..2000u32).for_each(|n| first.record(n as u8 & 1));
        let full = first.recording();
        assert!(full.chunks(2).all(|p| p[1] == 1));
        let mut second = Tape::new(Some(&full), [0; 2]);
        let played: Vec<u8> = (0..1500)
            .map(|_| {
                let keys = second.play();
                second.record(0x19);
                keys
            })
            .collect();
        assert!(played[600..].contains(&0x19));
    }
}
