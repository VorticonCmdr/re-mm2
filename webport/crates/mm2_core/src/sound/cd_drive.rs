//! A CD drive for [`super::cd`]: it answers the driver requests of the game from the track list of
//! the player's own disc image and tells the shell which part of the image to play.
//!
//! The core never sees the audio itself. The shell reads it from the image: sectors of 2352 bytes,
//! 588 pairs of 16-bit samples each, at 44.1 kHz.

use super::cd::CdDevice;

use crate::host::TICKS_PER_1000_SECONDS;

/// Sectors per second.
const SECTORS_PER_SECOND: u32 = 75;
/// Bytes per sector of a raw image.
pub const SECTOR_BYTES: u32 = 2352;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CdTrack {
    pub number: u8,
    pub audio: bool,
    /// First sector in the image.
    pub start: u32,
}

/// What the drive plays now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CdOutput {
    /// Changes with every new start; the shell then begins at `start`.
    pub serial: u32,
    pub playing: bool,
    /// First sector to play and the one after the last.
    pub start: u32,
    pub end: u32,
    /// 0 to 255.
    pub volume: u8,
}

#[derive(Clone, Debug, Default)]
pub struct CdDrive {
    tracks: Vec<CdTrack>,
    sectors: u32,
    pub output: CdOutput,
    /// The head, in sectors times the ticks of 1000 seconds.
    head: u64,
}

const STATUS_DONE: u16 = 0x100;
const STATUS_BUSY: u16 = 0x200;
/// Red Book addresses count from two seconds before the first sector.
const LEAD_IN: u32 = 150;

impl CdDrive {
    /// Read the tracks of a `.cue` sheet for one raw image of `image_bytes`. Returns whether there
    /// is a disc with music now.
    pub fn insert(&mut self, cue: &str, image_bytes: u64) -> bool {
        self.tracks.clear();
        self.sectors = (image_bytes / SECTOR_BYTES as u64) as u32;
        let mut files = 0;
        for line in cue.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["FILE", ..] => files += 1,
                ["TRACK", number, kind] => {
                    let raw = kind == "AUDIO" || kind.ends_with("/2352");
                    let Ok(number) = number.parse() else { continue };
                    if !raw {
                        self.tracks.clear();
                        return false;
                    }
                    self.tracks.push(CdTrack { number, audio: kind == "AUDIO", start: 0 });
                }
                ["INDEX", "01", time] => {
                    if let (Some(start), Some(track)) = (parse_time(time), self.tracks.last_mut()) {
                        track.start = start;
                    }
                }
                _ => {}
            }
        }
        let ordered = self.tracks.windows(2).all(|t| t[0].start < t[1].start)
            && self.tracks.last().is_some_and(|t| t.start < self.sectors);
        if files != 1 || !ordered {
            self.tracks.clear();
        }
        self.tracks.iter().any(|t| t.audio)
    }

    pub fn tracks(&self) -> &[CdTrack] {
        &self.tracks
    }

    /// A tick passes.
    pub fn tick(&mut self) {
        if self.output.playing {
            self.head += SECTORS_PER_SECOND as u64 * 1000;
            if self.position() >= self.output.end {
                self.output.playing = false;
            }
        }
    }

    fn position(&self) -> u32 {
        (self.head / TICKS_PER_1000_SECONDS as u64) as u32
    }
}

/// `mm:ss:ff` in sectors.
fn parse_time(time: &str) -> Option<u32> {
    let mut parts = time.split(':').map(|p| p.parse::<u32>().ok());
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    Some((m * 60 + s) * SECTORS_PER_SECOND + f)
}

/// The packed address of a sector as the driver returns it: frame, second, minute, 0.
fn address(sector: u32) -> [u8; 4] {
    let at = sector + LEAD_IN;
    [(at % 75) as u8, (at / 75 % 60) as u8, (at / 4500) as u8, 0]
}

impl CdDevice for CdDrive {
    fn send_request(&mut self, req: &[u8], data: &mut [u8]) -> u16 {
        let long = |at: usize| u32::from_le_bytes([req[at], req[at + 1], req[at + 2], req[at + 3]]);
        match (req[2], data.first().copied()) {
            (0x84, _) => {
                let start = long(14).min(self.sectors);
                let end = start.saturating_add(long(18)).min(self.sectors);
                self.head = start as u64 * TICKS_PER_1000_SECONDS as u64;
                self.output = CdOutput {
                    serial: self.output.serial.wrapping_add(1),
                    playing: end > start,
                    start,
                    end,
                    volume: self.output.volume,
                };
                // Also for a track that is already over: the original asks until the drive is
                // busy, and so freezes when a pause ends after the end of the music.
                return STATUS_DONE | STATUS_BUSY;
            }
            (0x85, _) => {
                self.output.playing = false;
                return STATUS_DONE;
            }
            (3, Some(1)) => data[2..6].copy_from_slice(&self.position().to_le_bytes()),
            (3, Some(4)) => {
                for output in 0..4 {
                    (data[1 + 2 * output], data[2 + 2 * output]) = (output as u8, self.output.volume);
                }
            }
            (3, Some(10)) => {
                data[1] = self.tracks.first().map_or(0, |t| t.number);
                data[2] = self.tracks.last().map_or(0, |t| t.number);
                data[3..7].copy_from_slice(&address(self.sectors));
            }
            (3, Some(11)) => {
                if let Some(track) = self.tracks.iter().find(|t| t.number == data[1]) {
                    data[2..6].copy_from_slice(&address(track.start));
                    data[6] = if track.audio { 0 } else { 0x40 };
                }
            }
            (0xc, Some(3)) => self.output.volume = data[2],
            _ => {}
        }
        STATUS_DONE | if self.output.playing { STATUS_BUSY } else { 0 }
    }
}
