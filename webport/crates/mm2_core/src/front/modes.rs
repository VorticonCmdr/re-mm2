//! What follows the main menu: all modes with their rules, the title screen of a race and the
//! race itself (`0x127f0`-`0x13e29`, `0x1fe9f`-`0x20c9d`).

use super::menus::Reopen;
use super::screen::SHEET;
use super::*;
use crate::sim::builtin_track::{MAP, START_PICTURE};

/// `0x77eb2`: 25 races of 14 bytes: track, three drivers, the driver in place of the player's
/// own one, and where the values of the computer drivers are.
const CHALLENGE_RACES: usize = 0x77eb2;
const TRACK_LIST: usize = 0x600bc;
/// The part of [`super::screen::Sheet::px`] that a race uses for its map.
const MEMORY: std::ops::Range<usize> = MAP - SHEET..START_PICTURE - SHEET;
const RACES: i32 = 0x19;
/// Tracks from here on belong to the bonus race.
const BONUS_TRACKS: i32 = 0x37;

/// `run_party_play`: the drivers left in each round (`0x82b79`): 16, 8, 4, 2 and the winner.
pub(super) struct Knockout {
    /// `0x82b4d`.
    entrants: i32,
    slots: [i32; 32],
    /// `0x82b4f`: 0 is the round of 16.
    round: usize,
    /// `0x82bc7`: the round as the title shows it.
    round_name: i32,
    /// `0x82b55`: the match of the round.
    pair: usize,
    /// `0x82bb9`, `0x82bbb`.
    playing: (i32, i32),
}

impl Default for Knockout {
    fn default() -> Self {
        Knockout { entrants: 0, slots: [NONE; 32], round: 0, round_name: 0, pair: 0, playing: (0, 0) }
    }
}

/// The first slot of each round.
const ROUNDS: [usize; 5] = [0, 16, 24, 28, 30];

impl Front {
    // ---- the race

    /// `run_race` (`0x13da8`) and `run_bonus_race` (`0x149d0`), run by the host.
    // mm2_fn 0x13da8
    pub(super) async fn race(&mut self) {
        self.fade_out().await;
        if !self.demo_mode && self.effects && self.sound {
            while self.ticks.wrapping_sub(self.ready_song) < 0x8c {
                self.wait().await;
            }
        }
        self.start_race(false).await;
        // The CD music fades while the last picture stays (`0x13de0`).
        let ticks = match self.cd_volume {
            1 => 52,
            2 => 33,
            _ => 17,
        };
        for _ in 0..ticks {
            self.wait().await;
        }
    }

    // mm2_fn 0x149fa
    async fn bonus_race(&mut self) {
        self.stop_sounds();
        self.music(0x82);
        self.fade_out().await;
        while self.sound && self.ticks.wrapping_sub(self.ready_song) < 0x8c {
            self.wait().await;
        }
        self.start_race(true).await;
        if self.outcome.bonus_won {
            self.lives += 1;
        }
    }

    async fn start_race(&mut self, bonus: bool) {
        let mut cpu_values = [[0; 9]; 3];
        if self.cpu_params != 0 {
            for (n, v) in cpu_values.iter_mut().flatten().enumerate() {
                *v = self.exe.w(self.cpu_params + n * 2) as i16;
            }
        }
        let records = self.time_trial.then(|| {
            self.trial.records.map(|r| [r[0], r[1], r[2], r[3], r[4], r[5]])
        });
        let setup = RaceSetup {
            track: self.track as u16,
            bonus,
            num_players: self.humans as u16,
            drivers: [0, 1, 2, 3].map(|n| self.grid[n] as u16),
            names: [0, 1, 2, 3].map(|n| match self.grid[n] {
                driver @ 0..16 => self.driver_name(driver).try_into().unwrap_or(*b"      "),
                _ => *b"      ",
            }),
            cpu_values,
            time_trial: self.time_trial,
            laps: self.laps as u16,
            against_cpu: self.against_cpu,
            turn: (self.trial.turn as u16, self.players as u16),
            team_mode: self.team,
            wait_for_third: self.wait_for_third,
            level: self.level as u16,
            early_win_allowed: self.early_win_allowed,
            demo_frames: self.demo_mode.then_some(self.demo_frames as u16),
            course: self.course.as_ref().filter(|_| self.kit != 0).map(|c| c.0),
            ghost: if self.time_trial { self.trial.ghost.take() } else { None },
            last_pair: self.trial.last_pair,
            records,
            view: (self.saved_w(0x98a18) as u16, self.saved_w(0x98a1a) as u16),
            control_sets: [0, 2, 4, 6].map(|n| self.saved_w(0x98a10 + n) as u16),
            memory: self.s.sheet.px[MEMORY].to_vec(),
        };
        self.ask(Request::Race(Box::new(setup))).await;
        let (outcome, fb) = self.host(|l| (std::mem::take(&mut l.outcome), l.fb.take()));
        if !outcome.memory.is_empty() {
            self.s.sheet.px[MEMORY].copy_from_slice(&outcome.memory);
        }
        if let Some(fb) = fb {
            self.s.keep(fb);
        }
        if let Some(&[.., keys, ticks]) = outcome.recording.as_deref() {
            self.trial.last_pair = [keys, ticks];
        }
        self.escape = outcome.escaped;
        let (a, b, c) = outcome.random;
        self.rng = Rng::from_state(a, b, c);
        self.outcome = outcome;
        self.effects = true;
    }

    // ---- the main menu's choice

    /// `main_menu_loop` (`0x127f0`): until the game is left.
    // mm2_fn 0x127f0
    pub(super) async fn main_loop(&mut self) -> Flow {
        loop {
            self.effects = true;
            self.reset_menu_state();
            self.main_menu(Reopen::Main).await;
            loop {
                if self.quit {
                    return Ok(());
                }
                if self.escape {
                    break;
                }
                self.players = 2;
                if self.kit == 0 {
                    self.start_mode().await?;
                    break;
                }
                // Back in the kit's menu, unless the main menu follows.
                if !self.start_kit().await? {
                    break;
                }
                self.kit = 1;
                self.main_menu(Reopen::Kit).await;
            }
        }
    }

    /// `reset_menu_state` (`0x15139`).
    // mm2_fn 0x15139
    fn reset_menu_state(&mut self) {
        self.stop_sounds();
        self.music(0x79);
        self.party = false;
        self.wait_for_third = false;
        self.demo_mode = false;
        self.demo_ran = false;
        self.demo_frames = 0;
        self.league.seasons = 0;
        self.list_index = 0;
        self.trial.laps_chosen = false;
        self.against_cpu = false;
        self.early_win_allowed = false;
        self.to_grid = false;
        self.tournament_end = false;
        self.choosing_tournament = false;
        self.level = 0;
        self.team = false;
        self.time_trial = false;
        self.lives = 2;
    }

    /// The way from the main menu's items (`0x12bbb`).
    async fn start_mode(&mut self) -> Flow {
        match self.sel {
            5 => return self.party_play().await,
            6 => {
                self.players = 1;
                return self.view_statistics().await;
            }
            0..=3 => self.humans = self.sel + 1,
            _ => {
                self.team = true;
                self.humans = 4;
            }
        }
        self.players = self.humans;
        self.controls_menu().await;
        if self.escape {
            return Ok(());
        }
        if self.players == 1 {
            return self.one_player().await;
        }
        self.race_kind = 4;
        self.tournament_menu().await;
        if self.escape {
            return Ok(());
        }
        match (self.tournament, self.sel) {
            (0xff, 0) => self.single_races().await,
            (0xff, _) => self.players_time_trial().await,
            (n, _) => self.tournament([0x600d8, 0x600de, 0x600e4][n.clamp(0, 2) as usize]).await,
        }
    }

    /// `0x13663`.
    async fn one_player(&mut self) -> Flow {
        self.one_player_menu().await;
        if self.escape {
            return Ok(());
        }
        self.one_player_mode = self.sel;
        match self.sel {
            0 => self.challenge().await,
            1 => self.head_to_head().await,
            2 => {
                self.race_kind = 2;
                self.wait_for_third = true;
                let end = self.super_league().await;
                self.wait_for_third = false;
                end
            }
            _ => {
                self.set_saved(0x98618, 0x16);
                self.race_kind = 4;
                self.select_driver().await?;
                if !self.escape {
                    self.stop_sounds();
                    self.music(0x80);
                    self.trial.state = 0;
                    self.trial.turn = 1;
                    self.time_trial().await;
                }
                Ok(())
            }
        }
    }

    // ---- challenge

    /// Track, computer drivers and their values for a race of the challenge (`0x13839`).
    pub(super) fn challenge_race(&mut self, race: i32) {
        let at = CHALLENGE_RACES + race as usize * 14;
        self.track = self.exe.i(at);
        self.cpu_params = self.exe.ptr(at + 10);
        self.opponents = 3;
        for n in 0..3 {
            let driver = self.exe.i(at + 2 + n * 2);
            self.grid[n] = if driver == self.player[0].driver { self.exe.i(at + 8) } else { driver };
        }
    }

    /// The bonus race after three wins in a row (`0x137a0`, `0x13a77`).
    async fn maybe_bonus_race(&mut self) {
        if self.wins_in_a_row != 3 {
            return;
        }
        self.wins_in_a_row = 0;
        self.track = BONUS_TRACKS + self.bonus_level;
        self.race_kind = 4;
        self.stop_sounds();
        self.music(0x80);
        self.track_intro().await;
        self.bonus_race().await;
        if self.outcome.bonus_won && self.bonus_level != 4 {
            self.bonus_level += 1;
        }
    }

    /// The race tracks up to this race may be driven in the time trial.
    fn unlock_tracks(&mut self) {
        if self.saved_w(0x98618) < self.level {
            self.set_saved(0x98618, self.level);
        }
    }

    /// `show_life_lost` and one life less; true at the end of the game.
    async fn lose_life(&mut self) -> bool {
        self.show_life_lost().await;
        self.lives -= 1;
        if self.lives >= 0 {
            return false;
        }
        self.show_game_over().await;
        true
    }

    /// The next race; the best one a driver reached is saved (`0x139b8`). True after the last.
    async fn next_level(&mut self, stat: usize) -> bool {
        self.level += 1;
        let driver = self.player[0].driver;
        let best = self.stat(driver, stat);
        if best == NONE || self.level > best {
            self.set_stat(driver, stat, self.level);
            self.save_game().await;
        }
        self.level == RACES
    }

    /// The challenge (`0x1374d`): 25 races, the first two places go on.
    async fn challenge(&mut self) -> Flow {
        self.bonus_level = 0;
        self.wins_in_a_row = 0;
        self.level = 0;
        self.select_driver().await?;
        if self.escape {
            return Ok(());
        }
        self.stop_sounds();
        loop {
            self.maybe_bonus_race().await;
            if self.escape {
                return Ok(());
            }
            self.race_kind = 0;
            self.unlock_tracks();
            self.challenge_race(self.level);
            self.stop_sounds();
            self.music(0x80);
            self.track_intro().await;
            self.show_pre_race().await;
            self.early_win_allowed = true;
            self.race().await;
            if self.escape {
                return Ok(());
            }
            self.early_win_allowed = false;
            if self.outcome.early_win {
                self.wins_in_a_row += 1;
            } else {
                for n in 0..4 {
                    let car = self.outcome.order[n].clamp(1, 4);
                    self.podium[n] = self.grid[car as usize - 1];
                }
                self.podium_kind = 1;
                self.show_podium().await;
                let [first, second, ..] = self.outcome.order;
                if first == 1 {
                    self.wins_in_a_row += 1;
                } else {
                    self.wins_in_a_row = 0;
                    // The last race has to be won.
                    if self.level + 1 == RACES || second != 1 {
                        if self.lose_life().await {
                            return Ok(());
                        }
                        continue;
                    }
                }
            }
            if self.next_level(0).await {
                self.winner = self.player[0].driver;
                self.won = 2;
                self.show_win_game().await;
                return Ok(());
            }
        }
    }

    /// Head-to-head against the computer (`0x13a2d`): the challenge's tracks with one opponent.
    async fn head_to_head(&mut self) -> Flow {
        self.bonus_level = 0;
        self.wins_in_a_row = 0;
        self.select_driver().await?;
        if self.escape {
            return Ok(());
        }
        self.stop_sounds();
        loop {
            // Leaving the bonus race with Esc leads to the next race here.
            self.maybe_bonus_race().await;
            self.race_kind = 1;
            self.unlock_tracks();
            self.challenge_race(self.level);
            self.cpu_params = 0x78010 + self.level as usize * 18;
            self.player[1].driver = self.grid[0];
            self.stop_sounds();
            self.music(0x80);
            self.track_intro().await;
            self.humans = 2;
            self.players = 2;
            self.against_cpu = true;
            self.show_pre_race().await;
            self.race().await;
            if self.escape {
                return Ok(());
            }
            self.humans = 1;
            self.players = 1;
            let won = self.outcome.result == 1;
            let (me, other) = (self.player[0].driver, self.player[1].driver);
            [self.podium[0], self.podium[1]] = if won { [me, other] } else { [other, me] };
            self.wins_in_a_row = if won { self.wins_in_a_row + 1 } else { 0 };
            self.podium_kind = 2;
            self.show_podium().await;
            self.against_cpu = false;
            if !won {
                if self.lose_life().await {
                    return Ok(());
                }
            } else if self.next_level(1).await {
                self.winner = me;
                self.won = 1;
                self.show_win_game().await;
                return Ok(());
            }
        }
    }

    // ---- two to four players

    /// Races on chosen tracks (`0x130bb`).
    async fn single_races(&mut self) -> Flow {
        self.select_driver().await?;
        if self.escape {
            return Ok(());
        }
        loop {
            self.stop_sounds();
            self.music(0x80);
            self.select_track().await;
            if self.escape {
                return Ok(());
            }
            self.show_pre_race().await;
            self.race().await;
            if self.escape {
                return Ok(());
            }
            if !self.after_single_race().await {
                return Ok(());
            }
        }
    }

    /// Points, podium and the question for another race.
    async fn after_single_race(&mut self) -> bool {
        self.update_statistics();
        self.tournament_end = false;
        self.show_podium().await;
        self.in_tournament = false;
        self.show_standings().await;
        self.sel != 0
    }

    /// `0x13001`.
    async fn players_time_trial(&mut self) -> Flow {
        self.to_grid = true;
        self.run_driver_select().await?;
        if self.escape {
            return Ok(());
        }
        self.grid_to_players();
        self.set_saved(0x98618, 0x16);
        self.trial.state = 0;
        self.trial.turn = 1;
        let team = std::mem::replace(&mut self.team, false);
        self.time_trial().await;
        self.team = team;
        self.stop_sounds();
        Ok(())
    }

    fn grid_to_players(&mut self) {
        self.to_grid = false;
        for n in 0..4 {
            self.player[n].driver = self.grid[n];
        }
    }

    /// A tournament (`0x12c94`) on the tracks of `list`: the first with three wins.
    async fn tournament(&mut self, list: usize) -> Flow {
        self.select_driver().await?;
        if self.escape {
            return Ok(());
        }
        loop {
            self.player.iter_mut().for_each(|p| p.wins = 0);
            self.race_number = 1;
            self.list_index = 0;
            loop {
                self.stop_sounds();
                self.music(0x80);
                self.intro_open = false;
                let mut track = self.exe.b(list + self.list_index as usize);
                if track == 0x80 {
                    let mut n = (self.random() & 3) + self.list_index * 4;
                    if n >= 0x1b {
                        n = 0;
                    }
                    track = self.exe.b(TRACK_LIST + n as usize);
                }
                if track == 0xff {
                    self.list_index = 0;
                    continue;
                }
                self.track = track as i32;
                self.track_intro().await;
                self.show_pre_race().await;
                self.race().await;
                if self.escape {
                    return Ok(());
                }
                self.stop_sounds();
                self.music(0x8a);
                self.update_statistics();
                let winner = self.outcome.result.clamp(1, 4) as usize - 1;
                if self.team {
                    let side = (winner != 0) as usize;
                    self.player[side].wins += 1;
                    self.player[side + 2].wins += 1;
                } else {
                    self.player[winner].wins += 1;
                }
                self.in_tournament = true;
                self.show_standings().await;
                if self.player.iter().any(|p| p.wins == 3) {
                    break;
                }
                self.race_number += 1;
                self.list_index += 1;
            }
            let d = self.player.map(|p| p.driver);
            self.podium = if !self.team {
                self.ranked(self.player.map(|p| p.wins))
            } else if self.outcome.result == 1 {
                [d[0], d[2], d[1], d[3]]
            } else {
                [d[1], d[3], d[0], d[2]]
            };
            self.tournament_end = true;
            self.show_podium().await;
            self.in_tournament = false;
            self.show_standings().await;
            if self.sel == 0 {
                return Ok(());
            }
        }
    }

    /// The players' drivers, the highest value first (`0x12f23`, `0x13366`); equal ones keep
    /// their order.
    fn ranked(&self, values: [i32; 4]) -> [i32; 4] {
        let mut n = [0, 1, 2, 3];
        n.sort_by_key(|&n: &usize| -values[n]);
        n.map(|n| self.player[n].driver)
    }

    /// `update_race_statistics` (`0x1317a`): games and points, and who stands on the podium.
    // mm2_fn 0x1317a
    // mm2_fn 0x1351d
    // mm2_fn 0x13569
    pub(super) fn update_statistics(&mut self) {
        let d = self.player.map(|p| p.driver);
        for &driver in &d[..self.players.clamp(2, 4) as usize] {
            if self.stat(driver, 5) == NONE && self.stat(driver, 4) == NONE {
                self.set_stat(driver, 4, 0);
                self.set_stat(driver, 5, 0);
            }
            let games = self.stat(driver, 5);
            if games != 0x63 {
                self.set_stat(driver, 5, games + 1);
            }
        }
        let first = self.outcome.result == 1;
        let scores = self.outcome.scores.map(|s| s as i16 as i32);
        let points: &[i32] = if self.team {
            self.podium = if first { [d[0], d[2], d[1], d[3]] } else { [d[1], d[3], d[0], d[2]] };
            &[0x1e, 0x1e]
        } else if self.humans == 2 {
            [self.podium[0], self.podium[1]] = if first { [d[0], d[1]] } else { [d[1], d[0]] };
            &[0x1e]
        } else if self.humans == 3 {
            // Here the lowest score wins.
            let [a, b, c, _] = self.ranked([scores[0], scores[1], scores[2], i32::MIN / 2]);
            [self.podium[0], self.podium[1], self.podium[2]] = [c, b, a];
            &[0x1e, 0xf]
        } else {
            self.podium = self.ranked(scores);
            &[0x1e, 0x14, 0xa]
        };
        for (n, p) in points.iter().enumerate() {
            let driver = self.podium[n];
            self.set_stat(driver, 4, self.stat(driver, 4) + p);
        }
    }

    // ---- the title screen of a race

    /// `select_track` (`0x13d06`): through the list of 27 tracks.
    // mm2_fn 0x13d06
    pub(super) async fn select_track(&mut self) {
        self.intro_open = false;
        loop {
            self.track = self.exe.b(TRACK_LIST + self.list_index as usize) as i32;
            self.choosing_track = true;
            self.track_screen().await;
            if self.escape {
                return;
            }
            self.intro_open = true;
            if self.pressed(0x80) {
                return;
            }
            self.list_index += self.list_step;
            if self.list_index < 0 {
                self.list_index = 0x1a;
            } else if self.list_index == 0x1b {
                self.list_index = 0;
            }
        }
    }

    /// `reset_track_intro` (`0x205e3`): the title of a fixed track.
    // mm2_fn 0x205e3
    pub(super) async fn track_intro(&mut self) {
        self.intro_open = false;
        self.choosing_track = false;
        self.track_screen().await;
    }

    /// `track_intro_screen` (`0x205f5`): leaves with the step to another track in `list_step`.
    // mm2_fn 0x205f5
    pub(super) async fn track_screen(&mut self) {
        self.title_track = self.track;
        self.old = self.keys;
        self.watch_escape();
        if !self.intro_open {
            self.places[..3].copy_from_slice(&[0x90, 0x148, 0x200]);
        }
        self.open_track_screen().await;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            if self.choosing_track && self.check_escape() {
                return;
            }
            if self.demo_mode {
                self.demo_frames -= 1;
                if self.demo_frames == 0 || self.keys != 0 {
                    return;
                }
            }
            if self.pressed(0x80) {
                self.list_step = 0;
                return;
            }
            for (bit, step) in [(4, -1), (8, 1)] {
                if self.pressed(bit) {
                    self.sfx(0x87);
                    self.list_step = step;
                    return;
                }
            }
            self.draw_track_screen();
            self.end_frame();
        }
    }

    /// `open_track_intro` (`0x20874`).
    // mm2_fn 0x20874
    async fn open_track_screen(&mut self) {
        self.open_screen().await;
        if !self.intro_open {
            self.track_screen_sheets().await;
        }
        self.background_colours(0x61043).await;
        let picture = self.exe.b(0x75874 + self.title_track as usize * 4) as usize;
        self.picture(self.exe.ptr(0x600ec + picture * 4)).await;
        for (page, whole) in [(0, true), (2, true), (1, false)] {
            self.s.page = page;
            self.draw_track_title(whole);
        }
        self.s.page = 0;
    }

    /// `load_track_intro_sheets` (`0x1dbd9`).
    // mm2_fn 0x1dbd9
    async fn track_screen_sheets(&mut self) {
        self.font_sheet(0x61328).await;
        let sheet = if self.choosing_track { 0x61f4e } else { 0x61f80 };
        self.sheets(&[sheet]).await;
    }

    /// `draw_track_intro` (`0x2070f`).
    // mm2_fn 0x2070f
    fn draw_track_screen(&mut self) {
        self.text(0x62dd5);
        if self.s.tick & 0x40 != 0 {
            self.draw_track_title(true);
        } else {
            let n = self.exe.b(0x759dc + self.title_track as usize) as usize;
            self.text(self.exe.ptr(0x62de9 + n * 4));
        }
        if !self.choosing_track {
            let kind_of_track = self.exe.b(0x75874 + self.title_track as usize * 4 + 1) as usize;
            let at = 0x63498 + kind_of_track * 4;
            let (x, y) = (self.exe.i(at), self.exe.i(at + 2));
            self.s.queue(x, y, 0, kind::FIXED);
            self.s.queue(x + 0x28, y + 0x20, 1, kind::FIXED);
            return;
        }
        for n in 0..3 {
            let x = self.places[n];
            self.places[n] = if x - 2 == -0x2c { 0x200 } else { x - 2 };
            for part in 0..4 {
                let x = x + part * 0x18;
                if x > 0x68 && x < 0x1c0 {
                    self.s.queue(x, 0x90, part, kind::CLIP_X);
                }
            }
        }
        let wave = |f: &Self, tick: i32| f.exe.i(0x634c8 + ((tick & 0x1c) >> 1) as usize);
        self.s.queue(wave(self, self.s.tick) + 0x8c, 0xfa, 4, kind::MIRRORED);
        self.s.queue(wave(self, self.s.tick + 0x10) + 0x1a4, 0xfa, 4, kind::NORMAL);
    }

    /// `draw_track_title` (`0x20965`): the track's name, and with `whole` the kind of race.
    // mm2_fn 0x20965
    // mm2_fn 0x20c44
    // mm2_fn 0x20c75
    fn draw_track_title(&mut self, whole: bool) {
        let mut t = if self.race_kind == 6 {
            let name = self.course.as_ref().map_or(&[][..], |c| &c.1);
            let mut t = vec![0xc6, 8, 0xf0, 0x10];
            t.extend_from_slice(name);
            t
        } else {
            let name = self.track_name(self.title_track);
            let mut t = vec![0xc6, 2, 0xf0, name.len() as u8];
            t.extend_from_slice(&name);
            t
        };
        t.resize(t.len().max(20), b' ');
        self.s.font_size = 2;
        if self.time_trial || !(self.players == 1 || self.to_grid) {
            // With its number in the list in front.
            let number = self.list_index as u8 + 1;
            let wide = (number >= 10) as u8;
            t[1] += 2 + wide;
            self.s.text(&t);
            t[1] -= 2 + wide;
            t[3] = 2 + wide;
            if wide != 0 {
                t[4..7].copy_from_slice(&[b'0' + number / 10, b'0' + number % 10, b' ']);
            } else {
                t[4..6].copy_from_slice(&[b'0' + number, b' ']);
            }
        }
        self.s.text(&t);
        if !whole {
            return;
        }
        let title = |f: &Self, at: usize| {
            let len = f.exe.b(at);
            let mut t = vec![0xc6, 0x14, 0xf0, len];
            t.extend(f.exe.bytes(at + 1, len as usize));
            t.resize(t.len().max(0x18), b' ');
            t
        };
        let number = |t: &mut Vec<u8>, at: usize, n: i32| {
            if n < 10 {
                t[1] += 1;
                t[at] = b'0' + n as u8;
            } else {
                t[at] = b'0' + (n / 10) as u8;
                t[at + 1] = b'0' + (n % 10) as u8;
            }
        };
        let level = self.level + 1;
        let mut t;
        match self.race_kind {
            0 if level == RACES => {
                t = title(self, 0x62d1b);
                t[1] += 4;
            }
            0 => {
                t = title(self, 0x62d09);
                t[1] += 1;
                number(&mut t, 0x13, level);
            }
            1 => {
                t = title(self, 0x62d2a);
                t[1] += 8;
                number(&mut t, 0xc, level);
            }
            2 => {
                t = title(self, 0x62d35);
                t[1] += 1;
                t[0xd] = b'1' + self.league.division as u8;
                t[0x14] = b'1' + self.league.race as u8;
            }
            4 => {
                let class = self.exe.b(0x75874 + self.title_track as usize * 4 + 3) as usize;
                t = title(self, self.exe.ptr(0x62d67 + class * 4));
                t[1] += 0x12 - t[3];
            }
            6 => return,
            _ if self.knockout.round == 3 => {
                t = title(self, 0x62d58);
                t[1] += 4;
            }
            _ => {
                t = title(self, 0x62d47);
                t[1] += 2;
                t[0x13] = b'0' + self.knockout.round_name as u8;
            }
        }
        self.s.font_size = 2;
        self.s.text(&t);
    }

    // ---- party

    /// The party (`0x13589`): its names stay apart from the saved ones.
    async fn party_play(&mut self) -> Flow {
        let names = self.saved[NAMES - SAVED..][..0x60].to_vec();
        if self.party_names[0] != 0xff {
            self.saved[NAMES - SAVED..][..0x60].copy_from_slice(&self.party_names);
        }
        self.race_kind = 5;
        self.party_count_menu().await;
        // Esc from here to the driver selection leaves the party's names in place.
        if self.escape {
            return Ok(());
        }
        self.knockout = Knockout { entrants: self.sel + 4, ..Knockout::default() };
        self.players = self.sel + 4;
        self.humans = self.players;
        self.to_grid = true;
        self.party = true;
        self.run_driver_select().await?;
        if self.escape {
            return Ok(());
        }
        self.party = false;
        self.knockout_cup().await;
        self.party_names = self.saved[NAMES - SAVED..][..0x60].to_vec();
        self.saved[NAMES - SAVED..][..0x60].copy_from_slice(&names);
        Ok(())
    }

    /// `get_knockout_draw` (`0x20566`): first round, its drivers, and the table of the places.
    fn knockout_draw(&self) -> (usize, usize, usize) {
        match self.knockout.entrants {
            9.. => (0, 16, 0x6350a),
            5..=8 => (1, 8, 0x6352a),
            _ => (2, 4, 0x6353a),
        }
    }

    /// `run_party_play` (`0x1fe9f`).
    // mm2_fn 0x1fe9f
    async fn knockout_cup(&mut self) {
        let entrants = self.knockout.entrants as usize;
        let mut order: Vec<i32> = Vec::new();
        while order.len() < entrants {
            let driver = self.random() & 0xf;
            if self.grid[..entrants].contains(&driver) && !order.contains(&driver) {
                order.push(driver);
            }
        }
        let (round, count, places) = self.knockout_draw();
        let first = ROUNDS[round];
        self.knockout.round = round;
        for n in 0..count {
            let from = self.exe.w(places + n * 2) as usize;
            self.knockout.slots[first + n] = order.get(from).copied().unwrap_or(NONE);
        }
        if round != 2 {
            // Drivers without an opponent are in the next round.
            for n in 0..count / 2 {
                if self.knockout.slots[first + n * 2 + 1] == NONE {
                    self.knockout.slots[ROUNDS[round + 1] + n] = self.knockout.slots[first + n * 2];
                }
            }
        }
        self.knockout.round_name = 1;
        while self.knockout.round != 4 {
            let round = self.knockout.round;
            let mut chosen = false;
            self.knockout.pair = 0;
            while self.knockout.pair != 8 >> round {
                self.stop_sounds();
                self.music(0x80);
                if !chosen {
                    self.list_index = 0;
                    self.select_track().await;
                    if self.escape {
                        return;
                    }
                    chosen = true;
                }
                let at = ROUNDS[round] + self.knockout.pair * 2;
                let (one, two) = (self.knockout.slots[at], self.knockout.slots[at + 1]);
                if two != NONE {
                    self.player[0].driver = one;
                    self.player[1].driver = two;
                    self.players = 2;
                    self.show_knockout_table().await;
                    self.show_pre_race().await;
                    self.humans = 2;
                    self.race().await;
                    if self.escape {
                        return;
                    }
                    let winner = if self.outcome.result == 1 { one } else { two };
                    self.knockout.slots[ROUNDS[round + 1] + self.knockout.pair] = winner;
                }
                self.knockout.pair += 1;
            }
            self.knockout.round_name += 1;
            self.knockout.round += 1;
        }
        self.show_knockout_table().await;
        self.winner = self.knockout.slots[ROUNDS[4]];
        self.won = 3;
        self.show_win_game().await;
    }

    /// `show_knockout_table` (`0x20163`).
    // mm2_fn 0x20163
    async fn show_knockout_table(&mut self) {
        self.open_screen().await;
        self.name_letters().await;
        self.choosing_track = false;
        self.track_screen_sheets().await;
        self.sheet(0x620e2).await;
        self.picture(0x610a4).await;
        self.background_colours(0x61043).await;
        self.s.blank_palette();
        self.old = self.keys;
        self.s.tick = 0;
        self.drawn = 0;
        loop {
            self.menu_frame().await;
            self.draw_knockout_names();
            if self.pressed(0x80) {
                return;
            }
            self.draw_knockout_lines();
            self.end_frame();
        }
    }

    /// `draw_knockout_names` (`0x201fb`).
    // mm2_fn 0x201fb
    // mm2_fn 0x20312
    // mm2_fn 0x20531
    fn draw_knockout_names(&mut self) {
        let round = self.knockout.round;
        // The word behind the winner is `0x82bb7`.
        self.knockout.slots[31] = self.to_grid as i32;
        let at = ROUNDS[round.min(3)] + self.knockout.pair * 2;
        if self.knockout.slots.get(at + 1).is_some_and(|&d| d != NONE) {
            self.knockout.playing = (self.knockout.slots[at], self.knockout.slots[at + 1]);
        }
        self.s.font_size = 0;
        let mut table = 0x6354e;
        for (column, count) in [16, 8, 4, 2, 1].into_iter().enumerate() {
            for n in 0..count {
                let driver = self.knockout.slots[ROUNDS[column] + n];
                let mut t = vec![self.exe.b(table), self.exe.b(table + 1), 0xf0, 6];
                table += 2;
                match driver {
                    NONE => t.extend(self.exe.bytes(if column <= round { 0x63548 } else { 0x63542 }, 6)),
                    d => t.extend_from_slice(self.driver_name(d)),
                }
                let playing = self.knockout.playing;
                if column == round && (driver == playing.0 || driver == playing.1) {
                    if self.s.tick & 0x1f < 0x10 {
                        self.s.text_highlighted(&t);
                    } else {
                        self.s.text(&t);
                    }
                } else if self.drawn != 0x3f {
                    self.drawn += 1;
                    self.s.text(&t);
                }
            }
        }
    }

    /// `draw_knockout_lines` (`0x20417`).
    // mm2_fn 0x20417
    // mm2_fn 0x204f6
    fn draw_knockout_lines(&mut self) {
        for (x, y, sprite) in [(0x148, 0x128, 0), (0x170, 0x148, 1), (0x158, 0x88, 5), (0x15c, 0x98, 6)] {
            self.s.queue(x, y, sprite, kind::FIXED);
        }
        for (count, first, x, step, sprite) in [(8, 2, 0xc0, 3, 7), (4, 3, 0x100, 6, 8), (2, 4, 0x140, 0xc, 9)] {
            for n in 0..count {
                self.s.queue(x, 0x80 + (first + n * step) * 8, sprite, kind::FIXED);
            }
        }
    }

    // ---- construction kit

    /// The choice of the kit's menus (`0x1281b`); true to go back to them.
    async fn start_kit(&mut self) -> Flow<bool> {
        if self.kit == 1 {
            // 2 is EDIT, 3 is NEW.
            let load = self.sel == 2;
            self.stop_sounds();
            self.music(if load { 0x80 } else { 0x82 });
            self.race_kind = 6;
            self.fade_out().await;
            self.ask(Request::Editor(load)).await;
            self.keep_kit_picture();
            // The keys can be chosen before a test drive.
            if let Some(saved) = self.load("nvrfile", "PRESENT/NVRFILE.DAT").await {
                if let Some(&[low, high]) = saved.get(0x400..0x402) {
                    self.set_saved(0x98a10, i16::from_le_bytes([low, high]) as i32);
                }
            }
            self.reset_menu_state();
            return Ok(true);
        }
        if !self.has_courses().await {
            return Ok(self.choose_course().await || self.escape);
        }
        let single = self.kit == 2;
        if single {
            if self.sel == 3 {
                self.team = true;
                self.sel -= 1;
            }
            self.humans = self.sel + 2;
        } else {
            self.humans = self.sel + 1;
        }
        self.players = self.humans;
        self.controls_menu().await;
        if self.escape {
            return Ok(false);
        }
        if single {
            self.race_kind = 6;
            self.select_driver().await?;
        } else {
            self.race_kind = 4;
            if self.players == 1 {
                self.one_player_mode = 3;
                self.select_driver().await?;
            } else {
                self.to_grid = true;
                self.run_driver_select().await?;
                self.grid_to_players();
            }
        }
        if self.escape {
            return Ok(false);
        }
        self.stop_sounds();
        self.music(0x80);
        if !single {
            self.set_saved(0x98618, 0x16);
            self.team = false;
            self.trial.state = 0;
            self.trial.turn = 1;
            self.time_trial().await;
            self.stop_sounds();
            return Ok(false);
        }
        loop {
            if !self.choose_course().await {
                return Ok(true);
            }
            self.show_pre_race().await;
            self.race().await;
            if self.escape || !self.after_single_race().await {
                return Ok(false);
            }
            self.stop_sounds();
            self.music(0x80);
        }
    }

    /// `choose_course_loop` (`0x2a032`), a part of the construction kit.
    pub(super) async fn choose_course(&mut self) -> bool {
        self.fade_out().await;
        self.ask(Request::ChooseCourse(self.list_index as u16)).await;
        self.keep_kit_picture();
        self.course = self.host(|l| l.course.take()).map(|(at, number, name)| {
            self.list_index = at as i32;
            (number, name)
        });
        self.course.is_some()
    }

    fn keep_kit_picture(&mut self) {
        if let Some(fb) = self.host(|l| l.fb.take()) {
            self.s.keep(fb);
        }
    }
}
