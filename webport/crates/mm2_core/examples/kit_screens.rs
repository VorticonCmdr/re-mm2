//! Drive the construction kit from a script and keep its pictures, for `tools/parity/kit/screens.py`.
//! `kit_screens GAME_DIR SAVE_DIR OUT_DIR COMMAND...` with the commands
//! `key SCAN[/ASCII][*FRAMES]`, `hold SCAN*FRAMES`, `mouse DX,DY`, `button l|r`, `wait FRAMES`,
//! `shot NAME[*FRAMES]`, `match NAME[*FRAMES]` (against `OUT_DIR/../orig/NAME.ppm`),
//! `race COURSE|editor|menu,PLAYERS,single|trial|teams,CONTROLS[,NAME=TICK]...` (control bytes for each tick, pictures as
//! in `match`), one argument each (`key:1c/0d`).

use mm2_core::host::race::RaceScene;
use mm2_core::front::{Options, RaceSetup, Runner};
use mm2_core::host::{HostApp, Stage};
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Mouse, Storage, Video};
use std::path::PathBuf;

struct Files {
    game: PathBuf,
    saves: PathBuf,
    input: InputState,
}
impl Files {
    fn save_path(&self, key: &str) -> PathBuf {
        self.saves.join(key.replace([':', '/'], "_"))
    }
}
impl Assets for Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        // The CD is a folder next to the game here.
        let cd = std::env::var_os("MM2_COURSES").map(PathBuf::from);
        let on_cd = path.strip_prefix("MM2CDAT/").and_then(|file| Some(cd?.join(file)));
        std::fs::read(on_cd.unwrap_or_else(|| self.game.join(path))).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}
impl Video for Files {
    fn present(&mut self, _: &Framebuffer) {}
}
impl Audio for Files {
    fn sample_rate(&self) -> u32 {
        22_050
    }
    fn submit(&mut self, _: &[i16]) {}
}
impl Input for Files {
    fn poll(&mut self) -> InputState {
        self.input
    }
}
impl Storage for Files {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.save_path(key)).ok()
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        std::fs::write(self.save_path(key), data).unwrap();
    }
    fn list(&mut self, prefix: &str) -> Vec<String> {
        let start = prefix.replace([':', '/'], "_");
        let files = std::fs::read_dir(&self.saves).unwrap().flatten();
        files.filter_map(|f| Some(prefix.to_string() + f.file_name().to_str()?.strip_prefix(&start)?)).collect()
    }
    fn delete(&mut self, key: &str) -> bool {
        std::fs::remove_file(self.save_path(key)).is_ok()
    }
}

/// The keys of one player alone, of player 1 of two and of player 2.
fn press(input: &mut InputState, set: usize, bits: u8) {
    let keys = [[0x10, 0x1e, 0x18, 0x19], [0x2a, 0x1d, 0x2c, 0x2d], [0x18, 0x26, 0x1a, 0x1b]];
    for (key, bit) in keys[set].into_iter().zip([0x10, 0x40, 4, 8]) {
        input.set_key(key, bits & bit != 0);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut host = Files { game: args[0].clone().into(), saves: args[1].clone().into(), input: InputState::default() };
    let out = PathBuf::from(&args[2]);
    host.input.has_keyboard = true;
    let mut app = HostApp::new();
    app.step_frame(&mut host);
    app.front = Some(Box::new(Runner::new(Options { skip_videos: true, ..Options::default() })));
    let hex = |s: &str| u8::from_str_radix(s, 16).unwrap();
    for command in &args[3..] {
        let (name, rest) = command.split_once(':').unwrap();
        let (what, frames) = rest.split_once('*').map_or((rest, None), |(a, b)| (a, Some(b.parse::<u32>().unwrap())));
        let mut run = |host: &mut Files, frames: u32| {
            for _ in 0..frames {
                app.step_frame(host);
                host.input.key_count = 0;
                (host.input.mouse.dx, host.input.mouse.dy) = (0, 0);
            }
        };
        match name {
            "key" => {
                let (scan, ascii) = what.split_once('/').unwrap_or((what, "0"));
                host.input.push_key(hex(scan), hex(ascii));
                host.input.set_key(hex(scan), true);
                run(&mut host, frames.unwrap_or(5));
                host.input.set_key(hex(scan), false);
                run(&mut host, 25);
            }
            "mouse" => {
                let (x, y) = what.split_once(',').unwrap();
                host.input.mouse = Mouse { dx: x.parse().unwrap(), dy: y.parse().unwrap(), ..host.input.mouse };
                run(&mut host, frames.unwrap_or(1));
            }
            "button" => {
                let button = |mouse: &mut Mouse, down| if what == "l" { mouse.left = down } else { mouse.right = down };
                button(&mut host.input.mouse, true);
                run(&mut host, frames.unwrap_or(5));
                button(&mut host.input.mouse, false);
                run(&mut host, 10);
            }
            "wait" => run(&mut host, what.parse().unwrap()),
            "shot" => {
                let mut frames_out = Vec::new();
                for _ in 0..frames.unwrap_or(1) {
                    app.step_frame(&mut host);
                    let fb = app.framebuffer();
                    if frames_out.is_empty() {
                        frames_out.extend(fb.width.to_le_bytes());
                        frames_out.extend(fb.height.to_le_bytes());
                    }
                    frames_out.extend(fb.to_rgba8().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
                }
                std::fs::write(out.join(what), frames_out).unwrap();
            }
            "match" => {
                // The original's picture, `NAME.ppm`, against up to this many frames.
                let ppm = std::fs::read(PathBuf::from(&args[2]).join("../orig").join(format!("{what}.ppm"))).unwrap();
                let start = ppm.iter().position(|&b| b == b'\n').unwrap() + 1;
                let (mut best, mut kept, mut at) = (usize::MAX, Vec::new(), 0);
                // Two animations may stand in another relation to each other than in the original, so
                // this also looks for each 16 x 16 square in all frames.
                let mut never = std::collections::BTreeSet::new();
                for n in 0..frames.unwrap_or(1) {
                    app.step_frame(&mut host);
                    let fb = app.framebuffer();
                    let ours: Vec<u8> = fb.to_rgba8().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                    let theirs = &ppm[start..];
                    // Colours are compared with the 6 bits of the VGA.
                    let different = if ours.len() != theirs.len() {
                        usize::MAX - 1
                    } else {
                        let same = |(a, b): (&[u8], &[u8])| a.iter().zip(b).all(|(a, b)| a >> 2 == b >> 2);
                        let w = fb.width as usize;
                        let differing = ours.chunks_exact(3).zip(theirs.chunks_exact(3)).enumerate().filter(|(_, p)| !same(*p));
                        let squares: std::collections::BTreeSet<_> = differing.map(|(i, _)| (i % w / 16, i / w / 16)).collect();
                        if n == 0 { never = squares } else { never = never.intersection(&squares).copied().collect() }
                        ours.chunks_exact(3).zip(theirs.chunks_exact(3)).filter(|&p| !same(p)).count()
                    };
                    if different < best {
                        let head = [fb.width.to_le_bytes(), fb.height.to_le_bytes()].concat();
                        (best, kept, at) = (different, [head, ours].concat(), n);
                    }
                    if best == 0 {
                        break;
                    }
                }
                println!("{what}: {best} of {} pixels differ (frame {at}); squares never equal: {never:?}", (ppm.len() - start) / 3);
                std::fs::write(out.join(what), kept).unwrap();
            }
            "race" => {
                let mut parts = what.split(',');
                let mut next = || parts.next().unwrap();
                let course = next();
                let players: usize = next().parse().unwrap();
                let kind = next();
                let controls = std::fs::read(next()).unwrap();
                // `editor`, `menu`: the test drive, or the race for two, that Enter starts here.
                let in_menus = course == "editor" || course == "menu";
                let ready = |app: &HostApp| app.race_scene.is_some() || app.editor_scene.as_ref().is_some_and(|e| e.race().is_some());
                if in_menus {
                    host.input.set_key(0x1c, true);
                    (0..6).for_each(|_| app.step_frame(&mut host));
                    host.input.set_key(0x1c, false);
                    // The frame that starts the race may run its first tick.
                    (0..players).for_each(|p| press(&mut host.input, players - 1 + p, controls[p]));
                    while !ready(&app) {
                        app.step_frame(&mut host);
                    }
                } else {
                    let course = mm2_core::host::editor::course_for_race(&mut host, course.parse().unwrap()).unwrap();
                    let (time_trial, team_mode) = (kind == "trial", kind == "teams");
                    let setup = RaceSetup { num_players: players as u16, time_trial, team_mode, ..RaceSetup::default() };
                    let mut scene = RaceScene::from_course(&host, &course, setup).unwrap();
                    // NAMES=SPIDER,CHEN,...: the chosen drivers.
                    let names = std::env::var("NAMES").unwrap_or_default();
                    for (to, name) in scene.race.driver_names.iter_mut().zip(names.split(',')) {
                        to.iter_mut().zip(name.bytes()).for_each(|(to, c)| *to = c);
                    }
                    host.input.has_keyboard = false;
                    (app.race_scene, app.stage) = (Some(Box::new(scene)), Stage::InGame);
                }
                for shot in parts {
                    let (name, last) = shot.split_once('=').unwrap();
                    // The number of the tick that has just run; the race starts at -4.
                    let tick = |app: &HostApp| {
                        let editor = app.editor_scene.as_ref().and_then(|e| e.race());
                        editor.or(app.race_scene.as_deref()).unwrap().race.race_frame.wrapping_add(4)
                    };
                    while tick(&app) != last.parse().unwrap() {
                        for player in 0..players {
                            let at = tick(&app) as usize * players + player;
                            let bits = controls.get(at).copied().unwrap_or(0);
                            if !in_menus {
                                host.input.controls[player].bits = bits;
                            } else {
                                press(&mut host.input, players - 1 + player, bits);
                            }
                        }
                        app.step_frame(&mut host);
                    }
                    let ppm = std::fs::read(out.join("../orig").join(format!("{name}.ppm"))).unwrap();
                    let theirs = &ppm[ppm.iter().position(|&b| b == b'\n').unwrap() + 1..];
                    let fb = app.framebuffer();
                    let ours: Vec<u8> = fb.to_rgba8().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                    let differ = ours.chunks(3).zip(theirs.chunks(3)).filter(|(a, b)| (0..3).any(|i| a[i] >> 2 != b[i] >> 2));
                    println!("{name}: {} of {} pixels differ (tick {last})", differ.count(), theirs.len() / 3);
                    std::fs::write(out.join(name), [&fb.width.to_le_bytes()[..], &fb.height.to_le_bytes(), &ours].concat()).unwrap();
                }
                if !in_menus {
                    return;
                }
                for key in [0x10, 0x1e, 0x18, 0x19] {
                    host.input.set_key(key, false);
                }
            }
            _ => panic!("{command}"),
        }
        if app.stage == Stage::Quit {
            println!("{command}: the game was left");
            return;
        }
    }
}
