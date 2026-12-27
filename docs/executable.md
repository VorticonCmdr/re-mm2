# Layout of `_MM2_.EXE`

LE executable (header at file offset `0x2a50`), 4 KiB pages, no debug information.

| Object | Address range | File offset | Contents |
|---|---|---|---|
| 1 | `0x10000`-`0x543be` | `0x2c200` | Code |
| 2 | `0x60000`-`0x82fff` | `0x71200` | Initialised data (file-backed pages) |
| 2 | `0x83000`-`0x18c3df` | none | Uninitialised data and stack |

These are the preferred addresses from the LE header. DOS/4GW may load the objects elsewhere, so
a debugger can show different ones.

**Convert to file offsets:** code = address + `0x1c200`; data = address + `0x11200`.

**Fixups:** 19,058 are 32-bit offsets and are applied in the flat image. 9 are 16-bit selectors,
which only exist at run time, so they are left as stored.

## Code map

| Range | Contents |
|---|---|
| `0x10000`-`0x1000f` | Watcom `BEGTEXT` stub |
| `0x10010`-`0x4b945` | Game code and third-party code such as the sound library; see [calling-conventions.md](calling-conventions.md) |
| `0x4b946`-`0x543be` | Watcom runtime |

Entry point: `_cstart_` (`0x4bb48`), then `__CMain` (`0x4d086`), then `main_` (`0x30c24`).

## Runtime modules found

- **CLIB3R.LIB** (80): `__stos`, `_clse`, `allocfp`, `amodf386`, atoi (or atol), `chk8087`, `chktty`, `cinit`, `cmain386`, `cmp386`, `crwd386`, `cstrt386`, `d_setvec`, `dosret`, `efgfmt`, `enterdb`, `errno`, `exit`, `fclose`, `fdfs386`, `fflush`, `fgetc`, `flush`, `flushall`, `fopen`, `fprtf`, `fputc`, `fputs`, `fread`, `fseek`, `ftell`, `getch`, `getenv`, `grownear`, `gtche`, `gtpid`, `heapen`, `hook387`, `ini87386`, `inirt386`, `initargv`, `initfile`, `int386`, `intx386`, `intxa386`, `ioalloc`, `iobaddr`, `ioexit`, `iomode`, `isatt`, `itoa`, `lseek`, `ltoa`, `memalloc`, `nfree`, `nmalloc`, `nmemneed`, `noefgfmt`, `open`, `printf`, `prtf`, `qread`, `qwrit`, `remove`, `sbrk386`, `scnf`, `segread`, `set386`, `setefg`, `setenvp`, `seterrno`, `sscanf`, `stack386`, `strncmp`, `strnicmp`, `tell`, `tolower`, `toupper`, `unlnk`, `xmsg`
- **MATH387R.LIB** (20): `__mtherr`, `_matherr`, `cnvs2d`, `cvt`, `dosinite`, `exp387`, `fchop`, `floor`, `frexp`, `ftos`, `i64ts386`, `math2err`, `math87e`, `matherr`, `modf387`, `nan_inf`, `pow387`, `pow87e`, `scale`, `strtod`
- **EMU387.LIB** (2): `386inite`, `emu387`

Module names are Watcom's own object names. `WATCOM_LIB` symbols are listed one by one in
`watcom_symbols.csv`.

## Things to know

- `atoi_` (`0x4baf1`): `atoi` and `atol` are identical in this library, so it could be either.
- `fprintf` is **not** identified. It first looked like a match, but those 33 bytes are the end of
  `sscanf`, which has the same shape.
- What is left over in the runtime range is alignment padding.
