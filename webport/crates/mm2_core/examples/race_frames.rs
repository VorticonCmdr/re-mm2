//! Runs one race without the menus and writes every frame as `CAR_X CAR_Y WAIT HIT` (i32) and RGB,
//! to compare pictures with the running original.
//!
//! `race_frames GAMEDIR TRACK FRAMES OUT [KEY...]`: tracks 55 to 59 are bonus races; the keys (scan
//! codes in hex) are held all the time.

use mm2_core::front::RaceSetup;
use mm2_core::host::{race::quick_setup, HostApp, Stage};
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};
use std::io::Write;
use std::path::PathBuf;

struct Shell(PathBuf, InputState);

impl Video for Shell {
    fn present(&mut self, _: &Framebuffer) {}
}
impl Audio for Shell {
    fn sample_rate(&self) -> u32 {
        15_873
    }
    fn submit(&mut self, _: &[i16]) {}
}
impl Input for Shell {
    fn poll(&mut self) -> InputState {
        self.1
    }
}
impl Storage for Shell {
    fn load(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn save(&mut self, _: &str, _: &[u8]) {}
}
impl Assets for Shell {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let file = path.split('/').try_fold(self.0.clone(), |at, part| {
            let mut entries = std::fs::read_dir(at).ok()?.flatten();
            entries.find(|e| e.file_name().eq_ignore_ascii_case(part)).map(|e| e.path())
        });
        std::fs::read(file?).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut input = InputState { has_keyboard: true, ..InputState::default() };
    for key in &a[4..] {
        input.set_key(u8::from_str_radix(key, 16).unwrap(), true);
    }
    let mut shell = Shell(a[0].clone().into(), input);
    let track: u16 = a[1].parse().unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
    let mut app = HostApp::new();
    app.step_frame(&mut shell);
    let setup = RaceSetup { bonus: (55..=59).contains(&track), ..quick_setup(&shell, None, track) };
    app.pending_race = Some(Box::new(setup));
    app.stage = Stage::InGame;
    let (lag, mut before) = (std::env::var_os("LAG").is_some(), Vec::new());
    for _ in 0..a[2].parse::<u32>().unwrap() {
        app.step_frame(&mut shell);
        let Some(scene) = &app.race_scene else { continue };
        let car = &scene.race.cars[0];
        if std::env::var_os("TICKS").is_some() {
            println!("{:?} {} {} {} {}", scene.race.finish.clock, car.x, car.y, car.speed, scene.race.controls[0]);
        }
        let fb = app.framebuffer();
        for v in [car.x as i32, car.y as i32, fb.width as i32, fb.height as i32] {
            out.write_all(&v.to_le_bytes()).unwrap();
        }
        // LAG=1: the pixels of the frame before with the colours of now. An emulator that is stopped
        // in the middle of a picture shows this.
        let pixels = std::mem::replace(&mut before, fb.pixels.clone());
        let pixels = if lag && pixels.len() == fb.pixels.len() { &pixels } else { &fb.pixels };
        let rgb: Vec<u8> = pixels.iter().flat_map(|&p| fb.palette[p as usize]).collect();
        out.write_all(&rgb).unwrap();
    }
}
