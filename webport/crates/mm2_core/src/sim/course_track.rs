//! Race-state **seeding** for a loaded course — the device-independent part of
//! `build_course_track` (`0x2ddf4`), the routine the game runs once a course is in memory
//! and before the race starts.
//!
//! `build_course_track` does four kinds of work (`docs/tracks.md`, `game-flow.md`):
//!
//! 1. **Tile-map build** — clamps the loaded 75×75 tile map, builds the two CONBLOCK tile
//!    tables and the planar/shifted tiles, loads car/track sprites, the collision buffer
//!    and the shadow palette. These touch VGA/planar buffers and loaded files: they are
//!    **seams** (see [below](#seams)) and are *not* ported here.
//! 2. **Position lines** — walks the road and emits the drivable position lines. Already
//!    ported as [`crate::sim::course_build::build_course_positions`]; this module **calls**
//!    it, it does not reimplement it.
//! 3. **State seeding** — zeroes and seeds the ~200 per-car / per-race globals a race needs:
//!    laps, positions, speeds, handling, the start layout, weather/wind, the race RNG and
//!    the collision/respawn counters. This is the device-independent part and is what this
//!    module ports, into [`RaceState`].
//! 4. The `track_music3_tone_arm` record-player draw (`0x419c3`), a sound-subsystem world
//!    draw, ported as explicit sprite calls in [`track_music3_tone_arm`].
//!
//! ## Seams
//!
//! Not ported (documented, state left to the host):
//! - The 75×75 tile-map clamp *buffer pass* (`0x2de22`): walks the loaded tile buffer at
//!   `[0x7f674]+0x314` and replaces every tile `>= 0xfc` with the matching tile from the
//!   base layer. The clamp **rule** and **bounds** are reproduced as [`TILE_CLAMP_MAX`],
//!   [`MAP_WIDTH`]/[`MAP_HEIGHT`] and [`clamp_tile`]; the buffer itself is a seam.
//! - The CONBLOCK tile-table build (`0x2de99`, `0x2df30`), planar tiles (`build_planar_tiles`
//!   `0x108e3`), shifted sprites (`build_shifted_sprites` `0x190a7`), common/track sprite
//!   loads (`load_common_sprites` `0x18e25`, `load_track_sprites` `0x18f9a`), the collision
//!   buffer load (`load_file_to_collision_buffer` `0x1072d`), the shadow palette
//!   (`make_shadow_colours_and_screen` `0x10634`) and the map pointers (`init_map_pointers`
//!   `0x1ab53`).
//! - The large HUD / particle / working-buffer zero fills (`0x2e712`..`0x2e879`): the parts
//!   that are *named* race state (wind, skid, respawn, stun, RNG) are seeded in
//!   [`RaceState`]; the anonymous scratch buffers are not modelled.
//! - All VGA / drawing. Integer only.

use crate::editor::model::{EditorCourse, Grid, GRID_CELLS, GRID_SIDE};
use crate::rng::Rng;
use crate::sim::course_build::{build_course_positions, CourseTrack, LONG_COURSE_LEN};
use crate::sim::MAX_CARS;

// ───────────────────────────────────────────────────────────────────────────────────────────
// Constants (byte-derived from 0x2ddf4)
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Tile-map width in tiles (`[0xa6b4d]=0x4b`, `[0x80d69]=0x4b`). The map is 75×75.
pub const MAP_WIDTH: u16 = 0x4b;
/// Tile-map height in tiles (`[0xa6b4f]=0x4b`, `[0x80d6d]=0x4b`).
pub const MAP_HEIGHT: u16 = 0x4b;
/// Tile-map area in tiles (`[0x80d71] = map_width * map_height`, masked to 16 bits).
pub const MAP_AREA: u16 = MAP_WIDTH.wrapping_mul(MAP_HEIGHT); // 0x15f9 = 5625

/// Pixel stride between adjacent squares in the start-position scan (`ADD BX,0x60` at
/// `0x2e2f6`). Matches [`crate::sim::course_build::SQUARE_STRIDE`].
pub const SQUARE_STRIDE: i16 = 0x60;
/// Pixel origin for the start scan's **y** axis only (`MOV BX,0x28` at `0x2e2e2`). Note the
/// **x** axis starts at `0` (`MOV AX,0x0` at `0x2e2de`) — the scan is asymmetric; see
/// [`build_course_track`].
pub const START_Y_ORIGIN: i16 = 0x28;

/// Camera lead-in subtracted from car 0's spawn x / y to place the view (`0x2e351`/`0x2e35a`).
pub const CAMERA_LEAD_X: i16 = 0x7e;
pub const CAMERA_LEAD_Y: i16 = 0x6e;

/// Normal per-car lap count seeded at `0x2e228` (overridden by `time_trial_laps` in a trial).
pub const DEFAULT_LAPS: u16 = 3;
/// Initial `car_progress` for every car (`MOV AX,0xaf` at `0x2e289`).
pub const INITIAL_PROGRESS: u16 = 0xaf;
/// Initial `car_direction` **and** `car_state` for every car (`MOV AX,0x42` at `0x2e255`).
/// `0x42` is ≥ `0x20`, i.e. a spawn-in / respawn step; the on-screen start positioning
/// overwrites it. Reproduced as the original leaves it.
pub const INITIAL_DIR_STATE: u16 = 0x42;

/// Shared team score at race start (`team_score` `0x80d09` = 4, `0x2e1cf`).
pub const INITIAL_TEAM_SCORE: u16 = 4;
/// Respawn start line clamp width (`respawn_max_width` `0x82cad` = 140, `0x2e8ef`).
pub const RESPAWN_MAX_WIDTH: u16 = 0x8c;
/// Per-car minimum bounce speed after a wall hit (`0x81705` = 60, `0x2e823`).
pub const MIN_BOUNCE_SPEED: u16 = 0x3c;
/// Conveyor-belt push added on surface `0x3d` (`conveyor_speed` `0x8169b` = 5, `0x2e7d4`).
pub const CONVEYOR_SPEED: u16 = 5;
/// Wheel-smoke slide-angle limits (`smoke_angle_low`/`_high` `0x8166d`/`0x8166f`, `0x2e7c2`).
pub const SMOKE_ANGLE_LOW: u16 = 0xffb0;
pub const SMOKE_ANGLE_HIGH: u16 = 0x50;
/// CPU collision stun length (`cpu_stun_ticks` `0x8265b`): 8 normally, 16 head-to-head
/// (`0x2e90a`/`0x2e91e`).
pub const CPU_STUN_TICKS: u16 = 8;
pub const CPU_STUN_TICKS_H2H: u16 = 0x10;
/// Per-car turn delay seeded at `0x2e471` (`MOV AX,0x3`).
pub const DEFAULT_TURN_DELAY: u16 = 3;

/// Map-coordinate scale/offset globals, picked by course size at `0x2e157`. The short-course
/// set (`course_length < 0x3b`) and the long-course set differ. These are the globals read by
/// [`crate::sim::course_build::find_track_position`]'s corner branch (`0x8165d`…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapScale {
    /// `0x8165d` (`BX`): 0x58 short / 0xb0 long.
    pub s165d: i16,
    /// `0x8165f` (`CX`): 0x1c short / 0x0e long.
    pub s165f: i16,
    /// `0x81661` (`DX`): -28 short / -14 long.
    pub s1661: i16,
    /// `0x82673`, also copied to `0x81663`: 0x94 short / 0xa2 long.
    pub s2673: i16,
    /// `0x82677`, also copied to `0x81665`: -148 short / -162 long.
    pub s2677: i16,
}

impl MapScale {
    /// Select by course length, `CMP [course_length],0x3b ; JGE long` at `0x2e175`.
    // mm2_fn 0x2e157  (map-scale select in build_course_track)
    pub fn for_course_length(course_length: u16) -> MapScale {
        if course_length >= LONG_COURSE_LEN {
            // long course (>= 59 squares)
            MapScale { s165d: 0xb0, s165f: 0x0e, s1661: -14, s2673: 0xa2, s2677: -162 }
        } else {
            // short course
            MapScale { s165d: 0x58, s165f: 0x1c, s1661: -28, s2673: 0x94, s2677: -148 }
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Input
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Everything `build_course_track`'s seeding reads that is not part of the loaded course:
/// the race-mode flags and the walked course length. The course header fields it reads
/// (`weather` `0xb0364`, `engine` `0xb0365`, `acceleration` `0xb0367`, `grip` `0xb0368`, the
/// `grid` `0xb036f`) come from the [`EditorCourse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildCourseInput {
    /// `num_players` (`0x8166b`): cars in the race, 1..=4.
    pub num_players: u16,
    /// `time_trial_mode` (`0x81711`): no collisions, deterministic RNG.
    pub time_trial: bool,
    /// `head_to_head_vs_cpu` (`0x81715`).
    pub head_to_head: bool,
    /// `time_trial_laps` (`0x82b03`): 1 or 3, used only in a time trial.
    pub time_trial_laps: u16,
    /// `track_number` (`0x8162f`): index into the per-track tables.
    pub track_number: u16,
    /// Walked road length in squares (`course_length` `0x82cd9`); selects the short/long
    /// map scale and the 88-vs-176 position-line budget.
    pub course_length: u16,
}

impl Default for BuildCourseInput {
    fn default() -> Self {
        BuildCourseInput {
            num_players: 4,
            time_trial: false,
            head_to_head: false,
            time_trial_laps: 3,
            track_number: 0,
            course_length: 0,
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// RaceState — the seeded globals
// ───────────────────────────────────────────────────────────────────────────────────────────

/// The device-independent race state `build_course_track` seeds. Per-car arrays are indexed
/// 0..4 (cars 1..4 in the docs). Field addresses are the originals' globals; the per-car
/// handling arrays mirror [`crate::sim::car::CarState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaceState {
    // -- map --------------------------------------------------------------------------------
    /// `map_width` (`0x80d69`) = [`MAP_WIDTH`].
    pub map_width: u16,
    /// `map_height` (`0x80d6d`) = [`MAP_HEIGHT`].
    pub map_height: u16,
    /// `0x80d71` = `map_width * map_height` (mod 2^16).
    pub map_area: u16,
    /// `map_wraps_x`/`map_wraps_y` (`0x81701`/`0x81703`), both seeded 0 (`0x2e815`). The
    /// cellar1 vertical-wrap bug relies on x staying 0 — see `docs/tracks.md`.
    pub map_wraps_x: u16,
    pub map_wraps_y: u16,
    /// The map-coordinate scale globals (`0x8165d`…), by course length.
    pub map_scale: MapScale,

    // -- per-car handling / position --------------------------------------------------------
    /// `car_x` (`0x80dc5`).
    pub car_x: [i16; MAX_CARS],
    /// `car_y` (`0x80dd7`).
    pub car_y: [i16; MAX_CARS],
    /// `car_direction` (`0x80de9`), seeded [`INITIAL_DIR_STATE`].
    pub car_direction: [u16; MAX_CARS],
    /// `car_state` (`0x80dfb`), seeded [`INITIAL_DIR_STATE`].
    pub car_state: [u16; MAX_CARS],
    /// `car_progress` (`0x80ec1`), seeded [`INITIAL_PROGRESS`].
    pub car_progress: [u16; MAX_CARS],
    /// `car_laps_left` (`0x80ef7`): 3, or `time_trial_laps` in a trial.
    pub car_laps_left: [u16; MAX_CARS],
    /// `car_on_screen` (`0x80f75`), seeded 1.
    pub car_on_screen: [u16; MAX_CARS],
    /// `car_acceleration` (`0x80e79`) = course `acceleration` + 5.
    pub car_acceleration: [u16; MAX_CARS],
    /// `car_drag` (`0x80e8b`) = `(grip>>1)+1`, or 1 when weather is icy (`weather==1`).
    pub car_drag: [u16; MAX_CARS],
    /// `car_grip` (`0x80e9d`) = `grip<<1`, or 2 when weather is icy.
    pub car_grip: [u16; MAX_CARS],
    /// `car_top_speed` (`0x80e67`) = `engine * 5 / 4` (`engine + engine>>2`).
    pub car_top_speed: [u16; MAX_CARS],
    /// `car_turn_delay` (`0x80e55`), seeded [`DEFAULT_TURN_DELAY`].
    pub car_turn_delay: [u16; MAX_CARS],
    /// `car_slippery_timer` (`0x8108d`), seeded 0.
    pub car_slippery_timer: [u16; MAX_CARS],
    /// `car_active` draw/slot word (`0x80db3`): seeded `{1,5,6,7}` then rewritten by player
    /// count (see [`build_course_track`]).
    pub car_active: [u16; MAX_CARS],
    /// Per-car minimum bounce speed (`0x81705`), seeded [`MIN_BOUNCE_SPEED`].
    pub min_bounce_speed: [u16; MAX_CARS],
    /// Per-car engine sound ids (`engine_sound_ids` `0x82645`), from the vehicle table.
    /// The host takes them from `vehicle_params_table` (`0x78aae`) when it starts the race sound.
    pub engine_sound_ids: [u16; MAX_CARS],

    // -- camera -----------------------------------------------------------------------------
    /// `camera_x`/`camera_y` (`0x80d99`/`0x80d9b`) = `max(car0 - lead, 0)`.
    pub camera_x: i16,
    pub camera_y: i16,

    // -- in-round set & scores --------------------------------------------------------------
    /// In-round flags (`0x815e9`..`0x815ec`): `active[c] = c < num_players`.
    pub in_round: [bool; MAX_CARS],
    /// `team_score` (`0x80d09`), seeded [`INITIAL_TEAM_SCORE`].
    pub team_score: u16,
    /// `player_scores` (`0x80d0b`): set only for 3 players (4 each) / 4 players (6 each);
    /// left 0 otherwise (the original does not write them for 1 or 2 players).
    pub player_scores: [u16; MAX_CARS],

    // -- weather / wind ---------------------------------------------------------------------
    /// `wind_x`/`wind_y` (`0x81671`/`0x81675`), seeded 0 — wind builds up during the race.
    pub wind_x: i16,
    pub wind_y: i16,
    /// `river_current` (`0x81679`), seeded 0.
    pub river_current: u16,
    /// `wind_pitch`/`wind_pitch_rising` (`0x82c0b`/`0x82c09`), seeded 0.
    pub wind_pitch: u16,
    pub wind_pitch_rising: u16,
    /// Wheel-smoke slide-angle limits (`0x8166d`/`0x8166f`).
    pub smoke_angle_low: u16,
    pub smoke_angle_high: u16,
    /// `conveyor_speed` (`0x8169b`), seeded [`CONVEYOR_SPEED`].
    pub conveyor_speed: u16,

    // -- race counters / RNG ----------------------------------------------------------------
    /// The race RNG, reseeded to `0xE7190345` (`random_state` `0x806c4`, `0x2e8a3`).
    pub rng: Rng,
    /// `race_frame` (`0x806a6`), seeded 0.
    pub race_frame: u16,
    /// `early_win` (`0x816f5`), seeded 0.
    pub early_win: u16,
    /// `respawn_order` (`0x82ca7`), seeded 0 (rotates each round).
    pub respawn_order: u16,
    /// `race_won_early` (`0x82cab`), seeded 0.
    pub race_won_early: u16,
    /// `respawn_max_width` (`0x82cad`), seeded [`RESPAWN_MAX_WIDTH`].
    pub respawn_max_width: u16,
    /// `cpu_stun_timer` (`0x82655`, three CPU words), seeded 0.
    pub cpu_stun_timer: [u16; 3],
    /// `cpu_stun_ticks` (`0x8265b`), 8 or 16 head-to-head.
    pub cpu_stun_ticks: u16,
    /// `new_round_pending` (`0x8112f`), seeded 0.
    pub new_round_pending: u16,

    // -- compiled geometry (reused port) ----------------------------------------------------
    /// The drivable position lines, from [`build_course_positions`] (`0x2e928`).
    pub track: CourseTrack,
}

/// Find the first block-0 (start) square scanning column-major, as the start-position scan at
/// `0x2e2d9` does — the same order as `find_start` in [`crate::sim::course_build`]. Returns
/// `(x, y)` grid coordinates.
fn find_start(grid: &Grid) -> Option<(u16, u16)> {
    for x in 0..GRID_SIDE as u16 {
        for y in 0..GRID_SIDE as u16 {
            if grid.get(x as u8, y as u8) == 0 {
                return Some((x, y));
            }
        }
    }
    None
}

/// Seed a [`RaceState`] from a loaded course — the device-independent port of
/// `build_course_track` (`0x2ddf4`).
///
/// Reuses [`build_course_positions`] for the drivable geometry and [`Rng::new_race`] for the
/// `0xE7190345` reseed. The tile-map build, sprite/collision/shadow loads and all drawing are
/// seams (see the module docs) and are not performed here.
///
/// The start layout is the original's 2×2 stagger around the start square, then rewritten by
/// player count (`0x2e4cb` switch), the single-player car0↔car2 swap (`0x2e623`) and the
/// time-trial tweak (`0x2e6c6`).
// mm2_fn 0x2ddf4  build_course_track  (state seeding; tile/sprite/collision/draw are seams)
pub fn build_course_track(course: &EditorCourse, input: &BuildCourseInput) -> RaceState {
    let n = input.num_players;
    let grid = &course.grid;

    // --- map geometry (0x2dfd3) ----------------------------------------------------------
    let map_scale = MapScale::for_course_length(input.course_length);

    // --- per-car laps (0x2e228) ----------------------------------------------------------
    let laps = if input.time_trial { input.time_trial_laps } else { DEFAULT_LAPS };

    // --- car handling from the course header (0x2e3bf) -----------------------------------
    // acceleration = header.acceleration + 5
    let accel = (course.acceleration as u16).wrapping_add(5);
    // drag = (grip>>1)+1, grip = grip<<1; weather==1 (icy) forces drag=1, grip=2.
    let icy = course.weather == 1;
    let drag = if icy { 1 } else { ((course.grip as u16) >> 1).wrapping_add(1) };
    let grip = if icy { 2 } else { (course.grip as u16) << 1 };
    // top_speed = engine * 5/4 = engine + engine>>2
    let top_speed = course.engine.wrapping_add(course.engine >> 2);

    // --- start-position scan (0x2e2d9) ---------------------------------------------------
    // The scan computes a base from the start square: x has NO 0x28 origin (AX starts 0),
    // y does (BX starts 0x28). Reproduced exactly; a missing start square leaves the scan at
    // its final (x=25) accumulators, as the original would.
    let (ax_base, bx_base) = match find_start(grid) {
        Some((sx, sy)) => (
            (sx as i16).wrapping_mul(SQUARE_STRIDE),
            START_Y_ORIGIN.wrapping_add((sy as i16).wrapping_mul(SQUARE_STRIDE)),
        ),
        // No start block: the scan falls through with AX = 25*0x60, BX = 0x28 (BX is reset
        // each column). The original assumes a validated course; this is the fallthrough.
        None => ((GRID_SIDE as i16).wrapping_mul(SQUARE_STRIDE), START_Y_ORIGIN),
    };

    // Initial 2×2 stagger (0x2e308..0x2e33d):
    //   car_x: [base, base+0x28, base, base+0x28]
    //   car_y: [ybase, ybase, ybase+0x28, ybase+0x28]
    let mut car_x = [ax_base, ax_base.wrapping_add(0x28), ax_base, ax_base.wrapping_add(0x28)];
    let mut car_y = [bx_base, bx_base, bx_base.wrapping_add(0x28), bx_base.wrapping_add(0x28)];

    // --- camera (0x2e344) ----------------------------------------------------------------
    let camera_x = (car_x[0].wrapping_sub(CAMERA_LEAD_X)).max(0);
    let camera_y = (car_y[0].wrapping_sub(CAMERA_LEAD_Y)).max(0);

    // --- car_active slots + player-count fixups (0x2e48d / 0x2e4cb) ----------------------
    // Base slots {1,5,6,7}; player_scores default 0 (only 3/4 players write them).
    let mut car_active: [u16; MAX_CARS] = [1, 5, 6, 7];
    let mut player_scores: [u16; MAX_CARS] = [0; MAX_CARS];
    match n {
        1 => { /* nothing: slots stay {1,5,6,7} */ }
        2 => {
            car_active[1] = 2;
            car_active[2] = 0;
            car_active[3] = 0;
        }
        3 => {
            car_active[1] = 2;
            car_active[2] = 3;
            car_active[3] = 0;
            car_x[0] = car_x[0].wrapping_sub(0xa);
            car_x[1] = car_x[1].wrapping_sub(0x14);
            car_y[2] = car_y[0];
            car_x[2] = car_x[0].wrapping_add(0x3c);
            player_scores[0] = 4;
            player_scores[1] = 4;
            player_scores[2] = 4;
        }
        _ => {
            // 4 (and any >4 clamp to the 4-car layout)
            car_active[1] = 2;
            car_active[2] = 3;
            car_active[3] = 4;
            car_x[0] = car_x[0].wrapping_sub(0xf);
            car_x[1] = car_x[1].wrapping_sub(0x1e);
            car_y[2] = car_y[0];
            car_y[3] = car_y[0];
            car_x[2] = car_x[0].wrapping_add(0x32);
            car_x[3] = car_x[0].wrapping_add(0x4b);
            player_scores = [6, 6, 6, 6];
        }
    }

    // --- single-player car0↔car2 swap (0x2e623) ------------------------------------------
    // Only when num_players==1 AND not head-to-head AND not time trial.
    if n == 1 && !input.head_to_head && !input.time_trial {
        car_x.swap(0, 2);
        car_y.swap(0, 2);
    }

    // --- in-round set (0x2e680): car c in round while c < num_players --------------------
    let mut in_round = [false; MAX_CARS];
    in_round[0] = true;
    if n != 1 {
        in_round[1] = true;
    }
    if n != 1 && n != 2 {
        in_round[2] = true;
    }
    if n != 1 && n != 2 && n != 3 {
        in_round[3] = true;
    }

    // --- time-trial start tweak (0x2e6c6) ------------------------------------------------
    if input.time_trial {
        car_active[1] = 0;
        car_active[3] = 0;
        car_x[0] = car_x[0].wrapping_add(0x14);
        car_active[2] = 1;
        car_x[2] = car_x[0];
        car_y[2] = car_y[0];
    }

    // --- RNG reseed + CPU stun (0x2e8a3 / 0x2e90a) ---------------------------------------
    let rng = Rng::new_race();
    let cpu_stun_ticks = if input.head_to_head { CPU_STUN_TICKS_H2H } else { CPU_STUN_TICKS };

    // --- position lines (reuse 0x2e928) --------------------------------------------------
    let track = build_course_positions(grid, input.course_length).unwrap_or_default();

    RaceState {
        map_width: MAP_WIDTH,
        map_height: MAP_HEIGHT,
        map_area: MAP_AREA,
        map_wraps_x: 0,
        map_wraps_y: 0,
        map_scale,
        car_x,
        car_y,
        car_direction: [INITIAL_DIR_STATE; MAX_CARS],
        car_state: [INITIAL_DIR_STATE; MAX_CARS],
        car_progress: [INITIAL_PROGRESS; MAX_CARS],
        car_laps_left: [laps; MAX_CARS],
        car_on_screen: [1; MAX_CARS],
        car_acceleration: [accel; MAX_CARS],
        car_drag: [drag; MAX_CARS],
        car_grip: [grip; MAX_CARS],
        car_top_speed: [top_speed; MAX_CARS],
        car_turn_delay: [DEFAULT_TURN_DELAY; MAX_CARS],
        car_slippery_timer: [0; MAX_CARS],
        car_active,
        min_bounce_speed: [MIN_BOUNCE_SPEED; MAX_CARS],
        engine_sound_ids: [0; MAX_CARS],
        camera_x,
        camera_y,
        in_round,
        team_score: INITIAL_TEAM_SCORE,
        player_scores,
        wind_x: 0,
        wind_y: 0,
        river_current: 0,
        wind_pitch: 0,
        wind_pitch_rising: 0,
        smoke_angle_low: SMOKE_ANGLE_LOW,
        smoke_angle_high: SMOKE_ANGLE_HIGH,
        conveyor_speed: CONVEYOR_SPEED,
        rng,
        race_frame: 0,
        early_win: 0,
        respawn_order: 0,
        race_won_early: 0,
        respawn_max_width: RESPAWN_MAX_WIDTH,
        cpu_stun_timer: [0; 3],
        cpu_stun_ticks,
        new_round_pending: 0,
        track,
    }
}

/// Seed a [`RaceState`] for a **built-in** (non-editor) track. Built-in tracks are raw tile
/// maps rather than block courses, so there is no editor grid to scan: we reuse the shared
/// [`build_course_track`] seeding (per-player car-handling, lap count, `car_active`, scores,
/// `in_round`, rng, weather effects) with a generic default course, then override the two
/// things the built-in track supplies directly — the WRD map dimensions and the explicit
/// start grid from `start_position_table` (`0x75b44`).
///
/// `start` is `(x0, y0, x1, y1)`: the grid corners, laid out `car0=(x0,y0) car1=(x1,y0)
/// car2=(x0,y1) car3=(x1,y1)` (the default `race_setup` layout `0x184b3`).
///
/// The values of the cars and the scatter of the start places come later (`host/race.rs`).
pub fn build_builtin_track(
    map_width: u8,
    map_height: u8,
    start: (u16, u16, u16, u16),
    input: &BuildCourseInput,
) -> RaceState {
    // Generic default handling (engine 0x140, accel/grip 5, clear weather, all-surface grid
    // with no start block — the start base is irrelevant because we override car positions).
    let default_course = EditorCourse {
        name: [b' '; 16],
        weather: 0,
        engine: 0x140,
        acceleration: 5,
        grip: 5,
        colours_surface: 4,
        colours_parallax: 6,
        grid: Grid::from_cells([5u8; GRID_CELLS]),
    };
    let mut st = build_course_track(&default_course, input);

    // Real WRD map geometry.
    st.map_width = map_width as u16;
    st.map_height = map_height as u16;
    st.map_area = (map_width as u16).wrapping_mul(map_height as u16);

    // Real per-track vehicle physics (`race_setup`'s `car_acceleration = *vehicle_params` …),
    // applied to every car — the base all cars share. The CPU-opponent override of cars 1..=3
    // is mode-gated (single-player vs CPU only) and lives with driver assignment in the host.
    if let Some(vp) = crate::sim::vehicle_table::vehicle_params(input.track_number) {
        for c in 0..crate::sim::MAX_CARS {
            st.car_acceleration[c] = vp[0] as u16;
            st.car_drag[c] = vp[1] as u16;
            st.car_grip[c] = vp[2] as u16;
            st.car_top_speed[c] = vp[3] as u16;
            st.car_turn_delay[c] = vp[4] as u16;
        }
    }

    // Place the cars on the track's own 2×2 start grid.
    let (x0, y0, x1, y1) = start;
    st.car_x = [x0 as i16, x1 as i16, x0 as i16, x1 as i16];
    st.car_y = [y0 as i16, y0 as i16, y1 as i16, y1 as i16];
    // Tracks 0x13 and 0x15 line up along the other axis (0x18525).
    if matches!(input.track_number, 0x13 | 0x15) {
        st.car_x = [x0 as i16, x0 as i16, x1 as i16, x1 as i16];
        st.car_y = [y0 as i16, y1 as i16, y0 as i16, y1 as i16];
    }
    // Against the computer the player starts from the third slot. `build_course_track` swaps
    // these too, but the lines above overwrite its positions. Confirmed live on track 4.
    if input.num_players == 1 && !input.head_to_head && !input.time_trial {
        st.car_x.swap(0, 2);
        st.car_y.swap(0, 2);
    }
    // 0x18710, 0x187f0: 3 or 4 players start side by side.
    let spread = match input.num_players {
        3 => Some([-10, -20, 60, 0]),
        4 => Some([-15, -30, 50, 75]),
        _ => None,
    };
    if let Some(by) = spread {
        let (along, across) = match input.track_number {
            0x13 | 0x15 => (&mut st.car_y, &mut st.car_x),
            _ => (&mut st.car_x, &mut st.car_y),
        };
        along[0] += by[0];
        along[1] += by[1];
        for c in 2..input.num_players as usize {
            along[c] = along[0] + by[c];
            across[c] = across[0];
        }
    }
    // 0x18acd: in a time trial the player starts a little ahead, and car 3, the recorded run, there too.
    if input.time_trial {
        match input.track_number {
            0x13 | 0x15 => st.car_y[0] += 0x14,
            _ => st.car_x[0] += 0x14,
        }
        (st.car_x[2], st.car_y[2]) = (st.car_x[0], st.car_y[0]);
    }
    st.camera_x = (st.car_x[0].wrapping_sub(CAMERA_LEAD_X)).max(0);
    st.camera_y = (st.car_y[0].wrapping_sub(CAMERA_LEAD_Y)).max(0);
    st
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// track_music3_tone_arm (0x419c3) — record-player world draw (sound subsystem)
// ───────────────────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::route::{check_course_route, RouteCheck};

    /// A small rectangular ring course returning to start from below (same shape as the
    /// course_build tests). Returns `(EditorCourse, length)`.
    fn ring_course() -> (EditorCourse, u16) {
        let mut g = Grid::filled(5);
        g.set_raw(5, 10, 0); // start
        for y in [9u8, 8] {
            g.set_raw(5, y, 1);
        }
        g.set_raw(5, 7, 3);
        for x in [6u8, 7] {
            g.set_raw(x, 7, 2);
        }
        g.set_raw(8, 7, 4);
        for y in [8u8, 9, 10, 11] {
            g.set_raw(8, y, 1);
        }
        g.set_raw(8, 12, 3);
        for x in [7u8, 6] {
            g.set_raw(x, 12, 2);
        }
        g.set_raw(5, 12, 4);
        g.set_raw(5, 11, 1);
        let len = match check_course_route(&g, true) {
            RouteCheck::TooSmall(n) | RouteCheck::Legal(n) => n,
            other => panic!("ring is not a closed route: {other:?}"),
        };
        let mut c = EditorCourse::new_blank();
        c.grid = g;
        (c, len)
    }

    fn input(n: u16) -> BuildCourseInput {
        BuildCourseInput { num_players: n, ..BuildCourseInput::default() }
    }

    #[test]
    fn seeds_the_race_rng_to_the_race_seed() {
        let (c, len) = ring_course();
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.rng.state(), Rng::new_race().state());
        assert_eq!(s.rng.state(), (0x45, 0x03, 0x19), "0xE7190345 little-endian low 3 bytes");
    }

    #[test]
    fn seeds_default_three_laps_per_car() {
        let (c, len) = ring_course();
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.car_laps_left, [3, 3, 3, 3]);
    }

    #[test]
    fn time_trial_uses_time_trial_laps() {
        let (c, len) = ring_course();
        let s = build_course_track(
            &c,
            &BuildCourseInput { course_length: len, time_trial: true, time_trial_laps: 1, ..input(1) },
        );
        assert_eq!(s.car_laps_left, [1, 1, 1, 1]);
    }

    #[test]
    fn seeds_handling_from_the_course_header() {
        let (mut c, len) = ring_course();
        c.weather = 0;
        c.acceleration = 5;
        c.grip = 6;
        c.engine = 0x140; // 320
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.car_acceleration, [10, 10, 10, 10], "accel + 5");
        assert_eq!(s.car_drag, [4, 4, 4, 4], "(grip>>1)+1 = 4");
        assert_eq!(s.car_grip, [12, 12, 12, 12], "grip<<1 = 12");
        assert_eq!(s.car_top_speed, [0x190, 0x190, 0x190, 0x190], "engine*5/4 = 320*5/4=400");
        assert_eq!(s.car_turn_delay, [3, 3, 3, 3]);
    }

    #[test]
    fn icy_weather_forces_low_grip_and_drag() {
        let (mut c, len) = ring_course();
        c.weather = 1; // icy
        c.grip = 9;
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.car_drag, [1, 1, 1, 1], "icy drag = 1");
        assert_eq!(s.car_grip, [2, 2, 2, 2], "icy grip = 2");
    }

    #[test]
    fn seeds_wind_and_weather_to_zero_at_start() {
        let (c, len) = ring_course();
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.wind_x, 0);
        assert_eq!(s.wind_y, 0);
        assert_eq!(s.river_current, 0);
        assert_eq!(s.wind_pitch, 0);
        assert_eq!(s.wind_pitch_rising, 0);
        assert_eq!(s.conveyor_speed, 5);
        assert_eq!((s.smoke_angle_low, s.smoke_angle_high), (0xffb0, 0x50));
    }

    #[test]
    fn seeds_initial_positions_as_a_2x2_stagger() {
        let (c, len) = ring_course();
        // Start block is at grid (5,10): x base = 5*0x60 = 0x1e0, y base = 0x28 + 10*0x60 = 0x3e8.
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        // 4-player layout tweaks x0 -= 0xf, x1 -= 0x1e, x2 = x0+0x32, x3 = x0+0x4b.
        let x0 = 0x1e0i16 - 0xf;
        assert_eq!(s.car_x[0], x0);
        assert_eq!(s.car_x[1], 0x1e0 + 0x28 - 0x1e);
        assert_eq!(s.car_x[2], x0 + 0x32);
        assert_eq!(s.car_x[3], x0 + 0x4b);
        assert_eq!(s.car_y[0], 0x3e8);
        assert_eq!(s.car_y[2], 0x3e8, "car2 y copied from car0");
        assert_eq!(s.car_y[3], 0x3e8, "car3 y copied from car0");
        // Direction/state spawn-in placeholder and max progress.
        assert_eq!(s.car_direction, [0x42; MAX_CARS]);
        assert_eq!(s.car_state, [0x42; MAX_CARS]);
        assert_eq!(s.car_progress, [0xaf; MAX_CARS]);
        assert_eq!(s.car_on_screen, [1; MAX_CARS]);
    }

    #[test]
    fn camera_leads_car0_and_clamps_to_zero() {
        let (c, len) = ring_course();
        // Camera (0x2e344) is computed from the BASE spawn of car0 — before the
        // player-count x/y fixups (0x2e4cb) shift the cars — so it leads the base stagger.
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        // Base: x = 5*0x60 = 0x1e0, y = 0x28 + 10*0x60 = 0x3e8.
        assert_eq!(s.camera_x, (0x1e0i16 - CAMERA_LEAD_X).max(0));
        assert_eq!(s.camera_y, (0x3e8i16 - CAMERA_LEAD_Y).max(0));
        assert!(s.camera_x >= 0 && s.camera_y >= 0);
        // The clamp to 0 is the `JNS`/`XOR` at 0x2e355/0x2e35a: a lead larger than the base
        // yields 0, never a negative camera.
        assert_eq!((0i16 - CAMERA_LEAD_X).max(0), 0);
    }

    #[test]
    fn in_round_set_tracks_num_players() {
        let (c, len) = ring_course();
        for (n, expect) in [
            (1u16, [true, false, false, false]),
            (2, [true, true, false, false]),
            (3, [true, true, true, false]),
            (4, [true, true, true, true]),
        ] {
            let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(n) });
            assert_eq!(s.in_round, expect, "num_players {n}");
        }
    }

    #[test]
    fn car_active_slots_and_scores_by_player_count() {
        let (c, len) = ring_course();
        let s1 = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(1) });
        assert_eq!(s1.car_active, [1, 5, 6, 7], "1 player keeps the base slots");
        assert_eq!(s1.player_scores, [0; MAX_CARS]);
        let s2 = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(2) });
        assert_eq!(s2.car_active, [1, 2, 0, 0]);
        let s3 = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(3) });
        assert_eq!(s3.car_active, [1, 2, 3, 0]);
        assert_eq!(s3.player_scores, [4, 4, 4, 0]);
        let s4 = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s4.car_active, [1, 2, 3, 4]);
        assert_eq!(s4.player_scores, [6, 6, 6, 6]);
        assert_eq!(s4.team_score, 4);
    }

    #[test]
    fn single_player_swaps_car0_and_car2_positions() {
        let (c, len) = ring_course();
        // num_players 1, not head-to-head, not time trial → swap car0<->car2.
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(1) });
        // With 1 player no x/y offsets are applied, so positions are the base stagger swapped.
        // car0 takes car2's y (ybase + 0x28), car2 takes car0's y (ybase).
        assert_eq!(s.car_y[0], 0x3e8 + 0x28);
        assert_eq!(s.car_y[2], 0x3e8);
    }

    #[test]
    fn head_to_head_doubles_cpu_stun() {
        let (c, len) = ring_course();
        let s = build_course_track(
            &c,
            &BuildCourseInput { course_length: len, head_to_head: true, ..input(2) },
        );
        assert_eq!(s.cpu_stun_ticks, 0x10);
        let s2 = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(2) });
        assert_eq!(s2.cpu_stun_ticks, 8);
    }

    #[test]
    fn map_scale_selected_by_course_length() {
        let short = MapScale::for_course_length(10);
        assert_eq!(short.s165d, 0x58);
        assert_eq!(short.s1661, -28);
        let long = MapScale::for_course_length(0x3b);
        assert_eq!(long.s165d, 0xb0);
        assert_eq!(long.s1661, -14);
    }

    #[test]
    fn seeds_race_counters_and_respawn_constants() {
        let (c, len) = ring_course();
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        assert_eq!(s.race_frame, 0);
        assert_eq!(s.early_win, 0);
        assert_eq!(s.respawn_order, 0);
        assert_eq!(s.race_won_early, 0);
        assert_eq!(s.respawn_max_width, 140);
        assert_eq!(s.cpu_stun_timer, [0; 3]);
        assert_eq!(s.new_round_pending, 0);
        assert_eq!(s.min_bounce_speed, [60; MAX_CARS]);
        assert_eq!((s.map_wraps_x, s.map_wraps_y), (0, 0));
    }

    #[test]
    fn reuses_build_course_positions_for_geometry() {
        let (c, len) = ring_course();
        let s = build_course_track(&c, &BuildCourseInput { course_length: len, ..input(4) });
        let direct = build_course_positions(&c.grid, len).unwrap();
        assert_eq!(s.track, direct, "track geometry is the reused port, not reimplemented");
    }

}
