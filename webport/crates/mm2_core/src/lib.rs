//! mm2_core — Micro Machines 2, ported as pure deterministic Rust.
//!
//! This crate is the whole game: logic, rendering (into an indexed framebuffer) and the
//! sound engine, reproduced tick-for-tick from the original (`docs/` + the byte-exact
//! `docs/tools/compiler/recreated/` sources + differential tests against the original in
//! DOSBox). It performs **no I/O** directly — everything crosses the [`platform`] boundary.
//!
//! Determinism rules (enforced by review + the `clippy::float_arithmetic` deny):
//! no floating point, no wall-clock time, no unordered iteration in the simulation.
//!
//! Coverage is tracked in `webport/ledger.csv`; each ported function carries a
//! `// mm2_fn 0x<addr>` marker so `webport/tools/check_ledger.py` can tie source to ledger.

pub mod editor;
pub mod fileio;
pub mod front;
pub mod gfx;
pub mod kit;
pub mod platform;
pub mod render;
pub mod rng;
pub mod sim;
pub mod sound;
pub mod video;
pub mod coursefs;
pub mod host;
pub mod trace;

/// The fixed logic rate: `timer_isr` runs 16 sub-ticks per frame and one frame per
/// vertical blank (~60 Hz). Simulation steps at this rate; rendering is decoupled.
pub const SUB_TICKS_PER_FRAME: u32 = 16;

pub use platform::{Assets, Audio, Controls, Framebuffer, Input, InputState, Storage, Video};
pub use rng::Rng;

/// `_MM2_.EXE` of the game folder in `MM2_GAME_DIR`, for the tests that need its tables. The game's
/// data is not part of this repository.
#[cfg(test)]
pub(crate) fn test_exe() -> Option<Vec<u8>> {
    let folder = std::env::var_os("MM2_GAME_DIR")?;
    std::fs::read(std::path::Path::new(&folder).join("_MM2_.EXE")).ok()
}
