//! One tick of a race and the start and end of rounds (`docs/game-flow.md`).
//!
//! | Function | Addr | Ported as |
//! |---|---|---|
//! | `reset_race_state` | `0x14975` | [`Race::reset_race_state`] |
//! | `update_race` | `0x13ff2` | [`Race::update_race_impl`] — THE per-tick update, call order below |
//! | `update_race_timer` | `0x37f0c` | [`Race::tick_race_clock`] (the mm:ss clock core) |
//! | `check_race_finished` | `0x37d6b` | [`Race::check_race_finished`] (1 player), [`RoundState::check_race_finished`] (2) |
//! | `check_round_won` | `0x33a8a` | [`RoundState::check_round_won`] |
//! | `update_round_score` | `0x38831` | [`RoundState::update_round_score`] |
//! | `update_round_end` | `0x39d1c` | [`RoundState::update_round_end`] |
//! | per-car Move `0x157ab`+`update_car_motion 0x16210` | | [`step_car_motion`] — composed from the exported `physics` building blocks |
//! | per-car CPU `0x35490`… | | [`crate::sim::cpu::CpuDriver`] |
//! | per-car Surface `0x320d2`… | | [`Seams::surface_effects`] seam |
//! | per-car Track position `0x34ca9`… | | [`Seams::track_position`] seam |
//! | per-car Respawn `0x32d9d`… | | [`RoundState::respawn_car`] |
//! | per-car Draw `0x3701a`… | | [`Seams::draw_car`] seam |
//! | Laps `0x347b8`… | | [`Race::lap_bookkeeping`] (the all-4-checkpoints rule) |
//! | track code A `0x3f55e` / B `0x3a12b` | | [`Seams::track_code_a`] / [`Seams::track_code_b`] seams |
//!
//! # The `update_race` call order (established from `0x13ff2`)
//!
//! For a running race (past the start countdown), per logic tick:
//! 1. `check_round_won` (`0x142bb` → `0x33a8a`)
//! 2. engine and skid sounds (`0x142c0`); in the countdown the engines come after step 3.
//! 3. lap/finish/timer/round bookkeeping (`0x142e3`…): per-car **laps** (`0x347b8`…),
//!    `check_race_finished` (`0x37d6b`), `update_race_timer` (`0x37f0c`), `update_round_end`
//!    (`0x39d1c`) — which calls run depends on the player/car count (`[0x8166b]`).
//! 4. **per-car MOVE pass** (`0x14651`): for each active car — CPU drive (`0x35585`…, cars the
//!    computer owns), Move (`0x157ab`), Surface effects (`0x320d2`…).
//! 5. `track_code_a` (`0x3f55e`), then the collisions (`0x30e70`). Once a round is decided,
//!    `track_code_a` runs after step 6 instead, except on the helicopter tracks.
//! 6. **per-car DRAW/POSITION/RESPAWN pass** (`0x147b9`): for each active car — Draw (`0x3701a`…),
//!    Track position (`0x34ca9`…), Respawn (`0x32d9d`…).
//! 7. `track_code_b` (`0x3a12b`).
//! 8. `update_round_score` (`0x38831`).
//!
//! The two per-car passes are why `game-flow.md`'s per-car table splits into (Move, Surface) and
//! (Draw, Track position, Respawn): the game runs them as two separate loops, not one.
//!
//! What the race needs from outside (map, drawing, tables of the program) comes through [`Seams`]; the
//! defaults do nothing, so that a race can be tested without a track.

// The lifecycle/order mirrors hand-written asm; keep the per-car unrolled shapes rather than
// "idiomatic" rewrites so each step maps back to an instruction address.
#![allow(clippy::needless_range_loop)]

// mm2_fn 0x13da8  run_race
// mm2_fn 0x13e2a  race_start
// mm2_fn 0x13ff2  update_race
// mm2_fn 0x14975  reset_race_state
// mm2_fn 0x19262  clear_race_variables
// mm2_fn 0x37f0c  update_race_timer
// mm2_fn 0x37d6b  check_race_finished
// mm2_fn 0x157ab  move_car_p1 (update_car_motion 0x16210)

use super::car::{CarState, Cars};
use super::finish::{Finish, LapRules};
use super::cpu::{CpuDriver, CpuParams, DirectionSource};
use super::physics::{self, Controls as PhysControls, Probe};
use super::rounds::{Output, RoundState, Rules};
use super::{RaceClock, MAX_CARS};
use crate::platform::InputState;
use crate::rng::Rng;

/// A `car_state` (`0x80dfb`) at or above this means a crash/respawn step: the car does not take a
/// normal motion update (`move_car_p1` `0x1583a` tests `>= 0x24`; `0x15848` splits the
/// `0x20..0x24` respawn-drift band). We mirror the `>= 0x24` "skip motion" and the `>= 0x20`
/// "not a normal drive" gates.
const STATE_MOTION_SKIP: u16 = 0x24;
const STATE_DRIVING_MAX: u16 = 0x20;

// ───────────────────────────────────────────────────────────────────────────────────────────
// Seams: the subsystems this layer reaches but does not port (render, sound, collision, surface,
// track-surface probe, the per-track table load). Default no-ops; a test or the real host plugs
// in behaviour. Every method cites the original callee address.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// What the per-car move needs from the track-surface subsystem and the slope prologue.
pub trait MoveEnv {
    /// Wall probe for [`physics::move_car_pixels`]: is pixel `(x, y)` a wall? (`is_wall` `0x17f20`
    /// / `0x180b0`, reached through `[0x82693]`; the per-car map pointer is set at `0x14651`…).
    /// Default: open everywhere (no track loaded).
    fn wall_at(&self, _car: usize, _x: i16, _y: i16) -> Probe {
        Probe::Open
    }
    /// Map tile and surface code under a pixel, for the exact wall tests. `None` without a track,
    /// which falls back to [`MoveEnv::wall_at`].
    fn wall_cell(&self, _x: i16, _y: i16) -> Option<(i8, u8)> {
        None
    }
    /// Whether `car_surface` holds real codes, so slopes apply (`0x1626c`).
    fn has_surfaces(&self) -> bool {
        false
    }
    /// Map height in pixels, where a car leaving at the top or bottom comes back (`0x16a20`).
    /// 0 = no wrapping.
    fn map_height(&self) -> i16 {
        0
    }
    /// The same for left and right (`0x80d6b`); only the test drive of the kit has it (`0x2d49e`).
    fn map_width(&self) -> i16 {
        0
    }
    /// `[0x82c45]` = 0: a landing car bounces a quarter as high instead of nearly half.
    fn quarter_bounce(&self) -> bool {
        false
    }
    /// The pre-decomposed slope-push vector for this car this tick (surface prologue `0x1621b`,
    /// table `physics::SLOPE_PUSH_TABLE` at `0x78fe8`, result stashed at `0x8167b`/`0x8167f`).
    /// Default: flat ground, no push.
    fn slope_push(&self, _car: usize, _car_state: &CarState) -> (i32, i32) {
        (0, 0)
    }
    /// The CPU racing-line direction code under a world pixel (`get_map_direction` `0x35abb`,
    /// through the per-track 1plmaps direction layer `[0x82693]`). CPU cars steer toward this.
    /// Default: raw 0 ("no direction") so CPU cars coast on a track-less test, matching the bare
    /// faithful behaviour; a real race overrides it with the loaded direction map.
    fn direction_at(&self, _x: i16, _y: i16) -> u8 {
        0
    }
    /// The surface code under a world pixel (`car_surface_at` `0x35b55`, the per-track surface
    /// layer) for the ported ground-effect body [`crate::sim::surface::apply_surface_effects`].
    /// Default: `0xFF` normal floor (no effect), so a track-less test behaves exactly as before.
    fn surface_code_at(&self, _x: i16, _y: i16) -> u8 {
        0xFF
    }
    /// Which of 8 ticks get an extra pixel for a speed remainder `0..64` (`speed_dither_table`
    /// `0x75290`). The host reads it from the player's `_MM2_.EXE`; the default is an even
    /// spread that is close but not exact.
    /// `[0x82c75]`: letting go of the steering keeps a lean to an even direction.
    fn keeps_lean(&self) -> bool {
        false
    }
    /// The game's own car outlines for collisions, if the host could read them.
    fn car_outlines(&self) -> Option<&super::surface::CarOutlines> {
        None
    }
    /// The game's own angle tables, if the host could read them.
    fn math_tables(&self) -> Option<&physics::MathTables> {
        None
    }
    fn speed_dither(&self, remainder: usize) -> u8 {
        physics::remainder_dither(remainder as i32)
    }
}

/// The orchestration seams. `cars`/`round` are passed so a real implementation (or a spy) can act;
/// the defaults do nothing, which is the faithful "no track object / silent" behaviour for a bare
/// track. `Order` events let a test record the exact call order (see the tests).
pub trait Seams: MoveEnv {
    /// Surface-effect handler for one car (`0x320d2`/`0x324bc`/`0x32778`/`0x32a43`). Also where
    /// car↔car collision (`0x316b6`) and the pocket/hot/pad per-car counters are driven.
    fn surface_effects(&mut self, _cars: &mut Cars, _car: usize) {}
    /// Track-position / checkpoint handler for one car (`0x34ca9`/`0x34d9a`/`0x34e8b`/`0x34f7c`):
    /// reads the map under the car and sets the four `car_checkpoints` flags + `car_progress`.
    fn track_position(&mut self, _cars: &mut Cars, _car: usize) {}
    /// Draw one car (`0x3701a`/`0x3719a`/`0x37323`/`0x374cb`). Only called on a drawn tick.
    fn draw_car(&mut self, _cars: &Cars, _car: usize) {}
    /// Track code A, before-cars layer (`run_track_code_a` `0x3f55e`, table `0x7c954`).
    fn track_code_a(&mut self, _cars: &mut Cars, _round: &mut RoundState, _track: u16) {}
    /// Track code B, after-cars layer (`run_track_code_b` `0x3a12b`, table `0x7ca44`).
    fn track_code_b(&mut self, _cars: &mut Cars, _round: &mut RoundState, _track: u16) {}
    /// Carry out the map changes a track's own code asked for.
    fn patch_map(&mut self, _patches: &[super::track_code::MapPatch]) {}
    /// Optional call-order recorder (defaults to ignoring events).
    fn record(&mut self, _ev: Order) {}
    /// The original puts something in its sprite list here.
    fn show(&mut self, _race: &Race, _step: Show) {}
}

/// Where in a tick something is drawn. The order in the list decides what covers what, and several
/// items show values as they are in the middle of the tick.
#[derive(Clone, Copy, Debug)]
pub enum Show {
    /// `0x1402c`, the first of a tick.
    EarlyWin,
    /// `0x3916a`: score lights, or the places at the side.
    Scores,
    /// `0x385f1`, `0x3876c`: places in a round of 3 or 4.
    Places,
    /// `0x37e71`.
    Laps,
    /// `0x3832b`.
    FinishMarks,
    /// `0x37f0c`: before the clock moves, and after it.
    LapTime,
    Clock,
    /// `0x39c50`, `0x39d1c`: play-off, round won, race won.
    Messages,
    /// `0x14492`: smoke of cars that build up speed at the start.
    Launch,
    /// `0x16597`: a car on its way through its move, before it turns; its tyres may smoke.
    Skid { car: CarState, braking: bool },
    /// The sprites of the track's own code so far.
    TrackObjects,
    Car(usize),
    /// `0x3824b`.
    Smoke,
}

/// An event in the `update_race` call order, for the order-spy test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    CheckRoundWon,
    Lap(usize),
    CheckRaceFinished,
    RaceTimer,
    RoundEnd,
    Cpu(usize),
    Move(usize),
    Surface(usize),
    TrackCodeA,
    Draw(usize),
    TrackPosition(usize),
    Respawn(usize),
    TrackCodeB,
    RoundScore,
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Per-car CPU wiring: which cars the computer drives, and their params.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// How a car's controls are produced each tick.
#[derive(Clone, Debug)]
pub enum Driver {
    /// A human: controls come from the input set at this index (`controls_p1`… `0x806b6`…).
    Human { input_slot: usize },
    /// The computer: [`CpuDriver`] + its [`CpuParams`] choose the controls.
    Cpu { driver: CpuDriver, params: CpuParams },
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// The race.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// A sound the race asks for. The race makes every choice that draws from its random numbers;
/// the host only plays the list, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfxEvent {
    /// `play_sfx` (`0x19954`) with this id.
    PlaySfx(u8),
    /// `play_speech` (`0x198b2`) with this phrase, which the race already found to be due.
    PlaySpeech(u16),
    /// `stop_sounds` (`0x19ab7`).
    StopSounds,
    /// `play_music` (`0x19a43`) with this song id.
    PlayMusic(u8),
    /// `update_engine_sounds` (`0x365f9`) for one car: how its engine sounds, or silence.
    Engine { car: u8, note: Option<EngineNote> },
    /// `update_skid_sound` (`0x36a47`): a squeal starts with this sound id, or stops.
    Skid(Option<u8>),
    /// `set_engine_pitch` (`0x369d3`): a new pitch for what sounds on this channel.
    Pitch { channel: u8, period: u16 },
    /// All engines start their sound again (`0x3d33a`).
    RestartEngines,
}

/// What the pitch of an engine depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineNote {
    pub speed: i16,
    pub height: i16,
    /// 0 to 3, from the random numbers of the race.
    pub jitter: u8,
}

/// `0x7d215` and `0x7d225`: the sounds of a collision; the first row is for tracks with `0x82c15` set.
const COLLISION_SOUNDS: [[u8; 16]; 2] = [
    [0x6e, 0x6f, 0x70, 0x56, 0x63, 0x6e, 0x6f, 0x70, 0x6e, 0x6f, 0x70, 0x6e, 0x6f, 0x70, 0x7d, 0x4b],
    [0x6e, 0x6f, 0x70, 0x6e, 0x6f, 0x6e, 0x6f, 0x70, 0x6e, 0x6f, 0x70, 0x6e, 0x6f, 0x70, 0x6f, 0x70],
];
/// `0x7d235`: the squeals of a skid.
const SKID_SOUNDS: [u8; 4] = [0x7e, 0x7f, 0x83, 0x84];

/// What `update_car` heard: the speed left after a landing, and whether the car hit a wall.
#[derive(Clone, Copy, Debug, Default)]
struct Noise {
    landing: Option<i16>,
    wall: bool,
    /// The car before it turned, and whether it brakes: its tyres may smoke.
    skid: Option<(CarState, bool)>,
}

/// What a bonus race (`update_bonus_race`, `0x14bb1`) does differently within a tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct BonusState {
    /// `0x14dab`: before the start the car is left alone; not even the ground under it is looked up,
    /// so its first move is that of a car on a slope (code 0).
    pub held: bool,
    /// `early_win`: the sign is up, and the engine is off.
    pub time_up: bool,
}

/// A running race. Models the race/round globals as explicit fields (each cites its original
/// address) and drives the ported physics/cpu/track through [`Seams`].
#[derive(Clone, Debug)]
pub struct Race {
    /// The camera and the map it scrolls over. `None` (tests, editor courses) leaves each car's
    /// `on_screen` as it is.
    pub view: Option<(super::camera::Camera, super::camera::CameraMap)>,
    /// The four cars (`car_*` parallel arrays, `0x80db3`…).
    pub cars: Cars,
    /// Which cars are active (`car_active` `0x80db3`/`0x80db5`/`0x80db7`/`0x80db9`).
    pub active: [bool; MAX_CARS],
    /// Per-car driver (human/CPU).
    pub drivers: [Driver; MAX_CARS],
    /// Round-level shared globals (`0x8161b`…; see [`RoundState`]).
    pub round: RoundState,
    /// The race RNG (`random` `0x19dc2`, state `0x806c4`), reseeded at [`Race::race_start`].
    pub rng: Rng,

    /// `track_number` — indexes the per-track tables.
    pub track: u16,
    /// Number of cars / players in the round (`[0x8166b]`): 1 = single-player (CPU fills 2..4),
    /// 2/3/4 = that many. Drives which bookkeeping calls run.
    pub car_count: u16,
    /// `team_mode` (`0x8164b`) and `head_to_head_vs_cpu` (`0x81715`).
    pub team_mode: bool,
    /// Name of each car's driver, for the sign at the end of a round.
    pub driver_names: [[u8; 6]; MAX_CARS],
    /// Signs of the round rules on the screen this tick.
    pub round_sprites: Vec<super::track_code::TrackSprite>,
    /// Time-trial flag (`[0x81711]`): no car collisions, RNG gives 0, no race timer.
    pub time_trial: bool,

    /// `continue_race` (`[0x82bf5]`/the return of `update_race`): the loop runs while true.
    pub continue_race: bool,
    /// Start-freeze / "get ready" countdown (`[0x81139]`, set to `0x64` by `reset_race_state`):
    /// while nonzero the cars are held and the start sound plays; it counts down each tick.
    pub start_freeze: u16,
    /// Set in a bonus race, which has a loop of its own.
    pub bonus: Option<BonusState>,
    /// `[0x81131]`, one word per car: accelerator charge built up during the start countdown.
    pub launch_charge: [u16; MAX_CARS],
    /// Start-line "go" gate (`[0x8161b]` when 0 at the line): while 0, cars cannot build speed —
    /// `update_race` zeroes their speeds (`0x1427f`). Shared with `round.round_over`, which is the
    /// same `0x8161b`: nonzero both before GO and after the round is decided.
    pub go: bool,

    /// Laps, places, the race clock and the end of a single-player race.
    pub finish: Finish,
    /// Head-to-head against the computer (`0x81715`).
    pub against_cpu: bool,
    /// Set once the race (single-player) has finished.
    pub race_finished: bool,

    /// Live car↔car collision stun (`[0x82655]`): set from [`super::surface::CollisionCfg`]'s
    /// configured ticks on a hit (`0x3101c`), then decremented by each stunnable CPU car's drive
    /// (`0x3559f`). While nonzero a stunned CPU car (cars 1..3) presses nothing — except on the
    /// tick it reads exactly 6, the documented "drives one tick while stunned" quirk (`0x355a7`).
    ///
    /// One timer per car (`0x82655`, `0x82657`, `0x82659` for cars 2 to 4); car 1 has none.
    pub collision_stun: [u16; MAX_CARS],
    /// Car whose tyres squeal (`0x82c0d`/`0x82c11`), counted from 1; 0 = none. Race state because
    /// each new squeal draws a race random number.
    pub skid_car: usize,
    /// The commentator (its pauses and choices draw race random numbers).
    pub speech: super::speech::Speech,
    /// The state of the track's own code.
    pub track_code: super::track_code::TrackCode,
    /// Where on the track a car is, and where it comes back (`None` on tracks without tables).
    pub positions: Option<super::track_position::PositionTable>,
    pub respawn_lines: Option<std::sync::Arc<[u8]>>,
    /// What the original's shared scratch values hold after the last car moved (`0x80dd5`…): the
    /// collision code reuses its angles and height.
    pub last_moved: CarState,

    /// `race_zoom` (`0x98540`): 1 to 7 counts the frames until the start zoom, 0 afterwards. The host
    /// sets it to 1 for a race with a zoom.
    pub start_zoom: u8,
    /// `draw_camera_x`, `draw_camera_y` (`0x65c9c`): the camera at the start of the drawn frame.
    pub draw_camera: super::camera::Camera,
    /// `controls_p1`… (`0x806b6`): the control bits of each car in this tick.
    pub controls: [u8; MAX_CARS],

    /// `race_frame` (`0x806a6`): drawn-frame counter, advanced once per drawn tick. Drives the
    /// crash-animation state step (`draw_car_p1` `0x3701a`, `race_frame & 3`/`& 7`).
    pub race_frame: u32,
    /// `race_frame` in the first tick: -3 (`0x149ab`), in a bonus race 1.
    pub first_frame: u32,

    /// Per-car hot-surface dwell counters (`car_hot_counter` `0x8103b`…): the surface step bumps a
    /// car's counter while it sits on a stove tile (`0x44`); [`super::track::update_hot_surface`]
    /// (`0x3dfee`) explodes it after 20 frames. Zero on every non-kitchen track.
    pub hot_counters: [u16; MAX_CARS],

    /// Sound effects queued this frame at the faithful original `play_sfx`/`play_speech` call
    /// sites, for the host to drain and route into the mixer. The sim never plays audio itself;
    /// this keeps it pure. Cleared at the top of each frame ([`run_frame_with`]) so it holds only
    /// the current frame's effects (accumulated across its catch-up sub-ticks). See [`SfxEvent`].
    pub sfx_events: Vec<SfxEvent>,
    /// `cd_music_on` (`0x17efb4`): music plays from the CD, so an early win has no song of its own.
    pub cd_music_on: bool,
    /// `0x81645`: ticks at the start of a race in which it cannot be paused.
    pub pause_grace: u16,
    /// `demo_mode` (`0x82bf5`).
    pub demo: bool,
}

impl Default for Race {
    fn default() -> Self {
        Race {
            view: None,
            cars: [CarState::default(); MAX_CARS],
            active: [true, true, true, true],
            drivers: [
                Driver::Human { input_slot: 0 },
                Driver::Human { input_slot: 1 },
                Driver::Human { input_slot: 2 },
                Driver::Human { input_slot: 3 },
            ],
            round: RoundState::default(),
            rng: Rng::new_race(),
            track: 1,
            car_count: 1,
            team_mode: false,
            driver_names: [*b"      "; MAX_CARS],
            round_sprites: Vec::new(),
            time_trial: false,
            continue_race: true,
            start_freeze: 0,
            bonus: None,
            launch_charge: [0; MAX_CARS],
            go: false,
            finish: Finish::default(),
            against_cpu: false,
            race_finished: false,
            collision_stun: [0; MAX_CARS],
            skid_car: 0,
            speech: Default::default(),
            track_code: Default::default(),
            positions: None,
            respawn_lines: None,
            last_moved: CarState::default(),
            start_zoom: 0,
            draw_camera: Default::default(),
            controls: [0; MAX_CARS],
            race_frame: 0,
            first_frame: (-3i32) as u32,
            hot_counters: [0; MAX_CARS],
            sfx_events: Vec::new(),
            cd_music_on: false,
            pause_grace: 0x14,
            demo: false,
        }
    }
}

impl Race {

    /// `reset_race_state` (`0x14975`): set the per-race phase globals to their start values. The
    /// load-bearing one for us is `[0x81139] = 0x64` (the 100-tick start freeze); the others
    /// (`0x81631`/`0x81635`/`0x81637`/`0x81639`/`0x8163b`/`0x81645`, `0x806a6`, `0x82d15`,
    /// `0x82c51`) are render/menu phase flags handled by their seams.
    pub fn reset_race_state(&mut self) {
        // MOV word ptr [0x81139],0x64
        self.start_freeze = 0x64;
        // 0x149ab: the 16-bit frame counter starts at 0xfffc, which sets the animation phase.
        self.race_frame = (-4i32) as u32;
        self.launch_charge = [0; MAX_CARS];
        // [0x8161b] is 0 at the line → not GO yet; cars are held.
        self.go = false;
        self.round = RoundState::new(self.car_count);
        self.continue_race = true;
    }

    // ── update_race ────────────────────────────────────────────────────────────────────────

    /// `update_race` (`0x13ff2`): advance the world one logic tick, in the exact call order found
    /// in the disassembly (see the module docs). `draw` is false on catch-up ticks (skip
    /// [`Seams::draw_car`]). Sets [`Race::continue_race`].
    fn update_race_impl<S: Seams>(&mut self, seams: &mut S, input: &InputState, draw: bool) {
        // 0x19e3f: silence once more when the race may be paused from now on.
        if draw && self.pause_grace != 0 {
            self.pause_grace -= 1;
            if self.pause_grace == 0 && !self.demo {
                self.stop_sounds();
            }
        }
        // 0x13ff2 CALL 0x10e31: the pauses count down.
        if self.bonus.is_none() {
            self.speech.tick();
        }
        self.track_code.sprites.clear();
        self.round_sprites.clear();
        // race_frame (0x806a6) advances once per drawn frame; it times the crash animation (step 6).
        if draw {
            self.race_frame = self.race_frame.wrapping_add(1);
        }

        // 0x10e93: the background is drawn before the first tick of a frame.
        if let (true, Some((cam, _))) = (draw, &self.view) {
            self.draw_camera = *cam;
        }
        // 0x13ff7: car 1 loses its controls after an early win.
        let mut input = *input;
        let early = self.finish.early_win_tick(self.cd_music_on, &mut self.speech, &mut self.sfx_events);
        seams.show(self, Show::EarlyWin);
        if early && !self.cd_music_on && self.finish.early_win == 2 {
            self.track_code.sound = 0; // stop_sounds
        }
        let slot = match self.drivers[0] {
            Driver::Human { input_slot } => Some(input_slot),
            Driver::Cpu { .. } => None,
        };
        if let (true, Some(slot)) = (early, slot) {
            input.controls[slot].bits = 0;
        }
        // 0x14110: the race goes on for a while after the finish; button 0x80 cuts that short.
        let skip = slot.is_some_and(|slot| input.controls[slot].bits & 0x80 != 0);
        if self.finish.end_tick(self.car_count, skip) {
            self.stop_sounds(); // 0x1421c
            self.race_finished = true;
            self.continue_race = false;
            return;
        }
        let input = &input;
        if self.round.race_result != 0 && self.race_won_step() {
            return;
        }

        // The start-countdown / lights phase (`0x816f5`/`0x81619`/`0x8162d`/`0x82bf5` blocks,
        // 0x13ff7..0x1427f) is almost entirely sprite work. The one piece of sim state is the
        // start freeze: while it is running, hold the cars and count it down, then open the line.
        let counting_down = self.start_freeze != 0;
        if self.start_freeze != 0 {
            // SUB [0x81139],1 happens in the engine-sound block (0x143a3); modelled here.
            self.start_freeze -= 1;
            if self.start_freeze == 0 {
                self.go = true; // the line opens
            }
        }

        // 0x1427f: while not GO (round_over / pre-line), zero all car speeds and mask controls so
        // nothing moves. `[0x8161b]` nonzero ⇒ frozen.
        let round_was_over = self.round.round_over != 0;
        let frozen = !self.go || round_was_over;
        if frozen {
            for c in 0..MAX_CARS {
                self.cars[c].speed = 0;
            }
        }

        // 1. 0x142bb CALL 0x33a8a — check_round_won.
        seams.record(Order::CheckRoundWon);
        let lines = self.respawn_lines.clone();
        let rules = self.rules(&lines);
        self.round.check_round_won(&rules, &mut self.cars, &mut self.sfx_events);

        // 2. 0x142c0: the engines sound before the skid, except in the countdown (0x145aa).
        if !counting_down {
            self.engine_sounds([0, 1, 2, 3].map(|c: usize| self.cars[c].speed));
        }
        self.skid_sound();

        // 3. 0x142d5: neither laps nor places nor clock nor round end before the start zoom.
        if self.start_zoom == 0 {
            self.lap_finish_timer_block(seams, counting_down);
            self.round_end_block(seams, &rules);
        }

        if counting_down {
            // 0x143ab
            match self.start_freeze {
                0x3c | 0x1e => self.sfx_events.push(SfxEvent::PlaySfx(0xaa)),
                1 => self.sfx_events.push(SfxEvent::PlaySfx(0xab)),
                _ => {}
            }
            self.launch_charge_step(input);
            seams.show(self, Show::Launch);
            self.engine_sounds(self.launch_charge.map(|charge| charge as i16 * 5)); // 0x1454e
        }

        let mut scratch = 0;
        // 4. 0x14651 — per-car MOVE pass: CPU drive, Move, Surface effects.
        for c in 0..MAX_CARS {
            if !self.active[c] || self.bonus.is_some_and(|b| b.held) {
                continue;
            }
            // CPU drive (0x35490/0x35585/0x356c6/0x357d5): only cars the computer owns, and in
            // single-player only (cars 2..4), mirroring the `[0x8166b]`/`[0x81711]`/`[0x81715]`
            // gates. We drive any `Driver::Cpu` car.
            let mut bits = self.drive_car(seams, c, input);
            let human = matches!(self.drivers[c], Driver::Human { .. });
            if counting_down && human {
                bits &= 0x80; // 0x1451e: masked before the computer drivers choose theirs
            }
            if human && round_was_over {
                bits &= if c == 0 { 0x80 } else { 0 }; // 0x142a5: not yet on the tick that decides
            }
            if !human && self.against_cpu && self.round.round_over != 0 && self.round.round_winner == 1 {
                bits = 0; // 0x356be
            }
            // Move (0x157ab… → update_car_motion 0x16210), composed from physics building blocks.
            seams.record(Order::Move(c));
            let heard = (self.sfx_events.len(), self.speech.delay);
            // `[0x806a4]`: one bit that moves up each tick, bit 0 on the first tick of a race.
            let tick_bit = 1u8 << (self.race_frame.wrapping_sub(self.first_frame) & 7);
            let finished = self.cars[c].laps_left == 0 && self.car_count == 1 && seams.has_surfaces();
            if finished {
                self.finish.car_home(c);
            }
            if self.finish.brake {
                bits = 0; // 0x16210
            }
            // 0x15813: on water tracks a car that has gone under splashes instead of falling on.
            if self.cars[c].state == 0x23 && crate::host::track_water(self.track) {
                self.cars[c].state = 0x2e;
            }
            let flow = Flow { wind: self.track_code.wind, river: self.track_code.river, min_bounce: self.track_code.min_bounce };
            let moves = self.cars[c].state < STATE_DRIVING_MAX;
            // 0x1580d: a finished car is not accelerated or braked by its driver any more.
            self.controls[c] = if finished { bits & 0x8f } else { bits };
            self.cars[c].walk_word = 0;
            let noise = update_car(&mut self.cars[c], c, bits, tick_bit, self.race_frame, finished, flow, seams);
            if let Some((car, braking)) = noise.skid {
                seams.show(self, Show::Skid { car, braking });
            }
            self.car_noise(c, noise);
            if moves {
                scratch = self.cars[c].walk_word;
                self.last_moved = self.cars[c];
            }
            // Surface effects (0x320d2…). The ported ground-effect body runs here against the
            // loaded surface map, driven by the race RNG so the launcher's angle nudge stays on
            // the shared sequence. The `seams.surface_effects` hook stays for the host's separate
            // collision/sound concerns (0x316b6 / the sound tail-calls). A track-less test sees the
            // default 0xFF floor, which is a no-op, so behaviour there is unchanged.
            seams.record(Order::Surface(c));
            seams.surface_effects(&mut self.cars, c);
            {
                use super::surface::{apply_surface_effects, SurfaceEnv, SurfaceSource};
                struct Src<'a, M: MoveEnv + ?Sized>(&'a M);
                impl<M: MoveEnv + ?Sized> SurfaceSource for Src<'_, M> {
                    fn surface_at(&self, x: i16, y: i16) -> u8 {
                        self.0.surface_code_at(x, y)
                    }
                }
                let env = SurfaceEnv {
                    round_over: self.round.round_over != 0,
                    track: self.track,
                    time_trial: self.time_trial,
                    conveyor_speed: self.track_code.conveyor,
                };
                let src = Src(&*seams);
                let before = self.cars[c];
                let out = apply_surface_effects(&mut self.cars, c, &env, &mut self.rng, &src);
                if let Some(kind) = out.sound {
                    self.surface_sound(kind, &before, c);
                }
                // 0x320d2 increments the per-car hot-surface dwell counter on a stove tile (0x44);
                // update_hot_surface (below) turns 20+ frames into an explosion.
                if out.hot_counter_inc {
                    self.hot_counters[c] = self.hot_counters[c].saturating_add(1);
                }
                if let Some(n) = out.platform {
                    super::track_code::group1::car_on_platform(
                        n,
                        &mut self.track_code.vars,
                        &mut self.cars,
                        c,
                        self.track,
                        self.time_trial,
                        &mut self.speech,
                        &mut self.sfx_events,
                    );
                }
            }
            // 0x146f8: the ghost of a time trial makes no sound.
            if self.time_trial && c == 2 {
                self.sfx_events.truncate(heard.0);
                self.speech.delay = heard.1;
            }
        }

        let (active, players) = (self.active, self.car_count);
        let player = |c: usize| active[c] && c < players as usize;
        // 0x14742: the camera moves after the cars, before they collide.
        if let Some((cam, map)) = &mut self.view {
            map.wrap = self.round.new_round_pending;
            let tick = super::camera::CameraTick {
                followed: std::array::from_fn(player),
                num_players: self.car_count,
                round_over: self.round.round_over != 0,
                winner: self.round.round_winner as usize,
                pocket_busy: self.track_code.pocket_busy,
                pocket_direct: self.track == 0x15,
                scratch,
            };
            super::camera::step_camera(cam, map, &self.cars, &tick);
        }
        let ghost = |c: usize| self.time_trial && c == 2 && self.active[c];
        self.round.check_all_cars_out(|c| player(c) || ghost(c), &self.cars); // 0x14747

        // 5. 0x1474c CALL 0x3f55e — track code A. When a round is over it runs after the cars are
        // drawn, except with one vehicle (parameters at 0x78c9a, told by its sound number).
        let vehicle = super::vehicle_table::vehicle_params(self.track);
        let a_after_drawing = self.round.round_over != 0 && !vehicle.is_some_and(|v| v[5] == 176);
        if !a_after_drawing {
            self.track_code_a(seams);
        }

        // 4b. Car↔car collision (0x30e70): one pass over the fixed pair order per tick, skipped in
        //     a time trial. The stun (0x8265b) is the number of ticks in which the computer cars hold still.
        {
            use super::surface::{collide_all, CollisionCfg};
            let cfg = CollisionCfg { stun_ticks: if self.against_cpu { 16 } else { 8 } }; // 0x18da8
            match (seams.car_outlines(), seams.math_tables()) {
                (Some(shapes), Some(math)) => {
                    let sounds = &COLLISION_SOUNDS[!crate::host::track_alt_collision(self.track) as usize];
                    super::surface::collide_all_exact(
                        &mut self.cars,
                        &self.active,
                        self.time_trial,
                        &cfg,
                        shapes,
                        math,
                        &mut self.last_moved,
                        &mut self.collision_stun,
                        // mm2_fn 0x32067  play_collision_sound
                        &mut |on_screen| {
                            if on_screen {
                                let pick = self.track_code.sound_rng.next_u8() & 0xf;
                                self.sfx_events.push(SfxEvent::PlaySfx(sounds[pick as usize]));
                                self.speech.collision(&mut self.rng, &mut self.sfx_events);
                            }
                        },
                    );
                }
                _ => {
                    if let Some(stun) = collide_all(&mut self.cars, &self.active, self.time_trial, &cfg) {
                        self.collision_stun = [0, stun, stun, stun];
                    }
                }
            }
        }

        // 6. 0x147b9 — per-car DRAW / POSITION / RESPAWN pass.
        // The ghost of a time trial comes first.
        if draw && self.time_trial && self.active[2] {
            self.draw_car(seams, 2);
        }
        for c in 0..MAX_CARS {
            if !self.active[c] {
                continue;
            }
            if draw && !(c == 2 && self.time_trial) {
                self.draw_car(seams, c);
            }
            // Track position (0x34ca9…): maintain car_progress + segment coords from the built-in
            // static position table. This is what drives the checkpoint flags set by
            // `lap_bookkeeping` next tick — i.e. what makes laps actually count.
            self.track_position_pass(c);
            // 0x147f8: in a time trial the clock waits while car 1 is on the line.
            if c == 0 && self.time_trial && self.cars[0].progress & 0xff == 0 {
                self.finish.clock_wait = 1;
            }
            seams.record(Order::TrackPosition(c));
            seams.track_position(&mut self.cars, c);
            seams.record(Order::Respawn(c));
            self.respawn_pass(c);
        }

        seams.show(self, Show::Smoke);
        if a_after_drawing {
            self.track_code_a(seams); // 0x148bd
        }

        // 7. 0x148c2 CALL 0x3a12b — track code B.
        seams.record(Order::TrackCodeB);
        self.run_track_code(super::track_code::run_b);
        seams.patch_map(&std::mem::take(&mut self.track_code.patches));
        seams.track_code_b(&mut self.cars, &mut self.round, self.track);
        seams.show(self, Show::TrackObjects);

        // 8. 0x148c7 CALL 0x38831 — update_round_score.
        seams.record(Order::RoundScore);
        self.round.update_round_score(&rules, &mut self.cars);

        // 0x148e6 CALL 0x192b0.
        if draw {
            let (progress, lap) = (self.cars[0].progress, self.cars[0].laps_left);
            self.speech.track_remark(
                self.track,
                progress,
                lap as u16,
                self.time_trial,
                self.race_frame,
                &mut self.rng,
                &mut self.sfx_events,
            );
        }

        // update_race returns 1 (continue) in the normal case and 0 only once the race has fully
        // finished (`0x148f0` → AX=0). A *decided round* keeps the loop running for its outro ticks
        // (the original plays them out); only a hard race finish stops the frame loop.
        self.continue_race = !self.race_finished;
    }

    /// `0x141bf`: the end of a won race. True when the race is over.
    fn race_won_step(&mut self) -> bool {
        if self.round.round_over == 5 {
            self.stop_sounds();
            self.sfx_events.push(SfxEvent::PlayMusic(0xa5));
            if self.car_count == 2 && self.cars[0].laps_left == 3 {
                self.speech.say(0x13b, &mut self.sfx_events);
            }
        }
        if self.round.round_over as i16 <= 0x226 {
            return false;
        }
        self.sfx_events.push(SfxEvent::StopSounds);
        self.race_finished = true;
        self.continue_race = false;
        true
    }

    fn rules<'a>(&self, lines: &'a Option<std::sync::Arc<[u8]>>) -> Rules<'a> {
        Rules {
            players: self.car_count,
            team_mode: self.team_mode,
            head_to_head: self.against_cpu,
            time_trial: self.time_trial,
            track: self.track,
            view: self.view.map_or((0x140, 0xe0), |(_, map)| (map.view_width, map.view_height)),
            lines: lines.as_deref(),
        }
    }

    /// `run_track_code_a` (`0x3f55e`).
    fn track_code_a<S: Seams>(&mut self, seams: &mut S) {
        seams.record(Order::TrackCodeA);
        self.run_track_code(super::track_code::run_a);
        seams.patch_map(&std::mem::take(&mut self.track_code.patches));
        seams.track_code_a(&mut self.cars, &mut self.round, self.track);
        seams.show(self, Show::TrackObjects);
    }

    fn run_track_code(&mut self, run: fn(&mut super::track_code::Ctx)) {
        // 0x1477d, 0x14889: track code sees the camera the background was drawn with.
        let view = self.view.map(|(now, map)| {
            // 0x81667, 0x81669: but the scroll steps are those of this tick.
            let steps = super::camera::Camera { stepped_x: now.stepped_x, stepped_y: now.stepped_y, ..self.draw_camera };
            (steps, map)
        });
        run(&mut super::track_code::Ctx {
            track: self.track,
            state: &mut self.track_code,
            cars: &mut self.cars,
            active: &self.active,
            round: &mut self.round,
            rng: &mut self.rng,
            speech: &mut self.speech,
            events: &mut self.sfx_events,
            hot_counters: &mut self.hot_counters,
            race_frame: self.race_frame,
            start_freeze: self.start_freeze,
            num_players: self.car_count,
            time_trial: self.time_trial,
            view: view.as_ref(),
            controls: &self.controls,
        });
    }

    /// `stop_sounds` (`0x19ab7`). A track's own running sound starts again by this.
    fn stop_sounds(&mut self) {
        self.track_code.sound = 0;
        self.sfx_events.push(SfxEvent::StopSounds);
    }

    /// Whether Esc and F1 pause the race now (`0x81637`): not at its start or end.
    pub fn can_pause(&self) -> bool {
        self.pause_grace == 0 && self.finish.timer == 0 && self.round.race_result == 0
    }

    /// The race goes on after a pause (`0x19ef5`, `0x1a005`).
    pub fn leave_pause(&mut self) {
        self.track_code.sound = 0;
        self.race_frame = self.race_frame.wrapping_add(1);
    }

    /// The sounds of a car's own move: the landing (`0x161a2`) and a wall (`0x17f0d`).
    // mm2_fn 0x17f0d  play_wall_hit_sound
    fn car_noise(&mut self, c: usize, noise: Noise) {
        if self.cars[c].on_screen == 0 {
            return;
        }
        if let Some(bounce @ 3..) = noise.landing {
            let id = match self.track {
                0x2b => 0x86,
                0xf => if bounce > 4 { 0x86 } else { 0x57 },
                _ => if bounce > 4 { 0x6d } else { 0x55 },
            };
            self.sfx_events.push(SfxEvent::PlaySfx(id));
        }
        if noise.wall {
            self.sfx_events.push(SfxEvent::PlaySfx(0x6c));
        }
    }

    /// The sounds of the surfaces (`0x32475`, `0x32cff`, `0x32d14`, `0x32d54`, `0x32d69`). `before`
    /// is the car before the surface changed it.
    // mm2_fn 0x32475  play_launcher_sound
    // mm2_fn 0x32cff  play_slow_down_sound
    // mm2_fn 0x32d14  play_ramp_sound
    // mm2_fn 0x32d54  play_bump_sound
    // mm2_fn 0x32d69  play_slippery_sound
    fn surface_sound(&mut self, kind: super::surface::SurfaceSound, before: &CarState, c: usize) {
        use super::surface::SurfaceSound::*;
        let out = &mut self.sfx_events;
        let car = &self.cars[c];
        if car.on_screen == 0 {
            return;
        }
        match kind {
            Bump if car.vertical_speed > 4 => out.push(SfxEvent::PlaySfx(0x6b)),
            Ramp if car.vertical_speed > 4 => {
                out.push(SfxEvent::PlaySfx(0x6a));
                self.speech.ramp(&mut self.rng, out);
            }
            Slippery if before.slippery_timer == 0 => {
                out.push(SfxEvent::PlaySfx(if self.track > 0xa { 0x7b } else { 0x7c }));
                if self.track == 4 {
                    self.speech.say(0x125, out);
                }
            }
            Launcher => {
                let id = match self.track {
                    0x18 => 0x49,
                    0x24 => {
                        if self.race_frame & 1 == 0 {
                            self.speech.say_now(0xfe, out);
                        }
                        0x4a
                    }
                    _ => 0x50,
                };
                out.push(SfxEvent::PlaySfx(id));
            }
            SlowDown if before.speed > 0x80 => out.push(SfxEvent::PlaySfx(0x4f)),
            _ => {}
        }
    }

    /// `update_engine_sounds` (`0x365f9`), one draw per engine that sounds.
    pub fn engine_sounds(&mut self, speeds: [i16; MAX_CARS]) {
        let time_up = self.bonus.is_some_and(|b| b.time_up);
        let silent = self.round.round_over != 0 || self.finish.early_win != 0 || time_up;
        for (c, speed) in speeds.into_iter().enumerate() {
            if !self.active[c] || c >= self.car_count as usize {
                continue;
            }
            let car = &self.cars[c];
            let runs = !silent && car.state < STATE_DRIVING_MAX && car.on_screen != 0;
            let note = runs.then(|| EngineNote { speed, height: car.height, jitter: self.rng.next_u8() & 3 });
            self.sfx_events.push(SfxEvent::Engine { car: c as u8, note });
        }
    }

    /// `update_skid_sound` (`0x36a47`): one draw when a squeal starts. It starts at 50 angle units
    /// between slide and travel, and goes on down to 20.
    pub fn skid_sound(&mut self) {
        let squeals = |car: &CarState, least: u16| {
            let gap = car.slide_angle.wrapping_sub(car.travel_angle);
            car.on_screen != 0
                && car.height == 0
                && car.state < STATE_DRIVING_MAX
                && (least..0u16.wrapping_sub(least)).contains(&gap)
                && car.speed > 0x28
        };
        let enabled = crate::host::track_skid_enabled(self.track);
        if self.skid_car != 0 {
            if !enabled || !squeals(&self.cars[self.skid_car - 1], 0x14) {
                self.skid_car = 0;
                self.sfx_events.push(SfxEvent::Skid(None));
            }
        } else if let (true, Some(c)) =
            (enabled, (0..MAX_CARS.min(self.car_count as usize)).find(|&c| squeals(&self.cars[c], 0x32)))
        {
            self.skid_car = c + 1;
            let pick = self.rng.next_u8() & 3;
            self.sfx_events.push(SfxEvent::Skid(Some(SKID_SOUNDS[pick as usize])));
        }
    }

    /// `0x143d9..0x14651`: holding accelerate in the countdown charges the launch (+2, -1 per
    /// tick). On the last tick a charge below 50 becomes speed; more becomes wheelspin time.
    fn launch_charge_step(&mut self, input: &InputState) {
        for c in 0..MAX_CARS {
            let charge = &mut self.launch_charge[c];
            *charge = charge.saturating_sub(1);
            // 0x1444b asks for the number of players only: in head-to-head, player 2's keys charge
            // the computer's car.
            let slot = match self.drivers[c] {
                Driver::Human { input_slot } if self.active[c] => Some(input_slot),
                _ => (0 < c && c < self.car_count as usize).then_some(c),
            };
            if slot.is_some_and(|slot| input.controls[slot].bits & 0x10 != 0) {
                *charge += 2;
            }
            self.cars[c].speed = 0;
            if self.start_freeze == 0 {
                if *charge < 0x32 {
                    self.cars[c].speed = *charge as i16;
                } else {
                    self.cars[c].slippery_timer = *charge - 0x32;
                }
            }
        }
    }

    /// `draw_car_p1..p4` (`0x3701a`, `0x3719a`, `0x37323`, `0x374cb`): a step of the crash animation,
    /// the car's place on the screen and its pictures.
    fn draw_car<S: Seams>(&mut self, seams: &mut S, c: usize) {
        seams.record(Order::Draw(c));
        // The sim half of draw_car_p1 (0x3701a): step the crash animation toward a terminal
        // state. The pixel draw itself is the seam below.
        let prev_state = self.cars[c].state;
        // draw_car computes the animation-step cadence from the PRE-step state
        // (`race_frame & 7` for states 0x2e..0x32, else `& 3`), steps the state on a step
        // frame, then calls play_crash_sound with the NEW state. Mirror that here so the
        // Crash trigger fires exactly when the original calls 0x37662.
        let crash_step = prev_state >= 0x20 && {
            let mask: u32 = if (0x2e..=0x32).contains(&prev_state) { 7 } else { 3 };
            self.race_frame & mask == 0
        };
        super::respawn::advance_crash_animation(&mut self.cars[c], self.race_frame);
        // 0x3706e: `play_crash_sound` is called with the new state, but not for the ghost (0x37386).
        if crash_step && !(c == 2 && self.time_trial) {
            let car = &self.cars[c];
            let crash = super::speech::Crash {
                state: car.state,
                on_screen: car.on_screen != 0,
                x: car.x,
                y: car.y,
                track: self.track,
                water: crate::host::track_water(self.track),
                race_frame: self.race_frame,
            };
            self.speech.crash(crash, &mut self.rng, &mut self.sfx_events);
        }
        if let Some((cam, map)) = &self.view {
            // 0x378d1: cars blink during the start countdown; the hidden phase counts as
            // on screen.
            let car = &self.cars[c];
            let hidden = car.state < 0x20 && self.start_freeze != 0 && self.race_frame & 8 == 0;
            use crate::render::track_gfx::{sprite_offset, vehicle_variant};
            let offset = sprite_offset(vehicle_variant(self.track as usize), car.state);
            let shake = match map.small_scale {
                true => (0, 0),
                false => super::camera::car_shake(self.track, car.speed, self.race_frame),
            };
            let view = if hidden {
                super::camera::CarView { on_screen: true, in_view: true, shadow: (0xc8, 0xc8) }
            } else {
                super::camera::car_view(cam, map, car, offset, shake, c == 2 && self.time_trial)
            };
            self.cars[c].on_screen = view.on_screen as _;
            self.round.in_view[c] = view.in_view;
            self.round.screen_pos[c] = view.shadow;
        }
        seams.draw_car(&self.cars, c);
        seams.show(self, Show::Car(c));
    }

    /// The `0x142e3` block: laps, places, the end of the race and the clock. With 3 and 4 players laps
    /// are only counted for cars 1 and 2, and not at all in team mode.
    fn lap_finish_timer_block<S: Seams>(&mut self, seams: &mut S, counting_down: bool) {
        if self.car_count == 1 && !self.time_trial {
            self.finish.rank(&self.cars, self.race_frame);
        }
        seams.show(self, Show::Scores);
        let lap_cars = match self.car_count {
            4 if self.team_mode => 0,
            3 | 4 => 2,
            _ => MAX_CARS,
        };
        for c in 0..lap_cars {
            seams.record(Order::Lap(c));
            self.lap_bookkeeping(c);
        }
        if self.car_count > 2 {
            seams.show(self, Show::Places);
            return;
        }
        seams.record(Order::CheckRaceFinished);
        if self.car_count == 2 {
            self.round.check_race_finished(&mut self.cars);
            seams.show(self, Show::Laps);
            return;
        }
        seams.show(self, Show::Laps);
        let Self { finish, rng, speech, sfx_events, .. } = self;
        finish.follow_finish(self.track, self.time_trial, rng, speech, sfx_events);
        seams.show(self, Show::FinishMarks);
        // update_race_timer (0x37f0c): not in head-to-head (0x1435f).
        if !self.against_cpu {
            seams.record(Order::RaceTimer);
            seams.show(self, Show::LapTime);
            self.finish.clock_tick(counting_down, self.cars[0].laps_left);
            seams.show(self, Show::Clock);
        }
    }

    /// `0x1438a`: `show_playoff_message` (1 and 2 players) and `update_round_end`.
    fn round_end_block<S: Seams>(&mut self, seams: &mut S, rules: &Rules) {
        seams.record(Order::RoundEnd);
        let mut out = Output {
            rng: &mut self.rng,
            speech: &mut self.speech,
            events: &mut self.sfx_events,
            sprites: &mut self.round_sprites,
        };
        if rules.players <= 2 {
            self.round.show_playoff_message(rules, &mut out);
        }
        self.round.update_round_end(rules, &self.driver_names, self.race_frame as u16, &mut out);
        seams.show(self, Show::Messages);
    }

    /// Drive one CPU car for this tick (the `cpu_drive_pN` wrappers `0x35490`…). Human cars take
    /// their control byte straight from `input`; CPU cars run [`CpuDriver::drive`]. We write the
    /// chosen controls into the car's working control byte (modelled on `[0x806b6]`…). Returns the
    /// control bits applied.
    fn drive_car<S: Seams>(&mut self, seams: &mut S, c: usize, input: &InputState) -> u8 {
        // Match on the driver in place (it needs &self.cars[c]).
        match &mut self.drivers[c] {
            Driver::Human { input_slot } => input.controls[*input_slot].bits,
            Driver::Cpu { driver, params } => {
                seams.record(Order::Cpu(c));
                // The direction source the CPU reads each tick (`get_map_direction` `0x35abb`
                // through `[0x82693]`): bridged to the move-env direction seam, which reads the
                // loaded track's 1plmaps layer. A bare race (no track) reports "no direction"
                // (raw 0) via the default, so CPU cars coast — faithful with no track.
                struct SeamsDir<'a, S: Seams>(&'a S);
                impl<S: Seams> DirectionSource for SeamsDir<'_, S> {
                    fn direction_at(&self, x: i16, y: i16) -> u8 {
                        MoveEnv::direction_at(self.0, x, y)
                    }
                }
                let src = SeamsDir(&*seams);
                // Collision-stun gate. Car 0 (`cpu_drive_p1` `0x35490`) tests only the start freeze;
                // cars 1..3 (`p2`/`p3`/`p4` `0x35585`…) additionally consume the shared collision
                // stun `[0x82655]`: each decrements it and presses nothing while it is nonzero —
                // except on the tick it reads exactly 6 (`0x355a7`, the "drives one tick while
                // stunned" quirk).
                let stunned = if self.start_freeze != 0 {
                    true
                } else if c != 0 && self.collision_stun[c] != 0 {
                    self.collision_stun[c] -= 1;
                    self.collision_stun[c] != 6
                } else {
                    false
                };
                // 0x355f4: cars 2 to 4 let go of the controls once they are home.
                let home = c != 0 && !self.against_cpu && self.cars[c].laps_left == 0 && seams.has_surfaces();
                if home && !stunned {
                    return 0;
                }
                if !stunned {
                    // 0x35607: these go through the scratch values too, also for a car that then
                    // does not move.
                    let (car, last) = (&self.cars[c], &mut self.last_moved);
                    last.height = car.height;
                    last.travel_angle = car.travel_angle;
                    last.speed = car.speed;
                    last.direction = car.direction;
                }
                let bits =
                    driver.drive(&self.cars[c], params, self.track, self.finish.won_early, stunned, &src).bits;
                // 0x3567a: off the computer's route (no direction, or one that does not exist) the
                // car blows up. Cars 2..4 only do so on ground without a surface code; car 1
                // (0x35542) does anywhere.
                let car = &mut self.cars[c];
                let raw = src.direction_at(car.x.wrapping_add(0x10), car.y.wrapping_add(0x10));
                let wanted = if raw as i8 > 0x20 { raw - 0x20 } else { raw };
                let lost = seams.has_surfaces() && (wanted == 0 || wanted as i8 > 0x40);
                let asked = !stunned && !self.finish.won_early;
                if asked && lost && (c == 0 || car.surface == 0xff) && (car.state as i16) < 0x21 {
                    car.state = 0x3b;
                }
                bits
            }
        }
    }

    // ── laps (0x347b8) ─────────────────────────────────────────────────────────────────────────

    /// `update_laps_p1` (`0x347b8`) and copies.
    pub fn lap_bookkeeping(&mut self, c: usize) {
        let rules =
            LapRules { num_players: self.car_count, time_trial: self.time_trial, against_cpu: self.against_cpu };
        self.finish.laps(&mut self.cars, c, rules, &mut self.speech, &mut self.sfx_events);
    }

    /// Per-car track-position / progress update (`update_progress_p1..p4`, `0x34ca9`…), the port of
    /// [`super::track_position::update_progress`] wired to this race's built-in position table.
    ///
    /// Runs only while the round is live (`round_over == 0`, `0x34cab`). `team_split` ↔
    /// `_DAT_81649` (`race_setup` sets it to `num_players != 1`); with it set the big-jump crash
    /// gate is disabled.
    fn track_position_pass(&mut self, c: usize) {
        if self.round.round_over != 0 {
            return;
        }
        if let Some(table) = &mut self.positions {
            if self.track == 46 {
                // Here the stray record lies on `respawn_order` (`0x82ca7`).
                let order = self.round.respawn_order;
                table.stray = [0, 0, order << 8, order >> 8, 0];
            }
            let team_split = self.car_count != 1;
            let before = self.cars[c].state;
            super::track_position::update_progress(&mut self.cars[c], table, team_split);
            if before != self.cars[c].state && self.cars[c].state == 0x3b {
                self.speech.wrong_way(&mut self.rng, &mut self.sfx_events);
            }
        }
    }

    /// Per-car respawn pass (`respawn_car_p1..p4`, `0x32d9d`…).
    fn respawn_pass(&mut self, c: usize) {
        let lines = self.respawn_lines.clone();
        let rules = self.rules(&lines);
        let (active, players) = (self.active, self.car_count);
        let player = |c: usize| active[c] && c < players as usize;
        // Without a camera (tests, editor courses) nothing has to be waited for.
        let arrived = self.view.is_none_or(|(cam, _)| cam.arrived);
        let placed = self.round.respawn_car(c, &rules, player, arrived, &mut self.cars);
        for c in (0..MAX_CARS).filter(|c| placed & 1 << c != 0) {
            self.track_code.pocket_timers[c] = 0;
            self.hot_counters[c] = 0;
        }
    }

}

// ───────────────────────────────────────────────────────────────────────────────────────────
// step_car_motion — the per-car Move (0x157ab) / update_car_motion (0x16210), composed from the
// EXPORTED physics building blocks. We do not re-port the physics math; we call it in the order
// update_car_motion runs. The only inline piece is the control→steering nudge (0x16608..0x167d1),
// which physics.rs deliberately left to the caller (its module doc lists "steering" as a sub-step
// composed here); the wall test it uses (0x17f20) is the MoveEnv wall seam.
// ───────────────────────────────────────────────────────────────────────────────────────────

/// `update_car_p1..p4` (`0x157ab`…) with the start of `update_car_motion` (`0x16210..0x16476`):
/// everything around [`step_car_motion`].
#[allow(clippy::too_many_arguments)]
fn update_car<E: MoveEnv>(
    car: &mut CarState,
    idx: usize,
    mut bits: u8,
    tick_bit: u8,
    race_frame: u32,
    finished: bool,
    flow: Flow,
    env: &E,
) -> Noise {
    // 0x157fa: a finished car rolls out.
    if finished {
        if car.speed != 0 {
            car.speed -= 4;
        }
        bits &= 0x8f;
    }
    let mut noise = Noise::default();
    if car.state >= STATE_MOTION_SKIP {
        return noise;
    }
    // 0x1584a: a falling car slides on inside the hole.
    if car.state >= STATE_DRIVING_MAX {
        let at = |x, y| env.surface_code_at(x, y);
        let frame = race_frame as u16;
        (car.x, car.y) =
            super::race_logic::move_falling_car(car.surface, car.travel_angle, car.x, car.y, frame, &at);
        return noise;
    }
    if super::car_update::update_car_height(car, env.quarter_bounce()) {
        noise.landing = Some(car.vertical_speed);
    }

    // These values are only changed for this tick.
    let own = (car.top_speed, car.acceleration, car.drag, car.grip);
    let push = env.slope_push(idx, car); // for the direction before any turn (0x1626c)
    if env.has_surfaces() && matches!(car.surface, 0 | 8 | 0x10 | 0x18) {
        // 0x16368: up to 128 more top speed facing the way the slope pushes.
        let turn = car.direction.wrapping_sub(car.surface as u16) & 0x1f;
        let off = turn.min(0x20 - turn) as i16;
        car.top_speed += (8 - off).max(0) * 16;
        slope_drift(car, bits, race_frame);
    }
    if car.slippery_timer != 0 {
        car.slippery_timer -= 1;
        (car.acceleration, car.drag, car.grip) = (6, 1, 2); // 0x1645b
    }
    let controls = PhysControls::from_bits(bits);
    let (wall, before_turn) = step_car_motion_pushed(car, idx, controls, tick_bit, push, flow, env);
    noise.wall = wall;
    noise.skid = before_turn.map(|car| (car, controls.brake));
    (car.top_speed, car.acceleration, car.drag, car.grip) = own;

    noise
}

/// `0x163a7`: a moving car that does not steer slowly turns to face the way the slope pushes, the
/// faster the closer it already points there (or the closer it points straight away from it).
fn slope_drift(car: &mut CarState, bits: u8, race_frame: u32) {
    let gap = (car.surface as u16).wrapping_sub(car.direction) & 0x1f;
    if car.speed == 0 || bits & 0x0c != 0 || gap == 0 || gap == 0x10 {
        return;
    }
    let mask = if (race_frame as i16) < 4 || gap > 0x1c {
        3
    } else if !(8..=0x18).contains(&gap) {
        7
    } else if !(0xc..=0x14).contains(&gap) {
        0xf
    } else {
        0x1f
    };
    if race_frame & mask == 0 {
        let step = if gap < 0x10 { 1 } else { 0x1f };
        car.direction = (car.direction + step) & 0x1f;
    }
}

/// The push of the slope a car stands on, for the direction it faces (`0x1626c..0x16368`).
pub fn slope_push_for(surface: u8, direction: u16) -> (i32, i32) {
    let entry = |d: u16| physics::SLOPE_PUSH_TABLE[(d & 0xf) as usize];
    let (straight, side) = (entry(direction), entry(direction + 8));
    let (x, y) = match surface {
        0x00 => (straight.0, -straight.1),
        0x08 => (-side.1, side.0),
        0x10 => straight,
        0x18 => (side.1, side.0),
        _ => (0, 0),
    };
    (x, -y) // the table counts y upwards
}

/// One per-car motion tick (`move_car_p1` `0x157ab` → `update_car_motion` `0x16210`). Skips crashed
/// cars (`state >= 0x24`, `0x1583a`) and the `0x20..0x24` respawn-drift band (a seam's job). For a
/// driving car: steering, slide-angle step, force integration (ground/air), position walk.
pub fn step_car_motion<E: MoveEnv>(car: &mut CarState, idx: usize, controls: PhysControls, tick_bit: u8, env: &E) {
    let push = env.slope_push(idx, car);
    step_car_motion_pushed(car, idx, controls, tick_bit, push, Flow::default(), env);
}

/// What moves all cars of a track: wind and river current.
#[derive(Clone, Copy, Debug)]
struct Flow {
    wind: (i32, i32),
    river: i16,
    min_bounce: [i16; 4],
}

impl Default for Flow {
    fn default() -> Self {
        Flow { wind: (0, 0), river: 0, min_bounce: [physics::WALL_SPEED_FLOOR; 4] }
    }
}

fn step_car_motion_pushed<E: MoveEnv>(
    car: &mut CarState,
    idx: usize,
    controls: PhysControls,
    tick_bit: u8,
    push: (i32, i32),
    flow: Flow,
    env: &E,
) -> (bool, Option<CarState>) {
    // 0x1583a: heavy crash/respawn — no motion.
    if car.state >= STATE_MOTION_SKIP {
        return (false, None);
    }
    // 0x15848: the 0x20..0x24 respawn-drift band is handled by the respawn/surface subsystem
    // (CALL 0x35d13), not the normal motion path — leave it to the seam.
    if car.state >= STATE_DRIVING_MAX {
        return (false, None);
    }

    // Slide angle first (0x1649f), from the direction before this tick's steering.
    physics::step_slide_angle(car);
    let before_turn = *car;

    // Steering (0x16608..0x167d1). A wall hit restores the direction from before it.
    let facing = car.direction;
    steer(car, controls, idx, env);

    // Force integration (0x167d1..0x1694c): ground vs air by height, with the slope push (seam).
    let on_ground = car.height <= 0;
    let (mut dx, mut dy) = if on_ground {
        physics::integrate_ground_forces_with(car, controls, push, env.math_tables())
    } else {
        physics::integrate_air_forces_with(car, controls, push, env.math_tables())
    };
    // 0x1694c: wind turns a car the more the faster it goes, but leaves its speed.
    if let (true, Some(math)) = (flow.wind != (0, 0), env.math_tables()) {
        let speed = car.speed;
        dx += flow.wind.0 as i64 * speed as i64;
        dy -= flow.wind.1 as i64 * speed as i64;
        math.resolve(car, dx, dy, on_ground);
        car.speed = speed;
    }
    // 0x16a4b: a river carries the car down the map for this step only.
    let own = (car.travel_angle, car.speed);
    if let (true, Some(math)) = (flow.river != 0, env.math_tables()) {
        math.resolve(car, dx, dy + 0x20000, on_ground);
    }

    // Position walk (0x169ab): whole pixels from the speed, plus one on the ticks the dither
    // byte marks. The step counter carries over, so the direction of the walk stays exact.
    let speed = car.speed.max(0);
    let extra = env.speed_dither((speed & 0x3f) as usize) & tick_bit != 0;
    let steps = (speed >> 6) as i32 + extra as i32;
    let mut counter = car.step_counter;
    if steps == 0 {
        // Without a step the car also stays beyond the edge (`0x169d9`, `0x16a97`).
        (car.travel_angle, car.speed) = own;
        return (false, Some(before_turn));
    }
    let hit = if env.wall_cell(car.x, car.y).is_some() {
        let cell = |x, y| env.wall_cell(x, y).unwrap_or((0, 0xff));
        super::car_update::move_car_with_walls(car, steps, &mut counter, facing, &flow.min_bounce, cell)
    } else {
        physics::move_car_pixels(car, steps, &mut counter, |x, y| env.wall_at(idx, x, y));
        false
    };
    if flow.river != 0 && !hit {
        (car.travel_angle, car.speed) = own;
    }
    car.step_counter = counter;
    // 0x169f6, 0x16adf
    for (at, size) in [(&mut car.x, env.map_width()), (&mut car.y, env.map_height())] {
        if *at < 0 {
            *at = at.wrapping_add(size);
        } else if *at >= size {
            *at -= size;
        }
    }
    (hit, Some(before_turn))
}

/// Steering (`0x16608`..`0x167d1`). `turn_counter` counts up to `turn_delay`; on that tick
/// `direction` moves one notch, which costs half the acceleration in speed. On the ticks between,
/// only `state` (the drawn direction, which the engine pushes along) leans one notch ahead. A
/// blocked turn is undone but still pays. A steering car that has stopped gets a small push.
/// On release, a lean to an even direction is kept (`0x166d7`; `[0x82c75]` enables it).
fn steer<E: MoveEnv>(car: &mut CarState, controls: PhysControls, idx: usize, env: &E) {
    let leaned = car.state;
    car.state = car.direction;
    let next = car.turn_counter.wrapping_add(1);
    let full_step = next == car.turn_delay;
    car.turn_counter = if full_step { 0 } else { next };

    let turned = if controls.steer_right {
        car.direction.wrapping_add(1) & 0x1f
    } else if controls.steer_left {
        car.direction.wrapping_sub(1) & 0x1f
    } else {
        let one_off = matches!(leaned.wrapping_sub(car.direction), 1 | 0xffff);
        if !full_step && env.keeps_lean() && leaned & 1 == 0 && one_off {
            car.direction = leaned;
        }
        return;
    };
    if !is_turn_blocked(car, idx, turned, env) {
        car.state = turned;
        if full_step {
            car.direction = turned;
        }
    }
    if full_step {
        car.speed = (car.speed - (car.acceleration >> 1)).max(0);
    }
    if car.speed == 0 {
        car.speed = car.acceleration << 2;
    }
}

/// Would facing `dir` put a corner of the car into a wall? (`check_turn_blocked` `0x17f20`.)
/// Without a track this only asks [`MoveEnv::wall_at`] at the car's position.
fn is_turn_blocked<E: MoveEnv>(car: &CarState, idx: usize, dir: u16, env: &E) -> bool {
    if env.wall_cell(car.x, car.y).is_some() {
        super::car_update::turn_blocked(car, dir, |x, y| env.wall_cell(x, y).unwrap_or((0, 0xff)))
    } else {
        matches!(env.wall_at(idx, car.x, car.y), Probe::Wall { .. })
    }
}

/// Run one frame of the race against `seams` (`race_frame_loop` `0x13ef5`, step 6's catch-up): one
/// drawn `update_race` + one `advance_frame`, then non-drawing catch-up ticks for the rest of
/// `ticks_elapsed`, stopping early if the race ends. Returns the number of `update_race` calls.
pub fn run_frame_with<S: Seams>(
    race: &mut Race,
    seams: &mut S,
    clock: &mut RaceClock,
    input: &InputState,
    ticks_elapsed: u32,
) -> u32 {
    if !race.continue_race {
        return 0;
    }
    // Fresh SFX queue each frame; the sub-ticks below append this frame's effects, which the
    // host drains after this call. (Clearing here rather than per sub-tick keeps effects raised
    // on a non-drawn catch-up tick from being lost before the host sees them.)
    race.sfx_events.clear();
    race.update_race_impl(seams, input, true);
    clock.advance_frame();
    let mut updates = 1;
    for _ in 1..ticks_elapsed.max(1) {
        if !race.continue_race {
            break;
        }
        race.update_race_impl(seams, input, false);
        updates += 1;
    }
    // 0x13fa8
    if race.start_zoom != 0 && race.cars[0].state < STATE_DRIVING_MAX {
        race.start_zoom += 1;
        if race.start_zoom == 8 {
            race.start_zoom = 0;
            if race.car_count == 1 && !race.time_trial {
                race.finish.rank(&race.cars, race.race_frame); // 0x36e31
            }
        }
    }
    updates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::units::{direction_to_angle, ANGLE_STEPS};

    /// A spy seam that records the call order and lets a test script track positions/checkpoints.
    #[derive(Default)]
    struct Spy {
        order: Vec<Order>,
    }
    impl MoveEnv for Spy {}
    impl Seams for Spy {
        fn record(&mut self, ev: Order) {
            self.order.push(ev);
        }
    }

    fn one_car_race() -> Race {
        let mut r = Race {
            car_count: 1,
            active: [true, false, false, false],
            ..Race::default()
        };
        r.cars[0].active = 1;
        // A real `race_setup` gives every car its lap count; without it a car at `laps_left == 0`
        // would look finished the instant the line opens.
        for c in 0..MAX_CARS {
            r.cars[c].laps_left = 3;
        }
        r
    }

    // ── the deterministic catch-up tick model (run_frame) ──────────────────────────────────
    #[test]
    fn catch_up_draws_once_per_frame() {
        let mut r = one_car_race();
        r.start_freeze = 0; // skip the freeze so the loop is lively
        r.go = true;
        let mut spy = Spy::default();
        let mut clock = RaceClock::default();
        let n = run_frame_with(&mut r, &mut spy, &mut clock, &InputState::default(), 4);
        assert_eq!(n, 4, "1 drawn + 3 catch-up ticks");
        let draws = spy.order.iter().filter(|e| matches!(e, Order::Draw(0))).count();
        assert_eq!(draws, 1, "only the first tick of the frame draws");
        assert_eq!(clock.tick_count, 1, "frame clock advances once per frame");
    }

    // ── update_race call ORDER (the heart of the orchestration) ────────────────────────────
    #[test]
    fn update_race_call_order() {
        let mut r = one_car_race();
        r.start_freeze = 0;
        r.go = true;
        let mut spy = Spy::default();
        r.update_race_impl(&mut spy, &InputState::default(), true);
        let o = &spy.order;

        let pos = |want: Order| o.iter().position(|e| *e == want).expect("event present");

        // 1. check_round_won is first.
        assert_eq!(o[0], Order::CheckRoundWon);
        // 2. laps + finish + timer come before the move pass.
        assert!(pos(Order::Lap(0)) < pos(Order::Move(0)));
        assert!(pos(Order::CheckRaceFinished) < pos(Order::Move(0)));
        assert!(pos(Order::RaceTimer) < pos(Order::Move(0)));
        // 4. per-car MOVE pass: Move then Surface, for the car.
        assert!(pos(Order::Move(0)) < pos(Order::Surface(0)));
        // 5. track code A after the move pass, before the draw pass.
        assert!(pos(Order::Surface(0)) < pos(Order::TrackCodeA));
        assert!(pos(Order::TrackCodeA) < pos(Order::TrackPosition(0)));
        // 6. draw/position/respawn pass order.
        assert!(pos(Order::Draw(0)) < pos(Order::TrackPosition(0)));
        assert!(pos(Order::TrackPosition(0)) < pos(Order::Respawn(0)));
        // 7/8. track code B then round score, last.
        assert!(pos(Order::Respawn(0)) < pos(Order::TrackCodeB));
        assert!(pos(Order::TrackCodeB) < pos(Order::RoundScore));
        assert_eq!(*o.last().unwrap(), Order::RoundScore);
    }

    #[test]
    fn cpu_runs_before_move_for_computer_cars() {
        let mut r = Race {
            car_count: 1,
            active: [true, true, false, false],
            ..Race::default()
        };
        r.drivers[1] = Driver::Cpu {
            driver: CpuDriver { last_error: 0 },
            params: CpuParams::from_words([10, 4, 40, 300, 3, 10_000, 10_000, 10_000, 24]),
        };
        r.start_freeze = 0;
        r.go = true;
        let mut spy = Spy::default();
        r.update_race_impl(&mut spy, &InputState::default(), true);
        let cpu = spy.order.iter().position(|e| *e == Order::Cpu(1)).unwrap();
        let mv = spy.order.iter().position(|e| *e == Order::Move(1)).unwrap();
        assert!(cpu < mv, "CPU drive precedes the move for a computer car");
        // Car 0 is human: no CPU event for it.
        assert!(!spy.order.contains(&Order::Cpu(0)));
    }

    #[test]
    fn collision_stun_mutes_cpu_cars_but_exempts_car_0() {
        let cpu = || Driver::Cpu {
            driver: CpuDriver { last_error: 0 },
            params: CpuParams::from_words([10, 4, 40, 300, 3, 10_000, 10_000, 10_000, 24]),
        };
        let mut r = Race { car_count: 1, active: [true, true, true, true], ..Race::default() };
        r.drivers[0] = cpu(); // car 0 as a CPU car, to exercise the p1 exemption
        r.drivers[1] = cpu();
        r.start_freeze = 0;
        r.collision_stun = [8; MAX_CARS];
        let mut spy = Spy::default();

        // Car 0 (cpu_drive_p1 0x35490) tests only the start freeze: it neither consumes nor is
        // muted by the collision stun.
        let _ = r.drive_car(&mut spy, 0, &InputState::default());
        assert_eq!(r.collision_stun[0], 8, "car 0 does not consume the collision stun");

        // Car 1 (p2 0x35585) decrements its stun (8 → 7) and, 7 != 6, is muted.
        let bits1 = r.drive_car(&mut spy, 1, &InputState::default());
        assert_eq!(r.collision_stun, [8, 7, 8, 8], "each CPU car counts down its own stun");
        assert_eq!(bits1, 0, "a stunned CPU car presses nothing");

        // Drive car 1 until the counter reaches 6: on that tick the quirk lets it drive again (the
        // stun gate is not applied), so the counter is not muted-only — it keeps counting down.
        r.drive_car(&mut spy, 1, &InputState::default()); // 7 → 6
        assert_eq!(r.collision_stun[1], 6, "the stun keeps decrementing toward the 6-tick quirk");
    }

    #[test]
    fn hot_surface_explodes_a_car_after_20_frames() {
        struct HotSeams;
        impl MoveEnv for HotSeams {
            fn surface_code_at(&self, _x: i16, _y: i16) -> u8 {
                0x44 // a stove tile everywhere
            }
        }
        impl Seams for HotSeams {}

        let mut r = Race { track: 6, car_count: 1, active: [true, false, false, false], ..Race::default() };
        r.cars[0].active = 1;
        r.cars[0].state = 8; // driving
        r.cars[0].on_screen = 1;
        r.start_freeze = 0;
        r.go = true;
        let mut seams = HotSeams;

        // Frames 1..20: the dwell counter accumulates but stays within the 20-frame grace.
        for _ in 0..20 {
            run_frame_with(&mut r, &mut seams, &mut Default::default(), &InputState::default(), 1);
            assert!(r.cars[0].state < 0x20, "still driving within the 20-frame grace");
        }
        assert_eq!(r.hot_counters[0], 20, "the dwell counter tracked 20 frames on the stove");
        // Frame 21: more than 20 frames on the stove → the car explodes.
        run_frame_with(&mut r, &mut seams, &mut Default::default(), &InputState::default(), 1);
        assert_eq!(r.cars[0].state, 0x3b, "car explodes after more than 20 frames on the stove");
    }

    // ── the start freeze holds the cars, then opens the line ────────────────────────────────
    #[test]
    fn start_freeze_counts_down_and_opens_line() {
        let mut r = one_car_race();
        r.reset_race_state();
        assert!(!r.go);
        let mut spy = Spy::default();
        // Give the car speed; while frozen the move pass zeroes it.
        for tick in 0..0x64 {
            r.cars[0].speed = 500;
            r.update_race_impl(&mut spy, &InputState::default(), false);
            if tick < 0x63 {
                assert_eq!(r.cars[0].speed, 0, "cars held to a standstill during the freeze");
            }
        }
        assert!(r.go, "line opens after 100 ticks");
        assert_eq!(r.start_freeze, 0);
    }

    // ── lap / checkpoint advance ────────────────────────────────────────────────────────────
    #[test]
    fn lap_counts_only_with_all_four_checkpoints() {
        let mut r = one_car_race();
        r.cars[0].laps_left = 3;
        r.cars[0].checkpoints = [1, 1, 1, 0];
        r.lap_bookkeeping(0);
        assert_eq!(r.cars[0].laps_left, 3, "3 of 4 flags: no lap");
        r.cars[0].checkpoints = [1, 1, 1, 1];
        r.lap_bookkeeping(0);
        assert_eq!(r.cars[0].laps_left, 2, "all four flags: one lap counted");
        assert_eq!(r.cars[0].checkpoints, [0; 4], "flags cleared for the next lap");
    }

    #[test]
    fn a_bump_sounds_only_in_a_jump() {
        struct BumpSeams;
        impl MoveEnv for BumpSeams {
            fn surface_code_at(&self, _x: i16, _y: i16) -> u8 {
                0x22
            }
        }
        impl Seams for BumpSeams {}
        let mut r = Race { car_count: 1, active: [true, false, false, false], ..Race::default() };
        r.cars[0].active = 1;
        r.cars[0].state = 8; // driving
        r.cars[0].speed = 320;
        r.cars[0].on_screen = 1;
        r.start_freeze = 0;
        r.go = true;
        run_frame_with(&mut r, &mut BumpSeams, &mut Default::default(), &InputState::default(), 1);
        // 0x32d5a: not below a vertical speed of 5.
        let car = CarState { vertical_speed: 4, on_screen: 1, ..Default::default() };
        r.sfx_events.clear();
        r.cars[0] = car.clone();
        r.surface_sound(crate::sim::surface::SurfaceSound::Bump, &car, 0);
        assert!(r.sfx_events.is_empty());
        r.cars[0].vertical_speed = 5;
        r.surface_sound(crate::sim::surface::SurfaceSound::Bump, &car, 0);
        assert_eq!(r.sfx_events, [SfxEvent::PlaySfx(0x6b)]);
    }

    #[test]
    fn crash_animation_queues_a_crash_trigger_on_the_step_frame() {
        // A falling car (state 0x22) on an animation-step frame queues a Crash trigger carrying the
        // crash state as `surface` (what play_crash_sound 0x37662 reads as BP).
        let mut r = one_car_race();
        r.start_freeze = 0;
        r.go = true;
        r.cars[0].state = 0x22; // fall band
        r.cars[0].on_screen = 1;
        r.cars[0].x = 0x180;
        r.cars[0].y = 0x180;
        r.race_frame = 3; // the next drawn frame makes race_frame 4 → & 3 == 0 (a step frame)
        let mut spy = Spy::default();
        r.update_race_impl(&mut spy, &InputState::default(), true);
        assert!(
            r.sfx_events.contains(&SfxEvent::PlaySfx(0x4d)),
            "a stepped fall animation (0x22→0x23) queues a Crash trigger for the stepped state"
        );
    }

    #[test]
    fn lap_completion_is_announced() {
        // 0x34ca2, and "two laps to go" for car 1.
        let mut r = one_car_race();
        r.cars[0].laps_left = 3;
        r.cars[0].checkpoints = [1, 1, 1, 0];
        r.lap_bookkeeping(0);
        assert!(r.sfx_events.is_empty(), "3 of 4 flags: no lap, no SFX");
        r.cars[0].checkpoints = [1, 1, 1, 1];
        r.lap_bookkeeping(0);
        assert_eq!(r.sfx_events, vec![SfxEvent::PlaySfx(0x5a), SfxEvent::PlaySpeech(0x134)]);
    }

    #[test]
    fn laps_count_as_progress_cycles_through_checkpoint_zones() {
        // The faithful update_laps_p1 (0x347b8): the four checkpoint flags are SET as car_progress
        // advances through the zones, and a lap counts when progress wraps past the line with all
        // four set. This is the half the old port was missing (it only cleared flags).
        let mut r = one_car_race();
        r.cars[0].laps_left = 2;
        for p in [0x20u16, 0x45, 0x65, 0x85] {
            r.cars[0].progress = p;
            r.lap_bookkeeping(0);
        }
        assert_eq!(r.cars[0].checkpoints, [1, 1, 1, 1], "all four zones set a flag");
        assert_eq!(r.cars[0].laps_left, 2, "no lap yet (still past the line)");
        // Cross the line: progress wraps to a small value (<= 6, != 6).
        r.cars[0].progress = 0;
        r.lap_bookkeeping(0);
        assert_eq!(r.cars[0].laps_left, 1, "a lap counted on the line crossing");
        assert_eq!(r.cars[0].checkpoints, [0; 4], "flags cleared for the next lap");
    }

    #[test]
    fn respawn_pass_repositions_a_terminal_crash_car() {
        // A car at the terminal "fall" state (0x33) is placed back on the track and set to the
        // reappear phase (0x42); the follow-up 0x48 tick returns it to driving.
        let mut r = one_car_race(); // track 1, which has a respawn table
        r.cars[0].state = 0x33;
        r.cars[0].progress = 0x40; // a mid-track position with a respawn line
        r.cars[0].x = -6000;
        r.cars[0].y = -6000;
        r.respawn_pass(0);
        assert_eq!(r.cars[0].state, 0x42);
        assert!(r.cars[0].x > -6000 || r.cars[0].y > -6000, "car repositioned onto the track");
        // Finish the reappear.
        r.cars[0].state = 0x48;
        r.respawn_pass(0);
        assert_eq!(r.cars[0].state, 0, "car back to driving");
        assert_eq!(r.cars[0].on_screen, 1);
    }

    #[test]
    fn crashed_car_animates_through_respawn_back_to_driving() {
        // End-to-end: an exploding car (0x3b) animates to the terminal explode state (0x41, via
        // advance_crash_animation), respawn repositions it and starts the reappear (0x42), which
        // animates to 0x48 where respawn returns it to driving (state 0). Proves the crash→recover
        // chain is closed (what the live harness checks as "crash a car → it must recover").
        let mut r = one_car_race(); // track 1 has a respawn table
        r.start_freeze = 0;
        r.go = true;
        r.cars[0].state = 0x3b; // exploding
        r.cars[0].progress = 0x40;
        r.cars[0].x = -6000;
        r.cars[0].y = -6000;
        let mut spy = Spy::default();
        let mut recovered = false;
        for _ in 0..200 {
            r.update_race_impl(&mut spy, &InputState::default(), true);
            if r.cars[0].state == 0 {
                recovered = true;
                break;
            }
        }
        assert!(recovered, "crashed car returned to driving (ended at {:#x})", r.cars[0].state);
        assert!(r.cars[0].x > -6000 || r.cars[0].y > -6000, "car was repositioned onto the track");
    }


    // ── race finish condition ──────────────────────────────────────────────────────────────
    #[test]
    fn race_ends_a_while_after_the_player_is_home() {
        let mut r = one_car_race();
        r.finish.timer = 1; // set by the car update of a finished car 1
        r.cars[3].progress = 9; // ahead of car 3
        r.finish.order = [2, 1, 0, 0];
        let mut spy = Spy::default();
        let mut ticks = 0;
        while r.continue_race {
            r.update_race_impl(&mut spy, &InputState::default(), true);
            ticks += 1;
        }
        assert_eq!(ticks, 0xf9);
        assert!(r.race_finished);
        // The cars still under way get the places they hold.
        assert_eq!(r.finish.order, [2, 1, 4, 3]);
    }

    // ── the race clock ──────────────────────────────────────────────────────────────────────
    #[test]
    fn race_clock_cascades_and_stops() {
        let mut f = Finish::default();
        let mut run = |ticks: u32| {
            (0..ticks).for_each(|_| f.clock_tick(false, 1));
            f.clock
        };
        assert_eq!(run(60), [0, 0, 1, 0, 0, 0]);
        assert_eq!(run(59 * 60), [1, 0, 0, 0, 0, 0]);
        assert_eq!(run(10 * 60 * 60), [4, 5, 9, 9, 9, 59]);
    }

    // ── a tiny race actually steps the ported physics ──────────────────────────────────────
    #[test]
    fn tiny_race_moves_a_car_with_physics() {
        let mut r = one_car_race();
        r.start_freeze = 0;
        r.go = true;
        // A driving car pointing right (state 8 = angle 256), already at speed, on the ground.
        r.cars[0].state = 8;
        r.cars[0].direction = 8;
        r.cars[0].travel_angle = direction_to_angle(8);
        r.cars[0].slide_angle = direction_to_angle(8);
        r.cars[0].speed = 320; // 5 px/tick
        r.cars[0].top_speed = 400;
        let x0 = r.cars[0].x;
        let mut spy = Spy::default();
        for _ in 0..8 {
            r.update_race_impl(&mut spy, &InputState::default(), false);
        }
        assert!(r.cars[0].x > x0, "a moving car advances to the right ({} → {})", x0, r.cars[0].x);
        assert_eq!(ANGLE_STEPS, 1024);
    }

    #[test]
    fn the_winner_still_has_its_controls_on_the_tick_that_decides_the_round() {
        let mut r = Race { car_count: 2, go: true, active: [true, true, false, false], ..Race::default() };
        r.round = RoundState::new(2);
        for (c, progress) in [(0, 90), (1, 10)] {
            r.cars[c] = CarState { progress, laps_left: 3, on_screen: 0, ..Default::default() };
            (r.cars[c].acceleration, r.cars[c].top_speed, r.cars[c].turn_delay) = (10, 300, 4);
        }
        let mut input = InputState::default();
        input.controls[0].bits = 0x10;
        let (mut seams, mut clock) = (Spy::default(), RaceClock::default());
        run_frame_with(&mut r, &mut seams, &mut clock, &input, 1);
        assert!(r.round.round_over != 0 && r.round.round_winner == 0);
        assert!(r.cars[0].speed > 0, "it accelerates");
        run_frame_with(&mut r, &mut seams, &mut clock, &input, 1);
        assert_eq!(r.cars[0].speed, 0, "then everything stands still");
    }

    #[test]
    fn player_2_charges_the_start_of_the_computers_car() {
        let mut r = Race { car_count: 2, against_cpu: true, start_freeze: 10, ..Race::default() };
        r.drivers[1] = Driver::Cpu { driver: CpuDriver::default(), params: CpuParams::from_words([0; 9]) };
        r.drivers[2] = r.drivers[1].clone();
        r.launch_charge = [5; MAX_CARS];
        let mut input = InputState::default();
        input.controls.iter_mut().for_each(|c| c.bits = 0x10);
        r.launch_charge_step(&input);
        assert_eq!(r.launch_charge[..3], [6, 6, 4]);
    }
}
