//! Rounds: the races of 2, 3 and 4 players (also head-to-head and team mode), in which a car that
//! falls too far behind is out, the winner of the round scores, and all cars start again together.
//!
//! A round goes through these steps, all counted by [`RoundState::round_over`]:
//! 1. [`RoundState::check_round_won`] finds the winner and sets it to 1; the cars freeze.
//! 2. [`RoundState::update_round_end`] adds 4 each tick and decides whether the race is won too.
//! 3. [`RoundState::update_round_score`] sends every car away at 0x2bd, moves the score lights and
//!    clears it.
//! 4. [`RoundState::respawn_car`] puts the cars on the respawn line and waits for the camera.

// mm2_fn 0x33a8a  check_round_won
// mm2_fn 0x340d4  find_last_car_4p
// mm2_fn 0x34511  find_last_car_3p
// mm2_fn 0x34216  get_wrapped_progress_4p
// mm2_fn 0x3463d  get_wrapped_progress_3p
// mm2_fn 0x35cb7  check_all_cars_out
// mm2_fn 0x37d6b  check_race_finished (more than one player)
// mm2_fn 0x39c50  show_playoff_message
// mm2_fn 0x39d1c  update_round_end
// mm2_fn 0x38831  update_round_score
// mm2_fn 0x32d9d  respawn_car_p1
// mm2_fn 0x33321  respawn_car_p2
// mm2_fn 0x33572  respawn_car_p3
// mm2_fn 0x33783  respawn_car_p4

use super::car::{CarState, Cars};
use super::race::SfxEvent;
use super::respawn::place_car;
use super::speech::Speech;
use super::track_code::TrackSprite;
use super::MAX_CARS;
use crate::rng::Rng;

/// `car_state` from which a car no longer drives.
const CRASHED: i16 = 0x20;
/// End states of falling and of exploding; the car can come back.
const FALLEN: u16 = 0x33;
const EXPLODED: u16 = 0x41;
/// First state of the car that lost the round.
const LOST: u16 = 0x34;
/// First and last state while a car appears again.
const APPEARING: u16 = 0x42;
const APPEARED: u16 = 0x48;
/// First and last state of a car that is out in a race of 3 or 4 players.
const OUT: u16 = 0x49;
const OUT_DONE: u16 = 0x4f;

/// What the round rules need to know about the race. None of it changes during a race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules<'a> {
    /// `num_players` (`0x8166b`), computer cars not counted; 2 in head-to-head.
    pub players: u16,
    /// `team_mode` (`0x8164b`): cars 1 and 3 against 2 and 4.
    pub team_mode: bool,
    /// `head_to_head_vs_cpu` (`0x81715`).
    pub head_to_head: bool,
    /// `time_trial_mode` (`0x81711`).
    pub time_trial: bool,
    /// `track_number` (`0x8162f`).
    pub track: u16,
    /// Size of the view (`0x82cc9`, `0x82ccb`).
    pub view: (i16, i16),
    /// The respawn lines of the track ([`super::respawn::load_respawn_lines`]).
    pub lines: Option<&'a [u8]>,
}

/// Where the rules send sounds, speech and pictures.
pub struct Output<'a> {
    pub rng: &'a mut Rng,
    pub speech: &'a mut Speech,
    pub events: &'a mut Vec<SfxEvent>,
    pub sprites: &'a mut Vec<TrackSprite>,
}

/// The shared words of a round. Cars are counted from 1 except in `round_winner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundState {
    /// `0x8161b`: 0 while the round runs, then how far its end has got.
    pub round_over: u16,
    /// `0x8161d`: the winner, counted from 0.
    pub round_winner: u16,
    /// `0x8161f`, `0x81623`, `0x81625`: the cars in the order they went out, 0 = none yet.
    pub round_first_out: u16,
    pub round_second_out: u16,
    pub round_out_order: u16,
    /// `0x81621`: the car that decides where the next round starts, 0 once used. It is the winner,
    /// but in a race of 2 it is only a mark.
    pub round_rank: u16,
    /// `0x81627`: ticks to wait before looking for a car left behind; also marks that the cars
    /// stand at the respawn line.
    pub left_behind_pause: u16,
    /// `0x816d7`.
    pub pocket_launch_active: u16,
    /// Seam of [`super::track::reset_pockets`].
    pub reset_home: (i16, i16, i16, i16),

    /// `0x8112d`: every player's car is off the road.
    pub all_out: bool,
    /// `0x8112f`: the cars are placed and the camera is on its way to them.
    pub new_round_pending: bool,
    /// `0x82ca7`: moves the cars to other places on the respawn line from round to round.
    pub respawn_order: u16,
    /// `0x8162d`: 0, or who won the race (counted from 1; a team in team mode).
    pub race_result: u16,
    /// `0x8162b`: 0, or how far the play-off sign has moved in.
    pub playoff: u16,
    /// `0x82d15`: `race_frame` when the last round ended.
    pub last_round_frame: u16,
    /// `0x80d09`: score of 2 players or teams; 1 and 7 are a win away.
    pub team_score: u16,
    /// `0x80d0b`: score of each car with 3 or 4 players.
    pub player_scores: [u16; MAX_CARS],
    /// `0x80f87`: in view, without the margin `CarState::on_screen` allows.
    pub in_view: [bool; MAX_CARS],
    /// `0x810a7`: where the car's shadow is on the screen.
    pub screen_pos: [(i16, i16); MAX_CARS],
}

impl Default for RoundState {
    fn default() -> Self {
        RoundState {
            round_over: 0,
            round_winner: 0,
            round_first_out: 0,
            round_second_out: 0,
            round_out_order: 0,
            round_rank: 0,
            left_behind_pause: 0,
            pocket_launch_active: 0,
            reset_home: (0, 0, 0, 0),
            all_out: false,
            new_round_pending: false,
            respawn_order: 0,
            race_result: 0,
            playoff: 0,
            last_round_frame: 0xfffc,
            team_score: 4,
            player_scores: [0; MAX_CARS],
            in_view: [true; MAX_CARS],
            screen_pos: [(0, 0); MAX_CARS],
        }
    }
}

/// Index of a car number; anything but 1, 2, 3 is car 4, as in the original's comparisons.
fn index(car: u16) -> usize {
    match car {
        1..=3 => car as usize - 1,
        _ => 3,
    }
}

fn crashed(car: &CarState) -> bool {
    car.state as i16 >= CRASHED
}

/// The distance numbers of the cars, made comparable around the finish line: if a car is at 0x8c
/// or more, all get 0xb4 added (`0x34216`, `0x3463d`, `0x346d4`). For the last car the limit is
/// 0x8d. The original has a mistake here: everything below 0x4c then counts as ahead of the cars
/// near the line, even a car half a lap behind.
fn wrapped_progress(cars: &Cars, n: usize, counts: impl Fn(usize) -> bool) -> [u16; MAX_CARS] {
    let p: [u16; MAX_CARS] = std::array::from_fn(|c| cars[c].progress & 0xff);
    let near_line = (0..n).any(|c| counts(c) && p[c] >= if c == n - 1 { 0x8d } else { 0x8c });
    if near_line { p.map(|p| (p + 0xb4) & 0xff) } else { p }
}

impl RoundState {
    /// The scores at the start of a race (`0x187c6`, `0x18878`).
    pub fn new(players: u16) -> Self {
        let player_scores = match players {
            3 => [4, 4, 4, 0],
            4 => [6; 4],
            _ => [0; 4],
        };
        RoundState { player_scores, ..Default::default() }
    }

    fn is_out(&self, c: usize) -> bool {
        let car = c as u16 + 1;
        self.round_first_out == car || self.round_second_out == car
    }

    fn show(&mut self, cars: &mut Cars, c: usize) {
        cars[c].on_screen = 1;
        self.in_view[c] = true;
    }

    fn win(&mut self, winner: usize) {
        self.round_over = 1;
        self.round_winner = winner as u16;
        self.round_rank = winner as u16 + 1;
    }

    // ── Who won the round? ──────────────────────────────────────────────────────────────────

    /// `check_round_won` (`0x33a8a`).
    pub fn check_round_won(&mut self, rules: &Rules, cars: &mut Cars, events: &mut Vec<SfxEvent>) {
        if self.left_behind_pause != 0 {
            self.left_behind_pause -= 1;
        } else if rules.players != 1 && self.round_over == 0 {
            match rules.players {
                2 => self.check_2p(cars),
                3 => self.check_3p_4p(3, false, cars, events),
                _ => self.check_3p_4p(4, rules.team_mode, cars, events),
            }
        }
    }

    /// `0x346bc`. Only car 1 is asked whether it is in view: the camera is always between the two.
    fn check_2p(&mut self, cars: &mut Cars) {
        if cars[0].on_screen != 0 {
            return;
        }
        let p = wrapped_progress(cars, 2, |_| true);
        let winner = usize::from(p[1] > p[0]);
        let loser = 1 - winner;
        if crashed(&cars[winner]) {
            return;
        }
        if cars[winner].laps_left == 0 {
            self.race_result = winner as u16 + 1;
        }
        self.win(winner);
        cars[loser].state = LOST;
        cars[loser].direction = LOST;
    }

    /// `0x33ac9` (4 players) and `0x342f2` (3).
    fn check_3p_4p(&mut self, n: usize, team_mode: bool, cars: &mut Cars, events: &mut Vec<SfxEvent>) {
        for nth in 0..n - 2 {
            if [self.round_first_out, self.round_second_out][nth] != 0 {
                continue;
            }
            if self.new_round_pending {
                return;
            }
            let Some(last) = self.find_last_car(n, cars) else { return };
            if (cars[last].state as i16) < OUT as i16 {
                cars[last].state = OUT;
            }
            *[&mut self.round_first_out, &mut self.round_second_out][nth] = last as u16 + 1;
            self.left_behind_pause = 4;
            events.push(SfxEvent::PlaySfx(0x58));
            return;
        }

        let p = wrapped_progress(cars, n, |c| !self.is_out(c));
        // The other car on the road; if there is none, the last car.
        let other = |c: usize| {
            let mut others = (0..n).filter(|&o| o != c);
            let last = if c == n - 1 { n - 2 } else { n - 1 };
            others.find(|&o| !self.is_out(o)).unwrap_or(last)
        };
        // 0x33b02: with one team off the road, its opponents need not be out of view.
        let team_left = match self.round_first_out + self.round_second_out {
            4 if team_mode => Some(if p[3] > p[1] { 3 } else { 1 }),
            6 if team_mode => Some(if p[2] > p[0] { 2 } else { 0 }),
            _ => None,
        };
        let winner = team_left.or_else(|| {
            (0..n).find(|&c| {
                !self.is_out(c) && !crashed(&cars[c]) && cars[c].on_screen == 0 && p[other(c)] <= p[c]
            })
        });
        let Some(winner) = winner else { return };
        let loser = other(winner);
        if team_left.is_none() {
            cars[loser].state = LOST;
        }
        if n == 4 {
            self.round_out_order = loser as u16 + 1;
        }
        self.win(winner);
    }

    /// `find_last_car_4p` (`0x340d4`), `find_last_car_3p` (`0x34511`): the car furthest back, once
    /// two of them are out of view.
    fn find_last_car(&self, n: usize, cars: &Cars) -> Option<usize> {
        let unseen = (0..n).filter(|&c| !self.is_out(c) && !self.in_view[c]).count();
        if unseen < 2 {
            return None;
        }
        let p = wrapped_progress(cars, n, |c| !self.is_out(c));
        let mut order: [usize; MAX_CARS] = [0, 1, 2, 3];
        order[..n].sort_by_key(|&c| p[c]);
        order[..n].iter().copied().find(|&c| {
            let (x, y) = self.screen_pos[c];
            let well_in_view = self.in_view[c] && (0x99..0x188).contains(&x) && (0x99..0x124).contains(&y);
            !well_in_view && !self.is_out(c)
        })
    }

    /// `check_all_cars_out` (`0x35cb7`).
    pub fn check_all_cars_out(&mut self, player: impl Fn(usize) -> bool, cars: &Cars) {
        self.all_out = (0..MAX_CARS).filter(|&c| player(c)).all(|c| crashed(&cars[c]));
    }

    // ── The end of a round and of the race ──────────────────────────────────────────────────

    /// `check_race_finished` (`0x37d6b`) with 2 players: the first car to finish its last lap ends
    /// the race; the score says who has won, not the car. At an even score a play-off follows.
    /// Not modelled: the picture that counts the laps.
    pub fn check_race_finished(&mut self, cars: &mut Cars) {
        // For car 4 the original tests the laps of car 1.
        let laps = [0, 1, 2, 0].map(|c| cars[c].laps_left);
        if !(0..MAX_CARS).any(|c| cars[c].progress & 0xff == 0 && laps[c] == 0) {
            return;
        }
        if self.team_score == 4 {
            if self.playoff == 0 {
                self.playoff = 1;
            }
            return;
        }
        cars[0].laps_left = 0;
        if self.race_result == 0 {
            let winner = usize::from(self.team_score < 4);
            self.race_result = winner as u16 + 1;
            self.round_over = 1;
            self.round_winner = winner as u16;
            cars[1 - winner].state = LOST;
        }
    }

    /// `show_playoff_message` (`0x39c50`).
    pub fn show_playoff_message(&mut self, rules: &Rules, out: &mut Output) {
        if self.playoff == 0 {
            return;
        }
        if self.playoff == 1 {
            out.speech.say(0x137, out.events);
            out.events.push(SfxEvent::PlayMusic(0x8b));
        }
        if self.playoff as i16 >= 0 {
            self.playoff = self.playoff.wrapping_add(4);
        }
        if self.round_over != 0 {
            self.playoff = 0x160;
        }
        if self.race_result == 0 {
            let x = slide(self.playoff as i16, 0x15c, 0xc8) + 0x60 - centre(rules);
            let y = rules.view.1 + 0x4c;
            out.sprites.push(TrackSprite { x, y, shape: 0x25, layer: 0, car: 0xffff });
        }
    }

    /// `update_round_end` (`0x39d1c`): comment on the round, decide the race, slide the winner's
    /// name in. `names` holds the driver of each car.
    pub fn update_round_end(
        &mut self,
        rules: &Rules,
        names: &[[u8; 6]; MAX_CARS],
        race_frame: u16,
        out: &mut Output,
    ) {
        if self.round_over == 0 {
            return;
        }
        if self.round_over == 1 {
            self.comment(rules, race_frame, out);
            self.last_round_frame = race_frame;
            out.events.push(SfxEvent::PlaySfx(0xa6));
        }
        let step = self.round_over as i16;
        self.round_over = advance_round_over(step, self.race_result != 0) as u16;
        if self.race_result == 0 {
            self.race_result = self.race_winner(rules);
        }

        let x = slide(step, 0x154, 0xc0) + 0x58 - centre(rules);
        let y = (((rules.view.1 as u16) >> 1) + 0x90) as i16;
        let shape = if self.race_result != 0 { 0x23 } else { 0x22 };
        out.sprites.push(TrackSprite { x, y, shape, layer: 0x10, car: 0xffff });
        if rules.track as i16 > 0x36 {
            return;
        }
        let name = match (rules.team_mode && self.race_result != 0, self.round_winner) {
            (true, 0 | 2) => b"RED   ",
            (true, _) => b"BLUE  ",
            (false, w) => &names[w as usize & 3],
        };
        let spaces = name.iter().filter(|&&ch| ch == b' ').count() as i16;
        for (i, &ch) in name.iter().enumerate().filter(|(_, &ch)| ch != b' ') {
            let x = x + 0x18 + 4 * spaces + 8 * i as i16;
            let shape = ch.wrapping_sub(0x41).wrapping_add(0x27) as u16;
            out.sprites.push(TrackSprite { x, y: y + 0x1c, shape, layer: 0x10, car: 0xffff });
        }
    }

    /// `0x39d35..0x39e02`: what the commentator says about the round. Each choice draws a race
    /// random number even when nothing is said.
    fn comment(&self, rules: &Rules, race_frame: u16, out: &mut Output) {
        let cpu_won = rules.head_to_head && self.round_winner == 1;
        let race_point = if self.round_winner == 1 { 2 } else { 6 };
        let since = race_frame.wrapping_sub(self.last_round_frame) as i16;
        let (first, choices) = if cpu_won {
            (0x12c, 4)
        } else if rules.players == 2 && self.team_score == race_point {
            if rules.head_to_head {
                return;
            }
            (0x138, 2)
        } else if since <= 0x12c {
            (0x13c, 2)
        } else if since >= 0x258 {
            (0x13e, 2)
        } else {
            let r = out.rng.next_u8();
            if r as i8 <= 0xc0u8 as i8 {
                out.speech.say(0x130 + (r & 3) as u16, out.events);
            }
            return;
        };
        let r = out.rng.next_u8() as u16;
        out.speech.say(first + r % choices, out.events);
    }

    /// `0x39e72..0x3a02f`: has the winner of this round won the race? The scores are still those
    /// from before the round.
    fn race_winner(&self, rules: &Rules) -> u16 {
        let w = self.round_winner;
        let score = |w: u16| self.player_scores.get(w as usize).map_or(0, |&s| s as i16);
        let won = |yes: bool| if yes { w % 4 + 1 } else { 0 };
        if rules.team_mode || rules.players == 2 {
            match (self.team_score, w) {
                (1, 1 | 3) => 2,
                (7, 0 | 2) => 1,
                _ => 0,
            }
        } else if rules.players == 3 {
            won(w < 3 && score(w) == 1)
        } else {
            won(w < 8 && score(w % 4) >= 10)
        }
    }

    /// `update_round_score` (`0x38831`).
    pub fn update_round_score(&mut self, rules: &Rules, cars: &mut Cars) {
        if rules.players == 1 || self.round_over == 0 {
            return;
        }
        let n = rules.players.min(4) as usize;
        let winner = self.round_winner as usize;
        match self.round_over {
            0x259 => {
                if n > 2 {
                    self.respawn_order += 1;
                }
                cars[winner.min(n - 1)].state = LOST;
            }
            0x2bd => {
                let gone = if n == 2 { 2 } else { MAX_CARS };
                for car in &mut cars[..gone] {
                    (car.state, car.direction) = (FALLEN, FALLEN);
                }
                match n {
                    2 => self.score_2p(cars),
                    3 => self.score_3p(cars),
                    _ => self.score_4p(rules.team_mode, cars),
                }
                self.round_over = 0;
                self.left_behind_pause = 10;
            }
            // The winner spins until it is sent away, hopping if it stands on the ground.
            over => {
                let car = &mut cars[winner.min(n - 1)];
                car.direction = (car.direction + 1) & 0x1f;
                if (over as i16) < 0x14 {
                    car.state = car.direction;
                }
                if car.height == 0 && car.vertical_speed == 0 {
                    car.vertical_speed = 0x14;
                }
            }
        }
    }

    fn score_2p(&mut self, cars: &mut Cars) {
        let change = if self.round_winner == 0 { 1 } else { -1 };
        self.team_score = self.team_score.wrapping_add_signed(change);
        for car in &mut cars[..2] {
            car.on_screen = 1; // the original leaves `in_view` alone here
        }
    }

    fn score_3p(&mut self, cars: &mut Cars) {
        let scores = &mut self.player_scores;
        let first_out = index(self.round_first_out).min(2);
        let winner = match self.round_winner {
            w @ 1..=2 => w as usize,
            _ => 0,
        };
        scores[first_out] = scores[first_out].wrapping_add(1);
        scores[winner] = scores[winner].wrapping_sub(1);
        share_position(cars, winner, 3);
        for c in 0..3 {
            self.show(cars, c);
        }
        self.round_first_out = 0;
    }

    fn score_4p(&mut self, team_mode: bool, cars: &mut Cars) {
        let scores = &mut self.player_scores;
        let mut add = |car: usize, change: i16| {
            // The original limits only the point for the second place, which is the only +1.
            if change != 1 || scores[car] != 11 {
                scores[car] = scores[car].wrapping_add_signed(change);
            }
        };
        add(index(self.round_second_out), -1);
        add(index(self.round_out_order), 1);
        add(index(self.round_first_out), -2);
        let winner = match self.round_rank {
            car @ 2..=4 => car as usize - 1,
            _ => 0,
        };
        if !team_mode {
            add(winner, 2);
        }
        self.team_score = self.team_score.wrapping_add_signed(if winner % 2 == 0 { 1 } else { -1 });
        share_position(cars, winner, 4);
        for c in 0..MAX_CARS {
            self.show(cars, c);
        }
        (self.round_first_out, self.round_second_out, self.round_out_order) = (0, 0, 0);
    }

    // ── Putting cars back on the road ───────────────────────────────────────────────────────

    /// `respawn_car_p1` (`0x32d9d`) to `respawn_car_p4` (`0x33783`). Car 1 also starts the next
    /// round when all cars are off the road. Returns the cars that were placed, bit 0 = car 1:
    /// their pocket timer (`0x80ff3`) and hot counter (`0x8103b`) start again at 0.
    pub fn respawn_car(
        &mut self,
        c: usize,
        rules: &Rules,
        player: impl Fn(usize) -> bool,
        camera_arrived: bool,
        cars: &mut Cars,
    ) -> u8 {
        match cars[c].state {
            APPEARED => {
                let car = &mut cars[c];
                car.state = 0;
                car.direction = (car.progress >> 6) & 0x1c;
                car.slide_angle = car.direction << 5;
                self.show(cars, c);
                return 0;
            }
            FALLEN | EXPLODED => {}
            OUT_DONE if c == 0 => {}
            _ => return 0,
        }
        match c {
            0 if (rules.head_to_head || rules.players != 1) && self.all_out => {
                return self.start_round(rules, player, camera_arrived, cars);
            }
            0 if self.is_out(0) => return 0,
            0 => {}
            2 if self.all_out && !rules.time_trial => return 0,
            1 | 3 if self.all_out => return 0,
            _ if self.round_second_out == c as u16 + 1 => return 0,
            _ => {}
        }
        place_car(cars, c, rules, &mut self.respawn_order);
        appear(&mut cars[c]);
        1 << c
    }

    /// `0x32df5..0x3310a`.
    fn start_round(
        &mut self,
        rules: &Rules,
        player: impl Fn(usize) -> bool,
        camera_arrived: bool,
        cars: &mut Cars,
    ) -> u8 {
        let mut waiting = (1..MAX_CARS).filter(|&c| player(c) && (cars[c].state as i16) < OUT as i16);
        if !waiting.all(|c| matches!(cars[c].state, FALLEN | EXPLODED)) {
            return 0;
        }
        if self.left_behind_pause == 0 {
            if !camera_arrived {
                return 0;
            }
            if self.new_round_pending {
                self.new_round_pending = false;
                for c in (0..MAX_CARS).filter(|&c| !self.is_out(c)) {
                    appear(&mut cars[c]);
                }
                return 0;
            }
        }

        // 0x32e52
        let from = if self.round_rank != 0 {
            self.round_rank = 0;
            match self.round_winner {
                w @ 0..=2 => w as usize,
                _ => 3,
            }
        } else {
            // The first car still in the race.
            match (self.round_second_out, self.round_first_out) {
                (1, 2) | (2, 1) => 2,
                (1, _) | (_, 1) => 1,
                _ => 0,
            }
        };
        let CarState { progress, seg_a, seg_b, .. } = cars[from];
        for car in cars.iter_mut() {
            (car.progress, car.seg_a, car.seg_b) = (progress, seg_a, seg_b);
        }
        for c in 0..MAX_CARS {
            place_car(cars, c, rules, &mut self.respawn_order);
        }
        let CarState { progress, laps_left, checkpoints, .. } = cars[0];
        for car in cars.iter_mut() {
            (car.progress, car.laps_left, car.checkpoints) = (progress, laps_left, checkpoints);
        }
        self.left_behind_pause = 1;
        self.new_round_pending = true;
        0xf
    }
}

/// `0x3301a`: stand still and start the animation of a car that appears.
fn appear(car: &mut CarState) {
    (car.state, car.direction) = (APPEARING, APPEARING);
    (car.speed, car.height, car.vertical_speed) = (0, 0, 0);
}

/// The first `n` cars take over where car `from` is in the race.
fn share_position(cars: &mut Cars, from: usize, n: usize) {
    let CarState { progress, seg_a, seg_b, laps_left, checkpoints, .. } = cars[from];
    for car in &mut cars[..n] {
        (car.progress, car.seg_a, car.seg_b) = (progress, seg_a, seg_b);
        (car.laps_left, car.checkpoints) = (laps_left, checkpoints);
    }
}

/// The two signs slide in, stand in the middle until `leave` and slide out.
fn slide(step: i16, leave: i16, stood: i16) -> i16 {
    match step {
        i16::MIN..=0x94 => step,
        _ if step <= leave => 0x94,
        _ => step - stood,
    }
}

/// Half of what the view is narrower than 320 pixels.
fn centre(rules: &Rules) -> i16 {
    ((0x140u16.wrapping_sub(rules.view.0 as u16)) >> 1) as i16
}

/// `0x39e1b..0x39e53`: `round_over` goes up by 4, or by 1 while the winner of the race is shown.
pub fn advance_round_over(round_over: i16, race_won: bool) -> i16 {
    round_over + if race_won && (0x95..=0x154).contains(&round_over) { 1 } else { 4 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(players: u16) -> Rules<'static> {
        Rules { players, view: (320, 224), ..Default::default() }
    }

    /// Cars at these places on the track, all out of view.
    fn cars(progress: [u16; MAX_CARS]) -> Cars {
        progress.map(|progress| CarState { progress, laps_left: 3, state: 5, ..Default::default() })
    }

    fn check(round: &mut RoundState, rules: &Rules, cars: &mut Cars) -> Vec<SfxEvent> {
        let mut events = Vec::new();
        round.check_round_won(rules, cars, &mut events);
        events
    }

    #[test]
    fn two_players_the_car_in_front_wins() {
        let (mut r, mut c) = (RoundState::new(2), cars([10, 90, 0, 0]));
        c[0].on_screen = 1;
        check(&mut r, &rules(2), &mut c);
        assert_eq!(r.round_over, 0, "nobody has won while car 1 is in view");
        c[0].on_screen = 0;
        check(&mut r, &rules(2), &mut c);
        assert_eq!((r.round_over, r.round_winner, c[0].state), (1, 1, 0x34));
    }

    #[test]
    fn near_the_finish_line_a_car_that_is_behind_can_win() {
        // 0x92 becomes 0x46 and 0x10 becomes 0xc4: car 2 is just past the line, which is right.
        let (mut r, mut c) = (RoundState::new(2), cars([0x92, 0x10, 0, 0]));
        check(&mut r, &rules(2), &mut c);
        assert_eq!(r.round_winner, 1);
        // But 0x4b + 0xb4 = 0xff counts as ahead too, although 0x4b is far behind 0x92.
        let (mut r, mut c) = (RoundState::new(2), cars([0x92, 0x4b, 0, 0]));
        check(&mut r, &rules(2), &mut c);
        assert_eq!(r.round_winner, 1, "car 2 is half a lap behind and wins");
    }

    #[test]
    fn four_players_go_out_one_by_one() {
        let (mut r, mut c) = (RoundState::new(4), cars([40, 10, 30, 20]));
        assert_eq!(check(&mut r, &rules(4), &mut c), [], "all cars are in view");
        r.in_view = [false; 4];
        assert_eq!(check(&mut r, &rules(4), &mut c), [SfxEvent::PlaySfx(0x58)]);
        assert_eq!((r.round_first_out, c[1].state), (2, 0x49));
        for _ in 0..4 {
            check(&mut r, &rules(4), &mut c);
            assert_eq!(r.round_second_out, 0, "a pause of 4 ticks");
        }
        check(&mut r, &rules(4), &mut c);
        assert_eq!(r.round_second_out, 4);
        for _ in 0..5 {
            check(&mut r, &rules(4), &mut c);
        }
        assert_eq!((r.round_over, r.round_winner, r.round_out_order), (1, 0, 3));

        r.round_over = 0x2bd;
        r.update_round_score(&rules(4), &mut c);
        assert_eq!(r.player_scores, [8, 4, 7, 5]);
        assert!(c.iter().all(|car| car.progress == 40 && car.state == 0x33));
    }

    #[test]
    fn a_team_wins_when_the_other_has_no_car_left() {
        let team = Rules { team_mode: true, ..rules(4) };
        let (mut r, mut c) = (RoundState::new(4), cars([40, 10, 50, 20]));
        (r.round_first_out, r.round_second_out) = (2, 4);
        c.iter_mut().for_each(|car| car.on_screen = 1);
        check(&mut r, &team, &mut c);
        assert_eq!((r.round_over, r.round_winner, r.round_out_order), (1, 2, 1));
        assert_eq!(c[0].state, 5, "the partner is not sent away");
    }

    #[test]
    fn the_score_decides_the_race() {
        let mut r = RoundState { team_score: 7, round_winner: 0, ..RoundState::new(2) };
        assert_eq!(r.race_winner(&rules(2)), 1);
        r.round_winner = 1;
        assert_eq!(r.race_winner(&rules(2)), 0);
        let r = RoundState { player_scores: [4, 1, 7, 0], round_winner: 1, ..RoundState::new(3) };
        assert_eq!(r.race_winner(&rules(3)), 2);
        let mut r = RoundState { player_scores: [6, 0, 0, 10], round_winner: 3, ..RoundState::new(4) };
        assert_eq!(r.race_winner(&rules(4)), 4);
        r.player_scores[3] = 9;
        assert_eq!(r.race_winner(&rules(4)), 0);
    }

    #[test]
    fn two_players_with_equal_score_get_a_play_off() {
        let (mut r, mut c) = (RoundState::new(2), cars([0; 4]));
        c[1].laps_left = 0;
        r.check_race_finished(&mut c);
        assert_eq!((r.playoff, r.race_result), (1, 0));
        r.team_score = 3;
        r.check_race_finished(&mut c);
        assert_eq!((r.race_result, r.round_winner, c[0].state), (2, 1, 0x34));
    }

    #[test]
    fn a_round_starts_again_when_all_cars_are_away_and_the_camera_is_there() {
        let (mut r, mut c) = (RoundState::new(2), cars([40, 80, 0, 0]));
        let player = |c| c < 2;
        (r.round_winner, r.round_rank) = (1, 2);
        c[0].state = 0x33;
        c[1].state = 0x33;
        r.check_all_cars_out(player, &c);
        assert_eq!(r.respawn_car(0, &rules(2), player, false, &mut c), 0, "the camera is on its way");
        assert_eq!(r.respawn_car(1, &rules(2), player, false, &mut c), 0, "car 2 waits for car 1");
        assert_eq!(r.respawn_car(0, &rules(2), player, true, &mut c), 0xf);
        assert_eq!((c[0].progress, c[0].state, r.new_round_pending), (c[1].progress, 0x33, true));
        r.left_behind_pause = 0; // check_round_won counts it down
        r.respawn_car(0, &rules(2), player, true, &mut c);
        assert_eq!((c[0].state, c[1].state, r.new_round_pending), (0x42, 0x42, false));
    }

    #[test]
    fn the_winner_of_a_race_is_shown_longer() {
        assert_eq!(advance_round_over(1, true), 5);
        assert_eq!(advance_round_over(0x100, true), 0x101);
        assert_eq!(advance_round_over(0x100, false), 0x104);
        assert_eq!(advance_round_over(0x200, true), 0x204);
    }
}
