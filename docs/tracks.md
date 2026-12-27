# Track code

Many tracks have their own code for moving objects. It is reached through two tables with one entry
per `track_number`:

| Routine | Table | When it runs |
|---|---|---|
| `run_track_code_a` (`0x3f55e`) | `0x7c954` | before the cars are updated. After a round is won it runs behind the cars instead, except on the helicopter tracks |
| `run_track_code_b` (`0x3a12b`) | `0x7ca44` | after the cars |

The list of sprites is drawn from the end to the start (`0x14910`), so objects from table A appear
**on top of** the cars and objects from table B **under** them.

Each track has 256 words of its own, `track_vars` (`0x811e3`). `race_setup` clears them and copies
the start values from `track_vars_init_table` (`0x75e50`). The same address therefore means
something different on every track. Track sprites are numbered from `70h` and listed in
`track_sprite_table` (`0x7ab4c`).

Marks: ✓ means checked by running the game's own code with `tools/TrackCodeTest.java`. Everything
else comes from reading the code; the objects were identified by looking at the sprite sheets.
★ means also seen in the real game under DOSBox; see [the last section](#checks-in-the-running-game).

## All track numbers

The name shown before a race, from `track_names` (`0x7c528`, texts with a length byte), the map file and the vehicle's sprite file. The other documents use the map names.

| Track | Name in the game | Map | Vehicle |
|---|---|---|---|
| 0 | RAINING CHAMP | `treemap4` | `jeepfram` |
| 1 | TREEHOUSE TILES | `treemap1` | `jeepfram` |
| 2 | PINBALL PANIC | `pinball1` | `indyfram` |
| 3 | STEP ON IT | `decorat1` | `convertf` |
| 4 | WHINE ON! | `dining1` | `dumperfr` |
| 5 | TINY TREEHOUSE | `treemap2` | `jeepfram` |
| 6 | PLATE HOP | `kitchen1` | `porschef` |
| 7 | WINDY WILLOWS | `treemap3` | `jeepfram` |
| 8 | COB CHALLENGE | `dining2` | `dumperfr` |
| 9 | ROLLER COASTER | `decorat2` | `convertf` |
| 10 | JELLY JITTERS | `dining3` | `dumperfr` |
| 11 | ATV ACTION | `garden1` | `atvframe` |
| 12 | UPS N DOWNS | `decorat3` | `convertf` |
| 13 | GARDEN JUMPS | `garden2` | `atvframe` |
| 14 | FROSTY RECEPTION | `garden3` | `atvframe` |
| 15 | WATER CHASE | `garden4` | `hoverfra` |
| 16 | TRAINING CAMP | `garden5` | `atvframe` |
| 17 | PRO HOVERCRAFT | none | `hoverfra` |
| 18 | BALL CHASE | `pooltab1` | `lemansfr` |
| 19 | POOL SLALOM | `pooltab2` | `minilema` |
| 20 | CUE CAPERS | `pooltab3` | `lemansfr` |
| 21 | BALL BONANZA | `pooltab4` | `lemansfr` |
| 22 | PIANO PANIC | `music1` | `monsterf` |
| 23 | MUSICAL HITS | `music2` | `monsterf` |
| 24 | IN A SPIN | `music3` | `monsterf` |
| 25 | SAND CASTLES | `beach1` | `buggyfra` |
| 26 | BURY MY BODY | `beach2` | `buggyfra` |
| 27 | DERVISH DANGER | `beach3` | `buggyfra` |
| 28 | PICNIC PROBLEMS | `beach4` | `buggyfra` |
| 29 | CROSSING CHAOS | `garage1` | `beetlefr` |
| 30 | GARAGE GAMES | `garage2` | `minilema` |
| 31 | TURBO BLAST | `garage3` | `beetlefr` |
| 32 | UNUSED | none | `copterfr` |
| 33 | TOASTER TROUBLE | `kitchen2` | `porschef` |
| 34 | FERRY FIASCO | `kitchen3` | `porschef` |
| 35 | LIGHTS OUT! | `cellar1` | `4wdframe` |
| 36 | BASEMENT BUMPS | `cellar2` | `4wdframe` |
| 37 | CEILING CIRCUITS | `attic1` | `4wdframe` |
| 38 | ATTIC ANTICS | `attic2` | `4wdframe` |
| 39 | BATHTUB BURNOFF | `bath1` | `dragster` |
| 40 | RIM RUNNERS | `bath2` | `dragster` |
| 41 | PINBALL PURSUIT | `pinball2` | `indyfram` |
| 42 | TURBO TURNS | `decorat4` | `convertf` |
| 43 | RAPID RESULTS | `rapids1` | `boatfram` |
| 44 | STREAM STRUGGLE | `rapids1` | `boatfram` |
| 45 | PIPE PATIENCE | `copter1c` | `copterfr` |
| 46 | BRICKS N TREES | `copter2t` | `copterfr` |
| 47 | VICE SQUAD | `worksho1` | `rallyfra` |
| 48 | DRILLER KILLER | `worksho2` | `rallyfra` |
| 49 | CHAINSAW CHASE! | `worksho3` | `rallyfra` |
| 50 | TAG GAME 1 | none | `minilema` |
| 51 | TAG GAME 2 | none | `copterfr` |
| 52 | BANKED OVAL | `beach5` | `buggyfra` |
| 53 | UNUSED | none | `copterfr` |
| 54 | UNUSED | none | `jeepfram` |
| 55 | 3 WINS BONUS! | `bonus1tr` | `bonuscar` |
| 56 | 3 WINS BONUS! | `bonus2be` | `bonuscar` |
| 57 | 3 WINS BONUS! | `bonus1tr` | `bonuscar` |
| 58 | 3 WINS BONUS! | `bonus2be` | `bonuscar` |
| 59 | 3 WINS BONUS! | `bonus2be` | `bonuscar` |

Six numbers have no map file. 54 is used for courses from the construction kit. 17, 32, 50, 51 and 53 are left over: "PRO HOVERCRAFT" and two "TAG GAME" tracks were
planned but are not in the game. Track 50 still has its picture (`minipool.pcx`), vehicle and small-scale setting, but it is in none of the track lists.

## What each track does

| Track | Map | Objects and rules |
|---|---|---|
| 0 | `treemap4` | four falling platforms; rain and thunder |
| 1, 5 | `treemap1`, `treemap2` | two falling platforms |
| 7 | `treemap3` | four falling platforms; wind and flying leaves |
| 2 | `pinball1` | hole that throws the car out elsewhere |
| 4 | `dining1` | map tiles change when a car starts each of the last two laps |
| 8 | `dining2` | two animated conveyor belts |
| 10 | `dining3` | four conveyor belts and a flashing tile block |
| 9 | `decorat2` | animated tiles |
| 42 | `decorat4` | turn delay 3, 4 or 5 by speed: slower steering above 200 and 400; less smoke |
| 14, 40 | `garden3`, `bath2` | less smoke |
| 18 | `pooltab1` | pockets, one cue, one ball that starts rolling when a car reaches a set place |
| 20 | `pooltab3` | pockets, two cues |
| 21 | `pooltab4` | pockets, two balls rolling up and down |
| 22 | `music1` | piano: 40 keys go down and play under the cars |
| 23 | `music2` | two mallets play a tune and hit cars |
| 24 | `music3` | record player: the record carries cars around |
| 25 | `beach1` | track edges crumble as cars pass; flags, sand ramps |
| 26 | `beach2` | ten wiggling toes, flags, sand ramps |
| 27 | `beach3` | two whirlwinds; map tiles change by lap |
| 28 | `beach4` | one flag |
| 29 | `garage1` | two crossings with traffic lights and slot cars |
| 6 | `kitchen1` | hot surface; glowing hob rings |
| 33 | `kitchen2` | hot surface; two toasters whose four slices of toast tremble |
| 34 | `kitchen3` | platform that carries cars across a gap |
| 35 | `cellar1` | steam from eight cracks in the pipes |
| 43, 44 | `rapids1` | current, animated water, leaves |
| 45, 46 | `copter1c`, `copter2t` | rotors; all cars fly at height 6 |
| 47 | `worksho1` | two vices |
| 48 | `worksho2` | two drills |
| 49 | `worksho3` | the running chains of two chainsaws named "THE BEAST", with flying chips ★. They are only drawn; the damage comes from the [surface codes](physics.md) |
| 54 | construction kit | weather: value 2 at `0xb0364` gives wind, 3 gives rain |

Tracks 52, 56, 58 and 59 (`beach5`, bonus) only set two display flags. All other tracks, including
`pinball2`, have no code of their own.

## The mechanisms

**Falling platforms** (surfaces `38h`-`3Bh`, one platform each). While a car touches the pad a
counter rises by 1 per frame per car and falls by 1 every 4 frames. At 9 the platform breaks: the
wooden disc shrinks in 6 steps, and from then on the pad is a hole for the rest of the race ✓. A
single car standing still falls after 29 frames ✓★. Platforms never break in time trials.

**Pockets and the pinball hole** also use surface `38h`: their start values mark platform 1 as
already broken, so the pad is always a hole. The track code catches the falling car, holds it, and
throws it out at speed 384 in a fixed direction.

| Track | Wait (frames) | Exit X, Y |
|---|---|---|
| `pinball1` | 100 ✓★ | 770, 2456 ✓★ |
| `pooltab1` | 100 ✓★ | 214, 1266 ✓★ |
| `pooltab3` | 130 ✓ | 1544, 1812 ✓ |
| `pooltab4` | 90 ✓ | 246, 1124 ✓ |

With more than one player the pocket is a shortcut: when the first wait ends, cars that are not in
a pocket are out of the round ★. What follows depends on how many cars are left:

- **One car left:** the round is over and that car has won. With two players this always happens, so
  nobody is ever launched.
- **Two or more left** (three or four players): they wait about 70 frames more at the exit and are then launched.

**Hot surface** (`44h`): a car that stays on it for more than 20 frames in a row explodes, on frame
21 ✓★. Leaving the surface resets the count.

**Record player.** On surface `38h` the position becomes an angle (512 steps) and a radius around
1200, 208. The car turns 4 steps per frame, one full turn in 128 frames ✓. Leaving the record throws the car off
at speed 384 ✓.

**Balls, cues, mallets, drills, slot cars and vices** compare their position with each car directly;
they do not use surface codes.

| Object | Effect on a car |
|---|---|
| Cue | turned around, speed at least 200 |
| Pool ball | random direction away from the ball, speed 448 |
| Mallet, when down | vertical speed 8, random direction, speed 200 |
| Drill | turned around, speed plus 32, vertical speed 4 |
| Slot car, moving | random direction, speed 384 |
| Slot car, stopped | turned around, speed at least 200 |
| Vice | pushed back, speed 256 ✓ |
| Whirlwind | vertical speed 25, speed 64, spins for 50 frames |

**Traffic lights.** A car reaching a set place starts a cycle of 22 steps of 16 frames. The slot cars drive
while the road light is green for them and red for the players.

**Kitchen platform.** It starts after a car has been on it for 50 frames, moves 1 pixel per frame
and takes the car along, and returns when empty. A car over the gap falls.

**Crumbling beach.** 20 edge pieces move inwards one pixel at a time, up to 16 pixels, while cars are near. When
certain pieces have moved 6 pixels, the collision map changes there.

**Wind** (`wind_x`, `wind_y`): a small push, proportional to speed. It changes the direction of
travel by about 4 of 1024 steps in 64 frames when driving right at full speed ✓; the speed stays the same.

**Rapids** (`river_current`): boats drift down the map by 1 pixel per frame, even when standing
still ✓★. Surface `3Dh` adds 3 more. Bounces keep a minimum speed of 96 or 128.

**Helicopters** have height 6 while they are updated and 0 afterwards ✓. Surface effects only work
at height 0, so they ignore the surface codes. The sprite sheet still has the text "Use UP & DOWN to change
height", a feature the track code does not have.

**Toast** (`kitchen2`, `0x3e2f4`). Four slices of 112×24 pixels in two toasters. Each moves 1 pixel to the right and back every 8 frames; the lower slice of each toaster is 3 frames
ahead of the upper one. Only decoration.

**Steam** (`cellar1`, `0x41598`). Eight fixed places, all at a crack in a pipe. A puff has 8 pictures of 4 frames each and is shown twice, then there is a pause of 64 frames.
Each crack is 32 frames apart from the next, so four are steaming at any time. Only decoration.

Both seen in the running game ★.

## Bugs in the original game

- **`pinball1`, three or four players, two or more cars in the hole ★:** the launch code tests the timer of
  car 1 for the values 2 and 4 instead of testing the timers of cars 2 and 4 (`0x3f375`, `0x3f407`).
  - Car 1 **not** in the hole: cars 2 and 4 are not launched. They finish their fall and are put back
    near the plunger, standing still. With cars 3 and 4 in the hole, car 3 was launched and car 4 lost the round.
  - Car 1 in the hole: cars 2 and 4 are launched when car 1's timer reaches 2 and 4, wherever they
    are. A car that was already out of the round comes back onto the track this way.
- **`pooltab1`, `pooltab3`, `pooltab4`, three players ✓:** if car 1 is the second car out, the pocket code
  does not end the round and overwrites `round_first_out`. An `OR AX,AX` is missing at
  `0x3b185`, `0x3bfc7` and `0x3cb15`. On `pooltab1` ★ the last car was launched and the round went on: it had not
  ended after more than 1,000 frames with that car standing still. `check_round_won` does not help,
  because it only lets a leader win who is off the screen, and the camera now follows that one car.
  Finishing the laps does not help either ★: with three or four single players the game counts laps only for cars 1 and 2, and nothing checks them
  (`check_race_finished` is called only for one player and for teams). In our second try the round was still going after 1,200 frames.
- **`pinball1`, three players ★:** the same `OR AX,AX` is missing for car 2 (`0x3f146`), so cars 1 and 2 going
  out together does not end the round. Here the damage was small: `check_round_won` ended the round
  11 frames after car 3 was launched, and car 3 won. `round_first_out` was overwritten with 2.
- **`cellar1`:** the vertical wrap uses the map width instead of the height (`0x415e0`). The width is always 0, see
  [graphics.md](graphics.md#bugs-and-oddities), so nothing wraps.
- The wind sound on `treemap3` stays at one pitch, see [sound.md](sound.md#bugs-in-the-original).

## Unfinished features left in the game

- **Spinning on `garage2` (track 30).** On surface `3Eh`, this track has its own case: above speed 150 it sets the
  spin timer (`0x81005`) to speed / 16 and stores the travel angle (`0x81017`) and the speed (`0x81029`). It can never
  run: the map has no `3Eh` square, and the track has no code of its own that could change that. Nothing in the program
  reads the stored angle and speed, and only `beach3` counts the spin timer down. The track's four start values are all 0.
- **The round bumpers on `pinball1` and `pinball2`.** Both tracks share one list of start values. After four words it
  holds 11 entries of X, Y and 0, one for each of the 11 bumpers on the map (47, 46 pixels up and left of the
  bumper's centre). No code reads them, so the bumpers are ordinary walls. The 0 was probably meant as a counter.
- **Moving flippers on the pinball tracks.** `SPRITES/PINBALLS.PCX` holds flippers in two positions, and both tracks load it.
  The code for `pinball1` draws no sprites and `pinball2` has no code, so the flippers seen in the race are only part of the map.

Left over, without any effect: the flag `0x816df`, which the beach tracks, the bonus tracks and the race set-up write. The program contains no code that reads it. (`0x65ca8`, set together with it,
stops the background pattern from moving.)

## Checks in the running game

Done on 24 December 2026 with a copy of the game in dosbox-automation and
[tools/dosbox_race.py](tools/dosbox_race.py). The tracks were loaded and run by the game itself, but
some things were forced by writing to memory:

- the track number, before the track was loaded;
- the car positions: cars were put into the hole, on the pad and so on, not driven there;
- `pooltab1`: car 2 was marked as out (`car_state` 49h, `round_first_out` 2), and the "left behind" rule was
  paused while the cars were moved (`0x81627`, a countdown that `check_round_won` waits for);
- falling platform: `car_progress` was copied from a computer car that had just passed the platform.

| Case | Result |
|---|---|
| `pinball1`, one player | 100 frames, then launched from 770, 2456 at speed 384 |
| `pinball1`, two players, car 2 in the hole | round over after 100 frames, car 2 wins, no launch |
| `pinball1`, four players, cars 2 + 4 | neither launched |
| cars 3 + 4 | car 3 launched, car 4 not; car 3 wins |
| cars 1 + 3 | both launched; cars 2 and 4, already out, launched too |
| cars 1 + 2 | both launched; car 4, already out, launched too |
| `pinball1`, three players, car 3 in the hole | round not ended by the pocket code, but 11 frames after the launch |
| `pooltab1`, three players, car 2 out, then car 1 | round not ended, `round_first_out` changes from 2 to 1 |
| the same, then the laps of car 3 set to finished | round still going 1,240 frames after the pocket |
| car 1 out, then car 2 | round ends at once, car 3 wins (correct) |
| `rapids1` | 94 pixels down in 95 frames, 95 in 95 on a second run |
| `kitchen1`, surface `44h` | explodes 21 frames after contact, in two runs |
| `treemap1`, platform | falls 29 frames after contact |
| `worksho3`, `cellar1`, `kitchen2` | chains, a puff of steam and the slices of toast seen in pictures |

Not checked in the running game: everything without a ★.

**To repeat it:** `dosbox-test/` in the project folder holds the game copy (`c/`) and the files from the CD's data
track (`cd/`). Mount them with `mount c <path>/c` and `mount d <path>/cd -t cdrom`; as a plain folder, drive
D does not work, because the game wants a CD drive with no free space. The live addresses were the
Ghidra addresses plus `1CE000h` for data and `1D9000h` for code.
