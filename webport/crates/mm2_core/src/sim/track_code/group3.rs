//! Music tracks (22, 23, 24), kitchen tracks (6, 33, 34), the tile animation of track 9 and the
//! belts of tracks 8 and 10.

use super::{Ctx, MapPatch, TrackSprite};
use crate::sim::race::SfxEvent;
use crate::sim::MAX_CARS;

// ── drawing helpers ─────────────────────────────────────────────────────────────────────────

/// The on-screen test in front of every `queue_sprite_type1`, then the call itself.
fn sprite(c: &mut Ctx, x: i16, y: i16, shape: u16, layer: u16, height: u16) {
    let Some((cam, map)) = c.view else { return };
    let (mut x, mut y) = (x.wrapping_sub(cam.x), y.wrapping_sub(cam.y));
    if x < 0 {
        x = x.wrapping_add(map.map_width);
    }
    if y < 0 {
        y = y.wrapping_add(map.map_height);
    }
    if x >= 0 && y >= 0 && (y as u16) < height && x < 0x1c0 {
        c.state.sprites.push(TrackSprite { x, y, shape, layer, car: 0xffff });
    }
}

/// `draw_world_sprite` (`0x4154a`).
fn world_sprite(c: &mut Ctx, x: i16, y: i16, shape: u16) {
    sprite(c, x, y.wrapping_sub(1), shape, 0x10, 0x178);
}

/// The kitchen variant of the test (`0x3e1c9`, `0x3e351`, `0x3e997`): taller, and it drops a sprite
/// that is exactly at the left edge.
fn kitchen_sprite(c: &mut Ctx, x: i16, y: i16, shape: u16, layer: u16) {
    if c.view.is_some_and(|(cam, _)| cam.x != x) {
        sprite(c, x, y, shape, layer, 0x190);
    }
}

/// Several parts of one object: only the first part is tested, the others follow it.
fn sprite_group(c: &mut Ctx, x: i16, y: i16, parts: &[(i16, i16, u16)]) {
    let before = c.state.sprites.len();
    sprite(c, x, y, parts[0].2, 0x10, 0x178);
    if let Some(&first) = c.state.sprites.get(before) {
        for &(dx, dy, shape) in &parts[1..] {
            let (x, y) = (first.x.wrapping_add(dx), first.y.wrapping_add(dy));
            c.state.sprites.push(TrackSprite { x, y, shape, layer: 0x10, car: 0xffff });
        }
    }
}

fn tile(c: &mut Ctx, offset: i32, tile: u16) {
    c.state.patches.push(MapPatch::Picture { offset: offset as u32, tile });
}

fn sfx(c: &mut Ctx, id: u16) {
    c.events.push(SfxEvent::PlaySfx(id as u8));
}

// ── track 22, piano ─────────────────────────────────────────────────────────────────────────

/// `track_music1_piano` (`0x3d059`).
// mm2_fn 0x3d059
pub fn piano(c: &mut Ctx) {
    if c.race_frame & 1 == 0 {
        for car in 0..MAX_CARS {
            // 0x3d089: a time trial leaves out car 3 but not car 4.
            if car != 2 || !c.time_trial {
                let (x, y) = (c.cars[car].x, c.cars[car].y);
                press_piano_key(c, x, y);
            }
        }
        for v in &mut c.state.vars[..40] {
            *v = v.saturating_sub(1);
        }
    }
    for key in 0..40 {
        let v = c.state.vars[key];
        if v != 0 {
            sprite(c, 0x4df + key as i16 * 0x10, 0x1bf, v.wrapping_add(0x6f), 0x10, 0x178);
        }
    }
}

/// `press_piano_key` (`0x3d162`).
// mm2_fn 0x3d162
fn press_piano_key(c: &mut Ctx, x: i16, y: i16) {
    if y <= 0x12c || y >= 0x162 || x <= 0x44e || x >= 0x6ce {
        return;
    }
    let key = (x - 0x44e) as usize >> 4;
    let v = &mut c.state.vars[key];
    match *v as i16 {
        4 => *v += 1,
        5.. => {}
        _ => {
            *v = v.wrapping_add(2);
            if *v == 2 {
                sfx(c, key as u16 + 0xa);
            }
        }
    }
}

// ── track 23, xylophone ─────────────────────────────────────────────────────────────────────

// mm2_fn 0x4161a
/// `track_music2_mallets` (`0x4161a`). A mallet is six words: x, y, height, place in the tune,
/// kind of move, ticks left.
pub fn mallets(c: &mut Ctx) {
    for m in [0, 6] {
        let [x, y, height] = [0, 1, 2].map(|i| c.state.vars[m + i]);
        let (left, top) = (x.wrapping_sub(height) as i16, y.wrapping_sub(height) as i16);
        // 0x4199d: the last part sinks half as far as the head is lifted.
        let handle = 0x40u16.wrapping_sub(0x24u16.wrapping_sub(height) >> 1) as i16;
        sprite_group(c, left, top, &[(0, 0, 0x70), (0xb, 0x20, 0x71), (0xb, handle, 0x74)]);
    }
    move_mallet(c, 0);
    move_mallet(c, 6);
    for m in [0, 6] {
        if c.state.vars[m + 2] == 0 {
            for car in 0..MAX_CARS {
                hit_car_with_mallet(c, m, car);
            }
        }
    }
}

/// Where `_MM2_.EXE` holds the tunes of the two mallets (`0x74ea2`, `0x74f58`): pairs of a move and
/// its ticks, up to a move of 0xff.
pub const MALLET_TUNES: [std::ops::Range<usize>; 2] = [0x860a2..0x86158, 0x86158..0x8620d];

/// Height of a mallet's head by the ticks left (`0x74e80`); it strikes at 0.
const MALLET_HEIGHTS: [u16; 17] = [35, 34, 33, 32, 31, 28, 21, 10, 0, 6, 16, 25, 30, 32, 33, 34, 35];

/// `move_mallet` (`0x417fe`).
// mm2_fn 0x417fe
fn move_mallet(c: &mut Ctx, m: usize) {
    let tune = &c.state.mallet_tunes[m / 6];
    if tune.is_empty() {
        return;
    }
    let vars = &mut c.state.vars;
    let ticks = vars[m + 5];
    if ticks == 0 {
        let mut at = vars[m + 3].wrapping_add(2) as usize;
        if tune.get(at).is_none_or(|&b| b & 0x80 != 0) {
            at = 0;
        }
        vars[m + 3] = at as u16;
        vars[m + 4] = tune[at] as u16;
        vars[m + 5] = tune[at + 1] as u16;
        return;
    }
    vars[m + 5] -= 1;
    let step: i16 = match vars[m + 4] {
        0 => {
            let height = MALLET_HEIGHTS.get(ticks as usize).copied().unwrap_or(0);
            vars[m + 2] = height;
            if height == 0 {
                let x = vars[m];
                let note = match m {
                    0 => 0x48u16.wrapping_sub(x.wrapping_sub(0x1e0) >> 5),
                    _ => (x.wrapping_sub(0x370) >> 5).wrapping_add(0x33),
                };
                sfx(c, note);
            }
            return;
        }
        1 => 0,
        3 => -0x10,
        4 => -0x1c,
        5 => -0x38,
        6 => 4,
        7 => 0x10,
        8 => 0x1c,
        9 => 0x38,
        _ => -4,
    };
    vars[m] = vars[m].wrapping_add_signed(step);
}

/// `hit_car_with_mallet_1`, `_2` (`0x417a9`, `0x41799`).
fn hit_car_with_mallet(c: &mut Ctx, m: usize, car: usize) {
    let near = |car: i16, mallet: u16| {
        let gap = (car as u16).wrapping_add(0x80).wrapping_sub(mallet);
        !(0x16..0xffea).contains(&gap)
    };
    if !near(c.cars[car].x, c.state.vars[m]) || !near(c.cars[car].y, c.state.vars[m + 1]) {
        return;
    }
    // 0x19df9: a time trial draws no random number.
    let r = if c.time_trial { 0 } else { c.rng.next_u8() as u16 };
    let car = &mut c.cars[car];
    car.vertical_speed = 8;
    car.travel_angle = (r << 4) & 0x3ff;
    car.speed = 0xc8;
}

/// `track_music2_mallet_shadows` (`0x3d1bf`).
pub fn mallet_shadows(c: &mut Ctx) {
    for m in [0, 6] {
        let [x, y, height] = [0, 1, 2].map(|i| c.state.vars[m + i]);
        let (left, top) = (x.wrapping_add(height >> 1) as i16, y.wrapping_add(height >> 1) as i16);
        sprite_group(c, left, top, &[(0, 0, 0x72), (0xb, 0x20, 0x73), (0xb, 0x40, 0x73)]);
    }
    for i in 0..0x2f {
        let v = &mut c.state.vars[12 + 4 * i];
        *v = v.saturating_sub(1);
    }
    // 0x3d21e: only car 1 touches the two rows of keys.
    let (x, y) = (c.cars[0].x, c.cars[0].y);
    let key = if y > 0x70 && y < 0x154 && x > 0x150 && x < 0x430 {
        12 + 4 * ((x - 0x150) as usize >> 5)
    } else if y > 0x448 && y < 0x53c && x > 0x2f0 && x < 0x5d0 {
        104 + 4 * ((x - 0x2f0) as usize >> 5)
    } else {
        return;
    };
    let v = &mut c.state.vars[key];
    if *v != 3 {
        *v = v.wrapping_add(2);
    }
}

// ── track 24, record player ─────────────────────────────────────────────────────────────────

/// The cars on the record, and the tables that turn a position into an angle and back.
#[derive(Clone, Debug, Default)]
pub struct Record {
    /// `record_frames` (`0x81057`): ticks each car has been on the record.
    pub frames: [u16; MAX_CARS],
    /// `record_angle` (`0x8104d`), 512 steps.
    pub angle: [u16; MAX_CARS],
    /// `record_radius` (`0x81063`).
    pub radius: [u16; MAX_CARS],
    /// The words from `0x75490` on: 128 pairs of sine and cosine, 129 ratios (`0x75694`, after two
    /// unused words), 64 squares of a radius (`0x75796`).
    tables: Vec<u16>,
}

/// First address and length in bytes of [`Record`]'s tables.
pub const RECORD_TABLES: (usize, usize) = (0x75490, 0x386);

impl Record {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let tables = bytes.get(..RECORD_TABLES.1)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        Some(Record { tables, ..Record::default() })
    }

    fn word(&self, address: u32) -> i16 {
        self.tables[(address as usize - RECORD_TABLES.0) / 2] as i16
    }

    /// The binary search of `0x3daae` and `0x3db86`: `lo`, `mid`, `hi` are addresses in the table,
    /// the result runs from 0 to `most`.
    fn search(&self, value: u16, mut lo: u32, mut mid: u32, mut hi: u32, most: u16) -> u16 {
        let (mut from, mut at, mut to) = (0, most / 2, most);
        loop {
            if value as i16 > self.word(mid) {
                lo = mid;
                mid = ((mid + hi) >> 1) & !1;
                from = at;
                at = (at + to) >> 1;
            } else {
                hi = mid;
                mid = ((mid + lo) >> 1) & !1;
                to = at;
                at = (at + from) >> 1;
            }
            if mid == lo || mid == hi {
                return at;
            }
        }
    }

    /// `0x3da03`: angle and radius of a position.
    fn polar(&self, x: i16, y: i16) -> (u16, u16) {
        let (right, below) = (x > 0x4b0, y > 0xd0);
        let dx = if right { x.wrapping_sub(0x4b0) } else { 0x4b0i16.wrapping_sub(x) };
        let dy = if below { y.wrapping_sub(0xd0) } else { 0xd0i16.wrapping_sub(y) };
        let square = |d: i16| (d as u16).wrapping_mul(d as u16);
        let radius = self.search(square(dx).wrapping_add(square(dy)), 0x75796, 0x757d6, 0x75814, 0x78);
        let (large, small) = if dy < dx { (dx, dy) } else { (dy, dx) };
        let mut angle = match ((large as u16) << 8).checked_div(small as u16) {
            Some(ratio) => self.search(ratio, 0x75694, 0x75714, 0x75792, 0x80),
            None => 0x80,
        };
        if dy > dx {
            angle = 0x80 - angle;
        }
        angle = match (right, below) {
            (true, false) => angle,
            (true, true) => 0x100 - angle,
            (false, true) => angle + 0x100,
            (false, false) => 0x200 - angle,
        };
        (angle, radius)
    }

    /// `record_polar_to_position` (`0x3dc76`): turn by 4 steps, then work out the position. `frames`
    /// is what `0x81061` holds. Returns `(x, y, new angle)`.
    fn position(&self, angle: u16, radius: u16, frames: u16) -> (i16, i16, u16) {
        // At the edge a car is pulled in slightly during its first ticks.
        let one = if radius as i16 > 0x6e && (frames as i16) < 0xa { 0x8000 } else { 0x7800 };
        let angle = angle.wrapping_add(4) & 0x1ff;
        let pair = (angle as usize & 0x7f) * 2;
        let part = |i: usize| (self.tables[pair + i] as u32 * radius as u32 / one) as i16;
        let (a, b) = (part(0), part(1));
        let (dx, dy) = match angle >> 7 {
            0 => (a, b.wrapping_neg()),
            1 => (b, a),
            2 => (a.wrapping_neg(), b),
            _ => (b.wrapping_neg(), a.wrapping_neg()),
        };
        (dx.wrapping_add(0x4b0), dy.wrapping_add(0xd0), angle)
    }
}

/// `track_music3_tone_arm` (`0x419c3`).
pub fn tone_arm(c: &mut Ctx) {
    world_sprite(c, 0x4b4, 0x180, 0x70);
    world_sprite(c, 0x4d4, 0x18b, 0x71);
    world_sprite(c, 0x4f4, 0x18b, 0x71);
    world_sprite(c, 0x513 + (c.race_frame >> 3 & 1) as i16, 0x188, 0x72);
}

/// `track_music3_record` (`0x3d319`).
pub fn record(c: &mut Ctx) {
    if let Some((cam, _)) = c.view {
        let near = cam.x > 0x2f8 && cam.y < 0x172;
        if near && c.state.sound == 0 {
            c.events.push(SfxEvent::RestartEngines);
        }
        c.state.sound = near as u16;
    }
    let r = &mut c.state.record;
    if r.tables.is_empty() {
        return;
    }
    let mut last_frames = 0; // 0x81061 keeps the value of the last car on the record
    for (i, car) in c.cars.iter_mut().enumerate() {
        if car.surface != 0x38 {
            if r.frames[i] != 0 {
                // 0x3d41a: thrown off.
                car.travel_angle = r.angle[i] << 1;
                car.speed = 0x180;
                r.frames[i] = 0;
            }
            continue;
        }
        last_frames = r.frames[i];
        // 0x3d9c8: without a key pressed the car keeps its place on the record.
        let (angle, radius) = if c.controls[i] == 0 && r.frames[i] != 0 {
            (r.angle[i], (r.radius[i] as i16).min(0x6e) as u16)
        } else {
            r.polar(car.x, car.y)
        };
        let (x, y, angle) = r.position(angle, radius, r.frames[i]);
        (car.x, car.y) = (x, y);
        r.radius[i] = radius;
        if r.frames[i] != 0 && angle >> 4 != r.angle[i] >> 4 && c.controls[i] & 0xc == 0 {
            car.direction = car.direction.wrapping_add(1) & 0x1f;
        }
        r.angle[i] = angle;
        r.frames[i] = r.frames[i].wrapping_add(1);
    }

    c.state.vars[0] = c.state.vars[0].wrapping_add(4) & 0x1ff;
    let turned = c.state.vars[0];
    for (radius, ahead, shape) in [
        (0x14, 0, 0x73),
        (0x14, 0x32, 0x74),
        (0x14, 0x64, 0x75),
        (0x50, 0, 0x76),
        (0x64, 0, 0x76),
        (0x6e, 0x190, 0x76),
        (0x20, 0xc8, 0x77),
    ] {
        let (x, y, _) = c.state.record.position((turned + ahead) & 0x1ff, radius, last_frames);
        world_sprite(c, x.wrapping_add(0x8c), y.wrapping_add(0x8c), shape);
    }
}

// ── tracks 6 and 33, hot surface ────────────────────────────────────────────────────────────

/// `update_hot_surface` (`0x3dfee`). Its variables are eight puffs of steam: x, y, step.
fn hot_surface(c: &mut Ctx) {
    for car in 0..MAX_CARS {
        if c.hot_counters[car] & 3 == 3 && c.cars[car].on_screen != 0 {
            // 0x3e22d: take the first free puff; without one there is no sound either.
            if let Some(puff) = c.state.vars[..24].chunks_exact_mut(3).find(|p| p[2] == 0) {
                puff[0] = c.cars[car].x.wrapping_add(0x88) as u16;
                puff[1] = c.cars[car].y.wrapping_add(0x88) as u16;
                puff[2] = 1;
                sfx(c, 0x85);
            }
        }
    }
    for (car, hot) in c.cars.iter_mut().zip(c.hot_counters.iter_mut()) {
        if *hot as i16 > 0x14 {
            if (car.state as i16) < 0x21 {
                car.state = 0x3b;
            }
        } else if car.surface != 0x44 {
            *hot = 0;
        }
    }
    for puff in (0..24).step_by(3) {
        let [x, y, mut step] = [0, 1, 2].map(|i| c.state.vars[puff + i]);
        if step == 0 {
            continue;
        }
        if c.race_frame & 3 == 0 {
            step = step.wrapping_add(1);
            if step == 7 {
                c.state.vars[puff + 2] = 0;
                continue;
            }
            c.state.vars[puff + 2] = step;
        }
        kitchen_sprite(c, x as i16, y as i16, step.wrapping_add(0x71), 0x10);
    }
}

/// `track_kitchen1_hob` (`0x3dfae`).
pub fn hob(c: &mut Ctx) {
    hot_surface(c);
    for (ring, later) in [(0, 0), (0x180, 0x14), (0x300, 0x28)] {
        // `animate_hob_ring` (0x3e263); the table 0x7cda8 holds each brightness for 8 frames.
        let step = (c.race_frame.wrapping_add(later) & 0x7e) as usize >> 1;
        let glow = [3, 2, 1, 0, 0, 1, 2, 3][step >> 3];
        for column in 0..6 {
            let first = 0x104 + 2 * glow + 10 * column as u16;
            tile(c, ring + 0xd8e + 2 * column, first);
            tile(c, ring + 0xe0e + 2 * column, first + 1);
        }
    }
}

/// `track_kitchen2` (`0x3e2f4`).
pub fn toasters(c: &mut Ctx) {
    hot_surface(c);
    for (y, later) in [(0x158, 0x10), (0x178, 0x13), (0x278, 0x10), (0x298, 0x13)] {
        let tremble = (c.race_frame.wrapping_add(later) & 0xf) >> 3;
        kitchen_sprite(c, 0x3e6 + tremble as i16, y - 1, 0x78, 0x10);
    }
}

// ── track 34, moving platform ───────────────────────────────────────────────────────────────

/// `track_kitchen3_platform` (`0x3e396`). Variables: x, y, ticks with a car on it.
pub fn platform(c: &mut Ctx) {
    let (left, top) = (c.state.vars[0], c.state.vars[1]);
    let on: [bool; MAX_CARS] = std::array::from_fn(|i| {
        // `is_car_on_platform` (0x3e41c).
        let dx = (c.cars[i].x as u16).wrapping_add(0x90).wrapping_sub(left);
        let dy = (c.cars[i].y as u16).wrapping_add(0x90).wrapping_sub(top);
        dx < 0x64 && dy < 0x80
    });
    draw_platform(c);

    // `move_kitchen_platform` (0x3e450).
    let mut step = 0i16;
    if c.race_frame & 7 == 0 {
        step = [0, 0, 1, 0, 1, 0, 0, 0, 0, 0, -1, 0, -1, 0, 0, 0][(c.race_frame & 0x78) as usize >> 3];
    }
    let vars = &mut c.state.vars;
    if !on.contains(&true) {
        vars[2] = 0;
        if vars[0] as i16 > 0x2e2 {
            step -= 1;
        }
    } else if (vars[2] as i16) < 0x32 {
        vars[2] += 1;
    } else {
        vars[2] = 0xc8;
        if (vars[0] as i16) < 0x3fe {
            step += 1;
        }
    }
    vars[0] = vars[0].wrapping_add_signed(step);
    for (car, on) in c.cars.iter_mut().zip(on) {
        if on {
            car.x = car.x.wrapping_add(step);
        } else if car.x > 0x252 && car.x < 0x3ce && car.y > 0xaf && car.y < 0x1d2 && car.state < 0x20 {
            car.state = 0x20;
        }
    }
}

/// `draw_kitchen_platform` (`0x3e66f`). Left out: the platform's picture is also copied, shifted by
/// `x & 31` pixels, into the tile graphics.
fn draw_platform(c: &mut Ctx) {
    let (x, y) = (c.state.vars[0] as i16, c.state.vars[1] as i16);
    let column = (x.wrapping_sub(0x2e0) as u16 >> 5) as i32;
    let at = |down: i32, across: i32| column * 0x80 + 0x914 + down * 0x80 + across * 2;
    if column != 0 {
        (0..5).for_each(|i| tile(c, at(0, i), 0xf3));
    }
    for (i, tiles) in [
        [0x102, 0x103, 0x120],
        [0x10c, 0x10d, 0x12a],
        [0x10c, 0x10d, 0x12a],
        [0x10c, 0x10d, 0x12a],
        [0x116, 0x117, 0x134],
    ]
    .into_iter()
    .enumerate()
    {
        for (down, t) in tiles.into_iter().enumerate() {
            tile(c, at(down as i32 + 1, i as i32), t);
        }
    }
    if column < 9 {
        for (i, t) in [0x121, 0x12b, 0x12b, 0x12b, 0x135].into_iter().enumerate() {
            tile(c, at(4, i as i32), t);
        }
    }
    if column < 8 {
        (0..5).for_each(|i| tile(c, at(5, i), 0xf3));
    }

    let shape = 0x73 + (c.race_frame as u16 & 0xf) / 4;
    if x > 0x2e9 {
        kitchen_sprite(c, x - 8, y - 4, shape, 0x10);
        kitchen_sprite(c, x - 8, y + 0x78, shape, 0x12);
    }
    if x < 0x3f8 {
        kitchen_sprite(c, x + 0x56, y - 4, shape, 0x11);
        kitchen_sprite(c, x + 0x56, y + 0x78, shape, 0x13);
    }
}

// ── tracks 8, 9 and 10, animated tiles ──────────────────────────────────────────────────────

/// `track_decorat2_animate_tiles` (`0x3a48d`).
pub fn decorat2_tiles(c: &mut Ctx) {
    let first = 0x104 + (c.race_frame as u16 & 3) / 2;
    for row in 0..6 {
        tile(c, 0xe30 + row * 0x80, first);
        tile(c, 0xe32 + row * 0x80, first + 2);
    }
}

/// One belt of 3 by 5 tiles (`0x3a78f`, `0x3a6d1`); `line` is the length of a map row in bytes.
fn belt(c: &mut Ctx, at: i32, line: i32) {
    let frame = 0x104 + (c.race_frame as u16 & 7) / 2;
    for (column, add) in [0, 4, 10].into_iter().enumerate() {
        let at = at + 2 * column as i32;
        for row in 0..3 {
            tile(c, at + row * line, frame + add);
        }
        tile(c, at - line, frame + add + 20);
        tile(c, at + 3 * line, frame + add + 40);
    }
}

/// `track_dining2_conveyors` (`0x3a777`).
pub fn dining2_conveyors(c: &mut Ctx) {
    c.state.conveyor = 1;
    belt(c, 0xa92, 0x70);
    belt(c, 0xae0, 0x70);
}

/// `track_dining3_conveyors` (`0x3a5fc`).
pub fn dining3_conveyors(c: &mut Ctx) {
    c.state.conveyor = 1;
    for at in [0x1194, 0x1f54, 0x10c4, 0x2386] {
        belt(c, at, 0xa0);
    }
    // 0x3a62d: a block of 12 tiles flashes.
    let first = if c.race_frame & 0x10 == 0 { 0x140 } else { 0x154 };
    let order = [0, 0xa0, -0x9e, 2, 0xa2, 0x142, -0x9c, 4, 0xa4, 0x144, 6, 0xa6];
    for (i, at) in order.into_iter().enumerate() {
        tile(c, 0x1ac4 + at, first + i as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{run_a, run_b, TrackCode};
    use super::*;
    use crate::rng::Rng;
    use crate::sim::{car::Cars, speech::Speech};

    struct World {
        state: TrackCode,
        cars: Cars,
        hot: [u16; MAX_CARS],
        events: Vec<SfxEvent>,
    }

    impl World {
        fn new(vars: &[u16]) -> Self {
            let state = TrackCode::with_start_values(vars);
            World { state, cars: Default::default(), hot: [0; MAX_CARS], events: Vec::new() }
        }

        fn run(&mut self, track: u16, race_frame: u32, run: fn(&mut Ctx)) {
            run(&mut Ctx {
                track,
                state: &mut self.state,
                cars: &mut self.cars,
                active: &[true; MAX_CARS],
                round: &mut Default::default(),
                rng: &mut Rng::new_race(),
                speech: &mut Speech::default(),
                events: &mut self.events,
                hot_counters: &mut self.hot,
                controls: &[0; MAX_CARS],
                race_frame,
                start_freeze: 0,
                num_players: 1,
                time_trial: false,
                view: None,
            });
        }
    }

    #[test]
    fn a_piano_key_sounds_once_while_a_car_stays_on_it() {
        let mut w = World::new(&[]);
        (w.cars[0].x, w.cars[0].y) = (0x44f, 0x130);
        (0..20).for_each(|f| w.run(22, f, run_b));
        assert_eq!(w.events, [SfxEvent::PlaySfx(0xa)]);
        assert_eq!(w.state.vars[0], 4);
    }

    #[test]
    fn a_lowered_mallet_throws_a_car() {
        // The first swing is at its lowest point after eight ticks.
        let mut w = World::new(&[1184, 352, 0, 0, 0, 9, 912, 1344, 35, 0, 1, 99]);
        w.state.mallet_tunes = [vec![0, 16, 0xff, 0], vec![0, 16, 0xff, 0]];
        (w.cars[0].x, w.cars[0].y) = (1184 - 0x80, 352 - 0x80);
        w.run(23, 0, run_a);
        assert_eq!((w.cars[0].vertical_speed, w.cars[0].speed), (0, 0));
        w.run(23, 1, run_a);
        assert_eq!((w.cars[0].vertical_speed, w.cars[0].speed), (8, 0xc8));
        assert_eq!(w.cars[1].speed, 0);
        assert_eq!(w.events.len(), 1);
    }

    #[test]
    fn the_platform_waits_50_ticks_then_carries_the_car() {
        let mut w = World::new(&[738, 396, 0]);
        (w.cars[0].x, w.cars[0].y) = (738 - 0x90 + 10, 396 - 0x90 + 10);
        (w.cars[1].x, w.cars[1].y) = (0x3a0, 0x100);
        let x = w.cars[0].x;
        (1..=50).for_each(|_| w.run(34, 1, run_b));
        assert_eq!((w.cars[0].x, w.state.vars[0]), (x, 738));
        (1..=5).for_each(|_| w.run(34, 1, run_b));
        assert_eq!((w.cars[0].x, w.state.vars[0]), (x + 5, 743));
        assert_eq!(w.cars[1].state, 0x20, "a car in the gap falls");
    }

    #[test]
    fn the_hob_burns_a_car_after_more_than_20_ticks_and_steams() {
        let mut w = World::new(&[]);
        w.cars[0].surface = 0x44;
        w.cars[0].on_screen = 1;
        for tick in 1..=21 {
            assert_eq!(w.cars[0].state, 0);
            w.hot[0] = tick;
            w.run(33, 1, run_b);
        }
        assert_eq!(w.cars[0].state, 0x3b);
        assert_eq!(w.events, [SfxEvent::PlaySfx(0x85); 5]);
    }

    #[test]
    fn belts_write_the_tiles_of_the_original() {
        let mut w = World::new(&[]);
        w.run(8, 6, run_b);
        assert_eq!((w.state.conveyor, w.state.patches.len()), (1, 30));
        for (offset, t) in [(0xa92, 0x107), (0xa94, 0x10b), (0xa22, 0x11b), (0xae0 + 0x154, 0x139)] {
            assert!(w.state.patches.contains(&MapPatch::Picture { offset, tile: t }), "{offset:#x}");
        }
    }
}
