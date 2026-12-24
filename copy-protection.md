# The copy protection

A screen that asks for a symbol from the back of the manual. The code is complete and still works, but this version of
the game never calls it.

## Why it never appears

**Your copy is not patched.** We unpacked the program from the CD archive `MM2/MM2.SHR`. It is byte for byte the
same as the installed `_MM2_.EXE` (605,988 bytes, SHA-256 `882fc1d1bf56…`). So the check was already
switched off in the CD version, before the CD was made. This assumes that the CD image itself is original.

The program shows no sign of a changed call either: no jump, call or table points to the block, and there is no gap
where a call was blanked out.

Our guess: the floppy version asked, and the CD version had the call removed in the source. We have no floppy version to compare.
The call was probably in `game_main`, near `0x104bc`. There the EMM386 warning ends the game in the same way,
by setting `quit_game`, and the next instruction tests it.

## How it works

`ask_manual_symbol` (`0x23473`-`0x2385d`). ★ means seen running, see below.

1. It loads the background and `PRESENT\CODECARD.PCX`, an 8×8 board with 64 symbols ★.
2. It chooses a random column A-P and row 1-16 and shows: "USE CURSOR KEYS TO HIGHLIGHT SYMBOL ON REVERSE OF MANUAL AT LOCATION :
   COLUMN L ROW 13" ★.
3. The arrow keys move the green marker, Enter answers. The marker wraps around within its row and its column.
4. The answer is compared with a table of 256 bytes at `0x65856`: entry `row × 16 + column`, value 0-63 = position on the board, counted by rows.
5. **Two correct answers in a row are needed** ★. After the first, "PLEASE CONFIRM BY ENTERING SYMBOL AT LOCATION" asks for another place.
6. A wrong answer shows "INCORRECT! HIT ENTER TO RETRY", clears the count of correct answers and chooses a new place ★.
7. The **second wrong answer** shows "HIT ENTER TO EXIT" and sets `quit_game` ★. The count of wrong answers is never cleared, so a correct answer in
   between does not help.

| Address | Meaning |
|---|---|
| `0x81683`, `0x81687` | column and row, 0-15 |
| `0x8168b`, `0x8168f` | wrong and correct answers |
| `0x826a5` | marker, 0-63 |
| `0x65856` | the table |
| `0x6557d`-`0x65648` | texts |

There is no time limit, and passing is not saved: it would ask at every start.

## Strength

- The table is stored without any coding, and the program has a single place that compares.
- All 64 symbols occur in the table. A blind guess is right about once in 64 times, both answers in a row about once in 4096.
- The random numbers come from the same generator as the rest of the game (`0x19dc2`).

## How we saw it

In DOSBox we wrote a temporary jump from VIEW STATS to `0x23473` into the running game's memory and removed it again after use. No file
was changed. One wrong and two correct answers led back to the menu; two wrong ones set `quit_game` to 1. The
game did not end there, because the menu does not test that variable.
