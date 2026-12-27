//! CPU-driver control selection — how a computer car turns the direction map under its
//! wheels into key presses. A faithful port of the driving logic documented in
//! `docs/cpu-drivers.md` ("Choosing the keys", 7 steps). CPU cars use the **same physics**
//! as the player; this module only produces `Controls` bits (`controls_p2..controls_p4`).
//!
//! Ported functions:
//! - [`cpu_choose_controls`] — `cpu_choose_controls` (`0x358e4`), the 7-step key choice.
//! - [`CpuDriver::drive`] — the per-car wrappers `cpu_drive_p1`..`cpu_drive_p4`
//!   (`0x35490` / `0x35585` / `0x356c6` / `0x357d5`; identical but for the car index): the
//!   collision-stun gate, the parameter/state copy into the scratch slot, the call, and the
//!   last-error write-back.
//! - [`get_map_direction`] — the pixel-centre read helper over `0x35abb` (the raw layer-2
//!   decode itself lives in [`crate::fileio::direction_map`]).
//! - [`CpuParams`] — the nine per-car words (`cpu_params`, pointer `0x816cf`; the four
//!   driving words land in the scratch at `0x816a7`/`0x816a9`/`0x816ab`/`0x816ad`).
//!
//! ## Documented bugs reproduced here (see `docs/cpu-drivers.md#bugs`)
//! - **CPU cars never brake (or stop steering appropriately) for left turns** ★. The code
//!   means to use `|error|`, but `MOV AX,[error]` (`0x359c6`) and `MOV BX,[last]`
//!   (`0x359d1`) are each followed by `JNS`. `MOV` sets no flags, so the sign flag is the
//!   one left by the preceding `OR [controls],..` — and `controls` is always `< 0x80`, so
//!   `SF = 0`, the `NEG` is never taken, and the error keeps its sign. To the left the
//!   error stays negative: never larger than the brake limit (no brake), always below
//!   `Steering` (stops steering as soon as it points right), and the accelerator is let go
//!   when the error *grows*, not shrinks. We reproduce this by **not** taking `abs`.
//! - **Too fast to brake** ✓. `(Brake limit − speed) >> 1` is an unsigned shift
//!   (`0x35a02`); above the limit the subtraction wraps to ~0xFFF0 and the half becomes
//!   ~32000, so no error is ever large enough to brake. Reproduced by the unsigned shift.
//!
//! The "one tick of driving while stunned" bug lives in the stun **counter** (`0x8265b`),
//! not in these functions; it is encoded by the caller that computes the `stunned` gate.

// mm2_fn 0x358e4  cpu_choose_controls
// mm2_fn 0x35490  cpu_drive_p1  (p2 0x35585 / p3 0x356c6 / p4 0x357d5 are per-car copies)
// mm2_fn 0x35abb  get_map_direction (pixel-centre helper; raw decode in fileio::direction_map)

use super::car::CarState;
use crate::fileio::direction_map::DirectionMap;
use crate::platform::Controls;

/// The nine per-car driving words (`cpu_params`, reached through the runtime pointer at
/// `0x816cf`). The first five mirror the player's vehicle values (`physics.md`); only the
/// last four are used by [`cpu_choose_controls`].
///
/// Values are the 16-bit words as stored. The live table is runtime-filled (the pointer at
/// `0x816cf` reads as zero in the static image), but the byte source is verifiable: the
/// super-league table at `0x77dd2` points at these blocks and its bytes match the doc
/// exactly (see tests). Challenge / head-to-head rows come from the (✓/★-verified) doc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuParams {
    /// Accel. — `car_acceleration` equivalent (physics word 1).
    pub accel: i16,
    /// Drag (physics word 2).
    pub drag: i16,
    /// Grip (physics word 3).
    pub grip: i16,
    /// Top speed (physics word 4).
    pub top_speed: i16,
    /// Turn delay (physics word 5).
    pub turn_delay: i16,
    /// Brake from — below this speed the car never brakes (`0x816a7`).
    pub brake_from: i16,
    /// Brake limit — half of `(Brake limit − speed)` is the error that triggers braking
    /// (`0x816a9`).
    pub brake_limit: i16,
    /// Bend speed — above this, a non-cardinal wanted direction releases the accelerator
    /// (`0x816ab`).
    pub bend_speed: i16,
    /// Steering — error below this (and already pointing right) stops steering (`0x816ad`).
    pub steering: i16,
}

impl CpuParams {
    /// Build from the nine stored words, in table order:
    /// `[accel, drag, grip, top_speed, turn_delay, brake_from, brake_limit, bend_speed, steering]`.
    pub const fn from_words(w: [i16; 9]) -> Self {
        CpuParams {
            accel: w[0],
            drag: w[1],
            grip: w[2],
            top_speed: w[3],
            turn_delay: w[4],
            brake_from: w[5],
            brake_limit: w[6],
            bend_speed: w[7],
            steering: w[8],
        }
    }
}

/// Seam for reading the wanted direction. Mirrors the single `get_map_direction` call the
/// driver makes each tick: given the car-centre **pixel** coordinate, return the raw
/// layer-2 byte (so the port is testable without a decoded track).
pub trait DirectionSource {
    /// Raw layer-2 value under `(center_x, center_y)` pixels.
    fn direction_at(&self, center_x: i16, center_y: i16) -> u8;
}

/// Any `Fn(i16, i16) -> u8` is a direction source — convenient for tests and simple seams.
impl<F: Fn(i16, i16) -> u8> DirectionSource for F {
    #[inline]
    fn direction_at(&self, center_x: i16, center_y: i16) -> u8 {
        self(center_x, center_y)
    }
}

/// A real [`DirectionMap`] read as a direction source.
pub struct MapSource<'a>(pub &'a DirectionMap);

impl DirectionSource for MapSource<'_> {
    #[inline]
    fn direction_at(&self, center_x: i16, center_y: i16) -> u8 {
        get_map_direction(self.0, center_x, center_y)
    }
}

/// Read one layer-2 value under a car-centre pixel coordinate, as `get_map_direction`
/// (`0x35abb`) does: tile = `pixel >> 5` (unsigned), `idx = tile_x * height + tile_y`
/// (column-major), masked to 16 bits. Off-map reads return 0 (treated as "no direction").
///
// mm2_fn 0x35abb  get_map_direction
pub fn get_map_direction(map: &DirectionMap, center_x: i16, center_y: i16) -> u8 {
    // SHR AX,5 / SHR BX,5 — the car-centre coordinate is an unsigned 16-bit value here.
    let tx = (center_x as u16) >> 5;
    let ty = (center_y as u16) >> 5;
    // MUL CX (CX = map stride = height) ; ADD AX,BX ; AND EAX,0xffff
    let idx = tx.wrapping_mul(map.height as u16).wrapping_add(ty) as usize;
    map.direction.get(idx).copied().unwrap_or(0)
}

/// Result of a single [`cpu_choose_controls`] call: the keys to press this tick and the
/// error to remember for the next (`[0x80fe1]`, written back per car at `[0x80fd1]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub controls: Controls,
    pub last_error: i16,
}

/// Steering/braking bits cleared together by `AND [controls],0xf3` (`0x35a4c`).
const STEER_BITS: u8 = Controls::LEFT | Controls::RIGHT;

/// `cpu_choose_controls` (`0x358e4`): choose this CPU car's keys for one tick.
///
/// `car` supplies the scratch slot the wrapper fills: `direction` (facing, `0x80df9`),
/// `travel_angle` (movement, `0x80e1d`), `speed` (`0x80e2f`), `height` (air flag,
/// `0x80ee3`), and `x`/`y` for the map read. `track` is the current track number
/// (`0x8162f`), `brake_all` the "won early → everyone brakes" flag (`0x82cab`),
/// `last_error` the previous tick's error for this car.
///
/// The error throughout keeps its **sign** — see the module-level bug notes.
pub fn cpu_choose_controls(
    car: &CarState,
    params: &CpuParams,
    track: u16,
    brake_all: bool,
    last_error: i16,
    src: &impl DirectionSource,
) -> Choice {
    // 0x358e4: if the race was won early, every CPU car just brakes. (RET without touching
    // the last error, so it carries over unchanged.)
    if brake_all {
        return Choice { controls: Controls { bits: Controls::BRAKE }, last_error };
    }

    // 0x358f7: read the map value under the car centre (car x/y is the top-left; +16px is
    // the middle of the 32×32 tile).
    let raw = src.direction_at(car.x.wrapping_add(0x10), car.y.wrapping_add(0x10));

    // 0x35909: Step 1 — start with accelerate and up.
    let mut controls: u8 = Controls::ACCEL | Controls::UP; // 0x11

    // 0x35910: values 33..64 mean "same direction, but let go of the accelerator above
    // speed 160" — except on the helicopter tracks 45/46, where it means press down.
    // Signed (jle), so 128 and above are left as they are.
    let value: u8 = if raw as i8 > 0x20 {
        let v = raw.wrapping_sub(0x20);
        if track == 0x2d || track == 0x2e {
            // 0x3592f: down instead of up.
            controls |= Controls::DOWN;
            controls &= !Controls::UP;
        } else if car.speed > 0xa0 {
            // 0x3594b: let go of everything above speed 160.
            controls = 0;
        }
        v
    } else {
        raw
    };

    // Step 2 — error = wanted − current, the short way round (1024 = full circle).
    // wanted = (value − 1) << 5, with `value` zero-extended to 16 bits first
    // (XOR EAX,EAX / MOV AL,value / SUB AL,1 / SHL AX,5 — so value 0 gives 0xFF<<5, not −32).
    let wanted = ((value.wrapping_sub(1) as u16) << 5) as i16;
    // Current direction: in the air (height != 0) the way the car *points*; on the ground
    // the way it really *moves* (so it steers against sliding).  (0x35952)
    let current: i16 = if car.height != 0 {
        ((car.direction & 0x1f) << 5) as i16 // 0x3595d: (facing & 31) << 5
    } else {
        car.travel_angle as i16 // 0x3597b: movement direction, already 0..1023
    };

    // 0x3598f: normalise the difference to the short way, [-512, 512].
    let mut err = wanted.wrapping_sub(current);
    if err >= 0 {
        // 0x359a0
        if err > 0x200 {
            err = err.wrapping_sub(0x400);
        }
    } else if err < -0x200 {
        // 0x35994: more than half a circle negative — add a full circle, then (0x359a0)
        // re-check the positive side.
        err = err.wrapping_add(0x400);
        if err != 0 && err > 0x200 {
            err = err.wrapping_sub(0x400);
        }
    }
    let error = err; // [0x816a5]

    // Step 3 — 0x359b0: error positive or zero → right; negative → left.
    if error < 0 {
        controls |= Controls::LEFT; // 0x359bf
    } else {
        controls |= Controls::RIGHT; // 0x359b6
    }

    // 0x359c6 / 0x359d1: the intended `abs` is dead (see module bug notes) — the error and
    // last error keep their sign.
    let error_mag = error;
    let last_mag = last_error;

    // Step 4 — braking, only above `Brake from`.  (0x359dd)
    if params.brake_from < car.speed {
        // 0x359f4: half = (Brake limit − speed) >> 1, UNSIGNED (the "too fast to brake" bug).
        let half = ((params.brake_limit.wrapping_sub(car.speed) as u16) >> 1) as i16;
        if error_mag > half {
            // 0x35a0a / 0x35a11: stop accelerating and brake.
            controls &= !Controls::ACCEL;
            controls |= Controls::BRAKE;
        } else if last_mag > error_mag && last_mag.wrapping_sub(error_mag) > 0xa {
            // 0x35a1a..0x35a28: last error minus this one more than 10 → stop accelerating.
            controls &= !Controls::ACCEL;
        }
    }

    // Step 5 — 0x35a2f: if the car already points in the wanted direction.
    // dir_index = (value − 1), zero-extended from the byte (so value 0 → 0xFF, never a
    // real facing).
    let dir_index = value.wrapping_sub(1) as u16;
    let mut do_bend = true;
    if dir_index == car.direction {
        if error_mag >= params.steering {
            // 0x35a43: error `Steering` or more → keep turning, and skip step 6 (the one
            // case the code leaves out) by jumping straight to step 7.
            do_bend = false;
        } else {
            // 0x35a4c: error below `Steering` → do not steer.
            controls &= !STEER_BITS;
        }
    }

    // Step 6 — 0x35a53: a non-cardinal wanted direction above `Bend speed` releases accel.
    if do_bend {
        let d = value.wrapping_sub(1); // byte, 0..31 for a real direction
        let cardinal = d == 0 || d == 8 || d == 16 || d == 24; // up / right / down / left
        if !cardinal && params.bend_speed < car.speed {
            controls &= !Controls::ACCEL; // 0x35a7c
        }
    }

    // Step 7 — 0x35a83: always runs. Remember this error for next tick, then, if the car
    // moves almost backwards (facing − movement in (352, 672) of 1024, ≈124°..236°), press
    // accelerate only, whatever was decided above.
    let new_last_error = error;
    let back = car.direction.wrapping_shl(5).wrapping_sub(car.travel_angle) & 0x3ff;
    if back > 0x160 && back < 0x2a0 {
        controls = Controls::ACCEL; // 0x35ab3
    }

    Choice { controls: Controls { bits: controls }, last_error: new_last_error }
}

/// One CPU car's driver, carrying the per-car last error (`[0x80fd1 + 2*car]`) across ticks.
/// Ports the shared body of `cpu_drive_p1`..`cpu_drive_p4`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuDriver {
    /// Previous tick's error (`[0x80fd1]` per car), fed in as `[0x80fe1]` and written back.
    pub last_error: i16,
}

impl CpuDriver {
    /// Drive one tick (`cpu_drive_pN`, `0x35490`…): the collision-stun gate, then
    /// [`cpu_choose_controls`], then the last-error write-back.
    ///
    /// `stunned` is the per-car collision wait flag (`[0x81139]`…): while set the car
    /// presses nothing (8 ticks after a hit, 16 in head to head). The original leaves the
    /// car's control byte untouched that tick; we return empty controls, which is the
    /// documented "presses nothing".
    pub fn drive(
        &mut self,
        car: &CarState,
        params: &CpuParams,
        track: u16,
        brake_all: bool,
        stunned: bool,
        src: &impl DirectionSource,
    ) -> Controls {
        // 0x35490: TEST [stun] ; JNZ RET — nothing pressed.
        if stunned {
            return Controls::default();
        }
        let choice = cpu_choose_controls(car, params, track, brake_all, self.last_error, src);
        // 0x35537: write the updated error back to this car's slot.
        self.last_error = choice.last_error;
        choice.controls
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ground car pointing `facing`, moving at `travel` angle, at `speed`.
    fn car(facing: u16, travel: u16, speed: i16) -> CarState {
        CarState { direction: facing, travel_angle: travel, speed, height: 0, ..CarState::default() }
    }

    /// Params that never brake / release accel on their own (used to isolate one step).
    fn lax() -> CpuParams {
        CpuParams::from_words([10, 4, 40, 300, 3, 10_000, 10_000, 10_000, 24])
    }

    /// Constant direction source.
    fn fixed(raw: u8) -> impl DirectionSource {
        move |_x: i16, _y: i16| raw
    }

    fn choose(car: &CarState, p: &CpuParams, track: u16, last: i16, raw: u8) -> Choice {
        cpu_choose_controls(car, p, track, false, last, &fixed(raw))
    }

    // ---- Step 3: steer toward the wanted direction (✓) ----
    #[test]
    fn positive_error_steers_right_negative_left() {
        // wanted dir 8 (value 9) = angle 256; moving at 0 → error +256 → right.
        let c = choose(&car(0, 0, 100), &lax(), 1, 0, 9);
        assert_eq!(c.controls.bits & Controls::RIGHT, Controls::RIGHT);
        assert_eq!(c.controls.bits & Controls::LEFT, 0);
        // wanted dir 0 = angle 0; moving at 256 → error −256 → left.
        let c = choose(&car(8, 256, 100), &lax(), 1, 0, 1);
        assert_eq!(c.controls.bits & Controls::LEFT, Controls::LEFT);
        assert_eq!(c.controls.bits & Controls::RIGHT, 0);
    }

    // ---- Step 5: no steer when pointing right and error below Steering (✓★) ----
    #[test]
    fn no_steer_when_within_steering() {
        // Points at wanted (facing 8 == value-1 8), small error 6 < Steering 24.
        let c = choose(&car(8, 250, 100), &lax(), 1, 0, 9);
        assert_eq!(c.controls.bits & STEER_BITS, 0, "neither left nor right");
    }

    // ---- Step 5: keeps turning when error is Steering or more, even if pointing right (✓) ----
    #[test]
    fn keeps_turning_when_error_at_least_steering() {
        // Points at wanted, error 56 >= Steering 24 → keep the right bit.
        let c = choose(&car(8, 200, 100), &lax(), 1, 0, 9);
        assert_eq!(c.controls.bits & Controls::RIGHT, Controls::RIGHT);
    }

    // ---- Step 7: almost-backwards forces accelerate-only (✓) ----
    #[test]
    fn backwards_forces_accel_only() {
        // facing 0 (points up), moving at 512 (straight down) → 180° → accel only.
        let c = choose(&car(0, 512, 100), &lax(), 1, 0, 9);
        assert_eq!(c.controls.bits, Controls::ACCEL, "only accelerate");
        // Just inside the forward edge (≈123°, back = 0x160 = 352) does NOT trigger.
        let c = choose(&car(0, 0x3ff - 0x160 + 1, 100), &lax(), 1, 0, 9);
        assert_ne!(c.controls.bits, Controls::ACCEL);
    }

    // ---- Step 4: brake above Brake from when the (right) error is large enough (✓) ----
    #[test]
    fn brakes_for_large_right_error() {
        // brake_from 200 < speed 300; half = (384-300)/2 = 42; error 256 > 42 → brake.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 200, 384, 10_000, 24]);
        let c = choose(&car(0, 0, 300), &p, 1, 0, 9);
        assert_eq!(c.controls.bits & Controls::BRAKE, Controls::BRAKE);
        assert_eq!(c.controls.bits & Controls::ACCEL, 0, "accel released while braking");
    }

    #[test]
    fn no_brake_below_brake_from() {
        // speed 100 <= brake_from 300 → the whole brake block is skipped.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 300, 384, 10_000, 24]);
        let c = choose(&car(0, 0, 100), &p, 1, 0, 9);
        assert_eq!(c.controls.bits & Controls::BRAKE, 0);
    }

    // ---- Bug: never brake for left turns ★ ----
    #[test]
    fn never_brakes_for_left_turns() {
        // Same magnitude as `brakes_for_large_right_error`, but error is negative (left).
        // wanted dir 0 (value 1) = 0, moving 256 → error −256; still never brakes.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 200, 384, 10_000, 24]);
        let c = choose(&car(8, 256, 300), &p, 1, 0, 1);
        assert_eq!(c.controls.bits & Controls::LEFT, Controls::LEFT);
        assert_eq!(c.controls.bits & Controls::BRAKE, 0, "left turns never brake (bug)");
    }

    // ---- Bug: too fast to brake ✓ ----
    #[test]
    fn too_fast_to_brake() {
        // speed 400 above brake_limit 384: (384-400) as u16 >> 1 ≈ 32760, so even a huge
        // right error never brakes.
        let p = CpuParams::from_words([10, 4, 40, 420, 3, 200, 384, 10_000, 24]);
        let c = choose(&car(0, 0, 400), &p, 1, 0, 9); // error +256
        assert_eq!(c.controls.bits & Controls::BRAKE, 0, "above the limit it cannot brake");
    }

    // ---- Step 4 second bullet: accel released when the (right) error shrinks by >10 ----
    #[test]
    fn releases_accel_when_error_shrinks() {
        // Above brake_from, error 80 <= half (limit huge), last 100 → 100-80=20 > 10.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 100, 10_000, 10_000, 24]);
        // wanted dir 8 = 256, moving 176 → error +80; last error 100.
        let c = choose(&car(0, 176, 200), &p, 1, 100, 9);
        assert_eq!(c.controls.bits & Controls::ACCEL, 0, "accelerator released");
        assert_eq!(c.controls.bits & Controls::BRAKE, 0, "but not braking");
        assert_eq!(c.last_error, 80);
    }

    // ---- Step 6: non-cardinal wanted above Bend speed releases accel (✓★) ----
    #[test]
    fn non_cardinal_above_bend_speed_releases_accel() {
        // wanted dir 9 (value 10) is non-cardinal; facing 0 so step 5 is skipped; speed 300
        // above bend_speed 200.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 10_000, 10_000, 200, 24]);
        let c = choose(&car(0, 288, 300), &p, 1, 0, 10);
        assert_eq!(c.controls.bits & Controls::ACCEL, 0);
    }

    #[test]
    fn cardinal_wanted_keeps_accel_at_speed() {
        // wanted dir 8 (right, cardinal): bend-speed rule does not apply.
        let p = CpuParams::from_words([10, 4, 40, 400, 3, 10_000, 10_000, 200, 24]);
        let c = choose(&car(0, 256, 300), &p, 1, 0, 9);
        assert_eq!(c.controls.bits & Controls::ACCEL, Controls::ACCEL);
    }

    // ---- Direction-map "let go above 160" (values 33..64) ✓ ----
    #[test]
    fn value_33_64_lets_go_above_160() {
        // raw 41 → value 9 (dir 8); speed 200 > 160 → accel and up both released.
        let c = choose(&car(0, 0, 200), &lax(), 1, 0, 41);
        assert_eq!(c.controls.bits & Controls::ACCEL, 0, "accelerator released");
        assert_eq!(c.controls.bits & Controls::UP, 0, "up released");
        // Below 160 the same value keeps accelerating.
        let c = choose(&car(0, 0, 100), &lax(), 1, 0, 41);
        assert_eq!(c.controls.bits & Controls::ACCEL, Controls::ACCEL);
    }

    // ---- Direction-map helicopter tracks 45/46: press down ✓ ----
    #[test]
    fn helicopter_tracks_press_down() {
        // raw 41 (value 33..64) on track 45 → down, not up, at any speed.
        let c = choose(&car(0, 0, 50), &lax(), 45, 0, 41);
        assert_eq!(c.controls.bits & Controls::DOWN, Controls::DOWN);
        assert_eq!(c.controls.bits & Controls::UP, 0);
        let c = choose(&car(0, 0, 50), &lax(), 46, 0, 41);
        assert_eq!(c.controls.bits & Controls::DOWN, Controls::DOWN);
    }

    // ---- Early win: all CPU cars brake ★ ----
    #[test]
    fn brake_all_brakes_only() {
        let c = cpu_choose_controls(&car(0, 0, 100), &lax(), 1, true, 123, &fixed(9));
        assert_eq!(c.controls.bits, Controls::BRAKE);
        assert_eq!(c.last_error, 123, "last error untouched on the early-win path");
    }

    // ---- Air uses the facing (pointing) direction, ground the movement direction ----
    #[test]
    fn air_uses_facing_not_movement() {
        // In the air, moving backwards must NOT trip the backwards rule (that uses facing
        // vs movement, which is unrelated to the error here). facing 4, wanted dir 4 → error 0.
        let airborne = CarState {
            direction: 4,
            travel_angle: 512,
            speed: 100,
            height: 10,
            ..CarState::default()
        };
        let c = cpu_choose_controls(&airborne, &lax(), 1, false, 0, &fixed(5));
        // error is wanted(4<<5=128) - current(facing 4<<5=128) = 0; so it points right and
        // does not steer.
        assert_eq!(c.controls.bits & STEER_BITS, 0);
    }

    // ---- Collision stun: presses nothing; then drives and writes back the last error ----
    #[test]
    fn stun_presses_nothing_then_drives() {
        let mut d = CpuDriver { last_error: 0 };
        let none = d.drive(&car(0, 0, 100), &lax(), 1, false, true, &fixed(9));
        assert_eq!(none.bits, 0, "nothing pressed while stunned");
        assert_eq!(d.last_error, 0, "stun does not change the stored error");
        let keys = d.drive(&car(0, 0, 100), &lax(), 1, false, false, &fixed(9));
        assert_eq!(keys.bits & Controls::RIGHT, Controls::RIGHT);
        assert_eq!(d.last_error, 256, "error for next tick written back");
    }

    // ---- get_map_direction: pixel → tile → column-major index (0x35abb) ----
    #[test]
    fn map_direction_indexing() {
        // width 4, height 3; direction[tx*3 + ty].
        let m = DirectionMap {
            width: 4,
            height: 3,
            picture_low: vec![0; 12],
            direction: (1..=12).collect(),
        };
        // pixel (0,0) → tile (0,0) → idx 0 → value 1.
        assert_eq!(get_map_direction(&m, 0, 0), 1);
        // pixel (64, 32) → tile (2,1) → idx 2*3+1 = 7 → value 8.
        assert_eq!(get_map_direction(&m, 64, 32), 8);
        // off the map → 0.
        assert_eq!(get_map_direction(&m, 32_000, 32_000), 0);
    }

    // ---- cpu_params cross-check against the bytes read from the binary + the doc tables ----
    #[test]
    fn cpu_params_match_binary_and_doc() {
        // Super league 1.1 `garage3` car 2 and 1.2 `copter1c` car 2, read byte-for-byte from
        // the param blocks the table at 0x77dd2 points to (0x789d6 and 0x78a0c) — these match
        // the doc's Super-league table exactly.
        let sl_1_1_car2 = CpuParams::from_words([11, 4, 50, 400, 3, 250, 512, 384, 32]); // @0x789d6
        assert_eq!(sl_1_1_car2.brake_limit, 512);
        assert_eq!(sl_1_1_car2.bend_speed, 384);
        assert_eq!(sl_1_1_car2.steering, 32);
        assert_eq!(sl_1_1_car2.top_speed, 400);

        let sl_1_2_car2 = CpuParams::from_words([6, 1, 30, 216, 3, 350, 384, 216, 24]); // @0x78a0c
        assert_eq!(sl_1_2_car2.accel, 6);
        assert_eq!(sl_1_2_car2.brake_from, 350);
        assert_eq!(sl_1_2_car2.steering, 24);

        // Challenge race 1 `garden5`, Davey (doc table; verified ✓/★ there).
        let ch_1_davey = CpuParams::from_words([10, 6, 40, 304, 4, 300, 384, 268, 24]);
        assert_eq!(ch_1_davey.brake_from, 300);
        assert_eq!(ch_1_davey.bend_speed, 268);
    }
}
