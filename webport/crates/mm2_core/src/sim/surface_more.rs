//! The surface codes under a point and which of them are walls (`docs/physics.md`).

#![allow(clippy::manual_range_contains)]

use crate::fileio::collis::{self, Surfaces};

// ───────────────────────────────────────────────────────────────────────────────────────────
// is_wall_surface (0x180b0) + get_surface_type (0x35b55)
// ───────────────────────────────────────────────────────────────────────────────────────────

// mm2_fn 0x180b0  is_wall_surface
// mm2_fn 0x35b55  get_surface_type

/// Within-tile cell offset for a world pixel (`0x180b8`/`0x35b9c`): the surface map stores 16
/// codes per tile (a 4×4 grid of 8×8 cells). The original computes `(x & 0x18) >> 1` (= `4·cellX`)
/// plus `(y & 0x18) >> 3` (= `cellY`), i.e. the **column-major** offset `4·cellX + cellY` — note
/// this is the transpose of [`collis::Surfaces::code`]'s `cellY·4 + cellX`, so we index
/// `codes` directly to stay byte-faithful to the lookup.
#[inline]
pub fn surface_cell_offset(x: i16, y: i16) -> usize {
    let cx4 = ((x as u16) & 0x18) >> 1; // 0,4,8,12  = 4 * ((x>>3)&3)
    let cy = ((y as u16) & 0x18) >> 3; //  0,1,2,3   =     ((y>>3)&3)
    (cx4 + cy) as usize
}

/// The surface code stored for tile `tile` at world pixel `(x, y)` — the shared cell lookup of
/// both `is_wall_surface` and `get_surface_type` (`tile*16 + surface_cell_offset`).
#[inline]
pub fn surface_cell_code(surfaces: &Surfaces, tile: u8, x: i16, y: i16) -> u8 {
    surfaces.codes[tile as usize * collis::CELLS_PER_TILE + surface_cell_offset(x, y)]
}

/// `is_wall_surface` (`0x180b0`) code test: the original returns NZ (wall) for the straight wall
/// `0x20` and the angled wall pieces `0x2C..=0x37` only — **not** `0x24..=0x2B` (`0x180d6`: `==0x20`
/// OR `0x2C <= code < 0x38`). Matches the symbol note "NZ for surface 20h and 2Ch to 37h".
#[inline]
pub fn is_wall_code(code: u8) -> bool {
    code == 0x20 || (0x2c <= code && code < 0x38)
}

/// `is_wall_surface` (`0x180b0`): given an already-fetched map `tile` and a world pixel, is the
/// surface under it a wall? (Used by the move step's wall probe; the map read happened upstream.)
#[inline]
pub fn is_wall_surface(surfaces: &Surfaces, tile: u8, x: i16, y: i16) -> bool {
    is_wall_code(surface_cell_code(surfaces, tile, x, y))
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// COLLIS load (0x10719 / 0x1072d)
// ───────────────────────────────────────────────────────────────────────────────────────────

// mm2_fn 0x10719  load_collision_data               (picks DATA\COLLISn.DAT by track_number)
// mm2_fn 0x1072d  load_file_to_collision_buffer      (INT 21h read into surface_data @ 0xa5b4c)

// ───────────────────────────────────────────────────────────────────────────────────────────
// Editor: surface / floor pattern mode (0x272ae / 0x2741f)
// ───────────────────────────────────────────────────────────────────────────────────────────

// mm2_fn 0x272ae  editor_change_surface  (clears mode flag 0x984d4, then the pattern menu)
// mm2_fn 0x2741f  editor_change_floor    (sets   mode flag 0x984d4, then the pattern menu)

// ───────────────────────────────────────────────────────────────────────────────────────────
// car_to_record_polar (0x3d9bf): overhead-map position → (angle, radius) about (1200, 208)
// ───────────────────────────────────────────────────────────────────────────────────────────

// mm2_fn 0x3d9bf  car_to_record_polar

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a 4096-byte Surfaces where one tile's one cell holds a chosen code.
    fn surfaces_with(tile: u8, offset: usize, code: u8) -> Surfaces {
        let mut b = vec![0xffu8; collis::SIZE];
        b[tile as usize * collis::CELLS_PER_TILE + offset] = code;
        collis::parse(&b).unwrap()
    }

    // ── is_wall_code classification per physics.md / symbol note ──────────────────────────────
    #[test]
    fn is_wall_code_classifies_samples() {
        assert!(is_wall_code(0x20), "straight wall");
        assert!(is_wall_code(0x2c), "first angled wall piece");
        assert!(is_wall_code(0x37), "last angled wall piece");
        assert!(!is_wall_code(0x38), "0x38 is a falling-platform group, not a wall");
        assert!(!is_wall_code(0x24), "0x24..0x2b are not walls to is_wall_surface");
        assert!(!is_wall_code(0x2b), "just below the wall band");
        assert!(!is_wall_code(0x1f), "floor-ish");
        assert!(!is_wall_code(0xff), "normal floor");
        assert!(!is_wall_code(0x21), "hole is not a wall");
    }

    #[test]
    fn is_wall_surface_reads_the_right_cell() {
        // Cell offset for pixel (x=8, y=0): (8 & 0x18)>>1 = 4, (0 & 0x18)>>3 = 0 → offset 4.
        let s = surfaces_with(3, 4, 0x30);
        assert!(is_wall_surface(&s, 3, 8, 0), "0x30 at tile 3 cell 4 is a wall");
        assert!(!is_wall_surface(&s, 3, 0, 0), "a different cell is normal floor (0xff)");
    }
}
