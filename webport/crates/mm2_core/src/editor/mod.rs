//! The road of a course as its own model, for the course page of the web front end: the 25×25
//! [`Grid`], the kinds of blocks and the check of the road ([`check_course_route`], `0x2d704`). The
//! editor of the game is in [`crate::kit`], which walks the road in the course file itself
//! ([`crate::kit::course::walk_route`]).

pub mod model;
pub mod route;

pub use model::{BlockKind, EditorCourse, Grid, EDIT_MAX, EDIT_MIN, GRID_CELLS, GRID_SIDE};
pub use route::{check_course_route, position_line_count, RouteCheck, MAX_LENGTH, MIN_LENGTH};

#[cfg(test)]
mod tests {
    //! Cross-module / scenario tests. Per-unit tests live in each submodule.
    use super::*;

    /// A rectangular loop of exactly 30 squares (the smallest legal length). Start at
    /// `(5,10)`; the road goes up column 5, right along row 2, down column 10, left along
    /// row 12, then back up column 5 into the start from below (as the walk requires).
    /// Corners: `/`(3) at the two left turns-from-below, `\`(4) at the two others.
    fn loop_course() -> Grid {
        let mut g = Grid::filled(5);
        // Start.
        g.set_raw(5, 10, 0);
        // Up column 5: rows 9..=3 vertical.
        for y in 3..=9 {
            g.set_raw(5, y, 1);
        }
        // Top-left corner at (5,2): coming up, `/` turns up→right.
        g.set_raw(5, 2, 3);
        // Across the top row 2: x 6..=9 horizontal.
        for x in 6..=9 {
            g.set_raw(x, 2, 2);
        }
        // Top-right corner at (10,2): going right, `\` turns right→down.
        g.set_raw(10, 2, 4);
        // Down column 10: rows 3..=11 vertical.
        for y in 3..=11 {
            g.set_raw(10, y, 1);
        }
        // Bottom-right corner at (10,12): going down, `/` turns down→left.
        g.set_raw(10, 12, 3);
        // Across the bottom row 12: x 9..=6 horizontal.
        for x in 6..=9 {
            g.set_raw(x, 12, 2);
        }
        // Bottom-left corner at (5,12): going left, `\` turns left→up.
        g.set_raw(5, 12, 4);
        // Up column 5: row 11 vertical, into the start at (5,10) from below.
        g.set_raw(5, 11, 1);
        g
    }

    #[test]
    fn a_hand_built_loop_is_a_circuit() {
        let g = loop_course();
        // 7 up + 1 corner + 4 across + 1 corner + 9 down + 1 corner + 4 across + 1 corner
        //   + 1 up + start = 30 squares.
        match check_course_route(&g, true) {
            RouteCheck::Legal(n) => assert_eq!(n, 30),
            other => panic!("expected Legal(30), got {other:?}"),
        }
    }

    #[test]
    fn no_vehicle_graphics_is_checked_first() {
        let g = loop_course();
        assert_eq!(
            check_course_route(&g, false),
            RouteCheck::NoVehicleGraphics
        );
    }

    #[test]
    fn blank_course_has_no_start_so_fails() {
        let c = EditorCourse::new_blank();
        assert_eq!(check_course_route(&c.grid, true), RouteCheck::NoStart);
    }

    #[test]
    fn editor_course_drives_car_setup() {
        let c = EditorCourse::new_blank();
        // Blank engine 0x140 = 320: top speed 400, speedo 104 MPH, accel 5+5, grip 5*2.
        let s = c.car_setup();
        assert_eq!(s.top_speed, 400);
        assert_eq!(s.speedo_mph, 104);
        assert_eq!(s.acceleration, 10);
        assert_eq!(s.grip, 10);
    }
}
