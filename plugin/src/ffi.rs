// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The part of the libobs C API (Application Programming Interface) that this plugin uses, written by hand from the headers of OBS (Open Broadcaster Software) 32.2 (docs/API.md).
//!
//! Why by hand: the plugin then builds with Rust alone, without the OBS headers. test/abi.c compares each size and
//! offset with the headers.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void};

macro_rules! opaque { ($($name:ident)*) => { $(#[repr(C)] pub struct $name { _private: [u8; 0] })* } }
opaque!(obs_source_t obs_data_t obs_properties_t obs_property_t signal_handler_t calldata_t);

pub const MAX_AV_PLANES: usize = 8;
pub const MAXIMUM_MIXES: usize = 6;
pub const OBS_SOURCE_TYPE_INPUT: c_int = 0;
pub const OBS_SOURCE_VIDEO: u32 = 1 << 0;
pub const OBS_SOURCE_AUDIO: u32 = 1 << 1;
pub const OBS_SOURCE_ASYNC: u32 = 1 << 2;
pub const OBS_SOURCE_ASYNC_VIDEO: u32 = OBS_SOURCE_ASYNC | OBS_SOURCE_VIDEO;
pub const AUDIO_FORMAT_FLOAT_PLANAR: c_int = 8;
pub const VIDEO_FORMAT_BGRA: c_int = 7;
pub const OBS_ICON_TYPE_AUDIO_INPUT: c_int = 4;
pub const OBS_ICON_TYPE_CUSTOM: c_int = 13;
pub const OBS_COMBO_TYPE_LIST: c_int = 2;
pub const OBS_COMBO_FORMAT_STRING: c_int = 3;
pub const LOG_WARNING: c_int = 200;
pub const LOG_INFO: c_int = 300;
/// The API that the plugin needs, 30.0. Why: OBS refuses a module made for a newer API than its own.
pub const API_VERSION: u32 = 30 << 24;

#[repr(C)]
pub struct obs_source_frame {
    pub data: [*mut u8; MAX_AV_PLANES],
    pub linesize: [u32; MAX_AV_PLANES],
    pub width: u32,
    pub height: u32,
    pub timestamp: u64,
    pub format: c_int,
    pub color_matrix: [f32; 16],
    pub full_range: bool,
    pub max_luminance: u16,
    pub color_range_min: [f32; 3],
    pub color_range_max: [f32; 3],
    pub flip: bool,
    pub flags: u8,
    pub trc: u8,
    pub _pad: [u8; 5],
    pub refs: isize,
    pub prev_frame: bool,
}

#[repr(C)]
pub struct obs_source_audio {
    pub data: [*const u8; MAX_AV_PLANES],
    pub frames: u32,
    pub speakers: c_int,
    pub format: c_int,
    pub samples_per_sec: u32,
    pub timestamp: u64,
}

#[repr(C)]
pub struct audio_data {
    pub data: [*mut u8; MAX_AV_PLANES],
    pub frames: u32,
    pub timestamp: u64,
}

#[repr(C)]
#[derive(Default)]
pub struct obs_audio_info {
    pub samples_per_sec: u32,
    pub speakers: c_int,
}

type Unused = Option<unsafe extern "C" fn()>;

/// `struct obs_source_info`, up to `icon_type`. Why not all of it: OBS takes the size, and sets the rest to 0.
#[repr(C)]
pub struct obs_source_info {
    pub id: *const c_char,
    pub kind: c_int,
    pub output_flags: u32,
    pub get_name: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub create: Option<unsafe extern "C" fn(*mut obs_data_t, *mut obs_source_t) -> *mut c_void>,
    pub destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub get_width: Unused,
    pub get_height: Unused,
    pub get_defaults: Option<unsafe extern "C" fn(*mut obs_data_t)>,
    pub get_properties: Option<unsafe extern "C" fn(*mut c_void) -> *mut obs_properties_t>,
    pub update: Option<unsafe extern "C" fn(*mut c_void, *mut obs_data_t)>,
    /// activate … audio_mix: 26 callbacks and pointers that an audio source does not use.
    pub unused: [Unused; 26],
    pub icon_type: c_int,
}

pub type CaptureCallback = unsafe extern "C" fn(*mut c_void, *mut obs_source_t, *const audio_data, bool);
pub type RawCallback = unsafe extern "C" fn(*mut c_void, usize, *mut audio_data);
pub type SignalCallback = unsafe extern "C" fn(*mut c_void, *mut calldata_t);
pub type ModifiedCallback = unsafe extern "C" fn(*mut obs_properties_t, *mut obs_property_t, *mut obs_data_t) -> bool;

extern "C" {
    pub fn blog(level: c_int, format: *const c_char, ...);
    pub fn os_gettime_ns() -> u64;
    pub fn obs_register_source_s(source_type: *const obs_source_info, size: usize);
    pub fn obs_get_audio_info(audio_format: *mut obs_audio_info) -> bool;
    pub fn obs_source_output_audio(source: *mut obs_source_t, audio: *const obs_source_audio);
    pub fn obs_source_output_video(source: *mut obs_source_t, frame: *const obs_source_frame);
    pub fn obs_enum_sources(callback: unsafe extern "C" fn(*mut c_void, *mut obs_source_t) -> bool, callback_data: *mut c_void);
    pub fn obs_source_get_name(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_uuid(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_unversioned_id(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_type(source: *const obs_source_t) -> c_int;
    pub fn obs_source_get_output_flags(source: *const obs_source_t) -> u32;
    pub fn obs_source_add_audio_capture_callback(source: *mut obs_source_t, callback: CaptureCallback, callback_data: *mut c_void);
    pub fn obs_source_remove_audio_capture_callback(source: *mut obs_source_t, callback: CaptureCallback, callback_data: *mut c_void);
    pub fn obs_add_raw_audio_callback(mix: usize, conversion: *const c_void, callback: RawCallback, callback_data: *mut c_void);
    pub fn obs_remove_raw_audio_callback(mix: usize, callback: RawCallback, callback_data: *mut c_void);
    pub fn obs_get_signal_handler() -> *mut signal_handler_t;
    pub fn signal_handler_connect(handler: *mut signal_handler_t, signal: *const c_char, callback: SignalCallback, data: *mut c_void);
    pub fn signal_handler_disconnect(handler: *mut signal_handler_t, signal: *const c_char, callback: SignalCallback, data: *mut c_void);
    pub fn calldata_get_data(data: *const calldata_t, name: *const c_char, out: *mut c_void, size: usize) -> bool;
    pub fn calldata_get_string(data: *const calldata_t, name: *const c_char, out: *mut *const c_char) -> bool;
    pub fn obs_data_get_string(data: *mut obs_data_t, name: *const c_char) -> *const c_char;
    pub fn obs_data_set_default_string(data: *mut obs_data_t, name: *const c_char, value: *const c_char);
    pub fn obs_data_get_bool(data: *mut obs_data_t, name: *const c_char) -> bool;
    pub fn obs_data_set_default_bool(data: *mut obs_data_t, name: *const c_char, value: bool);
    pub fn obs_properties_create() -> *mut obs_properties_t;
    pub fn obs_properties_get(properties: *mut obs_properties_t, name: *const c_char) -> *mut obs_property_t;
    pub fn obs_properties_add_list(properties: *mut obs_properties_t, name: *const c_char, text: *const c_char, kind: c_int, format: c_int) -> *mut obs_property_t;
    pub fn obs_properties_add_bool(properties: *mut obs_properties_t, name: *const c_char, text: *const c_char) -> *mut obs_property_t;
    pub fn obs_property_list_clear(property: *mut obs_property_t);
    pub fn obs_property_list_add_string(property: *mut obs_property_t, name: *const c_char, value: *const c_char) -> usize;
    pub fn obs_property_set_modified_callback(property: *mut obs_property_t, callback: ModifiedCallback);
}

// The same numbers as test/abi.c, which checks them against the headers of OBS.
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(offset_of!(obs_source_info, kind) == 8 && offset_of!(obs_source_info, output_flags) == 12);
    assert!(offset_of!(obs_source_info, get_name) == 16 && offset_of!(obs_source_info, create) == 24 && offset_of!(obs_source_info, destroy) == 32);
    assert!(offset_of!(obs_source_info, get_defaults) == 56 && offset_of!(obs_source_info, get_properties) == 64 && offset_of!(obs_source_info, update) == 72);
    assert!(offset_of!(obs_source_info, unused) == 80 && offset_of!(obs_source_info, icon_type) == 288);
    assert!(offset_of!(obs_source_audio, frames) == 64 && offset_of!(obs_source_audio, speakers) == 68 && offset_of!(obs_source_audio, format) == 72);
    assert!(offset_of!(obs_source_audio, samples_per_sec) == 76 && offset_of!(obs_source_audio, timestamp) == 80);
    assert!(offset_of!(audio_data, frames) == 64 && offset_of!(audio_data, timestamp) == 72 && size_of::<obs_audio_info>() == 8);
    assert!(size_of::<obs_source_frame>() == 232);
    assert!(offset_of!(obs_source_frame, linesize) == 64 && offset_of!(obs_source_frame, width) == 96 && offset_of!(obs_source_frame, height) == 100);
    assert!(offset_of!(obs_source_frame, timestamp) == 104 && offset_of!(obs_source_frame, format) == 112 && offset_of!(obs_source_frame, full_range) == 180);
    assert!(offset_of!(obs_source_frame, flip) == 208 && offset_of!(obs_source_frame, trc) == 210 && offset_of!(obs_source_frame, prev_frame) == 224);
};
