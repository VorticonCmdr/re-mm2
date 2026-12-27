//! `PRESENT/SSLOGO.FMV` — the Supersonic logo animation, played by `play_logo_video`
//! (`0x3623e`). A `0x230`-byte header of up to 136 dword offsets (relative to `0x230`),
//! then the pictures. Each picture is a 16-byte PCX-header start (last column at `+8`,
//! last line at `+A`) followed by PCX run-length data. All frames are 320×68 except
//! picture 99, which is 320×116. Picture 0 is followed by one byte and a 768-byte palette.
//! Mirrors `logo_frames()` / `logo_picture()` in `docs/tools/mm2_formats.py`.

// mm2_fn 0x3623e  play_logo_video
use super::{pcx, u16le, u32le, FileError};

/// The header length; picture offsets are relative to here.
pub const HEADER: usize = 0x230;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoPicture {
    pub width: u16,
    pub height: u16,
    /// `width * height` palette indices.
    pub pixels: Vec<u8>,
    /// Absolute offset just past this picture's run-length data (where the next thing
    /// begins — for picture 0 that is the trailing-byte + palette).
    pub end: usize,
}

/// Frame offsets (relative to [`HEADER`]): every dword from index 0 up to the first zero.
/// Mirrors `logo_frames()`.
pub fn offsets(b: &[u8]) -> Result<Vec<u32>, FileError> {
    if b.len() < HEADER {
        return Err(FileError::TooShort);
    }
    let max = HEADER / 4; // header holds at most this many dwords
    let mut count = 0usize;
    for i in 1..max {
        if u32le(b, 4 * i) == 0 {
            count = i;
            break;
        }
    }
    if count == 0 {
        return Err(FileError::Invalid("no logo frames"));
    }
    Ok((0..count).map(|i| u32le(b, 4 * i)).collect())
}

/// Decode the picture at `offset` (relative to [`HEADER`]). Mirrors `logo_picture()`.
pub fn picture(b: &[u8], offset: u32) -> Result<LogoPicture, FileError> {
    let p = HEADER + offset as usize;
    if p + 16 > b.len() {
        return Err(FileError::TooShort);
    }
    let x1 = u16le(b, p + 8);
    let y1 = u16le(b, p + 10);
    let width = x1 + 1;
    let height = y1 + 1;
    let want = width as usize * height as usize;
    let (pixels, end) = pcx::rle(b, p + 16, want)?;
    if pixels.len() != want {
        return Err(FileError::BadSize {
            expected: want,
            got: pixels.len(),
        });
    }
    Ok(LogoPicture {
        width,
        height,
        pixels,
        end,
    })
}

/// The 256-colour palette, which follows picture 0 (one spacer byte, then 768 bytes).
pub fn palette(b: &[u8]) -> Result<[[u8; 3]; 256], FileError> {
    let frames = offsets(b)?;
    let end = picture(b, frames[0])?.end;
    let start = end + 1;
    if start + 768 > b.len() {
        return Err(FileError::TooShort);
    }
    let mut pal = [[0u8; 3]; 256];
    for (i, px) in pal.iter_mut().enumerate() {
        let o = start + i * 3;
        *px = [b[o], b[o + 1], b[o + 2]];
    }
    Ok(pal)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic logo file: two 2×2 pictures, then the spacer byte + palette.
    fn synth() -> Vec<u8> {
        let mut b = vec![0u8; HEADER];
        // One 16-byte picture header + 4 literal pixels each.
        let pic = |x1: u16, y1: u16, px: [u8; 4]| {
            let mut h = vec![0u8; 16];
            h[8..10].copy_from_slice(&x1.to_le_bytes());
            h[10..12].copy_from_slice(&y1.to_le_bytes());
            h.extend_from_slice(&px); // 4 literal bytes (all < 0xC0)
            h
        };
        let p0 = pic(1, 1, [10, 11, 12, 13]); // 2×2
        let p1 = pic(1, 1, [20, 21, 22, 23]);
        // Layout, as in the real file: picture 0, then a spacer byte + 768-byte palette,
        // then the remaining pictures. Offsets are relative to HEADER.
        let mut pal = vec![0u8; 768];
        pal[0] = 1;
        pal[1] = 2;
        pal[2] = 3;
        pal[765] = 7;
        pal[766] = 8;
        pal[767] = 9;
        let off1 = p0.len() + 1 + pal.len(); // picture 1 comes after the palette
        b[0..4].copy_from_slice(&0u32.to_le_bytes());
        b[4..8].copy_from_slice(&(off1 as u32).to_le_bytes());
        // b[8..12] stays zero -> terminates the offset list at count 2.
        b.extend_from_slice(&p0);
        b.push(0xAB); // spacer byte after picture 0's data
        b.extend_from_slice(&pal);
        b.extend_from_slice(&p1);
        b
    }

    #[test]
    fn reads_offsets_and_pictures() {
        let b = synth();
        let fr = offsets(&b).unwrap();
        assert_eq!(fr, vec![0, 20 + 1 + 768]); // p0 (16+4=20) + spacer + palette
        let p0 = picture(&b, fr[0]).unwrap();
        assert_eq!((p0.width, p0.height), (2, 2));
        assert_eq!(p0.pixels, vec![10, 11, 12, 13]);
        let p1 = picture(&b, fr[1]).unwrap();
        assert_eq!(p1.pixels, vec![20, 21, 22, 23]);
    }

    #[test]
    fn reads_palette_after_picture_zero() {
        let b = synth();
        let pal = palette(&b).unwrap();
        assert_eq!(pal[0], [1, 2, 3]);
        assert_eq!(pal[255], [7, 8, 9]);
    }

    #[test]
    fn rejects_short_header() {
        assert_eq!(offsets(&[0u8; 10]), Err(FileError::TooShort));
    }
}
