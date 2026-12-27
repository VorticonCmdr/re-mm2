# Micro Machines 2 — web port

A byte-faithful web port of MM2 (DOS, 1995), driven by the reverse-engineering in `../docs`
and the byte-exact sources in `../docs/tools/compiler/recreated`. Goal: **deterministic 1:1
behavioural parity**, with every one of the game's 1,192 known functions accounted for. The list is in
[`COVERAGE.md`](COVERAGE.md); [`PLAN.md`](PLAN.md) is the plan from the start of the project.

## Layout

```
crates/mm2_core   pure, deterministic Rust: the whole game + sound engine (no I/O).
crates/mm2_bevy   native host shell (Bevy window/loop/present/audio/input).
crates/mm2_web    wasm-bindgen boundary for the browser.
web/              vite + TypeScript shell (loads the wasm, canvas, input, assets).
tools/            ledger generator + coverage gate + parity-harness docs.
ledger.csv        every function → disposition (PORT/REPLACE/OMIT), subsystem, status, test.
assets/           empty: original game data is bring-your-own (never committed).
```

## Architecture (locked decisions, see PLAN.md §8)

- **Deterministic 1:1 parity**, proven by differential tests against the original.
- **`mm2_core` is the entire game**; platform access only via the `platform` traits. No
  floating point / wall-clock / unordered iteration in the sim (so it stays tick-exact).
- **Software rasterizer → indexed framebuffer → GPU texture** (pixel-exact, not a GPU rework).
- **Bring-your-own files**, decoded in-browser at runtime; nothing pre-extracted or bundled.

## Asset viewer

Run `cd web && npm install && npm run viewer` to browse the original art, sprites,
tracks, editor courses, sound banks, CD audio, videos and game data. Local development
reads `../game/` when available. The [viewer guide](web/VIEWER.md) covers the folder
picker, supported disc layout, controls and tests.

## Track editor

Run `cd web && npm install && npm run editor` or select **Edit track** in the viewer.
Edit WRD maps, CPU directions and Construction Kit courses. An unchanged export
is byte-identical to the input. See the [editor guide](web/EDITOR.md) for file
selection, drawing tools, validation and round-trip tests.

## Build & test

```sh
# deterministic core (fast, no graphics stack)
cargo test -p mm2_core

# cross-check file decoders against your real files
MM2_GAME_DIR=/path/to/MM2 cargo test -p mm2_core --test real_files -- --nocapture

# coverage gate + dashboard
python3 -I tools/check_ledger.py --write

# web shell (builds wasm, then vite)
cd web && npm install && npm run build      # or: npm run dev
```

## The game page

- `npm run dev` and `npm run preview` serve the files in `../game/` (or the folder in `MM2_GAME_DIR`) to the page, which
  then loads the game by itself. The CD image is read in parts while it plays. Everybody who can open the page can load
  these files, so keep such a server in your own network. A host name other than `localhost`, `*.local` or an IP address
  must be in `server.allowedHosts` / `preview.allowedHosts`. The build never contains game files.
- Without them the page asks for the game folder or a `.zip`, also by drag and drop, and keeps it in the browser (IndexedDB).
- `src/main.ts` is the page (start, pause, settings, help, touch buttons), `src/session.ts` runs the game,
  `src/input.ts` has keyboard, gamepads, touch and mouse, `src/files.ts` finds the game files.
- "Skip intro" runs the core through the intro without showing it; the original has no key for that.
- In a race the arrow keys also accelerate and brake. They stand for joystick 1.

## Status

The whole game runs, in the browser and as a native program: intro, menus, all game modes, results, saved
data, demo, bonus races, construction kit, sound and CD music.

Compared with the original program. "Emulator" means that the original's own machine code ran next to the port
with the same keys (`tools/parity/rounds`); "DOSBox" means recordings of the running game.

| What | Where | Result |
|---|---|---|
| 401 races: all tracks in all modes (1 to 4 players, teams, head-to-head, early win, time trial, ghost) | emulator | every value, sprite, sound request and engine pitch of every tick the same |
| 144 races on own courses: 3 courses in 4 weathers, 2 to 4 players, time trial, ghost | emulator | the same |
| 40 bonus races, won and lost | emulator | the same |
| 49 tracks, 334 values per tick | DOSBox | all values the same |
| Tracks 7, 15, 34, 55 and 57, the same way | DOSBox | 291 to 333 of the 334 values the same, see below |
| A won and a lost race, to the end | DOSBox | all 362 values the same |
| Pictures of the bonus races 55 to 59 | DOSBox | all compared pictures the same |
| Menus, results, videos, demo: 58 scripts of key presses | emulator | every frame the same |

The five tracks that differ in DOSBox are the same in the emulator:

- 15 and 34 have no direction map, so the computer's cars steer by whatever is in low memory; the game never lets the
  computer drive there. Track 34 is the same when the port is given the recorded memory; for 15 this was not shown.
- 55 and 57 are bonus tracks, recorded here in the loop of a normal race, which the game never does.
- 7: one sound flag in one tick, read while the sound interrupt was changing it.

Differences that stay:

- Your own courses are sorted by number, not in the order of the DOS folder, which a browser does not know.
- The joystick calibration shows its texts only; gamepads work without it. The screen size menu always shows
  60 frames per second. Start-up warnings about memory and `config.sys` are left out.

Not checked:

- Real gamepads and phones, full screen, the sound as heard, and browsers other than Chrome. In Chrome a script plays from the intro into a
  race (`web/scripts/chrome.mjs`).
- Menu scripts that enter the construction kit cannot be followed in the emulator. The kit was compared by screen:
  91 of 105 are the same, the others differ in the step of an animation and the mouse pointer.
