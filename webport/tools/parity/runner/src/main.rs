//! Headless render harness: boot the host, force an in-race frame on a built-in track using the
//! real game files, and write the framebuffer to a PNG so the car sprites can be eyeballed.

use std::fs;
use std::path::PathBuf;

use mm2_core::host::HostApp;
use mm2_core::host::Stage;
use mm2_core::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};

const GAME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../game/MM2");

struct DirHost {
    root: PathBuf,
    // audio capture: peak absolute sample magnitude seen in the most recent submit().
    audio_peak: i16,
}

impl DirHost {
    fn resolve(&self, p: &str) -> PathBuf {
        // DOS path → disk path: backslashes to slashes, case-insensitive match.
        let norm = p.replace('\\', "/");
        let direct = self.root.join(&norm);
        if direct.is_file() {
            return direct;
        }
        // case-insensitive component walk
        let mut cur = self.root.clone();
        for comp in norm.split('/') {
            if comp.is_empty() {
                continue;
            }
            let mut found = None;
            if let Ok(rd) = fs::read_dir(&cur) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().eq_ignore_ascii_case(comp) {
                        found = Some(e.path());
                        break;
                    }
                }
            }
            match found {
                Some(p) => cur = p,
                None => return direct,
            }
        }
        cur
    }
}

impl Assets for DirHost {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.resolve(path)).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.resolve(path).is_file()
    }
}
impl Video for DirHost {
    fn present(&mut self, _fb: &Framebuffer) {}
}
impl Audio for DirHost {
    fn sample_rate(&self) -> u32 {
        22_050
    }
    fn submit(&mut self, samples: &[i16]) {
        self.audio_peak = samples.iter().map(|s| s.unsigned_abs() as i32).max().unwrap_or(0).min(i16::MAX as i32) as i16;
    }
}
impl Input for DirHost {
    fn poll(&mut self) -> InputState {
        use mm2_core::platform::Controls;
        let mut st = InputState::default();
        // Car 0 (player): ACCEL only, so it drives forward without steering into a wall.
        st.controls[0] = Controls { bits: 0 };
        st
    }
}
impl Storage for DirHost {
    fn load(&mut self, _key: &str) -> Option<Vec<u8>> {
        None
    }
    fn save(&mut self, _key: &str, _data: &[u8]) {}
}

/// COURSE=file: a race on a course of the construction kit, for PLAYERS players (1), a time trial
/// with TIME_TRIAL=1, in teams with TEAMS=1.
fn course_scene(h: &DirHost, path: &str) -> mm2_core::host::race::RaceScene {
    use mm2_core::kit::{course::*, race::Course, screen::Exe};
    let var = |name: &str, or: u16| std::env::var(name).map_or(or, |v| v.parse().unwrap());
    let file = fs::read(path).unwrap();
    let mut block = vec![0; BLOCK_BYTES];
    unpack(&file[HEADER..], &mut block);
    let Route::Loop(length) = walk_route(&file[..HEADER]).route else { panic!("no road") };
    let exe = Exe(h.read("_MM2_.EXE").unwrap());
    let course = Course::build(&exe, &file[..HEADER], length, block, &[[0; 3]; 256]);
    let setup = mm2_core::front::RaceSetup {
        num_players: var("PLAYERS", 1),
        time_trial: var("TIME_TRIAL", 0) == 1,
        team_mode: var("TEAMS", 0) == 1,
        ..Default::default()
    };
    mm2_core::host::race::RaceScene::from_course(h, &course, setup).expect("race scene")
}

/// The direction map that a course does not have: towards the middle of the next square of the road.
struct Road {
    way: Vec<(i32, i32)>,
    at: [std::cell::Cell<usize>; 4],
}
impl Road {
    fn new(path: &str) -> Road {
        use mm2_core::kit::course::*;
        let file = fs::read(path).unwrap();
        let cells = &file[SQUARES..SQUARES + SIDE * SIDE];
        let start = cells.iter().position(|&b| b == 0).unwrap();
        let (x0, y0) = ((start / SIDE) as i32, (start % SIDE) as i32);
        let (mut x, mut y, mut dx, mut dy, mut way) = (x0, y0, 0, -1, vec![]);
        loop {
            (x, y) = (x + dx, y + dy);
            way.push((x * 96 + 48, y * 96 + 48));
            if (x, y) == (x0, y0) { return Road { way, at: Default::default() } }
            match cells[x as usize * SIDE + y as usize] {
                3 => (dx, dy) = (-dy, -dx),
                4 => (dx, dy) = (dy, dx),
                _ => {}
            }
        }
    }
    /// 1 is up, then clockwise in 32 steps.
    fn towards_next(&self, car: usize, x: i32, y: i32) -> u8 {
        let (n, at) = (self.way.len(), self.at[car].get());
        let far = |i: usize| (self.way[i].0 - x).pow(2) + (self.way[i].1 - y).pow(2);
        // Near the last place, as the road may pass by itself.
        let near = (0..11).map(|d| (at + n + d - 5) % n).min_by_key(|&i| far(i)).unwrap();
        self.at[car].set(near);
        let to = self.way[(near + 1) % n];
        let angle = ((to.0 - x) as f64).atan2((y - to.1) as f64) / std::f64::consts::TAU * 32.0;
        (angle.round() as i32).rem_euclid(32) as u8 + 1
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (track, ticks): (u16, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let mut h = DirHost { root: PathBuf::from(GAME), audio_peak: 0 };
    let mut app = HostApp::new();
    app.step_frame(&mut h);
    app.pending_track = track;
    app.pending_mode = Some(mm2_core::host::ModeChoice::Challenge);
    // FILM=SCI.ZLO: the last film of the start. Behind the maps of the race it is still in memory.
    if let Some(film) = std::env::var("FILM").ok().and_then(|f| fs::read(f).ok()) {
        use mm2_core::{front::screen::SHEET, sim::builtin_track::{MAP, START_PICTURE}};
        let mut setup = mm2_core::host::race::quick_setup(&h, app.pending_mode, track);
        setup.memory = film[MAP - SHEET..START_PICTURE - SHEET].to_vec();
        app.pending_race = Some(Box::new(setup));
    }
    app.stage = Stage::InGame;
    let mut n = 0;
    while app.race_scene.is_none() && n < 50 { app.step_frame(&mut h); n += 1; }
    let course = std::env::var("COURSE").ok();
    let mut own = course.as_ref().map(|path| course_scene(&h, path));
    let sc = match &mut own {
        Some(scene) => scene,
        None => app.race_scene.as_mut().expect("race scene"),
    };
    let road = course.as_ref().map(|path| Road::new(path));
    let players = if course.is_some() { sc.race.car_count as usize } else { 1 };
    eprintln!("scene after {n} frames; ticks already run (race_frame) = {:?}", sc.race.race_frame);
    use mm2_core::trace::TickTrace;
    // As the challenge sets it: EARLY_WIN=1.
    sc.race.finish.early_win_allowed = std::env::var("EARLY_WIN").map_or(sc.race.finish.early_win_allowed, |v| v == "1");
    // cpu tuning override: the 27 words the captured race really used
    if let Some(f) = a.get(4).filter(|f| *f != "-") {
        use mm2_core::sim::{cpu::CpuParams, race::Driver};
        let w: Vec<i16> = fs::read_to_string(f).unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect();
        for c in 1..4 {
            let op: [i16; 9] = w[(c - 1) * 9..c * 9].try_into().unwrap();
            let car = &mut sc.race.cars[c];
            car.acceleration = op[0]; car.drag = op[1]; car.grip = op[2]; car.top_speed = op[3]; car.turn_delay = op[4] as u16;
            if let Driver::Cpu { params, .. } = &mut sc.race.drivers[c] { *params = CpuParams::from_words(op); }
        }
    }
    let mut rows = vec![TickTrace::header(), TickTrace::snapshot(&sc.race, 0).to_row()];
    fn extra(r: &mm2_core::sim::race::Race) -> String {
        let t = &r.track_code;
        let vars: String = t.vars.iter().map(|v| format!("{:04x}", v.swap_bytes())).collect();
        let f = &r.finish;
        let mut fin = vec![f.timer, f.early_win, f.won_early as u16, f.brake as u16, f.shown_for, f.early_win_allowed as u16, f.level, f.wait_for_third as u16];
        fin.extend(f.places.iter().chain(&f.order));
        fin.extend(f.clock.iter().chain(&f.shown).map(|&b| b as u16));
        let fin: Vec<String> = fin.iter().map(|v| v.to_string()).collect();
        format!("{} {} {} {} {} {} {} {} {}", r.speech.delay, r.speech.since_collision, t.conveyor as u16, t.river as u16, t.wind.0 as u16, t.wind.1 as u16, t.sound, vars, fin.join(","))
    }
    let mut extras = vec![extra(&sc.race)];
    // a[5]: control bytes for car 1 (on a course for every player), one per tick. Generated (AI + disturbances) if missing.
    let mut input = InputState::default();
    let given: Option<Vec<u8>> = a.get(5).and_then(|f| fs::read(f).ok());
    let mut made = Vec::new();
    let mut fb = Framebuffer::new(320, 224);
    let mut ai = [mm2_core::sim::cpu::CpuDriver::default(); 4];
    let (mut seed, mut noise, mut hold) = (12345u32, 0u8, 0u32);
    struct Dir<'a>(&'a mm2_core::host::race::HostSeams);
    impl mm2_core::sim::cpu::DirectionSource for Dir<'_> {
        fn direction_at(&self, x: i16, y: i16) -> u8 { mm2_core::sim::race::MoveEnv::direction_at(self.0, x, y) }
    }
    // POKES=tick:address:value,... the same changes as in the recording
    let pokes: Vec<(u32, u32, u16)> = std::env::var("POKES").unwrap_or_default().split(',').filter(|p| !p.is_empty()).map(|p| {
        let v: Vec<u32> = p.split(':').map(|x| x.strip_prefix("0x").map_or_else(|| x.parse().unwrap(), |h| u32::from_str_radix(h, 16).unwrap())).collect();
        (v[0], v[1], v[2] as u16)
    }).collect();
    for t in 1..=ticks {
        if !sc.race.continue_race { break }
        for c in 0..if a.get(5).is_some() { players } else { 0 } {
            let bits = match &given {
                Some(g) => g.get((t as usize - 1) * players + c).copied().unwrap_or(0),
                None => {
                    seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                    let r = seed >> 16;
                    if hold > 0 { hold -= 1 } else if r % 90 == 0 { hold = 8 + r % 23; noise = [0x14, 0x18, 0x44, 0x48, 0x50, 0x00][(r / 90 % 6) as usize]; }
                    let p = mm2_core::sim::cpu::CpuParams::from_words([10, 6, 40, 304, 4, 300, 384, 268, 24]);
                    let car = &sc.race.cars[c];
                    let b = match &road {
                        Some(road) => ai[c].drive(car, &p, track, false, false, &|x: i16, y: i16| road.towards_next(c, x as i32, y as i32)).bits,
                        None => ai[c].drive(car, &p, track, false, false, &Dir(&sc.seams)).bits,
                    };
                    if hold > 0 { noise } else { b }
                }
            };
            made.push(bits);
            input.controls[c] = mm2_core::platform::Controls { bits };
        }
        mm2_core::sim::race::run_frame_with(&mut sc.race, &mut sc.seams, &mut sc.clock, &input, 1);
        // The first picture stays in memory and is read as map by cars that leave the map.
        if sc.picture.is_some() && sc.seams.track.as_ref().is_some_and(|t| t.start_picture.is_empty()) {
            sc.render_into(&mut fb);
        }
        for &(at, address, value) in &pokes {
            if at != t { continue }
            match address {
                0x80ef7..=0x80efd => sc.race.cars[(address as usize - 0x80ef7) / 2].laps_left = value,
                0x80f09..=0x80f17 => {
                    let i = address as usize - 0x80f09;
                    sc.race.cars[i / 4].checkpoints[i % 4] = value as u8;
                    sc.race.cars[i / 4].checkpoints[i % 4 + 1] = (value >> 8) as u8;
                }
                0x82c65 => sc.race.finish.early_win_allowed = value != 0,
                0x816d9 => sc.race.finish.level = value,
                _ => panic!("poke {address:x}"),
            }
        }
        rows.push(TickTrace::snapshot(&sc.race, t).to_row());
        extras.push(extra(&sc.race));
    }
    if let (None, Some(f)) = (&given, a.get(5)) { fs::write(f, &made).unwrap(); }
    fs::write(format!("{}.vars", a[3]), extras.join("\n")).unwrap();
    fs::write(&a[3], rows.join("\n")).unwrap();
}
