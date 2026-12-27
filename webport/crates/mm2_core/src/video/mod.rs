//! The frames of the films (`FMV/*.ZLO`) and of the logo (`PRESENT/SSLOGO.FMV`). `front/intro.rs` shows
//! them.

use crate::fileio::video::Video;
use crate::fileio::{logo, FileError};

/// A decoded video: its raw file palette and every frame as a 320×240 indexed image.
///
/// The decoder keeps per-block prediction tables across frames, so each entry here is the
/// fully-accumulated picture *after* that frame — exactly what the game would have on the
/// VGA page at that moment.
pub struct DecodedVideo {
    /// 256 × RGB, raw 8-bit from the file's leading 768-byte palette.
    pub palette: Vec<u8>,
    /// One `W*H` (320×240) indexed image per frame.
    pub frames: Vec<Vec<u8>>,
}

/// Decode an entire `.ZLO` stream into [`DecodedVideo`]. `wide` selects the frame-length
/// field width (dword for `SC?`, word for `CM`); see [`crate::fileio::video::wide_for`].
/// This is the shared body of the four player entry points with the vblank/sound/VGA seams
/// removed: load the bytes (the `INT 21h` read is the caller's), read the palette, then
/// `decode_video_frame` every frame until the `FFFF` end mark.
///
pub fn decode_zlo(bytes: &[u8], wide: bool) -> Result<DecodedVideo, FileError> {
    let mut v = Video::new(bytes, wide)?;
    let palette = v.palette.clone();
    let mut frames = Vec::new();
    while !v.at_end() {
        v.frame()?;
        frames.push(v.pix.clone());
    }
    Ok(DecodedVideo { palette, frames })
}

// ---------------------------------------------------------------------------------------
// SSLOGO.FMV frame decode (unpack_first_logo_frame / unpack_logo_frame).
// ---------------------------------------------------------------------------------------

/// One decoded logo frame: the picture plus, for the first frame only, the palette.
pub struct LogoFrame {
    pub width: u16,
    pub height: u16,
    /// `width * height` palette indices.
    pub pixels: Vec<u8>,
    /// The 256 × RGB palette — present only for the first frame (`Some`), as in the file.
    pub palette: Option<[[u8; 3]; 256]>,
}

/// `unpack_first_logo_frame` (`0x3651e`): decode the logo picture at `offset` (relative to
/// [`crate::fileio::logo::HEADER`]) **and** its trailing 256-colour palette. This is the PCX
/// run-length decode (byte-identical to [`crate::fileio::pcx::rle`], reused via
/// [`crate::fileio::logo::picture`]) plus the palette copy the first frame carries.
///
/// The original decodes into the scratch buffer at `0x8303a` and stores the palette
/// R/B-swapped into `0x82d3a` (the VGA layout — a seam); here the palette is returned in
/// natural RGB.
///
// mm2_fn 0x3651e  unpack_first_logo_frame
pub fn unpack_first_logo_frame(file: &[u8], offset: u32) -> Result<LogoFrame, FileError> {
    let pic = logo::picture(file, offset)?;
    let palette = logo::palette(file)?;
    Ok(LogoFrame {
        width: pic.width,
        height: pic.height,
        pixels: pic.pixels,
        palette: Some(palette),
    })
}

/// `unpack_logo_frame` (`0x3659d`): decode the logo picture at `offset` (relative to
/// [`crate::fileio::logo::HEADER`]) with **no** palette — every frame after the first.
///
// mm2_fn 0x3659d  unpack_logo_frame
pub fn unpack_logo_frame(file: &[u8], offset: u32) -> Result<LogoFrame, FileError> {
    let pic = logo::picture(file, offset)?;
    Ok(LogoFrame {
        width: pic.width,
        height: pic.height,
        pixels: pic.pixels,
        palette: None,
    })
}

/// Decode every logo frame listed in the `SSLOGO.FMV` offset table: frame 0 via
/// [`unpack_first_logo_frame`] (with palette), the rest via [`unpack_logo_frame`].
/// Mirrors the `play_logo_video` (`0x3623e`) frame walk with the timing/sound/VGA removed.
///
// mm2_fn 0x3623e  play_logo_video (frame walk; timing/VGA/sound seams)
pub fn decode_logo(file: &[u8]) -> Result<Vec<LogoFrame>, FileError> {
    let offsets = logo::offsets(file)?;
    let mut out = Vec::with_capacity(offsets.len());
    for (i, &off) in offsets.iter().enumerate() {
        out.push(if i == 0 {
            unpack_first_logo_frame(file, off)?
        } else {
            unpack_logo_frame(file, off)?
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileio::video::{H, W};

    /// A minimal dword-length `.ZLO`: 768-byte palette, one all-unchanged frame, end mark.
    fn synth_wide_zlo() -> Vec<u8> {
        let mut b = vec![0u8; 768];
        for (i, p) in b.iter_mut().enumerate() {
            *p = (i % 256) as u8; // a recognisable palette
        }
        // Frame: dword size = 4 (header) + 28 (fine bit + 200 which bits = 7 dwords).
        b.extend_from_slice(&32u32.to_le_bytes());
        b.extend_from_slice(&[0u8; 28]);
        b.extend_from_slice(&[0xFF, 0xFF]); // end mark
        b
    }

    #[test]
    fn decode_zlo_returns_palette_and_every_frame() {
        let b = synth_wide_zlo();
        let dv = decode_zlo(&b, true).unwrap();
        assert_eq!(dv.palette.len(), 768);
        assert_eq!(dv.palette[1], 1);
        assert_eq!(dv.frames.len(), 1);
        assert_eq!(dv.frames[0].len(), W * H);
        assert!(dv.frames[0].iter().all(|&p| p == 0)); // all-unchanged frame
    }

    /// A synthetic SSLOGO.FMV: two 2×2 pictures with a palette after picture 0. Reuses the
    /// exact layout `crate::fileio::logo`'s own tests build.
    fn synth_logo() -> Vec<u8> {
        let hdr = logo::HEADER;
        let mut b = vec![0u8; hdr];
        let pic = |x1: u16, y1: u16, px: [u8; 4]| {
            let mut h = vec![0u8; 16];
            h[8..10].copy_from_slice(&x1.to_le_bytes());
            h[10..12].copy_from_slice(&y1.to_le_bytes());
            h.extend_from_slice(&px);
            h
        };
        let p0 = pic(1, 1, [10, 11, 12, 13]);
        let p1 = pic(1, 1, [20, 21, 22, 23]);
        let mut pal = vec![0u8; 768];
        pal[0] = 1;
        pal[1] = 2;
        pal[2] = 3;
        pal[765] = 7;
        pal[766] = 8;
        pal[767] = 9;
        let off1 = (p0.len() + 1 + pal.len()) as u32;
        b[4..8].copy_from_slice(&off1.to_le_bytes());
        b.extend_from_slice(&p0);
        b.push(0xAB);
        b.extend_from_slice(&pal);
        b.extend_from_slice(&p1);
        b
    }

    #[test]
    fn unpack_first_logo_frame_decodes_picture_and_palette() {
        let b = synth_logo();
        let f = unpack_first_logo_frame(&b, 0).unwrap();
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.pixels, vec![10, 11, 12, 13]);
        let pal = f.palette.expect("first frame carries the palette");
        assert_eq!(pal[0], [1, 2, 3]);
        assert_eq!(pal[255], [7, 8, 9]);
    }

    #[test]
    fn unpack_logo_frame_decodes_picture_without_palette() {
        let b = synth_logo();
        let offs = logo::offsets(&b).unwrap();
        let f = unpack_logo_frame(&b, offs[1]).unwrap();
        assert_eq!(f.pixels, vec![20, 21, 22, 23]);
        assert!(f.palette.is_none());
    }

    #[test]
    fn decode_logo_walks_all_frames_with_palette_on_first_only() {
        let b = synth_logo();
        let frames = decode_logo(&b).unwrap();
        assert_eq!(frames.len(), 2);
        assert!(frames[0].palette.is_some());
        assert!(frames[1].palette.is_none());
    }
}
