# Micro Machines 2: Turbo Tournament (DOS), how it works

A description of the DOS version as it is, bugs included, found by reverse engineering. No fixes or patches. The installer was left out on purpose.

**In short:** a 32-bit DOS/4GW program, linked with the Watcom C/C++32 10.0a libraries. About 83% of the game's code range is probably hand-written assembly,
the rest is C and C++. The game code is at `0x10010`-`0x4b945`, the Watcom runtime at `0x4b946`-`0x543be`, and `main_` at `0x30c24`.

## Where to start

- **How the game behaves:** [menus.md](menus.md), [physics.md](physics.md), [tracks.md](tracks.md), [cpu-drivers.md](cpu-drivers.md)
- **The code:** [game-flow.md](game-flow.md), then the topic you need. The names are in Ghidra and in [game_symbols.csv](game_symbols.csv)
- **The files:** [file-formats.md](file-formats.md)

## Contents

| The game | |
|---|---|
| [game-flow.md](game-flow.md) | Start-up, game modes, the race loop, rounds and restarts, random numbers |
| [menus.md](menus.md) | Menus, rules and points of every mode, league, ghosts, controls |
| [physics.md](physics.md) | Car movement, surfaces, collisions, vehicle values |
| [tracks.md](tracks.md) | All 60 track numbers with their names, moving objects and special rules, unfinished features |
| [cpu-drivers.md](cpu-drivers.md) | How the computer drives, early win, its values for every race |
| [editor.md](editor.md) | The construction kit: every screen, the road check |
| [graphics.md](graphics.md) | How a race picture is drawn: background, sprites, depth, shadows, camera |
| [menu-drawing.md](menu-drawing.md) | How the menus are drawn: pages, layers, sprites, fonts, fades |
| [sound.md](sound.md) | Sound cards, mixing, effects, speech, songs, CD music |
| [copy-protection.md](copy-protection.md) | The code card screen: how it works and why it never appears |
| [file-formats.md](file-formats.md) | Every data file: maps, courses, saved data, music, videos |

| The program | |
|---|---|
| [toolchain.md](toolchain.md) | Compiler, version, options and assembler, with the evidence |
| [executable.md](executable.md) | Layout of `_MM2_.EXE`, address conversion, runtime library map |
| [calling-conventions.md](calling-conventions.md) | C and assembly regions, `__watcall`, function parameters |
| [ghidra.md](ghidra.md) | The Ghidra program, how to rebuild it, all scripts |
| [coverage.md](coverage.md) | What is documented and how it was checked |
| [game_symbols.csv](game_symbols.csv) | 1,387 names we gave to game code and data, with evidence |
| [watcom_symbols.csv](watcom_symbols.csv) | All 293 identified Watcom symbols, with address, module and evidence |
| [tools/](tools/) | Scripts that produced and checked the results |

## Bugs of the game

| Area | Where |
|---|---|
| The last car can win a round | [game-flow.md](game-flow.md#rounds-and-restarts) |
| Rounds that do not end, cars launched or put back wrongly on the pinball and pool tracks | [tracks.md](tracks.md#bugs-in-the-original-game) |
| Speed jump after a collision | [physics.md](physics.md#hitting-another-car) |
| Computer cars do not brake for left turns, or when too fast | [cpu-drivers.md](cpu-drivers.md#bugs) |
| Lost lap records, points, driver selection, ghosts | [menus.md](menus.md#bugs) |
| Lost work in the course editor | [editor.md](editor.md#bugs) |
| Freezes with CD music, silent sound cards, wrong skid sounds | [sound.md](sound.md#bugs-in-the-original) |
| Camera at the right edge, shadows over cars | [graphics.md](graphics.md#bugs-and-oddities) |
| Menu drawing | [menu-drawing.md](menu-drawing.md#bugs-and-oddities) |
| Overlapping records, bad direction tiles | [file-formats.md](file-formats.md#bugs-and-left-overs) |

## How to read these files

- **Marks.** ✓ and ★ mean "checked by running it"; the start of each file says how. Unmarked statements come from reading the code.
- **Addresses** are those of the Ghidra program and of the EXE's own header. For file offsets see [executable.md](executable.md).
- **Names** of functions and variables are ours, not the developers'.
- **Tracks** are called by their map file. The names shown in the game are in [tracks.md](tracks.md#all-track-numbers).

## Files analysed (SHA-256)

- `game/MM2/_MM2_.EXE`: `882fc1d1bf562dcb6c62a9bcbda260139b9d0ed205794e6ce3aec9fb5ab1b4f5`
- `private/WATCOM_C10A.ISO`: `f51ed9358e7eaf6a0d292268bbbc15832530489dd8239a98f6938c244f1736fc`
