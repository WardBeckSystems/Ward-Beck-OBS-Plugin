/* The sizes and offsets of plugin/src/ffi.rs, checked against the headers of OBS (Open Broadcaster Software): gcc -fsyntax-only -I/usr/include/obs test/abi.c */
#include <stddef.h>
#include <obs.h>
#include <obs-module.h>
#define AT(structure, field, offset) _Static_assert(offsetof(struct structure, field) == offset, #structure "." #field)
AT(obs_source_info, id, 0); AT(obs_source_info, type, 8); AT(obs_source_info, output_flags, 12);
AT(obs_source_info, get_name, 16); AT(obs_source_info, create, 24); AT(obs_source_info, destroy, 32);
AT(obs_source_info, get_defaults, 56); AT(obs_source_info, get_properties, 64); AT(obs_source_info, update, 72);
AT(obs_source_info, activate, 80); AT(obs_source_info, icon_type, 288);
AT(obs_source_audio, data, 0); AT(obs_source_audio, frames, 64); AT(obs_source_audio, speakers, 68);
AT(obs_source_audio, format, 72); AT(obs_source_audio, samples_per_sec, 76); AT(obs_source_audio, timestamp, 80);
AT(audio_data, data, 0); AT(audio_data, frames, 64); AT(audio_data, timestamp, 72);
AT(obs_audio_info, samples_per_sec, 0); AT(obs_audio_info, speakers, 4);
_Static_assert(sizeof(struct obs_audio_info) == 8 && MAX_AV_PLANES == 8 && MAX_AUDIO_MIXES == 6, "counts");
_Static_assert(OBS_SOURCE_TYPE_INPUT == 0 && OBS_SOURCE_AUDIO == 2 && OBS_SOURCE_ASYNC_VIDEO == 5 && AUDIO_FORMAT_FLOAT_PLANAR == 8 && VIDEO_FORMAT_BGRA == 7, "source");
_Static_assert(OBS_ICON_TYPE_AUDIO_INPUT == 4 && OBS_ICON_TYPE_CUSTOM == 13 && OBS_COMBO_TYPE_LIST == 2 && OBS_COMBO_FORMAT_STRING == 3, "ui");
AT(obs_source_frame, data, 0); AT(obs_source_frame, linesize, 64); AT(obs_source_frame, width, 96);
AT(obs_source_frame, height, 100); AT(obs_source_frame, timestamp, 104); AT(obs_source_frame, format, 112);
AT(obs_source_frame, full_range, 180); AT(obs_source_frame, flip, 208); AT(obs_source_frame, trc, 210);
AT(obs_source_frame, prev_frame, 224);
_Static_assert(sizeof(struct obs_source_frame) == 232, "obs_source_frame");
_Static_assert(SPEAKERS_MONO == 1 && SPEAKERS_STEREO == 2 && SPEAKERS_2POINT1 == 3 && SPEAKERS_4POINT0 == 4 && SPEAKERS_4POINT1 == 5 && SPEAKERS_5POINT1 == 6 && SPEAKERS_7POINT1 == 8, "layouts");
_Static_assert(LOG_WARNING == 200 && LOG_INFO == 300, "log");
