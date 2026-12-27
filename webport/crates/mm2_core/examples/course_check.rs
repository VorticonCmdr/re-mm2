//! What a race on a course starts with, for `tools/parity/kit/emu.py`.
//! `course_check GAME_DIR PLAYERS TIME_TRIAL LAPS COURSE...`: for every course one line of hex.

use mm2_core::front::RaceSetup;
use mm2_core::host::race::RaceScene;
use mm2_core::kit::course::{unpack, walk_route, Route, BLOCK_BYTES, HEADER};
use mm2_core::kit::{race::Course, screen::Exe};
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};

struct Files(String);
impl Assets for Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("{}/{path}", self.0)).ok()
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
        InputState::default()
    }
}
impl Storage for Files {
    fn load(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn save(&mut self, _: &str, _: &[u8]) {}
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let host = Files(args[0].clone());
    let exe = Exe(host.read("_MM2_.EXE").expect("_MM2_.EXE"));
    for path in &args[4..] {
        let file = std::fs::read(path).unwrap();
        let mut block = vec![0; BLOCK_BYTES];
        unpack(&file[HEADER..], &mut block);
        let Route::Loop(length) = walk_route(&file[..HEADER]).route else { panic!("{path}: no road") };
        let course = Course::build(&exe, &file[..HEADER], length, block, &[[0; 3]; 256]);
        let setup = RaceSetup {
            num_players: args[1].parse().unwrap(),
            time_trial: args[2] == "1",
            laps: args[3].parse().unwrap(),
            ..RaceSetup::default()
        };
        let scene = RaceScene::from_course(&host, &course, setup).expect("the race starts");
        let mut out = length.to_le_bytes().to_vec();
        out.extend(course.picture.iter().chain(&course.surface).flat_map(|w| w.to_le_bytes()));
        out.extend(course.positions.bytes());
        out.extend(&course.restarts);
        out.extend(&course.pixels[..0x5f000]);
        let race = &scene.race;
        let mut word = |w: i32| out.extend((w as u16).to_le_bytes());
        for c in &race.cars {
            for w in [c.x as i32, c.y as i32, c.direction as i32, c.state as i32, c.progress as i32] {
                word(w);
            }
            for w in [c.laps_left as i32, c.acceleration as i32, c.drag as i32, c.grip as i32, c.top_speed as i32] {
                word(w);
            }
            word(c.turn_delay as i32);
        }
        let (camera, _) = race.view.as_ref().unwrap();
        word(camera.x as i32);
        word(camera.y as i32);
        println!("{}", out.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
}
