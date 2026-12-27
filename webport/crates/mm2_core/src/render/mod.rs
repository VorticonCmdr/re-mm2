//! Race-frame software rasterizer (Phase C). Ported from the validated reference
//! `docs/tools/redraw_frame.py` (`redraw()`), which reproduces the rules in
//! `docs/graphics.md` and was already shown to match the real game. Verified pixel-for-pixel
//! against that Python reference by the differential harness (see webport/tools).
//!
//! Filled in by the rendering workstream.

pub mod race_picture;
pub mod race_queue;
pub mod raster;

// General-purpose drawing primitives (device-independent: palette indices in, palette
// indices out), ported from the game's low-level mode-X blitters and sprite-data loaders.
// Kept semantically consistent with `raster` (same transparency, depth and shadow rules).
//
// `sprite` — the sprite/shadow blitters, position dispatchers and list-queue helpers
// (draw_sprite_shape, draw_shadow_shape, draw_sprite/_type1/_type2, queue_*).
// `shapes` — read_sprite_shapes: decode the on-disk shape descriptors into the frame table
// the blitters index.
//
// Still `todo` (tracked in webport/ledger.csv): the tile-column drawers (build_planar_tiles,
// draw_tile_column/_half/_small, draw_small_tiles) and the asset loaders
// (build_shifted_sprites, load_*_sprites). Those are VGA-page / planar-repack / PCX-decode
// glue bound to runtime-filled buffers; the device-independent pixel result of the
// background they feed already lives, 0-pixel-diff, in `raster`.
pub mod shadow;
pub mod track_gfx;
