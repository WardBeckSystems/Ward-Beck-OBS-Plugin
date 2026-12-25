# Ward-Beck Audio Tap for OBS

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **M830 OBS Plugin** | DOWNLOADS THE PLUGIN THAT TIES THE CONSOLE INTO OBS | [#obs](https://xtm.wbsps.ca/#obs) | new module | [wbs-obs](https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin/tree/main/plugin) |
| **M830L OBS Link** | WHAT THE CONSOLE GIVES OBS, AND THE OBS STREAMS IN THE TAP | [#obs](https://xtm.wbsps.ca/#obs) | new module | [wbs-obs-core](https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin/tree/main/core) |
| **M830C Console OBS Meters** | SMALL VU METERS FOR EVERY CONSOLE CHANNEL SENT TO OBS | [#obs](https://xtm.wbsps.ca/#obs) | new module | [web/meters.ts](https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin/blob/main/web/meters.ts) |
| **M830M OBS Channel Meters** | SMALL VU METERS FOR EVERY CHANNEL OF EVERY OBS STREAM IN THE TAP | [#obs](https://xtm.wbsps.ca/#obs) | new module | [web/meters.ts](https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin/blob/main/web/meters.ts) |
| **M830T OBS Counter** | THE COUNTS OF TIMER A AND TIMER B, FOR OBS | [#obs](https://xtm.wbsps.ca/#obs) | new module | [web/obs-bridge.ts](https://github.com/WardBeckSystems/M752U-Timer.WBSps.ca/blob/main/web/obs-bridge.ts) |
| **M830K OBS Clock** | THE TIME OF DAY, FOR OBS | [#obs](https://xtm.wbsps.ca/#obs) | new module | [web/obs-bridge.ts](https://github.com/WardBeckSystems/M752U-Timer.WBSps.ca/blob/main/web/obs-bridge.ts) |
| **M830S OBS Scoreboard** | THE ARENA SCOREBOARD, FOR OBS | [#obs](https://xtm.wbsps.ca/#obs) | new module | [web/obs-bridge.ts](https://github.com/WardBeckSystems/M752U-Timer.WBSps.ca/blob/main/web/obs-bridge.ts) |
<!-- /made:top -->

An OBS Studio plugin for Linux. It joins OBS and the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) on the same computer, in both directions, with no sound card between them.

| Direction | What you get |
|---|---|
| Console → OBS | The source **Ward-Beck Audio Tap**: MASTER, SUB 1-8 and AUX 1-4 of the console (one, or a pair), and every other stream of the Tap, in groups |
| OBS → Tap | Each audio source of OBS (microphones, webcams, media, desktop) as a stream `OBS <name>`, the program as `OBS PROGRAM`, the six tracks as `OBS TRACK 1` … `6` |

- The samples do not change on the way: 32-bit float, 48 kHz, no resampling. OBS must run at 48 kHz.
- Sync: each block carries the time that its samples have on the Tap's clock, so the sound stays with the picture.
- **Known defect (2026-12-24):** the plugin looks for `flow_definition.json`. The Tap writes `flow_def.json`. Thus the lists show the console buses, but not the other streams of the Tap (`core/src/pick.rs`).
- The Tap sleeps when nobody listens. A Ward-Beck Audio Tap source wakes the stream it plays.
- A muted OBS source is silent in the Tap. Filters are in, the OBS fader is not: the console has its own.
- A Ward-Beck Audio Tap source is not sent back as a stream of its own (it would loop). It is in `OBS PROGRAM` and the tracks if you put it there.

## How to use

<!-- made:use -->
Open the XTM at [#obs](https://xtm.wbsps.ca/#obs). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**M830 OBS Plugin**

1. PUSH DOWNLOAD.
2. TYPE ./install.sh in the unpacked folder.
3. TURN OBS off and on again.
4. PICK SOURCES ▸ + ▸ WARD-BECK AUDIO TAP in OBS.
5. WATCH its meter move in the OBS mixer.

**M830L OBS Link**

1. WATCH OBS › TAP: the streams the Tap hears.
2. PICK one as the source of any input.
3. WATCH the lamp: green while OBS sends.

**M830C Console OBS Meters**

1. WATCH CONSOLE › OBS: MST, SUB and AUX.
2. TURN a fader up on the console.
3. WATCH each small VU needle move.

**M830M OBS Channel Meters**

1. TURN OBS on with the plugin installed.
2. WATCH OBS › TAP list every channel.
3. WATCH each small VU needle move.

**M830T OBS Counter**

1. SET a timer on the TIMER rack.
2. WATCH TIMER A count here.
3. WATCH TIMER B count here.

**M830K OBS Clock**

1. SET this computer to the right time.
2. WATCH TIME OF DAY here.
3. WATCH the seconds step.

**M830S OBS Scoreboard**

1. PICK a board part for its stream.
2. SET the score on the main tab.
3. WATCH it follow here.
<!-- /made:use -->

1. **Sources ▸ + ▸ Ward-Beck Audio Tap**.
2. **Group**: CONSOLE. **Output**: AUX 3, SUB 1-2, MASTER …
3. In the Tap, the OBS streams are in the POOL MANAGER. Any input picker can take them.

To send nothing to the Tap, put `{"send": false}` in `~/.config/obs-studio/plugin_config/wbs-tap/config.json`.

## Ins and outs

<!-- made:io -->
M830: in: nothing; out: nothing.

M830L: in: audio; out: audio.

M830C and M830M: in: audio; out: nothing.

M830T, M830K and M830S: in: data only, no audio; out: nothing.

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `timer/a/running` is `GetTimerARunning` and `SetTimerARunning`; by OSC, the address `/timer/a/running`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`. The plugin `timer` of the Tap answers here; its code is not in this repo.

**`GET /api/timer`**

```json
{
  "running": true,
  "fps": 30,
  "utc": false,
  "lead_zero": true,
  "hour12": false,
  "bright": 12,
  "input_s": 55275.9,
  "presets": [null, null, "… 18 more"],
  "chans": [
    {
      "id": "A",
      "flow_id": "wbs-ltc-timer-a",
      "label": "M752U-A TIMER",
      "display": "00:00:00",
      "value_s": 0,
      "…": "15 more keys"
    },
    "… 1 more"
  ]
}
```

**`POST /api/timer`**. The answer is the new state, as `GET` gives it.

```jsonc
{"chan":"A","set":"00:10:00"}
{"chan":"A","run":false}
```
<!-- /made:api -->

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `timer/a/running` | TIMER A · RUN | bool | true, false | – | – | get, set |
| `timer/b/running` | TIMER B · RUN | bool | true, false | – | – | get, set |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-obs`](https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin/tree/main/plugin/src)

| Public item | What it does |
|---|---|
| `extern "C" fn obs_module_set_pointer(_module: *mut c_void)` | – |
| `extern "C" fn obs_module_ver() -> u32` | – |
| `extern "C" fn obs_module_name() -> *const c_char` | – |
| `extern "C" fn obs_module_description() -> *const c_char` | – |
| `extern "C" fn obs_module_author() -> *const c_char` | – |
| `extern "C" fn obs_module_load() -> bool` | – |
| `extern "C" fn obs_module_unload()` | – |

### Face

| Export | File | What it is |
|---|---|---|
| `class ObsView` | [web/index.ts](web/index.ts) | – |
| `installObsVuDefs()` | [web/meters.ts](web/meters.ts) | Ensures the square-VU SVG gradients (#sqvu-defs and #ir-vu-card / #ir-vu-lamp-bot) exist in the document. |
| `obsFlows()` | [web/meters.ts](web/meters.ts) | All OBS → Tap flows in natural display order: PROGRAM, TRACK 1..6, then OBS sources. |
| `consoleMeterChannels()` | [web/meters.ts](web/meters.ts) | Builds the complete list of Console → OBS channels (MASTER L/R, SUB 1..N, AUX 1..N). |
| `obsMeterChannels()` | [web/meters.ts](web/meters.ts) | Builds the complete list of OBS → Tap channels across every OBS flow. |
| `renderObsMeterModules()` | [web/meters.ts](web/meters.ts) | Renders all M830C (Console → OBS) and M830M (OBS → Tap) small square VU meter modules. |
| `class ObsChannelMeterPoller` | [web/meters.ts](web/meters.ts) | Polls /api/mxl/flow/&lt;id>/levels while `element` is on screen and animates every `[data-obs-vu-flow]` needle. |

`data-*` handles (the code looks for them): `data-obs-vu-ch`, `data-obs-vu-flow`, `data-rack-align`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-card`, `data-rack-units`, `data-title`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
In `Cargo.toml`:

```toml
[dependencies]
wbs-obs = { git = "https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin" }
```

Build and test:

```sh
cargo test --manifest-path plugin/Cargo.toml

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a plugin** (VST3, CLAP): the crate `wbs-obs` in [plugin/](plugin/Cargo.toml).
- **Its engine** is the plugin `timer` of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap): use it through the routes above.
- **As a face**: the XTM mounts this repo as `Ward-Beck-OBS-Plugin/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  mountLazy(document.getElementById('obsStage'), () => Promise.all([import('../Ward-Beck-OBS-Plugin/web'), import('../Timer.WBSps.ca/web/obs-bridge')]),
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md).
<!-- /made:test -->

## Install

It comes with the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) for Linux: its installer puts it into OBS when you have OBS (line `obs`; `bash install.sh --with obs` when OBS comes later).

Alone, from this repository or its release (without `wbs-tap.so` beside the script, the script builds it and needs Rust):

```sh
./install.sh          # for you only, no sudo
```

Then start OBS again. `./install.sh --remove` takes it away. It goes to `~/.config/obs-studio/plugins/wbs-tap/bin/64bit/wbs-tap.so`.
Needs OBS 30 or later from a package (`apt`, `dnf`). The Flatpak of OBS does not share its memory with the Tap.

## The score board: Ward-Beck Score

A second source, **Ward-Beck Score**, is in OBS under **Sources ▸ + ▸ Ward-Beck Score** (it is always in the list, with or without a game). It draws the board of one game of the SPORTS racks (XTM ▸ SPORTS): HOME and VISITOR scores, the clock, the period, the possession lamps and the GOAL and END lights, 1280 × 360 at 30 frames a second.

| Setting | What it does |
|---|---|
| Game | **The first game**, or one game that the Tap knows now (`GET /api/sports/outputs`). With no game, the board shows `WBS SCORE` and dashes |

The Tap address is not a setting of the source. See **API** below.

Make a game on the S750 SPORTS CONTROLLER in the XTM and it shows up in the Game list; the board follows its scores, clock, period, possession and lights while the Tap runs.

## The meter bridge: Ward-Beck Meters

This source draws the meter bridge from one stream, at 60 frames a second.

| Setting | Choices |
|---|---|
| Piece | See the next table |
| Group, Stream | The console buses, or a stream of the Tap (the OBS streams also) |
| Faceplate Style | Ward-Beck.com (green display), Ward-Beck.ca (DR dial) |
| PPM (peak programme meter) Ballistics | M433 / BBC Type II, DIN 45406 Type I, Nordic N9, Fast Digital Peak |
| 0 VU (volume unit) Reference | −18 dBFS (decibels relative to full scale) or −20 dBFS |
| Show POD-22 LED Bargraph | On or off |

Add the source once for each piece that you want to place on its own:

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

## API (application programming interface)

The plugin serves no API. It only reads these paths of the Tap (`127.0.0.1:8467`). Each is a `GET` with no body.

| Path | Use |
|---|---|
| `GET /api/mxl/flow/<id>/levels` | Wakes a stream. The XTM meters also read `rms_db`, `peak_db` and `channel_count` from the reply |
| `GET /api/sports/outputs` | The games for Ward-Beck Score: `games[]` with `id`, `name`, `sport`, `venue`, `clock`, `home`, `visitor`, `period`, `running`, `possession`, `goal_light`, `period_end_light` |

| Environment variable | Meaning |
|---|---|
| `WBS_TAP` | Address of the Tap (default `127.0.0.1:8467`) |
| `WBS_SHM_BASE` | Folder of the shared memory streams |

## MIDI (Musical Instrument Digital Interface) 2.0 profile

See [midi/README.md](midi/README.md). The profile is a draft. It lists only the timer parameters that the M830T and M830S modules show. The OBS plugin itself sends and receives no MIDI.

## Build and test

```sh
cargo build --release                  # target/release/libwbs_tap.so
cargo test                             # the part that needs no OBS (15 tests)
gcc -fsyntax-only -Itest/stub -I/usr/include/obs test/abi.c   # our structs against the OBS headers
test/run.sh                            # in the real OBS, alone, with a stand-in console
```

The full procedure: [TEST.md](TEST.md). The interfaces of OBS and the Tap: [docs/API.md](docs/API.md).

## Files

| File or folder | Job |
|---|---|
| `plugin/` | The OBS module: the three sources and the sending to the Tap |
| `core/` | The part that needs no OBS: streams, clock, meters, drawing |
| `web/` | The faces of the XTM's OBS bucket |
| `module.json` | The cards of the modules |
| `install.sh` | Installs or removes the plugin |
| `test/` | The OBS header check and the test in the real OBS |

## The XTM's OBS bucket

`web/` is this plugin's face in the XTM (the footer's **OBS** drop-up, between NMOS and CONTROL); `module.json` its cards.

| Module | Width | What it is |
|---|---|---|
| M830 OBS PLUGIN | 3 | The latest release, **DOWNLOAD** for this computer, the steps to install |
| M830L OBS LINK | 2 | CONSOLE › OBS: what the Ward-Beck Audio Tap source offers. OBS › TAP: the OBS streams the Tap hears now, in green; the lamp is lit while there is one |
| M830C CONSOLE OBS METERS | 2 for each bank | Small VU meters for the console buses, 8 channels in each bank |
| M830M OBS CHANNEL METERS | 2 for each bank | Small VU meters for each channel of each OBS stream |
| M830T OBS COUNTER, M830K OBS CLOCK, M830S OBS SCOREBOARD | | Graphics for OBS. Their faces come from the Timer module repository |

## Licence

Apache 2.0, © 2016 Tony Kuzub, contributor and maintainer. OBS Studio is a separate program under GPL-2.0-or-later; the plugin calls it and holds none of its code.
