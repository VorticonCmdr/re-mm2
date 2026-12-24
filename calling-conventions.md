# Calling conventions and code regions

## Regions

| Range | Contents |
|---|---|
| `0x10010`-`0x2f65f` | Not normal compiler output, probably assembly |
| `0x2f660`-`0x30e6f` | Compiled C, with stack frames; contains `main_` |
| `0x30e70`-`0x42e5f` | Not normal compiler output, probably assembly |
| `0x42e60`-`0x4b945` | Compiled C++ in C style: the CD and sound libraries. Assembly in between: the mixer inner loops `0x43de8`-`0x4417f`, interrupt stubs at `0x449e4`-`0x44a0e`, `0x44e38`-`0x44e71` and `0x491f8`-`0x4925c`, a debug aid at `0x4a718`-`0x4a747` |
| `0x4b946`-`0x543be` | Watcom runtime |

In total 293 functions are in the C regions and 757 in the others, which make up about 83% of the
game's code range. Counts come from Ghidra's automatic function detection, which missed
functions that nothing calls: the rebuilt source has 354 functions for the C regions.

### Why the large regions look like assembly

- 333 of the 757 functions read `ESI`, `EDI` or `EBP` as inputs. Watcom C does not do that by default.
- None has the standard compiler prologue (`push ...; push ebp; mov ebp, esp`). 87 functions in the
  C regions do.
- Function openings there are mostly 16-bit operations directly on global variables, and the change at
  the region borders is abrupt.

**What this proves:** it is not normal Watcom C output. **What is interpretation:** that people wrote it
by hand. It could also be macro-generated or machine-translated. Traces of the assembler that was used are in [toolchain.md](toolchain.md#the-assembler).

## `__watcall`

Arguments go in `EAX, EDX, EBX, ECX`, then on the stack, where the called function removes them. The
result is in `EAX`, or `ST0` for floating point. Registers not used for arguments keep their value.
Floating-point arguments always go on the stack.

`__watcall_varargs` is for functions such as `printf_`: everything on the stack, caller cleans up.

Both are stored **in the program itself**, so the Ghidra installation is unchanged. The definitions
are `tools/watcall.xml` and `tools/watcall_varargs.xml`. They deliberately have no 64-bit `EDX:EAX`
result: with it, Ghidra showed false `undefined8` returns, because functions restore `EDX` on exit.

## What was applied

`tools/WatcomParams.java` works out which registers each function reads before writing them, following
calls until the result is stable. On library functions with known signatures it gave the right count
(`fread` 4, `memset` 3, `fopen` 2).

| Functions | Result |
|---|---|
| C, clear pattern | 278 have convention and parameters set, tag `WATCALL` |
| C, unclear pattern | 14 have the convention only, tag `WATCALL_REVIEW` |
| C, `main_` | `int main_(int, char **)` |
| Standard library | 34 have their usual C signatures; `FILE *` is shown as `void *` |
| Assembly regions | Not changed |

`isatty_` was skipped: the analysis found two inputs where one was expected.

Decompiling all 293 C functions, signs of a wrong convention (`in_EAX`, `unaff_...`, `extraout_...`)
fell from 152 functions to 14.

## Limits

- Parameter **counts** are derived; **types** are not. Most are `undefined4` until someone sets them.
- A parameter that a function never uses cannot be seen if it is the last one.
- Assembly functions still decompile poorly. Each one's registers have to be set by hand (custom
  storage), using the `uses` column of the script's CSV output as a guide.
- For newly created C functions, choose `__watcall` yourself. It is not the program default, because
  most functions are not C.

## Run again

Run `WatcomParams.java` with three arguments: `survey` or `apply`, the path of a CSV to write, and the
full path of `docs/tools`. `survey` changes nothing. `apply` skips game functions whose signature you
have edited, but resets the listed library functions and `main_`.
