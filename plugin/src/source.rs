// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The source `Ward-Beck Audio Tap`: a bus of the console, or any stream of the Tap, in OBS (Open Broadcaster Software).

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use wbs_obs_core::clock::BlockClock;
use wbs_obs_core::follow::{find_directory, Follow, MAXIMUM_BLOCK};
use wbs_obs_core::{pick, tap};

use crate::ffi::*;
use crate::{guard, log, text};

/// The id of the source type. Why: send.rs does not send this source back to the Tap.
pub const ID: &str = "wbs_tap_source";
const GROUP: &std::ffi::CStr = c"group";
const PICK: &std::ffi::CStr = c"pick";
/// The time between two looks at the ring. Why: the Tap writes 5.3 milliseconds at a time.
const LOOK: Duration = Duration::from_millis(5);
/// The time between two wants. Why: the Tap sleeps 20 seconds after the last one.
const WANT: Duration = Duration::from_secs(5);

struct Source {
    pick: Arc<Mutex<Option<pick::Pick>>>,
    run: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

/// The pointer of the OBS source, for the player thread. SAFETY: `destroy` joins the thread before OBS frees it.
struct SourcePointer(*mut obs_source_t);
unsafe impl Send for SourcePointer {}

/// Plays the pick into OBS until `run` goes off.
fn play(source_pointer: SourcePointer, selection: Arc<Mutex<Option<pick::Pick>>>, run: Arc<AtomicBool>) {
    let source_pointer = source_pointer;
    let base = wbs_mxl::shared_memory_base();
    let mut plane_buffers = vec![vec![0.0f32; MAXIMUM_BLOCK]; MAX_AV_PLANES];
    let (mut now_on, mut ring): (Option<pick::Pick>, Option<Follow>) = (None, None);
    let mut clock = BlockClock::new(48000);
    let (mut looked, mut moved) = (None::<Instant>, Instant::now());
    while run.load(Ordering::Acquire) {
        std::thread::sleep(LOOK);
        let want = selection.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if want != now_on {
            (now_on, ring, looked) = (want, None, None);
        }
        let Some(current_pick) = &now_on else { continue };
        // Open the ring, one try each half second. Why: the Tap can start after OBS, and makes a ring at its first want.
        // A ring that stands still can be an old one: the Tap makes its rings again when it starts.
        if looked.is_none_or(|last_look| last_look.elapsed() > Duration::from_millis(500)) {
            looked = Some(Instant::now());
            if ring.as_ref().is_some_and(|follower| !follower.current()) {
                ring = None;
            }
            if ring.is_none() {
                if let Some(follower) = find_directory(&base, &current_pick.flow).and_then(|folder| Follow::open(&folder).ok()) {
                    clock = BlockClock::new(follower.flow.rate);
                    moved = Instant::now();
                    ring = Some(follower);
                }
            }
        }
        let Some(follower) = ring.as_mut() else { continue };
        let width = current_pick.width(follower.flow.channels);
        loop {
            let frame_count = follower.read(current_pick.first, &mut plane_buffers[..width]);
            if frame_count == 0 {
                break;
            }
            if moved.elapsed() > Duration::from_millis(300) {
                clock.reset();
            }
            moved = Instant::now();
            // SAFETY: the clock of libobs; `data` points to `width` planes of `frame_count` samples; OBS copies them in the call.
            unsafe {
                let mut audio = obs_source_audio {
                    data: [std::ptr::null(); MAX_AV_PLANES],
                    frames: frame_count as u32,
                    speakers: width as c_int, // the numbers of speaker_layout are the numbers of channels (1 … 6, 8)
                    format: AUDIO_FORMAT_FLOAT_PLANAR,
                    samples_per_sec: follower.flow.rate,
                    timestamp: clock.stamp(os_gettime_ns(), frame_count),
                };
                for (plane, samples) in audio.data.iter_mut().zip(&plane_buffers[..width]) {
                    *plane = samples.as_ptr() as *const u8;
                }
                obs_source_output_audio(source_pointer.0, &audio);
            }
            if frame_count < MAXIMUM_BLOCK {
                break;
            }
        }
    }
}

/// Keeps the Tap awake and the ring of the pick there. Why a thread of its own: a Tap that answers late must not stop
/// the audio.
fn keep_wanting(selection: Arc<Mutex<Option<pick::Pick>>>, run: Arc<AtomicBool>) {
    let tap_address = std::env::var("WBS_TAP").unwrap_or_else(|_| tap::TAP.into());
    let (mut last, mut at) = (String::new(), None::<Instant>);
    while run.load(Ordering::Acquire) {
        let flow = selection.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().map(|chosen_pick| chosen_pick.flow.clone()).unwrap_or_default();
        if !flow.is_empty() && (flow != last || at.is_none_or(|wanted_at| wanted_at.elapsed() >= WANT)) {
            let ok = tap::want(&tap_address, &flow);
            if flow != last {
                log(if ok { LOG_INFO } else { LOG_WARNING }, &format!("{flow}: {}", if ok { "from the Tap" } else { "no answer from the Tap yet" }));
            }
            (last, at) = (flow, Some(Instant::now()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

unsafe fn chosen(settings: *mut obs_data_t) -> Option<pick::Pick> {
    pick::Pick::parse(&text(obs_data_get_string(settings, PICK.as_ptr())))
}

unsafe extern "C" fn get_name(_: *mut c_void) -> *const c_char {
    c"Ward-Beck Audio Tap".as_ptr()
}

unsafe extern "C" fn create(settings: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    guard(std::ptr::null_mut(), || {
        let selection = Arc::new(Mutex::new(chosen(settings)));
        let run = Arc::new(AtomicBool::new(true));
        let mut threads = Vec::new();
        let (shared_selection, shared_run, source_pointer) = (selection.clone(), run.clone(), SourcePointer(source));
        threads.extend(std::thread::Builder::new().name("wbs-tap-play".into()).spawn(move || guard((), || play(source_pointer, shared_selection, shared_run))));
        let (shared_selection, shared_run) = (selection.clone(), run.clone());
        threads.extend(std::thread::Builder::new().name("wbs-tap-want".into()).spawn(move || guard((), || keep_wanting(shared_selection, shared_run))));
        Box::into_raw(Box::new(Source { pick: selection, run, threads })) as *mut c_void
    })
}

unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    guard((), || {
        let source = Box::from_raw(data as *mut Source);
        source.run.store(false, Ordering::Release);
        source.threads.into_iter().for_each(|thread| drop(thread.join()));
    })
}

unsafe extern "C" fn update(data: *mut c_void, settings: *mut obs_data_t) {
    if data.is_null() {
        return;
    }
    guard((), || *(*(data as *mut Source)).pick.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = chosen(settings))
}

unsafe extern "C" fn defaults(settings: *mut obs_data_t) {
    obs_data_set_default_string(settings, GROUP.as_ptr(), c"CONSOLE".as_ptr());
    obs_data_set_default_string(settings, PICK.as_ptr(), c"wbs-faders-master|0|2".as_ptr());
}

unsafe fn add(property: *mut obs_property_t, name: &str, value: &str) {
    if let (Ok(name_text), Ok(value_text)) = (CString::new(name), CString::new(value)) {
        obs_property_list_add_string(property, name_text.as_ptr(), value_text.as_ptr());
    }
}

/// Fills the list of streams for the group that is picked.
unsafe extern "C" fn group_picked(property_list: *mut obs_properties_t, _: *mut obs_property_t, settings: *mut obs_data_t) -> bool {
    guard(false, || {
        let list = obs_properties_get(property_list, PICK.as_ptr());
        let (group, now) = (text(obs_data_get_string(settings, GROUP.as_ptr())), text(obs_data_get_string(settings, PICK.as_ptr())));
        let lines = pick::lines(&pick::streams(&wbs_mxl::shared_memory_base()), &group);
        obs_property_list_clear(list);
        // The pick of another group (or a stream that is not there now) stays, first in the list. Why: a look at
        // another group must not change what plays.
        if !lines.iter().any(|line| line.1 == now) {
            let was = pick::console().into_iter().find(|line| line.1 == now).map(|line| line.0).unwrap_or_else(|| now.split('|').next().unwrap_or("").into());
            add(list, &format!("({was})"), &now);
        }
        lines.iter().for_each(|(name, value)| add(list, name, value));
        true
    })
}

unsafe extern "C" fn properties(_: *mut c_void) -> *mut obs_properties_t {
    let property_set = obs_properties_create();
    guard((), || {
        let group_list = obs_properties_add_list(property_set, GROUP.as_ptr(), c"Group".as_ptr(), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
        for group in pick::groups(&pick::streams(&wbs_mxl::shared_memory_base())) {
            add(group_list, &group, &group);
        }
        obs_properties_add_list(property_set, PICK.as_ptr(), c"Output".as_ptr(), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
        obs_property_set_modified_callback(group_list, group_picked);
    });
    property_set
}

/// Gives the source type to OBS.
pub fn register() {
    let source_type = obs_source_info {
        id: c"wbs_tap_source".as_ptr(),
        kind: OBS_SOURCE_TYPE_INPUT,
        output_flags: OBS_SOURCE_AUDIO,
        get_name: Some(get_name),
        create: Some(create),
        destroy: Some(destroy),
        get_width: None,
        get_height: None,
        get_defaults: Some(defaults),
        get_properties: Some(properties),
        update: Some(update),
        unused: [None; 26],
        icon_type: OBS_ICON_TYPE_AUDIO_INPUT,
    };
    // SAFETY: OBS copies the struct; the strings and functions live as long as the module.
    unsafe { obs_register_source_s(&source_type, std::mem::size_of::<obs_source_info>()) };
}
