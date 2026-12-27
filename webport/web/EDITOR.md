# Track editor

From `webport/web`, run `npm install` and `npm run editor`. The build uses
`wasm-pack` and the Rust target `wasm32-unknown-unknown`. You can also visit
`/editor.html` on the existing Vite server, or use **Edit track** in the asset
viewer to pass just the selected original files to a new tab.

## Open your files

The local development server reads from the repository's `game/MM2/` and
`game/cd/` when available. The static build prompts for files. All decoding
happens in memory. No game assets go into the build. Closing the tab discards
your work, so download edits you want to keep.

- **Import → Choose game folder** opens a library. Click the track name to browse.
  Original race slots sharing a physical map appear once.
- Drop a `MAPS/*.WRD` on the canvas. Include the matching extensionless
  `MAPS/1PLMAPS/*` file for CPU directions. You can also drop the direction
  file separately onto the matching open map. That opens a new copy using
  the current layout. A matching local library supplies missing companions.
- For loose maps, include the original matching `GRFS/*.PCX` sheet and
  `DATA/COLLIS*.DAT` mask table for visual editing. Otherwise you can work
  with numeric IDs. Imported files take priority over the installed copies.
- Open `COURSxxx.DAT` or `TEMP.JNK` for Construction Kit courses. The file
  contains compressed block artwork. The original `PRESENT/CONBLOCK.PCX`
  supplies its palette, with `SURFACE.PCX` and `PARALLAX.PCX` for patterns.
- The paired ZIP export can be dropped back onto the canvas. A game folder
  still supplies its graphics.

## Edit

Right-click or use **I** to pick a tile. With artwork selected, **Link surface**
also paints the most frequent surface for that image in the original map.
It starts off because a picture can have more than one surface. If there is no
match, the existing surface stays. Stamps copy the actual surface when linked.

| Shortcut | Action |
| --- | --- |
| B, G, L, R | Brush, four-way fill, line, filled rectangle |
| S | Drag to copy a region. Click to stamp it. Esc clears the stamp. |
| E | Restore cells from the original in the selected layer |
| 1, 2, 3 | Artwork, surfaces, CPU directions |
| T | Drag a circuit in a course or paint headings along a CPU path |
| H, Space + drag, middle drag | Pan |
| Scroll, pinch, +, −, F | Zoom or fit the whole map |
| C, D, # | Toggle original view, changed cells, grid |
| O, Ctrl S | Browse or export |
| Ctrl Z, Ctrl Shift Z | Undo or redo a stroke, up to 200 actions per track |

Use Command on Mac. Click or drag the overview to navigate. The crosshair
centers the start. On a phone, open the panel icon to choose a layer and tile.

**CPU directions** has 32 clockwise drive headings and a second set with
the game's reduced-throttle flag. Choose **Steer** and drag along the route.
Use the cross tile to clear a direction. The editor preserves existing unusual
codes unless you paint over them.

**New course** copies the current Construction Kit course, or the first available
one, retaining its original vehicle and artwork. It clears the interior and picks
a free local filename. Drag a box to create a clockwise circuit. The original
route check requires one start facing up, a continuous return from below, vehicle
graphics and a length of 30–174 blocks. The fixed outer ring stays intact.

## Export and verify

Export downloads copies. It never writes to the original folder. For WRDs,
download either file separately or both in a ZIP with DOS paths. The byte
comparison is against the imported files, including after a download.
The ZIP container is new. Exactness applies to its file contents.

The editor patches the original bytes. It preserves unused header bits,
surface high bytes, the legacy CPU picture plane, and the original compressed
course picture. A changed course layout updates the saved length word or writes
`FFFF` for an invalid draft. Undoing all edits or restoring the original
recovers every input byte. The editor does not move built-in start grids,
checkpoints or scripted events stored outside the map. A modified map may
need further game-side work before it can be raced.

Run `npm run build`, `npm run typecheck` and `npm test`. Synthetic tests run
without game files. With original data present, the tests compare every file
byte for byte and exercise sparse edits, undo and paired ZIP imports. Override
the test directories with `MM2_GAME_DIR` and `MM2_CD_DIR` as needed.
