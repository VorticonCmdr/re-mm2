//! `MAPS/*.WRD` — track maps. Loaded by `load_track_map` (`0x107af`).
//!
//! Layout (big-endian header words, but the game reads only the low byte of each):
//! ```text
//!   0  word  width in tiles   (low byte used: b[1])
//!   2  word  height in tiles  (low byte used: b[3])
//!   4  w*h words  picture layer: tile number in the track's GRFS picture
//!      w*h words  surface layer: tile number in the track's COLLIS file
//! ```
//! Tiles are stored **by column**: index = `x * height + y`. A tile is 32×32 px; picture
//! tile `t` is at column `t % 10`, row `t / 10`. The game reads only the low byte of a
//! surface tile. Mirrors `track_map()` in `docs/tools/mm2_formats.py`.

// mm2_fn 0x107af  load_track_map
use super::{u16le, FileError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMap {
    pub width: u8,
    pub height: u8,
    /// `width * height` picture-layer tile numbers, column-major.
    pub picture: Vec<u16>,
    /// `width * height` surface-layer tile numbers, column-major.
    pub surface: Vec<u16>,
}

impl TrackMap {
    /// Tile index into a column-major layer for tile coords `(x, y)`.
    #[inline]
    pub fn index(&self, x: u16, y: u16) -> usize {
        x as usize * self.height as usize + y as usize
    }
}

pub fn parse(b: &[u8]) -> Result<TrackMap, FileError> {
    if b.len() < 4 {
        return Err(FileError::TooShort);
    }
    let width = b[1];
    let height = b[3];
    let n = width as usize * height as usize;
    let expected = 4 + 4 * n;
    if b.len() != expected {
        return Err(FileError::BadSize {
            expected,
            got: b.len(),
        });
    }
    let mut picture = Vec::with_capacity(n);
    let mut surface = Vec::with_capacity(n);
    for i in 0..n {
        picture.push(u16le(b, 4 + 2 * i));
    }
    for i in 0..n {
        surface.push(u16le(b, 4 + 2 * n + 2 * i));
    }
    Ok(TrackMap {
        width,
        height,
        picture,
        surface,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic 2×3 (w×h) WRD buffer: picture tiles 0..5, surface tiles 100..105.
    fn synth() -> Vec<u8> {
        let (w, h): (u8, u8) = (2, 3);
        let n = (w as usize) * (h as usize);
        let mut b = vec![0u8, w, 0u8, h]; // big-endian words, low byte carries value
        for i in 0..n {
            b.extend_from_slice(&(i as u16).to_le_bytes());
        }
        for i in 0..n {
            b.extend_from_slice(&((100 + i) as u16).to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_synthetic_map() {
        let m = parse(&synth()).unwrap();
        assert_eq!((m.width, m.height), (2, 3));
        assert_eq!(m.picture, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(m.surface, vec![100, 101, 102, 103, 104, 105]);
        // column-major: (x=1, y=0) -> index 1*3+0 = 3
        assert_eq!(m.index(1, 0), 3);
        assert_eq!(m.picture[m.index(1, 0)], 3);
    }

    #[test]
    fn rejects_wrong_size() {
        let mut b = synth();
        b.push(0);
        assert!(matches!(parse(&b), Err(FileError::BadSize { .. })));
    }

    #[test]
    fn rejects_short_header() {
        assert_eq!(parse(&[0, 1, 0]), Err(FileError::TooShort));
    }
}
