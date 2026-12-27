//! `MAPS/1PLMAPS/*` — CPU direction maps. Same 4-byte header as WRD, then two layers of
//! **one byte** per tile, column-major. Mirrors `direction_map()` in `mm2_formats.py`.
//!
//! - Layer 1: the low byte of the picture tile of the same track (the game skips it).
//! - Layer 2: driving direction for CPU cars, read by `get_map_direction` (`0x35abb`).
//!   Values 1-32 → direction 0-31; 33-64 → same directions, and the CPU car lets go of
//!   the accelerator above speed 160 (on tracks 45/46 at any speed, pressing bit 1).
//!   Values above 64 are invalid (see docs bugs).

// mm2_fn 0x35abb  get_map_direction
use super::FileError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectionMap {
    pub width: u8,
    pub height: u8,
    /// Layer 1: low byte of the picture tile (unused by the game).
    pub picture_low: Vec<u8>,
    /// Layer 2: direction codes for CPU cars.
    pub direction: Vec<u8>,
}

impl DirectionMap {
    #[inline]
    pub fn index(&self, x: u16, y: u16) -> usize {
        x as usize * self.height as usize + y as usize
    }
}

pub fn parse(b: &[u8]) -> Result<DirectionMap, FileError> {
    if b.len() < 4 {
        return Err(FileError::TooShort);
    }
    let width = b[1];
    let height = b[3];
    let n = width as usize * height as usize;
    let expected = 4 + 2 * n;
    if b.len() != expected {
        return Err(FileError::BadSize {
            expected,
            got: b.len(),
        });
    }
    let picture_low = b[4..4 + n].to_vec();
    let direction = b[4 + n..4 + 2 * n].to_vec();
    Ok(DirectionMap {
        width,
        height,
        picture_low,
        direction,
    })
}

/// Decoded meaning of a direction-map cell, per `cpu-drivers.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Direction {
    /// 0-31, the compass direction to drive.
    pub dir: u8,
    /// True for values 33-64: lift off the accelerator above speed 160.
    pub lift_above_160: bool,
    /// True when the raw value is not a valid direction (>64).
    pub invalid: bool,
}

/// Interpret a raw layer-2 value. 1-32 → dir 0-31; 33-64 → dir 0-31 + lift; else invalid.
pub fn decode(raw: u8) -> Direction {
    match raw {
        1..=32 => Direction {
            dir: raw - 1,
            lift_above_160: false,
            invalid: false,
        },
        33..=64 => Direction {
            dir: raw - 33,
            lift_above_160: true,
            invalid: false,
        },
        _ => Direction {
            dir: 0,
            lift_above_160: false,
            invalid: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Vec<u8> {
        let (w, h): (u8, u8) = (2, 2);
        let n = (w * h) as usize;
        let mut b = vec![0, w, 0, h];
        b.extend((0..n).map(|i| i as u8)); // picture_low
        b.extend([1u8, 32, 33, 65]); // direction raws
        b
    }

    #[test]
    fn parses_layers() {
        let m = parse(&synth()).unwrap();
        assert_eq!((m.width, m.height), (2, 2));
        assert_eq!(m.picture_low, vec![0, 1, 2, 3]);
        assert_eq!(m.direction, vec![1, 32, 33, 65]);
    }

    #[test]
    fn decodes_direction_codes() {
        assert_eq!(decode(1), Direction { dir: 0, lift_above_160: false, invalid: false });
        assert_eq!(decode(32), Direction { dir: 31, lift_above_160: false, invalid: false });
        assert_eq!(decode(33), Direction { dir: 0, lift_above_160: true, invalid: false });
        assert_eq!(decode(64), Direction { dir: 31, lift_above_160: true, invalid: false });
        assert!(decode(65).invalid);
        assert!(decode(0).invalid);
    }

    #[test]
    fn rejects_wrong_size() {
        let mut b = synth();
        b.pop();
        assert!(matches!(parse(&b), Err(FileError::BadSize { .. })));
    }
}
