# What is documented and what is not

Goal: describe the game as it is, bugs included. No patches.

Functions with a name in Ghidra: 1,340 of 1,393, which is 96% of the code bytes (24 December 2026, runtime
library included). A name does not mean that every detail of the function is described.

66 more functions of the sound and CD libraries were found while rebuilding the source; they are in
[game_symbols.csv](game_symbols.csv) but not yet in Ghidra.

The 53 without a name are a 1-byte entry at the start and parts of the Watcom runtime and its floating point emulator.

| Area | State |
|---|---|
| Compiler, executable, calling conventions | done |
| Source of the compiled part | done: 354 of 354 functions rebuilt byte for byte, [tools/compiler/recreated](tools/compiler/recreated/README.md) |
| Start-up, game modes, race loop | done: [game-flow.md](game-flow.md) |
| Car movement and collisions | done: [physics.md](physics.md) |
| Track objects and rules | done: [tracks.md](tracks.md), partly checked in the running game |
| Data files | done: [file-formats.md](file-formats.md) |
| CPU drivers | done: [cpu-drivers.md](cpu-drivers.md), checked in the emulator and in a running race |
| Menus, modes, points, league, statistics | done: [menus.md](menus.md), partly checked in the running game |
| Drawing of the menus | done: [menu-drawing.md](menu-drawing.md), three screens checked pixel by pixel in the running game |
| Course editor | done: [editor.md](editor.md), partly checked in the running game |
| Copy protection | done: [copy-protection.md](copy-protection.md), checked in the running game |
| Drawing of tiles and sprites | done for races: [graphics.md](graphics.md), checked pixel by pixel in the running game |
| Sound and CD library | done: [sound.md](sound.md), Sound Blaster, Ultrasound, speaker and CD partly checked in the running game (DOSBox, CD with test tones) |
| Installer | left out on request |
| Camera, rounds and restarts, bonus race, random numbers | done, mostly checked in the running game: [graphics.md](graphics.md#camera), [game-flow.md](game-flow.md#rounds-and-restarts), [menus.md](menus.md#bonus-race) |
