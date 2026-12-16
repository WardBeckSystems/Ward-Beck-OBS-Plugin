#!/bin/bash
# Runs the plugin in the real OBS, alone: a virtual screen, a home of its own, no sound server, no live Tap.
# The stand-in console (core/examples/console.rs) writes AUX 1-4; OBS plays AUX 3 and a 1 kHz file.
#   test/run.sh [seconds]     REC=1 also records.
#         Needs: obs, Xvfb, ffmpeg. Leaves the log and the recording in $T.
set -e
cd "$(dirname "$0")/.."; SECS=${1:-25}
T=${T:-$(mktemp -d)}; export HOME=$T/home WBS_SHM_BASE=$T/shm WBS_TAP=127.0.0.1:1 XDG_CONFIG_HOME=$T/home/.config XDG_RUNTIME_DIR=$T/run
CARGO=${CARGO_HOME:-$(getent passwd "$(id -u)" | cut -d: -f6)/.cargo}; export CARGO_HOME=$CARGO RUSTUP_HOME=${RUSTUP_HOME:-${CARGO%/.cargo}/.rustup}
PATH=$CARGO/bin:$PATH cargo build -q --release --examples -p wbs-obs-core; PATH=$CARGO/bin:$PATH cargo build -q --release -p wbs-obs
O=$HOME/.config/obs-studio; mkdir -p $O/basic/{scenes,profiles/T} $WBS_SHM_BASE $XDG_RUNTIME_DIR $O/plugins/wbs-tap/bin/64bit; chmod 700 $XDG_RUNTIME_DIR
cp target/release/libwbs_tap.so $O/plugins/wbs-tap/bin/64bit/wbs-tap.so
ffmpeg -v error -y -f lavfi -i "sine=1000:r=48000:d=120" -af volume=0.5 $T/tone.wav
cat > $O/basic/profiles/T/basic.ini <<I
[General]
Name=T
[Output]
Mode=Simple
[SimpleOutput]
FilePath=$T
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
for f in global user; do printf '[General]\nFirstRun=true\nLastVersion=536870912\nEnableAutoUpdates=false\nInfoIncrement=99\n[Basic]\nProfile=T\nProfileDir=T\nSceneCollection=T\nSceneCollectionFile=T\nConfigOnNewProfile=false\n' > $O/$f.ini; done
python3 - "$T" "$O" <<'P'
import json,sys
T,O=sys.argv[1:]
def src(name,id,uuid,settings,**k): return dict(name=name,id=id,versioned_id=id,uuid=uuid,settings=settings,mixers=k.pop('mixers',255),volume=1.0,muted=k.pop('muted',False),enabled=True,sync=0,flags=0,balance=.5,monitoring_type=0,hotkeys={},filters=[],**k)
it=lambda n,u,i:dict(name=n,source_uuid=u,id=i,visible=True,locked=False,pos=dict(x=0.,y=0.),scale=dict(x=1.,y=1.),rot=0.,align=5,bounds_type=0,bounds_align=0,bounds=dict(x=0.,y=0.),crop_left=0,crop_top=0,crop_right=0,crop_bottom=0)
U=lambda n:f"aaaaaaaa-0000-4000-8000-{n:012d}"
json.dump(dict(name="T",current_scene="S",current_program_scene="S",scene_order=[dict(name="S")],transitions=[],groups=[],sources=[
 src("Console AUX 3","wbs_tap_source",U(1),dict(group="CONSOLE",pick="wbs-faders-aux|2|1"),mixers=1),
 src("Camera sound","ffmpeg_source",U(2),dict(local_file=T+"/tone.wav",looping=True),mixers=2),
 src("Muted mic","ffmpeg_source",U(3),dict(local_file=T+"/tone.wav",looping=True),mixers=4,muted=True),
 src("S","scene",U(9),dict(items=[it("Console AUX 3",U(1),1),it("Camera sound",U(2),2),it("Muted mic",U(3),3)],id_counter=3)),
]),open(O+"/basic/scenes/T.json","w"))
P
target/release/examples/console $SECS 3 > $T/console.txt & C=$!
env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=none QT_QPA_PLATFORM=xcb LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a obs --multi --disable-shutdown-check --disable-updater --collection T --profile T ${REC:+--startrecording} > $T/obs.txt 2>&1 & X=$!
sleep $((SECS-4)); ls $WBS_SHM_BASE/domain-wbs-plugins | wc -l
wait $C; cat $T/console.txt
PID=$(pgrep -n -f "^obs --multi --disable-shutdown-check" || true); kill -INT $PID 2>/dev/null || true
for i in 1 2 3 4 5 6 7 8 9 10; do kill -0 $PID 2>/dev/null || break; sleep 1; done; kill -0 $PID 2>/dev/null && { echo "OBS did not stop"; kill -9 $PID; }
wait $X || true
echo "left in shared memory: $(ls $WBS_SHM_BASE/domain-wbs-plugins | grep -c mxl-flow || true)"
grep -iE "wbs-tap|wbs_tap|crash|memory leak|Failed to" $T/obs.txt || true
echo "in $T"
