//! Platform boundary: the only way `mm2_core` touches the outside world.
//!
//! `mm2_core` owns all game semantics and stays deterministic; the host (`mm2_bevy`
//! natively or on wasm) implements these traits with real I/O. Keeping them narrow is
//! what lets the whole game be unit- and diff-tested without a browser.

/// 256-colour indexed framebuffer, exactly as the original VGA mode 13h-style surface.
/// The software rasterizer renders into this; the host uploads it to a texture.
pub struct Framebuffer {
    pub width: u16,
    pub height: u16,
    /// `width * height` palette indices.
    pub pixels: Vec<u8>,
    /// 256 * RGB (6-bit VGA values 0..=63, as the hardware DAC uses).
    pub palette: [[u8; 3]; 256],
}

impl Framebuffer {
    pub fn new(width: u16, height: u16) -> Self {
        Framebuffer {
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
            palette: [[0; 3]; 256],
        }
    }

    /// Change the size. A new size starts with an empty picture.
    pub fn resize(&mut self, width: u16, height: u16) {
        if (self.width, self.height) != (width, height) {
            self.width = width;
            self.height = height;
            self.pixels = vec![0; width as usize * height as usize];
        }
    }
}

/// Present a finished frame.
pub trait Video {
    fn present(&mut self, fb: &Framebuffer);
}

/// Pull-based PCM sink: the ported mixer fills `out` with interleaved samples at the
/// original mix rate. Return value = samples written.
pub trait Audio {
    fn sample_rate(&self) -> u32;
    fn submit(&mut self, samples: &[i16]);
}

/// Per-sub-tick input. The original samples the joystick in each of 16 sub-ticks/frame
/// (`timer_isr`); keep that granularity so control timing matches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    /// Up to 6 control sets (5 keyboard + 2 joysticks share this space in the original).
    pub controls: [Controls; 8],
    /// Text-entry keystrokes latched this frame (driver/course names in the editor), each a
    /// DOS `(scancode, ascii)` pair as `classify_name_key` consumes. Empty unless a shell
    /// latches typing; `key_count` bounds the live prefix. A fixed array keeps `InputState`
    /// `Copy` (sub-tick latching copies it).
    pub keys: [KeyPress; 8],
    /// Number of live entries in `keys` (0..=8).
    pub key_count: u8,
    /// The held keys, one bit for each scan code; keys with the prefix E0 are 0x60 higher, as in the
    /// original's `key_state` (`0x17eee0`). Only valid with `has_keyboard`.
    pub held: [u64; 4],
    /// The shell reports held keys. Without them the menus read `controls[0]`.
    pub has_keyboard: bool,
    pub mouse: Mouse,
}

/// The mouse as `read_mouse` (`0x233af`) wants it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mouse {
    /// Movement since the last frame, in pixels of the 320-wide picture.
    pub dx: i16,
    pub dy: i16,
    pub left: bool,
    pub right: bool,
}

impl InputState {
    /// The text-entry keystrokes latched this frame.
    pub fn typed(&self) -> &[KeyPress] {
        &self.keys[..(self.key_count as usize).min(self.keys.len())]
    }

    /// Append a text-entry keystroke (dropped when the 8-slot frame buffer is full), for shells
    /// to call while building the frame's [`InputState`].
    pub fn push_key(&mut self, scancode: u8, ascii: u8) {
        let i = self.key_count as usize;
        if i < self.keys.len() {
            self.keys[i] = KeyPress { scancode, ascii };
            self.key_count += 1;
        }
    }

    /// The key with this scan code is down.
    pub fn key(&self, scancode: u8) -> bool {
        self.held[scancode as usize / 64] >> (scancode % 64) & 1 != 0
    }

    pub fn set_key(&mut self, scancode: u8, down: bool) {
        let bit = 1 << (scancode % 64);
        let word = &mut self.held[scancode as usize / 64];
        *word = if down { *word | bit } else { *word & !bit };
        self.has_keyboard = true;
    }
}

/// A decoded text-entry keystroke: DOS scancode (as in `AH`) and ASCII byte (as in `AL`) —
/// the pair that the text prompts read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyPress {
    pub scancode: u8,
    pub ascii: u8,
}

/// One player's control bits, matching the game's bit layout
/// (`0x10` accelerate, `0x40` brake, `0x04` left, `0x08` right, `0x01`/`0x02` up/down).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub bits: u8,
}
impl Controls {
    pub const UP: u8 = 0x01;
    pub const DOWN: u8 = 0x02;
    pub const LEFT: u8 = 0x04;
    pub const RIGHT: u8 = 0x08;
    pub const ACCEL: u8 = 0x10;
    pub const BRAKE: u8 = 0x40;
    /// Enter in the menus.
    pub const SELECT: u8 = 0x80;
}

pub trait Input {
    /// Latest control state for this sub-tick.
    fn poll(&mut self) -> InputState;
}

/// Persistent storage for NVRFILE/CONRECS (browser: IndexedDB; native: a file) and for the courses
/// of the construction kit (`CONSTRUC/COURS001.DAT`, on a drive `A:/MM2CDAT/COURS001.DAT`).
pub trait Storage {
    fn load(&mut self, key: &str) -> Option<Vec<u8>>;
    fn save(&mut self, key: &str, data: &[u8]);
    /// All keys that start with `prefix`, upper or lower case.
    fn list(&mut self, _prefix: &str) -> Vec<String> {
        Vec::new()
    }
    /// Remove a key. `false` if there is no such key or it cannot be removed.
    fn delete(&mut self, _key: &str) -> bool {
        false
    }
}

/// Byte access to the user-supplied original game files, decoded in-place by the
/// `fileio` module (nothing is pre-extracted). Paths use the game's own layout,
/// e.g. `MAPS/DESERT1.WRD`.
pub trait Assets {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    fn exists(&self, path: &str) -> bool;
}
