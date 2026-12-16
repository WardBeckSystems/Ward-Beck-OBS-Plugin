// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! OBS into the Tap: each audio source of OBS (cameras, microphones, media, browser, desktop) and its six tracks, each
//! as one stream "OBS <name>".
//!
//! Why: user, 2026-12-16: "i would like all the sources from OBS to be availible in the tap".
//!
//! - A source is sent after its filters and before its fader in OBS. The console has its own fader. A source that is
//!   muted in OBS is silent here too.
//! - The id of the stream is the id that OBS gives the source, so a route in the console holds after a restart.
//! - "WBS TAP" sources are not sent: the console has them already, and a loop would howl. The tracks carry the mix of
//!   OBS, with these sources in it: take a "WBS TAP" source off a track to make a mix-minus.
//! - The streams are made and removed on the thread of this file, never on an audio thread of OBS.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use wbs_mxl::{FlowSpec, Writer};
use wbs_obs_core::names;

use crate::ffi::*;
use crate::{guard, log, text};

/// The most frames of one write. Why: the silence of a muted source is ready before.
const MAX: usize = 48000;
static SILENCE: [f32; MAX] = [0.0; MAX];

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
    unsafe fn write(&self, a: *const audio_data, muted: bool) {
        let Ok(mut g) = self.writer.try_lock() else { return };
        let Some(w) = g.as_mut() else { return };
        let n = ((*a).frames as usize).min(MAX);
        let mut ch: [&[f32]; MAX_AV_PLANES] = [&SILENCE[..n]; MAX_AV_PLANES];
        if !muted {
            for (c, p) in ch.iter_mut().zip((*a).data) {
                if !p.is_null() {
                    *c = std::slice::from_raw_parts(p as *const f32, n);
                }
            }
        }
        let k = w.channels().min(MAX_AV_PLANES);
        w.write(&ch[..k]);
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

fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}

/// Gives the rate and the channels of OBS (None: its audio is not on yet).
fn format() -> Option<(u32, usize)> {
    let mut i = obs_audio_info::default();
    // SAFETY: OBS fills the struct.
    let ok = unsafe { obs_get_audio_info(&mut i) };
    (ok && i.samples_per_sec > 0).then_some((i.samples_per_sec, (i.speakers.max(1) as usize).min(MAX_AV_PLANES)))
}

fn make(o: &Out, label: &str) -> bool {
    let Some((rate, channels)) = format() else { return false };
    let spec = FlowSpec { id: o.id.clone(), label: label.into(), description: "From OBS Studio".into(), channels, rate, ring_len: 0, quantum: 1024 };
    match Writer::create(&wbs_mxl::shm_base(), &spec) {
        Ok(w) => {
            *o.writer.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
            log(LOG_INFO, &format!("{label} is in the Tap ({channels} ch)"));
            true
        }
        Err(e) => {
            // A second OBS with the same scenes: the first one keeps the stream. Tried again each second.
            if e.kind() != std::io::ErrorKind::AddrInUse {
                log(LOG_WARNING, &format!("{label}: {e}"));
            }
            false
        }
    }
}

fn work(rx: std::sync::mpsc::Receiver<Job>) {
    let mut wait: Vec<(Arc<Out>, String)> = Vec::new();
    loop {
        match if wait.is_empty() { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(Duration::from_secs(1)) } {
            Ok(Job::Make(o, l)) => {
                if !make(&o, &l) {
                    wait.push((o, l));
                }
            }
            Ok(Job::Name(o, l)) => {
                if let Some(w) = wait.iter_mut().find(|w| Arc::ptr_eq(&w.0, &o)) {
                    w.1 = l;
                } else {
                    let dir = o.writer.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|w| w.dir().to_path_buf());
                    if let Some(d) = dir {
                        let _ = wbs_mxl::relabel(&d, &l, "From OBS Studio", None);
                    }
                }
            }
            Ok(Job::Gone(o)) => {
                wait.retain(|w| !Arc::ptr_eq(&w.0, &o));
                let w = o.writer.lock().unwrap_or_else(|e| e.into_inner()).take();
                drop(w); // removes the stream
            }
            Err(RecvTimeoutError::Timeout) => wait.retain(|(o, l)| !make(o, l)),
            Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

unsafe extern "C" fn source_audio(param: *mut c_void, _: *mut obs_source_t, a: *const audio_data, muted: bool) {
    guard((), || (*(param as *const Out)).write(a, muted))
}

unsafe extern "C" fn track_audio(param: *mut c_void, _: usize, a: *mut audio_data) {
    guard((), || (*(param as *const Out)).write(a, false))
}

/// Starts to send one source, when it is an input with audio and not a "WBS TAP".
unsafe fn add(src: *mut obs_source_t) {
    if src.is_null()
        || obs_source_get_type(src) != OBS_SOURCE_TYPE_INPUT
        || obs_source_get_output_flags(src) & OBS_SOURCE_AUDIO == 0
        || text(obs_source_get_unversioned_id(src)) == crate::source::ID
    {
        return;
    }
    let (id, label) = (text(obs_source_get_uuid(src)), names::label(&text(obs_source_get_name(src))));
    if !names::safe_id(&id) {
        return;
    }
    let out = with(|s| {
        if s.on.contains_key(&(src as usize)) {
            return None;
        }
        let o = Arc::new(Out { id, writer: Mutex::new(None) });
        s.on.insert(src as usize, o.clone());
        let _ = s.jobs.send(Job::Make(o.clone(), label));
        Some(o)
    });
    if let Some(Some(o)) = out {
        obs_source_add_audio_capture_callback(src, source_audio, Arc::as_ptr(&o) as *mut c_void);
    }
}

unsafe fn source_of(cd: *mut calldata_t) -> *mut obs_source_t {
    let mut p: *mut obs_source_t = std::ptr::null_mut();
    calldata_get_data(cd, c"source".as_ptr(), &mut p as *mut _ as *mut c_void, std::mem::size_of::<*mut c_void>());
    p
}

unsafe extern "C" fn on_create(_: *mut c_void, cd: *mut calldata_t) {
    guard((), || add(source_of(cd)))
}

unsafe extern "C" fn on_destroy(_: *mut c_void, cd: *mut calldata_t) {
    guard((), || {
        let src = source_of(cd);
        with(|s| {
            if let Some(o) = s.on.remove(&(src as usize)) {
                // OBS cleared the callbacks of the source before this signal: no audio comes into `o` any more.
                let _ = s.jobs.send(Job::Gone(o));
            }
        });
    })
}

unsafe extern "C" fn on_rename(_: *mut c_void, cd: *mut calldata_t) {
    guard((), || {
        let src = source_of(cd);
        let mut n = std::ptr::null();
        calldata_get_string(cd, c"new_name".as_ptr(), &mut n);
        let label = names::label(&text(n));
        with(|s| {
            if let Some(o) = s.on.get(&(src as usize)) {
                let _ = s.jobs.send(Job::Name(o.clone(), label));
            }
        });
    })
}

unsafe extern "C" fn on_enum(_: *mut c_void, src: *mut obs_source_t) -> bool {
    guard((), || add(src));
    true
}

const SIGNALS: [(&std::ffi::CStr, SignalCb); 3] = [(c"source_create", on_create), (c"source_destroy", on_destroy), (c"source_rename", on_rename)];

/// Tells if the user turned the sending off: `{"send": false}` in plugin_config/wbs-tap/config.json of OBS.
fn off() -> bool {
    let dir = std::env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.is_empty()).or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.config")));
    dir.and_then(|d| std::fs::read(format!("{d}/obs-studio/plugin_config/wbs-tap/config.json")).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v| v["send"] == false)
}

/// Starts the sending: the six tracks now, each source when OBS makes it.
pub fn start() {
    if off() {
        log(LOG_INFO, "the sources of OBS are not sent to the Tap (config.json)");
        return;
    }
    let (jobs, rx) = channel();
    let worker = std::thread::Builder::new().name("wbs-tap-send".into()).spawn(move || guard((), || work(rx))).ok();
    let tracks: Vec<Arc<Out>> = (0..MAX_MIXES).map(|i| Arc::new(Out { id: names::track_id(i), writer: Mutex::new(None) })).collect();
    for (i, t) in tracks.iter().enumerate() {
        let _ = jobs.send(Job::Make(t.clone(), names::track_label(i)));
        // SAFETY: the Arc is in STATE until `stop` has removed the callback.
        unsafe { obs_add_raw_audio_callback(i, std::ptr::null(), track_audio, Arc::as_ptr(t) as *mut c_void) };
    }
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State { jobs, worker, on: HashMap::new(), tracks });
    // SAFETY: the handlers live as long as the module; `stop` disconnects them.
    unsafe {
        let h = obs_get_signal_handler();
        for (n, cb) in SIGNALS {
            signal_handler_connect(h, n.as_ptr(), cb, std::ptr::null_mut());
        }
        obs_enum_sources(on_enum, std::ptr::null_mut());
    }
}

/// Stops the sending and removes the streams. OBS calls it before it frees its sources.
pub fn stop() {
    // SAFETY: as in `start`. The lock of STATE is not held: the handlers take it.
    unsafe {
        let h = obs_get_signal_handler();
        if !h.is_null() {
            for (n, cb) in SIGNALS {
                signal_handler_disconnect(h, n.as_ptr(), cb, std::ptr::null_mut());
            }
        }
    }
    let Some(mut s) = STATE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    for (i, t) in s.tracks.iter().enumerate() {
        unsafe { obs_remove_raw_audio_callback(i, track_audio, Arc::as_ptr(t) as *mut c_void) };
    }
    for (src, o) in &s.on {
        // SAFETY: a source in the map is alive: `on_destroy` removes it.
        unsafe { obs_source_remove_audio_capture_callback(*src as *mut obs_source_t, source_audio, Arc::as_ptr(o) as *mut c_void) };
    }
    for o in s.tracks.drain(..).chain(s.on.drain().map(|x| x.1)) {
        let _ = s.jobs.send(Job::Gone(o));
    }
    let _ = s.jobs.send(Job::Stop);
    if let Some(w) = s.worker.take() {
        let _ = w.join();
    }
}
