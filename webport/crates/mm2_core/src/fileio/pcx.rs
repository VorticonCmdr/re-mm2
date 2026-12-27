//! `*.PCX` pictures (GRFS track tiles, SPRITES, PRESENT). Ordinary 8-bit PCX: 128-byte
//! header, PCX run-length data, a `0x0C` marker, then a 768-byte (256×RGB) palette.
//! Mirrors `pcx()` + `rle()` in `docs/tools/mm2_formats.py`. GRFS pictures pack track
//! tiles 10 per row (tile 32×32).
//!
//! Palette bytes are the raw 8-bit values from the file; conversion to VGA 6-bit DAC
//! values (0..=63) is a rendering concern, done when the palette is uploaded.

use super::{u16le, FileError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    /// `width * height` palette indices (row padding past `width` trimmed).
    pub pixels: Vec<u8>,
    /// 256 × RGB, raw 8-bit from the file's trailing palette.
    pub palette: [[u8; 3]; 256],
}

/// PCX run-length decode of `want` bytes starting at `p`. Returns (bytes, next position).
/// Shared with the logo animation (`logo.rs`), which uses the identical PCX run code.
pub(crate) fn rle(b: &[u8], mut p: usize, want: usize) -> Result<(Vec<u8>, usize), FileError> {
    let mut out = Vec::with_capacity(want);
    while out.len() < want {
        if p >= b.len() {
            return Err(FileError::TooShort);
        }
        let v = b[p];
        p += 1;
        if v >= 0xC0 {
            if p >= b.len() {
                return Err(FileError::TooShort);
            }
            let count = (v & 0x3F) as usize;
            let val = b[p];
            p += 1;
            out.extend(core::iter::repeat(val).take(count));
        } else {
            out.push(v);
        }
    }
    Ok((out, p))
}

pub fn parse(b: &[u8]) -> Result<Picture, FileError> {
    if b.len() < 128 + 1 + 768 {
        return Err(FileError::TooShort);
    }
    // Header fields.
    let x0 = u16le(b, 4);
    let y0 = u16le(b, 6);
    let x1 = u16le(b, 8);
    let y1 = u16le(b, 10);
    let width = x1.wrapping_sub(x0).wrapping_add(1);
    let height = y1.wrapping_sub(y0).wrapping_add(1);
    let line = u16le(b, 66) as usize;
    let raw_len = line * height as usize;
    let (raw, _) = rle(b, 128, raw_len)?;
    if raw.len() != raw_len {
        return Err(FileError::BadSize {
            expected: raw_len,
            got: raw.len(),
        });
    }
    // Trim each scanline's padding past `width`.
    let w = width as usize;
    let mut pixels = Vec::with_capacity(w * height as usize);
    for y in 0..height as usize {
        pixels.extend_from_slice(&raw[y * line..y * line + w]);
    }
    // Trailing 768-byte palette.
    let pal_start = b.len() - 768;
    let mut palette = [[0u8; 3]; 256];
    for (i, px) in palette.iter_mut().enumerate() {
        let o = pal_start + i * 3;
        *px = [b[o], b[o + 1], b[o + 2]];
    }
    Ok(Picture {
        width,
        height,
        pixels,
        palette,
    })
}

/// The two sanity marks the oracle (`c_pcx`) checks: id byte `0x0A`, palette mark `0x0C`.
pub fn has_valid_marks(b: &[u8]) -> bool {
    b.len() >= 769 && b[0] == 0x0A && b[b.len() - 769] == 0x0C
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic 2×2 8-bit PCX, line=2, pixels [1,2,3,4], a known palette.
    fn synth() -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[0] = 0x0A; // id
        b[1] = 5; // version
        b[2] = 1; // encoding = RLE
        b[3] = 8; // bpp
                  // window 0,0,1,1 -> w=2 h=2
        b[4..6].copy_from_slice(&0u16.to_le_bytes());
        b[6..8].copy_from_slice(&0u16.to_le_bytes());
        b[8..10].copy_from_slice(&1u16.to_le_bytes());
        b[10..12].copy_from_slice(&1u16.to_le_bytes());
        b[66..68].copy_from_slice(&2u16.to_le_bytes()); // bytes per line
                                                        // RLE data: 4 literal bytes (all < 0xC0)
        b.extend_from_slice(&[1, 2, 3, 4]);
        b.push(0x0C); // palette mark
        let mut pal = vec![0u8; 768];
        pal[0] = 10;
        pal[1] = 20;
        pal[2] = 30; // colour 0
        pal[765] = 7;
        pal[766] = 8;
        pal[767] = 9; // colour 255
        b.extend_from_slice(&pal);
        b
    }

    #[test]
    fn decodes_synthetic_pcx() {
        let b = synth();
        assert!(has_valid_marks(&b));
        let p = parse(&b).unwrap();
        assert_eq!((p.width, p.height), (2, 2));
        assert_eq!(p.pixels, vec![1, 2, 3, 4]);
        assert_eq!(p.palette[0], [10, 20, 30]);
        assert_eq!(p.palette[255], [7, 8, 9]);
    }

    #[test]
    fn decodes_rle_runs() {
        // row of 4 bytes of value 9, line=4, 1 row -> RLE 0xC4, 0x09
        let mut b = vec![0u8; 128];
        b[0] = 0x0A;
        b[8..10].copy_from_slice(&3u16.to_le_bytes()); // x1=3 -> w=4
        b[10..12].copy_from_slice(&0u16.to_le_bytes()); // y1=0 -> h=1
        b[66..68].copy_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&[0xC4, 0x09]);
        b.push(0x0C);
        b.extend_from_slice(&vec![0u8; 768]);
        let p = parse(&b).unwrap();
        assert_eq!(p.pixels, vec![9, 9, 9, 9]);
    }

    #[test]
    fn rejects_truncated() {
        assert_eq!(parse(&[0u8; 100]), Err(FileError::TooShort));
    }
}
