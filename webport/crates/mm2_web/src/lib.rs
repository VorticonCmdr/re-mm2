//! wasm entry point. Bridges the browser (vite/TS) to the pure deterministic core.
//!
//! The browser host shell: a [`Game`] wraps [`HostApp`] (the frame-stepped driver in
//! `mm2_core::host`) together with a [`WebHost`] that implements the five platform traits
//! ([`Video`]/[`Audio`]/[`Input`]/[`Storage`]/[`Assets`]) against buffers the JS side fills.
//! JS feeds the user's game files in with [`Game::add_file`], sets input once per frame with
//! [`Game::set_input`], calls [`Game::step`] from `requestAnimationFrame`, uploads the latest
//! RGBA frame to a `<canvas>` via [`Game::rgba_ptr`]/[`Game::rgba_len`], and pulls mixed PCM
//! with [`Game::take_audio`]. Save data crosses the boundary through
//! [`Game::take_saves`]/[`Game::put_save`] so JS can persist it to IndexedDB/localStorage.
//!
//! `mm2_core` stays pure: everything here is glue. Integer-only / determinism concerns live
//! in the core, not in this shell.

use std::collections::HashMap;
use std::collections::VecDeque;

use mm2_core::front::Moment;
use mm2_core::host::{HostApp, Stage};
use mm2_core::platform::{
    Assets, Audio, Controls, Framebuffer, Input, InputState, Mouse, Storage, Video,
};
use mm2_core::sound::game_sound::MIX_RATE;
use mm2_core::Rng;
use wasm_bindgen::prelude::*;

mod editor;
mod viewer;

/// Called once from JS on load; logs that the core is live.
#[wasm_bindgen(start)]
pub fn start() {
    web_sys::console::log_1(&"mm2_core (wasm) initialised".into());
}

/// Demo: first `n` bytes of the race-seed RNG, so the shell can show the core runs
/// identically to native (and, by the golden vector, to the original).
#[wasm_bindgen]
pub fn race_rng(n: usize) -> Vec<u8> {
    let mut r = Rng::new_race();
    (0..n).map(|_| r.next_u8()).collect()
}

/// Logic rate the host must drive the simulation at.
#[wasm_bindgen]
pub fn sub_ticks_per_frame() -> u32 {
    mm2_core::SUB_TICKS_PER_FRAME
}

/// Normalise a game asset/save path so JS-supplied paths (which may carry a selected-folder
/// prefix and OS-native separators) match the core's own lookups (`CONTROL.BIN`,
/// `MAPS/DESERT1.WRD`): upper-case, forward slashes, no leading/trailing slash.
fn normalize_path(p: &str) -> String {
    let up = p.replace('\\', "/").to_ascii_uppercase();
    up.trim_matches('/').to_string()
}

/// The outside world for the browser. Each platform trait reads/writes a buffer the JS side
/// owns the far end of; `mm2_core` never sees the DOM.
struct WebHost {
    /// User-supplied original game files, keyed by normalised path.
    assets: HashMap<String, Vec<u8>>,
    /// Persistent storage (NVRFILE/CONRECS), keyed by normalised key. `dirty` tracks keys
    /// written since the last [`WebHost::take_saves`] so JS only persists what changed.
    saves: HashMap<String, Vec<u8>>,
    dirty: Vec<String>,
    /// Control state JS latches once per frame (up to 4 players → 4 control sets).
    input: InputState,
    /// Mixed PCM the core submits each frame; JS drains it with `pull_audio`.
    audio: VecDeque<i16>,
    /// Latest presented frame, expanded to RGBA8 for a direct canvas upload.
    rgba: Vec<u8>,
    fb_w: u16,
    fb_h: u16,
}

impl WebHost {
    fn new() -> Self {
        WebHost {
            assets: HashMap::new(),
            saves: HashMap::new(),
            dirty: Vec::new(),
            input: InputState::default(),
            audio: VecDeque::new(),
            rgba: Vec::new(),
            fb_w: 0,
            fb_h: 0,
        }
    }

    /// Look an asset up by normalised path, with or without the folders above the game's own
    /// (`MM2/CONTROL.BIN` for `CONTROL.BIN`). The one nearest to the top counts: `CFG/` has another
    /// `CONTROL.BIN`, the installer's, which switches the sound off.
    fn lookup(&self, path: &str) -> Option<&Vec<u8>> {
        let key = normalize_path(path);
        if let Some(v) = self.assets.get(&key) {
            return Some(v);
        }
        let suffix = format!("/{key}");
        self.assets
            .iter()
            .filter(|(k, _)| k.ends_with(&suffix))
            .min_by_key(|(k, _)| (k.matches('/').count(), k.as_str()))
            .map(|(_, v)| v)
    }
}

impl Video for WebHost {
    fn present(&mut self, fb: &Framebuffer) {
        self.fb_w = fb.width;
        self.fb_h = fb.height;
        self.rgba = fb.to_rgba8();
    }
}

impl Audio for WebHost {
    fn sample_rate(&self) -> u32 {
        MIX_RATE as u32
    }
    fn submit(&mut self, samples: &[i16]) {
        self.audio.extend(samples.iter().copied());
        // JS takes everything after its steps; keep half a second if it does not.
        let old = self.audio.len().saturating_sub(MIX_RATE as usize / 2);
        self.audio.drain(..old);
    }
}

impl Input for WebHost {
    fn poll(&mut self) -> InputState {
        self.input
    }
}

impl Storage for WebHost {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        self.saves.get(&normalize_path(key)).cloned()
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        let k = normalize_path(key);
        self.saves.insert(k.clone(), data.to_vec());
        if !self.dirty.contains(&k) {
            self.dirty.push(k);
        }
    }
    fn list(&mut self, prefix: &str) -> Vec<String> {
        let start = normalize_path(prefix) + "/";
        self.saves.keys().filter(|k| k.starts_with(&start)).cloned().collect()
    }
    fn delete(&mut self, key: &str) -> bool {
        let k = normalize_path(key);
        let found = self.saves.remove(&k).is_some();
        if found && !self.dirty.contains(&k) {
            self.dirty.push(k);
        }
        found
    }
}

impl Assets for WebHost {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.lookup(path).cloned()
    }
    fn exists(&self, path: &str) -> bool {
        self.lookup(path).is_some()
    }
}

/// The browser-side game instance: the frame-stepped [`HostApp`] plus its [`WebHost`]. JS
/// creates one, feeds it the user's files, then drives [`Game::step`] from
/// `requestAnimationFrame`.
#[wasm_bindgen]
pub struct Game {
    app: HostApp,
    host: WebHost,
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Game {
        Game { app: HostApp::new(), host: WebHost::new() }
    }

    // --- asset intake --------------------------------------------------------------------

    /// Register one user-supplied game file. `path` is the relative path from the picker
    /// (folder prefix and OS separators are fine; it is normalised internally).
    pub fn add_file(&mut self, path: &str, bytes: Vec<u8>) {
        self.host.assets.insert(normalize_path(path), bytes);
    }

    /// How many files have been registered (for a readiness check / UI count).
    pub fn file_count(&self) -> usize {
        self.host.assets.len()
    }

    /// Put the player's CD image into the drive: the text of its `.cue` sheet and the size of the
    /// image. JS keeps the image and plays from it what [`Game::cd_output`] says. Returns whether
    /// there is music on it.
    pub fn insert_cd(&mut self, cue: &str, image_bytes: f64) -> bool {
        self.app.sound.insert_cd(cue, image_bytes as u64)
    }

    // --- persistence ---------------------------------------------------------------------

    /// Seed a save slot from JS (e.g. after reading it back from IndexedDB on load). Does not
    /// mark the key dirty — it is already persisted.
    pub fn put_save(&mut self, key: &str, bytes: Vec<u8>) {
        self.host.saves.insert(normalize_path(key), bytes);
    }

    /// Keys written by the game since the last call, newline-joined, for JS to persist. The
    /// list is cleared; fetch each value with [`Game::save_data`], which has none for a deleted key.
    pub fn take_saves(&mut self) -> String {
        let keys = std::mem::take(&mut self.host.dirty);
        keys.join("\n")
    }

    /// The current bytes of a save slot (used after `take_saves` names it).
    pub fn save_data(&self, key: &str) -> Option<Vec<u8>> {
        self.host.saves.get(&normalize_path(key)).cloned()
    }

    // --- input ---------------------------------------------------------------------------

    /// Latch this frame's control bytes for up to four players (`crate::platform::Controls`
    /// bit layout). Players beyond those a mode uses are simply ignored by the core.
    pub fn set_input(&mut self, p0: u8, p1: u8, p2: u8, p3: u8) {
        let mut st = self.host.input;
        st.controls[0] = Controls { bits: p0 };
        st.controls[1] = Controls { bits: p1 };
        st.controls[2] = Controls { bits: p2 };
        st.controls[3] = Controls { bits: p3 };
        self.host.input = st;
    }

    /// Latch one text-entry keystroke for the editor's name fields: DOS `scancode` and `ascii`
    /// (e.g. from a JS `keydown` listener). Consumed by the next [`Game::step`].
    pub fn type_key(&mut self, scancode: u8, ascii: u8) {
        self.host.input.push_key(scancode, ascii);
    }

    /// A key by its scan code, with 0x60 added for keys with the prefix E0.
    pub fn set_key(&mut self, scancode: u8, down: bool) {
        self.host.input.set_key(scancode, down);
    }

    /// Mouse movement in pixels of the picture and the buttons, for the next [`Game::step`].
    pub fn set_mouse(&mut self, dx: i16, dy: i16, left: bool, right: bool) {
        self.host.input.mouse = Mouse { dx, dy, left, right };
    }

    /// The construction kit is open: it wants the mouse.
    pub fn wants_mouse(&self) -> bool {
        self.app.captures_escape()
    }

    /// What is on the screen: 0 menus and videos, 1 a race, 2 a paused race, 3 the construction kit,
    /// 4 a demo race, 5 the intro, 6 the picture test that wants P or Q. The page shows the fitting keys and buttons.
    pub fn screen(&self) -> u8 {
        match (&self.app.stage, &self.app.race_scene) {
            (Stage::InGame, Some(race)) if race.setup.demo_frames.is_some() => 4,
            (Stage::InGame, Some(race)) => 1 + race.pause.paused as u8,
            _ if self.app.captures_escape() => 3,
            _ => match self.app.front.as_ref().map(|f| f.moment()) {
                Some(Moment::Intro) => 5,
                Some(Moment::PageTest) => 6,
                _ => 0,
            },
        }
    }

    /// How many players share the keys in this race; 0 without a race.
    pub fn players(&self) -> u16 {
        match (&self.app.stage, &self.app.race_scene) {
            (Stage::InGame, Some(race)) if race.setup.against_cpu => 1,
            (Stage::InGame, Some(race)) if race.setup.time_trial => race.setup.turn.1.max(1),
            (Stage::InGame, Some(race)) => race.setup.num_players,
            _ => 0,
        }
    }

    /// The time of day, before the first [`Game::step`]: it makes each start of the menus different.
    pub fn set_clock(&mut self, hours: u8, minutes: u8, seconds: u8) {
        self.app.clock = [hours, minutes, seconds].map(|v| v / 10 * 16 + v % 10);
    }

    /// The player chose QUIT.
    pub fn has_quit(&self) -> bool {
        self.app.stage == Stage::Quit
    }

    // --- the loop ------------------------------------------------------------------------

    /// Advance exactly one displayed frame: latch input, run the current stage, present into
    /// the RGBA buffer, and accumulate one frame of PCM.
    pub fn step(&mut self) {
        self.app.step_frame(&mut self.host);
        // Text-entry keystrokes are consume-once: clear them so they are not re-applied next
        // frame (control bits, by contrast, stay latched until the next set_input).
        self.host.input.key_count = 0;
    }

    // --- video out -----------------------------------------------------------------------

    /// Pointer to the latest frame's RGBA8 bytes (`width*height*4`) for a zero-copy
    /// `Uint8ClampedArray` view → `ImageData`. Valid until the next [`Game::step`].
    pub fn rgba_ptr(&self) -> *const u8 {
        self.host.rgba.as_ptr()
    }
    pub fn rgba_len(&self) -> usize {
        self.host.rgba.len()
    }
    pub fn width(&self) -> u16 {
        self.host.fb_w
    }
    pub fn height(&self) -> u16 {
        self.host.fb_h
    }

    // --- audio out -----------------------------------------------------------------------

    /// How often to call [`Game::step`].
    pub fn steps_per_second(&self) -> f64 {
        mm2_core::host::TICKS_PER_1000_SECONDS as f64 / 1000.0
    }

    /// The rate of the mixed samples (Hz).
    pub fn sample_rate(&self) -> u32 {
        MIX_RATE as u32
    }

    /// All samples mixed since the last call, mono.
    pub fn take_audio(&mut self) -> Vec<i16> {
        self.host.audio.drain(..).collect()
    }

    /// What the CD drive plays: a number that changes with every start, 1 while playing, the first
    /// sector and the one after the last (2352 bytes each, 75 per second), and the volume to 255.
    pub fn cd_output(&self) -> Vec<u32> {
        let out = self.app.sound.cd.cd.device().output;
        vec![out.serial, out.playing as u32, out.start, out.end, out.volume as u32]
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}
