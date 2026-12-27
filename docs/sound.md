# Sound and CD music

Statements marked ✓ were checked in the running game, in DOSBox with a Sound Blaster 16, a Gravis Ultrasound, no card, and a CD image with five test tones
as audio tracks. The rest is from reading the code. No real card or drive was tested, and not the original CD music.

The game calls a sound library built with the C++ compiler ([toolchain.md](toolchain.md#evidence-for-the-language)), "Protected Mode PC Music/FX System (c) Karl Morton 1994,95". It is at `0x43a30`-`0x4b945`; the CD
code is at `0x42e60`-`0x439cf`.

## Devices

`sound_init_devices` (`0x30488`) chooses, in this order:

| Found | Device | How it plays |
|---|---|---|
| environment variable `ULTRASND` | Gravis Ultrasound (4) ✓ | mixed by the CPU, played from a buffer on the card |
| environment variable `BLASTER` | Sound Blaster (`10h`) ✓ | mixed by the CPU, 8 bit mono |
| neither | PC speaker (1) ✓ | silent ✓: the speaker needs `BEEP` data and the game's files have none |

- If the device does not open with the values from the variable, the library searches for the card and tries once more. If that fails too, there is no sound.
- The Sound Blaster must be on an IRQ below 8 and a DMA channel from 0 to 3.
- When the library asks the card's mixer for the DMA channel (`sb_detect`, `0x4a100`), it masks the answer with `0x0B` and then also looks for
  `0x20`, `0x40` and `0x80`. DMA 5, 6 and 7 can therefore never be found this way.
- **`MM2.BAT` sets `BLASTER` itself** (`A220 I7 D1` in this copy) before it starts `_MM2_.EXE`. So a normal start never picks the speaker: without any card the
  game looks for a Sound Blaster, finds none and runs without a device ✓. The speaker is only chosen when `_MM2_.EXE` is started directly.
- Ultrasound: the game mixes at 16,000 Hz in blocks of 256 samples. One voice of the card loops over a buffer of two blocks, and each half is refilled while the
  other plays. 61.5 half changes per second were counted (62.5 expected), and the card's memory held exactly the block the game had mixed ✓.
- The Ultrasound must be on an IRQ below 8 too.
- The library can also use the Ultrasound's own voices (device 2). The game never asks for that.
- Sound is off completely if line 3 of `CONTROL.BIN` starts with `1` or `A`.

## Mixing

- 10 channels ✓: 0-3 for songs, 4-9 for effects (effect channels 0-5).
- The game asks for 16,000 Hz. The card can only do steps, so it runs at **15,873 Hz** ✓, in blocks of 226 samples ✓ (70 per second).
- Pitch is an Amiga-style **period**: rate = 3,579,968 / period, limited to 113-856 (31,681 to 4,182 Hz). Smaller = higher.
- Samples are picked without interpolation. The inner loops (`0x43de8`, `0x43ec9`) write the step into their own code.
- Volume 0-64 goes through a table with 33 levels ✓: `floor((sample × (volume / 64)^0.6 + 128) / 10)`. Each channel gets a tenth of the range, so
  the sum can never overflow, but a single sound is quiet.
- Songs run at volume 32 of 64. Effects play at volume 16 ✓ with the large sound set and 64 with the small one; speech at 63.

## Sound sets

| Set | Effects | Songs | Used for |
|---|---|---|---|
| 0 | `TITLE.SFX` | `TITLE.MUS` | menus |
| 1 | `TITLE.SFX` | `PRESENT.MUS` | results |
| 2 | `MM2.SFX` | `GAME.MUS` | races |
| 3 | `MM2.SFX` | `BONUS.MUS` | bonus level |
| 4 | `TITLE.SFX` | `WINGAME.MUS` | end of the game |
| 5 | `MM2BIG.SFX` | `MM2MUS1.MUS` | everything except the end of the game |
| 6, 7 | `FMVCM.SFX`, `FMVCMDSK.SFX` | `BONUS.MUS` | set 6: videos |

At the start the game asks for 4,630,000 bytes. If it gets them it uses the **large set** ✓: set 5 stays loaded, and speech is available. Otherwise it takes
1,060,000 bytes and loads sets 0-4 when needed, without speech. If a later allocation at start-up fails, it starts again with the small size.

## Effects

`play_sfx` (`0x19954`, id in `AL`) looks the id up in `sfx_table_large` or `sfx_table_small`: 3 words, **channel, sample number, period**.
Channel 5 means "any": the game takes the next channel in turn, skipping 0-3 while that car's engine is running, and skipping 4 (speech) with the large set.
A new sound cuts off whatever was playing on its channel.

| Id | Sample |
|---|---|
| `00`-`05`, `AF`, `B0`, `B1`, `B5` | engines, player 1: rally, dumper, hovercraft, Formula 1, boat, monster truck, ATV, helicopter, buggy, 4x4 |
| `07` | car hits car |
| `0A`-`1E`, `1F`-`31` | piano, two samples at rising pitches (keys on `music1`) |
| `32`-`40`, `41`-`48` | xylophone, two samples (mallets on `music2`) |
| `49`-`51` | drum, web, beep 3, drill on, falling, pause on, slow liquid, jelly, drill off |
| `53`-`5A` | knot shakes, knot falls, clunk, beep 1, splash, explosion, reappear, lap complete |
| `5B`-`5E`, `5F` | drip at four pitches, rain |
| `60`, `61`, `63`, `64`, `68`, `69` | cue, plates, beep 2, wind, saw, squeak |
| `6A`-`70` | jump 1, jump 2, bang 4, clunk 2, bang 1, bang 2, bang 3 |
| `71`-`78`, `B2`, `B6` | engines, player 2 |
| `7A`, `7B`, `7C`, `7D` | pause off, liquid, liquid, beep 4 |
| `7E`, `7F`, `83`, `84` | skids |
| `85`, `86` | small bang, second splash |
| `87`, `88` | menu cursor, menu select |
| `8C` | turntable music |
| `8D`-`A3`, `B3`, `B4`, `B7`, `B8` | engines, players 3 and 4 |
| `A6`, `AA`, `AB`, `AC`, `AD`, `AE` | bonus, starter 1, starter 2, ball, saw off, smash |

Ids not listed play silence. In the small set, `87` and `88` have sample numbers 1 and 2. These are cursor and select in `TITLE.SFX`, but "bonus" and
"pause on" when `MM2.SFX` is loaded.

### Engines

`update_engine_sounds` (`0x365f9`) sets the pitch of each car's engine every frame:

period = base − ¾ × speed − 2 × height − random 0 to 3

✓ 42 of 42 samples between speed 32 and 366 fitted, within the timing error of the measurement. The base is in the sound table; players 2, 3 and 4 have
2, 4 and 6 more, so equal cars sound slightly different. The game's own lower limit is 60, but the library already stops at 113.
An engine is silent while its car is off the screen, crashed, or the round is over. Which engine a track uses is in its
[vehicle values](physics.md).

### Skids

`update_skid_sound` (`0x36a47`) plays one skid at a time for all cars. It starts when a car on the ground is faster than 40 and
`car_slide_angle` and `car_travel_angle` differ by 50 or more (of 1,024 per turn, so about 18°). It stops when the difference falls to 20 or the speed to 40.

## Speech

`play_speech` (`0x198b2`, id in `AX`) needs the large set and SPEECH ON. After each phrase the next one has to wait 120 frames; a few important
ones cancel the wait. The phrases use effect channel 4.

| Id | When |
|---|---|
| `B9`-`C0` | bump (surface `22h`) |
| `C9`-`DC` | cars collide |
| `DD`-`E8` | car falls or crashes |
| `E9`-`F4` | car lands in water |
| `C1`-`C8` | car falls less than 60 frames after a collision |
| `F5`-`F8` | car leaves the course order (a short cut) and is put back |
| `F9`-`108`, `10A`, `10B`, `118`, `11A`, `120`, `124`, `140`-`147` | fixed places on certain tracks, once per lap (`play_track_speech`), or track objects |
| `10C`-`117` | falling on the three music tracks |
| `119`, `11C`, `11D`, `11E`, `11F`, `122`, `123`, `126` | crash phrases of certain tracks |
| `109`, `11B`, `121`, `125` | one track object or track event each |
| `127`, `128`-`12B` | car 1 comes third or fourth; `127` on track 16 |
| `12C`-`12F` | the computer wins, or a life is lost |
| `130`-`133`, `138`, `139`, `13C`-`13F` | end of a round; `13C`/`13D` after a short one, `13E`/`13F` after a long one |
| `134`, `135`, `136`, `137` | "one down", first lap done, final lap, play-off |
| `13A`, `13B` | a won time or race |

The words themselves were not transcribed; the sample names in `MM2BIG.SFX` say what most of them are.

## Songs

`play_music` (`0x19a43`, id in `AL`):

| Id | Song | Repeats |
|---|---|---|
| `79` | `mm2title` | yes |
| `80` | `getready` | yes |
| `82` | `getreadylittle` | no |
| `8A` | `ditty` (results) | yes |
| `8B` | `playoff`, the only one with 2 channels; loops from byte 2022 | yes |
| `A8` | `bonuslevel` | yes |
| `A5`, `06`, `09`, `81` | `winner`, `lostlife`, `gameover`, `wingame` | no |

A normal race has no song. Its music comes from the CD.

The player is a MOD player with its own effect numbers and a stream instead of patterns; see [file-formats.md](file-formats.md#music-and-samples-musicmus-sfx).
A row lasts "speed" ticks (6 at the start), and a tick lasts 2.5 / tempo seconds (tempo 125 at the start, so 50 ticks per second). Instruments are found by
**sample name**, so a song can use samples from any loaded file. The player can also stack 8 songs and go back to the previous one; the game does not use it.

## CD music

The game uses audio tracks 2 to 6 through MSCDEX. A race plays track (track number modulo 5) + 2 ✓. Volume is off, `50h`, `A0h` or `FFh`, and fades out in steps of 5 at
the end of a race. Each track plays **once**: nothing starts it again when it ends. Resuming after a pause plays from the stored position to the end of the track ✓.
Positions are kept as sector numbers, not as minutes and seconds ✓.

## Bugs in the original

- **The wind on `treemap3` has one constant pitch** ✓. It should rise and fall between two limits. A test is missing after a value is loaded, so the CPU
  acts on left-over flags. The value climbs to its upper limit and stays there (198 in all 256 samples taken over 22 seconds; the period stayed at 113).
  Even if it moved, the range −100 to 100 lies outside the library's 113-856, so only the two extreme pitches could be heard.
- **Sound Blaster on IRQ 9 or 10: no sound.** The search finds IRQ 10, but the routine that starts the card refuses it.
- **Too little memory hangs the start.** If even the small memory block is refused, `sound_init_devices` calls itself again under the same conditions, without end.
- **Ultrasound on IRQ 11, 12 or 15: no sound**, even with a working Sound Blaster in the same computer, because `ULTRASND` wins and the game does not try the next
  device. Tried with IRQ 11 ✓.
- **Pausing after the CD track has ended freezes the game** ✓. The stored position is then the end of the track, so continuing asks the drive to play 0 sectors. The
  drive answers with an error and never reports "busy", and `cd_play_range` repeats the command forever. Seen in DOSBox; a real CD driver may answer differently.
- **A CD error can freeze the game.** `cd_play_range` repeats the play command until the drive reports "busy", and `cd_stop_play` until it does not. Neither has a limit.
- **Sound Blaster commands wait without a limit** (`0x49410`). A card that stays busy stops the game.
- **Skid sound without a skid.** The angle difference is not wrapped at 1,024. When a car's two angles lie on different sides of 0, a small difference counts as a
  large one, and the skid plays above speed 40. Caught in a race on `treemap4` ✓: car 1 drove straight up the screen (0) at speed 250, travel direction 1,023, and
  a skid started.
- The engine formula's limit of 60 never matters, because the library stops at 113.
