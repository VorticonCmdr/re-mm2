//! `CONSTRUC/COURSxxx.DAT` (and CD `MM2CDAT/*.DAT`, `TEMP.JNK`) — construction-kit
//! courses. A `0x304C`-byte header (loaded to `0xb0354`) then a compressed tile picture.
//! Mirrors `course()` in `docs/tools/mm2_formats.py`. The road-validity walk is
//! `0x2d704` (see docs); not reproduced here (that's track logic, Phase B/E).

use super::{u16le, FileError};

/// Header size; the picture starts here.
pub const HEADER: usize = 0x304C;
/// 25×25 course squares, column-major, each 0..30.
pub const SQUARES: usize = 625;
/// Decoded tile picture: 320×1056 pixels.
pub const PICTURE: usize = 0x52800;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Course {
    pub name: String,
    pub weather: u8,
    pub engine: u16,
    pub acceleration: u8,
    pub grip: u8,
    /// Route length in squares; `0xFFFF` means not valid.
    pub length: u16,
    /// First colour set — the editor's "surface" (table `0x65462`).
    pub colours_surface: u8,
    /// Second colour set — "parallax" (table `0x654da`).
    pub colours_parallax: u8,
    /// 25×25 squares, column-major (each column top to bottom), values 0..30.
    pub squares: Vec<u8>,
    /// `true` unless the designer-photo area's first word is 0.
    pub has_preview: bool,
    /// Tile picture, decoded from the trailing *value, count* pairs.
    pub picture: Vec<u8>,
}

impl Course {
    /// Square at grid `(x, y)` (0..25), column-major as stored.
    #[inline]
    pub fn square(&self, x: u8, y: u8) -> u8 {
        self.squares[x as usize * 25 + y as usize]
    }
    /// `length == 0xFFFF` marks an invalid route.
    pub fn length_valid(&self) -> bool {
        self.length != 0xFFFF
    }
}

pub fn parse(b: &[u8]) -> Result<Course, FileError> {
    if b.len() < HEADER {
        return Err(FileError::TooShort);
    }
    let name = {
        let raw = &b[0..16];
        let s: String = raw.iter().map(|&c| c as char).collect();
        s.trim_end().to_string()
    };
    let squares = b[0x1B..0x1B + SQUARES].to_vec();
    // Designer photo at 0x244C: no preview if the first word is 0.
    let has_preview = u16le(b, 0x244C) != 0;
    // Picture: *value, count* pairs from HEADER to the end (last odd byte ignored, as oracle).
    let mut picture = Vec::with_capacity(PICTURE);
    let mut p = HEADER;
    while p + 1 < b.len() {
        let val = b[p];
        let count = b[p + 1] as usize;
        picture.extend(core::iter::repeat(val).take(count));
        p += 2;
    }
    Ok(Course {
        name,
        weather: b[0x10],
        engine: u16le(b, 0x11),
        acceleration: b[0x13],
        grip: b[0x14],
        length: u16le(b, 0x16),
        colours_surface: b[0x18],
        colours_parallax: b[0x19],
        squares,
        has_preview,
        picture,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Vec<u8> {
        let mut b = vec![0u8; HEADER];
        b[0..16].fill(b' '); // names are space-padded, as in real files
        b[0..4].copy_from_slice(b"TEST");
        b[0x10] = 2; // weather windy
        b[0x11..0x13].copy_from_slice(&600u16.to_le_bytes()); // engine
        b[0x13] = 4; // accel
        b[0x14] = 3; // grip
        b[0x16..0x18].copy_from_slice(&120u16.to_le_bytes()); // length
        b[0x18] = 5; // surface colours
        b[0x19] = 6; // parallax colours
        b[0x1B] = 0; // square 0 = start
        b[0x1B + 1] = 7; // square at (x=0,y=1)
        b[0x244C..0x244E].copy_from_slice(&1u16.to_le_bytes()); // preview present
                                                                // picture: pairs (9, 3) (4, 2) -> [9,9,9,4,4]
        b.extend_from_slice(&[9, 3, 4, 2]);
        b
    }

    #[test]
    fn parses_header_and_picture() {
        let c = parse(&synth()).unwrap();
        assert_eq!(c.name, "TEST");
        assert_eq!(c.weather, 2);
        assert_eq!(c.engine, 600);
        assert_eq!(c.acceleration, 4);
        assert_eq!(c.grip, 3);
        assert_eq!(c.length, 120);
        assert!(c.length_valid());
        assert_eq!((c.colours_surface, c.colours_parallax), (5, 6));
        assert_eq!(c.square(0, 0), 0);
        assert_eq!(c.square(0, 1), 7);
        assert!(c.has_preview);
        assert_eq!(c.picture, vec![9, 9, 9, 4, 4]);
    }

    #[test]
    fn invalid_length_and_no_preview() {
        let mut b = synth();
        b[0x16..0x18].copy_from_slice(&0xFFFFu16.to_le_bytes());
        b[0x244C..0x244E].copy_from_slice(&0u16.to_le_bytes());
        let c = parse(&b).unwrap();
        assert!(!c.length_valid());
        assert!(!c.has_preview);
    }

    #[test]
    fn rejects_short() {
        assert_eq!(parse(&[0u8; 100]), Err(FileError::TooShort));
    }
}
