//! The road-validity walk — `check_course_route` (`0x2d704`).
//!
//! This runs at TEST COURSE, on every save and before a race. It finds the start block,
//! walks the road one square at a time following the corner/straight rules, and reports
//! whether the result is a legal circuit and how long it is. The walk itself is pure grid
//! logic and is reproduced exactly here, state machine and all. The parts of the original
//! that *follow* a result — drawing the message, opening the map at the square where the
//! walk stopped, saving to `TEMP.JNK` and driving — are drawing/file/race seams and live
//! outside this module.
//!
//! Byte-derived from the walk's compare chains. The outcome codes the original computes in
//! `AX` (0 no start, 1 not a loop, 2 hazard, 3 legal, 4 too small, 5 too big, 6 no vehicle
//! graphics) map one-to-one onto [`RouteCheck`].

use super::model::{BlockKind, Grid, GRID_SIDE};

/// The outcome of [`check_course_route`], one per message in `docs/editor.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteCheck {
    /// The first car picture is empty — "NO VEHICLE GRAPHICS SELECTED" (`AX=6`). Checked
    /// before anything else; see [`check_course_route`]'s `has_vehicle_graphics` argument.
    NoVehicleGraphics,
    /// No block 0 anywhere — "NO START BLOCK" (`AX=0`).
    NoStart,
    /// The road reached the grid edge — "TRACK IS NOT A LOOP" (`AX=1`).
    NotALoop,
    /// The next square did not fit — "HAZARD ON TRACK OR TRACK IS NOT CONTINUOUS" (`AX=2`).
    Discontinuous,
    /// Returned to start but `length <= 29` — "TRACK IS TOO SMALL …" (`AX=4`).
    TooSmall(u16),
    /// Returned to start but `length >= 175` — "TRACK IS TOO BIG …" (`AX=5`).
    TooBig(u16),
    /// A legal circuit, `30..=174` squares — "TRACK IS A LEGAL CIRCUIT OF LENGTH n" (`AX=3`).
    Legal(u16),
}

impl RouteCheck {
    /// The length word the original stores for this outcome (header `+0x16`): the walked
    /// length for a [`RouteCheck::Legal`] circuit, otherwise `0xFFFF` ("not a valid route").
    /// The too-small/too-big cases also store `0xFFFF` — the length is only kept when legal
    /// (`0x2db6c` writes `0xFFFF` on every non-legal save path).
    pub fn stored_length(self) -> u16 {
        match self {
            RouteCheck::Legal(n) => n,
            _ => 0xFFFF,
        }
    }

    /// Whether the course can be raced (a legal circuit).
    pub fn is_legal(self) -> bool {
        matches!(self, RouteCheck::Legal(_))
    }
}

/// Smallest legal circuit length; `<= 29` is "too small". (`CMP DX,0x1d; JLE`.)
pub const MIN_LENGTH: u16 = 30;
/// Largest legal circuit length; `>= 175` is "too big". The on-screen message says 175 is
/// allowed, but 175 itself is refused — a documented off-by-one. (`CMP DX,0xaf; JGE`.)
pub const MAX_LENGTH: u16 = 174;

/// Heading of the road walk, in grid coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Walk the road from the start block and classify the result, exactly as
/// `check_course_route` (`0x2d704`). `has_vehicle_graphics` is the one seam folded in: the
/// original first checks that the first car picture is non-empty, which this module cannot
/// see, so the caller passes the result of that check.
// mm2_fn 0x2d704  check_course_route (road walk; message/map/drive follow-up are seams)
pub fn check_course_route(grid: &Grid, has_vehicle_graphics: bool) -> RouteCheck {
    if !has_vehicle_graphics {
        return RouteCheck::NoVehicleGraphics;
    }
    let (mut x, mut y) = match find_start(grid) {
        Some(p) => p,
        None => return RouteCheck::NoStart,
    };

    // The walk begins by moving up out of the start square; each move counts one square.
    let mut dir = Dir::Up;
    let mut length: u16 = 0;

    loop {
        let step = match dir {
            Dir::Up => step_pos(&mut y, -1, GRID_SIDE),
            Dir::Down => step_pos(&mut y, 1, GRID_SIDE),
            Dir::Left => step_pos(&mut x, -1, GRID_SIDE),
            Dir::Right => step_pos(&mut x, 1, GRID_SIDE),
        };
        if step == Edge::Hit {
            return RouteCheck::NotALoop;
        }
        length = length.wrapping_add(1);

        // Ramp (block 7) while going up (`0x2d83f`): move up off the ramp, crossing any run
        // of holes (block 6), counting each square; the first non-hole square is dispatched
        // as an up step. If that square is itself a ramp, it chains (another `0x2d83f`), so
        // dispatch never sees a ramp while heading up.
        while dir == Dir::Up && grid.get(x, y) == 7 {
            loop {
                if step_pos(&mut y, -1, GRID_SIDE) == Edge::Hit {
                    return RouteCheck::NotALoop;
                }
                length = length.wrapping_add(1);
                if grid.get(x, y) != 6 {
                    break;
                }
            }
        }

        match dispatch(dir, grid.get(x, y)) {
            Transition::ReachedStart => return classify_length(length),
            Transition::Continue(next) => dir = next,
            Transition::Hazard => return RouteCheck::Discontinuous,
        }
    }
}

/// Classify a returned-to-start walk length into the legal/too-small/too-big outcome, with
/// the exact boundaries from `check_course_route`: `<= 29` is too small (`CMP DX,0x1d;JLE`),
/// `>= 175` is too big (`CMP DX,0xaf;JGE`), and `30..=174` is legal. Note the off-by-one
/// the message doesn't mention: 175 is refused even though the text says "MAXIMUM … 175".
pub fn classify_length(length: u16) -> RouteCheck {
    if length <= 29 {
        RouteCheck::TooSmall(length)
    } else if length >= 175 {
        RouteCheck::TooBig(length)
    } else {
        RouteCheck::Legal(length)
    }
}

/// Find the first block 0 scanning column-major (the order `0x2d737` scans), returning its
/// `(x, y)`. Mirrors the original's linear scan over all 625 squares.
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

#[derive(PartialEq, Eq)]
enum Edge {
    Ok,
    Hit,
}

/// Move a coordinate by `delta` and report whether it ran into the fixed edge. The original
/// treats reaching column/row `0` or `24` as the edge (the road can never legally touch the
/// outer ring); it checks *after* the move, which this reproduces.
#[inline]
fn step_pos(coord: &mut u8, delta: i8, side: usize) -> Edge {
    let next = *coord as i16 + delta as i16;
    *coord = next as u8;
    // Edge = reached 0 or the last index (24). The walk's per-direction guards are
    // `BX/CX == 0` and `== 0x18`.
    if next <= 0 || next >= side as i16 - 1 {
        Edge::Hit
    } else {
        Edge::Ok
    }
}

/// The transition out of a square the walk has just entered while heading `dir`.
enum Transition {
    ReachedStart,
    Continue(Dir),
    Hazard,
}

/// The dispatch tables of `check_course_route`, one per heading. Only the up walk detects
/// the start block (the road must return to start *from below*); the other headings treat
/// block 0 as a hazard, exactly as the original (no `OR AL,AL` test in those chains).
fn dispatch(dir: Dir, block: u8) -> Transition {
    use BlockKind::*;
    let kind = BlockKind::of(block);
    match dir {
        // After moving up (`0x2d77f`).
        // Ramps while heading up are intercepted before dispatch (see the walk loop), so
        // the `Ramp` case never arrives here.
        Dir::Up => match kind {
            Start => Transition::ReachedStart,
            Vertical => Transition::Continue(Dir::Up),
            CornerSlash => Transition::Continue(Dir::Right),
            CornerBackslash => Transition::Continue(Dir::Left),
            _ => Transition::Hazard,
        },
        // After moving right (`0x2d7bf`).
        Dir::Right => match kind {
            Horizontal => Transition::Continue(Dir::Right),
            CornerSlash => Transition::Continue(Dir::Up),
            CornerBackslash => Transition::Continue(Dir::Down),
            _ => Transition::Hazard,
        },
        // After moving down (`0x2d7ed`).
        Dir::Down => match kind {
            Vertical => Transition::Continue(Dir::Down),
            CornerSlash => Transition::Continue(Dir::Left),
            CornerBackslash => Transition::Continue(Dir::Right),
            _ => Transition::Hazard,
        },
        // After moving left (`0x2d81c`).
        Dir::Left => match kind {
            Horizontal => Transition::Continue(Dir::Left),
            CornerSlash => Transition::Continue(Dir::Down),
            CornerBackslash => Transition::Continue(Dir::Up),
            _ => Transition::Hazard,
        },
    }
}

/// Number of position lines `build_course_positions` (`0x2e928`) lays down for a course of
/// `length` squares: 88 for short courses, 176 from 59 squares up (the threshold `CMP
/// CX,0x3b` = 59 in the original; the counts themselves are from `docs/editor.md`). The
/// 30..=174 legal range sits where there are always enough lines, which is *why* those
/// limits exist. This is a documented/structural helper — the full position build is a
/// track-build seam (Phase B/E), not ported here.
pub fn position_line_count(length: u16) -> u16 {
    if length < 59 {
        88
    } else {
        176
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Length classification boundaries, including the documented 175 off-by-one.
    #[test]
    fn length_classification_boundaries() {
        assert_eq!(classify_length(29), RouteCheck::TooSmall(29));
        assert_eq!(classify_length(30), RouteCheck::Legal(30));
        assert_eq!(classify_length(174), RouteCheck::Legal(174));
        // 175 is refused even though the on-screen message says it is the maximum.
        assert_eq!(classify_length(175), RouteCheck::TooBig(175));
        assert_eq!((MIN_LENGTH, MAX_LENGTH), (30, 174));
    }

    #[test]
    fn stored_length_is_ffff_unless_legal() {
        assert_eq!(RouteCheck::Legal(100).stored_length(), 100);
        assert_eq!(RouteCheck::TooSmall(10).stored_length(), 0xFFFF);
        assert_eq!(RouteCheck::TooBig(200).stored_length(), 0xFFFF);
        assert_eq!(RouteCheck::NotALoop.stored_length(), 0xFFFF);
        assert!(RouteCheck::Legal(50).is_legal());
        assert!(!RouteCheck::Discontinuous.is_legal());
    }

    #[test]
    fn no_start_block() {
        let g = Grid::filled(5);
        assert_eq!(check_course_route(&g, true), RouteCheck::NoStart);
    }

    #[test]
    fn road_running_off_the_grid_is_not_a_loop() {
        // Start with verticals straight up to the top edge.
        let mut g = Grid::filled(5);
        g.set_raw(5, 10, 0);
        for y in 1..=9 {
            g.set_raw(5, y, 1);
        }
        assert_eq!(check_course_route(&g, true), RouteCheck::NotALoop);
    }

    #[test]
    fn plain_surface_above_the_start_is_a_hazard() {
        // Start with nothing but surface (block 5) around it.
        let mut g = Grid::filled(5);
        g.set_raw(5, 10, 0);
        assert_eq!(check_course_route(&g, true), RouteCheck::Discontinuous);
    }

    /// A tiny closed loop (6 squares) returning to start from below — too small to race.
    fn tiny_loop() -> Grid {
        let mut g = Grid::filled(5);
        g.set_raw(5, 5, 0); // start
        g.set_raw(5, 4, 3); // up → `/` → right
        g.set_raw(6, 4, 4); // right → `\` → down
        g.set_raw(6, 5, 1); // down
        g.set_raw(6, 6, 3); // down → `/` → left
        g.set_raw(5, 6, 4); // left → `\` → up (into start from below)
        g
    }

    #[test]
    fn a_tiny_closed_loop_is_too_small() {
        assert_eq!(check_course_route(&tiny_loop(), true), RouteCheck::TooSmall(6));
    }

    /// Ramp (7) followed by two holes (6) while going up: the holes are crossed and the
    /// walk continues, instead of treating a hole as a hazard.
    fn ramp_loop() -> Grid {
        let mut g = Grid::filled(5);
        g.set_raw(5, 10, 0); // start
        g.set_raw(5, 9, 7); // ramp
        g.set_raw(5, 8, 6); // hole (crossable after a ramp)
        g.set_raw(5, 7, 6); // hole
        g.set_raw(5, 6, 3); // up → `/` → right
        g.set_raw(6, 6, 4); // right → `\` → down
        for y in 7..=11 {
            g.set_raw(6, y, 1); // down
        }
        g.set_raw(6, 12, 3); // down → `/` → left
        g.set_raw(5, 12, 4); // left → `\` → up
        g.set_raw(5, 11, 1); // up into start from below
        g
    }

    #[test]
    fn ramp_lets_the_road_cross_holes() {
        // 14 squares, so too small, but importantly it is a closed route, not a hazard.
        match check_course_route(&ramp_loop(), true) {
            RouteCheck::TooSmall(14) => {}
            other => panic!("expected TooSmall(14), got {other:?}"),
        }
    }

    #[test]
    fn holes_without_a_ramp_are_a_hazard() {
        // Same shape but the ramp is an ordinary vertical: the hole above is now a hazard.
        let mut g = ramp_loop();
        g.set_raw(5, 9, 1); // vertical instead of ramp
        assert_eq!(check_course_route(&g, true), RouteCheck::Discontinuous);
    }

    #[test]
    fn position_line_count_threshold() {
        assert_eq!(position_line_count(30), 88);
        assert_eq!(position_line_count(58), 88);
        assert_eq!(position_line_count(59), 176);
        assert_eq!(position_line_count(174), 176);
    }
}
