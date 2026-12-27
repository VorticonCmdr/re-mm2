//! Time records: 6 bytes with the time in 1/50 second, the driver's name and number
//! (`0x2673e`-`0x26947`).

use super::*;

/// A record as the screens use it: minutes, tens of seconds, seconds, tenths, hundredths, the
/// name, the driver.
pub(super) type RecordText = [u8; 12];

/// The race records and the time trial records in the saved data; the first list runs into the
/// second one.
pub(super) const RACE_RECORDS: usize = 0x9873a;
pub(super) const TRIAL_RECORDS: usize = 0x9886a;

/// A record without a driver: 4 min 59.99 s.
const EMPTY: [u8; 6] = [4, 5, 9, 9, 9, 0];

/// `format_time` (`0x2673e`).
// mm2_fn 0x2673e
pub(super) fn unpack(r: &[u8]) -> RecordText {
    let word = u16::from_le_bytes([r[0], r[1]]);
    let mut time = (word as u32 & 0x3fff) << 1;
    let mut out = [0; 12];
    for (o, unit) in out.iter_mut().zip([6000, 1000, 100, 10, 1]) {
        *o = (time / unit) as u8;
        time %= unit;
    }
    let name = u32::from_le_bytes([r[2], r[3], r[4], r[5]]);
    for n in 0..6 {
        let c = (name >> (27 - n * 5) & 31) as u8;
        out[5 + n] = if c == 0 { b' ' } else { c + 0x40 };
    }
    out[11] = ((word >> 14) as u8) << 2 | (name & 3) as u8;
    out
}

/// `pack_record` (`0x26849`): five digits and the driver, with the driver's name.
// mm2_fn 0x26849
pub(super) fn pack(digits: &[u8; 6], name: &[u8]) -> [u8; 6] {
    let time: u32 = digits.iter().zip([6000, 1000, 100, 10, 1]).map(|(&d, u)| d as u32 * u).sum();
    let driver = digits[5] as u32;
    let word = ((time as u16) >> 1) | ((driver << 12) as u16 & 0xc000);
    let mut letters = driver & 3;
    for (n, &c) in name.iter().enumerate() {
        // Characters outside the letters spill into their neighbours, as in the original.
        let c = if c == b' ' { 0 } else { c.wrapping_sub(0x40) };
        letters |= (c as u32) << (27 - n * 5);
    }
    let (w, l) = (word.to_le_bytes(), letters.to_le_bytes());
    [w[0], w[1], l[0], l[1], l[2], l[3]]
}

impl Front {
    /// `load_game_data` (`0x1b27f`); without a complete file the original's start values.
    pub(super) async fn load_game(&mut self) {
        self.party_names = vec![0xff; 0x60];
        match self.load("nvrfile", "PRESENT/NVRFILE.DAT").await {
            Some(b) if b.len() >= SAVED_LEN => {
                self.saved.copy_from_slice(&b[..SAVED_LEN]);
                self.cd_volume = self.saved_w(0x98a02);
                for driver in 0..16 {
                    self.set_stat(driver, 4, NONE);
                    self.set_stat(driver, 5, NONE);
                }
            }
            _ => self.reset_game().await,
        }
        self.sound_switches();
    }

    /// `reset_game_data` (`0x1b160`).
    // mm2_fn 0x1b160
    async fn reset_game(&mut self) {
        self.saved[..8].copy_from_slice(b"rsahtese");
        self.set_saved(0x98618, 0);
        let empty = pack(&EMPTY, b"[[[[[[");
        for (from, count) in [(RACE_RECORDS, 29), (TRIAL_RECORDS, 27)] {
            for n in 0..count * 2 {
                let at = from - SAVED + n * 6;
                self.saved[at..at + 6].copy_from_slice(&empty);
            }
        }
        self.save("conrecs", empty.repeat(999 * 2)).await;
        let names = self.exe.bytes(0x60010, 0x60);
        self.saved[NAMES - SAVED..][..0x60].copy_from_slice(&names);
        for n in 0..0x60 {
            self.set_saved(0x9861a + n * 2, NONE);
        }
        // `create_game_data` (`0x1b08e`) signs the file.
        self.saved[0x989ee - SAVED..][..16].copy_from_slice(b"epuSnosrS ciwtfo");
        self.save_game().await;
    }

    pub(super) fn record(&self, addr: usize) -> RecordText {
        unpack(&self.saved[addr - SAVED..addr - SAVED + 6])
    }

    /// The records of the player's own courses (`present\conrecs.dat`).
    pub(super) async fn course_records(&self) -> Vec<u8> {
        let mut b = self.load("conrecs", "PRESENT/CONRECS.DAT").await.unwrap_or_default();
        b.resize(999 * 12, 0);
        b
    }
}
