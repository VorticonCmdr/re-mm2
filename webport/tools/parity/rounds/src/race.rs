//! Whole races for `race.py`: the host's own race scene, ticked with `run_frame_with`.
use crate::{Mem, LEN, LO};
use mm2_core::host::editor::course_for_race;
use mm2_core::host::ModeChoice;
use mm2_core::front::RaceSetup;
use mm2_core::host::race::{quick_setup, HostSeams, RaceScene};
use mm2_core::host::race_extra::Tick;
use mm2_core::platform::{Assets, Audio, Controls, Framebuffer, Input, InputState, Storage, Video};
use mm2_core::sim::cpu::{CpuDriver, CpuParams, DirectionSource};
use mm2_core::sim::vehicle_table::vehicle_params;
use mm2_core::sound::game_sound::engine_period;
use mm2_core::sim::race::{MoveEnv, Race, SfxEvent};
use std::path::PathBuf;

struct GameFiles(PathBuf);

impl Assets for GameFiles {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let mut at = self.0.clone();
        for part in path.split(['/', '\\']).filter(|p| !p.is_empty()) {
            let mut entries = std::fs::read_dir(&at).ok()?.flatten();
            at = entries.find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?.path();
        }
        std::fs::read(at).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}
impl Video for GameFiles {
    fn present(&mut self, _: &Framebuffer) {}
}
impl Audio for GameFiles {
    fn sample_rate(&self) -> u32 {
        22_050
    }
    fn submit(&mut self, _: &[i16]) {}
}
impl Input for GameFiles {
    fn poll(&mut self) -> InputState {
        InputState::default()
    }
}
impl Storage for GameFiles {
    fn load(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn save(&mut self, _: &str, _: &[u8]) {}
}

struct Directions<'a>(&'a HostSeams);
impl DirectionSource for Directions<'_> {
    fn direction_at(&self, x: i16, y: i16) -> u8 {
        self.0.direction_at(x, y)
    }
}

/// The table at `0x771cc` in the program file: 6 bytes per sound, the period last.
const SOUNDS: usize = 0x883cc;

/// `GAME_DIR TRACK MODE TICKS SEED OUT [COURSE]`: writes, for the start and after every tick, the four
/// players' controls, whether the race goes on, and the game's memory with the words the port keeps.
/// `OUT.sounds` has a line of requested sounds for every tick, `OUT.recording` the keys of a time trial;
/// `OUT.sprites` has the queued sprites of every tick: how many, then six words for each.
pub fn run(a: &[String]) {
    let mut host = GameFiles(PathBuf::from(&a[0]));
    let track: u16 = a[1].parse().unwrap();
    let (players, team, head_to_head) = match a[2].as_str() {
        "2p" => (2, false, false),
        "3p" => (3, false, false),
        "4p" => (4, false, false),
        "4p teams" => (4, true, false),
        "head-to-head" => (2, false, true),
        "1p" | "early win" | "time trial" | "ghost" | "bonus" => (1, false, false),
        other => panic!("mode {other}"),
    };
    let ticks: u32 = a[3].parse().unwrap();
    let mut seed: u32 = a[4].parse().unwrap();

    let trial = matches!(a[2].as_str(), "time trial" | "ghost");
    let mode = match (head_to_head, trial) {
        (true, _) => ModeChoice::HeadToHead,
        (_, true) => ModeChoice::TimeTrial,
        _ => ModeChoice::Challenge,
    };
    let mut setup = RaceSetup {
        num_players: players,
        team_mode: team,
        names: [*b"SPIDER", *b"JEZ   ", *b"MR XX ", *b"JO 007"],
        bonus: a[2] == "bonus",
        records: trial.then_some([[1, 2, 3, 4, 5, 6], [0, 4, 5, 6, 7, 8]]),
        ghost: (a[2] == "ghost").then(|| std::fs::read(format!("{}.ghost", a[5])).unwrap()),
        ..quick_setup(&host, Some(mode), track)
    };
    let early = a[2] == "early win";
    if early {
        // Slow computer cars, and any time wins.
        setup.early_win_allowed = true;
        setup.cpu_values.iter_mut().for_each(|v| v[3] /= 4);
    }
    let mut scene = match a.get(6) {
        // One of the player's own courses, by the number of its file.
        Some(number) => {
            let course = course_for_race(&mut host, number.parse().unwrap()).unwrap();
            RaceScene::from_course(&host, &course, setup).unwrap()
        }
        None => RaceScene::build(&host, setup).unwrap(),
    };
    let race = &mut scene.race;
    if let Some(bonus) = &mut scene.extra.bonus {
        bonus.large_set = true;
    }
    if early {
        race.finish.early_win_times = vec![9; 55];
    }

    let mut out = Vec::new();
    let mut sprites = Vec::new();
    let mut sounds = String::new();
    let mut engine_on = [false; 4];
    let exe = host.read("_MM2_.EXE").unwrap();
    let vehicle = vehicle_params(race.track).unwrap();
    let engines: [i16; 4] = std::array::from_fn(|c| {
        let at = SOUNDS + vehicle[5 + c] as usize * 6 + 4;
        i16::from_le_bytes([exe[at], exe[at + 1]])
    });
    record(race, [0; 4], &mut out);
    let mut drivers: [CpuDriver; 4] = Default::default();
    let (mut noise, mut hold) = ([0u8; 4], [0u32; 4]);
    let mut random = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        seed >> 16
    };
    let params = CpuParams::from_words([10, 6, 40, 304, 4, 300, 384, 268, 24]);
    for _ in 0..ticks {
        let mut input = InputState::default();
        let mut bits = [0; 4];
        for c in 0..players as usize {
            let r = random();
            if hold[c] > 0 {
                hold[c] -= 1;
            } else if r % (60 + 60 * c as u32) == 0 {
                hold[c] = 4 + r % 29;
                noise[c] = [0x14, 0x18, 0x44, 0x48, 0x50, 0x00][random() as usize % 6];
            }
            let wanted = drivers[c].drive(&scene.race.cars[c], &params, track, false, false, &Directions(&scene.seams));
            let wanted = if a[2] == "bonus" { to_target(&scene.race) } else { wanted.bits };
            bits[c] = if hold[c] > 0 { noise[c] } else { wanted };
            input.controls[c] = Controls { bits: bits[c] };
        }
        if let Tick::Over { .. } = scene.tick(&input) {
            scene.race.continue_race = false;
            scene.race.sfx_events.clear();
            scene.seams.queue.list.clear();
        }
        record(&scene.race, bits, &mut out);
        sprites.extend_from_slice(&(scene.seams.queue.list.len() as u16).to_le_bytes());
        for s in &scene.seams.queue.list {
            sprites.extend([s.x, s.y, s.shape, s.flags, s.car, s.kind].into_iter().flat_map(u16::to_le_bytes));
        }
        for e in &scene.race.sfx_events {
            match e {
                SfxEvent::Engine { car, note: Some(note) } => {
                    engine_on[*car as usize] = true;
                    sounds += &format!("Pitch({car},{:x});", engine_period(engines[*car as usize], *note));
                }
                SfxEvent::Engine { car, note: None } => {
                    if std::mem::take(&mut engine_on[*car as usize]) {
                        sounds += &format!("EngineOff({car});");
                    }
                }
                SfxEvent::Pitch { channel, period } => sounds += &format!("Pitch({channel},{period:x});"),
                SfxEvent::RestartEngines => engine_on = [false; 4],
                SfxEvent::StopSounds => {
                    engine_on = [false; 4];
                    sounds += "StopSounds;";
                }
                SfxEvent::Skid(None) => {}
                SfxEvent::Skid(Some(id)) => sounds += &format!("PlaySfx({id:x});"),
                e => sounds += &format!("{e:x?};"),
            }
        }
        sounds.push('\n');
        if !scene.race.continue_race {
            break;
        }
    }
    std::fs::write(&a[5], out).unwrap();
    std::fs::write(format!("{}.sprites", a[5]), sprites).unwrap();
    std::fs::write(format!("{}.sounds", a[5]), sounds).unwrap();
    if let Some(recording) = scene.outcome(false).recording {
        std::fs::write(format!("{}.recording", a[5]), recording).unwrap();
    }
}

/// The keys that lead car 1 to the target of a bonus race that is up.
fn to_target(race: &Race) -> u8 {
    let up = race.track_code.vars.chunks_exact(3).find(|t| (1..0x14).contains(&t[2]));
    let Some(target) = up else { return 0x10 };
    let car = &race.cars[0];
    let away = |target: u16, car: i16| (target as i16 - 0x84 - car) as f64;
    let (x, y) = (away(target[0], car.x), away(target[1], car.y));
    let wanted = (x.atan2(-y) / std::f64::consts::TAU * 32.0).round() as i16;
    match (wanted - car.direction as i16) & 0x1f {
        0 => 0x10,
        1..=5 => 0x18,
        6..=16 => 0x48,
        17..=26 => 0x44,
        _ => 0x14,
    }
}

fn record(race: &Race, controls: [u8; 4], out: &mut Vec<u8>) {
    out.extend_from_slice(&controls);
    out.push(race.continue_race as u8);
    let mut bytes = vec![0; LEN];
    let mut m = Mem(&mut bytes);
    m.set_cars(&race.cars);
    m.set_round(&race.round);
    if let Some((camera, _)) = &race.view {
        m.set_camera(camera);
    }
    for (c, car) in race.cars.iter().enumerate() {
        m.set(0x80db3 + 2 * c, car.active);
        m.set(0x80e79 + 2 * c, car.acceleration as u16);
        m.set(0x80e8b + 2 * c, car.drag as u16);
        m.set(0x80e9d + 2 * c, car.grip as u16);
        m.set(0x80e67 + 2 * c, car.top_speed as u16);
        m.set(0x80e55 + 2 * c, car.turn_delay);
        m.set(0x80e0d + 2 * c, car.travel_angle);
        m.set(0x8108d + 2 * c, car.slippery_timer);
    }
    m.set(0x81139, race.start_freeze);
    m.set(0x806a6, race.race_frame as u16);
    m.set(0x82cfb, race.speech.delay);
    let f = &race.finish;
    for (a, digits) in [(0x815f1, f.clock), (0x815f7, f.shown), (0x81609, f.best_lap), (0x8160f, f.last_crossing)] {
        m.0[a - LO..a - LO + 6].copy_from_slice(&digits);
    }
    for (a, v) in [(0x81615, f.shown_for), (0x81713, f.clock_wait), (0x81619, f.timer), (0x816f5, f.early_win)] {
        m.set(a, v);
    }
    m.set(0x82cab, f.won_early as u16);
    m.set(0x82cbd, f.brake as u16);
    for c in 0..4 {
        m.set(0x80fe3 + 2 * c, f.places[c]);
        m.set(0x8106d + 2 * c, f.order[c]);
    }
    let s = race.rng.state();
    m.set(0x806c4, s.0 as u16 | (s.1 as u16) << 8);
    m.0[0x806c6 - LO] = s.2;
    out.extend_from_slice(&bytes);
}
