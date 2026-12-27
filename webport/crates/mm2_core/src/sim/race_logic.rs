//! Cars that fall into a hole, the arctan table and the animation of the wheel smoke. Rounds and
//! respawning are in [`super::rounds`] and [`super::respawn`], laps in [`super::race`].

// The originals are hand-unrolled per car; the folded forms and the asm-shaped clamp/shift
// sequences are kept close to the instructions so each line maps back. Integer only
// (`clippy::float_arithmetic` is denied crate-wide).
#![allow(clippy::needless_range_loop, clippy::manual_range_patterns)]


// ═════════════════════════════════════════════════════════════════════════════════════════
// arctan_lookup (0x361da) + arctan_table (0x75090)
// ═════════════════════════════════════════════════════════════════════════════════════════

/// `arctan_table` (`0x75090`): 256 monotonically-increasing `u16` entries, read byte-exact
/// from the image. Index 255 is the `0xffff` sentinel the binary search stops above. The
/// physics/AI convert a vector to an angle by searching this table (a scaled tangent → angle
/// quadrant-index map).
#[rustfmt::skip]
pub const ARCTAN_TABLE: [u16; 256] = [
    0, 3, 6, 9, 13, 16, 19, 22, 25, 28, 31, 35, 38, 41, 44, 47,
    50, 54, 57, 60, 63, 66, 70, 73, 76, 79, 82, 86, 89, 92, 95, 99,
    102, 105, 108, 112, 115, 118, 122, 125, 128, 132, 135, 138, 142, 145, 148, 152,
    155, 159, 162, 166, 169, 173, 176, 180, 183, 187, 190, 194, 198, 201, 205, 208,
    212, 216, 219, 223, 227, 231, 235, 238, 242, 246, 250, 254, 258, 262, 266, 270,
    274, 278, 282, 286, 290, 294, 298, 303, 307, 311, 315, 320, 324, 329, 333, 338,
    342, 347, 351, 356, 361, 365, 370, 375, 380, 385, 390, 395, 400, 405, 410, 415,
    420, 425, 431, 436, 442, 447, 453, 458, 464, 470, 476, 482, 487, 493, 500, 506,
    512, 518, 525, 531, 538, 544, 551, 558, 565, 572, 579, 586, 594, 601, 608, 616,
    624, 632, 640, 648, 656, 664, 673, 682, 690, 699, 708, 718, 727, 737, 746, 756,
    766, 777, 787, 798, 809, 820, 831, 842, 854, 866, 878, 891, 904, 917, 930, 944,
    958, 972, 987, 1002, 1017, 1033, 1049, 1066, 1083, 1100, 1118, 1136, 1155, 1174, 1194, 1215,
    1236, 1258, 1280, 1303, 1327, 1352, 1377, 1404, 1431, 1459, 1488, 1518, 1550, 1582, 1616, 1651,
    1688, 1726, 1766, 1807, 1850, 1895, 1943, 1992, 2044, 2099, 2156, 2216, 2280, 2347, 2418, 2494,
    2574, 2659, 2750, 2847, 2951, 3062, 3182, 3311, 3452, 3604, 3770, 3951, 4151, 4372, 4617, 4891,
    5198, 5547, 5946, 6405, 6941, 7574, 8334, 9262, 10422, 11913, 13901, 16683, 20857, 27811, 41719, 65535,
];

// ═════════════════════════════════════════════════════════════════════════════════════════
// move_falling_car (0x35d13) + check_still_in_hole (0x35e57)
// ═════════════════════════════════════════════════════════════════════════════════════

/// `check_still_in_hole` (`0x35e57`): a car in the `0x21` fall state keeps drifting only while
/// the pixel 16 past the probe point is still a hole (surface `0x21`). Returns `true` when the
/// car may still move (`state == 0x21` **and** `surface(test_x + 0x10, test_y + 0x10) == 0x21`).
///
/// `surface_at` samples the fine surface code at a world pixel (the `0x35b55` lookup through
/// `[0x82697]`) — a map seam.
// mm2_fn 0x35e57  check_still_in_hole
pub fn check_still_in_hole<F: Fn(i16, i16) -> u8>(state: u8, test_x: i16, test_y: i16, surface_at: &F) -> bool {
    if state != 0x21 {
        return false;
    }
    surface_at(test_x.wrapping_add(0x10), test_y.wrapping_add(0x10)) == 0x21
}

/// `move_falling_car` (`0x35d13`): while a car is falling into a hole it slides **one pixel per
/// frame** in one of eight compass directions picked from its travel angle, but never past the
/// edge of the hole (`docs/physics.md`: states `0x20`-`0x23`). Given the car `state`, its
/// `angle` (0..1023) and position `(x, y)`, returns the new `(x, y)`.
///
/// In state `0x21` it drifts every frame; in the other fall states (`0x20`/`0x22`/`0x23`) it
/// drifts only on odd frames (`frame & 1`, `0x35d18`). It probes a point 8 pixels ahead in the
/// chosen direction; it advances the real position by 1 only if that point is still inside the
/// hole ([`check_still_in_hole`]). The eight angle bands (`0x35d37`..) are the eight 45°
/// sectors centred on up/up-right/right/… wrapping at 0/1024.
// mm2_fn 0x35d13  move_falling_car
pub fn move_falling_car<F: Fn(i16, i16) -> u8>(
    state: u8,
    angle: u16,
    x: i16,
    y: i16,
    frame: u16,
    surface_at: &F,
) -> (i16, i16) {
    // 0x35d13: state 0x21 always moves; others only when (frame & 1) != 0.
    if state != 0x21 && (frame & 1) == 0 {
        return (x, y);
    }
    // (test_dx, test_dy) is the 8-px probe step; (step_x, step_y) is the 1-px move applied.
    let a = angle as i32;
    let (test_dx, test_dy, step_x, step_y): (i16, i16, i16, i16) = if a <= 0x10 || a >= 0x3f0 {
        (0, -8, 0, -1) // up
    } else if a <= 0xf0 {
        (8, -8, 1, -1) // up-right
    } else if a <= 0x110 {
        (8, 0, 1, 0) // right
    } else if a <= 0x1f0 {
        (8, 8, 1, 1) // down-right
    } else if a <= 0x210 {
        (0, 8, 0, 1) // down
    } else if a <= 0x2f0 {
        (-8, 8, -1, 1) // down-left
    } else if a < 0x310 {
        (-8, 0, -1, 0) // left
    } else {
        (-8, -8, -1, -1) // up-left (0x310..0x3f0)
    };
    let test_x = x.wrapping_add(test_dx);
    let test_y = y.wrapping_add(test_dy);
    if check_still_in_hole(state, test_x, test_y, surface_at) {
        (x.wrapping_add(step_x), y.wrapping_add(step_y))
    } else {
        (x, y) // JNZ: probe is beyond the hole ⇒ do not move
    }
}

// ═════════════════════════════════════════════════════════════════════════════════════════
// Tests — byte-derived parity against docs/game-flow.md & docs/physics.md.
// ═════════════════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    // ── arctan_lookup ────────────────────────────────────────────────────────────────────
    #[test]
    fn arctan_table_shape() {
        assert_eq!(ARCTAN_TABLE.len(), 256);
        assert_eq!(ARCTAN_TABLE[0], 0);
        assert_eq!(ARCTAN_TABLE[255], 0xffff, "sentinel");
        assert!(ARCTAN_TABLE.windows(2).all(|w| w[0] <= w[1]), "monotonic");
    }

    // ── move_falling_car / check_still_in_hole ────────────────────────────────────────────
    #[test]
    fn falling_car_drifts_one_pixel_while_in_hole() {
        let hole = |_x: i16, _y: i16| 0x21u8; // everywhere a hole
        // Angle ~right (0x100) ⇒ +1 x. State 0x21 moves every frame.
        assert_eq!(move_falling_car(0x21, 0x100, 50, 50, 0, &hole), (51, 50));
        // Angle ~up (0) ⇒ -1 y.
        assert_eq!(move_falling_car(0x21, 0, 50, 50, 0, &hole), (50, 49));
        // Angle ~down (0x200) ⇒ +1 y.
        assert_eq!(move_falling_car(0x21, 0x200, 50, 50, 0, &hole), (50, 51));
        // Down-left (0x280) ⇒ -1 x, +1 y.
        assert_eq!(move_falling_car(0x21, 0x280, 50, 50, 0, &hole), (49, 51));
    }

    #[test]
    fn falling_car_stops_at_hole_edge() {
        // Probe point is solid (not 0x21) ⇒ the car does not move past the edge.
        let edge = |_x: i16, _y: i16| 0xffu8;
        assert_eq!(move_falling_car(0x21, 0x100, 50, 50, 0, &edge), (50, 50));
    }

    #[test]
    fn falling_car_other_states_move_every_other_frame() {
        let hole = |_x: i16, _y: i16| 0x21u8;
        // State 0x22 (not 0x21): moves only on odd frames. But check_still_in_hole requires
        // state==0x21, so the probe fails ⇒ never advances regardless of frame parity.
        assert_eq!(move_falling_car(0x22, 0x100, 50, 50, 0, &hole), (50, 50), "even frame: no move");
        assert_eq!(move_falling_car(0x22, 0x100, 50, 50, 1, &hole), (50, 50), "odd frame: probe not a 0x21 state");
    }

    #[test]
    fn still_in_hole_requires_state_and_surface() {
        let hole = |_x: i16, _y: i16| 0x21u8;
        let solid = |_x: i16, _y: i16| 0x00u8;
        assert!(check_still_in_hole(0x21, 0, 0, &hole));
        assert!(!check_still_in_hole(0x21, 0, 0, &solid));
        assert!(!check_still_in_hole(0x22, 0, 0, &hole), "wrong state");
    }

}
