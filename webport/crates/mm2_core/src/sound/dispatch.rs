//! The device-independent sound dispatch layer, ported from the portable parts of
//! `docs/tools/compiler/recreated/sound1.cpp` and `sound3.cpp`: the logical→voice channel
//! map, the sample/song name tables used for sample selection, and the quality→rate table.
//!
//! The original routes each logical channel through `channel_map[ch] = (device, value)` to
//! whichever card owns it (GUS / Sound Blaster / PC speaker / software mixer). Only the
//! software-mixer devices (`4` and `0x10`) are portable; the per-card hardware paths are
//! REPLACE-BY-PLATFORM. [`Routed`] implements [`SoundSink`] by sending those software-mixer
//! channels to the [`Mixer`] and dropping the rest.

use super::mixer::Mixer;
use super::song::SoundSink;

/// Device bitmask for the two software-mixer back-ends (`4` = GUS-mixer, `0x10` = SB-mixer).
/// Both forward to the same [`Mixer`] in `mixer.cpp`.
pub const DEV_SOFTWARE_MIX: u32 = 0x4 | 0x10;

/// One channel-map slot (`struct chan { dev; val; }`). `val` is the mixer voice for a
/// software-mixer channel; `val == 0xffff_ffff` is the "no voice" default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chan {
    pub dev: u32,
    pub val: u32,
}

/// Dispatch state: the channel map, the set of open devices, and the name tables.
pub struct Dispatch {
    pub channel_map: [Chan; 64],
    pub open_devices: u32,
    sample_names: Vec<String>,
    song_names: Vec<String>,
}

impl Default for Dispatch {
    fn default() -> Self {
        Dispatch::new()
    }
}

impl Dispatch {
    pub fn new() -> Dispatch {
        let mut d = Dispatch {
            channel_map: [Chan {
                dev: 0,
                val: 0xffff_ffff,
            }; 64],
            open_devices: DEV_SOFTWARE_MIX,
            sample_names: Vec::new(),
            song_names: Vec::new(),
        };
        d.clear_channel_map();
        d
    }

    // mm2_fn 0x47c40  sound_clear_channel_map
    pub fn clear_channel_map(&mut self) {
        for c in self.channel_map.iter_mut() {
            c.dev = 0;
            c.val = 0xffff_ffff;
        }
    }

    // mm2_fn 0x48b70  sound_map_channel: bind logical channel `ch` → (device, value).
    pub fn map_channel(&mut self, ch: i32, dev: u32, val: u32) -> bool {
        if dev & dev.wrapping_sub(1) != 0 {
            return false; // must be a single device bit
        }
        if !(0..0x40).contains(&ch) {
            return false;
        }
        self.channel_map[ch as usize] = Chan { dev, val };
        true
    }

    // mm2_fn 0x48d50  sound_add_sample_name: find or append; index, or -6 when full (0x180).
    pub fn add_sample_name(&mut self, name: &str) -> i32 {
        if let Some(i) = self.sample_names.iter().position(|n| n == name) {
            return i as i32;
        }
        if self.sample_names.len() >= 0x180 {
            return -6;
        }
        self.sample_names.push(name.to_string());
        (self.sample_names.len() - 1) as i32
    }

    // mm2_fn 0x48de0  sound_find_sample: 0-based index, or -8 when absent.
    pub fn find_sample(&self, name: &str) -> i32 {
        self.sample_names
            .iter()
            .position(|n| n == name)
            .map_or(-8, |i| i as i32)
    }

    // mm2_fn 0x48e30  sound_add_song_name: find or append; index, or -7 when full (0x30).
    pub fn add_song_name(&mut self, name: &str) -> i32 {
        if let Some(i) = self.song_names.iter().position(|n| n == name) {
            return i as i32;
        }
        if self.song_names.len() >= 0x30 {
            return -7;
        }
        self.song_names.push(name.to_string());
        (self.song_names.len() - 1) as i32
    }

    // mm2_fn 0x48ec0  sound_find_song: 0-based index, or -9 when absent.
    pub fn find_song(&self, name: &str) -> i32 {
        self.song_names.iter().position(|n| n == name).map_or(-9, |i| i as i32)
    }

    /// The name tables half of `sound_unload_all` (`0x48aa0`).
    pub fn forget_names(&mut self) {
        self.sample_names.clear();
        self.song_names.clear();
    }

    fn software_dev(&self, ch: i32) -> Option<u32> {
        if !(0..0x40).contains(&ch) {
            return None;
        }
        let dev = self.channel_map[ch as usize].dev & self.open_devices;
        if dev & DEV_SOFTWARE_MIX != 0 {
            Some(self.channel_map[ch as usize].val)
        } else {
            None
        }
    }
}

/// Transient binding of a [`Dispatch`] and a [`Mixer`] that implements [`SoundSink`]: the
/// player drives this during a tick, and software-mixer channels reach the mixer while
/// hardware channels are ignored (their drivers are REPLACE-BY-PLATFORM).
pub struct Routed<'a> {
    pub disp: &'a Dispatch,
    pub mixer: &'a mut Mixer,
}

impl SoundSink for Routed<'_> {
    // mm2_fn 0x47d60  sound_set_period
    fn set_period(&mut self, ch: i32, period: u32) {
        if let Some(v) = self.disp.software_dev(ch) {
            self.mixer.set_period(v as i32, period as i32);
        }
    }
    // mm2_fn 0x47dc0  sound_set_volume
    fn set_volume(&mut self, ch: i32, vol: u32) {
        if let Some(v) = self.disp.software_dev(ch) {
            self.mixer.set_volume(v as i32, vol as i32);
        }
    }
    // mm2_fn 0x47e60  sound_play_from
    fn play_from(&mut self, ch: i32, sample: u32, start: u32, vol: u32, period: u32) {
        if let Some(v) = self.disp.software_dev(ch) {
            self.mixer
                .play_sample(v as i32, sample as i32, start as i32, vol as i32, period as i32);
        }
    }
    // mm2_fn 0x47ee0  sound_change_voice
    fn change_voice(&mut self, ch: i32, sample: u32, vol: u32, period: u32) {
        if let Some(v) = self.disp.software_dev(ch) {
            self.mixer
                .change_sample(v as i32, sample as i32, vol as i32, period as i32);
        }
    }
}
