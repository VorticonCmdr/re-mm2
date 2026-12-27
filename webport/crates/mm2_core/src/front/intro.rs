//! From the start to the main menu: videos, logo, credits, and the demo that shows them again
//! (`0x1033f`-`0x1056e`, `0x1aba4`-`0x1b030`, `0x3623e`-`0x36499`).

use super::*;
use crate::video::{decode_logo, decode_zlo};

const CM_VIDEO: usize = 0x60b03;
const SCC_VIDEO: usize = 0x60b11;
const SCG_VIDEO: usize = 0x60b20;
const SCI_VIDEO: usize = 0x60b2f;

impl Front {
    /// `game_main` (`0x1033f`). The next steps of the original have no counterpart here: the
    /// mouse, and `parse_config_sys` with its warning about EMM386.
    // mm2_fn 0x1033f
    pub(super) async fn game_main(&mut self) -> Flow {
        let videos = !self.options.skip_videos;
        self.host(|l| l.moment = Moment::Intro);
        self.emit(FrontSound::VideoSounds);
        self.emit(FrontSound::Sample(0, 1, 0xfe));
        self.emit(FrontSound::Sample(1, 2, 0x11d));
        if videos {
            self.codemasters_video().await;
        }
        for _ in 0..100 {
            self.wait().await;
        }
        self.emit(FrontSound::FadeSong);
        if videos {
            self.emit(FrontSound::RaceSounds); // 0x36239
            self.logo().await;
            self.video(SCI_VIDEO).await;
        }
        self.host(|l| l.moment = Moment::Menus);
        if &self.saved[..8] != b"rsahtese" {
            self.load_game().await;
        }
        let size = (self.saved_w(0x98a18) as u16, self.saved_w(0x98a1a) as u16);
        if self.saved[0x98a1c - SAVED] > 1 || !setup_menus::SIZES.contains(&size) {
            self.screen_size_menu().await;
        }
        self.late_panning = self.saved[0x98a1c - SAVED];
        self.main_loop().await
    }

    /// `play_codemasters_video` (`0x1aba4`): 3 ticks for each frame.
    // mm2_fn 0x1aba4
    async fn codemasters_video(&mut self) {
        self.play(CM_VIDEO, false, 3).await;
    }

    /// `play_sci_video` (`0x1aced`) and the two others: 6 ticks for each frame.
    // mm2_fn 0x1aced
    async fn video(&mut self, name: usize) {
        self.play(name, true, 6).await;
    }

    async fn play(&mut self, name: usize, wide: bool, ticks: u32) {
        let path = self.exe.name(name);
        let path = path.trim_start_matches("z:\\");
        let file = self.read(path).await;
        if let Some(file) = &file {
            let memory = &mut self.s.sheet.px;
            let n = file.len().min(memory.len());
            memory[..n].copy_from_slice(&file[..n]);
        }
        let video = file.and_then(|b| decode_zlo(&b, wide).ok());
        self.open_screen().await;
        let Some(video) = video else { return };
        self.s.height = 240;
        // The file has blue first.
        for (now, bgr) in self.s.palette_now.chunks_exact_mut(3).zip(video.palette.chunks_exact(3)) {
            now.copy_from_slice(&[bgr[2] >> 2, bgr[1] >> 2, bgr[0] >> 2]);
        }
        self.s.palette_changed();
        let mut address = 0x5000;
        for (n, pixels) in video.frames.iter().enumerate() {
            if !wide && matches!(n + 1, 0x37 | 0x38) && !self.demo_mode {
                self.emit(FrontSound::Sample(3, 3, 0x7f));
            }
            self.s.pixels_to(address, pixels);
            self.s.start = address;
            address = if address + 0x5000 < 0xf000 { address + 0x5000 } else { 0 };
            for _ in 0..ticks {
                self.wait().await;
            }
        }
    }

    /// `play_logo_video` (`0x3623e`).
    // mm2_fn 0x3623e
    async fn logo(&mut self) {
        self.s.fill(0);
        let frames = self.read(&self.exe.name(0x7d1f2)).await.and_then(|b| decode_logo(&b).ok());
        self.open_screen().await;
        self.demo_mode = false;
        self.effects = true;
        self.s.fill(0x3f);
        let Some(frames) = frames.filter(|f| !f.is_empty()) else { return };
        for (now, rgb) in self.s.palette_now.chunks_exact_mut(3).zip(frames[0].palette.iter().flatten()) {
            now.copy_from_slice(&[rgb[0] >> 2, rgb[1] >> 2, rgb[2] >> 2]);
        }
        // Always 68 lines, from line 64.
        let draw = |f: &mut Self, page: usize, n: usize| {
            let pixels = &frames[if n < frames.len() { n } else { 0 }].pixels;
            f.s.pixels_to(page + 0x1400, &pixels[..pixels.len().min(320 * 68)]);
        };
        draw(self, 0, 0);
        self.s.blank_palette();
        self.emit(FrontSound::LogoStart);
        let mut second = false;
        for n in 0..0x88 {
            self.logo_sounds(0x88 - n as i32);
            for _ in 0..3 {
                self.credits_frame(second).await;
            }
            second = n % 2 == 0;
            // Drawn on the page that is shown next.
            if second {
                draw(self, 0x4800, n + 1);
            } else {
                draw(self, 0, n + 1);
            }
        }
        for ticks in [10, 80] {
            self.logo_sound(0x56);
            for _ in 0..ticks {
                self.wait().await;
            }
        }
    }

    /// `play_logo_sound` (`0x3649a`).
    fn logo_sound(&mut self, id: u8) {
        self.emit(FrontSound::Logo(id));
    }

    /// `sslogo_sounds` (`0x36394`): what is heard with `left` frames to go.
    // mm2_fn 0x36394
    fn logo_sounds(&mut self, left: i32) {
        match left {
            0x82 | 0x72 => self.logo_sound(0xae),
            0x7e => self.logo_sound(0x7f),
            0x6a => self.emit(FrontSound::Sample(0, 0x2c, 0x118)),
            0x5c => self.logo_sound(0x6b),
            0x4f | 0x46 | 0x41 => {
                self.logo_sound(0x49);
                self.emit(FrontSound::Pitch(0, 0x118));
            }
            0x3c | 0x36 | 0x30 | 0x2c => {
                self.logo_sound(0x53);
                self.emit(FrontSound::Pitch(0, 0x280));
            }
            0x32 => self.emit(FrontSound::Sample(0, 0, 0x140)),
            ..=0x14 => self.sfx(0x28 - left as u8),
            _ => {}
        }
    }

    /// `credits_frame` (`0x1aea7`): shows one of the two pages without the menus' page change.
    // mm2_fn 0x1aea7
    async fn credits_frame(&mut self, second: bool) {
        self.s.start = if second { 0x4800 } else { 0 };
        self.wait().await;
        self.s.tick += 1;
        self.read_keys();
    }

    /// `show_credits` (`0x1adea`): two pictures, until any key.
    // mm2_fn 0x1adea
    async fn credits(&mut self) {
        self.open_screen().await;
        for (name, page) in [(0x610df, 0), (0x610f3, 0x4800)] {
            self.load_pcx(name).await;
            self.s.use_colours(0, 0xa0);
            self.s.picture_to(page, false);
        }
        self.s.tick = 0;
        self.s.blank_palette();
        let (mut second, mut time) = (false, 0);
        loop {
            self.credits_frame(second).await;
            if self.s.tick & 0x3f == 0 {
                time += 1;
            }
            if time == 6 {
                let colours = self.s.palette_now;
                // Kept in `encoded_text`, which is too short: the end lands in `0x82ab7`.
                self.waited = i16::from_le_bytes([colours[0x27c], colours[0x27d]]) as i32;
                self.fade_out_palette().await;
                self.s.dac = [0; 768];
                self.s.palette_now = colours;
                self.s.blank_palette();
                second = true;
                time += 1;
            }
            if time == 13 || self.keys != 0 {
                return;
            }
        }
    }

    /// `start_demo` (`0x1aed1`): twelve entries, races and videos in turn.
    // mm2_fn 0x1aed1
    pub(super) async fn start_demo(&mut self) {
        self.demo_mode = true;
        self.demo_ran = true;
        self.demo_number = (self.demo_number + 1) % 12;
        match self.exe.i(0x6358c + self.demo_number as usize * 2) {
            0xc8 => self.video(SCC_VIDEO).await,
            0xc9 => self.video(SCG_VIDEO).await,
            0xca => self.video(SCI_VIDEO).await,
            0xff => {
                self.codemasters_video().await;
                self.logo().await;
                self.credits().await;
            }
            race => self.demo_race(race).await,
        }
        if self.keys != 0 {
            self.demo_ran = false;
        }
        self.demo_mode = false;
        self.demo_frames = 0;
    }

    /// A challenge race with all four cars driven by the computer, after its title screen.
    async fn demo_race(&mut self, race: i32) {
        self.race_kind = 4;
        self.challenge_race(race);
        self.demo_frames = 0x78;
        self.track_intro().await;
        if self.demo_frames != 0 {
            return;
        }
        let humans = std::mem::replace(&mut self.humans, 1);
        self.against_cpu = false;
        self.demo_frames = 0x28a;
        self.race().await;
        self.humans = humans;
    }
}
