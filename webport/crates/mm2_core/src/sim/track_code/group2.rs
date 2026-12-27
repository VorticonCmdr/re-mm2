//! Pinball 1 (track 2) and the pool tables (18, 20, 21): pockets that catch cars, rolling balls and
//! cues that hit them.

use super::{Ctx, MapPatch, TrackSprite};
use crate::sim::car::CarState;
use crate::sim::race::SfxEvent;
use crate::sim::MAX_CARS;

const SURFACE_POCKET: u8 = 0x38;
/// `car_state` of a car that is held in the pocket.
const HELD: u16 = 0x26;
const FALLING: u16 = 0x2a;
const LEFT_BEHIND: u16 = 0x34;
const OUT: u16 = 0x49;

// track_vars of the first ball, the first cue or second ball, and the second cue.
const BALL_X: usize = 4;
const BALL_Y: usize = 5;
const BALL_STEP: usize = 6;
const BALL_TICKS: usize = 7;
/// Pool table 1: 0 = still, 1 = rolling down, 2 = rolling up. Pool table 4: 1 = rolling up.
const BALL_MODE: usize = 8;
const CUE_1: usize = 9;
const CUE_1_LAYER: usize = 12;
const BALL_2_UP: usize = 13;
const CUE_2: usize = 14;

/// `cue_motion_table` (`0x7ce48`).
#[rustfmt::skip]
const CUE_MOTION: [i16; 64] = [
    1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0,
    -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -3, -3, -4, -4, -4, -4,
    -3, -3, -3, -3, -2, -2, -2, -2, -1, -1, -1, -1, 0, 0, 0, 0,
];
/// `ball_motion_table` (`0x7cec8`).
#[rustfmt::skip]
const BALL_MOTION: [u16; 64] = [
    6, 6, 6, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    4, 4, 4, 3, 3, 3, 2, 2, 2, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

// ── pockets ──────────────────────────────────────────────────────────────────────────────────

/// The numbers in which the four copies of the pocket code differ.
struct Pocket {
    /// Ticks a car is held.
    wait: u16,
    /// With more players the other waiting times move halfway towards this.
    second_wait: u16,
    exit: (i16, i16),
    direction: u16,
    /// State of car 1 in and after the pocket in a race for one player.
    state_car_1: u16,
    travel: u16,
    progress: u16,
    /// `car_progress` of car 1 while it waits, with more players. Pool table 3 has a different
    /// number here.
    progress_car_1: u16,
    /// Pinball 1 only: the car also starts 10 above the ground.
    lifts: bool,
    /// The timer (car, value) that throws out each car. Original slip in pinball 1: cars 2 and 4
    /// look at the timer of car 1.
    throw_when: [(usize, u16); MAX_CARS],
    /// Original slip: for this car the test of `round_first_out` with three players lacks its
    /// `or ax, ax`, so it always counts as the first one out.
    always_first_out: usize,
    /// Where the winner of the round is put, and the progress of winner and losers.
    winner: (i16, i16),
    winner_progress: u16,
    loser_progress: u16,
    /// Track segment all cars get after the round: x, y, x, y.
    segment: [u16; 4],
}

const OWN_TIMER: [(usize, u16); MAX_CARS] = [(0, 1), (1, 1), (2, 1), (3, 1)];

const PINBALL1: Pocket = Pocket {
    wait: 0x64,
    second_wait: 0x8c,
    exit: (0x302, 0x998),
    direction: 2,
    state_car_1: 8,
    travel: 0x40,
    progress: 0xa8,
    progress_car_1: 0xa8,
    lifts: true,
    throw_when: [(0, 1), (0, 2), (2, 1), (0, 4)],
    always_first_out: 1,
    winner: (0x1b8, 0x9ac),
    winner_progress: 0x4a1,
    loser_progress: 0x4a0,
    segment: [0x170, 0x980, 0x208, 0x980],
};

const POOLTAB1: Pocket = Pocket {
    wait: 0x64,
    second_wait: 0x8c,
    exit: (0xd6, 0x4f2),
    direction: 8,
    state_car_1: 8,
    travel: 0x100,
    progress: 0x273,
    progress_car_1: 0x273,
    lifts: false,
    throw_when: OWN_TIMER,
    always_first_out: 0,
    winner: (0xe0, 0x8f2),
    winner_progress: 0x572,
    loser_progress: 0x671,
    segment: [0x128, 0x878, 0x190, 0x8e0],
};

const POOLTAB3: Pocket = Pocket {
    wait: 0x82,
    second_wait: 0xc8,
    exit: (0x608, 0x714),
    direction: 0x18,
    state_car_1: 0x18,
    travel: 0x300,
    progress: 0x620,
    progress_car_1: 0x633,
    lifts: false,
    throw_when: OWN_TIMER,
    always_first_out: 0,
    winner: (0x5fa, 0xfa),
    winner_progress: 0x11f,
    loser_progress: 0x11e,
    segment: [0x578, 0x124, 0x5c8, 0x174],
};

const POOLTAB4: Pocket = Pocket {
    wait: 0x5a,
    second_wait: 0x8c,
    exit: (0xf6, 0x464),
    direction: 4,
    state_car_1: 4,
    travel: 0x80,
    progress: 0x11f,
    progress_car_1: 0x11f,
    lifts: false,
    throw_when: OWN_TIMER,
    always_first_out: 0,
    winner: (0xf6, 0xfa),
    winner_progress: 0x71e,
    loser_progress: 0x71d,
    segment: [0x138, 0x1b0, 0x190, 0x158],
};

/// `track_pinball1_hole` (`0x3e9d4`).
pub fn pinball1_hole(c: &mut Ctx) {
    pocket(c, &PINBALL1);
}

/// `track_pooltab1_pockets` (`0x3ab8d`).
pub fn pooltab1_pockets(c: &mut Ctx) {
    draw_ball_shadow(c, BALL_X);
    pocket(c, &POOLTAB1);
}

/// `track_pooltab3_pockets` (`0x3b9e1`).
pub fn pooltab3_pockets(c: &mut Ctx) {
    pocket(c, &POOLTAB3);
}

/// `track_pooltab4_pockets` (`0x3c50b`).
pub fn pooltab4_pockets(c: &mut Ctx) {
    draw_ball_shadow(c, BALL_X);
    draw_ball_shadow(c, CUE_1);
    pocket(c, &POOLTAB4);
}

fn pocket(c: &mut Ctx, p: &Pocket) {
    if c.round.round_over != 0 {
        return;
    }
    // 0x3b6c9
    for (car, timer) in c.cars.iter().zip(&mut c.state.pocket_timers) {
        if car.surface == SURFACE_POCKET && *timer == 0 {
            *timer = p.wait;
        }
    }
    if c.num_players == 1 {
        pocket_one_player(c, p);
        return;
    }
    // 0x3b730
    for timer in &mut c.state.pocket_timers {
        if *timer != 0 {
            *timer -= 1;
            c.round.left_behind_pause = 1;
        }
    }
    if c.state.pocket_busy {
        throw_cars_out(c, p);
        return;
    }
    // 0x3b7a1
    for (car, timer) in c.cars.iter_mut().zip(c.state.pocket_timers) {
        if timer != 0 && car.state == 0x2b {
            car.state = FALLING;
        }
    }
    if c.state.pocket_timers.contains(&1) {
        end_first_wait(c, p);
        match c.num_players {
            2 => decide_two_players(c, p),
            3 => decide_three_players(c, p),
            _ => decide_four_players(c, p),
        }
    }
}

/// What all copies do to send a car off, apart from its state, timer and progress.
fn launch(car: &mut CarState, p: &Pocket) {
    car.vertical_speed = 0xa;
    if p.lifts {
        car.height = 0xa;
    }
    car.travel_angle = p.travel;
    car.speed = 0x180;
    car.direction = p.direction;
}

/// `0x3e9fa..0x3ec7d` and its copies. Cars 2 to 4 move to the exit as soon as their timer starts;
/// car 1 is first seen falling.
fn pocket_one_player(c: &mut Ctx, p: &Pocket) {
    let timers = &mut c.state.pocket_timers;
    timers[0] = timers[0].saturating_sub(1);
    let falls_in = |car: &CarState| car.surface == SURFACE_POCKET && car.state == FALLING;
    for i in 1..MAX_CARS {
        let car = &mut c.cars[i];
        if timers[i] == 0 && !falls_in(car) {
            continue;
        }
        (car.x, car.y) = p.exit;
        car.state = HELD;
        car.speed = 0;
        timers[i] = timers[i].wrapping_sub(1);
        if timers[i] == 0 {
            car.state = p.direction;
            car.progress = p.progress;
            launch(car, p);
        }
    }
    let car = &mut c.cars[0];
    if c.state.pocket_busy || falls_in(car) {
        c.state.pocket_busy = true;
        (car.x, car.y) = p.exit;
        car.state = p.state_car_1;
        car.speed = 0;
        // Here the original also clears the controls; they are read anew before the next use.
        if timers[0] == 0 {
            car.progress = p.progress;
            launch(car, p);
            c.state.pocket_busy = false;
        }
    }
}

/// `eject_first_pocket_car` (`0x3b869`): cars outside the pocket are left behind.
fn end_first_wait(c: &mut Ctx, p: &Pocket) {
    c.state.pocket_busy = true;
    for (car, timer) in c.cars.iter_mut().zip(&mut c.state.pocket_timers) {
        if *timer != 0 {
            *timer = timer.wrapping_add(p.second_wait) >> 1;
        } else if (car.state as i16) < 0x21 {
            car.state = LEFT_BEHIND;
        }
    }
}

/// `0x3f32c..0x3f55d` and its copies.
fn throw_cars_out(c: &mut Ctx, p: &Pocket) {
    let timers = &mut c.state.pocket_timers;
    for (i, (which, value)) in p.throw_when.into_iter().enumerate() {
        if timers[which] == value {
            launch(&mut c.cars[i], p);
            c.cars[i].state = p.direction;
            timers[i] = 0;
        }
    }
    c.state.pocket_busy = false;
    for (i, car) in c.cars.iter_mut().enumerate() {
        if timers[i] != 0 {
            car.progress = if i == 0 { p.progress_car_1 } else { p.progress };
            (car.x, car.y) = p.exit;
            car.state = HELD;
            car.speed = 0;
            c.state.pocket_busy = true;
        }
    }
}

/// `0x3f244` and its copies.
fn decide_two_players(c: &mut Ctx, p: &Pocket) {
    let winner = if c.cars[1].state == LEFT_BEHIND {
        0
    } else if c.cars[0].state == LEFT_BEHIND {
        1
    } else {
        return;
    };
    end_round(c, p, winner, 2);
}

/// `0x3efe2` and its copies.
fn decide_three_players(c: &mut Ctx, p: &Pocket) {
    for i in 0..3 {
        if c.cars[i].state != LEFT_BEHIND {
            continue;
        }
        let first = c.round.round_first_out;
        if first == 0 || i == p.always_first_out {
            c.round.round_first_out = i as u16 + 1;
            c.cars[i].state = OUT;
            continue;
        }
        let winner = match (i, first) {
            (0, 2) | (1, 1) => 2,
            (0, _) | (2, 1) => 1,
            _ => 0,
        };
        c.round.round_rank = winner as u16 + 1;
        end_round(c, p, winner, MAX_CARS);
        return;
    }
}

/// `0x3ece8` and its copies.
fn decide_four_players(c: &mut Ctx, p: &Pocket) {
    for i in 0..MAX_CARS {
        if c.cars[i].state != LEFT_BEHIND {
            continue;
        }
        let number = i as u16 + 1;
        c.cars[i].state = OUT;
        if c.round.round_first_out == 0 {
            c.round.round_first_out = number;
        } else if c.round.round_second_out == 0 {
            c.round.round_second_out = number;
        } else {
            c.round.round_out_order = number;
            // The first other car not yet out; the last candidate is not checked.
            let out = [c.round.round_first_out, c.round.round_second_out];
            let mut others = (1..=4).filter(|&n| n != number);
            let last = if number == 4 { 3 } else { 4 };
            let winner = others.find(|n| !out.contains(n)).unwrap_or(last);
            c.round.round_rank = winner;
            end_round(c, p, winner as usize - 1, MAX_CARS);
            return;
        }
    }
}

/// The end of a decided round (`0x3f024`, `0x3f0ab`, `0x3f171`…), with `place_cars_after_pocket_win`
/// (`0x3b92b`). With two players the unused cars stay as they are.
fn end_round(c: &mut Ctx, p: &Pocket, winner: usize, cars: usize) {
    c.round.round_over = 1;
    c.round.round_winner = winner as u16;
    for (i, car) in c.cars.iter_mut().enumerate().take(cars) {
        if i == winner {
            (car.x, car.y) = p.winner;
            (car.direction, car.state) = (1, 1);
            car.progress = p.winner_progress;
        } else {
            // The original writes the state into the direction as well.
            (car.direction, car.state) = (LEFT_BEHIND, LEFT_BEHIND);
            car.progress = p.loser_progress;
        }
    }
    let [ax, ay, bx, by] = p.segment.map(u32::from);
    for car in c.cars.iter_mut() {
        car.surface = 0;
        car.seg_a = ax | ay << 16;
        car.seg_b = bx | by << 16;
    }
    c.state.pocket_timers = [0; MAX_CARS];
    c.state.pocket_busy = false;
}

// ── balls and cues ───────────────────────────────────────────────────────────────────────────

/// `track_pooltab1_ball_and_cue` (`0x3f7a5`).
pub fn pooltab1_ball_and_cue(c: &mut Ctx) {
    let v = &mut c.state.vars;
    if v[BALL_MODE] != 0 {
        v[BALL_TICKS] = v[BALL_TICKS].wrapping_add(1);
        let mut step = v[BALL_STEP];
        if v[BALL_TICKS] & 7 == 0 {
            step = step.wrapping_add(1);
        }
        if v[BALL_TICKS] & 7 == 0 && step == 0x3f {
            v[BALL_MODE] = 0;
        } else {
            v[BALL_STEP] = step;
            let by = BALL_MOTION[step as usize & 0x3f];
            v[BALL_Y] = match v[BALL_MODE] {
                1 => v[BALL_Y].wrapping_add(by),
                _ => v[BALL_Y].wrapping_sub(by),
            };
        }
    }
    let rolls = v[BALL_MODE] != 0;
    if let Some((x, y)) = on_screen(c, BALL_X, 0) {
        let turn = if rolls { (c.race_frame as u16 & 3) >> 1 } else { 0 };
        draw(c, x, y, 0x71 + turn, 0x10);
    }
    draw_and_move_cue_1(c);

    // Cars at three places of the track set the cue; at two more they start the ball. The
    // computer cars count only if there is more than one player.
    let more = c.num_players != 1;
    let at = |c: &Ctx, place: u16, others: usize| {
        c.cars[0].progress == place || more && c.cars[1..=others].iter().any(|car| car.progress == place)
    };
    if at(c, 0x572, 3) {
        c.state.vars[CUE_1 + 1..=CUE_1_LAYER].copy_from_slice(&[0x7fc, 0, 0]);
    }
    if at(c, 0x218, 3) {
        c.state.vars[CUE_1 + 1..=CUE_1_LAYER].copy_from_slice(&[0x12, 0, 2]);
    }
    // The original leaves out car 4 here.
    if c.state.vars[BALL_MODE] != 1 && at(c, 0x438, 2) && (c.state.vars[BALL_Y] as i16) < 0x3e8 {
        c.events.push(SfxEvent::PlaySfx(0x60));
        c.state.vars[BALL_Y..=BALL_MODE].copy_from_slice(&[0x1c8, 0, 0, 1]);
        patch_tiles(c, 6142, [144, 154, 145, 155]);
        patch_tiles(c, 6094, [0; 4]);
    }
    let v = &c.state.vars;
    let starts = c.cars[0].progress == 0x86 || at(c, 0x85, 3);
    if v[BALL_MODE] != 2 && starts && v[BALL_Y] as i16 > 0x3e8 {
        c.events.push(SfxEvent::PlaySfx(0x60));
        c.state.vars[BALL_STEP..=BALL_MODE].copy_from_slice(&[0, 0, 2]);
        patch_tiles(c, 6142, [0; 4]);
        patch_tiles(c, 6094, [144, 154, 145, 155]);
    }

    hit_cars_with_cue(c, CUE_1);
    if c.state.vars[BALL_MODE] != 0 {
        hit_cars_with_ball(c, BALL_X);
    }
}

/// `track_pooltab3_cues` (`0x400a7`).
pub fn pooltab3_cues(c: &mut Ctx) {
    draw_and_move_cue_1(c);
    hit_cars_with_cue(c, CUE_1);
    hit_cars_with_cue(c, CUE_2);
    draw_and_move_cue(c, CUE_2, 0x10);
}

/// `track_pooltab4_balls` (`0x401a3`).
pub fn pooltab4_balls(c: &mut Ctx) {
    for (y, up, bottom) in [(BALL_Y, BALL_MODE, 0x4b0), (CUE_1 + 1, BALL_2_UP, 0x4b2)] {
        let v = &mut c.state.vars;
        if v[up] != 0 {
            v[y] = v[y].wrapping_sub(2);
            if v[y] == 0x1a0 {
                v[up] = 0;
            }
        } else {
            v[y] = v[y].wrapping_add(2);
            if v[y] == bottom {
                v[up] = 1;
            }
        }
    }
    // The second ball has the colours of car 1 (`0x402ef`).
    for (at, car) in [(BALL_X, 0xffff), (CUE_1, 0)] {
        if let Some((x, y)) = on_screen(c, at, 0) {
            if y > 0x3c {
                c.state.sprites.push(TrackSprite { x, y, shape: 0x70, layer: 0x10, car });
            }
        }
    }
    hit_cars_with_ball(c, BALL_X);
    hit_cars_with_ball(c, CUE_1);
}

/// `apply_tile_patch` (`0x3a88b`) for a square of 2 x 2 tiles in a map 80 tiles high. The original
/// writes only the low byte; the high byte of these tiles is 0.
fn patch_tiles(c: &mut Ctx, first: u32, tiles: [u16; 4]) {
    for (at, tile) in [0, 1, 80, 81].into_iter().zip(tiles) {
        c.state.patches.push(MapPatch::Picture { offset: (first + at) * 2 - 4, tile });
    }
}

/// `draw_and_move_cue_1` (`0x40129`).
fn draw_and_move_cue_1(c: &mut Ctx) {
    let layer = c.state.vars[CUE_1_LAYER] | 0x10;
    draw_and_move_cue(c, CUE_1, layer);
}

/// `0x400b6..0x40128`. `at`: x, y and step of the cue.
fn draw_and_move_cue(c: &mut Ctx, at: usize, layer: u16) {
    if let Some((cam, map)) = c.view {
        let x = wrapped(c.state.vars[at] as i16, cam.x, map.map_width);
        // The original has no wrap for y here.
        let y = (c.state.vars[at + 1] as i16).wrapping_sub(cam.y);
        if x >= 0 && (-0x64..0x178).contains(&y) && x < 0x1c0 {
            draw(c, x, y, 0x74, layer);
        }
    }
    let v = &mut c.state.vars;
    v[at + 2] = v[at + 2].wrapping_add(1) & 0x3f;
    v[at + 1] = v[at + 1].wrapping_add_signed(CUE_MOTION[v[at + 2] as usize]);
}

/// `draw_pool_ball_shadow` (`0x3b81a`).
fn draw_ball_shadow(c: &mut Ctx, at: usize) {
    if let Some((x, y)) = on_screen(c, at, 8) {
        draw(c, x, y, 0x73, 0x10);
    }
}

fn wrapped(pos: i16, cam: i16, size: i16) -> i16 {
    let at = pos.wrapping_sub(cam);
    if at < 0 { at.wrapping_add(size) } else { at }
}

/// Screen position of the ball at `at`, if it can be seen.
fn on_screen(c: &Ctx, at: usize, shift: i16) -> Option<(i16, i16)> {
    let (cam, map) = c.view?;
    let x = wrapped((c.state.vars[at] as i16).wrapping_add(shift), cam.x, map.map_width);
    let y = wrapped((c.state.vars[at + 1] as i16).wrapping_add(shift), cam.y, map.map_height);
    ((0..0x1c0).contains(&x) && (0..0x178).contains(&y)).then_some((x, y))
}

fn draw(c: &mut Ctx, x: i16, y: i16, shape: u16, layer: u16) {
    c.state.sprites.push(TrackSprite { x, y, shape, layer, car: 0xffff });
}

/// Distance from the car to the ball or cue at `at`, as the original's unsigned words.
fn distance(c: &Ctx, car: usize, at: usize) -> (u16, u16) {
    let from = |v: u16, pos: i16| v.wrapping_sub((pos as u16).wrapping_add(0x80));
    (from(c.state.vars[at], c.cars[car].x), from(c.state.vars[at + 1], c.cars[car].y))
}

/// The common start of `play_cue_hit_sound` and `play_ball_hit_sound`: at most one in 10 ticks.
fn hit_sound_due(c: &mut Ctx) -> bool {
    let frame = c.race_frame as u16;
    let due = frame.wrapping_sub(c.state.sound) as i16 > 0xa;
    if due {
        c.state.sound = frame;
    }
    due
}

/// `hit_cars_with_cue_1`, `_2` (`0x3fbb3`, `0x3fdfa`) with `hit_car_with_cue_1`, `_2` (`0x3fcdc`,
/// `0x3ff23`). Cars not in the race are tested too.
fn hit_cars_with_cue(c: &mut Ctx, at: usize) {
    for i in 0..MAX_CARS {
        let (dx, dy) = distance(c, i, at);
        if (0x10..0xfffc).contains(&dx) || (0x18..0xff48).contains(&dy) {
            continue;
        }
        let car = &mut c.cars[i];
        car.travel_angle = car.travel_angle.wrapping_add(0x200) & 0x3ff;
        car.speed = car.speed.max(0xc8);
        // The two ends of the cue.
        car.travel_angle = match dy {
            0..=0x17 => 0,
            0x18..=0xff57 => 0x200,
            _ => continue,
        };
        if hit_sound_due(c) {
            // mm2_fn 0x3fd5f  play_cue_hit_sound
            c.events.push(SfxEvent::PlaySfx(0x60));
        }
    }
}

/// `hit_car_with_ball_1`, `_2` (`0x3ffab`, `0x40029`) for all cars.
fn hit_cars_with_ball(c: &mut Ctx, at: usize) {
    for i in 0..MAX_CARS {
        let (dx, dy) = distance(c, i, at);
        if (0x18..0xffe0).contains(&dx) || (0x18..0xffe0).contains(&dy) {
            continue;
        }
        // `random_or_zero` (0x19df9)
        let random = if c.time_trial { 0 } else { c.rng.next_u8() as u16 };
        let angle = if dy >= 0xffe0 { random + 0x180 } else { random.wrapping_sub(0x80) & 0x3ff };
        c.cars[i].travel_angle = angle;
        c.cars[i].speed = 0x1c0;
        // mm2_fn 0x3fda8  play_ball_hit_sound
        if hit_sound_due(c) {
            c.events.push(SfxEvent::PlaySfx(0xac));
            c.speech.say(0x11b, c.events);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::car::Cars;
    use crate::sim::rounds::RoundState;
    use crate::sim::track_code::TrackCode;

    fn run(cars: &mut Cars, state: &mut TrackCode, round: &mut RoundState, players: u16, f: fn(&mut Ctx)) {
        f(&mut Ctx {
            track: 18,
            state,
            cars,
            active: &[true; MAX_CARS],
            round,
            rng: &mut crate::rng::Rng::new_race(),
            speech: &mut Default::default(),
            events: &mut Vec::new(),
            hot_counters: &mut Default::default(),
            race_frame: 100,
            start_freeze: 0,
            num_players: players,
            time_trial: false,
            view: None,
            controls: &[0; MAX_CARS],
        });
    }

    #[test]
    fn a_pocket_holds_a_computer_car_100_ticks_and_throws_it_out() {
        let (mut cars, mut state, mut round) = (Cars::default(), TrackCode::default(), RoundState::default());
        cars[1].surface = SURFACE_POCKET;
        for _ in 0..99 {
            run(&mut cars, &mut state, &mut round, 1, pooltab1_pockets);
            cars[1].surface = 0;
            assert_eq!((cars[1].state, cars[1].speed), (HELD, 0));
        }
        run(&mut cars, &mut state, &mut round, 1, pooltab1_pockets);
        assert_eq!((cars[1].x, cars[1].y, cars[1].state, cars[1].speed), (0xd6, 0x4f2, 8, 0x180));
        assert_eq!(state.pocket_timers, [0; 4]);
    }

    #[test]
    fn with_three_players_out_the_last_car_wins_the_round() {
        for winner in 0..MAX_CARS {
            let (mut cars, mut state, mut round) = (Cars::default(), TrackCode::default(), RoundState::default());
            state.pocket_timers[winner] = 2;
            run(&mut cars, &mut state, &mut round, 4, pinball1_hole);
            assert_eq!((round.round_over, round.round_winner, round.round_rank), (1, winner as u16, winner as u16 + 1));
            assert_eq!((cars[winner].x, cars[winner].state), (0x1b8, 1));
            assert_eq!(cars[(winner + 1) % 4].state, LEFT_BEHIND);
        }
    }
}
