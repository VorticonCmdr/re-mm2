//! COURSE GRAPHICS: the menu, the choice of road surface and floor, and drawing the blocks.

use super::course::*;
use super::menus::{BACKGROUND, FONT};
use super::screen::*;
use super::Kit;

const CHOOSER_SHEET: usize = 0x64ce8;
pub(super) const BLOCK_SHEET: usize = 0x64e54;
/// Where each of the 30 blocks is in the picture (`0x64ddc`), counted from `[0x7f674]`.
const BLOCK_PLACES: usize = 0x64ddc;
const PICTURE_START: usize = 0x314;
/// Pixels of a block's side.
const BLOCK_SIDE: usize = 96;
/// The brushes are shapes 1 to 8 of the sheet, 16 × 16 for the large view and 8 × 8 for the block.
const LARGE_BRUSHES: usize = 0x100;
const SMALL_BRUSHES: usize = 0x900;
/// The start, drawn with the floor instead of the road (`0x2c5d9`).
const FLOOR_BLOCK: usize = 6;

/// The editor for one block (`0x2b8d0`).
struct Painter {
    /// `0x80d25`, `0x80d23` (0 clears), `0x80d21`, `0x80d1f` (1 is the fill tool).
    block: usize,
    colour: u16,
    brush: u16,
    fill: bool,
    /// The blocks as the game has them, and the notes drawn over the large view.
    original: Vec<u8>,
    notes: Vec<u8>,
    undo: Vec<u8>,
}

impl Kit {
    // mm2_fn 0x27140  editor_course_graphics
    pub(super) async fn course_graphics(&mut self) {
        loop {
            self.open_editor_screen().await;
            for page in [2, 0] {
                self.page = page;
                for t in [0x62684, 0x62696, 0x626a7, 0x626b7] {
                    self.draw_text(t);
                }
            }
            self.begin_menu(0xbe, 0x106);
            self.blank_palette();
            loop {
                self.menu_frame().await;
                self.menu_mouse_input();
                if self.selected {
                    break;
                }
                let step = self.check_menu_select();
                let at = self.move_menu_cursor(step, 4, 0);
                // mm2_fn 0x27266  draw_graphics_menu_arrow
                let far = [0x83, 0x7b, 0x73, 0x33][self.selection as usize];
                self.draw_right_arrow(at, far);
                self.draw_text_at(0x62216, 0xc3, 9);
                self.keep_keys();
            }
            match self.selection {
                0 => self.choose_pattern(false).await,
                1 => self.redraw_blocks().await,
                2 => self.choose_pattern(true).await,
                _ => return,
            }
        }
    }

    // mm2_fn 0x272b7  editor_choose_pattern
    async fn choose_pattern(&mut self, floor: bool) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_background(BACKGROUND).await;
        self.load_sheets(&[CHOOSER_SHEET]).await;
        self.load_picture(if floor { 0x60c32 } else { 0x60c1e }).await;
        self.begin_menu(0xb6, 0xfc);
        self.blank_palette();
        loop {
            self.menu_frame().await;
            self.menu_mouse_input_10();
            self.choose_car_input();
            if floor {
                self.draw_text_at(0x64415, 0xc2, 0xc9);
            } else {
                self.draw_text_at(0x643fc, 0xc2, 0xca);
            }
            if self.selected {
                break;
            }
            self.keep_keys();
        }
        let choice = self.selection as usize;
        self.header[if floor { FLOOR_COLOURS } else { SURFACE_COLOURS }] = choice as u8;
        // The table points into the picture that was just shown (`0x8303a`).
        let from = self.exe.pointer(0x64f2c + choice * 4) - 0x8303a;
        let to = if floor { FLOOR } else { 0 };
        for row in 0..32 {
            let line = &self.screen.picture[from + row * WIDTH..][..32];
            self.block[to + row * BLOCK_WIDTH..][..32].copy_from_slice(line);
        }
    }

    pub(super) fn block_place(&self, block: usize) -> usize {
        self.exe.dword(BLOCK_PLACES + block * 4) as usize - PICTURE_START
    }

    /// A pixel of a block as it looks on the track: colours from `0xfc` show the road surface,
    /// 0 the floor.
    pub(super) fn block_pixel(&self, place: usize, x: usize, y: usize) -> u8 {
        let pattern = (y & 31) * BLOCK_WIDTH + (x & 31);
        match self.block[place + y * BLOCK_WIDTH + x] {
            0xfc.. => self.block[pattern],
            0 => self.block[FLOOR + pattern],
            p => p,
        }
    }

    // mm2_fn 0x2b8d0  editor_redraw_blocks
    async fn redraw_blocks(&mut self) {
        self.open_menu_screen().await;
        self.load_font(FONT).await;
        self.load_sheets(&[BLOCK_SHEET]).await;
        self.load_background(BACKGROUND).await;
        self.load_picture(0x64d88).await;
        // Both files set the track's palette (`decode_pcx` with AX = 1).
        let mut pictures = [Vec::new(), Vec::new()];
        for (name, picture) in [0x64d9d, 0x64dc5].into_iter().zip(&mut pictures) {
            if let Some(p) = self.read_picture(name).await {
                *picture = p.pixels;
                self.block_palette = p.palette;
            }
            picture.resize(BLOCK_BYTES, 0);
        }
        let [original, notes] = pictures;
        let mut p = Painter { block: 0, colour: 1, brush: 0, fill: false, original, notes, undo: Vec::new() };
        self.begin_menu(0x64, 0x64);
        self.blank_palette();
        self.draw_block(&p);
        self.save_undo(&mut p);
        loop {
            self.menu_frame().await;
            self.read_mouse();
            if self.mouse_left {
                self.keys |= SELECT;
            }
            self.cursor_x = self.mouse_x + 2;
            self.cursor_y = self.mouse_y + 2;
            self.paint_block(&mut p);
            self.move_block_pointer(&p);
            if self.keys & SELECT != 0 && self.block_buttons(&mut p) {
                return;
            }
            self.keep_keys();
        }
    }

    /// The buttons of the block editor (`0x2b9f7`). True for the one that leaves it.
    fn block_buttons(&mut self, p: &mut Painter) -> bool {
        let (x, y) = (self.cursor_x, self.cursor_y);
        let within = |x0: u16, x1: u16, y0: u16, y1: u16| (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
        if within(0xd6, 0x115, 0x7b, 0xba) {
            p.colour = ((x - 0xd6) & 0x38) + ((y - 0x7b) >> 3);
            if p.colour != 0 {
                let colour = p.colour as u8;
                for b in &mut self.sheet.pixels[LARGE_BRUSHES..LARGE_BRUSHES + 0xa00] {
                    if *b != 0 {
                        *b = colour;
                    }
                }
            }
        }
        if within(0x11c, 0x124, 0x7b, 0xba) {
            p.brush = (y - 0x7b) >> 3;
        }
        if within(0x128, 0x130, 0x7b, 0xa1) {
            p.fill = y > 0x8d;
            if p.fill {
                p.brush = 0;
            }
        }
        if self.old_keys & SELECT != 0 {
            return false;
        }
        if within(0xf4, 0x114, 0xc8, 0xd0) {
            return true;
        }
        if within(0x128, 0x130, 0xa5, 0xb8) {
            self.swap_undo(p);
            self.draw_block(p);
        }
        if within(0x105, 0x128, 0xbd, 0xc5) {
            self.save_undo(p);
            let place = self.block_place(p.block);
            for row in 0..BLOCK_SIDE {
                let at = place + row * BLOCK_WIDTH;
                self.block[at..at + BLOCK_SIDE].copy_from_slice(&p.original[at..at + BLOCK_SIDE]);
            }
            self.draw_block(p);
        } else if within(0xdf, 0xee, 0xbd, 0xc5) {
            p.block = if p.block == 0 { 0x1d } else { p.block - 1 };
            self.draw_block(p);
            self.save_undo(p);
        } else if within(0xef, 0xfe, 0xbd, 0xc5) {
            p.block = if p.block == 0x1d { 0 } else { p.block + 1 };
            self.draw_block(p);
            self.save_undo(p);
        }
        false
    }

    // mm2_fn 0x2bc75  move_block_pointer
    fn move_block_pointer(&mut self, p: &Painter) {
        self.move_pointer(1);
        self.queue(0x154 + (p.colour & 0x38), 0xf8 + ((p.colour & 7) << 3), 0x11, 0);
        self.queue(0x199, 0xf7 + (p.brush << 3), 0x12, 0);
        self.queue(0x1a7, 0xf8 + p.fill as u16 * 20, 0x13, 0);
    }

    /// The arrow keys move the pointer like the mouse, `by` pixels per frame.
    pub(super) fn move_pointer(&mut self, by: u16) {
        for (key, dx, dy) in [(LEFT, 0u16.wrapping_sub(by), 0), (RIGHT, by, 0), (UP, 0, 0u16.wrapping_sub(by)), (DOWN, 0, by)] {
            if self.keys & key != 0 {
                self.mouse_x = self.mouse_x.wrapping_add(dx);
                self.mouse_y = self.mouse_y.wrapping_add(dy);
            }
        }
        self.set_mouse_position();
        self.draw_mouse_pointer();
    }

    // mm2_fn 0x2bd46  draw_block_all_pages
    /// The block at its size, and twice as large with a grid of notes: of each 2 × 2 pixels the one
    /// at the top right shows the note, if there is one.
    fn draw_block(&mut self, p: &Painter) {
        let place = self.block_place(p.block);
        let mut small = Vec::with_capacity(BLOCK_SIDE * BLOCK_SIDE);
        let mut large = vec![0; 4 * BLOCK_SIDE * BLOCK_SIDE];
        for y in 0..BLOCK_SIDE {
            for x in 0..BLOCK_SIDE {
                let pixel = self.block_pixel(place, x, y);
                small.push(pixel);
                let at = (y * 2 * BLOCK_SIDE + x) * 2;
                let note = p.notes[place + y * BLOCK_WIDTH + x];
                large[at] = pixel;
                large[at + 1] = if note != 0 { note } else { pixel };
                large[at + 2 * BLOCK_SIDE] = pixel;
                large[at + 2 * BLOCK_SIDE + 1] = pixel;
            }
        }
        for page in [PAGE_0, PAGE_1, PAGE_CLEAN] {
            self.blit(page, 0xd2, 0x10, BLOCK_SIDE, &small, false);
        }
        for page in [PAGE_0, PAGE_1, PAGE_CLEAN] {
            self.blit(page, 8, 0x10, 2 * BLOCK_SIDE, &large, false);
        }
    }

    // mm2_fn 0x2c0ff  paint_block
    fn paint_block(&mut self, p: &mut Painter) {
        let size = self.exe.word(0x64f06 + p.brush as usize * 2);
        let x = (self.cursor_x & !1) + 0x70 + size;
        let y = (self.cursor_y & !1) + 0x70 + size;
        if x <= 0x86 || x >= 0x13a + size || y <= 0x8e || y >= 0x142 + size {
            return;
        }
        self.queue(x, y, p.brush + 1, 0);
        self.make_clear_brush(p, x, y);
        if self.keys & SELECT == 0 {
            return;
        }
        let new = self.old_keys & SELECT == 0;
        let (x, y) = (x - 0x80, y - 0x80);
        if !p.fill {
            if new {
                self.save_undo(p);
            }
            self.paint_brush(p, p.brush + 1, x, y);
        } else if new {
            self.save_undo(p);
            p.brush = 0;
            self.fill_block(p, x, y);
        }
    }

    /// The fill tool (`0x2c1d6`). It keeps a list of places with the directions still open: 8 up,
    /// 4 down, 2 right, 1 left.
    fn fill_block(&mut self, p: &Painter, x: u16, y: u16) {
        let place = self.block_place(p.block);
        let old = self.read_block(place, x, y);
        let mut open = vec![(x, y, 0xfu8)];
        while let Some((x, y, ways)) = open.pop() {
            self.make_clear_brush(p, x + 0x80, y + 0x80);
            // 0x2c39d: painting always uses the smallest brush.
            if !self.can_fill(p, place, old, x, y) {
                continue;
            }
            self.paint_brush(p, 1, x, y);
            for (way, dx, dy, rest) in [(8, 0, -2, 0xb), (4, 0, 2, 7), (2, 2, 0, 0xe), (1, -2, 0, 0xd)] {
                let (x, y) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                if ways & way != 0 && self.can_fill(p, place, old, x, y) {
                    open.push((x, y, rest));
                }
            }
        }
    }

    // mm2_fn 0x2c445  fill_read_colour
    fn read_block(&self, place: usize, x: u16, y: u16) -> u8 {
        self.block[place + ((y >> 1) as usize - 8) * BLOCK_WIDTH + (x >> 1) as usize - 4]
    }

    // mm2_fn 0x2c3ae  fill_test_pixel
    fn can_fill(&self, p: &Painter, place: usize, old: u8, x: u16, y: u16) -> bool {
        if y <= 0xe || y > 0xce || x <= 6 || x > 0xc6 {
            return false;
        }
        let pixel = self.read_block(place, x, y);
        pixel == old && if p.colour == 0 { pixel != 0 && pixel < 0xfc } else { pixel != p.colour as u8 }
    }

    // mm2_fn 0x2c482  paint_brush
    /// Draw with a brush on all pages and into the block.
    fn paint_brush(&mut self, p: &Painter, shape: u16, x: u16, y: u16) {
        self.draw_brush(shape, x, y);
        let (x, y) = ((x >> 1) + 0xce, (y >> 1) + 8);
        self.draw_brush(shape + 8, x, y);
        let Some(&(w, _, from)) = self.sheet.shapes.get(shape as usize + 8) else { return };
        let w = w as usize;
        let to = self.block_place(p.block) as isize
            + (y as isize - 0x10) * BLOCK_WIDTH as isize
            + (x as isize - 0xd2);
        // A cleared pixel shows the road; in the start block it shows the floor.
        let clear = if p.block == FLOOR_BLOCK { 0 } else { 0xff };
        for i in 0..w * w {
            let brush = self.screen.sheet.pixels[from + i];
            let at = to + (i / w * BLOCK_WIDTH + i % w) as isize;
            if brush != 0 {
                if let Some(pixel) = self.block.get_mut(at as usize) {
                    *pixel = if p.colour == 0 { clear } else { brush };
                }
            }
        }
    }

    // mm2_fn 0x2c5ab  make_clear_brush
    /// While the tool clears, the brushes carry the pattern that will show at this place.
    fn make_clear_brush(&mut self, p: &Painter, x: u16, y: u16) {
        if p.colour != 0 {
            return;
        }
        let pattern = if p.block == FLOOR_BLOCK { FLOOR } else { 0 };
        let x = ((x.wrapping_sub(0x80) >> 1).wrapping_sub(4) & 31) as usize;
        let y = ((y.wrapping_sub(0x80) >> 1).wrapping_sub(8) & 31) as usize;
        let brush = p.brush as usize;
        let sheet = &mut self.screen.sheet.pixels;
        for row in 0..8 {
            for col in 0..8 {
                let from = pattern + ((y + row) & 31) * BLOCK_WIDTH + ((x + col) & 31);
                let pixel = self.block[from];
                let large = LARGE_BRUSHES + brush * 0x100 + row * 32 + col * 2;
                if sheet[large] != 0 {
                    for o in [0, 1, 16, 17] {
                        sheet[large + o] = pixel;
                    }
                }
                let small = SMALL_BRUSHES + brush * 0x40 + row * 8 + col;
                if sheet[small] != 0 {
                    sheet[small] = pixel;
                }
            }
        }
    }

    // mm2_fn 0x2c740  draw_brush
    /// Colours `0x40` to `0x4f`, the notes and the frame, are never painted over.
    fn draw_brush(&mut self, shape: u16, x: u16, y: u16) {
        self.draw_over(shape, x, y, |old| !(0x40..0x50).contains(&old));
    }

    /// Draw a shape on all three pages where `free` allows it.
    pub(super) fn draw_over(&mut self, shape: u16, x: u16, y: u16, free: fn(u8) -> bool) {
        let screen = &mut self.screen;
        let Some(&(w, h, from)) = screen.sheet.shapes.get(shape as usize) else { return };
        let (w, h) = (w as usize, h as usize);
        for page in [PAGE_CLEAN, PAGE_1, PAGE_0] {
            let at = (page + offset(x, y)) * 4 + (x & 3) as usize;
            for i in 0..w * h {
                let pixel = screen.sheet.pixels[from + i];
                if let Some(old) = screen.vram.get_mut(at + i / w * WIDTH + i % w) {
                    if pixel != 0 && free(*old) {
                        *old = pixel;
                    }
                }
            }
        }
    }

    fn copy_block(&self, block: usize) -> Vec<u8> {
        let place = self.block_place(block);
        (0..BLOCK_SIDE).flat_map(|row| self.block[place + row * BLOCK_WIDTH..][..BLOCK_SIDE].to_vec()).collect()
    }

    // mm2_fn 0x2c6f4  save_block_undo
    fn save_undo(&mut self, p: &mut Painter) {
        p.undo = self.copy_block(p.block);
    }

    // mm2_fn 0x2c871  swap_block_undo
    fn swap_undo(&mut self, p: &mut Painter) {
        let now = self.copy_block(p.block);
        let place = self.block_place(p.block);
        for (row, line) in p.undo.chunks_exact(BLOCK_SIDE).enumerate() {
            self.block[place + row * BLOCK_WIDTH..][..BLOCK_SIDE].copy_from_slice(line);
        }
        p.undo = now;
    }
}
