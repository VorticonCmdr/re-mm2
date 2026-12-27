//! Per-car update dispatch, car-height (jump/landing) step, wheel-smoke spawn, and wall collision.
//!
//! This is the per-car step that wraps the already-ported motion physics ([`super::physics`] via
//! [`super::race::step_car_motion`]). In the original there are four identical wrappers,
//! `update_car_p1`..`update_car_p4` (`0x157ab`/`0x15a0b`/`0x15c57`/`0x15ea3`) — one per car — that
//! copy a car's state into the "current car" scratch slots, call `update_car_height` (`0x160ef`) and
//! `update_car_motion` (`0x16210`), then copy back. They are folded here into one [`update_car`]
//! with a car-index parameter (exactly as `draw_car` folds its four).
//!
//! The tables [`HEIGHT_DELTA`] (`0x78fa8`), [`WHEEL_SMOKE_OFFSETS`] (`0x78ea8`) and [`TURN_CORNER_TABLE`]
//! (`0x74480`) are copies from the program; the map comes through [`CollisionMap`].

// mm2_fn 0x157ab  update_car_p1  (folded p1..p4 → update_car)
// mm2_fn 0x15a0b  update_car_p2
// mm2_fn 0x15c57  update_car_p3
// mm2_fn 0x15ea3  update_car_p4
// mm2_fn 0x160ef  update_car_height
// mm2_fn 0x17f20  check_turn_blocked
// mm2_fn 0x1732d  check_wall_left
// mm2_fn 0x17625  check_wall_right
// mm2_fn 0x1791d  check_wall_up
// mm2_fn 0x17c15  check_wall_down

use super::car::CarState;
use super::physics::{self, Controls, Probe, WallKind};
use super::race::{step_car_motion, MoveEnv};

// ───────────────────────────────────────────────────────────────────────────────────────────
// Static data tables (read byte-for-byte from the shipped image).
// ───────────────────────────────────────────────────────────────────────────────────────────

/// `0x78fa8`: vertical-step magnitude for a `|vertical_speed|` of `0..=63`. `update_car_height`
/// indexes it by the (decremented) vertical speed; speeds past 63 cap at 8. Roughly
/// `round(sqrt(2*v))`-shaped — the pixel height change for that vertical speed.
#[rustfmt::skip]
pub const HEIGHT_DELTA: [u8; 64] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 4, 5,
    5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 8, 8,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
];

/// `0x78ea8`: per-direction left/right wheel offsets for `add_wheel_smoke`, 32 directions × 4
/// words `(left_dx, left_dy, right_dx, right_dy)`. Indexed by `(direction & 0x1f) * 4`.
#[rustfmt::skip]
pub const WHEEL_SMOKE_OFFSETS: [i16; 128] = [
    8, 25, 17, 25,   5, 23, 15, 25,   4, 22, 14, 25,   2, 21, 11, 26,
    1, 16, 7, 23,    0, 13, 5, 21,    0, 12, 3, 20,    0, 10, 2, 19,
    0, 9, 0, 17,     0, 15, 2, 6,     0, 13, 3, 5,     0, 12, 5, 4,
    1, 9, 7, 2,      2, 4, 11, -1,    4, 3, 14, 0,     5, 2, 15, 0,
    8, 0, 17, 0,     19, 2, 9, 0,     20, 3, 10, 0,    22, 4, 13, -1,
    23, 9, 17, 2,    24, 12, 19, 4,   24, 13, 21, 5,   24, 15, 22, 6,
    25, 8, 25, 16,   24, 10, 22, 19,  24, 12, 21, 20,  24, 13, 19, 21,
    23, 16, 17, 23,  22, 21, 13, 26,  20, 22, 10, 25,  19, 23, 9, 25,
];

/// `0x74480`: per-direction car-outline data, 32 directions × 20 words (40 bytes). The four car
/// corners [`check_turn_blocked`] tests live at word offsets `2,3` / `8,9` / `12,13` / `18,19`
/// within each direction's row (the other words are the full outline used elsewhere). Added to the
/// car position, these give the corner pixel coordinates.
#[rustfmt::skip]
pub const TURN_CORNER_TABLE: [i16; 640] = [
    16, 4, 22, 6, 24, 14, 24, 22, 22, 28, 16, 28, 10, 28, 8, 22, 8, 14, 10, 6,
    18, 6, 24, 8, 24, 14, 22, 22, 20, 30, 14, 28, 8, 26, 8, 20, 10, 12, 12, 6,
    20, 6, 26, 8, 26, 16, 22, 24, 18, 28, 12, 28, 8, 26, 8, 18, 10, 10, 14, 4,
    22, 6, 26, 10, 24, 18, 20, 26, 14, 30, 10, 26, 6, 24, 8, 18, 10, 10, 16, 4,
    24, 8, 28, 12, 24, 20, 18, 26, 12, 28, 8, 24, 4, 20, 6, 14, 12, 8, 20, 4,
    26, 10, 28, 16, 24, 22, 16, 24, 10, 26, 6, 22, 4, 18, 8, 12, 16, 8, 20, 6,
    28, 12, 28, 18, 22, 22, 14, 24, 8, 26, 6, 20, 4, 14, 10, 12, 18, 8, 24, 8,
    28, 14, 28, 20, 22, 24, 14, 24, 6, 24, 4, 18, 4, 12, 10, 10, 18, 8, 26, 10,
    28, 16, 26, 22, 18, 24, 12, 24, 4, 24, 4, 16, 4, 10, 12, 10, 18, 10, 26, 12,
    28, 18, 26, 24, 18, 24, 10, 22, 4, 20, 4, 14, 6, 8, 14, 8, 22, 10, 28, 14,
    28, 20, 24, 26, 18, 24, 10, 22, 4, 18, 6, 12, 8, 8, 14, 8, 22, 10, 28, 14,
    26, 24, 20, 28, 16, 24, 8, 22, 4, 16, 6, 10, 10, 6, 16, 8, 24, 12, 28, 18,
    24, 26, 20, 28, 12, 24, 6, 20, 4, 12, 8, 8, 12, 6, 18, 8, 24, 14, 28, 20,
    22, 26, 16, 28, 10, 24, 8, 16, 6, 10, 10, 6, 14, 4, 20, 8, 24, 16, 26, 22,
    20, 28, 14, 28, 10, 22, 8, 14, 8, 8, 12, 6, 18, 4, 22, 10, 26, 18, 26, 24,
    18, 28, 12, 28, 10, 22, 8, 14, 8, 6, 14, 4, 20, 4, 22, 10, 24, 18, 24, 24,
    16, 28, 10, 26, 8, 20, 8, 12, 10, 6, 16, 4, 22, 6, 24, 12, 24, 20, 22, 26,
    12, 28, 6, 24, 6, 18, 8, 10, 10, 4, 16, 4, 22, 6, 12, 14, 22, 22, 18, 28,
    10, 28, 6, 24, 6, 18, 8, 10, 12, 4, 18, 6, 24, 8, 22, 14, 20, 22, 16, 28,
    8, 26, 6, 22, 6, 16, 10, 8, 16, 4, 20, 6, 26, 10, 24, 16, 20, 24, 16, 28,
    6, 26, 4, 20, 8, 14, 12, 8, 20, 6, 24, 8, 26, 12, 24, 20, 18, 24, 12, 28,
    4, 24, 2, 18, 8, 12, 14, 8, 22, 6, 24, 10, 28, 16, 22, 22, 16, 24, 10, 28,
    4, 20, 2, 14, 8, 10, 16, 8, 24, 8, 26, 12, 28, 18, 22, 22, 14, 24, 6, 26,
    4, 18, 4, 14, 10, 10, 18, 8, 24, 8, 26, 14, 28, 20, 22, 22, 14, 24, 6, 24,
    4, 16, 4, 12, 12, 10, 20, 10, 26, 10, 28, 16, 26, 24, 20, 24, 12, 24, 4, 22,
    4, 14, 6, 10, 14, 8, 22, 10, 28, 12, 26, 18, 24, 24, 18, 24, 10, 24, 4, 10,
    4, 12, 6, 8, 14, 8, 22, 12, 28, 14, 26, 20, 24, 26, 16, 24, 8, 22, 2, 18,
    4, 10, 10, 6, 16, 8, 22, 12, 28, 18, 24, 22, 22, 26, 14, 24, 8, 22, 2, 16,
    6, 8, 12, 4, 18, 8, 24, 14, 26, 20, 24, 24, 20, 26, 12, 26, 8, 20, 4, 12,
    8, 6, 16, 4, 20, 10, 24, 18, 26, 24, 20, 26, 16, 30, 10, 26, 6, 18, 6, 10,
    10, 6, 16, 4, 20, 10, 22, 18, 24, 26, 18, 28, 12, 28, 8, 24, 6, 16, 6, 8,
    12, 6, 18, 6, 22, 12, 22, 20, 22, 26, 16, 28, 10, 30, 8, 22, 6, 14, 6, 8,
];

// ───────────────────────────────────────────────────────────────────────────────────────────
// update_car_height — the airborne / landing height step.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Advance one tick of a car's vertical motion (`update_car_height` `0x160ef`), operating on
/// `car.vertical_speed` and `car.height`.
///
/// On the ground and still (`vertical_speed == 0 && height == 0`) it does nothing. Otherwise gravity
/// drops `vertical_speed` by 1 (`0x16109`); the height then changes by [`HEIGHT_DELTA`] indexed by
/// `|vertical_speed|` (positive speed raises, negative lowers; magnitudes past 63 cap at ±8). If the
/// new height would go below 0 the car **lands and bounces**: the new `vertical_speed` is
/// `|v|/2 − cut`, where `cut = |v|/4` for a *quarter* bounce (tracks 3, 22, 23, 24) or `|v|/32`
/// otherwise — i.e. a quarter of the impact speed, or just under half (`docs/physics.md`,
/// `0x1618b`). Returns `true` on the tick the car lands.
///
/// The caller plays the landing sound (`0x161b1`).
/// `quarter_bounce` is `[0x82c45]`: a quarter of the speed is left, otherwise just under half.
pub fn update_car_height(car: &mut CarState, quarter_bounce: bool) -> bool {
    if car.vertical_speed == 0 && car.height == 0 {
        return false;
    }
    car.vertical_speed = car.vertical_speed.wrapping_sub(1); // gravity

    let v = car.vertical_speed;
    let delta: i16 = if v >= 0 {
        if v > 0x3f {
            8
        } else {
            HEIGHT_DELTA[v as usize] as i16
        }
    } else {
        let a = -(v as i32);
        if a > 0x3f {
            -8
        } else {
            -(HEIGHT_DELTA[a as usize] as i16)
        }
    };

    let bx = car.height as i32 + delta as i32;
    if bx >= 0 {
        car.height = bx as i16;
        return false;
    }
    // Landed: bounce.
    let a = -(car.vertical_speed as i32);
    let cut = if quarter_bounce { a >> 2 } else { a >> 5 };
    car.vertical_speed = ((a >> 1) - cut) as i16;
    car.height = 0;
    true
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Wall collision — check_turn_blocked and the four directional wall tests.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// The track collision map the wall tests read (the surface data reached through `[0x82693]` /
/// `[0x82697]`). An implementation owns the loaded track's map and its tile stride; the ports below
/// supply the pixel coordinates and the documented classification.
pub trait CollisionMap {
    /// Coarse tile surface code at world pixel `(x, y)` (the `[0x82693]` byte; the game's tile index
    /// is `((x>>5)<<1)*map_height + ((y>>5)<<1)`). Returned as `i8` so the high-bit test matches the
    /// `OR AL,AL; JS` candidate check. Codes `0x00..=0x20` are never walls (`docs/physics.md`).
    fn tile_code(&self, x: i16, y: i16) -> i8;

    /// Fine 8×8 sub-cell wall test (`is_wall` `0x180b0`): is the sub-cell of this coarse `code` at
    /// `(x, y)` a wall? Walls are the sub-codes `0x20` and `0x2c..=0x37`.
    fn is_wall(&self, code: i8, x: i16, y: i16) -> bool;

    /// Fine wall test returning the surface angle + kind (`0x35aec`): `Some((angle, kind))` when the
    /// sub-cell is a wall, where `angle` (0..1024) is the wall surface's angle and `kind`
    /// distinguishes a cardinal (horizontal/vertical) wall from a slanted one. The angle lookup for
    /// slanted pieces is the surface-geometry subsystem (the `[0x8164d]` handler table); a map
    /// implementation provides it. Default: classify sub-code `0x20` as a cardinal wall at `0`, any
    /// other wall sub-code as slanted at `0` (angle unknown without the geometry tables).
    fn wall_hit(&self, code: i8, x: i16, y: i16) -> Option<(u16, WallKind)> {
        if self.is_wall(code, x, y) {
            Some((0, WallKind::Slanted))
        } else {
            None
        }
    }
}

/// Coarse pre-filter shared by every wall test (`OR AL,AL; JS …; CMP AL,0x20; JLE skip`): a tile is a
/// wall *candidate* when its code is negative (≥ `0x80`) or greater than `0x20`; codes `0x00..=0x20`
/// are never walls.
#[inline]
fn is_wall_candidate(code: i8) -> bool {
    !(0..=0x20).contains(&code)
}

/// Which way the car was moving when a wall is tested, fixing the post-hit push direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallSide {
    /// `check_wall_left` (`0x1732d`): moving left; a hit pushes the car **+3 px right**.
    Left,
    /// `check_wall_right` (`0x17625`): moving right; a hit pushes **−3 px left**.
    Right,
    /// `check_wall_up` (`0x1791d`): moving up; a hit pushes **+3 px down**.
    Up,
    /// `check_wall_down` (`0x17c15`): moving down; a hit pushes **−3 px up**.
    Down,
}

impl WallSide {
    #[inline]
    fn push(self) -> (i16, i16) {
        match self {
            WallSide::Left => (3, 0),  // 0x1759a ADD car_x,3
            WallSide::Right => (-3, 0),
            WallSide::Up => (0, 3),
            WallSide::Down => (0, -3),
        }
    }
}

/// The outline points of the car's leading edge, as point numbers in its [`TURN_CORNER_TABLE`] row.
/// The game stores one list per side (`0x73e80` up, `0x74000` right, `0x74180` down, `0x74300`
/// left); they are the same list, rotated by a quarter turn per side.
fn edge_points(side: WallSide, facing: u16) -> &'static [usize] {
    let quarter = match side {
        WallSide::Up => 0,
        WallSide::Right => 8,
        WallSide::Down => 16,
        WallSide::Left => 24,
    };
    match facing.wrapping_sub(quarter) & 0x1f {
        0 => &[0, 1, 9],
        1..=7 => &[0, 1, 6, 7, 8, 9],
        8 => &[6, 7, 8, 9],
        9..=15 => &[4, 5, 6, 7, 8, 9],
        16 => &[4, 5, 6],
        17..=23 => &[1, 2, 3, 4, 5, 6],
        24 => &[1, 2, 3, 4],
        _ => &[0, 1, 2, 3, 4, 9],
    }
}

/// Angle of the wall piece `code` at pixel `(x, y)`, or `None` if that pixel is not part of it
/// (`get_wall_angle` `0x35aec` and its handlers `0x1a8ad..0x1ab52`). Some pieces only count when
/// approached from one side.
pub fn wall_angle(side: WallSide, code: u8, x: i16, y: i16) -> Option<u16> {
    use WallSide::*;
    let (x, y) = (x & 6, y & 6);
    let (hit, angle) = match code {
        0x20 => (true, if matches!(side, Left | Right) { 0 } else { 0x100 }),
        0x24 | 0x25 | 0x26 if side == Down => (true, 0x100),
        0x29 | 0x2a | 0x2b if side == Up => (true, 0x100),
        0x24 | 0x27 | 0x29 if side == Right => (true, 0),
        0x26 | 0x28 | 0x2b if side == Left => (true, 0),
        0x2c => (x + y == 6, 0x80),
        0x2d => (x == y, 0x180),
        0x2e => (matches!(x - 2 * y, 0 | 2), 0x155),
        0x2f => (matches!(2 * y - x, 6 | 8), 0x155),
        // 0x1a9b4 also accepts 14, but returns with the "no wall" flag still set.
        0x30 => (x + 2 * y < 12, 0xab),
        0x31 => (matches!(x + 2 * y, 4 | 6), 0xab),
        0x32 => (matches!(y - 2 * x, 0 | 2), 0x1ab),
        0x33 => (matches!(2 * x - y, 6 | 8), 0x1ab),
        0x34 => (matches!(2 * x + y, 4 | 6), 0x55),
        0x35 => (matches!(2 * x - y, 6 | 8), 0x55),
        0x36 if matches!(side, Up | Down) => (y == 2, 0x100),
        0x37 if matches!(side, Left | Right) => (x == 2, 0),
        _ => (false, 0),
    };
    hit.then_some(angle)
}

/// Point `n` of the car's outline when it faces `facing`, in world pixels.
fn outline_point(car: &CarState, facing: u16, n: usize) -> (i16, i16) {
    let at = (facing & 0x1f) as usize * 20 + n * 2;
    (car.x.wrapping_add(TURN_CORNER_TABLE[at]), car.y.wrapping_add(TURN_CORNER_TABLE[at + 1]))
}

/// Exact `check_wall_left/right/up/down`: test the leading edge after a pixel step and bounce.
/// `cell` gives the map tile and the surface code under a pixel; `facing` is the direction from
/// before this tick's steering, which a hit restores (`[0x81141]`).
fn check_wall_edge<C>(car: &mut CarState, side: WallSide, facing: u16, min_bounce: &[i16; 4], cell: &C) -> bool
where
    C: Fn(i16, i16) -> (i8, u8),
{
    let hit = edge_points(side, car.state).iter().find_map(|&n| {
        let (x, y) = outline_point(car, car.state, n);
        let (tile, code) = cell(x, y);
        if is_wall_candidate(tile) { wall_angle(side, code, x, y) } else { None }
    });
    let Some(angle) = hit else { return false };
    let (dx, dy) = side.push();
    car.x = car.x.wrapping_add(dx);
    car.y = car.y.wrapping_add(dy);
    let kind = if angle == 0 || angle == 0x100 { WallKind::Cardinal } else { WallKind::Slanted };
    let min_speed = min_bounce[match side {
        WallSide::Left => 0,
        WallSide::Right => 1,
        WallSide::Up => 2,
        WallSide::Down => 3,
    }];
    physics::wall_bounce_at_least(car, angle, kind, min_speed);
    car.direction = facing;
    true
}

/// Exact `move_car_pixels` (`0x16b60`): move `steps` pixels, y before x. Walls are only tested on
/// every second pixel (odd positions going up or left, even ones going down or right), and the
/// walk ends at the first hit. Returns whether there was one (`0x816ff`).
pub fn move_car_with_walls<C>(
    car: &mut CarState,
    steps: i32,
    counter: &mut u16,
    facing: u16,
    min_bounce: &[i16; 4],
    cell: C,
) -> bool
where
    C: Fn(i16, i16) -> (i8, u8),
{
    let (comp_x, comp_y, sx, sy) = physics::walk_components(car.travel_angle);
    let walls = car.height < physics::WALL_IGNORE_HEIGHT && car.vertical_speed < physics::WALL_IGNORE_VSPEED;
    for _ in 0..steps {
        let n = *counter as i32;
        *counter = counter.wrapping_add(1);
        let moves = |comp: i32| (comp * (n + 1)) >> 8 != (comp * n) >> 8;
        car.walk_word = (comp_y * n) as u16 & 0xff00; // 0x16c56
        if moves(comp_y) {
            car.y = car.y.wrapping_add(sy as i16);
            let (side, odd) = if sy < 0 { (WallSide::Up, 1) } else { (WallSide::Down, 0) };
            if walls && car.y & 1 == odd && check_wall_edge(car, side, facing, min_bounce, &cell) {
                return true;
            }
        }
        if moves(comp_x) {
            car.x = car.x.wrapping_add(sx as i16);
            let (side, odd) = if sx < 0 { (WallSide::Left, 1) } else { (WallSide::Right, 0) };
            if walls && car.x & 1 == odd && check_wall_edge(car, side, facing, min_bounce, &cell) {
                return true;
            }
        }
    }
    false
}

/// Exact `check_turn_blocked` (`0x17f20`) over the same `cell` lookup. The original's tile filter
/// differs per corner: the second also tests tile `0x20`, the fourth skips tiles from `0x80` up.
pub fn turn_blocked<C>(car: &CarState, facing: u16, cell: C) -> bool
where
    C: Fn(i16, i16) -> (i8, u8),
{
    [1, 4, 6, 9].into_iter().enumerate().any(|(corner, n)| {
        let (x, y) = outline_point(car, facing, n);
        let (tile, code) = cell(x, y);
        let candidate = match corner {
            1 => !(0..0x20).contains(&tile),
            3 => tile > 0x20,
            _ => is_wall_candidate(tile),
        };
        candidate && super::surface_more::is_wall_code(code)
    })
}

/// Build a [`Probe`] for a pixel from a [`CollisionMap`] (the coarse filter + [`CollisionMap::wall_hit`]).
pub fn wall_probe<M: CollisionMap>(map: &M, x: i16, y: i16) -> Probe {
    let code = map.tile_code(x, y);
    if !is_wall_candidate(code) {
        return Probe::Open;
    }
    match map.wall_hit(code, x, y) {
        Some((angle, kind)) => Probe::Wall { angle, kind },
        None => Probe::Open,
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// update_car — the per-car dispatch (update_car_p1..p4, folded).
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Per-tick context for [`update_car`] that the race layer supplies (the per-track / per-round flags
/// the four wrappers read from globals).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarUpdateCtx {
    /// `[0x82c73]` nonzero: a water track, where a `car_state` of `0x23` (hole-fall step) becomes
    /// `0x2e` (the water splash step) at `0x1581f`.
    pub water_track: bool,
    /// Tracks 3/22/23/24: the landing bounce keeps only a quarter of the impact speed (else just
    /// under half); passed to [`update_car_height`].
    pub quarter_bounce: bool,
    /// Single-player and this car has finished (`car_count == 1 && car_laps_left == 0`, `0x157ab`):
    /// the car coasts — `car_speed -= 4` each tick and the accelerate/brake controls are masked off.
    pub finished_coasting: bool,
}

/// What [`update_car`] did this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarUpdate {
    /// Normal drive: height + motion ran. `landed` is true on the tick the car touched down.
    Normal { landed: bool },
    /// `car_state` in `0x20..0x24`: the respawn-drift step (`CALL 0x35d13`) owns motion — a seam.
    RespawnDrift,
    /// `car_state >= 0x24`: crashed/out/reappearing — no motion this tick (`0x1583a`).
    Skipped,
}

/// One per-car update (`update_car_p1`..`update_car_p4` folded, `0x157ab`). Runs, in order:
/// 1. the single-player finish coast (`0x157ab`): if `ctx.finished_coasting`, drop speed by 4 and
///    mask the accelerate/brake controls (the car rolls to a stop). The finish-order list write
///    (`0x8106d`) is a seam.
/// 2. the water-splash state fix-up (`0x1581f`): on a water track, `car_state 0x23 → 0x2e`.
/// 3. the `car_state` gates (`0x15832`): `>= 0x24` → no motion; `0x20..0x24` → respawn-drift seam.
/// 4. for a driving car (`state < 0x20`): [`update_car_height`] then the motion step
///    ([`step_car_motion`], which wraps `update_car_motion` `0x16210`).
pub fn update_car<E: MoveEnv>(
    car: &mut CarState,
    idx: usize,
    controls: Controls,
    env: &E,
    ctx: CarUpdateCtx,
) -> CarUpdate {
    let mut controls = controls;

    // 1. Finished (single player): coast to a stop. (0x157fa..0x1580d)
    if ctx.finished_coasting {
        if car.speed != 0 {
            car.speed = car.speed.wrapping_sub(4);
        }
        // AND control byte, 0x8f: clears accelerate (0x10) and brake (0x40).
        controls.accelerate = false;
        controls.brake = false;
    }

    // 2. Water-splash fix-up. (0x1581f)
    if ctx.water_track && car.state == 0x23 {
        car.state = 0x2e;
    }

    // 3. State gates. (0x15832)
    if car.state >= 0x24 {
        return CarUpdate::Skipped;
    }
    if car.state >= 0x20 {
        // 0x1584a: the 0x20..0x23 respawn-drift path (CALL 0x35d13) — owned by the respawn seam.
        return CarUpdate::RespawnDrift;
    }

    // 4. Normal drive: height, then motion.
    let landed = update_car_height(car, ctx.quarter_bounce);
    step_car_motion(car, idx, controls, 1, env);
    CarUpdate::Normal { landed }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A simple grid collision map: a wall wherever `walls(x, y)` is true, at a fixed angle/kind.
    struct GridMap<'a> {
        wall: &'a dyn Fn(i16, i16) -> bool,
        angle: u16,
        kind: WallKind,
    }
    impl CollisionMap for GridMap<'_> {
        fn tile_code(&self, x: i16, y: i16) -> i8 {
            if (self.wall)(x, y) {
                0x24
            } else {
                0x10
            } // 0x10 <= 0x20: never a wall; 0x24: candidate
        }
        fn is_wall(&self, _code: i8, x: i16, y: i16) -> bool {
            (self.wall)(x, y)
        }
        fn wall_hit(&self, _code: i8, x: i16, y: i16) -> Option<(u16, WallKind)> {
            if (self.wall)(x, y) {
                Some((self.angle, self.kind))
            } else {
                None
            }
        }
    }

    fn base_car() -> CarState {
        let mut c = CarState::default();
        c.top_speed = 1024;
        c
    }

    // ── update_car_height ──────────────────────────────────────────────────────────────────

    #[test]
    fn height_still_on_ground_does_nothing() {
        let mut c = base_car();
        assert!(!update_car_height(&mut c, false));
        assert_eq!((c.height, c.vertical_speed), (0, 0));
    }

    #[test]
    fn height_arcs_a_jump_and_lands() {
        let mut c = base_car();
        c.vertical_speed = 10; // launched upward
        let mut max_h = 0;
        let mut landed_tick = None;
        for t in 0..200 {
            let landed = update_car_height(&mut c, false);
            max_h = max_h.max(c.height);
            if landed {
                landed_tick = Some(t);
                break;
            }
        }
        assert!(max_h > 0, "the car rose off the ground");
        assert!(landed_tick.is_some(), "the car came back down");
        assert_eq!(c.height, 0, "sits on the ground after landing");
    }

    #[test]
    fn height_rises_then_falls_monotonic_turnaround() {
        let mut c = base_car();
        c.vertical_speed = 8;
        let h1 = {
            update_car_height(&mut c, false);
            c.height
        };
        let h2 = {
            update_car_height(&mut c, false);
            c.height
        };
        assert!(h2 > h1, "still climbing early in the arc");
    }

    #[test]
    fn landing_bounce_quarter_vs_half() {
        // Fall onto the ground from a set impact speed; compare the two bounce cuts.
        let mk = |quarter: bool| {
            let mut c = base_car();
            c.height = 1;
            c.vertical_speed = -40; // falling fast; gravity makes it -41 this tick
            let landed = update_car_height(&mut c, quarter);
            assert!(landed);
            c.vertical_speed
        };
        let quarter = mk(true); // |v|/2 - |v|/4 == |v|/4
        let half = mk(false); // |v|/2 - |v|/32
        assert!(half > quarter, "just-under-half bounce exceeds the quarter bounce");
        // |v| = 41 after gravity: quarter = 20 - 10 = 10; half = 20 - 1 = 19.
        assert_eq!(quarter, 10);
        assert_eq!(half, 19);
    }

    // ── check_turn_blocked ─────────────────────────────────────────────────────────────────

    // ── check_wall (per side) ──────────────────────────────────────────────────────────────

    #[test]
    fn wall_probe_filters_low_tile_codes() {
        let open = GridMap { wall: &|_x, _y| false, angle: 0, kind: WallKind::Cardinal };
        assert_eq!(wall_probe(&open, 0, 0), Probe::Open);
        let walled = GridMap { wall: &|_x, _y| true, angle: 256, kind: WallKind::Slanted };
        assert_eq!(wall_probe(&walled, 0, 0), Probe::Wall { angle: 256, kind: WallKind::Slanted });
    }

    // ── update_car dispatch ────────────────────────────────────────────────────────────────

    struct NoEnv;
    impl MoveEnv for NoEnv {}

    #[test]
    fn update_car_drives_a_normal_car() {
        let mut c = base_car();
        c.speed = 200;
        c.acceleration = 10;
        c.drag = 3;
        c.grip = 20;
        c.turn_delay = 3;
        let r = update_car(&mut c, 0, Controls { accelerate: true, ..Default::default() }, &NoEnv, CarUpdateCtx::default());
        assert_eq!(r, CarUpdate::Normal { landed: false });
        assert_eq!(c.speed, 200 + 10 - 3, "motion ran: gain = accel - drag");
    }

    #[test]
    fn update_car_skips_crashed_and_respawning() {
        let mut c = base_car();
        c.state = 0x24;
        assert_eq!(update_car(&mut c, 0, Controls::default(), &NoEnv, CarUpdateCtx::default()), CarUpdate::Skipped);
        c.state = 0x21;
        assert_eq!(update_car(&mut c, 0, Controls::default(), &NoEnv, CarUpdateCtx::default()), CarUpdate::RespawnDrift);
    }

    #[test]
    fn update_car_water_splash_state_fixup() {
        let mut c = base_car();
        c.state = 0x23;
        let ctx = CarUpdateCtx { water_track: true, ..Default::default() };
        let r = update_car(&mut c, 0, Controls::default(), &NoEnv, ctx);
        assert_eq!(c.state, 0x2e, "0x23 -> 0x2e on water");
        assert_eq!(r, CarUpdate::Skipped, "0x2e >= 0x24 so no motion");
    }

    #[test]
    fn update_car_finished_coasts_and_masks_throttle() {
        let mut c = base_car();
        c.speed = 100;
        c.acceleration = 10;
        c.drag = 3;
        c.grip = 20;
        c.turn_delay = 3;
        let ctx = CarUpdateCtx { finished_coasting: true, ..Default::default() };
        // Accelerate is pressed, but a finished car masks it off and loses 4 before coasting.
        let before = c.speed;
        update_car(&mut c, 0, Controls { accelerate: true, ..Default::default() }, &NoEnv, ctx);
        assert!(c.speed < before, "a finished car slows instead of accelerating");
    }

    #[test]
    fn update_car_height_runs_before_motion_in_dispatch() {
        let mut c = base_car();
        c.vertical_speed = 5;
        c.height = 0;
        c.turn_delay = 3;
        update_car(&mut c, 0, Controls::default(), &NoEnv, CarUpdateCtx::default());
        assert!(c.height > 0, "update_car_height raised the car this tick");
    }

    #[test]
    fn wall_edge_bounces_mirrors_and_undoes_the_turn() {
        // Floor above y = 40, straight wall below it.
        let cell = |_x: i16, y: i16| if y >= 40 { (0x21, 0x20) } else { (0, 0xff) };
        let mut c = CarState { x: 100, y: 10, direction: 13, state: 12, speed: 272, travel_angle: 384, ..CarState::default() };
        let mut n = 0;
        move_car_with_walls(&mut c, 8, &mut n, 12, &[60; 4], cell);
        assert_eq!((c.travel_angle, c.speed, c.direction), (128, 204, 12));
        assert!(n < 8, "the walk stops at the wall");
    }

    #[test]
    fn wall_pieces_can_be_one_sided() {
        assert_eq!(wall_angle(WallSide::Down, 0x25, 0, 0), Some(0x100));
        assert_eq!(wall_angle(WallSide::Up, 0x25, 0, 0), None);
        assert_eq!(wall_angle(WallSide::Up, 0x30, 2, 6), None, "sum 14: stale flag, no wall");
        assert_eq!(wall_angle(WallSide::Up, 0x2c, 2, 4), Some(0x80));
    }
}
