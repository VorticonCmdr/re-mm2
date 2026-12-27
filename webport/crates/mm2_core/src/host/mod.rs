//! Host application driver — the frame-stepped conductor that turns the ported
//! subsystems into a running program.
//!
//! The original game runs a blocking `game_main` loop ; a
//! browser (`requestAnimationFrame`) or a Bevy fixed-tick schedule cannot block, so this
//! module re-expresses the same control flow as a **frame-stepped state machine**: the host
//! calls [`HostApp::step_frame`] once per displayed frame, and the machine advances the
//! current [`Stage`] by one frame, renders into an indexed [`Framebuffer`], presents it, and
//! pulls one frame's worth of audio.
//!
//! `mm2_core` stays pure: all outside contact is through the [`Host`] bundle (the
//! [`Video`]/[`Audio`]/[`Input`]/[`Storage`]/[`Assets`] platform traits). The native
//! (`mm2_bevy`) and wasm (`mm2_web`) shells each implement [`Host`] and drive
//! [`HostApp::step_frame`]; nothing else differs between them.
//!
//! The stages live in [`front`] (everything from the first video to the end, with all menus and
//! results), [`race`] and [`editor`].

mod bonus;
pub mod editor;
pub mod front;
mod pause;
pub mod race;
pub mod race_extra;

use crate::fileio::control;
use crate::front::{RaceOutcome, RaceSetup, Runner};
use crate::platform::{Assets, Audio, Framebuffer, Input, InputState, Storage, Video};
use crate::sim::race::Race;
use crate::sim::vehicle_table::vehicle_params;
use crate::sound::game_sound::GameSound;

/// The outside world, bundled. The two shells implement the five platform traits; this
/// blanket makes "everything a host must provide" one bound.
pub trait Host: Video + Audio + Input + Storage + Assets {}
impl<T: Video + Audio + Input + Storage + Assets> Host for T {}

/// Ticks in 1000 seconds. A tick is a picture of the screen (`timer_isr` waits for its end), and
/// `set_screen` (`0x10deb`) selects the 60 Hz timing of the VGA: 25.175 MHz / (800 × 527).
pub const TICKS_PER_1000_SECONDS: u32 = 59_713;

/// The menus and most screens: 320 x 224.
pub const SCREEN: (u16, u16) = (320, 224);

/// The kinds of races for [`race::quick_setup`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeChoice {
    Challenge,
    HeadToHead,
    SuperLeague,
    TimeTrial,
    Tournament,
    PartyPlay,
}

/// Which screen the game is on. Payloads hold only the per-stage frame bookkeeping the
/// machine itself needs; the heavy per-stage state lives in the driver modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Nothing loaded yet; the next `step_frame` runs [`HostApp::boot`].
    Boot,
    /// The front end: videos, logo, menus, results, demo. Driven by [`front`].
    Menu,
    /// A race / mode in progress. Driven by [`race`].
    InGame,
    /// The construction kit. Driven by [`editor`].
    Editor,
    /// `quit_game` was set; the host may tear down.
    Quit,
}

/// Top-level host state: the current [`Stage`], the indexed
/// framebuffer the renderer fills, the sound, and the per-frame input latch.
pub struct HostApp {
    pub stage: Stage,
    pub fb: Framebuffer,
    /// Music, effects and speech.
    pub sound: GameSound,
    /// Frames elapsed since boot (host clock seed + attract idle timing).
    pub frames: u64,
    /// The control bits latched at the top of the current frame, replayed to every sub-tick.
    pub input: InputState,
    /// Set once control.bin has been read.
    pub booted: bool,
    /// The running front end; it keeps its place while a race or the editor is on.
    pub front: Option<Box<Runner>>,
    /// The race the menus want, and what the last race left for them.
    pub pending_race: Option<Box<RaceSetup>>,
    pub race_outcome: Option<RaceOutcome>,
    /// The time of day as hours, minutes and seconds in BCD (`DH, CL, CH` of `INT 1Ah`), for the first
    /// random numbers of the menus. The shells set it before the first frame.
    pub clock: [u8; 3],
    pub race_scene: Option<Box<race::RaceScene>>,
    /// `0x65d0c`: the camera of the last race frame; the next race places its pattern by it.
    pub shown_camera: (u32, u32),
    /// `random_state_sound` (`0x806c8`): races on own courses go on with it, the others start anew.
    pub sound_rng: crate::rng::Rng,
    pub editor_scene: Option<Box<editor::EditorScene>>,
    /// Mode and track of a race that is started without the menus.
    pub pending_mode: Option<ModeChoice>,
    pub pending_track: u16,
}

impl HostApp {
    /// A fresh host at [`Stage::Boot`]. `work_width`/`work_height` default to 320×224 until
    /// the saved settings are validated during [`boot`](Self::boot).
    pub fn new() -> Self {
        HostApp {
            stage: Stage::Boot,
            fb: Framebuffer::new(SCREEN.0, SCREEN.1),
            sound: GameSound::default(),
            frames: 0,
            input: InputState::default(),
            booted: false,
            front: None,
            pending_race: None,
            race_outcome: None,
            clock: [0; 3],
            race_scene: None,
            shown_camera: (0, 0),
            sound_rng: crate::rng::Rng::new_race(),
            editor_scene: None,
            pending_mode: None,
            pending_track: 0,
        }
    }

    /// The construction kit is open: it wants the mouse, and Escape belongs to the game.
    pub fn captures_escape(&self) -> bool {
        self.stage == Stage::Editor || self.stage == Stage::Menu && self.front.as_ref().is_some_and(|f| f.wants_mouse())
    }

    /// The indexed framebuffer the host uploads to a texture/canvas each frame.
    pub fn framebuffer(&self) -> &Framebuffer {
        &self.fb
    }

    /// Advance one displayed frame: latch input, run the current stage one frame, present,
    /// then pull one frame of audio. The single entry point both shells call.
    pub fn step_frame<H: Host>(&mut self, host: &mut H) {
        self.input = host.poll();

        let next = match self.stage {
            Stage::Boot => {
                self.boot(host);
                None
            }
            Stage::Menu => match front::step(self, host) {
                // The front end has no picture of its own for this frame.
                Some(Stage::InGame) => Some(race::step(self, host).unwrap_or(Stage::InGame)),
                next => next,
            },
            Stage::InGame => race::step(self, host),
            Stage::Editor => editor::step(self, host),
            Stage::Quit => None,
        };
        if let Some(s) = next {
            self.stage = s;
        }

        // Present the finished indexed frame through the 6-bit DAC path.
        host.present(&self.fb);

        self.sound.tick();
        host.submit(&self.sound.mix_tick());

        self.frames = self.frames.wrapping_add(1);
    }

    /// Read `control.bin` (sound flag) and enter the front end.
    fn boot<H: Host>(&mut self, host: &mut H) {
        // Sound flag from control.bin (line 2 begins '1'/'A' ⇒ off). Absent ⇒ sound on.
        let sound_on = host
            .read("CONTROL.BIN")
            .and_then(|b| control::parse(&b).ok())
            .map(|c| !c.sound_disabled)
            .unwrap_or(true);
        self.sound.init(sound_on, host);
        self.fb = Framebuffer::new(SCREEN.0, SCREEN.1);
        self.booted = true;
        self.stage = Stage::Menu;
    }

    /// The sound side of a race that is about to start, and what the race has to know of it.
    pub fn start_race_sound<H: Host>(&mut self, race: &mut Race, host: &H, demo: bool, bonus: bool) {
        self.sound.demo_mode = demo;
        let ids = vehicle_params(race.track).map_or([0; 4], |v| std::array::from_fn(|c| v[5 + c] as u8));
        self.sound.start_race(race.track, ids, host);
        if bonus {
            self.sound.cd.cd_stop_music(); // only `race_start` plays the CD
            self.sound.load_bonus_sounds(host);
        }
        race.speech.off = !self.sound.can_speak();
        race.cd_music_on = self.sound.cd_music_on();
    }

    /// Silence after a race; the music from the CD fades out.
    fn end_race_sound(&mut self) {
        self.sound.stop_sounds();
        self.sound.end_race();
        (self.sound.demo_mode, self.sound.active) = (false, true); // 0x15139
    }

    /// Fill the whole framebuffer with one palette index.
    pub fn clear_fb(&mut self, index: u8) {
        for p in self.fb.pixels.iter_mut() {
            *p = index;
        }
    }
}

impl Default for HostApp {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-track sound flags `race_setup` (`0x18200`) copies into the race sound globals, one byte per
/// `track_number` (0..60), read verbatim from the binary's tables.
///
/// * [`track_skid_enabled`] — `0x82c13` (from `0x75a18`): the tyre-skid loop runs on this track.
/// * [`track_alt_collision`] — `0x82c15` (from `0x75a54`): which row of collision sounds.
/// * [`track_water`] — `0x82c73` (from `0x75a90`): water context, gating the `play_crash_sound`
///   fall/splash branches oppositely.
const TRACK_SKID_ENABLED: [u8; 60] = [
    1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1,
];
const TRACK_ALT_COLLISION: [u8; 60] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1,
];
const TRACK_WATER: [u8; 60] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1,
];

pub(crate) fn track_skid_enabled(track: u16) -> bool {
    TRACK_SKID_ENABLED.get(track as usize).copied().unwrap_or(0) != 0
}
pub(crate) fn track_alt_collision(track: u16) -> bool {
    TRACK_ALT_COLLISION.get(track as usize).copied().unwrap_or(0) != 0
}
pub(crate) fn track_water(track: u16) -> bool {
    TRACK_WATER.get(track as usize).copied().unwrap_or(0) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Controls, Framebuffer as Fb};

    /// A scripted host: no assets, no storage, records presented frames + submitted samples.
    #[derive(Default)]
    struct StubHost {
        presents: u32,
        samples: usize,
        held: u8,
    }
    impl Video for StubHost {
        fn present(&mut self, _fb: &Fb) {
            self.presents += 1;
        }
    }
    impl Audio for StubHost {
        fn sample_rate(&self) -> u32 {
            22_050
        }
        fn submit(&mut self, s: &[i16]) {
            self.samples += s.len();
        }
    }
    impl Input for StubHost {
        fn poll(&mut self) -> InputState {
            let mut st = InputState::default();
            st.controls[0] = Controls { bits: self.held };
            st
        }
    }
    impl Storage for StubHost {
        fn load(&mut self, _k: &str) -> Option<Vec<u8>> {
            None
        }
        fn save(&mut self, _k: &str, _d: &[u8]) {}
    }
    impl Assets for StubHost {
        fn read(&self, _p: &str) -> Option<Vec<u8>> {
            None
        }
        fn exists(&self, _p: &str) -> bool {
            false
        }
    }

    #[test]
    fn without_assets_the_front_end_still_runs() {
        let mut app = HostApp::new();
        let mut host = StubHost::default();
        for _ in 0..2001 {
            app.step_frame(&mut host);
        }
        assert!(app.booted && app.sound.enabled, "sound is on by default");
        assert_eq!(app.stage, Stage::Menu);
        assert_eq!(host.presents, 2001);
        assert_eq!(host.samples, (2001u64 * 15_873_000 / 59_713) as usize, "no sample is lost between ticks");
    }
}
