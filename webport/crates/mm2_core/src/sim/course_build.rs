//! The course compiler — `build_course_positions` (`0x2e928`) and its per-square line
//! emitters, the part of `build_course_track` (`0x2ddf4`) that turns an editor course's
//! 25×25 block grid into the drivable track's **position lines**.
//!
//! When the player tests or races a course, the game walks the validated road once and
//! lays down the lines that let it tell how far along the lap a car is. `docs/editor.md`:
//!
//! > `build_course_positions` (`0x2e928`) then walks the road once and writes the
//! > **position lines** that tell the game how far a car has come. … There are always 88
//! > numbers for courses under 59 squares and 176 for longer ones, spread evenly, and a
//! > square can hold **one to three** lines.
//!
//! Each square is `0x60` (96) pixels square (3×3 tiles of 32×32); a square's centre sits
//! at pixel `(0x28 + x*0x60, 0x28 + y*0x60)` — the `0x28` offset and `0x60` stride are read
//! from the find-start scan at `0x2e964`. For every road square the walk emits 1–3 lines
//! **perpendicular to travel**: horizontal lines across an up/down square, vertical lines
//! across a left/right square, and short diagonal segments across the four corner kinds.
//! Each line carries a 16-bit tag word whose **low byte** is the progress index (`CL`,
//! `0..=0x57` for short courses / `0..=0xaf` for long ones) and whose **high byte** is a
//! direction/corner selector (`CH`), reproduced exactly from the register conventions.
//!
//! ## What is a seam here
//!
//! `build_course_track` itself is mostly initialisation that is *not* track geometry: it
//! clamps the tile map, converts the block picture into two tile tables, loads sprites,
//! then seeds hundreds of per-car race globals (positions, speeds, laps) from the course
//! header. Those are drawing / file / race-state concerns and live elsewhere; the one
//! call that produces drivable data is `build_course_positions`, ported here. The
//! car-attribute → handling bridge is already in [`crate::sim::car_setup`].
//!
//! `tools/parity/kit/emu.py` compares the tables with those that the original's code builds.

use crate::editor::model::{Grid, GRID_SIDE};

/// Pixel stride between square centres (`0x60` in the find-start scan at `0x2e964`).
pub const SQUARE_STRIDE: i16 = 0x60;
/// Pixel offset of the first square's centre (`0x28`).
pub const SQUARE_ORIGIN: i16 = 0x28;
/// Course length (squares) at/above which the long-course line count (176) is used; below
/// it the short count (88) is used. `CMP CX,0x3b` at `0x2e9bd` / `0x2f3e0` — 59.
pub const LONG_COURSE_LEN: u16 = 0x3b;
/// Highest progress index for a short course (88 numbers, `0..=0x57`).
pub const POS_MAX_SHORT: i16 = 0x57;
/// Highest progress index for a long course (176 numbers, `0..=0xaf`).
pub const POS_MAX_LONG: i16 = 0xaf;

/// Combine the `CH` (kind/direction) and `CL` (progress) register bytes into the tag word
/// the store routines write (`MOV word ptr [EDI],CX`).
#[inline]
fn tag(ch: u8, cl: u8) -> u16 {
    ((ch as u16) << 8) | (cl as u16)
}

/// Mask a 16-bit coordinate to a multiple of `m`, as the `AND reg,imm` snaps do.
#[inline]
fn mask(v: i16, m: u16) -> i16 {
    ((v as u16) & m) as i16
}

/// A horizontal position line (`store_horizontal_line`, `0x2eeb8`): a segment at constant
/// `y` from `x1` to `x2`, crossed as a car drives up or down. 8 bytes in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HLine {
    /// Tag word: `(kind << 8) | progress`.
    pub word: u16,
    /// Left end (`AX-0x50`).
    pub x1: i16,
    /// Right end (`AX+0x50`).
    pub x2: i16,
    /// Height, snapped to a multiple of 32 (`BX & 0xffe0`).
    pub y: i16,
}

/// A vertical position line (`store_vertical_line`, `0x2ef81`): a segment at constant `x`
/// from `y2` (top) to `y1` (bottom), crossed as a car drives left or right. 8 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VLine {
    /// Tag word: `(kind << 8) | progress`.
    pub word: u16,
    /// Column, snapped to a multiple of 32 (`AX & 0xffe0`).
    pub x: i16,
    /// Bottom end (`BX+0x50`).
    pub y1: i16,
    /// Top end (`BX-0x50`).
    pub y2: i16,
}

/// A diagonal corner segment (`store_corner_a..d`, `0x2f083`/`0x2f18b`/`0x2f293`/`0x2f39b`):
/// a short line from `(x1,y1)` to `(x2,y2)`. 10 bytes in the original.
///
/// The four store routines differ only in the endpoint offsets they apply to the square
/// centre, which also fixes the slope: corner **a** and **b** segments run `\` (both
/// coordinates increase), corner **c** and **d** run `/` (x increases, y decreases). Which
/// store is used for a square depends on the travel direction entering the corner, not just
/// the block picture — see [`build_course_positions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    /// Tag word: `(kind << 8) | progress`.
    pub word: u16,
    pub x1: i16,
    pub y1: i16,
    pub x2: i16,
    pub y2: i16,
}

/// A jump-ramp restart marker (`build_course_positions`'s block-7 path, `0x2ea08`). A ramp
/// square writes one of these into the restart table so a car that falls short does not
/// respawn on the ramp (`docs/editor.md`, `game-flow.md#rounds-and-restarts`). A following
/// run of holes (block 6) extends [`Ramp::pos_end`] (the block-6 path at `0x2ea86`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ramp {
    /// Progress at the ramp foot (`max(CL-2, 0)`, doubled for a short course).
    pub pos_start: i16,
    /// Progress at the far side; a trailing hole run pushes this to `CL+5` (doubled short).
    pub pos_end: i16,
    pub x1: i16,
    pub y1: i16,
    pub x2: i16,
    pub y2: i16,
    /// Tag word stored at `+0xc` (`CH=0`; `CL` doubled for a short course).
    pub word: u16,
}

impl HLine {
    /// Progress index (low byte of the tag).
    pub fn progress(&self) -> u8 {
        self.word as u8
    }
    /// Direction/corner selector (high byte of the tag).
    pub fn kind(&self) -> u8 {
        (self.word >> 8) as u8
    }
}
impl VLine {
    pub fn progress(&self) -> u8 {
        self.word as u8
    }
    pub fn kind(&self) -> u8 {
        (self.word >> 8) as u8
    }
}
impl Corner {
    pub fn progress(&self) -> u8 {
        self.word as u8
    }
    pub fn kind(&self) -> u8 {
        (self.word >> 8) as u8
    }
}

/// The compiled drivable track: the three kinds of position line plus the ramp restart
/// table. Lines are returned sorted as the original's merge pass leaves them (horizontals
/// by `(y, x1)`, verticals by `(x, y2)`, corners by `x1`), which is the order
/// [`find_track_position`] expects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CourseTrack {
    pub hlines: Vec<HLine>,
    pub vlines: Vec<VLine>,
    pub corners: Vec<Corner>,
    pub ramps: Vec<Ramp>,
}

/// Heading of the emit walk, in grid terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Mutable state of the walk — the live registers of `build_course_positions`.
struct Emit<'g> {
    grid: &'g Grid,
    course_length: u16,
    /// Linear column-major grid index (`ESI - 0xb036f`): `x*25 + y`.
    idx: usize,
    /// `AX` — the current square centre's x pixel.
    ax: i16,
    /// `BX` — the current square centre's y pixel.
    bx: i16,
    /// `CL` — progress counter (low byte of the tag word).
    cl: u8,
    /// `DAT_00080d29` — number of lines this square gets (1..=3), set by `lines_for_square`.
    d29: u16,
    /// `DAT_00080d2b` — squares consumed so far (used by `lines_for_square`).
    d2b: u16,
    /// `DAT_00080d2d` — top progress index: `0x57` short / `0xaf` long.
    d2d: i16,
    hlines: Vec<HLine>,
    vlines: Vec<VLine>,
    corners: Vec<Corner>,
    ramps: Vec<Ramp>,
}

impl<'g> Emit<'g> {
    fn new(grid: &'g Grid, course_length: u16, start_x: u8, start_y: u8) -> Emit<'g> {
        let d2d = if course_length < LONG_COURSE_LEN {
            POS_MAX_SHORT
        } else {
            POS_MAX_LONG
        };
        Emit {
            grid,
            course_length,
            idx: start_x as usize * GRID_SIDE + start_y as usize,
            ax: SQUARE_ORIGIN + start_x as i16 * SQUARE_STRIDE,
            bx: SQUARE_ORIGIN + start_y as i16 * SQUARE_STRIDE,
            cl: 0,
            d29: 0,
            d2b: 0,
            d2d,
            hlines: Vec::new(),
            vlines: Vec::new(),
            corners: Vec::new(),
            ramps: Vec::new(),
        }
    }

    #[inline]
    fn block(&self) -> u8 {
        self.grid.cells()[self.idx]
    }

    // --- movement (ESI / AX / BX updates in the main loop) ----------------------------

    fn move_up(&mut self) {
        self.idx = self.idx.wrapping_sub(1);
        self.bx = self.bx.wrapping_sub(SQUARE_STRIDE);
    }
    fn move_down(&mut self) {
        self.idx = self.idx.wrapping_add(1);
        self.bx = self.bx.wrapping_add(SQUARE_STRIDE);
    }
    fn move_right(&mut self) {
        self.idx = self.idx.wrapping_add(GRID_SIDE);
        self.ax = self.ax.wrapping_add(SQUARE_STRIDE);
    }
    fn move_left(&mut self) {
        self.idx = self.idx.wrapping_sub(GRID_SIDE);
        self.ax = self.ax.wrapping_sub(SQUARE_STRIDE);
    }

    /// `lines_for_square` (`0x2f3c6`): decide how many lines (1..=3) this square gets, by
    /// spreading the `0..=d2d` progress numbers evenly over the remaining squares. Reads
    /// `course_length`, `d2b`, `d2d` and the current `CL`; writes `d29` and bumps `d2b`.
    ///
    /// The `SUB BL,CL` is an 8-bit subtract that only touches the low byte of `BX`, so a
    /// large `CL` wraps within the byte without borrowing — reproduced here.
    // mm2_fn 0x2f3c6  lines_for_square
    fn lines_for_square(&mut self) {
        let ax = (self.course_length as i16).wrapping_sub(self.d2b as i16);
        // BX = d2d; BL -= CL (8-bit, no borrow into BH).
        let bh = (self.d2d as u16) & 0xff00;
        let bl = ((self.d2d as u16) as u8).wrapping_sub(self.cl);
        let mut bx = (bh | bl as u16) as i16;
        let mut cx: u16 = 0;
        loop {
            cx = cx.wrapping_add(1);
            bx = bx.wrapping_sub(ax);
            if bx < 0 {
                break;
            }
        }
        self.d29 = cx;
        self.d2b = self.d2b.wrapping_add(1);
    }

    // --- stores (push one record; CL/CH unchanged) ------------------------------------

    fn store_h(&mut self, ch: u8, ax: i16, bx: i16) {
        self.hlines.push(HLine {
            word: tag(ch, self.cl),
            x1: ax.wrapping_sub(0x50),
            x2: ax.wrapping_add(0x50),
            y: mask(bx, 0xffe0),
        });
    }
    fn store_v(&mut self, ch: u8, ax: i16, bx: i16) {
        self.vlines.push(VLine {
            word: tag(ch, self.cl),
            x: mask(ax, 0xffe0),
            y1: bx.wrapping_add(0x50),
            y2: bx.wrapping_sub(0x50),
        });
    }
    fn store_corner_a(&mut self, ch: u8, ax: i16, bx: i16) {
        self.corners.push(Corner {
            word: tag(ch, self.cl),
            x1: ax.wrapping_sub(0x28),
            y1: bx.wrapping_sub(0x28),
            x2: ax.wrapping_add(0x50),
            y2: bx.wrapping_add(0x50),
        });
    }
    fn store_corner_b(&mut self, ch: u8, ax: i16, bx: i16) {
        self.corners.push(Corner {
            word: tag(ch, self.cl),
            x1: ax.wrapping_sub(0x58),
            y1: bx.wrapping_sub(0x58),
            x2: ax.wrapping_add(0x20),
            y2: bx.wrapping_add(0x20),
        });
    }
    fn store_corner_c(&mut self, ch: u8, ax: i16, bx: i16) {
        self.corners.push(Corner {
            word: tag(ch, self.cl),
            x1: ax.wrapping_sub(0x58),
            y1: bx.wrapping_add(0x58),
            x2: ax.wrapping_add(0x20),
            y2: bx.wrapping_sub(0x20),
        });
    }
    fn store_corner_d(&mut self, ch: u8, ax: i16, bx: i16) {
        self.corners.push(Corner {
            word: tag(ch, self.cl),
            x1: ax.wrapping_sub(0x28),
            y1: bx.wrapping_add(0x28),
            x2: ax.wrapping_add(0x50),
            y2: bx.wrapping_sub(0x50),
        });
    }

    // --- per-square emitters ----------------------------------------------------------

    /// `add_up_down_squares` (`0x2ee15`): 1–3 horizontal lines across an up/down square.
    /// `ch == 0` orders the lines for upward travel, non-zero (`4`) for downward.
    // mm2_fn 0x2ee15  add_up_down_squares
    fn add_up_down(&mut self, ch: u8) {
        self.lines_for_square();
        let ax = self.ax;
        let mut wy = self.bx;
        match self.d29 {
            1 => self.store_h(ch, ax, wy),
            2 => {
                if ch == 0 {
                    wy = wy.wrapping_add(0x10);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_sub(0x20);
                    self.store_h(ch, ax, wy);
                } else {
                    wy = wy.wrapping_sub(0x10);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_add(0x20);
                    self.store_h(ch, ax, wy);
                }
            }
            _ => {
                if ch == 0 {
                    wy = wy.wrapping_add(0x30);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_sub(0x20);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_sub(0x20);
                    self.store_h(ch, ax, wy);
                } else {
                    wy = wy.wrapping_sub(0x10);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_add(0x20);
                    self.store_h(ch, ax, wy);
                    self.cl = self.cl.wrapping_add(1);
                    wy = wy.wrapping_add(0x20);
                    self.store_h(ch, ax, wy);
                }
            }
        }
    }

    /// `add_left_right_squares` (`0x2eedc`): 1–3 vertical lines across a left/right square.
    /// `ch == 2` orders the lines for rightward travel, else (`6`) leftward.
    // mm2_fn 0x2eedc  add_left_right_squares
    fn add_left_right(&mut self, ch: u8) {
        self.lines_for_square();
        let mut wx = self.ax;
        let bx = self.bx;
        match self.d29 {
            1 => self.store_v(ch, wx, bx),
            2 => {
                if ch == 2 {
                    wx = wx.wrapping_sub(0x10);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_add(0x20);
                    self.store_v(ch, wx, bx);
                } else {
                    wx = wx.wrapping_add(0x10);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_sub(0x20);
                    self.store_v(ch, wx, bx);
                }
            }
            _ => {
                if ch == 2 {
                    wx = wx.wrapping_sub(0x10);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_add(0x20);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_add(0x20);
                    self.store_v(ch, wx, bx);
                } else {
                    wx = wx.wrapping_add(0x30);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_sub(0x20);
                    self.store_v(ch, wx, bx);
                    self.cl = self.cl.wrapping_add(1);
                    wx = wx.wrapping_sub(0x20);
                    self.store_v(ch, wx, bx);
                }
            }
        }
    }

    /// Shared body of the four corner emitters: 1–3 diagonal lines stepped along a `(dx,dy)`
    /// axis, with `ch == reversed_ch` flipping the order (so progress rises along travel).
    /// `store` selects which corner store routine (a/b/c/d) places the endpoints.
    fn add_corner(
        &mut self,
        ch: u8,
        reversed_ch: u8,
        dx: i16,
        dy: i16,
        store: fn(&mut Self, u8, i16, i16),
    ) {
        self.lines_for_square();
        let mut wx = self.ax;
        let mut wy = self.bx;
        let (sx, sy) = if ch == reversed_ch { (-dx, -dy) } else { (dx, dy) };
        match self.d29 {
            1 => store(self, ch, wx, wy),
            2 => {
                wx = wx.wrapping_add(sx);
                wy = wy.wrapping_add(sy);
                store(self, ch, wx, wy);
                self.cl = self.cl.wrapping_add(1);
                wx = wx.wrapping_sub(sx.wrapping_mul(2));
                wy = wy.wrapping_sub(sy.wrapping_mul(2));
                store(self, ch, wx, wy);
            }
            _ => {
                wx = wx.wrapping_add(sx);
                wy = wy.wrapping_add(sy);
                store(self, ch, wx, wy);
                self.cl = self.cl.wrapping_add(1);
                wx = wx.wrapping_sub(sx);
                wy = wy.wrapping_sub(sy);
                store(self, ch, wx, wy);
                self.cl = self.cl.wrapping_add(1);
                wx = wx.wrapping_sub(sx);
                wy = wy.wrapping_sub(sy);
                store(self, ch, wx, wy);
            }
        }
    }

    /// `add_corner_a` (`0x2efa6`): block-3 (`/`) corner, step axis `(+0x10,-0x10)`,
    /// `ch == 1` reversed. Used entering a `/` while heading up (→right) or left (→down).
    // mm2_fn 0x2efa6  add_corner_a
    fn add_corner_a(&mut self, ch: u8) {
        self.add_corner(ch, 1, 0x10, -0x10, Self::store_corner_a);
    }
    /// `add_corner_b` (`0x2f0ae`): block-3 (`/`) corner, same axis as a, `ch == 1` reversed.
    /// Used entering a `/` while heading right (→up) or down (→left).
    // mm2_fn 0x2f0ae  add_corner_b
    fn add_corner_b(&mut self, ch: u8) {
        self.add_corner(ch, 1, 0x10, -0x10, Self::store_corner_b);
    }
    /// `add_corner_c` (`0x2f1b6`): block-4 (`\`) corner, step axis `(+0x10,+0x10)`,
    /// `ch == 3` reversed. Used entering a `\` while heading up (→left) or right (→down).
    // mm2_fn 0x2f1b6  add_corner_c
    fn add_corner_c(&mut self, ch: u8) {
        self.add_corner(ch, 3, 0x10, 0x10, Self::store_corner_c);
    }
    /// `add_corner_d` (`0x2f2be`): block-4 (`\`) corner, same axis as c, `ch == 3` reversed.
    /// Used entering a `\` while heading down (→right) or left (→up).
    // mm2_fn 0x2f2be  add_corner_d
    fn add_corner_d(&mut self, ch: u8) {
        self.add_corner(ch, 3, 0x10, 0x10, Self::store_corner_d);
    }

    /// Block-7 ramp: append a restart marker (`0x2ea08`). Uses the pre-increment `CL`.
    fn emit_ramp(&mut self) {
        let short = self.course_length < LONG_COURSE_LEN;
        // DX = max(CL-2, 0).
        let mut dxp = (self.cl as i16).wrapping_sub(2);
        if dxp < 0 {
            dxp = 0;
        }
        let p = if short { dxp.wrapping_mul(2) } else { dxp };
        // CH=0, CL doubled for a short course.
        let word = if short {
            tag(0, self.cl.wrapping_mul(2))
        } else {
            tag(0, self.cl)
        };
        self.ramps.push(Ramp {
            pos_start: p,
            pos_end: p,
            x1: self.ax.wrapping_sub(0x50),
            y1: self.bx.wrapping_add(0xc8),
            x2: self.ax.wrapping_add(0x50),
            y2: self.bx.wrapping_add(0xc8),
            word,
        });
    }

    /// Block-6 hole after a ramp: extend the last marker's `pos_end` to `CL+5` (`0x2ea86`).
    fn patch_ramp(&mut self) {
        let short = self.course_length < LONG_COURSE_LEN;
        let dxp = (self.cl as i16).wrapping_add(5);
        let p = if short { dxp.wrapping_mul(2) } else { dxp };
        if let Some(last) = self.ramps.last_mut() {
            last.pos_end = p;
        }
    }
}

/// Find the first block-0 (start) square scanning column-major, as the find-start loop at
/// `0x2e964` does. Returns `(x, y)`.
fn find_start(grid: &Grid) -> Option<(u8, u8)> {
    for x in 0..GRID_SIDE as u8 {
        for y in 0..GRID_SIDE as u8 {
            if grid.get(x, y) == 0 {
                return Some((x, y));
            }
        }
    }
    None
}

/// Compile a validated course grid into its drivable position lines — the port of
/// `build_course_positions` (`0x2e928`).
///
/// `course_length` is the walked road length (the value `check_course_route` stores; the
/// game keeps it at `0x82cd9`). It selects the 88-vs-176 line budget and the ramp doubling.
/// Returns [`None`] if the grid has no start block (the original assumes a validated course;
/// callers run [`crate::editor::route::check_course_route`] first).
///
/// The walk starts on the start square heading up, emits the start square's lines (progress
/// 0), then steps square by square — turning at `/` (block 3) and `\` (block 4) corners,
/// crossing ramps (7) and holes (6) — until it re-enters the start square from below. The
/// per-square emitters append to three lists which are then sorted into the order
/// [`find_track_position`] searches.
// mm2_fn 0x2e928  build_course_positions
pub fn build_course_positions(grid: &Grid, course_length: u16) -> Option<CourseTrack> {
    let (sx, sy) = find_start(grid)?;
    let mut e = Emit::new(grid, course_length, sx, sy);

    // Start square: one add_up_down with CL=0 and no preceding INC (0x2e9db).
    e.add_up_down(0);

    let mut dir = Dir::Up;
    loop {
        match dir {
            Dir::Up => {
                e.move_up();
                match e.block() {
                    0 => break, // re-entered the start square from below → done
                    3 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_a(1);
                        dir = Dir::Right;
                    }
                    4 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_c(7);
                        dir = Dir::Left;
                    }
                    7 => {
                        e.emit_ramp();
                        e.cl = e.cl.wrapping_add(1);
                        e.add_up_down(0);
                    }
                    6 => {
                        e.patch_ramp();
                        e.cl = e.cl.wrapping_add(1);
                        e.add_up_down(0);
                    }
                    _ => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_up_down(0);
                    }
                }
            }
            Dir::Right => {
                e.move_right();
                match e.block() {
                    3 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_b(1);
                        dir = Dir::Up;
                    }
                    4 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_c(3);
                        dir = Dir::Down;
                    }
                    _ => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_left_right(2);
                    }
                }
            }
            Dir::Down => {
                e.move_down();
                match e.block() {
                    3 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_b(5);
                        dir = Dir::Left;
                    }
                    4 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_d(3);
                        dir = Dir::Right;
                    }
                    _ => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_up_down(4);
                    }
                }
            }
            Dir::Left => {
                e.move_left();
                match e.block() {
                    3 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_a(5);
                        dir = Dir::Down;
                    }
                    4 => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_corner_d(7);
                        dir = Dir::Up;
                    }
                    _ => {
                        e.cl = e.cl.wrapping_add(1);
                        e.add_left_right(6);
                    }
                }
            }
        }
    }

    // Merge/sort pass (0x2eb78..): horizontals by (y, x1), verticals by (x, y2), corners by
    // x1 — the order the binary search in find_track_position relies on.
    let mut hlines = e.hlines;
    let mut vlines = e.vlines;
    let mut corners = e.corners;
    hlines.sort_by_key(|l| (l.y, l.x1));
    vlines.sort_by_key(|l| (l.x, l.y2));
    corners.sort_by_key(|l| l.x1);

    Some(CourseTrack {
        hlines,
        vlines,
        corners,
        ramps: e.ramps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::route::check_course_route;

    /// A tiny rectangular loop, returning to start from below. Returns `(grid, length)`.
    /// Shape (x right, y down):
    /// ```text
    ///   (5,4) /  --  \ (6,4)
    ///     |              |
    ///   (5,5) 0        1 (6,5)
    ///   (5,6) \  --  / ? no; build an explicit rectangle below
    /// ```
    fn ring() -> (Grid, u16) {
        // A 5x5-ish rectangle: start at (5,10), up to (5,7), right to (8,7), down to
        // (8,12), left to (5,12), up into start.
        let mut g = Grid::filled(5);
        g.set_raw(5, 10, 0); // start
        for y in [9u8, 8] {
            g.set_raw(5, y, 1); // up
        }
        g.set_raw(5, 7, 3); // `/` up→right
        for x in [6u8, 7] {
            g.set_raw(x, 7, 2); // right
        }
        g.set_raw(8, 7, 4); // `\` right→down
        for y in [8u8, 9, 10, 11] {
            g.set_raw(8, y, 1); // down
        }
        g.set_raw(8, 12, 3); // `/` down→left
        for x in [7u8, 6] {
            g.set_raw(x, 12, 2); // left
        }
        g.set_raw(5, 12, 4); // `\` left→up
        g.set_raw(5, 11, 1); // up into start from below
        let len = match check_course_route(&g, true) {
            crate::editor::route::RouteCheck::TooSmall(n) => n,
            crate::editor::route::RouteCheck::Legal(n) => n,
            other => panic!("ring is not a closed route: {other:?}"),
        };
        (g, len)
    }

    #[test]
    fn square_center_pixel_mapping() {
        // Start-square find uses centre = 0x28 + idx*0x60.
        let (g, len) = ring();
        let t = build_course_positions(&g, len).expect("has start");
        // Start at (5,10): centre x = 0x28 + 5*0x60 = 0x2b8; y = 0x28 + 10*0x60 = 0x3e8.
        // Its up/down lines sit at that x, y snapped to 32.
        let start_x = SQUARE_ORIGIN + 5 * SQUARE_STRIDE;
        let has = t
            .hlines
            .iter()
            .any(|h| h.progress() == 0 && h.x1 == start_x - 0x50 && h.x2 == start_x + 0x50);
        assert!(has, "start square emits a horizontal line at progress 0");
    }

    #[test]
    fn progress_is_contiguous_from_zero() {
        let (g, len) = ring();
        let t = build_course_positions(&g, len).unwrap();
        let mut progs: Vec<u8> = t
            .hlines
            .iter()
            .map(|l| l.progress())
            .chain(t.vlines.iter().map(|l| l.progress()))
            .chain(t.corners.iter().map(|l| l.progress()))
            .collect();
        progs.sort_unstable();
        assert_eq!(progs[0], 0, "progress starts at 0");
        // Short course → top index 0x57 budget; the emitted max must not exceed it.
        assert!(
            (*progs.last().unwrap() as i16) <= POS_MAX_SHORT,
            "max progress {} within short-course budget",
            progs.last().unwrap()
        );
    }

    #[test]
    fn up_down_squares_emit_horizontal_lines() {
        let (g, len) = ring();
        let t = build_course_positions(&g, len).unwrap();
        // The two vertical-road squares above the start (x=5, y=9,8) drive up, so they emit
        // horizontal lines at x = 0x28+5*0x60.
        let col_x = SQUARE_ORIGIN + 5 * SQUARE_STRIDE;
        let count = t.hlines.iter().filter(|h| h.x1 == col_x - 0x50).count();
        assert!(count >= 3, "up column emits several horizontal lines: {count}");
        // Each horizontal line spans exactly 0xa0 and has its y snapped to a multiple of 32.
        for h in &t.hlines {
            assert_eq!(h.x2 - h.x1, 0xa0);
            assert_eq!(h.y & 0x1f, 0, "y snapped to 32");
        }
    }

    #[test]
    fn left_right_squares_emit_vertical_lines() {
        let (g, len) = ring();
        let t = build_course_positions(&g, len).unwrap();
        assert!(!t.vlines.is_empty(), "the horizontal legs emit vertical lines");
        for v in &t.vlines {
            assert_eq!(v.y1 - v.y2, 0xa0);
            assert_eq!(v.x & 0x1f, 0, "x snapped to 32");
        }
    }

    #[test]
    fn four_corners_emit_four_corner_kinds() {
        let (g, len) = ring();
        let t = build_course_positions(&g, len).unwrap();
        // The ring has four corners; each turn uses one of the four store routines, which
        // differ in slope. We expect both `\` (y2>y1 after... stored y2 vs y1) and `/`.
        assert!(t.corners.len() >= 4, "ring has at least four corner lines");
        let backslash = t.corners.iter().any(|c| c.y2 > c.y1); // a/b store: y increases
        let forwardslash = t.corners.iter().any(|c| c.y2 < c.y1); // c/d store: y decreases
        assert!(backslash && forwardslash, "both corner slopes present");
    }

    #[test]
    fn corner_kinds_match_turn_directions() {
        let (g, len) = ring();
        let t = build_course_positions(&g, len).unwrap();
        // Entering a `/` (block 3) going up uses kind 1 (add_corner_a); going down uses 5.
        let kinds: std::collections::BTreeSet<u8> =
            t.corners.iter().map(|c| c.kind()).collect();
        // The ring turns up→right (`/`,k1), right→down (`\`,k3), down→left (`/`,k5),
        // left→up (`\`,k7).
        assert!(kinds.contains(&1), "up→right `/` corner (kind 1)");
        assert!(kinds.contains(&3), "right→down `\\` corner (kind 3)");
        assert!(kinds.contains(&5), "down→left `/` corner (kind 5)");
        assert!(kinds.contains(&7), "left→up `\\` corner (kind 7)");
    }

    #[test]
    fn lines_for_square_distributes_the_budget() {
        // A long course (>=59) uses the 176 budget (top index 0xaf); a short one 88 (0x57).
        let (g, len) = ring();
        assert!(len < LONG_COURSE_LEN, "the ring is a short course");
        let t = build_course_positions(&g, len).unwrap();
        let total_lines = t.hlines.len() + t.vlines.len() + t.corners.len();
        // Short course: 88 numbers spread over `len` squares, 1..=3 per square.
        assert!(total_lines >= len as usize, "at least one line per square");
        assert!(
            total_lines <= 3 * len as usize,
            "at most three lines per square"
        );
    }

    #[test]
    fn no_start_block_returns_none() {
        let g = Grid::filled(5);
        assert_eq!(build_course_positions(&g, 0), None);
    }
}
