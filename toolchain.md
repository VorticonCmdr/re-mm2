# Toolchain

| Item | Finding | Confidence |
|---|---|---|
| Compiler family | Watcom C/C++32 | Certain (runtime copyright string, 1988-1994) |
| Version | 10.0a | Very likely: its libraries **and** its compiler reproduce the game's code |
| Options, game's own C code | `wcc386 -4r -s -d2 -oe` (or `-5r`) | see [Compiler options](#compiler-options) |
| Options, CD and sound libraries | `wcc386 -4r -s -oilt -zu` | see [Compiler options](#compiler-options) |
| Language | Mostly assembly by code size (probable), plus C (likely) | See below |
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
The rest looks like compiled C.

Nothing matched the C++ runtime (`PLIB3R.LIB`). C++ code that never needs that library would look
the same, so this is not proof.

## Compiler options

Found by experiment: 36 C functions of the game were written again in C, compiled with the `WCC386.EXE` of the 10.0a disc under many option sets, and
compared with the game byte by byte. Bytes the linker fills in were ignored. **30 functions come out identical**, most of them including the filler
bytes behind them. The other 6 were not rebuilt exactly; none of them was used as evidence.

| Part | Address | Options | Identical |
|---|---|---|---|
| Game's own C code (sound sets, songs, CD wrappers, `main_`) | `0x2f660`-`0x30e6f` | `-4r -s -d2 -oe` | 13 of 13 |
| CD library, sound library | `0x42e60`-`0x4b945` | `-4r -s -oilt -zu` | 17 of 23 |

| Option | Meaning | How sure |
|---|---|---|
| C, not C++ | `wcc386`, not `wpp386` | certain for the game's part: `wpp386` never gave the same code for the inlined functions |
| `-4r` | 486 code, arguments in registers | certain for the libraries (`-5r` fills gaps differently, `-3r` gives other code). In the game's part `-5r` gives the same bytes |
| `-s` | no stack checks | certain |
| `-d2` | full debug information, which also turns optimisation off | certain, only the game's part. `-d3` gives the same bytes; `-od` does not. No debug information is left in the EXE |
| `-oe` | small functions are inlined | certain for the game's part. The size limit is above 10; the default fits |
| `-ot` `-ol` `-oi` | optimise for speed, optimise loops, inline library functions | certain for the libraries |
| `-zu` | the stack may lie outside the data segment | likely. It explains why exactly the functions with local variables have an `EBP` frame. `-oo` has the same effect on all code found here, but `-zu` fits a library that runs inside interrupts |
| no `-ox`, no `-or` | no reordering of instructions | certain for the libraries |
| no `-oa`, no `-oe` | in the libraries | likely, each rests on one function |
| no `-fpc` | floating point is done with 387 instructions | certain. `-fpi` (the default) fits the linked emulator |

So the game's own C code was shipped as an unoptimised debug build, while the libraries were optimised.

**Cannot be told from the program**, because they change nothing in the code compared: `-ol+`, `-om`, `-ou`, `-oz`, `-zp`, `-fpi87`, `-fp3`, `-fp5`, warning levels, and in the game's
part most other `-o` letters next to `-d2`. The assembly part has no compiler options.

To repeat it: [tools/compiler_check.py](tools/compiler_check.py) with the sources in `tools/compiler/`. The names in these sources are ours.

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
