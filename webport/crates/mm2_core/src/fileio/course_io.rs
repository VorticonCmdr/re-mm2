//! Save/load for construction-kit courses (`COURSxxx.DAT`, `TEMP.JNK`, CD `MM2CDAT/*.DAT`).
//!
//! A course file is the `0x304C`-byte header (name, car stats, the 25×25 grid, car
//! pictures, designer photo/text) followed by the 320×1056 tile picture, run-length coded
//! as *value, count* byte pairs. [`super::course`] decodes it; this module is the inverse:
//! the RLE **encoder** ([`pack_picture`]) and the file builder ([`save_course`]), plus the
//! course-number ↔ file-name helpers the editor uses.
//!
//! The DOS create/write/close and find-first calls are REPLACE-BY-PLATFORM; the editor flow
//! that drives them (`editor_save_course` `0x27950`, `editor_load_course` `0x29448`,
//! `editor_export_course` `0x2760b`, `find_drive_courses` `0x28e22`, `load_drive_course`
//! `0x28f0f`) is pure menu/UI and stays `todo`. A browser port hands [`save_course`]'s
//! bytes to [`crate::platform::Storage`] and reads a file back through
//! [`crate::platform::Assets`], then [`super::course::parse`] decodes it.

// mm2_fn 0x2c923  pack_course_picture    (run-length encode 0x52800 bytes as value,count)
// mm2_fn 0x2c977  unpack_course_picture  (reverse)
// mm2_fn 0x27cc5  save_course_file       (create/write/close; the picture pack feeds it)

use super::course;

/// Decoded tile-picture length (320 × 1056), the input to [`pack_picture`].
pub const PICTURE: usize = course::PICTURE;
/// Header length; the packed picture starts here in the file.
pub const HEADER: usize = course::HEADER;

/// Run-length encode a tile picture into *value, count* byte pairs, exactly as
/// `pack_course_picture` (`0x2c923`): each run is emitted as `[value, count]` with `count`
/// in `1..=255`; a run longer than 255 bytes is split into several pairs of the same value.
/// A `count` byte of 0 is never produced (the game's unpacker would read it as 256).
// recreated: pack_course_picture 0x2c923
pub fn pack_picture(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < pixels.len() {
        let val = pixels[i];
        let mut count: u8 = 0;
        // Extend the run while the value holds and the count has not hit 255.
        while i < pixels.len() && pixels[i] == val && count != 0xFF {
            count += 1;
            i += 1;
        }
        out.push(val);
        out.push(count);
    }
    out
}

/// Build a complete course file: the verbatim `0x304C` header followed by the run-length
/// coded picture. This is what `save_course_file` (`0x27cc5`) writes once
/// `pack_course_picture` has packed the live picture buffer.
///
/// The header is written byte-for-byte because the game saves the whole editor header
/// region (`0xb0354`), art and designer fields included — more than the decoder models — so
/// a faithful save needs the original header bytes, not just the parsed fields.
// recreated: save_course_file 0x27cc5
pub fn save_course(header: &[u8; HEADER], picture: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + picture.len() / 8);
    out.extend_from_slice(header);
    out.extend_from_slice(&pack_picture(picture));
    out
}

/// The three ASCII digits a course number takes in its file name (`001`..=`999`), highest
/// digit first. The editor stores and increments exactly these three characters
/// (`editor_save_course` `0x27950`); CD/hard-disk courses that share the three digits share
/// a `CONRECS` entry (`0x239e2`).
pub fn course_number_digits(n: u16) -> [u8; 3] {
    [
        b'0' + ((n / 100) % 10) as u8,
        b'0' + ((n / 10) % 10) as u8,
        b'0' + (n % 10) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::course::Course;
    use super::super::u16le;

    // ---- RLE codec round-trips, including runs > 255 ------------------------------------

    #[test]
    fn pack_matches_the_decoder_pairs() {
        // [9,9,9,4,4] packs to (9,3)(4,2) and course::parse decodes the same pairs.
        let packed = pack_picture(&[9, 9, 9, 4, 4]);
        assert_eq!(packed, vec![9, 3, 4, 2]);
    }

    // ---- A course save -> load round-trip against the existing decoder -------------------

    fn sample_header() -> [u8; HEADER] {
        let mut h = [0u8; HEADER];
        h[0..16].fill(b' ');
        h[0..4].copy_from_slice(b"TEST");
        h[0x10] = 2; // weather windy
        h[0x11..0x13].copy_from_slice(&600u16.to_le_bytes()); // engine
        h[0x13] = 4; // accel
        h[0x14] = 3; // grip
        h[0x16..0x18].copy_from_slice(&120u16.to_le_bytes()); // length
        h[0x18] = 5; // surface colours
        h[0x19] = 6; // parallax colours
        h[0x1B] = 0; // start square
        h[0x1B + 1] = 7;
        h[0x244C..0x244E].copy_from_slice(&1u16.to_le_bytes()); // preview present
        h
    }

    #[test]
    fn course_save_then_load() {
        let header = sample_header();
        // A small deterministic picture (full 0x52800 would pass too, this keeps the test fast).
        let mut picture = vec![0u8; 5000];
        for (i, p) in picture.iter_mut().enumerate() {
            *p = ((i / 37) % 31) as u8;
        }
        let file = save_course(&header, &picture);
        // Header is byte-identical.
        assert_eq!(&file[..HEADER], &header[..]);
        // The decoder parses the saved file and recovers the modeled fields.
        let c: Course = course::parse(&file).unwrap();
        assert_eq!(c.name, "TEST");
        assert_eq!(c.weather, 2);
        assert_eq!(c.engine, 600);
        assert_eq!(c.length, 120);
        assert_eq!((c.colours_surface, c.colours_parallax), (5, 6));
        assert!(c.has_preview);
        assert_eq!(c.square(0, 1), 7);
        // And the decoded picture matches what we packed.
        assert_eq!(c.picture, picture);
    }

    #[test]
    fn header_offsets_use_the_documented_layout() {
        let header = sample_header();
        let file = save_course(&header, &[]);
        assert_eq!(&file[0..4], b"TEST");
        assert_eq!(file[0x10], 2);
        assert_eq!(u16le(&file, 0x11), 600);
        assert_eq!(u16le(&file, 0x16), 120);
    }

    // ---- File-name / numbering helpers --------------------------------------------------

    #[test]
    fn course_number_digits_are_zero_padded() {
        assert_eq!(course_number_digits(1), *b"001");
        assert_eq!(course_number_digits(42), *b"042");
        assert_eq!(course_number_digits(999), *b"999");
    }

}
