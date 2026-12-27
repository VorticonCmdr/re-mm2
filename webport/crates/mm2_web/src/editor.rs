//! Construction Kit checks shared by the standalone editor and game.
use mm2_core::editor::{
    model::Grid,
    route::{check_course_route, RouteCheck},
};
use wasm_bindgen::prelude::*;

/// Positive values are legal lengths. Negative values identify the original
/// error message. The editor keeps the input length word until a layout edit.
#[wasm_bindgen]
pub fn editor_route(cells: &[u8], has_car: bool) -> Result<i32, String> {
    let grid = Grid::from_cells(cells.try_into().map_err(|_| "Expected 25 × 25 blocks")?);
    Ok(match check_course_route(&grid, has_car) {
        RouteCheck::Legal(n) => i32::from(n),
        RouteCheck::NoStart => 0,
        RouteCheck::NotALoop => -1,
        RouteCheck::Discontinuous => -2,
        RouteCheck::TooSmall(_) => -4,
        RouteCheck::TooBig(_) => -5,
        RouteCheck::NoVehicleGraphics => -6,
    })
}
