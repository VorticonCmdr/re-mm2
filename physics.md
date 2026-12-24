# Car physics

How cars move in a race. The formulas come from reading `update_car_motion` (`0x16210`) and the
code around it. The statements marked ✓ were also checked by running the game's own code in Ghidra's
emulator with [tools/CarPhysicsTest.java](tools/CarPhysicsTest.java) (19 checks, all pass).

## Units

- **Time:** one tick is one logic step of the race loop.
- **Speed:** 64 = 1 pixel per tick ✓. The remainder is spread over 8 ticks (`speed_dither_table`).
- **Direction:** 32 steps clockwise, 0 = up. **Angles:** 1024 steps, so one direction step is 32.

## Three directions per car

| Variable | Meaning |
|---|---|
| `car_direction` | where the car points |
| `car_travel_angle` | where it is really moving |
| `car_slide_angle` | follows `car_direction` with a delay: 42 angle steps per tick when slow, 10 at speed 512 and above; two or three times that when far off |

Sliding is the difference between them.

## One tick on the ground

The new velocity is the sum of these vectors:

1. The old speed along `car_travel_angle`, less `grip + speed/128`.
2. `grip - drag + speed/128` along `car_slide_angle`. This turns the movement towards the car's direction.
3. Accelerating: `acceleration` along the direction shown on screen.
4. Braking: 3/4 of `acceleration` backwards. From standstill this reverses, up to about half the top speed ✓.
5. The slope push, if the car is on a slope.

The result is converted back to an angle and a speed, and limited to `car_top_speed`.

Driving straight, this means a gain of `acceleration - drag` per tick ✓, a loss of `drag` when
coasting ✓, and a loss of `drag + 3/4 acceleration` when braking ✓.

**Steering:** `car_direction` changes one step every `car_turn_delay` ticks ✓ and costs half of
`acceleration` in speed. In between, the car is only drawn turned. Steering from a standstill gives
a small push of `4 x acceleration`. A turn into a wall is refused.

**In the air** there is no drag, grip, acceleration or braking; the car keeps its velocity. It can
still be steered. Vertical speed drops by 1 per tick. On landing the car bounces with just under
half the speed, or a quarter on tracks 3, 22, 23 and 24. Walls are ignored from height 14.

## Walls

The movement is mirrored at the wall angle; the car keeps pointing the same way ✓. Hitting a
horizontal or vertical wall costs a quarter of the speed ✓, slanted walls cost nothing extra. The
speed never drops below 60 in a hit.

## Hitting another car

Cars must overlap and be within 6 height units. They **swap velocities** and are pushed apart by
about 49 speed units ✓. A car at 384 hitting one at 100 from behind is left with 55, the other
gets 428, which the next tick limits to its top speed.

**Bug in the game:** if the new angle is exactly 256 (likely also 512 or 768) and the slide angle left
over from the last processed car is smaller, by up to half a turn, `vector_to_angle_speed` divides by the wrong table entry. The car
then gets speed 1024 instead of 55 ✓. The next tick limits that to top speed. It did not happen in
6,000 ticks of simulated random driving without collisions. We have not looked for it in the running game.

## Surface codes

`surface_data` holds 16 codes per map tile, one for each 8x8 pixels.

| Code | Effect |
|---|---|
| `FFh` | normal floor |
| `00h`, `08h`, `10h`, `18h` | slope pushing up, right, down, left. Facing that way adds 5 speed per tick ✓ and up to 128 top speed; facing against it costs 5 ✓ |
| `20h` | straight wall |
| `21h` | hole: the car falls ✓ |
| `22h` | bump: vertical speed `speed/32`, at most 8 ✓ |
| `23h` | ramp: vertical speed `speed/16`, at most 32 ✓ |
| `24h`-`37h` | wall pieces at different angles |
| `38h`-`3Bh` | falling platforms, pool pockets, pinball hole, record: see [tracks.md](tracks.md) |
| `3Ch` | slippery: acceleration 6, drag 1, grip 2 for 50 ticks (5 on track 14) |
| `3Dh` | conveyor: moves the car down the screen |
| `3Eh` | launcher: vertical speed 23, speed 256, random change of angle. Found on tracks 4, 8, 10, 23, 24 and 36. Track 30 has a special case that never runs, see [tracks.md](tracks.md#unfinished-features-left-in-the-game) |
| `3Fh`-`43h` | the car explodes ✓ (`40h`-`43h` only on part of the square) |
| `44h` | hot surface on kitchen tracks: explodes after more than 20 frames ✓ |
| `45h` | limits the speed to 64 ✓ |

The wall check skips this table for map tiles numbered up to `20h`, so those never act as walls.

## `car_state`

| Value | Meaning |
|---|---|
| `00h`-`1Fh` | driving; the direction shown on screen |
| `20h`-`33h` | falling into a hole. In `20h`-`23h` the car still moves 1 pixel per frame in one of eight directions, but not beyond the hole (`0x35d13`); `2Eh`-`33h` is the splash on water tracks |
| `34h`-`3Ah` | out when a round ends. Seen in the running game after a fall: `21h`-`24h`, then `34h`-`3Ah` when the round was over, `33h`, and `42h`-`48h` back on the track |
| `3Bh`-`41h` | exploding. In one player games also set when the car skips too much of the track |
| `42h`-`48h` | reappearing |
| `49h`-`4Fh` | out of the round and already ranked, in games with several players (left behind, or in a hole or pocket). The order is kept in `round_first_out`, `round_second_out`, `round_third_out` |

A car reappears facing the direction stored in bits 8 to 10 of `car_progress`.

## CPU cars

They use the same code, with their own five values from `cpu_params`. How they choose their controls:
[cpu-drivers.md](cpu-drivers.md).

## Vehicle values

From `vehicle_params_table`. The track numbers are listed in [tracks.md](tracks.md#all-track-numbers).

| Sprites | Tracks | Acceleration | Drag | Grip | Top speed | Turn delay |
|---|---|---|---|---|---|---|
| `4wdframe.pcx` | 35, 36, 37 | 10 | 3 | 20 | 352 | 3 |
| `4wdframe.pcx` | 38 | 10 | 3 | 20 | 416 | 3 |
| `atvframe.pcx` | 11, 13, 16 | 12 | 4 | 40 | 320 | 4 |
| `atvframe.pcx` | 14 | 12 | 4 | 18 | 320 | 4 |
| `beetlefr.pcx` | 29 | 10 | 3 | 20 | 384 | 3 |
| `beetlefr.pcx` | 31 | 10 | 3 | 40 | 512 | 3 |
| `boatfram.pcx` | 43 | 6 | 2 | 4 | 256 | 3 |
| `boatfram.pcx` | 44 | 6 | 2 | 4 | 288 | 3 |
| `bonuscar.pcx` | 55, 56, 57, 58, 59 | 7 | 3 | 20 | 256 | 4 |
| `buggyfra.pcx` | 25, 26, 27, 28 | 10 | 4 | 10 | 352 | 3 |
| `buggyfra.pcx` | 52 | 12 | 4 | 10 | 448 | 3 |
| `convertf.pcx` | 3, 9, 12 | 8 | 3 | 5 | 412 | 3 |
| `convertf.pcx` | 42 | 12 | 2 | 20 | 768 | 3 |
| `copterfr.pcx` | 45, 46 | 4 | 1 | 2 | 256 | 3 |
| `dragster.pcx` | 39, 40 | 10 | 3 | 30 | 512 | 3 |
| `dumperfr.pcx` | 4, 8, 10 | 7 | 3 | 20 | 256 | 4 |
| `hoverfra.pcx` | 15, 17 | 6 | 1 | 2 | 364 | 2 |
| `indyfram.pcx` | 2, 41 | 12 | 3 | 30 | 416 | 3 |
| `jeepfram.pcx` | 0 | 9 | 2 | 15 | 368 | 3 |
| `jeepfram.pcx` | 1, 5, 7, 54 | 10 | 3 | 20 | 384 | 4 |
| `lemansfr.pcx` | 18, 20, 21 | 10 | 3 | 20 | 448 | 3 |
| `minilema.pcx` | 19, 30 | 10 | 3 | 20 | 512 | 3 |
| `minilema.pcx` | 50 | 10 | 3 | 20 | 448 | 3 |
| `monsterf.pcx` | 22, 23, 24 | 10 | 3 | 20 | 320 | 4 |
| `porschef.pcx` | 6, 33, 34 | 12 | 3 | 15 | 400 | 3 |
| `rallyfra.pcx` | 47, 48, 49 | 10 | 3 | 15 | 384 | 3 |

Drag and grip explain the feel: the hovercraft (grip 2, drag 1) slides widely, while the ATV
(grip 40) goes almost exactly where it points.

## Extra forces

The extra forces at `0x81671`, `0x81675` and `0x81679` are the wind on `treemap3` and the current on
the rapids; see [tracks.md](tracks.md).
