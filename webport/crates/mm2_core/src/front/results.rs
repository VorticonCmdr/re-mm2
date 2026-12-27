//! The screens around a race: drivers before it, podium, standings, life lost, game over, the end
//! of a mode (`0x1b311`-`0x1b513`, `0x20c9e`-`0x21330`, `0x22043`-`0x2334a`).

use super::*;

/// A driver on the podium (`0x82903`): waiting, rising, bouncing, standing.
#[derive(Clone, Copy, Default)]
struct Step {
    state: i32,
    x: i32,
    y: i32,
    goal: i32,
    time: i32,
    height: i32,
    speed: i32,
}

impl Front {
    // ---- life lost

    /// `show_life_lost` (`0x1b311`).
    // mm2_fn 0x1b311
    pub(super) async fn show_life_lost(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.menu_background().await;
        self.colours(0x60d5c).await;
        // `load_life_lost_sheets` (`0x1d962`).
        self.s.sheet.restart();
        self.sheet(0x61878).await;
        self.s.faces = self.s.sheet.end;
        self.sheet(0x618da).await;
        self.cut(0x618f4);
        self.name_tags().await;
        self.draw_all_tags();
        self.driver_faces(&[self.player[0].driver], true).await;
        self.stage = 0;
        let (mut x, mut y) = (2, 0x114);
        self.s.tick = 0;
        self.old = self.keys;
        self.s.blank_palette();
        self.stop_sounds();
        self.music(6);
        loop {
            self.menu_frame().await;
            if self.stage > 0x1e {
                return;
            }
            if self.s.tick & 7 == 0 {
                self.stage += 1;
            }
            // `draw_life_lost` (`0x1b3cd`).
            self.s.masks = vec![[0xb0, 0x9c, 0x10, 0x10]];
            if x != 0x102 {
                x += 8;
            }
            self.s.queue(x, 0x114, 0, kind::CLIP_X);
            if self.s.tick & 1 != 0 {
                match self.stage {
                    8..=9 if y != 0x11c => y += 1,
                    0x14.. if y != 0x114 => y -= 1,
                    _ => {}
                }
            }
            let lives = (self.lives + (self.stage <= 0x13) as i32).min(9);
            self.s.queue(x + 0x34, y, lives + 1, kind::CLIP_X);
            let look = (self.s.tick & 0x3f) >> 5;
            self.s.queue(0x108, 0xd8, 0xb + look, kind::FIXED);
            let driver = self.player[0].driver;
            let shift = self.tag_shift(driver);
            self.s.queue(0x108 + shift, 0x108, driver + 0x12, kind::FIXED);
            self.s.queue(0x100, 0xd0, 0xd, kind::FRAME);
            self.end_frame();
        }
    }

    // ---- podium

    /// `show_podium` (`0x20c9e`).
    // mm2_fn 0x20c9e
    pub(super) async fn show_podium(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.picture(0x60e92).await;
        self.background_colours(0x60c47).await;
        // `load_podium_sheets` (`0x1db96`).
        self.s.sheet.restart();
        self.s.faces = 0;
        self.sheet(0x61aca).await;
        self.name_tags().await;
        self.cut(0x61926);
        self.sheet(0x61d42).await;
        for n in 0..4 {
            let driver = self.podium[n];
            if n >= 2 && !(0..16).contains(&driver) {
                break;
            }
            self.driver_picture(driver, n == 0).await;
        }
        self.draw_all_tags();
        // `count_podium_drivers` (`0x212f4`).
        let cars = match (self.players, self.podium_kind) {
            (1, 1 | 3) => 4,
            (1, _) => 2,
            (n, _) => n,
        };
        let list = match cars {
            _ if self.team => 0x63380,
            4 => 0x63390,
            3 => 0x633a0,
            _ => 0x633ac,
        };
        let mut steps = [Step::default(); 4];
        for (n, s) in steps.iter_mut().enumerate().take(cars as usize) {
            *s = Step {
                state: (n == 0) as i32,
                x: self.exe.i(list + n * 4),
                y: 0x40,
                goal: self.exe.i(list + n * 4 + 2),
                time: 0,
                height: 0x20,
                speed: 0x20,
            };
        }
        // Happy faces for the winners, the others get their second picture.
        let podium = self.podium;
        let winners = if self.humans == 1 {
            if self.podium_kind != 3 && self.against_cpu { 1 } else { 2 }
        } else if self.team {
            2
        } else {
            1
        };
        let losers = if self.humans == 1 || self.team { winners } else { cars - 1 };
        self.driver_faces(&podium[..winners as usize], false).await;
        self.driver_faces(&podium[winners as usize..(winners + losers).min(4) as usize], true).await;
        self.selected = false;
        self.old = self.keys;
        self.s.on_clean = true;
        self.draw_podium_blocks(cars);
        self.s.draw_queue();
        self.s.on_clean = false;
        self.on_pages(&[0, 1], |f| {
            f.draw_podium_blocks(cars);
            f.s.draw_queue();
        });
        self.stop_sounds();
        self.music(0x8a);
        self.s.blank_palette();
        self.s.tick = 0;
        self.drawn = 0;
        let mut shown = 0;
        loop {
            self.menu_frame().await;
            let (text, at) = if self.tournament_end {
                (0x62c8b, 0xc087)
            } else if self.players == 1 && self.podium_kind == 1 {
                self.challenge_text()
            } else {
                (0x62c74, 0xc08b)
            };
            self.blinking(text, at);
            self.animate_podium(&mut steps[..cars as usize]);
            if self.s.tick == 0xbb8 {
                return;
            }
            if shown <= 0xfa {
                shown += 1;
            } else if self.pressed(0x80) {
                return;
            }
            self.end_frame();
        }
    }

    /// The heading after a challenge race (`0x20f3a`).
    fn challenge_text(&self) -> (usize, u16) {
        let [first, second, ..] = self.outcome.order;
        if self.level + 1 == 0x19 {
            if first == 1 { (0x62cc0, 0xc08b) } else { (0x62cf0, 0xc08a) }
        } else if first == 1 || second == 1 {
            (0x62ca9, 0xc08b)
        } else {
            (0x62cd7, 0xc08a)
        }
    }

    /// `animate_podium` (`0x20fe7`).
    // mm2_fn 0x20fe7
    fn animate_podium(&mut self, steps: &mut [Step]) {
        let mut left = steps.len();
        let mut n = 0;
        while left > 0 {
            match steps[n].state {
                0 => return,
                1 => {
                    if steps[n].y == 0x80 && left != 1 {
                        steps[n + 1].state = 1;
                    }
                    steps[n].y += 4;
                    if steps[n].y == steps[n].goal {
                        steps[n].state = 2;
                    }
                }
                2 => bounce(&mut steps[n], &self.exe),
                _ => {}
            }
            self.draw_podium_driver(steps[n], n, left as i32);
            n += 1;
            left -= 1;
        }
    }

    /// `draw_podium_driver` (`0x210b4`): `left` drivers are still to be drawn, this one included;
    /// it also counts the places from below.
    // mm2_fn 0x210b4
    fn draw_podium_driver(&mut self, s: Step, _n: usize, left: i32) {
        let mut face = (left - 1) * 2 + ((self.s.tick & 0x3f) >> 5);
        if self.s.tick >= 0xfa {
            face = 0x2c + left;
        }
        self.s.queue(s.x, s.y, face, kind::FACE);
        if s.state == 3 {
            let driver = self.podium[left as usize - 1];
            let blink = self.s.tick & 0x40 == 0;
            let name = (driver + 8, true);
            let (sprite, is_name) = if !blink {
                name
            } else if self.humans == 1 {
                if self.one_player_mode == 2 { (left + 0x28, false) } else { name }
            } else if self.tournament_end {
                name
            } else {
                // Places for two and three players, winners and losers, or 1st to 4th.
                let place = match (self.humans, left) {
                    (2, 1) | (3, 1) => 0x24,
                    (3, 2) => 0x26,
                    (2 | 3, _) => 0x28,
                    _ if self.team => if left <= 2 { 0x24 } else { 0x28 },
                    (_, 1) => 0x24,
                    (_, 2) => 0x25,
                    (_, 3) => 0x27,
                    _ => 0x28,
                };
                (place, false)
            };
            let shift = if is_name { self.tag_shift(driver) } else { 0 };
            self.s.queue(s.x + shift, s.y + 0x30, sprite, kind::FIXED);
        }
        self.s.queue(s.x - 8, s.y - 8, 0x18, kind::FRAME);
    }

    /// `draw_podium_blocks` (`0x21263`).
    // mm2_fn 0x21263
    fn draw_podium_blocks(&mut self, cars: i32) {
        let mut at = match cars {
            _ if self.team => 0x633b4,
            4 => 0x633e6,
            3 => 0x63418,
            _ => 0x6343e,
        };
        let count = self.exe.w(at);
        at += 2;
        for _ in 0..count {
            for drawn in [!self.team, true] {
                if drawn {
                    let e = &self.exe;
                    self.s.queue(e.i(at), e.i(at + 2), e.i(at + 4), kind::FIXED);
                }
                at += 6;
            }
        }
    }

    // ---- end of a mode

    /// `show_win_game` (`0x22043`): `winner` and what was won (`won`: league, head-to-head,
    /// challenge, party).
    // mm2_fn 0x22043
    pub(super) async fn show_win_game(&mut self) {
        self.stop_sounds();
        self.music(0x81);
        self.open_screen().await;
        self.name_letters().await;
        // `load_win_game_sheets` (`0x1da95`).
        self.s.sheet.restart();
        self.sheet(0x61c50).await;
        self.s.faces = self.s.sheet.end;
        self.sheet(0x618da).await;
        self.cut(0x618f4);
        self.name_tags().await;
        self.sheet(0x61c62).await;
        self.draw_all_tags();
        self.background(0x60e4a).await;
        self.picture(0x60e5c).await;
        self.driver_faces(&[self.winner], false).await;
        let won = self.won as usize;
        let mut y = 0xc8;
        self.old = self.keys;
        let mut letters = 0;
        let mut x = self.exe.i(0x6332c + won * 2);
        self.stage = [0, 5, 8, 8][won];
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            if self.s.tick & 7 == 0 {
                self.stage += 1;
            }
            // `draw_win_game` (`0x22170`).
            self.s.queue(0xf8, 0xc0, 0, kind::FIXED);
            if y != 0x8e && self.stage >= 0x19 {
                y -= 1;
            }
            let shift = self.tag_shift(self.winner);
            self.s.queue(0x108 + shift, y + 0x30, self.winner + 8, kind::FIXED);
            self.s.queue(0x100, y - 8, 3, kind::FRAME);
            let face = 1 + ((self.s.tick & 0x1f) >> 4);
            self.s.queue(0x108, y, face, kind::FACE);
            for n in 0..self.exe.i(0x6331a) {
                self.title_letter(0x6331c, n, 0x100 + n * 8, 0x118);
            }
            let text = [0x632c2, 0x632dc, 0x632f6, 0x6330a][won];
            let left = self.exe.i(0x63334 + won * 2);
            for n in 0..self.exe.i(text - 2) {
                if n < letters {
                    self.title_letter(text, n, n * 8 + left, 0x108);
                    continue;
                }
                if n > letters {
                    break;
                }
                // The next letter flies in from the right.
                if n * 8 + left != x {
                    x -= 0x10;
                    self.title_letter(text, n, x, 0x108);
                    break;
                }
                self.title_letter(text, n, x, 0x108);
                letters += 1;
                let mut next = n;
                if self.exe.w(text + letters as usize * 2) == 0xff {
                    letters += 1;
                    next += 1;
                }
                x = self.exe.i(0x6332c + won * 2);
                if next & 1 == 0 {
                    x += 8;
                }
                break;
            }
            if self.stage > 0x28 && self.keys == 0x80 && self.old != 0x80 {
                return;
            }
            self.end_frame();
        }
    }

    /// `draw_title_letter_at` (`0x22365`).
    // mm2_fn 0x22365
    fn title_letter(&mut self, text: usize, n: i32, x: i32, y: i32) {
        let c = self.exe.i(text + n as usize * 2);
        if c != 0xff {
            self.s.queue(x, y, c + 0x18, kind::CLIP_X);
        }
    }

    /// `show_game_over` (`0x223a3`).
    // mm2_fn 0x223a3
    pub(super) async fn show_game_over(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        // `load_game_over_sheets` (`0x1da3d`).
        self.s.sheet.restart();
        self.sheet(0x61bfe).await;
        self.s.faces = self.s.sheet.end;
        self.sheet(0x618da).await;
        self.driver_picture(self.player[0].driver, false).await;
        self.sheet(0x61bec).await;
        self.background(0x60e35).await;
        self.picture(0x60e20).await;
        // One grey for the colours around number 31.
        let grey = [0x5d, 0x5e, 0x5f].map(|i| self.s.palette_now[i]);
        for i in [0x57, 0x5a, 0x60, 0x63] {
            self.s.palette_now[i..i + 3].copy_from_slice(&grey);
        }
        self.driver_faces(&[self.player[0].driver], true).await;
        // The letters: moving, y.
        let mut letters = [(false, 0x1c8); 9];
        for (n, l) in letters.iter_mut().enumerate() {
            *l = (n == 0, if matches!(n, 0 | 2..=7) { 0x1c0 } else { 0x1c8 });
        }
        self.stage = 0;
        self.old = 0x80;
        self.stop_sounds();
        self.music(9);
        self.drawn = 0;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            if self.s.tick & 7 == 0 {
                self.stage += 1;
            }
            if self.drawn != 2 {
                self.drawn += 1;
                self.game_over_text();
            }
            self.draw_game_over(&mut letters);
            // The original asks for a key that was already down in the frame before.
            if self.stage == 0x640 || (self.stage >= 0x1e && self.keys & self.old & 0x80 != 0) {
                return;
            }
            self.end_frame();
        }
    }

    /// "CHALLENGE RACE n-TRACK" (`0x224d1`).
    fn game_over_text(&mut self) {
        self.s.font_size = 2;
        let mut text = self.exe.bytes(0x62a37, 0x26);
        text.resize(0x60, b' ');
        let race = self.level as u8 + 1;
        let (mut at, mut len) = (0x13, 0x10);
        if race >= 10 {
            text[0x11] = race / 10 + b'0';
            text[0x12] = race % 10 + b'0';
            (at, len) = (0x14, 0x11);
        } else {
            text[0x11] = race + b'0';
        }
        text[at] = b'-';
        let track = self.exe.w(0x77eb2 + self.level as usize * 14);
        let name = self.track_name(track as i32);
        text[at + 2..at + 2 + name.len()].copy_from_slice(&name);
        len += name.len();
        text[1] += (0x28 - len as u8) >> 1;
        self.s.text(&text);
    }

    /// A name from `track_names` (`0x7c528`).
    pub(super) fn track_name(&self, track: i32) -> Vec<u8> {
        let mut at = 0x7c528;
        for _ in 0..track {
            at += 1 + self.exe.b(at) as usize;
        }
        self.exe.bytes(at + 1, self.exe.b(at) as usize)
    }

    /// `draw_game_over` (`0x225eb`).
    // mm2_fn 0x225eb
    fn draw_game_over(&mut self, letters: &mut [(bool, i32); 9]) {
        self.s.queue(0x100, 0xf8, 0xc, kind::FIXED);
        let face = if self.stage >= 0x1e { 0xb } else { 9 + ((self.s.tick & 0x1f) >> 4) };
        self.s.queue(0x108, 0xdf, face, kind::FIXED);
        for n in 0..9 {
            if !letters[n].0 {
                return;
            }
            let mut x = letters[n].1;
            let at = 0x6329c + n * 4;
            if x == self.exe.i(at) {
                if n < 8 {
                    letters[n + 1].0 = true;
                }
                x += 0x10;
            }
            x -= 0x10;
            letters[n].1 = x;
            self.s.queue(x + if n == 3 { 4 } else { 0 }, self.exe.i(at + 2), n as i32, kind::CLIP_X);
        }
    }

    // ---- standings

    /// `show_standings` (`0x22698`). Ends with `sel` 0 for "no other race" after all races.
    // mm2_fn 0x22698
    pub(super) async fn show_standings(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.s.tick = 0;
        // `load_standings_sheets` (`0x1d9de`).
        self.s.sheet.restart();
        self.sheet(0x61b5c).await;
        self.sheet(0x618f4).await;
        self.name_tags().await;
        self.cut(0x61bb6);
        self.s.faces = self.s.sheet.end;
        for _ in 0..self.players {
            self.cut(0x618da);
        }
        self.draw_all_tags();
        for n in 0..4 {
            let driver = self.player[n].driver;
            if n >= 2 && !(0..16).contains(&driver) {
                break;
            }
            self.driver_picture(driver, n == 0).await;
        }
        for n in 0..self.players as usize {
            self.driver_faces(&[self.player[n].driver], false).await;
        }
        self.menu_background().await;
        self.picture(match self.opponents + 1 {
            4 => 0x60d6e,
            3 => 0x60d81,
            _ => 0x60d94,
        })
        .await;
        self.selected = false;
        self.cursor = (0x108, 0xe6);
        self.sel = 1;
        self.stage = 0;
        self.old = 0x80;
        self.anim[0] = 0;
        self.pick.idle = 0;
        self.drawn = 0;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            self.anim[0] += 1;
            self.pick.idle += 1;
            if self.pick.idle == 0xbb8 {
                self.sel = 0;
                self.selected = true;
            } else if self.keys != 0 {
                self.pick.idle = 0;
            }
            self.standings_texts();
            self.draw_race_again();
            if self.selected {
                return;
            }
            self.draw_standings();
            self.end_frame();
        }
    }

    /// `draw_race_again` (`0x2286b`): the question, or the number of the race in a tournament.
    // mm2_fn 0x2286b
    fn draw_race_again(&mut self) {
        if !self.in_tournament {
            self.blinking(0x629e0, 0xc2cf);
            self.texts(&[0x629ef, 0x629f6]);
            let step = self.check_select();
            self.count = 2;
            self.last = 1;
            self.step_selection(step);
            let (x, y, moved) = self.draw_cursor_rows(0x1f, 16);
            let w = if self.sel == 0 { 0x20 } else { 0x28 };
            self.s.queue(x + w + if moved { 2 } else { 0 }, y, 0x1f, kind::MIRRORED);
            return;
        }
        let mut text = self.exe.bytes(0x629c6, 9);
        text[3] += 1;
        text.push(self.race_number as u8 + b'0');
        self.s.text(&text);
        self.text(0x629cf);
        if self.pressed(0x80) {
            self.selected = true;
        }
    }

    /// The entry of the driver count in a list of places (`0x22d6f`).
    fn places_for(&self, list: usize) -> usize {
        list + match self.players {
            1 => 0,
            2 => 4,
            3 => 12,
            _ => 24,
        }
    }

    /// `draw_standings_texts` (`0x22914`).
    // mm2_fn 0x22914
    fn standings_texts(&mut self) {
        if !self.in_tournament {
            if self.drawn == 2 {
                return;
            }
            self.drawn += 1;
            self.s.font_size = 0;
            let list = self.places_for(0x6324c);
            for n in 0..self.players as usize {
                let (hi, lo) = (self.exe.b(list + n * 4), self.exe.b(list + n * 4 + 2));
                let mut codes = self.s.encode(&self.exe.text(0x629fc));
                codes[0] = hi;
                codes[1] = lo;
                self.s.draw_codes(&codes, 0);
                codes[1] = lo.wrapping_sub(0x40);
                codes[4..7].copy_from_slice(&[0x13, 0xe, 0x13]);
                self.s.draw_codes(&codes, 0);
                let mut codes = self.s.encode(&self.exe.text(0x62a03));
                codes[0] = hi;
                codes[1] = lo.wrapping_add(0xb);
                self.s.draw_codes(&codes, 0);
            }
            return;
        }
        self.s.font_size = 0;
        let list = self.places_for(0x63274);
        let result = self.outcome.result as i32;
        for n in 0..self.players as usize {
            let mut codes = self.s.encode(&self.exe.text(0x62a0b));
            codes[0] = self.exe.b(list + n * 4);
            codes[1] = self.exe.b(list + n * 4 + 2);
            self.s.draw_codes(&codes, 0);
            let car = n as i32 + 1;
            if car != result && !(self.team && car == result + 2) {
                continue;
            }
            // The winner's line blinks: the points, or blanks.
            let (hi, lo) = (codes[0], codes[1]);
            let mut codes = if self.s.tick & 0xf > 3 {
                let mut c = self.s.encode(&self.exe.text(0x62a13));
                c[9] = self.race_number as u8 + 0x1a;
                c
            } else {
                self.s.encode(&self.exe.text(0x62a25))
            };
            let (lo, borrow) = lo.overflowing_sub(0x44);
            codes[0] = hi - borrow as u8;
            codes[1] = lo;
            self.s.draw_codes(&codes, 0);
        }
    }

    /// `draw_standings` (`0x22ac6`).
    // mm2_fn 0x22ac6
    fn draw_standings(&mut self) {
        let list = self.places_for(0x63224);
        let place = |f: &Self, n: usize| (f.exe.i(list + n * 4), f.exe.i(list + n * 4 + 2));
        for n in 0..self.players as usize {
            let (x, y) = place(self, n);
            let face = if self.anim[0] < 0xc8 {
                0x20 + n as i32 * 2 + ((self.s.tick & 0x1f) >> 4)
            } else {
                0x20 + self.players * 2 + n as i32
            };
            self.s.queue(x, y, face, kind::FIXED);
            let driver = self.player[n].driver;
            let shift = self.tag_shift(driver);
            self.s.queue(x + shift + 1, y + 0x30, driver + 0xf, kind::FIXED);
        }
        for n in 0..self.players as usize {
            let (x, y) = place(self, n);
            if self.in_tournament {
                self.draw_number(x - 0x18 + 0x40, y + 0x12 + 0x2e, self.player[n].wins);
            } else {
                let driver = self.player[n].driver;
                self.draw_number(x - 0x18, y + 0x12, self.stat(driver, 4));
                self.draw_number(x + 0x44, y + 0x12, self.stat(driver, 5));
            }
        }
    }

    /// `split_number` (`0x22c5a`) and `draw_number` (`0x22cd6`): the digits stand closer around
    /// the middle.
    // mm2_fn 0x22cd6
    fn draw_number(&mut self, mut x: i32, y: i32, value: i32) {
        let d = [value / 1000, value / 100 % 10, value / 10 % 10, value % 10];
        let mut started = false;
        for (n, shift, back) in [(0, 0xe, 3), (1, 9, 3), (2, 4, 4)] {
            started |= d[n] != 0;
            if started {
                self.s.queue(x - shift, y, d[n], kind::FIXED);
                x += back;
            }
        }
        self.s.queue(x, y, d[3], kind::FIXED);
    }

    // ---- before a race

    /// `show_pre_race_screen` (`0x22d97`).
    // mm2_fn 0x22d97
    pub(super) async fn show_pre_race(&mut self) {
        self.pre_race().await;
        self.stop_sounds();
        self.music(0x82);
    }

    /// `swap_drivers_3_and_4` (`0x231e4`).
    fn swap_3_and_4(&mut self) {
        if self.humans != 3 {
            self.grid.swap(2, 3);
        }
    }

    // mm2_fn 0x22da8
    async fn pre_race(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        // `load_pre_race_sheets` (`0x1d9a5`).
        self.s.sheet.restart();
        self.s.faces = 0;
        self.sheet(0x61ac2).await;
        self.name_tags().await;
        self.sheet(0x61bda).await;
        self.draw_all_tags();
        if self.players != 1 {
            self.opponents = self.players - 1;
            for n in 0..self.players as usize {
                self.grid[n] = self.player[n].driver;
            }
        } else {
            for n in (0..self.opponents as usize).rev() {
                self.grid[n + 1] = self.grid[n];
            }
            self.grid[0] = self.player[0].driver;
        }
        self.swap_3_and_4();
        for n in 0..4 {
            let driver = self.grid[n];
            if n >= 2 && !(0..16).contains(&driver) {
                break;
            }
            self.driver_picture(driver, n == 0).await;
        }
        let cars = self.opponents + 1;
        let faces = self.grid;
        self.driver_faces(&faces[..cars as usize], false).await;
        let upper = (cars >> 1) + (self.players == 3) as i32;
        self.menu_background().await;
        self.picture(match cars {
            4 => 0x60d38,
            3 => 0x60d4a,
            _ => 0x60d5c,
        })
        .await;
        if self.team {
            self.team_colours();
        }
        let goals = match cars {
            4 => 0x63200,
            2 => 0x6320e,
            _ => 0x63208,
        };
        let starts = match cars {
            4 => 0x63212,
            3 => 0x6321a,
            _ => 0x63220,
        };
        let mut arrived = 0;
        let mut x = 0x200;
        let mut waited = 0;
        let mut blink = 0;
        self.selected = false;
        self.old = self.keys;
        self.anim[0] = 0;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            self.anim[0] += 1;
            if self.selected {
                blink += 1;
                if !self.to_grid {
                    let tick = std::mem::replace(&mut self.s.tick, blink);
                    self.blinking(0x629bc, 0xc351);
                    self.s.tick = tick;
                }
                if self.to_grid && self.keys == 0x80 {
                    return;
                }
            }
            if arrived == cars {
                self.selected = true;
            } else if self.exe.i(goals + arrived as usize * 2) == x {
                arrived += 1;
                x = self.exe.i(starts + arrived as usize * 2);
            } else {
                x += if arrived < upper { -0x10 } else { 0x10 };
            }
            self.draw_pre_race(goals, arrived, x, upper, cars);
            if !self.to_grid && waited == 0x3c {
                if self.keys != 0 && self.keys & self.old == 0 {
                    break;
                }
            } else {
                waited += 1;
            }
            self.end_frame();
        }
        self.swap_3_and_4();
    }

    /// The frames of the two teams (`0x22f50`).
    fn team_colours(&mut self) {
        const RED: [u8; 3] = [0x31, 0x15, 0x15];
        const COLOURS: [(usize, [u8; 3]); 8] = [
            (0xff, RED), (0x102, [0x38, 0x1e, 0x1e]), (0x10b, [0xc, 0xc, 0x31]), (0x10e, [0x1e, 0x1e, 0x38]),
            (0x117, [0x25, 5, 5]), (0x11a, [0x2b, 0xc, 0xc]), (0x111, [5, 5, 0x25]), (0x114, [0xc, 0xc, 0x2b]),
        ];
        for (at, rgb) in COLOURS {
            self.s.palette_now[at..at + 3].copy_from_slice(&rgb);
        }
    }

    /// `draw_pre_race` (`0x23209`).
    // mm2_fn 0x23209
    fn draw_pre_race(&mut self, goals: usize, arrived: i32, moving: i32, upper: i32, cars: i32) {
        for n in 0..cars {
            if arrived < n {
                break;
            }
            let there = arrived != n;
            let x = if there { self.exe.i(goals + n as usize * 2) } else { moving };
            let y = if upper > n { 0xa0 } else { 0x110 };
            let (face, k) = if self.anim[0] < 0xc8 {
                (n * 2 + ((self.s.tick & 0x1f) >> 4), kind::CLIP_X)
            } else {
                (n + 0x21, kind::FIXED)
            };
            self.s.queue(x, y, face, k);
            if there {
                let driver = self.grid[n as usize];
                let shift = self.tag_shift(driver);
                self.s.queue(x + shift + 1, y + 0x30, driver + 0x10, kind::FIXED);
            }
        }
        if cars == 2 {
            self.s.queue(0x90, 0x108, 0x20, kind::FIXED);
            self.s.queue(0x140, 0xb8, 0x20, kind::FIXED);
        }
    }
}

/// The bouncing of a podium driver (`0x2104c`): each time half as high.
// mm2_fn 0x212e0
fn bounce(s: &mut Step, exe: &Exe) {
    s.time += 1;
    if s.speed < 0 && -s.speed == s.height {
        s.height >>= 1;
        if s.height == 0 {
            s.state = 3;
        } else {
            s.speed = s.height;
            s.time = 0;
        }
        return;
    }
    s.speed -= 1;
    let step = |s: &mut Step| match s.speed {
        0 => {}
        v if v < 0 => s.y += 1,
        _ => s.y -= 1,
    };
    let mut v = s.speed.abs();
    while v >= 8 {
        v -= 8;
        step(s);
    }
    if v != 0 && exe.b(0x63458 + ((v as usize * 8) & 0x38) + (s.time as usize & 7)) != 0 {
        step(s);
    }
}
