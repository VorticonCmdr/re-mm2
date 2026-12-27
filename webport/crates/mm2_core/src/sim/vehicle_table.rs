//! Per-track vehicle physics and the CPU-opponent tuning table, extracted byte-exact from the
//! shipped binary's static data and consumed by `race_setup` (`0x18200`).
//!
//! Two tables:
//!
//! * [`vehicle_params`] — `vehicle_params_table` (`0x78aae`), a per-`track_number` pointer to a
//!   9-word record. Words 0..5 are the car physics (`car_acceleration`, `car_drag`, `car_grip`,
//!   `car_top_speed`, `car_turn_delay`) `race_setup` loads for the **player** car; words 5..9 are
//!   engine/skid sound ids (not physics). Six slots are null (an unused track number).
//!
//! * [`CPU_OPPONENTS`] — the default `cpu_params` table (`0x78568`, the pointer
//!   `measure_screen_sizes`/the normal race path install), three CPU opponents of nine words each
//!   in the order `[accel, drag, grip, top_speed, turn_delay, brake_from, brake_limit, bend_speed,
//!   steering]` — exactly [`crate::sim::cpu::CpuParams::from_words`] order. `race_setup` copies
//!   record *i* into the scratch of CPU car *i+1* (cars 1..=3; car 0 is the player).
//!
//! All values are the literal 16-bit words at those addresses. The challenge and the super league bring their
//! own values for every race, which are read from the program ([`crate::front::RaceSetup::cpu_values`]).

/// A per-track vehicle record: `[accel, drag, grip, top_speed, turn_delay, snd, snd, snd, snd]`.
pub type VehicleRecord = [i16; 9];

/// The default CPU-opponent tuning (`cpu_params` @ `0x78568`), three opponents × nine words.
pub const CPU_OPPONENTS: [VehicleRecord; 3] = [
    [10, 4, 30, 374, 4, 250, 448, 280, 24],
    [10, 4, 30, 384, 4, 300, 512, 380, 24],
    [10, 4, 30, 380, 4, 200, 384, 200, 24],
];

/// `vehicle_params_table` (`0x78aae`), one record per `track_number` (0..60), `None` where the
/// slot is null (an unused track).
pub const VEHICLE_PARAMS: [Option<VehicleRecord>; 60] = [
    Some([9, 2, 15, 368, 3, 0, 113, 141, 142]),      // 0
    Some([10, 3, 20, 384, 4, 0, 113, 141, 142]),     // 1
    Some([12, 3, 30, 416, 3, 3, 116, 150, 151]),     // 2
    Some([8, 3, 5, 412, 3, 3, 116, 150, 151]),       // 3
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 4
    Some([10, 3, 20, 384, 4, 0, 113, 141, 142]),     // 5
    Some([12, 3, 15, 400, 3, 0, 113, 141, 142]),     // 6
    Some([10, 3, 20, 384, 4, 0, 113, 141, 142]),     // 7
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 8
    Some([8, 3, 5, 412, 3, 3, 116, 150, 151]),       // 9
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 10
    Some([12, 4, 40, 320, 4, 175, 119, 159, 160]),   // 11
    Some([8, 3, 5, 412, 3, 3, 116, 150, 151]),       // 12
    Some([12, 4, 40, 320, 4, 175, 119, 159, 160]),   // 13
    Some([12, 4, 18, 320, 4, 0, 113, 141, 142]),     // 14
    Some([6, 1, 2, 364, 2, 2, 115, 147, 148]),       // 15
    Some([12, 4, 40, 320, 4, 175, 119, 159, 160]),   // 16
    Some([6, 1, 2, 364, 2, 2, 115, 147, 148]),       // 17
    Some([10, 3, 20, 448, 3, 3, 116, 150, 151]),     // 18
    Some([10, 3, 20, 512, 3, 3, 116, 150, 151]),     // 19
    Some([10, 3, 20, 448, 3, 3, 116, 150, 151]),     // 20
    Some([10, 3, 20, 448, 3, 3, 116, 150, 151]),     // 21
    Some([10, 3, 20, 320, 4, 5, 118, 156, 157]),     // 22
    Some([10, 3, 20, 320, 4, 5, 118, 156, 157]),     // 23
    Some([10, 3, 20, 320, 4, 5, 118, 156, 157]),     // 24
    Some([10, 4, 10, 352, 3, 177, 178, 179, 180]),   // 25
    Some([10, 4, 10, 352, 3, 177, 178, 179, 180]),   // 26
    Some([10, 4, 10, 352, 3, 177, 178, 179, 180]),   // 27
    Some([10, 4, 10, 352, 3, 177, 178, 179, 180]),   // 28
    Some([10, 3, 20, 384, 3, 0, 113, 141, 142]),     // 29
    Some([10, 3, 20, 512, 3, 0, 113, 141, 142]),     // 30
    Some([10, 3, 40, 512, 3, 0, 113, 141, 142]),     // 31
    None,                                            // 32
    Some([12, 3, 15, 400, 3, 0, 113, 141, 142]),     // 33
    Some([12, 3, 15, 400, 3, 0, 113, 141, 142]),     // 34
    Some([10, 3, 20, 352, 3, 181, 182, 183, 184]),   // 35
    Some([10, 3, 20, 352, 3, 181, 182, 183, 184]),   // 36
    Some([10, 3, 20, 352, 3, 181, 182, 183, 184]),   // 37
    Some([10, 3, 20, 416, 3, 181, 182, 183, 184]),   // 38
    Some([10, 3, 30, 512, 3, 3, 116, 150, 151]),     // 39
    Some([10, 3, 30, 512, 3, 3, 116, 150, 151]),     // 40
    Some([12, 3, 30, 416, 3, 3, 116, 150, 151]),     // 41
    Some([12, 2, 20, 768, 3, 0, 113, 141, 142]),     // 42
    Some([6, 2, 4, 256, 3, 4, 117, 153, 154]),       // 43
    Some([6, 2, 4, 288, 3, 4, 117, 153, 154]),       // 44
    Some([4, 1, 2, 256, 3, 176, 120, 162, 163]),     // 45
    Some([4, 1, 2, 256, 3, 176, 120, 162, 163]),     // 46
    Some([10, 3, 15, 384, 3, 0, 113, 141, 142]),     // 47
    Some([10, 3, 15, 384, 3, 0, 113, 141, 142]),     // 48
    Some([10, 3, 15, 384, 3, 0, 113, 141, 142]),     // 49
    Some([10, 3, 20, 448, 3, 3, 116, 150, 151]),     // 50
    None,                                            // 51
    Some([12, 4, 10, 448, 3, 0, 113, 141, 142]),     // 52
    None,                                            // 53
    Some([10, 3, 20, 384, 4, 0, 113, 141, 142]),     // 54
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 55
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 56
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 57
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 58
    Some([7, 3, 20, 256, 4, 1, 114, 144, 145]),      // 59
];

/// The player car's physics record for `track_number` (`race_setup`'s
/// `vehicle_params = *(&vehicle_params_table + track*4)`), or `None` for a null slot.
pub fn vehicle_params(track_number: u16) -> Option<&'static VehicleRecord> {
    VEHICLE_PARAMS.get(track_number as usize).and_then(|o| o.as_ref())
}

/// The CPU-opponent tuning for a car slot (`car` is 1..=3; car 0 is the player), or `None`.
pub fn cpu_opponent(car: usize) -> Option<&'static VehicleRecord> {
    car.checked_sub(1).and_then(|i| CPU_OPPONENTS.get(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_match_the_binary() {
        // Spot values straight from the dump.
        assert_eq!(vehicle_params(0).unwrap()[..5], [9, 2, 15, 368, 3]);
        assert_eq!(vehicle_params(42).unwrap()[3], 768); // the fast track
        assert_eq!(vehicle_params(32), None);
        assert_eq!(vehicle_params(51), None);
        assert_eq!(vehicle_params(53), None);
        assert_eq!(CPU_OPPONENTS[0], [10, 4, 30, 374, 4, 250, 448, 280, 24]);
        assert_eq!(cpu_opponent(1), Some(&CPU_OPPONENTS[0]));
        assert_eq!(cpu_opponent(3), Some(&CPU_OPPONENTS[2]));
        assert_eq!(cpu_opponent(0), None);
        assert_eq!(cpu_opponent(4), None);
    }
}
