//! `PRESENT/CONRECS.DAT` — best times for the construction-kit courses. `999 × 12` bytes:
//! two [`Record`]s (the six-byte format from `nvrfile`) for each course number 0..=998.
//! Loaded by `load_construction_records` (`0x12b6e`).
//!
//! The index is the number in the file name (`COURS123.DAT` → entry 123), not anything in
//! the course itself, so swapping a file in by hand makes the new course inherit the old
//! times. CD and hard-disk courses with the same number share an entry, because only the
//! digits of the name are used (`0x239e2`). Mirrors the `CONRECS.DAT size` check in
//! `docs/tools/mm2_formats.py`.

// mm2_fn 0x12b6e  load_construction_records
use super::{nvrfile::Record, FileError};

/// Number of course entries.
pub const COURSES: usize = 999;
/// Bytes per entry (two six-byte records).
pub const ENTRY: usize = 12;
/// Expected file size (`999 × 12`).
pub const SIZE: usize = COURSES * ENTRY;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConRecs {
    /// 999 entries, each a pair of records (`[best, second]` as stored).
    pub entries: Vec<[Record; 2]>,
}

impl ConRecs {
    /// The two records for `course` (0..=998).
    #[inline]
    pub fn pair(&self, course: usize) -> &[Record; 2] {
        &self.entries[course]
    }
}

pub fn parse(b: &[u8]) -> Result<ConRecs, FileError> {
    if b.len() != SIZE {
        return Err(FileError::BadSize {
            expected: SIZE,
            got: b.len(),
        });
    }
    let entries = (0..COURSES)
        .map(|c| {
            let o = c * ENTRY;
            [Record::decode(b, o), Record::decode(b, o + 6)]
        })
        .collect();
    Ok(ConRecs { entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_entries() {
        let mut b = vec![0u8; SIZE];
        // Put the documented empty record as the best time of course 123.
        let empty = [0x97u8, 0x3A, 0xEC, 0xBD, 0xF7, 0xDE];
        b[123 * ENTRY..123 * ENTRY + 6].copy_from_slice(&empty);
        let r = parse(&b).unwrap();
        assert_eq!(r.entries.len(), COURSES);
        assert_eq!(r.pair(123)[0].time_hundredths, 29998);
        assert_eq!(r.pair(123)[0].letters, [27, 27, 27, 27, 27, 27]);
        // An all-zero entry decodes without panicking.
        assert_eq!(r.pair(0)[0].time_hundredths, 0);
    }

    #[test]
    fn rejects_wrong_size() {
        assert!(matches!(
            parse(&[0u8; SIZE - 1]),
            Err(FileError::BadSize { .. })
        ));
    }
}
