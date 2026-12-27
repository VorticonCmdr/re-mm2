//! The main menu with the extra options and the construction kit's menus, the one-player menu and
//! the tournament menu (`0x1b514`-`0x1d25b`).

use super::*;

const MENU_PICTURE: usize = 0x60b7d;

/// What `main_menu` was left for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reopen {
    Main,
    /// Back to the item of before a demo.
    After,
    Kit,
    KitRace,
}

impl Front {
    // ---- shared by the menus

    /// Counts idle time; true when a demo is due (`0x1bf02`).
    fn demo_due(&mut self) -> bool {
        if self.s.tick & 0x3f == 0 {
            self.idle += 1;
        }
        if self.keys != 0 {
            self.demo_ran = false;
        }
        self.idle == if self.demo_ran { 3 } else { 0x18 }
    }

    /// `count_down_animation` (`0x1ccbb`).
    // mm2_fn 0x1ccbb
    fn count_down(&mut self, item: i32, n: usize) {
        if item == self.sel && self.s.tick & 1 == 0 {
            self.anim[n] -= 1;
        }
    }

    /// `init_falling_sprites` (`0x1bbd6`).
    // mm2_fn 0x1bbd6
    fn init_falling(&mut self, sprite: i32, x: i32, mask: i32) {
        for n in 0..16 {
            let s = (self.random() & 7) + sprite;
            let x = (self.random() & mask) + x;
            self.falling[n] = [s, x, self.exe.i(0x6315f + n * 2)];
        }
    }

    /// `draw_falling_sprites` (`0x1bc1c`).
    // mm2_fn 0x1bc1c
    fn draw_falling(&mut self) {
        for f in &mut self.falling {
            f[2] += 3;
            if f[2] >= 0x280 {
                f[2] = 0;
            }
            if (0xe4..=0x140).contains(&f[2]) {
                self.s.queue(f[1], f[2], f[0], kind::FIXED);
            }
        }
    }

    /// `draw_spinning_sprites` (`0x1bc65`).
    // mm2_fn 0x1bc65
    fn draw_spinning(&mut self, sprite: i32) {
        self.anim[2] += 1;
        self.draw_spinning_one(0, 1, sprite);
        self.draw_spinning_one(1, 0x3f, sprite);
    }

    // mm2_fn 0x1bc80
    fn draw_spinning_one(&mut self, n: usize, mask: i32, sprite: i32) {
        if self.anim[2] & mask == 0 {
            self.anim[n] += 1;
        }
        let turn = self.anim[n];
        let mut c = turn & 0xf;
        if c >= 9 {
            c = 16 - c;
        }
        let t = turn & 0x1f;
        let x = match t {
            0..=0x10 => 0x177,
            0x11 | 0x1f => 0x176,
            0x12..=0x15 => 0x16e,
            0x18 => 0x166,
            0x1b..=0x1e => 0x16e,
            _ => 0x166,
        };
        let y = 0x10d
            + match t {
                0..=3 | 0x1d.. => 0,
                4..=6 | 0x1a..=0x1c => 8,
                7..=8 | 0x19 => 16,
                _ => 17,
            };
        let k = match t {
            0..=8 => 0,
            9..=0x10 => 2,
            0x11..=0x18 => 3,
            _ => 1,
        };
        self.s.queue(x, y, c + sprite, k);
    }

    /// `draw_select_game_text` (`0x1bd3e`).
    fn draw_select_game(&mut self) {
        self.blinking(0x628e8, 0xc2c9);
    }

    // ---- tournament menu

    /// `tournament_menu` (`0x1b514`). The choice is in `tournament`; 0xff means none (`sel` tells
    /// single race or time trial).
    // mm2_fn 0x1b514
    pub(super) async fn tournament_menu(&mut self) {
        self.open_tournament_menu(false).await;
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return;
            }
            if self.demo_due() {
                self.back = (self.sel, self.players);
                self.start_demo().await;
                self.open_tournament_menu(true).await;
                continue;
            }
            if self.keys != 0 {
                self.idle = 0;
            }
            if self.selected {
                if self.choosing_tournament {
                    self.choosing_tournament = false;
                    self.tournament = self.sel;
                    return;
                }
                if self.sel != 1 {
                    self.tournament = 0xff;
                    return;
                }
                self.choosing_tournament = true;
                self.sel = 0;
                self.selected = false;
                self.drawn = 0;
            }
            if !self.choosing_tournament {
                let items = if self.team { 2 } else { 3 };
                self.cursor(items, 0, |f| if f.sel <= 1 { 0x6a } else { 0x62 });
                self.draw_select_game();
                if self.drawn != 2 {
                    self.drawn += 1;
                    self.s.font_size = 2;
                    self.texts(&[0x62990, 0x6299f]);
                    if !self.team {
                        self.text(0x629ae);
                    }
                }
            } else {
                self.cursor(3, 0, |f| [0x72, 0x52, 0x82][f.sel as usize]);
                self.tournament_colours();
                self.blinking(0x6293e, 0xc2c6);
                if self.drawn != 2 {
                    self.drawn += 1;
                    self.s.font_size = 2;
                    self.texts(&[0x6295f, 0x6296f, 0x6297e]);
                }
            }
            self.draw_tournament_menu();
            self.end_frame();
        }
    }

    /// `draw_tournament_menu` (`0x1b6e7`).
    // mm2_fn 0x1b6e7
    fn draw_tournament_menu(&mut self) {
        let masked = if self.choosing_tournament {
            self.s.queue(0x13b, 0x10d, 0x16, kind::FIXED);
            self.draw_falling();
            true
        } else if self.sel == 2 {
            self.draw_spinning(3);
            false
        } else {
            self.s.queue(0x13b, 0x10d, if self.sel == 0 { 0x15 } else { 0x16 }, kind::FIXED);
            self.draw_falling();
            true
        };
        if masked {
            self.s.masks = vec![[0xb8, 0x68, 0x60, 0x18], [0xb8, 0xc0, 0x60, 0x18]];
            if self.s.tick & 1 == 0 {
                self.places[31] = (self.places[31] + 1) & 7;
            }
            self.s.queue(0x138, 0x100 - self.places[31], 1, kind::OPAQUE);
        } else {
            self.s.queue(0x138, 0x100, 2, kind::OPAQUE);
        }
    }

    /// `set_tournament_colours` (`0x1b7eb`): straight to the screen, so a fade overwrites it.
    // mm2_fn 0x1b7eb
    fn tournament_colours(&mut self) {
        let from = 0x6317f + self.sel.clamp(0, 2) as usize * 21;
        let colours = self.exe.bytes(from, 21);
        self.s.dac[0x22 * 3..0x22 * 3 + 21].copy_from_slice(&colours);
    }

    // mm2_fn 0x1b843
    async fn open_tournament_menu(&mut self, again: bool) {
        self.idle = 0;
        self.open_screen().await;
        self.menu_font().await;
        // `load_tournament_sheets` (`0x1d920`).
        self.s.sheet.restart();
        self.sheet(0x6182a).await;
        self.sheet(0x61844).await;
        self.cut(0x61856);
        self.sheet(0x6185e).await;
        self.menu_background().await;
        self.picture(MENU_PICTURE).await;
        self.drawn = 0;
        self.sel = 0;
        if again {
            self.sel = self.back.0;
            self.players = self.back.1;
            self.humans = self.back.1;
        }
        self.old = self.keys;
        self.selected = false;
        self.places[31] = 0;
        self.cursor = (0x8f, 0x106);
        self.init_falling(0xd, 0x15c, 0xf);
        self.anim = [0; 32];
        self.s.blank_palette();
    }

    // ---- one-player menu

    /// `one_player_menu` (`0x1b97d`).
    // mm2_fn 0x1b97d
    pub(super) async fn one_player_menu(&mut self) {
        self.open_one_player_menu(false).await;
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return;
            }
            if self.demo_due() {
                self.back = (self.sel, self.players);
                self.start_demo().await;
                self.open_one_player_menu(true).await;
                continue;
            }
            if self.keys != 0 {
                self.idle = 0;
            }
            if self.selected {
                return;
            }
            self.cursor(4, 0, |f| [0x5a, 0x72, 0x72, 0x62][f.sel as usize]);
            self.draw_one_player_menu();
            self.draw_select_game();
            self.end_frame();
        }
    }

    /// `draw_one_player_menu` (`0x1ba67`).
    // mm2_fn 0x1ba67
    fn draw_one_player_menu(&mut self) {
        match self.sel {
            0 => {
                self.s.masks = vec![[0xd0, 0x68, 0x38, 0x18], [0xd0, 0xc0, 0x38, 0x18]];
                self.draw_falling();
            }
            1 => {
                // Quits early without its picture part when nothing moves; the picture follows.
                if self.head_to_head_blinks() {
                    return;
                }
            }
            2 => {
                if self.s.tick & 7 == 0 {
                    self.anim[0] = (self.anim[0] + 1) & 3;
                }
                let step = if self.anim[0] == 3 { 1 } else { self.anim[0] };
                let x = self.exe.i(0x63159 + step as usize * 2);
                self.s.queue(x, 0x137, 5, kind::FIXED);
                let x = x + 0x48 - [0, 0x17, 0x2e, 0x17][self.anim[0] as usize];
                self.s.queue(x, 0x137, 5, kind::FIXED);
            }
            _ => self.draw_spinning(7),
        }
        self.s.queue(0x138, 0x100, 1 + self.sel, kind::OPAQUE);
    }

    /// The faces of the head-to-head picture; true when the second picture was drawn.
    fn head_to_head_blinks(&mut self) -> bool {
        if self.anim[0] == 0 {
            if self.random() > 0xa {
                return false;
            }
            self.anim[0] = 0xf + (self.random() & 0xf);
        }
        self.count_down(1, 0);
        if self.anim[0] < 0xa {
            return false;
        }
        self.s.queue(0x138, 0x100, 6, kind::OPAQUE);
        true
    }

    // mm2_fn 0x1bd57
    async fn open_one_player_menu(&mut self, again: bool) {
        self.idle = 0;
        self.open_screen().await;
        self.menu_font().await;
        self.sheets(&[0x615ea]).await;
        self.menu_background().await;
        self.picture(MENU_PICTURE).await;
        self.s.font_size = 2;
        self.on_pages(&[0, 2, 1], |f| f.texts(&[0x62913, 0x62903, 0x62920, 0x62930]));
        self.sel = 0;
        if again {
            self.sel = self.back.0;
            self.players = self.back.1;
            self.humans = self.back.1;
        }
        self.old = self.keys;
        self.selected = false;
        self.init_falling(0x11, 0x154, 0x1f);
        self.cursor = (0x8f, 0xfe);
        self.anim = [0; 32];
        self.s.blank_palette();
    }

    /// Draws the same on several pages, then goes back to page 0.
    pub(super) fn on_pages(&mut self, pages: &[i32], draw: impl Fn(&mut Self)) {
        for &p in pages {
            self.s.page = p;
            draw(self);
        }
        self.s.page = 0;
    }

    // ---- main menu

    /// `main_menu` (`0x1bec2`), or its construction kit part when reopened from there.
    // mm2_fn 0x1bec2
    // mm2_fn 0x1beb8
    pub(super) async fn main_menu(&mut self, how: Reopen) {
        self.open_main_menu(how).await;
        if how == Reopen::Main {
            self.watch_escape();
        }
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                if self.kit == 0 {
                    self.quit = true;
                }
                return;
            }
            if self.demo_due() {
                self.back.0 = self.sel;
                self.start_demo().await;
                let how = match self.kit {
                    0 => Reopen::After,
                    1 => Reopen::Kit,
                    _ => Reopen::KitRace,
                };
                self.open_main_menu(how).await;
                continue;
            }
            if self.keys != 0 {
                self.idle = 0;
            }
            if self.kit != 0 {
                self.mouse_keys(); // 0x1bf8c
            }
            self.wait_for_blinking();
            if self.selected {
                match (self.kit, self.sel) {
                    (0, 6) => {
                        if self.extra_options().await {
                            return;
                        }
                        continue;
                    }
                    (0, 7) => self.enter_kit(1, (0xae, 0xfe)),
                    (1, 0 | 1) => {
                        self.kit = 2 + self.sel;
                        if !self.has_courses().await {
                            return;
                        }
                        self.enter_kit(self.kit, (0x8e, 0xfe));
                    }
                    (1, 4) => self.enter_kit(0, (0x8e, 0xde)),
                    _ => return,
                }
            }
            match self.kit {
                0 => {
                    self.cursor(8, 0, |f| [0x54, 0x54, 0x54, 0x54, 0x84, 0x64, 0x7c, 0x94][f.sel as usize]);
                    self.draw_main_picture(self.sel);
                }
                1 => {
                    self.cursor(5, 0, |f| [0x6b, 0x63, 0x33, 0x2b, 0x33][f.sel as usize]);
                    self.s.queue(0x138, 0x100, 0x1f, kind::OPAQUE);
                }
                kit => {
                    self.cursor(4, 0, |f| if f.sel == 3 && kit == 2 { 0x84 } else { 0x54 });
                    // The pictures of a kit race start with two players. The original moves the
                    // selection itself for this, and its animations test the moved one.
                    self.sel += (kit == 2) as i32;
                    self.draw_main_picture(self.sel);
                    self.sel -= (kit == 2) as i32;
                }
            }
            self.s.clear_text(0xc30e, 0x14);
            match self.kit {
                0 => self.blinking(0x626d7, 0xc28a),
                kit => {
                    self.s.font_size = 0;
                    self.s.clear_text(0xc28a, 0x14);
                    if kit == 1 {
                        self.blinking(0x626bf, 0xc2ca);
                    } else {
                        self.blinking(0x63071, 0xc2c8);
                    }
                }
            }
            if self.drawn != 2 {
                self.drawn += 1;
                if self.kit == 1 {
                    self.clear_menu_area();
                    self.kit_menu_texts();
                } else {
                    self.main_or_race_texts();
                }
            }
            self.end_frame();
        }
    }

    /// `0x1bf98`: the players in the picture stay still at first.
    fn wait_for_blinking(&mut self) {
        if self.s.tick & 3 == 0 && self.waited != 0x32 {
            self.waited += 1;
        }
    }

    fn enter_kit(&mut self, kit: i32, cursor: (i32, i32)) {
        self.kit = kit;
        self.drawn = 0;
        self.selected = false;
        self.sel = 0;
        self.cursor = cursor;
    }

    /// `draw_main_menu_picture` (`0x1c22d`): the picture of the item with moving eyes.
    // mm2_fn 0x1c22d
    fn draw_main_picture(&mut self, item: i32) {
        match item {
            7 => return self.s.queue(0x138, 0x100, 0x1f, kind::OPAQUE),
            5 => {
                let sprite = if self.s.tick & 0x1f >= 0x10 { 0x1e } else { 0x1d };
                return self.s.queue(0x138, 0x100, sprite, kind::OPAQUE);
            }
            6 => {}
            _ if self.waited < 6 => {}
            0 => self.one_player_picture(),
            1 => self.two_player_picture(),
            2 => self.three_player_picture(),
            3 => self.four_player_picture(),
            _ => self.team_picture(),
        }
        self.s.queue(0x138, 0x100, if item == 6 { 0x1c } else { 1 + item }, kind::OPAQUE);
    }

    fn one_player_picture(&mut self) {
        if self.anim[0] == 0 {
            if self.random() > 0xf {
                return;
            }
            self.anim[0] = 0x14;
        }
        self.count_down(0, 0);
        if self.anim[0] >= 0xa {
            self.s.queue(0x138, 0x120, 6, kind::FIXED);
        }
    }

    fn two_player_picture(&mut self) {
        if self.anim[0] == 0 {
            // `random` leaves AH alone; it is 0 here.
            if self.random() > 0xa {
                return;
            }
            self.anim[0] = 0x14;
            if self.random() & 1 != 0 {
                self.anim[0] += 0xa;
            }
        }
        self.count_down(1, 0);
        if self.anim[0] == 0x15 {
            self.anim[0] = 9;
        }
        if self.anim[0] >= 0xa {
            let second = (self.anim[0] >= 0x15) as i32;
            self.s.queue(0x140 + second * 8, 0x118, 7 + second, kind::FIXED);
        }
    }

    fn three_player_picture(&mut self) {
        // All draws happen as in the original: they move the random numbers on.
        if self.random() <= 0xf && self.anim[0] == 0 {
            self.anim[0] = 0x1e;
            let r = self.random();
            if r <= 0x3c && r & 3 != 3 {
                let n = (r & 3) as usize + 4;
                if self.anim[n] == 0 {
                    self.anim[n] = 0x1e;
                }
            }
        }
        let r = self.random();
        if r <= 2 && self.anim[1 + r as usize] == 0 {
            self.anim[1 + r as usize] = 0x10;
        }
        for n in 0..7 {
            if self.anim[n] != 0 {
                self.count_down(2, n);
                if self.anim[n] >= 0xb {
                    let at = 0x6310d + n * 4;
                    self.s.queue(self.exe.i(at), self.exe.i(at + 2), 9 + n as i32, kind::FIXED);
                }
            }
        }
    }

    fn four_player_picture(&mut self) {
        if self.anim[0] == 0 {
            let r = self.random();
            if r > 3 {
                return;
            }
            self.anim[0] = 0x12;
            self.anim[1] = r;
        }
        self.count_down(3, 0);
        if self.anim[0] >= 0xc {
            let at = 0x63129 + self.anim[1] as usize * 4;
            self.s.queue(self.exe.i(at), self.exe.i(at + 2), 0x10 + self.anim[1], kind::FIXED);
        }
    }

    fn team_picture(&mut self) {
        let mut moves = self.anim[0] != 0;
        if !moves && self.random() <= 5 {
            self.anim[0] = if self.random() & 1 != 0 { 0x29 } else { 0x35 };
            self.anim[1] = if self.random() & 1 != 0 { 2 } else { 0 };
            moves = true;
        }
        if moves {
            self.count_down(4, 0);
            if self.anim[0] >= 0xc {
                let n = self.anim[1] + ((self.anim[0] / 6) & 1);
                let at = 0x63139 + n as usize * 4;
                self.s.queue(self.exe.i(at), self.exe.i(at + 2), 0x14 + n, kind::FIXED);
            }
        }
        // 0x82ac5
        if self.anim[5] == 0 {
            let r = self.random();
            if r > 3 {
                return;
            }
            self.anim[5] = 0x1a;
            self.anim[6] = r;
        }
        self.count_down(4, 5);
        if self.anim[5] >= 0x14 {
            let n = self.anim[6];
            let at = 0x63149 + n as usize * 4;
            self.s.queue(self.exe.i(at), self.exe.i(at + 2), 0x18 + n, kind::FIXED);
        }
    }

    // mm2_fn 0x1d005
    async fn open_main_menu(&mut self, how: Reopen) {
        if how == Reopen::Main {
            self.kit = 0;
        }
        self.race_kind = 0;
        self.idle = 0;
        self.open_screen().await;
        self.menu_font().await;
        self.sheets(&[0x6170c, 0x617b6, 0x61808]).await;
        self.menu_background().await;
        self.picture(MENU_PICTURE).await;
        self.on_pages(&[0, 2], |f| match how {
            Reopen::Main | Reopen::After => f.main_menu_texts(),
            Reopen::Kit => f.kit_menu_texts(),
            Reopen::KitRace => f.kit_race_texts(),
        });
        self.sel = if how == Reopen::Main { 0 } else { self.back.0 };
        self.old = self.keys;
        self.cursor = match how {
            Reopen::Main | Reopen::After => (0x8e, 0xde),
            Reopen::Kit => (0xae, 0xfe),
            Reopen::KitRace => (0x8e, 0xfe),
        };
        self.selected = false;
        self.anim = [0; 32];
        self.s.blank_palette();
    }

    fn main_menu_texts(&mut self) {
        self.s.font_size = 2;
        self.texts(&[0x626ef, 0x626fb, 0x62707, 0x62713, 0x6271f, 0x62731, 0x6273f, 0x62750]);
    }

    fn kit_menu_texts(&mut self) {
        self.s.font_size = 2;
        self.texts(&[0x62764, 0x62773, 0x62781, 0x62789, 0x62790]);
    }

    /// `draw_kit_race_texts` (`0x1d1f1`) and `draw_kit_time_trial_texts` (`0x1d222`).
    fn kit_race_texts(&mut self) {
        self.s.font_size = 2;
        if self.kit == 2 {
            self.texts(&[0x62798, 0x627a4, 0x627b0, 0x627bc]);
        } else {
            self.escape = false;
            self.texts(&[0x627ce, 0x627da, 0x627e6, 0x627f2]);
        }
    }

    /// `draw_kit_texts` (`0x1c640`).
    // mm2_fn 0x1c640
    fn main_or_race_texts(&mut self) {
        for (at, len) in [(0xc408, 0xc), (0xc488, 0xa), (0xc508, 4), (0xc588, 4), (0xc608, 4)] {
            self.s.clear_text(at, len);
        }
        if self.kit < 2 {
            self.main_menu_texts();
        } else {
            self.kit_race_texts();
        }
    }

    /// `clear_menu_area` (`0x1c5e8`).
    // mm2_fn 0x1c5e8
    fn clear_menu_area(&mut self) {
        for at in [0xc304, 0xc384, 0xc404, 0xc484, 0xc504, 0xc584, 0xc604, 0xc684] {
            self.s.clear_text(at, 0x10);
        }
    }

    // ---- extra options

    /// EXTRA OPTIONS (`0x1c691`), on the open main menu. True: leave it with VIEW STATISTICS
    /// chosen or after Esc.
    async fn extra_options(&mut self) -> bool {
        let page = self.s.page;
        self.on_pages(&[2, 0], |f| {
            f.clear_menu_area();
            f.options_texts();
        });
        self.s.page = page;
        self.sel = 0;
        self.selected = false;
        self.cursor = (0x8e, 0xfe);
        self.watch_escape();
        loop {
            self.menu_frame().await;
            if self.check_escape() {
                return true;
            }
            if self.demo_due() {
                self.start_demo().await;
                self.open_main_menu(Reopen::Main).await;
                self.selected = true;
                self.sel = 6;
                return false;
            }
            if self.keys != 0 {
                self.idle = 0;
            }
            self.wait_for_blinking();
            if self.selected {
                match self.sel {
                    0 => {
                        self.sel = 6;
                        return true;
                    }
                    1 => {
                        self.cd_volume = if self.sound { (self.cd_volume + 1) & 3 } else { 0 };
                        self.sound_switches();
                        self.menu_frame().await;
                        self.change_option(self.cd_text());
                    }
                    2 => {
                        self.screen_size_menu().await;
                        self.open_main_menu(Reopen::Main).await;
                        self.watch_escape();
                        return false;
                    }
                    3 => {
                        self.speech = !self.speech;
                        self.sound_switches();
                        self.menu_frame().await;
                        self.change_option(self.speech_text());
                    }
                    4 => {
                        self.joystick_menu().await;
                        self.open_main_menu(Reopen::Main).await;
                        self.watch_escape();
                        return false;
                    }
                    _ => {
                        self.leave_options().await;
                        return false;
                    }
                }
                continue;
            }
            self.s.queue(0x138, 0x100, 0x1c, kind::OPAQUE);
            // `draw_options_arrow` (`0x1caaa`).
            self.cursor(6, 0, |f| match f.sel {
                0 => 0x63,
                1 => 0x6b + if f.cd_volume == 1 { 0 } else { 8 },
                2 => 0x6b,
                3 => 0x5b + if f.speech { 0 } else { 8 },
                4 => 0x7b,
                _ => 0x33,
            });
            self.s.clear_text(0xc28a, 0x14);
            self.blinking(0x626bf, 0xc2ca);
            self.end_frame();
        }
    }

    /// QUIT in the options (`0x1c964`): back to the main menu without a new screen.
    async fn leave_options(&mut self) {
        self.menu_frame().await;
        self.kit = 0;
        self.race_kind = 0;
        self.idle = 0;
        let page = self.s.page;
        self.on_pages(&[2, 0], |f| {
            for at in [0xc404, 0xc484, 0xc504, 0xc584] {
                f.s.clear_text(at, 0x10);
            }
            f.main_menu_texts();
        });
        self.s.page = page;
        self.cursor = (0x8e, 0xde);
        self.anim = [0; 32];
        self.save_game().await;
        self.sel = 0;
        self.selected = false;
    }

    fn change_option(&mut self, text: usize) {
        let page = self.s.page;
        self.on_pages(&[2, 0], |f| f.text(text));
        self.s.page = page;
        self.selected = false;
    }

    fn cd_text(&self) -> usize {
        [0x6283c, 0x6280c, 0x6281c, 0x6282c][self.cd_volume as usize & 3]
    }
    fn speech_text(&self) -> usize {
        if self.speech { 0x6287d } else { 0x6288b }
    }

    /// `draw_options_texts` (`0x1cc00`), with the large sound set.
    // mm2_fn 0x1cc00
    fn options_texts(&mut self) {
        let (cd, speech) = (self.cd_text(), self.speech_text());
        self.texts(&[0x627fe, cd, 0x6284c, speech, 0x62899, 0x628aa]);
    }

    /// The kit needs a course for a race (`[0x984c0]`).
    pub(super) async fn has_courses(&mut self) -> bool {
        self.ask(Request::HasCourses).await;
        self.host(|l| l.bytes.take()).is_some()
    }
}
