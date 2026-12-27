//! Putting a crashed car back on a built-in track: the respawn lines and the places on them
//! (when that happens is decided by [`super::rounds`]), and the crash animation.
//!
//! The respawn-line tables are embedded as [`BLOB`], extracted through the pointer array at
//! `0x76770`. Each entry is 14 bytes; a negative first word ends a table.

// mm2_fn 0x33a1e  find_respawn_line
// mm2_fn 0x33989  respawn_slot_offset
// mm2_fn 0x3318c  place_car_p1
// mm2_fn 0x333c5  place_car_p2
// mm2_fn 0x33621  place_car_p3
// mm2_fn 0x33827  place_car_p4

use super::car::{CarState, Cars};
use super::rounds::Rules;

/// The respawn lines of `track` in the player's `_MM2_.EXE`, up to the negative word that ends
/// them. A table may hold no line at all; the car then keeps its last known segment.
pub fn load_respawn_lines(exe: &[u8], track: u16) -> Option<Vec<u8>> {
    if !matches!(track, 0..=50 | 52) {
        return None;
    }
    let at = 0x76770 + 0x11200 + track as usize * 4;
    let pointer = u32::from_le_bytes(exe.get(at..at + 4)?.try_into().ok()?) as usize;
    let table = exe.get(pointer.checked_add(0x71200)?..).filter(|_| pointer != 0)?;
    let end = table.chunks_exact(14).take(64).position(|line| line[1] & 0x80 != 0)? * 14;
    Some(table[..end + 2].to_vec())
}

#[inline]
fn rd(t: &[u8], off: u32) -> u16 {
    let o = off as usize;
    (t[o] as u16) | ((t[o + 1] as u16) << 8)
}

/// One respawn line: the two endpoint coordinates `A`/`B` and the respawn progress value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RespawnLine {
    /// `A.x` (`[ESI+4]` / `BX` / `[0x80f2d]`).
    pub ax: i16,
    /// `A.y` (`[ESI+6]` / `CX` / `[0x80f2f]`).
    pub ay: i16,
    /// `B.x` (`[ESI+8]` / `DX` / `[0x80f31]`).
    pub bx: i16,
    /// `B.y` (`[ESI+10]` / `DAT_82673` / `[0x80f33]`).
    pub by: i16,
    /// Respawn `car_progress` (`[ESI+12]` / `DAT_82677`).
    pub progress: u16,
}

/// `find_respawn_line` (`0x33a1e`): find the respawn line whose progress range `(w0, w1)` strictly
/// contains `progress & 0xff`. Entries are 14 bytes: `[lo, hi, A.x, A.y, B.x, B.y, progress]`; a
/// negative `lo` terminates the table. Returns `None` when no line matches (empty table, progress
/// out of all ranges, or the scan hits a `lo >= progress` / negative-`lo` entry first).
pub fn find_respawn_line(tbl: &[u8], progress: u16) -> Option<RespawnLine> {
    let ax = (progress & 0xff) as i16;
    let mut off: u32 = 0;
    loop {
        let w0 = rd(tbl, off) as i16; // 0x33a3d
        off += 2;
        if w0 < 0 {
            return None; // JS 0x33a87
        }
        if ax <= w0 {
            return None; // CMP AX,BX; JLE 0x33a87
        }
        let w1 = rd(tbl, off) as i16; // 0x33a4d
        off += 2;
        if ax >= w1 {
            off += 10; // JGE 0x33a82: skip the rest of this 14-byte entry
            continue;
        }
        return Some(RespawnLine {
            ax: rd(tbl, off) as i16,
            ay: rd(tbl, off + 2) as i16,
            bx: rd(tbl, off + 4) as i16,
            by: rd(tbl, off + 6) as i16,
            progress: rd(tbl, off + 8),
        });
    }
}

/// `respawn_max_width` (`0x82cad`).
const MAX_WIDTH: u16 = 0x8c;

/// `respawn_slot_offset` (`0x33989`): how far along the respawn line car `c` stands, in whole
/// `step`s. The places move round by `respawn_order`, which this puts back to 0 when it has grown
/// to the number of players.
fn respawn_slot_offset(step: u16, c: usize, players: u16, respawn_order: &mut u16) -> u16 {
    if players == 1 {
        return step;
    }
    if *respawn_order as i16 >= players as i16 {
        *respawn_order = 0;
    }
    let mut slot = respawn_order.wrapping_add(c as u16);
    if slot as i16 >= players as i16 {
        slot = slot.wrapping_sub(players);
    }
    step.wrapping_mul(slot.min(3) + 1)
}

/// `place_car_p1`..`p4` (`0x3318c`, `0x333c5`, `0x33621`, `0x33827`): put car `c` on the respawn
/// line of its place on the track, or on the last known line if the track has none there.
pub fn place_car(cars: &mut Cars, c: usize, rules: &Rules, respawn_order: &mut u16) {
    let car = &mut cars[c];
    car.surface = 0;
    if let Some(l) = rules.lines.and_then(|lines| find_respawn_line(lines, car.progress)) {
        car.seg_a = l.ax as u16 as u32 | (l.ay as u16 as u32) << 16;
        car.seg_b = l.bx as u16 as u32 | (l.by as u16 as u32) << 16;
        car.progress = l.progress;
    }

    let divisor = if rules.head_to_head && c < 2 { 3 } else { rules.players + 1 };
    let mut place = |length: u16| {
        let quarter = length >> 2;
        let step = (length - quarter) / divisor;
        let slot = match c {
            1 if rules.head_to_head => step << 1,
            _ => respawn_slot_offset(step, c, rules.players, respawn_order),
        };
        slot.wrapping_add(quarter >> 1)
    };

    let (mut ax, ay) = (car.seg_a as u16, (car.seg_a >> 16) as u16);
    let (bx, by) = (car.seg_b as u16, (car.seg_b >> 16) as u16);
    let mut width = bx.wrapping_sub(ax);
    if width as i16 > MAX_WIDTH as i16 {
        ax = ax.wrapping_add((width - MAX_WIDTH) >> 1);
        car.seg_a = car.seg_a & 0xffff_0000 | ax as u32;
        width = MAX_WIDTH;
    }
    car.x = ax.wrapping_add(place(width)) as i16;
    let y = if by as i16 > ay as i16 {
        ay.wrapping_add(place(by.wrapping_sub(ay)))
    } else {
        ay.wrapping_sub(place(ay.wrapping_sub(by)))
    };
    car.y = y.wrapping_sub(0x10) as i16;
}

/// The crash-animation state step inside `draw_car_p1` (`0x3701a`): for a crashing car
/// (`car_state >= 0x20`), advance `car_state` by 1 on frame-aligned ticks until it reaches a hold
/// state — `0x33` (fall done), `0x3a` (spin-out done), `0x41` (explode done) or `0x4f` (out
/// done). The hold states `0x33`/`0x41`/`0x4f` are exactly where
/// [`super::rounds::RoundState::respawn_car`] takes over; `0x3a` holds (a left-behind car does not respawn). Animation speed: one step every
/// 4 frames, or every 8 frames while in the `0x2e..=0x32` band.
///
/// This is the sim half of `draw_car_p1` (the pixel draw and `play_crash_sound` are seams). It is
/// what carries a freshly-crashed car (`0x20` fall / `0x3b` explode / `0x42` reappear) through to
/// the state where respawn repositions it — i.e. what lets a crashed car recover instead of stick.
pub fn advance_crash_animation(car: &mut CarState, race_frame: u32) {
    let st = car.state;
    if st < 0x20 {
        return;
    }
    let mask: u32 = if (0x2e..=0x32).contains(&st) { 7 } else { 3 };
    if race_frame & mask == 0 {
        // 0x37046: hold at the terminal band values; otherwise step the animation.
        if st != 0x33 && st != 0x3a && st != 0x41 && st != 0x4f {
            car.state = st + 1;
        }
        // play_crash_sound (0x3706e): sound seam.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of the game next to this folder; without it there is nothing to test.
    fn table_for(track: u16) -> Option<Vec<u8>> {
        load_respawn_lines(&crate::test_exe()?, track)
    }

    #[test]
    fn every_table_scans_without_panic() {
        let mut real = 0;
        for track in 0u16..60 {
            if let Some(tbl) = table_for(track) {
                real += 1;
                assert!(!tbl.is_empty());
                // The final word must be a negative terminator.
                let last = rd(&tbl, (tbl.len() - 2) as u32) as i16;
                assert!(last < 0, "track {track}: table not terminated ({last})");
                // Scanning every progress byte must never panic and must terminate.
                for p in 0u16..=0xff {
                    let _ = find_respawn_line(&tbl, p);
                }
            }
        }
        assert!(real == 51 || crate::test_exe().is_none(), "{real} of 51 tracks have a respawn-line table");
    }

    #[test]
    fn finds_a_line_for_an_in_range_progress() {
        // Track 0 has 4 lines; at least one progress value must match one of them, and the matched
        // progress must be a plausible position byte.
        let Some(tbl) = table_for(0) else { return };
        let mut found = 0;
        for p in 0u16..=0xaf {
            if let Some(l) = find_respawn_line(&tbl, p) {
                found += 1;
                assert!((l.progress & 0xff) <= 0xb0);
            }
        }
        assert!(found > 0, "no respawn line matched any progress on track 0");
    }

    #[test]
    fn empty_table_matches_nothing() {
        // Track 4's table is just the terminator (0 lines).
        let Some(tbl) = table_for(4) else { return };
        for p in 0u16..=0xff {
            assert_eq!(find_respawn_line(&tbl, p), None);
        }
    }

    #[test]
    fn cars_share_the_line_and_swap_places_each_round() {
        let line = CarState { seg_a: 100, seg_b: 200, ..Default::default() }; // 100 pixels wide
        let rules = Rules { players: 3, track: 4, ..Default::default() };
        let mut order = 0;
        let mut round = || {
            let mut cars = [line; 4];
            for c in 0..3 {
                place_car(&mut cars, c, &rules, &mut order);
            }
            order += 1;
            [cars[0].x, cars[1].x, cars[2].x]
        };
        assert_eq!(round(), [130, 148, 166]);
        assert_eq!(round(), [148, 166, 130]);
        assert_eq!(round(), [166, 130, 148]);
        assert_eq!(round(), [130, 148, 166]);
    }
}
