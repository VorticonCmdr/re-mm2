//! What only single tracks do: conveyors, wind, falling platforms, pockets, drills, cues…
//!
//! `run_track_code_a` (`0x3f55e`, table `0x7c954`) runs after the cars have moved and collided,
//! `run_track_code_b` (`0x3a12b`, table `0x7ca44`) after they have been drawn. A handler works on
//! [`TrackCode::vars`], the same 256 words the original uses (`track_vars`, `0x811e3`), so its state
//! can be compared word by word with a recording of the original.
//!
//! Drawing is not done here. A handler queues what it shows in [`TrackCode::sprites`].

pub mod group1;
mod group2;
pub mod group3;
mod group4;

use super::camera::{Camera, CameraMap};
use super::car::Cars;
use super::race::SfxEvent;
use super::speech::Speech;
use super::rounds::RoundState;
use super::MAX_CARS;
use crate::rng::Rng;

/// A sprite queued by `queue_sprite_type1` (`0x19b7d`): position on the screen, picture and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackSprite {
    pub x: i16,
    pub y: i16,
    /// `CX`: number of the picture.
    pub shape: u16,
    /// `DX`: drawing layer.
    pub layer: u16,
    /// `0x80d05`: car whose colours it is drawn in, `0xffff` for its own.
    pub car: u16,
}

/// A change to the loaded map, for the host to carry out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapPatch {
    /// Byte offset into the picture layer (`0x162a08` is the map file, its 4-byte header included).
    Picture { offset: u32, tile: u16 },
    /// Byte offset into the surface layer (`[0x82693]`).
    Surface { offset: u32, value: u16 },
}

/// The state of a track's own code.
#[derive(Clone, Debug)]
pub struct TrackCode {
    /// `track_vars` (`0x811e3`).
    pub vars: [u16; 256],
    /// `conveyor_speed` (`0x8169b`).
    pub conveyor: i16,
    /// `river_current` (`0x81679`).
    pub river: i16,
    /// `wind_x`, `wind_y` (`0x81671`, `0x81675`), with `y` pointing up as in the original.
    pub wind: (i32, i32),
    /// `wind_pitch` (`0x82c0b`).
    pub wind_pitch: i16,
    /// `0x8170d`: which of a track's own sounds is running.
    pub sound: u16,
    /// `min_bounce_speed` (`0x81705`): lowest speed after hitting a wall on the left, right, top
    /// or bottom (`0x81705`, `0x81709`, `0x81707`, `0x8170b`).
    pub min_bounce: [i16; 4],
    /// `random_state_sound` (`0x806c8`), drawn from only by sounds.
    // mm2_fn 0x19e08  random_for_sound
    pub sound_rng: Rng,
    /// `pocket_busy` (`0x816d7`): a car is waiting in a pocket.
    pub pocket_busy: bool,
    /// `pocket_timer` (`0x80ff3`): ticks until a pocket lets each car go.
    pub pocket_timers: [u16; MAX_CARS],
    /// The tunes of the two mallets of track 23.
    pub mallet_tunes: [Vec<u8>; 2],
    /// The record player of track 24.
    pub record: group3::Record,
    /// The weather of a course of the construction kit (`0xb0364`).
    pub weather: u8,
    pub sprites: Vec<TrackSprite>,
    pub patches: Vec<MapPatch>,
}

impl Default for TrackCode {
    fn default() -> Self {
        TrackCode {
            vars: [0; 256],
            conveyor: 5,
            river: 0,
            wind: (0, 0),
            wind_pitch: 0,
            sound: 0,
            min_bounce: [super::physics::WALL_SPEED_FLOOR; 4],
            sound_rng: Rng::new_race(),
            pocket_busy: false,
            pocket_timers: [0; MAX_CARS],
            mallet_tunes: Default::default(),
            record: Default::default(),
            weather: 0,
            sprites: Vec::new(),
            patches: Vec::new(),
        }
    }
}

impl TrackCode {
    /// `0x18bc7`: clear the variables, then copy the track's start values, up to and including the
    /// `0xffff` that ends them.
    pub fn with_start_values(values: &[u16]) -> Self {
        let mut t = TrackCode::default();
        for (var, &v) in t.vars.iter_mut().zip(values) {
            *var = v;
            if v == 0xffff {
                break;
            }
        }
        t
    }
}

/// Everything a handler may read or change.
pub struct Ctx<'a> {
    pub track: u16,
    pub state: &'a mut TrackCode,
    pub cars: &'a mut Cars,
    pub active: &'a [bool; MAX_CARS],
    pub round: &'a mut RoundState,
    pub rng: &'a mut Rng,
    pub speech: &'a mut Speech,
    pub events: &'a mut Vec<SfxEvent>,
    pub hot_counters: &'a mut [u16; MAX_CARS],
    /// `race_frame` (`0x806a6`).
    pub race_frame: u32,
    /// `start_countdown` (`0x81139`).
    pub start_freeze: u16,
    /// `num_players` (`0x8166b`).
    pub num_players: u16,
    pub time_trial: bool,
    pub view: Option<&'a (Camera, CameraMap)>,
    /// `controls_p1`… (`0x806b6`): what each car was steered with this tick.
    pub controls: &'a [u8; MAX_CARS],
}

/// `run_track_code_a` (`0x3f55e`).
pub fn run_a(c: &mut Ctx) {
    match c.track {
        18 => group2::pooltab1_ball_and_cue(c),
        20 => group2::pooltab3_cues(c),
        21 => group2::pooltab4_balls(c),
        0 => group1::rain(c),
        7 => group1::wind(c),
        25 => group1::beach1_flags(c),
        23 => group3::mallets(c),
        24 => group3::tone_arm(c),
        26 => group4::beach2_toes(c),
        27 => group4::beach3_whirlwinds(c),
        28 => group4::beach4_flag(c),
        29 => group4::garage1_crossings(c),
        35 => group4::cellar1_steam(c),
        43 | 44 => group4::rapids_sprites(c),
        45 | 46 => group4::copter_rotors(c),
        47 => group4::worksho1_vices(c),
        48 => group4::worksho2_drills(c),
        49 => group4::worksho3_chainsaws(c),
        // `track_construction_weather` (`0x4254a`).
        54 if c.state.weather == 2 => group1::wind(c),
        54 if c.state.weather == 3 => group1::rain(c),
        _ => {}
    }
}

/// `run_track_code_b` (`0x3a12b`).
pub fn run_b(c: &mut Ctx) {
    match c.track {
        2 => group2::pinball1_hole(c),
        18 => group2::pooltab1_pockets(c),
        20 => group2::pooltab3_pockets(c),
        21 => group2::pooltab4_pockets(c),
        0 | 7 => group1::four_platforms(c),
        1 | 5 => group1::two_platforms(c),
        4 => group1::dining1_lap_changes(c),
        25 => group1::beach1_crumbling_edges(c),
        42 => group1::decorat4_turn_delay(c),
        6 => group3::hob(c),
        8 => group3::dining2_conveyors(c),
        9 => group3::decorat2_tiles(c),
        10 => group3::dining3_conveyors(c),
        22 => group3::piano(c),
        23 => group3::mallet_shadows(c),
        24 => group3::record(c),
        33 => group3::toasters(c),
        34 => group3::platform(c),
        43 | 44 => group4::rapids_water(c),
        45 | 46 => group4::copter_height_after_cars(c),
        _ => {}
    }
}
