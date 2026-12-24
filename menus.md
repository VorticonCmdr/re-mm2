# Menus, game modes and rules

How the screens work, what each mode does, how it is scored, and what is wrong with it. Mostly from
reading the code. ★ means also seen in the real game under DOSBox.

## Menu screens

A menu runs `menu_frame` (`0x1d42c`) in a loop. `controls_p1` holds the keys, `menu_selection`
(`0x826a5`) the item. Bit `80h` selects, bits `01h` and `02h` move up and down. A press counts only if the key was up
in the frame before (`0x826ad`).

**Texts** are stored as: two bytes position (high byte first), `F0`, one byte length, the letters. The
position is `C000h + row * 40h + column`, in cells of 8 pixels. This comes from the console versions, where
it is an address in video memory (our guess).

**Main menu ★** (`main_menu`, `0x1bec2`): 1, 2, 3, 4 PLAYER, 4 PLAYER TEAMS, PARTY PLAY, EXTRA OPTIONS,
CONSTRUCTION KIT.

| Menu | Items |
|---|---|
| 1 player | CHALLENGE, HEAD TO HEAD, SUPER LEAGUE, TIME TRIAL |
| 2-4 players | SINGLE RACE, TOURNAMENTS (ROOKIE RACES, MEGA MIX, PRO TOURNAMENT), TIME TRIAL (not for teams) |
| Extra options ★ | VIEW STATS, CD MUSIC, SCREEN SIZE, SPEECH, SET JOYSTICKS, QUIT. The speech item needs the large sound set; without sound, both CD music and speech are missing |
| Construction kit ★ | SINGLE RACE, TIME TRIAL, EDIT, NEW, EXIT. The editor: [editor.md](editor.md) |

With several players the order is: controls, tournament menu, driver selection, races.

**Demo:** after 24 × 64 frames without a key, `start_demo` (`0x1aed1`) shows the next of 12 entries at
`0x6358c`. Eight are races from the challenge table, three are film clips, and one shows the Codemasters video, the logo
and the credits. Any key ends it.

**Esc** in a race opens PAUSE: Esc again quits the race, F1 goes on ★.

## Drivers

16 drivers: Jeremy, Walter, Lisa, Emile, Davey, Delorac, Hen, Spider, Bruno, Dwayne, Cherry, Jethro, Maria,
Violet, Edina, Suelee. The stored names are six letters, padded with spaces. After choosing a driver
the game asks "CHANGE NAME?"; the marker is on YES if the name is still the original one. **Finishing the name entry clears that
driver's six statistics words** (`0x26392`), even if the name is the same as before. Entering only spaces keeps the old name and the statistics. Party play has its own set of names (`0x98546`), kept in memory only.

## Points

`update_race_statistics` (`0x1317a`) runs after tournament races and single races of 2 to 4 players,
in the construction kit too. Everyone gets +1 game played.

| Players | Points |
|---|---|
| 2 | winner 30 |
| 3 | 30, 15, 0 |
| 4 | 30, 20, 10, 0 |
| 4, teams | 30 for each of the two winners |

The order at the end comes from the score lights:

| Players | Start | Change per round | Won when |
|---|---|---|---|
| 2, teams | 4, one shared value | one step to the winner's side | 1 or 7, and that side won the round |
| 3 | 4 each | winner **−1**, first car out **+1** | the round winner has 1 |
| 4 | 6 each | winner +2, second +1 (not above 11), third −1, fourth −2 | the round winner has 10 or more |

So with three players the score counts **down** and the lowest is best.

## Challenge

`mode_challenge` (`0x1374d`): 25 races from `challenge_race_table` (`0x77eb2`), 14 bytes each: track, three
opponents, a substitute if you are one of them, pointer to the CPU values.

Tracks in order: `garden5`, `worksho2`, `beach1`, `pinball2`, `dining2`, `attic1`, `garage2`, `garden1`, `cellar1`, `pooltab4`, `dining1`, `decorat2`, `beach2`, `music1`, `bath1`, `beach5`, `treemap1`, `worksho1`, `music2`, `kitchen2`, `pooltab1`, `garage1`, `decorat3`, `copter2t`, `treemap3`.

- You start with 3 lives. The counter starts at 2, and the game ends when it goes below 0.
- Being first or second is enough. Race 25 must be won: "COME FIRST TO QUALIFY".
- In races 1 to 10 a very fast first lap in first place wins at once, see [cpu-drivers.md](cpu-drivers.md#early-win).
- Three first places in a row give a bonus race on tracks 55 to 59. Winning it gives a life. The next bonus track
  comes only after a won one.

**Head to head** against the CPU (`0x13a2d`) uses the same tracks and the first opponent of each entry, with its own CPU
values (`0x78010`). You must win; the lives and the bonus rule are the same.

### Bonus race

`bonus_race_loop` (`0x149fa`). ★ means measured in the running game; there we moved the car from target to target. Tracks 55 to 59, one car, no opponents.

- Hit **30 targets in 30 seconds** ★. The clock runs in whole ticks, 60 to the second, and starts after a wait of 200 frames in which the car cannot move ★.
- There are never two targets waiting: the next appears when the last is hit. Each track has a fixed list of 31 (`track_vars`), so the 31st appears but is not needed.
  Tracks 58 and 59 share one list.
- A target counts as hit when the car is within a box of 32×32 pixels. It also becomes the restart place after a crash.
- **Won:** one more life, the car spins and hops, and the race ends after 283 frames ★. **Time out:** the race ends after 250 frames; nothing is lost ★.

## Tournaments

The first player or team with 3 wins takes the tournament. If the list ends first, it starts again.

| Tournament | Tracks |
|---|---|
| Rookie (`0x600d8`) | `treemap2`, `beach1`, `worksho1`, `garden4`, `bath2` |
| Mega Mix (`0x600de`) | race n picks one of entries 4(n−1) to 4(n−1)+3 of the track list, at random |
| Pro (`0x600e4`) | `treemap1`, `decorat4`, `kitchen3`, `dining3`, `pooltab2` |

The **track list** (`0x600bc`, 27 tracks) is also the order in the track selection:
`decorat2`, `treemap2`, `kitchen3`, `cellar2`, `dining1`, `worksho3`, `garage2`, `garden4`, `decorat4`, `pooltab2`, `bath1`, `beach3`, `garden3`, `pinball1`, `copter2t`, `beach5`, `decorat3`, `pooltab1`, `music2`, `decorat1`, `garage1`, `worksho1`, `rapids1`, `bath2`, `treemap1`, `garden2`, `worksho2`.

## Super league

`run_super_league` (`0x249dd`): 16 drivers in 4 divisions of 4, in random order, but you always start last in division
4. A season is 4 races with 4 cars.

| Division | Tracks |
|---|---|
| 1 | `garage3`, `copter1c`, `pinball1`, `treemap4` |
| 2 | `attic2`, `dining3`, `beach4`, `kitchen1` |
| 3 | `pooltab3`, `rapids1`, `music3`, `decorat1` |
| 4 | `treemap2`, `garden2`, `bath2`, `worksho3` |

- A race gives 4, 3, 2 and 1 points. The other three divisions do not race: their drivers get 4, 3, 2 and 1
  points in random order (`0x25669`).
- After a season the last of each division changes places with the first of the one below (`0x24da1`).
  All points go back to 0.
- You win the league by being **first in division 1 at the end of a season**. The league then ends.
- With equal points you are placed above a CPU driver (`0x25526`).
- Seasons are counted up to 99 (`0x82b2f`). The statistics keep your best division and the fewest seasons it took.

## Time trial

`run_time_trial` (`0x2388f`): alone on the track, no collisions, 1 LAP or 3 LAPS. With several players everyone drives in turn.
Each track has two records: 3 laps, then 1 lap.

- A new record must be faster by at least 0.02 s, because times are stored in 1/50 s. The last digit shown is always even.
- **A 3-lap run never counts for the 1-lap record.** `0x23c6c` throws the lap time away before the
  comparison, although it was measured and shown in the race.
- The clock stops at 4:59.99. That counts as "no time" and shows NONE.
- "RACE AGAIN?" chooses NO by itself after 3000 frames.

**The track lock does nothing.** The selection offers only the first *progress* + 5 tracks of the list, where progress
(`0x98618`, saved) is the highest level reached in the challenge or head to head. But entering
the mode sets progress to 22 first, so all 27 tracks are always there.

### Ghost cars

With a new record the game also saves your drive, and next time a ghost car repeats it.

| File in `SHADOWS` | Contents |
|---|---|
| `course??.lap`, `course??.rac` | 1 lap and 3 laps, number = `track_number` |
| `cours???.shl`, `cours???.shr` | the same for construction kit courses |

Each file is 1024 bytes: 512 pairs of **control bits** and **number of logic steps** (1-255), then `FF` to
the end. No positions are stored. The ghost is a real car (car 3's controls) that is driven by these keys again. Code:
`record_controls` (`0x35bc0`), `play_recorded_controls` (`0x35c26`), save `0x26e8b`, load `0x26ffb`.

- A drive that needs more than 512 pairs is cut off there. The playback looks only for `FF` and has no length check, so
  with a completely full file the ghost goes on with the bytes behind the buffer. Those are the counters
  and the recording of **your current drive** ✓. Tried with a full file of 512 one-step pairs: after them the ghost read the two counters as pairs, then your own keys.
  A step count of 0 lasts 256 steps.
- The recorder writes one pair behind its own buffer (`0x35c1c`, index `200h`) ✓, then stops. Nothing we found uses
  those 2 bytes.
- There are no ghosts for tracks 2, 18, 29 and 34 (`pinball1`, `pooltab1`, `garage1`, `kitchen3`), which have moving parts.

## Party play

`mode_party_play` (`0x13589`): 4 to 16 players, a knockout. Everyone picks a driver, the draw is random, and every match is a two-player
race on tracks chosen before each round. The draw has 4, 8 or 16 places. Free places give a bye. There is no match
for third place, and party races give no points.

## Controls

| Players | Choices |
|---|---|
| 1 | keys Q A O P, or joystick 1 |
| 2, 3 | four each |
| 4 | three |

The key sets are Shift/Ctrl/Z/X, F/C/Z/X, O/L/[/], Shift/Ctrl/;/@, Q/A/O/P and the two joysticks (accelerate/brake/left/right).
Two sets share Z and X or Shift and Ctrl, so the menu never offers those together. In the sets marked **AUTO** the
car accelerates by itself and only brake and steering are used. The choice is saved per number of players.

## Screen size

`screen_size_menu` (`0x1e76e`) appears at the first start or if the saved size is not one of the five. First you compare two
pictures and press P or Q; this sets how the game changes pages (`0x65d23`). Then `measure_screen_sizes`
(`0x180f0`) really **runs a short race at each size** and shows the frame rate it reached.

Sizes: 320×224, 288×200, 256×180, 240×168, 224×156. The marker starts on the largest size with the same frame rate as
the smallest.

**EMM386 warning:** `parse_config_sys` (`0x1f812`) reads `\CONFIG.SYS` of the current drive at every start. If it contains
"EMM" outside a line starting with `REM`, a warning appears, and Esc ends the game. After it the screen size must be
chosen again. The test is only for these three letters, so any other word with "EMM" in it counts too. `REM` is only recognised after
a line end, so a remark in the **first** line of the file is not skipped.

## Statistics

`view_statistics` (`0x21331`) shows, per driver: number of 1-lap and 3-lap records ★, challenge, head to head and league.

- A record belongs to a driver only if **number and name** both match (`0x269ca`). After a name change the old records stay
  in the lists but no longer count for the driver.
- The nonsense entries in the first record table ([file-formats.md](file-formats.md#bugs-and-left-overs))
  are **never shown** ★. The code counts them into `0x82c49` and `0x82c4b`, and nothing reads those.
  We placed a record in each table in memory: only the one in the second table appeared.

## Bugs

- **League, fourth place** (`0x24bfd`), without effect: a test is missing. `MOV AX,[0x81073]` is followed by `JNZ`, but `MOV` does
  not set the flags, so the jump is always taken. For second and third place the same code has `OR AX,AX`. If no car were marked fourth when the
  race ends, the game would read a driver number from far outside the table. But this cannot happen *(code)*: places not yet taken are filled in at the end
  of every race (`0x14178`), two cars never share a place, and after Esc there is no podium.
- **255 points look like no points.** `FFh` means "none", and the driver selection prints nothing for exactly
  255 (`0x26171`). This can be reached, for example with eight wins and one second place with three players. The next points make it visible again.
- **3-lap runs lose the lap record**, and **the track lock is switched off**, see [Time trial](#time-trial).
- **Editor text and check differ:** the message says the maximum size is 175, but 175 squares are refused.
- **The driver selection restarts the program.** After 12,000 frames without a key, `0x2140e` jumps to `0x10328`, which calls
  `game_main` again from inside the running game. The start-up runs again and the stack is not cleared.

## Left-overs

- **Copy protection.** A complete screen that asks for a symbol from the manual, but nothing calls it: see
  [copy-protection.md](copy-protection.md).
