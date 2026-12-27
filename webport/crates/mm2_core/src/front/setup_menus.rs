//! Screen size, page test, keys, joysticks and the number of party players (`0x1e76e`-`0x1fe9e`).

use super::*;

const SMALL_TITLE: usize = 0x60ba4;
const CHECKS: usize = 0x60c5a;

/// The race picture sizes (`0x1e8c5`).
pub(super) const SIZES: [(u16, u16); 5] = [(320, 224), (288, 200), (256, 180), (240, 168), (224, 156)];

impl Front {
    /// Background and title picture of the small menus.
    async fn small_menu(&mut self, title: usize) {
        self.background(CHECKS).await;
        self.picture(title).await;
    }

    /// `screen_size_menu` (`0x1e76e`).
    // mm2_fn 0x1e76e
    pub(super) async fn screen_size_menu(&mut self) {
        self.stop_sounds();
        let sound = std::mem::replace(&mut self.sound, false);
        self.host(|l| l.moment = Moment::PageTest);
        self.page_test().await;
        self.host(|l| l.moment = Moment::Menus);
        self.sizes_menu().await;
        self.sound = sound;
        let (w, h) = SIZES[self.sel as usize];
        self.set_saved(0x98a18, w as i32);
        self.set_saved(0x98a1a, h as i32);
        self.set_saved(0x98a1e, 1);
        self.saved[0x98a1c - SAVED] = self.late_panning;
        self.save_game().await;
    }

    /// `page_flip_test_menu` (`0x1f6e7`): which way of showing a new page works here.
    // mm2_fn 0x1f6e7
    async fn page_test(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.small_menu(SMALL_TITLE).await;
        self.s.font_size = 2;
        self.highlighted(0x65956);
        self.s.page = 2;
        self.highlighted(0x6596d);
        self.on_pages(&[2, 0], |f| {
            f.highlighted(0x65984);
            f.texts(&[0x65997, 0x659bf, 0x659e7, 0x65a09]);
        });
        self.old = self.keys;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            let input = self.host(|l| l.input);
            if input.key(0x10) || (!input.has_keyboard && self.keys & 0xf0 != 0) {
                self.late_panning = 0;
                return;
            }
            if input.key(0x19) {
                self.late_panning = 1;
                return;
            }
            // The original sets the shown page a second time, just after the frame began.
            self.wait().await;
            self.s.page = if self.s.page == 0 { 0x4800 } else { 0 };
            self.s.start = self.s.page as usize;
        }
    }

    /// `screen_size_menu_loop` (`0x1e7c2`). The original first drives a test race in every size to
    /// show how many frames a computer of 1995 manages; here every size runs at full speed.
    // mm2_fn 0x1e7c2
    async fn sizes_menu(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.sheets(&[0x61bb6]).await;
        self.small_menu(SMALL_TITLE).await;
        self.on_pages(&[0, 2], |f| {
            f.s.font_size = 2;
            f.highlighted(0x63634);
            f.texts(&[0x63655, 0x63669, 0x6367d, 0x63691, 0x636a5]);
            // `make_hz_text` (`0x1ea52`) with 1 frame time.
            let mut text = f.exe.bytes(0x636b9, 13);
            text.resize(4 + text[3] as usize, b' ');
            text[4..6].copy_from_slice(&f.exe.bytes(0x636c6, 2));
            for at in [None, Some((0, 0x99)), Some((0xc5, 0)), Some((0xc5, 0x99)), Some((0xc6, 0))] {
                if let Some((hi, lo)) = at {
                    let first = f.exe.bytes(0x636b9, 2);
                    text[0] = if hi == 0 { first[0] } else { hi };
                    text[1] = if lo == 0 { first[1] } else { lo };
                }
                f.s.text(&text);
            }
        });
        self.sel = 0;
        self.old = self.keys;
        self.cursor = (0xa6, 0xfe);
        self.selected = false;
        self.s.blank_palette();
        loop {
            self.menu_frame().await;
            self.cursor(5, 0, |_| 0xec);
            self.blinking(0x63617, 0xc2c8);
            if self.selected {
                return;
            }
            self.end_frame();
        }
    }

    // ---- keys

    /// `controls_menu` (`0x1ea96`).
    // mm2_fn 0x1ea96
    pub(super) async fn controls_menu(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.sheets(&[0x61bb6]).await;
        self.small_menu(SMALL_TITLE).await;
        self.on_pages(&[0, 2], Self::controls_texts);
        self.sel = 0;
        self.old = self.keys;
        self.cursor = (0xfe, 0x136);
        self.selected = false;
        self.s.blank_palette();
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return;
            }
            self.cursor(2, 0, |f| if f.sel == 1 { 0x2c } else { 0x24 });
            self.blinking(0x636f0, 0xc50d);
            if self.selected {
                break;
            }
            self.end_frame();
        }
        self.selected = false;
        if self.sel != 1 {
            return;
        }
        self.sel = 0;
        if self.humans == 1 {
            self.one_player_controls().await;
            return;
        }
        self.open_screen().await;
        self.menu_font().await;
        self.sheets(&[0x6170c, 0x617b6, 0x61808]).await;
        self.background(CHECKS).await;
        // Another picture than before: only its colours 0 to 159 change again below.
        self.picture(0x60c47).await;
        self.colours(0x60b7d).await;
        let (title, lines, x, items, width, prompt, saved): (_, &[usize], _, _, _, _, _) = match self.humans {
            2 => (
                0x638dd,
                &[
                    0x638ef, 0x63908, 0x63921, 0x6393a, 0x63953, 0x6396c, 0x63985, 0x6399e, 0x639b7, 0x639d0,
                    0x639e9, 0x63a02, 0x63a1b, 0x63a34, 0x63a4d, 0x63a66,
                ],
                0xbe, 4, 0xbc, 0x63b66, 0x98a12,
            ),
            3 => (
                0x63e29,
                &[
                    0x63e40, 0x63e5e, 0x63e7c, 0x63e9a, 0x63eb8, 0x63ed6, 0x63ef4, 0x63f12, 0x63f30, 0x63f4e,
                    0x63f6c, 0x63f8a, 0x63fa8, 0x63fc6, 0x63fe4, 0x64002,
                ],
                0x9e, 4, 0xe4, 0x63b87, 0x98a14,
            ),
            _ => (
                0x641d2,
                &[
                    0x641f0, 0x64213, 0x64236, 0x64259, 0x6427c, 0x642a1, 0x642c6, 0x642e9, 0x6430c, 0x64331,
                    0x64356, 0x6437b,
                ],
                0x86, 3, 0x11c, 0x63ba8, 0x98a16,
            ),
        };
        self.on_pages(&[0, 2], |f| {
            f.s.font_size = 2;
            f.highlighted(title);
            f.s.font_size = 0;
            f.texts(lines);
        });
        self.sel = 0;
        self.old = self.keys;
        self.cursor = (x, 0xbe);
        self.selected = false;
        self.s.blank_palette();
        self.pick_controls(items, |_| width, prompt, 0xc085, saved).await;
    }

    /// The second screen for one player, on the open page (`0x1eba5`).
    async fn one_player_controls(&mut self) {
        self.cursor = (0xce, 0xf6);
        self.menu_frame().await;
        self.menu_frame().await;
        let page = self.s.page;
        self.on_pages(&[0, 2], |f| {
            f.s.font_size = 2;
            f.texts(&[0x63c17, 0x63c1d]);
            f.s.font_size = 0;
            f.texts(&[0x63a7f, 0x63a90, 0x63aa1, 0x63ab5, 0x63bc9, 0x63bda, 0x63bee, 0x63c02]);
        });
        self.s.page = page;
        self.old = self.keys;
        self.pick_controls(2, |sel| if sel == 1 { 0x94 } else { 0x54 }, 0x63b45, 0xc305, 0x98a10).await;
    }

    async fn pick_controls(&mut self, items: i32, width: impl Fn(i32) -> i32, prompt: usize, at: u16, saved: usize) {
        loop {
            self.menu_frame().await;
            let step = self.check_select();
            self.count = items;
            self.last = items - 1;
            // `draw_controls_cursor` (`0x1f455`): 40 pixels for each item.
            self.step_selection(step);
            let (x, y, moved) = self.draw_cursor_rows(0, 40);
            let w = width(self.sel) + if moved { 2 } else { 0 };
            self.s.queue(x + w, y, 0, kind::MIRRORED);
            self.blinking(prompt, at);
            if self.selected {
                break;
            }
            self.end_frame();
        }
        self.set_saved(saved, self.sel);
        self.save_game().await;
    }

    /// `draw_controls_texts` (`0x1ef84`): the keys in use.
    // mm2_fn 0x1ef84
    fn controls_texts(&mut self) {
        self.s.font_size = 2;
        self.texts(&[0x63703, 0x63709]);
        let heads: &[usize] = match self.humans {
            1 => &[0x63710],
            2 => &[0x6372a, 0x63778],
            3 => &[0x63744, 0x63c24],
            _ => &[0x6375e, 0x64020],
        };
        self.texts(heads);
        self.s.font_size = 0;
        let set = self.saved_w(0x98a10 + (self.humans as usize - 1) * 2);
        let (names, sets): (&[usize], &[[usize; 4]]) = match self.humans {
            1 => (&[], &[[0x63aca, 0x63ad6, 0x63ae2, 0x63aee], [0x63afa, 0x63b0b, 0x63b1c, 0x63b30]]),
            2 => (
                &[0x6378f, 0x63798, 0x637a1, 0x637a9],
                &[
                    [0x637b2, 0x637c5, 0x637d8, 0x637eb], [0x637fe, 0x63811, 0x63823, 0x63832],
                    [0x63841, 0x63853, 0x63865, 0x63877], [0x63889, 0x6389e, 0x638b3, 0x638c8],
                ],
            ),
            3 => (
                &[0x63c44, 0x63c4d, 0x63c56, 0x63c5e],
                &[
                    [0x63c67, 0x63c83, 0x63c9f, 0x63cbb], [0x63cd7, 0x63cf5, 0x63d12, 0x63d2c],
                    [0x63d46, 0x63d62, 0x63d7e, 0x63d9a], [0x63db6, 0x63dd2, 0x63def, 0x63e0c],
                ],
            ),
            _ => (
                &[0x64040, 0x64049, 0x64052, 0x6405a],
                &[
                    [0x64063, 0x64080, 0x6409d, 0x640ba], [0x640d7, 0x640f8, 0x64118, 0x64135],
                    [0x64152, 0x64172, 0x64192, 0x641b2],
                ],
            ),
        };
        self.texts(names);
        // Every number past the list shows the last set.
        self.texts(sets.get(set as usize).unwrap_or(&sets[sets.len() - 1]));
    }

    // ---- joysticks

    /// `joystick_calibration_menu` (`0x1fa22`): four texts, each confirmed with Enter. The shells
    /// deliver finished joystick directions, so there are no positions to measure.
    // mm2_fn 0x1fa22
    pub(super) async fn joystick_menu(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.small_menu(SMALL_TITLE).await;
        self.on_pages(&[2, 0], |f| {
            f.highlighted(0x65bdc);
            f.texts(&[0x65bf4, 0x65c73]);
        });
        self.old = self.keys;
        self.s.blank_palette();
        for step in 0..4 {
            loop {
                self.menu_frame().await;
                let done = self.pressed(0x80);
                if done {
                    break;
                }
                self.end_frame();
            }
            let page = self.s.page;
            // From here on the original draws on page 0 whichever page is next.
            match step {
                0 => self.on_pages(&[2, 0], |f| {
                    f.highlighted(0x65c13);
                    f.highlighted(0x65c73);
                }),
                1 => self.on_pages(&[2, 0], |f| f.texts(&[0x65c33, 0x65c73])),
                2 => self.on_pages(&[2, 0], |f| {
                    f.highlighted(0x65c53);
                    f.highlighted(0x65c73);
                }),
                _ => self.s.page = page,
            }
            self.end_frame();
        }
    }

    // ---- party

    /// `party_player_count_menu` (`0x1fbbe`): 4 to 16 players.
    // mm2_fn 0x1fbbe
    pub(super) async fn party_count_menu(&mut self) {
        self.open_screen().await;
        self.menu_font().await;
        self.name_letters().await;
        self.menu_background().await;
        self.picture(SMALL_TITLE).await;
        self.s.font_size = 0;
        for n in 4..17 {
            let text = self.party_count_text(n);
            self.on_pages(&[0, 2, 1], |f| f.s.text(&text));
        }
        self.sheets(&[0x61bb6]).await;
        self.selected = false;
        self.sel = 0;
        self.cursor = (0xe7, 0xed);
        self.s.blank_palette();
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() || self.selected {
                return;
            }
            self.blinking(0x63071, 0xc2c8);
            self.draw_party_counts();
            let step = self.check_select();
            self.last = 0xc;
            self.count = 0xd;
            self.step_selection(step);
            let (x, y, moved) = self.draw_cursor_rows(0, 8);
            self.s.queue(x + 0x60 + if moved { 2 } else { 0 }, y, 0, kind::MIRRORED);
            self.end_frame();
        }
    }

    /// The line for `n` players (`0x1fd0a`).
    fn party_count_text(&self, n: i32) -> Vec<u8> {
        let mut text = self.exe.bytes(0x6308d, 14);
        let row = u16::from_be_bytes([text[0], text[1]]) + (n as u16 - 4) * 0x40;
        text[..2].copy_from_slice(&row.to_be_bytes());
        if n < 10 {
            text[4] = b'0' + n as u8;
        } else {
            text[4] = b'1';
            text[5] = b'0' + n as u8 - 10;
        }
        text
    }

    /// `draw_party_counts` (`0x1fce7`): the chosen line bright, its neighbours normal again.
    // mm2_fn 0x1fce7
    fn draw_party_counts(&mut self) {
        self.s.font_size = 0;
        let chosen = self.sel + 4;
        let before = if chosen == 4 { 16 } else { chosen - 1 };
        let after = if chosen == 16 { 4 } else { chosen + 1 };
        let page = self.s.page;
        for n in 4..17 {
            let text = self.party_count_text(n);
            if n == chosen {
                self.on_pages(&[0, 2], |f| f.s.text_highlighted(&text));
            } else if n == before || n == after {
                self.on_pages(&[0, 2], |f| f.s.text(&text));
            }
        }
        self.s.page = page;
    }
}
