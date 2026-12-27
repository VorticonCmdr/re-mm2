# Micro Machines 2 asset viewer

From `webport/web`, run `npm ci` once, then `npm run viewer`. This builds the
release WebAssembly module and opens `/viewer.html`. The usual `npm run dev`
server also has an **Open asset viewer** link on the game page.

## Original files

The local Vite development server looks for the original installation under
`game/MM2/` or directly under `game/` at the project root. Put the optional
mixed-mode disc at `game/cd/mm2.BIN` with its matching `mm2.cue`. Reload after
changing files. `npm run preview` does the same with the built pages, also for other
computers if it is started with `--host`.

With no local game files, or on a plain web server, use **Open folder**. Select the parent directory to include the installation and CD
together, or select either directory alone. **Select files** on the welcome
screen works for individual files, including a BIN and matching CUE together.
Keep the original folder structure for cross-file references. Opening a new
folder replaces the library for the current tab.

The build never reads or packages the installation. The viewer reads original
files into memory, indexes disc sectors and archive headers, and decompresses
archive members in the browser as needed. Installed copies take precedence.
Audio sectors are read for the selected CD track only. Files from the picker
stay in the tab. Only favorite IDs, recent IDs and the grid/list preference go
into local storage. Downloads are explicit user actions.

## Inspecting an asset

- Search by title, original filename, bank, sample name or type. Press `/` to
  search, Enter to inspect the first match, left/right to browse, and Esc to
  close. The keyboard button shows shortcuts.
- Drag to pan, scroll to zoom around the cursor, click the percentage for
  actual size, or use Fit. Click a palette swatch to copy its hex value.
- Use Frames on vehicle sheets and driver portraits. The 32-direction
  vehicle preview mirrors nine source poses. The full sheet includes the
  additional artwork. Space plays or pauses a sequence, video or sound.
- Track previews combine the WRD placement layer and GRFS sheet. Switch
  to Surfaces or Directions and hover for cell values. Related assets link
  to the tileset, collision and direction data, and matching CD audio.
  Courses show the saved layout, block picture, car and available portrait.
  Maps are static and omit moving objects and race-time palette changes.
- A song preview plays one pass of the selected SONG with samples from
  its bank. Standalone samples use the first matching period from the
  supported DOS executable, or 11,025 Hz when no pitch is available.
  Some effects have multiple in-game pitches. The viewer labels the
  preview rate and provides a playback speed control.
- Download the current image or frame as PNG, audio as WAV, or the original
  source file. For entries inside a sound bank, Original file saves the bank.
  The hex view shows the first 64 KiB. Programs are treated as data only.

## Verification

Run `npm run build`, `npm run typecheck` and `npm test`. The tests use the
generated wasm package. Real-file tests use this project's DOS release when
present, or paths in `MM2_GAME_DIR` and `MM2_CD_DIR`. The disc test reads the
image independently of the installed copy. No generated game fixtures are
needed.
