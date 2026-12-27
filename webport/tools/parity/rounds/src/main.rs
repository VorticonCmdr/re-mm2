//! Runs the port's round rules on states written by `rounds.py`.
//!
//! Input, repeated: function number (u8), number of ticks (u16), the game's memory
//! `0x80600..0x82e00`, the names of the four drivers (24 bytes). Output, for each: the memory after
//! the call, then the log length (u32) and the log, one line per sound or picture.
//!
//! The memory words the port models are read before the call and written back after it, so the
//! script can compare all of the memory.
use mm2_core::rng::Rng;
use mm2_core::render::track_gfx::{sprite_offset, vehicle_variant};
use mm2_core::sim::camera::{self, Camera, CameraMap, CameraTick, CarView};
use mm2_core::sim::car::{CarState, Cars};
use mm2_core::sim::race::SfxEvent;
use mm2_core::sim::rounds::{Output, RoundState, Rules};
use mm2_core::sim::speech::Speech;
use std::io::{Read, Write};

mod race;

const LO: usize = 0x80600;
const LEN: usize = 0x2800;
const NAMES: usize = 24;

struct Mem<'a>(&'a mut [u8]);

impl Mem<'_> {
    fn w(&self, a: usize) -> u16 {
        u16::from_le_bytes([self.0[a - LO], self.0[a - LO + 1]])
    }
    fn i(&self, a: usize) -> i16 {
        self.w(a) as i16
    }
    fn d(&self, a: usize) -> u32 {
        self.w(a) as u32 | (self.w(a + 2) as u32) << 16
    }
    fn set(&mut self, a: usize, v: u16) {
        self.0[a - LO..a - LO + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn set_d(&mut self, a: usize, v: u32) {
        self.set(a, v as u16);
        self.set(a + 2, (v >> 16) as u16);
    }

    fn cars(&self) -> Cars {
        std::array::from_fn(|c| CarState {
            active: self.w(0x80db3 + 2 * c),
            x: self.i(0x80dc5 + 2 * c),
            y: self.i(0x80dd7 + 2 * c),
            direction: self.w(0x80de9 + 2 * c),
            state: self.w(0x80dfb + 2 * c),
            speed: self.i(0x80e1f + 2 * c),
            slide_angle: self.w(0x80eaf + 2 * c),
            progress: self.w(0x80ec1 + 2 * c),
            height: self.i(0x80ed3 + 2 * c),
            vertical_speed: self.i(0x80ee5 + 2 * c),
            laps_left: self.w(0x80ef7 + 2 * c),
            checkpoints: self.d(0x80f09 + 4 * c).to_le_bytes(),
            seg_a: self.d(0x80f2d + 8 * c),
            seg_b: self.d(0x80f31 + 8 * c),
            on_screen: self.w(0x80f75 + 2 * c),
            surface: self.w(0x80f99 + 2 * c) as u8,
            ..Default::default()
        })
    }

    fn set_cars(&mut self, cars: &Cars) {
        for (c, car) in cars.iter().enumerate() {
            self.set(0x80dc5 + 2 * c, car.x as u16);
            self.set(0x80dd7 + 2 * c, car.y as u16);
            self.set(0x80de9 + 2 * c, car.direction);
            self.set(0x80dfb + 2 * c, car.state);
            self.set(0x80e1f + 2 * c, car.speed as u16);
            self.set(0x80eaf + 2 * c, car.slide_angle);
            self.set(0x80ec1 + 2 * c, car.progress);
            self.set(0x80ed3 + 2 * c, car.height as u16);
            self.set(0x80ee5 + 2 * c, car.vertical_speed as u16);
            self.set(0x80ef7 + 2 * c, car.laps_left);
            self.set_d(0x80f09 + 4 * c, u32::from_le_bytes(car.checkpoints));
            self.set_d(0x80f2d + 8 * c, car.seg_a);
            self.set_d(0x80f31 + 8 * c, car.seg_b);
            self.set(0x80f75 + 2 * c, car.on_screen);
            self.set(0x80f99 + 2 * c, car.surface as u16);
        }
    }

    fn round(&self) -> RoundState {
        RoundState {
            round_over: self.w(0x8161b),
            round_winner: self.w(0x8161d),
            round_first_out: self.w(0x8161f),
            round_rank: self.w(0x81621),
            round_second_out: self.w(0x81623),
            round_out_order: self.w(0x81625),
            left_behind_pause: self.w(0x81627),
            playoff: self.w(0x8162b),
            race_result: self.w(0x8162d),
            all_out: self.w(0x8112d) != 0,
            new_round_pending: self.w(0x8112f) != 0,
            respawn_order: self.w(0x82ca7),
            last_round_frame: self.w(0x82d15),
            team_score: self.w(0x80d09),
            player_scores: std::array::from_fn(|c| self.w(0x80d0b + 2 * c)),
            in_view: std::array::from_fn(|c| self.w(0x80f87 + 2 * c) != 0),
            screen_pos: std::array::from_fn(|c| (self.i(0x810a7 + 4 * c), self.i(0x810a9 + 4 * c))),
            ..Default::default()
        }
    }

    fn set_round(&mut self, r: &RoundState) {
        self.set(0x8161b, r.round_over);
        self.set(0x8161d, r.round_winner);
        self.set(0x8161f, r.round_first_out);
        self.set(0x81621, r.round_rank);
        self.set(0x81623, r.round_second_out);
        self.set(0x81625, r.round_out_order);
        self.set(0x81627, r.left_behind_pause);
        self.set(0x8162b, r.playoff);
        self.set(0x8162d, r.race_result);
        self.set(0x8112d, r.all_out as u16);
        self.set(0x8112f, r.new_round_pending as u16);
        self.set(0x82ca7, r.respawn_order);
        self.set(0x82d15, r.last_round_frame);
        self.set(0x80d09, r.team_score);
        for c in 0..4 {
            self.set(0x80d0b + 2 * c, r.player_scores[c]);
            self.set(0x80f87 + 2 * c, r.in_view[c] as u16);
            self.set(0x810a7 + 4 * c, r.screen_pos[c].0 as u16);
            self.set(0x810a9 + 4 * c, r.screen_pos[c].1 as u16);
        }
    }

    fn camera(&self) -> Camera {
        Camera {
            x: self.i(0x80d99),
            y: self.i(0x80d9b),
            target_x: self.i(0x81127),
            target_y: self.i(0x81129),
            arrived: self.w(0x8112b) != 0,
            max_speed: self.i(0x81629),
            stepped_x: self.i(0x81667),
            stepped_y: self.i(0x81669),
        }
    }

    fn set_camera(&mut self, c: &Camera) {
        self.set(0x80d99, c.x as u16);
        self.set(0x80d9b, c.y as u16);
        self.set(0x81127, c.target_x as u16);
        self.set(0x81129, c.target_y as u16);
        self.set(0x8112b, c.arrived as u16);
        self.set(0x81629, c.max_speed as u16);
        self.set(0x81667, c.stepped_x as u16);
        self.set(0x81669, c.stepped_y as u16);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "race" {
        return race::run(&args[2..]);
    }
    let mut data = Vec::new();
    std::fs::File::open(&args[1]).unwrap().read_to_end(&mut data).unwrap();
    let mut out = Vec::with_capacity(data.len());
    for case in data.chunks_exact_mut(3 + LEN + NAMES) {
        let (head, rest) = case.split_at_mut(3);
        let (mem, names) = rest.split_at_mut(LEN);
        let names = std::array::from_fn(|c| std::array::from_fn(|i| names[c * 6 + i]));
        let ticks = u16::from_le_bytes([head[1], head[2]]);
        let mut log = Vec::new();
        for _ in 0..ticks {
            if !run(head[0], &mut Mem(mem), &names, &mut log) {
                break;
            }
        }
        let log = log.join("\n");
        out.extend_from_slice(mem);
        out.extend_from_slice(&(log.len() as u32).to_le_bytes());
        out.extend_from_slice(log.as_bytes());
    }
    std::fs::File::create(&args[2]).unwrap().write_all(&out).unwrap();
}

/// The respawn lines of a track, from the game folder in `MM2_GAME_DIR`.
fn lines(track: u16) -> Option<Vec<u8>> {
    static EXE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let exe = EXE.get_or_init(|| {
        let folder = std::env::var("MM2_GAME_DIR").expect("MM2_GAME_DIR: the folder with _MM2_.EXE");
        std::fs::read(folder + "/_MM2_.EXE").unwrap()
    });
    mm2_core::sim::respawn::load_respawn_lines(exe, track)
}

/// Stand-in for the driving between the calls of a sequence; `rounds.py` has the same.
fn drive(cars: &mut Cars, round_over: bool, frame: u16) {
    for (c, car) in cars.iter_mut().enumerate() {
        if car.vertical_speed > 0 {
            car.vertical_speed -= 1;
        }
        if car.active == 0 || car.state >= 0x20 || round_over {
            continue;
        }
        let h = (frame as u32 * 4 + c as u32).wrapping_mul(0x9e37_79b1) >> 16;
        let fast = (frame >> 7) as u32 + c as u32;
        car.x += (h & 7) as i16 - 3;
        car.y -= (1 + fast % 4 + (h >> 3 & 1)) as i16;
        if car.y < 0 {
            car.y += 0x1000;
        }
        car.progress = car.progress & 0xff00 | (car.progress + (h & 0xff < 40 + 20 * (fast % 4)) as u16) & 0xff;
        if h % 700 == 0 {
            car.state = 0x3b;
        }
    }
}

/// One call, or with number 0 the calls of one tick of `update_race` that belong to the rounds.
fn run(function: u8, m: &mut Mem, names: &[[u8; 6]; 4], log: &mut Vec<String>) -> bool {
    let (mut cars, mut round, mut cam) = (m.cars(), m.round(), m.camera());
    let rng = m.d(0x806c4).to_le_bytes();
    let mut rng = Rng::from_state(rng[0], rng[1], rng[2]);
    let mut speech = Speech::default();
    speech.delay = m.w(0x82cfb);
    let (mut events, mut sprites) = (Vec::new(), Vec::new());
    let mut frame = m.w(0x806a6);
    let map = CameraMap {
        map_width: m.i(0x80d6b),
        map_height: m.i(0x80d6f),
        view_width: m.i(0x82cc9),
        view_height: m.i(0x82ccb),
        small_scale: m.w(0x816dd) != 0,
        wrap: round.new_round_pending,
        edge_x: m.w(0x81701) != 0,
        edge_y: m.w(0x81703) != 0,
    };
    let lines = lines(m.w(0x8162f));
    let rules = Rules {
        players: m.w(0x8166b),
        team_mode: m.w(0x8164b) != 0,
        head_to_head: m.w(0x81715) != 0,
        time_trial: m.w(0x81711) != 0,
        track: m.w(0x8162f),
        view: (map.view_width, map.view_height),
        lines: lines.as_deref(),
    };
    let active: [bool; 4] = std::array::from_fn(|c| (1..=4).contains(&cars[c].active));
    let player = |c: usize| active[c] && c < rules.players as usize;
    let countdown = m.w(0x81139) != 0;

    macro_rules! out {
        () => {
            &mut Output { rng: &mut rng, speech: &mut speech, events: &mut events, sprites: &mut sprites }
        };
    }
    let mut going = true;
    let mut placed = 0;
    let camera_step = |cam: &mut Camera, cars: &Cars, round: &RoundState| {
        let tick = CameraTick {
            followed: std::array::from_fn(player),
            num_players: rules.players,
            round_over: round.round_over != 0,
            winner: round.round_winner as usize,
            pocket_busy: false,
            pocket_direct: false,
            scratch: m.w(0x8267b),
        };
        let map = CameraMap { wrap: round.new_round_pending, ..map };
        camera::step_camera(cam, &map, cars, &tick);
    };
    let draw = |c: usize, cam: &Camera, cars: &mut Cars, round: &mut RoundState, frame: u16| {
        let car = &mut cars[c];
        mm2_core::sim::respawn::advance_crash_animation(car, frame as u32);
        let offset = sprite_offset(vehicle_variant(rules.track as usize), car.state);
        let shake = if map.small_scale { (0, 0) } else { camera::car_shake(rules.track, car.speed, frame as u32) };
        let view = if car.state < 0x20 && countdown && frame & 8 == 0 {
            CarView { on_screen: true, in_view: true, shadow: (0xc8, 0xc8) }
        } else {
            camera::car_view(cam, &map, car, offset, shake, false)
        };
        car.on_screen = view.on_screen as u16;
        round.in_view[c] = view.in_view;
        round.screen_pos[c] = view.shadow;
    };
    match function {
        0 => {
            frame = frame.wrapping_add(1);
            speech.tick();
            if round.race_result != 0 {
                // race.rs: `race_won_step`
                if round.round_over == 5 {
                    events.extend([SfxEvent::StopSounds, SfxEvent::PlayMusic(0xa5)]);
                    if rules.players == 2 && cars[0].laps_left == 3 {
                        speech.say(0x13b, &mut events);
                    }
                }
                if round.round_over as i16 > 0x226 {
                    events.push(SfxEvent::StopSounds);
                    going = false;
                }
            }
            if going {
                drive(&mut cars, round.round_over != 0, frame);
                if round.round_over != 0 {
                    cars.iter_mut().for_each(|car| car.speed = 0);
                }
                round.check_round_won(&rules, &mut cars, &mut events);
                if rules.players == 2 {
                    round.check_race_finished(&mut cars);
                    round.show_playoff_message(&rules, out!());
                }
                round.update_round_end(&rules, names, frame, out!());
                camera_step(&mut cam, &cars, &round);
                round.check_all_cars_out(player, &cars);
                for c in (0..4).filter(|&c| active[c]) {
                    draw(c, &cam, &mut cars, &mut round, frame);
                    placed |= round.respawn_car(c, &rules, player, cam.arrived, &mut cars);
                }
                round.update_round_score(&rules, &mut cars);
            }
        }
        1 => round.check_round_won(&rules, &mut cars, &mut events),
        2 => round.update_round_score(&rules, &mut cars),
        3 => round.update_round_end(&rules, names, frame, out!()),
        4 => round.show_playoff_message(&rules, out!()),
        5 => round.check_race_finished(&mut cars),
        6..=9 => {
            let c = function as usize - 6;
            placed = round.respawn_car(c, &rules, player, cam.arrived, &mut cars);
        }
        10 => round.check_all_cars_out(player, &cars),
        11..=14 if !active[function as usize - 11] => {}
        11..=14 => draw(function as usize - 11, &cam, &mut cars, &mut round, frame),
        _ => camera_step(&mut cam, &cars, &round),
    }
    m.set_cars(&cars);
    m.set_round(&round);
    m.set_camera(&cam);
    for c in (0..4).filter(|c| placed & 1 << c != 0) {
        m.set(0x80ff3 + 2 * c, 0);
        m.set(0x8103b + 2 * c, 0);
    }
    m.set(0x806a6, frame);
    m.set(0x82cfb, speech.delay);
    let s = rng.state();
    m.set(0x806c4, s.0 as u16 | (s.1 as u16) << 8);
    m.0[0x806c6 - LO] = s.2;
    log.extend(events.iter().map(|e| format!("{e:x?}")));
    log.extend(sprites.iter().map(|s| format!("{} {} {:x} {:x}", s.x, s.y, s.shape, s.layer)));
    going
}
