//! CD `FMV/*.ZLO` — full-motion videos, decoded by `decode_video_frame` (`0x42638`) with
//! the bit reader `video_next_bits` (`0x42630`) and the prefix-code table at `0x42560`.
//! Played by `play_codemasters_video` (`0x1aba4`) and `play_sci_video` (`0x1aced`).
//!
//! A file is 768 bytes of 8-bit palette, then frames of 320×240 pixels, then an end mark
//! `FFFF`/`FFFFFFFF`. `CM.ZLO` (Codemasters, 81 frames) stores each frame length as a
//! word; `SCC`/`SCG`/`SCI` (30 frames each) use a dword. There is no sound in the files.
//! This is a faithful port of the `Video` class in `docs/tools/mm2_formats.py`.
//!
//! The shipped hard disk has only `EMPTY.ZLO`, a placeholder text; the real videos live on
//! the CD under `FMV/`. With no real file present the real-file test skips and only the
//! synthetic unit tests below exercise the decoder.
//!
//! **Frame format.** One bit: 1 = "fine" frame. Then 10×10 blocks of 32×24 pixels, row by
//! row; for each, two bits say whether its left / right half changed (`00` = unchanged). A
//! byte gives the number of table changes; each block keeps its own 256-entry table across
//! frames. The pixels come in passes (columns 0+1 together, then 2+3; a fine frame adds two
//! passes replacing columns 1 and 3). Within a half, every pixel is predicted from the one
//! above it: that colour selects a table entry whose prefix code says how to continue —
//! `A` = same as above, `L` = read a new byte, `1`/`2`/`3` = that extra byte of the entry.

// mm2_fn 0x42638  decode_video_frame
// mm2_fn 0x42630  video_next_bits
use super::{u16le, u32le, FileError};

pub const W: usize = 320;
pub const H: usize = 240;

/// The 51 prefix codes (index 0 unused), taken from the decoder at `0x42560`. `(xy)` is one
/// bit: 0 → `x`, 1 → `y`. `A` = pixel above, `L` = literal byte, `1`/`2`/`3` = that entry byte.
const CODES: [&str; 52] = [
    "",
    "A",
    "L",
    "1",
    "(AL)",
    "(A1)",
    "(L1)",
    "(12)",
    "(A(L1))",
    "(A(12))",
    "(L(A1))",
    "(L(12))",
    "(1(AL))",
    "(1(A2))",
    "(1(L2))",
    "(1(23))",
    "(A(L(12)))",
    "(A(1(L2)))",
    "(A(1(23)))",
    "(L(A(12)))",
    "(L(1(A2)))",
    "(L(1(23)))",
    "(1(A(L2)))",
    "(1(A(23)))",
    "(1(L(A2)))",
    "(1(L(23)))",
    "(1(2(AL)))",
    "(1(2(A3)))",
    "(1(2(L3)))",
    "((AL)(12))",
    "((A1)(23))",
    "((L1)(23))",
    "(A(L(1(23))))",
    "(A(1(L(23))))",
    "(A(1(2(L3))))",
    "(L(A(1(23))))",
    "(L(1(A(23))))",
    "(L(1(2(A3))))",
    "(1(A(L(23))))",
    "(1(A(2(L3))))",
    "(1(L(A(23))))",
    "(1(L(2(A3))))",
    "(1(2(A(L3))))",
    "(1(2(L(A3))))",
    "(1(2(3(AL))))",
    "(A((L1)(23)))",
    "(L((A1)(23)))",
    "(1((AL)(23)))",
    "((AL)(1(23)))",
    "((A1)(2(L3)))",
    "((L1)(2(A3)))",
    "((12)(3(AL)))",
];

/// A prefix-code leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sym {
    /// `A`: keep the pixel above.
    Above,
    /// `L`: read a new literal byte.
    Literal,
    /// `1`/`2`/`3`: use that byte of the table entry.
    Entry(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Leaf(Sym),
    Branch(Box<Node>, Box<Node>),
}

fn build_tree(text: &[u8]) -> Option<Node> {
    fn go(t: &[u8], i: usize) -> (Node, usize) {
        if t[i] != b'(' {
            let sym = match t[i] {
                b'A' => Sym::Above,
                b'L' => Sym::Literal,
                c => Sym::Entry((c - b'0') as usize), // '1','2','3' -> entry[1..=3]
            };
            (Node::Leaf(sym), i + 1)
        } else {
            let (a, i) = go(t, i + 1);
            let (b, i) = go(t, i);
            (Node::Branch(Box::new(a), Box::new(b)), i + 1)
        }
    }
    if text.is_empty() {
        None
    } else {
        Some(go(text, 0).0)
    }
}

/// `video_next_bits` (`0x42630`): bytes and bits share one read pointer. A bit fetch grabs
/// the next little-endian dword and serves its bits highest-first; a byte read takes the
/// byte at the current pointer (after any buffered dword).
struct BitReader<'a> {
    b: &'a [u8],
    p: usize,
    word: u32,
    nbits: u32,
}

impl<'a> BitReader<'a> {
    fn bit(&mut self) -> Result<u32, FileError> {
        if self.nbits == 0 {
            if self.p + 4 > self.b.len() {
                return Err(FileError::TooShort);
            }
            self.word = u32le(self.b, self.p);
            self.p += 4;
            self.nbits = 32;
        }
        self.nbits -= 1;
        Ok((self.word >> self.nbits) & 1)
    }

    fn byte(&mut self) -> Result<u8, FileError> {
        if self.p >= self.b.len() {
            return Err(FileError::TooShort);
        }
        let v = self.b[self.p];
        self.p += 1;
        Ok(v)
    }
}

/// One `.ZLO` file in progress.
pub struct Video<'a> {
    b: &'a [u8],
    /// `true` for dword frame-length fields (`SCC`/`SCG`/`SCI`), `false` for `CM.ZLO`.
    pub wide: bool,
    /// 768 raw palette bytes (256 × RGB, 8-bit).
    pub palette: Vec<u8>,
    /// Read cursor at the start of the next frame.
    pub pos: usize,
    trees: Vec<Option<Node>>,
    /// 100 block tables of 256 entries each (`[code, extra1, extra2, extra3]`), persistent
    /// across frames.
    tables: Vec<[[u8; 4]; 256]>,
    /// The 320×240 picture of the last frame.
    pub pix: Vec<u8>,
    /// The other two of the three pages of video memory, the older one first. The frames go to the
    /// pages in turn (`0x1adb5`), so an unchanged block shows what was there three frames ago.
    others: [Vec<u8>; 2],
}

/// Whether a file uses dword frame lengths: everything except `CM.ZLO`.
pub fn wide_for(filename: &str) -> bool {
    !filename.to_ascii_uppercase().ends_with("CM.ZLO")
}

impl<'a> Video<'a> {
    pub fn new(b: &'a [u8], wide: bool) -> Result<Video<'a>, FileError> {
        if b.len() < 768 {
            return Err(FileError::TooShort);
        }
        Ok(Video {
            b,
            wide,
            palette: b[..768].to_vec(),
            pos: 768,
            trees: CODES.iter().map(|c| build_tree(c.as_bytes())).collect(),
            tables: vec![[[0u8; 4]; 256]; 100],
            pix: vec![0u8; W * H],
            others: [vec![0u8; W * H], vec![0u8; W * H]],
        })
    }

    /// `true` once the end mark (`FFFF`) is reached (or the stream is exhausted).
    pub fn at_end(&self) -> bool {
        self.pos + 2 > self.b.len() || u16le(self.b, self.pos) == 0xFFFF
    }

    /// Decode the next frame into [`Video::pix`]. Returns the number of unused bytes in the
    /// frame (normally 0; the oracle only ever sees 0..=3).
    pub fn frame(&mut self) -> Result<usize, FileError> {
        let start = self.pos;
        let head = if self.wide { 4 } else { 2 };
        if start + head > self.b.len() {
            return Err(FileError::TooShort);
        }
        let size = if self.wide {
            u32le(self.b, start) as usize
        } else {
            u16le(self.b, start) as usize
        };
        if size < head || size > self.b.len() - start {
            return Err(FileError::Invalid("video frame length"));
        }
        let mut r = BitReader {
            b: self.b,
            p: start + head,
            word: 0,
            nbits: 0,
        };
        std::mem::swap(&mut self.pix, &mut self.others[0]);
        self.others.swap(0, 1);
        let fine = r.bit()? == 1;
        for by in 0..10usize {
            for bx in 0..10usize {
                let which = (r.bit()? << 1) | r.bit()?;
                if which == 0 {
                    continue;
                }
                let idx = by * 10 + bx;
                // Table changes: entry number, then a size/code byte and its extra bytes.
                let changes = r.byte()?;
                for _ in 0..changes {
                    let ei = r.byte()? as usize;
                    let n = (*self.b.get(r.p).ok_or(FileError::TooShort)? >> 6) as usize + 1;
                    if r.p + n > self.b.len() {
                        return Err(FileError::TooShort);
                    }
                    let entry = &mut self.tables[idx][ei];
                    entry[0] = self.b[r.p] & 0x3F;
                    for (k, e) in entry.iter_mut().enumerate().take(n).skip(1) {
                        *e = self.b[r.p + k];
                    }
                    // entry[n..] keep their previous values, as in the original.
                    r.p += n;
                }
                // Pixel passes: columns 0+1, then 2+3; a fine frame adds 1 and 3.
                let groups: &[&[usize]] = if fine {
                    &[&[0, 1], &[2, 3], &[1], &[3]]
                } else {
                    &[&[0, 1], &[2, 3]]
                };
                for planes in groups {
                    for side in 0..2usize {
                        if which & (2 >> side) != 0 {
                            half(
                                &mut r,
                                &self.trees,
                                &self.tables[idx],
                                &mut self.pix,
                                bx * 32 + side * 16,
                                by * 24,
                                planes,
                            )?;
                        }
                    }
                }
            }
        }
        self.pos = start + size;
        Ok(self.pos.saturating_sub(r.p))
    }
}

/// 24 lines of 4 pixels in the given planes, each predicted from the line above. Mirrors
/// `Video.half()` in the oracle.
fn half(
    r: &mut BitReader,
    trees: &[Option<Node>],
    table: &[[u8; 4]; 256],
    pix: &mut [u8],
    x0: usize,
    y0: usize,
    planes: &[usize],
) -> Result<(), FileError> {
    let mut row = [0u8; 4];
    for cell in row.iter_mut() {
        *cell = r.byte()?;
    }
    for y in 0..24usize {
        if y != 0 {
            for cell in row.iter_mut() {
                let entry = table[*cell as usize];
                let mut node = trees.get(entry[0] as usize)
                    .and_then(Option::as_ref)
                    .ok_or(FileError::Invalid("unknown video code"))?;
                loop {
                    match node {
                        Node::Branch(a, b) => {
                            node = if r.bit()? == 0 { a } else { b };
                        }
                        Node::Leaf(sym) => {
                            match sym {
                                Sym::Above => {}
                                Sym::Literal => *cell = r.byte()?,
                                Sym::Entry(k) => *cell = entry[*k],
                            }
                            break;
                        }
                    }
                }
            }
        }
        let base = (y0 + y) * W + x0;
        for (i, &c) in row.iter().enumerate() {
            for &q in planes {
                pix[base + 4 * i + q] = c;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_every_prefix_tree() {
        let trees: Vec<_> = CODES.iter().map(|c| build_tree(c.as_bytes())).collect();
        assert!(trees[0].is_none()); // the empty (unused) code
        assert_eq!(trees[1], Some(Node::Leaf(Sym::Above))); // "A"
        assert_eq!(trees[2], Some(Node::Leaf(Sym::Literal))); // "L"
        assert_eq!(trees[3], Some(Node::Leaf(Sym::Entry(1)))); // "1"
        // "(AL)" -> branch(A, L)
        assert_eq!(
            trees[4],
            Some(Node::Branch(
                Box::new(Node::Leaf(Sym::Above)),
                Box::new(Node::Leaf(Sym::Literal)),
            ))
        );
    }

    /// A frame where every one of the 100 blocks is unchanged: just the fine bit and 200
    /// zero `which` bits. Exercises the bit reader, block loop and frame sizing.
    #[test]
    fn decodes_an_all_unchanged_frame() {
        let mut b = vec![0u8; 768]; // palette
        b.extend_from_slice(&30u16.to_le_bytes()); // frame size = 2 + 28
        b.extend_from_slice(&[0u8; 28]); // 7 zero dwords -> fine=0, all which=00
        b.extend_from_slice(&[0xFF, 0xFF]); // end mark
        let mut v = Video::new(&b, false).unwrap();
        assert!(!v.at_end());
        let leftover = v.frame().unwrap();
        assert_eq!(leftover, 0);
        assert_eq!(v.pos, 768 + 30);
        assert!(v.pix.iter().all(|&p| p == 0));
        assert!(v.at_end());
    }

    /// A frame that changes only the left half of block (0,0), using table code 1 (`A`) so
    /// every one of the 24 lines keeps the four bytes read for its first line. Exercises the
    /// table-change path, interleaved byte/bit reads, and the pixel writer.
    #[test]
    fn decodes_a_single_changed_block() {
        let mut b = vec![0u8; 768];
        b.extend_from_slice(&41u16.to_le_bytes()); // frame size
                                                   // dword1: fine=0 (bit31), block0 which=10=left (bit30=1, bit29=0), rest 0.
        b.extend_from_slice(&0x4000_0000u32.to_le_bytes());
        b.push(1); // number of table changes
        b.push(5); // entry index to change
        b.push(0x01); // size/code byte: n=1 (no extra), code=1 ("A")
        b.extend_from_slice(&[5, 5, 5, 5]); // half pass (0,1): first-line pixels
        b.extend_from_slice(&[5, 5, 5, 5]); // half pass (2,3): first-line pixels
        b.extend_from_slice(&[0u8; 24]); // 6 zero dwords for the remaining which bits
        b.extend_from_slice(&[0xFF, 0xFF]); // end mark
        let mut v = Video::new(&b, false).unwrap();
        let leftover = v.frame().unwrap();
        assert_eq!(leftover, 0);
        assert!(v.at_end());
        // Left 16 px of block (0,0), all 24 rows, are colour 5.
        for y in 0..24usize {
            for x in 0..16usize {
                assert_eq!(v.pix[y * W + x], 5, "pixel ({x},{y})");
            }
            assert_eq!(v.pix[y * W + 16], 0, "right half untouched at row {y}");
        }
        // Row 24 (below the 24-pixel-tall block) is untouched.
        assert!(v.pix[24 * W..24 * W + 16].iter().all(|&p| p == 0));
    }

    #[test]
    fn malformed_frame_cannot_stall_or_read_past_input() {
        let mut b = vec![0u8; 768 + 8];
        assert!(Video::new(&b, false).unwrap().frame().is_err());
        b[768] = 8;
        b[773] = 0x40; // first block changed
        b[774] = 1; // one table entry, missing size byte
        assert!(Video::new(&b, false).unwrap().frame().is_err());
    }

    #[test]
    fn wide_for_picks_frame_length_width() {
        assert!(!wide_for("CM.ZLO"));
        assert!(!wide_for("z:\\fmv\\cm.zlo"));
        assert!(wide_for("SCC.ZLO"));
        assert!(wide_for("z:\\fmv\\sci.zlo"));
    }

    #[test]
    fn new_rejects_tiny_files() {
        assert_eq!(Video::new(&[0u8; 10], false).err(), Some(FileError::TooShort));
    }
}
