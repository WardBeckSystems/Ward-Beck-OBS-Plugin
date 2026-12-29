#!/bin/bash
# Runs the plugin in the real OBS (Open Broadcaster Software), alone: a virtual screen, a home of its own, no sound server, no live Tap.
# The stand-in console (SUB MODULE - SUB MODULE - core/examples/console.rs) writes `AUX 1-4`; OBS plays `AUX 3` and a 1 kHz file.
#   test/run.sh [seconds]     `REC=1` also records.
#         Needs: obs, Xvfb, ffmpeg. Leaves the log and the recording in $TEST_FOLDER.
set -e
cd "$(dirname "$0")/.."; RUN_SECONDS=${1:-25}
TEST_FOLDER=${TEST_FOLDER:-${T:-$(mktemp -d)}}; export HOME=$TEST_FOLDER/home WBS_SHM_BASE=$TEST_FOLDER/shm WBS_TAP=127.0.0.1:1 XDG_CONFIG_HOME=$TEST_FOLDER/home/.config XDG_RUNTIME_DIR=$TEST_FOLDER/run
CARGO=${CARGO_HOME:-$(getent passwd "$(id -u)" | cut -d: -f6)/.cargo}; export CARGO_HOME=$CARGO RUSTUP_HOME=${RUSTUP_HOME:-${CARGO%/.cargo}/.rustup}
PATH=$CARGO/bin:$PATH cargo build -q --release --examples -p wbs-obs-core; PATH=$CARGO/bin:$PATH cargo build -q --release -p wbs-obs
OBS_SETTINGS=$HOME/.config/obs-studio; mkdir -p $OBS_SETTINGS/basic/{scenes,profiles/T} $WBS_SHM_BASE $XDG_RUNTIME_DIR $OBS_SETTINGS/plugins/wbs-tap/bin/64bit; chmod 700 $XDG_RUNTIME_DIR
cp target/release/libwbs_tap.so $OBS_SETTINGS/plugins/wbs-tap/bin/64bit/wbs-tap.so
ffmpeg -v error -y -f lavfi -i "sine=1000:r=48000:d=120" -af volume=0.5 $TEST_FOLDER/tone.wav
cat > $OBS_SETTINGS/basic/profiles/T/basic.ini <<I
[General]
Name=T
[Output]
Mode=Simple
[SimpleOutput]
FilePath=$TEST_FOLDER
RecFormat2=mkv
RecQuality=Stream
[Audio]
SampleRate=48000
ChannelSetup=Stereo
[Video]
BaseCX=640
BaseCY=360
OutputCX=640
OutputCY=360
I
for settings_file in global user; do printf '[General]\nFirstRun=true\nLastVersion=536870912\nEnableAutoUpdates=false\nInfoIncrement=99\n[Basic]\nProfile=T\nProfileDir=T\nSceneCollection=T\nSceneCollectionFile=T\nConfigOnNewProfile=false\n' > $OBS_SETTINGS/$settings_file.ini; done
python3 - "$TEST_FOLDER" "$OBS_SETTINGS" <<'P'
import json,sys
test_folder,obs_settings=sys.argv[1:]
def source_entry(name,id,uuid,settings,**extra): return dict(name=name,id=id,versioned_id=id,uuid=uuid,settings=settings,mixers=extra.pop('mixers',255),volume=1.0,muted=extra.pop('muted',False),enabled=True,sync=0,flags=0,balance=.5,monitoring_type=0,hotkeys={},filters=[],**extra)
scene_item=lambda name,uuid,item_id:dict(name=name,source_uuid=uuid,id=item_id,visible=True,locked=False,pos=dict(x=0.,y=0.),scale=dict(x=1.,y=1.),rot=0.,align=5,bounds_type=0,bounds_align=0,bounds=dict(x=0.,y=0.),crop_left=0,crop_top=0,crop_right=0,crop_bottom=0)
uuid_of=lambda number:f"aaaaaaaa-0000-4000-8000-{number:012d}"
json.dump(dict(name="T",current_scene="S",current_program_scene="S",scene_order=[dict(name="S")],transitions=[],groups=[],sources=[
 source_entry("Console AUX 3","wbs_tap_source",uuid_of(1),dict(group="CONSOLE",pick="wbs-faders-aux|2|1"),mixers=1),
 source_entry("Camera sound","ffmpeg_source",uuid_of(2),dict(local_file=test_folder+"/tone.wav",looping=True),mixers=2),
 source_entry("Muted mic","ffmpeg_source",uuid_of(3),dict(local_file=test_folder+"/tone.wav",looping=True),mixers=4,muted=True),
 source_entry("S","scene",uuid_of(9),dict(items=[scene_item("Console AUX 3",uuid_of(1),1),scene_item("Camera sound",uuid_of(2),2),scene_item("Muted mic",uuid_of(3),3)],id_counter=3)),
]),open(obs_settings+"/basic/scenes/T.json","w"))
P
target/release/examples/console $RUN_SECONDS 3 > $TEST_FOLDER/console.txt & CONSOLE_PROCESS=$!
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=none QT_QPA_PLATFORM=xcb LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a obs --multi --disable-shutdown-check --disable-updater --collection T --profile T ${REC:+--startrecording} > $TEST_FOLDER/obs.txt 2>&1 & OBS_RUN=$!
sleep $((RUN_SECONDS-4)); ls $WBS_SHM_BASE/domain-wbs-plugins | wc -l
wait $CONSOLE_PROCESS; cat $TEST_FOLDER/console.txt
OBS_PROCESS=$(pgrep -n -f "^obs --multi --disable-shutdown-check" || true); kill -INT $OBS_PROCESS 2>/dev/null || true
for second in 1 2 3 4 5 6 7 8 9 10; do kill -0 $OBS_PROCESS 2>/dev/null || break; sleep 1; done; kill -0 $OBS_PROCESS 2>/dev/null && { echo "OBS did not stop"; kill -9 $OBS_PROCESS; }
wait $OBS_RUN || true
echo "left in shared memory: $(ls $WBS_SHM_BASE/domain-wbs-plugins | grep -c mxl-flow || true)"
grep -iE "wbs-tap|wbs_tap|crash|memory leak|Failed to" $TEST_FOLDER/obs.txt || true
echo "in $TEST_FOLDER"
