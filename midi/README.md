# MIDI 2.0 profile: Ward-Beck-OBS-Plugin

Draft, under the development manufacturer identifier 7D. Written by `tools/midi2_profiles.py`; do not edit by hand.

## Profile messages (universal System Exclusive sub-ID 2)

| Sub-ID | Message |
|---|---|
| `20` | Profile Inquiry |
| `21` | Reply to Profile Inquiry |
| `22` | Set Profile On |
| `23` | Set Profile Off |
| `24` | Profile Enabled Report |
| `25` | Profile Disabled Report |

## timer (bucket TIMING, 13)

Profile `7D 00 00 0D 01`. Resources: ResourceList, DeviceInfo, State.

| Parameter | Kind |
|---|---|
| `timer/a/running` | bool |
| `timer/b/running` | bool |
