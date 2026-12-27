//! The two selection screens — single-race track choice (`select_track` `0x13d06`) and the
//! editor's custom-course picker (`choose_custom_course` `0x2a029` → `choose_course_loop`
//! `0x2a032`). Both are left/right loops over a fixed-length list with wrap-around; drawing
//! the intro/preview and reading the controls are seams, the index arithmetic is here.
//!
//! The single-race picker walks the 27-entry **track list** at `0x600bc`, each entry a
//! track number; the title screen shows the track's name from the length-prefixed table at
//! `0x7c528` (`draw_track_title` `0x20965` walks it at `0x209a3`). Both are baked below,
//! byte-for-byte from the binary.

/// The single-race track list (`0x600bc`): 27 selectable slots, each a track number into
/// [`TRACK_NAME_TABLE`]. `select_track` indexes this with its wrapping cursor.
// mm2_fn 0x13d06  select_track (the track list it reads)
pub const TRACK_LIST: [u8; 27] = [
    9, 5, 34, 36, 4, 49, 30, 15, 42, 19, 39, 27, 14, 2, 46, 52, 12, 18, 23, 3, 29, 47, 44, 40,
    1, 13, 48,
];

/// The track-name table (`0x7c528`), length-prefixed: each entry is a length byte followed
/// by that many ASCII characters. Baked verbatim for track numbers 0..=52 (every value that
/// appears in [`TRACK_LIST`] and then some). `draw_track_title` walks it by skipping
/// `length+1` bytes per earlier track (`0x209ab`).
pub const TRACK_NAME_TABLE: &[u8] = &[
    13, b'R', b'A', b'I', b'N', b'I', b'N', b'G', b' ', b'C', b'H', b'A', b'M', b'P', //
    15, b'T', b'R', b'E', b'E', b'H', b'O', b'U', b'S', b'E', b' ', b'T', b'I', b'L', b'E', b'S', //
    13, b'P', b'I', b'N', b'B', b'A', b'L', b'L', b' ', b'P', b'A', b'N', b'I', b'C', //
    10, b'S', b'T', b'E', b'P', b' ', b'O', b'N', b' ', b'I', b'T', //
    9, b'W', b'H', b'I', b'N', b'E', b' ', b'O', b'N', b'!', //
    14, b'T', b'I', b'N', b'Y', b' ', b'T', b'R', b'E', b'E', b'H', b'O', b'U', b'S', b'E', //
    9, b'P', b'L', b'A', b'T', b'E', b' ', b'H', b'O', b'P', //
    13, b'W', b'I', b'N', b'D', b'Y', b' ', b'W', b'I', b'L', b'L', b'O', b'W', b'S', //
    13, b'C', b'O', b'B', b' ', b'C', b'H', b'A', b'L', b'L', b'E', b'N', b'G', b'E', //
    14, b'R', b'O', b'L', b'L', b'E', b'R', b' ', b'C', b'O', b'A', b'S', b'T', b'E', b'R', //
    13, b'J', b'E', b'L', b'L', b'Y', b' ', b'J', b'I', b'T', b'T', b'E', b'R', b'S', //
    10, b'A', b'T', b'V', b' ', b'A', b'C', b'T', b'I', b'O', b'N', //
    11, b'U', b'P', b'S', b' ', b'N', b' ', b'D', b'O', b'W', b'N', b'S', //
    12, b'G', b'A', b'R', b'D', b'E', b'N', b' ', b'J', b'U', b'M', b'P', b'S', //
    16, b'F', b'R', b'O', b'S', b'T', b'Y', b' ', b'R', b'E', b'C', b'E', b'P', b'T', b'I', b'O',
    b'N', //
    11, b'W', b'A', b'T', b'E', b'R', b' ', b'C', b'H', b'A', b'S', b'E', //
    13, b'T', b'R', b'A', b'I', b'N', b'I', b'N', b'G', b' ', b'C', b'A', b'M', b'P', //
    14, b'P', b'R', b'O', b' ', b'H', b'O', b'V', b'E', b'R', b'C', b'R', b'A', b'F', b'T', //
    10, b'B', b'A', b'L', b'L', b' ', b'C', b'H', b'A', b'S', b'E', //
    11, b'P', b'O', b'O', b'L', b' ', b'S', b'L', b'A', b'L', b'O', b'M', //
    10, b'C', b'U', b'E', b' ', b'C', b'A', b'P', b'E', b'R', b'S', //
    12, b'B', b'A', b'L', b'L', b' ', b'B', b'O', b'N', b'A', b'N', b'Z', b'A', //
    11, b'P', b'I', b'A', b'N', b'O', b' ', b'P', b'A', b'N', b'I', b'C', //
    12, b'M', b'U', b'S', b'I', b'C', b'A', b'L', b' ', b'H', b'I', b'T', b'S', //
    9, b'I', b'N', b' ', b'A', b' ', b'S', b'P', b'I', b'N', //
    12, b'S', b'A', b'N', b'D', b' ', b'C', b'A', b'S', b'T', b'L', b'E', b'S', //
    12, b'B', b'U', b'R', b'Y', b' ', b'M', b'Y', b' ', b'B', b'O', b'D', b'Y', //
    14, b'D', b'E', b'R', b'V', b'I', b'S', b'H', b' ', b'D', b'A', b'N', b'G', b'E', b'R', //
    15, b'P', b'I', b'C', b'N', b'I', b'C', b' ', b'P', b'R', b'O', b'B', b'L', b'E', b'M', b'S', //
    14, b'C', b'R', b'O', b'S', b'S', b'I', b'N', b'G', b' ', b'C', b'H', b'A', b'O', b'S', //
    12, b'G', b'A', b'R', b'A', b'G', b'E', b' ', b'G', b'A', b'M', b'E', b'S', //
    11, b'T', b'U', b'R', b'B', b'O', b' ', b'B', b'L', b'A', b'S', b'T', //
    6, b'U', b'N', b'U', b'S', b'E', b'D', //
    15, b'T', b'O', b'A', b'S', b'T', b'E', b'R', b' ', b'T', b'R', b'O', b'U', b'B', b'L', b'E', //
    12, b'F', b'E', b'R', b'R', b'Y', b' ', b'F', b'I', b'A', b'S', b'C', b'O', //
    11, b'L', b'I', b'G', b'H', b'T', b'S', b' ', b'O', b'U', b'T', b'!', //
    14, b'B', b'A', b'S', b'E', b'M', b'E', b'N', b'T', b' ', b'B', b'U', b'M', b'P', b'S', //
    16, b'C', b'E', b'I', b'L', b'I', b'N', b'G', b' ', b'C', b'I', b'R', b'C', b'U', b'I', b'T',
    b'S', //
    12, b'A', b'T', b'T', b'I', b'C', b' ', b'A', b'N', b'T', b'I', b'C', b'S', //
    15, b'B', b'A', b'T', b'H', b'T', b'U', b'B', b' ', b'B', b'U', b'R', b'N', b'O', b'F', b'F', //
    11, b'R', b'I', b'M', b' ', b'R', b'U', b'N', b'N', b'E', b'R', b'S', //
    15, b'P', b'I', b'N', b'B', b'A', b'L', b'L', b' ', b'P', b'U', b'R', b'S', b'U', b'I', b'T', //
    11, b'T', b'U', b'R', b'B', b'O', b' ', b'T', b'U', b'R', b'N', b'S', //
    13, b'R', b'A', b'P', b'I', b'D', b' ', b'R', b'E', b'S', b'U', b'L', b'T', b'S', //
    15, b'S', b'T', b'R', b'E', b'A', b'M', b' ', b'S', b'T', b'R', b'U', b'G', b'G', b'L', b'E', //
    13, b'P', b'I', b'P', b'E', b' ', b'P', b'A', b'T', b'I', b'E', b'N', b'C', b'E', //
    14, b'B', b'R', b'I', b'C', b'K', b'S', b' ', b'N', b' ', b'T', b'R', b'E', b'E', b'S', //
    10, b'V', b'I', b'C', b'E', b' ', b'S', b'Q', b'U', b'A', b'D', //
    14, b'D', b'R', b'I', b'L', b'L', b'E', b'R', b' ', b'K', b'I', b'L', b'L', b'E', b'R', //
    15, b'C', b'H', b'A', b'I', b'N', b'S', b'A', b'W', b' ', b'C', b'H', b'A', b'S', b'E', b'!', //
    10, b'T', b'A', b'G', b' ', b'G', b'A', b'M', b'E', b' ', b'1', //
    10, b'T', b'A', b'G', b' ', b'G', b'A', b'M', b'E', b' ', b'2', //
    11, b'B', b'A', b'N', b'K', b'E', b'D', b' ', b'O', b'V', b'A', b'L', //
];

/// The number of slots in [`TRACK_LIST`] (the `0x1b` the cursor wraps at, `0x13d81`).
pub const TRACK_SLOTS: usize = TRACK_LIST.len();

/// The track name for a track *number* (the value stored in [`TRACK_LIST`]), by walking the
/// length-prefixed [`TRACK_NAME_TABLE`]. `None` if `track` is past the baked range.
/// `draw_track_title` does this walk live (`0x209a3`).
// mm2_fn 0x20965  draw_track_title (the name-table walk)
pub fn track_name(track: u8) -> Option<String> {
    let mut p = 0usize;
    let mut n = track;
    loop {
        let len = *TRACK_NAME_TABLE.get(p)? as usize;
        if n == 0 {
            let start = p + 1;
            let bytes = TRACK_NAME_TABLE.get(start..start + len)?;
            return Some(bytes.iter().map(|&c| c as char).collect());
        }
        p += 1 + len;
        n -= 1;
    }
}

/// Advance a wrapping selection cursor by `delta` (−1 left, +1 right) over `count` slots —
/// the shared `select_track` / `choose_course_loop` step. Off the bottom wraps to the last
/// slot (`JS → count-1`, `0x13d99`/`0x2a0eb`); off the top wraps to `0` (`== count → 0`,
/// `0x13d8b`/`0x2a0dd`). `count == 0` stays at `0`.
pub fn advance(index: usize, delta: i32, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let next = index as i32 + delta;
    if next < 0 {
        count - 1
    } else if next as usize >= count {
        0
    } else {
        next as usize
    }
}

/// Clamp a stale start cursor into range: `choose_course_loop` resets the index to `0` when
/// the saved value is past the last course (`count-1 < index → 0`, `0x2a052`).
pub fn clamp_start(index: usize, count: usize) -> usize {
    if count == 0 || index >= count {
        0
    } else {
        index
    }
}

/// A wrapping selection cursor, shared by `select_track` (over [`TRACK_SLOTS`]) and
/// `choose_course_loop` (over the custom-course count). Drawing and input stay outside; this
/// is the index state the loops keep in `0x82b05`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    index: usize,
    count: usize,
}

impl Selection {
    /// A picker over `count` slots, starting at `start` (clamped like `choose_course_loop`).
    pub fn new(count: usize, start: usize) -> Selection {
        Selection {
            index: clamp_start(start, count),
            count,
        }
    }

    /// A single-race track picker (27 slots). `select_track` enters with `0x82b05` preserved.
    pub fn tracks(start: usize) -> Selection {
        Selection::new(TRACK_SLOTS, start)
    }

    /// The current slot.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Whether there is anything to pick (`choose_course_loop` bails when count is 0).
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Step left (−1) or right (+1) with wrap-around.
    pub fn step(&mut self, delta: i32) {
        self.index = advance(self.index, delta, self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_list_has_27_slots() {
        assert_eq!(TRACK_SLOTS, 27);
        assert_eq!(TRACK_LIST[0], 9);
        assert_eq!(TRACK_LIST[26], 48);
    }

    #[test]
    fn builtin_track_names_resolve() {
        // Table order (track numbers).
        assert_eq!(track_name(0).unwrap(), "RAINING CHAMP");
        assert_eq!(track_name(9).unwrap(), "ROLLER COASTER");
        assert_eq!(track_name(14).unwrap(), "FROSTY RECEPTION");
        assert_eq!(track_name(52).unwrap(), "BANKED OVAL");
        assert_eq!(track_name(32).unwrap(), "UNUSED");
        assert!(track_name(53).is_none());
    }

    #[test]
    fn selection_wraps_both_ways() {
        let mut s = Selection::tracks(0);
        s.step(-1);
        assert_eq!(s.index(), TRACK_SLOTS - 1); // left off slot 0 → last
        s.step(1);
        assert_eq!(s.index(), 0); // right off last → 0
        // A middle step is plain +/-1.
        let mut m = Selection::new(5, 2);
        m.step(1);
        assert_eq!(m.index(), 3);
        m.step(-1);
        assert_eq!(m.index(), 2);
    }

    #[test]
    fn stale_start_index_is_clamped() {
        assert_eq!(clamp_start(99, 5), 0);
        assert_eq!(clamp_start(3, 5), 3);
        assert_eq!(Selection::new(5, 99).index(), 0);
        // Empty list: no movement, index pinned at 0.
        let mut e = Selection::new(0, 0);
        assert!(e.is_empty());
        e.step(1);
        assert_eq!(e.index(), 0);
    }

    #[test]
    fn name_table_is_well_formed() {
        // Every length prefix stays in bounds (no overrun): walk all 53 entries.
        for t in 0u8..=52 {
            assert!(track_name(t).is_some(), "track {t}");
        }
    }
}
