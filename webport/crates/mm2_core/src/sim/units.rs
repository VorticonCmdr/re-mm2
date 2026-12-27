//! Definitional units of the race simulation, from `docs/physics.md`.
//!
//! These are fixed by the game's design (not data-dependent), so they can be ported
//! exactly without the runtime tables:
//! - **Direction**: 32 steps clockwise, 0 = up (what the car points at).
//! - **Angle**: 1024 steps, so one direction step is 32 angle steps.
//! - **Speed**: 64 = 1 pixel per tick; the sub-64 remainder is spread over 8 ticks by
//!   `speed_dither_table` (`0x75290`).

/// Number of on-screen car directions (`car_direction` range).
pub const DIRECTIONS: u16 = 32;
/// Resolution of a full turn in angle steps (`car_travel_angle` / `car_slide_angle`).
pub const ANGLE_STEPS: u16 = 1024;
/// Angle steps per direction step (`ANGLE_STEPS / DIRECTIONS`).
pub const ANGLE_PER_DIRECTION: u16 = 32;
/// Speed value for exactly one pixel per tick.
pub const SPEED_UNIT: i32 = 64;

/// Angle (0..1024) for an on-screen direction (0..32). 0 = up, clockwise.
#[inline]
pub fn direction_to_angle(dir: u16) -> u16 {
    (dir % DIRECTIONS) * ANGLE_PER_DIRECTION
}

/// Nearest on-screen direction (0..32) for an angle (0..1024), rounding to nearest step.
#[inline]
pub fn angle_to_direction(angle: u16) -> u16 {
    ((angle as u32 + (ANGLE_PER_DIRECTION as u32 / 2)) / ANGLE_PER_DIRECTION as u32) as u16
        % DIRECTIONS
}

/// Whole pixels/tick carried by a speed value (the sub-unit remainder is dithered; see
/// [`speed_remainder`]).
#[inline]
pub fn speed_whole_pixels(speed: i32) -> i32 {
    speed.div_euclid(SPEED_UNIT)
}

/// The sub-pixel remainder (0..64) of a speed value, which `speed_dither_table` spreads
/// over 8 ticks.
#[inline]
pub fn speed_remainder(speed: i32) -> i32 {
    speed.rem_euclid(SPEED_UNIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_angle_roundtrip() {
        assert_eq!(direction_to_angle(0), 0); // up
        assert_eq!(direction_to_angle(8), 256); // quarter turn
        assert_eq!(direction_to_angle(16), 512); // down
        assert_eq!(direction_to_angle(31), 992);
        assert_eq!(direction_to_angle(32), 0); // wraps
        for d in 0..DIRECTIONS {
            assert_eq!(angle_to_direction(direction_to_angle(d)), d);
        }
    }

    #[test]
    fn angle_rounds_to_nearest_direction() {
        assert_eq!(angle_to_direction(15), 0); // just below the midpoint 16
        assert_eq!(angle_to_direction(16), 1); // midpoint rounds up
        assert_eq!(angle_to_direction(1023), 0); // wraps to up
    }

    #[test]
    fn speed_splits_into_pixels_and_remainder() {
        assert_eq!(speed_whole_pixels(64), 1);
        assert_eq!(speed_remainder(64), 0);
        assert_eq!(speed_whole_pixels(100), 1);
        assert_eq!(speed_remainder(100), 36);
        assert_eq!(speed_whole_pixels(640), 10);
        // reconstruct: whole*64 + remainder == speed
        for s in [0, 1, 63, 64, 65, 200, 1023] {
            assert_eq!(speed_whole_pixels(s) * SPEED_UNIT + speed_remainder(s), s);
        }
    }
}
