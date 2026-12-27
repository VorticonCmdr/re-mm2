//! The race simulation, tick for tick as in the original (`docs/game-flow.md`, `docs/physics.md`).

pub mod car;
pub mod player_keys;
pub mod course_build;
pub mod course_track;
pub mod cpu;
pub mod finish;
pub mod physics;
pub mod race;
pub mod race_logic;
pub mod speech;
pub mod surface;
pub mod surface_more;
pub mod tables;
pub mod track_code;
pub mod camera;
pub mod car_update;
pub mod track_table;
pub mod track_position;
pub mod respawn;
pub mod rounds;
pub mod vehicle_table;
pub mod builtin_track;
pub mod car_setup;
pub mod units;

use crate::SUB_TICKS_PER_FRAME;

/// Number of cars in a race (cars 1..4 in the docs).
pub const MAX_CARS: usize = 4;

/// Shared race timing/counters, advanced once per frame by the original's `timer_isr`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaceClock {
    /// Free-running frame counter (`tick_count`).
    pub tick_count: u32,
    /// Race logic tick (`race_tick`), advanced with `tick_count` once per frame.
    pub race_tick: u32,
}

impl RaceClock {
    pub fn advance_frame(&mut self) {
        self.tick_count = self.tick_count.wrapping_add(1);
        self.race_tick = self.race_tick.wrapping_add(1);
    }
}

/// Convenience: sub-ticks per frame, for input sampling granularity.
pub const fn sub_ticks_per_frame() -> u32 {
    SUB_TICKS_PER_FRAME
}
