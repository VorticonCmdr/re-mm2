//! Racing on a course: what `build_course_track` (`0x2ddf4`) makes of it for the race.

use super::course::*;
use super::screen::Exe;
use super::{Ask, Kit};
use crate::editor::model::Grid;
use crate::sim::course_build::{build_course_positions, CourseTrack};
use crate::sim::track_position::PositionTable;

/// `track_number` of every course.
pub const TRACK: u16 = 0x36;
/// Tiles of a side of the map.
pub const MAP_SIDE: usize = 75;
/// Lines of tiles whose pixels are looked through for the road surface.
const TILE_ROWS: usize = 38;
/// First tile of each block in the picture, and the 3 × 3 tiles of the surface map.
const PICTURE_TILES: usize = 0x65204;
const SURFACE_TILES: usize = 0x65240;
/// Bytes behind the position table that are filled with `ff` (`0x2e94a`).
const POSITION_BYTES: usize = 5000;
const RESTART_BYTES: usize = 2000;

/// A course ready to race on.
#[derive(Clone)]
pub struct Course {
    pub header: Vec<u8>,
    /// `course_length` (`0x82cd9`).
    pub length: u16,
    /// The picture with the tiles, 320 wide, and its colours from 0 to 63.
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; 256],
    /// The colours as in the file; the shadows are made from them.
    pub file_palette: [[u8; 3]; 256],
    /// The two layers of the map, column by column.
    pub picture: Vec<u16>,
    pub surface: Vec<u16>,
    /// The collision file (`0x78d84`).
    pub collision: String,
    pub positions: PositionTable,
    /// The lines behind ramps where cars restart (`[0x81693]`).
    pub restarts: Vec<u8>,
}

impl Course {
    // mm2_fn 0x2ddf4  build_course_track (map, tiles and tables)
    /// The course with this header and picture.
    pub fn build(exe: &Exe, header: &[u8], length: u16, mut pixels: Vec<u8>, file_palette: &[[u8; 3]; 256]) -> Course {
        let squares = &header[SQUARES..SQUARES + SIDE * SIDE];
        fill_surface(&mut pixels);
        let (positions, restarts) = course_tables(squares, length);
        let mut palette = file_palette.map(|c| c.map(|v| v >> 2));
        palette[0] = [0; 3];
        Course {
            header: header.to_vec(),
            length,
            pixels,
            palette,
            file_palette: *file_palette,
            picture: build_layer(squares, |b, x, y| exe.word(PICTURE_TILES + b * 2) + (x + 10 * y) as u16),
            surface: build_layer(squares, |b, x, y| exe.word(SURFACE_TILES + b * 18 + (y * 3 + x) * 2)),
            collision: exe.name(exe.pointer(0x78d84)),
            positions,
            restarts,
        }
    }

    pub fn weather(&self) -> u8 {
        self.header[WEATHER]
    }

    pub fn squares(&self) -> &[u8] {
        &self.header[SQUARES..SQUARES + SIDE * SIDE]
    }

    /// The car's 15 pictures where the vehicle sheet of the game has them (`0x2e053`): nine in the
    /// first line, six in the second.
    pub fn vehicle_sheet(&self) -> Vec<u8> {
        const CAR: usize = 24;
        let mut sheet = vec![0; BLOCK_WIDTH * 240];
        for (n, car) in self.header[CARS..CARS + 15 * CAR_BYTES].chunks_exact(CAR_BYTES).enumerate() {
            let at = n / 9 * CAR * BLOCK_WIDTH + n % 9 * CAR;
            for (row, line) in car.chunks_exact(CAR).enumerate() {
                sheet[at + row * BLOCK_WIDTH..][..CAR].copy_from_slice(line);
            }
        }
        sheet
    }
}

/// Put the road surface where a block's pixels are transparent (`0x2de22`).
pub fn fill_surface(block: &mut [u8]) {
    for i in 0..TILE_ROWS * 32 * BLOCK_WIDTH {
        let (x, y) = (i % BLOCK_WIDTH, i / BLOCK_WIDTH);
        if block[i] >= 0xfc {
            block[i] = block[y % 32 * BLOCK_WIDTH + x % 32];
        }
    }
}

/// One layer of the map from the blocks; `tile` gives the tile of a block at a column and row.
pub fn build_layer(squares: &[u8], tile: impl Fn(usize, usize, usize) -> u16) -> Vec<u16> {
    let mut map = vec![0; MAP_SIDE * MAP_SIDE];
    for (at, cell) in map.iter_mut().enumerate() {
        let (x, y) = (at / MAP_SIDE, at % MAP_SIDE);
        let block = squares[x / 3 * SIDE + y / 3] as usize;
        *cell = tile(block, x % 3, y % 3);
    }
    map
}

/// The tables that `build_course_positions` (`0x2e928`) leaves in memory.
pub fn course_tables(squares: &[u8], length: u16) -> (PositionTable, Vec<u8>) {
    let cells = std::array::from_fn(|i| squares[i]);
    let track = build_course_positions(&Grid::from_cells(cells), length).unwrap_or_default();
    let CourseTrack { hlines, vlines, corners, ramps } = track;
    let across = hlines.len() * 8;
    let straight = across + vlines.len() * 8;
    let words = [across as i16, straight as i16].into_iter();
    let words = words.chain(hlines.iter().flat_map(|l| [l.word as i16, l.x1, l.x2, l.y]));
    let words = words.chain(vlines.iter().flat_map(|l| [l.word as i16, l.x, l.y1, l.y2]));
    let words = words.chain(corners.iter().flat_map(|c| [c.word as i16, c.x1, c.y1, c.x2, c.y2]));
    let restarts = ramps
        .iter()
        .flat_map(|r| [r.pos_start, r.pos_end, r.x1, r.y1, r.x2, r.y2, r.word as i16]);
    let bytes = |words: Vec<i16>, size| {
        let mut out: Vec<u8> = words.into_iter().flat_map(i16::to_le_bytes).collect();
        out.resize(size, 0xff);
        out
    };
    let small = length < crate::sim::course_build::LONG_COURSE_LEN;
    let table = PositionTable::from_course(bytes(words.collect(), POSITION_BYTES), small);
    (table, bytes(restarts.collect(), RESTART_BYTES))
}

impl Kit {
    /// The end of `check_course_route` for a legal road (`0x2d885`): drive on it alone.
    pub(super) async fn test_drive(&mut self) {
        self.show_check_result(3).await;
        self.controls_menu().await;
        self.keep_temp();
        self.load_block_picture(super::courses::GAME_BLOCKS).await;
        self.take_temp();
        self.race_loaded_course().await;
        self.escape_pressed = false;
        self.load_block_picture(super::courses::GAME_BLOCKS).await;
        self.take_temp();
    }

    // mm2_fn 0x2dcfc  race_loaded_course
    async fn race_loaded_course(&mut self) {
        self.fade_out().await;
        self.length = self.route_length();
        if self.length == 0xffff {
            return;
        }
        // The race changes the pictures in place. They are loaded again before they are used.
        let pixels = std::mem::take(&mut self.block);
        let course = Course::build(&self.screen.exe, &self.header, self.length, pixels, &self.block_palette);
        self.block.clone_from(&course.pixels);
        self.ask(Ask::Race(Box::new(course))).await;
        self.keep_keys();
    }
}
