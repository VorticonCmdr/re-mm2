//! The construction kit in the host: runs [`crate::kit`] one frame at a time, answers its questions
//! from the player's files and saves, and runs its races.

use super::race::{self, RaceScene};
use super::{Host, HostApp, Stage, SCREEN};
use crate::fileio::pcx;
use crate::front::RaceSetup;
use crate::kit::course::{is_legal, unpack, walk_route, Route, BLOCK_BYTES, HEADER, WEATHER};
use crate::kit::courses::{GAME_BLOCKS, ICY_BLOCKS};
use crate::kit::race::Course;
use crate::kit::screen::Exe;
use crate::kit::{Ask, Reply, Runner, Settings, Start};
use crate::platform::Framebuffer;

/// The part of the kit that is open: the editor or the choice of a course.
pub struct EditorScene {
    kit: Runner,
    /// The race that the kit waits for.
    race: Option<Box<RaceScene>>,
    /// The race is on: the song before it is over.
    started: bool,
    /// The race is over and its last picture fades out.
    leaving: bool,
}

impl EditorScene {
    pub fn new<H: Host>(host: &H, start: Start) -> EditorScene {
        let exe = host.read("_MM2_.EXE").unwrap_or_default();
        EditorScene { kit: Runner::new(exe, start), race: None, started: false, leaving: false }
    }

    /// The answer of [`Start::Choose`]: place in the list, number and name of a course.
    pub fn chosen(&self) -> Option<(u16, [u8; 3], [u8; 16])> {
        self.kit.shared.borrow().chosen
    }

    /// The race that is on.
    pub fn race(&self) -> Option<&RaceScene> {
        self.race.as_deref()
    }
}

/// The numbers of all courses in a folder, in order. The player's own files are in `saves`; the
/// ones that came with the game or the CD are only read.
fn list_courses<H: Host>(host: &mut H, drive: Option<u8>) -> Vec<[u8; 3]> {
    let prefix = folder(drive);
    let mut own = [false; 1000];
    for key in host.list(&prefix) {
        let name = key.get(prefix.len()..).unwrap_or("").to_ascii_uppercase();
        let digits = name.strip_prefix("COURS").and_then(|n| n.strip_suffix(".DAT"));
        if let Some(number) = digits.filter(|d| d.len() == 3).and_then(|d| d.parse::<usize>().ok()) {
            own[number] = true;
        }
    }
    let assets = asset_folder(drive);
    (0..1000)
        .map(|n| [b'0' + (n / 100) as u8, b'0' + (n / 10 % 10) as u8, b'0' + (n % 10) as u8])
        .zip(own)
        .filter(|&(number, own)| {
            if own {
                // An empty save marks a deleted course of the game.
                host.load(&course_file(&prefix, number)).is_some_and(|b| !b.is_empty())
            } else {
                assets.is_some_and(|a| host.exists(&course_file(a, number)))
            }
        })
        .map(|(number, _)| number)
        .collect()
}

/// Folder of the saves: `CONSTRUC/`, or `A:/MM2CDAT/` of a drive.
fn folder(drive: Option<u8>) -> String {
    match drive {
        None => "CONSTRUC/".into(),
        Some(d) => format!("{}:/MM2CDAT/", d as char),
    }
}

/// The same among the files of the game. The CD is drive D.
fn asset_folder(drive: Option<u8>) -> Option<&'static str> {
    match drive {
        None => Some("CONSTRUC/"),
        Some(b'D') => Some("MM2CDAT/"),
        Some(_) => None,
    }
}

fn course_file(folder: &str, number: [u8; 3]) -> String {
    format!("{folder}COURS{}.DAT", number.map(char::from).iter().collect::<String>())
}

fn load_course<H: Host>(host: &mut H, drive: Option<u8>, number: [u8; 3]) -> Option<Vec<u8>> {
    if let Some(bytes) = host.load(&course_file(&folder(drive), number)) {
        return Some(bytes).filter(|b| !b.is_empty());
    }
    host.read(&course_file(asset_folder(drive)?, number))
}

/// Whether there is a course to choose.
pub(super) fn has_courses<H: Host>(host: &mut H) -> bool {
    !list_courses(host, None).is_empty()
}

/// Course `COURSnnn.DAT` ready to race on (`race_custom_course`, `0x2dccf`). `None` without a legal
/// road.
pub fn course_for_race<H: Host>(host: &mut H, number: u16) -> Option<Course> {
    let number = [number / 100, number / 10 % 10, number % 10].map(|d| b'0' + d as u8);
    let file = load_course(host, None, number)?;
    let (header, packed) = file.split_at_checked(HEADER)?;
    let Route::Loop(length) = walk_route(header).route else { return None };
    if !is_legal(length) {
        return None;
    }
    let exe = Exe(host.read("_MM2_.EXE")?);
    let blocks = exe.name(if header[WEATHER] == 1 { ICY_BLOCKS } else { GAME_BLOCKS });
    let blocks = pcx::parse(&host.read(&blocks.replace('\\', "/").to_ascii_uppercase())?).ok()?;
    let mut pixels = vec![0; BLOCK_BYTES];
    let n = blocks.pixels.len().min(BLOCK_BYTES);
    pixels[..n].copy_from_slice(&blocks.pixels[..n]);
    unpack(packed, &mut pixels);
    Some(Course::build(&exe, header, length, pixels, &blocks.palette))
}

fn delete_course<H: Host>(host: &mut H, number: [u8; 3]) -> bool {
    let key = course_file("CONSTRUC/", number);
    let saved = host.load(&key).is_some_and(|b| !b.is_empty());
    let shipped = host.exists(&key);
    if shipped {
        host.save(&key, &[]);
    } else if saved {
        return host.delete(&key);
    }
    saved || shipped
}

/// `delete_course_ghosts` (`0x26d28`) and `clear_course_records` (`0x26d7c`).
fn forget_times<H: Host>(host: &mut H, number: [u8; 3]) {
    const EMPTY: [u8; 6] = [0x97, 0x3a, 0xec, 0xbd, 0xf7, 0xde];
    let digits: String = number.map(char::from).iter().collect();
    host.delete(&format!("SHADOWS/COURS{digits}.SHL"));
    host.delete(&format!("SHADOWS/COURS{digits}.SHR"));
    let Some(mut records) = host.load("conrecs").or_else(|| host.read("PRESENT/CONRECS.DAT")) else { return };
    let at = digits.parse::<usize>().unwrap_or(0) * 12;
    if let Some(entry) = records.get_mut(at..at + 12) {
        entry[..6].copy_from_slice(&EMPTY);
        entry[6..].copy_from_slice(&EMPTY);
        host.save("conrecs", &records);
    }
}

/// Place of the key sets for 1 to 4 players in the saved game (`0x98a10`).
const CONTROL_SETS: usize = 0x400;

fn saved_game<H: Host>(host: &mut H) -> Option<Vec<u8>> {
    let saved = host.load("nvrfile").or_else(|| host.read("PRESENT/NVRFILE.DAT"))?;
    Some(saved).filter(|b| b.len() >= CONTROL_SETS + 8)
}

fn control_sets<H: Host>(host: &mut H) -> [u16; 4] {
    let Some(saved) = saved_game(host) else { return [0; 4] };
    std::array::from_fn(|n| u16::from_le_bytes([saved[CONTROL_SETS + n * 2], saved[CONTROL_SETS + n * 2 + 1]]))
}

/// The size of the race picture that the player chose (`0x98a18`, `0x98a1a`).
fn view_size<H: Host>(host: &mut H) -> (u16, u16) {
    let word = |saved: &[u8], n| Some(u16::from_le_bytes([*saved.get(CONTROL_SETS + n)?, *saved.get(CONTROL_SETS + n + 1)?]));
    saved_game(host)
        .and_then(|saved| Some((word(&saved, 8)?, word(&saved, 10)?)))
        .filter(|&(w, h)| (224..=SCREEN.0).contains(&w) && (156..=SCREEN.1).contains(&h))
        .unwrap_or(SCREEN)
}

fn answer<H: Host>(app: &mut HostApp, host: &mut H, scene: &mut EditorScene, ask: Ask) -> Option<Reply> {
    Some(match ask {
        Ask::Asset(path) => Reply::Bytes(host.read(&path.replace('\\', "/").to_ascii_uppercase())),
        Ask::Courses(drive) => Reply::Courses(list_courses(host, drive)),
        Ask::Load(drive, number) => Reply::Bytes(load_course(host, drive, number)),
        Ask::Save(drive, number, bytes) => {
            let key = course_file(&folder(drive), number);
            // The CD cannot be written.
            let writable = drive != Some(b'D');
            if writable {
                host.save(&key, &bytes);
            }
            Reply::Done(writable && host.load(&key).as_deref() == Some(&bytes[..]))
        }
        Ask::Delete(number) => Reply::Done(delete_course(host, number)),
        Ask::ForgetTimes(number) => {
            forget_times(host, number);
            Reply::Done(true)
        }
        // A folder always answers; without courses the kit says so itself.
        Ask::DriveError(_) => Reply::Error(0xffff),
        Ask::Settings => {
            let (width, height) = view_size(host);
            Reply::Settings(Settings { width, height, one_player_keys: control_sets(host)[0] })
        }
        Ask::KeepControls(keys) => {
            if let Some(mut saved) = saved_game(host) {
                saved[CONTROL_SETS..CONTROL_SETS + 2].copy_from_slice(&keys.to_le_bytes());
                host.save("nvrfile", &saved);
            }
            Reply::Done(true)
        }
        Ask::Race(course) => {
            let view = view_size(host);
            app.fb.resize(view.0, view.1);
            let setup = RaceSetup {
                time_trial: true,
                view,
                control_sets: control_sets(host),
                ..RaceSetup::default()
            };
            match RaceScene::from_course(host, &course, setup) {
                Some(mut race) => {
                    race.seams.queue.test_drive = true;
                    race.race.track_code.sound_rng = app.sound_rng;
                    if let Some((_, map)) = &mut race.race.view {
                        map.map_width = map.map_height; // 0x2d49e
                    }
                    if let Some(picture) = &mut race.picture {
                        picture.shown_camera = app.shown_camera;
                    }
                    (scene.race, scene.started) = (Some(Box::new(race)), false);
                }
                None => return Some(Reply::Done(false)),
            }
            return None;
        }
        Ask::Leave => return None,
    })
}

/// Advance the kit one frame. Returns `Some(Stage::Menu)` when it has ended.
pub fn step<H: Host>(app: &mut HostApp, host: &mut H) -> Option<Stage> {
    let mut scene = app.editor_scene.take()?;
    let next = step_scene(app, host, &mut scene);
    if next.is_none() {
        app.editor_scene = Some(scene);
        return None;
    }
    // The menus fade the last picture out.
    let fb = Framebuffer::new(SCREEN.0, SCREEN.1);
    let fb = std::mem::replace(&mut app.fb, fb);
    if let Some(front) = &app.front {
        let number = |n: [u8; 3]| n.iter().fold(0, |sum, d| sum * 10 + (d - b'0') as u16);
        front.kit_done(scene.chosen().map(|(at, n, name)| (at, number(n), name.to_vec())), fb);
    }
    next
}

fn step_scene<H: Host>(app: &mut HostApp, host: &mut H, scene: &mut EditorScene) -> Option<Stage> {
    if let Some(mut race) = scene.race.take() {
        if !scene.started {
            // 0x2dd85: the race waits for the end of the short song.
            if !app.sound.get_ready_done() {
                scene.race = Some(race);
                return None;
            }
            scene.started = true;
            app.start_race_sound(&mut race.race, host, false, false);
        }
        if !scene.leaving {
            scene.leaving = race::step_scene(app, host, &mut race);
            app.race_outcome = None;
        }
        // 0x1d270
        if !scene.leaving || race.picture.as_mut().is_some_and(|picture| picture.fade_out(&mut app.fb)) {
            scene.race = Some(race);
            return None;
        }
        scene.leaving = false;
        scene.kit.shared.borrow_mut().reply = Some(Reply::Done(true));
    }
    scene.kit.shared.borrow_mut().input = app.input;
    while let Some(ask) = scene.kit.step() {
        let camera = scene.kit.shared.borrow_mut().shown_camera.take();
        app.shown_camera = camera.unwrap_or(app.shown_camera);
        if matches!(ask, Ask::Leave) {
            return Some(Stage::Menu);
        }
        let reply = answer(app, host, scene, ask)?;
        scene.kit.shared.borrow_mut().reply = Some(reply);
    }
    let (sounds, music) = {
        let mut out = scene.kit.shared.borrow_mut();
        app.fb.resize(out.width, out.height);
        app.fb.pixels.copy_from_slice(&out.pixels);
        app.fb.palette = out.palette;
        (std::mem::take(&mut out.sounds), out.music.take())
    };
    if let Some(id) = music {
        app.sound.play_music(id, host);
    }
    for id in sounds {
        app.sound.play_sfx(id);
    }
    None
}
