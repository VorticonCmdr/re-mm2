//! The bonus race of the challenge (`run_bonus_race`, `0x149d0`): one car, 30 targets, 30 seconds.
//! It uses the parts of a normal race; [`Bonus::before`] and [`Bonus::after`] do what
//! `update_bonus_race` (`0x14bb1`) does on top.

use crate::platform::{Assets, Controls, InputState};
use crate::sim::race::{BonusState, Race, SfxEvent};
use crate::sim::track_code::TrackSprite;

/// `0x816f3`: frames until the car may drive.
const START_WAIT: u16 = 0xc8;
/// `0x14ef3`.
const GOAL: u16 = 0x1e;
/// `0x7912c`: the pictures of a target that waits: number, x, y, flags for each of 32 steps.
const PICTURES: usize = 0x8a32c;
/// The targets are at `track_vars` (`0x811e3`), x, y and state of each; the low bits of the address
/// shift the animation from target to target.
const VARS_ADDRESS: usize = 0x811e3;

pub struct Bonus {
    /// `bonus_start_wait`, `bonus_targets_hit`, and the index of `bonus_next_target`.
    wait: u16,
    hit: u16,
    next: usize,
    /// `race_time_digits` count down here.
    clock: [u8; 6],
    /// `0x81619` and `early_win`: the time is up.
    over: u16,
    banner: u16,
    /// `large_sound_set` (`0x17efcc`): it has none of the songs.
    pub large_set: bool,
    pictures: Vec<i16>,
    events: Vec<SfxEvent>,
}

// mm2_fn 0x149d0  run_bonus_race
// mm2_fn 0x149fa  bonus_race_loop
// mm2_fn 0x14bb1  update_bonus_race
// mm2_fn 0x3818b  update_bonus_timer
// mm2_fn 0x14f4b  draw_bonus_counter
// mm2_fn 0x1502b  draw_bonus_targets
impl Bonus {
    /// `bonus_race_loop` up to its first frame.
    pub fn start(race: &mut Race, host: &impl Assets) -> Bonus {
        let pictures = host
            .read("_MM2_.EXE")
            .and_then(|exe| exe.get(PICTURES..PICTURES + 256).map(<[u8]>::to_vec))
            .map(|b| b.chunks_exact(2).map(|w| i16::from_le_bytes([w[0], w[1]])).collect())
            .unwrap_or_else(|| vec![0; 128]);
        // No start countdown and no zoom.
        race.start_freeze = 0;
        race.start_zoom = 0;
        race.go = true;
        (race.race_frame, race.first_frame) = (0, 1); // 0x18d44
        let car = &mut race.cars[0];
        car.seg_a = car.x as u16 as u32 | (car.y as u16 as u32) << 16;
        car.seg_b = car.seg_a;
        Bonus {
            wait: START_WAIT,
            hit: 0,
            next: 0,
            clock: [0, 3, 0, 0, 0, 0],
            over: 0,
            banner: 0,
            large_set: false,
            pictures,
            events: Vec::new(),
        }
    }

    pub fn won(race: &Race) -> bool {
        race.round.race_result != 0
    }

    /// The first half of the frame; `true` when the race is over.
    pub fn before(&mut self, race: &mut Race, input: &mut InputState) -> bool {
        race.speech.tick();
        let bits = &mut input.controls[0].bits;
        // 0x14bc5: the song of the start is cut off after 20 ticks (`0x14a64`); this one starts when the
        // car may drive. A pause starts it again.
        if race.race_frame >= 200 && race.track_code.sound == 0 && race.round.race_result == 0 && self.banner == 0 {
            race.track_code.sound = 1;
            if !self.large_set {
                self.events.push(SfxEvent::PlayMusic(0xa8));
            }
        }
        if self.over != 0 {
            *bits = 0;
            self.over += 1;
            if self.over == 0xfa {
                return true;
            }
        } else if race.round.round_over as i16 > 0x226 {
            return true;
        }
        self.count_down(race);
        // The panel shows this clock; the one of a normal race (`0x37fc1`) stands still.
        (race.finish.clock, race.finish.clock_wait) = (self.clock, 2);
        if self.banner != 0 {
            if self.banner == 1 {
                let phrase = 0x12c + (race.rng.next_u8() & 3) as u16;
                race.speech.say(phrase, &mut self.events);
                self.new_song(6);
            }
            self.banner += 1;
        }
        let car = &mut race.cars[0];
        if race.round.race_result != 0 {
            *bits = 0;
            car.speed = 0;
            car.direction = (car.direction + 1) & 0x1f;
            if car.height == 0 && car.vertical_speed == 0 {
                car.vertical_speed = 0x14;
            }
        }
        *bits &= !Controls::SELECT;
        car.laps_left = 3; // laps do not count here
        race.bonus = Some(BonusState { held: self.wait != 0, time_up: self.banner != 0 });
        false
    }

    fn new_song(&mut self, id: u8) {
        if !self.large_set {
            self.events.extend([SfxEvent::StopSounds, SfxEvent::PlayMusic(id)]);
        }
    }

    fn count_down(&mut self, race: &Race) {
        if race.round.race_result != 0 || self.wait != 0 {
            return;
        }
        let c = &mut self.clock;
        if c[5] > 0 {
            c[5] -= 1;
        } else {
            if c[2] > 0 {
                c[2] -= 1;
            } else if c[1] > 0 {
                (c[1], c[2]) = (c[1] - 1, 9);
            } else {
                if self.over == 0 {
                    (self.over, self.banner) = (1, 1);
                }
                return;
            }
            c[5] = 59;
        }
        // `0x790f0`, as in a normal race.
        let hundredths = if c[5] == 59 { 99 } else { (c[5] as u16 * 5 + 1) / 3 };
        (c[3], c[4]) = ((hundredths / 10) as u8, (hundredths % 10) as u8);
    }

    /// The second half. Returns the sprites of the sign at the end of the time, those of the other
    /// sign and the counter, and those of the targets.
    pub fn after(&mut self, race: &mut Race) -> [Vec<TrackSprite>; 3] {
        // The song of the winner began when the last target was hit, not with the sign.
        if race.round.race_result != 0 {
            race.sfx_events.retain(|e| !matches!(e, SfxEvent::StopSounds | SfxEvent::PlayMusic(_)));
        }
        race.sfx_events.splice(0..0, self.events.drain(..)); // those of `before`
        let (width, height) = race.view.map_or((320, 224), |(_, map)| (map.view_width, map.view_height));
        let mut time_up = Vec::new();
        if self.banner != 0 {
            let y = (height + 0x7e - 2 * self.banner as i16).max(height / 2 + 0x94);
            time_up.push(TrackSprite { x: width / 2 + 0x54, y, shape: 0x5d, layer: 0, car: 0xffff });
        }
        let mut signs = Vec::new();
        let mut sign = |x, y, shape, layer| signs.push(TrackSprite { x, y, shape, layer, car: 0xffff });
        if race.round.race_result != 0 {
            let y = (0x1f6 - race.round.round_over as i16).max(height / 2 + 0xa8);
            sign(width / 2 + 0x58, y, 0x5c, 0x10);
        }
        sign(0x96, 0x8c, 0x5a, 0);
        sign(0xa8, 0x96, self.hit % 10 + 5, 0x10);
        // Below 10 with a 0: the test for it (`0x14fa7`) looks at the wrong flags.
        sign(0x9c, 0x96, self.hit / 10 + 5, 0x10);
        let p = &self.pictures;
        sign(0xb0 + p[1], 0x93 + p[2], (p[0] + 0x50) as u16, p[3] as u16 | 0x10);
        if self.wait != 0 {
            self.wait -= 1;
            if race.race_frame & 0xf < 0xc {
                sign(width / 2 + 0x14, 0x108, 0x5b, 0x10);
            }
        }
        let targets = self.draw_targets(race);

        // The first target opens one frame before the car may drive, each other one after a hit.
        if self.wait == 1 || self.wait == 0 && self.banner == 0 && self.hit_target(race) {
            let at = self.next * 3;
            let vars = &mut race.track_code.vars;
            if vars[at] as i16 >= 0 && vars[at + 2] == 0 {
                vars[at + 2] = 5;
                self.next += 1;
            }
        }
        if self.hit == GOAL && race.round.race_result == 0 {
            self.new_song(0xa5);
            race.speech.say(0x13a, &mut self.events);
            (race.round.round_over, race.round.round_winner, race.round.race_result) = (1, 0, 1);
        }
        race.sfx_events.append(&mut self.events);
        [time_up, signs, targets]
    }

    /// `0x14e01`: car 1 is on the target that is up.
    fn hit_target(&mut self, race: &mut Race) -> bool {
        let Some(at) = self.next.checked_sub(1).map(|n| n * 3) else { return false };
        let vars = &mut race.track_code.vars;
        let (x, y) = (vars[at] as i16, vars[at + 1] as i16);
        let car = &mut race.cars[0];
        let on = |target: i16, car: i16| (0..0x20).contains(&target.wrapping_sub(car).wrapping_sub(0x74));
        if !on(x, car.x) || !on(y, car.y) {
            return false;
        }
        vars[at + 2] = 0x14;
        self.hit += 1;
        self.events.push(SfxEvent::PlaySfx(7));
        // A lost car comes back here.
        let place = |v: i16| (v.wrapping_sub(0x80) as u16 & 0xfff8) as u32;
        car.seg_a = place(x) | place(y) << 16;
        car.seg_b = car.seg_a;
        car.progress = ((car.direction & 0x1f) >> 2) << 8;
        true
    }

    fn draw_targets(&self, race: &mut Race) -> Vec<TrackSprite> {
        let mut sprites = Vec::new();
        let Some((camera, map)) = race.view else { return sprites };
        let moves = race.race_frame & 3 == 0;
        for (n, target) in race.track_code.vars.chunks_exact_mut(3).enumerate() {
            let (x, y, state) = (target[0] as i16, target[1] as i16, target[2]);
            if x < 0 {
                break;
            }
            let around = |v: i16, size: i16| if v < 0 { v.wrapping_add(size) } else { v };
            let x = around(x.wrapping_sub(camera.x), map.map_width);
            let y = around(y.wrapping_sub(camera.y), map.map_height);
            if state == 0 || x < 0 || !(0..0x160).contains(&y) || x > 0x1c0 {
                continue;
            }
            sprites.push(match state {
                1 => {
                    let step = (race.race_frame as usize + VARS_ADDRESS + n * 6) & 0x3e;
                    let p = &self.pictures[step * 2..];
                    TrackSprite { x: x + p[1], y: y + p[2], shape: (p[0] + 0x50) as u16, layer: p[3] as u16 | 0x10, car: 0xffff }
                }
                // It opens (5 to 1) and, once hit, bursts (0x14 to 0x18).
                2..=0x13 => {
                    target[2] -= moves as u16;
                    TrackSprite { x, y, shape: state + 0x60, layer: 0, car: 0xffff }
                }
                _ => {
                    if moves {
                        target[2] = if state + 1 == 0x19 { 0 } else { state + 1 };
                    }
                    TrackSprite { x, y, shape: state + 0x4c, layer: 0, car: 0xffff }
                }
            });
        }
        sprites
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::camera::{Camera, CameraMap};

    /// The frames that `tools/parity/front/bonus.py` made with the original's code. Without
    /// `MM2_BONUS_CASES`, the name of that file, there is nothing to compare.
    #[test]
    fn frames_match_the_original() {
        let Some(path) = std::env::var_os("MM2_BONUS_CASES") else { return };
        let text = std::fs::read_to_string(path).unwrap();
        let numbers = |l: &str| l.split_whitespace().map(|v| v.parse::<i64>().unwrap()).collect::<Vec<_>>();
        let mut lines = text.lines().peekable();
        let pictures: Vec<i16> = numbers(lines.next().unwrap()).iter().map(|&v| v as i16).collect();
        let mut frames = 0;
        while let Some(head) = lines.next() {
            let h = numbers(head);
            let map = CameraMap { map_width: h[3] as i16, map_height: h[4] as i16, view_width: 320, view_height: h[5] as i16, ..CameraMap::default() };
            let camera = Camera { x: h[1] as i16, y: h[2] as i16, ..Camera::default() };
            let mut race = Race { car_count: 1, view: Some((camera, map)), ..Race::default() };
            race.rng = crate::rng::Rng::from_state(h[6] as u8, h[7] as u8, h[8] as u8);
            for (var, &v) in race.track_code.vars.iter_mut().zip(&h[17..]) {
                *var = v as u16;
            }
            let targets = (h.len() - 17) / 3;
            let mut bonus = Bonus {
                wait: h[9] as u16,
                hit: h[10] as u16,
                next: h[11] as usize,
                clock: [0, h[12] as u8, h[13] as u8, h[14] as u8, h[15] as u8, h[16] as u8],
                over: 0,
                banner: 0,
                large_set: false,
                pictures: pictures.clone(),
                events: Vec::new(),
            };
            for _ in 0..h[0] {
                let input = numbers(lines.next().unwrap());
                let want = numbers(lines.next().unwrap());
                race.race_frame = input[0] as _;
                (race.cars[0].x, race.cars[0].y) = (input[1] as i16, input[2] as i16);
                (race.speech.delay, race.speech.off) = (0, false);
                race.sfx_events.clear();
                race.track_code.sound = 1;
                let mut keys = InputState::default();
                keys.controls[0].bits = 0x55;
                let ended = bonus.before(&mut race, &mut keys);
                let mut got = vec![ended as i64];
                if !ended {
                    let sprites = bonus.after(&mut race);
                    got.extend([bonus.wait, bonus.hit, bonus.next as u16, race.round.race_result].map(|v| v as i64));
                    got.extend(bonus.clock.map(|v| v as i64));
                    // While the car waits the original does not look at the keys at all.
                    let keys = if input[3] != 0 { 0x55 } else { keys.controls[0].bits };
                    got.push(keys as i64);
                    got.extend(race.track_code.vars.chunks(3).take(targets).map(|v| v[2] as i64));
                    got.extend(race.sfx_events.iter().map(|e| match *e {
                        SfxEvent::PlaySfx(n) => 1000 + n as i64,
                        SfxEvent::PlaySpeech(n) => 2000 + n as i64,
                        SfxEvent::StopSounds => 3000,
                        SfxEvent::PlayMusic(n) => 4000 + n as i64,
                        _ => -1,
                    }));
                    for s in sprites.iter().flatten() {
                        got.extend([s.x as i64, s.y as i64, s.shape as i64, s.layer as i64]);
                    }
                }
                assert_eq!(got, want, "frame {frames}, case {head}");
                frames += 1;
                if ended {
                    break;
                }
            }
        }
        assert!(frames > 0);
    }
}
