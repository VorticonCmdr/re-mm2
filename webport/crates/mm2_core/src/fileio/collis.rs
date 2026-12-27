//! `DATA/COLLIS1-3.DAT` — surface codes. 4096 bytes = 256 tiles × 16 codes. Each code
//! covers an 8×8-pixel cell; the 16 codes of a 32×32 tile are stored row by row (a 4×4
//! grid). Loaded to `surface_data` (`0xa5b4c`). Code meanings: `physics.md#surface-codes`.
//! Mirrors the size check in `mm2_formats.py`.

// mm2_fn 0xa5b4c  surface_data (load target)
use super::FileError;

pub const TILES: usize = 256;
pub const CELLS_PER_TILE: usize = 16; // 4×4 grid of 8×8 cells
pub const SIZE: usize = TILES * CELLS_PER_TILE; // 4096

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surfaces {
    /// 256 × 16 surface codes, tile-major then row-major within the tile.
    pub codes: Vec<u8>,
}

impl Surfaces {
    /// Surface code for 8×8 cell `(cx, cy)` (each 0..4) of `tile` (0..256).
    #[inline]
    pub fn code(&self, tile: u8, cx: u8, cy: u8) -> u8 {
        self.codes[tile as usize * CELLS_PER_TILE + cy as usize * 4 + cx as usize]
    }
}

pub fn parse(b: &[u8]) -> Result<Surfaces, FileError> {
    if b.len() != SIZE {
        return Err(FileError::BadSize {
            expected: SIZE,
            got: b.len(),
        });
    }
    Ok(Surfaces { codes: b.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_indexes() {
        let mut b = vec![0u8; SIZE];
        // tile 2, cell (cx=1, cy=3) -> offset 2*16 + 3*4 + 1 = 45
        b[45] = 7;
        let s = parse(&b).unwrap();
        assert_eq!(s.code(2, 1, 3), 7);
    }

    #[test]
    fn rejects_wrong_size() {
        assert!(matches!(parse(&[0; 4095]), Err(FileError::BadSize { .. })));
        assert!(matches!(parse(&[0; 4097]), Err(FileError::BadSize { .. })));
    }
}
