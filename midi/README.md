# MIDI 2.0 profile: Ward-Beck-OBS-Plugin

Draft, under the development manufacturer identifier 7D. Written by `midi2_profiles.py` of the site building tools; do not edit by hand.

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

Profile `7D 00 00 0D 01`. Resources: ResourceList, DeviceInfo, X-State, X-ParameterList, X-Blocks.

The order is that of every control protocol of the Tap: the inputs, then the named parameters, then bare numbered controls.

### Inputs (source connected, signal state, level)

The Tap knows no input of this device.

### Parameters

| Parameter | Kind |
|---|---|
| `timer/a/running` | bool |
| `timer/b/running` | bool |
