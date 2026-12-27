# Source of the compiled part of the game, rebuilt byte for byte

**All 354 compiled functions of `_MM2_.EXE` are here, and all of them compile to the same bytes as in the game.** The compiler is Watcom C/C++ 10.0a.

| Files | Part | Compiler | Functions |
|---|---|---|---|
| `game0.c` `game1.c` `game2.c` | the game's own C code, with `main_`, `0x2f660`-`0x30e6f` | `wcc386 -4r -s -d2 -oe` | 35 |
| `*.cpp` | CD and sound libraries, `0x42e60`-`0x4b945` | `wpp386 -4r -s -oilt -oo` | 319 |

The rest of the game, about 83% of its code, is hand-written assembly and not covered here. How the compilers and options were found:
[toolchain.md](../../../toolchain.md#compiler-options).

## Check it

```sh
export MM2_DOSBOX=/path/to/dosbox      # any DOSBox that can run 386 programs
export MM2_WCC=/path/to/folder         # contains watcom/BINB, watcom/BIN, watcom/H; default: dosbox-test/wcc
cd docs/tools/compiler/recreated
python3 ../../match.py *.cpp *.c       # everything
python3 ../../match.py -f 48de0 sound3.cpp   # one function, our code next to the game's
```

`match.py` compares:
- every byte of each function and the filler behind it, except the 4-byte addresses the linker fills in;
- those addresses: within a file, a name must always stand for the same address, and `fXXXXX` must stand for `XXXXX`;
- strings, tables and jump tables.

## What this is not

- **Not a source that can be linked.** Functions are named after their address (`f48de0`), other names are ours and can differ between files.
- **Not the original text.** Different source can give the same bytes. The order of local variables was often found by trying.
- **Not the original files.** Zero bytes instead of `lea`/`mov` filler mark the end of an object file in the game. By that sign `sb1` and `sb2` were one file,
  `song-a` and `song-b` another, and `gusaddr` and `spl2` are separate ones.

## Assembly inside the libraries, not rebuilt

| Address | What |
|---|---|
| `0x43de8`, `0x43ec9` | inner loops of the mixer |
| `0x449e4`, `0x44a02` | timer interrupt entry, call of the old handler |
| `0x44e38`, `0x44e55` | Ultrasound interrupt entries |
| `0x491f8`, `0x49216`, `0x49234` | Sound Blaster interrupt entries |
| `0x4a718` | unused debug aid: white border, then hangs |

The interrupt entries are not `__interrupt` functions: Watcom makes different code for those.

## How the source has to look

Written as a programmer would, most functions match quickly. Source copied from a decompiler does not.

1. Source order is not address order: the optimizer may move a small caller in front of the function it tail-calls. Sign: a function falls through into the
   next after filler, or jumps to the next one's ret. Fix: define the callee BEFORE the caller. Pushes in the middle of a function: probably two functions.
2. A body can sit before its own entry, in the gap after the previous function's ret. A plain switch with returns does this if the previous function is in the file.
3. Device loops: for (i = 0; i < 32; i++) if (mask & (1 << i)) switch (1 << i) {...}, with mask &= ~(1 << i) in the cases. Repeat 1 << i, no local for it.
   Compares that lead nowhere are explicit empty cases (case 1: case 2: break;).
4. Two-byte copy loops are strcpy with <string.h>. Append: i = count++; strcpy(names[i].name, name); return i;
5. Real pointer types: int * fields with p + n, p += n, (a - b) % (c - d) give the game's registers and its signed divide-by-4 code; casts and "* 4" do not.
   This solved functions that had been blamed on register allocation and scheduling.
6. ret 8 with a stack argument at [ebp+0xc] = six arguments, four in registers and two on the stack. Unused parameters explain it; no pragma needed.
7. Reuse the parameter variable for the result (ch = map[ch].val; size = (size + align - 1) & -align;). Fixes wrong-register differences.
8. Split one long expression into statements that accumulate: a = m*4500; a += s*75; a += f-150; return a;   n = r/d; n = (n+0x1f) & ~0x1f;
9. Only a register pair or stack slots swapped: reorder the local declarations. Try all orders in one match.py run.
10. A short result: if (!f()) gives test ax,ax; f() == 0 gives cwde/test eax. An odd compare tree in a switch: an extra empty case 0 or case 1.
11. volatile for globals shared with an interrupt handler: gives a dead "mov eax,[x]" before "inc [x]", and load/or/store instead of "or [x]".
12. cli as  #pragma aux cli_ = "pushfd" "cli";  and sti "popfd", WITHOUT "modify exact []". The default clobbers EAX, as in the game.
13. A wrapper that saves the wrong register: return the callee's value. c = count > size ? size : count  is not the same as if/else.
14. Interrupt handlers: void __interrupt __far isr(void); FP_SEG(isr) from <i86.h>; pass the offset as (void *)isr.
15. End of interrupt is one inline function: cli; if (irq < 8) outp(0x20, irq + 0x60); else { outp(0x20, 0x62); outp(0xa0, irq + 0x58); } sti;
16. unsigned short globals: if (g) gives cmp word ptr [g],0; if (g != 0) loads it first. Loops with break/return: try while with i++ at the end of the body.
17. char * buffers instead of int addresses change the registers. mask & ~(1 << irq): call into a local first, then combine.
18. A function can jump into the epilogue of an earlier one: fix the earlier function first.
19. !x and x == 0 differ. Fields: if (x) / if (!x) gives cmp [mem],0; x == 0 loads and widens first. For int locals only the block order changes:
    if a switch or loop dispatch sits at the bottom, swap if (!sum) and if (sum == 0). One such change took 4b3b0 from 332 differing bytes to 0.
20. Compound assignment on a field of the right type (p->volume += p->param >> 4 on signed char), then test the field again. No temporaries, no casts.
21. A leftover "test edx,edx; jmp X" after the jb in a switch: a separate case 0: with its own copy of the default body.
22. mov edx,eax; dec edx instead of lea: unsigned short n = len - 1;   Product order matters: a * global gives imul reg,[mem].
23. p = &arr[i]; p->a = ..; p->b = ..; loads the global base once; g->arr[i].a = .. reloads it. for (i = 0, sum = 0; ...) orders the xor's.
24. A shared "xor eax,eax; ret" at the very end: if (ok) { ... } return 0;. A jump past it: a separate if (x == 0) return 0; before it.
25. Bit tests on a struct byte (test dl,4 ... or dh,0x12): bitfields. Offset plus segment values: one far pointer (void (__far *)(void)); a cast of a near
    function gives mov ecx,cs. inline void outc_(unsigned port, unsigned char val) { outq_(port, val); } loads the port first.
26. mov eax,[g]; test; jne callee; ret:  int s = g; if (s) return callee(); return s;
27. Two error returns the game keeps apart: return len == 0 ? 0 : -3;
28. A compare with no jump after it: if/else with the same body in both branches.
29. int b = in_(port) when the game keeps a full dword and uses the byte.
