//! Laps, places, the race clock and the end of a single-player race.
//!
//! Which of these calls run in a tick depends on the number of players; the order is that of
//! `update_race` (`0x142e3..0x1438a`).

use super::race::SfxEvent;
use super::speech::Speech;
use super::car::Cars;
use super::MAX_CARS;
use crate::rng::Rng;

/// Six clock bytes: minutes, tens of seconds, seconds, tenths, hundredths, and ticks (0 to 59).
pub type ClockDigits = [u8; 6];

/// Number of bytes [`Finish::early_win_times`] needs: ten levels of five digits, and the five
/// bytes behind them that a full tie at the last level reads.
pub const EARLY_WIN_BYTES: usize = 55;

#[derive(Clone, Debug)]
pub struct Finish {
    /// `0x815f1`: the race clock.
    pub clock: ClockDigits,
    /// `0x815f7`: the time on show after a lap or at the half-way point.
    pub shown: ClockDigits,
    /// `0x81615`: ticks left to show it.
    pub shown_for: u16,
    /// `0x81609`, `0x8160f` (time trial): the best lap, and the clock at the last line crossing.
    pub best_lap: ClockDigits,
    pub last_crossing: ClockDigits,
    /// `0x81713` (time trial): the clock waits while car 1 is on the line.
    pub clock_wait: u16,
    /// `0x80fe3`: each car's place times two, refreshed every 8 ticks.
    pub places: [u16; MAX_CARS],
    /// `0x8106d`: car numbers (from 1) in the order in which they finished.
    pub order: [u16; MAX_CARS],
    /// `0x81619`: counts up once the race is over for the player.
    pub timer: u16,
    /// `0x816f5`: an early win; counts up and moves the banner.
    pub early_win: u16,
    /// `0x82cab`: set one tick later; the computer cars then only roll.
    pub won_early: bool,
    /// `0x82cbd`: all cars brake.
    pub brake: bool,
    /// `0x82d03`: the remark about a bad finish has been made.
    said_bad_finish: bool,
    /// `0x82c65`, `0x816d9`, `0x7d1c0`: may this race be won early, its level, and the times to beat.
    pub early_win_allowed: bool,
    pub level: u16,
    pub early_win_times: Vec<u8>,
    /// `0x82c71` (Super League): the race goes on until the player or the third car is home.
    pub wait_for_third: bool,
}

impl Default for Finish {
    fn default() -> Self {
        Finish {
            clock: [0; 6],
            shown: [0; 6],
            shown_for: 0,
            best_lap: [9, 5, 9, 9, 9, 0],
            last_crossing: [0; 6],
            clock_wait: 0,
            places: [0; MAX_CARS],
            order: [0; MAX_CARS],
            timer: 0,
            early_win: 0,
            won_early: false,
            brake: false,
            said_bad_finish: false,
            early_win_allowed: false,
            level: 0,
            early_win_times: Vec::new(),
            wait_for_third: false,
        }
    }
}

/// What the lap code needs to know about the race.
#[derive(Clone, Copy, Debug)]
pub struct LapRules {
    pub num_players: u16,
    pub time_trial: bool,
    pub against_cpu: bool,
}

impl Finish {
    /// `0x13ff7..0x140aa`: the banner of an early win. Returns true while car 1's controls are off.
    pub fn early_win_tick(&mut self, cd_music_on: bool, speech: &mut Speech, out: &mut Vec<SfxEvent>) -> bool {
        if self.early_win == 0 {
            return false;
        }
        self.early_win = self.early_win.wrapping_add(1);
        if !self.won_early {
            self.won_early = true;
            if !cd_music_on {
                out.push(SfxEvent::StopSounds);
                out.push(SfxEvent::PlayMusic(0xa5));
            }
            speech.say_now(0x13a, out);
        }
        true
    }

    /// `0x14110..0x141bb`: returns true when the race ends. `skip` is bit 7 of car 1's controls.
    pub fn end_tick(&mut self, num_players: u16, skip: bool) -> bool {
        if self.timer == 0 {
            return false;
        }
        if self.timer as i16 <= 0x1e || !skip {
            self.timer = self.timer.wrapping_add(1);
            if self.timer != if self.won_early { 0x15e } else { 0xfa } {
                return false;
            }
        }
        if num_players == 1 {
            // Whoever is still driving gets the place held at this moment.
            for (n, slot) in self.order.iter_mut().enumerate() {
                if *slot == 0 {
                    let car = self.places.iter().position(|&p| p == n as u16 * 2);
                    *slot = car.unwrap_or(MAX_CARS) as u16 + 1;
                }
            }
        }
        true
    }

    /// `0x157c0` and copies: a car without laps left takes the next free place.
    pub fn car_home(&mut self, car: usize) {
        if car == 0 && self.timer == 0 {
            self.timer = 1;
        }
        let number = car as u16 + 1;
        if let Some(slot) = self.order.iter_mut().find(|s| **s == 0 || **s == number) {
            *slot = number;
        }
    }

    /// `0x39913`: rank the cars by laps, then position. Finished cars come first, in their order.
    pub fn rank(&mut self, cars: &Cars, race_frame: u32) {
        if race_frame & 7 != 5 {
            return;
        }
        let mut score: [i32; MAX_CARS] = std::array::from_fn(|c| {
            let laps = 10u16.wrapping_sub(cars[c].laps_left as u16);
            ((laps as i32) << 16) | ((cars[c].progress as i32 & 0xff) << 2) | (3 - c as i32)
        });
        let mut bonus = 0x98_9680;
        for &number in self.order.iter().take_while(|&&n| n != 0) {
            // Anything but 2, 3 and 4 counts as car 1.
            let car = if (2..=4).contains(&number) { number as usize - 1 } else { 0 };
            score[car] = score[car].wrapping_add(bonus);
            bonus >>= 1;
        }
        self.places = score.map(|own| score.iter().filter(|&&other| other > own).count() as u16 * 2);
    }

    /// `update_laps_p1..p4` (`0x347b8`, `0x34acb`, `0x34b68`, `0x34c05`).
    pub fn laps(&mut self, cars: &mut Cars, c: usize, rules: LapRules, speech: &mut Speech, out: &mut Vec<SfxEvent>) {
        let position = cars[c].progress & 0xff;
        if position >= 7 {
            if c == 0 && !rules.time_trial && position == 0x57 && self.shown_for == 0 {
                self.shown_for = 0x96;
                self.shown = self.clock;
            }
            let zone = match position {
                0x20..=0x3f => 0,
                0x40..=0x5f => 1,
                0x60..=0x7f => 2,
                0x80..=0xa7 => 3,
                _ => return,
            };
            cars[c].checkpoints[zone] = 1;
            return;
        }
        let all_passed = cars[c].checkpoints == [1; 4];
        cars[c].checkpoints = [0; 4];
        if !all_passed {
            return;
        }
        if c != 0 {
            if cars[c].laps_left != 0 {
                cars[c].laps_left -= 1;
                out.push(SfxEvent::PlaySfx(0x5a));
            }
            return;
        }
        if position == 6 {
            return;
        }
        if self.shown_for == 0 {
            self.shown_for = 0x96;
            self.take_lap_time(rules.time_trial);
        }
        if cars[0].laps_left == 0 {
            return;
        }
        if self.early_win_allowed && cars[0].laps_left == 3 && self.places[0] == 0 && self.beats_early_win_time() {
            out.push(SfxEvent::PlaySfx(0x89));
            self.timer = 0x32;
            self.early_win = 1;
        }
        cars[0].laps_left -= 1;
        out.push(SfxEvent::PlaySfx(0x5a));
        match (cars[0].laps_left, rules.num_players) {
            (1, 2) => speech.say(0x136, out),
            (1, 1) if rules.against_cpu || self.places[0] != 0 => speech.say(0x136, out),
            (1, 1) => speech.say(0x135, out),
            (2, 0..=2) => speech.say(0x134, out),
            _ => {}
        }
    }

    /// `0x347fe..0x348fc`.
    fn take_lap_time(&mut self, time_trial: bool) {
        if !time_trial {
            self.shown = self.clock;
            return;
        }
        let mut borrow = 0;
        for i in (0..5).rev() {
            let base = if i == 1 { 6 } else { 10 };
            let digit = self.clock[i] as i8 - self.last_crossing[i] as i8 - borrow;
            borrow = (digit < 0 && i != 0) as i8;
            self.shown[i] = if borrow != 0 { digit + base } else { digit } as u8;
        }
        self.last_crossing = self.clock;
        if self.shown[..5] < self.best_lap[..5] {
            self.best_lap = self.shown;
        }
    }

    /// `0x3492e..0x34980`. The original compares ten bytes, so a tie runs on into the next level
    /// and into the time on show.
    fn beats_early_win_time(&self) -> bool {
        if self.level as i16 >= 10 {
            return false;
        }
        let from = self.level as usize * 5;
        let Some(limit) = self.early_win_times.get(from..from + 10) else {
            return false;
        };
        let own = self.clock.iter().chain(&self.shown);
        let decided = limit.iter().zip(own).find(|(limit, own)| limit != own);
        decided.is_none_or(|(limit, own)| limit > own)
    }

    /// The state half of `find_finish_order` (`0x3832b`).
    pub fn follow_finish(
        &mut self,
        track: u16,
        time_trial: bool,
        rng: &mut Rng,
        speech: &mut Speech,
        out: &mut Vec<SfxEvent>,
    ) {
        if time_trial {
            return;
        }
        if self.timer as i16 > 0x32 {
            self.brake |= self.timer as i16 > 0x4b;
            for n in 1..MAX_CARS {
                if self.order[n] == 0 {
                    let car = self.places.iter().position(|&p| p == n as u16 * 2);
                    self.order[n] = car.map_or(0, |c| c as u16 + 1);
                }
            }
        }
        let [first, second, third, fourth] = self.order;
        if first == 0 || second == 0 {
            return;
        }
        if !self.wait_for_third && self.timer == 0 {
            self.timer = 1;
        }
        if third == 0 {
            return;
        }
        if (third == 1 || fourth == 1) && !self.said_bad_finish {
            self.said_bad_finish = true;
            let phrase = if track == 0x10 { 0x127 } else { (rng.next_u8() as u16 & 3) + 0x128 };
            speech.say(phrase, out);
        }
        if self.timer == 0 {
            self.timer = 1;
        }
    }

    /// The state half of `update_race_timer` (`0x37f0c`).
    pub fn clock_tick(&mut self, counting_down: bool, laps_left: u16) {
        self.shown_for = self.shown_for.saturating_sub(1);
        if counting_down {
            return;
        }
        if self.clock_wait != 0 {
            self.clock_wait -= 1;
            if self.clock_wait != 0 {
                return;
            }
        }
        if laps_left == 0 {
            return;
        }
        let c = &mut self.clock;
        if c[5].wrapping_add(1) != 60 {
            c[5] = c[5].wrapping_add(1);
        } else {
            if c[2] + 1 != 10 {
                c[2] += 1;
            } else {
                if c[1] + 1 != 6 {
                    c[1] += 1;
                } else {
                    if c[0] == 4 {
                        return; // stops at 4:59.99
                    }
                    c[0] += 1;
                    c[1] = 0;
                }
                c[2] = 0;
            }
            c[5] = 0;
        }
        // 0x790f0: ticks to hundredths of a second, rounded, but 99 for the last.
        let hundredths = if c[5] == 59 { 99 } else { (c[5] as u16 * 5 + 1) / 3 };
        c[3] = (hundredths / 10) as u8;
        c[4] = (hundredths % 10) as u8;
    }
}
