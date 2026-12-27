//! The time trial (`0x2388f`-`0x2495a`): one or three laps against the clock and the ghost car of
//! the best time.

use super::records::{pack, unpack, RecordText, TRIAL_RECORDS};
use super::*;

/// The track numbers' order in the lists of records and titles.
const TRACK_LIST: usize = 0x600bc;
const BOXES: usize = 0x60090;

#[derive(Default)]
pub(super) struct Trial {
    /// `0x82afd`: 0 choose the laps, 1 "get ready", 2 race, 3 the times, 4 again?, 5 another
    /// track.
    pub state: i32,
    /// `0x82aff`: the player at the wheel, from 1.
    pub turn: i32,
    /// `0x82b45`.
    pub laps_chosen: bool,
    /// The records of the track for the race: race time, lap time.
    pub records: [RecordText; 2],
    pub ghost: Option<Vec<u8>>,
    /// The end of the last recording, see [`super::RaceSetup::last_pair`].
    pub last_pair: [u8; 2],
    /// `0x82b07`, `0x82b0d`: the new times, with the driver.
    times: [[u8; 6]; 2],
    /// `0x82b01`: new records: 1 race, 2 lap, 3 both.
    new: i32,
    /// `0x82b15`.
    driver: i32,
    /// `0x82815`, `0x82817`: the width of the title and its place.
    width: i32,
    place: usize,
    /// `0x8280f`.
    marker: i32,
}

/// The time shown for no time: 5 minutes.
const NO_TIME: [u8; 6] = [5, 0, 0, 0, 0, 0];

impl Front {
    /// `run_time_trial` (`0x2388f`).
    // mm2_fn 0x2388f
    pub(super) async fn time_trial(&mut self) {
        self.time_trial = true;
        self.music(0x80);
        loop {
            if self.trial.state == 0 {
                if !self.trial_track().await {
                    return;
                }
                self.time_trial_screen(true).await;
                if self.escape {
                    return;
                }
                continue;
            }
            if self.trial.state == 2 {
                self.trial_race().await;
            }
            match self.trial.state {
                3 => {
                    self.time_trial_screen(true).await;
                    if self.escape {
                        return;
                    }
                    continue;
                }
                4 if self.trial.turn != self.players => {
                    self.trial.state = 1;
                    self.trial.turn += 1;
                }
                5 => {
                    self.trial.state = 0;
                    self.trial.turn = 1;
                    continue;
                }
                1 | 4 => {}
                _ => return,
            }
            self.time_trial_screen(false).await;
            if self.escape {
                return;
            }
        }
    }

    /// Choosing the track (`0x238e3`); in the kit the course.
    async fn trial_track(&mut self) -> bool {
        if self.kit != 0 {
            self.race_kind = 6;
            return self.choose_course().await && !self.escape;
        }
        self.intro_open = false;
        loop {
            let track = self.exe.b(TRACK_LIST + self.list_index as usize) as i32;
            // Two entries of the list hold no race track.
            if track != 0x37 && track != 0x38 {
                self.track = track;
                self.choosing_track = true;
                self.track_screen().await;
                if self.escape {
                    return false;
                }
                self.intro_open = true;
                if self.pressed(0x80) {
                    return true;
                }
            }
            self.list_index += self.list_step;
            let tracks = self.saved_w(0x98618) + 5;
            if self.list_index < 0 {
                self.list_index = tracks - 1;
            } else if self.list_index == tracks {
                self.list_index = 0;
            }
        }
    }

    /// The two records of the track, packed.
    async fn trial_records(&self) -> [u8; 12] {
        let mut r = [0; 12];
        match &self.course {
            Some((course, _)) if self.kit != 0 => {
                let all = self.course_records().await;
                let at = *course as usize * 12;
                r.copy_from_slice(&all[at..at + 12]);
            }
            _ => {
                let at = TRIAL_RECORDS - SAVED + self.list_index as usize * 12;
                r.copy_from_slice(&self.saved[at..at + 12]);
            }
        }
        r
    }

    /// The race of one player (`0x239cb`).
    async fn trial_race(&mut self) {
        let r = self.trial_records().await;
        self.trial.records = [unpack(&r[..6]), unpack(&r[6..])];
        let players = std::mem::replace(&mut self.humans, 1);
        self.music(0x82);
        self.load_ghost().await;
        self.race().await;
        self.humans = players;
        self.music(0x80);
        let (mut race, mut lap) = (self.outcome.race_time, self.outcome.best_lap);
        if race[..5] == [4, 5, 9, 9, 9] {
            race = NO_TIME;
            lap = NO_TIME;
        }
        if self.laps != 1 {
            lap = NO_TIME;
        } else {
            race = NO_TIME;
        }
        let driver = self.player[(self.trial.turn - 1).clamp(0, 3) as usize].driver as u8;
        for time in [&mut race, &mut lap] {
            // The last digit is even, as in the records.
            time[4] &= 0xfe;
            time[5] = driver;
        }
        self.trial.times = [race, lap];
        self.trial.state += 1;
    }

    /// The name of the ghost's file for the chosen laps; some tracks have none (`0x26e8b`).
    fn ghost_file(&self) -> Option<String> {
        if let (Some((course, _)), true) = (&self.course, self.kit != 0) {
            let kind = if self.laps == 3 { "SHR" } else { "SHL" };
            return Some(format!("SHADOWS/COURS{course:03}.{kind}"));
        }
        let kind = if self.laps == 3 { "RAC" } else { "LAP" };
        (!matches!(self.track, 2 | 0x12 | 0x1d | 0x22)).then(|| format!("SHADOWS/COURSE{:02}.{kind}", self.track))
    }

    /// `load_ghost` (`0x26ffb`).
    // mm2_fn 0x26ffb
    async fn load_ghost(&mut self) {
        self.trial.ghost = None;
        let record = self.trial.records[(self.laps == 1) as usize];
        if record[..3] == [4, 5, 9] || (self.kit == 0 && self.track == 0x36) {
            return;
        }
        if let Some(name) = self.ghost_file() {
            self.trial.ghost = self.load(&name, &name).await.filter(|b| b.len() >= 0x400);
        }
    }

    /// `store_time_trial_record` (`0x2412d`).
    // mm2_fn 0x2412d
    async fn store_trial_record(&mut self) {
        let mut r = self.trial_records().await;
        let time = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]) & 0x3fff;
        self.trial.new = 0;
        for n in 0..2 {
            let new = self.trial.times[n];
            let new = pack(&new, self.driver_name(new[5] as i32));
            if time(&r[n * 6..]) > time(&new) {
                self.trial.new |= 1 << n;
                r[n * 6..n * 6 + 6].copy_from_slice(&new);
            }
        }
        if self.trial.new == 0 {
            return;
        }
        match (&self.course, self.kit != 0) {
            (Some((course, _)), true) => {
                let mut all = self.course_records().await;
                let at = *course as usize * 12;
                all[at..at + 12].copy_from_slice(&r);
                self.save("conrecs", all).await;
            }
            _ => {
                let at = TRIAL_RECORDS - SAVED + self.list_index as usize * 12;
                self.saved[at..at + 12].copy_from_slice(&r);
                self.save_game().await;
            }
        }
        if let (Some(name), Some(mut keys)) = (self.ghost_file(), self.outcome.recording.take()) {
            keys.resize(0x400, 0xff);
            self.save(&name, keys).await;
        }
    }

    // ---- the screen

    /// `open_time_trial_screen` (`0x23c8d`) up to the numbers.
    // mm2_fn 0x23c8d
    async fn open_trial_screen(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.load_pcx(0x6107f).await;
        self.s.use_colours(0, 256);
        self.s.picture_to_pages(false);
        // `load_time_trial_sheets` (`0x1dc8e`).
        self.font_sheet(0x61328).await;
        self.s.sheet.restart();
        self.cut(0x62048);
        self.s.faces = self.s.sheet.end;
        self.sheet(0x61ac2).await;
        self.cut(0x618f4);
        self.s.tags = self.s.sheet.end;
        self.cut(0x61950);
        self.cut(0x61bc8);
        for n in 0..self.players.clamp(1, 4) as usize {
            let driver = [self.player[n].driver];
            self.driver_faces(&driver, false).await;
            self.driver_faces(&driver, true).await;
        }
        for n in 0..4 {
            let driver = self.player[n].driver;
            if n > 0 && !(0..16).contains(&driver) {
                break;
            }
            self.driver_picture(driver, n == 0).await;
        }
    }

    /// `show_time_trial_screen` (`0x23dac`); `open` for a new screen.
    // mm2_fn 0x23dac
    async fn time_trial_screen(&mut self, open: bool) {
        self.intro_open = !open;
        if open {
            self.open_trial_screen().await;
        }
        self.drawn = 0;
        self.waited = 0;
        self.sel = match self.trial.state {
            0 if self.trial.laps_chosen => (self.laps != 1) as i32,
            0 => (self.humans == 1) as i32,
            4 => 1,
            _ => 0,
        };
        let player = if self.trial.state == 4 { 0 } else { self.trial.turn - 1 };
        self.trial.driver = self.player[player.clamp(0, 3) as usize].driver;
        let name = self.driver_name(self.trial.driver).to_vec();
        self.s.write_tag(self.s.tags, &name);
        self.selected = false;
        self.trial.marker = 0;
        self.cursor = (0x160, 0x120);
        self.trial.width = match &self.course {
            Some((_, name)) if self.kit != 0 => {
                let used = name.iter().rposition(|&c| c != b' ').map_or(0, |n| n as i32 + 1);
                (used + 2).max(0xb)
            }
            _ => self.exe.b(0x75874 + self.track as usize * 4 + 2) as i32,
        };
        self.trial.place = (0..0xb)
            .map(|n| 0x600a4 + n * 2)
            .find(|&at| self.exe.b(at) as i32 == self.trial.width)
            .map_or(1, |at| self.exe.b(at + 1) as usize);
        self.s.on_clean = true;
        self.queue_title_box();
        self.s.draw_queue();
        self.s.on_clean = false;
        self.queue_title_box();
        self.s.draw_queue();
        self.s.page = 1;
        self.queue_title_box();
        self.s.draw_queue();
        self.on_pages(&[0, 2, 1], Self::draw_trial_title);
        self.on_pages(&[0, 2, 1], |f| f.texts(&[0x63007, 0x63016]));
        let r = self.trial_records().await;
        for (n, at, empty) in [(0, 0xc214, 0x62f6e), (1, 0xc354, 0x62f7c)] {
            let r = &r[n * 6..n * 6 + 6];
            if u16::from_le_bytes([r[0], r[1]]) & 0x3fff == 0x3a97 {
                self.on_pages(&[0, 2], |f| f.text(empty));
            } else {
                let r = unpack(r);
                self.on_pages(&[0, 2], |f| f.draw_time(at, &r, true));
            }
        }
        if open {
            if self.trial.state == 3 {
                self.store_trial_record().await;
            }
            self.pick.idle = 0;
            self.s.blank_palette();
            self.watch_escape();
        }
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return;
            }
            self.waited += 1;
            if self.selected {
                return;
            }
            self.draw_marker();
            self.trial_panel();
            self.draw_trial_driver();
            self.end_frame();
        }
    }

    fn box_place(&self) -> (i32, i32) {
        let at = BOXES + self.trial.place * 4;
        (self.exe.i(at), self.exe.i(at + 2))
    }

    /// `queue_title_box` (`0x24891`).
    // mm2_fn 0x24891
    fn queue_title_box(&mut self) {
        let (x, y) = self.box_place();
        for n in 0..2 {
            self.s.queue(x + 0x1c + n * 8, y, 6 + n, kind::FIXED);
        }
        for n in 0..self.trial.width - 9 {
            self.s.queue(x + 0x1c + 0x10 + 0x38 + n * 8, y, 8 + n, kind::FIXED);
        }
    }

    /// `draw_podium_marker` (`0x2491f`): the lamps at both ends of the title.
    // mm2_fn 0x2491f
    fn draw_marker(&mut self) {
        if self.s.tick & 7 == 0 {
            self.trial.marker = (self.trial.marker + 1) % 6;
        }
        let (x, y) = self.box_place();
        self.s.queue(x, y, self.trial.marker, kind::MIRRORED);
        let mut x = x + 0x1c + 0x10 + 0x38 + (self.trial.width - 9) * 8 - 6;
        if self.trial.width == 0x13 {
            x -= 4;
        }
        self.s.queue(x, y, self.trial.marker, kind::NORMAL);
    }

    /// `draw_podium_name` (`0x247b0`): the track's name in the box.
    // mm2_fn 0x247b0
    fn draw_trial_title(&mut self) {
        let name = match &self.course {
            Some((_, name)) if self.kit != 0 => {
                let mut name = name.clone();
                name.resize(self.trial.width as usize - 2, b' ');
                name
            }
            _ => self.track_name(self.title_track),
        };
        let (x, y) = self.box_place();
        let line = (y + 8 - 0x80) >> 3;
        let mut t = vec![
            0xc0 + (line >> 2) as u8,
            (((x - 0x80) >> 3) + (line & 3) * 0x40 + 5) as u8,
            0xf0,
            name.len() as u8,
        ];
        t.extend(name);
        self.s.font_size = 2;
        self.s.text(&t);
    }

    /// `draw_time` (`0x246ec`).
    // mm2_fn 0x246ec
    fn draw_time(&mut self, at: u16, r: &[u8], with_name: bool) {
        let d = |n: usize| b'0' + r[n];
        let mut t = vec![(at >> 8) as u8, at as u8, 0xf0, 7, d(0), b'.', d(1), d(2), b'.', d(3), d(4)];
        if with_name {
            t[3] = 0xe;
            t.push(b' ');
            t.extend_from_slice(&r[5..11]);
        }
        self.s.text(&t);
    }

    /// `clear_time_trial_panel` (`0x24651`).
    // mm2_fn 0x24651
    fn clear_panel(&mut self) {
        if self.drawn == 2 {
            return;
        }
        self.drawn += 1;
        for at in [0xc51d, 0xc59d, 0xc61d] {
            self.s.clear_text(at, 0xb);
        }
    }

    fn panel_cursor(&mut self, items: i32, width: i32) {
        let step = self.check_select();
        self.count = items;
        self.last = items - 1;
        self.step_selection(step);
        let (x, y, moved) = self.draw_cursor_rows(0x28, 16);
        self.s.queue(x + width + if moved { 2 } else { 0 }, y, 0x28, kind::MIRRORED);
    }

    /// `update_time_trial_panel` (`0x2428a`).
    // mm2_fn 0x2428a
    fn trial_panel(&mut self) {
        const PLACE: u16 = 0xc414;
        match self.trial.state {
            0 => {
                self.clear_panel();
                self.blinking(0x6304d, PLACE);
                self.texts(&[0x63025, 0x6302e, 0x63038]);
                self.panel_cursor(3, 0x42);
                if self.selected {
                    self.laps = if self.sel == 0 { 1 } else { 3 };
                    self.trial.state = if self.sel == 2 { 5 } else { 1 };
                }
            }
            1 => {
                self.clear_panel();
                self.blinking(0x6305c, PLACE);
                if self.keys == 0x80 && self.old != 0x80 {
                    self.selected = true;
                    self.trial.state = 2;
                }
            }
            3 => {
                self.clear_panel();
                let text = [0x62f9d, 0x62fd0, 0x62fbe, 0x62faf][self.trial.new as usize];
                self.blinking(text, PLACE);
                let one = self.laps == 1;
                self.text(if one { 0x62ff1 } else { 0x62fe3 });
                let time = self.trial.times[one as usize];
                if time[0] == 5 {
                    self.text(0x62fff);
                } else {
                    self.draw_time(0xc5dd, &time, false);
                }
                if self.pressed(0x80) {
                    self.selected = true;
                    self.trial.state = 4;
                }
            }
            _ => {
                self.pick.idle += 1;
                if self.pick.idle == 0xbb8 {
                    self.sel = 0;
                    self.selected = true;
                } else if self.keys != 0 {
                    self.pick.idle = 0;
                }
                self.trial.laps_chosen = true;
                self.clear_panel();
                self.trial.turn = 1;
                self.blinking(0x62f8a, PLACE);
                self.texts(&[0x63040, 0x63046]);
                self.panel_cursor(2, 0x2a);
                if self.selected {
                    self.trial.state += if self.sel == 0 { 2 } else { 1 };
                }
            }
        }
    }

    /// `draw_time_trial_driver` (`0x24561`).
    // mm2_fn 0x24561
    fn draw_trial_driver(&mut self) {
        let turn = self.trial.turn;
        let mut face = 0x12 + if self.trial.state == 4 { 0 } else { (turn - 1) * 4 };
        face += (self.s.tick & 0x1f) >> 4;
        if self.trial.state == 3 && self.trial.new == 0 {
            face += 2;
        }
        if self.waited >= 0xc8 {
            face = 0x28 + turn;
        }
        self.s.queue(0x128, 0x11e, face, kind::FIXED);
        let shift = self.tag_shift(self.trial.driver);
        self.s.queue(0x128 + shift + 1, 0x14e, 0x27, kind::FIXED);
        self.s.queue(0x120, 0x116, 0x22, kind::FRAME);
    }
}
