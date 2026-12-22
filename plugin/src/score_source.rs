// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Native OBS (Open Broadcaster Software) video source `Ward-Beck Score`: the score board of a game of the SPORTS racks (HOME and VISITOR scores, the game
//! clock, the period, possession, the goal and end-of-period lights).
//!
//! Why: user, 2026-12-21: "i dont see the WBS (Ward-Beck Systems) score ... once [a game] is created it should show up in a list but the
//! score should always be there". The source is listed in OBS whether or not a game exists (it draws "WBS SCORE" and
//! dashes); each game the Tap has (Ward-Beck Scores, rust/src/sports_outputs.rs) is a line of its Game list, and with
//! no choice it follows the first game.

use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use wbs_obs_core::render::{ScoreRenderer, ScoreSnapshot};
use wbs_obs_core::tap;

use crate::ffi::*;
use crate::{guard, log, text};

/// The setting that holds the game chosen (the game's id in the Tap; "" = the first one).
const GAME: &std::ffi::CStr = c"game";
/// 30 frames a second.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// How often the Tap is asked for the games.
const ASK_INTERVAL: Duration = Duration::from_millis(200);

struct ScoreSource {
    game: Arc<Mutex<String>>,
    run: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

struct SourcePointer(*mut obs_source_t);
unsafe impl Send for SourcePointer {}

/// Asks the Tap for its games: (id, label, snapshot) for each. Empty when no Tap answers.
fn games(tap_address: &str) -> Vec<(String, String, ScoreSnapshot)> {
    let Some(body) = tap::get_text(tap_address, "/api/sports/outputs") else { return Vec::new() };
    let Ok(reply) = serde_json::from_str::<Value>(&body) else { return Vec::new() };
    reply["games"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|game| {
                    let snapshot = ScoreSnapshot {
                        sport: game["sport"].as_str().unwrap_or_default().to_string(),
                        venue: game["venue"].as_str().unwrap_or_default().to_string(),
                        clock: game["clock"].as_str().unwrap_or_default().to_string(),
                        home: game["home"].as_i64().unwrap_or(0),
                        visitor: game["visitor"].as_i64().unwrap_or(0),
                        period: game["period"].as_i64().unwrap_or(1),
                        running: game["running"].as_bool().unwrap_or(false),
                        possession: game["possession"].as_i64().unwrap_or(-1),
                        goal_light: game["goal_light"].as_bool().unwrap_or(false),
                        period_end_light: game["period_end_light"].as_bool().unwrap_or(false),
                    };
                    (game["id"].as_str().unwrap_or_default().to_string(), game["name"].as_str().unwrap_or_default().to_string(), snapshot)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn run_score_loop(source_pointer: SourcePointer, chosen_game: Arc<Mutex<String>>, run: Arc<AtomicBool>) {
    let tap_address = std::env::var("WBS_TAP").unwrap_or_else(|_| tap::TAP.into());
    let mut renderer = ScoreRenderer::new();
    let mut snapshot = ScoreSnapshot::default();
    let mut last_ask: Option<Instant> = None;
    let mut next_frame = Instant::now();
    while run.load(Ordering::Acquire) {
        if last_ask.is_none_or(|moment| moment.elapsed() >= ASK_INTERVAL) {
            last_ask = Some(Instant::now());
            let wanted = chosen_game.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            let all = games(&tap_address);
            snapshot = all
                .iter()
                .find(|(id, _, _)| !wanted.is_empty() && *id == wanted)
                .or_else(|| all.first())
                .map(|(_, _, found)| found.clone())
                .unwrap_or_default();
        }
        let now = Instant::now();
        if now >= next_frame {
            let (width, height) = (renderer.width(), renderer.height());
            let pixels = renderer.render_frame(&snapshot);
            let mut frame = obs_source_frame {
                data: [std::ptr::null_mut(); MAX_AV_PLANES],
                linesize: [0; MAX_AV_PLANES],
                width,
                height,
                // SAFETY: monotonic nanosecond clock from libobs.
                timestamp: unsafe { os_gettime_ns() },
                format: VIDEO_FORMAT_BGRA,
                color_matrix: [0.0; 16],
                full_range: true,
                max_luminance: 0,
                color_range_min: [0.0; 3],
                color_range_max: [1.0; 3],
                flip: false,
                flags: 0,
                trc: 0,
                _pad: [0; 5],
                refs: 0,
                prev_frame: false,
            };
            frame.data[0] = pixels.as_ptr() as *mut u8;
            frame.linesize[0] = width * 4;
            // SAFETY: OBS copies the frame buffer during obs_source_output_video.
            unsafe { obs_source_output_video(source_pointer.0, &frame) };
            next_frame += FRAME_INTERVAL;
            if next_frame < now {
                next_frame = now + FRAME_INTERVAL;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

unsafe extern "C" fn get_name(_: *mut c_void) -> *const c_char {
    c"Ward-Beck Score".as_ptr()
}

unsafe extern "C" fn create(settings: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    guard(std::ptr::null_mut(), || {
        let game = Arc::new(Mutex::new(text(obs_data_get_string(settings, GAME.as_ptr()))));
        let run = Arc::new(AtomicBool::new(true));
        let (loop_game, loop_run, pointer) = (game.clone(), run.clone(), SourcePointer(source));
        let threads: Vec<JoinHandle<()>> = std::thread::Builder::new()
            .name("wbs-score".into())
            .spawn(move || guard((), || run_score_loop(pointer, loop_game, loop_run)))
            .into_iter()
            .collect();
        Box::into_raw(Box::new(ScoreSource { game, run, threads })) as *mut c_void
    })
}

unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    guard((), || {
        let source = Box::from_raw(data as *mut ScoreSource);
        source.run.store(false, Ordering::Release);
        source.threads.into_iter().for_each(|thread| drop(thread.join()));
    })
}

unsafe extern "C" fn update(data: *mut c_void, settings: *mut obs_data_t) {
    if data.is_null() {
        return;
    }
    guard((), || {
        let chosen = text(obs_data_get_string(settings, GAME.as_ptr()));
        *(*(data as *mut ScoreSource)).game.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = chosen;
    })
}

unsafe extern "C" fn defaults(settings: *mut obs_data_t) {
    obs_data_set_default_string(settings, GAME.as_ptr(), c"".as_ptr());
}

unsafe fn add(property: *mut obs_property_t, name: &str, value: &str) {
    if let (Ok(name_text), Ok(value_text)) = (CString::new(name), CString::new(value)) {
        obs_property_list_add_string(property, name_text.as_ptr(), value_text.as_ptr());
    }
}

unsafe extern "C" fn properties(_: *mut c_void) -> *mut obs_properties_t {
    let properties = obs_properties_create();
    guard((), || {
        let list = obs_properties_add_list(properties, GAME.as_ptr(), c"Game".as_ptr(), OBS_COMBO_TYPE_LIST, OBS_COMBO_FORMAT_STRING);
        add(list, "The first game", "");
        let tap_address = std::env::var("WBS_TAP").unwrap_or_else(|_| tap::TAP.into());
        for (id, label, _) in games(&tap_address) {
            add(list, &label, &id);
        }
    });
    properties
}

pub fn register() {
    let source_type = obs_source_info {
        id: c"wbs_score".as_ptr(),
        kind: OBS_SOURCE_TYPE_INPUT,
        output_flags: OBS_SOURCE_ASYNC_VIDEO,
        get_name: Some(get_name),
        create: Some(create),
        destroy: Some(destroy),
        get_width: None,
        get_height: None,
        get_defaults: Some(defaults),
        get_properties: Some(properties),
        update: Some(update),
        unused: [None; 26],
        icon_type: OBS_ICON_TYPE_CUSTOM,
    };
    log(LOG_INFO, "source Ward-Beck Score registered");
    // SAFETY: OBS copies the struct; the strings and function pointers live for the module lifetime.
    unsafe { obs_register_source_s(&source_type, std::mem::size_of::<obs_source_info>()) };
}
