//! Built-in track data tables, extracted statically from `_MM2_flat.bin`
//! (DOS Micro Machines 2; image_base 0x10000). All addresses below are
//! virtual addresses in that image.
//!
//! Pure data, no I/O, no floats.
//!
//! # Source tables (all indexed by the global `track_number` at `[0x8162f]`)
//!
//! | table                 | VA        | stride            | element                          |
//! |-----------------------|-----------|-------------------|----------------------------------|
//! | WRD map filenames     | `0x7bc7a` | `track*4`         | ptr -> "maps\\NAME.wrd"          |
//! | collision filenames   | `0x78d84` | `track*4`         | ptr -> "data\\collisN.dat"       |
//! | 1plmaps (direction)   | `0x7c0c8` | `track*4`         | ptr -> "maps\\1plmaps\\NAME" or 0 |
//! | GRFS graphics (.pcx)  | `0x7ba6a` | `track*4`         | ptr -> "grfs\\NAME.pcx"          |
//! | small_scale flag      | `0x75b08` | `track*1`         | u8 (0 or 1; 1 = mini variant)    |
//! | start_position grid   | `0x75b44` | `track*8`         | 4 x u16 (see `StartGrid`)        |
//!
//! There are exactly 60 track slots (0..=59): the WRD pointer table runs
//! `0x7bc7a`..`0x7bd6a` (0xF0 = 60*4 bytes), and `0x7bd6a` is the start of the
//! packed WRD string pool. `small_scale` runs `0x75b08`..`0x75b44` (60 bytes),
//! immediately followed by `start_position_table` at `0x75b44`
//! (`0x75b44`..`0x75d24` = 480 = 60*8 bytes; `0x75d24` is the next table).
//!
//! The disassembly confirming the indexing:
//! - `load_track_map`      @0x107af: `ESI=0x7bc7a; EDX=[ESI + track*4]` -> load WRD
//! - `load_collision_data` @0x10719: `ESI=0x78d84; EDX=[ESI + track*4]`
//! - `load_track_graphics` @0x10833: `ESI=0x7c0c8` (1plmaps), then `ESI=0x7ba6a` (pcx),
//!                                    then `small_scale = [0x75b08 + track]`
//! - start grid            @0x184b3: `ESI=0x75b44; EAX=track<<3; words at +0/+2/+4/+6`
//!
//! Six slots have a null WRD pointer and are not real tracks: 17, 32, 50, 51,
//! 53, 54. They are omitted from `TRACKS`. Every filename below was verified to
//! exist (case-insensitively) under `game/MM2/`.
//!
//! Paths use forward slashes and UPPERCASE to match on-disk asset names
//! (e.g. `game/MM2/MAPS/TREEMAP4.WRD`).

/// Files and per-track scalar data the game loads for one built-in track.
///
/// `direction` is `None` when the 1plmaps slot is null (track exists as a WRD
/// map but has no single-player direction map — these are the null `0x7c0c8`
/// entries). `collision` and `graphics` are present for every real track.
pub struct TrackFiles {
    /// Game track_number (the value stored at `[0x8162f]`, index into every table).
    pub number: u16,
    /// WRD map, e.g. "MAPS/TREEMAP4.WRD".
    pub wrd: &'static str,
    /// 1plmaps single-player direction map, e.g. "MAPS/1PLMAPS/TREEMAP4"; `None` if slot null.
    pub direction: Option<&'static str>,
    /// Collision data file, one of DATA/COLLIS1.DAT / COLLIS2.DAT / COLLIS3.DAT.
    pub collision: &'static str,
    /// Track background graphics, e.g. "GRFS/TREEHOUS.PCX".
    pub graphics: &'static str,
    /// small_scale flag from `0x75b08` (1 only for the "mini" tracks 19/30/50).
    pub small_scale: u8,
    /// Starting-grid corners from `start_position_table` (`0x75b44`, 4 u16). See `StartGrid`.
    pub start: StartGrid,
}

/// The four 16-bit words of a `start_position_table` entry (`0x75b44 + track*8`).
///
/// race_setup (@0x184b3) spreads these four words over the four cars as a 2x2
/// grid, using two X values and two Y values:
///   `x0` (word 0) = left column X, `x1` (word 2) = right column X,
///   `y0` (word 1) = top row Y,     `y1` (word 3) = bottom row Y.
///
/// Default placement (most tracks):
///   car0 = (x0, y0), car1 = (x1, y0), car2 = (x0, y1), car3 = (x1, y1).
///
/// For tracks 19 (pooltab2) and 21 (pooltab4) the grid is transposed
/// (@0x18525): car0 = (x0, y0), car1 = (x0, y1), car2 = (x1, y0), car3 = (x1, y1).
///
/// These are the raw table values; race_setup then applies per-track/per-mode
/// jitter offsets (not captured here).
pub struct StartGrid {
    /// word 0 — left-column X.
    pub x0: u16,
    /// word 1 — top-row Y.
    pub y0: u16,
    /// word 2 — right-column X.
    pub x1: u16,
    /// word 3 — bottom-row Y.
    pub y1: u16,
}

const fn t(
    number: u16,
    wrd: &'static str,
    direction: Option<&'static str>,
    collision: &'static str,
    graphics: &'static str,
    small_scale: u8,
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
) -> TrackFiles {
    TrackFiles {
        number,
        wrd,
        direction,
        collision,
        graphics,
        small_scale,
        start: StartGrid { x0, y0, x1, y1 },
    }
}

/// All 54 real built-in tracks (the 60 slots minus the 6 null-WRD slots:
/// 17, 32, 50, 51, 53, 54).
pub const TRACKS: &[TrackFiles] = &[
    t(0,  "MAPS/TREEMAP4.WRD", Some("MAPS/1PLMAPS/TREEMAP4"), "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 1582, 838, 1622, 878),
    t(1,  "MAPS/TREEMAP1.WRD", Some("MAPS/1PLMAPS/TREEMAP1"), "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 1564, 670, 1604, 710),
    t(2,  "MAPS/PINBALL1.WRD", Some("MAPS/1PLMAPS/PINBALL1"), "DATA/COLLIS3.DAT", "GRFS/PINBALLB.PCX", 0, 808, 2102, 848, 2142),
    t(3,  "MAPS/DECORAT1.WRD", Some("MAPS/1PLMAPS/DECORAT1"), "DATA/COLLIS1.DAT", "GRFS/DECORATE.PCX", 0, 570, 1170, 610, 1210),
    t(4,  "MAPS/DINING1.WRD",  Some("MAPS/1PLMAPS/DINING1"),  "DATA/COLLIS1.DAT", "GRFS/DININGBL.PCX", 0, 1524, 910, 1564, 950),
    t(5,  "MAPS/TREEMAP2.WRD", Some("MAPS/1PLMAPS/TREEMAP2"), "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 272, 480, 312, 520),
    t(6,  "MAPS/KITCHEN1.WRD", Some("MAPS/1PLMAPS/KITCHEN1"), "DATA/COLLIS1.DAT", "GRFS/KITCHENB.PCX", 0, 232, 1200, 272, 1240),
    t(7,  "MAPS/TREEMAP3.WRD", Some("MAPS/1PLMAPS/TREEMAP3"), "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 1784, 1110, 1824, 1070),
    t(8,  "MAPS/DINING2.WRD",  Some("MAPS/1PLMAPS/DINING2"),  "DATA/COLLIS1.DAT", "GRFS/DININGBL.PCX", 0, 374, 880, 414, 920),
    t(9,  "MAPS/DECORAT2.WRD", Some("MAPS/1PLMAPS/DECORAT2"), "DATA/COLLIS1.DAT", "GRFS/DECORATE.PCX", 0, 956, 490, 996, 530),
    t(10, "MAPS/DINING3.WRD",  Some("MAPS/1PLMAPS/DINING3"),  "DATA/COLLIS1.DAT", "GRFS/DININGBL.PCX", 0, 408, 738, 448, 778),
    t(11, "MAPS/GARDEN1.WRD",  Some("MAPS/1PLMAPS/GARDEN1"),  "DATA/COLLIS1.DAT", "GRFS/GARDENBL.PCX", 0, 312, 1350, 352, 1390),
    t(12, "MAPS/DECORAT3.WRD", Some("MAPS/1PLMAPS/DECORAT3"), "DATA/COLLIS1.DAT", "GRFS/DECORATE.PCX", 0, 176, 2058, 216, 2098),
    t(13, "MAPS/GARDEN2.WRD",  Some("MAPS/1PLMAPS/GARDEN2"),  "DATA/COLLIS1.DAT", "GRFS/GARDENBL.PCX", 0, 200, 834, 240, 874),
    // T14/T15: WRD maps exist but 1plmaps slot is null (no single-player direction map).
    t(14, "MAPS/GARDEN3.WRD",  None,                          "DATA/COLLIS1.DAT", "GRFS/GARDENBL.PCX", 0, 216, 714, 256, 754),
    t(15, "MAPS/GARDEN4.WRD",  None,                          "DATA/COLLIS1.DAT", "GRFS/GARDENBL.PCX", 0, 1720, 1242, 1760, 1282),
    t(16, "MAPS/GARDEN5.WRD",  Some("MAPS/1PLMAPS/GARDEN5"),  "DATA/COLLIS1.DAT", "GRFS/GARDENBL.PCX", 0, 252, 666, 292, 706),
    // slot 17: null WRD (not a track) -> omitted.
    t(18, "MAPS/POOLTAB1.WRD", Some("MAPS/1PLMAPS/POOLTAB1"), "DATA/COLLIS2.DAT", "GRFS/POOLTABL.PCX", 0, 376, 898, 416, 938),
    // T19: "mini" pool table (small_scale=1, minipool graphics); transposed start grid.
    t(19, "MAPS/POOLTAB2.WRD", None,                          "DATA/COLLIS2.DAT", "GRFS/MINIPOOL.PCX", 1, 808, 410, 848, 450),
    t(20, "MAPS/POOLTAB3.WRD", Some("MAPS/1PLMAPS/POOLTAB3"), "DATA/COLLIS2.DAT", "GRFS/POOLTABL.PCX", 0, 904, 1946, 944, 1986),
    t(21, "MAPS/POOLTAB4.WRD", Some("MAPS/1PLMAPS/POOLTAB4"), "DATA/COLLIS2.DAT", "GRFS/POOLTABL.PCX", 0, 1824, 478, 1864, 518),
    // WRD basename "music" differs from 1plmaps basename "musicro".
    t(22, "MAPS/MUSIC1.WRD",   Some("MAPS/1PLMAPS/MUSICRO1"), "DATA/COLLIS2.DAT", "GRFS/MUSICROO.PCX", 0, 1512, 1218, 1552, 1258),
    t(23, "MAPS/MUSIC2.WRD",   Some("MAPS/1PLMAPS/MUSICRO2"), "DATA/COLLIS2.DAT", "GRFS/MUSICROO.PCX", 0, 1800, 1090, 1840, 1130),
    t(24, "MAPS/MUSIC3.WRD",   Some("MAPS/1PLMAPS/MUSICRO3"), "DATA/COLLIS2.DAT", "GRFS/MUSICROO.PCX", 0, 128, 866, 168, 906),
    t(25, "MAPS/BEACH1.WRD",   Some("MAPS/1PLMAPS/BEACH1"),   "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 304, 738, 344, 778),
    t(26, "MAPS/BEACH2.WRD",   Some("MAPS/1PLMAPS/BEACH2"),   "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 1224, 1378, 1264, 1418),
    t(27, "MAPS/BEACH3.WRD",   None,                          "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 328, 682, 368, 722),
    t(28, "MAPS/BEACH4.WRD",   Some("MAPS/1PLMAPS/BEACH4"),   "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 1192, 962, 1232, 1002),
    t(29, "MAPS/GARAGE1.WRD",  Some("MAPS/1PLMAPS/GARAGE1"),  "DATA/COLLIS2.DAT", "GRFS/GARAGEBL.PCX", 0, 104, 786, 144, 826),
    // T30: "mini" garage (small_scale=1, minigara graphics).
    t(30, "MAPS/GARAGE2.WRD",  Some("MAPS/1PLMAPS/GARAGE2"),  "DATA/COLLIS2.DAT", "GRFS/MINIGARA.PCX", 1, 1264, 506, 1304, 546),
    t(31, "MAPS/GARAGE3.WRD",  Some("MAPS/1PLMAPS/GARAGE3"),  "DATA/COLLIS2.DAT", "GRFS/GARAGEBL.PCX", 0, 1516, 1130, 1556, 1170),
    // slot 32: null WRD -> omitted.
    t(33, "MAPS/KITCHEN2.WRD", Some("MAPS/1PLMAPS/KITCHEN2"), "DATA/COLLIS1.DAT", "GRFS/KITCHENB.PCX", 0, 184, 1610, 224, 1650),
    t(34, "MAPS/KITCHEN3.WRD", None,                          "DATA/COLLIS1.DAT", "GRFS/KITCHENB.PCX", 0, 176, 1290, 216, 1330),
    t(35, "MAPS/CELLAR1.WRD",  Some("MAPS/1PLMAPS/CELLAR1"),  "DATA/COLLIS3.DAT", "GRFS/CELLARBL.PCX", 0, 200, 570, 240, 610),
    t(36, "MAPS/CELLAR2.WRD",  None,                          "DATA/COLLIS3.DAT", "GRFS/CELLARBL.PCX", 0, 984, 506, 1024, 546),
    // attic tracks reuse the cellar background.
    t(37, "MAPS/ATTIC1.WRD",   Some("MAPS/1PLMAPS/ATTIC1"),   "DATA/COLLIS3.DAT", "GRFS/CELLARBL.PCX", 0, 280, 918, 320, 958),
    t(38, "MAPS/ATTIC2.WRD",   Some("MAPS/1PLMAPS/ATTIC2"),   "DATA/COLLIS3.DAT", "GRFS/CELLARBL.PCX", 0, 280, 678, 320, 718),
    // WRD basename "bath" differs from 1plmaps basename "bathroo".
    t(39, "MAPS/BATH1.WRD",    Some("MAPS/1PLMAPS/BATHROO1"), "DATA/COLLIS1.DAT", "GRFS/BATHROOM.PCX", 0, 152, 678, 192, 718),
    t(40, "MAPS/BATH2.WRD",    Some("MAPS/1PLMAPS/BATHROO2"), "DATA/COLLIS2.DAT", "GRFS/BATHROOM.PCX", 0, 232, 638, 272, 678),
    t(41, "MAPS/PINBALL2.WRD", Some("MAPS/1PLMAPS/PINBALL2"), "DATA/COLLIS3.DAT", "GRFS/PINBALLB.PCX", 0, 104, 1038, 144, 1078),
    t(42, "MAPS/DECORAT4.WRD", None,                          "DATA/COLLIS1.DAT", "GRFS/DECORATE.PCX", 0, 216, 2406, 256, 2446),
    // T43 and T44 both use RAPIDS1.WRD (T44 has no 1plmaps). Note T43 start y0>y1 in the raw table.
    t(43, "MAPS/RAPIDS1.WRD",  Some("MAPS/1PLMAPS/RAPIDS1"),  "DATA/COLLIS3.DAT", "GRFS/RAPIDBLO.PCX", 0, 232, 238, 272, 198),
    t(44, "MAPS/RAPIDS1.WRD",  None,                          "DATA/COLLIS3.DAT", "GRFS/RAPIDBLO.PCX", 0, 232, 270, 272, 310),
    // WRD "copter1c"/"copter2t" differ from 1plmaps "copter1"/"copter2".
    // Graphics are reused: copter1 uses cellar bg, copter2 uses treehouse bg.
    t(45, "MAPS/COPTER1C.WRD", Some("MAPS/1PLMAPS/COPTER1"),  "DATA/COLLIS3.DAT", "GRFS/CELLARBL.PCX", 0, 284, 774, 324, 814),
    t(46, "MAPS/COPTER2T.WRD", Some("MAPS/1PLMAPS/COPTER2"),  "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 276, 486, 316, 526),
    t(47, "MAPS/WORKSHO1.WRD", Some("MAPS/1PLMAPS/WORKSHO1"), "DATA/COLLIS3.DAT", "GRFS/WORKSHOP.PCX", 0, 184, 1070, 224, 1110),
    t(48, "MAPS/WORKSHO2.WRD", Some("MAPS/1PLMAPS/WORKSHO2"), "DATA/COLLIS3.DAT", "GRFS/WORKSHOP.PCX", 0, 1784, 524, 1824, 564),
    t(49, "MAPS/WORKSHO3.WRD", Some("MAPS/1PLMAPS/WORKSHO3"), "DATA/COLLIS3.DAT", "GRFS/WORKSHOP.PCX", 0, 156, 942, 196, 982),
    // slots 50, 51 null WRD -> omitted (slot 50 has small_scale=1 but no WRD).
    t(52, "MAPS/BEACH5.WRD",   Some("MAPS/1PLMAPS/BEACH5"),   "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 696, 1654, 736, 1694),
    // slots 53, 54 null WRD -> omitted.
    // Bonus tracks (no 1plmaps direction maps).
    t(55, "MAPS/BONUS1TR.WRD", None,                          "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 320, 320, 1040, 1040),
    t(56, "MAPS/BONUS2BE.WRD", None,                          "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 200, 820, 240, 860),
    t(57, "MAPS/BONUS1TR.WRD", None,                          "DATA/COLLIS1.DAT", "GRFS/TREEHOUS.PCX", 0, 400, 400, 440, 440),
    t(58, "MAPS/BONUS2BE.WRD", None,                          "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 800, 780, 840, 820),
    t(59, "MAPS/BONUS2BE.WRD", None,                          "DATA/COLLIS2.DAT", "GRFS/BEACHBLO.PCX", 0, 800, 780, 840, 820),
];

/// Look up a track by its game `track_number`. Returns `None` for the six
/// null slots (17, 32, 50, 51, 53, 54) and for out-of-range numbers (>= 60).
pub fn track(number: u16) -> Option<&'static TrackFiles> {
    TRACKS.iter().find(|t| t.number == number)
}
