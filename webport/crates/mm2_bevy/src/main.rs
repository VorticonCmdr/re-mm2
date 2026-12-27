//! MM2 native host shell.
//!
//! A runnable binary that loads the user's original game files from a directory and drives
//! the ported game ([`mm2_core::host::HostApp`]) in a Bevy window. `mm2_core` stays pure;
//! everything outside it crosses the five [`mm2_core::platform`] traits, implemented here:
//!
//! * [`Video`]  — no-op present; the finished indexed frame is read straight from
//!   [`HostApp::framebuffer`] and uploaded to a GPU texture by the Bevy render system.
//! * [`Audio`]  — the submitted i16 mono samples are ring-buffered and streamed to the
//!   default output device via `cpal`, resampled to the device's native format/rate.
//! * [`Input`]  — the keyboard is mapped to the game's [`Controls`] bits each frame.
//! * [`Storage`]— `nvrfile` / course saves are raw-byte files under a local save dir.
//! * [`Assets`] — original game files are read case-insensitively from `$MM2_GAME_DIR`.
//!
//! The game logic advances at a fixed rate ([`TICKS_PER_1000_SECONDS`]) on Bevy's
//! `FixedUpdate` schedule; the window presents a single nearest-neighbour, integer-scaled
//! textured quad.
//!
//! Usage: `mm2 [GAME_DIR]` (or `$MM2_GAME_DIR`). With no game files present the core still
//! boots to its stub intro/menu stages (sound defaults on), so the shell runs stand-alone.
//! `mm2 --selftest` keeps the original RNG smoke-print and exits without opening a window.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::window::{CursorGrabMode, WindowResolution};

use mm2_core::host::{HostApp, Stage, TICKS_PER_1000_SECONDS};
use mm2_core::sound::{cd_drive::CdOutput, game_sound::MIX_RATE};
// `Assets` is aliased to avoid the collision with Bevy's `Assets<T>` asset collection.
use mm2_core::platform::{
    Assets as GameAssets, Audio, Controls, Framebuffer, Input, InputState, Mouse, Storage, Video,
};

/// Initial integer scale for the window (the fb is 320×224 → 960×672).
const INITIAL_SCALE: f32 = 3.0;

// ---------------------------------------------------------------------------------------
// Assets: case-insensitive reads from the user's game directory.
// ---------------------------------------------------------------------------------------

/// Reads original game files from a root directory, matching the game's own paths
/// (e.g. `CONTROL.BIN`, `MAPS/DESERT1.WRD`) case-insensitively component by component,
/// since the game ships upper-case names but hosts may store them lower-case.
struct DirAssets {
    root: PathBuf,
}

impl DirAssets {
    /// Walk `path` from `root`, matching each path component case-insensitively. Accepts
    /// both `/` and `\` separators. Returns the real on-disk path, or `None` if any
    /// component has no match.
    fn resolve(&self, path: &str) -> Option<PathBuf> {
        let mut cur = self.root.clone();
        for comp in path.split(['/', '\\']).filter(|c| !c.is_empty() && *c != ".") {
            let mut found = None;
            for entry in fs::read_dir(&cur).ok()? {
                let entry = entry.ok()?;
                if entry.file_name().to_string_lossy().eq_ignore_ascii_case(comp) {
                    found = Some(entry.path());
                    break;
                }
            }
            cur = found?;
        }
        Some(cur)
    }
}

impl GameAssets for DirAssets {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.resolve(path)?).ok()
    }
    fn exists(&self, path: &str) -> bool {
        self.resolve(path).map(|p| p.is_file()).unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------------------
// Storage: raw-byte persistence (nvrfile / course saves) under a local save dir.
// ---------------------------------------------------------------------------------------

/// Reads/writes persistent keys (`nvrfile`, course saves) as raw byte files under a save
/// directory. Serde-free: the bytes are exactly what the core hands over.
struct FileStorage {
    dir: PathBuf,
}

impl FileStorage {
    /// Flatten a storage key to a safe single-segment filename.
    fn filename(key: &str) -> String {
        key.chars()
            .map(|c| if matches!(c, '/' | '\\' | ':') { '_' } else { c })
            .collect()
    }
}

impl Storage for FileStorage {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        fs::read(self.dir.join(Self::filename(key))).ok()
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        let _ = fs::create_dir_all(&self.dir);
        let _ = fs::write(self.dir.join(Self::filename(key)), data);
    }
    fn list(&mut self, prefix: &str) -> Vec<String> {
        let start = Self::filename(prefix);
        let Ok(files) = fs::read_dir(&self.dir) else { return Vec::new() };
        files
            .flatten()
            .filter_map(|f| f.file_name().to_string_lossy().strip_prefix(&start).map(|rest| format!("{prefix}{rest}")))
            .collect()
    }
    fn delete(&mut self, key: &str) -> bool {
        fs::remove_file(self.dir.join(Self::filename(key))).is_ok()
    }
}

// ---------------------------------------------------------------------------------------
// Audio: cpal output streams, each fed from a ring buffer of i16 samples.
// ---------------------------------------------------------------------------------------

/// Plays i16 samples, mono or stereo, on the default output device. The samples are buffered in
/// a shared ring; the cpal callback drains it, resampling from `rate` to the device's native
/// rate (nearest-sample hold) and converting to its sample format. A mono source goes to every
/// channel.
struct AudioSink {
    ring: Arc<Mutex<VecDeque<i16>>>,
    /// Kept alive for the process lifetime; dropping it stops playback.
    _stream: Option<cpal::Stream>,
    rate: u32,
    channels: usize,
}

impl AudioSink {
    fn new(src_rate: u32, src_channels: usize) -> Self {
        let ring = Arc::new(Mutex::new(VecDeque::<i16>::new()));
        let stream = Self::try_open(ring.clone(), src_rate, src_channels);
        if stream.is_none() {
            eprintln!("mm2: no audio output device available; running silent");
        }
        AudioSink { ring, _stream: stream, rate: src_rate, channels: src_channels }
    }

    fn try_open(ring: Arc<Mutex<VecDeque<i16>>>, src_rate: u32, src_channels: usize) -> Option<cpal::Stream> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let fmt = supported.sample_format();
        let config: cpal::StreamConfig = supported.config();
        let stream = match fmt {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::I8 => build_stream::<i8>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::U8 => build_stream::<u8>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::U32 => build_stream::<u32>(&device, &config, ring, src_rate, src_channels),
            cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, ring, src_rate, src_channels),
            _ => None,
        }?;
        stream.play().ok()?;
        Some(stream)
    }
}

/// Build an output stream for sample type `T`, resampling the i16 ring to the device.
fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    ring: Arc<Mutex<VecDeque<i16>>>,
    src_rate: u32,
    src_channels: usize,
) -> Option<cpal::Stream>
where
    T: cpal::SizedSample + cpal::FromSample<f32> + Send + 'static,
{
    use cpal::traits::DeviceTrait;
    let channels = config.channels as usize;
    let dst_rate = config.sample_rate.0 as f32;
    let step = src_rate as f32 / dst_rate; // input samples consumed per output frame
    let mut frac = 0.0f32;
    let mut cur = vec![0.0f32; src_channels];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut q = ring.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    frac += step;
                    while frac >= 1.0 {
                        for c in &mut cur {
                            *c = q.pop_front().map(|s| s as f32 / 32768.0).unwrap_or(0.0);
                        }
                        frac -= 1.0;
                    }
                    for (c, s) in frame.iter_mut().enumerate() {
                        *s = T::from_sample(cur[c % src_channels]);
                    }
                }
            },
            |err| eprintln!("mm2: audio stream error: {err}"),
            None,
        )
        .ok()
}

impl Audio for AudioSink {
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn submit(&mut self, samples: &[i16]) {
        if let Ok(mut q) = self.ring.lock() {
            q.extend(samples.iter().copied());
            // Cap latency at ~0.5 s so a slow frame can't grow the buffer unbounded.
            let cap = self.rate as usize / 2 * self.channels;
            while q.len() > cap {
                q.pop_front();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// CD: audio tracks from the player's own disc image.
// ---------------------------------------------------------------------------------------

/// Bytes of a sector and sectors per second.
const SECTOR: usize = mm2_core::sound::cd_drive::SECTOR_BYTES as usize;
const SECTORS_PER_SECOND: usize = 75;

/// Plays from the image file what the core's CD drive asks for.
struct CdPlayer {
    image: fs::File,
    sink: AudioSink,
    now: CdOutput,
    next_sector: u32,
}

impl CdPlayer {
    /// Look for a `.cue` sheet with its image in the game directory, next to it, and in a folder
    /// `cd` in either place. Returns the sheet and the open image.
    fn find(game_dir: &std::path::Path) -> Option<(String, fs::File)> {
        let game_dir = fs::canonicalize(game_dir).ok()?;
        let parent = game_dir.parent().unwrap_or(&game_dir).to_path_buf();
        for dir in [game_dir.join("cd"), parent.join("cd"), game_dir, parent] {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue")) {
                    continue;
                }
                let Ok(sheet) = fs::read_to_string(&path) else { continue };
                let name = sheet.lines().find_map(|l| l.trim().strip_prefix("FILE"));
                let Some(name) = name.and_then(|n| n.split('"').nth(1)) else { continue };
                if let Ok(image) = fs::File::open(path.with_file_name(name)) {
                    return Some((sheet, image));
                }
            }
        }
        None
    }

    fn insert(app: &mut HostApp, game_dir: &std::path::Path) -> Option<Self> {
        let (sheet, image) = Self::find(game_dir)?;
        let size = image.metadata().ok()?.len();
        app.sound.insert_cd(&sheet, size).then(|| CdPlayer {
            image,
            sink: AudioSink::new(44_100, 2),
            now: CdOutput::default(),
            next_sector: 0,
        })
    }

    /// Follow the drive and stay a quarter of a second ahead.
    fn update(&mut self, out: CdOutput) {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut ring) = self.sink.ring.lock() else { return };
        if out.serial != self.now.serial || !out.playing {
            ring.clear();
            self.next_sector = out.start;
        }
        self.now = out;
        while out.playing
            && self.next_sector < out.end
            && ring.len() * 2 < SECTOR * SECTORS_PER_SECOND / 4
        {
            let mut sector = [0; SECTOR];
            let at = self.next_sector as u64 * SECTOR as u64;
            if self.image.seek(SeekFrom::Start(at)).and_then(|_| self.image.read_exact(&mut sector)).is_err() {
                return;
            }
            self.next_sector += 1;
            ring.extend(sector.chunks_exact(2).map(|b| {
                (i16::from_le_bytes([b[0], b[1]]) as i32 * out.volume as i32 / 255) as i16
            }));
        }
    }
}

// ---------------------------------------------------------------------------------------
// The platform bundle: one object implementing all five traits.
// ---------------------------------------------------------------------------------------

/// The concrete host handed to [`HostApp::step_frame`]. Groups the four real I/O backends
/// plus the per-frame input latch the keyboard system fills before each step.
struct NativePlatform {
    assets: DirAssets,
    storage: FileStorage,
    audio: AudioSink,
    input: InputState,
}

impl Video for NativePlatform {
    // The frame is presented by uploading `HostApp::framebuffer()` to the sprite texture in
    // the Bevy render system; nothing to do at the trait edge.
    fn present(&mut self, _fb: &Framebuffer) {}
}
impl Audio for NativePlatform {
    fn sample_rate(&self) -> u32 {
        self.audio.sample_rate()
    }
    fn submit(&mut self, samples: &[i16]) {
        self.audio.submit(samples);
    }
}
impl Input for NativePlatform {
    fn poll(&mut self) -> InputState {
        self.input
    }
}
impl Storage for NativePlatform {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        self.storage.load(key)
    }
    fn save(&mut self, key: &str, data: &[u8]) {
        self.storage.save(key, data);
    }
    fn list(&mut self, prefix: &str) -> Vec<String> {
        self.storage.list(prefix)
    }
    fn delete(&mut self, key: &str) -> bool {
        self.storage.delete(key)
    }
}
impl GameAssets for NativePlatform {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.assets.read(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.assets.exists(path)
    }
}

// ---------------------------------------------------------------------------------------
// Bevy wiring.
// ---------------------------------------------------------------------------------------

/// The game driver + its platform, held as a `NonSend` resource because the cpal `Stream`
/// inside [`AudioSink`] is `!Send`; `NonSend` guarantees the step system runs on the main
/// thread.
struct Driver {
    app: HostApp,
    platform: NativePlatform,
    cd: Option<CdPlayer>,
}

/// Handle + current size of the GPU texture that mirrors the indexed framebuffer.
#[derive(Resource)]
struct Screen {
    handle: Handle<Image>,
    w: u16,
    h: u16,
}

/// Marks the one entity carrying the fullscreen framebuffer sprite.
#[derive(Component)]
struct ScreenQuad;

/// Build an RGBA8 texture of the given pixel size (filled transparent/black initially).
fn make_image(w: u16, h: u16) -> Image {
    Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8; w as usize * h as usize * 4],
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    )
}

/// Spawn the 2D camera and the framebuffer sprite (sized at the default 320×224 until the
/// core boots and reports its real work size).
fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let w = mm2_core::host::SCREEN.0;
    let h = mm2_core::host::SCREEN.1;
    let handle = images.add(make_image(w, h));

    commands.spawn(Camera2d);
    commands.spawn((
        Sprite {
            image: handle.clone(),
            custom_size: Some(Vec2::new(
                w as f32 * INITIAL_SCALE,
                h as f32 * INITIAL_SCALE,
            )),
            ..default()
        },
        Transform::default(),
        ScreenQuad,
    ));
    commands.insert_resource(Screen { handle, w, h });
}

/// Map a just-pressed key to a DOS `(scancode, ascii)` pair for text entry (editor course and
/// driver names). Letters and digits carry a non-special scancode (`0`) because
/// `classify_name_key` decodes them from the ascii byte; only Space/Enter/Backspace/Delete need
/// their exact scancodes. Lower-case letters are up-cased by the decode, so send them as-is.
fn text_key(k: KeyCode) -> Option<(u8, u8)> {
    use KeyCode::*;
    let ascii = match k {
        KeyA => b'a', KeyB => b'b', KeyC => b'c', KeyD => b'd', KeyE => b'e', KeyF => b'f',
        KeyG => b'g', KeyH => b'h', KeyI => b'i', KeyJ => b'j', KeyK => b'k', KeyL => b'l',
        KeyM => b'm', KeyN => b'n', KeyO => b'o', KeyP => b'p', KeyQ => b'q', KeyR => b'r',
        KeyS => b's', KeyT => b't', KeyU => b'u', KeyV => b'v', KeyW => b'w', KeyX => b'x',
        KeyY => b'y', KeyZ => b'z',
        Digit0 => b'0', Digit1 => b'1', Digit2 => b'2', Digit3 => b'3', Digit4 => b'4',
        Digit5 => b'5', Digit6 => b'6', Digit7 => b'7', Digit8 => b'8', Digit9 => b'9',
        Space => return Some((0x39, b' ')),
        Enter | NumpadEnter => return Some((0x1C, 0x0D)),
        Backspace => return Some((0x0E, 0x08)),
        Delete => return Some((0x53, 0x7F)),
        Escape => return Some((0x01, 0x1B)),
        F1 => return Some((0x3B, 0)),
        _ => return None,
    };
    Some((0, ascii))
}

/// Every key of the game with its scan code; 0x60 is added to keys with the prefix E0.
const SCAN_CODES: [(KeyCode, u8); 70] = {
    use KeyCode::*;
    [
        (Escape, 0x01), (Digit1, 0x02), (Digit2, 0x03), (Digit3, 0x04), (Digit4, 0x05), (Digit5, 0x06),
        (Digit6, 0x07), (Digit7, 0x08), (Digit8, 0x09), (Digit9, 0x0a), (Digit0, 0x0b), (Minus, 0x0c),
        (Equal, 0x0d), (Backspace, 0x0e), (Tab, 0x0f), (KeyQ, 0x10), (KeyW, 0x11), (KeyE, 0x12),
        (KeyR, 0x13), (KeyT, 0x14), (KeyY, 0x15), (KeyU, 0x16), (KeyI, 0x17), (KeyO, 0x18), (KeyP, 0x19),
        (BracketLeft, 0x1a), (BracketRight, 0x1b), (Enter, 0x1c), (ControlLeft, 0x1d), (KeyA, 0x1e),
        (KeyS, 0x1f), (KeyD, 0x20), (KeyF, 0x21), (KeyG, 0x22), (KeyH, 0x23), (KeyJ, 0x24), (KeyK, 0x25),
        (KeyL, 0x26), (Semicolon, 0x27), (Quote, 0x28), (Backquote, 0x29), (ShiftLeft, 0x2a),
        (Backslash, 0x2b), (KeyZ, 0x2c), (KeyX, 0x2d), (KeyC, 0x2e), (KeyV, 0x2f), (KeyB, 0x30),
        (KeyN, 0x31), (KeyM, 0x32), (Comma, 0x33), (Period, 0x34), (Slash, 0x35), (ShiftRight, 0x36),
        (AltLeft, 0x38), (Space, 0x39), (F1, 0x3b), (F2, 0x3c), (Numpad8, 0x48), (Numpad4, 0x4b),
        (Numpad6, 0x4d), (Numpad2, 0x50), (Numpad3, 0x51), (Delete, 0xb3), (NumpadEnter, 0x7c),
        (ControlRight, 0x7d), (ArrowUp, 0xa8), (ArrowLeft, 0xab), (ArrowRight, 0xad), (ArrowDown, 0xb0),
    ]
};

/// One fixed tick: latch the keyboard, advance the game one frame, then upload the
/// indexed framebuffer to the texture and integer-scale the sprite to the window.
fn step_and_render(
    mut driver: NonSendMut<Driver>,
    keys: Res<ButtonInput<KeyCode>>,
    mut images: ResMut<Assets<Image>>,
    mut screen: ResMut<Screen>,
    (mut windows, buttons, motion, pads): (
        Query<&mut Window>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        Query<&Gamepad>,
    ),
    mut moved: Local<(Vec2, bool)>,
    mut sprites: Query<&mut Sprite, With<ScreenQuad>>,
    mut exit: EventWriter<AppExit>,
) {
    // --- Input: keyboard → control bits for player 0. ---
    let mut bits = 0u8;
    if keys.pressed(KeyCode::ArrowUp) {
        bits |= Controls::UP;
    }
    if keys.pressed(KeyCode::ArrowDown) {
        bits |= Controls::DOWN;
    }
    if keys.pressed(KeyCode::ArrowLeft) {
        bits |= Controls::LEFT;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        bits |= Controls::RIGHT;
    }
    if keys.pressed(KeyCode::KeyZ) {
        bits |= Controls::ACCEL;
    }
    if keys.pressed(KeyCode::KeyX) {
        bits |= Controls::BRAKE;
    }
    // Menu confirm (`MENU_SELECT`, 0x80): the menus are keyboard-only (no mouse in the
    // original). Enter/Space select; kept off the accel key so it never leaks into a race.
    if keys.pressed(KeyCode::Enter) || keys.pressed(KeyCode::Space) {
        bits |= 0x80;
    }
    let mut state = InputState::default();
    state.controls[0] = Controls { bits };
    // The first two gamepads are the two joysticks; the arrow keys also stand for the first.
    for (n, pad) in pads.iter().take(2).enumerate() {
        use GamepadButton::*;
        let x = pad.left_stick().x;
        for (on, bit) in [
            (x < -0.5 || pad.pressed(DPadLeft), Controls::LEFT),
            (x > 0.5 || pad.pressed(DPadRight), Controls::RIGHT),
            (pad.any_pressed([South, RightTrigger2]), Controls::ACCEL),
            (pad.any_pressed([East, West, LeftTrigger2]), Controls::BRAKE),
        ] {
            if on {
                state.controls[n].bits |= bit;
            }
        }
    }
    // Text-entry keystrokes this frame (editor course/driver names), as DOS (scancode, ascii).
    for &k in keys.get_just_pressed() {
        if let Some((sc, asc)) = text_key(k) {
            state.push_key(sc, asc);
        }
    }
    for (key, code) in SCAN_CODES {
        state.set_key(code, keys.pressed(key));
    }

    // --- The mouse, for the construction kit. The window holds it after a click. ---
    let captured = driver.app.captures_escape();
    if let Ok(mut window) = windows.single_mut() {
        let locked = window.cursor_options.grab_mode != CursorGrabMode::None;
        let lock = captured && (locked || buttons.just_pressed(MouseButton::Left)) && window.focused;
        if lock != locked {
            window.cursor_options.grab_mode = if lock { CursorGrabMode::Locked } else { CursorGrabMode::None };
            window.cursor_options.visible = !lock;
        }
        if locked {
            let scale = (window.width() / screen.w as f32).min(window.height() / screen.h as f32).floor().max(1.0);
            moved.0 += motion.delta / scale;
            let whole = moved.0.trunc();
            moved.0 -= whole;
            // The click that catches the mouse is not a click in the game.
            moved.1 |= !buttons.pressed(MouseButton::Left);
            state.mouse = Mouse {
                dx: whole.x as i16,
                dy: whole.y as i16,
                left: moved.1 && buttons.pressed(MouseButton::Left),
                right: buttons.pressed(MouseButton::Right),
            };
        } else {
            *moved = (Vec2::ZERO, false);
        }
    }
    driver.platform.input = state;

    // QUIT in the main menu; Escape belongs to the game.
    if driver.app.stage == Stage::Quit {
        exit.write(AppExit::Success);
    }

    // --- Advance one game frame (disjoint field borrows). ---
    let d = &mut *driver;
    d.app.step_frame(&mut d.platform);
    if let Some(cd) = &mut d.cd {
        cd.update(d.app.sound.cd.cd.device().output);
    }

    // --- Upload the finished indexed frame to the texture. ---
    let fb = d.app.framebuffer();
    let (fw, fh) = (fb.width, fb.height);
    let rgba = fb.to_rgba8();
    if fw != screen.w || fh != screen.h {
        // The core changed its work size (e.g. valid saved settings): rebuild the texture.
        let mut img = make_image(fw, fh);
        img.data = Some(rgba);
        let handle = images.add(img);
        for mut sprite in &mut sprites {
            sprite.image = handle.clone();
        }
        screen.handle = handle;
        screen.w = fw;
        screen.h = fh;
    } else if let Some(img) = images.get_mut(&screen.handle) {
        img.data = Some(rgba);
    }

    // --- Integer-scale the quad to fit the current window, centred. ---
    if let Ok(window) = windows.single() {
        let scale = (window.width() / fw as f32)
            .floor()
            .min((window.height() / fh as f32).floor())
            .max(1.0);
        let size = Vec2::new(fw as f32 * scale, fh as f32 * scale);
        for mut sprite in &mut sprites {
            sprite.custom_size = Some(size);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------------------

fn selftest() {
    use mm2_core::Rng;
    let mut rng = Rng::new_race();
    let seq: Vec<u8> = (0..8).map(|_| rng.next_u8()).collect();
    println!("mm2_core linked. race-seed RNG: {seq:02x?}");
    println!("sub-ticks per frame: {}", mm2_core::SUB_TICKS_PER_FRAME);
}

/// The time of day in BCD, as the BIOS gives it: hours, minutes, seconds. UTC is good enough, it only
/// makes each start different.
fn clock() -> [u8; 3] {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    [now / 3600 % 24, now / 60 % 60, now % 60].map(|v| (v / 10 * 16 + v % 10) as u8)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        selftest();
        return;
    }

    // Game directory: first non-flag CLI arg, else $MM2_GAME_DIR, else the cwd.
    let game_dir = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("MM2_GAME_DIR").map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    // Save directory: $MM2_SAVE_DIR, else `<game_dir>/mm2_saves`.
    let save_dir = std::env::var_os("MM2_SAVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| game_dir.join("mm2_saves"));

    let mut app = HostApp::new();
    app.clock = clock();
    let cd = CdPlayer::insert(&mut app, &game_dir);
    let platform = NativePlatform {
        assets: DirAssets { root: game_dir },
        storage: FileStorage { dir: save_dir },
        audio: AudioSink::new(MIX_RATE as u32, 1),
        input: InputState::default(),
    };
    let driver = Driver {
        app,
        platform,
        cd,
    };

    let w = mm2_core::host::SCREEN.0 as f32 * INITIAL_SCALE;
    let h = mm2_core::host::SCREEN.1 as f32 * INITIAL_SCALE;

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default_nearest())
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "MM2 (native host)".into(),
                        resolution: WindowResolution::new(w, h),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .insert_resource(Time::<Fixed>::from_hz(TICKS_PER_1000_SECONDS as f64 / 1000.0))
        .insert_non_send_resource(driver)
        .add_systems(Startup, setup)
        .add_systems(FixedUpdate, step_and_render)
        .run();
}
