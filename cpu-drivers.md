# CPU drivers

How the computer drives, and what is wrong with it. Statements marked ✓ were checked by running the game's own
code in Ghidra's emulator with [tools/CpuDriverTest.java](tools/CpuDriverTest.java) (21 checks, all pass). The rest is from
reading the code. ★ means measured in a real race in DOSBox with [tools/cpu_live.py](tools/cpu_live.py): we stopped the game at the end of 900 decisions of three CPU cars on
`garden5`, and the rules below gave the same error and the same keys every time.

## In short

- CPU cars use the **same physics** as you: they only produce key presses (`controls_p2` to `controls_p4`).
- They have no view of the road ahead or of other cars. Each tick they read **one** value under the middle of the car: the direction to drive there.
- **There is no catching up.** The values are loaded before the race and nothing changes them according to positions. A CPU car does not
  wait for you or speed up behind you.
- **Drivers have no character.** How well a car drives depends on the race and on its place in the table, not on who drives it.

CPU cars exist only in one player modes: challenge, head to head, super league and the demo. In the challenge and league the
player changes starting places with car 3.

## The direction map

`get_map_direction` (`0x35abb`) reads the second layer of the [direction map](file-formats.md#direction-maps-maps1plmaps) at the car's
centre, one value per tile of 32×32 pixels:

| Value | Meaning |
|---|---|
| 1-32 | drive in direction 0-31 |
| 33-64 | the same, and let go of the accelerator above speed 160 ✓. On the helicopter tracks 45 and 46: press down instead of up ✓ |
| 0 | no direction: not part of the road |

**On a tile with 0 the car explodes** ✓ and reappears on the road, unless it stands on a special surface such as a slope ✓. This is
how CPU cars get back after leaving the course. Car 1 in the demo explodes there on any surface.

## Choosing the keys

`cpu_choose_controls` (`0x358e4`), once per tick. The control bits: `10h` accelerate, `40h` brake, `04h` left, `08h` right, `01h` and `02h` up and down
(they only matter for helicopters).

1. Start with accelerate and up.
2. **Error** = wanted direction − current direction, the short way round (1024 = full circle). On the ground the current direction is the one the car
   really *moves* in, so it steers against sliding. In the air it is the one it points to.
3. Error positive or zero: right. Negative: left ✓.
4. Only above the speed **Brake from** ★:
   - if the error is larger than half of (**Brake limit** − speed): stop accelerating and brake ✓. So the faster the car, the smaller the error that makes it brake;
   - otherwise, if the last error minus this one is more than 10: stop accelerating ✓. To the right this means that the error is shrinking.
5. If the car already points in the wanted direction and the error is below **Steering**: do not steer ✓★. If it is larger, the car keeps turning ✓.
6. If the wanted direction is not exactly up, right, down or left and the speed is above **Bend speed**: stop accelerating ✓★. Only one case is left out: the car already points
   in the wanted direction, but the error is **Steering** or more.

   In points 4 to 6 the error keeps its **sign**: to the left it is negative. This is a bug with visible effects, see [below](#bugs).
7. If the car moves almost backwards (more than about 124° from where it points): only accelerate, whatever was decided before ✓.

After a collision, a CPU car presses nothing for 8 ticks, in head to head for 16 (`0x8265b`), counted again from every hit.

During the start countdown nothing is pressed. A car that has finished presses nothing and loses 4 speed per tick until it stops. If the race was won early (see [below](#early-win)), all CPU cars brake ★.

## Early win

In challenge races 1 to 10 there is a hidden time limit. If you finish the **first lap in first place** within it, the race is won at once (`0x34911`,
table `0x7d1c0`):

| Race | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| Seconds | 14.0 | 19.0 | 20.0 | 15.0 | 25.5 | 23.0 | 15.0 | 31.0 | 16.0 | 33.0 |

It counts as a first place. From race 11 on, and in head to head and the league, there is no such rule. Tried on race 1 by setting the clock at the end of the first lap ★: 13.98 s wins ("Super Lap! Auto Winner!"), 14.02 s does not, and 13.98 s in second place does not. Exactly
14.00 s wins too.

## Bugs

- **CPU cars never brake for left turns** ★. The code wants to use the size of the error without its sign, but the test is wrong: `MOV AX,[error]` is followed by `JNS`
  (`0x359c6`, and again for the last error at `0x359d1`). `MOV` does not set the flags, so the sign is never removed. To the left the error stays negative, and then
  - it is never larger than the limit, so the car does not brake;
  - it is always below **Steering**, so the car stops steering as soon as it points the right way, however much it still slides;
  - the accelerator is let go when the error to the left *grows* by more than 10, not when it shrinks.

  In our 900 decisions the brake was used 12 times, always to the right. The missing test in the [league table](menus.md#bugs) is the same kind of mistake.
- **Too fast to brake** ✓. The brake test halves (Brake limit − speed) as a number without sign. Above the limit the result is negative and becomes about 32,000, so
  no error is large enough: the car does **not brake at all**, just when it is fastest. For example, with limit 284 an error of 22° brakes at speed 284 but not at 286,
  and even 90° does not brake at 340. It can only happen to cars whose top speed is above the limit:

  | Race | Car | Top speed | Limit |
  |---|---|---|---|
  | Challenge 2, `worksho2` | Davey | 392 | 384 |
  | Challenge 4, `pinball2` | Hen | 376 | 284 |
  | Challenge 12, `decorat2` | Jethro | 396 | 384 |
  | League 3.3, `music3` | car 4 | 284 | 220 |
  | Head to head 4, `pinball2` | Hen | 360 | 284 |

- **One tick of driving while stunned** ✓. The wait after a collision counts down to 0, but at exactly 6 the code goes on and drives normally for that one tick.
- **Bad tiles.** 31 tiles hold values above 64, see [file-formats.md](file-formats.md#bugs-and-left-overs). 29 of them act like 0; two (`GARDEN2`, `GARDEN6`) give a
  usable direction, but with the "let go" meaning and without point 5.
- **Head to head loads two more cars** than exist, from the next two entries of the table. No effect, as these cars are not in the race.

## The values

Each car has nine words. The first five are the same as for the player's car ([physics.md](physics.md#vehicle-values)), the other four are used above.
`cpu_params` (`0x816cf`) points to them. The demo's car 1 drives with the last four values of car 2.

### Challenge

| Race | Car | Accel. | Drag | Grip | Top speed | Turn delay | Brake from | Brake limit | Bend speed | Steering |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 `garden5` | Davey | 10 | 6 | 40 | 304 | 4 | 300 | 384 | 268 | 24 |
|  | Walter | 9 | 6 | 40 | 160 | 4 | 175 | 288 | 256 | 24 |
|  | Suelee | 11 | 6 | 40 | 256 | 4 | 200 | 320 | 256 | 24 |
| 2 `worksho2` | Davey | 10 | 4 | 30 | 392 | 3 | 250 | 384 | 352 | 24 |
|  | Hen | 10 | 4 | 30 | 280 | 3 | 200 | 384 | 352 | 24 |
|  | Edina | 10 | 4 | 30 | 218 | 3 | 200 | 384 | 352 | 24 |
| 3 `beach1` | Dwayne | 10 | 6 | 40 | 300 | 3 | 200 | 384 | 232 | 24 |
|  | Jethro | 10 | 6 | 40 | 236 | 3 | 200 | 384 | 256 | 24 |
|  | Walter | 10 | 6 | 40 | 180 | 3 | 200 | 384 | 256 | 24 |
| 4 `pinball2` | Hen | 12 | 4 | 40 | 376 | 3 | 200 | 284 | 384 | 32 |
|  | Maria | 11 | 4 | 40 | 308 | 3 | 200 | 384 | 352 | 32 |
|  | Edina | 10 | 4 | 40 | 248 | 3 | 200 | 484 | 320 | 32 |
| 5 `dining2` | Suelee | 10 | 4 | 40 | 220 | 4 | 200 | 384 | 224 | 8 |
|  | Maria | 10 | 4 | 40 | 258 | 4 | 200 | 384 | 224 | 8 |
|  | Davey | 10 | 4 | 40 | 190 | 4 | 200 | 384 | 224 | 8 |
| 6 `attic1` | Bruno | 9 | 4 | 50 | 344 | 3 | 300 | 484 | 140 | 24 |
|  | Maria | 9 | 4 | 50 | 278 | 3 | 250 | 484 | 304 | 24 |
|  | Walter | 9 | 4 | 50 | 234 | 3 | 250 | 484 | 304 | 24 |
| 7 `garage2` | Jethro | 10 | 4 | 40 | 600 | 3 | 400 | 640 | 500 | 24 |
|  | Edina | 10 | 4 | 40 | 494 | 3 | 350 | 704 | 400 | 24 |
|  | Walter | 10 | 4 | 40 | 374 | 3 | 400 | 768 | 496 | 24 |
| 8 `garden1` | Davey | 9 | 6 | 40 | 270 | 4 | 275 | 388 | 316 | 24 |
|  | Maria | 11 | 6 | 40 | 278 | 4 | 300 | 388 | 316 | 24 |
|  | Cherry | 10 | 6 | 40 | 310 | 4 | 375 | 388 | 316 | 24 |
| 9 `cellar1` | Dwayne | 10 | 4 | 50 | 394 | 3 | 350 | 512 | 350 | 24 |
|  | Maria | 10 | 4 | 50 | 320 | 3 | 150 | 512 | 310 | 24 |
|  | Jethro | 10 | 4 | 50 | 344 | 3 | 300 | 512 | 320 | 24 |
| 10 `pooltab4` | Walter | 10 | 4 | 30 | 410 | 3 | 200 | 512 | 320 | 32 |
|  | Maria | 10 | 4 | 30 | 430 | 3 | 250 | 512 | 336 | 32 |
|  | Suelee | 10 | 4 | 30 | 484 | 3 | 300 | 640 | 352 | 32 |
| 11 `dining1` | Hen | 10 | 4 | 40 | 234 | 4 | 400 | 384 | 248 | 8 |
|  | Emile | 10 | 4 | 40 | 258 | 4 | 350 | 384 | 258 | 8 |
|  | Davey | 10 | 4 | 40 | 216 | 4 | 300 | 384 | 248 | 8 |
| 12 `decorat2` | Cherry | 8 | 4 | 30 | 412 | 3 | 300 | 512 | 352 | 32 |
|  | Jethro | 8 | 4 | 20 | 396 | 3 | 240 | 384 | 255 | 32 |
|  | Suelee | 8 | 4 | 20 | 406 | 3 | 250 | 448 | 384 | 32 |
| 13 `beach2` | Jeremy | 10 | 6 | 40 | 324 | 3 | 300 | 384 | 320 | 24 |
|  | Hen | 10 | 6 | 40 | 218 | 3 | 200 | 384 | 320 | 24 |
|  | Cherry | 10 | 6 | 40 | 252 | 3 | 250 | 384 | 320 | 24 |
| 14 `music1` | Jethro | 10 | 6 | 30 | 324 | 4 | 350 | 384 | 244 | 24 |
|  | Bruno | 10 | 6 | 30 | 324 | 4 | 500 | 512 | 324 | 24 |
|  | Dwayne | 10 | 6 | 30 | 320 | 4 | 300 | 384 | 276 | 24 |
| 15 `bath1` | Delorac | 10 | 4 | 30 | 520 | 3 | 400 | 576 | 520 | 24 |
|  | Hen | 10 | 4 | 30 | 422 | 3 | 300 | 700 | 512 | 24 |
|  | Suelee | 10 | 4 | 30 | 512 | 3 | 300 | 576 | 512 | 24 |
| 16 `beach5` | Delorac | 12 | 6 | 40 | 448 | 3 | 300 | 576 | 440 | 32 |
|  | Cherry | 12 | 6 | 40 | 428 | 3 | 200 | 500 | 420 | 32 |
|  | Dwayne | 12 | 6 | 40 | 400 | 3 | 200 | 500 | 350 | 32 |
| 17 `treemap1` | Emile | 10 | 4 | 30 | 374 | 4 | 250 | 448 | 280 | 24 |
|  | Bruno | 10 | 4 | 30 | 384 | 4 | 300 | 512 | 380 | 24 |
|  | Suelee | 10 | 4 | 30 | 380 | 4 | 200 | 384 | 200 | 24 |
| 18 `worksho1` | Davey | 11 | 4 | 50 | 394 | 3 | 300 | 448 | 384 | 24 |
|  | Hen | 11 | 4 | 50 | 364 | 3 | 300 | 448 | 384 | 24 |
|  | Bruno | 11 | 4 | 50 | 400 | 3 | 350 | 448 | 384 | 24 |
| 19 `music2` | Cherry | 10 | 6 | 30 | 292 | 4 | 150 | 300 | 184 | 24 |
|  | Emile | 10 | 6 | 30 | 300 | 4 | 400 | 400 | 230 | 24 |
|  | Spider | 10 | 6 | 30 | 318 | 4 | 400 | 400 | 240 | 24 |
| 20 `kitchen2` | Violet | 12 | 4 | 50 | 390 | 4 | 350 | 512 | 330 | 24 |
|  | Emile | 12 | 4 | 50 | 304 | 4 | 300 | 640 | 340 | 24 |
|  | Bruno | 12 | 4 | 50 | 335 | 4 | 250 | 512 | 335 | 24 |
| 21 `pooltab1` | Spider | 10 | 4 | 40 | 474 | 3 | 300 | 640 | 448 | 24 |
|  | Jeremy | 10 | 4 | 40 | 364 | 3 | 200 | 512 | 448 | 24 |
|  | Violet | 10 | 4 | 40 | 462 | 3 | 250 | 512 | 448 | 24 |
| 22 `garage1` | Delorac | 10 | 4 | 40 | 296 | 3 | 450 | 512 | 384 | 24 |
|  | Violet | 10 | 4 | 40 | 384 | 3 | 250 | 512 | 384 | 24 |
|  | Lisa | 10 | 4 | 40 | 304 | 3 | 350 | 512 | 384 | 24 |
| 23 `decorat3` | Lisa | 10 | 4 | 11 | 354 | 4 | 200 | 390 | 254 | 32 |
|  | Delorac | 10 | 4 | 10 | 342 | 4 | 180 | 360 | 240 | 32 |
|  | Spider | 10 | 4 | 10 | 332 | 4 | 160 | 340 | 224 | 32 |
| 24 `copter2t` | Spider | 6 | 1 | 30 | 216 | 3 | 350 | 384 | 256 | 24 |
|  | Lisa | 6 | 1 | 30 | 212 | 3 | 300 | 384 | 256 | 24 |
|  | Delorac | 6 | 1 | 30 | 192 | 3 | 250 | 384 | 256 | 24 |
| 25 `treemap3` | Spider | 10 | 4 | 50 | 396 | 4 | 300 | 548 | 396 | 24 |
|  | Lisa | 10 | 4 | 50 | 362 | 4 | 300 | 548 | 326 | 24 |
|  | Jeremy | 10 | 4 | 50 | 296 | 4 | 300 | 548 | 326 | 24 |

If you play one of the three drivers, the substitute takes that place and its values: 1 Maria, 2 Jethro, 3 Davey, 4 Walter, 5 Dwayne, 6 Edina, 7 Suelee, 8 Hen, 9 Emile, 10 Dwayne, 11 Cherry, 12 Bruno, 13 Delorac, 14 Emile, 15 Jeremy, 16 Lisa, 17 Spider, 18 Cherry, 19 Bruno, 20 Lisa, 21 Suelee, 22 Cherry, 23 Jeremy, 24 Jeremy, 25 Violet.

### Super league

The table starts at `0x77dd2`, 16 entries of 14 bytes in the same layout. Group 1 is the top division; you start in group 4. Cars 2 to 4 are the other three drivers of your division.

| Group, race | Car | Accel. | Drag | Grip | Top speed | Turn delay | Brake from | Brake limit | Bend speed | Steering |
|---|---|---|---|---|---|---|---|---|---|---|
| 1.1 `garage3` | 2 | 11 | 4 | 50 | 400 | 3 | 250 | 512 | 384 | 32 |
|  | 3 | 11 | 4 | 50 | 416 | 3 | 350 | 512 | 400 | 32 |
|  | 4 | 11 | 4 | 50 | 512 | 3 | 450 | 576 | 496 | 24 |
| 1.2 `copter1c` | 2 | 6 | 1 | 30 | 216 | 3 | 350 | 384 | 216 | 24 |
|  | 3 | 6 | 1 | 30 | 200 | 3 | 300 | 384 | 200 | 24 |
|  | 4 | 6 | 1 | 30 | 184 | 3 | 250 | 384 | 168 | 24 |
| 1.3 `pinball1` | 2 | 12 | 4 | 60 | 432 | 3 | 350 | 512 | 424 | 32 |
|  | 3 | 12 | 4 | 60 | 396 | 3 | 300 | 484 | 384 | 32 |
|  | 4 | 12 | 4 | 60 | 424 | 3 | 350 | 512 | 408 | 32 |
| 1.4 `treemap4` | 2 | 10 | 4 | 50 | 308 | 4 | 250 | 512 | 308 | 24 |
|  | 3 | 10 | 4 | 50 | 388 | 4 | 400 | 480 | 388 | 24 |
|  | 4 | 10 | 4 | 50 | 392 | 4 | 300 | 512 | 392 | 24 |
| 2.1 `attic2` | 2 | 10 | 4 | 50 | 342 | 3 | 350 | 512 | 320 | 24 |
|  | 3 | 10 | 4 | 50 | 336 | 3 | 300 | 448 | 304 | 24 |
|  | 4 | 10 | 4 | 50 | 308 | 3 | 300 | 512 | 280 | 24 |
| 2.2 `dining3` | 2 | 10 | 4 | 40 | 232 | 4 | 400 | 384 | 216 | 24 |
|  | 3 | 10 | 4 | 40 | 224 | 4 | 300 | 384 | 204 | 24 |
|  | 4 | 10 | 4 | 40 | 214 | 4 | 300 | 384 | 198 | 24 |
| 2.3 `beach4` | 2 | 10 | 6 | 40 | 288 | 3 | 200 | 320 | 256 | 24 |
|  | 3 | 10 | 6 | 40 | 232 | 3 | 200 | 300 | 216 | 24 |
|  | 4 | 10 | 6 | 40 | 212 | 3 | 200 | 280 | 180 | 24 |
| 2.4 `kitchen1` | 2 | 12 | 4 | 50 | 400 | 4 | 300 | 640 | 370 | 24 |
|  | 3 | 12 | 4 | 50 | 380 | 4 | 250 | 448 | 330 | 24 |
|  | 4 | 12 | 4 | 50 | 380 | 4 | 150 | 384 | 270 | 24 |
| 3.1 `pooltab3` | 2 | 10 | 4 | 40 | 448 | 3 | 400 | 640 | 384 | 32 |
|  | 3 | 10 | 4 | 40 | 376 | 3 | 250 | 512 | 328 | 32 |
|  | 4 | 10 | 4 | 40 | 424 | 3 | 200 | 512 | 352 | 32 |
| 3.2 `rapids1` | 2 | 6 | 3 | 28 | 218 | 3 | 150 | 384 | 216 | 24 |
|  | 3 | 6 | 3 | 28 | 212 | 3 | 150 | 384 | 212 | 24 |
|  | 4 | 6 | 3 | 32 | 228 | 3 | 150 | 384 | 224 | 24 |
| 3.3 `music3` | 2 | 10 | 6 | 30 | 304 | 4 | 300 | 384 | 300 | 24 |
|  | 3 | 10 | 6 | 30 | 284 | 4 | 200 | 320 | 184 | 24 |
|  | 4 | 10 | 6 | 30 | 284 | 4 | 150 | 220 | 100 | 24 |
| 3.4 `decorat1` | 2 | 10 | 4 | 15 | 360 | 4 | 400 | 544 | 276 | 32 |
|  | 3 | 10 | 4 | 14 | 356 | 4 | 360 | 350 | 270 | 32 |
|  | 4 | 10 | 4 | 15 | 352 | 4 | 400 | 400 | 264 | 32 |
| 4.1 `treemap2` | 2 | 10 | 4 | 30 | 352 | 4 | 300 | 548 | 320 | 24 |
|  | 3 | 10 | 4 | 30 | 308 | 4 | 400 | 480 | 280 | 24 |
|  | 4 | 10 | 4 | 30 | 254 | 4 | 300 | 512 | 256 | 24 |
| 4.2 `garden2` | 2 | 12 | 6 | 40 | 324 | 4 | 300 | 420 | 320 | 24 |
|  | 3 | 12 | 6 | 40 | 268 | 4 | 375 | 488 | 256 | 24 |
|  | 4 | 12 | 6 | 40 | 288 | 4 | 300 | 488 | 264 | 24 |
| 4.3 `bath2` | 2 | 10 | 4 | 30 | 512 | 3 | 300 | 576 | 512 | 24 |
|  | 3 | 10 | 4 | 30 | 448 | 3 | 150 | 512 | 448 | 24 |
|  | 4 | 10 | 4 | 30 | 512 | 3 | 300 | 704 | 512 | 24 |
| 4.4 `worksho3` | 2 | 10 | 4 | 30 | 372 | 3 | 250 | 384 | 352 | 24 |
|  | 3 | 10 | 4 | 30 | 344 | 3 | 200 | 384 | 344 | 24 |
|  | 4 | 10 | 4 | 30 | 312 | 3 | 150 | 352 | 288 | 24 |

### Head to head

Tracks and opponents as in the challenge.

| Race | Accel. | Drag | Grip | Top speed | Turn delay | Brake from | Brake limit | Bend speed | Steering |
|---|---|---|---|---|---|---|---|---|---|
| 1 `garden5` | 11 | 6 | 40 | 224 | 4 | 200 | 320 | 256 | 24 |
| 2 `worksho2` | 10 | 4 | 30 | 352 | 3 | 250 | 384 | 352 | 24 |
| 3 `beach1` | 10 | 6 | 40 | 272 | 3 | 200 | 384 | 232 | 24 |
| 4 `pinball2` | 12 | 4 | 40 | 360 | 3 | 200 | 284 | 384 | 32 |
| 5 `dining2` | 10 | 4 | 40 | 242 | 4 | 200 | 384 | 224 | 8 |
| 6 `attic1` | 9 | 4 | 50 | 320 | 3 | 300 | 484 | 140 | 24 |
| 7 `garage2` | 10 | 4 | 40 | 482 | 3 | 350 | 704 | 400 | 24 |
| 8 `garden1` | 10 | 6 | 40 | 302 | 4 | 375 | 388 | 316 | 24 |
| 9 `cellar1` | 10 | 4 | 50 | 340 | 3 | 300 | 512 | 320 | 24 |
| 10 `pooltab4` | 10 | 4 | 30 | 484 | 3 | 300 | 640 | 352 | 32 |
| 11 `dining1` | 10 | 4 | 40 | 248 | 4 | 350 | 384 | 248 | 8 |
| 12 `decorat2` | 8 | 4 | 20 | 412 | 3 | 250 | 448 | 384 | 32 |
| 13 `beach2` | 10 | 6 | 40 | 324 | 3 | 300 | 384 | 320 | 24 |
| 14 `music1` | 10 | 6 | 30 | 324 | 4 | 500 | 512 | 324 | 24 |
| 15 `bath1` | 10 | 4 | 30 | 520 | 3 | 400 | 576 | 520 | 24 |
| 16 `beach5` | 12 | 6 | 40 | 448 | 3 | 300 | 576 | 440 | 32 |
| 17 `treemap1` | 10 | 4 | 30 | 388 | 4 | 300 | 512 | 388 | 24 |
| 18 `worksho1` | 11 | 4 | 50 | 400 | 3 | 350 | 448 | 384 | 24 |
| 19 `music2` | 10 | 6 | 30 | 318 | 4 | 400 | 400 | 240 | 24 |
| 20 `kitchen2` | 12 | 4 | 50 | 400 | 4 | 350 | 512 | 360 | 24 |
| 21 `pooltab1` | 10 | 4 | 40 | 474 | 3 | 300 | 640 | 448 | 24 |
| 22 `garage1` | 10 | 4 | 40 | 384 | 3 | 250 | 512 | 384 | 24 |
| 23 `decorat3` | 10 | 4 | 11 | 354 | 4 | 200 | 390 | 254 | 32 |
| 24 `copter2t` | 6 | 1 | 30 | 216 | 3 | 350 | 384 | 256 | 24 |
| 25 `treemap3` | 10 | 4 | 50 | 396 | 4 | 300 | 548 | 396 | 24 |
