//! The construction kit with the player's own files (`MM2_GAME_DIR`; without it nothing runs).

use mm2_core::front::RaceSetup;
use mm2_core::host::{editor, race::RaceScene, HostApp, Stage};
use mm2_core::kit::Start;
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};
use std::collections::BTreeMap;
use std::path::PathBuf;

struct Game {
    root: PathBuf,
    input: InputState,
    saves: BTreeMap<String, Vec<u8>>,
}

impl Assets for Game {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.root.join(path).is_file()
    }
}
impl Video for Game {
    fn present(&mut self, _: &Framebuffer) {}
}
impl Audio for Game {
    fn sample_rate(&self) -> u32 {
        22_050
    }
    fn submit(&mut self, _: &[i16]) {}
}
impl Input for Game {
    fn poll(&mut self) -> InputState {
        self.input
    }
}
impl Storage for Game {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        self.saves.get(key).cloned()
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        self.saves.insert(key.into(), data.into());
    }
    fn list(&mut self, prefix: &str) -> Vec<String> {
        self.saves.keys().filter(|k| k.starts_with(prefix)).cloned().collect()
    }
    fn delete(&mut self, key: &str) -> bool {
        self.saves.remove(key).is_some()
    }
}

struct Session {
    app: HostApp,
    game: Game,
}

impl Session {
    fn new(start: Start) -> Option<Session> {
        let root = PathBuf::from(std::env::var_os("MM2_GAME_DIR")?);
        let mut game = Game { root, input: InputState::default(), saves: BTreeMap::new() };
        game.input.has_keyboard = true;
        let mut app = HostApp::new();
        app.editor_scene = Some(Box::new(editor::EditorScene::new(&game, start)));
        app.stage = Stage::Editor;
        Some(Session { app, game })
    }

    fn wait(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app.step_frame(&mut self.game);
        }
    }

    fn key(&mut self, scancode: u8, ascii: u8) {
        self.game.input.set_key(scancode, true);
        self.game.input.push_key(scancode, ascii);
        self.wait(1);
        self.game.input.key_count = 0;
        self.wait(3);
        self.game.input.set_key(scancode, false);
        self.wait(12);
    }

    /// The picture as a PPM, for looking at it (`KIT_SHOTS`).
    fn shot(&self, name: &str) {
        let Some(dir) = std::env::var_os("KIT_SHOTS") else { return };
        let fb = self.app.framebuffer();
        let mut out = format!("P6 {} {} 255\n", fb.width, fb.height).into_bytes();
        out.extend(fb.to_rgba8().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
        std::fs::write(PathBuf::from(dir).join(format!("{name}.ppm")), out).unwrap();
    }
}

#[test]
fn a_new_course_opens_the_name_prompt() {
    let Some(mut s) = Session::new(Start::New) else { return };
    s.wait(120);
    s.shot("name");
    assert_eq!(s.app.stage, Stage::Editor);
    assert!(s.app.framebuffer().palette.iter().flatten().any(|&v| v != 0));
}

#[test]
fn a_course_is_chosen_and_raced_on() {
    let Some(mut s) = Session::new(Start::Choose(1)) else { return };
    s.wait(120);
    s.key(0x1c, 13);
    s.wait(60);
    assert_eq!(s.app.stage, Stage::Menu);
    let course = editor::course_for_race(&mut s.game, 1).expect("COURS001.DAT");
    let setup = RaceSetup { num_players: 4, team_mode: true, ..RaceSetup::default() };
    let own = RaceScene::from_course(&s.game, &course, setup).unwrap();
    assert_eq!((own.race.car_count, own.race.team_mode), (4, true));
}

/// Every course file read and written again gives the same bytes. `MM2_COURSES` names one more folder.
#[test]
fn course_files_come_back_unchanged() {
    use mm2_core::kit::course::{pack, unpack, BLOCK_BYTES, HEADER};
    let folders = [std::env::var_os("MM2_GAME_DIR").map(|d| PathBuf::from(d).join("CONSTRUC")), std::env::var_os("MM2_COURSES").map(PathBuf::from)];
    let mut count = 0;
    for file in folders.iter().flatten().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten() {
        let bytes = std::fs::read(file.path()).unwrap();
        let mut picture = vec![0; BLOCK_BYTES];
        unpack(&bytes[HEADER..], &mut picture);
        let again = [&bytes[..HEADER], &pack(&picture)[..]].concat();
        assert!(again == bytes, "{:?}: {} and {} bytes", file.path(), bytes.len(), again.len());
        count += 1;
    }
    eprintln!("{count} files");
}
