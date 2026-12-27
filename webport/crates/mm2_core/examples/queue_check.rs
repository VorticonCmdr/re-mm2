//! Reads one random state per line (numbers, see tools/parity/queue/emu.py), runs one drawing step
//! and prints the sprites it queued, to be compared with the original machine code.
use mm2_core::render::race_queue::{Facing, RaceQueue, Record};
use mm2_core::sim::camera::{Camera, CameraMap};
use mm2_core::sim::race::{Race, Show};
use mm2_core::sim::{physics, respawn};
use std::io::{stdin, BufRead};

fn main() {
    let exe = std::fs::read(std::env::args().nth(1).expect("path of _MM2_.EXE")).unwrap();
    for line in stdin().lock().lines() {
        let line = line.unwrap();
        let mut n = line.split_whitespace().map(|v| v.parse::<i64>().unwrap());
        let mut next = || n.next().unwrap();
        let step = next();
        let mut r = Race { track: next() as u16, car_count: next() as u16, ..Race::default() };
        r.time_trial = next() != 0;
        r.against_cpu = next() != 0;
        r.race_frame = next() as u32;
        r.start_freeze = next() as u16;
        let map = CameraMap {
            map_width: next() as i16,
            map_height: next() as i16,
            view_width: next() as i16,
            view_height: next() as i16,
            small_scale: next() != 0,
            wrap: false,
            edge_x: false,
            edge_y: false,
        };
        let cam = Camera { x: next() as i16, y: next() as i16, ..Default::default() };
        r.view = Some((cam, map));
        r.draw_camera = cam;
        for c in 0..4 {
            let car = &mut r.cars[c];
            car.x = next() as i16;
            car.y = next() as i16;
            car.height = next() as i16;
            car.speed = next() as i16;
            car.direction = next() as u16;
            car.state = next() as u16;
            car.travel_angle = next() as u16;
            car.slide_angle = next() as u16;
            car.laps_left = next() as _;
            r.launch_charge[c] = next() as u16;
        }
        r.round.round_over = next() as u16;
        r.round.round_winner = next() as u16;
        r.round.round_first_out = next() as u16;
        r.round.round_rank = next() as u16;
        r.round.round_second_out = next() as u16;
        r.round.round_out_order = next() as u16;
        let f = &mut r.finish;
        f.clock = std::array::from_fn(|_| next() as u8);
        f.shown = std::array::from_fn(|_| next() as u8);
        f.shown_for = next() as u16;
        f.places = std::array::from_fn(|_| next() as u16);
        f.order = std::array::from_fn(|_| next() as u16);
        f.timer = next() as u16;
        f.early_win = next() as u16;
        let mut q = RaceQueue::default();
        r.team_mode = next() != 0;
        r.round.team_score = next() as u16;
        r.round.player_scores = std::array::from_fn(|_| next() as u16);
        r.round.playoff = next() as u16;
        q.record = Record {
            laps: next() as u16,
            best_race: std::array::from_fn(|_| next() as u8),
            best_lap: std::array::from_fn(|_| next() as u8),
        };
        q.puffs = std::array::from_fn(|_| (next() as u16, next() as i16, next() as i16));
        q.last_car = (next() as u16, next() as u16);
        let braking = next() != 0;
        q.facings = Facing::table(&exe, r.track).unwrap();
        match step {
            0 => q.show(&r, Show::EarlyWin),
            1 => {
                if r.car_count == 1 && !r.time_trial {
                    r.finish.rank(&r.cars, r.race_frame);
                }
                q.show(&r, Show::Scores);
            }
            2 => q.show(&r, Show::Places),
            3 => q.show(&r, Show::Laps),
            4 => {
                let race = &mut r;
                race.finish.follow_finish(
                    race.track,
                    race.time_trial,
                    &mut race.rng,
                    &mut race.speech,
                    &mut race.sfx_events,
                );
                q.show(&r, Show::FinishMarks);
            }
            5 => {
                q.show(&r, Show::LapTime);
                r.finish.clock_tick(r.start_freeze != 0, r.cars[0].laps_left as u16);
                q.show(&r, Show::Clock);
            }
            6 => q.show(&r, Show::Launch),
            7 => {
                let mut car = r.cars[0];
                physics::step_slide_angle(&mut car);
                q.show(&r, Show::Skid { car, braking });
            }
            8..=11 => {
                let c = step as usize - 8;
                respawn::advance_crash_animation(&mut r.cars[c], r.race_frame);
                q.show(&r, Show::Car(c));
            }
            _ => q.show(&r, Show::Smoke),
        }
        for s in &q.list {
            print!("{},{},{},{},{},{} ", s.x, s.y, s.shape, s.flags, s.car, s.kind);
        }
        println!("{}", format!("{:?}", q.puffs).replace(' ', ""));
    }
}
