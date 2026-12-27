//! Per-car race state.
//!
//! In the original these are parallel arrays, one word per car, at the addresses noted on
//! each field (`docs/game_symbols.csv`). The port models them as a `CarState` struct; the
//! differential harness maps struct fields ↔ those addresses when checking tick-for-tick.
//!
//! Word fields are 16-bit in the game. Signed-ness per field follows how the code uses it
//! (positions/speeds/heights are signed; directions/flags/timers unsigned). Arithmetic
//! that must wrap at 16 bits is done explicitly in the function ports (e.g.
//! `update_car_motion`), not hidden in the field types.

use super::MAX_CARS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarState {
    /// `car_active` (0x80db3).
    pub active: u16,
    /// `car_x` (0x80dc5), world position.
    pub x: i16,
    /// `car_y` (0x80dd7).
    pub y: i16,
    /// `car_direction` (0x80de9): 0..31 clockwise, 0 = up — where the car points.
    pub direction: u16,
    /// `car_state` (0x80dfb): 0..31 the on-screen direction; ≥ 0x20 a crash/respawn step.
    pub state: u16,
    /// `car_travel_angle` (0x80e0d): 0..1023, 0 = up — where it is really moving.
    pub travel_angle: u16,
    /// `car_speed` (0x80e1f): 64 = 1 px/tick.
    pub speed: i16,
    /// `car_turn_counter` (0x80e43): counts up to `turn_delay`.
    pub turn_counter: u16,
    /// Pixel-step counter (0x80e31, one word per car): carries the sub-pixel position on.
    pub step_counter: u16,
    /// What the car's last pixel walk left in the scratch word `0x8267b`; the camera reads it.
    pub walk_word: u16,
    /// `car_turn_delay` (0x80e55): ticks per steering step.
    pub turn_delay: u16,
    /// `car_top_speed` (0x80e67).
    pub top_speed: i16,
    /// `car_acceleration` (0x80e79).
    pub acceleration: i16,
    /// `car_drag` (0x80e8b).
    pub drag: i16,
    /// `car_grip` (0x80e9d).
    pub grip: i16,
    /// `car_slide_angle` (0x80eaf): 0..1023, follows `direction` with a delay.
    pub slide_angle: u16,
    /// `car_progress` (0x80ec1): low byte = position along the track; bits 8..10 = respawn
    /// direction in 45° steps.
    pub progress: u16,
    /// `car_height` (0x80ed3): height above the ground (airborne when > 0).
    pub height: i16,
    /// `car_vertical_speed` (0x80ee5).
    pub vertical_speed: i16,
    /// `car_laps_left` (0x80ef7).
    pub laps_left: u16,
    /// `car_checkpoints` (0x80f09): four flag bytes.
    pub checkpoints: [u8; 4],
    /// `car_on_screen` (0x80f75): sounds play only when 1.
    pub on_screen: u16,
    /// `car_surface` (0x80f99): surface code under the car.
    pub surface: u8,
    /// `cpu_wanted_direction` (0x80fcf): direction-map value, 1..32 (CPU cars).
    pub cpu_wanted_direction: u16,
    /// `car_spin_timer` (0x81005): beach3 spins the car one step per frame.
    pub spin_timer: u16,
    /// `car_slippery_timer` (0x8108d): ticks of reduced grip left.
    pub slippery_timer: u16,
    /// `record_angle` (0x8104d): angle saved for the ghost recording.
    pub record_angle: u16,
    /// Saved track-segment endpoint coords A (`DAT_80f2d`/`f35`/`f3d`/`f45`, one 4-byte value per
    /// car): the first endpoint pair written by `find_track_position` and reloaded next tick by
    /// `update_progress`. Two packed 16-bit words.
    pub seg_a: u32,
    /// Saved track-segment endpoint coords B (`DAT_80f31`/`f39`/`f41`/`f49`).
    pub seg_b: u32,
}

impl CarState {
    /// On the ground (not airborne). The original treats height > 0 as in the air.
    #[inline]
    pub fn on_ground(&self) -> bool {
        self.height <= 0
    }
    /// A crash/respawn step is in progress (`state >= 0x20`).
    #[inline]
    pub fn in_crash_or_respawn(&self) -> bool {
        self.state >= 0x20
    }
}

/// The four cars of a race.
pub type Cars = [CarState; MAX_CARS];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_zero_and_on_ground() {
        let c = CarState::default();
        assert_eq!(c.speed, 0);
        assert!(c.on_ground());
        assert!(!c.in_crash_or_respawn());
    }

    #[test]
    fn state_and_height_predicates() {
        let mut c = CarState::default();
        c.height = 5;
        assert!(!c.on_ground());
        c.state = 0x20;
        assert!(c.in_crash_or_respawn());
        c.state = 0x1f;
        assert!(!c.in_crash_or_respawn());
    }
}
