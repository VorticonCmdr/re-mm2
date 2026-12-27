//! Byte-exact port of the game's pseudo-random generator.
//!
//! Original: `random` @ `0x19dc2`, 3 bytes of state at `0x806c4`. Disassembly:
//! ```text
//!   al = [s0]; bl = [s1]; cl = [s2]
//!   al = (al - 1) ^ bl ; al = rol8(al,1) ; cl = ror8(cl,1)
//!   [s0] = al
//!   al = (rol8(al ^ 0xff, 1)) ^ 0x30 ^ bl
//!   [s1] = al
//!   ret = al ^ cl
//!   [s2] = cl
//! ```
//! `random_or_zero` @ `0x19df9` returns 0 while the time-trial flag (`0x81711`) is set,
//! otherwise it tail-calls `random`.
//!
//! The state is reseeded to the dword `0xE7190345` at `0x806c4` at **every race start**,
//! so a race replays identically. Little-endian, the three bytes `random` reads are
//! `s0=0x45, s1=0x03, s2=0x19` (the 4th byte `0xE7` is unused by `random`).

/// Three-byte RNG state, exactly as the original keeps it at `0x806c4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng {
    s: [u8; 3],
}

#[inline]
const fn rol8(x: u8) -> u8 {
    x.rotate_left(1)
}
#[inline]
const fn ror8(x: u8) -> u8 {
    x.rotate_right(1)
}

impl Rng {
    /// The value written at every race start (`mov dword [0x806c4], 0xE7190345`).
    pub const RACE_SEED: [u8; 3] = [0x45, 0x03, 0x19];

    /// New generator seeded as the game does at a race start.
    pub const fn new_race() -> Self {
        Rng { s: Self::RACE_SEED }
    }

    /// Construct from explicit state bytes (for diff-testing against captured state).
    pub const fn from_state(s0: u8, s1: u8, s2: u8) -> Self {
        Rng { s: [s0, s1, s2] }
    }

    /// Reseed to the race-start value.
    pub fn reseed_race(&mut self) {
        self.s = Self::RACE_SEED;
    }

    /// Current state bytes `(s0, s1, s2)` — for parity comparison with the emulator.
    pub const fn state(&self) -> (u8, u8, u8) {
        (self.s[0], self.s[1], self.s[2])
    }

    /// One step of `random` (@ `0x19dc2`); returns the byte the original leaves in `AL`.
    pub fn next_u8(&mut self) -> u8 {
        let (s0, s1, s2) = (self.s[0], self.s[1], self.s[2]);
        let a = rol8((s0.wrapping_sub(1)) ^ s1);
        let c = ror8(s2);
        self.s[0] = a;
        let a = (rol8(a ^ 0xff) ^ 0x30) ^ s1;
        self.s[1] = a;
        let ret = a ^ c;
        self.s[2] = c;
        ret
    }

    /// `random_or_zero` (@ `0x19df9`): 0 in time trial, else `next_u8()`.
    pub fn next_or_zero(&mut self, time_trial: bool) -> u8 {
        if time_trial {
            0
        } else {
            self.next_u8()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden vector derived from the disassembly at `0x19dc2`, seeded `0xE7190345`.
    /// Cross-checked against the original in DOSBox by the diff-harness (see webport/tools).
    const GOLDEN_FROM_RACE_SEED: [u8; 16] = [
        0x5d, 0x29, 0xe0, 0x50, 0x56, 0x52, 0xd9, 0xb2, 0x5d, 0x78, 0x16, 0x3a, 0x9c, 0xf2, 0x27,
        0x03,
    ];

    #[test]
    fn matches_golden_race_sequence() {
        let mut r = Rng::new_race();
        let got: Vec<u8> = (0..16).map(|_| r.next_u8()).collect();
        assert_eq!(got, GOLDEN_FROM_RACE_SEED);
    }

    #[test]
    fn reseed_restores_sequence() {
        let mut r = Rng::new_race();
        for _ in 0..100 {
            r.next_u8();
        }
        r.reseed_race();
        assert_eq!(r.next_u8(), GOLDEN_FROM_RACE_SEED[0]);
    }

    #[test]
    fn time_trial_is_zero_and_does_not_advance() {
        let mut r = Rng::new_race();
        let before = r.state();
        assert_eq!(r.next_or_zero(true), 0);
        assert_eq!(r.state(), before, "time-trial draw must not advance state");
    }
}
