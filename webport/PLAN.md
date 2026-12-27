# Micro Machines 2 → Web port plan (Rust/wasm + Bevy, npm+vite)

> **This is the plan from the start of the project, with notes from along the way.** File names, counts and
> open points in it are out of date. The present state is in [`README.md`](README.md).

Status: decisions LOCKED (see §8). Grounded in the reconstructed code and `docs/`.

**Locked decisions:** (1) deterministic 1:1 behavioural parity; (2) software rasterizer → Bevy
texture (pixel-exact); (3) bring-your-own original files, decoded in-browser at runtime, **nothing
pre-extracted or pre-converted**; (4) **full game ported to parity before a playable build is
exposed** (no early vertical slice); (5) audio = reproduce the mixer/tracker to PCM (follows from
1:1 parity).

## 0. Governing principle

**Deterministic 1:1 behavioural parity, continuously verified against the original.** The game is
fully deterministic (fixed RNG seed per race `E7190345h` at `0x19dc2`; fixed tick of about 60 Hz (measured 59.7); integer
math). So the port is not a "feel-alike" — it reproduces the original's state tick-for-tick, and we
*prove* it with differential tests against the original running in DOSBox. This principle is what
makes "no missed functions" checkable rather than aspirational.

## 1. What "fully ported, no missed functions" means — the coverage ledger

`docs/game_symbols.csv` lists **1,186 functions** (game + libraries) and 254 data objects. Every one
gets an explicit **disposition** in a machine-checked ledger. No function may be left unclassified.

| Disposition | Meaning | Count (approx) |
|---|---|---|
| **PORT** | Reimplemented in Rust with a parity test | 864 game-logic + ~40 sound-engine |
| **REPLACE-BY-PLATFORM** | Original talks to DOS/DPMI/VGA/sound-card hardware; web uses a browser API instead. Logic above it is PORTed, the device layer is swapped. | ~280 sound/CD HW drivers, DOS/DPMI helpers, VGA/input/file I/O |
| **OMIT (documented reason)** | Watcom C runtime (→ Rust std), copy-protection (never reached — see `copy-protection.md`), installer (out of scope) | 293 runtime + a few |

Ledger artifact: `webport/ledger.csv`, generated from `docs/game_symbols.csv`, columns:
`addr,name,subsystem,disposition,rust_path,parity_test,status`. Include the **66 newly-found
functions** noted in `docs/game_symbols.csv` that aren't in Ghidra yet. CI fails if any PORT row
lacks a Rust symbol or a passing parity test, or if any function is unclassified. We track a
"% ported" number exactly as the reconstruction effort did.

Subsystem map (drives the ledger `subsystem` column; sources are the docs):

| Subsystem | Spec source | Parity oracle that already exists |
|---|---|---|
| Start-up, modes, race loop, rounds/restarts, RNG | `game-flow.md` | `live_checks.py` |
| Car physics, surfaces, collisions | `physics.md` | `CarPhysicsTest.java` |
| Tracks: 60 maps, moving objects, special rules | `tracks.md` | `TrackCodeTest.java` |
| CPU drivers | `cpu-drivers.md` | `CpuDriverTest.java`, `cpu_live.py` |
| Menus, league, modes, points, stats, ghosts | `menus.md` | partial (live) |
| Menu drawing | `menu-drawing.md` | pixel-checked (live) |
| Race graphics: tiles, sprites, depth, shadows, camera | `graphics.md` | `redraw_frame.py` (per-pixel) |
| Course editor | `editor.md` | partial (live) |
| Sound: mixer, song/tracker engine, sample load, dispatch | `sound.md` + `recreated/*.cpp` | the byte-exact C++ itself |
| Data files | `file-formats.md` | `mm2_formats.py` |
| Copy protection | `copy-protection.md` | n/a (never reached) |

## 2. Target architecture

Two Rust crates + a web shell:

```
webport/
  Cargo.toml            # workspace
  crates/
    mm2_core/           # NO Bevy, no I/O: all game logic + sound engine, deterministic, fixed-point.
                        # Pure functions over explicit state. Compiles native (for tests) and wasm.
    mm2_bevy/           # Bevy app: window, main loop, input, GPU present, audio sink, asset fetch.
                        # Thin: drives mm2_core at fixed tick; owns NOTHING of game semantics.
  web/                  # npm + vite project: index.html, TS glue, dev server, asset serving, build.
  assets/               # original MM2 data files (served by vite / fetched into wasm)
  tools/                # diff-harness (talks to DOSBox MCP), ledger generator/checker
  ledger.csv
```

- **`mm2_core` is the whole game.** Platform access only through traits it defines:
  `Video` (hand it an indexed framebuffer + palette), `Audio` (pull PCM), `Input` (key/joystick
  state per sub-tick), `Storage` (NVRFILE save/load), `Clock`/tick source, `Assets` (byte blobs).
  The 864 game-logic + sound-engine functions live here as ordinary Rust. This keeps determinism
  and lets every function be unit/diff-tested *without* a browser.
- **`mm2_bevy`** implements those traits with Bevy (bevy_render present, bevy_audio/kira or Web
  Audio, bevy_input, async asset fetch) and runs `mm2_core` on a **fixed-timestep schedule**.
- **wasm**: `mm2_bevy` built to wasm32-unknown-unknown (wasm-bindgen). **npm+vite** owns the shell:
  `index.html`, canvas, loading UI, the JS/TS that instantiates the wasm, fetches assets, wires
  gamepad/keyboard, and bundles for production (HMR on the JS side; Rust rebuilt via a vite plugin
  like `vite-plugin-wasm` + a `wasm-pack`/`cargo` watch, or trunk behind vite).

### Rendering (LOCKED: software raster → texture)
The original is a 2D tile/sprite **software rasterizer** with specific column-major 32×32 tiles,
per-pixel depth, shadow and camera/VGA-panning rules (`graphics.md`). To guarantee pixel-parity we
**reproduce that rasterizer in `mm2_core` into an indexed (8-bit) framebuffer + 256-colour palette**,
and `mm2_bevy` uploads it to a single fullscreen texture each frame. Bevy is the app/loop/present
layer, not a reimplementation of the 2D semantics. (A later GPU-native renderer is possible once the
software one is the reference, but is out of v1 scope.)

### Audio (LOCKED: reproduce mixer/tracker → PCM)
Port the **software mixer + song/tracker engine + sample loader** (from the byte-exact `recreated/
*.cpp`) to Rust; it produces PCM at the original mix rate, fed to the Web Audio sink. The GUS / Sound
Blaster / PC-speaker / DMA / timer-ISR drivers are **REPLACE-BY-PLATFORM** (one PCM path replaces all
cards). CD music → HTML5 `<audio>` of ripped tracks (optional, Phase F).

## 3. Asset pipeline (LOCKED: bring-your-own, decode in-browser, nothing pre-extracted)

The player supplies their own MM2 install (folder/zip) at load time; the app decodes the **original
file formats in Rust at runtime** — **no build-time conversion, no pre-extracted PNG/WAV/JSON**, and
no game data in the repo or bundle (avoids redistributing copyrighted assets). This also preserves
parity and keeps `mm2_formats.py` valid as a cross-check. One decoder per format, each a ledger
entry under `file-formats`:

- `MAPS/*.WRD` track maps (column-major, 32×32 tiles, picture + surface layers)
- `MAPS/1PLMAPS/*` CPU direction maps
- `DATA/COLLIS1-3.DAT` surface codes
- `GRFS/SPRITES/PRESENT *.PCX` pictures
- `CONSTRUC/COURSxxx.DAT` + CD course files
- `PRESENT/NVRFILE.DAT` saved data, `CONRECS.DAT` editor records → browser storage (IndexedDB)
- `MUSIC/*.MUS` tracker songs, `*.SFX` samples
- `PRESENT/SSLOGO.FMV`, CD `FMV/*.ZLO` videos; CD `*.SHR` archives; `CONTROL.BIN`

The shell takes the user's files via the File System Access API / a folder or `.zip` picker, reads
the bytes into wasm memory, and the Rust decoders run on them directly. vite ships only the app, no
game data. Save data (NVRFILE/CONRECS) persists to IndexedDB, not the user's original files.

## 4. Determinism & timing

- **Fixed-point only** in `mm2_core` (no `f32`/`f64` in sim) to match the original integer math;
  port the car/physics value tables verbatim.
- **RNG** ported exactly: 3-byte state at `0x806c4`, `random` `0x19dc2`, reseed `E7190345h` at each
  race start; `random_or_zero` `0x19df9` returns 0 in time trial.
- **Tick model**: `timer_isr` runs 16 sub-ticks/frame (joystick sampled there), one vblank wait/frame
  advancing `tick_count`/`race_tick`; `update_race` re-runs for each missed tick (`game-flow.md`).
  Port as a fixed logic step of about 60 Hz with the same catch-up; rendering decoupled.
- Input sampled per sub-tick to reproduce control timing.

## 5. The parity oracle — how we guarantee nothing diverges

This is the spine of "no missed functions". Three layers, all automatable with tools already present:

1. **Function-level differential tests (DOSBox MCP).** The `mcp__dosbox__debug_call` tool invokes an
   original function at its address with chosen register/stack inputs and reads the result; `mem_*`
   read/write set up state. For each PORT function with a clean signature, fuzz inputs, call original
   vs Rust, assert equal. Reuses the exact approach of `CarPhysicsTest`/`TrackCodeTest`/
   `CpuDriverTest` (which already drive the game's code in the emulator and check the docs).
2. **Whole-sim trace parity.** Run the original headless in DOSBox and `mm2_core` natively on the
   **same scripted input**, diff per tick: car states, RNG state, scores, `tick_count`, and a
   framebuffer CRC. Deterministic seed makes this exact. Extends `cpu_live.py`/`live_checks.py`.
3. **Source-level tests for the 354 reconstructed functions.** The byte-exact `recreated/*.c*` is the
   translation source; a Rust port of each is unit-tested against the C/C++ compiled by the existing
   `match.py` toolchain (same inputs → same outputs). Highest-confidence, mechanical.
   Graphics uses `redraw_frame.py` as a per-pixel reference; file formats use `mm2_formats.py`.

CI runs layer 3 + the native half of layer 2 on every change; layers 1 and the DOSBox half of 2 run
in a nightly/opt-in job (they need the emulator + Watcom image already set up in this repo).

## 6. Phased milestones (each ends with its parity oracle green + ledger updated)

Ordering follows the locked decision **"full game to parity before a playable build is exposed"**:
we drive every subsystem to parity headless/diff-tested first (Phases A–E), and only then expose a
playable, polished build (Phase F). There is no early vertical-slice release; "playable in a browser"
mid-way (end of Phase C) is an internal checkpoint, not a shipped milestone.

> ### ⛳ STATUS (code-translation complete)
> **Every one of the 1,192 catalogued functions is classified and accounted for: 829 PORT (100%
> translated to Rust), 363 REPLACE-by-platform (each with a reason), 0 OMIT, 0 unclassified.** The
> ledger gate passes; `cargo test --workspace` is green (**1023 core + 13 real-file + 4 raster + 12
> sound** = 1052 tests); the `mm2_core` integer-only (`clippy::float_arithmetic`) gate is clean; the
> wasm crate builds and the npm+vite prod bundle builds.
>
> **What "ported" means here, precisely:** each PORT function is translated from the Ghidra
> disassembly + the byte-exact `recreated/*.c/.cpp` and carries an **offline** parity test (unit
> tests on determined values, cross-checks against the real data files, and 0-pixel-diff vs the
> validated `redraw_frame.py`/`mm2_formats.py` references). These are marked **`wip`** in the ledger.
> They are **not yet** verified **tick-for-tick against the live original in DOSBox** — that oracle
> needs a dedicated MM2 emulator session (see Phase A ⏳ and §5) and remains **the one open
> verification step** before any `wip` → `done`. Platform I/O (VGA page/DAC/plane, DOS file reads,
> BIOS/INT16h keys, MSCDEX CD, vblank timing) is deliberately **REPLACE**, to be supplied by the
> host (Bevy/wasm) layer, not reproduced.
>
> ### 🎮 HOST LAYER (Phase F integration — built, runnable)
> A frame-stepped application driver (`mm2_core::host`) now assembles the ported subsystems into
> one running program: `HostApp::step_frame` drives a `Boot → Intro/Logo → Menu → InGame / Editor
> / Demo` stage machine over the five platform traits. The **native shell** (`mm2_bevy`: Bevy 0.16
> + cpal — window, indexed-framebuffer→texture, keyboard, audio, disk game-dir) and the **browser
> shell** (`mm2_web` wasm + `web/` vite — file-picker "bring-your-own files", canvas, keyboard, Web
> Audio, localStorage saves) both build and call the same driver. Per-stage scene drivers
> (`host/{menu,race,editor}.rs`) compose real frames from the ported render/sim/editor code.
> `cargo build --workspace` + `cargo test --workspace` (1069 tests) + the vite prod bundle all pass.
>
> **Caveats (honest):** the in-race stage runs the sim that is still `TODO(oracle)` (not tick-verified);
> remaining `TODO(host)` seams: **SFX/speech** dispatch (`play_sfx`/`play_speech` → mixer) and
> loading the **sample bank** (both music and SFX are silent until the sound-set files are decoded
> into the mixer), the menu/editor **sprite** cuts (the **font** cut is now done), and the chosen
> **track index** + exact multi-player human/CPU split. (DONE since the host layer landed:
> real **nvrfile decode** in boot; **intro/logo FMV playback** — `*.ZLO`/`SSLOGO.FMV` reels decode
> frame-by-frame into the framebuffer, skippable on input; the **menu→race handoff** — the chosen
> mode sets the race car count + time-trial/head-to-head flags; and the **song→mixer pipeline** —
> `pump_audio` ticks the tracker player through `Routed` into the mixer each frame with the
> byte-exact `song_tick_divisor` cadence, and `play_song` maps channels + prepares the player;
> and **editor name entry** — an additive `InputState` text-entry channel feeds the ported
> `classify_name_key`/`apply_name_key` for the course-name editor, wired through both shells
> (native keyboard + web `keydown`→`type_key`); and the **menu/editor font cut** — `load_menu_font` (0x1e41e) is ported (86 glyphs cut from `present/text.pcx` via the ported `cut_sheet` over the glyph-rect table extracted from the binary at 0x61338) and wired into both the menu and editor `GlyphSheet`, so menu text now renders.)
> The shells compile and run headless/self-test; **in-browser and on-screen behaviour is not yet
> visually verified** (no display/game files in this environment), and gameplay parity still waits on
> the DOSBox oracle.

- **Phase A — Foundations.** Cargo workspace; `mm2_core` skeleton + platform traits; fixed-point &
  RNG (exact, diff-tested); all `file-formats` decoders (vs `mm2_formats.py`); the diff-harness
  (`tools/`, DOSBox MCP) and the ledger generator/CI gate; minimal Bevy+wasm+vite "it boots and
  clears the screen". Exit: ledger exists with every function dispositioned; RNG & every asset
  decoder byte-match.
  - **Status: DONE** (bar the live DOSBox harness). ✅ ledger (1,186 fns) + gate + `COVERAGE.md`;
    ✅ workspace (`mm2_core`/`mm2_bevy`/`mm2_web`) + platform traits; ✅ **byte-exact RNG** (golden
    vector from the shipped bytes); ✅ **all data-file decoders** — WRD, 1PLMAPS, COLLIS, PCX,
    COURS, NVRFILE, CONRECS, MUS/SFX, SSLOGO.FMV, ZLO video, CONTROL.BIN (SHR excluded: installer
    out of scope); 50 unit tests + 11 real-file cross-checks vs `mm2_formats.py` (51 WRD, 45 dir,
    3 COLLIS, 149 PCX, 3 courses, 11 MUSIC/21 songs/457 samples, 136 SSLOGO pics, CONTROL.BIN);
    ✅ npm+vite+wasm pipeline (dev + prod). ⏳ only remaining A item: wire the DOSBox differential
    harness to a **dedicated** MM2 session (design in `tools/README.md`; needs its own emulator).
- **Phase B — core sim: TRANSLATED (offline-verified; live tick-oracle pending).** ✅ sim skeleton: the race frame-loop/tick model (`run_frame` with the
  frame-rate-independent catch-up, `RaceClock`, the `RaceStep` trait, race-start RNG reseed); the
  definitional angle/speed units; the editor-course → car-handling derivation (`car_setup`). ⏳ the
  bulk — `update_car_motion` (`0x16210`) and the per-car move/surface/track/lap/respawn/CPU steps —
  is a decomp-driven workstream that needs (a) Ghidra decompilation per function and (b) a dedicated
  MM2 DOSBox session for runtime-initialised tables (e.g. `speed_dither_table`, zero in the static
  image) and tick-for-tick verification against `CarPhysicsTest` / `cpu_live` / `TrackCodeTest`.
- **Phase B (detail) — Headless core sim.** ✅ **Physics** ported as `wip`
  (`sim/physics.rs`, 23 tests): `update_car_motion` 0x16210 (force integration, slide-angle, dither,
  position step over `PIXEL_STEP_QUARTER`), `move_car`/`move_car_pixels` 0x16b38/0x16b60, trig helpers.
  All documented invariants (accel/coast/brake deltas, wall quarter-cost, 60-floor, 8-tick dither sum,
  top-speed clamp) asserted; two runtime-filled tables (`speed_dither_table` 0x75290, fine trig) are
  reconstructed from the spec and flagged `TODO(oracle)`. ⏳ CPU drivers (`cpu-drivers.md`+`cpu_live`,
  in progress), tracks & moving objects (`tracks.md`+`TrackCodeTest`), race loop/rounds/restarts
  (`game-flow.md`). Exit: a full race runs in `mm2_core` and matches the original **tick-for-tick** on
  scripted input (live re-verification batched for when the DOSBox oracle is free).
- **Phase C — Rendering: TRANSLATED (rasterizer 0-pixel-diff; sprite/HUD/menu draws offline-verified).** ✅ The race-frame **rasterizer** is ported
  (`render/raster.rs`) and verified **0-pixel-diff** against the `redraw_frame.py` reference across
  4 scenarios (depth/nodepth/nosprites/half); ✅ the host indexed→RGBA (6-bit DAC)→`<canvas>` path
  builds through wasm+vite. This whole track needs no emulator (the Python reference was already
  validated against the real game). ⏳ remaining: sprite-list/camera management from live state, HUD,
  menu drawing. Exit: a race is watchable in the browser.
- **Phase D — Sound. Engine DONE.** ✅ The device-independent mixer, tracker/song player and dispatch
  are ported from the byte-exact `recreated/*.cpp` into `sound/{mixer,song,dispatch,tables}.rs`
  (the two asm inner loops `0x43de8`/`0x43ec9` disassembled from the binary; the one unavoidable float
  — the `pow` volume curve — baked as Q16 constants to stay deterministic). 12 tests cover the MUS
  effects the game uses + the mixer math; SPL2 cross-checked against the fileio decoder. HW drivers
  stay REPLACE. ⏳ remaining: wire `fill_i16` to a Web Audio sink (host, Phase F). No emulator needed —
  the C++ was the reference.
- **Phase E — Menus, modes, editor: TRANSLATED (offline-verified).** Menus + menu-drawing, all game modes/league/party/stats/ghosts, the course editor + run-loops, saved-data formats, and copy-protection are ported with offline tests; IndexedDB wiring + live nav verification are host/oracle steps.
- **Phase E (original scope).** Menus + menu-drawing, all game modes/league/party/stats/ghosts
  (`menus.md`), course editor (`editor.md`), saved data via IndexedDB. Copy-protection ported or
  stubbed with its documented "never reached" note. Exit: full front-end navigable; modes parity-
  checked where an oracle exists.
- **Phase F — Platform polish.** Input remapping (keyboard + Gamepad API; DOS joystick replaced),
  settings, CD music (HTML5 audio), FMV/ZLO video playback, screen-size/speech options, production
  vite build. Exit: full-game soak diff vs original over long scripted sessions; ledger 100%.

## 7. Coverage enforcement

`tools/check_ledger.*`: parses `ledger.csv`, asserts (a) every `game_symbols.csv` function present,
(b) every PORT row resolves to a real Rust symbol via `#[mm2_fn("48de0")]`-style attributes or a name
map, and has a non-skipped parity test, (c) REPLACE/OMIT rows carry a reason. Wired into CI. A
`webport/COVERAGE.md` is regenerated like `docs/coverage.md`, showing per-subsystem % and the
remaining list — so "no missed functions" is a dashboard, not a hope.

## 8. Decisions (LOCKED) & residual risks

Locked:
1. **Fidelity** — deterministic 1:1 behavioural parity. Governs the whole oracle machinery.
2. **Rendering** — software rasterizer → Bevy texture (pixel-exact, parity-checkable).
3. **Audio** — reproduce the mixer/tracker engine to PCM (follows from 1:1 parity).
4. **Assets** — bring-your-own: user supplies original files at runtime, decoded in-browser, nothing
   pre-extracted or bundled.
5. **v1 scope** — full game to parity before a playable build is exposed (no early vertical slice).

Residual risks:
- Non-determinism traps: any accidental float, HashMap iteration order, or wall-clock timing in the
  sim would break parity — forbidden in `mm2_core` by lint/review.
- The DOSBox/Ghidra oracles need the emulator + Watcom image (already set up here); the nightly diff
  job depends on them staying available.
- "Full game before playable" means a long stretch with no shipped artifact; mitigated by the
  end-of-Phase-C internal browser checkpoint and continuous parity dashboards.

## 9. Immediate next actions (Phase A kickoff, after decisions locked)

1. Generate `webport/ledger.csv` from `docs/game_symbols.csv` with initial dispositions + subsystem.
2. Scaffold the cargo workspace, `mm2_core` traits, and the Bevy+wasm+vite boot shell.
3. Port RNG + fixed-point primitives and wire the DOSBox diff-harness; prove the loop on one function.
4. Port all `file-formats` decoders and green them against `mm2_formats.py`.

## Session note (2026-12-25): playable host — interaction + audio + the racing gap

Closed this session (all offline-verified, deployed to the LAN play-test server):
- Menu/editor **font** renders (load_menu_font 0x1e41e; rect table @0x61338).
- Menu **navigation**: mapped MENU_SELECT (0x80) to Enter/Space in both shells (was unmapped → "can't click").
- **Title music**: HostApp::play_music (sample bank → mixer, name-resolve, voice-bind) + triggers on first menu frame (MUSIC/TITLE.MUS). play_song now binds voices + start()s (was silent).
- **Web 70 Hz pacing** fix (time accumulator) — was stepping once/RAF → choppy audio + ~14% slow. Native was already correct (FixedUpdate 70 Hz). (Later measured: the game runs at 59.713 Hz, not 70; core, web and native now use that.)

RACING GAP (next, biggest remaining visible feature — a mini-phase):
- Races only build from a CUSTOM editor course (COURS001.DAT); picking 1-4 Player gracefully bounces to the menu.
- Built-in tracks (51 MAPS/*.WRD) load via load_track (0x105fa) → load_track_graphics/map/race_sprites/collision, each keyed by track_number.
- Needs: (1) extract the track table (track_number → WRD/COLLIS/graphics/sprite files + metadata) from the binary via STATIC Ghidra (not the live oracle — ruled out); (2) a built-in WRD→course build path alongside course_to_editor; (3) the track-select menu UI + human/CPU split.
- WRD/direction/COLLIS decoders + sim track/surface code are already ported & tested; this is host wiring + a data-table extraction.

### Racing mini-phase progress
- BRICK 1 DONE: track_table.rs (54 tracks, 6 tables @ 0x7bc7a/0x78d84/0x7c0c8/0x7ba6a/0x75b08/0x75b44, disk-verified) + builtin_track.rs (BuiltinTrack: WRD+COLLIS → CollisionMap adapter + loader by track_number). 1049 tests green.
- BRICK 2 NEXT (the race-flow integration, touches the live race path):
  1. build_builtin_track: fill RaceState map dims (from WRD) + start positions (StartGrid 2x2 car grid) — parallel to build_course_track.
  2. HostSeams: carry a BuiltinTrack; implement wall_at (wall_probe over CollisionMap), surface_effects (get_surface_type), track_position, direction_at (DirectionMap, for CPU).
  3. race.rs build(): load built-in track by track_number instead of the custom COURS file.
  4. Renderer: draw background from WRD.picture-layer tile numbers + GRFS block PCX (RenderState).
  5. Track-select menu + human/CPU split (num_players already derived from mode).
- Deferred per-track tables the worker found but did not extract (for later fidelity): vehicle/physics params @0x78aae, camera-start @0x75d24, misc byte attrs @0x75a90/0x75a18/0x75964/0x759a0/0x75a54/0x75e14/0x75acc, @0x75e50 word-list.
