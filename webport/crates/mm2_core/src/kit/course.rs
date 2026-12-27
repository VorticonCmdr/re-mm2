//! A course as the kit holds it, its file, and the walk along the road.

/// Length of the part of a course file that is not packed.
pub const HEADER: usize = 0x304c;
/// The picture with all blocks is 320 × 1216; the file keeps its first 1056 lines.
pub const BLOCK_WIDTH: usize = 320;
pub const BLOCK_BYTES: usize = BLOCK_WIDTH * 1216;
pub const SAVED_BYTES: usize = 0x52800;
/// Where the 32 × 32 pixels of the floor are in the picture. The road surface is at its start.
pub const FLOOR: usize = 0x3e8c0;
/// A picture of a car, 24 × 24.
pub const CAR_BYTES: usize = 0x240;
pub const SIDE: usize = 25;

// Places in the header.
pub const WEATHER: usize = 0x10;
pub const ENGINE: usize = 0x11;
pub const ACCELERATION: usize = 0x13;
pub const GRIP: usize = 0x14;
pub const LENGTH: usize = 0x16;
pub const SURFACE_COLOURS: usize = 0x18;
pub const FLOOR_COLOURS: usize = 0x19;
pub const SQUARES: usize = 0x1b;
pub const CARS: usize = 0x28c;
pub const PHOTO: usize = 0x244c;
pub const PHOTO_TEXTS: [usize; 3] = [0x2fec, 0x300a, 0x3028];

pub type Block = u16;

pub fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub fn put_word(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

// mm2_fn 0x2c923  pack_course_picture
pub fn pack(picture: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for run in picture[..SAVED_BYTES].chunk_by(|a, b| a == b) {
        for part in run.chunks(255) {
            out.extend([part[0], part.len() as u8]);
        }
    }
    out
}

// mm2_fn 0x2c977  unpack_course_picture
/// A count of 0 runs to the end of the picture.
pub fn unpack(packed: &[u8], picture: &mut [u8]) {
    let mut at = 0;
    let mut pairs = packed.chunks_exact(2);
    while at < SAVED_BYTES {
        let pair = pairs.next().unwrap_or(&[0, 0]);
        let end = if pair[1] == 0 { SAVED_BYTES } else { SAVED_BYTES.min(at + pair[1] as usize) };
        picture[at..end].fill(pair[0]);
        at = end;
    }
}

/// What stopped the walk along the road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    NoStart,
    Edge,
    Hazard,
    /// Back at the start after this many squares.
    Loop(u16),
}

/// The walk of `check_course_route` (`0x2d704`) with the square where it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    pub route: Route,
    pub x: u16,
    pub y: u16,
    /// The byte of the header at that square.
    pub block: u8,
}

// mm2_fn 0x2d704  check_course_route
/// Takes the whole header: from a start in the top line the road goes on in the column before, and
/// from the first column into the bytes before the squares.
pub fn walk_route(header: &[u8]) -> Walk {
    let squares = &header[SQUARES..];
    let Some(start) = squares[..SIDE * SIDE].iter().position(|&b| b == 0) else {
        return Walk { route: Route::NoStart, x: 0, y: 0, block: 0 };
    };
    let (mut x, mut y) = ((start / SIDE) as u16, (start % SIDE) as u16);
    let mut at = SQUARES + start;
    // The way to go on: x and y.
    let (mut dx, mut dy) = (0i16, -1i16);
    let mut length = 0;
    // On the squares after a ramp.
    let mut jumping = false;
    let route = loop {
        // Every square in every direction: the road circles without the start behind a ramp. The
        // original hangs here.
        if length == (SIDE * SIDE * 8) as u16 {
            break Route::Hazard;
        }
        length += 1;
        x = x.wrapping_add_signed(dx);
        y = y.wrapping_add_signed(dy);
        at = at.wrapping_add_signed(dx as isize * SIDE as isize + dy as isize);
        // Only the edge ahead counts.
        if (dx < 0 && x == 0) || (dy < 0 && y == 0) || (dx > 0 && x == SIDE as u16 - 1) || (dy > 0 && y == SIDE as u16 - 1) {
            break Route::Edge;
        }
        let block = header.get(at).copied().unwrap_or(0xff);
        if jumping && block == 6 {
            continue;
        }
        jumping = false;
        match (block, dx != 0) {
            (0, _) if dy < 0 => break Route::Loop(length),
            (1 | 0x13..=0x15, false) | (2 | 0x16..=0x18, true) => {}
            (3, _) => (dx, dy) = (-dy, -dx),
            (4, _) => (dx, dy) = (dy, dx),
            (7, _) if dy < 0 => jumping = true,
            _ => break Route::Hazard,
        }
    };
    Walk { route, x, y, block: header.get(at).copied().unwrap_or(0) }
}

/// The place that the map editor shows after a failed check (`0x2d9fa`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Number of the message.
    pub message: u16,
    pub cursor: (i16, i16),
    pub view: (i16, i16),
}

impl Walk {
    /// What is wrong with the road, except for a missing start.
    pub fn fault(&self) -> Option<Fault> {
        let message = match self.route {
            Route::NoStart => return None,
            Route::Edge => 1,
            Route::Hazard => 2,
            Route::Loop(n) if is_legal(n) => return None,
            Route::Loop(n) if (n as i16) <= 0x1d => 4,
            Route::Loop(_) => 5,
        };
        let inside = |v: u16| match v {
            0 => 1 << 5,
            0x18 => 0x17 << 5,
            v => (v << 5) as i16,
        };
        let cursor = (inside(self.x), inside(self.y));
        let view = |at: i16, half: i16, last: i16| at.wrapping_sub(half).clamp(0, last);
        Some(Fault { message, cursor, view: (view(cursor.0, 0xa0, 0x1c0), view(cursor.1, 0x70, 0x200)) })
    }
}

/// Whether a road of this length can be raced.
pub fn is_legal(length: u16) -> bool {
    length > 0x1d && length < 0xaf
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::model::Grid;
    use crate::editor::route::{check_course_route, RouteCheck};

    #[test]
    fn packing_splits_runs_after_255() {
        let mut picture = vec![7; SAVED_BYTES];
        picture[1] = 9;
        let packed = pack(&picture);
        assert_eq!(packed[..6], [7, 1, 9, 1, 7, 255]);
        let mut back = vec![0; BLOCK_BYTES];
        unpack(&packed, &mut back);
        assert_eq!(back[..SAVED_BYTES], picture[..]);
    }

    /// The same answers as the separate check of the web editor, on random roads.
    #[test]
    fn walk_agrees_with_the_grid_check() {
        let mut rng = crate::Rng::new_race();
        let mut loops = 0;
        for _ in 0..20000 {
            let mut header = [0xff; HEADER];
            let mut cells = [0u8; 625];
            cells.iter_mut().for_each(|c| *c = [1, 2, 3, 4, 3, 4, 7, 6][(rng.next_u8() & 7) as usize]);
            // The outer ring of a 5 x 5 field closes often enough.
            let at = 300 + rng.next_u8() as usize % 100;
            if at % SIDE == 0 {
                continue;
            }
            cells[at] = 0;
            let expected = check_course_route(&Grid::from_cells(cells), true);
            header[SQUARES..][..625].copy_from_slice(&cells);
            let route = walk_route(&header).route;
            let same = match (expected, route) {
                (RouteCheck::NotALoop, Route::Edge) | (RouteCheck::Discontinuous, Route::Hazard) => true,
                (RouteCheck::TooSmall(a) | RouteCheck::Legal(a) | RouteCheck::TooBig(a), Route::Loop(b)) => {
                    loops += 1;
                    a == b
                }
                _ => false,
            };
            assert!(same, "{expected:?} {route:?}");
        }
        assert!(loops > 0);
    }
}
