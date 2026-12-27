//! Sound engine (Phase D): the device-independent software mixer + song/tracker sequencer,
//! ported from the byte-exact `docs/tools/compiler/recreated/*.cpp` (the validated
//! reference) and producing PCM for the [`crate::platform::Audio`] sink. The hardware
//! drivers (GUS / Sound Blaster / PC speaker / DMA / timer ISRs) are REPLACE-BY-PLATFORM,
//! not ported — one PCM path stands in for every sound card.
//!
//! Layout: [`mixer`] is the voice→PCM software mixer (`mixer.cpp` + the two asm inner
//! loops); [`song`] is the tracker player (`song-a.cpp`/`song-b.cpp`); [`dispatch`] is the
//! device-independent routing (`sound1.cpp`/`sound3.cpp`) that connects the player's voice
//! calls to the mixer; [`game_sound`] is what the game itself does with them, and [`cd_drive`] stands
//! in for the CD drive under [`cd`]; `tables` holds the period/sine/volume data copied from the binary.

mod tables;

pub mod cd;
pub mod cd_drive;
pub mod dispatch;
pub mod game_sound;
pub mod library;
pub mod mixer;
pub mod song;
