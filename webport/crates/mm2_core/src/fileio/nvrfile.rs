//! `PRESENT/NVRFILE.DAT` — the player's saved data: options, drivers and records.
//! `0x410` bytes, a verbatim copy of memory from `saved_data` (`0x98610`). Loaded by
//! `load_game_data` (`0x1b27f`) and written by `save_game_data` (`0x1b0e4`). Mirrors the
//! `save` command (and `record()`) in `docs/tools/mm2_formats.py`.
//!
//! The layout (see `docs/file-formats.md`) carries a famous bug: the first record table is
//! written/read as 29 entries (348 bytes) but the second table starts after only 304
//! bytes, so the two overlap. We expose both tables at their documented offsets without
//! "fixing" that — the point is byte-faithfulness, overlap included.

// mm2_fn 0x1b27f  load_game_data
// mm2_fn 0x1b0e4  save_game_data
use super::{u16le, u32le, FileError};

/// Expected file size (`0x410`).
pub const SIZE: usize = 0x410;
/// The 8-byte magic mark at offset 0.
pub const MARK: &[u8; 8] = b"rsahtese";
/// Number of driver slots.
pub const DRIVERS: usize = 16;
/// Records in the first (lap) table — 29 tracks × 2 records each (the overlapping table).
pub const LAP_RECORDS: usize = 58;
/// Records in the time-trial table — 27 tracks × 2 records each.
pub const TIME_TRIAL_RECORDS: usize = 54;

/// One record, six bytes. Format shared with `CONRECS.DAT`; read by `format_time`
/// (`0x2673e`), written by `0x26844`/`0x26849`.
///
/// Bit layout: word bits 0-13 = time in 1/50 s, word bits 14-15 = upper two bits of the
/// driver number; dword bits 2-31 = six 5-bit letters (first letter on top), dword bits
/// 0-1 = lower two bits of the driver number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// The six raw bytes, as stored.
    pub raw: [u8; 6],
    /// Lap/race time in hundredths of a second (the 1/50 s field × 2).
    pub time_hundredths: u16,
    /// Driver number, 0..=15.
    pub driver: u8,
    /// Six letter codes, first letter first: 0 = space, 1..=26 = A..=Z, 27 = blank mark.
    pub letters: [u8; 6],
}

impl Record {
    /// Decode a record from six bytes at `off`. Mirrors `record()` in the oracle.
    pub fn decode(b: &[u8], off: usize) -> Record {
        let t = u16le(b, off);
        let n = u32le(b, off + 2);
        let time_hundredths = (t & 0x3FFF).wrapping_mul(2);
        let driver = (((t >> 14) << 2) | (n & 3) as u16) as u8;
        let mut letters = [0u8; 6];
        for (i, shift) in [27u32, 22, 17, 12, 7, 2].into_iter().enumerate() {
            letters[i] = ((n >> shift) & 31) as u8;
        }
        let mut raw = [0u8; 6];
        raw.copy_from_slice(&b[off..off + 6]);
        Record {
            raw,
            time_hundredths,
            driver,
            letters,
        }
    }

}

/// One driver slot, six words. `0xFF..` means "no value yet".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverEntry {
    /// 1-player challenge: highest level reached (25 = finished).
    pub challenge_level: u16,
    /// 1-player head-to-head: highest level reached (25 = finished).
    pub head_to_head_level: u16,
    /// Super league: best division reached (4 = lowest, 1 = top, 0 = won).
    pub league_division: u16,
    /// Super league: seasons needed for that result (≤ 99, fewer is better).
    pub league_seasons: u16,
    /// Points from multi-player games (see docs). Can reach 255, which reads as "none".
    pub points: u16,
    /// Multi-player games counted; stops at 99.
    pub games: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveData {
    /// Highest level reached, for the (cosmetic) time-trial track lock.
    pub highest_level: u16,
    /// 16 driver slots.
    pub drivers: [DriverEntry; DRIVERS],
    /// 16 driver names, six bytes each, space-padded.
    pub driver_names: [String; DRIVERS],
    /// First (lap) record table — 58 records; overlaps the time-trial table (see docs bug).
    pub lap_records: Vec<Record>,
    /// Time-trial records — 54 records, order of the track list at `0x600bc`.
    pub time_trial_records: Vec<Record>,
    /// Controls for 1, 2, 3 and 4 players (`0x400`); 1 = joystick in the 1-player slot.
    pub controls: [u16; 4],
    /// Screen width and height (`0x408`).
    pub screen_width: u16,
    pub screen_height: u16,
    /// Frame-rate mode (`0x40C`).
    pub frame_rate_mode: u8,
    /// CD-music setting, a copy of `0x17efb4` (`0x3EE`).
    pub cd_music: u32,
    /// CD volume (`0x3F2`).
    pub cd_volume: u32,
}

pub fn parse(b: &[u8]) -> Result<SaveData, FileError> {
    if b.len() != SIZE {
        return Err(FileError::BadSize {
            expected: SIZE,
            got: b.len(),
        });
    }
    if &b[0..8] != MARK {
        return Err(FileError::Invalid("bad NVRFILE mark"));
    }
    let highest_level = u16le(b, 0x08);

    let mut drivers = [DriverEntry {
        challenge_level: 0,
        head_to_head_level: 0,
        league_division: 0,
        league_seasons: 0,
        points: 0,
        games: 0,
    }; DRIVERS];
    for (i, d) in drivers.iter_mut().enumerate() {
        let o = 0x0A + 12 * i;
        *d = DriverEntry {
            challenge_level: u16le(b, o),
            head_to_head_level: u16le(b, o + 2),
            league_division: u16le(b, o + 4),
            league_seasons: u16le(b, o + 6),
            points: u16le(b, o + 8),
            games: u16le(b, o + 10),
        };
    }

    let driver_names: [String; DRIVERS] = core::array::from_fn(|i| {
        let o = 0xCA + 6 * i;
        b[o..o + 6].iter().map(|&c| c as char).collect()
    });

    let lap_records = (0..LAP_RECORDS)
        .map(|i| Record::decode(b, 0x12A + 6 * i))
        .collect();
    let time_trial_records = (0..TIME_TRIAL_RECORDS)
        .map(|i| Record::decode(b, 0x25A + 6 * i))
        .collect();

    Ok(SaveData {
        highest_level,
        drivers,
        driver_names,
        lap_records,
        time_trial_records,
        controls: [
            u16le(b, 0x400),
            u16le(b, 0x402),
            u16le(b, 0x404),
            u16le(b, 0x406),
        ],
        screen_width: u16le(b, 0x408),
        screen_height: u16le(b, 0x40A),
        frame_rate_mode: b[0x40C],
        cd_music: u32le(b, 0x3EE),
        cd_volume: u32le(b, 0x3F2),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Vec<u8> {
        let mut b = vec![0u8; SIZE];
        b[0..8].copy_from_slice(MARK);
        b[0x08..0x0A].copy_from_slice(&7u16.to_le_bytes()); // highest level
                                                            // driver 0: known six words
        for (i, v) in [25u16, 25, 1, 42, 255, 99].into_iter().enumerate() {
            b[0x0A + 2 * i..0x0C + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        b[0xCA..0xD0].copy_from_slice(b"ALICE "); // driver name 0, space-padded
                                                  // the "empty record" from the docs at the start of the lap table
        b[0x12A..0x130].copy_from_slice(&[0x97, 0x3A, 0xEC, 0xBD, 0xF7, 0xDE]);
        b[0x400..0x402].copy_from_slice(&1u16.to_le_bytes()); // p1 controls = joystick
        b[0x408..0x40A].copy_from_slice(&320u16.to_le_bytes());
        b[0x40A..0x40C].copy_from_slice(&240u16.to_le_bytes());
        b[0x40C] = 2;
        b[0x3EE..0x3F2].copy_from_slice(&1u32.to_le_bytes());
        b[0x3F2..0x3F6].copy_from_slice(&200u32.to_le_bytes());
        b
    }

    #[test]
    fn parses_header_drivers_and_options() {
        let s = parse(&synth()).unwrap();
        assert_eq!(s.highest_level, 7);
        assert_eq!(s.drivers[0].challenge_level, 25);
        assert_eq!(s.drivers[0].head_to_head_level, 25);
        assert_eq!(s.drivers[0].league_division, 1);
        assert_eq!(s.drivers[0].league_seasons, 42);
        assert_eq!(s.drivers[0].points, 255);
        assert_eq!(s.drivers[0].games, 99);
        assert_eq!(s.driver_names[0], "ALICE ");
        assert_eq!(s.controls, [1, 0, 0, 0]);
        assert_eq!((s.screen_width, s.screen_height), (320, 240));
        assert_eq!(s.frame_rate_mode, 2);
        assert_eq!(s.cd_music, 1);
        assert_eq!(s.cd_volume, 200);
        assert_eq!(s.lap_records.len(), LAP_RECORDS);
        assert_eq!(s.time_trial_records.len(), TIME_TRIAL_RECORDS);
    }

    #[test]
    fn rejects_bad_mark_and_size() {
        let mut b = synth();
        b[0] = b'x';
        assert_eq!(parse(&b), Err(FileError::Invalid("bad NVRFILE mark")));
        assert!(matches!(parse(&[0u8; 100]), Err(FileError::BadSize { .. })));
    }
}
