//! DISK OPTIONS: load, save, delete, install and export courses.

use super::menus::title_length;
use super::screen::*;
use super::{Ask, Kit, Reply};

const TITLE: usize = 16;
/// The highest number of courses.
const MOST: u16 = 0x3e7;
const SPACE: u8 = b' ';

type Areas = &'static [(u8, u8, u8)];
/// `0x27d73`, `0x27d68`, `0x27d89`, `0x28e01`, `0x28d81`, `0x2839b`.
const YES_NO: Areas = &[(0xc4, 0x92, 3), (0xc5, 0x12, 2)];
const SECOND_LINE: Areas = &[(0xc3, 0x88, 0x18)];
const DELETED_TITLE: Areas = &[(0xc3, 0xcc, 0x10)];
const DRIVE_TEXTS: Areas = &[(0xc3, 8, 0x19), (0xc3, 0x8c, 0x10), (0xc4, 0x90, 8)];
const COURSE_PROMPT: Areas = &[(0xc4, 0xc, 0x10), (0xc3, 8, 0x18)];
const DISK_MENU: Areas = &[
    (0xc4, 0xa, 0xb),
    (0xc4, 0x8a, 0x13),
    (0xc5, 0xa, 0xd),
    (0xc5, 0x8a, 0xe),
    (0xc6, 0xa, 0xd),
    (0xc6, 0x8a, 4),
];

/// The drive whose courses are installed.
struct Drive {
    letter: u8,
    numbers: Vec<[u8; 3]>,
    titles: Vec<[u8; TITLE]>,
}

impl Kit {
    fn clear(&mut self, areas: Areas) {
        for &(high, low, len) in areas {
            self.clear_text(high, low, len);
        }
    }

    fn clear_both(&mut self, areas: Areas) {
        for page in [0, 2] {
            let old = std::mem::replace(&mut self.page, page);
            self.clear(areas);
            self.page = old;
        }
    }

    // mm2_fn 0x2742e  editor_disk_options
    pub(super) async fn disk_options(&mut self) {
        'open: loop {
            self.open_editor_screen().await;
            self.draw_disk_menu();
            self.begin_menu(0xbe, 0xfe);
            self.blank_palette();
            loop {
                self.menu_frame().await;
                self.menu_mouse_input();
                if self.selected {
                    match self.selection {
                        0 => {
                            if !self.ask_save().await {
                                continue;
                            }
                            self.choose_course(false).await;
                            self.load_course().await;
                            if self.count == 0 || !self.file_error {
                                continue 'open;
                            }
                            self.loading_failed().await;
                            return;
                        }
                        1 => {
                            self.save_course().await;
                        }
                        2 => {
                            let header = self.header.clone();
                            self.delete_course().await;
                            self.header = header;
                        }
                        3 => self.install_courses().await,
                        4 => self.export_course().await,
                        _ => return,
                    }
                    continue;
                }
                let step = self.check_menu_select();
                let at = self.move_menu_cursor(step, 6, 0);
                // mm2_fn 0x282df  draw_disk_menu_arrow
                let far = [0x6b, 0xab, 0x7b, 0x83, 0x7b, 0x33][self.selection as usize];
                self.draw_right_arrow(at, far);
                self.draw_text_at(0x62216, 0xc3, 9);
                self.keep_keys();
            }
        }
    }

    // mm2_fn 0x2827d  draw_disk_menu_texts
    fn draw_disk_menu(&mut self) {
        for page in [0, 2] {
            self.page = page;
            for t in [0x621b4, 0x621c3, 0x621da, 0x621eb, 0x621fd, 0x6220e] {
                self.draw_text(t);
            }
        }
        self.page = 0;
    }

    /// Back to the disk menu after a message (`0x2799a`).
    async fn back_to_menu(&mut self) {
        self.menu_frame().await;
        self.selected = false;
        self.selection = 0;
        let page = self.page;
        self.clear_both(SECOND_LINE);
        self.draw_disk_menu();
        self.page = page;
        self.cursor_x = 0xbe;
        self.cursor_y = 0xfe;
    }

    /// Back to the disk menu after the questions for a drive (`0x28a77`). The page stays 0.
    async fn back_from_drive(&mut self) {
        self.begin_menu(0xbe, 0xfe);
        self.menu_frame().await;
        self.draw_disk_menu();
    }

    /// A blinking message until a button is pressed, then the disk menu. `clear` is done in every
    /// frame.
    async fn message(&mut self, clear: &[Areas], texts: &[(usize, u8, u8)]) {
        self.selected = false;
        while !self.message_frame().await {
            clear.iter().for_each(|a| self.clear(a));
            for &(text, high, low) in texts {
                self.draw_text_at(text, high, low);
            }
            self.end_message_frame();
        }
    }

    /// ERROR LOADING FILE (`0x275b6`).
    async fn loading_failed(&mut self) {
        self.open_editor_screen().await;
        self.selected = false;
        self.keep_keys();
        self.blank_palette();
        self.message(&[], &[(0x6237c, 0xc3, 9)]).await;
        self.back_to_menu().await;
    }

    /// ERROR IN SAVING FILE (`0x27d1d`).
    async fn saving_failed(&mut self) {
        self.message(&[SECOND_LINE, YES_NO], &[(0x622c4, 0xc3, 9)]).await;
        self.back_to_menu().await;
    }

    /// Like [`Self::message`] while the keyboard belongs to DOS: only a typed key ends it.
    async fn message_for_key(&mut self, text: usize, low: u8, clear: Areas) {
        self.start_typing();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            if self.typed_key().is_some() {
                return;
            }
            self.draw_text_at(text, 0xc3, low);
            self.clear(clear);
        }
    }

    /// A question with YES and NO until it is answered; true for YES.
    async fn yes_no(&mut self, texts: &[(usize, u8, u8)]) -> bool {
        while !self.message_frame().await {
            for &(text, high, low) in texts {
                self.draw_text_at(text, high, low);
            }
            let step = self.check_menu_select();
            let at = self.move_menu_cursor(step, 2, 0);
            // mm2_fn 0x2834b  draw_yes_no_arrow_near
            let far = if self.selection == 1 { 0x23 } else { 0x2b };
            self.draw_right_arrow(at, far);
            self.keep_keys();
        }
        self.selection != 1
    }

    // mm2_fn 0x2788c  ask_save_current
    /// SAVE CURRENT COURSE? True when the course is saved or need not be (`0x80d15`).
    async fn ask_save(&mut self) -> bool {
        self.selected = false;
        self.selection = 0;
        self.clear_both(DISK_MENU);
        // mm2_fn 0x283dd  draw_yes_no_a
        self.on_both_pages(|s| {
            s.draw_text(0x6224a);
            s.draw_text(0x62251);
        });
        self.cursor_x = 0xfe;
        self.cursor_y = 0xfe;
        !self.yes_no(&[(0x62230, 0xc3, 9)]).await || self.save_course().await
    }

    // mm2_fn 0x27950  editor_save_course
    /// True when the course was saved.
    async fn save_course(&mut self) -> bool {
        self.selected = false;
        self.clear_both(DISK_MENU);
        if self.count == MOST {
            self.message(&[], &[(0x622f8, 0xc3, 9), (0x62312, 0xc3, 0x88)]).await;
            self.back_to_menu().await;
            return false;
        }
        if self.name_len == 0 {
            self.message(&[], &[(0x62257, 0xc3, 9), (0x62271, 0xc3, 0x8b)]).await;
            self.back_to_menu().await;
            return false;
        }
        self.header[..TITLE].copy_from_slice(&self.name);
        let known = self.find_title();
        let number = if known {
            self.on_both_pages(draw_yes_no);
            self.cursor_x = 0xfe;
            self.cursor_y = 0x10e;
            self.selection = 1;
            if !self.yes_no(&[(0x62287, 0xc3, 9), (0x622a1, 0xc3, 0x8b)]).await {
                self.back_to_menu().await;
                return false;
            }
            self.forget_times().await;
            self.numbers[self.chosen as usize]
        } else {
            self.free_number()
        };
        self.save_course_file(None, number).await;
        if self.file_error {
            self.saving_failed().await;
            return false;
        }
        if !known {
            self.add_to_list(number, self.name);
        }
        self.back_to_menu().await;
        true
    }

    // mm2_fn 0x27d94  editor_delete_course
    async fn delete_course(&mut self) {
        self.choose_course(false).await;
        self.open_editor_screen().await;
        if self.count == 0 {
            self.blank_palette();
            self.clear_both(DELETED_TITLE);
            self.back_to_menu().await;
            return;
        }
        // mm2_fn 0x281e3  draw_delete_question
        let title = centred(0xc3, 0xc0, &self.titles[self.chosen as usize]);
        for page in [0, 2] {
            self.page = page;
            draw_yes_no(self);
            self.draw_highlighted(&title);
        }
        self.page = 0;
        self.begin_menu(0xfe, 0x10e);
        self.selection = 1;
        self.blank_palette();
        if self.yes_no(&[(0x6232e, 0xc3, 9)]).await {
            self.forget_times().await;
            let number = self.numbers[self.chosen as usize];
            if matches!(self.ask(Ask::Delete(number)).await, Reply::Done(true)) {
                self.list_course_names().await;
                self.chosen = 0;
            } else {
                self.message(&[YES_NO, DELETED_TITLE], &[(0x62348, 0xc3, 9)]).await;
            }
        }
        self.clear_both(DELETED_TITLE);
        self.back_to_menu().await;
    }

    // mm2_fn 0x2760b  editor_export_course
    async fn export_course(&mut self) {
        self.choose_course(false).await;
        self.load_course().await;
        if self.count == 0 {
            self.open_editor_screen().await;
            self.blank_palette();
            self.back_to_menu().await;
            return;
        }
        if self.file_error {
            self.loading_failed().await;
            return;
        }
        self.open_editor_screen().await;
        self.selected = false;
        self.keep_keys();
        self.blank_palette();
        let Some(drive) = self.ask_drive(true).await else { return };
        let number = self.numbers[self.chosen as usize];
        self.save_course_file(Some(drive), number).await;
        // mm2_fn 0x27840  clear_export_texts
        self.clear_both(DRIVE_TEXTS_EXPORT);
        if !self.file_error {
            self.back_from_drive().await;
        } else if self.drive_error(drive).await == 0 {
            self.message(&[SECOND_LINE, YES_NO], &[(0x622de, 0xc3, 9)]).await;
            self.back_to_menu().await;
        } else {
            self.saving_failed().await;
        }
    }

    async fn drive_error(&mut self, drive: u8) -> u16 {
        match self.ask(Ask::DriveError(drive)).await {
            Reply::Error(e) => e,
            _ => 0xffff,
        }
    }

    // mm2_fn 0x27fd5  ask_drive_letter
    /// The letter of a drive that answers. `None` after Escape or an error; then the disk menu is
    /// back.
    async fn ask_drive(&mut self, export: bool) -> Option<u8> {
        self.on_both_pages(|s| {
            let text = s.exe.text(0x6240b);
            s.draw_highlighted(&text);
        });
        self.start_typing();
        let mut letter = SPACE;
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            // mm2_fn 0x280b1  draw_drive_cursor
            if letter == SPACE {
                let shape = 2 + (self.menu_tick & 8 != 0) as u16;
                self.queue(0x138, 0x114, shape, 4);
            }
            // mm2_fn 0x280e0  read_drive_letter_key
            let was_space = letter == SPACE;
            let mut done = false;
            match self.typed_key() {
                Some((0x1c, _)) => done = !was_space,
                Some((0x01, _)) => {
                    self.clear_both(&[(0xc3, 0x8c, 0x10)]);
                    self.stop_typing();
                    self.back_from_drive().await;
                    return None;
                }
                Some((0x53 | 0x0e, _)) => letter = SPACE,
                Some((_, c)) if c.is_ascii_alphabetic() => letter = c.to_ascii_uppercase(),
                _ => {}
            }
            if !(was_space && letter == SPACE) {
                self.font_size = 2;
                self.on_both_pages(|s| s.draw_highlighted(&[0xc4, 0x97, 0xf0, 1, letter]));
            }
            if done {
                break;
            }
            self.draw_text_at(0x623cb, 0xc3, 9);
            if export {
                self.draw_text_at(0x623f9, 0xc3, 0x8d);
            } else {
                self.draw_text_at(0x623e5, 0xc3, 0x8c);
            }
        }
        // mm2_fn 0x28430  open_course_drive
        // A: and B: are not mapped onto a single floppy drive (`0x2848e`): each letter is a place
        // of its own here.
        loop {
            self.stop_typing();
            match self.drive_error(letter).await {
                0xffff => return Some(letter),
                2 | 0xb => self.message_for_key(0x62415, 8, &DRIVE_TEXTS[1..]).await,
                _ => {
                    self.message_for_key(0x62472, 9, &DRIVE_TEXTS[1..]).await;
                    self.stop_typing();
                    self.back_from_drive().await;
                    return None;
                }
            }
        }
    }

    // mm2_fn 0x27faa  editor_install_course
    async fn install_courses(&mut self) {
        if self.count == MOST {
            // 0x27f47
            self.clear_both(DISK_MENU);
            self.start_typing();
            loop {
                self.menu_frame().await;
                self.menu_mouse_input();
                if self.typed_key().is_some() {
                    break;
                }
                self.draw_text_at(0x622f8, 0xc3, 9);
                self.draw_text_at(0x623b1, 0xc3, 0x89);
            }
            self.clear(&[(0xc3, 0x89, 0x16)]);
            self.menu_frame().await;
            self.clear(&[(0xc3, 0x89, 0x16)]);
            self.stop_typing();
            self.back_from_drive().await;
            return;
        }
        self.selected = false;
        self.clear_both(DISK_MENU);
        let Some(letter) = self.ask_drive(false).await else { return };
        self.clear_both(DRIVE_TEXTS);
        self.menu_frame().await;
        let mut drive = self.find_drive_courses(letter).await;
        if drive.titles.is_empty() {
            self.message_for_key(0x62432, 9, &[]).await;
            self.stop_typing();
            self.back_from_drive().await;
            return;
        }
        self.begin_menu(0xfe, 0x10e);
        let mut at = 0;
        self.show_drive_course(&drive, at).await;
        self.draw_install_choice();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            if self.selected {
                let installed = match self.selection {
                    0 => {
                        self.take_temp();
                        false
                    }
                    1 => {
                        self.restore_first_page().await;
                        self.install_course(&mut drive, at).await;
                        self.restore_first_page().await;
                        self.selection = 0;
                        self.cursor_x = 0xfe;
                        self.cursor_y = 0x10e;
                        true
                    }
                    _ => {
                        self.take_temp();
                        break;
                    }
                };
                if at + 1 == drive.titles.len() {
                    break;
                }
                at += 1;
                self.show_drive_course(&drive, at).await;
                self.selected = false;
                if installed {
                    self.draw_install_choice();
                }
            }
            let step = self.check_menu_select();
            let place = self.move_menu_cursor(step, 3, 0);
            // mm2_fn 0x2885c  draw_install_arrow
            let far = 0x24 + 8 * self.selection;
            self.draw_right_arrow(place, far);
            self.draw_text_at(0x65554, 0xc3, 0xc);
            self.draw_text(0x6244c);
            self.draw_highlighted(&centred(0xc3, 0x80, &drive.titles[at]));
            self.keep_keys();
        }
        self.menu_frame().await;
        self.restore_first_page().await;
        self.back_from_drive().await;
    }

    async fn restore_first_page(&mut self) {
        self.restore_all_pages().await;
        self.start = 0;
        self.page = 0;
    }

    pub(super) fn keep_temp(&mut self) {
        self.temp = self.course_bytes();
        self.file_error = false;
    }

    pub(super) fn take_temp(&mut self) {
        let temp = self.temp.clone();
        self.take_course(Some(temp), true);
    }

    // mm2_fn 0x28893  draw_install_choice
    fn draw_install_choice(&mut self) {
        self.on_both_pages(|s| {
            for t in [0x65568, 0x6556e, 0x65575] {
                s.draw_text(t);
            }
        });
    }

    // mm2_fn 0x28e22  find_drive_courses
    async fn find_drive_courses(&mut self, letter: u8) -> Drive {
        let numbers = match self.ask(Ask::Courses(Some(letter))).await {
            Reply::Courses(list) => list,
            _ => Vec::new(),
        };
        // `track_list_index` counts the files here.
        self.chosen = numbers.len() as u16;
        let mut titles = Vec::new();
        for &number in &numbers {
            // As in `list_course_names`, an unreadable file only shortens the list of titles.
            if let Some(b) = self.read_course(Some(letter), number).await {
                if let Some(title) = b.first_chunk::<TITLE>() {
                    titles.push(*title);
                }
            }
        }
        Drive { letter, numbers, titles }
    }

    // mm2_fn 0x288dc  show_install_course
    async fn show_drive_course(&mut self, drive: &Drive, at: usize) {
        self.keep_temp();
        self.load_course_file(Some(drive.letter), drive.numbers[at], false).await;
        let page = self.page;
        for p in [2, 0] {
            self.page = p;
            self.draw_squares(0x98, 0x108, 4);
        }
        self.page = page;
        self.set_course_colours(0x807fb);
        self.upload_from = 0x50;
    }

    // mm2_fn 0x28abf  install_course
    async fn install_course(&mut self, drive: &mut Drive, at: usize) {
        while self.titles[..self.count as usize].contains(&drive.titles[at]) {
            // mm2_fn 0x28d97  wait_name_in_use
            self.clear_both(COURSE_PROMPT);
            self.message_for_key(0x62362, 9, &[]).await;
            self.stop_typing();
            loop {
                self.selected = false;
                self.name_len = 0;
                self.name = [SPACE; TITLE];
                self.start_typing();
                self.read_course_name().await;
                // mm2_fn 0x294fa  clear_course_name
                self.font_size = 2;
                self.clear_both(&[(0xc4, 0x4c, 0x10)]);
                if self.name_len != 0 {
                    break;
                }
            }
            drive.titles[at] = self.name;
        }
        self.load_course_file(Some(drive.letter), drive.numbers[at], true).await;
        let error = if self.file_error {
            0x62458
        } else {
            let title = drive.titles[at];
            let number = self.free_number();
            self.header[..TITLE].copy_from_slice(&title);
            self.save_course_file(None, number).await;
            self.name = title;
            self.name_len = title_length(&title);
            if !self.file_error {
                self.add_to_list(number, title);
                return;
            }
            0x622c4
        };
        self.clear_both(COURSE_PROMPT);
        self.message_for_key(error, 9, &[]).await;
        self.stop_typing();
    }
}

/// `0x2786b`
const DRIVE_TEXTS_EXPORT: Areas = &[(0xc3, 8, 0x19), (0xc3, 0x8d, 0xe), (0xc4, 0x90, 8)];

// mm2_fn 0x2841c  draw_yes_no_b
fn draw_yes_no(s: &mut Screen) {
    s.draw_text(0x622b7);
    s.draw_text(0x622be);
}

/// A title in the middle of a line of 40 characters.
fn centred(high: u8, low: u8, title: &[u8; TITLE]) -> Vec<u8> {
    let left = (0x28 - title_length(title)) / 2;
    let mut text = vec![high, low + left as u8, 0xf0, TITLE as u8];
    text.extend(title);
    text
}
