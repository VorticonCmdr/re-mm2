//! Race-frame software rasterizer, ported pixel-for-pixel from the validated reference
//! `redraw()` in `docs/tools/redraw_frame.py` (which already matches the real game — see
//! `docs/graphics.md`). The port is verified against that Python reference by the
//! differential harness (`webport/tools/raster_fixture.py` → `tests/raster.rs`).
//!
//! The frame is built in two passes, mirroring the original. First the background
//! (`draw_background`, `0x10e93`, which dispatches to the full-scale `draw_background_full`
//! `0x10fb9` or the half-scale `draw_background_small` `0x110e6`), drawn into a `W+16`-wide
//! buffer so the spare 16 columns can hide sprites at the edges and give fine horizontal
//! scrolling. Then the sprite list (`draw_sprite_list`, `0x148f5`), drawn last-entry-first so
//! the first entry ends up on top. Finally each row is cropped to `[fine .. fine+W]` (the VGA
//! pixel-panning the hardware did).
//!
//! Geometry is done in `i64` to reproduce Python's unbounded integers exactly; floor
//! division / modulo use `div_euclid`/`rem_euclid` so negatives match Python semantics.

use crate::fileio::pcx::Picture;

/// Track-tile blob skips a 0x314-byte header before the planar picture bytes begin.
const TILES_DATA_OFFSET: usize = 0x314;
/// The GRFS picture and the track-tile blob are both 320 pixels wide.
const GRFS_STRIDE: i64 = 320;
/// The repeated background pattern is tile 256 of the track picture, at x 192, y 800.
const PATTERN_X: i64 = 192;
const PATTERN_Y: i64 = 800;
/// Decoded sprite sheet: VGA mode-X planar, 4 planes of 80 bytes → 320 bytes per row.
const SPRITE_SHEET_STRIDE: i64 = 320;
const SPRITE_PLANE_STRIDE: i64 = 80;
/// `sprite_list` stores its own byte length (entry count × 12) at offset 0x800.
const LIST_COUNT_OFFSET: usize = 0x800;

#[inline]
fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
#[inline]
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// One entry of `sprite_shapes` (`0x7f680`, 8 bytes): a pointer into the sprite sheet, the
/// width in eighths of a pixel-column and the height. Matches the Python `<IBxB` unpack
/// (pointer, width/8 at +4, height at +6; byte +5 and +7 unused).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpriteFrame {
    /// Live pointer as stored in the table; the sheet offset is `ptr - (ptrbase + spr_base)`.
    pub ptr: u32,
    /// Width measured in columns of 8 pixels (so pixel width is `8 * width8`).
    pub width8: u8,
    /// Height in pixels.
    pub height: u8,
}

/// One entry of `sprite_list` (`0x7fe80`, 12 bytes). See `docs/graphics.md` § Sprites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprite {
    /// Screen x + 128.
    pub x: u16,
    /// Screen y + 128.
    pub y: u16,
    /// Shape number, index into [`RenderState::frames`].
    pub shape: u16,
    /// Bit 0: mirror left-right. Bit 1: upside down. ≥ 16: always in front (ignores depth).
    pub flags: u16,
    /// Car colour 0-3 (adds `4*car` to the colour), or `0xffff` for none.
    pub car: u16,
    /// 0: position is the sprite's middle. 1: upper-left corner. 2: corner, drawn as shadow.
    pub kind: u16,
}

/// Everything `redraw()` reads out of the game's drawing state `s`, modelled as explicit
/// fields. The raw `w` blob is decoded into [`width`](Self::width)/[`height`](Self::height)/
/// [`cx`](Self::cx)/[`cy`](Self::cy); `tiles` and `map` stay as blobs because the original
/// addresses into them with computed byte offsets.
#[derive(Clone, Debug)]
pub struct RenderState {
    /// Screen width `W` (`w` blob offset 0x1c).
    pub width: usize,
    /// Screen height `H` (`w` blob offset 0x20).
    pub height: usize,
    /// Camera x in world pixels (`w` blob offset 12).
    pub cx: u32,
    /// Camera y in world pixels (`w` blob offset 16).
    pub cy: u32,
    /// Picture palette, 256 × RGB (8-bit as stored; unused for index output but kept faithful).
    pub palette: [[u8; 3]; 256],
    /// `shadow_colours` (`0x162a60`): maps a ground colour to its dark grey.
    pub shadow: [u8; 256],
    /// `sprite_shapes` table.
    pub frames: Vec<SpriteFrame>,
    /// `sprite_list` entries (exactly the count stored at offset 0x800).
    pub sprites: Vec<Sprite>,
    /// Decoded sprite sheet bytes (planar).
    pub spr: Vec<u8>,
    /// Base live address of the sprite sheet (`SPR`).
    pub spr_base: u32,
    /// Data-segment base (`ptrbase`); frame pointers are relative to `ptrbase + spr_base`.
    pub ptrbase: u32,
    /// Track-tile blob (first `0x314` bytes are a header).
    pub tiles: Vec<u8>,
    /// Track map: big-endian `w`,`h` in the first 4 bytes, then little-endian u16 tiles.
    pub map: Vec<u8>,
    /// Which vehicle shape set the cars use this race — selects the direction table
    /// ([`super::track_gfx::direction_shape_for`]) and must match the frame records the
    /// [`frames`](Self::frames) table was built from. Defaults to
    /// [`super::track_gfx::VehicleVariant::Normal`]; the race builder sets it per track.
    pub vehicle_variant: super::track_gfx::VehicleVariant,
}

impl RenderState {
    /// Build a `RenderState` from the game's raw blobs, decoding exactly as `redraw()`/`dump()`
    /// do. Used by the differential harness to reconstruct a dumped (or synthetic) `s` dict.
    #[allow(clippy::too_many_arguments)]
    pub fn from_blobs(
        w_blob: &[u8],
        pal: &[u8],
        shadow_blob: &[u8],
        frames_blob: &[u8],
        list_blob: &[u8],
        spr: Vec<u8>,
        spr_base: u32,
        ptrbase: u32,
        tiles: Vec<u8>,
        map: Vec<u8>,
    ) -> RenderState {
        let width = u32le(w_blob, 0x1c) as usize;
        let height = u32le(w_blob, 0x20) as usize;
        let cx = u32le(w_blob, 12);
        let cy = u32le(w_blob, 16);

        let mut palette = [[0u8; 3]; 256];
        for (i, p) in palette.iter_mut().enumerate() {
            *p = [pal[3 * i], pal[3 * i + 1], pal[3 * i + 2]];
        }
        let mut shadow = [0u8; 256];
        shadow.copy_from_slice(&shadow_blob[..256]);

        let frames = (0..frames_blob.len() / 8)
            .map(|i| SpriteFrame {
                ptr: u32le(frames_blob, 8 * i),
                width8: frames_blob[8 * i + 4],
                height: frames_blob[8 * i + 6],
            })
            .collect();

        let count = (u32le(list_blob, LIST_COUNT_OFFSET) / 12) as usize;
        let sprites = (0..count)
            .map(|i| {
                let o = 12 * i;
                Sprite {
                    x: u16le(list_blob, o),
                    y: u16le(list_blob, o + 2),
                    shape: u16le(list_blob, o + 4),
                    flags: u16le(list_blob, o + 6),
                    car: u16le(list_blob, o + 8),
                    kind: u16le(list_blob, o + 10),
                }
            })
            .collect();

        RenderState {
            width,
            height,
            cx,
            cy,
            palette,
            shadow,
            frames,
            sprites,
            spr,
            spr_base,
            ptrbase,
            tiles,
            map,
            vehicle_variant: super::track_gfx::VehicleVariant::Normal,
        }
    }
}

/// The scrambled column index into a tile row used to build the background pattern, matching
/// `(x & 16) + x % 4 * 4 + x % 16 // 4` in the Python. Factored out so the odd addressing can
/// be unit-tested in isolation.
#[inline]
pub(crate) fn pattern_column(x: i64) -> i64 {
    (x & 16) + (x % 4) * 4 + (x % 16) / 4
}

/// Byte offset of world pixel (`wx`,`wy`) inside the GRFS picture, given its 32×32 tile number
/// `k` (tiles are packed 10 per row) and the on-screen tile size `t` (32, or 16 at half scale).
/// Matches `(k // 10 * 32 + wy % t) * 320 + k % 10 * 32 + wx % t`.
#[inline]
pub(crate) fn grfs_pixel_index(k: i64, wx: i64, wy: i64, t: i64) -> i64 {
    (k.div_euclid(10) * 32 + wy.rem_euclid(t)) * GRFS_STRIDE
        + k.rem_euclid(10) * 32
        + wx.rem_euclid(t)
}

/// Draw the whole background into `img` (a `(W+16) × H` buffer). The on-screen tile size `t`
/// is 32 at full scale or 16 on the half-height tracks 19/30/50, selecting between
/// `draw_background_full` (`0x10fb9`) and `draw_background_small` (`0x110e6`); the dispatch
/// itself is `draw_background` (`0x10e93`).
///
// mm2_fn 0x10e93  draw_background (dispatch)
// mm2_fn 0x10fb9  draw_background_full (t = 32)
// mm2_fn 0x110e6  draw_background_small (t = 16)
fn draw_background(s: &RenderState, grfs: &Picture, img: &mut [u8], stride: usize, t: i64, cy: i64) {
    let cx = s.cx as i64;
    let fine = cx & 15;
    let px = &grfs.pixels;

    // The repeated 32×32 pattern (tile 256 of the track picture), read out of the tile blob
    // through the scrambled column addressing. Colour 0 in a background tile shows this.
    let td = &s.tiles[TILES_DATA_OFFSET..];
    let mut pat = [[0u8; 32]; 32];
    for (y, row) in pat.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            let col = pattern_column(x as i64);
            let idx = (PATTERN_Y + y as i64) * GRFS_STRIDE + PATTERN_X + col;
            // Bounds-safe: a GRFS sheet smaller than the pattern region (an unusual/synthetic
            // track) reads 0 rather than panicking. Identical to `td[idx]` for a full-size
            // sheet, so the pixel-exact reference tests are unaffected.
            *cell = td.get(idx as usize).copied().unwrap_or(0);
        }
    }

    // Map header: big-endian width/height, then the first (tile) layer as little-endian u16.
    let mw = ((s.map[0] as i64) << 8) | s.map[1] as i64;
    let mh = ((s.map[2] as i64) << 8) | s.map[3] as i64;

    for y in 0..s.height as i64 {
        for x in 0..(s.width as i64 + 16) {
            let wx = cx - fine + x;
            let wy = cy + y;
            // Column-major map lookup; the picture wraps around the edges of the map.
            let map_idx = wx.div_euclid(t).rem_euclid(mw) * mh + wy.div_euclid(t).rem_euclid(mh);
            let k = u16le(&s.map, 4 + 2 * map_idx as usize) as i64;
            let q = grfs_pixel_index(k, wx, wy, t);
            let base = if (q as usize) < px.len() {
                px[q as usize]
            } else {
                0
            };
            // Colour 0 is a hole: the pattern shows through (it is positioned by the world
            // coordinates, so it looks like a far-away fixed layer).
            let val = if base != 0 {
                base
            } else {
                pat[wy.rem_euclid(32) as usize][wx.rem_euclid(32) as usize]
            };
            img[y as usize * stride + x as usize] = val;
        }
    }
}

/// Draw `sprite_list` into `img`, last entry first (so the first entry lands on top).
///
// mm2_fn 0x148f5  draw_sprite_list
pub fn draw_sprite_list(s: &RenderState, img: &mut [u8], depth: bool) {
    let (stride, fine) = (s.width + 16, s.cx as i64 & 15);
    let sw = s.width as i64;
    let sh = s.height as i64;
    for sp in s.sprites.iter().rev() {
        // Without the player's sprite sheets there are no shapes.
        let Some(&frame) = s.frames.get(sp.shape as usize) else { continue };
        let fw = frame.width8 as i64; // the "w" of the Python: width in 8-pixel columns
        let fh = frame.height as i64; // the "h": height in pixels
        let p = frame.ptr as i64 - (s.ptrbase as i64 + s.spr_base as i64);

        let mut x = sp.x as i64;
        let mut y = sp.y as i64;
        // kind 1/2 give the upper-left corner; shift to the centre the maths below assumes.
        if sp.kind != 0 {
            x += 4 * fw;
            y += fh / 2;
        }
        let left = x - 128 - (4 * fw - 1) + fine;
        let top = y - 128 - (fh - 1).div_euclid(2);
        let colour = if sp.car == 0xffff {
            0
        } else {
            4 * sp.car as i64
        };
        let flags = sp.flags as i64;

        let y_start = 0.max(-top);
        let y_end = fh.min(sh - top);
        let x_start = 0.max(-left);
        let x_end = (8 * fw).min(sw + 16 - left);

        let mut yy = y_start;
        while yy < y_end {
            let mut xx = x_start;
            while xx < x_end {
                let sx = if flags & 1 != 0 { 8 * fw - 1 - xx } else { xx };
                let sy = if flags & 2 != 0 { fh - 1 - yy } else { yy };
                let v = s.spr[(p + SPRITE_SHEET_STRIDE * sy
                    + SPRITE_PLANE_STRIDE * (sx & 3)
                    + (sx >> 2)) as usize];
                let pos = (top + yy) as usize * stride + (left + xx) as usize;
                let d = img[pos];
                if sp.kind == 2 {
                    // Shadow: darken the ground only where the sprite's own shape is opaque.
                    if v != 0 {
                        img[pos] = s.shadow[d as usize];
                    }
                } else {
                    // The colour number is the depth: a sprite pixel wins only if its colour
                    // is higher than what is there. Flags ≥ 16 (and the --nodepth mode) ignore
                    // this and draw wherever the pixel is non-zero.
                    let draw = if depth && flags < 16 {
                        v as i64 > d as i64
                    } else {
                        v != 0
                    };
                    if draw {
                        img[pos] = (v as i64 | colour) as u8;
                    }
                }
                xx += 1;
            }
            yy += 1;
        }
    }
}

/// Render one race frame to `W*H` indexed pixels, reproducing `redraw()` exactly.
///
/// * `grfs` — the track's GRFS picture, decoded with [`crate::fileio::pcx::parse`].
/// * `half` — the half-height tracks 19/30/50 (tiles cover 16 screen pixels, not 32).
/// * `sprites` — draw the sprite list (false = background only).
/// * `depth` — apply the colour-as-depth test (false = `--nodepth`, draw any non-zero pixel).
pub fn render_frame(
    s: &RenderState,
    grfs: &Picture,
    half: bool,
    sprites: bool,
    depth: bool,
) -> Vec<u8> {
    crop(s, &render_wide(s, grfs, half, sprites, depth))
}

/// [`render_frame`] with the 16 spare columns the original draws, as the start zoom needs them.
pub fn render_wide(s: &RenderState, grfs: &Picture, half: bool, sprites: bool, depth: bool) -> Vec<u8> {
    let t: i64 = if half { 16 } else { 32 };
    let cy = if half { (s.cy / 2) as i64 } else { s.cy as i64 };
    let stride = s.width + 16;
    let mut img = vec![0u8; stride * s.height];
    draw_background(s, grfs, &mut img, stride, t, cy);
    if sprites {
        draw_sprite_list(s, &mut img, depth);
    }
    img
}

/// The part on the screen: pixel panning keeps `width` columns starting at the fine position.
pub fn crop(s: &RenderState, wide: &[u8]) -> Vec<u8> {
    let fine = s.cx as usize & 15;
    wide.chunks_exact(s.width + 16).flat_map(|row| &row[fine..fine + s.width]).copied().collect()
}

/// `shift_pattern_right`, `_left`, `_down`, `_up` (`0x11da2..0x11e5f`): move the pattern in the
/// tile blob to the right and down; what leaves comes in at the other side.
pub fn move_pattern(tiles: &mut [u8], right: u32, down: u32) {
    let (right, down) = (right as usize & 31, down as usize & 31);
    let at = |x: usize, y: usize| {
        TILES_DATA_OFFSET + (PATTERN_Y as usize + y) * GRFS_STRIDE as usize + PATTERN_X as usize + pattern_column(x as i64) as usize
    };
    if (right, down) == (0, 0) || tiles.len() <= at(31, 31) {
        return;
    }
    let old: [[u8; 32]; 32] = std::array::from_fn(|y| std::array::from_fn(|x| tiles[at(x, y)]));
    for (y, row) in old.iter().enumerate() {
        for (x, &pixel) in row.iter().enumerate() {
            tiles[at((x + right) & 31, (y + down) & 31)] = pixel;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_column_matches_reference() {
        // The exact sequence Python's `(x & 16) + x % 4 * 4 + x % 16 // 4` produces for 0..32.
        let expected: [i64; 32] = [
            0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15, // x 0..15
            16, 20, 24, 28, 17, 21, 25, 29, 18, 22, 26, 30, 19, 23, 27, 31, // x 16..31
        ];
        for (x, &e) in expected.iter().enumerate() {
            assert_eq!(pattern_column(x as i64), e, "column x={x}");
        }
    }

    #[test]
    fn grfs_pixel_index_full_scale() {
        // Tile 0, pixel (5,7): row 7 of the first tile → 7*320 + 5.
        assert_eq!(grfs_pixel_index(0, 5, 7, 32), 7 * 320 + 5);
        // Tile 11 is at tile-column 1, tile-row 1; world (33,65) → within-tile (1,1).
        // (1*32 + 1)*320 + 1*32 + 1.
        assert_eq!(grfs_pixel_index(11, 33, 65, 32), 33 * 320 + 33);
    }

    #[test]
    fn grfs_pixel_index_half_scale_uses_top_left_quarter() {
        // At half scale t=16: within-tile coords wrap at 16, selecting the upper-left 16×16
        // of the 32-wide GRFS tile, but the tile stride is still 32.
        assert_eq!(grfs_pixel_index(0, 20, 18, 16), (2 * 320) + 4);
    }

    #[test]
    fn from_blobs_decodes_scalar_fields() {
        let mut w = vec![0u8; 0xc0];
        w[12..16].copy_from_slice(&517u32.to_le_bytes()); // cx
        w[16..20].copy_from_slice(&40u32.to_le_bytes()); // cy
        w[0x1c..0x20].copy_from_slice(&48u32.to_le_bytes()); // W
        w[0x20..0x24].copy_from_slice(&32u32.to_le_bytes()); // H
        let pal = vec![0u8; 768];
        let shadow = vec![0u8; 256];
        // Two shape frames: ptr, width8 at +4, height at +6.
        let mut frames = vec![0u8; 16];
        frames[0..4].copy_from_slice(&0x2000_0000u32.to_le_bytes());
        frames[4] = 2;
        frames[6] = 24;
        frames[8..12].copy_from_slice(&0x2000_0100u32.to_le_bytes());
        frames[12] = 1;
        frames[14] = 8;
        // One sprite in the list; count (×12) at offset 0x800.
        let mut list = vec![0u8; 0x804];
        list[0..2].copy_from_slice(&200u16.to_le_bytes());
        list[2..4].copy_from_slice(&150u16.to_le_bytes());
        list[4..6].copy_from_slice(&1u16.to_le_bytes());
        list[6..8].copy_from_slice(&3u16.to_le_bytes());
        list[8..10].copy_from_slice(&2u16.to_le_bytes());
        list[10..12].copy_from_slice(&2u16.to_le_bytes());
        list[0x800..0x804].copy_from_slice(&12u32.to_le_bytes());

        let s = RenderState::from_blobs(
            &w,
            &pal,
            &shadow,
            &frames,
            &list,
            vec![0u8; 16],
            0x1000_0000,
            0x0000_0000,
            vec![0u8; TILES_DATA_OFFSET],
            vec![0u8; 8],
        );
        assert_eq!((s.width, s.height), (48, 32));
        assert_eq!((s.cx, s.cy), (517, 40));
        assert_eq!(s.frames.len(), 2);
        assert_eq!(s.frames[0], SpriteFrame { ptr: 0x2000_0000, width8: 2, height: 24 });
        assert_eq!(s.frames[1], SpriteFrame { ptr: 0x2000_0100, width8: 1, height: 8 });
        assert_eq!(s.sprites.len(), 1);
        assert_eq!(
            s.sprites[0],
            Sprite { x: 200, y: 150, shape: 1, flags: 3, car: 2, kind: 2 }
        );
    }
}
