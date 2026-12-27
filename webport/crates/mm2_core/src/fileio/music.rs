//! `MUSIC/*.MUS`, `*.SFX` — a flat list of tagged chunks, read by `0x48500`. Each chunk is
//! a 4-character tag, a dword with the chunk length (including the 8-byte header), then a
//! 32-byte name (bytes past the terminating zero are left-over memory). Mirrors `chunks()`,
//! `song_rows()` and the `MUSIC files` check in `docs/tools/mm2_formats.py`.
//!
//! This decodes the container and the per-chunk headers only — **not** the tracker playback
//! engine (that is a later phase). Tags: `SMPL` (signed-8-bit sample), `SPL2` (the same,
//! delta-compressed), `SONG`, `BEEP` (PC-speaker). The game skips unknown tags with a
//! `skip '...'` message, so we keep them as [`ChunkKind::Unknown`] rather than failing.

// mm2_fn 0x48500  load_sound_bank
use super::{u32le, FileError};

/// The `SPL2` delta steps: a 4-bit code selects one, added to the running value.
pub const SPL2_STEPS: [i32; 16] = [
    -128, -64, -32, -16, -8, -4, -2, -1, 0, 1, 2, 4, 8, 16, 32, 64,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicFile {
    pub chunks: Vec<Chunk>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// The 4-character tag, e.g. `b"SMPL"`.
    pub tag: [u8; 4],
    /// Chunk length as stored, including the 8-byte tag+length header.
    pub length: u32,
    /// The 32-byte name, trimmed at the first NUL.
    pub name: String,
    pub kind: ChunkKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkKind {
    /// `SMPL` (raw) or `SPL2` (delta-compressed), signed 8-bit.
    Sample(Sample),
    Song(Song),
    /// `BEEP` — PC-speaker sound (code only; not present in the shipped files).
    Beep(Beep),
    /// A tag the game does not know; it is skipped during loading.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// `true` for `SPL2` (delta-compressed), `false` for `SMPL` (raw signed 8-bit).
    pub compressed: bool,
    /// Loop start (`+28`); `loop_start == length` means no loop.
    pub loop_start: u32,
    /// Number of samples (`+2C`).
    pub length: u32,
    /// Sample bytes from `+30` to the end of the chunk (compressed for `SPL2`).
    pub data: Vec<u8>,
}

impl Sample {
    /// `true` when there is no loop (`loop_start == length`).
    pub fn no_loop(&self) -> bool {
        self.loop_start == self.length
    }

    /// Decompress an `SPL2` body into `length` signed 8-bit samples (low nibble first,
    /// each nibble a [`SPL2_STEPS`] delta added to the running value). For a raw `SMPL`
    /// this just reinterprets the bytes. Integer-only; the running value wraps as `i8`.
    pub fn decode(&self) -> Vec<i8> {
        if !self.compressed {
            return self.data.iter().map(|&b| b as i8).collect();
        }
        let mut out = Vec::with_capacity(self.length as usize);
        let mut val: i8 = 0;
        for &byte in &self.data {
            for nibble in [byte & 0x0F, byte >> 4] {
                if out.len() >= self.length as usize {
                    break;
                }
                val = val.wrapping_add(SPL2_STEPS[nibble as usize] as i8);
                out.push(val);
            }
        }
        out
    }
}

/// One of the 31 instruments in a `SONG` (34 bytes: 32-byte sample name, fine tune, volume).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instrument {
    pub name: String,
    pub fine_tune: u8,
    pub volume: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    /// 31 instruments (`+28`).
    pub instruments: Vec<Instrument>,
    /// Number of channels, at most 32 (`+448`).
    pub channels: u32,
    /// Event byte to continue from when the song loops (`+44C`).
    pub loop_byte: u32,
    /// Number of event bytes (`+450`).
    pub event_count: u32,
    /// The mixed event stream (`+454` onward).
    pub events: Vec<u8>,
    /// Rows produced by walking the event stream (the song's length in rows).
    pub rows: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beep {
    /// A parameter (`+28`).
    pub param: u32,
    /// Number of dwords (`+2C`).
    pub dword_count: u32,
    /// Loop position (`+30`).
    pub loop_pos: u32,
    /// The dword data (`+34` onward).
    pub data: Vec<u8>,
}

const NAME_OFF: usize = 0x08;
const NAME_LEN: usize = 0x20;

fn read_name(c: &[u8], off: usize, len: usize) -> String {
    let raw = &c[off..off + len];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(len);
    raw[..end].iter().map(|&b| b as char).collect()
}

/// Walk a `SONG` event stream the way the player does. Returns `(rows, bytes_used)`.
/// Mirrors `song_rows()` in the oracle. Errors (rather than panicking) on a truncated
/// stream or more than 32 channels.
fn song_rows(c: &[u8], channels: u32, end: usize) -> Result<(u32, usize), FileError> {
    if !(1..=32).contains(&channels) {
        return Err(FileError::Invalid("song channel count"));
    }
    let mut wait = [0u32; 32];
    let mut p = 0x454usize;
    let mut rows = 0u32;
    while p < end {
        for w in wait.iter_mut().take(channels as usize) {
            if *w != 0 {
                *w -= 1;
                continue;
            }
            if p >= c.len() {
                return Err(FileError::Invalid("song event stream truncated"));
            }
            if c[p] & 0x80 != 0 {
                *w = (c[p] & 0x7F) as u32;
                p += 1;
            } else if p + 1 >= c.len() {
                return Err(FileError::Invalid("song event stream truncated"));
            } else if c[p + 1] & 0x80 != 0 {
                p += 2;
            } else {
                p += 4;
            }
        }
        rows += 1;
    }
    Ok((rows, p))
}

fn parse_chunk(c: &[u8]) -> Result<Chunk, FileError> {
    let mut tag = [0u8; 4];
    tag.copy_from_slice(&c[0..4]);
    let length = u32le(c, 4);
    let name = if c.len() >= NAME_OFF + NAME_LEN {
        read_name(c, NAME_OFF, NAME_LEN)
    } else {
        String::new()
    };
    let kind = match &tag {
        b"SMPL" | b"SPL2" => {
            if c.len() < 0x30 {
                return Err(FileError::Invalid("sample chunk too short"));
            }
            let compressed = &tag == b"SPL2";
            let loop_start = u32le(c, 0x28);
            let length = u32le(c, 0x2C);
            let body = c.len() - 0x30;
            let expect = if compressed {
                (length as usize).div_ceil(2)
            } else {
                length as usize
            };
            if body != expect {
                return Err(FileError::Invalid("sample length"));
            }
            if loop_start > length {
                return Err(FileError::Invalid("sample loop"));
            }
            ChunkKind::Sample(Sample {
                compressed,
                loop_start,
                length,
                data: c[0x30..].to_vec(),
            })
        }
        b"SONG" => {
            if c.len() < 0x454 {
                return Err(FileError::Invalid("song chunk too short"));
            }
            let instruments = (0..31)
                .map(|i| {
                    let o = 0x28 + 34 * i;
                    Instrument {
                        name: read_name(c, o, 32),
                        fine_tune: c[o + 32],
                        volume: c[o + 33],
                    }
                })
                .collect();
            let channels = u32le(c, 0x448);
            let loop_byte = u32le(c, 0x44C);
            let event_count = u32le(c, 0x450);
            if event_count as usize != c.len() - 0x454 {
                return Err(FileError::Invalid("song event stream"));
            }
            let (rows, used) = song_rows(c, channels, c.len())?;
            if used != c.len() {
                return Err(FileError::Invalid("song event stream"));
            }
            ChunkKind::Song(Song {
                instruments,
                channels,
                loop_byte,
                event_count,
                events: c[0x454..].to_vec(),
                rows,
            })
        }
        b"BEEP" => {
            if c.len() < 0x34 {
                return Err(FileError::Invalid("beep chunk too short"));
            }
            let param = u32le(c, 0x28);
            let dword_count = u32le(c, 0x2C);
            let loop_pos = u32le(c, 0x30);
            if c.len() != 0x34 + 4 * dword_count as usize {
                return Err(FileError::Invalid("beep length"));
            }
            ChunkKind::Beep(Beep {
                param,
                dword_count,
                loop_pos,
                data: c[0x34..].to_vec(),
            })
        }
        _ => ChunkKind::Unknown,
    };
    Ok(Chunk {
        tag,
        length,
        name,
        kind,
    })
}

pub fn parse(b: &[u8]) -> Result<MusicFile, FileError> {
    let mut chunks = Vec::new();
    let mut p = 0usize;
    while p < b.len() {
        if p + 8 > b.len() {
            return Err(FileError::TooShort);
        }
        let size = u32le(b, p + 4) as usize;
        if size < 8 || size > b.len() - p {
            return Err(FileError::Invalid("chunk length"));
        }
        chunks.push(parse_chunk(&b[p..p + size])?);
        p += size;
    }
    Ok(MusicFile { chunks })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build one chunk: tag, 32-byte name, a body; the length dword is filled in.
    fn chunk(tag: &[u8; 4], name: &str, body: &[u8]) -> Vec<u8> {
        let mut c = Vec::new();
        c.extend_from_slice(tag);
        c.extend_from_slice(&0u32.to_le_bytes()); // length placeholder
        let mut nm = [0u8; 32];
        nm[..name.len()].copy_from_slice(name.as_bytes());
        c.extend_from_slice(&nm);
        c.extend_from_slice(body);
        let len = c.len() as u32;
        c[4..8].copy_from_slice(&len.to_le_bytes());
        c
    }

    #[test]
    fn parses_a_raw_sample() {
        // SMPL body: loop_start, length, then `length` bytes of data.
        let mut body = Vec::new();
        body.extend_from_slice(&4u32.to_le_bytes()); // loop_start
        body.extend_from_slice(&4u32.to_le_bytes()); // length (= loop_start -> no loop)
        body.extend_from_slice(&[0x01, 0xFF, 0x02, 0xFE]); // signed 8-bit samples
        let f = parse(&chunk(b"SMPL", "snare", &body)).unwrap();
        assert_eq!(f.chunks.len(), 1);
        assert_eq!(f.chunks[0].name, "snare");
        let ChunkKind::Sample(s) = &f.chunks[0].kind else {
            panic!("not a sample");
        };
        assert!(!s.compressed);
        assert_eq!(s.length, 4);
        assert!(s.no_loop());
        assert_eq!(s.decode(), vec![1i8, -1, 2, -2]);
    }

    #[test]
    fn decompresses_spl2() {
        // length 4 -> 2 data bytes, each two nibbles (low first). Steps: +1,+1,+2,-1.
        // nibbles: byte0 = (hi<<4)|lo. Want order [+1,+1] then [+2,-1].
        // SPL2_STEPS: idx 9 -> +1, idx 10 -> +2, idx 7 -> -1.
        let b0 = (9u8 << 4) | 9; // low nibble 9 (+1), high nibble 9 (+1)
        let b1 = (7u8 << 4) | 10; // low nibble 10 (+2), high nibble 7 (-1)
        let mut body = Vec::new();
        body.extend_from_slice(&4u32.to_le_bytes()); // loop_start
        body.extend_from_slice(&4u32.to_le_bytes()); // length
        body.extend_from_slice(&[b0, b1]);
        let f = parse(&chunk(b"SPL2", "x", &body)).unwrap();
        let ChunkKind::Sample(s) = &f.chunks[0].kind else {
            panic!("not a sample");
        };
        assert!(s.compressed);
        // running value: 0 +1 =1, +1 =2, +2 =4, -1 =3
        assert_eq!(s.decode(), vec![1i8, 2, 4, 3]);
    }

    #[test]
    fn zero_channel_song_cannot_advance_the_event_cursor() {
        let mut c = vec![0u8; 0x455];
        c[..4].copy_from_slice(b"SONG");
        c[4..8].copy_from_slice(&0x455u32.to_le_bytes());
        c[0x450] = 1;
        assert!(parse(&c).is_err());
    }

    #[test]
    fn parses_a_song_and_walks_events() {
        // Pad to 0x454 then an event stream for 1 channel: note(1) inst(0x80), wait 1, note.
        let mut c = vec![0u8; 0x454];
        c[0..4].copy_from_slice(b"SONG");
        c[0x448..0x44C].copy_from_slice(&1u32.to_le_bytes()); // 1 channel
        c[0x44C..0x450].copy_from_slice(&0u32.to_le_bytes()); // loop byte
        let events: Vec<u8> = vec![
            0x10, 0x81, // row 0: note 0x10, instrument (0x80|1) -> 2 bytes, no effect
            0x81, // row 1: 0x80+1 -> wait 1 extra row (consumes rows 1 and 2)
            0x10, 0x05, 0x14, 0x00, // row 3: note+effect, 4 bytes
        ];
        c[0x450..0x454].copy_from_slice(&(events.len() as u32).to_le_bytes());
        c.extend_from_slice(&events);
        let len = c.len() as u32;
        c[4..8].copy_from_slice(&len.to_le_bytes());
        let f = parse(&c).unwrap();
        let ChunkKind::Song(s) = &f.chunks[0].kind else {
            panic!("not a song");
        };
        assert_eq!(s.channels, 1);
        assert_eq!(s.instruments.len(), 31);
        assert_eq!(s.event_count, events.len() as u32);
        // rows: row0 (2B), row1 (wait=1, 1B), row2 (waits), row3 (4B) -> 4 rows.
        assert_eq!(s.rows, 4);
    }

    #[test]
    fn keeps_unknown_tags() {
        let f = parse(&chunk(b"HUH?", "", &[1, 2, 3])).unwrap();
        assert_eq!(f.chunks[0].kind, ChunkKind::Unknown);
    }

    #[test]
    fn rejects_bad_chunk_length() {
        let mut c = chunk(b"SMPL", "x", &[0u8; 0x28 + 4]);
        c[4..8].copy_from_slice(&3u32.to_le_bytes()); // length < 8
        assert_eq!(parse(&c), Err(FileError::Invalid("chunk length")));
    }
}
