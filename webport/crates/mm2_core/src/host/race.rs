//! A race in the host: builds a [`RaceScene`] for a track of the game or a course of the construction
//! kit, runs one tick of [`crate::sim::race`] per frame, draws it with
//! [`crate::render::race_picture`] and hands its sounds to [`HostApp::sound`]. Without the files of a
//! track the race ends at once with an empty frame.

use super::pause::{PauseAction, PauseState};
use super::race_extra::{Extra, Tick};
use super::{Host, HostApp, Stage};
use crate::editor::model::{EditorCourse, Grid};
use crate::front::{RaceOutcome, RaceSetup};
use crate::kit::race as kit;
use crate::platform::Framebuffer;
use crate::render::race_picture::{self, RacePicture, Setup};
use crate::render::race_queue::{RaceQueue, Record};
use crate::sim::builtin_track::BuiltinTrack;
use crate::sim::car::CarState;
use crate::sim::car_update::wall_probe;
use crate::sim::cpu::{CpuDriver, CpuParams};
use crate::sim::course_track::{
    build_builtin_track, build_course_track, BuildCourseInput, RaceState,
};
use crate::sim::physics::Probe;
use crate::sim::race::{Driver, MoveEnv, Race, Seams, Show};
use crate::sim::vehicle_table::cpu_opponent;
use crate::sim::{RaceClock, MAX_CARS};

/// Palette index the frame is cleared to when there is no renderer (course-only / headless).
const BACKDROP: u8 = 0;

/// Scan codes of the pause keys.
const KEY_ESC: u8 = 0x01;
const KEY_F1: u8 = 0x3b;

/// Advance the race one frame. Returns `Some(Stage::Menu)` when the race is over; the menus find its
/// result in `app.race_outcome`.
pub fn step<H: Host>(app: &mut HostApp, host: &mut H) -> Option<Stage> {
    // Take the scene out so the sim/render borrows do not alias `app.fb` / `app.input`.
    let mut scene = match app.race_scene.take() {
        Some(s) => s,
        None => {
            let setup = match app.pending_race.take() {
                Some(setup) => *setup,
                None => quick_setup(host, app.pending_mode, app.pending_track),
            };
            let scene = match setup.course {
                Some(number) => super::editor::course_for_race(host, number)
                    .and_then(|course| RaceScene::from_course(host, &course, setup)),
                None => RaceScene::build(host, setup),
            };
            match scene {
                Some(mut s) => {
                    app.start_race_sound(&mut s.race, host, s.setup.demo_frames.is_some(), s.setup.bonus);
                    if let Some(bonus) = &mut s.extra.bonus {
                        bonus.large_set = app.sound.large_set;
                    }
                    if let Some(picture) = &mut s.picture {
                        picture.shown_camera = app.shown_camera;
                    }
                    if s.setup.course.is_some() {
                        s.race.track_code.sound_rng = app.sound_rng;
                    }
                    let (w, h) = s.setup.view;
                    if (app.fb.width, app.fb.height) != (w, h) {
                        app.fb = Framebuffer::new(w, h);
                    }
                    Box::new(s)
                }
                // Without the files of the track there is no race.
                None => {
                    app.clear_fb(BACKDROP);
                    app.race_outcome = Some(RaceOutcome { escaped: true, ..RaceOutcome::default() });
                    return Some(Stage::Menu);
                }
            }
        }
    };

    if step_scene(app, host, &mut scene) {
        return Some(Stage::Menu);
    }
    app.race_scene = Some(scene);
    None
}

/// One frame of a race; `true` when it is over.
pub(super) fn step_scene<H: Host>(app: &mut HostApp, host: &H, scene: &mut RaceScene) -> bool {
    if scene.picture.as_ref().is_some_and(RacePicture::is_zooming) {
        // The race stands still while the picture grows.
        scene.render_into(&mut app.fb);
        return false;
    }

    if let Some(quit) = scene.handle_pause(app, host) {
        if quit {
            app.race_outcome = Some(scene.outcome(true));
            app.end_race_sound(); // 0x1421c
        }
        return quit;
    }

    // One host step is one logic tick. The timer's 16 slices per frame only sample the
    // joystick; they are not `update_race` calls (confirmed live: `race_frame` and the start
    // countdown each move by 1 per call). Hosts catch up by calling `step_frame` again.
    let pausing = scene.seams.queue.pause_box;
    match scene.tick(&app.input) {
        Tick::Run => {}
        Tick::Over { escaped } => {
            app.race_outcome = Some(scene.outcome(escaped));
            app.end_race_sound();
            return true;
        }
    }

    app.sound_rng = scene.race.track_code.sound_rng;
    app.sound.race_events(&scene.race.sfx_events, host);
    if pausing {
        app.sound.pause();
    }

    // The menus fade the last picture out (`0x1d270`).
    if !scene.race.continue_race || scene.race.race_finished {
        app.race_outcome = Some(scene.outcome(false));
        app.end_race_sound();
        return true;
    }

    scene.render_into(&mut app.fb);
    if let Some(picture) = &scene.picture {
        app.shown_camera = picture.shown_camera;
    }
    false
}

/// Per-frame scene state for this stage, owned by [`HostApp`]. Holds the running [`Race`], the
/// device-independent [`RaceState`] seeding snapshot (map scale, start layout, compiled track
/// geometry), the frame clock, the [`Seams`] environment the sim drives, and — when the track
/// graphics loaded — the [`RenderState`] + GRFS [`Picture`] the rasteriser reads.
pub struct RaceScene {
    /// The running race (physics / CPU / track orchestration).
    pub race: Race,
    /// The seeded globals `build_course_track` produced (kept for the map scale / start layout
    /// / compiled position lines the renderer and future seams read).
    pub state: RaceState,
    /// Frame timing (`tick_count` advances once per displayed frame).
    pub clock: RaceClock,
    /// What the race asks of its surroundings.
    pub seams: HostSeams,
    /// The graphics; `None` when the track's picture is missing.
    pub picture: Option<RacePicture>,
    /// Displayed frames elapsed in this race.
    pub frames: u32,
    /// What the menus asked for.
    pub setup: RaceSetup,
    /// The parts that only some races have.
    pub extra: Extra,
    /// `paused` (`0x81635`).
    pub pause: PauseState,
    /// `0x81639`: ticks since the pause began. The PAUSE sign is up from the third on.
    pub pause_ticks: u32,
}

impl RaceScene {
    /// `handle_pause` (`0x19e3f`), one tick of it. `Some(true)` ends the race, `Some(false)` keeps it
    /// standing still.
    fn handle_pause<H: Host>(&mut self, app: &mut HostApp, host: &H) -> Option<bool> {
        if !self.race.can_pause() || self.setup.demo_frames.is_some() {
            return None;
        }
        let pressed = |code: u8| app.input.typed().iter().any(|k| k.scancode == code);
        match self.pause.update(pressed(KEY_ESC), pressed(KEY_F1)) {
            PauseAction::Quit => return Some(true),
            PauseAction::Resumed => {
                self.race.leave_pause();
                app.sound.resume(false, host);
                return None;
            }
            PauseAction::Paused => {
                // 0x10e6f: one more tick runs, with the box on top; it does not count.
                self.pause_ticks = 3;
                self.seams.queue.pause_box = true;
                self.race.race_frame = self.race.race_frame.wrapping_sub(1);
                return None;
            }
            PauseAction::None if !self.pause.paused => return None,
            PauseAction::None => {}
        }
        self.pause_ticks += 1;
        app.sound.pause_tick(self.pause_ticks);
        Some(false)
    }

    /// Build the scene from the host's assets, or `None` when the course cannot be loaded.
    pub fn build<H: Host>(host: &H, setup: RaceSetup) -> Option<RaceScene> {
        let RaceSetup { track: track_number, num_players, time_trial, against_cpu: head_to_head, laps, .. } = setup;
        let track = BuiltinTrack::load_over(host, track_number, setup.memory.clone())?;
        {
            let input = BuildCourseInput {
                num_players,
                time_trial,
                head_to_head,
                time_trial_laps: laps,
                track_number,
                course_length: 0,
            };
            let state = build_builtin_track(
                track.width,
                track.height,
                (track.start.x0, track.start.y0, track.start.x1, track.start.y1),
                &input,
            );
            // `race_setup` by the number of players: alone there are three computer cars, except in a
            // time trial and a bonus race.
            let active_count = match num_players {
                1 if time_trial || setup.bonus => 1usize,
                1 => 4,
                n => n.min(4) as usize,
            };
            let num_human = num_players as usize;
            let mut race = Race {
                // `[0x8166b]` num_players: humans only, not the computer cars.
                car_count: num_human as u16,
                against_cpu: head_to_head,
                active: [false; MAX_CARS],
                track: track_number,
                ..Race::default()
            };
            race.view = start_view(host, &track, track_number, setup.view);
            race.track_code = load_track_code(host, track_number).unwrap_or_default();
            if let Some(exe) = host.read("_MM2_.EXE") {
                race.positions = crate::sim::track_position::PositionTable::load(&exe, track_number);
                race.respawn_lines = crate::sim::respawn::load_respawn_lines(&exe, track_number).map(Into::into);
            }
            race.finish.early_win_times = load_early_win_times(host).unwrap_or_default();
            seed_race(&mut race, &state);
            race.time_trial = time_trial;
            race.team_mode = setup.team_mode;
            race.driver_names = setup.names;
            race.finish.level = setup.level;
            race.finish.early_win_allowed = setup.early_win_allowed;
            race.finish.wait_for_third = setup.wait_for_third;
            race.demo = setup.demo_frames.is_some();
            race.start_zoom = 1; // 0x13ee4
            race.finish.places = [0, 2, 4, 6]; // 0x2e78f
            // 0x18467: these two tracks start in the opposite direction.
            if matches!(track_number, 7 | 43) {
                race.cars.iter_mut().for_each(|c| c.progress = 0x4af);
            }
            for c in 0..MAX_CARS {
                race.active[c] = c < active_count;
            }
            // Humans keep the default `Driver::Human { input_slot: c }`; the active slots past
            // them are CPU opponents, taking the real `cpu_params` tuning + physics override
            // (`race_setup`'s single-player-vs-CPU copy).
            // In head-to-head car 2 counts as a player, but the computer drives it.
            for c in if head_to_head { 1 } else { num_human }..active_count {
                let op = setup.cpu_values[c - 1];
                race.cars[c].acceleration = op[0];
                race.cars[c].drag = op[1];
                race.cars[c].grip = op[2];
                race.cars[c].top_speed = op[3];
                race.cars[c].turn_delay = op[4] as u16;
                race.drivers[c] = Driver::Cpu { driver: CpuDriver::default(), params: CpuParams::from_words(op) };
            }
            if setup.demo_frames.is_some() {
                // `cpu_drive_p1` (`0x35490`) brakes and steers with the values of car 2.
                let params = CpuParams::from_words(setup.cpu_values[0]);
                race.drivers[0] = Driver::Cpu { driver: CpuDriver::default(), params };
            }
            // 0x35cad: car 3 drives the recorded run.
            race.active[2] |= time_trial && setup.ghost.is_some();
            let extra = Extra::new(&setup, &mut race, host);
            let shown = Setup { track: track_number, players: num_human as u16, time_trial, team_mode: setup.team_mode };
            let mut picture = RacePicture::load(host, &shown, &track.picture, (track.width, track.height), setup.view);
            if let (true, Some(picture)) = (setup.bonus, &mut picture) {
                picture.skip_zoom();
            }
            let mut seams = HostSeams::load(host, Some(track), track_number);
            seams.bonus = setup.bonus;
            if let Some([best_race, best_lap]) = setup.records {
                seams.queue.record = Record { laps, best_race, best_lap };
            }
            Some(RaceScene {
                race,
                state,
                clock: RaceClock::default(),
                seams,
                picture,
                frames: 0,
                setup,
                extra,
                pause: PauseState::default(),
                pause_ticks: 0,
            })
        }
    }

    /// A race on a course of the construction kit, as `build_course_track` (`0x2ddf4`) starts it.
    pub fn from_course<H: Host>(host: &H, course: &kit::Course, setup: RaceSetup) -> Option<RaceScene> {
        let header: &[u8] = &course.header;
        let read = |path: &str| host.read(&path.replace('\\', "/").to_ascii_uppercase());
        let surfaces = crate::fileio::collis::parse(&read(&course.collision)?).ok()?;
        let attributes = EditorCourse {
            name: header[..16].try_into().ok()?,
            weather: header[0x10],
            engine: u16::from_le_bytes([header[0x11], header[0x12]]),
            acceleration: header[0x13],
            grip: header[0x14],
            colours_surface: 0,
            colours_parallax: 0,
            grid: Grid::from_cells(course.squares().try_into().ok()?),
        };
        let input = BuildCourseInput {
            num_players: setup.num_players,
            time_trial: setup.time_trial,
            head_to_head: false,
            time_trial_laps: setup.laps,
            track_number: kit::TRACK,
            course_length: course.length,
        };
        let state = build_course_track(&attributes, &input);
        let side = kit::MAP_SIDE as u8;
        let start = crate::sim::track_table::StartGrid {
            x0: state.car_x[0] as u16,
            y0: state.car_y[0] as u16,
            x1: state.car_x[1] as u16,
            y1: state.car_y[2] as u16,
        };
        let mut track = BuiltinTrack {
            width: side,
            height: side,
            picture: course.picture.clone(),
            surface_bytes: course.surface.iter().flat_map(|w| w.to_le_bytes()).collect(),
            map_height: side as u16,
            surfaces,
            direction: None,
            small_scale: false,
            start,
            start_picture: Vec::new(),
            memory: setup.memory.clone(),
        };
        track.keep_map();
        let mut race = Race {
            car_count: setup.num_players,
            active: std::array::from_fn(|c| c < setup.num_players as usize),
            track: kit::TRACK,
            positions: Some(course.positions.clone()),
            respawn_lines: Some(course.restarts.clone().into()),
            start_zoom: 1, // 0x2dda9
            ..Race::default()
        };
        let camera = crate::sim::camera::Camera { x: state.camera_x, y: state.camera_y, ..Default::default() };
        let map = crate::sim::camera::CameraMap {
            map_width: 0,
            map_height: side as i16 * 32,
            view_width: setup.view.0 as i16,
            view_height: setup.view.1 as i16,
            small_scale: false,
            wrap: false,
            edge_x: false,
            edge_y: false,
        };
        race.view = Some((camera, map));
        race.finish.places = [0, 2, 4, 6]; // 0x2e78f
        race.track_code.weather = course.weather();
        race.finish.early_win_times = load_early_win_times(host).unwrap_or_default();
        seed_race(&mut race, &state);
        race.time_trial = setup.time_trial;
        race.team_mode = setup.team_mode;
        race.driver_names = setup.names;
        race.active[2] |= setup.time_trial && setup.ghost.is_some(); // 0x35cad
        let extra = Extra::new(&setup, &mut race, host);
        let shown = Setup { track: kit::TRACK, players: setup.num_players, time_trial: setup.time_trial, team_mode: setup.team_mode };
        let picture = RacePicture::for_course(host, &shown, course, setup.view);
        let mut seams = HostSeams::load(host, Some(track), kit::TRACK);
        if let Some([best_race, best_lap]) = setup.records {
            seams.queue.record = Record { laps: setup.laps, best_race, best_lap };
        }
        Some(RaceScene {
            race,
            state,
            clock: RaceClock::default(),
            seams,
            picture,
            frames: 0,
            setup,
            extra,
            pause: PauseState::default(),
            pause_ticks: 0,
        })
    }

    /// Compose this frame into `fb`; an empty one without the pictures of
    /// the track.
    pub fn render_into(&mut self, fb: &mut Framebuffer) {
        let queue = &mut self.seams.queue;
        match &mut self.picture {
            Some(picture) if picture.is_zooming() => {
                queue.panel(&self.race);
                picture.draw_zoom(queue, fb);
            }
            Some(picture) => {
                picture.draw(&self.race, queue, fb);
                if let (true, Some(track)) = (picture.is_zooming(), &mut self.seams.track) {
                    track.start_picture.clone_from(&picture.zoom_picture);
                }
                if let (true, Some(t)) = (std::mem::take(&mut self.seams.picture_changed), &self.seams.track) {
                    picture.set_tiles(&t.picture);
                }
            }
            None => fb.pixels.fill(BACKDROP),
        }
    }

}

/// What the race asks of the track and the player's files.
pub struct HostSeams {
    /// The map with its surfaces. Without it there are no walls.
    pub track: Option<BuiltinTrack>,
    /// First byte of each `speed_dither_table` entry, read from the player's `_MM2_.EXE`.
    pub dither: Option<[u8; 64]>,
    /// Angle tables, from the same file.
    pub math: Option<crate::sim::physics::MathTables>,
    /// Car outlines for collisions, from the same file.
    pub outlines: Option<crate::sim::surface::CarOutlines>,
    /// Whether this track keeps a lean when the steering is released.
    pub keeps_lean: bool,
    /// Whether cars bounce less when they land on this track.
    pub quarter_bounce: bool,
    /// The picture layer changed, so the renderer needs its copy refreshed.
    pub picture_changed: bool,
    /// The sprites of the current tick.
    pub queue: RaceQueue,
    /// A bonus race.
    pub bonus: bool,
}

impl HostSeams {
    /// Everything the race reads from the player's own `_MM2_.EXE`.
    fn load<H: Host>(host: &H, track: Option<BuiltinTrack>, track_number: u16) -> Self {
        const KEEPS_LEAN: usize = 0x86ba0;
        let exe = host.read("_MM2_.EXE");
        const BOUNCE: usize = 0x86b64;
        let flag = |table: usize| exe.as_ref()?.get(table + track_number as usize).copied();
        HostSeams {
            track,
            dither: load_speed_dither(host),
            math: load_math_tables(host),
            outlines: load_car_outlines(host),
            keeps_lean: flag(KEEPS_LEAN) != Some(0),
            quarter_bounce: flag(BOUNCE) == Some(0),
            picture_changed: false,
            bonus: false,
            queue: RaceQueue::new(race_picture::facings(host, track_number)),
        }
    }
}

/// A race without the menus, for tests and the comparison with the original.
pub fn quick_setup<H: Host>(host: &H, mode: Option<super::ModeChoice>, track: u16) -> RaceSetup {
    use super::ModeChoice::*;
    let values = load_cpu_values(host, mode, track);
    RaceSetup {
        track,
        num_players: match mode {
            Some(HeadToHead) => 2,
            Some(Tournament) | Some(PartyPlay) => 4,
            _ => 1,
        },
        time_trial: mode == Some(TimeTrial),
        against_cpu: mode == Some(HeadToHead),
        cpu_values: values.unwrap_or_else(|| [1, 2, 3].map(|c| cpu_opponent(c).copied().unwrap_or_default())),
        ..RaceSetup::default()
    }
}

/// The computer drivers' values for cars 2 to 4 (`cpu_params`, `0x816cf`) from the player's own
/// `_MM2_.EXE`: the race on this track in the super league table (`0x77dd2`, 16 races) or the
/// challenge table (`0x77eb2`, 25 races). The mode's own table is searched first. Head-to-head
/// takes the tracks of the challenge but has its own values, only for car 2 (`0x78010`).
fn load_cpu_values<H: Host>(host: &H, mode: Option<super::ModeChoice>, track_number: u16) -> Option<[[i16; 9]; 3]> {
    const LEAGUE: (usize, usize) = (0x88fd2, 16);
    const CHALLENGE: (usize, usize) = (0x890b2, 25);
    /// From a pointer as stored in the file to its place in the file.
    const POINTER_BASE: usize = 0x71200;
    let exe = host.read("_MM2_.EXE")?;
    let word = |at: usize| Some(i16::from_le_bytes([*exe.get(at)?, *exe.get(at + 1)?]));
    const HEAD_TO_HEAD: usize = 0x89210;
    let level = |(table, races): (usize, usize)| {
        (0..races).find(|r| word(table + r * 14) == Some(track_number as i16))
    };
    if mode == Some(super::ModeChoice::HeadToHead) {
        let mut cars = [[0; 9]; 3];
        for (n, value) in cars[0].iter_mut().enumerate() {
            *value = word(HEAD_TO_HEAD + level(CHALLENGE)? * 18 + n * 2)?;
        }
        return Some(cars);
    }
    let find = |(table, races): (usize, usize)| {
        let race = table + level((table, races))? * 14;
        let pointer = u32::from_le_bytes(exe.get(race + 10..race + 14)?.try_into().ok()?) as usize;
        let mut cars = [[0; 9]; 3];
        for (n, value) in cars.iter_mut().flatten().enumerate() {
            *value = word(pointer.checked_add(POINTER_BASE + n * 2)?)?;
        }
        Some(cars)
    };
    let league = mode == Some(super::ModeChoice::SuperLeague);
    let (first, second) = if league { (LEAGUE, CHALLENGE) } else { (CHALLENGE, LEAGUE) };
    find(first).or_else(|| find(second))
}

/// The start camera and map limits of a built-in track (`race_setup`: position `0x75d24`, wrap flag
/// `0x75acc`). The original leaves the map width at 0, so nothing wraps sideways.
fn start_view<H: Host>(
    host: &H,
    track: &BuiltinTrack,
    number: u16,
    size: (u16, u16),
) -> Option<(crate::sim::camera::Camera, crate::sim::camera::CameraMap)> {
    let exe = host.read("_MM2_.EXE")?;
    let at = 0x86f24 + number as usize * 4;
    let b = exe.get(at..at + 4)?;
    let wraps = *exe.get(0x86ccc + number as usize)? != 0;
    let cam = crate::sim::camera::Camera {
        x: i16::from_le_bytes([b[0], b[1]]),
        y: i16::from_le_bytes([b[2], b[3]]),
        ..Default::default()
    };
    let map = crate::sim::camera::CameraMap {
        map_width: 0,
        map_height: track.height as i16 * 32,
        view_width: size.0 as i16,
        view_height: size.1 as i16,
        small_scale: track.small_scale,
        wrap: false,
        edge_x: wraps,
        edge_y: wraps,
    };
    Some((cam, map))
}

/// The start values of a track's own variables (`track_vars_init_table`, `0x75e50`).
fn load_track_code<H: Host>(host: &H, track_number: u16) -> Option<crate::sim::track_code::TrackCode> {
    const TABLE: usize = 0x87050;
    const POINTER_BASE: usize = 0x71200;
    let exe = host.read("_MM2_.EXE")?;
    let at = TABLE + track_number as usize * 4;
    let pointer = u32::from_le_bytes(exe.get(at..at + 4)?.try_into().ok()?) as usize;
    use crate::sim::track_code::{group3, TrackCode};
    let mut code = if pointer == 0 {
        TrackCode::default()
    } else {
        let from = pointer.checked_add(POINTER_BASE)?;
        let words: Vec<u16> = exe.get(from..)?.chunks_exact(2).take(256).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        TrackCode::with_start_values(&words)
    };
    if track_number == 23 {
        for (tune, at) in code.mallet_tunes.iter_mut().zip(group3::MALLET_TUNES) {
            *tune = exe.get(at)?.to_vec();
        }
    }
    if track_number == 24 {
        code.record = group3::Record::from_bytes(exe.get(group3::RECORD_TABLES.0 + 0x11200..)?)?;
    }
    Some(code)
}

/// `early_win_times` (`0x7d1c0`), read from the player's own executable.
fn load_early_win_times<H: Host>(host: &H) -> Option<Vec<u8>> {
    let exe = host.read("_MM2_.EXE")?;
    Some(exe.get(0x8e3c0..0x8e3c0 + crate::sim::finish::EARLY_WIN_BYTES)?.to_vec())
}

/// Read the car outlines from the player's own executable.
fn load_car_outlines<H: Host>(host: &H) -> Option<crate::sim::surface::CarOutlines> {
    let exe = host.read("_MM2_.EXE")?;
    crate::sim::surface::CarOutlines::from_bytes(exe.get(0x8aaac..0x8acac)?, exe.get(0x8ad2c..0x8b29c)?)
}

/// Read the sine and arctangent tables from the player's own executable.
fn load_math_tables<H: Host>(host: &H) -> Option<crate::sim::physics::MathTables> {
    let exe = host.read("_MM2_.EXE")?;
    let (sine, arctan) = (0x85c80, 0x86290);
    crate::sim::physics::MathTables::from_bytes(exe.get(sine..sine + 1024)?, exe.get(arctan..arctan + 512)?)
}

/// Read the 64 dither bytes from the player's own executable. The table is recognised by shape:
/// entry `n` is 8 bytes with exactly `n` bits set. `None` if the file is missing or different.
fn load_speed_dither<H: Host>(host: &H) -> Option<[u8; 64]> {
    const TABLE: usize = 0x86490;
    let exe = host.read("_MM2_.EXE")?;
    let table = exe.get(TABLE..TABLE + 64 * 8)?;
    let mut out = [0; 64];
    for (n, entry) in table.chunks_exact(8).enumerate() {
        if entry.iter().map(|b| b.count_ones() as usize).sum::<usize>() != n {
            return None;
        }
        out[n] = entry[0];
    }
    Some(out)
}

impl MoveEnv for HostSeams {
    fn car_outlines(&self) -> Option<&crate::sim::surface::CarOutlines> {
        self.outlines.as_ref()
    }
    fn math_tables(&self) -> Option<&crate::sim::physics::MathTables> {
        self.math.as_ref()
    }
    fn keeps_lean(&self) -> bool {
        self.keeps_lean
    }
    fn speed_dither(&self, remainder: usize) -> u8 {
        match &self.dither {
            Some(t) => t[remainder & 0x3f],
            None => crate::sim::physics::remainder_dither(remainder as i32),
        }
    }

    fn has_surfaces(&self) -> bool {
        self.track.is_some()
    }
    fn slope_push(&self, _car: usize, car: &CarState) -> (i32, i32) {
        if self.track.is_some() {
            crate::sim::race::slope_push_for(car.surface, car.direction)
        } else {
            (0, 0)
        }
    }
    fn map_height(&self) -> i16 {
        self.track.as_ref().map_or(0, |t| t.height as i16 * 32)
    }
    fn map_width(&self) -> i16 {
        if self.queue.test_drive { self.map_height() } else { 0 }
    }
    fn quarter_bounce(&self) -> bool {
        self.quarter_bounce
    }

    /// Tile and surface code for the exact wall tests.
    fn wall_cell(&self, x: i16, y: i16) -> Option<(i8, u8)> {
        use crate::sim::car_update::CollisionMap;
        let t = self.track.as_ref()?;
        let tile = t.tile_code(x, y);
        Some((tile, crate::sim::surface_more::surface_cell_code(&t.surfaces, tile as u8, x, y)))
    }

    /// Single-pixel wall probe; the race itself uses [`MoveEnv::wall_cell`].
    fn wall_at(&self, _car: usize, x: i16, y: i16) -> Probe {
        match &self.track {
            Some(t) => wall_probe(t, x, y),
            None => Probe::Open,
        }
    }

    /// CPU racing-line direction from the loaded track's 1plmaps direction layer
    /// (`get_map_direction`). `None` (no direction map, as on courses of the kit) ⇒ 0,
    /// so CPU cars coast rather than steer.
    fn direction_at(&self, x: i16, y: i16) -> u8 {
        self.track.as_ref().map_or(0, |t| t.direction_at(x, y))
    }

    /// Surface code under a world pixel from the loaded built-in track's surface map
    /// (`get_surface_type`). No track loaded ⇒ `0xFF` normal floor, so the ported
    /// surface-effect body does nothing.
    fn surface_code_at(&self, x: i16, y: i16) -> u8 {
        match &self.track {
            Some(t) => t.surface_type(x, y),
            None => 0xFF,
        }
    }
}

impl Seams for HostSeams {
    fn show(&mut self, race: &Race, step: Show) {
        // `update_bonus_race` draws no more than this.
        let drawn = matches!(step, Show::EarlyWin | Show::Clock | Show::Messages | Show::Car(_) | Show::Skid { .. });
        if !self.bonus || drawn {
            self.queue.show(race, step);
        }
    }
    fn patch_map(&mut self, patches: &[crate::sim::track_code::MapPatch]) {
        use crate::sim::track_code::MapPatch;
        let Some(t) = &mut self.track else { return };
        for p in patches {
            match *p {
                MapPatch::Picture { offset, tile } => {
                    // The picture layer starts after the 4-byte map header; the surface layer follows
                    // it, and the walls behind the ball of track 18 are placed there.
                    let Some(cell) = (offset as usize).checked_sub(4).map(|o| o / 2) else { continue };
                    let layer = t.picture.len();
                    if let Some(t) = t.picture.get_mut(cell) {
                        *t = tile;
                        self.picture_changed = true;
                    } else if let Some(b) = t.surface_bytes.get_mut((cell - layer) * 2) {
                        *b = tile as u8; // 0x3a8a8
                    }
                }
                MapPatch::Surface { offset, value } => {
                    if let Some(b) = t.surface_bytes.get_mut(offset as usize..offset as usize + 2) {
                        b.copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
    }
}

/// Seed a runnable [`Race`] from the [`RaceState`] `build_course_track` produced, then arm the
/// start sequence. Copies the per-car position / handling arrays onto [`crate::sim::car::CarState`]
/// and takes the race RNG from the reseeded state. `reset_race_state` installs the 100-tick start
/// freeze (cars held, line closed) exactly as the original's race entry does.
fn seed_race(race: &mut Race, st: &RaceState) {
    for c in 0..MAX_CARS {
        let car = &mut race.cars[c];
        car.active = st.car_active[c];
        car.x = st.car_x[c];
        car.y = st.car_y[c];
        car.direction = st.car_direction[c];
        // Cars start in the reappear animation (0x42..0x48); `respawn_car` then turns each one to
        // the direction held in `car_progress` and lets it drive. Confirmed live on track 4.
        car.state = st.car_state[c];
        car.progress = st.car_progress[c];
        car.laps_left = st.car_laps_left[c];
        car.on_screen = st.car_on_screen[c];
        car.acceleration = st.car_acceleration[c] as i16;
        car.drag = st.car_drag[c] as i16;
        car.grip = st.car_grip[c] as i16;
        car.top_speed = st.car_top_speed[c] as i16;
        car.turn_delay = st.car_turn_delay[c];
        car.slippery_timer = st.car_slippery_timer[c];
    }
    race.rng = st.rng;
    race.time_trial = false;
    // reset_race_state (0x14975): start freeze = 0x64, line closed, round live, loop running.
    race.reset_race_state();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Assets, Audio, Controls, Framebuffer as Fb, Input, InputState, Storage, Video};
    use std::collections::HashMap;

    /// A scripted host backed by a path→bytes map, plus a held control byte for car 0.
    #[derive(Default)]
    struct MapHost {
        files: HashMap<String, Vec<u8>>,
        held: u8,
    }
    impl MapHost {
        fn put(&mut self, key: &str, bytes: Vec<u8>) {
            self.files.insert(key.to_string(), bytes);
        }
    }
    impl Video for MapHost {
        fn present(&mut self, _fb: &Fb) {}
    }
    impl Audio for MapHost {
        fn sample_rate(&self) -> u32 {
            22_050
        }
        fn submit(&mut self, _s: &[i16]) {}
    }
    impl Input for MapHost {
        fn poll(&mut self) -> InputState {
            let mut st = InputState::default();
            st.controls[0] = Controls { bits: self.held };
            st
        }
    }
    impl Storage for MapHost {
        fn load(&mut self, _k: &str) -> Option<Vec<u8>> {
            None
        }
        fn save(&mut self, _k: &str, _d: &[u8]) {}
    }
    impl Assets for MapHost {
        fn read(&self, p: &str) -> Option<Vec<u8>> {
            self.files.get(p).cloned()
        }
        fn exists(&self, p: &str) -> bool {
            self.files.contains_key(p)
        }
    }

    /// Track 0 with an empty 2 by 2 map.
    fn host_with_track() -> MapHost {
        let files = crate::sim::track_table::track(0).expect("track 0 exists");
        let mut wrd = vec![0, 2, 0, 2];
        wrd.resize(4 + 2 * 2 * 4, 0);
        let mut h = MapHost::default();
        h.put(files.wrd, wrd);
        h.put(files.collision, vec![0; crate::fileio::collis::SIZE]);
        h
    }

    /// Drive one boot so the host reaches a sensible state, then force `Stage::InGame`.
    fn in_game(host: &mut MapHost) -> HostApp {
        let mut app = HostApp::new();
        app.step_frame(host); // Boot → Intro
        app.stage = Stage::InGame;
        app
    }

    // ── no assets: the race ends headless with a cleared frame ───────────────────────────
    #[test]
    fn no_assets_ends_headless_and_clears_frame() {
        let mut host = MapHost::default();
        let mut app = in_game(&mut host);
        // Dirty the frame so a successful clear is observable.
        for p in app.fb.pixels.iter_mut() {
            *p = 0xAB;
        }
        let next = step(&mut app, &mut host);
        assert_eq!(next, Some(Stage::Menu), "no course ⇒ bounce to the menu");
        assert!(app.race_scene.is_none(), "no scene was stored");
        assert!(app.fb.pixels.iter().all(|&p| p == BACKDROP), "frame cleared");
    }

    // ── menu→race handoff: the chosen mode sets the car count / flags ────────────────────
    #[test]
    fn pending_mode_drives_player_count_and_flags() {
        use crate::host::ModeChoice;
        // Head-to-head ⇒ two cars, head_to_head set.
        let mut host = host_with_track();
        let mut app = in_game(&mut host);
        app.pending_mode = Some(ModeChoice::HeadToHead);
        step(&mut app, &mut host);
        let s = app.race_scene.as_ref().unwrap();
        assert_eq!(s.race.car_count, 2);
        assert_eq!(s.race.active, [true, true, false, false]);

        // Time-trial ⇒ one car.
        let mut host = host_with_track();
        let mut app = in_game(&mut host);
        app.pending_mode = Some(ModeChoice::TimeTrial);
        step(&mut app, &mut host);
        assert_eq!(app.race_scene.as_ref().unwrap().race.car_count, 1);

        // Tournament ⇒ four cars.
        let mut host = host_with_track();
        let mut app = in_game(&mut host);
        app.pending_mode = Some(ModeChoice::Tournament);
        step(&mut app, &mut host);
        assert_eq!(app.race_scene.as_ref().unwrap().race.car_count, 4);
    }

    #[test]
    fn builtin_track_loads_and_places_cars_on_start_grid() {
        use crate::sim::track_table;
        // A minimal 2×2-tile WRD + an all-open COLLIS, served at track 0's file names.
        let wrd = {
            let (w, h) = (2u8, 2u8);
            let mut b = vec![0u8; 4];
            b[1] = w;
            b[3] = h;
            let n = (w as usize) * (h as usize);
            for _ in 0..(2 * n) {
                b.push(0); // picture + surface layers, all tile 0
                b.push(0);
            }
            b
        };
        let collis = vec![0u8; crate::fileio::collis::SIZE];
        let tf = track_table::track(0).expect("track 0 exists");

        let mut host = MapHost::default();
        host.put(tf.wrd, wrd);
        host.put(tf.collision, collis);

        let mut app = in_game(&mut host);
        app.pending_track = 0;
        app.pending_mode = Some(crate::host::ModeChoice::TimeTrial);
        step(&mut app, &mut host);

        let s = app.race_scene.as_ref().expect("built-in scene");
        assert!(s.seams.track.is_some(), "built-in track loaded (not the course fallback)");
        // The table's start grid (track 0: x0,y0); a time trial starts 0x14 ahead of it.
        assert_eq!(s.state.car_x[0], tf.start.x0 as i16 + 0x14, "car 0 on start-grid X");
        assert_eq!(s.state.car_y[0], tf.start.y0 as i16, "car 0 on start-grid Y");
    }

    #[test]
    fn default_race_assigns_three_cpu_opponents_with_real_params() {
        use crate::sim::race::Driver;
        use crate::sim::track_table;
        use crate::sim::vehicle_table::CPU_OPPONENTS;
        let wrd = {
            let mut b = vec![0u8, 2, 0, 2];
            b.extend(std::iter::repeat(0u8).take(2 * (2 * 2) * 2));
            b
        };
        let tf = track_table::track(0).unwrap();
        let mut host = MapHost::default();
        host.put(tf.wrd, wrd);
        host.put(tf.collision, vec![0u8; crate::fileio::collis::SIZE]);

        let mut app = in_game(&mut host);
        app.pending_track = 0;
        app.pending_mode = None; // default single race ⇒ player + 3 CPU
        step(&mut app, &mut host);

        let s = app.race_scene.as_ref().unwrap();
        assert_eq!(s.race.active, [true, true, true, true], "4 cars active");
        assert!(
            matches!(s.race.drivers[0], Driver::Human { input_slot: 0 }),
            "car 0 is the human player"
        );
        for (c, opp) in [1usize, 2, 3].iter().zip(CPU_OPPONENTS.iter()) {
            match &s.race.drivers[*c] {
                Driver::Cpu { params, .. } => {
                    assert_eq!(params.brake_from, opp[5], "car {c} CPU brake_from");
                    assert_eq!(params.steering, opp[8], "car {c} CPU steering");
                }
                _ => panic!("car {c} should be a CPU opponent"),
            }
            assert_eq!(s.race.cars[*c].acceleration, opp[0], "car {c} accel override");
            assert_eq!(s.race.cars[*c].top_speed, opp[3], "car {c} top_speed override");
        }
    }

    /// Track 0 without `_MM2_.EXE`: a 2x2 map and a picture, so there is a floor but no sprites.
    fn small_track() -> (MapHost, HostApp) {
        let tf = crate::sim::track_table::track(0).unwrap();
        let mut host = MapHost::default();
        let mut wrd = vec![0u8, 2, 0, 2];
        wrd.extend([0u8; 16]);
        host.put(tf.wrd, wrd);
        host.put(tf.collision, vec![0u8; crate::fileio::collis::SIZE]);
        host.put(tf.graphics, synth_pcx());
        let mut app = in_game(&mut host);
        app.pending_track = 0;
        app.pending_mode = Some(crate::host::ModeChoice::TimeTrial);
        step(&mut app, &mut host);
        (host, app)
    }

    #[test]
    fn a_pause_costs_one_tick_that_does_not_count() {
        let (mut host, mut app) = small_track();
        let race = |app: &HostApp| app.race_scene.as_ref().unwrap().race.clone();
        for _ in 0..60 {
            step(&mut app, &mut host);
        }
        let before = race(&app);
        let press = |app: &mut HostApp, host: &mut MapHost, scancode| {
            app.input.key_count = 0;
            app.input.push_key(scancode, 0);
            let next = step(app, host);
            app.input.key_count = 0;
            next
        };
        press(&mut app, &mut host, 0x3b);
        let paused = race(&app);
        assert_eq!((paused.race_frame, paused.start_freeze), (before.race_frame, before.start_freeze - 1));
        let shown = app.fb.pixels.clone();
        for _ in 0..10 {
            step(&mut app, &mut host);
        }
        assert_eq!(race(&app).start_freeze, paused.start_freeze);
        assert_eq!(app.fb.pixels, shown);
        press(&mut app, &mut host, 0x3b);
        assert_eq!(race(&app).race_frame, before.race_frame + 2);
        // Escape twice ends the race.
        assert_eq!(press(&mut app, &mut host, 0x01), None);
        assert_eq!(press(&mut app, &mut host, 0x01), Some(Stage::Menu));
        assert!(app.race_outcome.as_ref().is_some_and(|o| o.escaped));
        assert!(app.race_scene.is_none());
    }

    #[test]
    fn host_seams_direction_at_reads_the_loaded_track_direction_map() {
        use crate::sim::race::MoveEnv;
        use crate::sim::track_table;
        // A 2×2 WRD + all-open COLLIS (as before) plus a 2×2 direction map whose cell (0,0)
        // holds direction code 8.
        let wrd = {
            // 2×2 tiles: header + 4 picture words + 4 surface words = 4 + 16 bytes.
            let mut b = vec![0u8, 2, 0, 2];
            b.extend(std::iter::repeat(0u8).take(2 * (2 * 2) * 2));
            b
        };
        let collis = vec![0u8; crate::fileio::collis::SIZE];
        let dir = {
            let mut b = vec![0u8, 2, 0, 2]; // w=2,h=2
            b.extend_from_slice(&[0, 0, 0, 0]); // picture_low layer
            b.extend_from_slice(&[8, 0, 0, 0]); // direction layer: idx0 = 8
            b
        };
        let tf = track_table::track(0).expect("track 0");

        let mut host = MapHost::default();
        host.put(tf.wrd, wrd);
        host.put(tf.collision, collis);
        host.put(tf.direction.expect("track 0 has a direction map"), dir);

        let track = BuiltinTrack::load(&host, 0).expect("built-in track with direction map");
        assert!(track.direction.is_some(), "direction map decoded");
        let seams = HostSeams { track: Some(track), dither: None, math: None, outlines: None, keeps_lean: true, quarter_bounce: false, picture_changed: false, queue: Default::default(), bonus: false };
        // World (0,0) → cell (0,0) → direction code 8; an out-of-map probe → 0.
        assert_eq!(MoveEnv::direction_at(&seams, 0, 0), 8);
        assert_eq!(MoveEnv::direction_at(&seams, 20000, 20000), 0);
        // No track ⇒ no direction.
        assert_eq!(MoveEnv::direction_at(&HostSeams { track: None, dither: None, math: None, outlines: None, keeps_lean: true, quarter_bounce: false, picture_changed: false, queue: Default::default(), bonus: false }, 0, 0), 0);
    }

    /// A minimal valid 1×1 8-bit PCX (so `pcx::parse` succeeds); its pixels are unused here
    /// because the synthetic GRFS is smaller than any index the 1×1 map requests (out-of-range
    /// GRFS reads fall back to colour 0, which shows the tile pattern).
    fn synth_pcx() -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[0] = 0x0A; // id
        b[1] = 5; // version
        b[2] = 1; // RLE
        b[3] = 8; // bpp
        b[4..6].copy_from_slice(&0u16.to_le_bytes()); // x0
        b[6..8].copy_from_slice(&0u16.to_le_bytes()); // y0
        b[8..10].copy_from_slice(&0u16.to_le_bytes()); // x1 (w=1)
        b[10..12].copy_from_slice(&0u16.to_le_bytes()); // y1 (h=1)
        b[66..68].copy_from_slice(&1u16.to_le_bytes()); // bytes per line
        b.push(5); // one literal pixel
        b.push(0x0C); // palette marker
        b.extend(std::iter::repeat(0u8).take(768)); // trailing palette
        b
    }
}
