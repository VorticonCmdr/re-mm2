# Ghidra program

- **Project:** `ghidra/mm2`, program `/_MM2_flat.bin`.
- **Backup:** `ghidra/_MM2_flat.gzf`, the state right after labelling (2026-12-24), before
  the calling conventions. It can be imported into
  any Ghidra project.
- **Language:** `x86:LE:32:default`, compiler spec `windows`, image base `0x10000`.
- **State:** symbols applied, auto-analysis run, `__watcall` applied to C functions. 1,393 functions, 1,340 of them with a name.
  An automatic rebuild found fewer (1,335 before the game names were applied); the difference was not looked into.

Stock Ghidra has no LE loader, so the program is a flat image with relocations already applied,
not the original EXE.

## Naming

- Names are the original linker names. Watcom adds `_` **after** register-call functions
  (`fopen_`) and **before** variables (`_errno`).
- Every function in the runtime range has the tag `WATCOM_LIB`; named ones also have a comment with
  library and module. Filter that tag out to see game code only.
- Functions still called `FUN_...` there are internal helpers with no public name in the library.
- Game functions named by us have the tag `MM2_NAMED` and plain names without `_`. These are our
  names, with confidence levels: see [game-flow.md](game-flow.md).

## Calling conventions

The C functions use a custom `__watcall` convention, stored in the program. The assembly functions are
unchanged, so their parameters are often missing or wrong. See
[calling-conventions.md](calling-conventions.md).

## Rebuild

Needs Python 3 and `bsdtar`. Run from the project root:

```sh
W=$(mktemp -d)
bsdtar -xf private/WATCOM_C10A.ISO -C "$W" WATCOM/LIB386
L="$W/WATCOM/LIB386"
python3 -I docs/tools/le_flatten.py game/MM2/_MM2_.EXE "$W/_MM2_flat.bin"
python3 -I docs/tools/match_libs.py game/MM2/_MM2_.EXE "$W/syms.json" \
    "$L/DOS/CLIB3R.LIB" "$L/MATH387R.LIB" "$L/DOS/EMU387.LIB" "$L/PLIB3R.LIB"
python3 -I docs/tools/make_symbol_csv.py "$W/syms.json" docs/watcom_symbols.csv \
    0x4c1b0,__init_387_emulator,386inite,EMU387.LIB \
    0x4c1b5,__fini_387_emulator,386inite,EMU387.LIB
```

The last two symbols are given by hand: they are bare jumps, too short to match, identified by
their targets.

Then in Ghidra:

1. Import `_MM2_flat.bin` as a raw binary (`x86:LE:32:default`, `windows`) and skip analysis.
2. Run `docs/tools/ApplyWatcomSymbols.java` with the full path of the CSV as its argument. It sets
   the base address and memory blocks, and only runs on a program named `_MM2_flat.bin`.
3. Run auto-analysis.
4. Run the script again to tag the unnamed runtime helpers.
5. Run `docs/tools/WatcomParams.java` as described in [calling-conventions.md](calling-conventions.md).
6. Run `docs/tools/ApplyGameSymbols.java` with the full path of `docs/game_symbols.csv`. Add `check`
   to see problems without changing anything.

## Scripts

| Script | Purpose |
|---|---|
| `le_flatten.py` | LE file to flat, relocated image |
| `match_libs.py` | Matches Watcom library modules and resolves symbols |
| `make_symbol_csv.py` | Writes the symbol table |
| `ApplyWatcomSymbols.java` | Sets up the program and applies the table |
| `WatcomParams.java` | Finds parameters and applies `__watcall` |
| `ApplyGameSymbols.java` | Names game functions and variables, repairs `timer_isr` and the track code |
| `CarPhysicsTest.java` | Runs the game's car code in the emulator and checks [physics.md](physics.md) |
| `TrackCodeTest.java` | The same for the track code and [tracks.md](tracks.md) |
| `CpuDriverTest.java` | The same for the CPU drivers and [cpu-drivers.md](cpu-drivers.md) |

These are not for Ghidra:

| Script | Purpose |
|---|---|
| `dosbox_race.py` | Starts races in the real game under DOSBox and records the cars |
| `live_checks.py` | Checks camera, left-behind rule, restarts, random numbers and bonus race there |
| `cpu_live.py` | Compares 900 decisions of the CPU drivers with [cpu-drivers.md](cpu-drivers.md) |
| `redraw_frame.py` | Redraws a race picture from the data files, see [graphics.md](graphics.md) |
| `mm2_formats.py` | Reads and checks the data files, see [file-formats.md](file-formats.md) |
| `unpack_shr.py` | Unpacks the archives on the CD |
| `compiler_check.py`, `compiler/` | Compiles C functions with Watcom 10.0a and compares them, see [toolchain.md](toolchain.md#compiler-options) |
| `match.py`, `compiler/recreated/` | Compiles the rebuilt C and C++ functions and compares them with the game, linker addresses included |

`watcall.xml` and `watcall_varargs.xml` are the convention definitions.
