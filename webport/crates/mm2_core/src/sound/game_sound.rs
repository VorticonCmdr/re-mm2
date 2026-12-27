//! What the game asks of its sound: effects, speech, the sounds of a race, songs and the two sound
//! sets, on top of the voices ([`super::mixer`]) and the song player ([`super::song`]).
//!
//! The race decides everything that depends on its random numbers and hands over a list of
//! [`SfxEvent`]s; nothing in here is read by the race.
//!
//! The *large* set (`MM2BIG.SFX`, speech included) stays loaded all the time. The *small* set is
//! loaded anew for menus, races and the bonus level. The original falls back to it when it cannot
//! get memory for the large one; here it is used when the player's files lack the large one.

use super::cd::GameCd;
use super::cd_drive::CdDrive;
use super::dispatch::{Dispatch, Routed};
use super::library::{fade_volume_steps, song_tick_divisor, SONG_IDLE_DIVISOR};
use super::mixer::{MixSample, Mixer, LOOP_PAD};
use super::song::SongPlayer;
use crate::fileio::music::{parse, ChunkKind};
use crate::host::TICKS_PER_1000_SECONDS;
use crate::platform::Assets;
use crate::sim::race::{EngineNote, SfxEvent};

// mm2_fn 0x2f660  sound_init
// mm2_fn 0x2f67c  sound_shutdown
// mm2_fn 0x30488  sound_init_devices
// mm2_fn 0x306bc  sound_reinit

/// What the Sound Blaster mixes at when the game asks for 16 kHz.
pub const MIX_RATE: i32 = 15_873;
/// `music_channels` (`0x17efc4`) and `effect_channels` (`0x65d34`).
const MUSIC_CHANNELS: i32 = 4;
const EFFECT_CHANNELS: i32 = 6;
/// The device bit of the Sound Blaster's software mixer.
const DEVICE: u32 = 0x10;
/// The song volume that opening the sound card sets (`0x30488`).
const SONG_VOLUME: i32 = 0x20;
/// Memory for one sound set, large and small (`0x30488`). A set that does not fit loses its last
/// samples: the large one its last two.
const POOL_SIZES: [usize; 2] = [4_630_000, 1_060_000];
/// Speech goes to effect channel 4 and is followed by a pause of this many ticks.
const SPEECH_CHANNEL: i32 = 4;
const SPEECH_PAUSE: u16 = 0x78;
/// Ticks from the start of the short "get ready" song to the race (`race_start`).
const GET_READY_TICKS: u64 = 0x8c;

/// Effects and music file of each set (`0x65d6c`, `0x65d4c`).
const SET_FILES: [(&str, &str); 7] = [
    ("TITLE.SFX", "TITLE.MUS"),
    ("TITLE.SFX", "PRESENT.MUS"),
    ("MM2.SFX", "GAME.MUS"),
    ("MM2.SFX", "BONUS.MUS"),
    ("TITLE.SFX", "WINGAME.MUS"),
    (LARGE_FILES[0], LARGE_FILES[1]),
    ("FMVCM.SFX", "BONUS.MUS"),
];
const LARGE_FILES: [&str; 2] = ["MM2BIG.SFX", "MM2MUS1.MUS"];
const LARGE_SET: u8 = 5;
const VIDEO_SET: u8 = 6;

/// Where `_MM2_.EXE` holds the tables of effects, 6 bytes per sound: channel, sample, period. The
/// large set's table (`0x77622`) directly follows the small set's (`0x771cc`).
const EFFECT_TABLES: std::ops::Range<usize> = 0x883cc..0x883cc + 0x456 + LARGE_EFFECTS * 6;
const LARGE_TABLE: usize = 0x456;
/// Up to the last phrase, `0x13b`.
const LARGE_EFFECTS: usize = 0x13c;

/// The last request for a sample (`0x65d40`, `0x65d44`, `0x65d48`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub channel: i32,
    pub sample: i32,
    pub period: i32,
}

/// A song that is being faded out.
struct Fade {
    steps: std::vec::IntoIter<i32>,
    /// Counts up to a step of the BIOS clock, 18.2 per second.
    clock: u32,
}

/// The sound state of the game.
pub struct GameSound {
    pub mixer: Mixer,
    pub song: SongPlayer,
    pub disp: Dispatch,
    /// Music from the CD, with its on/off and volume settings.
    pub cd: GameCd<CdDrive>,

    /// `sound_enabled` (`0x65d30`), from `CONTROL.BIN`.
    pub enabled: bool,
    /// `speech_on` (`0x17efa0`), an option.
    pub speech_on: bool,
    /// `demo_mode` (`0x82bf5`): a demo has no effects and no speech.
    pub demo_mode: bool,
    /// `0x82c1d`: off, there are no effects and no speech either.
    pub active: bool,
    /// `large_sound_set` (`0x17efcc`).
    pub large_set: bool,
    /// `current_sound_set` (`0x65d3c`).
    pub current_set: Option<u8>,

    pub request: Request,
    /// `effect_channel` (`0x8113b`): the last channel given to a sound without one of its own.
    pub effect_channel: u8,
    /// `engine_sound_on` (`0x8264d`) and `engine_sound_ids` (`0x82645`).
    pub engine_on: [bool; 4],
    pub engine_ids: [u8; 4],
    /// `skid_sound_on` (`0x82c0d`) and `skid_channel` (`0x82c0f`).
    pub skid_on: bool,
    pub skid_channel: u8,
    /// `speech_delay` (`0x82cfb`), for phrases outside the race.
    speech_delay: u16,

    effect_tables: Vec<u8>,
    fade: Option<Fade>,
    /// Ticks so far, and when the short "get ready" song started (`0x82cf1`).
    ticks: u64,
    get_ready_at: Option<u64>,
    /// Remainder of the samples per tick.
    sample_clock: u32,
    /// CD volume left while the music of a race fades out.
    cd_fade: Option<i32>,
}

impl Default for GameSound {
    fn default() -> Self {
        GameSound {
            mixer: Mixer::new((MUSIC_CHANNELS + EFFECT_CHANNELS) as usize, MIX_RATE),
            song: SongPlayer::new(),
            disp: Dispatch::new(),
            cd: GameCd::new(CdDrive::default()),
            enabled: false,
            speech_on: true,
            demo_mode: false,
            active: true,
            large_set: false,
            current_set: None,
            request: Request::default(),
            effect_channel: 0,
            engine_on: [false; 4],
            engine_ids: [0; 4],
            skid_on: false,
            skid_channel: 0,
            speech_delay: 0,
            effect_tables: Vec::new(),
            fade: None,
            ticks: 0,
            get_ready_at: None,
            sample_clock: 0,
            cd_fade: None,
        }
    }
}

impl GameSound {
    /// `sound_init` (`0x2f660`), and what `main_` presets.
    pub fn init(&mut self, enabled: bool, assets: &impl Assets) {
        self.enabled = enabled;
        self.large_set = LARGE_FILES.iter().all(|f| assets.exists(&format!("MUSIC/{f}")) || assets.exists(f));
        self.effect_tables = assets
            .read("_MM2_.EXE")
            .and_then(|exe| exe.get(EFFECT_TABLES).map(<[u8]>::to_vec))
            .unwrap_or_default();
        self.open_device();
        self.set_cd_level(if enabled { 2 } else { 0 }); // 0x10268
    }

    /// The part of opening the sound card that can be heard.
    pub fn open_device(&mut self) {
        self.mixer.init();
        for ch in 0..MUSIC_CHANNELS + EFFECT_CHANNELS {
            self.disp.map_channel(ch, DEVICE, ch as u32);
        }
        self.song.set_volume(SONG_VOLUME);
        self.fade = None;
    }

    // ── sound sets ──────────────────────────────────────────────────────────────────────────

    /// `load_sound_set` (`0x30408`): the effects file, then the music file. A file is given up at
    /// the first sample or song that finds no memory.
    // mm2_fn 0x30408
    fn load_set(&mut self, set: u8, assets: &impl Assets) {
        self.song.stop();
        self.mixer.forget_samples();
        self.disp.forget_names();
        self.song.song_table.clear();
        let mut room = POOL_SIZES[!self.large_set as usize];
        let (effects, music) = SET_FILES[set as usize];
        if self.load_file(effects, &mut room, assets).is_some() {
            self.load_file(music, &mut room, assets);
        }
        self.current_set = Some(set);
    }

    /// `sound_load_file` (`0x48500`).
    fn load_file(&mut self, name: &str, room: &mut usize, assets: &impl Assets) -> Option<()> {
        let mut take = |size: usize| {
            *room = room.checked_sub(size.next_multiple_of(4))?;
            Some(())
        };
        for chunk in parse(&read(assets, name)?).ok()?.chunks {
            match chunk.kind {
                ChunkKind::Sample(s) => {
                    let id = usize::try_from(self.disp.add_sample_name(&chunk.name)).ok()?;
                    if !self.mixer.has_sample(id + 1) {
                        take(s.length as usize + 0x18 + LOOP_PAD)?;
                        self.mixer.set_sample(id + 1, MixSample::from_chunk(&s));
                    }
                }
                ChunkKind::Song(song) => {
                    let id = usize::try_from(self.disp.add_song_name(&chunk.name)).ok()?;
                    take(chunk.length as usize)?;
                    if id == self.song.song_table.len() {
                        self.song.song_table.push(song);
                    } else {
                        self.song.song_table[id] = song;
                    }
                }
                _ => {}
            }
        }
        Some(())
    }

    /// Load the set for a purpose, unless one of `fine` is loaded: the first of them on the small
    /// set, always the same one on the large set.
    fn need_set(&mut self, fine: &[u8], assets: &impl Assets) {
        let fine = if self.large_set { &[LARGE_SET] } else { fine };
        if !self.current_set.is_some_and(|set| fine.contains(&set)) {
            self.reload_set(fine[0], assets);
        }
    }

    fn reload_set(&mut self, set: u8, assets: &impl Assets) {
        self.open_device();
        self.load_set(set, assets);
    }

    /// `load_race_sounds` (`0x2fdac`).
    // mm2_fn 0x2fdac
    pub fn load_race_sounds(&mut self, assets: &impl Assets) {
        self.need_set(&[2], assets);
    }

    /// `load_bonus_sounds` (`0x2fe40`).
    // mm2_fn 0x2fe40
    pub fn load_bonus_sounds(&mut self, assets: &impl Assets) {
        self.need_set(&[3], assets);
    }

    /// `load_video_sounds` (`0x2fed4`).
    // mm2_fn 0x2fed4
    pub fn load_video_sounds(&mut self, assets: &impl Assets) {
        self.load_set(VIDEO_SET, assets);
    }

    // ── songs ───────────────────────────────────────────────────────────────────────────────

    /// `play_music` (`0x19a43`). The large set has no songs for the playoff (`0x8b`) and the bonus
    /// level (`0xa8`).
    // mm2_fn 0x19a43
    // mm2_fn 0x2f6ac  song_title
    // mm2_fn 0x2f75c  song_ditty
    // mm2_fn 0x2f80c  song_get_ready
    // mm2_fn 0x2f8bc  song_get_ready_little
    // mm2_fn 0x2f96c  song_lost_life
    // mm2_fn 0x2fa24  song_game_over
    // mm2_fn 0x2fad4  song_playoff
    // mm2_fn 0x2fb84  song_winner
    // mm2_fn 0x2fc3c  song_bonus_level
    // mm2_fn 0x2fcec  song_win_game
    pub fn play_music(&mut self, id: u8, assets: &impl Assets) {
        if !self.enabled {
            return;
        }
        let (sets, name, repeat): (&[u8], _, _) = match id {
            0x79 => (&[0], "mm2title", true),
            0x8a => (&[1], "ditty", true),
            0x80 => (&[1], "getready", true),
            0x82 => (&[1], "getreadylittle", false),
            0x06 => (&[1, 3], "lostlife", false),
            0x09 => (&[1], "gameover", false),
            0x8b => (&[2], "playoff", true),
            0xa5 => (&[2, 3], "winner", false),
            0xa8 => (&[3], "bonuslevel", true),
            0x81 => (&[4], "wingame", false),
            _ => return,
        };
        if id == 0x81 {
            // The only song outside the large set.
            if self.current_set != Some(4) {
                self.reload_set(4, assets);
            }
        } else {
            self.need_set(sets, assets);
        }
        if id == 0x82 {
            self.get_ready_at = Some(self.ticks);
        }
        if !(self.large_set && matches!(id, 0x8b | 0xa8)) {
            self.play_song(name, repeat);
        }
    }

    /// `play_song` (`0x301e8`).
    // mm2_fn 0x301e8
    pub fn play_song(&mut self, name: &str, repeat: bool) {
        self.song.stop();
        if let Ok(id) = usize::try_from(self.disp.find_song(name)) {
            self.start_song(id, repeat);
        }
    }

    /// Play a loaded song by its number.
    pub fn start_song(&mut self, id: usize, repeat: bool) {
        let Self { song, disp, .. } = self;
        song.stop();
        if !song.prepare(id, repeat as u32) {
            return;
        }
        if let Some(state) = song.current() {
            for ch in 0..MUSIC_CHANNELS {
                state.set_channel_voice(ch as usize, ch);
            }
            state.start(|name| disp.find_sample(name));
        }
        song.playing = true;
    }

    /// `fade_song_out` (`0x30874`): one second.
    // mm2_fn 0x30874
    pub fn fade_song_out(&mut self) {
        let steps = fade_volume_steps(self.song.get_volume(), 0, 1000);
        self.fade = Some(Fade { steps: steps.into_iter(), clock: 0 });
    }

    /// Whether the short "get ready" song has played long enough for the race to begin.
    pub fn get_ready_done(&self) -> bool {
        self.get_ready_at.is_none_or(|at| self.ticks - at >= GET_READY_TICKS)
    }

    // ── effects ─────────────────────────────────────────────────────────────────────────────

    fn effect(&self, id: u16, large: bool) -> Option<Request> {
        let at = if large { LARGE_TABLE } else { 0 } + id as usize * 6;
        let row = self.effect_tables.get(at..at + 6)?;
        let word = |i: usize| u16::from_le_bytes([row[i], row[i + 1]]) as i32;
        Some(Request { channel: word(0), sample: word(2), period: word(4) })
    }

    /// `play_sfx` (`0x19954`).
    // mm2_fn 0x19954
    pub fn play_sfx(&mut self, id: u8) {
        if !self.enabled || self.demo_mode || !self.active {
            return;
        }
        let Some(request) = self.effect(id as u16, self.large_set) else {
            return;
        };
        self.request = request;
        if request.channel == 5 {
            // Channels 4 and 5 are always free, 0 to 3 unless they hold an engine. The large set
            // keeps 4 for speech.
            loop {
                self.effect_channel = (self.effect_channel + 1) % 6;
                match self.effect_channel {
                    4 if self.large_set => {}
                    c @ 0..=3 if self.engine_on[c as usize] => {}
                    _ => break,
                }
            }
            self.request.channel = self.effect_channel as i32;
        }
        self.play_request();
    }

    /// `play_sample_if_sound_on` (`0x127cd`) and its body (`0x2ff2c`).
    // mm2_fn 0x127cd
    // mm2_fn 0x2ff2c
    fn play_request(&mut self) {
        let race_set = matches!(self.current_set, Some(2 | 3));
        if self.enabled && (self.large_set || race_set || self.request.sample < 3) {
            self.play_on_channel(if self.large_set { 16 } else { 64 });
        }
    }

    fn play_on_channel(&mut self, volume: i32) {
        let Request { channel, sample, period } = self.request;
        if (0..EFFECT_CHANNELS).contains(&channel) {
            self.mixer.play_sample(channel + MUSIC_CHANNELS, sample, 0, volume, period);
        }
    }

    /// A sample outside the effect tables.
    pub fn play_sample(&mut self, channel: i32, sample: i32, period: i32) {
        self.request = Request { channel, sample, period };
        self.play_request();
    }

    /// `set_effect_pitch` (`0x2fd54`).
    // mm2_fn 0x2fd54
    // mm2_fn 0x369d3  set_engine_pitch
    pub fn set_effect_pitch(&mut self, channel: i32, period: i32) {
        (self.request.channel, self.request.period) = (channel, period);
        if (0..EFFECT_CHANNELS).contains(&channel) {
            self.mixer.set_period(channel + MUSIC_CHANNELS, period);
        }
    }

    /// `stop_effect_channel` (`0x19b2a`).
    // mm2_fn 0x19b2a
    // mm2_fn 0x369ec  stop_engine_sound
    pub fn stop_effect_channel(&mut self, channel: i32) {
        self.play_sample(channel, 0, 0x140);
    }

    /// `stop_sounds` (`0x19ab7`): all effects and speech; a song goes on.
    // mm2_fn 0x19ab7
    pub fn stop_sounds(&mut self) {
        self.engine_on = [false; 4];
        if self.enabled {
            (0..EFFECT_CHANNELS).for_each(|channel| self.stop_effect_channel(channel));
        }
    }

    /// Whether `play_speech` (`0x198b2`) says anything at all.
    pub fn can_speak(&self) -> bool {
        self.speech_on && self.enabled && !self.demo_mode && self.active && self.large_set
    }

    // mm2_fn 0x30030  play_speech_sample
    fn say(&mut self, phrase: u16) {
        if !self.can_speak() {
            return;
        }
        self.speech_delay = SPEECH_PAUSE;
        if let Some(request) = self.effect(phrase, true) {
            self.request = Request { channel: SPEECH_CHANNEL, ..request };
            self.play_on_channel(63);
        }
    }

    // ── the logo ────────────────────────────────────────────────────────────────────────────

    /// The start of `play_logo_video` (`0x3623e`). Channel 0 is kept as if an engine used it.
    pub fn start_logo(&mut self) {
        (self.demo_mode, self.active) = (false, true);
        self.engine_on[0] = true;
        self.play_logo_sound(0x7e);
    }

    /// `play_logo_sound` (`0x3649a`): on channel 4 or 5.
    // mm2_fn 0x3649a
    pub fn play_logo_sound(&mut self, id: u8) {
        if self.enabled {
            self.effect_channel = 3;
            self.play_sfx(id);
        }
    }

    /// `sslogo_sounds` (`0x36394`), by the number of pictures left.
    // mm2_fn 0x36394
    pub fn logo_sounds(&mut self, left: u32) {
        if !self.enabled {
            return;
        }
        match left {
            0x82 | 0x72 => self.play_logo_sound(0xae),
            0x7e => self.play_logo_sound(0x7f),
            0x6a => self.play_sample(0, 0x2c, 0x118),
            0x5c => self.play_logo_sound(0x6b),
            0x4f | 0x46 | 0x41 => {
                self.play_logo_sound(0x49);
                self.set_effect_pitch(0, 0x118);
            }
            0x3c | 0x36 | 0x30 | 0x2c => {
                self.play_logo_sound(0x53);
                self.set_effect_pitch(0, 0x280);
            }
            0x32 => self.stop_effect_channel(0),
            0..=0x14 => self.play_sfx(0x28 - left as u8),
            _ => {}
        }
    }

    // ── a race ──────────────────────────────────────────────────────────────────────────────

    /// The sound half of `race_start` and `race_setup` (`0x18200`): the sound set, silence, and the
    /// CD track. `engine_ids` are the vehicle's sounds, one per car.
    pub fn start_race(&mut self, track: u16, engine_ids: [u8; 4], assets: &impl Assets) {
        self.active = true;
        if self.enabled {
            self.load_race_sounds(assets);
        }
        self.engine_ids = engine_ids;
        self.engine_on = [false; 4];
        (self.skid_on, self.skid_channel) = (false, 0);
        self.speech_delay = 0;
        self.cd_fade = None;
        if !self.demo_mode {
            match track % 5 {
                0 => self.cd.cd_play_track2(),
                1 => self.cd.cd_play_track3(),
                2 => self.cd.cd_play_track4(),
                3 => self.cd.cd_play_track5(),
                _ => self.cd.cd_play_track6(),
            }
        }
    }

    /// The end of `run_race`: the CD fades out. The original stands still meanwhile.
    pub fn end_race(&mut self) {
        self.cd_fade = Some(self.cd_level_volume());
    }

    /// Play what a tick of the race asked for.
    pub fn race_events(&mut self, events: &[SfxEvent], assets: &impl Assets) {
        for &event in events {
            match event {
                SfxEvent::PlaySfx(id) => self.play_sfx(id),
                SfxEvent::PlaySpeech(phrase) => self.say(phrase),
                SfxEvent::StopSounds => self.stop_sounds(),
                SfxEvent::PlayMusic(id) => self.play_music(id, assets),
                SfxEvent::Engine { car, note } => self.engine(car as usize & 3, note),
                SfxEvent::Skid(sound) => self.skid(sound),
                SfxEvent::Pitch { channel, period } => self.set_effect_pitch(channel as i32, period as i32),
                SfxEvent::RestartEngines => self.engine_on = [false; 4],
            }
        }
    }

    /// One car of `update_engine_sounds` (`0x365f9`).
    // mm2_fn 0x365f9
    fn engine(&mut self, car: usize, note: Option<EngineNote>) {
        let id = self.engine_ids[car];
        let Some(note) = note else {
            if std::mem::take(&mut self.engine_on[car]) {
                self.stop_effect_channel(car as i32);
            }
            return;
        };
        if !std::mem::replace(&mut self.engine_on[car], true) {
            self.play_sfx(id);
        }
        if let Some(sound) = self.effect(id as u16, self.large_set) {
            self.set_effect_pitch(car as i32, engine_period(sound.period as i16, note));
        }
    }

    /// `update_skid_sound` (`0x36a47`): one squeal at a time.
    // mm2_fn 0x36a47
    // mm2_fn 0x36a0d  stop_skid_sound
    fn skid(&mut self, sound: Option<u8>) {
        if let Some(id) = sound {
            self.play_sfx(id);
            // Not always the channel just used: a sound with its own channel leaves this alone.
            self.skid_channel = self.effect_channel;
        } else if self.skid_on {
            self.stop_effect_channel(self.skid_channel as i32);
        }
        self.skid_on = sound.is_some();
    }

    /// `handle_pause` (`0x19e3f`), when the race stops.
    pub fn pause(&mut self) {
        self.cd.cd_pause_music();
        self.stop_sounds();
        self.play_sfx(0x4e);
    }

    /// Call once per tick of a pause, with the ticks since it began.
    pub fn pause_tick(&mut self, ticks: u32) {
        if matches!(ticks, 0x28 | 0x65) {
            self.stop_sounds();
        }
    }

    /// `handle_pause`, when the race goes on. In a playoff its song starts again.
    pub fn resume(&mut self, playoff: bool, assets: &impl Assets) {
        self.cd.cd_resume_music();
        self.play_sfx(0x7a);
        if playoff {
            self.play_music(0x8b, assets);
        }
    }

    // ── options ─────────────────────────────────────────────────────────────────────────────

    /// Put a disc image into the drive, given its `.cue` sheet and its size.
    pub fn insert_cd(&mut self, cue: &str, image_bytes: u64) -> bool {
        let music = self.cd.cd.device_mut().insert(cue, image_bytes);
        self.cd.cd_available = music as i32;
        music
    }

    /// `cd_volume_level` (`0x17efb0`): 0 is off, 1 loud, 3 quiet. Without sound it stays off.
    pub fn set_cd_level(&mut self, level: i32) {
        self.cd.cd_volume_level = if self.enabled { level & 3 } else { 0 };
        self.cd.cd_music_on = (self.cd.cd_volume_level != 0) as i32;
    }

    fn cd_level_volume(&self) -> i32 {
        [0x50, 0xff, 0xa0, 0x50][self.cd.cd_volume_level as usize & 3]
    }

    /// Whether races have music from the CD instead of songs. The original asks only for the
    /// setting, so with it on and no CD in the drive an early win stays without its song.
    pub fn cd_music_on(&self) -> bool {
        self.cd.cd_music_on == 1
    }

    // ── time and output ─────────────────────────────────────────────────────────────────────

    /// One tick: fades, pauses and the head of the CD drive.
    pub fn tick(&mut self) {
        self.ticks += 1;
        self.speech_delay = self.speech_delay.saturating_sub(1);
        if let Some(fade) = &mut self.fade {
            fade.clock += 18_207;
            if fade.clock >= TICKS_PER_1000_SECONDS {
                fade.clock -= TICKS_PER_1000_SECONDS;
                match fade.steps.next() {
                    Some(volume) => self.song.set_volume(volume),
                    None => self.fade = None,
                }
            }
        }
        if let Some(volume) = self.cd_fade {
            self.cd.cd_volume = volume;
            self.cd.cd_set_game_volume();
            self.cd_fade = (volume > 5).then_some(volume - 5);
            if self.cd_fade.is_none() {
                self.cd.cd_stop_music();
            }
        }
        self.cd.cd.device_mut().tick();
    }

    /// The samples of one tick, sometimes one more, so that they add up to [`MIX_RATE`].
    pub fn mix_tick(&mut self) -> Vec<i16> {
        self.sample_clock += MIX_RATE as u32 * 1000;
        let count = self.sample_clock / TICKS_PER_1000_SECONDS;
        self.sample_clock %= TICKS_PER_1000_SECONDS;
        let mut out = vec![0; count as usize];
        self.mix(&mut out);
        out
    }

    /// Fill `out`. The song player runs at its own tempo inside the mixer.
    pub fn mix(&mut self, out: &mut [i16]) {
        let Self { mixer, song, disp, .. } = self;
        mixer.fill_i16(out, |mixer| song_timer(song, disp, mixer));
    }
}

/// `song_timer_callback` (`0x4b5d0`): one step of the song. Returns the time to the next.
// mm2_fn 0x4b5d0
fn song_timer(song: &mut SongPlayer, disp: &Dispatch, mixer: &mut Mixer) -> i32 {
    let mut routed = Routed { disp, mixer };
    if song.take_stop() {
        if let Some(state) = song.current() {
            state.silence(&mut routed);
        }
        return SONG_IDLE_DIVISOR;
    }
    if !song.playing || song.current().is_none() {
        return SONG_IDLE_DIVISOR;
    }
    song.tick(&mut routed);
    song.current().map_or(SONG_IDLE_DIVISOR, |state| song_tick_divisor(state.tempo))
}

/// The pitch of an engine: higher with speed, a jump, and a little by chance.
pub fn engine_period(base: i16, note: EngineNote) -> i32 {
    let speed = note.speed as u16;
    let faster = (speed - (speed >> 2)).wrapping_add(note.jitter as u16).wrapping_add((note.height as u16) << 1);
    base.wrapping_sub(faster as i16).max(0x3c) as i32
}

/// The files are in `MUSIC\`; a player may also pick them one by one.
fn read(assets: &impl Assets, name: &str) -> Option<Vec<u8>> {
    assets.read(&format!("MUSIC/{name}")).or_else(|| assets.read(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Files(HashMap<&'static str, Vec<u8>>);
    impl Assets for Files {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.get(path).cloned()
        }
        fn exists(&self, path: &str) -> bool {
            self.0.contains_key(path)
        }
    }

    fn chunk(tag: &[u8; 4], name: &str, body: &[u8]) -> Vec<u8> {
        let mut out = tag.to_vec();
        out.extend((40 + body.len() as u32).to_le_bytes());
        out.extend(name.bytes().chain(std::iter::repeat(0)).take(32));
        out.extend(body);
        out
    }

    fn samples(names: &[&str]) -> Vec<u8> {
        let mut body = [8u32.to_le_bytes(); 2].concat(); // no loop, 8 bytes
        body.extend([40, 90, 200, 7, 80, 160, 30, 120]);
        names.iter().flat_map(|n| chunk(b"SMPL", n, &body)).collect()
    }

    /// The files of a player; sound `id` is sample `id % 3 + 1` with period `0x200 + id`, on the
    /// next free channel from 4 on.
    fn files(large: bool) -> Files {
        let mut exe = vec![0; EFFECT_TABLES.end];
        for i in 0..(EFFECT_TABLES.len() / 6) {
            let id = if i * 6 < LARGE_TABLE { i } else { i - LARGE_TABLE / 6 };
            let row = [if id < 4 { id } else { 5 }, id % 3 + 1, 0x200 + id];
            let at = EFFECT_TABLES.start + i * 6;
            exe[at..at + 6].copy_from_slice(&row.map(|w| (w as u16).to_le_bytes()).concat());
        }
        let mut song = vec![0; 0x454 - 40];
        song[..3].copy_from_slice(b"two");
        song[0x420] = 1; // one channel
        let events = [0x10, 0x81, 0x81, 0x10, 0x05, 0x14, 0];
        song[0x428] = events.len() as u8;
        song.extend(events);
        let mut music = samples(&["one", "two"]);
        music.extend(chunk(b"SONG", "mm2title", &song));
        let effects = samples(&["a", "b", "c"]);
        let mut all = HashMap::from([
            ("_MM2_.EXE", exe),
            ("MUSIC/TITLE.SFX", effects.clone()),
            ("MUSIC/TITLE.MUS", music.clone()),
            ("MUSIC/MM2.SFX", effects.clone()),
            ("MUSIC/GAME.MUS", vec![]),
        ]);
        if large {
            all.insert("MUSIC/MM2BIG.SFX", effects);
            all.insert("MUSIC/MM2MUS1.MUS", music);
        }
        Files(all)
    }

    fn game(large: bool) -> (GameSound, Files) {
        let files = files(large);
        let mut sound = GameSound::default();
        sound.init(true, &files);
        sound.load_race_sounds(&files);
        (sound, files)
    }

    #[test]
    fn a_song_brings_its_set_and_finds_its_instruments() {
        for large in [false, true] {
            let (mut sound, files) = game(large);
            sound.play_music(0x79, &files);
            assert_eq!(sound.current_set, Some(if large { 5 } else { 0 }));
            assert!(sound.song.playing);
            let state = sound.song.current().unwrap();
            assert_eq!(state.samples[1], 5, "instrument 'two' is the fifth sample");
            assert_eq!(state.chan[0].voice, 0);
        }
    }

    #[test]
    fn effects_look_for_a_channel_without_an_engine() {
        let (mut sound, _) = game(true);
        sound.engine_on = [true, true, false, false];
        let mut channels = vec![];
        for _ in 0..5 {
            sound.play_sfx(0x30);
            channels.push(sound.request.channel);
        }
        assert_eq!(channels, [2, 3, 5, 2, 3], "4 belongs to speech");
        let (mut sound, _) = game(false);
        sound.effect_channel = 3;
        sound.play_sfx(0x30);
        assert_eq!(sound.request.channel, 4);
    }

    #[test]
    fn engines_rise_with_speed_and_stop() {
        let (mut sound, files) = game(true);
        sound.engine_ids = [0, 1, 2, 3];
        let note = |speed| SfxEvent::Engine { car: 1, note: Some(EngineNote { speed, height: 0, jitter: 3 }) };
        sound.race_events(&[note(0x100)], &files);
        assert_eq!(sound.request, Request { channel: 1, sample: 2, period: 0x201 - 0xc0 - 3 });
        assert!(sound.engine_on[1] && sound.mixer.voice_vol(5) > 0);
        sound.race_events(&[note(0x300)], &files);
        assert_eq!(sound.request.period, 0x3c);
        sound.race_events(&[SfxEvent::Engine { car: 1, note: None }], &files);
        assert!(!sound.engine_on[1]);
        assert_eq!(sound.request, Request { channel: 1, sample: 0, period: 0x140 });
    }

    #[test]
    fn a_race_plays_its_cd_track_and_fades_it_out() {
        let (mut sound, files) = game(true);
        let cue = "FILE \"a.bin\" BINARY\n TRACK 01 MODE1/2352\n INDEX 01 00:00:00\n \
            TRACK 02 AUDIO\n INDEX 01 00:10:00\n TRACK 03 AUDIO\n INDEX 01 00:20:00\n";
        assert!(sound.insert_cd(cue, 2352 * 75 * 40));
        sound.start_race(6, [0; 4], &files);
        let out = sound.cd.cd.device().output;
        assert!(out.playing);
        assert_eq!((out.start, out.volume), (20 * 75, 0xa0));
        sound.end_race();
        for _ in 0..0xa0 / 5 {
            sound.tick();
        }
        assert!(!sound.cd.cd.device().output.playing);
    }

}
