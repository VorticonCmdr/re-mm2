# Port tooling

## Coverage ledger — the "no missed functions" gate

- `gen_ledger.py` — (re)seeds `../ledger.csv` from `../../docs/game_symbols.csv`. Every one
  of the 1,186 game+library functions gets a `disposition` (PORT / REPLACE / OMIT) and a
  `subsystem`. Re-running preserves hand edits; `--force` reseeds from scratch.
- `check_ledger.py` — CI gate. Fails if any function is missing, any disposition is
  invalid, any REPLACE/OMIT lacks a reason, or any `status=done` row lacks `rust_path`
  (and, for PORT, a `parity_test`). `--write` regenerates `../COVERAGE.md`.

```sh
python3 -I webport/tools/gen_ledger.py
python3 -I webport/tools/check_ledger.py --write
```

A ported function is tied to its ledger row by a `// mm2_fn 0x<addr>` marker in the Rust
source and by the `rust_path` column.

## Parity oracles

Parity is proven three ways (see `../PLAN.md` §5):

1. **Source-level (runs in CI, no emulator).** The byte-exact `docs/tools/compiler/recreated/`
   sources and the Python oracles are the reference:
   - file formats → `docs/tools/mm2_formats.py`. The Rust decoders are cross-checked against
     every real file by `cargo test -p mm2_core --test real_files` with `MM2_GAME_DIR` set.
   - graphics → `docs/tools/redraw_frame.py` (per-pixel).
2. **Whole-sim trace parity.** Run the original headless in DOSBox and `mm2_core` natively on
   the same scripted input; diff per tick (car state, RNG, scores, framebuffer CRC).
   Deterministic seed (`Rng::RACE_SEED`) makes this exact.
3. **Function-level differential testing against the original in DOSBox** (below).

### Whole-sim trace-parity harness (BUILT — port side)

`mm2_core::trace` is the port half of oracle #2, ready to use:

- `TickTrace::snapshot(&race, tick)` captures one logic tick of deterministic state (RNG at
  `0x806c4`, the per-car `car_*` fields, race-globals, clock). `to_row`/`from_row` are a lossless
  tab-separated interchange format; `TickTrace::header()` names the columns.
- `trace::run_trace(&mut race, &mut seams, &mut clock, inputs)` drives the sim **one logic tick per
  input** (`run_frame_with(.., ticks_elapsed = 1)`) and returns the `Vec<TickTrace>`. Use the
  host's track-backed `Seams` for a real parity run; a flat stub suffices for the determinism
  tests. Do **not** snapshot per host *frame* (`HostApp::step_frame` runs a variable number of
  catch-up logic ticks per frame) — parity is per logic tick.
- `trace::diff(port, original)` returns the first `(tick, field, port, original)` disagreement, or
  `None` for exact parity.
- `trace::MEMORY_MAP` is the capture spec: for each field, the flat-image address of car 0's slot,
  the per-car `stride`, and the `width`. The DOSBox side reads `addr + car*stride` each tick.

Tested offline (no game files): determinism across runs, lossless row round-trip, first-divergence
detection, malformed-row rejection. Validated on a real track (track 0) end-to-end via the render
harness, which writes a 200-tick port trace and re-parses it losslessly (RNG column reads `450319`
= the race seed `45 03 19`).

**To run the live parity pass once a dedicated MM2 DOSBox is available:**

1. Boot `_MM2_.EXE` in a dedicated session; anchor the Ghidra↔live map (below).
2. Reseed the race deterministically (the game writes `0x806c4 = 0xE7190345` at every race start)
   and script the same per-tick controller inputs the port run uses.
3. Each logic tick (single-step the original's `update_race` `0x13ff2`, or break at its return),
   read every `trace::MEMORY_MAP` entry and emit a `TickTrace` row in the same format.
4. Load both row files and call `trace::diff`. The first divergence names the exact tick and field
   — which maps straight back to the responsible ported function via the ledger.

### DOSBox differential harness (design)

The original runs in a DOSBox build with the debugger API (the `mcp__dosbox__*` tools, or its
HTTP bridge directly for CI). Procedure for one function:

1. Boot `_MM2_.EXE` in a **dedicated** MM2 DOSBox session (do not reuse another project's
   session). Pause at a known point.
2. Anchor the Ghidra↔live map (`debug_map_auto` / `debug_map_set_base`) so static addresses
   from `docs/` translate to live `cs:eip`. The docs' addresses are the Ghidra flat-image
   addresses (image base `0x10000`).
3. For a pure function, use `debug_call` (kind `near32`) with register/memory overrides per
   fuzzed input case (up to 64/call); read back registers and any memory `ranges`. Compare to
   the Rust port run on the identical inputs.
4. A case whose `unrestored` list is non-empty is not trustworthy — treat as "needs a fuller
   environment", don't force it.

Example already validated **statically**: `random` (`0x19dc2`) was disassembled straight from
the shipped flat image; the golden vector in `mm2_core::rng` is what those exact bytes compute
from the race seed `0xE7190345`. The DOSBox path is the belt-and-suspenders live cross-check
and the primary oracle for functions that are awkward to reason about from disassembly.

> This harness needs its own MM2 bridge. It is intentionally not wired to whatever DOSBox
> session happens to be running, to avoid disturbing other work.
