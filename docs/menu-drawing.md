# How the menus are drawn

Races have their own drawing code, see [graphics.md](graphics.md). What each menu does is in [menus.md](menus.md).

✓ = checked: we redrew the main menu, the extra options and the party play menu from the game's files and compared them with the running game.
All three match: 0 of 71,680 pixels differ. The rest comes from reading the code.

## Screen

320 × 224 pixels in 256 colours, planar ("mode X"), 80 bytes per line. Video memory holds three pages:

| Address | Use |
|---|---|
| `A0000h`, `A4800h` | shown in turn |
| `A9000h` | clean copy of the background, never shown |

`menu_page` (`0x9703a`) says where to draw: 0 = `A4800h`, 1 = `A9000h`, anything else = `A0000h`.

`menu_frame` (`0x1d42c`) runs once per frame:

1. Draw the queued sprites (`draw_menu_sprites`).
2. Put the background back in the mask areas (`mask_menu_areas`). This hides sprites that stick out of a picture frame.
3. Show the page and wait for the next tick.
4. On the page that is now hidden, put the background back wherever sprites were.
5. Read the keys (`read_menu_keys`): arrows, Enter, and also Q, O and A as bits `40h`, `20h`, `10h`.

Texts are not restored this way, because they stay. They must be drawn on both pages, so many screens count their first two frames in `0x9704a` and draw the fixed texts in those.

## Two layers ✓

| Layer | Colours | Loaded by |
|---|---|---|
| Background, usually the chequered flag `intros.pcx` | 160-255 | `load_background_picture` (`0x1d59b`), copies every pixel |
| Screen picture, such as `numpls.pcx` | 0-159 | `load_menu_picture` (`0x1d5e5`), skips colour 0 |

Each layer brings only its own colours, so the game can mix any two pictures. Text uses colours 160-163, highlighted text 176-179.

**Fades:** `fade_out` lowers every colour value by 4, 16 times. For the way back, `blank_palette` starts from black and the timer adds 4 per tick
for 16 ticks, up to the target palette at `0x80a05`. Values have 6 bits, so 16 steps are always enough.

## Sprites

`queue_menu_sprite` (`0x25b7f`) takes AX = x + 128, BX = y + 128, CX = sprite number, DX = type. An entry in `menu_sprite_queue` (`0x97064`) has 8 bytes: sprite, x, y, type ✓.
The queue is drawn from the last entry to the first, so **the first one queued is on top**.

| Type | Drawing |
|---|---|
| 0 ✓ | normal, colour 0 is transparent |
| 1 ✓ | mirrored left to right |
| 2 | upside down |
| 3 | both |
| 4 | normal, but never removed; with `0x984b4` set it goes into the background copy |
| 5 | cut off at the left and right edge |
| 6 | cut off at the top and bottom edge |
| 7 | face, 48 pixels wide, no transparency, cut off at top and bottom |
| 8 | made for 56 × 64 sprites: skips the first 4 lines and draws 60, 4 pixels further right and down; cut off like type 6 |
| 9 ✓ | no transparency, never removed |

The menu arrows are one sprite: normal on the left, mirrored on the right. They move by one pixel every 4 frames, towards each other and back.

### Sprite sheets

A sheet entry is two pointers: the name of a PCX file and a list of rectangles. A rectangle is four words, x, y, width and height, in units of 8 pixels; `FFFFh` ends the list.
`load_sprite_sheet` (`0x1ddc8`) loads and cuts the picture, `cut_sprite_sheet` (`0x1ddd5`) cuts more pieces from the picture already loaded. Sprites are numbered in the order they are cut.

| Screen | Sheets |
|---|---|
| Main menu, extra options, controls ✓ | `selnmspr` (20), `selnmsp2` (9), `selnmsp3` (3) |
| One player | `gtype1sp` (25) |
| Tournament | `pl2341`, `gtype1sp`, `pl2342` |
| Party play, screen size, controls overview ✓ | `drivers2` (1, the arrow) |
| Life lost | `textsprs`, `drivers2` |
| Before a race | `drivers2`, `logopic` |
| Track intro | `logopic2` |
| Course preview | `logopic2`, `spinpic` (45) |
| League | `leagsprs` (17) |
| Knock-out table | `ktext` (5) |

`load_driver_faces` (`0x256e8`) takes two faces of 48 × 48 pixels per driver, the normal one and a second expression. The large faces of the driver selection are in `bigface1.pcx` and `bigface2.pcx`.

**Driver names** can be changed, so they are not part of the pictures. `draw_all_name_tags` (`0x2581a`) writes the six letters with the 8 × 8 letters of `littleft.pcx` into empty name-tag sprites.
`centre_name_tag` moves a tag 4 pixels to the right for each space in the name.

## Text ✓

The record format is described in [menus.md](menus.md#menu-screens). `draw_text` (`0x1e46e`) turns the letters into sprite numbers (`encode_text`), puts the background back under the whole text, then draws it.

| `font_size` (`0x8277b`) | Letters | Characters |
|---|---|---|
| 2 | 8 × 16 | A-Z, 0-9, `. - : ! ?` |
| other | 8 × 8 | A-Z, 0-9, `. : ! ?`, a filled dot (code `16h`), and special signs for `[ ] ; @` |

Both sizes come from `text.pcx` (`ctext.pcx` for track intro, course preview and time trial). **Every unknown character becomes a question mark**, also `-` in the small font.

- `draw_text_highlighted` (`0x26bb8`) adds 16 to every colour ✓.
- `draw_text_at` (`0x1e442`) is for blinking headlines: visible for 20 of 32 frames, then `clear_text`.

## Animations worth knowing

- **Driver selection:** a column of 16 faces, 72 pixels apart, that moves 6 pixels per frame and wraps around.
- **Podium:** the drivers rise 4 pixels per frame and then bounce, each time half as high.
- **Challenge and tournament items:** 16 falling sprites, 3 pixels per frame, with random place and picture. Mask areas hide them above and below the frame.
- **Main menu pictures:** short random animations. They run only for the selected item and count down every second frame.

## Bugs and oddities

- **No limits** *(code)*. The sprite queue and both restore lists have room for 128 entries each, and nobody checks. They lie one after the other in memory: a queue that is too long overwrites the sprite table.
- **Most types are not cut off at the edge** *(code)*. A sprite of type 0 outside the screen is still written to video memory, at the other side of the picture or in another page. The callers must avoid it.
- **`intros.pcx` and `intros2.pcx`** are the same picture; only a few palette values differ.
- **Left-overs:** `numcol1.pcx` is on the disk and its name is in the program, but nothing loads it. `menu_frame` calls an empty function (`0x1d6bf`) that tests the flag `0x984ba` and returns either way;
  most screens still set this flag in every frame.
