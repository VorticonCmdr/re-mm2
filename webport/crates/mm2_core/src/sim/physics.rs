//! Car motion physics — the per-tick velocity integration and sub-pixel position walk.
//!
//! This is a port of the hand-written assembly region (there is **no** recreated C++ for it):
//! - `update_car_motion` (`0x16210`): the per-tick motion entry. Composed here from the
//!   byte-derivable sub-steps (slide-angle delay, steering, ground/air force integration,
//!   speed dither, position step).
//! - `move_car` (`0x16b38`) / `move_car_pixels` (`0x16b60`): the quadrant-decomposed walk
//!   over the pixel-step table.
//! - the velocity-integration helpers `polar_to_vector` (`0x35e9a`) and
//!   `vector_to_angle_speed` (`0x35f19`).
//!
//! The race uses the tables of the program ([`MathTables`]); the constants here are for tests without it.

use super::car::CarState;
use super::tables::PIXEL_STEP_QUARTER;
use super::units::ANGLE_STEPS;

/// Angle steps in a full circle as an `i32` for the quadrant math below.
const ANGLE_MASK: u16 = ANGLE_STEPS - 1; // 0x3ff
/// One quadrant of the 1024-step circle.
const QUARTER: u16 = ANGLE_STEPS / 4; // 256

/// Lowest speed a cardinal wall hit may leave (`docs/physics.md#walls`). `[0x81705]`, set to 60 at `0x18cae`
/// and `0x2e823`.
pub const WALL_SPEED_FLOOR: i16 = 60;

/// Height (`car_height`) at/above which walls are ignored during the walk
/// (`docs/physics.md`: "Walls are ignored from height 14"; `0x16bec`/`0x17173` test `>= 0xe`).
pub const WALL_IGNORE_HEIGHT: i16 = 0xe;
/// Vertical speed at/above which walls are likewise ignored (`0x16bf6`/`0x17181` test `>= 6`).
pub const WALL_IGNORE_VSPEED: i16 = 6;

// ---------------------------------------------------------------------------------------------
// Controls (the per-car control byte `0x806be`)
// ---------------------------------------------------------------------------------------------

/// Decoded per-car control flags (the byte at `0x806be`). Bit meanings read off the
/// `AND AL,<mask>` tests in `update_car_motion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    /// `0x10` — accelerate (`0x1688a`, `0x1692c`).
    pub accelerate: bool,
    /// `0x40` — brake (`0x1659c`, `0x1687c`).
    pub brake: bool,
    /// `0x04` — steer anticlockwise, `car_direction -= 1` (`0x16755`, `0x1668d`).
    pub steer_left: bool,
    /// `0x08` — steer clockwise, `car_direction += 1` (`0x1671a`, `0x1664b`).
    pub steer_right: bool,
}

impl Controls {
    /// Decode the raw control byte (`0x806be`).
    #[inline]
    pub fn from_bits(bits: u8) -> Self {
        Controls {
            accelerate: bits & 0x10 != 0,
            brake: bits & 0x40 != 0,
            steer_left: bits & 0x04 != 0,
            steer_right: bits & 0x08 != 0,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Reconstructed trig table (fine sin/cos, 256 steps per quarter, scaled by 256)
// ---------------------------------------------------------------------------------------------

/// Quarter sine table: `SINCOS_QUARTER[i] = round(256 * sin(i * (pi/2) / 256))` for `i` in
/// `0..=256`, used by [`unit_vector`]. The game's `0x35e9a`/`0x35f19` index a 256-per-quarter
/// sin/cos table through the runtime pointer `[0x8268f]`, which is zero in the static image, so
/// this is a reconstruction. It is exact at the quadrant boundaries (`SINCOS_QUARTER[0] == 0`,
/// `SINCOS_QUARTER[256] == 256`), hence exact for the cardinal directions the documented
/// invariants use.
/// A race reads the real table from the program ([`MathTables`]).
#[rustfmt::skip]
pub const SINCOS_QUARTER: [i16; 257] = [
    0, 2, 3, 5, 6, 8, 9, 11, 13, 14, 16, 17, 19, 20, 22, 24,
    25, 27, 28, 30, 31, 33, 34, 36, 38, 39, 41, 42, 44, 45, 47, 48,
    50, 51, 53, 55, 56, 58, 59, 61, 62, 64, 65, 67, 68, 70, 71, 73,
    74, 76, 77, 79, 80, 82, 83, 85, 86, 88, 89, 91, 92, 94, 95, 97,
    98, 99, 101, 102, 104, 105, 107, 108, 109, 111, 112, 114, 115, 117, 118, 119,
    121, 122, 123, 125, 126, 128, 129, 130, 132, 133, 134, 136, 137, 138, 140, 141,
    142, 144, 145, 146, 147, 149, 150, 151, 152, 154, 155, 156, 157, 159, 160, 161,
    162, 164, 165, 166, 167, 168, 170, 171, 172, 173, 174, 175, 177, 178, 179, 180,
    181, 182, 183, 184, 185, 186, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197,
    198, 199, 200, 201, 202, 203, 204, 205, 206, 207, 207, 208, 209, 210, 211, 212,
    213, 214, 215, 215, 216, 217, 218, 219, 220, 220, 221, 222, 223, 224, 224, 225,
    226, 227, 227, 228, 229, 229, 230, 231, 231, 232, 233, 233, 234, 235, 235, 236,
    237, 237, 238, 238, 239, 239, 240, 241, 241, 242, 242, 243, 243, 244, 244, 245,
    245, 245, 246, 246, 247, 247, 248, 248, 248, 249, 249, 249, 250, 250, 250, 251,
    251, 251, 252, 252, 252, 252, 253, 253, 253, 253, 254, 254, 254, 254, 254, 255,
    255, 255, 255, 255, 255, 255, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256,
];

/// Unit step vector for a full-circle angle (`0..1024`), scaled by 256. `0` is straight up,
/// clockwise, with screen coordinates (`+x` right, `+y` down): up = `(0, -256)`,
/// right = `(256, 0)`, down = `(0, 256)`, left = `(-256, 0)`.
///
/// This fixes the sign convention that `polar_to_vector` / `vector_to_angle_speed` share (the
/// game's per-entry signs live in the runtime table; we pick a self-consistent convention here).
#[inline]
pub fn unit_vector(angle: u16) -> (i32, i32) {
    let a = angle & ANGLE_MASK;
    let q = a / QUARTER; // 0..3
    let idx = (a % QUARTER) as usize; // 0..255
    let s = SINCOS_QUARTER[idx] as i32; // sin within quarter
    let c = SINCOS_QUARTER[QUARTER as usize - idx] as i32; // cos within quarter
    match q {
        0 => (s, -c),
        1 => (c, s),
        2 => (-s, c),
        _ => (-c, -s),
    }
}

// ---------------------------------------------------------------------------------------------
// polar_to_vector (0x35e9a) and vector_to_angle_speed (0x35f19)
// ---------------------------------------------------------------------------------------------

/// `polar_to_vector` (`0x35e9a`): component vector of magnitude `mag` along `angle`, in the
/// 16.8-ish fixed point the accumulator uses (unit vector scaled by 256, times `mag`). Returned
/// as `i64` so repeated accumulation can't overflow.
#[inline]
pub fn polar_to_vector(angle: u16, mag: i32) -> (i64, i64) {
    let (ux, uy) = unit_vector(angle);
    (ux as i64 * mag as i64, uy as i64 * mag as i64)
}

/// Integer square root (floor), float-free — stands in for the division-based magnitude
/// recovery in `0x35f19`.
#[inline]
fn isqrt(n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// `vector_to_angle_speed` (`0x35f19`): resolve the accumulated velocity vector back to a
/// `(travel_angle, speed)` pair, clamped to `top_speed` and floored at 0.
///
/// - Zero vector → speed 0 and `travel_angle = direction * 32` (`0x35f67`: the car keeps
///   pointing where it was).
/// - Otherwise `speed = |v| / 256` (`0x361b0` recovers the magnitude by dividing the larger
///   component by its sin/cos table entry; we use an integer hypot, exact when one component is
///   zero, i.e. at the cardinals) and `angle = atan2(v)` via the reconstructed table.
/// - Final speed is clamped to `top_speed` (`0x361b9`) and floored at 0 (`0x361d0`).
///
/// The documented divide-by-wrong-table-entry bug at exactly 256/512/768 (`docs/physics.md`,
/// `0x360e5`) is NOT reproduced here (it depends on the runtime table); left for the oracle.
pub fn vector_to_angle_speed(dx: i64, dy: i64, direction: u16, top_speed: i16) -> (u16, i16) {
    if dx == 0 && dy == 0 {
        // 0x35f67: speed 0, angle = direction<<5.
        return ((direction & 0x1f).wrapping_mul(32) & ANGLE_MASK, 0);
    }
    let mag = isqrt((dx * dx + dy * dy) as u64);
    let mut speed = (mag / 256) as i64;
    if speed > top_speed as i64 {
        speed = top_speed as i64; // 0x361b9: clamp to car_top_speed
    }
    if speed < 0 {
        speed = 0; // 0x361d0
    }
    let angle = atan2_angle(dx, dy);
    (angle, speed as i16)
}

/// Float-free `atan2` returning a `0..1024` angle in the convention of [`unit_vector`]
/// (0 = up/`-y`, clockwise). Binary search over the quarter table; exact at the cardinals.
fn atan2_angle(dx: i64, dy: i64) -> u16 {
    // Reduce to first-quadrant magnitudes and recover the quadrant from the signs, matching the
    // sign fold in 0x35f54..0x360e5.
    let ax = dx.unsigned_abs() as i64;
    let ay = dy.unsigned_abs() as i64;
    // idx in 0..256 within a quarter: smallest idx with sin(idx)/cos(idx) >= ax/ay, i.e.
    // SINCOS_QUARTER[idx]*ay >= SINCOS_QUARTER[256-idx]*ax.
    let mut lo = 0usize;
    let mut hi = QUARTER as usize;
    while lo < hi {
        let mid = (lo + hi) / 2;
        let s = SINCOS_QUARTER[mid] as i64;
        let c = SINCOS_QUARTER[QUARTER as usize - mid] as i64;
        if s * ay >= c * ax {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let idx = lo as u16; // 0 = pure -y (up), 256 = pure +x (right)
    // Place the quarter by the component signs (see unit_vector's quadrant layout).
    let up_down = if dy <= 0 { 0 } else { 1 }; // -y is "up" half
    let angle = match (dx >= 0, up_down) {
        (true, 0) => idx,                      // up→right quadrant 0
        (true, 1) => 2 * QUARTER - idx,        // right→down quadrant 1
        (false, 1) => 2 * QUARTER + idx,       // down→left quadrant 2
        _ => (4 * QUARTER - idx) & ANGLE_MASK, // left→up quadrant 3
    };
    angle & ANGLE_MASK
}

// ---------------------------------------------------------------------------------------------
// Ground / air force integration (the heart of update_car_motion)
// ---------------------------------------------------------------------------------------------

/// Integrate one tick of on-the-ground forces into `car.travel_angle` / `car.speed`
/// (`update_car_motion` `0x167d1`–`0x16947`). `slope_push` is the pre-decomposed slope vector
/// from the surface prologue (`0x8167b`/`0x8167f`); pass `(0, 0)` on flat ground.
///
/// The resulting vector is the sum of (all via [`polar_to_vector`]):
/// 1. `0x167d1` — old speed along `travel_angle`, less `grip + speed/128`.
/// 2. `0x16842` — `grip − drag + speed/128` along `slide_angle` (clamped to `speed − drag`).
/// 3. `0x16890` — `acceleration` along the on-screen direction, when accelerating.
/// 4. `0x168b4` — `¾·acceleration` backwards, when braking.
/// 5. `0x1691b` — the slope push, when `speed >= 128` or the throttle is held.
///
/// Driving straight (travel = slide = direction) these are collinear, so the net speed change is
/// `+accel − drag` under power, `−drag` coasting, `−drag − ¾accel` braking
/// (`docs/physics.md#one-tick-on-the-ground`), which the unit tests assert.
pub fn integrate_ground_forces(car: &mut CarState, controls: Controls, slope_push: (i32, i32)) {
    integrate_ground_forces_with(car, controls, slope_push, None);
}

/// [`integrate_ground_forces`] with the game's own angle tables when the host has them. Returns the
/// movement as a vector.
pub fn integrate_ground_forces_with(
    car: &mut CarState,
    controls: Controls,
    slope_push: (i32, i32),
    tables: Option<&MathTables>,
) -> (i64, i64) {
    let polar_to_vector = |angle: u16, mag: i32| match tables {
        Some(t) => t.vector(angle, mag),
        None => polar_to_vector(angle, mag),
    };
    let speed = car.speed as i32;
    let speed_over_128 = speed >> 7; // 0x167ec: speed/128 (also reused as 0x80d3b)
    let grip = car.grip as i32;
    let drag = car.drag as i32;
    let accel = car.acceleration as i32;

    // Force 1: along travel_angle, magnitude speed - (speed/128 + grip), floored at 0 (0x167e9).
    let mag1 = (speed - (speed_over_128 + grip)).max(0);
    let (mut dx, mut dy) = polar_to_vector(car.travel_angle, mag1);

    // Apply drag to get the working speed used to clamp force 2 (0x16828).
    let speed_after_drag = (speed - drag).max(0);

    // Force 2: along slide_angle, magnitude grip - drag + speed/128, clamped above by
    // speed_after_drag (0x1685d: if mag2 >= working speed, mag2 = working speed).
    let mut mag2 = grip - drag + speed_over_128;
    if mag2 < 0 || mag2 > speed_after_drag {
        // The comparison is unsigned, so a negative value is clamped as well.
        mag2 = speed_after_drag;
    }
    let (v2x, v2y) = polar_to_vector(car.slide_angle, mag2);
    dx += v2x;
    dy += v2y;

    // On-screen direction angle (car_state holds the drawn direction 0..31): state<<5.
    let dir_angle = ((car.state & 0x1f).wrapping_mul(32)) & ANGLE_MASK;

    if controls.brake {
        // Force 4: 3/4 of acceleration, backwards (dir_angle + 180deg), unless moving backwards
        // relative to facing at high speed (0x168b4 skip: speed > top/2 and the facing/travel
        // difference is in 0x100..0x301).
        let top_half = (car.top_speed as i32) / 2;
        let diff = (dir_angle.wrapping_sub(car.travel_angle)) & ANGLE_MASK;
        let skip = speed_after_drag > top_half && (0xff < diff && diff <= 0x301);
        if !skip {
            let brake_mag = accel - (accel >> 2); // accel - accel/4 = 3/4 accel
            let (bx, by) = polar_to_vector((dir_angle + 2 * QUARTER) & ANGLE_MASK, brake_mag);
            dx += bx;
            dy += by;
        }
    } else if controls.accelerate {
        // Force 3: full acceleration along the facing direction (0x16890).
        let (ax, ay) = polar_to_vector(dir_angle, accel);
        dx += ax;
        dy += ay;
    }

    // Force 5: slope push, unless a slow car (below 128) is accelerating (0x1691b).
    if speed_after_drag >= 0x80 || !controls.accelerate {
        dx += slope_push.0 as i64;
        dy += slope_push.1 as i64;
    }

    if let Some(t) = tables {
        t.resolve(car, dx, dy, true);
        return (dx, dy);
    }
    let (angle, new_speed) = vector_to_angle_speed(dx, dy, car.state, car.top_speed);
    car.travel_angle = settle_angle(angle, car.travel_angle, car.slide_angle);
    car.speed = new_speed;
    (dx, dy)
}

/// Quarter turn of an angle the way the original finds it (`0x35edc`): with signed comparisons, so
/// that anything negative is in the first quarter and anything above a full turn in the last.
fn quadrant(angle: u16) -> u16 {
    (angle as i16 >> 8).clamp(0, 3) as u16
}

/// `0x360f0`..`0x36148`, on the ground only: when the angle would move by at most one unit but
/// is not at the slide angle yet, push it two units towards the slide angle, so that rounding
/// cannot leave a car drifting for ever.
fn settle_angle(new: u16, old: u16, slide: u16) -> u16 {
    let change = new.wrapping_sub(old) & ANGLE_MASK;
    if (new != old && !matches!(change, 1 | 0x3ff)) || new == slide {
        return new;
    }
    let gap = new as i16 - slide as i16;
    let up = gap > 0x200 || (-0x200..0).contains(&gap);
    // The original does not wrap the result, and [`quadrant`] then takes -2 for a turn to the right.
    if up { new.wrapping_add(2) } else { new.wrapping_sub(2) }
}

/// Integrate one tick in the air (`update_car_motion` with `height > 0`): no drag, grip,
/// acceleration or braking — the car keeps its velocity (`docs/physics.md`, the height tests at
/// `0x167de`/`0x16819` skip every force). `slope_push` still applies when fast/throttled.
pub fn integrate_air_forces(car: &mut CarState, controls: Controls, slope_push: (i32, i32)) {
    integrate_air_forces_with(car, controls, slope_push, None);
}

/// [`integrate_air_forces`] with the game's own angle tables when the host has them.
pub fn integrate_air_forces_with(
    car: &mut CarState,
    controls: Controls,
    slope_push: (i32, i32),
    tables: Option<&MathTables>,
) -> (i64, i64) {
    let polar_to_vector = |angle: u16, mag: i32| match tables {
        Some(t) => t.vector(angle, mag),
        None => polar_to_vector(angle, mag),
    };
    let speed = car.speed as i32;
    let (mut dx, mut dy) = polar_to_vector(car.travel_angle, speed);
    if speed >= 0x80 || !controls.accelerate {
        dx += slope_push.0 as i64;
        dy += slope_push.1 as i64;
    }
    if let Some(t) = tables {
        t.resolve(car, dx, dy, false);
        return (dx, dy);
    }
    let (angle, new_speed) = vector_to_angle_speed(dx, dy, car.state, car.top_speed);
    car.travel_angle = angle;
    car.speed = new_speed;
    (dx, dy)
}

// ---------------------------------------------------------------------------------------------
// Exact angle arithmetic with the game's own tables
// ---------------------------------------------------------------------------------------------

/// `sine_table` (`0x74a80`) and `arctan_table` (`0x75090`), read by the host from the player's
/// `_MM2_.EXE`. They are not in this repository; without them the 256-step tables above are used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathTables {
    /// `(sin, cos)` for each of the 256 steps of a quarter turn, scaled by 2048.
    pub sine: [(u16, u16); 256],
    /// Rising tangents used to search for an angle.
    pub arctan: [u16; 256],
}

impl MathTables {
    /// Build from the raw bytes (1024 and 512 of them), or `None` if they do not look right.
    pub fn from_bytes(sine: &[u8], arctan: &[u8]) -> Option<Self> {
        let word = |b: &[u8], i: usize| Some(u16::from_le_bytes([*b.get(2 * i)?, *b.get(2 * i + 1)?]));
        let mut t = MathTables { sine: [(0, 0); 256], arctan: [0; 256] };
        for i in 0..256 {
            t.sine[i] = (word(sine, 2 * i)?, word(sine, 2 * i + 1)?);
            t.arctan[i] = word(arctan, i)?;
        }
        let ends = t.sine[0] == (0, 2048) && t.sine[255] == (2048, 0);
        (ends && t.arctan.windows(2).all(|w| w[0] <= w[1])).then_some(t)
    }

    /// `angle_to_vector` (`0x35e9a`), with `y` pointing down.
    pub fn vector(&self, angle: u16, mag: i32) -> (i64, i64) {
        let (sin, cos) = self.sine[(angle & 0xff) as usize];
        let (s, c) = (sin as i64 * mag as i64, cos as i64 * mag as i64);
        match quadrant(angle) {
            0 => (s, -c),
            1 => (c, s),
            2 => (-s, c),
            _ => (-c, -s),
        }
    }

    /// `vector_to_angle_speed` (`0x35f19`). The angle comes first and the speed is then the longer
    /// side divided by that angle's table entry, so a settled angle also changes the speed.
    pub fn resolve(&self, car: &mut CarState, dx: i64, dy: i64, on_ground: bool) {
        if dx == 0 && dy == 0 {
            car.speed = 0;
            car.travel_angle = (car.state << 5) & ANGLE_MASK;
            return;
        }
        // Quadrant, and the sides measured from the start of that quadrant.
        let quadrant: u16 = match (dx.signum(), dy.signum()) {
            (0, 1) | (-1, 1) => 2,
            (0, _) | (1, -1) => 0,
            (1, _) => 1,
            _ => 3,
        };
        let (ax, ay) = (dx.unsigned_abs() as u32, dy.unsigned_abs() as u32);
        let (across, along) = if quadrant & 1 == 0 { (ax, ay) } else { (ay, ax) };

        let step = if along > across {
            match self.search(along, across) {
                None => 0,
                Some(i) => (0x100 - i) & 0xff,
            }
        } else {
            match self.search(across, along) {
                None => 0xff,
                Some(i) => i.wrapping_sub(1) & 0xff,
            }
        };
        let mut angle = quadrant * 0x100 + step;
        if on_ground {
            angle = settle_angle(angle, car.travel_angle, car.slide_angle);
        }
        car.travel_angle = angle;

        let (sin, cos) = self.sine[(angle & 0xff) as usize];
        let (side, entry) = if along < across { (across, sin) } else { (along, cos) };
        let speed = if entry == 0 { 0 } else { (side / entry as u32) as u16 };
        car.speed = speed.min(car.top_speed as u16) as i16;
    }

    /// Index of `long / short` (as a 10-bit fixed-point ratio) in the tangent table; `None` if
    /// the short side is zero. The shifts copy the original's loss of precision.
    fn search(&self, mut long: u32, mut short: u32) -> Option<u16> {
        while short >= 0xffff {
            short >>= 1;
            long >>= 1;
        }
        if short == 0 {
            return None;
        }
        let room = long.leading_zeros();
        if room < 10 {
            long <<= room;
            short >>= 10 - room;
        } else {
            long <<= 9; // ten shifts are counted, but the last one is thrown away
        }
        let ratio = if short == 0 { 0xffff } else { (long / short).min(0xffff) as u16 };
        let (mut lo, mut hi) = (0usize, 255usize);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if ratio < self.arctan[mid] {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(lo as u16)
    }
}

// ---------------------------------------------------------------------------------------------
// Slide angle delay
// ---------------------------------------------------------------------------------------------

/// Per-tick slide step size (`0x16476`–`0x16498`): `((256 − min(speed,512)/2) >> 3) + 10`.
/// 42 steps/tick at a standstill, 10 at speed 512+ (`docs/physics.md`).
#[inline]
pub fn slide_step_size(speed: i16) -> i32 {
    let s = (speed as i32).min(0x200); // cap at 512 (0x16482)
    ((0x100 - (s >> 1)) >> 3) + 0xa
}

/// Advance `car_slide_angle` toward the car's facing (`0x164e5`–`0x16597`). The slide follows
/// `direction` with a delay; it moves 1, 2 or 3 steps per tick depending how far off it is
/// (`docs/physics.md`: "two or three times that when far off"), snapping on overshoot. When the
/// car is travelling roughly backwards relative to its facing the target flips 180°
/// (`0x164b7`: travel−facing in 0x160..0x2a0).
pub fn step_slide_angle(car: &mut CarState) {
    let step = slide_step_size(car.speed);
    let facing = (((car.direction & 0x1f) as i32) << 5) & ANGLE_MASK as i32;
    // Target: facing, flipped 180deg if moving backwards-ish (0x1649f block).
    let rel = ((facing - car.travel_angle as i32) & ANGLE_MASK as i32) as u16;
    let target = if rel > 0x160 && rel < 0x2a0 {
        ((facing + 2 * QUARTER as i32) & ANGLE_MASK as i32) as u16
    } else {
        facing as u16
    };

    let mut bx = car.slide_angle as i32;
    let diff = ((bx - target as i32) & ANGLE_MASK as i32) as u16;
    if diff == 0 {
        return; // 0x164f2: already aligned
    }

    if diff < 0x200 {
        // Need to decrease the angle (0x16504). 1/2/3 steps, by distance.
        let steps = if diff <= 0x80 {
            1
        } else if diff <= 0x100 {
            2
        } else if diff < 0x180 {
            3
        } else {
            // 0x16520: snap to target.
            car.slide_angle = target;
            return;
        };
        bx -= step * steps;
    } else {
        // Need to increase the angle (0x16547). Symmetric; far side (near 0x200) takes more.
        let steps = if diff >= 0x380 {
            1
        } else if diff >= 0x300 {
            2
        } else if diff > 0x280 {
            3
        } else {
            car.slide_angle = target;
            return;
        };
        bx += step * steps;
    }
    bx &= ANGLE_MASK as i32;
    // Overshoot check (0x16533/0x16571): if we crossed the target, snap to it.
    let new_diff = ((bx - target as i32) & ANGLE_MASK as i32) as u16;
    let crossed = if diff < 0x200 { new_diff > 0x200 } else { new_diff < 0x200 };
    car.slide_angle = if crossed { target } else { bx as u16 };
}

// ---------------------------------------------------------------------------------------------
// Speed dither (sub-pixel movement spread over 8 ticks)
// ---------------------------------------------------------------------------------------------

/// Reconstructed 8-phase dither pattern for a sub-pixel speed remainder (`0..64`): a byte whose
/// set bits mark which of 8 consecutive ticks get one extra pixel. The game reads this from
/// `speed_dither_table` (`0x75290`), which the host loads from the
/// player's `_MM2_.EXE`. This is only the fallback without that file: a reconstruction of the documented behaviour: "the remainder is spread over 8
/// ticks" (`docs/physics.md`). The bit count is `round(remainder / 8)` and the bits are laid out
/// in bit-reversed (ordered-dither) order so the extra pixels are spread as evenly as possible.
pub fn remainder_dither(remainder: i32) -> u8 {
    let rem = remainder.rem_euclid(64);
    let ones = ((rem + 4) / 8) as u32; // round(rem/8), 0..=8
    // Bit-reversed order of 0..7 gives an evenly spread sequence: 0,4,2,6,1,5,3,7.
    const ORDER: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];
    let mut pattern = 0u8;
    for &bit in ORDER.iter().take(ones as usize) {
        pattern |= 1 << bit;
    }
    pattern
}

/// Whole pixels moved on one tick at a given dither `phase` (`0..8`): `speed/64` plus the extra
/// pixel if this phase's dither bit is set (`0x169ab`: whole = `speed>>6`; the dither byte,
/// masked by the car's phase bit, adds at most 1).
#[inline]
pub fn pixels_this_tick(speed: i16, phase: u32) -> i32 {
    let whole = (speed as i32) >> 6; // speed/64
    let extra = (remainder_dither(speed as i32) >> (phase & 7)) & 1;
    whole + extra as i32
}

/// Total pixels moved over a full 8-tick dither cycle at constant `speed`
/// (`8*floor(speed/64) + popcount(dither)`), the quantity the dither must preserve.
pub fn pixels_per_8_ticks(speed: i16) -> i32 {
    8 * ((speed as i32) >> 6) + (remainder_dither(speed as i32).count_ones() as i32)
}

// ---------------------------------------------------------------------------------------------
// Wall bounce response
// ---------------------------------------------------------------------------------------------

/// How a wall is oriented where the car struck it, which decides the speed cost
/// (`docs/physics.md#walls`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallKind {
    /// Horizontal or vertical wall — costs a quarter of the speed (`0x175de`).
    Cardinal,
    /// Slanted wall — no extra speed cost (`0x175ed` reached with `0x81653` not 0/0x100).
    Slanted,
}

/// Apply a wall hit (`0x1759a`–`0x175fc`). `wall_angle` is the wall's surface angle (`0..1024`);
/// the car's travel is mirrored about it (`0x175a9`: `travel = 2*wall_angle − travel`), the car
/// keeps pointing the same way, a `Cardinal` wall takes a quarter of the speed, and the speed is
/// floored at [`WALL_SPEED_FLOOR`].
///
/// The `wall_angle` itself comes from the surface-geometry subsystem (the table reached via
/// `[0x82693]`); callers supply it through the wall seam. The quarter-cost / floor / mirror math
/// is the documented, byte-derived part reproduced here.
pub fn wall_bounce(car: &mut CarState, wall_angle: u16, kind: WallKind) {
    wall_bounce_at_least(car, wall_angle, kind, WALL_SPEED_FLOOR);
}

/// [`wall_bounce`] with the lowest speed after the hit (`0x81705..0x8170d`, one per side).
pub fn wall_bounce_at_least(car: &mut CarState, wall_angle: u16, kind: WallKind, min_speed: i16) {
    // Mirror travel about the wall angle (0x175a9: BX = wall; BX = (BX - travel) + wall).
    car.travel_angle = ((2 * wall_angle as i32 - car.travel_angle as i32) & ANGLE_MASK as i32) as u16;

    let mut speed = car.speed;
    if kind == WallKind::Cardinal {
        // 0x175de: speed -= speed/4, floored at 0.
        let q = speed >> 2;
        speed -= q;
        if speed < 0 {
            speed = 0;
        }
    }
    car.speed = speed.max(min_speed); // 0x175ed
}

// ---------------------------------------------------------------------------------------------
// Position step (move_car / move_car_pixels)
// ---------------------------------------------------------------------------------------------

/// Result of one wall probe during the walk (the surface seam's answer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Free to move onto this pixel.
    Open,
    /// A wall is here; the walk stops and the car bounces at this angle/kind.
    Wall { angle: u16, kind: WallKind },
}

/// The walk along a travel angle: 1/256 pixels per step in x and y, and the two signs.
pub(crate) fn walk_components(travel_angle: u16) -> (i32, i32, i32, i32) {
    // Quadrant decomposition of travel_angle over the 64-entry quarter table (0x16ba0:
    // AX = travel_angle >> 2; quadrant by <=0x3f / <=0x7f / <=0xbf / else).
    let a = travel_angle >> 2;
    let q = (a / 64).min(3);
    let (tbl_a, tbl_b) = match PIXEL_STEP_QUARTER.get((a - q * 64) as usize) {
        Some(&entry) => entry,
        // `settle_angle` can leave an angle just outside a full turn, and the original then reads
        // past its table. Behind it follows the sine table, which starts with 0 and 2048.
        None if a == 0x100 => (0, 2048),
        // For -1 and -2 it reads the last menu picture (`0x8467c`, row 17 of `0x8303a`): two pixels
        // per value, so the car moves on both axes with every step.
        None => (0x5b5b, 0x5b5b),
    };
    // In quadrant 0 the first table value is the x component and the second the y component; the
    // other quadrants swap/sign per the branch structure. (dx_sign, dy_sign, swap_axes):
    match q {
        // q0 up->right: +x from tbl.0, -y from tbl.1 (0x17153: ADD x, SUB y)
        0 => (tbl_a as i32, tbl_b as i32, 1, -1),
        // q1 right->down: entries swap (0x16f86: CX=tbl.0, BX=tbl.1), +x, +y (0x1702c/0x1704a)
        1 => (tbl_b as i32, tbl_a as i32, 1, 1),
        // q2 down->left: (0x16dac: BX=tbl.0, CX=tbl.1), -x, +y (0x16e52/0x16e70)
        2 => (tbl_a as i32, tbl_b as i32, -1, 1),
        // q3 left->up: swap, -x, -y (0x16bd5: CX=tbl.0, BX=tbl.1)
        _ => (tbl_b as i32, tbl_a as i32, -1, -1),
    }
}

/// Step the car `steps` whole pixels along `travel_angle`, one pixel at a time, bouncing on the
/// first wall (`move_car_pixels` `0x16b60`). `probe(x, y)` is the surface seam: it reports
/// whether the pixel at `(x, y)` is a wall (the game looks it up through `[0x82693]`; walls below
/// map-tile `0x20` never block — that filter lives in the seam).
///
/// The per-axis advance uses the game's multiply-Bresenham over [`PIXEL_STEP_QUARTER`]: on step
/// `n` the car moves one pixel on an axis when `floor(step_component*n/256)` ticked past
/// `floor(step_component*(n-1)/256)` (`0x171ab`…). `frac_n` is the persistent sub-pixel counter
/// (`0x80e41`); thread the same value across calls for continuity, or start at 0.
///
/// Walls are skipped entirely when the car is high (`height >= 14`) or rising fast
/// (`vertical_speed >= 6`) — `0x16bec`/`0x17173`.
pub fn move_car_pixels<F>(car: &mut CarState, steps: i32, frac_n: &mut u16, mut probe: F)
where
    F: FnMut(i16, i16) -> Probe,
{
    if steps <= 0 {
        return;
    }
    let (comp_x, comp_y, sx, sy) = walk_components(car.travel_angle);

    let walls_active = car.height < WALL_IGNORE_HEIGHT && car.vertical_speed < WALL_IGNORE_VSPEED;

    for _ in 0..steps {
        let n = *frac_n as i32;
        *frac_n = frac_n.wrapping_add(1);
        let n1 = n + 1;
        // Pixel ticks when the integer part of component*n changes (0x171ab multiply-Bresenham).
        let dx_pixel = ((comp_x * n1) >> 8) - ((comp_x * n) >> 8);
        let dy_pixel = ((comp_y * n1) >> 8) - ((comp_y * n) >> 8);

        if dy_pixel != 0 {
            let ny = (car.y as i32 + sy) as i16;
            if walls_active {
                if let Probe::Wall { angle, kind } = probe(car.x, ny) {
                    wall_bounce(car, angle, kind);
                    return;
                }
            }
            car.y = ny;
        }
        if dx_pixel != 0 {
            let nx = (car.x as i32 + sx) as i16;
            if walls_active {
                if let Probe::Wall { angle, kind } = probe(nx, car.y) {
                    wall_bounce(car, angle, kind);
                    return;
                }
            }
            car.x = nx;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Slope push table (static data at 0x78fe8, used by the surface-prologue seam)
// ---------------------------------------------------------------------------------------------

/// Per-direction slope push vectors (`0x78fe8`), one `(x, y)` pair per on-screen direction. The
/// surface prologue (`0x1621b`…) selects an entry by `(direction +/- 8) & 0x1f` and negates a
/// component per the slope's facing (surface codes `0x00/0x08/0x10/0x18`), then stores the result
/// at `0x8167b`/`0x8167f` for force 5. Embedded here (it is static, non-zero data) so the seam
/// that models the slope prologue can use it; the selection/negation logic is the surface
/// subsystem and is not ported here. 16 entries; the game's table repeats them for `0..31`.
#[rustfmt::skip]
pub const SLOPE_PUSH_TABLE: [(i32, i32); 16] = [
    (0, -10240), (-1920, -9920), (-3680, -8640), (-4800, -7040),
    (-4960, -4960), (-4800, -3200), (-3520, -1440), (-1920, -320),
    (0, 0), (1920, -320), (3520, -1440), (4800, -3200),
    (4960, -4960), (4800, -7040), (3680, -8640), (1920, -9920),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn base_car() -> CarState {
        let mut c = CarState::default();
        c.direction = 0;
        c.state = 0;
        c.travel_angle = 0;
        c.slide_angle = 0;
        c.top_speed = 1024; // high enough not to clamp the invariant tests
        c.turn_delay = 3;
        c
    }

    // --- unit_vector / converters at the cardinals (exact) ---

    #[test]
    fn angles_just_outside_a_turn_go_wrong_as_in_the_original() {
        assert_eq!(settle_angle(0, 0, 0x201), 0u16.wrapping_sub(2));
        assert_eq!(quadrant(0u16.wrapping_sub(2)), 0);
        assert_eq!(quadrant(1025), 3);
        let (x, y, sx, sy) = walk_components(0u16.wrapping_sub(2));
        assert!(x >= 256 && y >= 256 && (sx, sy) == (-1, -1)); // seen on track 1: 6 steps, (-6, -6)
        assert_eq!(walk_components(1024), (2048, 0, -1, -1));
    }

    #[test]
    fn unit_vector_cardinals() {
        assert_eq!(unit_vector(0), (0, -256)); // up
        assert_eq!(unit_vector(256), (256, 0)); // right
        assert_eq!(unit_vector(512), (0, 256)); // down
        assert_eq!(unit_vector(768), (-256, 0)); // left
        assert_eq!(unit_vector(128), (181, -181)); // 45deg up-right, matches PIXEL_STEP
    }

    #[test]
    fn converters_round_trip_cardinals() {
        for (angle, speed) in [(0u16, 200i16), (256, 150), (512, 90), (768, 300)] {
            let (dx, dy) = polar_to_vector(angle, speed as i32);
            let (a, s) = vector_to_angle_speed(dx, dy, 0, 1024);
            assert_eq!((a, s), (angle, speed), "round trip at {angle}");
        }
    }

    #[test]
    fn zero_vector_keeps_facing() {
        let (a, s) = vector_to_angle_speed(0, 0, 5, 1024);
        assert_eq!(s, 0);
        assert_eq!(a, 5 * 32); // direction<<5
    }

    #[test]
    fn speed_clamped_to_top_speed() {
        let (dx, dy) = polar_to_vector(0, 500);
        let (_a, s) = vector_to_angle_speed(dx, dy, 0, 400);
        assert_eq!(s, 400);
    }

    // --- the documented per-tick invariants (docs/physics.md#one-tick-on-the-ground) ---

    #[test]
    fn accel_under_power_gains_accel_minus_drag() {
        let mut c = base_car();
        c.speed = 200;
        c.acceleration = 10;
        c.drag = 3;
        c.grip = 20;
        integrate_ground_forces(&mut c, Controls { accelerate: true, ..Default::default() }, (0, 0));
        assert_eq!(c.speed, 200 + 10 - 3, "gain should be acceleration - drag");
    }

    #[test]
    fn coasting_loses_drag() {
        let mut c = base_car();
        c.speed = 200;
        c.acceleration = 10;
        c.drag = 3;
        c.grip = 20;
        integrate_ground_forces(&mut c, Controls::default(), (0, 0));
        assert_eq!(c.speed, 200 - 3, "coast loss should be drag");
    }

    #[test]
    fn braking_loses_drag_plus_three_quarter_accel() {
        let mut c = base_car();
        c.speed = 200;
        c.acceleration = 12; // 3/4 = 9
        c.drag = 3;
        c.grip = 20;
        c.top_speed = 400; // speed (200) == top/2, so the brake is applied (0x168b4 JNC)
        integrate_ground_forces(&mut c, Controls { brake: true, ..Default::default() }, (0, 0));
        // loss = drag + 3/4*accel = 3 + 9 = 12
        assert_eq!(c.speed, 200 - 12);
    }

    #[test]
    fn force_direction_is_preserved_when_straight() {
        let mut c = base_car();
        c.speed = 200;
        c.acceleration = 10;
        c.drag = 3;
        c.grip = 20;
        integrate_ground_forces(&mut c, Controls { accelerate: true, ..Default::default() }, (0, 0));
        assert_eq!(c.travel_angle, 0, "straight-line travel stays up");
    }

    // --- wall invariants (docs/physics.md#walls) ---

    #[test]
    fn cardinal_wall_costs_a_quarter() {
        let mut c = base_car();
        c.speed = 400;
        c.travel_angle = 100;
        wall_bounce(&mut c, 0, WallKind::Cardinal);
        assert_eq!(c.speed, 400 - 100, "quarter of 400 is 100");
    }

    #[test]
    fn slanted_wall_costs_nothing_extra() {
        let mut c = base_car();
        c.speed = 400;
        wall_bounce(&mut c, 128, WallKind::Slanted);
        assert_eq!(c.speed, 400, "slanted walls take no speed");
    }

    #[test]
    fn wall_hit_never_drops_below_floor() {
        let mut c = base_car();
        c.speed = 70; // quarter -> 70 - 17 = 53, below the 60 floor
        wall_bounce(&mut c, 0, WallKind::Cardinal);
        assert_eq!(c.speed, WALL_SPEED_FLOOR);
    }

    #[test]
    fn wall_mirrors_travel_about_wall_angle() {
        let mut c = base_car();
        c.speed = 400;
        c.direction = 4; // facing unchanged by a bounce
        c.travel_angle = 100;
        wall_bounce(&mut c, 0, WallKind::Cardinal); // mirror about 0 -> -100 -> 924
        assert_eq!(c.travel_angle, (1024 - 100) & 0x3ff);
        assert_eq!(c.direction, 4, "the car keeps pointing the same way");
    }

    // --- dither (docs/physics.md: sub-64 remainder spread over 8 ticks) ---

    #[test]
    fn dither_sums_to_whole_pixel_travel_over_8_ticks() {
        // Speed 64 = exactly 1 px/tick, no remainder: 8 pixels over 8 ticks.
        assert_eq!(pixels_per_8_ticks(64), 8);
        // Sum over the 8 phases equals pixels_per_8_ticks for several speeds.
        for speed in [0i16, 32, 64, 100, 128, 200, 255, 640] {
            let sum: i32 = (0..8).map(|p| pixels_this_tick(speed, p)).sum();
            assert_eq!(sum, pixels_per_8_ticks(speed), "phase sum at speed {speed}");
            // And it approximates the true travel speed*8/64 within one pixel.
            let truth = (speed as i32 * 8) / 64;
            assert!((sum - truth).abs() <= 1, "speed {speed}: sum {sum} vs {truth}");
        }
    }

    #[test]
    fn dither_remainder_bit_counts() {
        assert_eq!(remainder_dither(0).count_ones(), 0);
        assert_eq!(remainder_dither(32).count_ones(), 4); // 32/64 -> half the ticks
        assert_eq!(remainder_dither(63).count_ones(), 8); // nearly a whole extra pixel
    }

    // --- position step over PIXEL_STEP_QUARTER ---

    #[test]
    fn straight_up_moves_in_negative_y() {
        let mut c = base_car();
        c.travel_angle = 0;
        let mut n = 0u16;
        move_car_pixels(&mut c, 10, &mut n, |_x, _y| Probe::Open);
        assert_eq!((c.x, c.y), (0, -10), "10 pixels straight up");
    }

    #[test]
    fn straight_right_moves_in_positive_x() {
        let mut c = base_car();
        c.travel_angle = 256; // right
        let mut n = 0u16;
        move_car_pixels(&mut c, 10, &mut n, |_x, _y| Probe::Open);
        assert_eq!((c.x, c.y), (10, 0));
    }

    #[test]
    fn diagonal_step_moves_both_axes_equally() {
        let mut c = base_car();
        c.travel_angle = 128; // 45deg up-right: +x, -y, equal amounts
        let mut n = 0u16;
        move_car_pixels(&mut c, 16, &mut n, |_x, _y| Probe::Open);
        assert_eq!(c.x, -c.y, "45deg keeps |x| == |y|");
        assert!(c.x > 0 && c.y < 0, "up-right quadrant");
    }

    #[test]
    fn walk_stops_and_bounces_on_wall() {
        let mut c = base_car();
        c.travel_angle = 256; // moving right
        c.speed = 400;
        let mut n = 0u16;
        // Wall at x == 5.
        move_car_pixels(&mut c, 10, &mut n, |x, _y| {
            if x >= 5 {
                Probe::Wall { angle: 256, kind: WallKind::Cardinal }
            } else {
                Probe::Open
            }
        });
        assert_eq!(c.x, 4, "stops just before the wall");
        assert_eq!(c.speed, 300, "cardinal wall took a quarter");
    }

    #[test]
    fn high_car_ignores_walls() {
        let mut c = base_car();
        c.travel_angle = 256;
        c.height = WALL_IGNORE_HEIGHT; // airborne high enough
        let mut n = 0u16;
        let mut probed = false;
        move_car_pixels(&mut c, 5, &mut n, |_x, _y| {
            probed = true;
            Probe::Wall { angle: 256, kind: WallKind::Cardinal }
        });
        assert!(!probed, "walls are not probed at height 14+");
        assert_eq!(c.x, 5);
    }

    // --- slide angle delay ---

    #[test]
    fn slide_step_size_slow_and_fast() {
        assert_eq!(slide_step_size(0), 42); // standstill
        assert_eq!(slide_step_size(512), 10); // speed 512+
        assert_eq!(slide_step_size(1000), 10); // capped at 512
    }

    #[test]
    fn slide_angle_chases_facing() {
        let mut c = base_car();
        c.direction = 2; // facing angle 64
        c.speed = 512; // step 10
        c.travel_angle = 64; // aligned, so target = facing (no 180 flip)
        c.slide_angle = 0;
        step_slide_angle(&mut c);
        assert_eq!(c.slide_angle, 10, "one step of 10 toward facing 64");
    }

    #[test]
    fn slide_angle_snaps_when_aligned() {
        let mut c = base_car();
        c.direction = 0;
        c.speed = 512;
        c.travel_angle = 0;
        c.slide_angle = 64; // target 0, diff 64 (<=0x80) -> one step of 10 toward 0
        step_slide_angle(&mut c);
        assert_eq!(c.slide_angle, 64 - 10);
    }

    #[test]
    fn controls_decode() {
        let c = Controls::from_bits(0x10 | 0x04);
        assert!(c.accelerate && c.steer_left && !c.brake && !c.steer_right);
    }
}
