//! Plays the game with nothing but the keyboard, on the user's real files (`MM2_GAME_DIR`, see
//! `real_files.rs`): through the menus into a challenge, and on after each race.

use mm2_core::front::{RaceOutcome, RaceSetup};
use mm2_core::host::ModeChoice;
use mm2_core::host::race::quick_setup;
use mm2_core::host::{HostApp, Stage};
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};
use mm2_core::sim::cpu::{CpuDriver, CpuParams};
use mm2_core::sim::race::MoveEnv;
use std::collections::HashMap;
use std::path::PathBuf;

struct Player {
    game: PathBuf,
    saves: HashMap<String, Vec<u8>>,
    input: InputState,
}

impl Player {
    fn find(&self, path: &str) -> Option<PathBuf> {
        path.split('/').try_fold(self.game.clone(), |at, part| {
            let mut entries = std::fs::read_dir(at).ok()?.flatten();
            entries.find(|e| e.file_name().eq_ignore_ascii_case(part)).map(|e| e.path())
        })
    }

    fn press(&mut self, keys: &[u8]) {
        self.input = InputState { has_keyboard: true, ..InputState::default() };
        keys.iter().for_each(|&k| self.input.set_key(k, true));
    }
}

impl Video for Player {
    fn present(&mut self, _: &Framebuffer) {}
}
impl Audio for Player {
    fn sample_rate(&self) -> u32 {
        15_873
    }
    fn submit(&mut self, _: &[i16]) {}
}
impl Input for Player {
    fn poll(&mut self) -> InputState {
        self.input
    }
}
impl Storage for Player {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        self.saves.get(key).cloned()
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        self.saves.insert(key.to_string(), data.to_vec());
    }
}
impl Assets for Player {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.find(path)?).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.find(path).is_some()
    }
}

/// The keys the computer would press in the place of car 1: O, P, Q and A.
fn drive(app: &HostApp, pilot: &mut CpuDriver, params: &CpuParams) -> Vec<u8> {
    let Some(scene) = &app.race_scene else { return vec![] };
    let race = &scene.race;
    let src = |x: i16, y: i16| scene.seams.direction_at(x, y);
    let bits = pilot.drive(&race.cars[0], params, race.track, false, race.start_freeze != 0, &src).bits;
    [(0x04, 0x18), (0x08, 0x19), (0x10, 0x10), (0x40, 0x1e)].iter().filter(|(b, _)| bits & b != 0).map(|k| k.1).collect()
}

const Q: u8 = 0x10;
const ENTER: u8 = 0x1c;
const DOWN: u8 = 0xb0;
const A: u8 = 0x1e;
const C: u8 = 0x2e;
const E: u8 = 0x12;

#[test]
fn a_challenge_is_played_from_the_menu_with_the_keyboard() {
    let Some(mut player) = player() else { return };
    let mut app = HostApp::new();
    // Frames to wait, then the key; Enter every 100 frames after that.
    let mut script = vec![(300, ENTER), (100, ENTER), (100, ENTER), (100, ENTER), (100, DOWN), (100, ENTER), (100, ENTER), (100, A), (30, C), (30, E)].into_iter();
    let (mut wait, mut key) = (700, Q);
    let mut races = Vec::new();
    let mut in_race = false;
    let mut pilot = CpuDriver::default();
    let params = CpuParams::from_words([0x7fff; 9]);
    for frame in 0..60_000u32 {
        if app.stage == Stage::InGame {
            let keys = drive(&app, &mut pilot, &params);
            player.press(&keys);
            in_race = true;
        } else {
            wait -= 1;
            player.press(if wait < 4 { std::slice::from_ref(&key) } else { &[] });
            if wait == 3 {
                let ascii = match key {
                    ENTER => b'\r',
                    A => b'a',
                    C => b'c',
                    E => b'e',
                    _ => 0,
                };
                player.input.push_key(key, ascii);
            }
            if wait == 0 {
                (wait, key) = script.next().unwrap_or((100, ENTER));
            }
        }
        app.step_frame(&mut player);
        if in_race && app.stage != Stage::InGame {
            in_race = false;
            wait = 100;
            let outcome = app.race_outcome.as_ref().expect("a race leaves a result");
            eprintln!("frame {frame}: order {:?} time {:?}", outcome.order, outcome.race_time);
            assert!(!outcome.escaped);
            races.push(outcome.order);
        } else if app.stage == Stage::InGame && app.race_scene.as_ref().is_some_and(|s| s.frames == 1) {
            let s = &app.race_scene.as_ref().unwrap().setup;
            eprintln!("frame {frame}: track {} players {} drivers {:?} level {}", s.track, s.num_players, s.drivers, s.level);
        }
        if races.len() == 4 {
            break;
        }
    }
    assert_eq!(races.len(), 4, "the challenge goes on after each race");
    assert!(races.iter().all(|order| order[0] != 0 || order.contains(&1)));
}

fn player() -> Option<Player> {
    let game = std::env::var_os("MM2_GAME_DIR")?;
    Some(Player { game: game.into(), saves: HashMap::new(), input: InputState::default() })
}

/// One race alone, driven by the pilot, at most this many frames.
fn race(player: &mut Player, setup: RaceSetup, pilots: bool, frames: u32) -> Option<(u32, RaceOutcome)> {
    let mut app = HostApp::new();
    app.step_frame(player);
    app.pending_race = Some(Box::new(setup));
    app.stage = Stage::InGame;
    let mut pilot = CpuDriver::default();
    let params = CpuParams::from_words([0x7fff; 9]);
    for frame in 0..frames {
        let keys = if pilots { drive(&app, &mut pilot, &params) } else { vec![] };
        player.press(&keys);
        app.step_frame(player);
        if let Some(scene) = app.race_scene.as_ref().filter(|s| s.setup.ghost.is_some()) {
            let [player, _, ghost, _] = &scene.race.cars;
            assert_eq!((player.x, player.y), (ghost.x, ghost.y), "frame {frame}: the same keys give the same run");
        }
        if let Some(outcome) = app.race_outcome.take() {
            return Some((frame, outcome));
        }
    }
    None
}

#[test]
fn a_bonus_race_ends_when_the_time_is_up() {
    let Some(mut player) = player() else { return };
    let setup = RaceSetup { track: 55, bonus: true, ..quick_setup(&player, None, 55) };
    let (frames, outcome) = race(&mut player, setup, false, 5000).expect("it ends");
    eprintln!("bonus race: {frames} frames, clock {:?}", outcome.race_time);
    assert!(!outcome.bonus_won && !outcome.escaped);
    assert_eq!(outcome.race_time[..3], [0, 0, 0]);
    assert!((200 + 1800..200 + 1800 + 260).contains(&frames));
}

#[test]
fn a_time_trial_is_recorded_and_driven_again_by_the_ghost() {
    let Some(mut player) = player() else { return };
    let trial = quick_setup(&player, Some(ModeChoice::TimeTrial), 1);
    let setup = |ghost| RaceSetup { laps: 1, ghost, ..trial.clone() };
    let first = setup(None);
    let (frames, outcome) = race(&mut player, first, true, 9000).expect("it ends");
    eprintln!("time trial: {frames} frames, time {:?} best lap {:?}", outcome.race_time, outcome.best_lap);
    let recording = outcome.recording.expect("a time trial is recorded");
    assert!(recording[0] != 0xff);
    let again = setup(Some(recording));
    let (_, outcome) = race(&mut player, again, true, 9000).expect("it ends");
    eprintln!("with the ghost: {:?} {:?}", outcome.race_time, outcome.order);
}

#[test]
fn a_demo_starts_when_nobody_plays() {
    let Some(mut player) = player() else { return };
    let mut app = HostApp::new();
    let mut demos = 0;
    let mut before = Stage::Boot;
    for frame in 0..14_000u32 {
        player.press(if (700..704).contains(&frame) { &[Q] } else if (1000..1004).contains(&frame) { &[ENTER] } else { &[] });
        app.step_frame(&mut player);
        if app.stage == Stage::InGame && before != Stage::InGame {
            demos += 1;
            assert!(app.race_scene.as_ref().unwrap().setup.demo_frames.is_some());
        }
        before = app.stage;
    }
    eprintln!("{demos} demos");
    assert!(demos > 1);
}
