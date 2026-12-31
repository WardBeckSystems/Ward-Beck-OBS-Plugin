// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! OBS (Open Broadcaster Software) into the Tap: each audio source of OBS (cameras, microphones, media, browser, desktop) and its six tracks, each
//! as one stream "OBS <name>".
//!
//! Why: user, 2026-12-16: "i would like all the sources from OBS to be availible in the tap".
//!
//! - A source is sent after its filters and before its fader in OBS. The console has its own fader. A source that is
//!   muted in OBS is silent here too.
//! - The id of the stream is the id that OBS gives the source, so a route in the console holds after a restart.
//! - `Ward-Beck Audio Tap` sources are not sent: the console has them already, and a loop would howl. The tracks carry the mix of
//!   OBS, with these sources in it: take a `Ward-Beck Audio Tap` source off a track to make a mix-minus.
//! - The streams are made and removed on the thread of this file, never on an audio thread of OBS.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use wbs_mxl::{FlowSpecification, Writer};
use wbs_obs_core::names;

use crate::ffi::*;
use crate::{guard, log, text};

/// The most frames of one write. Why: the silence of a muted source is ready before.
const MAXIMUM_FRAMES: usize = 48000;
static SILENCE: [f32; MAXIMUM_FRAMES] = [0.0; MAXIMUM_FRAMES];

/// One stream to the Tap. The writer comes a moment after the source: until then its audio is dropped.
struct Out {
    id: String,
    writer: Mutex<Option<Writer>>,
}

impl Out {
    /// Writes one block of OBS. Real-time safe: when the writer is being made or removed, the block is dropped.
    ///
    /// # Safety
    /// `a` is a block from OBS: planar floats, null planes for channels that are not there.
    unsafe fn write(&self, block: *const audio_data, muted: bool) {
        let Ok(mut writer_slot) = self.writer.try_lock() else { return };
        let Some(writer) = writer_slot.as_mut() else { return };
        let frame_count = ((*block).frames as usize).min(MAXIMUM_FRAMES);
        let mut planes: [&[f32]; MAX_AV_PLANES] = [&SILENCE[..frame_count]; MAX_AV_PLANES];
        if !muted {
            for (plane, pointer) in planes.iter_mut().zip((*block).data) {
                if !pointer.is_null() {
                    *plane = std::slice::from_raw_parts(pointer as *const f32, frame_count);
                }
            }
        }
        let plane_count = writer.channels().min(MAX_AV_PLANES);
        writer.write(&planes[..plane_count]);
    }
}

enum Job {
    Make(Arc<Out>, String),
    Name(Arc<Out>, String),
    Gone(Arc<Out>),
    Stop,
}

struct State {
    jobs: Sender<Job>,
    worker: Option<JoinHandle<()>>,
    /// Each source that is sent, by the address of the OBS source. The callback of OBS has a pointer into the Arc.
    on: HashMap<usize, Arc<Out>>,
    tracks: Vec<Arc<Out>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<Outcome>(change: impl FnOnce(&mut State) -> Outcome) -> Option<Outcome> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut().map(change)
}

/// Gives the rate and the channels of OBS (None: its audio is not on yet).
fn format() -> Option<(u32, usize)> {
    let mut audio_format = obs_audio_info::default();
    // SAFETY: OBS fills the struct.
    let ok = unsafe { obs_get_audio_info(&mut audio_format) };
    (ok && audio_format.samples_per_sec > 0).then_some((audio_format.samples_per_sec, (audio_format.speakers.max(1) as usize).min(MAX_AV_PLANES)))
}

fn make(out: &Out, label: &str) -> bool {
    let Some((rate, channels)) = format() else { return false };
    let flow_specification = FlowSpecification { id: out.id.clone(), label: label.into(), description: "From OBS Studio".into(), channels, rate, ring_length: 0, quantum: 1024 };
    match Writer::create(&wbs_mxl::shared_memory_base(), &flow_specification) {
        Ok(writer) => {
            *out.writer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(writer);
            log(LOG_INFO, &format!("{label} is in the Tap ({channels} channels)"));
            true
        }
        Err(create_error) => {
            // A second OBS with the same scenes: the first one keeps the stream. Tried again each second.
            if create_error.kind() != std::io::ErrorKind::AddrInUse {
                log(LOG_WARNING, &format!("{label}: {create_error}"));
            }
            false
        }
    }
}

fn work(receiver: std::sync::mpsc::Receiver<Job>) {
    let mut wait: Vec<(Arc<Out>, String)> = Vec::new();
    loop {
        match if wait.is_empty() { receiver.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { receiver.recv_timeout(Duration::from_secs(1)) } {
            Ok(Job::Make(out, label)) => {
                if !make(&out, &label) {
                    wait.push((out, label));
                }
            }
            Ok(Job::Name(out, label)) => {
                if let Some(waiting) = wait.iter_mut().find(|waiting| Arc::ptr_eq(&waiting.0, &out)) {
                    waiting.1 = label;
                } else {
                    let writer_folder = out.writer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().map(|writer| writer.directory().to_path_buf());
                    if let Some(folder) = writer_folder {
                        let _ = wbs_mxl::relabel(&folder, &label, "From OBS Studio", None);
                    }
                }
            }
            Ok(Job::Gone(out)) => {
                wait.retain(|waiting| !Arc::ptr_eq(&waiting.0, &out));
                let writer = out.writer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
                drop(writer); // removes the stream
            }
            Err(RecvTimeoutError::Timeout) => wait.retain(|(out, label)| !make(out, label)),
            Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

unsafe extern "C" fn source_audio(out_pointer: *mut c_void, _: *mut obs_source_t, block: *const audio_data, muted: bool) {
    guard((), || (*(out_pointer as *const Out)).write(block, muted))
}

unsafe extern "C" fn track_audio(out_pointer: *mut c_void, _: usize, block: *mut audio_data) {
    guard((), || (*(out_pointer as *const Out)).write(block, false))
}

/// Starts to send one source, when it is an input with audio and not a `Ward-Beck Audio Tap`.
unsafe fn add(source: *mut obs_source_t) {
    if source.is_null()
        || obs_source_get_type(source) != OBS_SOURCE_TYPE_INPUT
        || obs_source_get_output_flags(source) & OBS_SOURCE_AUDIO == 0
        || text(obs_source_get_unversioned_id(source)) == crate::source::ID
    {
        return;
    }
    let (id, label) = (text(obs_source_get_uuid(source)), names::label(&text(obs_source_get_name(source))));
    if !names::safe_id(&id) {
        return;
    }
    let out = with(|state| {
        if state.on.contains_key(&(source as usize)) {
            return None;
        }
        let out = Arc::new(Out { id, writer: Mutex::new(None) });
        state.on.insert(source as usize, out.clone());
        let _ = state.jobs.send(Job::Make(out.clone(), label));
        Some(out)
    });
    if let Some(Some(out)) = out {
        obs_source_add_audio_capture_callback(source, source_audio, Arc::as_ptr(&out) as *mut c_void);
    }
}

unsafe fn source_of(call_data: *mut calldata_t) -> *mut obs_source_t {
    let mut source: *mut obs_source_t = std::ptr::null_mut();
    calldata_get_data(call_data, c"source".as_ptr(), &mut source as *mut _ as *mut c_void, std::mem::size_of::<*mut c_void>());
    source
}

unsafe extern "C" fn on_create(_: *mut c_void, call_data: *mut calldata_t) {
    guard((), || add(source_of(call_data)))
}

unsafe extern "C" fn on_destroy(_: *mut c_void, call_data: *mut calldata_t) {
    guard((), || {
        let source = source_of(call_data);
        with(|state| {
            if let Some(out) = state.on.remove(&(source as usize)) {
                // OBS cleared the callbacks of the source before this signal: no audio comes into `out` any more.
                let _ = state.jobs.send(Job::Gone(out));
            }
        });
    })
}

unsafe extern "C" fn on_rename(_: *mut c_void, call_data: *mut calldata_t) {
    guard((), || {
        let source = source_of(call_data);
        let mut new_name = std::ptr::null();
        calldata_get_string(call_data, c"new_name".as_ptr(), &mut new_name);
        let label = names::label(&text(new_name));
        with(|state| {
            if let Some(out) = state.on.get(&(source as usize)) {
                let _ = state.jobs.send(Job::Name(out.clone(), label));
            }
        });
    })
}

unsafe extern "C" fn on_enum(_: *mut c_void, source: *mut obs_source_t) -> bool {
    guard((), || add(source));
    true
}

const SIGNALS: [(&std::ffi::CStr, SignalCallback); 3] = [(c"source_create", on_create), (c"source_destroy", on_destroy), (c"source_rename", on_rename)];

/// Tells if the user turned the sending off: `{"send": false}` in plugin_config/wbs-tap/config.json of OBS.
fn off() -> bool {
    let configuration_home = std::env::var("XDG_CONFIG_HOME").ok().filter(|text| !text.is_empty()).or_else(|| std::env::var("HOME").ok().map(|home| format!("{home}/.config")));
    configuration_home.and_then(|home_folder| std::fs::read(format!("{home_folder}/obs-studio/plugin_config/wbs-tap/config.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|configuration| configuration["send"] == false)
}

/// Starts the sending: the six tracks now, each source when OBS makes it.
pub fn start() {
    if off() {
        log(LOG_INFO, "the sources of OBS are not sent to the Tap (config.json)");
        return;
    }
    let (jobs, receiver) = channel();
    let worker = std::thread::Builder::new().name("wbs-tap-send".into()).spawn(move || guard((), || work(receiver))).ok();
    let tracks: Vec<Arc<Out>> = (0..MAXIMUM_MIXES).map(|mix_index| Arc::new(Out { id: names::track_id(mix_index), writer: Mutex::new(None) })).collect();
    for (mix_index, track) in tracks.iter().enumerate() {
        let _ = jobs.send(Job::Make(track.clone(), names::track_label(mix_index)));
        // SAFETY: the Arc is in STATE until `stop` has removed the callback.
        unsafe { obs_add_raw_audio_callback(mix_index, std::ptr::null(), track_audio, Arc::as_ptr(track) as *mut c_void) };
    }
    *STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(State { jobs, worker, on: HashMap::new(), tracks });
    // SAFETY: the handlers live as long as the module; `stop` disconnects them.
    unsafe {
        let handler = obs_get_signal_handler();
        for (signal_name, callback) in SIGNALS {
            signal_handler_connect(handler, signal_name.as_ptr(), callback, std::ptr::null_mut());
        }
        obs_enum_sources(on_enum, std::ptr::null_mut());
    }
}

/// Stops the sending and removes the streams. OBS calls it before it frees its sources.
pub fn stop() {
    // SAFETY: as in `start`. The lock of STATE is not held: the handlers take it.
    unsafe {
        let handler = obs_get_signal_handler();
        if !handler.is_null() {
            for (signal_name, callback) in SIGNALS {
                signal_handler_disconnect(handler, signal_name.as_ptr(), callback, std::ptr::null_mut());
            }
        }
    }
    let Some(mut state) = STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() else { return };
    for (mix_index, track) in state.tracks.iter().enumerate() {
        unsafe { obs_remove_raw_audio_callback(mix_index, track_audio, Arc::as_ptr(track) as *mut c_void) };
    }
    for (source, out) in &state.on {
        // SAFETY: a source in the map is alive: `on_destroy` removes it.
        unsafe { obs_source_remove_audio_capture_callback(*source as *mut obs_source_t, source_audio, Arc::as_ptr(out) as *mut c_void) };
    }
    for out in state.tracks.drain(..).chain(state.on.drain().map(|entry| entry.1)) {
        let _ = state.jobs.send(Job::Gone(out));
    }
    let _ = state.jobs.send(Job::Stop);
    if let Some(worker_thread) = state.worker.take() {
        let _ = worker_thread.join();
    }
}
