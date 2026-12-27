//! Decoders for the game's original data files, read in-place from user-supplied bytes
//! (bring-your-own; nothing is pre-extracted). Each decoder mirrors the loading code in
//! the game and is cross-checked against `docs/tools/mm2_formats.py` by the opt-in
//! integration tests (set `MM2_GAME_DIR` to your MM2 folder).
//!
//! Formats (see `docs/file-formats.md`): WRD track maps, 1PLMAPS direction maps,
//! COLLIS surfaces, courses, PCX pictures, NVRFILE/CONRECS save data, MUSIC chunk
//! containers, the SSLOGO logo animation, ZLO videos and CONTROL.BIN — more land as
//! their subsystems are ported.

pub mod collis;
pub mod conrecs;
pub mod control;
pub mod course;
pub mod direction_map;
pub mod logo;
pub mod music;
pub mod nvrfile;
pub mod pcx;
pub mod video;
pub mod wrd;
pub mod course_io;
pub mod saves;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// Buffer length does not match what the header implies.
    BadSize { expected: usize, got: usize },
    /// Buffer too short to even read the header.
    TooShort,
    /// A field or structure failed a sanity check the loader (or the oracle) enforces.
    Invalid(&'static str),
}

impl core::fmt::Display for FileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            FileError::BadSize { expected, got } => {
                write!(f, "bad size: expected {expected} bytes, got {got}")
            }
            FileError::TooShort => write!(f, "buffer too short for header"),
            FileError::Invalid(what) => write!(f, "invalid: {what}"),
        }
    }
}

/// Little-endian u16 at `off`.
#[inline]
pub(crate) fn u16le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

/// Little-endian u32 at `off`.
#[inline]
pub(crate) fn u32le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
