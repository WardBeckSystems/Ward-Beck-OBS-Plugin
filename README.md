# Ward-Beck Audio Tap for OBS

An OBS Studio plugin for Linux. It joins OBS and the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) on the same computer, in both directions, with no sound card between them.

| Direction | What you get |
|---|---|
| Console → OBS | The source **Ward-Beck Audio Tap**: MASTER, SUB 1-8 and AUX 1-4 of the console (one, or a pair), and every other stream of the Tap, in groups |
| OBS → Tap | Each audio source of OBS (microphones, webcams, media, desktop) as a stream `OBS <name>`, the program as `OBS PROGRAM`, the six tracks as `OBS TRACK 1` … `6` |

- The samples do not change on the way: 32-bit float, 48 kHz, no resampling. OBS must run at 48 kHz.
- Sync: each block carries the time that its samples have on the Tap's clock, so the sound stays with the picture.
- The Tap sleeps when nobody listens. A Ward-Beck Audio Tap source wakes the stream it plays.
- A muted OBS source is silent in the Tap. Filters are in, the OBS fader is not: the console has its own.
- A Ward-Beck Audio Tap source is not sent back as a stream of its own (it would loop). It is in `OBS PROGRAM` and the tracks if you put it there.

## Install

It comes with the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) for Linux: its installer puts it into OBS when you have OBS (line `obs`; `bash install.sh --with obs` when OBS comes later).

Alone, from this repo or its release:

```sh
./install.sh          # for you only, no sudo
```

Then start OBS again. `./install.sh --remove` takes it away. It goes to `~/.config/obs-studio/plugins/wbs-tap/bin/64bit/wbs-tap.so`.
Needs OBS 30 or later from a package (`apt`, `dnf`). The Flatpak of OBS does not share its memory with the Tap.

## Use

1. **Sources ▸ + ▸ Ward-Beck Audio Tap**.
2. **Group**: CONSOLE. **Output**: AUX 3, SUB 1-2, MASTER …
3. The Tap: the OBS streams are in the POOL MANAGER, so any input picker can take them.

To send nothing to the Tap, put `{"send": false}` in `~/.config/obs-studio/plugin_config/wbs-tap/config.json`.

## The score board: Ward-Beck Score

A second source, **Ward-Beck Score**, is in OBS under **Sources ▸ + ▸ Ward-Beck Score** (it is always in the list, with or without a game). It draws the board of one game of the SPORTS racks (XTM ▸ SPORTS): HOME and VISITOR scores, the clock, the period, the possession lamps and the GOAL and END lights, 1280 × 360 at 30 frames a second.

| Setting | What it does |
|---|---|
| Game | The games the Tap knows now (`GET /api/sports/outputs`); with none, the board stands blank until one is made |
| Tap address | Where the Tap answers (default: this computer) |

Make a game on the S750 SPORTS CONTROLLER in the XTM and it shows up in the Game list; the board follows its scores, clock, period, possession and lights while the Tap runs.

## The meter bridge in pieces

`Ward-Beck Meters` has a **Piece** list. Add the source once for each piece you want to place on its own:

| Piece | Size |
|---|---|
| The whole meter bridge | 1600 × 300 |
| POD-22 bargraph (left and right) | 1600 × 85 |
| POD-22 left row / right row | 1600 × 44 / 1600 × 43 |
| Left: VU and PPM / Right: VU and PPM | 656 × 215 / 656 × 215 |
| Centre (phase and display, or the DR dial) | 288 × 215 |
| VU: left and right / PPM: left and right | 620 × 215 |
| VU left, VU right, PPM left, PPM right | 310 × 215 |

## The same outputs without the plugin

The Tap also gives the named outputs as sound card inputs: `WBS MASTER`, `WBS SUB 1` … `8`, `WBS AUX 1` … `4`, `WBS MON SPKR`, `WBS MON CUE`. Any program can record them. In OBS: **Audio Input Capture (PulseAudio)**.

## Build and test

```sh
cargo build --release                  # target/release/libwbs_tap.so
cargo test                             # the part that needs no OBS
gcc -fsyntax-only -Itest/stub -I/usr/include/obs test/abi.c   # our structs against the OBS headers
test/run.sh                            # in the real OBS, alone, with a stand-in console
```

The interfaces that it uses: [docs/API.md](docs/API.md).

## Licence

Apache 2.0, © 2016 Tony Kuzub, contributor and maintainer. OBS Studio is a separate program under GPL-2.0-or-later; the plugin calls it and holds none of its code.

## The XTM's OBS bucket

`web/` is this plugin's face in the XTM (the footer's **OBS** drop-up, between NMOS and CONTROL); `module.json` its cards.

| Module | Width | What it is |
|---|---|---|
| M830 OBS PLUGIN | 3 | The latest release, **DOWNLOAD** for this computer, the four steps to install |
| M830L OBS LINK | 2 | CONSOLE › OBS: what the Ward-Beck Audio Tap source offers. OBS › TAP: the OBS streams the Tap hears now, in green; the lamp is lit while there is one |
