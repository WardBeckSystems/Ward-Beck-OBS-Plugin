# Test: Ward-Beck Audio Tap for OBS

OBS (Open Broadcaster Software) is the program that loads this plugin.

## Automated

```sh
cargo test                                                    # core/: 16 tests, no OBS
gcc -fsyntax-only -Itest/stub -I/usr/include/obs test/abi.c   # our structs against the OBS headers
test/run.sh                                                   # the real OBS, alone, with a stand-in console
```

`test/run.sh` needs `obs`, `Xvfb` and `ffmpeg`. It uses its own home folder and shared memory folder. It does not use the live Tap or a sound server.

`core/src/render/reference_tests.rs` compares each piece of the meter bridge (both themes) and the score board with the hash of the picture that was accepted; on Linux on x86-64 only. To accept a new look, see the top of that file.

The tests do not find the known defect in [README.md](README.md): the test of the stream list writes `flow_definition.json`, not `flow_def.json`.

This repository has no `test/module-test.json`. Thus `tools/module-test.mjs` of the XTM does not check it.

## By hand

This procedure uses the live Tap. Do not do it while the console is on air.

1. Run `./install.sh`. Start OBS again.
2. Add the source **Ward-Beck Audio Tap**. Select **Group** CONSOLE and **Output** MASTER.
3. Make sure that the OBS meter moves when the console MASTER has sound.
4. In the XTM, open the OBS bucket. Make sure that OBS LINK shows the OBS streams in green.
5. Add **Ward-Beck Score** and **Ward-Beck Meters**. Make sure that each shows a picture.

## Last test

2026-12-31: `cargo test --locked` (16 passed), the `gcc` header check (passed) and `test/run.sh` with OBS 32.2 on Linux (the plugin loaded, its Tap source played, `OBS PROGRAM` had the same samples as `AUX 3`, no memory leak, no stream left in shared memory). The Meters and Score pictures inside OBS and the procedure by hand: not run. 2026-12-30: `cargo test` (16 passed). 2026-12-24: `cargo test` (15 passed) and the `gcc` header check (passed). `test/run.sh` and the procedure by hand: not run.
