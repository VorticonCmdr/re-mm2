//! `CONTROL.BIN` — the installer's settings, read in `game_init_and_run` (`0x100c6`).
//! Plain text, one value per line with `\r\n` endings. The loader scans byte-by-byte to
//! each `\r` and then skips one more byte (the `\n`), counting lines as it goes:
//!
//! | Line | Meaning |
//! |---|---|
//! | 0 | a remark ("Do not alter this file or your PC will explode (probably)") |
//! | 1 | the CD drive letter (its first character, upper-cased) |
//! | 2 | the sound choice — first character `1` or `A` means "no sound" |
//! | 3.. | further lines the code we read does not use |
//!
//! The game also requires that drive to be a CD (a full disk containing `install.bat`);
//! that is a runtime check, not part of the file, so it is not reproduced here. There is
//! no entry for `CONTROL.BIN` in `docs/tools/mm2_formats.py`, so this decoder follows the
//! loader at `0x100c6` directly.

// mm2_fn 0x100c6  game_init_and_run
use super::FileError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlBin {
    /// All lines, split exactly as the loader does (on `\r`, skipping the following byte).
    pub lines: Vec<String>,
    /// The CD drive letter: the first character of line 1, upper-cased as the game does
    /// (only ASCII `a..=z` are folded; anything else is passed through unchanged).
    pub cd_drive: Option<char>,
    /// `true` when sound is disabled — line 2 begins with `1` or `A`, per the loader.
    pub sound_disabled: bool,
}

/// Split the way the loader does: a line ends at `\r` (`0x0D`), and the next byte (`\n`)
/// is always skipped. Bytes are taken as Latin-1.
fn split_lines(b: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        i += 1;
        if c == b'\r' {
            lines.push(core::mem::take(&mut cur));
            i += 1; // skip the \n the loader always consumes after \r
        } else {
            cur.push(c as char);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

pub fn parse(b: &[u8]) -> Result<ControlBin, FileError> {
    if b.is_empty() {
        return Err(FileError::TooShort);
    }
    let lines = split_lines(b);

    let cd_drive = lines.get(1).and_then(|l| l.chars().next()).map(|c| {
        if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c
        }
    });

    let sound_disabled = lines
        .get(2)
        .and_then(|l| l.chars().next())
        .map(|c| c == '1' || c == 'A')
        .unwrap_or(false);

    Ok(ControlBin {
        lines,
        cd_drive,
        sound_disabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &[u8] = b"REM Do not alter this file or your PC will explode (probably)\r\nD\r\n3soundblasterother\r\nblank\r\n0\r\n";

    #[test]
    fn parses_the_shipped_file() {
        let c = parse(REAL).unwrap();
        assert_eq!(c.lines.len(), 5);
        assert!(c.lines[0].starts_with("REM Do not alter"));
        assert_eq!(c.cd_drive, Some('D'));
        assert!(!c.sound_disabled); // first char '3' -> sound on
    }

    #[test]
    fn lowercase_drive_is_upcased_and_sound_can_be_off() {
        let c = parse(b"remark\r\nd\r\n1 no sound\r\n").unwrap();
        assert_eq!(c.cd_drive, Some('D'));
        assert!(c.sound_disabled); // first char '1'
        let c = parse(b"remark\r\ne\r\nA\r\n").unwrap();
        assert_eq!(c.cd_drive, Some('E'));
        assert!(c.sound_disabled); // first char 'A'
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(parse(&[]), Err(FileError::TooShort));
    }
}
