//! The menus of the kit: its main menu, the editor's menu, the questions on leaving it, the course
//! name, the attributes and the controls.

use super::course::*;
use super::screen::*;
use super::{Ask, Kit, Reply, Start};

/// Background and picture of the plain screens of the editor.
pub(super) const BACKGROUND: usize = 0x60c5a;
pub(super) const PLAIN_PICTURE: usize = 0x60ba4;
const MENU_BACKGROUND: usize = 0x60c47;
const MENU_PICTURE: usize = 0x60b7d;
pub(super) const FONT: usize = 0x61330;
/// The sheets of the editor's menu, and the same with the arrow of the other screens.
const COURSE_MENU_SHEETS: [usize; 3] = [0x616fa, 0x616ce, 0x616e0];
pub(super) const EDITOR_SHEETS: [usize; 4] = [0x616bc, 0x616ce, 0x616e0, 0x61dd4];
pub(super) const ARROW_SHEET: usize = 0x61bb6;

const MUSIC_EDITOR: u8 = 0x82;

impl Kit {
    pub(super) async fn main(&mut self, start: Start) {
        self.list_course_names().await;
        self.load_block_picture(super::courses::GAME_BLOCKS).await;
        match start {
            Start::New => self.edit(true).await,
            Start::Edit => self.edit(false).await,
            Start::Choose(at) => {
                self.chosen = at;
                self.choose_course(true).await;
                if self.count != 0 {
                    let at = self.chosen as usize;
                    let chosen = (self.chosen, self.numbers[at], self.titles[at]);
                    self.screen.shared.borrow_mut().chosen = Some(chosen);
                }
            }
        }
    }

    /// NEW COURSE and EDIT COURSE of the kit's menu.
    async fn edit(&mut self, new: bool) {
        if new {
            self.new_course().await;
        } else {
            self.choose_course(false).await;
            self.play_music(MUSIC_EDITOR);
            self.load_course().await;
        }
        self.editor_menu().await;
    }

    fn draw_texts(&mut self, texts: &[usize]) {
        for &t in texts {
            self.draw_text(t);
        }
    }

    // mm2_fn 0x29359  open_editor_screen
    pub(super) async fn open_editor_screen(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.font_size = 2;
        self.load_sheets(&EDITOR_SHEETS).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(PLAIN_PICTURE).await;
    }

    /// The start values that most screens share.
    pub(super) fn begin_menu(&mut self, x: u16, y: u16) {
        self.cursor_x = x;
        self.cursor_y = y;
        self.selected = false;
        self.selection = 0;
        self.keep_keys();
    }

    /// One frame of the loops that show blinking messages until a button is pressed. True when it
    /// was pressed.
    pub(super) async fn message_frame(&mut self) -> bool {
        self.menu_frame().await;
        self.menu_mouse_input();
        self.selected
    }

    pub(super) fn end_message_frame(&mut self) {
        self.check_menu_select();
        self.keep_keys();
    }

    // The editor's menu.

    // mm2_fn 0x29ee4  open_editor_menu
    async fn open_editor_menu(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&COURSE_MENU_SHEETS).await;
        self.load_background(MENU_BACKGROUND).await;
        self.load_picture(MENU_PICTURE).await;
        // mm2_fn 0x29f53  draw_editor_menu_texts
        self.font_size = 2;
        self.page = 0;
        self.draw_editor_menu_page();
        self.page = 2;
        self.draw_editor_menu_page();
        self.page = 0;
        self.begin_menu(0x8e, 0xde);
        self.blank_palette();
    }

    // mm2_fn 0x29f82  draw_editor_menu_texts_page
    fn draw_editor_menu_page(&mut self) {
        self.draw_texts(&[0x62515, 0x62524, 0x62535, 0x62548, 0x6255c, 0x6256a, 0x62579, 0x62589]);
        self.font_size = 0;
        self.draw_text(0x62596);
        let name = if self.name_len == 0 {
            self.exe.text(0x625a9)
        } else {
            self.titled(0xc6, 0x97, &self.name)
        };
        self.draw_highlighted(&name);
        self.font_size = 2;
    }

    /// A text of 16 characters at a place.
    pub(super) fn titled(&self, high: u8, low: u8, text: &[u8]) -> Vec<u8> {
        let mut out = vec![high, low, 0xf0, text.len() as u8];
        out.extend(text);
        out
    }

    // mm2_fn 0x297cc  editor_menu
    async fn editor_menu(&mut self) {
        loop {
            self.open_editor_menu().await;
            self.way_x = 0;
            self.way_y = 0;
            self.mouse_x = 100;
            self.mouse_y = 100;
            self.set_mouse_position();
            loop {
                self.menu_frame().await;
                self.menu_mouse_input();
                if self.selected {
                    break;
                }
                let step = self.check_menu_select();
                let at = self.move_menu_cursor(step, 8, 0);
                // mm2_fn 0x29e6f  draw_editor_menu_arrow
                let far = [0x6b, 0x7b, 0x8b, 0x93, 0x63, 0x6b, 0x73, 0x5b][self.selection as usize];
                self.draw_right_arrow(at, far);
                // mm2_fn 0x29a89  draw_editor_picture
                self.queue(0x138, 0x100, 1, 4);
                self.draw_text_at(0x624f7, 0xc2, 0x87);
                self.keep_keys();
            }
            self.selected = false;
            match self.selection {
                0 => self.course_name().await,
                1 => self.course_layout(false).await,
                2 => self.course_graphics().await,
                3 => self.vehicle().await,
                4 => self.attributes().await,
                5 => self.test_course().await,
                6 => self.disk_options().await,
                _ => {
                    if self.save_question().await {
                        return;
                    }
                }
            }
        }
    }

    // mm2_fn 0x2992a  draw_save_question
    fn draw_save_question(&mut self) {
        self.screen.on_both_pages(|s| {
            // mm2_fn 0x29994  clear_editor_menu
            const LINES: [(u8, u8, u8); 9] = [
                (0xc2, 0x87, 0x1a),
                (0xc3, 4, 0xb),
                (0xc3, 0x84, 0xd),
                (0xc4, 4, 0xf),
                (0xc4, 0x84, 0x10),
                (0xc5, 4, 0xa),
                (0xc5, 0x84, 0xb),
                (0xc6, 4, 0xc),
                (0xc6, 0x84, 9),
            ];
            for (high, low, len) in LINES {
                s.clear_text(high, low, len);
            }
            s.draw_text(0x625e1);
            s.draw_text(0x625e8);
        });
        self.cursor_x = 0xbf;
        self.cursor_y = 0x10e;
    }

    /// One frame of a question with YES and NO below each other; true when it was answered.
    async fn save_answer_frame(&mut self, texts: [(usize, u8, u8); 2]) -> bool {
        if self.message_frame().await {
            return true;
        }
        for (text, high, low) in texts {
            self.draw_text_at(text, high, low);
        }
        let step = self.check_menu_select();
        let at = self.move_menu_cursor(step, 2, 0);
        // mm2_fn 0x29973  draw_save_question_arrow
        let far = if self.selection == 0 { 0x2b } else { 0x23 };
        self.draw_right_arrow(at, far);
        self.keep_keys();
        false
    }

    /// EXIT: DO YOU WANT TO SAVE BEFORE QUITTING. True when the editor ends.
    async fn save_question(&mut self) -> bool {
        self.draw_save_question();
        self.selection = 0;
        while !self.save_answer_frame([(0x625b5, 0xc2, 0xca), (0x625cd, 0xc3, 0x4c)]).await {}
        self.selection == 1 || self.save_on_exit().await
    }

    /// Two blinking lines until a button is pressed.
    async fn save_message(&mut self, texts: [(usize, u8, u8); 2]) {
        while !self.message_frame().await {
            for (text, high, low) in texts {
                self.draw_text_at(text, high, low);
            }
            self.end_message_frame();
        }
    }

    // mm2_fn 0x29a9e  editor_save_on_exit
    /// False when the editor goes on (`0x80d25`).
    async fn save_on_exit(&mut self) -> bool {
        self.selected = false;
        self.screen.on_both_pages(|s| {
            // mm2_fn 0x29e17  clear_save_question
            for (high, low, len) in [(0xc2, 0x8a, 0x14), (0xc3, 0xc, 0x10), (0xc4, 0x8a, 3), (0xc5, 0xa, 2)] {
                s.clear_text(high, low, len);
            }
        });
        if self.count == 0x3e7 {
            self.save_message([(0x625ee, 0xc2, 0xc9), (0x62608, 0xc3, 0x48)]).await;
            return false;
        }
        if self.name_len == 0 {
            self.save_message([(0x62624, 0xc2, 0xc9), (0x6263e, 0xc3, 0x4b)]).await;
            return false;
        }
        self.header[..16].copy_from_slice(&self.name);
        if self.find_title() {
            self.draw_save_question();
            self.selection = 1;
            while !self.save_answer_frame([(0x62654, 0xc2, 0xc9), (0x6266e, 0xc3, 0x4b)]).await {}
            if self.selection == 1 {
                return false;
            }
            self.forget_times().await;
            let number = self.numbers[self.chosen as usize];
            return self.save_and_report(number).await;
        }
        let number = self.free_number();
        if !self.save_and_report(number).await {
            return false;
        }
        self.add_to_list(number, self.name);
        true
    }

    // mm2_fn 0x29dbc  save_and_report
    async fn save_and_report(&mut self, number: [u8; 3]) -> bool {
        self.save_course_file(None, number).await;
        if !self.file_error {
            return true;
        }
        self.selected = false;
        while !self.message_frame().await {
            // mm2_fn 0x29e43  clear_save_error
            for (high, low, len) in [(0xc2, 0xc9, 0x16), (0xc3, 0x4b, 0x12), (0xc4, 0x8a, 3), (0xc5, 0xa, 2)] {
                self.clear_text(high, low, len);
            }
            self.draw_text_at(0x622c4, 0xc3, 9);
            self.end_message_frame();
        }
        false
    }

    // The course name.

    // mm2_fn 0x29539  editor_course_name
    async fn course_name(&mut self) {
        self.open_editor_screen().await;
        // 0x29541 tests only the low 12 bits of the length.
        if self.name_len & 0xfff != 0 {
            self.font_size = 2;
            let text = self.titled(0xc4, 0x4c, &self.name);
            self.page = 0;
            self.draw(&text);
            // The page stays 2, so the first frame shows the page at 0.
            self.page = 2;
            self.draw(&text);
        }
        self.start_typing();
        self.blank_palette();
        self.read_course_name().await;
    }

    // mm2_fn 0x295af  read_course_name
    pub(super) async fn read_course_name(&mut self) {
        loop {
            self.menu_frame().await;
            if self.selected {
                self.name_len = title_length(&self.name);
                self.stop_typing();
                return;
            }
            self.read_name_key();
            self.draw_name_cursor();
            self.draw_text_at(0x62396, 0xc3, 9);
        }
    }

    // mm2_fn 0x29600  draw_course_name_cursor
    fn draw_name_cursor(&mut self) {
        let len = self.name_len;
        if len == 16 {
            return;
        }
        if self.menu_tick & 8 != 0 {
            self.queue(0xe0 + len * 8, 0x10c, 3, 4);
        }
        for i in len..16 {
            self.queue(0xe0 + i * 8, 0x10c, 2, 4);
        }
    }

    // mm2_fn 0x2967b  read_name_key
    fn read_name_key(&mut self) {
        let Some((code, character)) = self.typed_key() else { return };
        let (character, place) = match (code, character) {
            (0x1c | 0x01, _) => {
                self.selected = true;
                return;
            }
            (0x53 | 0x0e, _) => {
                if self.name_len == 0 {
                    return;
                }
                self.name_len -= 1;
                (b' ', self.name_len)
            }
            (_, c @ (b' ' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z')) if self.name_len != 16 => {
                self.name_len += 1;
                (c.to_ascii_uppercase(), self.name_len - 1)
            }
            _ => return,
        };
        self.font_size = 2;
        let text = [0xc4, 0x4c + place as u8, 0xf0, 1, character];
        self.screen.on_both_pages(|s| s.draw(&text));
        self.name[place as usize] = character;
    }

    // The attributes.

    // mm2_fn 0x28f70  editor_attributes
    async fn attributes(&mut self) {
        self.open_editor_screen().await;
        // mm2_fn 0x2930b  draw_attribute_texts
        for page in [0, 2] {
            self.page = page;
            self.draw_texts(&[0x6249f, 0x624a9, 0x624ba, 0x624c3]);
        }
        self.page = 0;
        self.begin_menu(0xd6, 0xfe);
        self.blank_palette();
        self.way_last_item = 3;
        // `0x984c6`, `0x984c8`: ticks a key is held, and of the repeat.
        let mut held = (0u16, 0u16);
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            self.update_attributes(&mut held);
            if self.selected {
                return;
            }
            self.draw_text_at(0x6248c, 0xc3, 0xd);
            let mut speed = speed_digits(word(&self.header, ENGINE));
            speed.extend(b" MPH ");
            let text = self.titled(0xc4, 0x14, &speed);
            self.draw_choice(&text, 0);
            let digit = |value: u8| [value.wrapping_add(b'0')];
            let text = self.titled(0xc4, 0xdb, &digit(self.header[ACCELERATION]));
            self.draw_choice(&text, 1);
            let text = self.titled(0xc5, 0x93, &digit(self.header[GRIP]));
            self.draw_choice(&text, 2);
            let weather = match self.header[WEATHER] {
                0 => 0x624cf,
                1 => 0x624d9,
                2 => 0x624e3,
                _ => 0x624ed,
            };
            let text = self.exe.text(weather);
            self.draw_choice(&text, 3);
            self.keep_keys();
        }
    }

    fn draw_choice(&mut self, text: &[u8], item: u16) {
        if self.selection == item {
            self.draw_highlighted(text);
        } else {
            self.draw(text);
        }
    }

    // mm2_fn 0x29135  update_attributes
    fn update_attributes(&mut self, held: &mut (u16, u16)) {
        let step = self.check_menu_select();
        self.selection = (self.selection as i16 + step).rem_euclid(4) as u16;
        let (x, swing) = self.swing();
        let y = self.cursor_y + self.selection * 24;
        self.queue(x, y, 0, 1);
        let far = [0x84, 0x8c, 0x4c, 0x8c][self.selection as usize];
        self.queue(x + far + 2 * swing as u16, y, 0, 0);
        for (key, less) in [(RIGHT, false), (LEFT, true)] {
            if self.keys & key == 0 {
                continue;
            }
            if self.old_keys & key == 0 {
                *held = (0, 0);
                self.change_attribute(less);
            } else if held.0 != 0x50 {
                held.0 += 1;
            } else {
                held.1 = (held.1 + 1) & 3;
                if held.1 == 0 {
                    self.change_attribute(less);
                }
            }
            return;
        }
        *held = (0, 0);
    }

    // mm2_fn 0x29297  change_attribute
    fn change_attribute(&mut self, less: bool) {
        if self.selection == 0 {
            let speed = word(&self.header, ENGINE);
            let limit = if less { 0xd4 } else { 0x200 };
            if speed != limit {
                put_word(&mut self.header, ENGINE, if less { speed.wrapping_sub(2) } else { speed.wrapping_add(2) });
            }
            return;
        }
        let (at, low, high) = [(ACCELERATION, 1, 9), (GRIP, 1, 9), (WEATHER, 0, 3)][self.selection as usize - 1];
        let limit = if less { low } else { high };
        if self.header[at] != limit {
            self.header[at] = if less { self.header[at].wrapping_sub(1) } else { self.header[at].wrapping_add(1) };
        }
    }

    // The controls.

    // mm2_fn 0x1ea96  controls_menu
    /// The controls before the test drive: always for one player. Those before a race are in
    /// [`crate::front`].
    pub(super) async fn controls_menu(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&[ARROW_SHEET]).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(PLAIN_PICTURE).await;
        let keys = match self.ask(Ask::Settings).await {
            Reply::Settings(s) => s.one_player_keys,
            _ => 0,
        };
        self.draw_controls_texts(keys);
        self.page = 2;
        self.draw_controls_texts(keys);
        self.page = 0;
        self.begin_menu(0xfe, 0x136);
        self.blank_palette();
        self.begin_escape_check();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return;
            }
            let step = self.check_menu_select();
            let (x, y, swing) = self.move_menu_cursor(step, 2, 0);
            // mm2_fn 0x1f3b3  draw_controls_arrow
            let far = if self.selection == 1 { 0x2c } else { 0x24 };
            self.draw_right_arrow((x, y, swing), far);
            self.draw_text_at(0x636f0, 0xc5, 0xd);
            if self.selected {
                break;
            }
            self.keep_keys();
        }
        self.selected = false;
        if self.selection != 1 {
            return;
        }
        self.selection = 0;
        self.cursor_x = 0xce;
        self.cursor_y = 0xf6;
        self.menu_frame().await;
        self.menu_frame().await;
        self.screen.on_both_pages(|s| {
            // mm2_fn 0x1f369  draw_one_player_choice
            s.font_size = 2;
            s.draw_text(0x63c17);
            s.draw_text(0x63c1d);
            s.font_size = 0;
            for t in [0x63a7f, 0x63a90, 0x63aa1, 0x63ab5, 0x63bc9, 0x63bda, 0x63bee, 0x63c02] {
                s.draw_text(t);
            }
        });
        self.keep_keys();
        loop {
            self.menu_frame().await;
            let step = self.check_menu_select();
            // mm2_fn 0x1f455  draw_controls_cursor
            self.selection = (self.selection as i16 + step).rem_euclid(2) as u16;
            let (x, swing) = self.swing();
            let y = self.cursor_y + self.selection * 40;
            self.queue(x, y, 0, 0);
            // mm2_fn 0x1f3d7  draw_controls_arrow_1p
            let far = if self.selection == 1 { 0x94 } else { 0x54 };
            self.draw_right_arrow((x, y, swing), far);
            self.draw_text_at(0x63b45, 0xc3, 5);
            if self.selected {
                let keys = self.selection;
                self.ask(Ask::KeepControls(keys)).await;
                return;
            }
            self.keep_keys();
        }
    }

    // mm2_fn 0x1ef84  draw_controls_texts
    fn draw_controls_texts(&mut self, keys: u16) {
        self.font_size = 2;
        self.draw_texts(&[0x63703, 0x63709]);
        let small: &[usize] = match keys {
            0 => &[0x63aca, 0x63ad6, 0x63ae2, 0x63aee],
            _ => &[0x63afa, 0x63b0b, 0x63b1c, 0x63b30],
        };
        self.draw_text(0x63710);
        self.font_size = 0;
        self.draw_texts(small);
    }
}

/// Characters of a title without the spaces at its end.
pub(super) fn title_length(title: &[u8]) -> u16 {
    title.iter().rposition(|&c| c != b' ').map_or(0, |i| i as u16 + 1)
}

/// The speed as the kit shows it: at least two digits.
pub(super) fn speed_digits(engine: u16) -> Vec<u8> {
    let speed = (engine >> 1).wrapping_sub(0x38);
    let mut out = Vec::new();
    if speed >= 100 {
        out.push((speed / 100) as u8 + b'0');
    }
    out.push((speed / 10 % 10) as u8 + b'0');
    out.push((speed % 10) as u8 + b'0');
    out
}
