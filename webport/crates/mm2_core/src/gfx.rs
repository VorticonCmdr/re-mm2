//! Colour pipeline for the indexed framebuffer.
//!
//! The original runs a VGA mode-13h surface with a **6-bit DAC**: palette components are
//! 0..=63, so any 8-bit source colour (e.g. a PCX palette) is quantised to 6 bits before
//! display. `set_picture_palette` (`0x1d7dd`) does this "8 to 6 bits" conversion when it
//! uploads a picture's palette. Reproducing the 6-bit step is required for pixel-exact
//! colour — the game only ever showed 6-bit colours.

// mm2_fn 0x1d7dd  set_picture_palette (the 8->6 bit conversion)

use crate::platform::Framebuffer;

/// 6-bit DAC component (0..=63) → the 8-bit value shown on screen. Standard VGA DAC
/// expansion: replicate the high bits into the low ones (`(v << 2) | (v >> 4)`), so 63
/// maps to 255 and 0 to 0.
#[inline]
pub fn dac6_to_8(v: u8) -> u8 {
    let v = v & 0x3F;
    (v << 2) | (v >> 4)
}

impl Framebuffer {
    /// Expand the indexed surface to RGBA8 (`width*height*4`) for a canvas/texture upload,
    /// going through the 6-bit DAC exactly as the original hardware did. Alpha is 255.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &idx in &self.pixels {
            let [r, g, b] = self.palette[idx as usize];
            out.push(dac6_to_8(r));
            out.push(dac6_to_8(g));
            out.push(dac6_to_8(b));
            out.push(255);
        }
        out
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framebuffer_to_rgba_uses_palette_through_dac() {
        let mut fb = Framebuffer::new(2, 1);
        fb.pixels = vec![0, 1];
        fb.palette[0] = [63, 0, 32]; // already 6-bit
        fb.palette[1] = [0, 63, 0];
        let rgba = fb.to_rgba8();
        assert_eq!(rgba.len(), 2 * 4);
        assert_eq!(&rgba[0..4], &[255, 0, 130, 255]);
        assert_eq!(&rgba[4..8], &[0, 255, 0, 255]);
    }

}
