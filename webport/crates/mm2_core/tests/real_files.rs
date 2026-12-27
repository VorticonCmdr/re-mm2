//! Opt-in cross-check of the file decoders against the user's real MM2 files.
//!
//! Set `MM2_GAME_DIR` to an MM2 folder (the one with MAPS/, DATA/, ...). Without it the
//! test is a no-op, honouring the bring-your-own model (no game data in the repo). The
//! assertions mirror the checks in `docs/tools/mm2_formats.py`, so passing here == parity
//! with that oracle's interpretation of every real file.
//!
//!   MM2_GAME_DIR=/path/to/MM2 cargo test -p mm2_core --test real_files -- --nocapture

use mm2_core::fileio::{collis, course, direction_map, pcx, wrd};
use mm2_core::fileio::{conrecs, control, logo, music, nvrfile, video};
use mm2_core::video as videoplay;
use std::path::{Path, PathBuf};

fn game_dir() -> Option<PathBuf> {
    std::env::var_os("MM2_GAME_DIR").map(PathBuf::from)
}

fn glob_ext(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file()
                && p.extension()
                    .map(|x| x.eq_ignore_ascii_case(ext))
                    .unwrap_or(false)
            {
                v.push(p);
            }
        }
    }
    v.sort();
    v
}

#[test]
fn wrd_maps_match_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file WRD check");
        return;
    };
    let files = glob_ext(&g.join("MAPS"), "WRD");
    assert!(!files.is_empty(), "no WRD files under {:?}/MAPS", g);
    for f in &files {
        let b = std::fs::read(f).unwrap();
        let m = wrd::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
        // mm2_formats.py: size exact (parse enforces), max tile < 390, max surface < 256.
        assert!(
            m.picture.iter().all(|&t| t < 390),
            "{:?}: picture tile >= 390",
            f
        );
        assert!(
            m.surface.iter().all(|&t| t < 256),
            "{:?}: surface tile >= 256",
            f
        );
    }
    eprintln!("WRD: {} files OK", files.len());
}

#[test]
fn direction_maps_match_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file 1PLMAPS check");
        return;
    };
    let dir = g.join("MAPS").join("1PLMAPS");
    let mut files = vec![];
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            if e.path().is_file() {
                files.push(e.path());
            }
        }
    }
    files.sort();
    assert!(!files.is_empty(), "no files under {:?}", dir);
    for f in &files {
        let b = std::fs::read(f).unwrap();
        direction_map::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    }
    eprintln!("1PLMAPS: {} files OK", files.len());
}

#[test]
fn pcx_pictures_decode() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file PCX check");
        return;
    };
    let mut total = 0;
    for sub in ["GRFS", "SPRITES", "PRESENT"] {
        let files = glob_ext(&g.join(sub), "PCX");
        for f in &files {
            let b = std::fs::read(f).unwrap();
            assert!(pcx::has_valid_marks(&b), "{:?}: bad PCX marks", f);
            let p = pcx::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
            assert_eq!(
                p.pixels.len(),
                p.width as usize * p.height as usize,
                "{:?}: pixel count",
                f
            );
        }
        total += files.len();
    }
    assert!(total > 0, "no PCX files found under {:?}", g);
    eprintln!("PCX: {total} files OK");
}

#[test]
fn courses_decode_and_match_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file course check");
        return;
    };
    // Hard-disk courses live under CONSTRUC (plus TEMP.JNK, same format).
    let files = glob_ext(&g.join("CONSTRUC"), "DAT");
    let mut n = 0;
    for f in &files {
        let b = std::fs::read(f).unwrap();
        let c = course::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
        // mm2_formats.py c_course: picture is exactly 0x52800, max square < 30.
        assert_eq!(c.picture.len(), course::PICTURE, "{:?}: picture size", f);
        assert!(
            c.squares.iter().all(|&s| s < 30),
            "{:?}: square number >= 30",
            f
        );
        n += 1;
    }
    assert!(n > 0, "no COURS*.DAT under {:?}/CONSTRUC", g);
    eprintln!("courses: {n} files OK");
}

#[test]
fn collis_surfaces_are_4096() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file COLLIS check");
        return;
    };
    let files = glob_ext(&g.join("DATA"), "DAT")
        .into_iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_uppercase().starts_with("COLLIS"))
                .unwrap_or(false)
        })
        .collect::<Vec<_>>();
    assert!(!files.is_empty(), "no COLLIS*.DAT under {:?}/DATA", g);
    for f in &files {
        let b = std::fs::read(f).unwrap();
        collis::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    }
    eprintln!("COLLIS: {} files OK", files.len());
}

#[test]
fn nvrfile_matches_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file NVRFILE check");
        return;
    };
    let f = g.join("PRESENT").join("NVRFILE.DAT");
    if !f.is_file() {
        // Created on first save; a fresh install has none. Skip, staying green.
        eprintln!("no NVRFILE.DAT (not saved yet); skipping");
        return;
    }
    let b = std::fs::read(&f).unwrap();
    // mm2_formats.py: size 0x410 and the 'rsahtese' mark (parse enforces both).
    let s = nvrfile::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    assert_eq!(s.lap_records.len(), nvrfile::LAP_RECORDS);
    assert_eq!(s.time_trial_records.len(), nvrfile::TIME_TRIAL_RECORDS);
    eprintln!(
        "NVRFILE OK: highest_level={}, {}x{}",
        s.highest_level, s.screen_width, s.screen_height
    );
}

#[test]
fn conrecs_matches_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file CONRECS check");
        return;
    };
    let f = g.join("PRESENT").join("CONRECS.DAT");
    if !f.is_file() {
        eprintln!("no CONRECS.DAT (not saved yet); skipping");
        return;
    }
    let b = std::fs::read(&f).unwrap();
    // mm2_formats.py: size exactly 999*12 (parse enforces).
    let r = conrecs::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    assert_eq!(r.entries.len(), conrecs::COURSES);
    eprintln!("CONRECS OK: {} entries", r.entries.len());
}

#[test]
fn music_files_match_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file MUSIC check");
        return;
    };
    let dir = g.join("MUSIC");
    let mut files = glob_ext(&dir, "MUS");
    files.extend(glob_ext(&dir, "SFX"));
    files.sort();
    assert!(!files.is_empty(), "no MUS/SFX files under {:?}", dir);
    let (mut songs, mut samples) = (0usize, 0usize);
    for f in &files {
        let b = std::fs::read(f).unwrap();
        // parse enforces the oracle's chunk-length, sample-length and event-stream checks.
        let m = music::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
        for c in &m.chunks {
            match &c.kind {
                music::ChunkKind::Song(_) => songs += 1,
                music::ChunkKind::Sample(_) => samples += 1,
                // The shipped files hold only SONG and SMPL (oracle rejects anything else).
                other => panic!("{:?}: unexpected chunk {:?}", f, other),
            }
        }
    }
    eprintln!(
        "MUSIC: {} files OK ({songs} songs, {samples} samples)",
        files.len()
    );
}

#[test]
fn sslogo_matches_oracle_invariants() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file SSLOGO check");
        return;
    };
    let f = g.join("PRESENT").join("SSLOGO.FMV");
    if !f.is_file() {
        eprintln!("no SSLOGO.FMV; skipping");
        return;
    }
    let b = std::fs::read(&f).unwrap();
    let frames = logo::offsets(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    assert!(!frames.is_empty());
    for &off in &frames {
        let p = logo::picture(&b, off).unwrap_or_else(|e| panic!("{:?}: {e}", f));
        // mm2_formats.py c_logo: every picture is 320 wide and 68 or 116 tall.
        assert_eq!(p.width, 320, "{:?}: width", f);
        assert!(p.height == 68 || p.height == 116, "{:?}: height {}", f, p.height);
    }
    // The palette follows picture 0.
    logo::palette(&b).unwrap_or_else(|e| panic!("{:?}: palette {e}", f));
    eprintln!("SSLOGO OK: {} pictures", frames.len());
}

#[test]
fn logo_and_video_players_decode_real_files() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file video-player check");
        return;
    };
    // SSLOGO.FMV via the video-subsystem player: frame 0 carries the palette, the rest don't.
    let f = g.join("PRESENT").join("SSLOGO.FMV");
    if f.is_file() {
        let b = std::fs::read(&f).unwrap();
        let frames = videoplay::decode_logo(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
        assert!(!frames.is_empty());
        assert!(frames[0].palette.is_some(), "first logo frame has no palette");
        assert!(
            frames[1..].iter().all(|fr| fr.palette.is_none()),
            "a non-first logo frame carried a palette"
        );
        for fr in &frames {
            assert_eq!(fr.pixels.len(), fr.width as usize * fr.height as usize);
        }
        eprintln!("video::decode_logo OK: {} frames", frames.len());
    }
    // ZLO via play_{scc,scg,sci,codemasters}_video (CD only). Each is 320x240 per frame.
    let mut dirs = vec![g.join("FMV")];
    if let Some(cd) = std::env::var_os("MM2_CD_DIR") {
        dirs.push(PathBuf::from(cd).join("FMV"));
    }
    for d in &dirs {
        for f in glob_ext(d, "ZLO") {
            let b = std::fs::read(&f).unwrap();
            if b.len() < 1000 {
                continue; // EMPTY.ZLO placeholder
            }
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let dv = videoplay::decode_zlo(&b, video::wide_for(name))
                .unwrap_or_else(|e| panic!("{:?}: {e}", f));
            assert_eq!(dv.palette.len(), 768);
            assert!(dv.frames.iter().all(|fr| fr.len() == video::W * video::H));
            eprintln!("video::decode_zlo {name}: {} frames OK", dv.frames.len());
        }
    }
}

#[test]
fn control_bin_decodes() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file CONTROL.BIN check");
        return;
    };
    // May sit at the MM2 folder or one above it.
    let f = [g.join("CONTROL.BIN"), g.join("..").join("CONTROL.BIN")]
        .into_iter()
        .find(|p| p.is_file());
    let Some(f) = f else {
        eprintln!("no CONTROL.BIN; skipping");
        return;
    };
    let b = std::fs::read(&f).unwrap();
    let c = control::parse(&b).unwrap_or_else(|e| panic!("{:?}: {e}", f));
    assert!(c.lines.len() >= 3, "{:?}: too few lines", f);
    assert!(c.cd_drive.is_some(), "{:?}: no CD drive letter", f);
    eprintln!(
        "CONTROL.BIN OK: drive {:?}, sound_disabled={}",
        c.cd_drive, c.sound_disabled
    );
}

#[test]
fn zlo_videos_decode() {
    let Some(g) = game_dir() else {
        eprintln!("MM2_GAME_DIR unset; skipping real-file ZLO check");
        return;
    };
    // The real videos live on the CD under FMV/ (CM.ZLO, SCC/SCG/SCI.ZLO); the hard disk
    // has only EMPTY.ZLO, a placeholder text the oracle skips (< 1000 bytes). Set
    // MM2_CD_DIR to a CD root to exercise this against real data.
    let mut dirs = vec![g.join("FMV")];
    if let Some(cd) = std::env::var_os("MM2_CD_DIR") {
        dirs.push(PathBuf::from(cd).join("FMV"));
    }
    let mut files = vec![];
    for d in &dirs {
        files.extend(glob_ext(d, "ZLO"));
    }
    files.sort();
    let mut decoded = 0usize;
    for f in &files {
        let b = std::fs::read(f).unwrap();
        if b.len() < 1000 {
            continue; // EMPTY.ZLO placeholder
        }
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let mut v = video::Video::new(&b, video::wide_for(name))
            .unwrap_or_else(|e| panic!("{:?}: {e}", f));
        let mut frames = 0usize;
        while !v.at_end() {
            // mm2_formats.py: every frame decodes with 0..=3 unused bytes.
            let left = v.frame().unwrap_or_else(|e| panic!("{:?}: frame {frames}: {e}", f));
            assert!(left <= 3, "{:?}: frame {frames} left {left} bytes", f);
            frames += 1;
        }
        eprintln!("ZLO {name}: {frames} frames OK");
        decoded += 1;
    }
    if decoded == 0 {
        eprintln!("no real ZLO videos present (CD not mounted); covered by synthetic tests");
    }
}
