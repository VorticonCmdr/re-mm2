//! Write side of the two save files, `PRESENT/NVRFILE.DAT` and `PRESENT/CONRECS.DAT`.
//!
//! The game keeps both files as a verbatim copy of a memory region, so "serializing" is
//! just laying the in-memory struct back out at its documented offsets. This module is the
//! inverse of the decoders in [`super::nvrfile`] and [`super::conrecs`]; the raw bytes it
//! produces round-trip exactly through those parsers (see the tests).
//!
//! The actual disk write is REPLACE-BY-PLATFORM: the game issues DOS `int 21h` create /
//! write / close (`save_game_data` `0x1b0e4`, `save_construction_records` `0x1b031`); a
//! browser port hands the returned bytes to [`crate::platform::Storage::save`] under the
//! keys `PRESENT/NVRFILE.DAT` / `PRESENT/CONRECS.DAT`. Only the device-independent byte
//! layout lives here.

// mm2_fn 0x1b0e4  save_game_data               (writes present\nvrfile.dat, 0x410 verbatim)
// mm2_fn 0x1b031  save_construction_records     (writes present\conrecs.dat, 999*12 verbatim)
// mm2_fn 0x26844  pack_empty_record / record packer (inverse of format_time 0x2673e)
// mm2_fn 0x26d7c  clear_course_records          (two empty records into a CONRECS entry)

use super::nvrfile::Record;

/// The documented "empty" record: 4:59.98 with six blank marks (`97 3A EC BD F7 DE`).
/// What `clear_course_records` (`0x26d7c`) stores, via `pack_empty_record` over the text
/// `45999` and six blank-mark letters.
pub const EMPTY_RECORD: [u8; 6] = [0x97, 0x3A, 0xEC, 0xBD, 0xF7, 0xDE];

/// Pack a record into its six bytes — the inverse of [`Record::decode`] and a faithful
/// re-creation of the packing in `pack_empty_record`/`0x26849` (`// recreated: 0x26844`).
///
/// * `time_hundredths` — lap/race time in 1/100 s; stored as `time_hundredths / 2` in the
///   14-bit 1/50 s field, so odd values lose their last 1/100 s exactly as the game does.
/// * `driver` — 0..=15; its two high bits go to word bits 14-15, its two low bits to dword
///   bits 0-1.
/// * `letters` — six 5-bit codes, first letter first (0 = space, 1..=26 = A..=Z, 27 = mark).
///
/// Because the 48 bits of a record are fully partitioned between these fields, `pack` is an
/// exact inverse of `decode` for *every* six-byte input — `pack(decode(b)) == b`.
pub fn pack(time_hundredths: u16, driver: u8, letters: [u8; 6]) -> [u8; 6] {
    let time_1_50 = (time_hundredths / 2) & 0x3FFF;
    let word: u16 = time_1_50 | (((driver as u16) & 0x0C) << 12);
    let shifts = [27u32, 22, 17, 12, 7, 2];
    let mut dword: u32 = (driver as u32) & 3;
    for (i, sh) in shifts.into_iter().enumerate() {
        dword |= ((letters[i] as u32) & 31) << sh;
    }
    let mut out = [0u8; 6];
    out[0..2].copy_from_slice(&word.to_le_bytes());
    out[2..6].copy_from_slice(&dword.to_le_bytes());
    out
}

impl Record {
    /// Re-pack this record into six bytes from its decoded fields (not a copy of `raw`).
    /// `self.decode(...).encode()` reproduces the original bytes for any input.
    pub fn encode(&self) -> [u8; 6] {
        pack(self.time_hundredths, self.driver, self.letters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Record pack is the exact inverse of decode, for arbitrary bytes ----------------

    #[test]
    fn pack_is_inverse_of_decode() {
        // A spread of six-byte patterns, including the documented empty record.
        let samples: [[u8; 6]; 5] = [
            EMPTY_RECORD,
            [0, 0, 0, 0, 0, 0],
            [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
            [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC],
            [0x97, 0x3A, 0xEC, 0xBD, 0xF7, 0xDE],
        ];
        for s in samples {
            let r = Record::decode(&s, 0);
            assert_eq!(r.encode(), s, "pack(decode(x)) must equal x for {s:02X?}");
        }
    }

    #[test]
    fn pack_builds_the_documented_empty_record() {
        // 4:59.98 (29998 hundredths) + six blank marks (code 27) + driver 0.
        let got = pack(29998, 0, [27, 27, 27, 27, 27, 27]);
        assert_eq!(got, EMPTY_RECORD);
    }

    #[test]
    fn pack_round_trips_letters_and_driver() {
        for driver in 0u8..=15 {
            let letters = [1, 2, 3, 26, 27, 0];
            let bytes = pack(200, driver, letters);
            let r = Record::decode(&bytes, 0);
            assert_eq!(r.driver, driver);
            assert_eq!(r.letters, letters);
            assert_eq!(r.time_hundredths, 200);
        }
    }
}
