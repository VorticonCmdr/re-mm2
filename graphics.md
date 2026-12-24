# Drawing a race

How a race picture gets on the screen. Statements marked ✓ were checked in the running game: four frames were redrawn from
the data files with only the rules below and compared with DOSBox's picture, pixel by pixel
([tools/redraw_frame.py](tools/redraw_frame.py)):

| Frame | Different pixels of 71,680 |
|---|---|
| `treemap2`, open road | 0 |
| `treemap2`, car behind the water pistol | 22, all in the running clock |
| `treemap2`, car in the air with its shadow (height set by us) | 0 |
| `pooltab2`, small scale | 0 |

★ marks single things seen in the running game. The rest is from reading the code. The menus use other routines, see [menu-drawing.md](menu-drawing.md).

## Screen and pages

- 256 colours, unchained VGA mode ("mode X"), set by `set_modex` (`0x10cbf`). There are five picture sizes: 320×224, 288×200, 256×180, 240×168 and
  224×156. The smaller ones have a wider black border and are for slow computers.
- A line in memory is 84 bytes = 336 pixels, 16 more than the widest picture. A frame is drawn from the camera position rounded down to 16 pixels;
  the last 0-15 pixels are moved by the VGA itself (start address and pixel panning). The spare 16 pixels also hide sprites that stick out at the sides.
- There are **three pages** at `A0000h`, `A5500h` and `AAA00h`, used in turn. `timer_isr` shows a finished page at the next vertical blank.
- Drawing starts by waiting for the next tick, so there is at most one picture per tick. On a slow computer some logic steps get no picture, see [game-flow.md](game-flow.md#a-race).
- VGA cards differ in when they take over the start address. The menu item with the two pictures (`0x65d23`) decides whether the panning changes in the same tick or one later.

## Background

`draw_background` (`0x10e93`) redraws the whole picture every frame, in columns of tiles.

1. The first layer of the [track map](file-formats.md#track-maps-mapswrd) gives a tile number for each 32×32 pixels. The picture wraps around at the edges of the map ✓.
2. **Colour 0 in a tile is a hole** ✓. Behind the holes there is one 32×32 **pattern**, repeated everywhere: tile 256 of the track's picture (x 192, y 800).
3. The pattern moves at **half the speed** of the track ✓, so it looks further away. The game does not draw it at another place; it shifts the pattern itself in memory.
   On the beach tracks (`0x65ca8`) it does not move.

At load time `build_planar_tiles` sorts the pixels for the VGA and marks each tile as mixed, without holes or completely empty. The last two kinds are copied faster.

**Small scale.** On tracks 19 (`pooltab2`), 30 (`garage2`) and 50 a tile covers 32×32 units of the world but only 16×16 pixels on the screen; the game uses the
upper left quarter of each tile ✓. You see twice as much of the track. The cars have their own small sprites.

## Sprites

Nothing is drawn at once. Cars, objects and the display call one of three functions that add 12 bytes to `sprite_list` (`0x7fe80`). `draw_sprite_list` (`0x148f5`)
draws the list at the end of the frame, **last entry first**, so the first entry is on top ✓.

| Offset | Meaning (words) |
|---|---|
| 0, 2 | x and y on the screen + 128 |
| 4 | shape number |
| 6 | bit 0: mirror left-right. Bit 1: upside down. 16 or more: always in front |
| 8 | car colour 0-3, or FFFFh |
| 10 | 0: position is the middle of the sprite. 1: the upper left corner. 2: the upper left corner, drawn as shadow |

Shapes are listed in `sprite_shapes` (`0x7f680`, 8 bytes: address, width / 8, height). Every race fills it in this order:

| Shapes | From |
|---|---|
| 0-64 | `CONSTSPR.PCX`: display, helmets, digits, messages. There is a separate list for one or two players, time trial, three players and four players |
| 65-94 | the vehicle (30 shapes, 24×24 or 32×32 pixels), from `vehicle_table`. Mirroring gives the other directions |
| from 95 | `EXTRACAR.PCX`: explosions and similar |
| from 112 | objects of the track, from `track_sprite_table` |

### What covers what: the colour number is the depth

There is no list of bridges or tree tops. **A sprite pixel is drawn only if its colour number is larger than the one already there** ✓:

| Colour numbers | Used for |
|---|---|
| 0-127 | ground: always under the cars |
| 128-143 | car bodies, four colours for each of the four cars |
| 144-155 | shadows (greys) |
| 156-159 | shared by all cars: black to white |
| 176-255 | scenery **above** the cars |

So the artists decided with the palette what a car can drive under. In the pistol frame, leaving out this rule makes 104 more pixels wrong.
Sprites with flag 16 or more, such as the display, ignore the rule. When a round is over all cars get this flag and are drawn on top of everything.

### Car colours

All cars share one picture in colours 128-131. While drawing, the game sets two more bits of the colour number: car 1 stays at 128-131, car 2 uses 132-135, car 3
140-143 and car 4 136-139. 156-159 already have these bits, so they stay the same ✓ (checked for cars 1 and 4).

### Shadows

A shadow is the car's own shape, drawn as a filter. `shadow_colours` (`0x162a60`, 256 bytes) is made when the track is loaded:

`new colour = 144 + (2 × blue + 9 × green + 5 × red) / 341`

with 8-bit colour values. The ground turns into one of 12 dark greys ✓. Numbers from 128 up are not changed, so shadows do not fall on cars or high scenery. (A shadow drawn *before* a car can still hide it, see [Bugs](#bugs-and-oddities).)
It appears only when the car is off the ground: the higher the car, the further the car moves up and left and its shadow down and right ✓.

## Camera

`update_camera_target` (`0x1a01e`) and `move_camera` (`0x1a08e`) run once per logic step. ★ means measured in the running game.

- The camera aims at the **middle of the box around all cars still in the round** (`car_active` 1-4, `car_state` below `49h`), not at the first car ★.
  Cars far behind therefore pull the picture back until they are taken out, see [game-flow.md](game-flow.md#rounds-and-restarts).
- It moves at most 16 pixels per step in each direction (`camera_max_speed`, `0x81629`) ★. After a round it aims at the winner and moves at most 3. The map of
  the course editor allows 32.
- The table `0x75acc` has a mark for each track. With the mark the camera may run across the edges of the map. Without it, it stops at the top, bottom ★ and left edge, but
  **not at the right edge** ★, see the bug below.
- `pooltab4` has its own rule for up and down while a car is in a pocket (`pocket_busy`).

## Start of a race: the zoom

Seven frames after car 1 has appeared, `race_zoom_in` (`0x36db8`) stops the race loop and draws the first picture 16 times, growing in equal steps to full size, one
per tick ★. Lights and places are drawn on top at normal size. The zoom is left out if the screen size test measured 20 pictures per second or less
(`ticks_per_frame` 3 or more; *code*).

## Bugs and oddities

- **The width of the map is always 0** ★. `init_map_pointers` (`0x1ab53`) calculates width and height in pixels but stores only the height (`0x80d6f`). The width
  (`0x80d6b`) keeps the 0 from the start of the race. So the camera does not stop at the right edge: on `pinball1`, 1,024 pixels wide, it went to
  841 instead of stopping at 704. Objects near the left and right edge are not moved to the other side either *(code)*. Only the map screen of the course editor sets the width.
- **The pattern remembers the last race** ✓. It is shifted by the *change* of the camera, and the first change counts from where the previous race ended. So
  the pattern can start at another place each time. We found it 17 pixels off after changing from `treemap2` to `pooltab2`, as calculated. You only notice it by comparing.
- **Uneven pattern on small-scale tracks** *(code)*. Up and down, half of the change is rounded in each frame. Moving down one screen pixel per frame, the pattern does not
  shift at all; moving up, it shifts a whole pixel each time.
- **Stray dots on some cars.** `CONVERTF`, `ATVFRAME`, `HOVERFRA`, `BUGGYFRA` and `DUMPERFR` contain a few pixels in 132-135 or 142, which belong to other cars. So car 1 has some dots
  in the colour of car 2, and cars 2 to 4 lose the difference or get a neighbour's colour.
- **No limit on sprites** *(code)*. The list has room for 170 entries and nobody checks. The next one would overwrite the list's own length. The frames above had 15 to 17 entries.
- **Shadows hide car bodies** ★. Shadow greys have higher numbers than car bodies. If the shadow of car 2, 3 or 4 lies on
  car 1, the shadow is drawn first and then hides the coloured parts of car 1; only its black, grey and white parts stay visible. Seen with the shadow of car 4 on car 1: the red was gone where the shadow lay.
- **Shadow on shadow** *(code)*. A shadow pixel is not darkened again, so overlapping shadows look like one.
