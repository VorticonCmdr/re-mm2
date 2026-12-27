# Data files

Everything the game reads or writes, as it is in this version. The layouts come from the loading code
and were tested with [tools/mm2_formats.py](tools/mm2_formats.py), which reads every file and checks
sizes, chunk lengths and picture sizes. Result: no problems in any file. Text marked *(code)* was only
read in the program, not tested against data. ✓ marks the one behaviour tried in the running game.

Numbers are little-endian unless noted. Addresses are those of the Ghidra program.

```
python3 -I docs/tools/mm2_formats.py check <MM2 folder> [<CD folder>]
```

The same tool can turn maps, surfaces, courses, logo pictures and video frames into PNG files.

| Files | Contents |
|---|---|
| `MAPS/*.WRD` | [track maps](#track-maps-mapswrd) |
| `MAPS/1PLMAPS/*` | [directions for CPU cars](#direction-maps-maps1plmaps) |
| `DATA/COLLIS1-3.DAT` | [surface codes](#surfaces-datacollisdat) |
| `GRFS`, `SPRITES`, `PRESENT` `*.PCX` | [pictures](#pictures-pcx) |
| `CONSTRUC/COURSxxx.DAT`, CD `MM2CDAT/COURSxxx.DAT` | [courses of the editor](#courses-coursxxxdat) |
| `PRESENT/NVRFILE.DAT` | [settings, drivers and records](#saved-data-presentnvrfiledat) |
| `PRESENT/CONRECS.DAT` | [records of the editor courses](#course-records-presentconrecsdat) |
| `MUSIC/*.MUS`, `*.SFX` | [music and samples](#music-and-samples-musicmus-sfx) |
| `PRESENT/SSLOGO.FMV` | [logo animation](#logo-animation-presentsslogofmv) |
| CD `FMV/*.ZLO` | [videos](#videos-fmvzlo) |
| CD `*.SHR` | [installer archives](#installer-archives-shr) |
| `CONTROL.BIN` | [installer settings](#installer-settings-controlbin) |

## Track maps: `MAPS/*.WRD`

Loaded by `load_track_map` (`0x107af`) through `track_map_table` (`0x7bc7a`).

| Offset | Size | Meaning |
|---|---|---|
| 0 | word, big-endian | width in tiles |
| 2 | word, big-endian | height in tiles |
| 4 | width × height words | **picture layer**: tile number in the track's `GRFS` picture |
| then | width × height words | **surface layer**: tile number in the track's `COLLIS` file |

- A tile is 32×32 pixels. Tiles are stored **by column**: index = x × height + y.
- What you see and what the car feels are independent: the two layers have separate tile numbers.
- Tile `t` of the picture is at column `t mod 10`, row `t / 10`.
- In the files, picture tiles go up to 379 and surface tiles up to 255. The code reads only the low
  byte of a surface tile.
- The program uses only the low byte of width and height.

## Direction maps: `MAPS/1PLMAPS/*`

Same 4-byte header, then two layers of **one byte** per tile, also by column.

| Layer | Meaning |
|---|---|
| 1 | low byte of the picture tile of the same track. The game skips it. |
| 2 | driving direction for CPU cars, read by `get_map_direction` (`0x35abb`) |

- Values 1-32 = direction 0-31. 33-64 = the same directions with an extra meaning: the CPU car lets go
  of the accelerator above speed 160. On tracks 45 and 46 it does so at any speed and presses another
  control (bit 1).
- Layer 1 is an old copy in several files: only 34 of 45 match the final map in over 95% of tiles
  (`GARDEN5` only 48%). Those tracks were changed after their direction map was made.
- 31 tiles in 9 files hold values above 64, which are no valid directions, see
  [bugs](#bugs-and-left-overs).

## Surfaces: `DATA/COLLIS*.DAT`

4096 bytes = 256 tiles × 16 codes. Each code covers 8×8 pixels; the 16 codes of a tile are stored
row by row. The file is loaded to `surface_data` (`0xa5b4c`). The codes are explained in
[physics.md](physics.md#surface-codes).

## Pictures: `*.PCX`

Ordinary PCX: 128-byte header, run-length data, byte `0Ch`, 768-byte palette. All 149 files decode.
`GRFS` pictures hold the track tiles, 10 per row.

## Courses: `COURSxxx.DAT`

Courses made with the construction kit. Hard disk: 3 files plus `TEMP.JNK` (same format); CD: 50.
A file is a header of `304Ch` bytes, loaded to `0xb0354`, and a compressed picture.

| Offset | Size | Meaning |
|---|---|---|
| `0000` | 16 | name, padded with spaces |
| `0010` | byte | weather: 0 normal, 1 icy, 2 windy, 3 stormy |
| `0011` | word | engine. Shown to the player as value / 2 − 56 "MPH"; top speed = value × 1.25 |
| `0013` | byte | acceleration 0-9; the car gets value + 5 |
| `0014` | byte | grip 0-9; car grip = value × 2, drag = value / 2 + 1. On ice always grip 2, drag 1 |
| `0015` | byte | not used by the code we read (0 or `1Ch`) |
| `0016` | word | length of the route in squares; `FFFFh` = not valid |
| `0018` | byte | colours 0-9, first set (4 colours, table `0x65462`) |
| `0019` | byte | colours 0-9, second set (4 colours, table `0x654da`) |
| `001A` | byte | not used by the code we read (0 or `24h`) |
| `001B` | 625 | the course: 25×25 squares, one byte each (0-29 in the files), **column by column**, each from top to bottom |
| `028C` | 8640 | 15 pictures of the car, 24×24 pixels each |
| `244C` | 2976 | photo of the designer, 48×62 pixels; no preview if the first word is 0 |
| `2FEC` | 3 × 30 | designer: name, town, country, shown next to the photo. Each is a [menu text](menus.md#menu-screens) (position, `F0`, length, letters); what follows the text is copied by accident |
| `3046` | 6 | zero |
| `304C` | to the end | tile picture, 320×1056 pixels, as pairs *value, count* |

The editor picks the two colour sets as "surface" and "parallax". Which set is stored first is clear
from the code: `0018` is the surface.

Each square becomes 3×3 tiles, so a course is 75×75 tiles (2400×2400 pixels) in the race. Square 0 is
the start. It must be in the grid once; the check walks the road from there *(code, `0x2d704`)*:

| Result | Cause |
|---|---|
| 0 | no start square |
| 1 | the road reaches the edge of the grid |
| 2 | the road does not continue |
| 3 | valid: 30 to 174 squares |
| 4 | 29 squares or fewer |
| 5 | 175 squares or more |
| 6 | the first car picture is empty |

All 50 CD courses are 32 to 174 squares long.

## Saved data: `PRESENT/NVRFILE.DAT`

`410h` bytes, a direct copy of memory from `saved_data` (`0x98610`).

| Offset | Size | Meaning |
|---|---|---|
| `000` | 8 | mark: `rsahtese` |
| `008` | word | highest level reached, for the track lock of the time trial, [which does nothing](menus.md#time-trial) |
| `00A` | 16 × 12 | one entry per driver, see below |
| `0CA` | 16 × 6 | driver names, padded with spaces |
| `12A` | 29 × 12 | first record table; see [bug](#bugs-and-left-overs) |
| `25A` | 27 × 12 | time trial records per track: 3 laps, then 1 lap. Order: track list at `0x600bc` |
| `39E` | 64 | zero |
| `3DE` | 16 | start of the text "Supersonic Software Ltd.", each dword reversed |
| `3EE` | dword | copy of the setting at `0x17efb4` |
| `3F2` | dword | CD volume |
| `400` | 4 words | controls for 1, 2, 3 and 4 players; 1 = joystick in the 1-player entry |
| `408` | 2 words | screen width and height |
| `40C` | byte | frame-rate mode |
| `40E` | word | copied to `0x82ced` |

**Driver entry**, six words; `FFh` = no value yet:

| Word | Meaning |
|---|---|
| 0 | 1 player challenge: highest level reached (25 = finished) |
| 1 | 1 player head to head: highest level reached (25 = finished) |
| 2 | super league: best division reached, 4 = lowest, 1 = top, 0 = won |
| 3 | super league: seasons needed for that result (`0x82b2f`); at most 99, fewer is better |
| 4 | points from games with several players, given by `update_race_statistics`. See [Points](menus.md#points) |
| 5 | games counted by the same code; stops at 99 |

**Record**, six bytes, written by `0x26844`/`0x26849` and read by `format_time` (`0x2673e`):

| Part | Bits | Meaning |
|---|---|---|
| word | 0-13 | time in 1/50 s |
| word | 14-15 | upper two bits of the driver number |
| dword | 2-31 | six letters of 5 bits, first letter on top: 0 = space, 1-26 = A-Z, 27 = blank mark |
| dword | 0-1 | lower two bits of the driver number |

An empty record is `97 3A EC BD F7 DE`: 4:59.98 and six blank marks.

## Course records: `PRESENT/CONRECS.DAT`

999 × 12 bytes: two records (format above) for each course number from 0 to 998. The number comes from
the file name, so `COURS123.DAT` uses entry 123. It is not tied to the course itself: replace a file
by hand and the new course inherits the old times. The editor avoids this: three of its functions (`0x27950`, `0x27d94`,
`0x29a9e`) delete the ghost files and clear the entry. CD and hard disk courses with the same number share an entry,
because only the digits are used *(code, `0x239e2`)*.

## Music and samples: `MUSIC/*.MUS`, `*.SFX`

A list of chunks, read by `0x48500`. Each has a 4-character tag and a dword with the chunk's length
including these 8 bytes. Then comes a 32-byte name (the rest behind the zero is left-over memory).

| Tag | Contents |
|---|---|
| `SMPL` | sample, signed 8 bit |
| `SPL2` | the same, compressed |
| `SONG` | song |
| `BEEP` | sound for the PC speaker *(code)* |

Unknown tags are skipped with the message `skip '...'`. The files contain only `SONG` and `SMPL`.

**`SMPL`, `SPL2`:** `+28` loop start, `+2C` length, data from `+30`. Loop start = length means no loop.
`SPL2` *(code)*: 4 bits per value, low half first. Each selects a step that is added to the last value:
−128, −64, −32, −16, −8, −4, −2, −1, 0, 1, 2, 4, 8, 16, 32, 64.

**`BEEP`** *(code)*: `+28` a parameter, `+2C` number of dwords, `+30` loop position, data from `+34`.

**`SONG`:**

| Offset | Meaning |
|---|---|
| `028` | 31 instruments of 34 bytes: 32-byte sample name, fine tune, volume |
| `448` | channels, at most 32 |
| `44C` | event byte to continue from when the song loops |
| `450` | number of event bytes |
| `454` | events |

Events of all channels are mixed in one stream, in the order the player needs them. When a channel is
due, it takes one of these:

| Bytes | Meaning |
|---|---|
| `80h`+n | wait n more rows |
| note, `80h`+instrument | note without effect |
| note, instrument, effect, value | note with effect |

Note 0 = no new note, instrument 0 = keep the current one. The effects have the player's own numbers:

| Effect | Meaning |
|---|---|
| 0 | set the volume to the value |
| 1, 2 | volume up, down once (0-64) |
| 3, 4 | period smaller, larger once (113-856) |
| 5 | set fine tune |
| 6 | start the sample at value × 256 |
| 7 | slide to the note; value = speed |
| 8 | go on sliding to the note, and slide the volume like `0Eh` |
| 9 | vibrato: high 4 bits speed, low 4 bits depth |
| `0A` | go on with the vibrato, and slide the volume |
| `0B` | arpeggio: the note, + high 4 bits, + low 4 bits semitones, one per tick |
| `0C`, `0D` | period smaller, larger on every tick |
| `0E` | volume on every tick: up by the high 4 bits, or else down by the low 4 bits |
| `0F` | start the note again every n ticks |
| `10h` | start the note at tick n |
| `11h` | silence at tick n |
| `12h` | value up to 31: ticks per row; above: tempo |
| `13h` | tremolo: high 4 bits speed, low 4 bits depth |
| `14h` | no effect (needed because 0 sets the volume) |

The game's songs use only 0, 6, 9, `0D`, `0E`, `12h` and `14h`. How the player works is in [sound.md](sound.md#songs).

## Logo animation: `PRESENT/SSLOGO.FMV`

`230h` bytes with 136 dword offsets (relative to `230h`), then the pictures. Each picture has a 16-byte
PCX header start (last column at `+8`, last line at `+A`) and PCX run-length data. All are 320×68,
except picture 99, which is 320×116. Picture 0 is followed by one byte and a 768-byte palette.

## Videos: `FMV/*.ZLO`

| File | Frames | Frame length field | Ticks per frame | Player |
|---|---|---|---|---|
| `CM.ZLO` Codemasters | 81 | word | 3 | `play_codemasters_video` |
| `SCC`, `SCG`, `SCI` | 30 each | dword | 6 | `play_sci_video` |

768 bytes of 8-bit palette, then frames of 320×240 pixels, then `FFFF` (`FFFFFFFF`). There is no sound
in the files. Our decoder reads all 171 frames and uses every byte of each. `EMPTY.ZLO` on the hard disk
is a placeholder text.

**Frame** (`decode_video_frame`, `0x42638`): the length of the frame, then bytes and bits mixed. Bits
come from a dword, highest first; when it is used up, the next dword is taken from the current byte
position.

1. One bit: 1 = fine frame.
2. 10×10 blocks of 32×24 pixels, row by row. For each, 2 bits: left half changed, right half changed.
   `00` = block unchanged, nothing follows.
3. A byte with the number of table changes. Each block has its own table of 256 entries that stays
   from frame to frame. A change is the entry number, then a byte with the size (upper 2 bits: 0-3 extra
   bytes) and code number (lower 6 bits), then the extra bytes.
4. The pixels, in passes: pixel columns 0+1 (same colour for both), then 2+3. A fine frame has two more
   passes that replace columns 1 and 3. So normal frames have half the horizontal detail.
5. One pass of one half: 4 bytes for the first line, then 23 lines. Every pixel is found from the pixel
   **above** it: that colour selects the table entry, whose code number says how to go on.

The frames go to three pages of video memory in turn (`0x1acba`, `0x1adb5`), and an unchanged block is not
copied. It therefore shows what its page showed three frames before. The files allow for this almost
everywhere; two frames of `SCI.ZLO` keep a few old pixels (72 and 8) near the upper edge.

The 51 codes are short bit patterns with these results: `A` same as above, `L` read a new byte,
`1`/`2`/`3` that extra byte of the entry. The full list is `CODES` in `mm2_formats.py`, taken from the
program.

## Installer settings: `CONTROL.BIN`

Text, one value per line: a remark ("Do not alter this file or your PC will explode (probably)"), the CD
drive letter, the sound choice (first character `1` or `A` = no sound), three more lines. The game
requires a CD drive with no free space that contains `install.bat`; otherwise it ends with a message.

## Bugs and left-overs

- **Record tables overlap.** The first table in `NVRFILE.DAT` is written and read with 29 entries
  (348 bytes), but the second starts after 304. `reset_game_data` (`0x1b160`) fills the first, then the
  second on top. Entries 25 to 28 of the first are therefore read from the time trial records, shifted
  by 2 bytes, and give nonsense such as 5:17.04 by "GJK]]]". Visible in our file. The time trial records
  themselves are not damaged, because no code we found writes to the first table later. The nonsense
  is [never shown on screen](menus.md#statistics).
- **The first record table is never used for records:** only the reset and `view_statistics` touch it.
- **Points without limit:** games played stop at 99 in the driver entry, but points keep growing.
- **A value of 255 means "none".** Points can reach exactly 255 and are then not shown,
  see [menus.md](menus.md#bugs).
- **Invalid directions for CPU cars.** `BEACH1` 1 tile, `DECORAT1` 3, `DECORAT2` 2, `DECORAT3` 1,
  `MUSICRO1` 1, `POOLTAB3` 12 and `GARDEN2` 1 are used by the game; `GARDEN4` 9, `GARDEN6` 1 are not.
  A CPU car explodes on 29 of them, as on a tile without direction; the ones in `GARDEN2` and `GARDEN6` still give a direction, see
  [cpu-drivers.md](cpu-drivers.md#bugs). Tried by putting a CPU car on the tile in `BEACH1` ✓: it exploded, on a normal tile it did not. The tiles may be out of its normal way.
- **Files the game never names:** `GARDEN6.WRD`; the direction maps `GARDEN3`, `GARDEN4`, `GARDEN6`,
  `POOLTAB2`; `SPRITES/JEEPSPRS.PCX`; `MAPS/WORDYMAP.EXE`, a map tool of the developers.
- **A file the disk does not have:** the program contains the name `mm2old\mystery.pcx`.
- `SHADOWS` is empty on the disk, but it is used: the game writes the [ghost cars](menus.md#ghost-cars) there.

## Installer archives: `*.SHR`

The CD holds the game's files packed. [tools/unpack_shr.py](tools/unpack_shr.py) unpacks them; all archives on the CD unpack without
errors, and every file equals the installed one except `MM2.BAT`, which holds the sound card settings of the installation.

The first entry starts at `38h`. The header before it was not analysed. Each entry:

| Offset | Size | Meaning |
|---|---|---|
| `00` | 16 | file name, ends with zero |
| `14` | dword | size of the packed data |
| `18` | dword | probably a checksum; method not known |
| `30` | | data, PKWARE "implode" format (starts with `00 06`) |
