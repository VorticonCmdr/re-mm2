//! The menu screen of the original as the construction kit uses it: video memory with three pages,
//! palette fades, pictures, sprite sheets, texts, mouse and keys. Every wait for the timer is an
//! `await`, so the kit's code keeps the original's order of calls.

use super::{Ask, Reply, Shared};
use crate::fileio::pcx;
use crate::platform::InputState;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

/// Added to an address of the program to get its place in `_MM2_.EXE`.
const FILE_OFFSET: usize = 0x11200;
/// Pointers in the file count from here.
const POINTER_BASE: usize = 0x60000;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 224;
/// Bytes of a page in one plane.
const PAGE: usize = 0x4600;
/// The three pages, as distances from `0xa0000`: two are shown in turn, the third keeps the clean
/// background.
pub const PAGE_0: usize = 0;
pub const PAGE_1: usize = 0x4800;
pub const PAGE_CLEAN: usize = 0x9000;

pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;
pub const SELECT: u8 = 0x80;

pub const KEY_ESCAPE: u8 = 0x01;
pub const KEY_SPACE: u8 = 0x39;
pub const SOUND_MOVE: u8 = 0x87;
pub const SOUND_SELECT: u8 = 0x88;

/// The player's `_MM2_.EXE`.
pub struct Exe(pub Vec<u8>);

impl Exe {
    pub fn bytes(&self, address: usize, len: usize) -> Vec<u8> {
        let from = address + FILE_OFFSET;
        let mut v = self.0.get(from..).unwrap_or(&[]).to_vec();
        v.resize(len, 0);
        v
    }
    pub fn byte(&self, address: usize) -> u8 {
        self.0.get(address + FILE_OFFSET).copied().unwrap_or(0)
    }
    pub fn word(&self, address: usize) -> u16 {
        u16::from_le_bytes([self.byte(address), self.byte(address + 1)])
    }
    pub fn dword(&self, address: usize) -> u32 {
        self.word(address) as u32 | (self.word(address + 2) as u32) << 16
    }
    pub fn pointer(&self, address: usize) -> usize {
        self.dword(address) as usize + POINTER_BASE
    }
    /// A file name, ended by a zero.
    pub fn name(&self, address: usize) -> String {
        (address..address + 64).map(|a| self.byte(a)).take_while(|&b| b != 0).map(char::from).collect()
    }
    /// A text with its four bytes of position and length.
    pub fn text(&self, address: usize) -> Vec<u8> {
        self.bytes(address, 4 + self.byte(address + 3) as usize)
    }
}

/// A sprite sheet or the font, cut into its shapes.
#[derive(Default)]
pub struct Sheet {
    /// Width, height and first pixel of each shape.
    pub shapes: Vec<(u16, u16, usize)>,
    pub pixels: Vec<u8>,
}

/// An entry of `menu_sprite_queue` (`0x97064`).
#[derive(Clone, Copy)]
struct Queued {
    shape: u16,
    x: u16,
    y: u16,
    kind: u16,
}

/// How [`Screen::draw_shape`] turns a shape (types 0 to 3).
fn turned(pixels: &[u8], w: usize, h: usize, kind: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = if kind & 2 != 0 { h - 1 - y } else { y };
        let line = &pixels[row * w..(row + 1) * w];
        if kind & 1 != 0 {
            out.extend(line.iter().rev());
        } else {
            out.extend(line);
        }
    }
    out
}

/// A colour picture the size of the race view, shown in place of the menu pages.
pub struct Shot {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

pub struct Screen {
    pub shared: Shared,
    pub exe: Exe,
    /// Video memory; a pixel is at 4 × address + plane.
    pub vram: Vec<u8>,
    /// `menu_page` (`0x9703a`).
    pub page: u16,
    /// `vga_start_address` (`0x65d1c`) and the value the last tick took from it.
    pub start: u16,
    shown_start: u16,
    /// The areas to restore on the two pages (`0x97c64`, `0x98064`): x, y, width / 4, height.
    dirty: [Vec<[u16; 4]>; 2],
    queue: Vec<Queued>,
    /// `palette_now`, `palette_target`, in the 6 bits of the VGA card.
    pub palette: [u8; 768],
    target: [u8; 768],
    dac: [u8; 768],
    /// `0x80d07`: steps of the fade in.
    fade: u8,
    /// `0x984da`: the first colour to send at the next tick.
    pub upload_from: u16,
    /// `menu_picture_pixels` and its palette.
    pub picture: Vec<u8>,
    picture_palette: [[u8; 3]; 256],
    pub sheet: Sheet,
    font: Sheet,
    /// `font_size` (`0x8277b`): 2 is 16 lines high, everything else 8.
    pub font_size: u16,
    /// `menu_tick` (`0x82d26`) and `race_tick` (`0x82cc5`).
    pub menu_tick: u16,
    pub race_tick: u16,

    pub input: InputState,
    /// `controls_p1`, `old_menu_keys`.
    pub keys: u8,
    pub old_keys: u8,
    /// While a text is typed the keyboard belongs to DOS and `key_state` does not change.
    typing: bool,
    typed: VecDeque<(u8, u8)>,
    key_state: [u64; 4],
    /// Keys that were down when `key_state` was cleared. Only the keyboard's own repeat makes them
    /// known again.
    hidden: [u64; 4],
    hidden_ticks: u8,
    /// `0x984ca`, `0x984cc`, the buttons `0x984ce`, `0x984d0`.
    pub mouse_x: u16,
    pub mouse_y: u16,
    pub mouse_left: bool,
    pub mouse_right: bool,
    /// The position the mouse driver keeps, in its 640 × 200 steps.
    driver_x: i32,
    driver_y: i32,
    /// `0x82ce7`, `0x82ce9`: the way since the last step of the menu cursor.
    pub way_x: i16,
    pub way_y: i16,
    /// `0x82ceb`.
    pub way_last_item: u16,

    /// `menu_selection`, `menu_item_count`, `menu_last_item`, `menu_selected`, `cursor_x`, `cursor_y`.
    pub selection: u16,
    pub item_count: u16,
    pub last_item: u16,
    pub selected: bool,
    pub cursor_x: u16,
    pub cursor_y: u16,
    /// `menu_animation` (`0x82abb`), 32 words.
    pub animation: [u16; 32],
    /// `escape_pressed` (`0x82cf7`), `0x82cf5`.
    pub escape_pressed: bool,
    old_escape: bool,
    pub shot: Option<Shot>,
}

/// Ends the frame.
struct Tick(bool);

impl Future for Tick {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
    }
}

/// Waits until the host has answered.
struct Answer(Shared);

impl Future for Answer {
    type Output = Reply;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Reply> {
        match self.0.borrow_mut().reply.take() {
            Some(reply) => Poll::Ready(reply),
            None => Poll::Pending,
        }
    }
}

impl Screen {
    pub fn new(shared: Shared, exe: Vec<u8>) -> Screen {
        Screen {
            shared,
            exe: Exe(exe),
            vram: vec![0; 0x40000],
            page: 0,
            start: 0,
            shown_start: 0,
            dirty: Default::default(),
            queue: Vec::new(),
            palette: [0; 768],
            target: [0; 768],
            dac: [0; 768],
            fade: 16,
            upload_from: 0x100,
            picture: vec![0; WIDTH * HEIGHT],
            picture_palette: [[0; 3]; 256],
            sheet: Sheet::default(),
            font: Sheet::default(),
            font_size: 2,
            menu_tick: 0,
            race_tick: 0,
            input: InputState::default(),
            keys: 0,
            old_keys: 0,
            typing: false,
            typed: VecDeque::new(),
            key_state: [0; 4],
            hidden: [0; 4],
            hidden_ticks: 0,
            mouse_x: 100,
            mouse_y: 100,
            mouse_left: false,
            mouse_right: false,
            driver_x: 0,
            driver_y: 0,
            way_x: 0,
            way_y: 0,
            way_last_item: 0,
            selection: 0,
            item_count: 0,
            last_item: 0,
            selected: false,
            cursor_x: 0,
            cursor_y: 0,
            animation: [0; 32],
            escape_pressed: false,
            old_escape: false,
            shot: None,
        }
    }

    // The host.

    pub async fn ask(&mut self, ask: Ask) -> Reply {
        self.shared.borrow_mut().ask = Some(ask);
        Answer(self.shared.clone()).await
    }

    /// Read a file of the game; empty if it is missing.
    pub async fn read(&mut self, path: String) -> Vec<u8> {
        match self.ask(Ask::Asset(path)).await {
            Reply::Bytes(Some(b)) => b,
            _ => Vec::new(),
        }
    }

    pub fn play_sound(&mut self, id: u8) {
        self.shared.borrow_mut().sounds.push(id);
    }

    /// `stop_sounds` and `play_music`.
    pub fn play_music(&mut self, id: u8) {
        self.shared.borrow_mut().music = Some(id);
    }

    // The timer.

    /// `wait_next_tick` (`0x1056f`) with what `timer_isr` (`0x10a67`) does at a tick.
    pub async fn tick(&mut self) {
        self.show();
        Tick(false).await;
        self.fade_in_step();
        self.shown_start = self.start;
        if self.upload_from < 0x100 {
            let from = self.upload_from as usize * 3;
            self.dac[from..].copy_from_slice(&self.palette[from..]);
            self.upload_from = 0x100;
        }
        self.race_tick = self.race_tick.wrapping_add(1);
        self.take_input();
    }

    /// Hand the visible picture to the host.
    fn show(&mut self) {
        let mut out = self.shared.borrow_mut();
        let (w, h) = self.shot.as_ref().map_or((WIDTH as u16, HEIGHT as u16), |s| (s.width, s.height));
        out.width = w;
        out.height = h;
        match &self.shot {
            Some(s) => out.pixels.clone_from(&s.pixels),
            None => {
                let from = self.shown_start as usize * 4;
                out.pixels.clear();
                out.pixels.extend((0..WIDTH * HEIGHT).map(|i| self.vram[(from + i) & 0x3ffff]));
            }
        }
        for (c, d) in out.palette.iter_mut().zip(self.dac.chunks_exact(3)) {
            c.copy_from_slice(d);
        }
    }

    // mm2_fn 0x1d325  fade_in_step
    fn fade_in_step(&mut self) {
        if self.fade >= 16 {
            return;
        }
        self.fade += 1;
        for (now, &target) in self.palette.iter_mut().zip(&self.target) {
            *now = if (now.wrapping_add(4) as i8) < target as i8 { now.wrapping_add(4) } else { target };
        }
        self.upload_from = 0;
    }

    // mm2_fn 0x1d270  fade_out
    pub async fn fade_out(&mut self) {
        self.draw_menu_sprites();
        for _ in 0..16 {
            self.tick().await;
            self.palette.iter_mut().for_each(|c| *c = c.saturating_sub(4));
            self.upload_from = 0;
        }
    }

    // mm2_fn 0x1d2a4  blank_palette
    pub fn blank_palette(&mut self) {
        self.target = self.palette;
        self.palette = [0; 768];
        self.fade = 0;
    }

    // Keyboard and mouse.

    fn take_input(&mut self) {
        self.input = self.shared.borrow().input;
        let held = self.input.held;
        self.hidden_ticks = self.hidden_ticks.saturating_sub(1);
        for (hidden, held) in self.hidden.iter_mut().zip(held) {
            *hidden = if self.hidden_ticks == 0 { 0 } else { *hidden & held };
        }
        if self.typing {
            self.typed.extend(self.input.typed().iter().map(|k| (k.scancode, k.ascii)));
        } else {
            for i in 0..4 {
                self.key_state[i] = held[i] & !self.hidden[i];
            }
        }
        let m = self.input.mouse;
        self.driver_x = (self.driver_x + m.dx as i32 * 2).clamp(0, 639);
        self.driver_y = (self.driver_y + m.dy as i32).clamp(0, 199);
    }

    // mm2_fn 0x10044  restore_keyboard_isr
    pub fn start_typing(&mut self) {
        self.typing = true;
        self.typed.clear();
    }

    // mm2_fn 0x10054  install_keyboard_isr
    pub fn stop_typing(&mut self) {
        /// Ticks until a held key repeats.
        const REPEAT: u8 = 35;
        self.typing = false;
        self.key_state = [0; 4];
        self.hidden = self.input.held;
        self.hidden_ticks = REPEAT;
    }

    /// The next typed key as scancode and character (`INT 16h`).
    pub fn typed_key(&mut self) -> Option<(u8, u8)> {
        self.typed.pop_front()
    }

    pub fn is_down(&self, scancode: u8) -> bool {
        self.key_state[scancode as usize / 64] >> (scancode % 64) & 1 != 0
    }

    // mm2_fn 0x262d2  read_menu_keys
    pub fn read_menu_keys(&mut self) {
        const KEYS: [(u8, u8); 9] = [
            (0x10, 0x40),
            (0x18, 0x20),
            (0x7c, SELECT),
            (0x1c, SELECT),
            (0x1e, 0x10),
            (0xa8, UP),
            (0xb0, DOWN),
            (0xad, RIGHT),
            (0xab, LEFT),
        ];
        self.keys = if self.input.has_keyboard {
            KEYS.iter().filter(|k| self.is_down(k.0)).fold(0, |bits, k| bits | k.1)
        } else {
            self.input.controls[0].bits
        };
    }

    pub fn keep_keys(&mut self) {
        self.old_keys = self.keys;
    }

    /// Whether this key is down and was not at the last look.
    pub fn is_new(&self, key: u8) -> bool {
        self.keys & key != 0 && self.old_keys & key == 0
    }

    // mm2_fn 0x1be74  begin_escape_check
    pub fn begin_escape_check(&mut self) {
        self.escape_pressed = false;
        self.old_escape = self.is_down(KEY_ESCAPE);
    }

    // mm2_fn 0x1be8a  check_escape
    pub fn check_escape(&mut self) -> bool {
        let down = self.is_down(KEY_ESCAPE);
        if down && !self.old_escape {
            self.escape_pressed = true;
            return true;
        }
        self.old_escape = down;
        false
    }

    // mm2_fn 0x233af  read_mouse
    pub fn read_mouse(&mut self) {
        self.mouse_x = ((self.driver_x >> 1) as u16).clamp(8, 0x130);
        self.mouse_y = (self.driver_y as u16 + 8).clamp(8, 0xd4);
        self.mouse_left = self.input.mouse.left;
        self.mouse_right = self.input.mouse.right && !self.mouse_left;
    }

    // mm2_fn 0x23383  set_mouse_position
    pub fn set_mouse_position(&mut self) {
        self.driver_x = (self.mouse_x as i16 as i32 * 2).clamp(0, 639);
        self.driver_y = (self.mouse_y as i16 as i32 - 8).clamp(0, 199);
    }

    // mm2_fn 0x23365  draw_mouse_pointer
    pub fn draw_mouse_pointer(&mut self) {
        self.queue(self.mouse_x.wrapping_add(0x80), self.mouse_y.wrapping_add(0x80), 0, 0);
    }

    /// Turn the way of the mouse since the last look into arrow keys. `step` pixels make one key;
    /// the four flags tell where the cursor cannot go up, down, left and right.
    fn mouse_to_keys(&mut self, step: i16, blocked: [bool; 4]) {
        let (x, y) = (self.mouse_x, self.mouse_y);
        self.read_mouse();
        self.way_x = self.way_x.wrapping_add(x.wrapping_sub(self.mouse_x) as i16);
        self.way_y = self.way_y.wrapping_add(y.wrapping_sub(self.mouse_y) as i16);
        self.mouse_x = 100;
        self.mouse_y = 100;
        self.set_mouse_position();
        let key = |way: &mut i16, less: (u8, bool), more: (u8, bool)| {
            if way.unsigned_abs() < step as u16 {
                return 0;
            }
            let (key, blocked) = if *way > 0 { less } else { more };
            *way = 0;
            if blocked { 0 } else { key }
        };
        let mut keys = key(&mut self.way_y, (UP, blocked[0]), (DOWN, blocked[1]));
        keys |= key(&mut self.way_x, (LEFT, blocked[2]), (RIGHT, blocked[3]));
        self.keys |= keys;
        self.old_keys &= !keys;
        if self.mouse_left {
            self.keys |= SELECT;
        }
    }

    // mm2_fn 0x2f3fb  menu_mouse_input
    pub fn menu_mouse_input(&mut self) {
        self.mouse_to_keys(0x30, [self.selection == 0, self.selection == self.way_last_item, false, false]);
    }

    // mm2_fn 0x2f517  menu_mouse_input_10
    pub fn menu_mouse_input_10(&mut self) {
        let s = self.selection as i16;
        self.mouse_to_keys(0x60, [s < 5, s >= 5, s == 0 || s == 5, s == 4 || s == 9]);
    }

    // Menus.

    // mm2_fn 0x1ccd7  check_menu_select
    pub fn check_menu_select(&mut self) -> i16 {
        if self.is_new(SELECT) {
            self.play_sound(SOUND_SELECT);
            self.selected = true;
            return 0;
        }
        let mut step = 0;
        for (key, way) in [(UP, -1), (DOWN, 1)] {
            if self.is_new(key) {
                self.play_sound(SOUND_MOVE);
                step = way;
            }
        }
        step
    }

    // mm2_fn 0x1cd44  move_menu_cursor
    /// Returns where the arrow on the right is drawn from: x, y and whether the cursor swings out.
    pub fn move_menu_cursor(&mut self, step: i16, items: u16, shape: u16) -> (u16, u16, bool) {
        self.item_count = items;
        self.last_item = items - 1;
        self.way_last_item = self.last_item;
        if step != 0 {
            self.animation = [0; 32];
        }
        self.selection = self.selection.wrapping_add(step as u16);
        if (self.selection as i16) < 0 {
            self.selection = self.last_item;
        } else if self.selection == self.item_count {
            self.selection = 0;
        }
        let (x, swing) = self.swing();
        let y = self.cursor_y.wrapping_add(self.selection << 4);
        self.queue(x, y, shape, 0);
        (x, y, swing)
    }

    /// The cursor stands one pixel further left every second group of four ticks.
    pub fn swing(&self) -> (u16, bool) {
        let swing = self.menu_tick & 4 != 0;
        (self.cursor_x.wrapping_sub(swing as u16), swing)
    }

    /// The arrow that points at the text from the right, `far` pixels from the cursor (`0x1ceec`).
    pub fn draw_right_arrow(&mut self, (x, y, swing): (u16, u16, bool), far: u16) {
        self.queue(x + far + 2 * swing as u16, y, 0, 1);
    }

    // mm2_fn 0x1d42c  menu_frame
    pub async fn menu_frame(&mut self) {
        self.draw_menu_sprites();
        self.menu_tick = self.menu_tick.wrapping_add(1);
        if self.page == 0 {
            self.start = PAGE_1 as u16;
            self.page = PAGE_1 as u16;
        } else {
            self.start = 0;
            self.page = 0;
        }
        self.tick().await;
        // The page that is not shown now gets its background back (0x1e2f4, 0x1e32c).
        let (page, list) = if self.page != 0 { (PAGE_0, 0) } else { (PAGE_1, 1) };
        for [x, y, w, h] in std::mem::take(&mut self.dirty[list]).into_iter().rev() {
            let at = offset(x, y);
            self.copy_clean(page, at, w as usize, h as usize);
        }
        self.read_menu_keys();
    }

    /// Copy an area from the clean page; `w` counts bytes of four pixels.
    pub fn copy_clean(&mut self, page: usize, at: usize, w: usize, h: usize) {
        for row in 0..h {
            let from = (PAGE_CLEAN + at + row * 80) * 4;
            let to = (page + at + row * 80) * 4;
            if from + w * 4 <= self.vram.len() {
                self.vram.copy_within(from..from + w * 4, to);
            }
        }
    }

    // mm2_fn 0x1cf5f  open_menu_screen
    pub async fn open_menu_screen(&mut self) {
        self.fade_out().await;
        self.shot = None;
        self.vram.fill(0);
        self.page = 0;
        self.start = 0;
        self.dirty = Default::default();
    }

    // mm2_fn 0x2d6c6  restore_all_pages
    pub async fn restore_all_pages(&mut self) {
        self.start = PAGE_CLEAN as u16;
        self.tick().await;
        self.copy_clean(PAGE_0, 0, 80, HEIGHT);
        self.copy_clean(PAGE_1, 0, 80, HEIGHT);
    }

    // Pictures.

    // mm2_fn 0x1d637  load_menu_pcx
    pub async fn load_menu_pcx(&mut self, name: usize) {
        let name = self.exe.name(name);
        self.load_pcx_named(name).await;
    }

    async fn load_pcx_named(&mut self, name: String) {
        let bytes = self.read(name).await;
        if let Ok(p) = pcx::parse(&bytes) {
            let n = p.pixels.len();
            if self.picture.len() < n {
                self.picture.resize(n, 0);
            }
            self.picture[..n].copy_from_slice(&p.pixels);
            self.picture_palette = p.palette;
        }
    }

    // mm2_fn 0x1d7dd  set_picture_palette
    pub fn set_picture_palette(&mut self, first: usize, count: usize) {
        for i in first..first + count {
            for c in 0..3 {
                self.palette[i * 3 + c] = self.picture_palette[i][c] >> 2;
            }
        }
    }

    // mm2_fn 0x1d5fd  copy_menu_picture
    pub fn copy_menu_picture(&mut self, page: usize) {
        for (to, &p) in self.vram[page * 4..(page + PAGE) * 4].iter_mut().zip(&self.picture) {
            if p != 0 {
                *to = p;
            }
        }
    }

    pub fn copy_menu_picture_to_all(&mut self) {
        for page in [PAGE_0, PAGE_1, PAGE_CLEAN] {
            self.copy_menu_picture(page);
        }
    }

    // mm2_fn 0x25c3b  load_menu_background_named
    pub async fn load_background(&mut self, name: usize) {
        self.load_menu_pcx(name).await;
        self.set_picture_palette(0xa0, 0x60);
        for page in [PAGE_0, PAGE_1, PAGE_CLEAN] {
            self.vram[page * 4..(page + PAGE) * 4].copy_from_slice(&self.picture[..PAGE * 4]);
        }
    }

    /// Load a picture with colours 0 to 159 onto all three pages (`0x1d5e5`, `0x1d5fd`).
    pub async fn load_picture(&mut self, name: usize) {
        self.load_menu_pcx(name).await;
        self.set_picture_palette(0, 0xa0);
        self.copy_menu_picture_to_all();
    }

    // Sprites.

    // mm2_fn 0x1ddc8  load_sprite_sheet
    async fn read_sheet(&mut self, table: usize, sheet: &mut Sheet) {
        let name = self.exe.name(self.exe.pointer(table));
        self.load_pcx_named(name).await;
        let mut at = self.exe.pointer(table + 4);
        while self.exe.word(at) != 0xffff {
            let [x, y, w, h] = [0, 2, 4, 6].map(|o| self.exe.word(at + o) as usize * 8);
            sheet.shapes.push((w as u16, h as u16, sheet.pixels.len()));
            for row in y..y + h {
                let from = row * WIDTH + x;
                let line = self.picture.get(from..from + w);
                match line {
                    Some(line) => sheet.pixels.extend_from_slice(line),
                    None => sheet.pixels.resize(sheet.pixels.len() + w, 0),
                }
            }
            at += 8;
        }
    }

    /// Replace the menu sprites by these sheets.
    pub async fn load_sheets(&mut self, tables: &[usize]) {
        let mut sheet = Sheet::default();
        for &table in tables {
            self.read_sheet(table, &mut sheet).await;
        }
        self.sheet = sheet;
    }

    /// `0x61330` is the usual font (`load_menu_font`), `0x61328` the one of the course preview.
    pub async fn load_font(&mut self, table: usize) {
        let mut font = Sheet::default();
        self.read_sheet(table, &mut font).await;
        self.font = font;
    }

    // mm2_fn 0x25b7f  queue_menu_sprite
    pub fn queue(&mut self, x: u16, y: u16, shape: u16, kind: u16) {
        self.queue.push(Queued { shape, x: x.wrapping_sub(0x80), y: y.wrapping_sub(0x80), kind });
    }

    // mm2_fn 0x1d4bc  draw_menu_sprites
    pub fn draw_menu_sprites(&mut self) {
        for q in std::mem::take(&mut self.queue).into_iter().rev() {
            let Some(&(w, h, from)) = self.sheet.shapes.get(q.shape as usize) else { continue };
            let page = if self.page == 0 { PAGE_1 } else { PAGE_0 };
            let (wu, hu) = (w as usize, h as usize);
            let pixels = &self.sheet.pixels[from..from + wu * hu];
            match q.kind {
                0..=3 => {
                    let pixels = turned(pixels, wu, hu, q.kind);
                    self.add_dirty(page, q.x, q.y, w, h);
                    self.blit(page, q.x, q.y, wu, &pixels, true);
                }
                4 => {
                    let pixels = pixels.to_vec();
                    self.blit(page, q.x, q.y, wu, &pixels, true);
                }
                5 => {
                    if let Some((x, wide, pixels)) = clipped(pixels, wu, q.x) {
                        self.add_dirty(page, x, q.y, wide as u16, h);
                        self.blit(page, x, q.y, wide, &pixels, true);
                    }
                }
                _ => {
                    let pixels = pixels.to_vec();
                    self.blit(page, q.x, q.y, wu, &pixels, false);
                }
            }
        }
    }

    // mm2_fn 0x1e25f  add_dirty_area_0
    // mm2_fn 0x1e2aa  add_dirty_area_1
    fn add_dirty(&mut self, page: usize, x: u16, y: u16, w: u16, h: u16) {
        self.dirty[(page != PAGE_0) as usize].push([x, y, w / 4 + 1, h]);
    }

    /// Draw pixels at a place of a page, colour 0 only if `skip_0` is off. Lines that leave the
    /// picture go on in the next one, as in video memory.
    pub fn blit(&mut self, page: usize, x: u16, y: u16, w: usize, pixels: &[u8], skip_0: bool) {
        let at = (page + offset(x, y)) * 4 + (x & 3) as usize;
        for (row, line) in pixels.chunks_exact(w).enumerate() {
            for (i, &p) in line.iter().enumerate() {
                if p != 0 || !skip_0 {
                    if let Some(to) = self.vram.get_mut(at + row * WIDTH + i) {
                        *to = p;
                    }
                }
            }
        }
    }

    // Texts.

    /// The page the text routines draw to.
    fn text_page(&self) -> usize {
        match self.page {
            0 => PAGE_1,
            1 => PAGE_CLEAN,
            _ => PAGE_0,
        }
    }

    // mm2_fn 0x1e604  draw_encoded_text
    fn draw_encoded(&mut self, place: [u8; 2], codes: &[u8], brighter: u8) {
        let mut line = (place[0] & 0xf) << 2;
        line += place[1] >> 6;
        let at = (line as usize) * 8 * 80 + (place[1] & 0x3f) as usize * 2;
        let page = self.text_page();
        let height = if self.font_size == 2 { 16 } else { 8 };
        self.copy_clean(page, at, codes.len() * 2, height);
        for (i, &code) in codes.iter().enumerate() {
            if code == 0xff {
                continue;
            }
            let Some(&(_, _, from)) = self.font.shapes.get(code as usize) else { continue };
            for row in 0..height {
                for col in 0..8 {
                    let p = self.font.pixels.get(from + row * 8 + col).copied().unwrap_or(0);
                    if p != 0 {
                        self.vram[(page + at + i * 2 + row * 80) * 4 + col] = p + brighter;
                    }
                }
            }
        }
    }

    // mm2_fn 0x1e4ae  encode_text
    fn encode(&self, text: &[u8]) -> Vec<u8> {
        let large = self.font_size == 2;
        let (letters, digits, signs) = if large { (0x29, 0x43, 0x4d) } else { (0, 0x1a, 0x24) };
        text.iter()
            .map(|&c| match c {
                b' ' => 0xff,
                b'[' if !large => 0x52,
                b']' if !large => 0x53,
                b';' if !large => 0x54,
                b'@' if !large => 0x55,
                b'0'..=b'9' => c - b'0' + digits,
                b'A'..=0x7f => c - b'A' + letters,
                b'.' => signs,
                b'-' if large => signs + 1,
                0x16 if !large => signs + 1,
                b':' => signs + 2,
                b'!' => signs + 3,
                _ => signs + 4,
            })
            .collect()
    }

    /// Draw a text that starts with its place and length.
    pub fn draw(&mut self, text: &[u8]) {
        let codes = self.encode(&text[4..4 + text[3] as usize]);
        self.draw_encoded([text[0], text[1]], &codes, 0);
    }

    // mm2_fn 0x1e46e  draw_text
    pub fn draw_text(&mut self, address: usize) {
        let text = self.exe.text(address);
        self.draw(&text);
    }

    // mm2_fn 0x26bb8  draw_text_highlighted
    pub fn draw_highlighted(&mut self, text: &[u8]) {
        let codes = self.encode(&text[4..4 + text[3] as usize]);
        self.draw_encoded([text[0], text[1]], &codes, 0x10);
    }

    // mm2_fn 0x1e47e  clear_text
    pub fn clear_text(&mut self, high: u8, low: u8, len: u8) {
        self.draw_encoded([high, low], &vec![0xff; len as usize], 0);
    }

    // mm2_fn 0x1e442  draw_text_at
    /// A text that blinks. While it is off, the place given here is cleared.
    pub fn draw_text_at(&mut self, address: usize, high: u8, low: u8) {
        self.font_size = 2;
        if self.menu_tick & 0x1f < 0x14 {
            self.draw_text(address);
        } else {
            let len = self.exe.byte(address + 3);
            self.clear_text(high, low, len);
        }
    }

    /// Run a drawing routine once for each of the two shown pages.
    pub fn on_both_pages(&mut self, mut draw: impl FnMut(&mut Screen)) {
        let page = self.page;
        self.page = 0;
        draw(self);
        self.page = 2;
        draw(self);
        self.page = page;
    }
}

/// Distance of a pixel's address from the start of its page.
pub fn offset(x: u16, y: u16) -> usize {
    y.wrapping_mul(80) as usize + (x >> 2) as usize
}

// mm2_fn 0x2590d  draw_sprite_clipped_x
/// Cut a shape at the left and right border. The rest is filled up to a multiple of four, on the
/// side of the border.
fn clipped(pixels: &[u8], w: usize, x: u16) -> Option<(u16, usize, Vec<u8>)> {
    let left = (x as i16).min(0).unsigned_abs() as usize;
    if left >= w || (x as i16 >= WIDTH as i16) {
        return None;
    }
    let at = (x as i16).max(0) as usize;
    let wide = if left > 0 { w - left } else { w.min(WIDTH - at) };
    let full = wide.div_ceil(4) * 4;
    let fill = vec![0; full - wide];
    let at_right = left == 0 && at + w >= WIDTH;
    let mut out = Vec::new();
    for line in pixels.chunks_exact(w) {
        if at_right {
            out.extend_from_slice(&fill);
        }
        out.extend_from_slice(&line[left..left + wide]);
        if !at_right {
            out.extend_from_slice(&fill);
        }
    }
    let at = if at_right { WIDTH - full } else { at };
    Some((at as u16, full, out))
}
