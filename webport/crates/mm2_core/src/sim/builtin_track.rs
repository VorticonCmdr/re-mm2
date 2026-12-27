//! Built-in (non-editor) track loading: turn the original's per-track `WRD` map + `COLLIS`
//! surface file + optional `1PLMAPS` direction map into the data the ported sim consumes.
//!
//! The engine's built-in tracks are **raw tile maps** (not the block-based construction-kit
//! courses): `load_track` (`0x105fa`) loads, per `track_number`, a `WRD` (picture + surface
//! tile layers), a `COLLIS` file (the 16-cells-per-tile surface codes) and a `1PLMAPS`
//! direction map (CPU racing line). The file names come from [`super::track_table`].
//!
//! This module provides:
//! * [`BuiltinTrack`] — the loaded, decoded track, implementing the sim's [`CollisionMap`]
//!   (so [`crate::sim::car_update::wall_probe`] / `check_turn_blocked` work) and exposing the
//!   surface map + [`Surfaces`] that [`get_surface_type`] reads.
//! * [`BuiltinTrack::load`] — read + decode the three files for a `track_number`.
//!
//! The surface layer the sim reads (`[0x82693]`) is exactly the `WRD` surface words as raw
//! little-endian bytes: [`get_surface_type`] indexes it as `((x>>5)·2)·map_height + ((y>>5)·2)`
//! and takes the low byte as the `COLLIS` tile number. We flatten `TrackMap::surface`
//! (`u16`, column-major) to that byte layout once at load.

use crate::fileio::collis::{self, Surfaces};
use crate::fileio::direction_map::{self, DirectionMap};
use crate::fileio::wrd;
use crate::platform::Assets;
use crate::sim::car_update::CollisionMap;
use crate::sim::surface_more::{is_wall_surface, surface_cell_code};
use crate::sim::track_table::{self, StartGrid};

/// A decoded built-in track: the two map layers, the surface/collision codes, the optional
/// CPU direction map, and the per-track start grid / scale flag.
pub struct BuiltinTrack {
    /// Map width in 32×32 tiles (`WRD` header byte 1 → `map_width`, `0x80d69`).
    pub width: u8,
    /// Map height in tiles (`WRD` header byte 3 → `map_height`, `0x80d6d`).
    pub height: u8,
    /// Picture-layer tile numbers (`width*height`, column-major) — indices into the track's
    /// GRFS block picture, used by the renderer.
    pub picture: Vec<u16>,
    /// Surface layer as raw little-endian bytes (`width*height` words). This is the `[0x82693]`
    /// buffer [`get_surface_type`] / [`Self::tile_code`] index; the low byte of each word is the
    /// `COLLIS` tile number.
    pub surface_bytes: Vec<u8>,
    /// `map_height` as the sim stores it (`0x80d6d`), used in the tile-index arithmetic.
    pub map_height: u16,
    /// The 16-cells-per-tile surface codes from the track's `COLLIS` file.
    pub surfaces: Surfaces,
    /// The single-player CPU direction map, when the track has a `1PLMAPS` entry.
    pub direction: Option<DirectionMap>,
    /// `small_scale` (`0x75b08[track]`): the "mini" tracks (19/30) draw 16-px half tiles.
    pub small_scale: bool,
    /// The four start-grid corners (`start_position_table`, `0x75b44`).
    pub start: StartGrid,
    /// The first picture of the race, kept for the start zoom (`0xb33a0`). It lies behind the map in
    /// memory, so cars that leave the map on its left side drive over it: some pixels act as walls.
    pub start_picture: Vec<u8>,
    /// The memory from the map to the start picture (`0xa6b4c` to `0xb33a0`): this track's map and
    /// direction map, and between them what earlier tracks, films and menus have left.
    pub memory: Vec<u8>,
}

/// Where the original keeps the map, the direction map and the picture of the start zoom.
pub const MAP: usize = 0xa6b4c;
const DIRECTIONS: usize = 0xacf50;
pub const START_PICTURE: usize = 0xb33a0;

fn write(memory: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    memory.resize(START_PICTURE - MAP, 0);
    let to = &mut memory[at - MAP..];
    let n = bytes.len().min(to.len());
    to[..n].copy_from_slice(&bytes[..n]);
}

impl BuiltinTrack {
    /// Load + decode the `WRD`, `COLLIS` and (if present) `1PLMAPS` files for `track_number`.
    /// Returns `None` if the number is not a real track or any required file is missing /
    /// unparseable. File names come from [`track_table`]; the host asset layer resolves case.
    pub fn load<H: Assets>(host: &H, track_number: u16) -> Option<BuiltinTrack> {
        Self::load_over(host, track_number, Vec::new())
    }

    /// The same, into memory that holds something already.
    pub fn load_over<H: Assets>(host: &H, track_number: u16, mut memory: Vec<u8>) -> Option<BuiltinTrack> {
        let tf = track_table::track(track_number)?;
        let wrd_bytes = read_asset(host, tf.wrd)?;
        let map = wrd::parse(&wrd_bytes).ok()?;
        let col_bytes = read_asset(host, tf.collision)?;
        let surfaces = collis::parse(&col_bytes).ok()?;
        let direction_bytes = tf.direction.and_then(|p| read_asset(host, p));
        write(&mut memory, MAP, &wrd_bytes);
        write(&mut memory, DIRECTIONS, direction_bytes.as_deref().unwrap_or_default());
        let direction = direction_bytes.and_then(|b| direction_map::parse(&b).ok());

        // Flatten the surface words to the sim's byte layout (little-endian, low byte = tile).
        let mut surface_bytes = Vec::with_capacity(map.surface.len() * 2);
        for w in &map.surface {
            surface_bytes.push(*w as u8);
            surface_bytes.push((*w >> 8) as u8);
        }

        Some(BuiltinTrack {
            width: map.width,
            height: map.height,
            picture: map.picture,
            surface_bytes,
            map_height: map.height as u16,
            surfaces,
            direction,
            small_scale: tf.small_scale != 0,
            start: StartGrid {
                x0: tf.start.x0,
                y0: tf.start.y0,
                x1: tf.start.x1,
                y1: tf.start.y1,
            },
            start_picture: Vec::new(),
            memory,
        })
    }

    /// The map as it lies in memory after a race.
    pub fn keep_map(&mut self) {
        let picture = self.picture.iter().flat_map(|w| w.to_le_bytes());
        let map: Vec<u8> = [0, self.width, 0, self.height].into_iter().chain(picture).chain(self.surface_bytes.iter().copied()).collect();
        write(&mut self.memory, MAP, &map);
    }

    /// What the original reads at `at`, an address behind the map's surface layer.
    fn behind_map(&self, at: usize) -> Option<u8> {
        if at >= START_PICTURE {
            self.start_picture.get(at - START_PICTURE).copied()
        } else {
            self.memory.get(at - MAP).copied()
        }
    }

    /// One byte of the surface layer (`[0x82693]`), or of what lies behind it.
    fn surface_byte(&self, at: usize) -> Option<u8> {
        let behind = || self.behind_map(MAP + 4 + self.surface_bytes.len() + at);
        self.surface_bytes.get(at).copied().or_else(behind)
    }

    /// `get_map_direction` (`0x35abb`). For a track without a direction map the original looks at the
    /// one before, or at address 0 if there was none; no mode has computer cars on such a track.
    // mm2_fn 0x35abb  get_map_direction
    pub fn direction_at(&self, x: i16, y: i16) -> u8 {
        if self.direction.is_none() {
            return 0;
        }
        let at = ((x as u16) >> 5).wrapping_mul(self.map_height).wrapping_add((y as u16) >> 5) as usize;
        self.behind_map(DIRECTIONS + 4 + self.width as usize * self.height as usize + at).unwrap_or(0)
    }

    /// The device-independent surface code under a world pixel (`get_surface_type`, `0x35b55`) —
    /// road/grass/ice/booster/checkpoint classification for the surface-effect step. This is a
    /// bounds-safe variant: an index past the surface map (an off-map probe, or the overhead
    /// debug view near a tiny map) returns the off-map code `0x3f` rather than panicking, where
    /// the ported [`get_surface_type`](crate::sim::surface_more::get_surface_type) indexes raw.
    pub fn surface_type(&self, x: i16, y: i16) -> u8 {
        // 0x35b55: x (unsigned) >= 60000 ⇒ off the right of any map ⇒ explode code.
        if (x as u16) >= 0xea60 {
            return 0x3f;
        }
        let col = (x as u16) >> 5;
        let row = (y as u16) >> 5;
        let idx = ((col << 1).wrapping_mul(self.map_height)).wrapping_add(row << 1) as usize;
        match self.surface_byte(idx) {
            Some(tile) => surface_cell_code(&self.surfaces, tile, x, y),
            None => 0x3f,
        }
    }
}

/// Fetch an asset, trying the table's spelling then an upper/lower-case variant (host asset
/// tables vary in case; the ported file names are UPPERCASE with forward slashes).
fn read_asset<H: Assets>(host: &H, path: &str) -> Option<Vec<u8>> {
    host.read(path)
        .or_else(|| host.read(&path.to_uppercase()))
        .or_else(|| host.read(&path.to_lowercase()))
}

impl CollisionMap for BuiltinTrack {
    fn tile_code(&self, x: i16, y: i16) -> i8 {
        // Same tile-index arithmetic as `get_surface_type` (`0x35b68`): one word per tile, the
        // low byte is the tile number; `((x>>5)<<1)*map_height + ((y>>5)<<1)` into the bytes.
        let col = (x as u16) >> 5;
        let row = (y as u16) >> 5;
        let idx = ((col << 1).wrapping_mul(self.map_height)).wrapping_add(row << 1) as usize;
        self.surface_byte(idx).unwrap_or(0) as i8
    }

    fn is_wall(&self, code: i8, x: i16, y: i16) -> bool {
        // The coarse `code` is the `COLLIS` tile number; the fine 8×8 sub-cell test reads the
        // tile's 16 surface codes (`is_wall_surface`, `0x180b0`).
        is_wall_surface(&self.surfaces, code as u8, x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileio::collis::CELLS_PER_TILE;

    /// Build a minimal valid `COLLIS`: one tile whose every cell is wall code `0x20`, the rest
    /// open (`0x00`). `collis::parse` expects the full fixed-size table.
    fn synth_collis() -> Vec<u8> {
        // Size the buffer the way the parser expects: see `collis::parse` (fixed length).
        let mut b = vec![0u8; collis::SIZE];
        // Tile 0x21's 16 cells → wall (0x20). (Tiles <= 0x20 are never wall candidates.)
        let base = 0x21 * CELLS_PER_TILE;
        for c in 0..CELLS_PER_TILE {
            b[base + c] = 0x20;
        }
        b
    }

    /// Build a 2×2-tile `WRD`: picture all 0, surface = [open, open, open, wall-tile 0x21],
    /// column-major (index = x*height + y).
    fn synth_wrd() -> Vec<u8> {
        let (w, h) = (2u8, 2u8);
        let mut b = vec![0u8; 4];
        b[1] = w;
        b[3] = h;
        let n = (w as usize) * (h as usize);
        // picture layer: n words of 0
        for _ in 0..n {
            b.push(0);
            b.push(0);
        }
        // surface layer: tiles 0,0,0,0x21 (last tile = wall)
        let surf: [u16; 4] = [0, 0, 0, 0x21];
        for s in surf {
            b.push(s as u8);
            b.push((s >> 8) as u8);
        }
        b
    }

    #[test]
    fn collision_map_reads_surface_and_classifies_walls() {
        let map = wrd::parse(&synth_wrd()).unwrap();
        let surfaces = collis::parse(&synth_collis()).unwrap();
        let mut surface_bytes = Vec::new();
        for w in &map.surface {
            surface_bytes.push(*w as u8);
            surface_bytes.push((*w >> 8) as u8);
        }
        let t = BuiltinTrack {
            width: map.width,
            height: map.height,
            picture: map.picture,
            surface_bytes,
            map_height: map.height as u16,
            surfaces,
            direction: None,
            small_scale: false,
            start: StartGrid { x0: 0, y0: 0, x1: 0, y1: 0 },
            start_picture: Vec::new(),
            memory: Vec::new(),
        };
        // Tile (col=0,row=0) = surface 0 → open; tile (col=1,row=1) = surface 0x21 → wall tile.
        assert_eq!(t.tile_code(0, 0), 0, "open tile");
        assert_eq!(t.tile_code(32, 32) as u8, 0x21, "wall tile number");
        // The wall tile's cells are all 0x20 → is_wall true; the open tile → false.
        assert!(t.is_wall(0x21, 32, 32), "wall tile cell is a wall");
        assert!(!t.is_wall(0, 0, 0), "open tile is not a wall");
    }
}
