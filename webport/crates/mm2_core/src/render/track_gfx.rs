//! Building the track-graphics blobs the faithful rasterizer consumes, from the player's own
//! original files — the device-independent part of `load_track_graphics` (`0x10833`).
//!
//! The shipped game decodes the track's GRFS block PCX into a work buffer and then **reorders**
//! the pixel bytes in place so its planar blitter can address 4-pixel columns cheaply; the
//! result is the in-memory tile sheet the renderer's background-pattern read indexes
//! (`redraw_frame.py` reads it live from `0x162a00`). The reorder is a 4×4 byte transpose of
//! every 16-byte group starting at the `0x314` data offset, repeated `0x60b8` times.
//!
//! `WARNING — unverified`: this is faithful **by construction** from the `0x10833` decompile, but
//! its output (the built tile sheet) has **no static reference** — the only oracle is the live
//! game's memory, which is deferred by project choice. The *consumption* of these blobs
//! ([`super::raster`]) is separately verified against the real frame. See the project memory note
//! "GRAPHICS-BUILD IS ORACLE-GATED".

/// The `0x314`-byte header the game keeps in front of the tile pixel data (the renderer skips it
/// via `super::raster::TILES_DATA_OFFSET`).
pub const TILES_DATA_OFFSET: usize = 0x314;

/// Number of 16-byte groups `load_track_graphics` transposes (the fixed GRFS work-buffer span).
const DEINTERLEAVE_GROUPS: usize = 0x60b8;

/// Transpose every 16-byte group in `data` as a 4×4 byte matrix (`new[4*j+i] = old[4*i+j]`), in
/// place, for up to [`DEINTERLEAVE_GROUPS`] groups — `load_track_graphics`'s `puVar11` loop. This
/// is an involution per group (applying it twice restores the input).
pub fn deinterleave_tiles(data: &mut [u8]) {
    let groups = DEINTERLEAVE_GROUPS.min(data.len() / 16);
    for g in 0..groups {
        let base = g * 16;
        let mut old = [0u8; 16];
        old.copy_from_slice(&data[base..base + 16]);
        for i in 0..4 {
            for j in 0..4 {
                data[base + 4 * j + i] = old[4 * i + j];
            }
        }
    }
}

/// Build the in-memory **tile sheet** blob from the track's decoded GRFS picture pixels, in the
/// `[0x314 header][reordered pixels]` layout [`super::raster::RenderState::from_blobs`] expects
/// for its `tiles` argument. `grfs_pixels` are the raw indexed pixels from the GRFS PCX (320 wide
/// in the shipped tracks); they are copied after the header and then deinterleaved in place.
pub fn build_tile_sheet(grfs_pixels: &[u8]) -> Vec<u8> {
    let mut blob = vec![0u8; TILES_DATA_OFFSET + grfs_pixels.len()];
    blob[TILES_DATA_OFFSET..].copy_from_slice(grfs_pixels);
    deinterleave_tiles(&mut blob[TILES_DATA_OFFSET..]);
    blob
}

/// The sprite sheet's planar row stride (bytes) and per-plane stride, matching the verified
/// sprite read `spr[320*sy + 80*(sx&3) + (sx>>2)]` in [`super::raster`] / `redraw_frame.py`.
const SPR_ROW_STRIDE: usize = 320;
const SPR_PLANE_STRIDE: usize = 80;

/// Pack a linear sprite image (`pixels`, row-major, `width` ≤ 320) into the **planar** sprite
/// sheet layout the rasterizer reads — `sheet[320*sy + 80*(sx&3) + (sx>>2)] = pixels[sy*width +
/// sx]`. This is the device-independent effect of `load_vehicle_sprites`'s reorder
/// (`0x19080`), expressed directly against the *verified* sprite-read layout (so it is correct
/// by the rasterizer's pixel-tested consumption rather than by replaying the in-place pointer
/// arithmetic). Returns a `320*height`-byte sheet.
pub fn build_sprite_sheet(pixels: &[u8], width: usize) -> Vec<u8> {
    if width == 0 || width > SPR_ROW_STRIDE {
        return Vec::new();
    }
    let height = pixels.len() / width;
    let mut sheet = vec![0u8; SPR_ROW_STRIDE * height];
    for sy in 0..height {
        for sx in 0..width {
            let dst = SPR_ROW_STRIDE * sy + SPR_PLANE_STRIDE * (sx & 3) + (sx >> 2);
            sheet[dst] = pixels[sy * width + sx];
        }
    }
    sheet
}

/// One entry of the car direction→sprite table (`vehicle_shape_table` `0x7912c`): which base
/// sprite frame to draw for a facing, the sprite's half-size draw offset, and the mirror flags
/// the rasterizer applies (bit 0 = horizontal flip, bit 1 = vertical flip — matching
/// [`super::raster`]'s `flags & 1` / `flags & 2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeEntry {
    /// Base frame number (0..8) of the vehicle.
    pub frame: u16,
    /// `car_sprite_x_offset` — the +x the draw uses (`0x37…`); small, in pixels.
    pub xoff: i16,
    /// `car_sprite_y_offset`.
    pub yoff: i16,
    /// Mirror flags: bit 0 = flip X, bit 1 = flip Y (0..3).
    pub flags: u16,
}

/// `vehicle_shape_table` (`0x7912c`): the 32 car facings mapped to 9 base frames (0..8) reflected
/// by the four flip combinations, exactly as the shipped table lays them out. Indexed by
/// `car_direction` (0..31, 0 = up, clockwise). Static data in the binary.
pub const VEHICLE_SHAPE_TABLE: [[i16; 4]; 32] = [
    [0, 4, 4, 0x0], [1, 4, 4, 0x0], [2, 4, 4, 0x0], [3, 4, 4, 0x0],
    [4, 4, 4, 0x0], [5, 4, 4, 0x0], [6, 4, 4, 0x0], [7, 4, 4, 0x0],
    [8, 4, 4, 0x0], [7, 4, 5, 0x2], [6, 4, 5, 0x2], [5, 4, 5, 0x2],
    [4, 4, 5, 0x2], [3, 4, 5, 0x2], [2, 4, 5, 0x2], [1, 4, 5, 0x2],
    [0, 4, 5, 0x2], [1, 5, 5, 0x3], [2, 5, 5, 0x3], [3, 5, 5, 0x3],
    [4, 5, 5, 0x3], [5, 5, 5, 0x3], [6, 5, 5, 0x3], [7, 5, 5, 0x3],
    [8, 5, 5, 0x3], [7, 5, 4, 0x1], [6, 5, 4, 0x1], [5, 5, 4, 0x1],
    [4, 5, 4, 0x1], [3, 5, 4, 0x1], [2, 5, 4, 0x1], [1, 5, 4, 0x1],
];

/// Which vehicle shape set a track's car uses. Selected per race by the vehicle index
/// (`0x8162f`) into the vehicle struct at `0x6024c + idx*16`: `+4` is the frame-records pointer
/// and `+0xc` the direction-table pointer. The three distinct (records, dir-table) pairs seen
/// across all 60 vehicles are captured here. The sprite **size** differs (24/32/40 px), so the
/// frame records and the sheet they are built from must agree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VehicleVariant {
    /// 24×24 car frames — records `0x7b6e0`, dir table `0x7912c`. The usual cars.
    #[default]
    Normal,
    /// 32×32 car frames — records `0x7b80e`, dir table `0x793ac`. Dumper, monster, dragster.
    Big,
    /// 40×40 car frames — records `0x7b93c`, dir table `0x7962c`. The bonus-stage car
    /// (tracks 55-59, not main racing).
    Bonus,
}

/// Per-track shape variant, parallel to [`VEHICLE_FILES`] (from the `+4`/`+0xc` pointers of each
/// vehicle struct). Everything is [`VehicleVariant::Normal`] except the `Big` dumper/monster/
/// dragster tracks and the `Bonus` tracks 55-59.
pub const VEHICLE_VARIANTS: [VehicleVariant; 60] = {
    let mut v = [VehicleVariant::Normal; 60];
    v[4] = VehicleVariant::Big;
    v[8] = VehicleVariant::Big;
    v[10] = VehicleVariant::Big;
    v[22] = VehicleVariant::Big;
    v[23] = VehicleVariant::Big;
    v[24] = VehicleVariant::Big;
    v[39] = VehicleVariant::Big;
    v[40] = VehicleVariant::Big;
    v[55] = VehicleVariant::Bonus;
    v[56] = VehicleVariant::Bonus;
    v[57] = VehicleVariant::Bonus;
    v[58] = VehicleVariant::Bonus;
    v[59] = VehicleVariant::Bonus;
    v
};

/// The [`VehicleVariant`] for a race vehicle index (out of range → `Normal`, the safe default).
pub fn vehicle_variant(track: usize) -> VehicleVariant {
    VEHICLE_VARIANTS.get(track).copied().unwrap_or(VehicleVariant::Normal)
}

/// `vehicle_shape_table` for the **big** vehicles (`0x793ac`): same frame/flip layout as
/// [`VEHICLE_SHAPE_TABLE`], only the small per-facing draw offsets differ (0/1 here vs 4/5).
pub const VEHICLE_SHAPE_TABLE_BIG: [[i16; 4]; 32] = [
    [0, 0, 0, 0x0], [1, 0, 0, 0x0], [2, 0, 0, 0x0], [3, 0, 0, 0x0],
    [4, 0, 0, 0x0], [5, 0, 0, 0x0], [6, 0, 0, 0x0], [7, 0, 0, 0x0],
    [8, 0, 0, 0x0], [7, 0, 1, 0x2], [6, 0, 1, 0x2], [5, 0, 1, 0x2],
    [4, 0, 1, 0x2], [3, 0, 1, 0x2], [2, 0, 1, 0x2], [1, 0, 1, 0x2],
    [0, 0, 1, 0x2], [1, 1, 1, 0x3], [2, 1, 1, 0x3], [3, 1, 1, 0x3],
    [4, 1, 1, 0x3], [5, 1, 1, 0x3], [6, 1, 1, 0x3], [7, 1, 1, 0x3],
    [8, 1, 1, 0x3], [7, 1, 0, 0x1], [6, 1, 0, 0x1], [5, 1, 0, 0x1],
    [4, 1, 0, 0x1], [3, 1, 0, 0x1], [2, 1, 0, 0x1], [1, 1, 0, 0x1],
];

/// `vehicle_shape_table` for the **bonus** car (`0x7962c`): same frame/flip layout; draw offsets
/// are -4/-3 (int16). Only the frame and flip bits are consumed by the rasterizer.
pub const VEHICLE_SHAPE_TABLE_BONUS: [[i16; 4]; 32] = [
    [0, -4, -4, 0x0], [1, -4, -4, 0x0], [2, -4, -4, 0x0], [3, -4, -4, 0x0],
    [4, -4, -4, 0x0], [5, -4, -4, 0x0], [6, -4, -4, 0x0], [7, -4, -4, 0x0],
    [8, -4, -4, 0x0], [7, -4, -3, 0x2], [6, -4, -3, 0x2], [5, -4, -3, 0x2],
    [4, -4, -3, 0x2], [3, -4, -3, 0x2], [2, -4, -3, 0x2], [1, -4, -3, 0x2],
    [0, -4, -3, 0x2], [1, -3, -3, 0x3], [2, -3, -3, 0x3], [3, -3, -3, 0x3],
    [4, -3, -3, 0x3], [5, -3, -3, 0x3], [6, -3, -3, 0x3], [7, -3, -3, 0x3],
    [8, -3, -3, 0x3], [7, -3, -4, 0x1], [6, -3, -4, 0x1], [5, -3, -4, 0x1],
    [4, -3, -4, 0x1], [3, -3, -4, 0x1], [2, -3, -4, 0x1], [1, -3, -4, 0x1],
];

/// The direction→shape table for a [`VehicleVariant`].
fn vehicle_shape_table(variant: VehicleVariant) -> &'static [[i16; 4]; 32] {
    match variant {
        VehicleVariant::Normal => &VEHICLE_SHAPE_TABLE,
        VehicleVariant::Big => &VEHICLE_SHAPE_TABLE_BIG,
        VehicleVariant::Bonus => &VEHICLE_SHAPE_TABLE_BONUS,
    }
}

/// Entries 32 to 79 of all three shape tables, for the crash states `0x20..0x4f`: the frame, and
/// one offset for both axes. Frames 9 to 14 belong to the vehicle, 31 to 42 are shared.
const CRASH_SHAPES: [(u16, i16); 48] = [
    (9, 4), (10, 4), (11, 4), (12, 4), (13, 4), (14, 4), (31, 0), (31, 0),
    (31, 0), (31, 0), (31, 0), (31, 0), (31, 0), (31, 0), (32, 12), (33, 4),
    (34, 4), (35, 4), (36, 4), (31, 4), (37, 4), (38, 4), (39, 4), (40, 4),
    (41, 8), (42, 8), (31, 4), (37, 4), (38, 4), (39, 4), (40, 4), (41, 8),
    (42, 8), (31, 4), (42, 8), (41, 8), (40, 4), (39, 4), (38, 4), (37, 4),
    (31, 4), (37, 4), (38, 4), (39, 4), (40, 4), (41, 8), (42, 8), (31, 4),
];

/// The sprite [`ShapeEntry`] for a `car_state`: the drawn direction (0 to 31) or a crash state.
pub fn direction_shape_for(variant: VehicleVariant, state: u16) -> ShapeEntry {
    if let Some(&(frame, offset)) = (state as usize).checked_sub(32).and_then(|i| CRASH_SHAPES.get(i)) {
        let offset = match (variant, state) {
            (VehicleVariant::Bonus, 0x20) => -4,
            (VehicleVariant::Bonus, 0x21 | 0x22) => 0,
            _ => offset,
        };
        return ShapeEntry { frame, xoff: offset, yoff: offset, flags: 0 };
    }
    let direction = state;
    let e = vehicle_shape_table(variant)[(direction & 31) as usize];
    ShapeEntry { frame: e[0] as u16, xoff: e[1], yoff: e[2], flags: e[3] as u16 }
}

/// How far from its position a car is drawn in any `car_state` 0..0x4f, the crash animations
/// included (words 1 and 2 of the 80 entries at `0x7912c`, `0x793ac`, `0x7962c`).
pub fn sprite_offset(variant: VehicleVariant, state: u16) -> (i16, i16) {
    let both = match (state, variant) {
        (0..=0x1f, _) => {
            let e = direction_shape_for(variant, state);
            return (e.xoff, e.yoff);
        }
        (0x20, VehicleVariant::Bonus) => -4,
        (0x21 | 0x22, VehicleVariant::Bonus) | (0x26..=0x2d, _) => 0,
        (0x2e, _) => 12,
        (0x38 | 0x39 | 0x3f | 0x40 | 0x42 | 0x43 | 0x4d | 0x4e, _) => 8,
        _ => 4,
    };
    (both, both)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_track_vehicle_files_and_variants_match_the_binary() {
        // idx 0 races the jeep; the big dumper/monster/dragster tracks select the big set.
        assert_eq!(vehicle_variant(0), VehicleVariant::Normal);
        assert_eq!(vehicle_variant(4), VehicleVariant::Big);
        assert_eq!(vehicle_variant(22), VehicleVariant::Big);
        assert_eq!(vehicle_variant(39), VehicleVariant::Big);
        assert_eq!(vehicle_variant(55), VehicleVariant::Bonus);
        // Out of range → None / the safe Normal default (no panic).
        assert_eq!(vehicle_variant(60), VehicleVariant::Normal);
    }

    #[test]
    fn deinterleave_is_a_per_group_transpose() {
        // One 16-byte group 0..16 → columns gathered: new[4j+i] = old[4i+j].
        let mut d: Vec<u8> = (0..16).collect();
        deinterleave_tiles(&mut d);
        assert_eq!(d, vec![0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15]);
    }

    #[test]
    fn deinterleave_is_an_involution() {
        let orig: Vec<u8> = (0..64u16).map(|b| (b * 7 % 251) as u8).collect();
        let mut d = orig.clone();
        deinterleave_tiles(&mut d);
        deinterleave_tiles(&mut d);
        assert_eq!(d, orig, "applying the transpose twice restores the data");
    }

    #[test]
    fn build_tile_sheet_has_header_then_reordered_pixels() {
        let px: Vec<u8> = (0..32u16).map(|b| b as u8).collect();
        let blob = build_tile_sheet(&px);
        assert_eq!(blob.len(), TILES_DATA_OFFSET + px.len());
        assert!(blob[..TILES_DATA_OFFSET].iter().all(|&b| b == 0), "0x314 header is zero");
        // First group reordered; the header is untouched.
        assert_eq!(&blob[TILES_DATA_OFFSET..TILES_DATA_OFFSET + 16], &[0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15]);
    }
}
