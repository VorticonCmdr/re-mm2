//! The super league (`0x249dd`-`0x256e7`): four divisions of four drivers, a season of four races.

use super::*;

#[derive(Default)]
pub(super) struct League {
    /// `league_division` (`0x82789`): 0 is the first division.
    pub division: i32,
    /// `league_table` (`0x8278b`): driver and points, best division first.
    pub table: [(i32, i32); 16],
    /// `league_seasons` (`0x82b2f`).
    pub seasons: i32,
    /// `0x827cb`: the table without new points.
    plain: bool,
    /// `0x82827`: "play again" is chosen.
    again: bool,
    /// `0x8281f`-`0x82823`: the banners on their way in.
    banners: [i32; 3],
    /// `0x82bc5`: the race of the season, from 0.
    pub race: i32,
}

impl Front {
    /// `run_super_league` (`0x249dd`).
    // mm2_fn 0x249dd
    pub(super) async fn super_league(&mut self) -> Flow {
        self.select_driver().await?;
        if self.escape {
            return Ok(());
        }
        self.opponents = 0xf;
        self.sel = 0xf;
        // `store_tick_806c4` (`0x2565d`): the menu's frame counter becomes the random state.
        let (_, _, third) = self.rng.state();
        self.rng = Rng::from_state(self.s.tick as u8, (self.s.tick >> 8) as u8, third);
        // `random_drivers` with 15 opponents fills all but the last place.
        self.random_drivers();
        self.grid[15] = self.player[0].driver;
        self.league.division = 3;
        for n in 0..16 {
            self.league.table[n].0 = self.grid[n];
        }
        self.clear_points();
        self.league.plain = true;
        self.league_table_screen().await;
        loop {
            // Their cars stay the same through the season, whatever the table says.
            let first = self.league.division as usize * 4;
            let me = self.player[0].driver;
            let mut others = self.league.table[first..first + 4].iter().map(|e| e.0).filter(|&d| d != me);
            let others: [i32; 3] = std::array::from_fn(|_| others.next().unwrap_or(0));
            for left in (0..4).rev() {
                self.grid[..3].copy_from_slice(&others);
                self.league_grid(left);
                self.stop_sounds();
                self.music(0x80);
                self.track_intro().await;
                self.show_pre_race().await;
                self.race().await;
                if self.escape {
                    return Ok(());
                }
                self.podium = self.league_order();
                self.podium_kind = 3;
                self.show_podium().await;
                self.stop_sounds();
                self.music(0x79);
                self.league_table_screen().await;
            }
            if self.league.seasons != 0x63 {
                self.league.seasons += 1;
            }
            let driver = self.player[0].driver;
            if self.league.table[0].0 == driver {
                self.league_won(driver).await;
                return Ok(());
            }
            self.season_end().await;
            let division = self.league.division + 1;
            let (best, seasons) = (self.stat(driver, 2), self.stat(driver, 3));
            // Kept: the best division, and the fewest seasons to reach it.
            let better = if best == NONE {
                true
            } else if best < division {
                false
            } else {
                best > division || seasons > self.league.seasons
            };
            if better {
                self.set_stat(driver, 2, division);
                self.set_stat(driver, 3, self.league.seasons);
                self.save_game().await;
            }
            self.clear_points();
            if !self.league.again {
                return Ok(());
            }
            self.league.plain = true;
            self.league_table_screen().await;
        }
    }

    /// The end of `run_super_league` for the champion (`0x24ca0`).
    async fn league_won(&mut self, driver: i32) {
        self.winner = driver;
        self.won = 0;
        self.show_win_game().await;
        if self.stat(driver, 2) != 0 {
            self.set_stat(driver, 2, 0);
        } else if self.stat(driver, 3) <= self.league.seasons {
            return;
        }
        self.set_stat(driver, 3, self.league.seasons);
        self.save_game().await;
    }

    /// The race with `left` races after it (`0x24a84`).
    fn league_grid(&mut self, left: i32) {
        self.opponents = 3;
        self.league.race = 3 - left;
        let at = 0x77dd2 + (self.league.division * 4 + self.league.race) as usize * 14;
        self.track = self.exe.i(at);
        self.cpu_params = self.exe.ptr(at + 10);
    }

    /// The four drivers in the order of the race (`0x24b3f`). Cars that are not home yet get
    /// their place on the road.
    fn league_order(&self) -> [i32; 4] {
        let mut podium = [0; 4];
        for (n, p) in podium.iter_mut().enumerate() {
            let mut car = self.outcome.order[n];
            if car == 0 {
                let place = n as u16 * 2;
                let found = self.outcome.places[..3].iter().position(|&v| v == place);
                car = found.map_or(4, |c| c as u16 + 1);
            }
            *p = self.grid[(car as usize).clamp(1, 4) - 1];
        }
        podium
    }

    /// `clear_league_points` (`0x24d8c`).
    fn clear_points(&mut self) {
        self.league.table.iter_mut().for_each(|e| e.1 = 0);
    }

    /// `random_drivers` (`0x25669`): `opponents` different drivers without the player's one; `sel`
    /// is the mask for the numbers.
    // mm2_fn 0x25669
    fn random_drivers(&mut self) {
        let mask = self.sel & 0xff;
        let me = self.player[0].driver;
        for n in 0..self.opponents as usize {
            let mut driver = self.random() & mask;
            if n == 0 {
                if driver == me {
                    driver = (driver + 1) & mask;
                }
            } else {
                while self.grid[..n].contains(&driver) || driver == me {
                    driver = (driver + 1) & mask;
                }
            }
            self.grid[n] = driver;
        }
    }

    /// `update_league_points` (`0x253e4`): 4 points for the winner down to 1; the other divisions
    /// draw lots.
    // mm2_fn 0x253e4
    fn update_points(&mut self) {
        self.opponents = 4;
        self.sel = 3;
        let me = std::mem::replace(&mut self.player[0].driver, NONE);
        for division in 0..4 {
            let first = division as usize * 4;
            if division == self.league.division {
                // `add_league_race_points` (`0x254c6`).
                for (n, driver) in self.podium.into_iter().enumerate() {
                    if let Some(e) = self.league.table[first..first + 4].iter_mut().find(|e| e.0 == driver) {
                        e.1 += 4 - n as i32;
                    }
                }
            } else {
                self.random_drivers();
                for n in 0..4 {
                    self.grid[n] += 1;
                    self.league.table[first + n].1 += self.grid[n];
                }
            }
        }
        self.player[0].driver = me;
        for first in [0, 4, 8, 12] {
            self.sort_division(first, me);
        }
    }

    /// `sort_league_division` (`0x254fc`): more points go up; with equal points the player does.
    // mm2_fn 0x254fc
    fn sort_division(&mut self, first: usize, me: i32) {
        let t = &mut self.league.table;
        for _ in 0..3 {
            for n in first..first + 3 {
                if t[n].1 < t[n + 1].1 || (t[n].1 == t[n + 1].1 && t[n + 1].0 == me) {
                    t.swap(n, n + 1);
                }
            }
        }
    }

    /// `show_league_table` (`0x25315`).
    // mm2_fn 0x25315
    async fn league_table_screen(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        // `load_league_sheet` (`0x1dd0a`).
        self.s.sheet.restart();
        self.name_tags().await;
        self.sheet(0x61fb6).await;
        self.draw_all_tags();
        self.picture(0x6106a).await;
        self.background_colours(0x60c47).await;
        self.s.font_size = 2;
        self.on_pages(&[0, 2, 1], |f| {
            // `draw_league_headings` (`0x2554e`): four texts, one after the other.
            let mut at = 0x62f1e;
            for _ in 0..4 {
                f.text(at);
                at += 4 + f.exe.b(at + 3) as usize;
            }
        });
        self.old = self.keys;
        self.s.blank_palette();
        if !self.league.plain {
            self.update_points();
        }
        loop {
            self.menu_frame().await;
            if self.keys != 0 && self.keys & self.old == 0 {
                self.league.plain = false;
                return;
            }
            self.s.font_size = 2;
            self.text(0x62f5e);
            self.draw_league_table();
            self.end_frame();
        }
    }

    /// `draw_league_table` (`0x25576`).
    // mm2_fn 0x25576
    fn draw_league_table(&mut self) {
        for n in 0..16 {
            let at = 0x634b8 + n / 4 * 4;
            let (x, y) = (self.exe.i(at), self.exe.i(at + 2) + (n % 4) as i32 * 8);
            let (driver, points) = self.league.table[n];
            if driver != self.player[0].driver {
                self.s.queue(x, y, driver, kind::FIXED);
            } else if self.s.tick & 0x1f >= 0x10 {
                self.s.queue(x, y, driver, kind::NORMAL);
            }
            self.s.queue(x + 0x58, y, points % 10 + 0x10, kind::NORMAL);
            if points >= 10 {
                self.s.queue(x + 0x50, y, points / 10 + 0x10, kind::NORMAL);
            }
        }
    }

    // ---- end of a season

    /// `end_league_season` (`0x24da1`): the last of a division changes places with the first of
    /// the next one, then the question for another season.
    // mm2_fn 0x24da1
    async fn season_end(&mut self) {
        self.old = self.keys;
        // The six drivers that move: 3/4, 7/8 and 11/12 of the table.
        for n in 0..6 {
            let v = self.exe.i(0x634ea + n * 2);
            let at = 0x634b8 + (v & 0xfc) as usize;
            self.places[n * 2] = self.exe.i(at);
            self.places[n * 2 + 1] = self.exe.i(at + 2) + (v & 3) * 8;
        }
        self.s.font_size = 2;
        self.on_pages(&[0], |f| f.s.clear_text(0xc0ce, 0xc));
        self.s.page = 2;
        self.s.clear_text(0xc0ce, 0xc);
        self.stage = 0;
        self.s.tick = 0;
        self.league.banners = [0x1c4; 3];
        self.league.again = true;
        loop {
            self.menu_frame().await;
            if self.stage >= 0x4e {
                if self.keys & 0xf0 != 0 && self.keys & self.old == 0 {
                    break;
                }
                if self.keys != 0 && self.keys & self.old == 0 {
                    self.league.again = !self.league.again;
                }
            }
            if self.s.tick & 7 == 0 && self.stage != 0x64 {
                self.stage += 1;
            }
            self.draw_league_result();
            self.end_frame();
        }
        self.league.plain = false;
        let me = self.player[0].driver;
        for up in [3, 7, 11] {
            // The original looks for the player twice, so a move down can follow a move up only in
            // the next pair, which holds other drivers.
            if self.league.table[up].0 == me && self.league.division != 3 {
                self.league.division += 1;
            }
            let lower = self.league.table[up + 1].0;
            self.league.table[up + 1].0 = std::mem::replace(&mut self.league.table[up].0, lower);
            if lower == me && self.league.division != 0 {
                self.league.division -= 1;
            }
        }
    }

    /// `draw_league_result` (`0x24f40`).
    // mm2_fn 0x24f40
    fn draw_league_result(&mut self) {
        // A banner comes in, waits and goes out.
        let time = self.stage;
        for (n, (first, stay, end, sprite)) in [(2, 0x18, 0x1c, 0x1a), (0x20, 0x3a, 0x3e, 0x1b)].into_iter().enumerate() {
            if (first..=end).contains(&time) {
                if time > stay || self.league.banners[n] != 0xdc {
                    self.league.banners[n] -= 8;
                }
                let x = self.league.banners[n];
                self.s.queue(x, 0x98, sprite, kind::CLIP_X);
                self.s.queue(x + 0x50, 0x98, 0x1c, kind::CLIP_X);
            }
        }
        if time >= 0x49 {
            if self.league.banners[2] != 0xbc {
                self.league.banners[2] -= 8;
            }
            self.draw_season_question(self.league.banners[2]);
        }
        for n in 0..16 {
            let v = self.exe.i(0x634ea + n * 2);
            let driver = self.league.table[v as usize & 15].0;
            if n > 5 {
                let at = 0x634b8 + (v & 0xfc) as usize;
                let (x, y) = (self.exe.i(at), self.exe.i(at + 2) + (v & 3) * 8);
                self.s.queue(x, y, driver, kind::FIXED);
            } else {
                let hidden = self.move_league_driver(n);
                // While one group moves, the other one blinks.
                if !hidden || self.s.tick & 0x1f < 0x10 {
                    self.s.queue(self.places[n * 2], self.places[n * 2 + 1], driver, kind::CLIP_X);
                }
            }
        }
    }

    /// `draw_league_banner_at` (`0x25297`) for the question.
    // mm2_fn 0x25297
    fn draw_season_question(&mut self, x: i32) {
        self.s.queue(x, 0x90, 0x1d, kind::CLIP_X);
        self.s.queue(x + 0x44, 0xa0, 0x1f, kind::CLIP_X);
        self.s.queue(x + 0x74, 0xa0, 0x1e, kind::CLIP_X);
        let wave = [0, 1, 2, 1][(self.s.tick & 0xf) as usize >> 2];
        // The arrow points to the answer.
        let (dx, k) = if self.league.again { (wave, kind::CLIP_X) } else { (-wave, kind::MIRRORED) };
        self.s.queue(x + 0x5c + dx, 0xa0, 0x20, k);
    }

    /// `animate_league_drivers` (`0x250c1`); true while driver `n` blinks.
    // mm2_fn 0x250c1
    fn move_league_driver(&mut self, n: usize) -> bool {
        match self.stage {
            0..=6 | 0x13 => {}
            7..=0x12 => return n <= 2,
            0x19..=0x24 => {}
            0x25..=0x2f => return n >= 3,
            0x30 => {
                if n <= 2 {
                    self.places[n * 2] = self.exe.i(0x634de + n * 4);
                    self.places[n * 2 + 1] = self.exe.i(0x634e0 + n * 4);
                }
            }
            0x31..=0x38 if n >= 3 => {
                self.places[n * 2] += if n == 4 { 2 } else { -2 };
                if self.places[n * 2 + 1] != self.exe.i(0x634d8 + (n - 3) * 2) {
                    self.places[n * 2 + 1] += if n == 4 { -1 } else { 1 };
                }
            }
            0x14..=0x18 | 0x42..=0x46 if n <= 2 => {
                self.places[n * 2] += if n == 1 { 4 } else { -4 };
            }
            _ => {}
        }
        false
    }
}
