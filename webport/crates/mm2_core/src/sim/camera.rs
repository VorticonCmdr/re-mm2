//! The race camera — the integer position logic that tracks the lead / target car.
//!
//! [`step_camera`] picks the target (the winner after a round, otherwise the middle of the cars) and moves
//! the camera towards it, one pixel per [`camera_right`] / [`camera_left`] / [`camera_down`] /
//! [`camera_up`], around the edges of a map that repeats.

// mm2_fn 0x1a01e  update_camera_target
// mm2_fn 0x1a08e  move_camera
// mm2_fn 0x1a5c9  camera_right
// mm2_fn 0x1a692  camera_left
// mm2_fn 0x1a735  camera_down
// mm2_fn 0x1a80a  camera_up

use super::car::Cars;
use super::MAX_CARS;

/// `camera_max_speed` (`0x81629`): pixels per frame the camera may scroll. 16 while racing, 3 after
/// a round is decided (following the winner), 32 in the editor (`docs/game_symbols.csv`).
pub const CAMERA_SPEED_RACING: i16 = 0x10;
/// `camera_max_speed` after a round (`0x1a03b`): slow pan to the winner.
pub const CAMERA_SPEED_WINNER: i16 = 3;

/// The camera state (`camera_x`/`camera_y` and the per-tick target / arrival flag).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Camera {
    /// `camera_x` (`0x80d99`): world X subtracted when drawing.
    pub x: i16,
    /// `camera_y` (`0x80d9b`).
    pub y: i16,
    /// `camera_target_x` (`0x81127`): where the camera is heading this tick.
    pub target_x: i16,
    /// `camera_target_y` (`0x81129`).
    pub target_y: i16,
    /// `camera_arrived` (`0x8112b`): set once the camera sits on its target.
    pub arrived: bool,
    /// `camera_max_speed` (`0x81629`): the per-axis pixel budget for [`move_camera`].
    pub max_speed: i16,
    /// `0x81667`: how many X pixels the last [`move_camera`] stepped (debug/parity).
    pub stepped_x: i16,
    /// `0x81669`: how many Y pixels the last [`move_camera`] stepped.
    pub stepped_y: i16,
}

/// The track/viewport geometry the camera scroll reads (all runtime-filled per loaded track). The
/// defaults describe a non-wrapping map large enough that the edge logic never triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraMap {
    /// `0x80d6b`: map width in pixels (the X wrap modulus).
    pub map_width: i16,
    /// `0x80d6f`: map height in pixels (the Y wrap modulus).
    pub map_height: i16,
    /// `0x82cc9`: viewport width in pixels (the right scroll limit is `map_width - view_width`).
    pub view_width: i16,
    /// `0x82ccb`: viewport height in pixels.
    pub view_height: i16,
    /// `0x816dd`: small-scale track flag — the camera then advances a raw pixel each call and only
    /// applies the wrap/limit logic on alternate (even) steps (`0x1a61f`…).
    pub small_scale: bool,
    /// `new_round_pending` (`0x8112f`): on its way to the cars of the next round the camera may go
    /// past the edges of the map.
    pub wrap: bool,
    /// `0x81701`: X edge-scroll override (treat the right/left limit as open).
    pub edge_x: bool,
    /// `0x81703`: Y edge-scroll override.
    pub edge_y: bool,
}

impl Default for CameraMap {
    fn default() -> Self {
        // A big, non-wrapping map: scroll limits are far away, nothing clamps.
        CameraMap {
            map_width: i16::MAX,
            map_height: i16::MAX,
            view_width: 0,
            view_height: 0,
            small_scale: false,
            wrap: false,
            edge_x: false,
            edge_y: false,
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Single-pixel moves (camera_right / camera_left / camera_down / camera_up)
// ───────────────────────────────────────────────────────────────────────────────────────────

/// Move the camera one pixel right (`camera_right` `0x1a5c9`). On a normal-scale map: `camera_x +=
/// 1`, but if that reaches the right scroll limit (`map_width - view_width`) and the map neither
/// wraps nor has the X edge override, the move is refused; a step that reaches exactly `map_width`
/// wraps to 0. The small-scale path (`0x1a61f`) advances a raw pixel and only tests the (doubled)
/// limit on even steps.
pub fn camera_right(cam: &mut Camera, map: &CameraMap) {
    if !map.small_scale {
        let bx = cam.x.wrapping_add(1);
        let limit = map.map_width.wrapping_sub(map.view_width);
        if bx == limit && !map.wrap && !map.edge_x {
            return; // 0x1a5f4: at the right limit, no wrap → hold
        }
        cam.x = if bx == map.map_width { 0 } else { bx };
    } else {
        // 0x1a61f: raw pixel every call; limit/wrap only on even steps.
        let bx = cam.x.wrapping_add(1);
        cam.x = bx;
        if bx & 1 != 0 {
            return;
        }
        let limit = map.map_width.wrapping_sub(map.view_width).wrapping_sub(map.view_width);
        if bx == limit {
            cam.arrived = true;
            if !map.wrap && !map.edge_x {
                cam.x = bx.wrapping_sub(1);
                return;
            }
        }
        cam.x = if bx == map.map_width { 0 } else { bx };
    }
}

/// Move the camera one pixel left (`camera_left` `0x1a692`). `camera_x -= 1`; stepping below 0 wraps
/// to `map_width - 1` on a wrapping/edge map, else the move is refused.
pub fn camera_left(cam: &mut Camera, map: &CameraMap) {
    if !map.small_scale {
        let mut bx = cam.x.wrapping_sub(1);
        if bx == -1 {
            if !map.wrap && !map.edge_x {
                return; // 0x1a6c6
            }
            bx = map.map_width.wrapping_sub(1);
        }
        cam.x = bx;
    } else {
        let bx = cam.x.wrapping_sub(1);
        cam.x = bx;
        if bx & 1 == 0 {
            return;
        }
        if bx == -1 {
            cam.arrived = true;
            if !map.wrap && !map.edge_x {
                cam.x = bx.wrapping_add(1);
                return;
            }
            cam.x = 0;
        }
    }
}

/// Move the camera one pixel down (`camera_down` `0x1a735`). `camera_y += 1`; past the bottom limit
/// (`map_height - view_height`) it holds unless the map wraps / has the Y edge override, and a step
/// that reaches `map_height` wraps around by subtracting `map_height`.
pub fn camera_down(cam: &mut Camera, map: &CameraMap) {
    if !map.small_scale {
        let mut bx = cam.y.wrapping_add(1);
        let limit = map.map_height.wrapping_sub(map.view_height);
        if bx == limit && !map.wrap && !map.edge_y {
            return; // 0x1a776
        }
        if bx >= map.map_height {
            bx = bx.wrapping_sub(map.map_height); // 0x1a780
        }
        cam.y = bx;
    } else {
        let bx = cam.y.wrapping_add(1);
        cam.y = bx;
        if bx & 1 != 0 {
            return;
        }
        let limit = map.map_height.wrapping_sub(map.view_height).wrapping_sub(map.view_height);
        if bx == limit {
            cam.arrived = true;
            if !map.wrap && !map.edge_y {
                cam.y = bx.wrapping_sub(1);
                return;
            }
        }
        let mut b = cam.y;
        if b >= map.map_height {
            b = b.wrapping_sub(map.map_height);
        }
        cam.y = b;
    }
}

/// Move the camera one pixel up (`camera_up` `0x1a80a`). `camera_y -= 1`; below 0 wraps to
/// `map_height - 1` on a wrapping/edge map, else holds.
pub fn camera_up(cam: &mut Camera, map: &CameraMap) {
    if !map.small_scale {
        let mut bx = cam.y.wrapping_sub(1);
        if bx == -1 {
            if !map.wrap && !map.edge_y {
                return; // 0x1a83e
            }
            bx = map.map_height.wrapping_sub(1);
        }
        cam.y = bx;
    } else {
        let bx = cam.y.wrapping_sub(1);
        cam.y = bx;
        if bx & 1 == 0 {
            return;
        }
        if bx == -1 {
            cam.arrived = true;
            if !map.wrap && !map.edge_y {
                cam.y = bx.wrapping_add(1);
                return;
            }
            cam.y = 1;
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────
// Target selection (update_camera_target / move_camera's bounding box)
// ───────────────────────────────────────────────────────────────────────────────────────────

// ───────────────────────────────────────────────────────────────────────────────────────────
// The exact per-tick camera and the visibility test
// ───────────────────────────────────────────────────────────────────────────────────────────

/// What the camera needs to know about the race this tick.
#[derive(Clone, Copy, Debug)]
pub struct CameraTick {
    /// Cars the camera follows: active and driven by a player (`car_active` 1..=4).
    pub followed: [bool; MAX_CARS],
    /// Number of players (`[0x8166b]`); 0 in the demo.
    pub num_players: u16,
    pub round_over: bool,
    pub winner: usize,
    /// `pocket_busy` (`0x816d7`).
    pub pocket_busy: bool,
    /// Track 21: while a car waits in the pocket the camera does not look for the shorter way round.
    pub pocket_direct: bool,
    /// The scratch word `0x8267b`, left behind by whatever ran before the camera.
    pub scratch: u16,
}

/// Exact `update_camera_target` (`0x1a01e..0x1a5c8`): choose the target, then scroll towards it by
/// up to `max_speed` pixels per axis.
pub fn step_camera(cam: &mut Camera, map: &CameraMap, cars: &Cars, tick: &CameraTick) {
    step_camera_at(cam, map, cars, tick, CAMERA_SPEED_RACING);
}

/// The same with another `camera_max_speed`, for the course editor.
pub fn step_camera_at(cam: &mut Camera, map: &CameraMap, cars: &Cars, tick: &CameraTick, speed: i16) {
    let old_target_y = cam.target_y;
    let (mut tx, mut ty) = if tick.round_over {
        cam.max_speed = CAMERA_SPEED_WINNER;
        let w = &cars[tick.winner.min(MAX_CARS - 1)];
        (w.x.wrapping_add(0x10), w.y.wrapping_add(0x10))
    } else {
        cam.max_speed = speed;
        let seen = || (0..MAX_CARS).filter(|&c| tick.followed[c] && cars[c].state < 0x49);
        let middle = |pos: fn(&super::car::CarState) -> i16| {
            let lo = seen().map(|c| pos(&cars[c]) as u16).min().unwrap_or(0xffff);
            let hi = seen().map(|c| pos(&cars[c]) as u16).max().unwrap_or(0);
            ((lo.wrapping_add(hi) >> 1) as i16).wrapping_add(8)
        };
        (middle(|c| c.x), middle(|c| c.y))
    };

    // 0x1a1bb: from the point to look at to the top-left corner of the view.
    let (dx, dy) = if map.small_scale {
        (map.view_width - 8, map.view_height - 0x10)
    } else {
        ((map.view_width - 0x10) >> 1, (map.view_height - 0x10) >> 1)
    };
    tx = tx.wrapping_sub(dx);
    if tx < 0 {
        tx = tx.wrapping_add(map.map_width);
    }
    ty = ty.wrapping_sub(dy);
    if ty < 0 {
        ty = ty.wrapping_add(map.map_height);
    }
    // 0x1a24e: on tall maps a target that jumped far up is moved on by half the map.
    // 0x1a197 puts the old target in a scratch word, but not when a round is over: the original then
    // compares with what the last car's walk left there, and may jump by mistake.
    let old = if tick.round_over { tick.scratch as i16 } else { old_target_y };
    let jump = old.wrapping_sub(ty);
    let below = (map.map_height as u16).wrapping_sub(0x708);
    if !tick.pocket_busy && jump > 0x708 && ty as u16 > 0x708 && below > ty as u16 {
        ty = ty.wrapping_add(((map.map_height as u16) >> 1) as i16);
    }
    (cam.target_x, cam.target_y) = (tx, ty);
    cam.arrived = false; // on a small-scale map a step across the edge sets it too

    // 0x1a2a9: X. `plus` is the branch that normally scrolls right.
    let gap = cam.x.wrapping_sub(tx);
    cam.stepped_x = if gap == 0 {
        0
    } else if tick.num_players != 0 {
        let gap = if gap < 0 { gap.wrapping_add(map.map_width) } else { gap };
        let plus = ((map.map_width as u16) >> 1) as i16 >= gap;
        scroll(cam, map, gap, plus, true)
    } else {
        // The demo's version, including its use of the map height.
        let plus = gap >= 0;
        scroll(cam, map, if plus { gap } else { gap.wrapping_add(map.map_height) }, plus, true)
    };

    // 0x1a427: Y.
    let gap = cam.y.wrapping_sub(ty);
    cam.stepped_y = if gap == 0 {
        0
    } else {
        let gap = if gap < 0 { gap.wrapping_add(map.map_height) } else { gap };
        // 0x1a3f0
        let plus = match tick.pocket_busy && tick.pocket_direct {
            true => cam.y < ty,
            false => (((map.map_height as u16) >> 1) as i16) < gap,
        };
        scroll(cam, map, gap, plus, false)
    };

    // 0x1a53b
    let there = cam.x == tx && cam.y == ty;
    let at_edge = cam.x == 0
        || cam.y == 0
        || cam.x.wrapping_add(map.view_width).wrapping_add(1) == map.map_width
        || cam.y.wrapping_add(map.view_height).wrapping_add(1) == map.map_height;
    cam.arrived |= there || (!map.edge_y && at_edge);
}

/// Scroll one axis (`0x1a307..0x1a3f0`, `0x1a452..0x1a53b`) and return the step count, negative for
/// right/down as in the original. On a map without wrapping the shorter way round is overruled
/// when the edge is in between.
fn scroll(cam: &mut Camera, map: &CameraMap, gap: i16, plus: bool, x_axis: bool) -> i16 {
    let (pos, target, size, wraps) = if x_axis {
        (cam.x, cam.target_x, map.map_width, map.edge_x)
    } else {
        (cam.y, cam.target_y, map.map_height, map.edge_y)
    };
    let ahead = target.wrapping_sub(pos);
    let plus = if wraps {
        plus
    } else if plus {
        pos < target || ahead > 0x28
    } else {
        pos <= target && size.wrapping_sub(ahead) >= 0xa0
    };
    let left = if plus { size.wrapping_sub(gap) } else { gap }.wrapping_sub(1);
    let steps = (left as u16).min((cam.max_speed - 1) as u16) as i16 + 1;
    for _ in 0..steps {
        match (x_axis, plus) {
            (true, true) => camera_right(cam, map),
            (true, false) => camera_left(cam, map),
            (false, true) => camera_down(cam, map),
            (false, false) => camera_up(cam, map),
        }
    }
    if plus { -steps } else { steps }
}

/// Two of the vehicles shake by a pixel above speed 30 (`0x3792a..0x37961`): how far the car is
/// drawn from its position.
pub fn car_shake(track: u16, speed: i16, race_frame: u32) -> (i16, i16) {
    // The records at 0x78bb0 and 0x78cf4, told apart by their sound numbers.
    let shakes = super::vehicle_table::vehicle_params(track)
        .is_some_and(|v| matches!(v[5..], [177, 178, 179, 180] | [175, 119, 159, 160]));
    if shakes && speed > 0x1e {
        ((race_frame >> 2 & 1) as i16, (race_frame >> 3 & 1) as i16)
    } else {
        (0, 0)
    }
}

/// What drawing a car finds out about its place on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarView {
    /// `car_on_screen` (`0x80f75`): in view, with a small margin for the shadow.
    pub on_screen: bool,
    /// The copy at `0x80f87`: in view without that margin.
    pub in_view: bool,
    /// `0x810a7`: screen position of the shadow.
    pub shadow: (i16, i16),
}

/// The place of a car on the screen: the end of `draw_car_p1..p4` (`0x370cb..0x37199`). `offset` is
/// the sprite's offset for the drawn state, `shake` is [`car_shake`]. The `ghost` of a time trial casts
/// its shadow from a height of 1 (`0x37a5a`).
pub fn car_view(
    cam: &Camera,
    map: &CameraMap,
    car: &super::car::CarState,
    offset: (i16, i16),
    shake: (i16, i16),
    ghost: bool,
) -> CarView {
    let place = |pos: i16, cam: i16, size: i16| {
        let h = ((car.height as u16) >> 1) as i16;
        let (lead, cam) = if map.small_scale { (0x78, cam & !1) } else { (0x80, cam) };
        let mut at = pos.wrapping_add(lead).wrapping_sub(h).wrapping_sub(cam);
        if at < 0 {
            at = at.wrapping_add(size);
        }
        if at < 0 {
            None
        } else if map.small_scale {
            Some((at >> 1) + 0x3c)
        } else {
            Some(at)
        }
    };
    let car_at = (car.x.wrapping_add(shake.0), car.y.wrapping_add(shake.1));
    let (x, y) = match (place(car_at.0, cam.x, map.map_width), place(car_at.1, cam.y, map.map_height)) {
        (Some(x), Some(y)) if y < 0x190 => (x.wrapping_add(offset.0), y.wrapping_add(offset.1)),
        _ => (0, 0),
    };
    let inside = |(x, y): (i16, i16), from: i16, right: i16, bottom: i16| {
        x > from && x < map.view_width + right && y > from && y < map.view_height + bottom
    };
    let height = if ghost { 1 } else { car.height };
    let shadow = (x.wrapping_add(height >> 1), y.wrapping_add(height));
    let in_view = inside(shadow, 0x81, 0x5f, 0x5b) || inside((x, y), 0x81, 0x5f, 0x5b);
    CarView { on_screen: in_view || inside(shadow, 0x70, 0x70, 0x6c), in_view, shadow }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_pixel_moves_and_edge_hold() {
        // Non-wrapping map: right stops at the scroll limit (map_width - view_width).
        let map = CameraMap { map_width: 50, view_width: 10, ..CameraMap::default() };
        let mut cam = Camera { x: 39, ..Default::default() };
        camera_right(&mut cam, &map); // 39 -> 40 == limit, no wrap → held
        assert_eq!(cam.x, 39);
        // Left below 0 on a non-wrap map holds at 0.
        let mut cam2 = Camera { x: 0, ..Default::default() };
        camera_left(&mut cam2, &map);
        assert_eq!(cam2.x, 0);
    }

    #[test]
    fn wrapping_map_left_wraps_to_width_minus_one() {
        let map = CameraMap { map_width: 50, view_width: 10, wrap: true, ..CameraMap::default() };
        let mut cam = Camera { x: 0, ..Default::default() };
        camera_left(&mut cam, &map);
        assert_eq!(cam.x, 49);
    }

    #[test]
    fn vertical_moves() {
        let map = CameraMap { map_height: 50, view_height: 10, ..CameraMap::default() };
        let mut cam = Camera { y: 5, ..Default::default() };
        camera_down(&mut cam, &map);
        assert_eq!(cam.y, 6);
        camera_up(&mut cam, &map);
        assert_eq!(cam.y, 5);
    }
}
