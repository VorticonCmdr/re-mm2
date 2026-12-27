//! Per-car **surface effects**, **car↔car collision** and **track position** —
//! the sim-critical per-car steps the race loop ([`crate::sim::race`]) reaches as seams.
//!
//! This is the faithful port of the per-car region of MM2 (`_MM2_flat.bin`, base `0x10000`),
//! read from the disassembly plus `docs/physics.md` ("Surface codes", "Hitting another car",
//! "car_state") and `docs/tracks.md`:
//!
//! | Function | Addr | Ported as |
//! |---|---|---|
//! | `surface_effects_p1` (+p2/p3/p4) | `0x320d2`/`0x324bc`/`0x32778`/`0x32a43` | [`apply_surface_effects`] |
//! | `collide_cars_1_2` (+5 twins) | `0x30ee8`… | [`collide_pair`] |
//! | `resolve_car_collision` | `0x316b6` | inside [`collide_pair`] |
//! | `update_progress_p1` (+twins), `find_track_position` | `0x34ca9`…, `0x3507f` | [`super::track_position`] |
//!
//! The copies for the four cars are the same body with the car index swapped.

// The per-car bodies mirror hand-written asm; keep the shapes (explicit per-surface branches,
// per-car writes) rather than "idiomatic" rewrites so each line maps back to an instruction.
#![allow(
    clippy::needless_range_loop,
    clippy::manual_range_patterns,
    clippy::manual_range_contains,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use super::car::{CarState, Cars};
use super::physics::{self};
use super::units::ANGLE_STEPS;
use super::MAX_CARS;
use crate::rng::Rng;

const ANGLE_MASK: u16 = ANGLE_STEPS - 1; // 0x3ff

// mm2_fn 0x320d2  surface_effects_p1
// mm2_fn 0x324bc  surface_effects_p2
// mm2_fn 0x32778  surface_effects_p3
// mm2_fn 0x32a43  surface_effects_p4
// mm2_fn 0x30ee8  collide_cars_1_2  (+ 0x3102d/0x31178/0x312c3/0x31414/0x31565 twins)
// mm2_fn 0x316b6  resolve_car_collision
// mm2_fn 0x34ca9  update_progress_p1 (+ 0x34d9a/0x34e8b/0x34f7c twins; 0x3507f find_track_position)

// ───────────────────────────────────────────────────────────────────────────────────────────
// Surface effects (0x320d2)
// ───────────────────────────────────────────────────────────────────────────────────────────

/// The surface code under one world pixel (`car_surface_at` `0x35b55`, reached via the per-track
/// map pointer). A bare test supplies a constant; the host wires the decoded `surface_data`.
pub trait SurfaceSource {
    /// Surface code at world pixel `(x, y)` (`surface_data`, 16 codes per 8×8-pixel tile).
    /// `0xFF` is normal floor.
    fn surface_at(&self, x: i16, y: i16) -> u8;
}

/// Globals the surface-effect body reads that are not per-car (`docs/physics.md` "Surface codes").
#[derive(Clone, Copy, Debug)]
pub struct SurfaceEnv {
    /// `round_over` (`0x8161b`): nonzero ⇒ the body returns immediately.
    pub round_over: bool,
    /// `track_number` (`0x8162f`): track 14 shortens the slippery timer, track 30 is the dead
    /// launcher special case, tracks 18..22 treat a broken platform as a hole.
    pub track: u16,
    /// `time_trial` (`0x81711`): the launcher skips its random angle change in a time trial.
    pub time_trial: bool,
    /// `conveyor_speed` (`0x8169b`): pixels/frame a `0x3D` conveyor pushes the car down the
    /// screen.
    pub conveyor_speed: i16,
}

impl Default for SurfaceEnv {
    fn default() -> Self {
        SurfaceEnv { round_over: false, track: 1, time_trial: false, conveyor_speed: 0 }
    }
}

/// Side effects the surface body raises that live outside [`CarState`] (so a caller can honour
/// them without this module reaching into `track.rs`'s parallel arrays).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceOutcome {
    /// `0x44` hot surface: `car_hot_counter` (`0x8103b`) was incremented this tick
    /// (`track::HotCounters`; the explode-after-20 check lives in `track.rs`).
    pub hot_counter_inc: bool,
    /// A sound the original would start (the `0x32d54`/`0x32d14`/`0x32d69`/`0x32475`/`0x32cff`
    /// tail-calls). Left for the sound seam; recorded so a caller/test can observe it.
    pub sound: Option<SurfaceSound>,
    /// `0x38..=0x3b`: the car is on this falling platform (0 to 3); the caller lets
    /// `track_code::group1::car_on_platform` handle it.
    pub platform: Option<usize>,
}

/// Which surface-effect sound the body tail-calls (all are sound seams, not played here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceSound {
    Bump,     // 0x32d54
    Ramp,     // 0x32d14
    Slippery, // 0x32d69
    Launcher, // 0x32475
    SlowDown, // 0x32cff
}

/// `apply_surface_effects` (`0x320d2`): read the surface under car `c` and apply the ground
/// effect for this tick. Faithful to the disassembly's surface dispatch; `docs/physics.md`
/// "Surface codes" is the ✓-checked reference. Returns the [`SurfaceOutcome`] for the few effects
/// that live outside [`CarState`].
///
/// Early-outs (`0x320d2`/`0x320e1`): nothing happens when the round is over or the car is airborne
/// (`car_height != 0`) — this is why the helicopter height trick (`track.rs`) suppresses surface
/// effects. Surface codes `<= 0x20` (floor, slopes, straight wall) do nothing here (slopes are the
/// move-step's slope-push prologue; the wall is the move-step's wall probe).
pub fn apply_surface_effects<S: SurfaceSource>(
    cars: &mut Cars,
    c: usize,
    env: &SurfaceEnv,
    rng: &mut Rng,
    src: &S,
) -> SurfaceOutcome {
    let mut out = SurfaceOutcome::default();
    // 0x320d2 / 0x320e1: round over, or airborne → no surface effect.
    if env.round_over || cars[c].height != 0 {
        return out;
    }
    // 0x320f0: read the surface at the car centre (+0x10, +0x10) and stash it in car_surface.
    let code = src.surface_at(cars[c].x.wrapping_add(0x10), cars[c].y.wrapping_add(0x10));
    cars[c].surface = code;
    // 0x3210f: codes <= 0x20 do nothing (floor / slopes / straight wall).
    if code <= 0x20 {
        return out;
    }

    match code {
        // 0x22 bump: vertical speed = speed/32, capped at 8 (0x3211b). ✓
        0x22 => {
            let mut v = cars[c].speed >> 5;
            if v > 8 {
                v = 8;
            }
            cars[c].vertical_speed = v;
            out.sound = Some(SurfaceSound::Bump); // tail-call 0x32d54
        }
        // 0x23 ramp: vertical speed = speed/16, capped at 32 (0x32153). ✓
        0x23 => {
            let mut v = cars[c].speed >> 4;
            if v > 0x20 {
                v = 0x20;
            }
            cars[c].vertical_speed = v;
            out.sound = Some(SurfaceSound::Ramp); // tail-call 0x32d14
        }
        // 0x21 hole: the car starts falling (car_state = 0x20), unless already crashing. ✓
        0x21 => {
            if cars[c].state < 0x20 {
                cars[c].state = 0x20;
            }
        }
        // 0x3C slippery: reduced-grip timer = 50 ticks (5 on track 14). ✓ The acceleration/drag/
        // grip swap itself is applied in the motion step (physics seam); here only the timer is
        // armed, exactly as 0x32218 does.
        0x3c => {
            let was = cars[c].slippery_timer;
            cars[c].slippery_timer = if env.track == 0xe { 5 } else { 0x32 };
            // 0x32d70: heard only when the car was not slipping already.
            out.sound = (was == 0).then_some(SurfaceSound::Slippery);
        }
        // 0x3D conveyor: zero vertical motion and push the car down the screen by conveyor_speed.
        0x3d => {
            cars[c].vertical_speed = 0;
            cars[c].height = 0;
            cars[c].y = cars[c].y.wrapping_add(env.conveyor_speed);
        }
        // 0x3E launcher: vertical speed 23, speed 256, a random angle nudge (unless time trial). ✓
        // Track 30 is the dead special case (0x32276) that never runs in a real race — ported for
        // faithfulness: it only stashes spin/angle/speed when speed > 150, and never launches.
        0x3e => {
            if env.track == 0x1e {
                // 0x32276: track 30 special — stash only, never launch.
                if cars[c].speed > 0x96 {
                    cars[c].spin_timer = (cars[c].speed >> 4) as u16;
                    // [0x81017] <- travel_angle, [0x81029] <- speed (track_vars, not sim-critical).
                }
            } else {
                cars[c].vertical_speed = 0x17; // 23
                if !env.time_trial {
                    // 0x322c3: travel_angle += (random & 0x3f) - 0x1f, mod 1024.
                    let r = (rng.next_u8() as i32) & 0x3f;
                    let delta = r - 0x1f;
                    let a = (cars[c].travel_angle as i32 + delta) & ANGLE_MASK as i32;
                    cars[c].travel_angle = a as u16;
                }
                cars[c].speed = 0x100; // 256
                out.sound = Some(SurfaceSound::Launcher); // tail-call 0x32475 (on-screen only)
            }
        }
        // 0x3F explode: car_state = 0x3b, unless already in a crash/respawn step (>= 0x21). ✓
        0x3f => explode(cars, c),
        // 0x40/0x41/0x42/0x43 explode on PART of the square only (0x32316…). ✓
        0x40 => {
            if (cars[c].x & 7) <= 4 {
                explode(cars, c);
            }
        }
        0x41 => {
            if (cars[c].y & 7) <= 4 {
                explode(cars, c);
            }
        }
        0x42 => {
            if (cars[c].x & 7) > 2 {
                explode(cars, c);
            }
        }
        0x43 => {
            if (cars[c].y & 7) > 2 {
                explode(cars, c);
            }
        }
        // 0x44 hot surface: bump the dwell counter (track.rs owns the explode-after-20 check). ✓
        0x44 => out.hot_counter_inc = true,
        // 0x45 speed limit: clamp speed to 64. ✓
        0x45 => {
            if cars[c].speed > 0x40 {
                out.sound = Some(SurfaceSound::SlowDown); // tail-call 0x32cff
                cars[c].speed = 0x40;
            }
        }
        0x38..=0x3b => out.platform = Some(code as usize - 0x38),
        _ => {}
    }
    out
}

/// `0x32302` explode-if-not-already-crashing: `car_state = 0x3b` unless `state >= 0x21`. ✓
#[inline]
fn explode(cars: &mut Cars, c: usize) {
    if cars[c].state < 0x21 {
        cars[c].state = 0x3b;
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Car↔car collision (0x30ee8 wrapper + 0x316b6 resolve)
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Collision tuning (`0x8265b`): the post-collision CPU stun, 8 ticks normally, 16 head-to-head
/// (`docs/cpu-drivers.md`). The wrapper copies it into the live stun global (`0x82655`) on a hit.
#[derive(Clone, Copy, Debug)]
pub struct CollisionCfg {
    pub stun_ticks: u16,
}

impl Default for CollisionCfg {
    fn default() -> Self {
        CollisionCfg { stun_ticks: 8 }
    }
}

/// Half-width of the square overlap gate (`0x30ef5`: `|dx| < 0x18` and `|dy| < 0x18`). 24 pixels.
const OVERLAP_HALF: i16 = 0x18;
/// Height band the two cars must share (`0x30f43`: `-6 <= h_a - h_b < 6`). ✓ (`docs/physics.md`).
const HEIGHT_BAND: i16 = 6;
/// Floor the resolved speed is clamped to after a hit (`0x32014`/`0x32051`: `max(speed, 0x1e)`).
const COLLISION_SPEED_FLOOR: i16 = 0x1e;
/// Only for tests without the tables of the program: about what [`collide_all_exact`] makes of the
/// `0x186a0` that the original adds (`0x31f8a`).
const COLLISION_PUSH: i16 = 49;

/// One directed car↔car collision test + resolution for the pair `(i, j)` (`collide_cars_1_2`
/// `0x30ee8` and its five twins → `resolve_car_collision` `0x316b6`). Returns `Some(stun_ticks)`
/// when the cars collided (the caller stores it in the stun global and plays the sound seam), or
/// `None` when they did not overlap.
///
/// Gates (`0x30ee8`): the two cars must overlap within ±24px on each axis, both be driving
/// (`car_state < 0x20`), and be within 6 height units. On a hit the cars **swap velocities** — the
/// documented rule (`docs/physics.md`: "They swap velocities and are pushed apart by about 49") —
/// `car_slide_angle` follows the new `car_travel_angle`, the leading car is pushed forward and the
/// trailing car back by [`COLLISION_PUSH`], and each speed is floored at 30.
///
/// The exact fixed-point of `0x316b6` (a 1/64 cross-mix then an `0x186a0` push, reconverted
/// through the runtime trig table) is reconstructed to the documented swap+push; the per-sprite
/// contact sector is derived from the centre offset in place of the runtime sprite-box tables.
pub fn collide_pair(cars: &mut Cars, i: usize, j: usize, cfg: &CollisionCfg) -> Option<u16> {
    // 0x30ee8: square overlap gate.
    let dx = cars[i].x.wrapping_sub(cars[j].x);
    if dx.abs() >= OVERLAP_HALF {
        return None;
    }
    let dy = cars[i].y.wrapping_sub(cars[j].y);
    if dy.abs() >= OVERLAP_HALF {
        return None;
    }
    // 0x30f22: both cars must be driving (state < 0x20), not mid-crash.
    if cars[i].state >= 0x20 || cars[j].state >= 0x20 {
        return None;
    }
    // 0x30f36: within 6 height units (−6 <= h_i − h_j < 6).
    let hd = cars[i].height.wrapping_sub(cars[j].height);
    if hd < -HEIGHT_BAND || hd >= HEIGHT_BAND {
        return None;
    }

    // ── resolve (0x316b6): swap velocities, then push apart ──
    // Which car is ahead along its own travel decides the push sign: the leader (the car the other
    // is driving into) gains speed, the one behind loses it — reproducing "384 from behind → 55,
    // the other 428" (docs). Projection onto the travel unit vector stands in for the sprite
    // contact sector.
    let (uix, uiy) = physics::unit_vector(cars[i].travel_angle);
    let (ujx, ujy) = physics::unit_vector(cars[j].travel_angle);
    // vector i→j and j→i.
    let (ijx, ijy) = ((cars[j].x - cars[i].x) as i32, (cars[j].y - cars[i].y) as i32);
    let i_into_j = ijx * uix + ijy * uiy >= 0; // i is driving toward j ⇒ i is the trailing car
    let j_into_i = (-ijx) * ujx + (-ijy) * ujy >= 0;

    // Swap the two velocities.
    let (si, ai) = (cars[i].speed, cars[i].travel_angle);
    let (sj, aj) = (cars[j].speed, cars[j].travel_angle);
    set_velocity(&mut cars[i], sj, aj);
    set_velocity(&mut cars[j], si, ai);

    // Push apart: the trailing car (driving into the other) loses COLLISION_PUSH, the leader gains.
    push_speed(&mut cars[i], if i_into_j { -COLLISION_PUSH } else { COLLISION_PUSH });
    push_speed(&mut cars[j], if j_into_i { -COLLISION_PUSH } else { COLLISION_PUSH });

    // 0x3101c: the stun global is set to the configured amount on a hit.
    Some(cfg.stun_ticks)
}

/// Write-back of `collide_cars_1_2` (`0x30fd5`): set a car's `(speed, travel_angle)` and point its
/// `slide_angle` at the new travel angle (`0x30fed`: `car_slide_angle = car_travel_angle`).
#[inline]
fn set_velocity(car: &mut CarState, speed: i16, travel_angle: u16) {
    car.speed = speed;
    car.travel_angle = travel_angle;
    car.slide_angle = travel_angle;
}

/// Add `delta` to a car's speed, floored at [`COLLISION_SPEED_FLOOR`] (`0x32014`: `max(.,0x1e)`).
#[inline]
fn push_speed(car: &mut CarState, delta: i16) {
    let s = car.speed.saturating_add(delta);
    car.speed = if s < COLLISION_SPEED_FLOOR { COLLISION_SPEED_FLOOR } else { s };
}

/// Car outlines for the contact test, one per drawn direction. The host reads them from the
/// player's `_MM2_.EXE` (`0x798ac`, `0x79aac`); they are not in this repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarOutlines {
    /// Four corner points of the car, relative to its position.
    corners: [[(i16, i16); 4]; 32],
    /// The covered span for each 2-pixel strip, and whether the strips run along `y`.
    strips: [([(i16, i16); 16], bool); 32],
}

impl CarOutlines {
    /// Parse the corner table (512 bytes) and the 32 outlines stored one after another.
    pub fn from_bytes(corners: &[u8], outlines: &[u8]) -> Option<Self> {
        let word = |b: &[u8], at: usize| Some(i16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]));
        // An empty strip has its start behind its end, so nothing is ever inside it.
        let mut out = CarOutlines { corners: [[(0, 0); 4]; 32], strips: [([(0x20, 0); 16], false); 32] };
        let mut at = 0;
        for d in 0..32 {
            for k in 0..4 {
                let c = d * 16 + k * 4;
                out.corners[d][k] = (word(corners, c)?, word(corners, c + 2)?);
            }
            let rows = word(outlines, at)? as usize + 1;
            let first = word(outlines, at + 4)? as usize / 4;
            out.strips[d].1 = word(outlines, at + 2)? != 0;
            at += 6;
            for r in 0..rows {
                let span = (word(outlines, at)?, word(outlines, at + 2)?);
                *out.strips[d].0.get_mut(first + r)? = span;
                at += 4;
            }
        }
        Some(out)
    }

    /// The first corner of `a` (0..4) that lies inside the outline of `b`.
    fn corner_inside(&self, a: &CarState, b: &CarState) -> Option<usize> {
        let (strips, along_y) = &self.strips[(b.state & 0x1f) as usize];
        self.corners[(a.state & 0x1f) as usize].iter().position(|&(cx, cy)| {
            let x = a.x.wrapping_add(cx).wrapping_sub(b.x);
            let y = a.y.wrapping_add(cy).wrapping_sub(b.y);
            if !(0..0x20).contains(&x) || !(0..0x20).contains(&y) {
                return false;
            }
            let (strip, pos) = if *along_y { (y, x) } else { (x, y) };
            let (from, to) = strips[(strip >> 1) as usize];
            from < pos && pos < to
        })
    }
}

/// Exact `resolve_car_collision` (`0x316b6`). `false` if the outlines do not touch. Each car takes
/// over the other's velocity, keeping 1/64 of its own, and the corner that touched decides the
/// direction in which the two are pushed apart.
///
/// The original works out both new angles in the scratch values of the car moved last (`last`), so
/// that car's old travel and slide angle can shift the result by the usual two units.
fn resolve_contact(
    a: &mut CarState,
    b: &mut CarState,
    last: &mut CarState,
    shapes: &CarOutlines,
    math: &physics::MathTables,
) -> bool {
    const PUSH: i64 = 100_000;
    // Push on `b`, with y pointing down; `a` gets the opposite.
    let (px, py) = match (shapes.corner_inside(a, b), shapes.corner_inside(b, a)) {
        (Some(0), _) | (None, Some(2)) => (0, -PUSH),
        (Some(1), _) | (None, Some(3)) => (PUSH, 0),
        (Some(2), _) | (None, Some(0)) => (0, PUSH),
        (Some(_), _) | (None, Some(_)) => (-PUSH, 0),
        (None, None) => return false,
    };
    let (ax, ay) = math.vector(a.travel_angle, a.speed as i32);
    let (bx, by) = math.vector(b.travel_angle, b.speed as i32);
    let mix = |most: i64, some: i64| most - most / 64 + some / 64;
    let mut give = |car: &mut CarState, dx: i64, dy: i64| {
        last.top_speed = 0x400;
        math.resolve(last, dx, dy, last.height == 0);
        car.speed = last.speed.max(0x1e);
        car.travel_angle = last.travel_angle;
        car.slide_angle = last.travel_angle;
    };
    give(b, mix(ax, bx) + px, mix(ay, by) + py);
    give(a, mix(bx, ax) - px, mix(by, ay) - py);
    true
}

/// [`collide_all`] with the game's own outlines and angle tables. `last` holds the leftovers of the
/// car moved last, `stun` the ticks each car presses nothing (car 1 has no timer). Returns whether
/// any two cars touched.
#[allow(clippy::too_many_arguments)]
pub fn collide_all_exact(
    cars: &mut Cars,
    active: &[bool; MAX_CARS],
    time_trial: bool,
    cfg: &CollisionCfg,
    shapes: &CarOutlines,
    math: &physics::MathTables,
    last: &mut CarState,
    stun: &mut [u16; MAX_CARS],
    on_hit: &mut dyn FnMut(bool),
) -> bool {
    if time_trial {
        return false;
    }
    let mut any = false;
    for (i, j) in [(0, 1), (0, 2), (1, 2), (0, 3), (1, 3), (2, 3)] {
        if !active[i] || !active[j] {
            continue;
        }
        let (mut a, mut b) = (cars[i], cars[j]);
        let near = |d: i16| (-OVERLAP_HALF..OVERLAP_HALF).contains(&d);
        let level = (-HEIGHT_BAND..HEIGHT_BAND).contains(&a.height.wrapping_sub(b.height));
        let close = near(a.x.wrapping_sub(b.x)) && near(a.y.wrapping_sub(b.y));
        if close && level && a.state < 0x20 && b.state < 0x20 && resolve_contact(&mut a, &mut b, last, shapes, math) {
            (cars[i], cars[j]) = (a, b);
            // Original slip (0x31150 and its copies): except for cars 1 and 2, the second car's
            // slide angle is read from the travel angle of car 2, or of car 3 for cars 3 and 4.
            if (i, j) != (0, 1) {
                cars[j].slide_angle = cars[i.max(1)].travel_angle;
            }
            for c in [i, j] {
                if c != 0 {
                    stun[c] = cfg.stun_ticks;
                }
            }
            on_hit(cars[i].on_screen != 0);
            any = true;
        }
    }
    any
}

/// `collide_cars` (`0x30e70`): run every ordered pair of active cars for one tick, skipping the
/// whole pass in a time trial (`0x30e70`: "1 player: time trial … no car collisions"). Returns the
/// stun to apply (the max over the pairs that collided), or `None` if none collided. The original
/// runs the pairs 1-2, 1-3, 2-3, 1-4, 2-4, 3-4 guarded by `car_active`.
pub fn collide_all(cars: &mut Cars, active: &[bool; MAX_CARS], time_trial: bool, cfg: &CollisionCfg) -> Option<u16> {
    if time_trial {
        return None;
    }
    let mut stun = None;
    // 0x30e87…: the fixed pair order the original walks.
    const PAIRS: [(usize, usize); 6] = [(0, 1), (0, 2), (1, 2), (0, 3), (1, 3), (2, 3)];
    for (i, j) in PAIRS {
        if active[i] && active[j] {
            if let Some(s) = collide_pair(cars, i, j, cfg) {
                stun = Some(stun.map_or(s, |p: u16| p.max(s)));
            }
        }
    }
    stun
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Track position / skip detection (0x34ca9)
// ───────────────────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::race::{self, Driver, MoveEnv, Order, Race, Seams};
    use crate::sim::rounds::RoundState;

    fn cars() -> Cars {
        [CarState::default(); MAX_CARS]
    }

    /// A surface source that returns one fixed code everywhere.
    struct Fixed(u8);
    impl SurfaceSource for Fixed {
        fn surface_at(&self, _x: i16, _y: i16) -> u8 {
            self.0
        }
    }

    fn env() -> SurfaceEnv {
        SurfaceEnv::default()
    }
    fn rng() -> Rng {
        Rng::new_race()
    }

    // ── Surface: hole drops the car ──────────────────────────────────────────────────────────
    #[test]
    fn hole_starts_the_car_falling() {
        let mut c = cars();
        c[0].state = 8; // driving
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x21));
        assert_eq!(c[0].state, 0x20, "surface 0x21 starts the fall (car_state 0x20)");
        assert_eq!(c[0].surface, 0x21, "car_surface recorded");
        assert_eq!(out.sound, None);
    }

    #[test]
    fn hole_ignored_when_already_crashing() {
        let mut c = cars();
        c[0].state = 0x25; // already crashing
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x21));
        assert_eq!(c[0].state, 0x25, "a crashing car is not re-dropped");
    }

    // ── Surface: bump / ramp set vertical speed (docs ✓) ─────────────────────────────────────
    #[test]
    fn bump_sets_vertical_speed_capped_at_8() {
        let mut c = cars();
        c[0].state = 8;
        c[0].speed = 64; // 64/32 = 2
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x22));
        assert_eq!(c[0].vertical_speed, 2, "bump: vertical speed = speed/32");
        assert_eq!(out.sound, Some(SurfaceSound::Bump));
        // Cap at 8.
        c[0].speed = 1000;
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x22));
        assert_eq!(c[0].vertical_speed, 8, "bump caps at 8");
    }

    #[test]
    fn ramp_sets_vertical_speed_capped_at_32() {
        let mut c = cars();
        c[0].state = 8;
        c[0].speed = 160; // 160/16 = 10
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x23));
        assert_eq!(c[0].vertical_speed, 10, "ramp: vertical speed = speed/16");
        assert_eq!(out.sound, Some(SurfaceSound::Ramp));
        c[0].speed = 2000;
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x23));
        assert_eq!(c[0].vertical_speed, 0x20, "ramp caps at 32");
    }

    // ── Surface: launcher sets speed/vertical, random angle nudge ────────────────────────────
    #[test]
    fn launcher_sets_speed_and_vertical() {
        let mut c = cars();
        c[0].state = 8;
        c[0].speed = 100;
        c[0].travel_angle = 200;
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x3e));
        assert_eq!(c[0].speed, 0x100, "launcher: speed 256 (docs ✓)");
        assert_eq!(c[0].vertical_speed, 0x17, "launcher: vertical speed 23 (docs ✓)");
        assert_eq!(out.sound, Some(SurfaceSound::Launcher));
    }

    #[test]
    fn launcher_random_nudge_skipped_in_time_trial() {
        let mut c = cars();
        c[0].state = 8;
        c[0].travel_angle = 200;
        let e = SurfaceEnv { time_trial: true, ..SurfaceEnv::default() };
        apply_surface_effects(&mut c, 0, &e, &mut rng(), &Fixed(0x3e));
        assert_eq!(c[0].travel_angle, 200, "time trial: no random angle change");
    }

    // ── Surface: slippery arms the reduced-grip timer ────────────────────────────────────────
    #[test]
    fn slippery_arms_timer_50_or_5_on_track_14() {
        let mut c = cars();
        c[0].state = 8;
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x3c));
        assert_eq!(c[0].slippery_timer, 0x32, "slippery: 50 ticks (docs ✓)");
        let e = SurfaceEnv { track: 0xe, ..SurfaceEnv::default() };
        apply_surface_effects(&mut c, 0, &e, &mut rng(), &Fixed(0x3c));
        assert_eq!(c[0].slippery_timer, 5, "track 14: 5 ticks (docs)");
    }

    // ── Surface: conveyor pushes down, speed limit, hot counter, airborne skip ───────────────
    #[test]
    fn conveyor_pushes_car_down() {
        let mut c = cars();
        c[0].state = 8;
        c[0].y = 100;
        c[0].height = 7;
        c[0].vertical_speed = 3;
        let e = SurfaceEnv { conveyor_speed: 5, ..SurfaceEnv::default() };
        // height != 0 would normally early-out, so set height 0 first by using a ground car.
        c[0].height = 0;
        apply_surface_effects(&mut c, 0, &e, &mut rng(), &Fixed(0x3d));
        assert_eq!(c[0].y, 105, "conveyor moves the car down by conveyor_speed");
        assert_eq!(c[0].vertical_speed, 0);
    }

    #[test]
    fn speed_limit_clamps_to_64() {
        let mut c = cars();
        c[0].state = 8;
        c[0].speed = 500;
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x45));
        assert_eq!(c[0].speed, 0x40, "surface 0x45 limits speed to 64 (docs ✓)");
        assert_eq!(out.sound, Some(SurfaceSound::SlowDown));
    }

    #[test]
    fn hot_surface_reports_counter_increment() {
        let mut c = cars();
        c[0].state = 8;
        let out = apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x44));
        assert!(out.hot_counter_inc, "surface 0x44 bumps the hot counter (track.rs owns the explode)");
    }

    #[test]
    fn airborne_and_round_over_skip_surface() {
        let mut c = cars();
        c[0].state = 8;
        c[0].speed = 500;
        c[0].height = 3; // airborne → no surface effect
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x45));
        assert_eq!(c[0].speed, 500, "airborne car ignores the surface");
        c[0].height = 0;
        let e = SurfaceEnv { round_over: true, ..SurfaceEnv::default() };
        apply_surface_effects(&mut c, 0, &e, &mut rng(), &Fixed(0x45));
        assert_eq!(c[0].speed, 500, "round over → no surface effect");
    }

    #[test]
    fn explode_on_part_of_square() {
        // 0x40 explodes only where (x & 7) <= 4.
        let mut c = cars();
        c[0].state = 8;
        c[0].x = 2; // 2 & 7 = 2 <= 4 → explode
        apply_surface_effects(&mut c, 0, &env(), &mut rng(), &Fixed(0x40));
        assert_eq!(c[0].state, 0x3b, "0x40 explodes on part of the square");
        let mut c2 = cars();
        c2[0].state = 8;
        c2[0].x = 6; // 6 & 7 = 6 > 4 → safe
        apply_surface_effects(&mut c2, 0, &env(), &mut rng(), &Fixed(0x40));
        assert_eq!(c2[0].state, 8, "0x40 is safe on the other part");
    }

    // ── Collision: swap + push + stun, gates ─────────────────────────────────────────────────
    #[test]
    fn rear_end_swaps_and_pushes() {
        // Car 0 (rear) at 384 driving right into car 1 (front) at 100, both moving right.
        let mut c = cars();
        c[0].state = 8;
        c[0].x = 100;
        c[0].y = 100;
        c[0].speed = 384;
        c[0].travel_angle = 256; // right
        c[1].state = 8;
        c[1].x = 110; // 10px ahead, within the 24px gate
        c[1].y = 100;
        c[1].speed = 100;
        c[1].travel_angle = 256;
        let stun = collide_pair(&mut c, 0, 1, &CollisionCfg::default());
        assert_eq!(stun, Some(8), "a hit returns the 8-tick stun");
        // Velocities swapped then pushed apart ~49: rear ≈ 100−49, front ≈ 384+49.
        assert!(c[0].speed < 100, "the trailing car is slowed (swap + push back): {}", c[0].speed);
        assert!(c[1].speed > 384, "the leading car is sped up (swap + push forward): {}", c[1].speed);
        assert_eq!(c[0].travel_angle, 256, "swapped angle (both were right)");
        assert_eq!(c[0].slide_angle, 256, "slide follows the new travel angle");
    }

    #[test]
    fn head_on_swaps_velocities() {
        let mut c = cars();
        c[0].state = 8;
        c[0].x = 100;
        c[0].y = 100;
        c[0].speed = 200;
        c[0].travel_angle = 0; // up
        c[1].state = 8;
        c[1].x = 100;
        c[1].y = 108;
        c[1].speed = 300;
        c[1].travel_angle = 512; // down (toward car 0)
        collide_pair(&mut c, 0, 1, &CollisionCfg::default());
        // Car 0 takes car 1's angle (down), car 1 takes car 0's (up) — the swap.
        assert_eq!(c[0].travel_angle, 512);
        assert_eq!(c[1].travel_angle, 0);
    }

    #[test]
    fn collision_gates_reject_non_overlap_crash_and_height() {
        let cfg = CollisionCfg::default();
        // Too far apart in x.
        let mut c = cars();
        c[0].state = 8;
        c[1].state = 8;
        c[0].x = 0;
        c[1].x = 40; // >= 24
        assert_eq!(collide_pair(&mut c, 0, 1, &cfg), None);
        // Crashing car.
        let mut c = cars();
        c[0].state = 0x20;
        c[1].state = 8;
        assert_eq!(collide_pair(&mut c, 0, 1, &cfg), None);
        // Height too different.
        let mut c = cars();
        c[0].state = 8;
        c[1].state = 8;
        c[0].height = 0;
        c[1].height = 8; // |diff| >= 6
        assert_eq!(collide_pair(&mut c, 0, 1, &cfg), None);
    }

    #[test]
    fn collision_disabled_in_time_trial() {
        let mut c = cars();
        c[0].state = 8;
        c[1].state = 8;
        c[0].speed = 300;
        c[1].speed = 100;
        let active = [true, true, false, false];
        assert_eq!(collide_all(&mut c, &active, true, &CollisionCfg::default()), None);
        assert_eq!(c[0].speed, 300, "time trial: no collisions, speeds untouched");
    }

    // ── A whole race with these steps ────────────────────────────────────────────────────────

    /// A [`Seams`] implementation that drives the real surface effects, so `race.rs`'s `update_race` runs self-contained.
    struct RealSeams {
        surface_env: SurfaceEnv,
        surface: u8,          // one surface under every car (test scaffold)
        rng: Rng,
    }
    impl MoveEnv for RealSeams {}
    impl Seams for RealSeams {
        fn surface_effects(&mut self, cars: &mut Cars, car: usize) {
            let src = Fixed(self.surface);
            apply_surface_effects(cars, car, &self.surface_env, &mut self.rng, &src);
            // Car↔car collision is now driven once per tick by the race loop itself
            // (`run_frame`), not from this seam.
        }
    }

    fn real_seams() -> RealSeams {
        RealSeams {
            surface_env: SurfaceEnv::default(),
            surface: 0xff, // normal floor: no effect
            rng: Rng::new_race(),
        }
    }

    #[test]
    fn race_steps_with_real_seams_surface_drops_car_in_hole() {
        let mut r = Race {
            car_count: 1,
            active: [true, false, false, false],
            ..Race::default()
        };
        r.cars[0].active = 1;
        r.cars[0].laps_left = 3;
        r.start_freeze = 0;
        r.go = true;
        r.cars[0].state = 8;
        r.cars[0].speed = 200;
        let mut seams = real_seams();
        seams.surface = 0x21; // a hole under the car
        // One tick: the move pass runs surface_effects, which should drop the car into the hole.
        race::run_frame_with(&mut r, &mut seams, &mut Default::default(), &Default::default(), 1);
        assert_eq!(r.cars[0].state, 0x20, "real surface seam dropped the car into the hole");
    }

    #[test]
    fn race_loop_applies_surface_via_surface_code_at() {
        // A seam that overrides ONLY `surface_code_at` (not the `surface_effects` hook): proves the
        // race loop itself now runs the ported `apply_surface_effects` against the surface map, the
        // way `HostSeams` drives it from a loaded built-in track.
        struct RampSeams;
        impl MoveEnv for RampSeams {
            fn surface_code_at(&self, _x: i16, _y: i16) -> u8 {
                0x23 // ramp everywhere
            }
        }
        impl Seams for RampSeams {}

        let mut r = Race {
            car_count: 1,
            active: [true, false, false, false],
            ..Race::default()
        };
        r.cars[0].active = 1;
        r.cars[0].laps_left = 3;
        r.start_freeze = 0;
        r.go = true;
        // 0x24+ skips the motion step (STATE_MOTION_SKIP), so `speed` is preserved for the surface
        // step — this isolates the surface wiring from the physics clamp (top_speed defaults to 0).
        r.cars[0].state = 0x24;
        r.cars[0].speed = 0x100; // ramp sets vertical_speed = 0x100 >> 4 = 0x10
        r.cars[0].height = 0;
        let mut seams = RampSeams;
        race::run_frame_with(&mut r, &mut seams, &mut Default::default(), &Default::default(), 1);
        assert_eq!(
            r.cars[0].vertical_speed, 0x10,
            "loop-level surface wiring applied the ramp via surface_code_at"
        );
    }

    #[test]
    fn race_steps_with_real_seams_two_cars_collide() {
        let mut r = Race {
            car_count: 2,
            active: [true, true, false, false],
            drivers: [
                Driver::Human { input_slot: 0 },
                Driver::Human { input_slot: 1 },
                Driver::Human { input_slot: 2 },
                Driver::Human { input_slot: 3 },
            ],
            ..Race::default()
        };
        r.round = RoundState::default();
        r.cars[0].active = 1;
        r.cars[1].active = 1;
        r.start_freeze = 0;
        r.go = true;
        // Two overlapping cars moving the same way at different speeds.
        for (i, (x, spd)) in [(100i16, 384i16), (110, 100)].into_iter().enumerate() {
            r.cars[i].state = 8;
            r.cars[i].x = x;
            r.cars[i].y = 100;
            r.cars[i].speed = spd;
            r.cars[i].travel_angle = 256;
            r.cars[i].top_speed = 1024;
            r.cars[i].laps_left = 3;
            // On-screen so the 2-player round-won check short-circuits (0x346cb) and leaves both
            // cars driving (state < 0x20) — otherwise one is marked "left behind" before collision.
            r.cars[i].on_screen = 1;
        }
        let mut seams = real_seams();
        race::run_frame_with(&mut r, &mut seams, &mut Default::default(), &Default::default(), 1);
        // The race loop drives collision once per tick: the two overlapping cars swap velocities,
        // so car 0 no longer holds its lead speed of 384 and car 1 no longer holds 100.
        assert_ne!(r.cars[0].speed, 384, "car 0's velocity was swapped by the collision");
        assert_ne!(r.cars[1].speed, 100, "car 1's velocity was swapped by the collision");
    }

    /// The call-order spy asserts surface/track-position/respawn still slot into the right passes.
    #[test]
    fn real_seams_preserve_call_order() {
        let mut r = Race { car_count: 1, active: [true, false, false, false], ..Race::default() };
        r.cars[0].active = 1;
        r.cars[0].laps_left = 3;
        r.start_freeze = 0;
        r.go = true;
        let mut seams = OrderSpy { inner: real_seams(), order: Vec::new() };
        race::run_frame_with(&mut r, &mut seams, &mut Default::default(), &Default::default(), 1);
        let pos = |w: Order| seams.order.iter().position(|e| *e == w);
        assert!(pos(Order::Surface(0)) < pos(Order::TrackPosition(0)));
        assert!(pos(Order::TrackPosition(0)) < pos(Order::Respawn(0)));
    }

    struct OrderSpy {
        inner: RealSeams,
        order: Vec<Order>,
    }
    impl MoveEnv for OrderSpy {}
    impl Seams for OrderSpy {
        fn surface_effects(&mut self, cars: &mut Cars, car: usize) {
            self.inner.surface_effects(cars, car);
        }
        fn record(&mut self, ev: Order) {
            self.order.push(ev);
        }
    }
}
