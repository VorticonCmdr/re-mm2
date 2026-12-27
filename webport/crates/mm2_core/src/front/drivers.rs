//! Driver selection, statistics and the name editor (`0x21331`-`0x22042`, `0x2602a`-`0x26d27`).

use super::records::{RecordText, RACE_RECORDS, TRIAL_RECORDS};
use super::*;

#[derive(Default)]
pub(super) struct Pick {
    /// `0x82723`, `0x82725` (0 to 3: chosen, moving, arrived, shown).
    driver: i32,
    state: i32,
    /// `0x8271f`, `0x82721`: where the first face has to be, and the step.
    goal: i32,
    step: i32,
    up: i32,
    down: i32,
    /// `0x82729`, `0x8272b`.
    face: i32,
    face_time: i32,
    /// `0x82b25`, `0x82b23`, `0x82b2d`: time counters for the changing name line.
    time: i32,
    seconds: i32,
    third: i32,
    /// `0x82b29`: the points are ready in the sheet.
    points_ready: bool,
    text: Vec<u8>,
    /// `0x82c21`, also used by the other screens that end by themselves.
    pub(super) idle: i32,
    corner: i32,
    /// `0x82c47`: VIEW STATISTICS.
    statistics: bool,
    /// `0x8170d`.
    asked: bool,
    big_faces: Vec<u8>,
    records: Vec<RecordText>,
    /// `0x82b17`.
    typed: i32,
}

const IDLE_LIMIT: i32 = 0x2ee0;

impl Front {
    /// `view_statistics` (`0x21331`).
    // mm2_fn 0x21331
    pub(super) async fn view_statistics(&mut self) -> Flow {
        self.to_grid = false;
        self.pick.statistics = true;
        self.pick.records = (0..29 * 2)
            .map(|n| self.record(RACE_RECORDS + n * 6))
            .chain((0..27 * 2).map(|n| self.record(TRIAL_RECORDS + n * 6)))
            .collect();
        self.driver_select().await
    }

    /// `select_driver` (`0x213b9`): into `player`.
    pub(super) async fn select_driver(&mut self) -> Flow {
        self.to_grid = false;
        self.run_driver_select().await
    }

    /// `run_driver_select` (`0x213c2`): into `grid` with `to_grid`.
    pub(super) async fn run_driver_select(&mut self) -> Flow {
        self.pick.statistics = false;
        self.driver_select().await
    }

    /// The driver chosen as number `n`, 0xff for none yet.
    fn chosen(&self, n: usize) -> i32 {
        if self.to_grid {
            self.grid[n & 15]
        } else {
            self.player.get(n).map_or(NONE, |p| p.driver)
        }
    }

    // mm2_fn 0x213d0
    async fn driver_select(&mut self) -> Flow {
        self.open_driver_select().await;
        self.pick.asked = false;
        self.drawn = 0;
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return Ok(());
            }
            self.pick.idle += 1;
            if self.pick.idle == IDLE_LIMIT {
                return Err(Restart);
            }
            if self.keys != 0 {
                self.pick.idle = 0;
            }
            self.pick.time += 1;
            if self.pick.time & 0x3f == 0 {
                self.pick.seconds += 1;
                self.pick.third = (self.pick.third + 1) % 3;
            }
            if self.selected {
                if self.pick.statistics {
                    return Ok(());
                }
                self.ask_name();
                if !self.pressed(0x80) {
                    self.end_frame();
                    continue;
                }
                self.pick.asked = false;
                if self.sel != 0 {
                    self.rename_driver().await;
                    self.pick.asked = false;
                    if self.stage + 1 != self.players {
                        self.reopen_driver_select().await;
                    }
                }
                self.pick.state = 0;
                let (n, driver) = (self.stage as usize, self.pick.driver);
                if self.to_grid {
                    self.grid[n & 15] = driver;
                } else if let Some(p) = self.player.get_mut(n) {
                    p.driver = driver;
                }
                self.stage += 1;
                if self.stage == self.players {
                    return Ok(());
                }
                self.selected = false;
                self.keys = self.way_to_next();
                self.select_input();
                self.scroll_drivers();
            } else {
                if self.pick.statistics && self.drawn != 2 {
                    self.drawn += 1;
                    self.draw_statistics();
                }
                if self.pick.state == 2 {
                    // `copy_big_face` (`0x25cb0`).
                    let from = self.pick.driver as usize * 0x1200;
                    let to = self.s.faces;
                    self.s.sheet.px[to..to + 0x1200].copy_from_slice(&self.pick.big_faces[from..from + 0x1200]);
                    self.pick.state = 3;
                    self.pick.seconds = 0;
                    self.pick.time = 0;
                    self.pick.third = 0;
                    self.pick.face = 0;
                    self.pick.face_time = 0;
                    self.anim[0] = 0xc;
                    self.drawn = 0;
                }
                self.make_points_text();
                self.select_input();
                self.scroll_drivers();
                self.draw_driver_select();
            }
            if !self.pick.statistics {
                self.draw_select_prompts();
            }
            self.end_frame();
        }
    }

    /// The question for a new name (`0x21474`).
    fn ask_name(&mut self) {
        self.pick.state = 2;
        self.draw_driver_select();
        if !self.pick.asked {
            self.pick.asked = true;
            let driver = self.pick.driver;
            // A driver with the name from the game is asked with YES chosen.
            let same = self.driver_name(driver) == self.exe.bytes(0x60010 + driver as usize * 6, 6);
            self.sel = same as i32;
        }
        if self.drawn != 3 {
            self.drawn += 1;
            self.s.clear_text(0xc351, 0x14);
            self.s.clear_text(0xc3d1, 0x14);
        }
        self.blinking(0x62a5d, 0xc2d4);
        self.texts(&[0x62a74, 0x62a6d]);
        self.cursor(2, 0x29, |f| if f.sel == 0 { 0x20 } else { 0x28 });
    }

    /// The nearest free face after a choice (`0x2168e`), as a key.
    fn way_to_next(&self) -> u8 {
        let others = self.stage - 1;
        let taken = |driver: i32| (0..others as usize).any(|n| self.chosen(n) == driver);
        let (mut up, mut down) = (self.pick.driver, self.pick.driver);
        loop {
            up = (up - 1) & 15;
            down = (down + 1) & 15;
            if others == 0 || !taken(up) {
                return 1;
            }
            if !taken(down) {
                return 2;
            }
        }
    }

    /// `driver_select_input` (`0x21998`).
    // mm2_fn 0x21998
    fn select_input(&mut self) {
        self.selected = false;
        self.pick.up = 0;
        self.pick.down = 0;
        if self.pick.goal != self.places[0] {
            return;
        }
        if self.keys == 0x80 && self.old & 0x80 == 0 {
            self.sfx(0x88);
            self.selected = true;
            self.drawn = 0;
            return;
        }
        let step = match self.keys {
            k if k & 1 != 0 => -1,
            k if k & 2 != 0 => 1,
            _ => return,
        };
        self.pick.state = 1;
        loop {
            self.pick.driver = (self.pick.driver + step) & 15;
            *(if step < 0 { &mut self.pick.up } else { &mut self.pick.down }) += 1;
            let taken = (0..self.players as usize).any(|n| self.chosen(n) == self.pick.driver);
            if self.players == 1 || !taken {
                return;
            }
        }
    }

    /// `scroll_drivers` (`0x21a77`): the 16 faces are a ring, 72 pixels apart.
    // mm2_fn 0x21a77
    fn scroll_drivers(&mut self) {
        fn wrap(y: i32) -> i32 {
            match y {
                0x358 => -0x128,
                -0x170 => 0x310,
                y => y,
            }
        }
        if self.pick.up != 0 {
            self.pick.step = 6;
            for _ in 0..self.pick.up {
                self.pick.goal = wrap(self.pick.goal + 0x48);
            }
        } else if self.pick.down != 0 {
            self.pick.step = -6;
            for _ in 0..self.pick.down {
                self.pick.goal = wrap(self.pick.goal - 0x48);
            }
        }
        if self.pick.goal == self.places[0] {
            if self.pick.state != 3 {
                self.pick.state = 2;
                self.pick.face = 0;
                self.pick.face_time = 0;
            }
            return;
        }
        for y in &mut self.places[..16] {
            *y = wrap(*y + self.pick.step);
        }
    }

    /// `draw_driver_select` (`0x21b53`).
    // mm2_fn 0x21b53
    fn draw_driver_select(&mut self) {
        let driver = self.pick.driver;
        if self.players <= 1 && self.pick.state == 3 {
            let champion = [self.stat(driver, 0) == 0x19, self.stat(driver, 1) == 0x19, self.stat(driver, 2) == 0];
            if self.pick.statistics {
                for (n, y) in [0x110, 0x12a, 0x144].into_iter().enumerate() {
                    if champion[n] {
                        self.s.queue(0x1a0, y, 0x2d, kind::NORMAL);
                    }
                }
            } else if champion.get(self.one_player_mode as usize) == Some(&true) {
                self.s.queue(0x90, 0xe7, 0x2d, kind::NORMAL);
                self.s.queue(0xd9, 0xe7, 0x2d, kind::NORMAL);
            }
        }
        if !self.selected {
            self.draw_select_frame();
        }
        if self.pick.state == 3 {
            let plain = self.pick.statistics || self.to_grid || !self.pick.points_ready;
            let points = if self.players == 1 && self.one_player_mode <= 1 {
                self.pick.seconds & 1 != 0
            } else {
                self.pick.third != 0
            };
            if !plain && points {
                // `centre_champion_text` (`0x21eb2`).
                let t = &self.pick.text;
                let shift = if t[5] == b' ' {
                    0xc
                } else if t[6] != b' ' {
                    3
                } else {
                    8
                };
                self.s.queue(0xa8 - 8 + shift, 0x108, 0x2c, kind::FIXED);
            } else {
                let x = 0xa8 + self.tag_shift(driver);
                self.s.queue(x, 0x108, driver + 0x12, kind::FIXED);
            }
        }
        for n in 0..16 {
            let y = self.places[n as usize] + 8;
            if !(0x40..0x158).contains(&y) {
                continue;
            }
            let entries = if self.to_grid { 16 } else { self.players as usize };
            let mut sprite = n + 1;
            if (0..entries).any(|e| self.chosen(e) == n) {
                sprite = 0x28;
            } else if n == driver {
                if self.pick.state == 3 {
                    self.pick.face_time = (self.pick.face_time + 1) & 0xf;
                    if self.pick.face_time == 0 {
                        self.pick.face = (self.pick.face + 1) & 1;
                    }
                    if self.anim[0] != 0 {
                        if self.pick.face_time == 0 {
                            self.anim[0] -= 1;
                        }
                        if self.anim[0] >= 0xa {
                            sprite = self.pick.face + 0x22;
                        }
                    }
                }
                if self.selected && !self.pick.statistics {
                    sprite = 0x28;
                }
            }
            self.s.queue(0xa6, y, sprite, kind::FACE);
            self.s.queue(0xa6 - 8, y - 8, 0x24, kind::FRAME);
        }
        if !self.pick.statistics && self.selected {
            self.s.queue(0x134, 0x120, driver + 1, kind::NORMAL);
            let x = 0x134 + self.tag_shift(driver);
            self.s.queue(x, 0x150, driver + 0x12, kind::NORMAL);
        }
    }

    /// `animate_select_frame` (`0x25cd2`) and `queue_frame_corners` (`0x25d0c`).
    // mm2_fn 0x25cd2
    // mm2_fn 0x25d0c
    fn draw_select_frame(&mut self) {
        if self.s.tick & 3 == 0 {
            self.pick.corner = (self.pick.corner + 1) & 3;
        }
        let step = if self.pick.corner == 3 { 1 } else { self.pick.corner as usize };
        let (x, y) = (self.exe.i(0x6337c), self.exe.i(0x6337e));
        for (n, (dx, dy, k)) in [(0, 0, 0), (0, 0x3b, 2), (0x38, 0, 1), (0x38, 0x3b, 3)].into_iter().enumerate() {
            let at = 0x6333c + step * 16 + n * 4;
            self.s.queue(x + dx + self.exe.i(at), y + dy + self.exe.i(at + 2), 0, k);
        }
    }

    /// The texts below the faces (`0x2188a`).
    fn draw_select_prompts(&mut self) {
        if self.drawn != 2 {
            self.drawn += 1;
            self.s.clear_text(0xc2d4, 0xc);
        }
        if self.players == 1 {
            self.blinking(0x62a7a, 0xc353);
        } else if self.team {
            let text = [0x62aa1, 0x62acb, 0x62ab6, 0x62ae1][self.stage.clamp(0, 3) as usize];
            self.blinking(text, 0xc351);
        } else {
            let mut text = self.exe.bytes(0x62af7, 0x15);
            let n = self.stage as u8 + 1;
            if n < 10 {
                text[0xb] = b'0' + n;
            } else {
                text[0xb] = b'0' + n / 10;
                text[0xc] = b'0' + n % 10;
            }
            self.s.blinking_text(&text, 0xc356);
        }
        if self.humans == 1 {
            self.blinking(0x62a8b, 0xc3d4);
        } else {
            self.blinking(0x62b04, 0xc3d1);
        }
        self.blinking(0x62a9a, 0xc458);
    }

    /// `load_driver_select_sheets` (`0x1dae2`).
    // mm2_fn 0x1dae2
    async fn driver_select_sheets(&mut self) {
        self.s.sheet.restart();
        self.sheet(0x61aba).await;
        self.sheet(0x61d30).await;
        self.name_tags().await;
        self.s.faces = self.s.sheet.end;
        self.cut(0x618da);
        self.cut(0x618f4);
        self.cut(0x61cf4);
        self.s.points = self.s.sheet.end;
        self.cut(0x61d16);
        self.draw_all_tags();
    }

    // mm2_fn 0x21edf
    async fn open_driver_select(&mut self) {
        self.pick.idle = 0;
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.menu_background().await;
        self.picture(if self.pick.statistics { 0x60bb8 } else { 0x60b90 }).await;
        self.driver_select_sheets().await;
        for n in 0..16 {
            self.places[n] = -0x128 + n as i32 * 0x48;
        }
        self.pick.goal = -0x128;
        self.pick.driver = 7;
        self.selected = false;
        self.pick.corner = 0;
        self.player = [Player { driver: NONE, wins: 0 }; 4];
        if self.to_grid {
            self.grid = [NONE; 16];
        }
        self.stage = 0;
        self.sel = 0;
        self.pick.seconds = 0;
        self.pick.time = 0;
        self.pick.third = 0;
        self.cursor = (0x130, 0xee);
        self.pick.state = 2;
        if self.pick.statistics {
            // `draw_statistics_labels` (`0x26b38`).
            self.s.font_size = 0;
            self.on_pages(&[0, 2, 1], |f| {
                for a in [0x62bf9, 0x62c02, 0x62c0d, 0x62c16, 0x62c21, 0x62c2f, 0x62c46, 0x62c60] {
                    f.highlighted(a);
                }
            });
        }
        // `load_big_faces` (`0x25c59`): 32 faces of 48 x 48 pixels, two of each driver.
        self.pick.big_faces = vec![0; 32 * 0x900];
        for (file, name) in [0x6123e, 0x61253].into_iter().enumerate() {
            self.load_pcx(name).await;
            for tile in 0..16 {
                for i in 0..0x900 {
                    let from = (tile / 4 * 48 + i / 48) * 320 + tile % 4 * 48 + i % 48;
                    self.pick.big_faces[(file * 16 + tile) * 0x900 + i] = self.s.picture[from];
                }
            }
        }
        self.s.blank_palette();
    }

    /// The screen again after a name was typed (`0x215c9`).
    async fn reopen_driver_select(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.menu_background().await;
        self.picture(0x60b90).await;
        self.driver_select_sheets().await;
        self.opponents = 3;
        self.cursor = (0x130, 0xee);
        self.sel = 0;
        self.s.blank_palette();
    }

    // ---- points in the name line

    /// `draw_driver_points` (`0x2602a`): what stands in place of the name now and then.
    // mm2_fn 0x2602a
    fn make_points_text(&mut self) {
        self.pick.points_ready = false;
        let driver = self.pick.driver;
        let digits = |v: i32| if v < 10 { 0 } else { 1 + (v >= 100) as usize };
        let mut value = None;
        let (text, at, stat) = if self.players != 1 {
            let n = digits(self.stat(driver, 4));
            if self.pick.third == 1 {
                (0x62b55 + n * 8, 0, 4)
            } else {
                (0x62b2d, 5 - (digits(self.stat(driver, 5)) == 2) as usize, 5)
            }
        } else {
            match self.one_player_mode {
                3 => return,
                n @ (0 | 1) => {
                    if self.stat(driver, n as usize) == 0x19 {
                        value = Some(());
                    }
                    (0x62b2d, 5, n as usize)
                }
                _ if self.pick.third == 2 => {
                    let n = digits(self.stat(driver, 3)).min(1);
                    (0x62b45 + n * 8, 0, 3)
                }
                _ => {
                    if self.stat(driver, 2) == 0 {
                        value = Some(());
                    }
                    (0x62b35, 4, 2)
                }
            }
        };
        if value.is_some() {
            self.pick.text = self.exe.bytes(0x62b3d, 8);
        } else {
            let mut line = self.exe.bytes(text, 8);
            line.resize(12, b' ');
            let v = self.stat(driver, stat);
            if v == NONE {
                self.pick.text = line;
                return;
            }
            let number = v.to_string();
            line[at..at + number.len().min(4)].copy_from_slice(&number.as_bytes()[..number.len().min(4)]);
            self.pick.text = line;
        }
        let line = self.pick.text[..8].to_vec();
        self.s.write_tag(self.s.points, &line);
        self.pick.points_ready = true;
    }

    // ---- statistics

    /// The numbers of VIEW STATISTICS (`0x2173d`).
    fn draw_statistics(&mut self) {
        let driver = self.pick.driver;
        let name = self.driver_name(driver).to_vec();
        // `count_driver_records` (`0x26948`): race and lap records in the time trial. The records of
        // the first list are counted too, but never shown.
        let owned = |half: usize| {
            self.pick.records[29 * 2..]
                .iter()
                .skip(half)
                .step_by(2)
                .filter(|r| r[5..11] == name[..] && r[11] as i32 == driver)
                .count() as i32
        };
        let (race, lap) = (owned(0), owned(1));
        self.s.font_size = 0;
        self.text(0x6309b);
        self.s.clear_text(0xc68e, 0xd);
        self.plain_statistic(0x62b6d, self.stat(driver, 0), 0x14, Some(0x19));
        self.plain_statistic(0x62b83, self.stat(driver, 1), 0x17, Some(0x19));
        self.plain_statistic(0x62b9c, self.stat(driver, 2), 0x15, Some(0));
        // The number of seasons; "SEASONS" loses its last letter for 1.
        let seasons = self.stat(driver, 3);
        if seasons != NONE {
            if seasons == 0 {
                self.whole_line(0x62bb2, 0x62bcf);
            } else {
                let mut line = self.exe.bytes(0x62bb2, 40);
                put_number(&mut line, 7, seasons);
                if seasons == 1 {
                    line[0x10] = b' ';
                }
                self.s.text(&line);
            }
        }
        for (text, n) in [(0x62bc3, lap), (0x62bc9, race)] {
            let mut line = self.exe.bytes(text, 40);
            put_number(&mut line, 4, n);
            line[1] += (n < 10) as u8;
            self.s.text(&line);
        }
    }

    /// `draw_plain_statistic` (`0x26a0e`); `won` is the value of a finished mode.
    // mm2_fn 0x26a20
    fn plain_statistic(&mut self, text: usize, value: i32, at: usize, won: Option<i32>) {
        if value == NONE {
            self.whole_line(text, 0x62be4);
        } else if Some(value) == won {
            self.whole_line(text, 0x62bcf);
        } else {
            let mut line = self.exe.bytes(text, 40);
            put_number(&mut line, at, value);
            self.s.text(&line);
        }
    }

    fn whole_line(&mut self, position: usize, letters: usize) {
        let mut line = self.exe.bytes(position, 3);
        line.push(0x15);
        line.extend(self.exe.bytes(letters, 0x15));
        self.s.text(&line);
    }

    // ---- names

    /// `rename_driver` (`0x26377`): a new name also clears the statistics, except in a party.
    // mm2_fn 0x26377
    async fn rename_driver(&mut self) {
        self.edit_name().await;
        if !self.pick.asked && !self.party {
            for n in 0..6 {
                self.set_stat(self.pick.driver, n, NONE);
            }
            self.save_game().await;
        }
    }

    fn set_name_letter(&mut self, n: usize, c: u8) {
        self.saved[NAMES - SAVED + self.pick.driver as usize * 6 + n] = c;
    }

    /// `edit_driver_name` (`0x263bc`).
    // mm2_fn 0x263bc
    async fn edit_name(&mut self) {
        self.pick.asked = false;
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.menu_background().await;
        self.picture(0x60bcc).await;
        // `load_edit_name_sheets` (`0x1db49`).
        self.s.sheet.restart();
        self.sheet(0x61aba).await;
        self.name_tags().await;
        self.s.faces = self.s.sheet.end;
        self.cut(0x618da);
        self.cut(0x618f4);
        self.sheet(0x616e0).await;
        let before = self.driver_name(self.pick.driver).to_vec();
        for n in 0..6 {
            self.set_name_letter(n, b' ');
        }
        self.draw_all_tags();
        self.selected = false;
        self.pick.typed = 0;
        self.typed.clear();
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            self.pick.idle += 1;
            if self.pick.idle == IDLE_LIMIT || self.selected {
                break;
            }
            self.name_key();
            self.draw_edit_name();
            self.blinking(0x62b1a, 0xc30d);
        }
        if self.driver_name(self.pick.driver) == b"      " {
            for (n, &c) in before.iter().enumerate() {
                self.set_name_letter(n, c);
            }
            self.pick.asked = true;
        }
    }

    /// `edit_name_key` (`0x264f1`).
    // mm2_fn 0x264f1
    fn name_key(&mut self) {
        if self.typed.is_empty() {
            return;
        }
        let key = self.typed.remove(0);
        let at = self.pick.typed;
        let letter = match key.scancode {
            0x1c | 1 => {
                self.selected = true;
                None
            }
            0x53 | 0xe => (at != 0).then_some((at - 1, b' ')),
            _ if at == 6 => None,
            _ => match key.ascii {
                c @ (b' ' | b'0'..=b'9' | b'A'..=b'Z') => Some((at, c)),
                c @ b'a'..=b'z' => Some((at, c - 0x20)),
                _ => None,
            },
        };
        if let Some((n, c)) = letter {
            self.s.font_size = 2;
            let page = self.s.page;
            self.on_pages(&[0, 2], |f| f.s.text(&[0xc6, 0x11 + n as u8, 0xf0, 1, c]));
            self.s.page = page;
            self.pick.typed = if n < at { n } else { n + 1 };
            self.set_name_letter(n as usize, c);
        }
        self.pick.idle = 0;
        self.draw_tag(self.pick.driver, self.pick.driver);
    }

    /// `draw_edit_name` (`0x26668`).
    // mm2_fn 0x26668
    fn draw_edit_name(&mut self) {
        let at = self.pick.typed;
        if at != 6 {
            if self.s.tick & 8 != 0 {
                self.s.queue(0x108 + at * 8, 0x144, 0x29, kind::FIXED);
            }
            for n in at..6 {
                self.s.queue(0x108 + n * 8, 0x144, 0x28, kind::FIXED);
            }
        }
        let driver = self.pick.driver;
        let x = 0x108 + self.tag_shift(driver) + 1;
        self.s.queue(x, 0x12e, driver + 0x11, kind::FIXED);
        self.s.queue(0x108, 0xfe, driver + 1, kind::FACE);
        self.s.queue(0x100, 0xf6, 0x23, kind::FRAME);
    }
}

/// One or two digits; the tens are not limited to 9 in the original.
fn put_number(line: &mut [u8], mut at: usize, value: i32) {
    if value >= 10 {
        line[at] = (value / 10) as u8 + b'0';
        at += 1;
    }
    line[at] = (value % 10) as u8 + b'0';
}
