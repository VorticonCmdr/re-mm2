//! The list of courses, their files, and the screen to choose one.

use super::course::*;
use super::menus::{title_length, BACKGROUND, EDITOR_SHEETS, FONT, PLAIN_PICTURE};
use super::screen::*;
use super::{Ask, Kit, Reply};
use crate::fileio::pcx;

/// The block pictures of the game (`conblock.pcx`), and those for ice (`frosty.pcx`).
pub const GAME_BLOCKS: usize = 0x64d9d;
pub const ICY_BLOCKS: usize = 0x64db2;
const PREVIEW_FONT: usize = 0x61328;
const PREVIEW_SHEETS: [usize; 2] = [0x61f4e, 0x61ddc];
/// The first shape of the second sheet: 15 pictures of the course's own car, then the squares.
const PREVIEW_CAR: usize = 5;
const PREVIEW_PICTURE: usize = 0x61268;
/// Colours of the road surfaces and floors, 12 bytes each.
const SURFACE_TABLE: usize = 0x65462;
const FLOOR_TABLE: usize = 0x654da;

impl Kit {
    // mm2_fn 0x1057f  list_course_names
    pub(super) async fn list_course_names(&mut self) {
        self.numbers = match self.ask(Ask::Courses(None)).await {
            Reply::Courses(list) => list,
            _ => Vec::new(),
        };
        self.count = self.numbers.len() as u16;
        self.titles.clear();
        // The original counts with the number of the chosen course.
        self.chosen = self.count;
        for i in 0..self.numbers.len() {
            let number = self.numbers[i];
            // A file that cannot be read leaves its number in the list, but no title.
            match self.read_course(None, number).await {
                Some(b) if b.len() >= 16 => self.titles.push(b[..16].try_into().unwrap()),
                _ => self.count -= 1,
            }
        }
    }

    pub(super) async fn read_course(&mut self, drive: Option<u8>, number: [u8; 3]) -> Option<Vec<u8>> {
        match self.ask(Ask::Load(drive, number)).await {
            Reply::Bytes(b) => b,
            _ => None,
        }
    }

    // mm2_fn 0x2a1c5  read_course_file
    /// Read the header, and with `whole` the block pictures.
    pub(super) async fn load_course_file(&mut self, drive: Option<u8>, number: [u8; 3], whole: bool) {
        let bytes = self.read_course(drive, number).await;
        self.take_course(bytes, whole);
    }

    pub(super) fn take_course(&mut self, bytes: Option<Vec<u8>>, whole: bool) {
        let Some(bytes) = bytes else {
            self.file_error = true;
            return;
        };
        let n = bytes.len().min(HEADER);
        self.header[..n].copy_from_slice(&bytes[..n]);
        self.file_error = n < HEADER && !whole;
        if whole {
            unpack(bytes.get(HEADER..).unwrap_or(&[]), &mut self.block);
        }
    }

    // mm2_fn 0x2a180  load_custom_course
    async fn load_chosen(&mut self, whole: bool) {
        if let Some(&number) = self.numbers.get(self.chosen as usize) {
            self.load_course_file(None, number, whole).await;
        }
    }

    /// The bytes that a course file gets, with the length of the road written into the header.
    pub(super) fn course_bytes(&mut self) -> Vec<u8> {
        self.length = self.route_length();
        put_word(&mut self.header, LENGTH, self.length);
        let mut out = self.header.clone();
        out.extend(pack(&self.block));
        out
    }

    // mm2_fn 0x27cc5  save_course_file
    pub(super) async fn save_course_file(&mut self, drive: Option<u8>, number: [u8; 3]) {
        let bytes = self.course_bytes();
        self.file_error = !matches!(self.ask(Ask::Save(drive, number, bytes)).await, Reply::Done(true));
    }

    /// `check_course_route` without its messages: the length of a legal road, else `0xffff`.
    pub(super) fn route_length(&self) -> u16 {
        if self.header[CARS..CARS + CAR_BYTES].iter().all(|&b| b == 0) {
            return 0xffff;
        }
        match walk_route(&self.header).route {
            Route::Loop(n) if is_legal(n) => n,
            _ => 0xffff,
        }
    }

    /// Look for the name being edited in the list; it becomes the chosen course.
    pub(super) fn find_title(&mut self) -> bool {
        let found = self.titles[..self.count as usize].iter().position(|t| *t == self.name);
        if self.count != 0 {
            self.chosen = found.map_or(self.count, |i| i as u16);
        }
        found.is_some()
    }

    /// The first number from 001 that no course has.
    pub(super) fn free_number(&self) -> [u8; 3] {
        let used = &self.numbers[..self.count as usize];
        let digits = |n: u16| [n / 100, n / 10 % 10, n % 10].map(|d| d as u8 + b'0');
        (1..1000).map(digits).find(|n| !used.contains(n)).unwrap_or(*b"000")
    }

    pub(super) fn add_to_list(&mut self, number: [u8; 3], title: [u8; 16]) {
        let at = self.count as usize;
        self.numbers.truncate(at);
        self.numbers.push(number);
        self.titles.truncate(at);
        self.titles.push(title);
        self.count += 1;
    }

    // mm2_fn 0x26d28  delete_course_ghosts
    // mm2_fn 0x26d7c  clear_course_records
    pub(super) async fn forget_times(&mut self) {
        let number = self.numbers[self.chosen as usize];
        self.ask(Ask::ForgetTimes(number)).await;
    }

    // mm2_fn 0x2939e  editor_new_course
    pub(super) async fn new_course(&mut self) {
        // 0x2dc0 bytes: the car, the photo and its texts.
        self.header[CARS..CARS + 0x2dc0].fill(0);
        self.name_len = 0;
        self.name = [b' '; 16];
        self.header[WEATHER] = 0;
        put_word(&mut self.header, ENGINE, 0x140);
        self.header[ACCELERATION] = 5;
        self.header[GRIP] = 5;
        self.header[SURFACE_COLOURS] = 4;
        self.header[FLOOR_COLOURS] = 6;
        self.load_block_picture(GAME_BLOCKS).await;
        for x in 0..SIDE {
            for y in 0..SIDE {
                let edge = x == 0 || y == 0 || x == SIDE - 1 || y == SIDE - 1;
                self.header[SQUARES + x * SIDE + y] = if edge { 6 } else { 5 };
            }
        }
    }

    /// Fill the block pictures from a file of the game; its palette becomes that of the track.
    pub(super) async fn load_block_picture(&mut self, name: usize) {
        if let Some(p) = self.read_picture(name).await {
            let n = p.pixels.len().min(self.block.len());
            self.block[..n].copy_from_slice(&p.pixels[..n]);
            self.block_palette = p.palette;
        }
    }

    pub(super) async fn read_picture(&mut self, name: usize) -> Option<pcx::Picture> {
        let name = self.exe.name(name);
        let bytes = self.read(name).await;
        pcx::parse(&bytes).ok()
    }

    // mm2_fn 0x29448  editor_load_course
    pub(super) async fn load_course(&mut self) {
        if self.count == 0 {
            self.new_course().await;
            return;
        }
        self.load_chosen(true).await;
        self.name.copy_from_slice(&self.header[..16]);
        self.name_len = title_length(&self.name);
    }

    // Choosing.

    // mm2_fn 0x2a032  choose_course_loop
    /// `for_race`: a course with a broken road cannot be chosen (`0x984de`).
    pub(super) async fn choose_course(&mut self, for_race: bool) {
        if self.count == 0 {
            self.no_courses().await;
            return;
        }
        if self.chosen > self.count - 1 {
            self.chosen = 0;
        }
        let mut first = true;
        loop {
            self.load_chosen(false).await;
            let step = self.show_course_preview(first, for_race).await;
            first = false;
            if self.is_new(SELECT) {
                return;
            }
            self.chosen = (self.chosen as i16 + step).rem_euclid(self.count as i16) as u16;
        }
    }

    // 0x2a2a7
    async fn no_courses(&mut self) {
        self.open_preview().await;
        self.keep_keys();
        self.blank_palette();
        loop {
            self.menu_frame().await;
            self.draw_text_at(0x630ed, 0xc5, 0xa);
            if self.is_new(SELECT) {
                return;
            }
            self.keep_keys();
        }
    }

    async fn open_preview(&mut self) {
        self.open_menu_screen().await;
        self.load_font(PREVIEW_FONT).await;
        self.load_sheets(&PREVIEW_SHEETS).await;
        self.load_menu_pcx(PREVIEW_PICTURE).await;
        self.set_picture_palette(0, 0x100);
        self.copy_menu_picture_to_all();
    }

    // mm2_fn 0x2a33a  show_course_preview
    /// Shows one course until a key is pressed; returns the way to go on in the list.
    async fn show_course_preview(&mut self, first: bool, for_race: bool) -> i16 {
        self.keep_keys();
        if first {
            self.logos = [0x90, 0x148, 0x200];
            self.open_preview().await;
        } else {
            self.restore_all_pages().await;
        }
        self.draw_preview_pages();
        self.set_course_colours(0x809ab);
        if !first {
            self.upload_from = 0x90;
        }
        // mm2_fn 0x2a6aa  draw_preview_map
        self.page = 2;
        self.draw_squares(0xa8, 0xec, 0x14);
        self.page = 0;
        self.draw_squares(0xa8, 0xec, 0x14);
        if let Some(&(_, _, at)) = self.sheet.shapes.get(PREVIEW_CAR) {
            let cars = self.header[CARS..CARS + 15 * CAR_BYTES].to_vec();
            self.sheet.pixels[at..at + cars.len()].copy_from_slice(&cars);
        }
        if first {
            self.blank_palette();
        }
        loop {
            self.menu_frame().await;
            if self.is_new(SELECT) && !(for_race && word(&self.header, LENGTH) == 0xffff) {
                return 0;
            }
            for (key, step) in [(LEFT, -1), (RIGHT, 1)] {
                if self.is_new(key) {
                    self.play_sound(SOUND_MOVE);
                    return step;
                }
            }
            self.draw_preview_sprites();
            self.keep_keys();
        }
    }

    // mm2_fn 0x2a4a6  draw_preview_sprites
    fn draw_preview_sprites(&mut self) {
        for logo in 0..3 {
            let mut x = self.logos[logo];
            self.logos[logo] = x.wrapping_sub(2);
            if self.logos[logo] as i16 == -0x2c {
                self.logos[logo] = 0x200;
            }
            for part in 0..4 {
                if x as i16 > 0x68 && x < 0x1c0 {
                    self.queue(x, 0xb4, part, 5);
                }
                x = x.wrapping_add(0x18);
            }
        }
        let tick = self.menu_tick;
        let sway = |k: &Kit, tick: u16| k.exe.word(0x634c8 + ((tick & 0x1c) >> 1) as usize);
        let x = sway(self, tick) + 0x8c;
        self.queue(x, 0xfa, 4, 1);
        let x = sway(self, tick.wrapping_add(0x10)) + 0x1a4;
        self.queue(x, 0xfa, 4, 0);
        if tick & 3 == 0 {
            self.turn = (self.turn + 1) & 0x1f;
        }
        let (picture, kind) = match self.turn {
            t @ 0..=8 => (t, 0),
            t @ 9..=0x10 => (0x10 - t, 2),
            t @ 0x11..=0x18 => (t - 0x10, 3),
            t => (0x20 - t, 1),
        };
        self.queue(0xa4, 0x13c, 5 + picture, kind);
        if word(&self.header, LENGTH) == 0xffff {
            self.draw_text_at(0x612cc, 0xc2, 0x93);
        }
    }

    // mm2_fn 0x2a611  set_preview_colours
    /// The colours of road and floor on the small map. `first` is the address in `palette_now` of
    /// the first of them.
    pub(super) fn set_course_colours(&mut self, first: usize) {
        const PALETTE: usize = 0x80705;
        let floor = self.exe.bytes(FLOOR_TABLE + self.header[FLOOR_COLOURS] as usize * 12, 12);
        let surface = self.exe.bytes(SURFACE_TABLE + self.header[SURFACE_COLOURS] as usize * 12, 12);
        let at = first - PALETTE;
        let parts: [(usize, &[u8]); 7] = [
            (0x15, &floor[0..3]),
            (0x1b, &floor[3..6]),
            (0x21, &floor[6..12]),
            (0x00, &surface[0..3]),
            (0x0c, &surface[3..6]),
            (0x12, &surface[6..9]),
            (0x18, &surface[9..12]),
        ];
        for (offset, colours) in parts {
            self.palette[at + offset..at + offset + colours.len()].copy_from_slice(colours);
        }
    }

    // mm2_fn 0x2a6c1  draw_preview_map_squares
    // mm2_fn 0x289fb  draw_course_map
    pub(super) fn draw_squares(&mut self, x: u16, y: u16, first_shape: u16) {
        for column in 0..SIDE {
            for row in 0..SIDE {
                let shape = first_shape + self.header[SQUARES + column * SIDE + row] as u16;
                self.queue(x + 3 * column as u16, y + 3 * row as u16, shape, 4);
            }
            self.draw_menu_sprites();
        }
    }

    // mm2_fn 0x2a766  draw_preview_pages
    fn draw_preview_pages(&mut self) {
        self.page = 2;
        self.draw_preview_texts();
        self.page = 0;
        self.draw_preview_texts();
        // mm2_fn 0x2a8b4  draw_course_preview
        let photo = self.header[PHOTO..PHOTO + 48 * 62].to_vec();
        self.blit(PAGE_0, 0x78, 0x7a, 48, &photo, true);
        self.blit(PAGE_1, 0x78, 0x7a, 48, &photo, true);
    }

    // mm2_fn 0x20965  draw_track_title
    /// The number in the list and the name.
    fn draw_course_title(&mut self) {
        let mut text = self.titled(0xc6, 8, &self.header[..16]);
        self.font_size = 2;
        let number = self.chosen + 1;
        let wide = (number >= 10) as u8;
        text[1] += 2 + wide;
        self.draw(&text);
        text[1] -= 2 + wide;
        text[3] = 2 + wide;
        if number < 10 {
            text[4] = number as u8 + b'0';
            text[5] = b' ';
        } else {
            text[4] = (number / 10) as u8 + b'0';
            text[5] = (number % 10) as u8 + b'0';
            text[6] = b' ';
        }
        self.draw(&text);
    }

    // mm2_fn 0x2a794  draw_preview_texts
    fn draw_preview_texts(&mut self) {
        self.draw_course_title();
        self.font_size = 0;
        for t in [0x630a8, 0x630b2, 0x630bc] {
            self.draw_text(t);
        }
        let speed = super::menus::speed_digits(word(&self.header, ENGINE));
        let text = self.titled(0xc2, 0x4c + (speed.len() == 2) as u8, &speed);
        self.draw(&text);
        // mm2_fn 0x2a871  draw_preview_digit
        for (low, at) in [(0x8e, ACCELERATION), (0xce, GRIP)] {
            let digit = [self.header[at].wrapping_add(b'0')];
            let text = self.titled(0xc2, low, &digit);
            self.draw(&text);
            if word(&self.header, PHOTO) != 0 {
                for at in PHOTO_TEXTS {
                    let len = (self.header[at + 3] as usize).min(HEADER - at - 4);
                    let mut text = self.header[at..at + 4 + len].to_vec();
                    text[3] = len as u8;
                    self.draw(&text);
                }
            }
        }
        let weather = match self.header[WEATHER] {
            0 => 0x630e3,
            1 => 0x630c5,
            2 => 0x630cf,
            _ => 0x630d9,
        };
        self.draw_text(weather);
    }

    /// The plain screen that the messages about the road appear on (`0x2da99`).
    pub(super) async fn open_check_screen(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&EDITOR_SHEETS).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(PLAIN_PICTURE).await;
    }
}
