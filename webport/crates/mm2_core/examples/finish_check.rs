//! Reads one random state per line (numbers, see tools/parity/finish/emu.py), runs one tick of the
//! finish logic and prints the state after it, to be compared with the original machine code.
use mm2_core::rng::Rng;
use mm2_core::sim::{car::CarState, finish::*, race::SfxEvent, speech::Speech, MAX_CARS};
use std::io::{stdin, BufRead};

fn main() {
    for line in stdin().lock().lines() {
        let line = line.unwrap();
        let mut n = line.split_whitespace().map(|v| v.parse::<i64>().unwrap());
        let mut next = || n.next().unwrap();
        let players = next() as u16;
        let time_trial = next() != 0;
        let against_cpu = next() != 0;
        let track = next() as u16;
        let frame = next() as u32;
        let countdown = next() != 0;
        let skip = next() != 0;
        let seed = [next() as u8, next() as u8, next() as u8];
        let mut speech = Speech::default();
        speech.delay = next() as u16;
        let mut cars = [CarState::default(); MAX_CARS];
        for c in &mut cars {
            c.progress = next() as u16;
            c.laps_left = next() as u16;
            c.checkpoints = std::array::from_fn(|_| next() as _);
        }
        let mut f = Finish::default();
        f.clock = std::array::from_fn(|_| next() as u8);
        f.shown = std::array::from_fn(|_| next() as u8);
        f.shown_for = next() as u16;
        f.best_lap = std::array::from_fn(|_| next() as u8);
        f.last_crossing = std::array::from_fn(|_| next() as u8);
        f.clock_wait = next() as u16;
        f.places = std::array::from_fn(|_| next() as u16);
        f.order = std::array::from_fn(|_| next() as u16);
        f.timer = next() as u16;
        f.early_win = next() as u16;
        f.won_early = next() != 0;
        f.brake = next() != 0;
        f.early_win_allowed = next() != 0;
        f.level = next() as u16;
        f.wait_for_third = next() != 0;
        f.early_win_times = (0..EARLY_WIN_BYTES).map(|_| next() as u8).collect();
        let mut rng = Rng::from_state(seed[0], seed[1], seed[2]);
        let mut out = vec![];
        let no_controls = f.early_win_tick(false, &mut speech, &mut out);
        let ended = f.end_tick(players, skip && !no_controls);
        if ended {
            out.push(SfxEvent::StopSounds);
        } else {
            if players == 1 && !time_trial {
                f.rank(&cars, frame);
            }
            let rules = LapRules { num_players: players, time_trial, against_cpu };
            for c in 0..if players < 3 { 4 } else { 2 } {
                f.laps(&mut cars, c, rules, &mut speech, &mut out);
            }
            if players == 1 {
                f.follow_finish(track, time_trial, &mut rng, &mut speech, &mut out);
                if !against_cpu {
                    f.clock_tick(countdown, cars[0].laps_left);
                }
            }
        }
        let mut v: Vec<i64> = vec![ended as i64, speech.delay as i64];
        let s = rng.state();
        v.extend([s.0, s.1, s.2].map(i64::from));
        for c in &cars {
            v.extend([c.progress as i64, c.laps_left as i64]);
            v.extend(c.checkpoints.map(|x| x as i64));
        }
        v.extend(f.clock.iter().chain(&f.shown).map(|&x| x as i64));
        v.push(f.shown_for as i64);
        v.extend(f.best_lap.iter().chain(&f.last_crossing).map(|&x| x as i64));
        v.push(f.clock_wait as i64);
        v.extend(f.places.iter().chain(&f.order).map(|&x| x as i64));
        v.extend([f.timer as i64, f.early_win as i64, f.won_early as i64, f.brake as i64]);
        for e in out {
            v.push(match e {
                SfxEvent::PlaySfx(i) => 1000 + i as i64,
                SfxEvent::PlaySpeech(i) => 2000 + i as i64,
                SfxEvent::StopSounds => 3000,
                SfxEvent::PlayMusic(i) => 4000 + i as i64,
                _ => unreachable!(),
            });
        }
        println!("{}", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "));
    }
}
