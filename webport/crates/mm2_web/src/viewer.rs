//! Read-only asset inspection. No input, save state or voices shared with the game.
use mm2_core::{
    coursefs::select::track_name,
    fileio::{course, logo, music, pcx, video, FileError},
    sim::track_table::TRACKS,
    sound::{game_sound::GameSound, mixer::{MixSample, Mixer}},
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn viewer_tracks() -> String {
    TRACKS
        .iter()
        .map(|t| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                t.number,
                track_name(t.number as u8).unwrap_or_else(|| "3 WINS BONUS!".into()),
                t.wrd,
                t.graphics,
                t.collision,
                t.direction.unwrap_or(""),
                t.start.x0,
                t.start.y0
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn error(e: FileError) -> String {
    e.to_string()
}

#[wasm_bindgen]
pub fn viewer_pcx(b: &[u8]) -> Result<Vec<u8>, String> {
    if !pcx::has_valid_marks(b) {
        return Err("Missing PCX markers".into());
    }
    let word = |i| u16::from_le_bytes([b[i], b[i + 1]]) as i32;
    let (w, h, stride) = (word(8) - word(4) + 1, word(10) - word(6) + 1, word(66));
    if w < 1 || h < 1 || w > stride || stride > 4096 || h > 4096 {
        return Err("Invalid PCX dimensions".into());
    }
    Ok(pcx::parse(b).map_err(error)?.pixels)
}

#[wasm_bindgen]
pub fn viewer_course(b: &[u8]) -> Result<Vec<u8>, String> {
    if b.len() > course::HEADER + course::PICTURE * 2 {
        return Err("Invalid course size".into());
    }
    let c = course::parse(b).map_err(error)?;
    if c.picture.len() != course::PICTURE {
        return Err("Incomplete block sheet".into());
    }
    Ok(c.picture)
}

// Packed 8-bit frames: one shared RGB palette, then (width, height) LE words and
// indices per frame. Logo frame 99 has a different height from its neighbors.
#[wasm_bindgen]
pub fn viewer_film(b: &[u8], name: &str) -> Result<Vec<u8>, String> {
    if name.ends_with(".FMV") {
        let offsets = logo::offsets(b).map_err(error)?;
        for off in &offsets {
            let at = logo::HEADER
                .checked_add(*off as usize)
                .ok_or("Bad frame offset")?;
            let hdr = b
                .get(at..)
                .filter(|s| s.len() >= 16)
                .ok_or("Missing logo frame")?;
            if u16::from_le_bytes([hdr[8], hdr[9]]) >= 320
                || u16::from_le_bytes([hdr[10], hdr[11]]) >= 240
            {
                return Err("Invalid logo dimensions".into());
            }
        }
        let mut out = logo::palette(b).map_err(error)?.concat();
        for off in offsets {
            let f = logo::picture(b, off).map_err(error)?;
            out.extend(f.width.to_le_bytes());
            out.extend(f.height.to_le_bytes());
            out.extend(f.pixels);
        }
        Ok(out)
    } else {
        let mut v = video::Video::new(b, video::wide_for(name)).map_err(error)?;
        let mut out = v.palette.clone();
        while !v.at_end() {
            if out.len() > 32_000_000 {
                return Err("Video too long".into());
            }
            let before = v.pos;
            v.frame().map_err(error)?;
            if v.pos <= before {
                return Err("Invalid frame length".into());
            }
            out.extend(320u16.to_le_bytes());
            out.extend(240u16.to_le_bytes());
            out.extend(&v.pix);
        }
        Ok(out)
    }
}

/// Isolate one SONG from a multi-song bank, retaining all named instruments.
/// Render one pass at the host's mix rate, with a bound on corrupt event streams.
#[wasm_bindgen]
pub fn viewer_song(bank: &[u8], index: usize) -> Result<Vec<i16>, String> {
    use music::ChunkKind;
    let file = music::parse(bank).map_err(error)?;
    let mut sound = GameSound::default();
    sound.mixer = Mixer::new(10, 22050);
    sound.open_device();
    let mut selected = None;
    for (i, c) in file.chunks.into_iter().enumerate() {
        match c.kind {
            ChunkKind::Sample(s) => {
                let id = sound.disp.add_sample_name(&c.name);
                if id >= 0 {
                    sound.mixer
                        .set_sample(id as usize + 1, MixSample::from_chunk(&s));
                }
            }
            ChunkKind::Song(s) if i == index => selected = Some(s),
            _ => {}
        }
    }
    sound.song.song_table.push(selected.ok_or("Missing song")?);
    sound.start_song(0, false);
    sound.song.set_volume(64);
    let mut out = Vec::new();
    while sound.song.playing {
        if out.len() >= 22050 * 600 {
            return Err("Song exceeds ten minutes".into());
        }
        let mut block = [0i16; 256];
        sound.mix(&mut block);
        out.extend(block);
    }
    Ok(out)
}

#[wasm_bindgen]
pub fn viewer_sample(chunk: &[u8]) -> Result<Vec<i8>, String> {
    if let Some(music::Chunk {
        kind: music::ChunkKind::Sample(s),
        ..
    }) = music::parse(chunk).map_err(error)?.chunks.pop()
    {
        Ok(s.decode())
    } else {
        Err("Missing sample".into())
    }
}
