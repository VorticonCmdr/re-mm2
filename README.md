# re-mm2

Reverse engineering of **Micro Machines 2: Turbo Tournament** (DOS, 1995), and a port of it that runs in the browser.

| Folder | What is in it |
|---|---|
| [`docs/`](docs/README.md) | How the game works, bugs included: physics, tracks, computer drivers, menus, graphics, sound, file formats. With 1,387 names for its code and data |
| [`docs/tools/compiler/recreated/`](docs/tools/compiler/recreated) | C and C++ source for the compiled part of the game: 354 of 354 functions compile to the original bytes |
| [`webport/`](webport/README.md) | The whole game in Rust, for the browser (WebAssembly) and as a native program (Bevy), with an asset viewer and a track editor |

**[Play it in the browser](https://vorticoncmdr.github.io/re-mm2/)** with your own copy of the game. There are also an
[asset viewer](https://vorticoncmdr.github.io/re-mm2/viewer.html) and a
[track editor](https://vorticoncmdr.github.io/re-mm2/editor.html).

**The original game is not in this repository, nor on that page.** This is a fan project, not connected to the makers or
owners of Micro Machines.

## Play

### On the web page

Open the [page](https://vorticoncmdr.github.io/re-mm2/) and choose the folder where the DOS game is installed (the one
with `_MM2_.EXE` in it), or drop the folder or a `.zip` of it there. With the CD image (`.cue` and `.bin`) inside you also
get the CD music. The files stay in your browser, which keeps them for the next visit. Nothing is uploaded.

### On your own computer

Here the game can load by itself. You need [Rust](https://rustup.rs), [wasm-pack](https://github.com/rustwasm/wasm-pack) and Node.js.

1. Put your copy of the game in `game/`. Git ignores this folder.

   ```
   game/MM2/_MM2_.EXE   the installed game with all its folders
   game/cd/mm2.cue      the CD image, for the CD music (optional)
   game/cd/mm2.BIN
   ```

2. Build and start:

   ```sh
   cd webport/web
   npm install
   npm run build
   npm run preview
   ```

3. Open the address that it prints. The game loads by itself.

Without `game/`, it asks for the files like the web page.

To play on a phone or another computer in your network, start it with `npm run preview -- --host`. Everybody who can
open the page can then also load the game files, so do this only in your own network.

### Controls

| | Keyboard | Gamepad |
|---|---|---|
| Menus | arrows, Enter, Esc | D-pad or stick, A, B |
| Steer | ← → or O P | D-pad or stick |
| Accelerate | ↑, Z or Q | A or right trigger |
| Brake | ↓, X or A | B or left trigger |
| Pause | Esc (again: leave the race, F1: go on) | Start |

Phones and tablets get buttons on the screen. The keys for two to four players are under **Controls** on the page.
CD music is off at first: turn it on in the game under EXTRA OPTIONS.

## How close is it?

The port was compared with the original's own machine code, running next to it with the same keys. In 401 races on all
tracks and in all modes, 144 races on own courses and 40 bonus races, every value, sprite and sound request of every tick
was the same. The [status](webport/README.md#status) lists all comparisons, the few differences that stay, and what
nobody has checked yet.

## Work on it

```sh
cd webport
cargo test -p mm2_core                       # the game's logic, without game files
(cd web && npm run wasm && npm test)         # the browser side; some tests need game/
python3 -I tools/check_ledger.py             # every function of the original is accounted for
```

- Every push to `main` runs the tests and puts the pages on GitHub Pages (`.github/workflows/pages.yml`).
- Start with [`docs/README.md`](docs/README.md) for the game and [`webport/README.md`](webport/README.md) for the port.
- `webport/tools/parity` has the comparisons with the original. Some of its recording scripts still contain paths of the
  computer they were written on.
- The compiler (Watcom C/C++ 10.0a) that rebuilds the C sources is not included either.
