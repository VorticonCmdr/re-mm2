# Game flow

How the game starts, which code runs each mode, and what happens in a race frame. This comes from
reading the disassembly. ★ marks what was measured in the running game. How cars move is in [physics.md](physics.md).

All names here are **ours**, not the developers'. [game_symbols.csv](game_symbols.csv) lists each
one with its evidence and a confidence:

- `high`: the code itself shows it (file name, port, interrupt, or clear arithmetic).
- `likely`: fits the callers and data, but was not fully read. The Ghidra comment starts with "Likely:".

## Start-up

1. `main_` (`0x30c24`) reads up to three optional numbers from the command line and calls `game_init_and_run` (`0x100c6`). **The numbers have no effect.** The first is
   only stored (`0x65d94`). The second and third look like a screen width (rounded down to 16, kept between 144 and 320; `0x65d8c`) and height (128 to 240; `0x65d90`), but no
   other code reads them. The screen size comes from the saved settings instead.
2. `game_init_and_run` installs `keyboard_isr` and `timer_isr`, sets mode 13h and reads
   `control.bin`: the second line gives the CD drive, the third turns sound off (`A` or `1`) or on.
   It checks for `install.bat` on the CD, starts the sound layer and allocates the big buffers.
3. `game_main` (`0x1033f`) plays the intro videos and logo, loads `present\nvrfile.dat` (names,
   records, settings), checks the saved screen size and enters `main_menu_loop`.

`timer_isr` runs 16 short ticks per frame and samples the joystick in them. Once per frame it waits
for the vertical blank, sets the VGA start address, uploads the palette and advances `tick_count`
and `race_tick`.

## Modes

`main_menu_loop` (`0x127f0`) shows `main_menu` and branches on `menu_selection`. Every mode returns to it.

| Choice | Code |
|---|---|
| 1 player: challenge | `mode_challenge` `0x1374d`, 25 races from `challenge_race_table` |
| 1 player: head to head | `mode_head_to_head` `0x13a2d`, against one CPU car |
| 1 player: super league | `run_super_league` `0x249dd`, 16 drivers in divisions of 4 |
| 1 player: time trial | `run_time_trial` `0x2388f`, no car collisions |
| 2, 3, 4 players, 4 player teams | from `0x12c13`: `tournament_menu`, first to 3 wins |
| Party play | `mode_party_play` `0x13589` |
| View statistics | `view_statistics` `0x21331` |
| Construction kit | `editor_mode` 1 to 3, code around `0x27140`-`0x2f5ff`: see [editor.md](editor.md) |

If nobody touches the menu, `start_demo` runs a race or shows the credits. In the demo
`cpu_drive_p1` also drives car 1.

In the challenge, three wins in a row give a bonus race (`run_bonus_race`).

The rules, points and screens of each mode are in [menus.md](menus.md).

## A race

`race_setup` loads the track through the per-track tables, which `track_number` indexes:
`track_map_table`, `track_graphics_table`, `vehicle_table`. `run_race` calls `race_start`, which
loads the sounds and starts one of five CD tracks (`track_number` modulo 5). All tracks: [tracks.md](tracks.md#all-track-numbers).

`race_frame_loop` (`0x13ef5`) then repeats while `continue_race` is 1:

1. `draw_background`
2. `read_controls` into `controls_p1` to `controls_p4`
3. `handle_pause` (Esc, F1)
4. `update_race`, one logic step
5. `present_frame`
6. If drawing took longer than one tick, `update_race` runs again for each missed tick without
   drawing sprites. Game speed therefore does not depend on the frame rate.

`update_race` (`0x13ff2`) covers the start countdown, `check_round_won`, engine and skid sounds,
lap counting (in races of three or four single players only for cars 1 and 2, and without effect), the timer, the finish check and the per-car work below.

| Per car | Car 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| Move | `0x157ab` | `0x15a0b` | `0x15c57` | `0x15ea3` |
| Surface effects | `0x320d2` | `0x324bc` | `0x32778` | `0x32a43` |
| Track position | `0x34ca9` | `0x34d9a` | `0x34e8b` | `0x34f7c` |
| Laps | `0x347b8` | `0x34acb` | `0x34b68` | `0x34c05` |
| Respawn | `0x32d9d` | `0x33321` | `0x33572` | `0x33783` |
| CPU driver | `0x35490` | `0x35585` | `0x356c6` | `0x357d5` |
| Draw | `0x3701a` | `0x3719a` | `0x37323` | `0x374cb` |

The code is written out once per car instead of looping. A lap counts only when all four
checkpoint flags are set. Track objects have their own code, see [tracks.md](tracks.md). CPU cars follow a direction stored in the map (`get_map_direction`) and
press the same control bits as a player.

## Rounds and restarts

★ means measured in the running game, the rest is from the code (`check_round_won` `0x33a8a`, `respawn_car_p1` `0x32d9d` and their copies).

**Left behind.** With 3 or 4 cars, a car is taken out when at least two of the cars still in the round are off the screen. Of the cars that are off
the screen, or close to its edge, the last one goes (`find_last_car_4p` `0x340d4`, `find_last_car_3p` `0x34511`); its state becomes `49h`. After that the check
pauses for 4 frames ★. With two cars left, the round ends when the car behind is off the screen.

**Who is last** is decided by the position number, bits 0-7 of `car_progress`. It starts again at every lap. To compare across the
line, the game adds 180 (modulo 256) to **all** cars as soon as one car is at 140 or more (4 cars: car 4 only above 140). So a car at 5 (185) counts as ahead of one at 150 (74).
Laps are not looked at.

**Bug: the last car can win the round** ★. The shift by 180 is only right for cars close to the line. As soon as one car is at 140 or more, **every** car at 75 or
less counts as ahead, also one that has not yet done the rest of the lap. We put four cars far apart on `treemap4`, with these numbers:

| Numbers of cars 1-4 | Taken out, in order | Winner |
|---|---|---|
| 130, 80, 75, 120 | 3, 2, 4 | car 1, correct |
| 150, 5, 145, 148 | 3, 4, 1 | car 2, correct if it is past the line |
| 150, 80, 75, 120 | 2, 4, 1 | **car 3, the last one** |

The positions were set by us. In a normal race cars are rarely that far apart, because the ones behind are taken out earlier.

**Where cars restart.** Normally on the line of their last position number. For stretches where that would be bad (jumps, narrow places), `respawn_line_table` (`0x76770`) gives
another line per track. An entry has 7 words: from, to, the two ends of the line (x1, y1, x2, y2) and the new `car_progress`. It is used if the number is between
from and to, both not included ★ (both entries of `beach1`). Tracks 0 to 50 have up to 13 entries; some, like `dining1`, have none. The bonus tracks have no table.

The cars stand side by side on that line. A line wider than 140 pixels is cut to its middle 140. The order moves on by one place each round (`respawn_order`,
`0x82ca7`), so nobody always gets the inside.

## Random numbers

`random` (`0x19dc2`) is a small generator with three bytes of state at `0x806c4`. The state is set to the same value (`E7190345h`) **at every race start**, so a race
with the same key presses should run the same way each time. The start value was seen in two races ★. Sounds use a second generator (`0x19e08`), so sound settings do not change the race.
In a time trial `random_or_zero` (`0x19df9`) always gives 0 instead.

## Data worth knowing

Car data is a set of parallel word arrays, one element per car: `car_x`, `car_y`, `car_state`,
`car_speed`, `car_height`, `car_vertical_speed`, `car_laps_left`. Some code uses a ninth element as
a working copy of the current car.

`race_result` is 0 while the race runs, then the number of the winning car. For teams, 1 means cars 1 and 3
and 2 means cars 2 and 4.

Control bits: `04h` left, `08h` right, `10h` accelerate, `40h` brake.

`car_state` below `20h` means driving, and the value is the direction shown on screen. From `20h` it
is a crash or respawn step, listed in [physics.md](physics.md).

## Sound

See [sound.md](sound.md).
