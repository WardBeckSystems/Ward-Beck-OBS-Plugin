// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The OBS (Open Broadcaster Software) plugin of the Ward-Beck Audio Tap.
//!
//! - source.rs: the source `Ward-Beck Audio Tap` plays a bus of the console (`MASTER`, `SUB 1-8`, `AUX 1-4`) or any Tap stream in OBS.
//! - meters_source.rs: the source `Ward-Beck Meters`, the meter bridge drawn from a stream.
//! - score_source.rs: the source `Ward-Beck Score`, the board of a game of the SPORTS racks (always listed).
//! - send.rs: each audio source of OBS, and its six tracks, as streams of the Tap.
//!
//! Both go through MXL (Media eXchange Layer) shared memory: no sound card, no network, no change to a sample.

mod ffi;
mod meters_source;
mod score_source;
mod send;
mod source;

use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Runs `work`; a panic gives `or`. Why: a panic that leaves Rust stops OBS, and with it the show.
pub(crate) fn guard<Outcome>(or: Outcome, work: impl FnOnce() -> Outcome) -> Outcome {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(or)
}

/// Writes one line to the log of OBS.
pub(crate) fn log(level: i32, text: &str) {
    if let Ok(line_text) = CString::new(format!("[wbs-tap] {text}")) {
        // SAFETY: a fixed format with one string.
        unsafe { ffi::blog(level, c"%s".as_ptr(), line_text.as_ptr()) };
    }
}

/// Gives a C string as text ("" for null).
///
/// # Safety
/// `text_pointer` is null or a C string.
pub(crate) unsafe fn text(text_pointer: *const c_char) -> String {
    if text_pointer.is_null() { String::new() } else { CStr::from_ptr(text_pointer).to_string_lossy().into_owned() }
}

#[no_mangle]
pub extern "C" fn obs_module_set_pointer(_module: *mut c_void) {}

#[no_mangle]
pub extern "C" fn obs_module_ver() -> u32 {
    ffi::API_VERSION
}

#[no_mangle]
pub extern "C" fn obs_module_name() -> *const c_char {
    c"Ward-Beck Audio Tap".as_ptr()
}

#[no_mangle]
pub extern "C" fn obs_module_description() -> *const c_char {
    c"The buses of the Ward-Beck console in OBS, and the sources of OBS in the console.".as_ptr()
}

#[no_mangle]
pub extern "C" fn obs_module_author() -> *const c_char {
    c"Ward-Beck Systems".as_ptr()
}

#[no_mangle]
pub extern "C" fn obs_module_load() -> bool {
    guard(false, || {
        source::register();
        meters_source::register();
        score_source::register();
        send::start();
        log(ffi::LOG_INFO, concat!("version ", env!("CARGO_PKG_VERSION")));
        true
    })
}

#[no_mangle]
pub extern "C" fn obs_module_unload() {
    guard((), send::stop);
}
