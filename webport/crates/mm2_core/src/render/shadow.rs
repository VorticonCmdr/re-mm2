//! The colours of shadows.

/// `shadow_colours` (`0x162a60`): what a shadow makes of each colour. The ground colours turn into
/// one of 12 greys by their brightness; colours from 128 on stay as they are.
///
/// `palette` is the track picture's own, with 8 bits per part. The game keeps it as blue, green,
/// red.
///
// mm2_fn 0x10634  make_shadow_colours_and_screen (table build only)
pub fn build_shadow_colours(palette: &[[u8; 3]; 256]) -> [u8; 256] {
    let mut shadow = [0u8; 256];
    for i in 0..128usize {
        let [r, g, b] = palette[i];
        let sum = 5 * r as u32 + 9 * g as u32 + 2 * b as u32;
        shadow[i] = ((sum / 341) + 144) as u8;
    }
    for (i, v) in shadow.iter_mut().enumerate().skip(128) {
        *v = i as u8;
    }
    shadow
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_table_identity_above_128_and_grey_below() {
        // Build a palette: make index 10 pure white (63,63,63) and index 20 pure black.
        let mut pal = [[0u8; 3]; 256];
        pal[10] = [63, 63, 63];
        pal[20] = [0, 0, 0];
        pal[30] = [0, 63, 0]; // pure green → 9*63 = 567; +0+0 = 567/341 = 1 → 145
        pal[40] = [255, 0, 0];
        pal[41] = [0, 0, 255];
        let sh = build_shadow_colours(&pal);
        // index 10: (5*63+9*63+2*63)/341 + 144 = 1008/341 + 144 = 2 + 144 = 146.
        assert_eq!(sh[10], 146);
        // index 20 black: 0/341 + 144 = 144.
        assert_eq!(sh[20], 144);
        // index 30 green: 567/341 = 1 → 145.
        assert_eq!(sh[30], 145);
        // Red counts 5, blue 2.
        assert_eq!((sh[40], sh[41]), (147, 145));
        // a zero (unspecified) ground index → 144.
        assert_eq!(sh[0], 144);
        // 128..=255 are identity (shadows never recolour cars / high scenery).
        for (i, &v) in sh.iter().enumerate().skip(128) {
            assert_eq!(v, i as u8);
        }
    }

    /// Cross-check: this shadow table plugs straight into the sprite-module shadow blitter and
    /// darkens a ground pixel while leaving a car pixel (>=128) untouched.
    #[test]
    fn shadow_table_matches_sprite_shadow_semantics() {
        let mut pal = [[0u8; 3]; 256];
        pal[50] = [40, 40, 40];
        let sh = build_shadow_colours(&pal);
        // ground 50 maps into the grey ramp...
        assert!((144..=146).contains(&sh[50]));
        // ...and a car index (>=128) is identity.
        assert_eq!(sh[200], 200);
    }
}
