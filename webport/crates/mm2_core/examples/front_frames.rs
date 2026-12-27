//! Runs the front end on a key script and writes every frame, for the comparison with the
//! original's code (`tools/parity/front`).
//!
//! `front_frames GAMEDIR SAVEDIR SCRIPT OUT.fr OUT.log [videos]`

use mm2_core::front::{FrontSound, Options, RaceOutcome, RaceSetup, Request, Runner};
use mm2_core::platform::{Framebuffer, InputState};
use mm2_core::sim::rounds::{RoundState, Rules};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The original's frame code: 0 for the same picture, otherwise height, palette and pixels.
struct Out(std::io::BufWriter<std::fs::File>, Vec<u8>);
impl Out {
    fn frame(&mut self, fb: &Framebuffer) {
        let mut b = (fb.height).to_le_bytes().to_vec();
        b.extend(fb.palette.iter().flatten());
        for row in fb.pixels.chunks_exact(fb.width as usize) {
            b.extend_from_slice(row);
            b.resize(b.len() + 320 - fb.width as usize, 0);
        }
        if b == self.1 {
            self.0.write_all(&[0]).unwrap();
        } else {
            self.0.write_all(&[1]).unwrap();
            self.0.write_all(&b).unwrap();
            self.1 = b;
        }
    }
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    name.split('/').try_fold(dir.to_path_buf(), |at, part| {
        std::fs::read_dir(at).ok()?.flatten().find(|e| e.file_name().eq_ignore_ascii_case(part)).map(|e| e.path())
    })
}

/// The script's race results are words written to the original's memory.
fn outcome(words: &HashMap<u32, u16>, setup: &RaceSetup) -> RaceOutcome {
    let w = |a: u32, default: u16| *words.get(&a).unwrap_or(&default);
    let b = |a: u32, default: u8| {
        let high = words.get(&(a - 1)).map(|v| (v >> 8) as u8);
        words.get(&a).map(|&v| v as u8).or(high).or(words.get(&(a | 0x1000000)).map(|&v| v as u8)).unwrap_or(default)
    };
    let mut round = RoundState::new(setup.num_players);
    round.team_score = w(0x80d09, 4);
    for (n, s) in round.player_scores.iter_mut().enumerate() {
        *s = w(0x80d0b + n as u32 * 2, *s);
    }
    round.round_winner = w(0x8161d, 0);
    round.round_first_out = w(0x8161f, 0);
    round.round_rank = w(0x81621, 0);
    round.round_second_out = w(0x81623, 0);
    round.round_out_order = w(0x81625, 0);
    round.round_over = 0x2bd;
    let rules = Rules { players: setup.num_players, team_mode: setup.team_mode, ..Rules::default() };
    round.update_round_score(&rules, &mut Default::default());
    let digits = |at: u32, d: [u8; 6]| std::array::from_fn(|n| b(at + n as u32, d[n]));
    RaceOutcome {
        escaped: w(0x82cf7, 0) != 0,
        order: std::array::from_fn(|n| w(0x8106d + n as u32 * 2, 0)),
        places: std::array::from_fn(|n| w(0x80fe3 + n as u32 * 2, n as u16 * 2)),
        result: w(0x8162d, 0),
        scores: round.player_scores,
        team_score: round.team_score,
        early_win: w(0x816f5, 0) != 0,
        bonus_won: words.contains_key(&0x2000000),
        race_time: digits(0x815f1, [0; 6]),
        best_lap: digits(0x81609, [9, 5, 9, 9, 9, 0]),
        recording: Some(vec![0xff; 0x400]),
        ..RaceOutcome::default()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (game, saves) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let mut commands = VecDeque::new();
    let mut races = VecDeque::new();
    for line in std::fs::read_to_string(&args[3]).unwrap().lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("r") => races.push_back(
                parts
                    .map(|p| p.split_once('=').unwrap())
                    .map(|(a, v)| (u32::from_str_radix(a, 16).unwrap(), v.parse::<i32>().unwrap() as u16))
                    .collect::<HashMap<_, _>>(),
            ),
            Some(c) => commands.push_back((c.to_string(), parts.map(str::to_string).collect::<Vec<_>>())),
            None => {}
        }
    }
    let mut out = Out(std::io::BufWriter::new(std::fs::File::create(&args[4]).unwrap()), Vec::new());
    let mut log = std::io::BufWriter::new(std::fs::File::create(&args[5]).unwrap());
    let mut front = Runner::new(Options {
        sound: true,
        clock: [0x12, 0x78, 0x56],
        skip_videos: args.get(6).is_none_or(|a| a != "videos"),
    });
    let mut input = InputState { has_keyboard: true, ..InputState::default() };
    let (mut wait, mut frame) = (0u32, 0);
    let mut ended = false;
    let mut script = |input: &mut InputState| {
        input.key_count = 0;
        if wait > 0 {
            wait -= 1;
            if wait > 0 {
                return true;
            }
        }
        while let Some((c, a)) = commands.pop_front() {
            let hex = |n: usize| u8::from_str_radix(&a[n], 16).unwrap();
            match c.as_str() {
                "f" => {
                    wait = a[0].parse().unwrap();
                    if wait > 0 {
                        return true;
                    }
                }
                "d" => input.set_key(hex(0), true),
                "u" => input.set_key(hex(0), false),
                "b" => input.push_key(hex(0), hex(1)),
                _ => return false,
            }
        }
        false
    };
    script(&mut input);
    while !ended {
        front.set_input(input);
        let request = front.resume();
        for s in front.take_sounds() {
            // The original has one function for these.
            let s = match s {
                FrontSound::LogoStart => FrontSound::Sfx(0x7e),
                FrontSound::Logo(id) => FrontSound::Sfx(id),
                FrontSound::Switches { .. } | FrontSound::Pitch(..) => continue,
                other => other,
            };
            writeln!(log, "{frame} {s:?}").unwrap();
        }
        match request {
            None => break,
            Some(Request::Frame) => {
                if let Some(fb) = front.take_frame() {
                    out.frame(&fb);
                    front.return_frame(fb);
                }
                frame += 1;
                ended = !script(&mut input);
            }
            Some(Request::Read(path)) => front.answer(find(&game, &path).and_then(|p| std::fs::read(p).ok())),
            Some(Request::Load(key)) => front.answer(std::fs::read(saves.join(key.replace('/', "_"))).ok()),
            Some(Request::Save(key, bytes)) => {
                writeln!(log, "{frame} write {key}").unwrap();
                std::fs::write(saves.join(key.replace('/', "_")), bytes).unwrap();
            }
            Some(Request::Race(setup)) => {
                writeln!(log, "{frame} {setup:?}").unwrap();
                let words = races.pop_front().unwrap_or_default();
                front.race_done(outcome(&words, &setup), Framebuffer::new(320, 224));
            }
            // The kit's own parts are compared with `kit_screens`.
            Some(Request::ChooseCourse(_)) => {}
            Some(Request::HasCourses) => front.answer(find(&game, "CONSTRUC/COURS001.DAT").map(|_| Vec::new())),
            Some(Request::Editor(_)) => writeln!(log, "{frame} editor").unwrap(),
        }
    }
    println!("frames {frame}");
}
