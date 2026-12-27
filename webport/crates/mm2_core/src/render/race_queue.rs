//! What a race puts on the screen each tick, in the order of the original: records for the sprite
//! list (`0x7fe80`), drawn last to first by [`super::raster`].
//!
//! Nothing here changes the race; the few values that only matter for the picture (wheel smoke,
//! the last car shape) are kept in [`RaceQueue`].

// mm2_fn 0x19b49  queue_sprite
// mm2_fn 0x19b7d  queue_sprite_type1
// mm2_fn 0x19bb1  queue_shadow
// mm2_fn 0x378c8  draw_car
// mm2_fn 0x37e71  lap counter (end of check_race_finished)
// mm2_fn 0x38042  draw_lap_time
// mm2_fn 0x3832b  find_finish_order (drawing)
// mm2_fn 0x3854c  queue_leader_mark
// mm2_fn 0x385f1  draw_places_4p
// mm2_fn 0x3876c  draw_places_3p
// mm2_fn 0x3916a  draw_score_lights
// mm2_fn 0x18dbd  add_wheel_smoke
// mm2_fn 0x3824b  update_wheel_smoke

use super::raster::Sprite;
use crate::sim::car::CarState;
use crate::sim::finish::ClockDigits;
use crate::sim::race::{Race, Show};
use crate::sim::track_code::TrackSprite;

/// Colour of a sprite that keeps its own (`sprite_car_colour`, `0x80d05`).
const PLAIN: u16 = 0xffff;
/// The colour added to each car's sprites (`0x373a4` and copies).
const CAR_COLOURS: [u16; 4] = [PLAIN, 1, 3, 2];
/// First vehicle shape, after the 65 common ones.
pub const FIRST_VEHICLE_SHAPE: u16 = 0x41;
/// In front of everything, whatever its colours.
const FRONT: u16 = 0x10;
/// The pictures of a puff of smoke are this plus its step, 1 to 4.
const SMOKE_SHAPE: u16 = 0x6b;

/// One entry of the direction table a vehicle draws from (`0x816a1`), indexed by `car_state`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facing {
    pub shape: u16,
    pub x: i16,
    pub y: i16,
    pub flags: u16,
}

impl Facing {
    /// The table of the vehicle that races on `track` (`vehicle_table`, `0x6024c`), from the
    /// player's own `_MM2_.EXE`.
    pub fn table(exe: &[u8], track: u16) -> Option<Vec<Facing>> {
        const VEHICLES: usize = 0x7144c;
        const POINTER_BASE: usize = 0x71200;
        const STATES: usize = 0x50;
        let entry = VEHICLES + track as usize * 16 + 12;
        let pointer = u32::from_le_bytes(exe.get(entry..entry + 4)?.try_into().ok()?) as usize;
        let from = pointer.checked_add(POINTER_BASE)?;
        let word = |b: &[u8], i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
        let table = exe.get(from..from + STATES * 8)?.chunks_exact(8);
        Some(
            table
                .map(|b| Facing { shape: word(b, 0), x: word(b, 1) as i16, y: word(b, 2) as i16, flags: word(b, 3) })
                .collect(),
        )
    }
}

/// What the panel of a time trial shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// `0x82b03`: laps of the time trial.
    pub laps: u16,
    /// `0x815fd` and `0x81603`: best race and best lap so far.
    pub best_race: ClockDigits,
    pub best_lap: ClockDigits,
}

impl Default for Record {
    fn default() -> Self {
        Record { laps: 3, best_race: [0; 6], best_lap: [0; 6] }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RaceQueue {
    /// The sprite list of this tick.
    pub list: Vec<Sprite>,
    pub record: Record,
    /// `0x82d1f`: the test drive of the editor, which shows no record.
    pub test_drive: bool,
    /// The vehicle's direction table.
    pub facings: Vec<Facing>,
    /// `0x810c7`: puffs of smoke (step, x, y), two for each of four places.
    pub puffs: [(u16, i16, i16); 8],
    /// `0x80d3d`, `0x80d3f`: the last car shape and flags. A car whose body is off the map leaves
    /// a shadow with the shape of the car before.
    pub last_car: (u16, u16),
    /// On some tracks only the start smokes, or a slide of 90 degrees and more.
    no_smoke: bool,
    /// `0x19fae`: the next tick shows the pause box.
    pub pause_box: bool,
    /// How many sprites of the track's own code are in the list.
    track_sprites: usize,
    /// The ends of the clock and the messages in the list, where the signs of a bonus race go.
    ends: [usize; 2],
}

/// The view a tick draws with.
#[derive(Clone, Copy)]
struct View {
    cam: (i16, i16),
    /// Map size, added once to positions left of or above the camera.
    map: (i16, i16),
    size: (i16, i16),
    small: bool,
}

impl View {
    /// With the camera the background was drawn with, or with the current one.
    fn of(race: &Race, current: bool) -> View {
        let Some((cam, map)) = &race.view else {
            return View { cam: (0, 0), map: (0, 0), size: (320, 224), small: false };
        };
        let cam = if current { cam } else { &race.draw_camera };
        View {
            cam: (cam.x, cam.y),
            map: (map.map_width, map.map_height),
            size: (map.view_width, map.view_height),
            small: map.small_scale,
        }
    }
}

/// `pos - cam`, or that plus the map size; `None` left of or above the picture.
fn on_map(pos: i16, cam: i16, map: i16) -> Option<i16> {
    let at = pos.wrapping_sub(cam);
    let at = if at < 0 { at.wrapping_add(map) } else { at };
    (at >= 0).then_some(at)
}

fn sprite(s: &TrackSprite, kind: u16) -> Sprite {
    Sprite { x: s.x as u16, y: s.y as u16, shape: s.shape, flags: s.layer, car: s.car, kind }
}

impl RaceQueue {
    /// The queue of a new race, with the direction table of its vehicle.
    pub fn new(facings: Vec<Facing>) -> Self {
        RaceQueue { facings, ..Default::default() }
    }

    /// The sprites of a bonus race: one sign after the clock, the others after the messages, the
    /// targets behind the car.
    pub fn bonus(&mut self, time_up: &[TrackSprite], signs: &[TrackSprite], targets: &[TrackSprite]) {
        let [clock, messages] = self.ends;
        self.list.splice(messages..messages, signs.iter().map(|s| sprite(s, 1)));
        self.list.splice(clock..clock, time_up.iter().map(|s| sprite(s, 1)));
        self.list.extend(targets.iter().map(|s| sprite(s, 1)));
    }

    fn push(&mut self, x: i16, y: i16, shape: u16, flags: u16, car: u16, kind: u16) {
        self.list.push(Sprite { x: x as u16, y: y as u16, shape, flags, car, kind });
    }

    /// `queue_sprite`: `x`, `y` is the middle.
    fn middle(&mut self, x: i16, y: i16, shape: u16, car: u16) {
        self.push(x, y, shape, FRONT, car, 0);
    }

    /// `queue_sprite_type1`: `x`, `y` is the upper left corner.
    fn corner(&mut self, x: i16, y: i16, shape: u16, flags: u16) {
        self.push(x, y, shape, flags, PLAIN, 1);
    }

    /// One step of the tick, called by [`Race`] at the place where the original draws.
    pub fn show(&mut self, race: &Race, step: Show) {
        let view = View::of(race, false);
        let (width, height) = view.size;
        match step {
            Show::EarlyWin => {
                self.list.clear();
                self.track_sprites = 0;
                if std::mem::take(&mut self.pause_box) {
                    let up = if race.time_trial { 0x20 } else { 0 };
                    self.corner((width - 0x30) / 2 + 0x80, height / 2 + 0x58 - up, 0x1f, FRONT);
                }
                self.early_win(race.finish.early_win, width, height);
            }
            Show::Scores => self.scores(race, width, height),
            Show::Places if race.team_mode => {}
            Show::Places if race.car_count == 4 => self.places_4p(race, width, height),
            Show::Places => self.places_3p(race),
            Show::Laps => {
                let two = race.car_count == 2 || race.against_cpu;
                self.laps(race.cars[0].laps_left as u16, two, race.race_frame, width);
            }
            Show::FinishMarks => {
                if !race.time_trial {
                    self.finish_marks(race, &View::of(race, true));
                }
            }
            Show::LapTime => {
                if race.finish.shown_for != 0 && !race.time_trial {
                    let (x, y) = self.time(&race.finish.shown, 0x17c, 0xce, width, height);
                    self.middle(x + 0x14, y - 6, 0x1e, PLAIN);
                }
            }
            Show::Clock => {
                let (x, y) = self.time(&race.finish.clock, 0x17c, 0x96, width, height);
                self.middle(x + 0x10, y - 6, 0x1d, PLAIN);
                self.ends = [self.list.len(); 2];
            }
            Show::Messages => {
                self.list.extend(race.round_sprites.iter().map(|s| sprite(s, 1)));
                self.ends[1] = self.list.len();
            }
            Show::Launch => {
                for (car, charge) in race.cars.iter().zip(race.launch_charge) {
                    if charge as i16 > 0x32 {
                        self.add_smoke(car.direction, car.x, car.y);
                    }
                }
            }
            Show::TrackObjects => {
                // 0x40570, 0x3ab7a: called by the code of these tracks.
                self.no_smoke |= match race.track {
                    0 | 7 | 14 | 40 | 45 | 46 => true,
                    42 => race.start_freeze == 0,
                    54 => matches!(race.track_code.weather, 2 | 3), // a kit course with wind or rain
                    _ => false,
                };
                let new = race.track_code.sprites.get(self.track_sprites..).unwrap_or_default();
                // 0x3f727: only the leaves in the wind are placed by their middle.
                let windy = race.track == 7 || race.track == 54 && race.track_code.weather == 2;
                let leaf = |shape| windy && (0x79..0x80).contains(&shape);
                self.list.extend(new.iter().map(|s| sprite(s, !leaf(s.shape) as u16)));
                self.track_sprites = race.track_code.sprites.len();
            }
            Show::Car(c) => {
                let car = &race.cars[c];
                let hidden = car.state < 0x20 && race.start_freeze != 0 && race.race_frame & 8 == 0;
                if !hidden {
                    let shake = match view.small {
                        true => (0, 0),
                        false => crate::sim::camera::car_shake(race.track, car.speed, race.race_frame),
                    };
                    let ghost = c == 2 && race.time_trial;
                    let round_over = race.round.round_over != 0;
                    self.car(car, shake, CAR_COLOURS[c], ghost, round_over, &View::of(race, true));
                }
            }
            Show::Skid { car, braking } => {
                self.skid(&car, braking, (race.car_count, race.track, race.race_frame));
            }
            Show::Smoke => {
                if (race.start_freeze != 0 || (race.car_count != 4 && !self.no_smoke)) && !view.small {
                    self.smoke(&race.cars, race.race_frame, &view);
                }
            }
        }
    }

    /// `0x36e31`: only the panel, over the growing picture of the start.
    pub fn panel(&mut self, race: &Race) {
        self.list.clear();
        let steps: &[Show] = match race.car_count {
            1 if race.against_cpu => &[Show::Scores, Show::Laps, Show::FinishMarks],
            1 => &[Show::Scores, Show::Laps, Show::FinishMarks, Show::LapTime, Show::Clock],
            2 => &[Show::Scores, Show::Laps],
            _ => &[Show::Scores, Show::Places],
        };
        for &step in steps {
            self.show(race, step);
        }
    }

    /// `0x1402c`: comes up from below the picture.
    pub fn early_win(&mut self, step: u16, width: i16, height: i16) {
        if step != 0 {
            let y = (height + 0x7e).wrapping_sub(step.wrapping_mul(2) as i16);
            self.corner(width / 2 + 0x54, y.max(height / 2 + 0x94), 0, FRONT);
        }
    }

    /// `0x3916a`.
    fn scores(&mut self, race: &Race, width: i16, height: i16) {
        let blink = race.race_frame & 6 != 0;
        match race.car_count {
            _ if race.team_mode => self.lights_2p(race, blink),
            _ if race.time_trial && self.test_drive => {}
            _ if race.time_trial => {
                let (shape, time) = match self.record.laps {
                    1 => (4, self.record.best_lap),
                    _ => (3, self.record.best_race),
                };
                self.corner(0x8c, height + 0x60, shape, FRONT);
                self.time(&time, 0x8c, 0x14a, width, height);
            }
            1 => {
                // 0x39b30, the lines from 0x790e8.
                for (c, shape, car) in [(0, 0x1b, PLAIN), (1, 0x1a, PLAIN), (2, 0x1b, 3), (3, 0x1b, 2)] {
                    let y = 0x96 + 9 * race.finish.places[c] as i16;
                    self.middle(0x98, y, shape, car);
                }
            }
            2 => self.lights_2p(race, blink),
            3 => self.lights_3p(race, blink),
            _ => self.lights_4p(race, blink, width, height),
        }
    }

    /// `0x39857`: eight lights shared by the two sides. The one about to change hands blinks.
    fn lights_2p(&mut self, race: &Race, blink: bool) {
        let round = &race.round;
        let mut first = round.team_score as i16;
        if round.round_over != 0 && (race.cars[0].laps_left != 0 || round.playoff != 0) && blink {
            first += if matches!(round.round_winner, 0 | 2) { 1 } else { -1 };
        }
        for i in 0..first.max(0) + (8 - first).max(0) {
            let shape = if i < first { 0x21 } else { 0x20 };
            self.middle(0x94, 0x94 + 10 * i, shape, PLAIN);
        }
    }

    /// `0x3961d`: a column of lights for each player.
    fn lights_3p(&mut self, race: &Race, blink: bool) {
        let round = &race.round;
        for (c, (x, shape, car)) in [(0x9a, 0x21, PLAIN), (0xa8, 0x20, PLAIN), (0xb6, 0x21, 3)].into_iter().enumerate() {
            let number = c as u16 + 1;
            let mut score = round.player_scores[c] as i16;
            if blink && round.round_rank == number {
                score -= 1;
            } else if blink && round.round_first_out == number {
                score += 1;
            }
            for i in 0..8 - score {
                self.middle(x - 8, 0x92 + 8 * (score + i), shape, car);
            }
        }
        for x in [0x92, 0xa0, 0xae] {
            self.middle(x, 0xae, 3, 3);
        }
    }

    /// `0x391ac`: lights in the four corners, two points each.
    fn lights_4p(&mut self, race: &Race, blink: bool, width: i16, height: i16) {
        let round = &race.round;
        let (right, down) = (width - 0x140 + 0x1a8, height - 0xe0);
        let columns =
            [(0x9a, 0xc2, 5, PLAIN), (right, 0xc2, 4, PLAIN), (0x9a, down + 0x14c, 4, 3), (right, down + 0x14c, 5, 2)];
        for (c, (x, mut y, shape, car)) in columns.into_iter().enumerate() {
            let number = c as u16 + 1;
            let mut score = round.player_scores[c] as i16;
            if blink {
                if round.round_rank == number || round.round_rank == number + 4 {
                    score += 2;
                } else if round.round_first_out == number {
                    score -= 2;
                } else if round.round_second_out == number {
                    score -= 1;
                } else if round.round_out_order == number && score != 0xb {
                    score += 1;
                }
            }
            let mut left = score.min(0xc);
            while left > 0 {
                match left {
                    1 => self.middle(x, y + 4, shape + 0x1c, car),
                    _ => self.middle(x, y, shape, car),
                }
                left -= 2;
                y -= 10;
            }
        }
        for y in [0xae, down + 0x138] {
            self.middle(0x9a, y, 3, PLAIN);
            self.middle(right, y, 3, PLAIN);
        }
    }

    /// `0x385f1`: 4th, 3rd, 2nd and winner, each at its car's corner (`0x7c944`).
    fn places_4p(&mut self, race: &Race, width: i16, height: i16) {
        let round = &race.round;
        let winner = if round.round_rank >= 5 { round.round_rank - 4 } else { round.round_rank };
        let places = [round.round_first_out, round.round_second_out, round.round_out_order, winner];
        for (car, shape) in places.into_iter().take_while(|&car| car != 0).zip([9, 8, 7, 6]) {
            let x = if car % 2 == 1 { 0xa2 } else { width - 0x140 + 0x196 };
            let y = if car <= 2 { 0xb6 } else { height - 0xe0 + 0x144 };
            self.middle(x + 8, y, shape, PLAIN);
        }
    }

    /// `0x3876c`: under the three columns (`0x7c938`).
    fn places_3p(&mut self, race: &Race) {
        let (last, winner) = (race.round.round_first_out, race.round.round_rank);
        let mut place = |car: u16, shape| self.middle(0x95 + 14 * (car as i16 - 1), 0xd6, shape, PLAIN);
        if last == 0 {
            return;
        }
        place(last, 8);
        if winner != 0 {
            let second = (1..3).find(|&car| car != winner && car != last).unwrap_or(3);
            place(second, 7);
            place(winner, 6);
        }
    }

    /// `0x37e71`: the number blinks in the last lap.
    fn laps(&mut self, laps_left: u16, two_sides: bool, race_frame: u32, width: i16) {
        let y = if two_sides { 0x96 } else { 0xa8 };
        self.middle(width + 0x4c, y + 4, 0x1c, PLAIN);
        if laps_left > 1 || race_frame & 0x10 == 0 {
            self.middle(width + 0x44, y + 0x12, laps_left.wrapping_add(5), PLAIN);
        }
    }

    /// `0x38042`: a time, hundredths cut to even numbers. Returns its place.
    fn time(&mut self, digits: &ClockDigits, x: i16, y: i16, width: i16, height: i16) -> (i16, i16) {
        let x = if x >= 0x12c { x - 0x140 + width } else { x };
        let y = if y >= 0x12c { y - 0xe0 + height } else { y };
        let [d0, d1, d2, d3, d4, _] = digits.map(u16::from);
        self.middle(x + 8, y + 8, d0 + 5, PLAIN);
        self.middle(x + 0x1c, y + 8, d1 + 5, PLAIN);
        self.middle(x + 0x28, y + 8, d2 + 5, PLAIN);
        self.middle(x + 0x30, y + 5, d3 + 0x10, PLAIN);
        self.middle(x + 0x37, y + 5, (d4 + 0x10) & 0xfe, PLAIN);
        self.middle(x + 0x10, y + 0xa, 0xf, PLAIN);
        (x, y)
    }

    /// `0x3832b`: the places of the cars that are home, at the left and over the cars.
    fn finish_marks(&mut self, race: &Race, view: &View) {
        for (n, &number) in race.finish.order.iter().enumerate().take_while(|&(_, &number)| number != 0) {
            let shape = 6 + n as u16;
            self.middle(0xaa, 0x94 + 0x12 * n as i16, shape, PLAIN);
            if view.small {
                continue;
            }
            let car = &race.cars[if (1..=3).contains(&number) { number as usize - 1 } else { 3 }];
            let x = on_map(car.x.wrapping_add(0xa6), view.cam.0, view.map.0);
            let y = on_map(car.y.wrapping_add(0x90), view.cam.1, view.map.1);
            if let (Some(x), Some(y @ ..=0x18f)) = (x, y) {
                self.middle(x, y, shape, PLAIN);
            }
        }
    }

    /// `0x378c8`: a car over its shadow. Of the car that repeats a recorded time trial only the
    /// shadow is drawn.
    fn car(&mut self, car: &CarState, shake: (i16, i16), colour: u16, ghost: bool, round_over: bool, view: &View) {
        let (x, y) = (car.x.wrapping_add(shake.0), car.y.wrapping_add(shake.1));
        let half = ((car.height as u16) >> 1) as i16;
        let (lead, mask) = if view.small { (0x78, !1) } else { (0x80, !0) };
        let place = |x: i16, y: i16, mask: i16| {
            let scaled = |v: i16| if view.small { (v >> 1) + 0x3c } else { v };
            let x = scaled(on_map(x, view.cam.0 & mask, view.map.0)?);
            let y = scaled(on_map(y, view.cam.1 & mask, view.map.1)?);
            (y < 0x190).then_some((x, y))
        };
        let up = |v: i16| v.wrapping_add(lead).wrapping_sub(half);
        let body = place(up(x), up(y), mask);
        if body.is_some() {
            let facing = self.facings.get(car.state as usize).copied().unwrap_or_default();
            let flags = facing.flags | if round_over { FRONT } else { 0 };
            self.last_car = (facing.shape + FIRST_VEHICLE_SHAPE, flags);
        }
        let (shape, flags) = self.last_car;
        let height = if ghost { 1 } else { car.height };
        let away = height.wrapping_sub(((height as u16) >> 2) as i16);
        let down = |v: i16| v.wrapping_add(0x84).wrapping_add(away);
        if height != 0 && car.state < 0x20 {
            if let Some((x, y)) = place(down(x), down(y), !0) {
                self.push(x, y, shape, flags, colour, 2);
            }
        }
        if let (Some((x, y)), false) = (body, ghost) {
            let facing = self.facings.get(car.state as usize).copied().unwrap_or_default();
            self.push(x.wrapping_add(facing.x), y.wrapping_add(facing.y), shape, flags, colour, 1);
        }
    }

    /// `0x165a0`: does a sliding or braking car smoke? `car` is as in that moment: after the slide
    /// angle changed, before the car turned and moved.
    pub fn skid(&mut self, car: &CarState, braking: bool, (num_players, track, race_frame): (u16, u16, u32)) {
        // 0x8166d, 0x8166f
        let limits = if self.no_smoke { (0xff00, 0x100) } else { (0xffb0, 0x50) };
        let gap = (car.direction << 5).wrapping_sub(car.travel_angle) & 0x3ff;
        let backwards = gap > 0x160 && gap < 0x2a0;
        let slide = car.slide_angle.wrapping_sub(car.travel_angle);
        let slides = num_players != 4
            && slide < limits.0
            && slide >= limits.1
            && car.height == 0
            && race_frame & 1 == 0;
        if (braking && !backwards) || track == 0xf || slides {
            self.add_smoke(car.state, car.x, car.y);
        }
    }

    /// `0x18dbd`: two puffs at the back wheels, if one of the four places is free.
    pub fn add_smoke(&mut self, direction: u16, x: i16, y: i16) {
        if let Some(pair) = self.puffs.chunks_exact_mut(2).find(|pair| pair[0].0 == 0) {
            let at = (direction & 0x1f) as usize * 4;
            let [x1, y1, x2, y2] = std::array::from_fn(|i| crate::sim::car_update::WHEEL_SMOKE_OFFSETS[at + i]);
            pair[0] = (1, x.wrapping_add(x1), y.wrapping_add(y1));
            pair[1] = (1, x.wrapping_add(x2), y.wrapping_add(y2));
        }
    }

    /// `0x3824b`: a puff changes on every odd frame, and none shows while a car is in the air.
    fn smoke(&mut self, cars: &[CarState; 4], race_frame: u32, view: &View) {
        let flying = cars.iter().fold(0i16, |sum, car| sum.wrapping_add(car.height)) != 0;
        for i in 0..self.puffs.len() {
            let (step, x, y) = self.puffs[i];
            if step == 0 {
                continue;
            }
            let step = (step + (race_frame & 1) as u16) % 5;
            self.puffs[i].0 = step;
            let x = x.wrapping_add(0x80).wrapping_sub(view.cam.0);
            let y = y.wrapping_add(0x80).wrapping_sub(view.cam.1);
            if step != 0 && !flying && x >= 0 && (0..0x190).contains(&y) {
                self.corner(x, y, SMOKE_SHAPE + step, 0);
            }
        }
    }
}
