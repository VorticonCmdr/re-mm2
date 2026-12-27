//! The construction-kit editor's course **state** and the 25×25 block grid.
//!
//! The original keeps the course being edited in one place in memory: a `0x304C`-byte
//! header at `0xb0354` (name, attributes, the grid, car pictures, designer fields) plus an
//! unpacked block picture elsewhere (see `docs/editor.md`). There is no second copy, which
//! is the root of several documented bugs. This module models the **non-drawing** part of
//! that state — attributes and the grid — as plain integers. The block picture, car
//! pictures and designer photo/text are drawing/file concerns and stay as seams
//! (see [`crate::editor`] module docs).
//!
//! The grid is the header's 25×25 square array (file/header offset `0x1B`, column-major):
//! `index = x * 25 + y`, `x` the column and `y` the row, each cell a block number `0..=29`.

/// Grid side length: 25 columns and 25 rows.
pub const GRID_SIDE: usize = 25;
/// Total squares in a course grid (`25 * 25`).
pub const GRID_CELLS: usize = GRID_SIDE * GRID_SIDE;
/// Lowest editable column/row. The outer ring (`0` and `24`) is fixed: the editor's cursor
/// is clamped to pixels `0x20..=0x2e0`, i.e. squares `1..=23` (`editor_map_input` `0x2cfaa`).
pub const EDIT_MIN: u8 = 1;
/// Highest editable column/row (`GRID_SIDE - 2`).
pub const EDIT_MAX: u8 = (GRID_SIDE as u8) - 2;

/// What a block number means to the road-validity walk (`check_course_route`, `0x2d704`).
///
/// A block number only fixes the *driving surface* for the road check; the picture drawn
/// for a block is independent (a course can have grass that drives like a wall). Values and
/// groupings are read straight from the walk's compare chains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// Block 0 — the start/finish. The road leaves it upwards and must return from below.
    Start,
    /// Blocks 1, 19, 20, 21 — straight road, drivable up and down.
    Vertical,
    /// Blocks 2, 22, 23, 24 — straight road, drivable left and right.
    Horizontal,
    /// Block 3 — corner `/`: connects up↔right and down↔left.
    CornerSlash,
    /// Block 4 — corner `\`: connects up↔left and down↔right.
    CornerBackslash,
    /// Block 7 — jump ramp, drivable only going up; holes (6) may follow.
    Ramp,
    /// Block 6 — hole (shows the floor); road only when crossed after a ramp.
    Hole,
    /// Block 5 — plain surface, not road.
    Surface,
    /// Blocks 8–18, 25–29 — scenery/obstacles, never road.
    Scenery,
}

impl BlockKind {
    /// Classify a raw block number exactly as the `check_course_route` compare chains do.
    /// Out-of-range values (`>= 30`) classify as [`BlockKind::Scenery`] (a hazard to the
    /// walk), matching the walk's "none of the above → hazard" fall-through.
    pub fn of(block: u8) -> BlockKind {
        match block {
            0 => BlockKind::Start,
            1 | 19 | 20 | 21 => BlockKind::Vertical,
            2 | 22 | 23 | 24 => BlockKind::Horizontal,
            3 => BlockKind::CornerSlash,
            4 => BlockKind::CornerBackslash,
            5 => BlockKind::Surface,
            6 => BlockKind::Hole,
            7 => BlockKind::Ramp,
            _ => BlockKind::Scenery,
        }
    }
}

/// The 25×25 block grid, column-major (`index = x * 25 + y`) exactly as stored in the
/// course header at offset `0x1B`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    cells: [u8; GRID_CELLS],
}

impl Grid {
    /// A grid filled with a single block value.
    pub fn filled(block: u8) -> Grid {
        Grid {
            cells: [block; GRID_CELLS],
        }
    }

    /// Column-major flat index for `(x, y)`; panics if out of range (`0..25`).
    #[inline]
    pub fn index(x: u8, y: u8) -> usize {
        assert!((x as usize) < GRID_SIDE && (y as usize) < GRID_SIDE, "grid oob");
        x as usize * GRID_SIDE + y as usize
    }

    /// The block at `(x, y)`.
    #[inline]
    pub fn get(&self, x: u8, y: u8) -> u8 {
        self.cells[Grid::index(x, y)]
    }

    /// Write `block` at `(x, y)` with no bounds/edit rule (used to build the fixed edge).
    #[inline]
    pub fn set_raw(&mut self, x: u8, y: u8, block: u8) {
        self.cells[Grid::index(x, y)] = block;
    }

    /// The raw cells, column-major — ready to copy into a course header at offset `0x1B`.
    pub fn cells(&self) -> &[u8; GRID_CELLS] {
        &self.cells
    }

    /// Build a grid from a header's 625-byte column-major square array.
    pub fn from_cells(cells: [u8; GRID_CELLS]) -> Grid {
        Grid { cells }
    }

    /// Whether `(x, y)` is inside the editable region (`1..=23` on both axes). The outer
    /// ring is fixed because the editor cursor can never reach it.
    #[inline]
    pub fn is_editable(x: u8, y: u8) -> bool {
        (EDIT_MIN..=EDIT_MAX).contains(&x) && (EDIT_MIN..=EDIT_MAX).contains(&y)
    }
}

/// The editor's live course: attributes plus the grid. Modeled fields only — the block
/// picture, the 15 car pictures and the designer photo/text are seams and are not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorCourse {
    /// 16 bytes, space-padded (`0x20`), as held in the name buffer `0x984f8`.
    pub name: [u8; 16],
    /// Weather: 0 normal, 1 icy, 2 windy, 3 stormy (header `+0x10`).
    pub weather: u8,
    /// Engine word (header `+0x11`); MPH = `engine / 2 - 56`, top speed = `engine * 5 / 4`.
    pub engine: u16,
    /// Acceleration slider 1..=9 (header `+0x13`).
    pub acceleration: u8,
    /// Grip slider 1..=9 (header `+0x14`).
    pub grip: u8,
    /// Surface colour-set index (header `+0x18`).
    pub colours_surface: u8,
    /// Parallax/floor colour-set index (header `+0x19`).
    pub colours_parallax: u8,
    /// The 25×25 block grid.
    pub grid: Grid,
}

impl EditorCourse {
    /// A fresh blank course, byte-for-byte as `editor_new_course` (`0x2939e`) sets it:
    /// 16 spaces for the name; normal weather; engine `0x140` (104 MPH on the speedo);
    /// acceleration 5, grip 5; surface colour-set 4, parallax 6; the grid all block 5 with
    /// block 6 around the whole outer ring (first/last column and first/last row).
    // mm2_fn 0x2939e  editor_new_course (attributes + grid init; graphics load is a seam)
    pub fn new_blank() -> EditorCourse {
        let mut grid = Grid::filled(5);
        // Edge ring = block 6: first/last column, then first/last row.
        for y in 0..GRID_SIDE as u8 {
            grid.set_raw(0, y, 6);
            grid.set_raw(GRID_SIDE as u8 - 1, y, 6);
        }
        for x in 0..GRID_SIDE as u8 {
            grid.set_raw(x, 0, 6);
            grid.set_raw(x, GRID_SIDE as u8 - 1, 6);
        }
        EditorCourse {
            name: [b' '; 16],
            weather: 0,
            engine: 0x140,
            acceleration: 5,
            grip: 5,
            colours_surface: 4,
            colours_parallax: 6,
            grid,
        }
    }

    /// Derive the car's handling values from this course's attributes, via
    /// [`crate::sim::car_setup`] (top speed `engine*5/4`, accel `+5`, grip `*2`, the ice
    /// override, etc.). This is the editor-course → handling bridge used by TEST COURSE.
    pub fn car_setup(&self) -> crate::sim::car_setup::CarSetup {
        let weather = crate::sim::car_setup::Weather::from_byte(self.weather);
        crate::sim::car_setup::car_setup(self.engine, self.acceleration, self.grip, weather)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_classification_matches_the_walk_groups() {
        assert_eq!(BlockKind::of(0), BlockKind::Start);
        for b in [1, 19, 20, 21] {
            assert_eq!(BlockKind::of(b), BlockKind::Vertical);
        }
        for b in [2, 22, 23, 24] {
            assert_eq!(BlockKind::of(b), BlockKind::Horizontal);
        }
        assert_eq!(BlockKind::of(3), BlockKind::CornerSlash);
        assert_eq!(BlockKind::of(4), BlockKind::CornerBackslash);
        assert_eq!(BlockKind::of(5), BlockKind::Surface);
        assert_eq!(BlockKind::of(6), BlockKind::Hole);
        assert_eq!(BlockKind::of(7), BlockKind::Ramp);
        for b in [8, 10, 18, 25, 29, 30, 255] {
            assert_eq!(BlockKind::of(b), BlockKind::Scenery);
        }
    }

    #[test]
    fn grid_is_column_major() {
        // index = x*25 + y; stepping y by 1 moves within a column, x by 1 to the next.
        assert_eq!(Grid::index(0, 0), 0);
        assert_eq!(Grid::index(0, 1), 1);
        assert_eq!(Grid::index(1, 0), 25);
        assert_eq!(Grid::index(24, 24), 624);
    }

    #[test]
    fn editable_region_is_the_inner_23x23() {
        assert!(!Grid::is_editable(0, 5));
        assert!(!Grid::is_editable(24, 5));
        assert!(!Grid::is_editable(5, 0));
        assert!(!Grid::is_editable(5, 24));
        assert!(Grid::is_editable(1, 1));
        assert!(Grid::is_editable(23, 23));
        assert_eq!((EDIT_MIN, EDIT_MAX), (1, 23));
    }

    #[test]
    fn new_blank_matches_editor_new_course() {
        let c = EditorCourse::new_blank();
        assert_eq!(c.name, [b' '; 16]);
        assert_eq!(c.weather, 0);
        assert_eq!(c.engine, 0x140);
        assert_eq!(c.acceleration, 5);
        assert_eq!(c.grip, 5);
        assert_eq!(c.colours_surface, 4);
        assert_eq!(c.colours_parallax, 6);
        // The whole outer ring is block 6.
        for i in 0..GRID_SIDE as u8 {
            assert_eq!(c.grid.get(0, i), 6);
            assert_eq!(c.grid.get(GRID_SIDE as u8 - 1, i), 6);
            assert_eq!(c.grid.get(i, 0), 6);
            assert_eq!(c.grid.get(i, GRID_SIDE as u8 - 1), 6);
        }
        // Everything inside is block 5.
        for x in 1..GRID_SIDE as u8 - 1 {
            for y in 1..GRID_SIDE as u8 - 1 {
                assert_eq!(c.grid.get(x, y), 5, "inner ({x},{y})");
            }
        }
    }
}
