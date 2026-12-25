# The interfaces: OBS and the Tap

Collected 2026-12-16 from the OBS source at tag 32.2.0, its headers and the Tap. `plugin/src/ffi.rs` declares the OBS part, `test/abi.c` checks it.

## 1. How OBS loads a plugin

| Thing | Value |
|---|---|
| File | `~/.config/obs-studio/plugins/<name>/bin/64bit/<name>.so` ([legacy locations](https://obsproject.com/kb/legacy-plugin-locations), [plugins guide](https://obsproject.com/kb/plugins-guide)) |
| OBS asks for | `obs_module_set_pointer`, `obs_module_ver`, `obs_module_load`; optional `obs_module_unload`, `obs_module_name`, `obs_module_description` |
| Version | `major << 24 \| minor << 16 \| patch`. OBS refuses a module made for a newer major or minor. We give 30.0 |
| Register | `obs_register_source_s(info, size)`: the size lets a newer OBS read an older struct |

## 2. Sound into OBS (the WBS TAP source)

| Call | Use |
|---|---|
| `obs_source_info` | `id`, `type` INPUT, `output_flags` AUDIO, `create`, `destroy`, `update`, `get_properties`, `get_defaults` |
| `obs_source_output_audio` | One block: 8 plane pointers, frames, speakers, format, rate, timestamp in ns ([struct](https://docs.rs/obs-sys/0.3.0/obs_sys/struct.obs_source_audio.html)) |
| `os_gettime_ns` | The clock of the timestamps (monotonic) |
| `obs_properties_add_list`, `obs_property_set_modified_callback` | The lists Group and Output |

- OBS joins a block to the one before it when its time is within 70 ms of the end of that one (`TS_SMOOTHING_THRESHOLD`). A steady time gives a join with no gap; a jump above 70 ms restarts the buffer.
- OBS resamples a source only when the rate, format or layout is not its own. 48 kHz planar float passes as it is.

## 3. Sound out of OBS (the OBS streams)

| Call | Use |
|---|---|
| `obs_enum_sources` | The sources that are there at the start |
| Signals `source_create`, `source_destroy`, `source_rename` of `obs_get_signal_handler` | The sources that come and go |
| `obs_source_add_audio_capture_callback` | The sound of one source: after its filters, before its fader, with the mute state |
| `obs_add_raw_audio_callback` | The mix of one track, 0-5 |

## 4. The Tap

| Thing | Value |
|---|---|
| Streams | `/dev/shm/mxl/<domain>/<flow id>/`: `flow_def.json` + `ring.header` + `ring.data`, or `/dev/shm/mxl/domain-wbs-plugins/<uuid>.mxl-flow/`: `flow_def.json` + `data` + `channels`. Defect: the stream list (`core/src/pick.rs`) reads `flow_definition.json` |
| Console | `wbs-faders-master` (2 ch), `wbs-faders-sub` (8 ch: SUB 1-8), `wbs-faders-aux` (4 ch: AUX 1-4) |
| Ring | Planar 32-bit float, 48 kHz. The write position is in the header; the reader keeps its own place |
| Wake | `GET http://127.0.0.1:8467/api/mxl/flow/<id>/levels`: starts the stream, and keeps the Tap awake 20 s |
| Games | `GET http://127.0.0.1:8467/api/sports/outputs`: the games for the source Ward-Beck Score |
| Sound cards | `GET http://127.0.0.1:8467/api/soundcards`: the named outputs `wbs_out_*`, and which of them a program records |

Environment: `WBS_TAP` (address of the Tap), `WBS_SHM_BASE` (folder of the streams).

## 5. What others do

| Plugin | How | Why not here |
|---|---|---|
| [obs-async-audio-filter](https://www.github.com/norihiro/obs-async-audio-filter) | Resamples a source to the OBS clock | Both run on this computer's clock; a resampler would change the samples |
| NDI plugin | Its own network transport; [a report of sound drift](https://www.github.com/obs-ndi/obs-ndi/issues/959) | A network stack for a signal that is already in memory |
| [MXL](https://gh.r-mj.com/scenarnick/mxl) | The shared memory exchange that the Tap uses | We found no OBS plugin for it in the [plugin list](https://obsproject.com/forum/plugins/) |
