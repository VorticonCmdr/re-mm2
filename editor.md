# The construction kit (course editor)

How the editor works and what is wrong with it. Mostly from reading the code. ★ means also seen in the real
game under DOSBox. The file it writes is described in [file-formats.md](file-formats.md#courses-coursxxxdat).

## Overview

CONSTRUCTION KIT in the main menu offers SINGLE RACE, TIME TRIAL, EDIT, NEW and EXIT. EDIT first asks for a course; NEW
starts an empty one. Then the editor menu (`editor_menu`, `0x297cc`) appears ★:

| Item | Function | What it does |
|---|---|---|
| COURSE NAME | `0x29539` | up to 16 characters: A-Z, 0-9, space. Enter and Esc both accept |
| COURSE LAYOUT | `0x2d619` | places the squares |
| COURSE GRAPHICS | `0x27140` | CHANGE SURFACE, REDRAW BLOCKS, CHANGE FLOOR |
| VEHICLE GRAPHICS | `0x2a9a5` | draws the car |
| ATTRIBUTES | `0x28f70` | speed, acceleration, grip, weather |
| TEST COURSE | `0x2d700` | checks the road, then drives it |
| DISK OPTIONS | `0x2742e` | LOAD, SAVE CURRENT, DELETE, INSTALL, EXPORT |
| MAIN MENU | `0x29a9e` | always asks "DO YOU WANT TO SAVE BEFORE EXITING?", even if nothing was changed |

The course being edited is in memory in two parts: the header (`304Ch` bytes at `0xb0354`) and the unpacked block picture
(320×1056 pixels, at the address in `0x7f674` + `314h`). There is no second copy. **Every function that loads a
course replaces the one being edited**, and three of them do so without warning, see [Bugs](#bugs).

Menus also work with the mouse: 48 units of movement count as one key press (`0x2f3fb`), the left button as Enter.

**A new course** (`editor_new_course`, `0x2939e`) has the standard blocks from `CONBLOCK.PCX`, square 6 around the edge and
square 5 everywhere else, normal weather, speed 104 MPH, acceleration 5, grip 5, no name and no car.

## Layout

Two screens; Space or the right mouse button switches between them ★.

- **Block screen** (`0x2c9a0`): 30 blocks. USE keeps the changes, QUIT throws them away ★.
- **Map screen** (`0x2ce0d`): the real race drawing code shows the course at full size. Each square looks like a small
  picture of the block, 32×32 pixels. Arrow keys or mouse move, fire or the left button places the chosen block.

The grid is 25×25, but only columns and rows 1 to 23 can be reached, so the edge always stays as it was. Placing the
start square turns any older start square into square 5.

| Block | Meaning for the road check |
|---|---|
| 0 | start. The road leaves it **upwards** and must come back to it from below |
| 1, 19, 20, 21 | straight, up and down |
| 2, 22, 23, 24 | straight, left and right |
| 3 | corner `/`: up ↔ right, down ↔ left |
| 4 | corner `\`: up ↔ left, down ↔ right |
| 5 | plain surface, not road |
| 6 | hole, shows the floor ("parallax") |
| 7 | jump ramp, only when driving **up**. Any number of squares 6 may follow, then the road must go on |
| 8-18, 25-29 | scenery and obstacles, not road |

The same corner square can be used twice, once on each side. There is no crossing.

The numbers only fix the driving surface (table `0x65240`: nine values per block, surface code + 1, see
[physics.md](physics.md)). Blocks 20, 21, 23 and 24 have a bump strip along one side, block 7 a ramp strip, block 6 is hole everywhere. The picture can be redrawn
freely, so a course can have walls that look like grass and grass that looks like a wall.

## Road check

`check_course_route` (`0x2d704`) walks from the start. It runs at TEST COURSE, on every save, and before a race.

| Message | Cause |
|---|---|
| TRACK IS A LEGAL CIRCUIT OF LENGTH nnn ★ | 30 to 174 squares |
| NO START BLOCK | |
| TRACK IS NOT A LOOP | the road reaches the edge of the grid |
| HAZARD ON TRACK OR TRACK IS NOT CONTINUOUS | the next square does not fit |
| TRACK IS TOO SMALL, MINIMUM SIZE ALLOWED IS 30 | 29 or fewer |
| TRACK IS TOO BIG, MAXIMUM SIZE ALLOWED IS 175 | 175 or more |
| NO VEHICLE GRAPHICS SELECTED | the first car picture is empty |

After an error in the road the editor opens the map at the square where the walk stopped. A course that fails can still be saved; its length
is then stored as `FFFFh`, and it cannot be raced.

### How a course becomes a track, and why 30 to 174 squares

From reading the code; the numbers below come from running the same calculation for all lengths.

`build_course_track` (`0x2ddf4`) turns each square into 3×3 tiles of 32×32 pixels, so the map has 75×75 tiles. Pixels of the block picture from `FCh` up are
filled with the surface. A race has 3 laps. The car gets the stored speed × 1.25, acceleration + 5 and grip × 2.

`build_course_positions` (`0x2e928`) then walks the road once and writes the **position lines** that tell the game how far a car has come. Built-in tracks have them made by hand.
There are always 88 numbers for courses under 59 squares and 176 for longer ones, spread evenly, and a square can hold **one to three** lines:

| Squares | Numbers | Per square |
|---|---|---|
| 29 or fewer | 88 | needs at least 4 in some squares |
| 30 to 58 | 88 | 1 to 3 |
| 59 to 174 | 176 | 1 to 3 |
| 175, 176 | 176 | 1 or 2; would still fit |
| 177 and more | 176 | not enough for all |

So 30 is exactly the smallest course that works. The upper limit of 175 in the message is just below the 176 numbers. This is very likely the reason for both limits. For jumps (block 7) it also makes entries in the
[restart table](game-flow.md#rounds-and-restarts), so a car that falls short does not restart on the ramp.

## Block graphics

**Surface and floor:** ten patterns each (`SURFACE.PCX`, `PARALLAX.PCX`), 32×32 pixels ★. The choice also sets the colours
at `0018` and `0019` of the file.

**REDRAW BLOCKS** (`0x2b8d0`) edits the 30 blocks, 96×96 pixels each ★:

- 63 colours, and one special entry that paints "nothing": the surface shows through (stored as `FFh`), or the floor in block 6
  (stored as `00h`). So these parts change when the surface is changed.
- Eight brushes; DRW draws, FIL fills. The fill has its own stack and does not overflow: a whole block needs at
  most 36 KB in our model of it, and nothing in the code refers to the memory below for 78 KB.
- UNDO swaps with the state before the last action, so a second UNDO is a redo.
- RESET brings back the original block from `CONBLOCK.PCX`.
- USE is the only way out. **There is no cancel** ★.

## Car

First EDIT EXISTING GRAPHICS or CHOOSE NEW GRAPHICS (one of ten cars in `CARGRP2.PCX`), then the drawing
screen ★. A car is 24×24 pixels, of which 19×22 can be painted, with eight colours and "transparent". **Every point is set on
both sides**, so all cars are symmetrical.

USE makes the 15 stored pictures (`0x2abee`): 9 rotations from 0° to 90° in steps of 11.25°, the other directions being mirrored in the
race, and 6 pictures for falling into a hole, each turned further and with 2, 4, 6, 8 and 12 rows and columns taken out (the first one is full
size). The rotation uses fixed tables for 11.25°, 22.5°, 33.75° and 45° (`0x64430`, `0x64656`, `0x64862`, `0x64a5a`), not calculation.

## Attributes ★

| Value | Range | Stored |
|---|---|---|
| Speed | 50 to 200 MPH in steps of 1 | `212` to `512`, steps of 2 |
| Acceleration, grip | 1 to 9 | the same |
| Weather | NORMAL, ICY, WINDY, STORMY | 0 to 3 |

## Test course

Check, controls menu, then a one player time trial. The course goes through the file `CONSTRUC\TEMP.JNK`: it is saved there, loaded again
for the race, and loaded once more afterwards, because the race changes the block picture.

## Files

**Save** needs a name. If a course with that name exists, it asks "OVERWRITE?", then deletes the ghosts and records
of that course. A new course gets the lowest free number from 001. At most 999 courses.

**Delete** also removes ghosts and records.

**Install** (`0x27faa`) asks for a drive letter and shows every course in `x:\MM2CDAT` with NO, YES and QUIT ★. If the name is
already in use, a new one must be typed.

**Export** (`0x2760b`) asks for a course and a drive letter, makes `x:\MM2CDAT` and writes the course there.

Before that, the drive is tested by opening `x:\ANDYTEST.TMP`. The file is not expected to exist: DOS reports a missing
disk through the critical error handler (`0x10cad`), and the program reads the error code (`0x984f4`): "INSERT DISK AND PRESS KEY" for codes 2 and `0Bh`,
"DRIVE ERROR" for others. On a computer with one floppy drive, B: is changed to A: or the other way
round, whichever is active.

## Bugs

Lost work:

- **Export replaces the course being edited** ★. The chosen course is loaded into the editor's memory, without a question about saving. This happens
  even if the export is then cancelled with Esc. If there are no courses on the disk, an empty course is made instead (code only).
- **Install does the same** ★. NO and QUIT bring the edited course back from `TEMP.JNK`, but after a YES the installed
  course is the one in memory, and the next preview writes it over `TEMP.JNK`.
- **Test course with an unwritable `TEMP.JNK`** ★. The result of saving is ignored. We made the file read-only: the
  test loaded the *old* `TEMP.JNK`, and that other course then replaced the edited one.
  If the file is missing and cannot be made, the block picture is replaced by the standard blocks (code only).
- **Load without any course on the disk** makes an empty course (code only).

Files (code only):

- **A full disk is not noticed.** `save_course_file` (`0x27cc5`) checks the carry flag after writing. DOS does not set it when only part of the
  data fits, it returns a smaller count. The result is a cut-off file and no message.
- **The old file is emptied first**, so a failed overwrite loses the old version too. If the write itself reports an error, the
  file is not closed.
- **Export uses the course's own number.** A different course with the same number on the other disk is overwritten without a question.
- **Delete clears first and deletes later.** If the file cannot be deleted, ghosts and records are gone, the course is not.
- After "DISK WRITE PROTECTED !" the old critical error handler is not put back. No visible effect found.

Small things:

- The message says at most 175 squares, but 175 are refused.
- For icy courses the race loads `FROSTY.PCX` as block picture (`0x2dccf`) and then overwrites it with the course's own picture.
  So it only costs time.

## Left-overs

- "ILLEGAL COURSE!" is stored after the designer's address in all contest courses we looked at. It is the text that follows in the
  program's memory, copied by accident with the 96 bytes (our reading).
- The hard disk and CD courses carry the photo, name, town and country of a person. The editor has no way to enter these;
  they were added by other means. Editing such a course keeps them.
