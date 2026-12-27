//! The menus' picture: video memory with its three pages, palette with fades, sprite sheets, the
//! sprite list and the texts (`0x1d25c`-`0x1e76d`, `0x25830`-`0x26d27`).

/// The player's `_MM2_.EXE`, read by the addresses of the loaded program.
#[derive(Clone, Default)]
pub struct Exe(pub std::sync::Arc<Vec<u8>>);

impl Exe {
    pub fn b(&self, addr: usize) -> u8 {
        self.0.get(addr + 0x11200).copied().unwrap_or(0)
    }
    pub fn w(&self, addr: usize) -> u16 {
        u16::from_le_bytes([self.b(addr), self.b(addr + 1)])
    }
    /// A signed word as a number to calculate with.
    pub fn i(&self, addr: usize) -> i32 {
        self.w(addr) as i16 as i32
    }
    /// A pointer; the file holds them without the base of the data.
    pub fn ptr(&self, addr: usize) -> usize {
        self.w(addr) as usize + ((self.w(addr + 2) as usize) << 16) + 0x60000
    }
    pub fn bytes(&self, addr: usize, len: usize) -> Vec<u8> {
        (addr..addr + len).map(|a| self.b(a)).collect()
    }
    /// A text ending with 0.
    pub fn name(&self, addr: usize) -> String {
        (addr..addr + 80).map(|a| self.b(a)).take_while(|&c| c != 0).map(char::from).collect()
    }
    /// A menu text: position (2 bytes), `F0`, length, letters.
    pub fn text(&self, addr: usize) -> Vec<u8> {
        self.bytes(addr, 4 + self.b(addr + 3) as usize)
    }
}

/// A picture file: 320 pixels wide in all menus.
pub struct Pcx {
    pub pixels: Vec<u8>,
    pub palette: Vec<u8>,
}

/// `load_menu_pcx` (`0x1d637`).
// mm2_fn 0x1d637
pub fn unpack_pcx(file: &[u8]) -> Option<Pcx> {
    let word = |at: usize| Some(u16::from_le_bytes([*file.get(at)?, *file.get(at + 1)?]) as usize);
    let size = (word(8)? + 1) * (word(10)? + 1);
    let mut pixels = Vec::with_capacity(size);
    let mut at = 128;
    while pixels.len() < size {
        let v = *file.get(at)?;
        at += 1;
        if v < 0xc0 {
            pixels.push(v);
        } else {
            let value = *file.get(at)?;
            at += 1;
            // A count of 0 stands for 256: the loop tests after counting down.
            let n = if v == 0xc0 { 256 } else { v as usize - 0xc0 };
            pixels.extend(std::iter::repeat_n(value, n.min(size - pixels.len())));
        }
    }
    Some(Pcx { pixels, palette: file.get(at + 1..at + 1 + 768)?.to_vec() })
}

#[derive(Clone, Copy, Default)]
struct Record {
    w: usize,
    h: usize,
    at: usize,
}

/// The address of `sheet_pixels`.
pub const SHEET: usize = 0x98a48;

/// Sprites cut from pictures, one after the other (`sheet_records`, `sheet_pixels`). Films and the
/// maps of races use the same memory.
pub struct Sheet {
    records: Vec<Record>,
    count: usize,
    pub px: Vec<u8>,
    pub end: usize,
}

impl Sheet {
    fn new(size: usize) -> Self {
        Sheet { records: vec![Record::default(); 256], count: 0, px: vec![0; size], end: 0 }
    }
    pub fn restart(&mut self) {
        self.count = 0;
        self.end = 0;
    }
    /// `cut_sprite_sheet` (`0x1ddd5`): the list holds x, y, width, height in steps of 8 pixels.
    // mm2_fn 0x1ddd5
    pub fn cut(&mut self, picture: &[u8], exe: &Exe, mut list: usize) {
        while exe.w(list) != 0xffff && self.count < self.records.len() {
            let [x, y, w, h] = [0, 2, 4, 6].map(|o| exe.w(list + o) as usize * 8);
            list += 8;
            self.records[self.count] = Record { w, h, at: self.end };
            self.count += 1;
            for row in 0..h {
                for i in 0..w {
                    let v = picture.get((y + row) * 320 + x + i).copied().unwrap_or(0);
                    if let Some(p) = self.px.get_mut(self.end + row * w + i) {
                        *p = v;
                    }
                }
            }
            self.end += w * h;
        }
    }
}

/// How a menu sprite is drawn (`draw_menu_sprites`, `0x1d4bc`).
pub mod kind {
    pub const NORMAL: i32 = 0;
    pub const MIRRORED: i32 = 1;
    /// Stays on the page: nothing restores the ground below it.
    pub const FIXED: i32 = 4;
    pub const CLIP_X: i32 = 5;
    /// A driver's face, 48 pixels wide, without transparent colour.
    pub const FACE: i32 = 7;
    /// The first 60 lines, from line 4.
    pub const FRAME: i32 = 8;
    pub const OPAQUE: i32 = 9;
}

const CLEAN: usize = 0x9000;
const PAGE_1: usize = 0x4800;

pub struct Screen {
    /// All of video memory, 4 pixels for each address.
    vram: Vec<u8>,
    /// `vga_start_address` (`0x65d1c`).
    pub start: usize,
    pub height: usize,
    /// `menu_page` (`0x9703a`): 0 draws on the second page, 1 on the clean copy (texts), else on
    /// the first page.
    pub page: i32,
    pub palette_now: [u8; 768],
    palette_target: [u8; 768],
    /// `0x80d07`: steps of the fade in done so far.
    fade: i32,
    /// The palette the screen shows; changed entries wait for the next frame.
    pub dac: [u8; 768],
    dac_waits: bool,
    /// The last picture of a race stays until the next screen opens.
    pub still: Option<(usize, usize, Vec<u8>)>,
    pub picture: Vec<u8>,
    pub picture_palette: Vec<u8>,
    pub sheet: Sheet,
    pub font: Sheet,
    queue: Vec<[u16; 4]>,
    dirty: [Vec<[usize; 4]>; 2],
    /// `mask_areas` (`0x98464`).
    pub masks: Vec<[usize; 4]>,
    /// `0x984b4`: fixed sprites go to the clean copy.
    pub on_clean: bool,
    /// `font_size` (`0x8277b`): 2 is 16 lines high, all others 8.
    pub font_size: i32,
    pub tick: i32,
    letters: Vec<u8>,
    /// Places in the sheet: driver faces (`0x9705c`), name tags (`0x97058`), the driver's points
    /// (`0x97060`).
    pub faces: usize,
    pub tags: usize,
    pub points: usize,
}

impl Screen {
    pub fn new() -> Self {
        Screen {
            vram: vec![0; 0x40000],
            start: 0,
            height: 224,
            page: 0,
            palette_now: [0; 768],
            palette_target: [0; 768],
            fade: 0,
            dac: [0; 768],
            dac_waits: false,
            still: None,
            picture: vec![0; 320 * 240],
            picture_palette: vec![0; 768],
            sheet: Sheet::new(0x40000),
            font: Sheet::new(0x8000),
            queue: Vec::new(),
            dirty: [Vec::new(), Vec::new()],
            masks: Vec::new(),
            on_clean: false,
            font_size: 0,
            tick: 0,
            letters: vec![0; 64 * 64],
            faces: 0,
            tags: 0,
            points: 0,
        }
    }

    // ---- frame and palette

    /// What the timer does in one frame: a step of the fade in, then the palette (`0x1d325`,
    /// `0x1d2cd`).
    // mm2_fn 0x1d325
    // mm2_fn 0x1d2cd
    pub fn frame(&mut self) {
        if self.fade < 16 {
            self.fade += 1;
            for (now, &target) in self.palette_now.iter_mut().zip(&self.palette_target) {
                *now = (*now + 4).min(target);
            }
            self.dac_waits = true;
        }
        if self.dac_waits {
            self.dac = self.palette_now;
            self.dac_waits = false;
        }
    }

    /// The displayed picture.
    pub fn show(&self, fb: &mut crate::platform::Framebuffer) {
        let (w, h) = self.still.as_ref().map_or((320, self.height), |s| (s.0, s.1));
        if (fb.width as usize, fb.height as usize) != (w, h) {
            *fb = crate::platform::Framebuffer::new(w as u16, h as u16);
        }
        match &self.still {
            Some((_, _, pixels)) => fb.pixels.copy_from_slice(pixels),
            None => {
                for (i, p) in fb.pixels.iter_mut().enumerate() {
                    *p = self.vram[(self.start * 4 + i) & 0x3ffff];
                }
            }
        }
        for (c, rgb) in fb.palette.iter_mut().zip(self.dac.chunks_exact(3)) {
            c.copy_from_slice(rgb);
        }
    }

    /// The last picture of a race, with its palette.
    pub fn keep(&mut self, fb: crate::platform::Framebuffer) {
        for (now, rgb) in self.palette_now.chunks_exact_mut(3).zip(&fb.palette) {
            now.copy_from_slice(rgb);
        }
        self.palette_target = self.palette_now;
        self.dac = self.palette_now;
        self.fade = 16;
        self.still = Some((fb.width as usize, fb.height as usize, fb.pixels));
    }

    /// One step of `fade_out_palette` (`0x1d275`).
    pub fn darken(&mut self) {
        self.palette_now.iter_mut().for_each(|v| *v = v.saturating_sub(4));
        self.dac_waits = true;
    }

    /// `blank_palette` (`0x1d2a4`): black now, and the fade in starts.
    // mm2_fn 0x1d2a4
    pub fn blank_palette(&mut self) {
        self.palette_target = self.palette_now;
        self.palette_now = [0; 768];
        self.fade = 0;
    }

    pub fn palette_changed(&mut self) {
        self.dac_waits = true;
    }

    /// `set_picture_palette` (`0x1d7dd`).
    // mm2_fn 0x1d7dd
    pub fn use_colours(&mut self, first: usize, count: usize) {
        for i in first * 3..(first + count) * 3 {
            self.palette_now[i] = self.picture_palette[i] >> 2;
        }
    }

    /// The part of `open_menu_screen` (`0x1cf5f`) after the fade.
    pub fn clear(&mut self) {
        self.height = 224;
        self.vram.fill(0);
        self.page = 0;
        self.start = 0;
        self.dirty = [Vec::new(), Vec::new()];
        self.still = None;
    }

    pub fn fill(&mut self, colour: u8) {
        self.vram.fill(colour);
    }

    fn put(&mut self, at: usize, v: u8) {
        if let Some(p) = self.vram.get_mut(at) {
            *p = v;
        }
    }

    // ---- pictures

    pub fn set_picture(&mut self, p: Pcx) {
        let n = p.pixels.len().min(self.picture.len());
        self.picture[..n].copy_from_slice(&p.pixels[..n]);
        self.picture_palette = p.palette;
    }

    /// `copy_menu_picture` (`0x1d5fd`, colour 0 is left out) and `copy_background_picture`
    /// (`0x1d5b3`), to all three pages.
    // mm2_fn 0x1d5fd
    // mm2_fn 0x1d5b3
    pub fn picture_to_pages(&mut self, whole: bool) {
        for page in [0, PAGE_1, CLEAN] {
            self.picture_to(page, whole);
        }
    }

    pub fn picture_to(&mut self, page: usize, whole: bool) {
        for i in 0..320 * 224 {
            let v = self.picture[i];
            if whole || v != 0 {
                self.vram[page * 4 + i] = v;
            }
        }
    }

    /// Pixels straight to an address, for the videos and the logo.
    pub fn pixels_to(&mut self, address: usize, pixels: &[u8]) {
        let at = address * 4;
        let n = pixels.len().min(self.vram.len() - at);
        self.vram[at..at + n].copy_from_slice(&pixels[..n]);
    }

    /// Copies whole addresses (4 pixels each).
    fn copy_area(&mut self, from: usize, to: usize, width: usize, height: usize) {
        for row in 0..height {
            for i in 0..width * 4 {
                let v = self.vram.get((from + row * 80) * 4 + i).copied().unwrap_or(0);
                self.put((to + row * 80) * 4 + i, v);
            }
        }
    }

    /// `mask_menu_areas` (`0x1d38d`): sprites do not reach these areas.
    // mm2_fn 0x1d38d
    pub fn mask(&mut self) {
        let page = if self.page == 0 { PAGE_1 } else { 0 };
        for [x, y, w, h] in std::mem::take(&mut self.masks) {
            let at = y * 80 + x / 4;
            self.copy_area(CLEAN + at, page + at, w / 4, h);
        }
    }

    /// `restore_page_0`/`restore_page_1` (`0x1e2f4`, `0x1e32c`): the ground below the sprites.
    // mm2_fn 0x1e364
    pub fn restore(&mut self, page: usize) {
        for [x, y, w, h] in std::mem::take(&mut self.dirty[page]).into_iter().rev() {
            let at = (y * 80 + x / 4) & 0xffff;
            self.copy_area(CLEAN + at, page * PAGE_1 + at, w, h);
        }
    }

    // ---- sprites

    /// `queue_menu_sprite` (`0x25b7f`): positions start at 128.
    // mm2_fn 0x25b7f
    pub fn queue(&mut self, x: i32, y: i32, sprite: i32, kind: i32) {
        let more = if kind == kind::FRAME { 4 } else { 0 };
        self.queue.push([sprite as u16, (x + more - 0x80) as u16, (y + more - 0x80) as u16, kind as u16]);
    }

    /// `draw_menu_sprites` (`0x1d4bc`): the first one in the list lies on top.
    // mm2_fn 0x1d4bc
    pub fn draw_queue(&mut self) {
        while let Some([sprite, x, y, kind]) = self.queue.pop() {
            self.draw_sprite(sprite as usize, x, y, kind);
        }
    }

    // mm2_fn 0x1e137
    // mm2_fn 0x1e024
    // mm2_fn 0x2590d
    // mm2_fn 0x25ab0
    // mm2_fn 0x25a6b
    // mm2_fn 0x25ea2
    // mm2_fn 0x25d89
    fn draw_sprite(&mut self, sprite: usize, x: u16, y: u16, kind: u16) {
        let Some(&r) = self.sheet.records.get(sprite) else { return };
        let (sx, sy) = (x as i16 as i32, y as i16 as i32);
        let (w, h) = (r.w as i32, r.h as i32);
        // Part of the sprite to draw: first column and row, size, place.
        let (mut left, mut top, mut cols, mut rows) = (0, 0, r.w, r.h);
        let (mut px, mut py) = (x as usize, y as usize);
        let mut at = r.at;
        let mut width = r.w;
        // Rows cut at the lower edge; the original leaves them whole when they end above it.
        let cut_y = |top: &mut usize, rows: &mut usize, py: &mut usize, h: i32| {
            if sy < 0 {
                if h <= -sy {
                    return false;
                }
                *top = -sy as usize;
                *rows = (h + sy) as usize;
                *py = 0;
            } else if sy >= 0xe0 {
                return false;
            } else if sy + h >= 0xe0 {
                *rows = (0xe0 - sy) as usize;
            }
            true
        };
        match kind {
            5 => {
                if sx < 0 {
                    if w <= -sx {
                        return;
                    }
                    left = -sx as usize;
                    cols = (w + sx) as usize;
                    px = 0;
                } else if sx + w >= 320 {
                    if sx >= 320 {
                        return;
                    }
                    cols = (320 - sx) as usize;
                }
            }
            6 => {
                if !cut_y(&mut top, &mut rows, &mut py, h) {
                    return;
                }
            }
            7 => {
                width = 48;
                cols = 48;
                // Skipped rows count 48 pixels each here too.
                if !cut_y(&mut top, &mut rows, &mut py, h) {
                    return;
                }
            }
            8 => {
                self.sheet.records[sprite].h = 60;
                at += 0xe0;
                rows = 60;
                if !cut_y(&mut top, &mut rows, &mut py, 60) {
                    return;
                }
            }
            9.. => cols = r.w & !15,
            _ => {}
        }
        let page = if self.page != 0 {
            0
        } else if kind == 4 && self.on_clean {
            CLEAN
        } else {
            PAGE_1
        };
        if !matches!(kind, 4 | 7 | 9..) {
            // Clipped widths are rounded up to whole addresses.
            self.dirty[(page != 0) as usize].push([px, py, cols.div_ceil(4) + 1, rows]);
        }
        let base = (page + ((py * 80) & 0xffff) + px / 4) * 4 + px % 4;
        for row in 0..rows {
            let line = if matches!(kind, 2 | 3) { r.h - 1 - row } else { top + row };
            for col in 0..cols {
                let c = if matches!(kind, 1 | 3) { r.w - 1 - col } else { left + col };
                let v = self.sheet.px.get(at + line * width + c).copied().unwrap_or(0);
                if v != 0 || matches!(kind, 7 | 9..) {
                    self.put(base + row * 320 + col, v);
                }
            }
        }
    }

    /// Whole 48 x 48 tiles from the loaded picture into the sheet.
    pub fn tile_to_sheet(&mut self, from: usize, to: usize) {
        for row in 0..48 {
            for i in 0..48 {
                self.sheet.px[to + row * 48 + i] = self.picture[from + row * 320 + i];
            }
        }
    }

    // ---- name tags

    /// `load_name_letters` (`0x2576a`), from the loaded picture.
    // mm2_fn 0x2576a
    pub fn cut_letters(&mut self) {
        for letter in 0..0x27 {
            for i in 0..64 {
                self.letters[letter * 64 + i] = self.picture[letter * 8 + (i / 8) * 320 + i % 8];
            }
        }
    }

    /// Letters of 8 x 8 pixels side by side into the sheet (`0x25830`, `0x26222`).
    // mm2_fn 0x2581a
    pub fn write_tag(&mut self, at: usize, name: &[u8]) {
        for (n, &c) in name.iter().enumerate() {
            let letter = match c {
                0x40.. => c as usize - 0x40,
                b' ' => 0,
                b'0'..=b'9' => c as usize - 0x30 + 0x1b,
                b'/' => 0x25,
                _ => 0x26,
            };
            for i in 0..64 {
                let v = self.letters.get(letter * 64 + i).copied().unwrap_or(0);
                self.sheet.px[at + n * 8 + (i / 8) * name.len() * 8 + i % 8] = v;
            }
        }
    }

    // ---- texts

    /// `draw_text` (`0x1e46e`).
    // mm2_fn 0x1e46e
    pub fn text(&mut self, text: &[u8]) {
        let codes = self.encode(text);
        self.draw_codes(&codes, 0);
    }

    /// `draw_text_highlighted` (`0x26bb8`): the same letters 16 colours further.
    // mm2_fn 0x26bb8
    pub fn text_highlighted(&mut self, text: &[u8]) {
        let codes = self.encode(text);
        self.draw_codes(&codes, 0x10);
    }

    /// `draw_text_at` (`0x1e442`): a blinking text; `at` is where the blank goes.
    // mm2_fn 0x1e442
    pub fn blinking_text(&mut self, text: &[u8], at: u16) {
        self.font_size = 2;
        if self.tick & 0x1f >= 0x14 {
            self.clear_text(at, text[3]);
        } else {
            self.text(text);
        }
    }

    /// `clear_text` (`0x1e47e`).
    // mm2_fn 0x1e47e
    pub fn clear_text(&mut self, at: u16, len: u8) {
        let mut codes = vec![(at >> 8) as u8, at as u8, 0xf0, len];
        codes.resize(4 + len as usize, 0xff);
        self.draw_codes(&codes, 0);
    }

    /// `encode_text` (`0x1e4ae`): letters to places in the font sheet, 0xff is a blank.
    // mm2_fn 0x1e4ae
    pub fn encode(&self, text: &[u8]) -> Vec<u8> {
        let large = self.font_size == 2;
        let mut codes = text.to_vec();
        for c in &mut codes[4..] {
            *c = match (*c, large) {
                (b' ', _) => 0xff,
                (b'[', false) => 0x52,
                (b']', false) => 0x53,
                (b';', false) => 0x54,
                (b'@', false) => 0x55,
                (0x41..=0x7f, true) => *c - 0x41 + 0x29,
                (0x41..=0x7f, false) => *c - 0x41,
                (b'0'..=b'9', true) => *c - 0x30 + 0x43,
                (b'0'..=b'9', false) => *c - 0x30 + 0x1a,
                (b'.', true) => 0x4d,
                (b'-', true) => 0x4e,
                (b':', true) => 0x4f,
                (b'!', true) => 0x50,
                (_, true) => 0x51,
                (b'.', false) => 0x24,
                (0x16, false) => 0x25,
                (b':', false) => 0x26,
                (b'!', false) => 0x27,
                (_, false) => 0x28,
            };
        }
        codes
    }

    /// `draw_encoded_text` (`0x1e604`): the ground first, then the letters.
    // mm2_fn 0x1e604
    pub fn draw_codes(&mut self, codes: &[u8], shift: u8) {
        let line = ((codes[0] & 0xf) as usize * 4 + (codes[1] >> 6) as usize) * 8;
        let at = line * 80 + (codes[1] & 0x3f) as usize * 2;
        let len = codes[3] as usize;
        let page = match self.page {
            0 => PAGE_1,
            1 => CLEAN,
            _ => 0,
        };
        let height = if self.font_size == 2 { 16 } else { 8 };
        self.copy_area(CLEAN + at, page + at, len * 2, height);
        for (n, &c) in codes[4..4 + len].iter().enumerate() {
            if c == 0xff {
                continue;
            }
            let from = self.font.records[c as usize].at;
            for i in 0..height * 8 {
                let v = self.font.px.get(from + i).copied().unwrap_or(0);
                if v != 0 {
                    self.put((page + at + n * 2) * 4 + (i / 8) * 320 + i % 8, v + shift);
                }
            }
        }
    }
}
