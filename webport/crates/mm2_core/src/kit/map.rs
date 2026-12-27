//! COURSE LAYOUT: choosing a block, putting blocks on the map, and the check of the road.

use super::course::*;
use super::menus::{BACKGROUND, FONT};
use super::screen::*;
use super::{Ask, Kit, Reply, Settings};
use crate::sim::camera::{step_camera_at, Camera, CameraMap, CameraTick};
use crate::sim::car::{CarState, Cars};

const PICKER_PICTURE: usize = 0x64f54;
/// Where the small pictures of the blocks go in the picker's picture (`0x64f84`).
const PICKER_PLACES: usize = 0x64f84;
/// Pixels of a square on the map.
const SQUARE: usize = 32;
const MAP_SIZE: i16 = (SIDE * SQUARE) as i16;
/// The map editor's sprites: a frame around a square and the sign in the corner.
const MAP_SPRITES: usize = 0x65074;

/// The answer of the block picker.
enum Picked {
    Block,
    Cancel,
    Done,
}

/// The right mouse button and Space, which switch between picker and map.
#[derive(Clone, Copy)]
struct Switches {
    button: bool,
    space: bool,
}

/// A small picture with its colour 0 left out.
struct Stamp {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

impl Kit {
    fn switches(&self) -> Switches {
        Switches { button: self.mouse_right, space: self.is_down(KEY_SPACE) }
    }

    fn switched(&self, old: Switches) -> bool {
        let now = self.switches();
        (now.button && !old.button) || (now.space && !old.space)
    }

    // mm2_fn 0x2d619  editor_course_layout
    /// `at_fault`: start on the map, at the place where the check of the road stopped (`0x81683`).
    pub(super) async fn course_layout(&mut self, at_fault: bool) {
        if !at_fault {
            (self.view_x, self.view_y) = (0, 0);
            (self.map_x, self.map_y) = (0x20, 0x20);
        }
        let mut skip_picker = at_fault;
        let before = self.header[SQUARES..SQUARES + SIDE * SIDE].to_vec();
        loop {
            match self.pick_block(&mut skip_picker).await {
                Picked::Block => self.edit_map().await,
                Picked::Cancel => {
                    self.header[SQUARES..SQUARES + SIDE * SIDE].copy_from_slice(&before);
                    return;
                }
                Picked::Done => return,
            }
        }
    }

    /// The blocks at a third of their size, as they look on the track.
    fn small_blocks(&self) -> Vec<[u8; SQUARE * SQUARE]> {
        (0..30)
            .map(|block| {
                let place = self.block_place(block);
                std::array::from_fn(|i| self.block_pixel(place, i % SQUARE * 3, i / SQUARE * 3))
            })
            .collect()
    }

    // mm2_fn 0x2c9a0  editor_pick_block
    async fn pick_block(&mut self, skip: &mut bool) -> Picked {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&[super::graphics::BLOCK_SHEET]).await;
        self.load_background(BACKGROUND).await;
        self.load_menu_pcx(PICKER_PICTURE).await;
        self.set_picture_palette(0, 0xa0);
        for (block, pixels) in self.small_blocks().iter().enumerate() {
            let at = self.exe.pointer(PICKER_PLACES + block * 4) - 0x8303a;
            for (row, line) in pixels.chunks_exact(SQUARE).enumerate() {
                self.screen.picture[at + row * WIDTH..][..SQUARE].copy_from_slice(line);
            }
        }
        self.copy_menu_picture_to_all();
        self.keep_keys();
        self.selected = false;
        self.selection = 0;
        if self.brush >= 30 {
            self.brush = 0;
        }
        self.blank_palette();
        let mut old = self.switches();
        if std::mem::take(skip) {
            return Picked::Block;
        }
        loop {
            self.menu_frame().await;
            self.read_mouse();
            if self.mouse_left {
                self.keys |= SELECT;
            }
            self.cursor_x = self.mouse_x + 2;
            self.cursor_y = self.mouse_y + 2;
            // mm2_fn 0x2cd88  move_picker_pointer
            self.move_pointer(2);
            let (column, row) = (self.brush % 6, self.brush / 6);
            self.queue(0xac + column * 40, 0x9c + row * 40, 0x14, 0);
            self.draw_text_at(0x64f6c, 0xc0, 0x4b);
            if self.keys & SELECT != 0 {
                let (x, y) = (self.cursor_x, self.cursor_y);
                if y > 0x78 && y < 0x80 {
                    if (8..=0x20).contains(&x) {
                        return Picked::Cancel;
                    }
                    if (0x120..=0x138).contains(&x) {
                        return Picked::Done;
                    }
                }
                // Blocks of 32 pixels, 8 apart.
                let cell = |v: u16, first: u16, count: u16| {
                    let v = v.checked_sub(first)?;
                    (v % 40 < 32 && v / 40 < count).then_some(v / 40)
                };
                if let (Some(column), Some(row)) = (cell(x, 0x2d, 6), cell(y, 0x1d, 5)) {
                    self.brush = row * 6 + column;
                }
            }
            self.keep_keys();
            if self.switched(old) {
                return Picked::Block;
            }
            old = self.switches();
        }
    }

    /// The square under the pointer of the map (`0x2d5da`).
    fn square(&self) -> usize {
        SQUARES + (self.map_x >> 5) as usize * SIDE + (self.map_y >> 5) as usize
    }

    // mm2_fn 0x2ce0d  editor_map_loop
    async fn edit_map(&mut self) {
        self.fade_out().await;
        let settings = match self.ask(Ask::Settings).await {
            Reply::Settings(s) => s,
            _ => Settings { width: 320, height: 240, one_player_keys: 0 },
        };
        let (w, h) = (settings.width, settings.height);
        let blocks = self.small_blocks();
        let sprites = self.load_map_sprites().await;
        self.set_track_palette();
        self.shot = Some(Shot { width: w, height: h, pixels: vec![0; w as usize * h as usize] });
        (self.way_x, self.way_y) = (0, 0);
        (self.mouse_x, self.mouse_y) = (100, 100);
        self.set_mouse_position();
        self.blank_palette();
        // The square under the pointer shows the chosen block; this is what it had before.
        let mut under = self.header[self.square()];
        let mut old = self.switches();
        loop {
            let (view_x, view_y) = (self.view_x, self.view_y);
            let squares = self.header[SQUARES..SQUARES + SIDE * SIDE].to_vec();
            self.tick().await;
            if self.switched(old) {
                break;
            }
            old = self.switches();
            self.read_menu_keys();
            self.map_tick(&mut under, (w as i16, h as i16));
            let mut pixels = draw_map(&blocks, &squares, (view_x, view_y), (w as usize, h as usize));
            let frame = ((self.map_x & !31) - view_x, (self.map_y & !31) - view_y);
            let corner = (w as i16 - 0x27, h as i16 - 0x1f);
            for (at, sprite) in [frame, corner].into_iter().zip(&sprites).rev() {
                draw_stamp(&mut pixels, (w as usize, h as usize), at, sprite);
            }
            if let Some(shot) = &mut self.shot {
                shot.pixels = pixels;
            }
            self.shared.borrow_mut().shown_camera = Some((view_x as u32, view_y as u32));
        }
        let at = self.square();
        self.header[at] = under;
    }

    // mm2_fn 0x2d503  load_map_sprites
    async fn load_map_sprites(&mut self) -> Vec<Stamp> {
        let name = self.exe.pointer(MAP_SPRITES);
        let Some(picture) = self.read_picture(name).await else { return Vec::new() };
        let mut at = self.exe.pointer(MAP_SPRITES + 4);
        let mut out = Vec::new();
        while self.exe.word(at) != 0xffff {
            let [x, y, w, h] = [2, 4, 6, 8].map(|o| self.exe.word(at + o) as usize * 8);
            let pixels = (0..w * h)
                .map(|i| picture.pixels.get((y + i / w) * WIDTH + x + i % w).copied().unwrap_or(0))
                .collect();
            out.push(Stamp { w, h, pixels });
            at += 10;
        }
        out
    }

    // mm2_fn 0x12759  set_palette_from_rgb
    fn set_track_palette(&mut self) {
        for (i, colour) in self.block_palette.iter().enumerate() {
            for (c, &value) in colour.iter().enumerate() {
                self.screen.palette[i * 3 + c] = if i == 0 { 0 } else { value >> 2 };
            }
        }
    }

    // mm2_fn 0x2cfaa  editor_map_tick
    fn map_tick(&mut self, under: &mut u8, (w, h): (i16, i16)) {
        self.cursor_x = self.mouse_x;
        self.cursor_y = self.mouse_y;
        self.read_mouse();
        if self.mouse_left {
            self.keys |= SELECT;
        }
        let at = self.square();
        self.header[at] = *under;
        let map = CameraMap { map_width: MAP_SIZE, map_height: MAP_SIZE, view_width: w, view_height: h, ..Default::default() };
        // The camera follows the first car, which stands for the pointer.
        let mut cars: Cars = [CarState::default(); 4];
        (cars[0].x, cars[0].y) = (self.map_x, self.map_y);
        let tick = CameraTick {
            followed: [true, false, false, false],
            num_players: 0,
            round_over: false,
            winner: 0,
            pocket_busy: false,
            pocket_direct: false,
            scratch: 0,
        };
        let mut camera = Camera { x: self.view_x, y: self.view_y, ..Default::default() };
        step_camera_at(&mut camera, &map, &cars, &tick, 0x20);
        (self.view_x, self.view_y) = (camera.x, camera.y);

        // At most 31 pixels a frame.
        let way = |old: u16, new: u16| {
            let d = old.wrapping_sub(new) as i16;
            if d < 0 { if d as u16 > 0xffe0 { d } else { -31 } } else { d.min(31) }
        };
        self.map_x -= way(self.cursor_x, self.mouse_x);
        self.map_y -= way(self.cursor_y, self.mouse_y);
        if self.keys & RIGHT != 0 && self.map_x <= 0x2e0 {
            self.map_x += 4;
        }
        if self.keys & LEFT != 0 && self.map_x != 0x20 {
            self.map_x -= 4;
        }
        if self.keys & DOWN != 0 && self.map_y <= 0x2e0 {
            self.map_y += 4;
        }
        if self.keys & UP != 0 && self.map_y != 0x20 {
            self.map_y -= 4;
        }
        self.map_x = self.map_x.clamp(0x20, 0x2e0);
        self.map_y = self.map_y.clamp(0x20, 0x2e0);
        // The mouse stays where it was; only its way counts.
        self.mouse_x = self.cursor_x;
        self.mouse_y = self.cursor_y;
        self.set_mouse_position();

        if self.keys & SELECT != 0 {
            if self.brush == 0 {
                // There is only one start: the old one becomes empty ground.
                for square in &mut self.header[SQUARES..SQUARES + SIDE * SIDE] {
                    if *square == 0 {
                        *square = 5;
                    }
                }
            }
            let at = self.square();
            self.header[at] = self.brush as u8;
        }
        let at = self.square();
        *under = self.header[at];
        self.header[at] = self.brush as u8;
    }

    // The check of the road.

    // mm2_fn 0x2d700  editor_test_course
    pub(super) async fn test_course(&mut self) {
        let has_car = self.header[CARS..CARS + CAR_BYTES].iter().any(|&b| b != 0);
        self.length = 0xffff;
        if !has_car {
            self.show_check_result(6).await;
            return;
        }
        let walk = walk_route(&self.header);
        if let Route::Loop(n) = walk.route {
            self.length = n;
        }
        let Some(fault) = walk.fault() else {
            if walk.route != Route::NoStart {
                self.test_drive().await;
                return;
            }
            self.show_check_result(0).await;
            self.brush = 0;
            // AX is 0 here, so the editor starts at the top left.
            self.course_layout(false).await;
            return;
        };
        self.brush = walk.block as u16;
        (self.map_x, self.map_y) = fault.cursor;
        (self.view_x, self.view_y) = fault.view;
        self.show_check_result(fault.message).await;
        self.course_layout(true).await;
    }

    // mm2_fn 0x2da99  show_check_result
    pub(super) async fn show_check_result(&mut self, message: u16) {
        self.open_check_screen().await;
        self.draw_check_message(message);
        self.page = 2;
        self.draw_check_message(message);
        self.page = 0;
        self.cursor_x = 0xb6;
        self.cursor_y = 0xfe;
        self.selected = false;
        self.selection = 0;
        self.blank_palette();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input();
            if message != 3 && message != 6 {
                self.draw_text_at(0x65098, 0xc3, 9);
                self.draw_text_at(0x6510c, 0xc5, 0x87);
            }
            if self.keys & SELECT != 0 {
                return;
            }
        }
    }

    // mm2_fn 0x2db76  draw_check_message
    fn draw_check_message(&mut self, message: u16) {
        self.font_size = 2;
        let (texts, length): (&[usize], _) = match message {
            0 => (&[0x650b2], None),
            1 => (&[0x650c4], None),
            2 => (&[0x650db, 0x650ee], None),
            3 => (&[0x65129], Some(0x65145)),
            4 => (&[0x65156, 0x6516c], Some(0x6519e)),
            5 => (&[0x6518a, 0x651af], Some(0x6519e)),
            _ => (&[0x651ce], None),
        };
        for &t in texts {
            self.draw_text(t);
        }
        if let Some(text) = length {
            let mut text = self.exe.text(text);
            let n = self.length;
            for (at, digit) in [n / 100, n / 10 % 10, n % 10].into_iter().enumerate() {
                text[14 + at] = b'0' + digit as u8;
            }
            self.draw(&text);
        }
    }
}

/// `draw_background` for the map: every square is one tile. Outside the map nothing is drawn.
fn draw_map(
    blocks: &[[u8; SQUARE * SQUARE]],
    squares: &[u8],
    (view_x, view_y): (i16, i16),
    (w, h): (usize, usize),
) -> Vec<u8> {
    let mut out = vec![0; w * h];
    for y in 0..h {
        let my = view_y as usize + y;
        for x in 0..w {
            let mx = view_x as usize + x;
            let square = squares.get(mx / SQUARE * SIDE + my / SQUARE).filter(|_| my < SIDE * SQUARE);
            if let Some(block) = square.and_then(|&s| blocks.get(s as usize)) {
                out[y * w + x] = block[my % SQUARE * SQUARE + mx % SQUARE];
            }
        }
    }
    out
}

fn draw_stamp(out: &mut [u8], (w, h): (usize, usize), (x, y): (i16, i16), stamp: &Stamp) {
    for row in 0..stamp.h {
        for col in 0..stamp.w {
            let (px, py) = (x as i32 + col as i32, y as i32 + row as i32);
            let pixel = stamp.pixels[row * stamp.w + col];
            if pixel != 0 && (0..w as i32).contains(&px) && (0..h as i32).contains(&py) {
                out[py as usize * w + px as usize] = pixel;
            }
        }
    }
}
