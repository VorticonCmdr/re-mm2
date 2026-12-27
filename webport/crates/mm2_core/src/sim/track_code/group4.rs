//! Track code of the beaches 2–4, garage 1, cellar 1, the rapids, the helicopter tracks and the
//! workshops.

use super::{Ctx, MapPatch, TrackSprite};
use crate::sim::race::SfxEvent;
use crate::sim::MAX_CARS;

const TURN: u16 = 0x200;
const ANGLE: u16 = 0x3ff;

fn add(v: &mut u16, d: i16) {
    *v = v.wrapping_add(d as u16);
}

fn sfx(c: &mut Ctx, id: u8) {
    c.events.push(SfxEvent::PlaySfx(id));
}

/// Screen position of a map position, unless it lies left of or above the view. `y_wrap` is what
/// the original adds when the point is above the camera.
fn to_view(c: &Ctx, x: i16, y: i16, y_wrap: fn(&crate::sim::camera::CameraMap) -> i16) -> Option<(i16, i16)> {
    let (cam, map) = c.view?;
    let wrap = |d: i16, size: i16| if d < 0 { d.wrapping_add(size) } else { d };
    let sx = wrap(x.wrapping_sub(cam.x), map.map_width);
    let sy = wrap(y.wrapping_sub(cam.y), y_wrap(map));
    (sx >= 0 && sy >= 0).then_some((sx, sy))
}

/// The usual visibility test: `None` if the sprite is not drawn.
fn visible(c: &Ctx, x: i16, y: i16, bottom: i16) -> Option<(i16, i16)> {
    to_view(c, x, y, |m| m.map_height).filter(|&(sx, sy)| sx < 0x1c0 && sy < bottom)
}

/// `queue_sprite_type1` (`0x19b7d`).
fn queue(c: &mut Ctx, x: i16, y: i16, shape: u16, layer: u16) {
    c.state.sprites.push(TrackSprite { x, y, shape, layer, car: 0xffff });
}

/// A sprite at a map position, `bottom` being the last screen line it may start on.
fn draw(c: &mut Ctx, x: i16, y: i16, bottom: i16, shape: u16, layer: u16) {
    if let Some((sx, sy)) = visible(c, x, y, bottom) {
        queue(c, sx, sy, shape, layer);
    }
}

/// `draw_world_sprite_flip` (`0x4154d`).
fn draw_world(c: &mut Ctx, x: i16, y: i16, shape: u16, flip: u16) {
    draw(c, x, y.wrapping_sub(1), 0x178, shape, flip | 0x10);
}

/// Has car 1, or against opponents any car, just reached `progress`?
fn any_car_at(c: &Ctx, progress: u16) -> bool {
    let cars = if c.num_players == 1 { 1 } else { MAX_CARS };
    c.cars[..cars].iter().any(|car| car.progress == progress)
}

// ── Beaches ──────────────────────────────────────────────────────────────────────────────────

/// `draw_flags` (`0x40605`).
fn flags(c: &mut Ctx, count: usize) {
    let shape = (c.race_frame as u16 >> 2 & 3) + 0x70;
    for i in 0..count {
        let (x, y) = (c.state.vars[2 * i] as i16, c.state.vars[2 * i + 1] as i16);
        draw(c, x, y, 0x178, shape, 0x10);
    }
}

/// `draw_sand_ramp` (`0x405b2`).
fn sand_ramp(c: &mut Ctx, x: i16, y: i16) {
    if let Some((sx, sy)) = to_view(c, x, y - 1, |m| m.map_height) {
        if sy < 0x178 && sx + 1 < 0x1c0 {
            queue(c, sx + 1, sy, 0x74, 0x10);
        }
    }
}

/// `track_beach2_toes` (`0x40674`), track 26.
pub fn beach2_toes(c: &mut Ctx) {
    /// Small toes (`0x4076a`) use shape `0x77`, big ones (`0x407ce`) `0x78`.
    const TOES: [(i16, i16, u16); 10] = [
        (0x2fe, 0x707, 4),
        (0x2ec, 0x710, 3),
        (0x2dd, 0x710, 2),
        (0x2cd, 0x714, 1),
        (0x2bd, 0x719, 0),
        (0x362, 0x707, 4),
        (0x378, 0x710, 3),
        (0x387, 0x710, 2),
        (0x397, 0x714, 1),
        (0x3a5, 0x719, 0),
    ];
    /// `0x7d1a0`.
    const WIGGLE: [i16; 8] = [0, 1, 2, 3, 3, 2, 1, 0];
    flags(c, 3);
    sand_ramp(c, 0x3a7, 0x2a8);
    sand_ramp(c, 0x367, 0x468);
    if c.race_frame & 0x40 == 0 {
        add(&mut c.state.vars[6], (c.race_frame & 1) as i16);
    }
    for (x, y, n) in TOES {
        let move_y = WIGGLE[(n.wrapping_add(c.state.vars[6]) & 7) as usize];
        if let Some((sx, sy)) = visible(c, x, y, 0x160) {
            queue(c, sx, sy + move_y, if n == 4 { 0x78 } else { 0x77 }, 0x10);
        }
    }
}

/// `track_beach3_whirlwinds` (`0x40832`), track 27.
pub fn beach3_whirlwinds(c: &mut Ctx) {
    /// `0x7cfb0`.
    #[rustfmt::skip]
    const PATH: [i16; 64] = [
        0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 0, 0, 0,
        0, 0, 0, -1, -1, -1, -1, -1, -2, -2, -2, -2, -2, -3, -3, -3, -3, -3, -3, -2, -2, -2, -2, -2, -1, -1, -1, -1, -1, 0, 0, 0,
    ];
    if c.race_frame & 7 == 0 {
        c.state.vars[12] = c.state.vars[12].wrapping_add(1) & 3;
    }
    // Position in words 10/11 and 14/15, step counter in 13 and 17.
    for at in [10, 14] {
        whirlwind_sprite(c, c.state.vars[at] as i16, c.state.vars[at + 1] as i16);
    }
    for at in [10, 14] {
        let vars = &mut c.state.vars;
        vars[at + 3] = vars[at + 3].wrapping_add(1);
        let step = vars[at + 3] as usize;
        add(&mut vars[at], PATH[step & 0x3f]);
        add(&mut vars[at + 1], PATH[(step << 1) & 0x3f]);
    }
    for car in c.cars.iter_mut().filter(|car| car.spin_timer != 0) {
        car.spin_timer -= 1;
        if (car.state as i16) < 0x20 {
            car.direction = car.direction.wrapping_add(1) & 0x1f;
        }
    }
    for i in 0..MAX_CARS {
        whirlwind_lift(c, i);
    }
    flags(c, 4);
    sand_ramp(c, 0x687, 0x268);
    sand_ramp(c, 0x447, 0x5c8);

    // Tiles replaced while a car is at a place in a certain lap (0x7d162, 0x7d0f4, 0x7d0aa,
    // 0x7d030): first cell, cells per row of the list, (picture, surface) of each cell. The lists
    // walk the map row by row; the next column is 56 cells on.
    patch_tiles(c, 0x495, 3, 1519, 3, &[(18, 90), (24, 34), (16, 91), (33, 34), (34, 204), (35, 0)]);
    #[rustfmt::skip]
    patch_tiles(c, 0x495, 2, 1183, 3, &[
        (18, 90), (24, 34), (16, 91), (23, 211), (24, 34), (25, 210), (33, 0), (34, 204), (35, 0),
    ]);
    #[rustfmt::skip]
    patch_tiles(c, 0x22f, 3, 523, 2, &[(36, 81), (15, 0), (24, 34), (25, 210), (16, 91), (35, 0)]);
    #[rustfmt::skip]
    patch_tiles(c, 0x22f, 2, 533, 2, &[
        (36, 81), (15, 0), (24, 34), (25, 210), (24, 34), (25, 210), (24, 34), (25, 210), (16, 91), (35, 0),
    ]);
}

/// `lift_car_in_whirlwind` (`0x40b28`).
fn whirlwind_lift(c: &mut Ctx, i: usize) {
    let (car, v) = (&mut c.cars[i], &c.state.vars);
    let (x, y) = (car.x.wrapping_add(0x8b), car.y.wrapping_add(0x95));
    let offset = |at: usize| (x.wrapping_sub(v[at] as i16), y.wrapping_sub(v[at + 1] as i16));
    let (first, second) = (offset(10), offset(14));
    // The second whirlwind reaches one pixel further down (`jle` at 0x40bb5).
    let inside = ((0..0x29).contains(&first.0) && (0..0x29).contains(&first.1))
        || ((0..0x29).contains(&second.0) && (0..=0x29).contains(&second.1));
    if inside && car.vertical_speed < 0x19 && car.height == 0 {
        car.vertical_speed = 0x19;
        car.speed = 0x40;
        car.travel_angle = 0x30a;
        car.spin_timer = 0x32;
    }
}

/// `draw_whirlwind` (`0x40bb8`).
fn whirlwind_sprite(c: &mut Ctx, x: i16, y: i16) {
    let Some((sx, sy)) = visible(c, x, y, 0x180) else { return };
    let (dx, dy, shape, flip) = match c.state.vars[12] {
        0 => (0, 0, 0x79, 0),
        1 => (-3, -3, 0x7a, 0),
        2 => (0, -6, 0x79, 3),
        _ => (3, -3, 0x7a, 3),
    };
    queue(c, sx + dx, sy + dy, shape, flip | 0x10);
}

/// `patch_tiles_at_progress` (`0x40c49`), `apply_tile_patch` (`0x3a88b`).
fn patch_tiles(c: &mut Ctx, progress: u16, laps: u16, first: u32, across: u32, tiles: &[(u16, u16)]) {
let cars = if c.time_trial || c.num_players == 1 { 1 } else { MAX_CARS };
    if !c.cars[..cars].iter().any(|car| car.progress == progress && car.laps_left == laps) {
        return;
    }
    for (n, &(tile, value)) in (0u32..).zip(tiles) {
        let cell = first + n / across + n % across * 56;
        // The original writes a byte at `2 * cell - 4` from the start of the map file, and one
        // 56 * 56 words further on for the surface.
        let offset = 2 * cell - 4;
        c.state.patches.push(MapPatch::Picture { offset, tile });
        c.state.patches.push(MapPatch::Surface { offset: offset - 4, value });
    }
}

/// `0x40cac`, track 28.
pub fn beach4_flag(c: &mut Ctx) {
    flags(c, 1);
}

// ── Garage 1 ─────────────────────────────────────────────────────────────────────────────────

/// First of the two groups of four slot cars in the variables. A slot car has six words:
/// x, y, shape, flip (0: drives up), unused, speed.
const SLOT_CARS: [usize; 2] = [4, 28];
const SLOT_UP: u16 = 0x370;
const SLOT_DOWN: u16 = 0x394;

/// `track_garage1_crossings` (`0x41a15`), track 29. Per crossing: `vars[0]`/`vars[2]` count the
/// steps of the traffic light, `vars[1]`/`vars[3]` stop the slot cars.
pub fn garage1_crossings(c: &mut Ctx) {
    for (light, progress) in [(0, 0x220), (2, 0x586)] {
        if any_car_at(c, progress) && c.state.vars[light] == 0 {
            c.state.vars[light] = 1;
        }
        let step = c.state.vars[light];
        if step != 0 && c.race_frame & 0xf == 0 {
            c.state.vars[light] = if step + 1 == 0x17 { 0 } else { step + 1 };
        }
    }
    traffic_lights(c, 0, 0);
    traffic_lights(c, 2, 0x540);
    for at in (4..52).step_by(6) {
        let v = &c.state.vars;
        let (x, y, shape, layer) = (v[at] as i16, v[at + 1] as i16, v[at + 2], v[at + 3]);
        draw(c, x, y, 0x160, shape, layer); // 0x420fc
    }
    move_slot_cars(c, 0);
    move_slot_cars(c, 1);
    for i in 0..MAX_CARS {
        slot_car_hit(c, i);
    }
    // 0x42185
    let shape = (c.race_frame as u16 >> 2 & 1) + 0x70;
    draw(c, 0x1c9, 0x64c, 0x178, shape, 0x10);
}

/// `draw_traffic_lights_1` (`0x4229e`), `draw_traffic_lights_2` (`0x421df`).
fn traffic_lights(c: &mut Ctx, light: usize, down: i16) {
    /// `0x75818`: colour towards the race cars, and towards the slot cars, per step.
    #[rustfmt::skip]
    const COLOURS: [(u16, u16); 23] = [
        (0, 2), (0, 1), (0, 1), (1, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0),
        (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0), (1, 0), (0, 1),
    ];
    let (front, side) = COLOURS[c.state.vars[light] as usize % COLOURS.len()];
    c.state.vars[light + 1] = side;
    let blink = if c.race_frame & 8 == 0 { 0xa } else { 0 };
    for (x, y, flip) in [(0x34f, 0xe8, 0), (0x3bf, 0xe8, 0), (0x34f, 0x170, 2), (0x3bf, 0x170, 2)] {
        draw_world(c, x, y + down, front + 0x72 + blink, flip);
    }
    for (x, y, flip) in [(0x348, 0xf0, 0), (0x3d0, 0xf0, 1), (0x348, 0x160, 0), (0x3d0, 0x160, 1)] {
        draw_world(c, x, y + down, side + 0x75 + blink, flip);
    }
}

/// `move_slot_cars_1` (`0x41f24`), `move_slot_cars_2` (`0x41d4c`).
fn move_slot_cars(c: &mut Ctx, crossing: usize) {
    /// The y where the cars of a crossing turn back.
    const ENDS: [(i16, i16); 2] = [(0x6e, 0x1f4), (0x5ae, 0x734)];
    /// Where each car stops: its lane, and the y just above.
    const STOPS: [[(u16, i16); 4]; 2] = [
        [(SLOT_UP, 0x172), (SLOT_UP, 0x1a4), (SLOT_DOWN, 0xd2), (SLOT_DOWN, 0xa0)],
        [(SLOT_UP, 0x6b2), (SLOT_UP, 0x6e4), (SLOT_DOWN, 0x612), (SLOT_DOWN, 0x5e0)],
    ];
    let (top, bottom) = ENDS[crossing];
    let group = SLOT_CARS[crossing];
    let cars = [0, 6, 12, 18].map(|n| group + n);
    let stop = c.state.vars[2 * crossing + 1] != 0;
    if !stop {
        slot_car_sound(c);
        if c.race_frame & 7 == 0 {
            // They start one after the other: a car waits until the one before has passed speed 2.
            let mut before = 5;
            for at in cars {
                let speed = &mut c.state.vars[at + 5];
                if before > 2 && *speed != 5 {
                    *speed = speed.wrapping_add(1);
                    before = *speed as i16;
                }
            }
        }
    } else if c.race_frame & 3 == 0 {
        for at in cars {
            let speed = &mut c.state.vars[at + 5];
            if !matches!(*speed, 0 | 3) {
                *speed = speed.wrapping_sub(1);
            }
        }
    }
    let vars = &mut c.state.vars;
    for at in cars {
        let speed = vars[at + 5] as i16;
        let step = if vars[at + 3] != 0 { speed } else { speed.wrapping_neg() };
        add(&mut vars[at + 1], step);
        let y = vars[at + 1] as i16;
        if y <= top {
            add(&mut vars[at + 1], 6);
            (vars[at], vars[at + 3]) = (SLOT_DOWN, 2);
        } else if y >= bottom {
            add(&mut vars[at + 1], -6);
            (vars[at], vars[at + 3]) = (SLOT_UP, 0);
        }
    }
    if stop {
        for (at, (x, y)) in cars.into_iter().zip(STOPS[crossing]) {
            let car_y = vars[at + 1] as i16;
            if vars[at] == x && car_y > y && car_y < y + 6 {
                vars[at + 5] = 0;
            }
        }
    }
}

/// `play_slot_car_sound` (`0x4213f`).
// mm2_fn 0x4213f
fn slot_car_sound(c: &mut Ctx) {
    if c.race_frame & 7 != 0 {
        return;
    }
    let r = c.state.sound_rng.next_u8();
    if (r as i8) < 0x3c {
        sfx(c, [0x63, 0x4b, 0x7d, 0x56][(r & 3) as usize]);
    }
}

/// `hit_car_with_slot_car` (`0x41bbd`).
fn slot_car_hit(c: &mut Ctx, i: usize) {
    let car = &mut c.cars[i];
    let (lane, turn) = match car.x {
        0x2df..=0x2f7 => (SLOT_UP, 0),
        0x303..=0x31b => (SLOT_DOWN, TURN),
        _ => return,
    };
    let group = SLOT_CARS[(car.y >= 0x320) as usize];
    let vars = &c.state.vars;
    let hit = (0..4).map(|n| group + 6 * n).find(|&at| {
        let gap = car.y.wrapping_add(0x72).wrapping_sub(vars[at + 1] as i16);
        vars[at] == lane && (-0x24..0).contains(&gap)
    });
    let Some(at) = hit else { return };
    if vars[at + 5] == 0 {
        car.travel_angle = car.travel_angle.wrapping_add(TURN) & ANGLE;
        if car.speed < 0x96 {
            car.speed = 0xc8;
        }
    } else {
        // The angle may become negative; the original does not mask it either.
        car.travel_angle = (c.rng.next_u8() as u16).wrapping_sub(0x7f).wrapping_add(turn);
        car.speed = 0x180;
    }
}

// ── Cellar 1 ─────────────────────────────────────────────────────────────────────────────────

/// `0x41598`, track 35: steam from the pipes.
pub fn cellar1_steam(c: &mut Ctx) {
    for i in 0..8 {
        let time = (c.race_frame as u16).wrapping_add((8 - i as u16) << 5);
        if time & 0x40 == 0 {
            continue;
        }
        let (x, y) = (c.state.vars[3 * i] as i16, c.state.vars[3 * i + 1] as i16);
        // Original slip (0x415e0): above the camera it adds the width of the map to y.
        let at = to_view(c, x, y, |m| m.map_width).filter(|p| p.0 < 0x1c0 && p.1 < 0x178);
        if let Some((sx, sy)) = at {
            queue(c, sx, sy, (time >> 2 & 7) + 0x70, 0x10);
        }
    }
}

// ── Rapids ───────────────────────────────────────────────────────────────────────────────────

/// `0x424e1`, tracks 43 and 44.
pub fn rapids_sprites(c: &mut Ctx) {
    for (x, y, flip) in [(0x168, 0x3cc, 0), (0x1b8, 0x41a, 2), (0x17c, 0xbac, 0), (0x1b8, 0xbfa, 2), (0x190, 0x160c, 0)] {
        draw_world(c, x, y, 0x70, flip);
    }
}

/// `track_rapids_water` (`0x3debb`), tracks 43 and 44. `vars[0]` is the step of the water colours.
pub fn rapids_water(c: &mut Ctx) {
    if c.race_frame & 1 == 0 {
        let next = c.state.vars[0].wrapping_add(1);
        c.state.vars[0] = if (next as i16) < 6 { next } else { 0 };
    }
    c.state.min_bounce = [0x60, 0x60, 0x60, 0x80];
    c.state.river = (c.round.round_over == 0) as i16;
    c.state.conveyor = 3;
}

// ── Helicopters ──────────────────────────────────────────────────────────────────────────────

fn set_heights(c: &mut Ctx, height: i16) {
    if c.round.round_over == 0 {
        for car in c.cars.iter_mut() {
            (car.vertical_speed, car.height) = (0, height);
        }
    }
}

/// `track_copter_rotors` (`0x423c0`), tracks 45 and 46.
pub fn copter_rotors(c: &mut Ctx) {
    /// `0x7a09c`: middle of the helicopter in the picture of each direction.
    #[rustfmt::skip]
    const HUB: [(i16, i16); 32] = [
        (133, 130), (132, 130), (133, 130), (133, 131), (133, 131), (134, 133), (135, 133), (135, 133),
        (135, 133), (135, 133), (135, 133), (134, 133), (133, 135), (133, 135), (133, 136), (132, 136),
        (133, 136), (134, 136), (133, 136), (133, 135), (133, 135), (132, 133), (131, 133), (131, 133),
        (131, 133), (131, 133), (131, 133), (132, 133), (133, 131), (133, 131), (133, 130), (134, 130),
    ];
    set_heights(c, 6);
    let shape = (c.race_frame as u16 & 3) + 0x70;
    for i in 0..MAX_CARS {
        let car = &c.cars[i];
        if i == 2 && c.time_trial {
            continue;
        }
        let Some(&(hx, hy)) = HUB.get(car.state as usize) else { continue };
        let rise = (car.height as u16 >> 1) as i16;
        let (x, y) = (car.x.wrapping_add(hx).wrapping_sub(rise), car.y.wrapping_add(hy).wrapping_sub(rise));
        draw(c, x, y.wrapping_sub(1), 0x178, shape, 0);
    }
}

/// `copter_height_after_cars` (`0x3de78`).
pub fn copter_height_after_cars(c: &mut Ctx) {
    set_heights(c, 0);
}

// ── Workshops ────────────────────────────────────────────────────────────────────────────────

/// `track_worksho1_vices` (`0x40cd7`), track 47. A vice has five words: x, y, step of the screw,
/// step of the handle, time (0: stands still).
pub fn worksho1_vices(c: &mut Ctx) {
    const VICES: [usize; 2] = [0, 5];
    for i in 0..MAX_CARS {
        vice_push(c, i);
    }
    if !c.time_trial {
        for (vice, progress) in VICES.into_iter().zip([0x466, 0x478]) {
            if any_car_at(c, progress) && c.state.vars[vice + 4] == 0 {
                c.state.vars[vice + 4] = 1;
                sfx(c, 0x69);
            }
        }
    }
    for (vice, y) in VICES.into_iter().zip([0x2a8, 0x488]) {
        move_vice(c, vice, y);
    }
}

/// `push_car_from_vice` (`0x40f1a`).
fn vice_push(c: &mut Ctx, i: usize) {
    let (car, v) = (&mut c.cars[i], &c.state.vars);
    let caught = [0, 5].into_iter().any(|at| {
        let dx = (v[at] as i16).wrapping_sub(car.x);
        let dy = (v[at + 1] as i16).wrapping_sub(car.y);
        v[at + 4] != 0 && dx < 0x96 && dy < 0x96 && dy > 0x4c
    });
    if !caught {
        return;
    }
    let angle = match car.travel_angle.wrapping_add(TURN) & ANGLE {
        a @ 0..=0x100 => a.wrapping_neg() & ANGLE,
        a @ 0x101..=0x1ff => 0x200 - a,
        a => a,
    };
    car.travel_angle = angle.clamp(0x80, 0x380);
    car.speed = 0x100;
    c.speech.say(0x107, c.events);
}

/// `move_vice` (`0x40e11`).
fn move_vice(c: &mut Ctx, at: usize, y: i16) {
    /// `0x7d1b0`.
    const HANDLE: [i16; 8] = [0, 0, 5, 13, 24, 13, 5, 0];
    let v = &mut c.state.vars;
    let time = v[at + 4];
    if time != 0 && c.race_frame & 3 == 0 {
        let time = if time + 1 == 0x5f { 0 } else { time + 1 };
        v[at + 4] = time;
        let turn = |step: u16, count: u16, back: bool| match (back, step) {
            (true, 0) => count - 1,
            (true, _) => step - 1,
            (false, _) if step + 1 == count => 0,
            (false, _) => step + 1,
        };
        let back = time <= 0x2f;
        add(&mut v[at], if back { -1 } else { 1 });
        v[at + 2] = turn(v[at + 2], 3, back);
        v[at + 3] = turn(v[at + 3], 8, back);
    }
    let (jaw_x, jaw_y, screw, handle) = (v[at] as i16, v[at + 1] as i16, v[at + 2], v[at + 3]);
    draw_world(c, jaw_x, jaw_y, 0x70, 0);
    draw_world(c, jaw_x, jaw_y.wrapping_add(0x20), 0x70, 2);
    draw_world(c, 0x61f, y, screw + 0x71, 0);
    draw_world(c, 0x65c, y - 0x18 + HANDLE[handle as usize & 7], handle + 0x74, 0);
}

/// `track_worksho2_drills` (`0x40fd7`), track 48.
pub fn worksho2_drills(c: &mut Ctx) {
    for i in 0..MAX_CARS {
        drill_hit(c, i);
    }
    // 0x7ce48: the sweep of both drills.
    #[rustfmt::skip]
    const SWEEP: [i16; 16] = [1, 2, 3, 4, 3, 2, 1, 0, -1, -2, -3, -4, -3, -2, -1, 0];
    let step = c.state.vars[2].wrapping_add(1) & 0x3f;
    c.state.vars[2] = step;
    add(&mut c.state.vars[5], SWEEP[step as usize >> 2]);

    let sound = c.state.sound;
    let sweep = c.state.vars[5] as i16;
    for at in [0, 3] {
        let (x, y) = (c.state.vars[at] as i16, c.state.vars[at + 1] as i16);
        draw_drill(c, x, y, sweep);
    }
    running_sound(c, sound, 0x4c, 0x51);
}

/// End of `0x40fd7` and of `0x41321`: start the noise when a machine comes into view, end it when
/// none is left. Drawing counts `sound` up.
fn running_sound(c: &mut Ctx, before: u16, start: u8, end: u8) {
    let now = c.state.sound;
    if now == 0 {
    } else if now == before {
        sfx(c, end);
        c.state.sound = 0;
    } else if (now as i16) < 0xa {
        sfx(c, start);
        c.state.sound = 0xa;
    }
}

/// `draw_drill` (`0x41126`).
fn draw_drill(c: &mut Ctx, x: i16, y: i16, sweep: i16) {
    let Some((sx, sy)) = visible(c, x, y, 0x178) else { return };
    let turn = c.race_frame as u16 >> 1 & 3;
    let moving = sx.wrapping_add(sweep);
    queue(c, moving, sy - 1, turn + 0x70, 0);
    queue(c, sx + 0x38, sy - 9, turn + 0x78, 0x10);
    queue(c, sx + 0x50, sy - 0x11, turn + 0x7c, 0x10);
    queue(c, sx + 0x68, sy - 0x15, turn + 0x80, 0x10);
    queue(c, moving.wrapping_add(8), sy - 1, turn + 0x74, 0);
    queue(c, moving.wrapping_add(0x28), sy - 1, turn + 0x74, 0);
    c.state.sound = c.state.sound.wrapping_add(1);
}

/// `hit_car_with_drill` (`0x41271`).
fn drill_hit(c: &mut Ctx, i: usize) {
    let (car, v) = (&mut c.cars[i], &c.state.vars);
    // The second drill reaches one pixel lower than the first (`jge` at 0x4131e).
    let gap = [(0, 0x79), (3, 0x78)].into_iter().find_map(|(at, nearest)| {
        let dx = (v[at].wrapping_add(v[5]) as i16).wrapping_sub(car.x);
        let dy = (v[at + 1] as i16).wrapping_sub(car.y);
        ((0x51..0x96).contains(&dx) && (nearest..0x96).contains(&dy)).then_some(dx)
    });
    let Some(gap) = gap else { return };
    if gap > 0x8c {
        car.travel_angle = 0x100;
    }
    car.travel_angle = car.travel_angle.wrapping_add(TURN) & ANGLE;
    car.speed = car.speed.wrapping_add(0x20);
    car.vertical_speed = 4;
    if c.round.round_over == 0 {
        c.speech.say(0x109, c.events);
    }
}

/// `track_worksho3_chainsaws` (`0x41321`), track 49.
pub fn worksho3_chainsaws(c: &mut Ctx) {
    let turn = c.race_frame as u16 >> 1 & 3;
    for (x, y, flip) in [(0x17f, 0x560, 1), (0x1e7, 0x560, 0), (0x49f, 0x4a0, 1), (0x507, 0x4a0, 0)] {
        draw_world(c, x, y, turn + 0x78, flip);
    }
    let sound = c.state.sound;
    for (left, right, top) in [(0x197, 0x1df, 0x560), (0x4b7, 0x4ff, 0x4a0)] {
        for (x, shape) in [(left, turn + 0x70), (right, turn + 0x74)] {
            for y in [top, top + 0x40, top + 0x80] {
                // 0x414b8
                let Some((sx, sy)) = visible(c, x, y, 0x160) else { continue };
                queue(c, sx, sy - 1, shape, 0x10);
                queue(c, sx, sy + 0x1f, shape, 0x10);
                c.state.sound = c.state.sound.wrapping_add(2);
            }
        }
    }
    running_sound(c, sound, 0x68, 0xad);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::sim::speech::Speech;
    use crate::sim::rounds::RoundState;
    use crate::sim::track_code::TrackCode;

    /// Run `f` on `state` and one car.
    fn with(state: &mut TrackCode, car: &mut crate::sim::car::CarState, f: impl Fn(&mut Ctx)) {
        let mut cars = [Default::default(); MAX_CARS];
        cars[0] = *car;
        f(&mut Ctx {
            track: 0,
            state,
            cars: &mut cars,
            active: &[true; MAX_CARS],
            round: &mut RoundState::default(),
            rng: &mut Rng::new_race(),
            speech: &mut Speech::default(),
            events: &mut Vec::new(),
            hot_counters: &mut Default::default(),
            race_frame: 0,
            start_freeze: 0,
            num_players: 4,
            time_trial: false,
            view: None,
            controls: &[0; MAX_CARS],
        });
        *car = cars[0];
    }

    #[test]
    fn a_light_that_starts_on_a_step_tick_moves_on_at_once() {
        let mut state = TrackCode::default();
        let mut car = crate::sim::car::CarState { progress: 0x220, ..Default::default() };
        with(&mut state, &mut car, garage1_crossings);
        assert_eq!(state.vars[0], 2);
        assert_eq!(state.vars[1], 1, "the slot cars still stop");
    }

    #[test]
    fn the_second_drill_reaches_one_pixel_further() {
        for (at, dy, hit) in [(0, 0x78, false), (0, 0x79, true), (3, 0x78, true)] {
            let mut state = TrackCode::default();
            (state.vars[at], state.vars[at + 1]) = (0x460, 0x400 + dy);
            let mut car = crate::sim::car::CarState { x: 0x400, y: 0x400, ..Default::default() };
            with(&mut state, &mut car, |c| drill_hit(c, 0));
            assert_eq!(car.vertical_speed == 4, hit, "{at} {dy}");
        }
    }

    #[test]
    fn a_vice_pushes_only_while_it_moves() {
        let mut state = TrackCode::default();
        (state.vars[5], state.vars[6]) = (0x410, 0x460);
        let mut car = crate::sim::car::CarState { x: 0x400, y: 0x400, travel_angle: 0x180, ..Default::default() };
        with(&mut state, &mut car, |c| vice_push(c, 0));
        assert_eq!(car.speed, 0);
        state.vars[9] = 1;
        with(&mut state, &mut car, |c| vice_push(c, 0));
        assert_eq!((car.speed, car.travel_angle), (0x100, 0x380));
    }
}
