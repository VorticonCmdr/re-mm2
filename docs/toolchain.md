# Toolchain

| Item | Finding | Confidence |
|---|---|---|
| Compiler family | Watcom C/C++32 | Certain (runtime copyright string, 1988-1994) |
| Version | 10.0a | Very likely: its libraries **and** its compiler reproduce the game's code |
| Options, game's own C code | `wcc386 -4r -s -d2 -oe` (or `-5r`) | see [Compiler options](#compiler-options) |
| Options, CD and sound libraries | **C++ compiler**: `wpp386 -4r -s -oilt -oo` | see [Compiler options](#compiler-options) |
| Language | Mostly assembly by code size (probable), plus C (the game's own part) and C++ (CD and sound libraries) | See below |
| Assembler | Not Watcom's; probably Borland Turbo Assembler | see [The assembler](#the-assembler) |
| DOS extender | DOS/4GW, as shipped with Watcom 10.0a | Certain |
| Calling convention | Register-based (`-4r`, see below) | Certain |
| Floating point | 387 maths library plus emulator, fits `-fpi` | Likely |
| Sound library | "Protected Mode PC Music/FX System", Karl Morton, 1994-95 | Certain (strings) |

## Evidence for 10.0a

- `DOS4GW.EXE` is byte-for-byte identical to `WATCOM/BIN/DOS4GW.EXE` on the 10.0a ISO.
- The runtime code in the game matches the 10.0a `CLIB3R.LIB`, `MATH387R.LIB` and `EMU387.LIB`.
  Bytes that the linker fills in were ignored when matching, then solved separately. They gave
  consistent addresses for every symbol: **0 conflicts**.
- No library module that the matched code refers to was found to differ.

- The 10.0a compiler itself produces the game's C code again, byte by byte, see [Compiler options](#compiler-options).

**Limit:** 10.0 and 10.0b were not available to compare. If their libraries and compilers give the same code, this
evidence cannot tell them apart.

## Evidence for the language

Two large regions, about 83% of the game's code range, are not normal compiler output and are
probably assembly. See [calling-conventions.md](calling-conventions.md) for the evidence and its limits.
The rest is compiled code, from two different compilers of the same package:

- The game's own part (`0x2f660`-`0x30e6f`) is **C**, `wcc386`.
- The CD and sound libraries (`0x42e60`-`0x4b945`) went through the **C++** compiler, `wpp386`.

**How the C++ compiler shows.** Both compilers give the same code for most functions, but they place blocks differently in some loops and
`switch` statements. Plainly written sources for three functions show it:

| Function | Source | `wpp386` | `wcc386` |
|---|---|---|---|
| `0x48de0` `sound_find_sample` | `for` loop with `return` inside | identical | 37 of 64 bytes differ |
| `0x47d60` `sound_set_period` | `switch` with 4 cases | identical | 10 of 81 bytes differ |
| `0x48c10` | `switch` with 3 cases | identical | 14 of 48 bytes differ |

For the first two, 24 option sets were tried with `wcc386`; none gave the game's code. With `wpp386` all 319 library functions could be rebuilt.

The sources need nothing beyond C: no class, no C++ runtime (`PLIB3R.LIB` matches nowhere). They may have been plain C style code in `.CPP` files.

## Compiler options

Found by experiment: all compiled functions of the game were written again and compiled with the 10.0a disc's compilers. **All 354 come out
identical**, see [tools/compiler/recreated/README.md](tools/compiler/recreated/README.md). The sources were then compiled again with other options.

An earlier test with 36 functions gave the C compiler for the libraries. That was wrong, and the test could not show it: its 23 library functions
give the same score with both compilers.

| Part | Address | Options | Identical |
|---|---|---|---|
| Game's own C code (sound sets, songs, CD wrappers, `main_`) | `0x2f660`-`0x30e6f` | C, `-4r -s -d2 -oe` | 35 of 35 |
| CD library, sound library | `0x42e60`-`0x4b945` | C++, `-4r -s -oilt -oo` | 319 of 319 |

The 319 library functions with one thing changed:

| Change | Identical |
|---|---|
| none | 319 |
| `-j`, `-om`, `-d1` or `-zp4` added | 319 |
| `-oa` added | 272 |
| without `-oi` | 258 |
| without `-ol` | 253 |
| without `-oo` | 251 |
| `-oe` added | 245 |
| without `-ot` | 184 |
| `-or` added | 126 |
| `-5r` / `-3r` | 115 / 51 |
| `-zu` for `-oo` | 224 of 229; 6 of the 25 source files do not compile |
| C compiler, same source text | 207 of 238; 5 of the 25 source files do not compile |

| Option | Meaning | How sure |
|---|---|---|
| C or C++ | `wcc386` for the game's part, `wpp386` for the libraries | certain for the game's part: `wpp386` never gave the same code for the inlined functions. Certain for the libraries: `wpp386` gives all 319 functions |
| `-4r` | 486 code, arguments in registers | certain for the libraries (`-5r` fills gaps differently, `-3r` gives other code). In the game's part `-5r` gives the same bytes |
| `-s` | no stack checks | certain |
| `-d2` | full debug information, which also turns optimisation off | certain, only the game's part. `-d3` gives the same bytes; `-od` does not. No debug information is left in the EXE |
| `-oe` | small functions are inlined | certain for the game's part. The size limit is above 10; the default fits |
| `-ot` `-ol` `-oi` | optimise for speed, optimise loops, inline library functions | certain for the libraries |
| `-oo` | gives an `EBP` frame to exactly the functions with local variables on the stack | certain that it fits. `-zu` has a similar effect, but loses functions and does not accept the plain source in 6 files |
| no `-ox`, no `-or` | no reordering of instructions | certain for the libraries |
| no `-oa`, no `-oe` | in the libraries | certain |
| no `-fpc` | floating point is done with 387 instructions | certain. `-fpi` (the default) fits the linked emulator |

So the game's own C code was shipped as an unoptimised debug build, while the libraries were optimised.

**Cannot be told from the program**, because they change nothing in the code compared: `-j`, `-d1`, `-ol+`, `-om`, `-ou`, `-oz`, `-zp`, `-fpi87`, `-fp3`, `-fp5`, warning levels, and in the game's
part most other `-o` letters next to `-d2`. The assembly part has no compiler options.

To repeat it: [tools/match.py](tools/match.py) with the sources in `tools/compiler/recreated/`. It picks compiler and options from the file name (`.c` or
`.cpp`) and also checks the addresses the linker filled in: a name must always stand for the same address. The older
[tools/compiler_check.py](tools/compiler_check.py) repeats the first test, with the C compiler only. The names in these sources are ours.

## The assembler

- **Filler after jumps.** 513 forward conditional jumps in the assembly regions are 2 bytes long and followed by exactly four `NOP`s: room was kept for the 6-byte form, and the
  short one turned out to be enough. No jump in the compiled parts or the Watcom runtime looks like this. As far as we know, this is what Borland's Turbo Assembler does with
  its `JUMPS` setting. We had no copy to try, so this is **probable, not proven**.
- **Not Watcom's `WASM`** from the 10.0a disc: certain. In a test it left no `NOP`s, and it stores instructions between two registers the other way round
  (`xor eax,eax` = `31 C0`). All 2,247 such instructions we looked at in the game's assembly use the other form (`33 C0`).

## Other programs

- `MAPS/WORDYMAP.EXE`: leftover developer tool, "WordyMap v0.1, 10/11/94, (c) Jon Menzies". Same
  Watcom runtime strings; not matched against the libraries.
- `INSTALL.EXE`: 16-bit, Microsoft C runtime (1990), PKWARE Data Compression Library.
