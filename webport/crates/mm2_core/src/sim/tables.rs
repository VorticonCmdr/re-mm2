//! Static physics lookup tables, extracted byte-for-byte from the shipped binary.
//!
//! These are initialised data (non-zero in the image), unlike `speed_dither_table`
//! (`0x75290`) which the game fills at runtime — so they can be embedded and used now.
//! The functions that consume them (`update_car_motion` `0x16210`, the stepping routine
//! `0x16b60`) are ported and verified against the live oracle separately.

// mm2_fn 0x74980  pixel_step_table (data)

/// `pixel_step_table` (`0x74980`): a quarter circle of unit step vectors, scaled by 256,
/// in 64 steps of 90°/64. Index 0 is straight up `(0, 256)`; index 32 is 45°
/// `(181, 181)` (= 256/√2); index 63 is nearly right `(256, 6)`. The full 1024-step circle
/// is produced by the four quadrant branches in `0x16b60`, which index this table (by
/// `angle >> 2` within a quadrant) and apply the axis/sign symmetry — that logic is ported
/// with the motion routine, against the oracle, so the sign conventions are verified rather
/// than guessed here.
pub const PIXEL_STEP_QUARTER: [(i16, i16); 64] = [
    (0, 256), (6, 256), (13, 256), (19, 255),
    (25, 255), (31, 254), (38, 253), (44, 252),
    (50, 251), (56, 250), (62, 248), (68, 247),
    (74, 245), (80, 243), (86, 241), (92, 239),
    (98, 236), (104, 234), (109, 231), (115, 229),
    (121, 226), (126, 223), (132, 220), (137, 216),
    (142, 213), (147, 209), (152, 206), (157, 202),
    (162, 198), (167, 194), (172, 189), (177, 185),
    (181, 181), (185, 177), (189, 172), (194, 167),
    (198, 162), (202, 157), (206, 152), (209, 147),
    (213, 142), (216, 137), (220, 132), (223, 126),
    (226, 121), (229, 115), (231, 109), (234, 104),
    (236, 98), (239, 92), (241, 86), (243, 80),
    (245, 74), (247, 68), (248, 62), (250, 56),
    (251, 50), (252, 44), (253, 38), (254, 31),
    (255, 25), (255, 19), (256, 13), (256, 6),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_table_shape() {
        assert_eq!(PIXEL_STEP_QUARTER.len(), 64);
        assert_eq!(PIXEL_STEP_QUARTER[0], (0, 256)); // up
        assert_eq!(PIXEL_STEP_QUARTER[32], (181, 181)); // 45°
        assert_eq!(PIXEL_STEP_QUARTER[63], (256, 6)); // ~right
        // Magnitude stays ~256 across the quarter (unit circle × 256), within rounding.
        for &(x, y) in &PIXEL_STEP_QUARTER {
            let mag2 = (x as i32) * (x as i32) + (y as i32) * (y as i32);
            let r = (256i32 * 256) as i32;
            assert!((mag2 - r).abs() < 2 * 256, "off-circle: ({x},{y}) mag2={mag2}");
        }
    }
}
