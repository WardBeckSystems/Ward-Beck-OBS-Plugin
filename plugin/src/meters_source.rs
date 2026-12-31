// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Native OBS (Open Broadcaster Software) video source `Ward-Beck Meters`: renders the full Ward-Beck Systems XTM-4
//! meter bridge (Left/Right M405 VU (Volume Unit), Left/Right M433/M434 PPM (Peak Programme Meter), center console with Phase LEDs/VFD
//! or vintage DR dial/AC lamp, and POD-22 57-segment stereo LED bargraph) directly from any
//! Ward-Beck Audio Tap / MXL (Media eXchange Layer) stream (CONSOLE MASTER/SUB/AUX, Tap streams, or OBS PROGRAM / TRACKS).

use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use wbs_obs_core::follow::{find_directory, Follow, MAXIMUM_BLOCK};
use wbs_obs_core::meters::{MeterBridgeDsp, PpmStandard};
use wbs_obs_core::render::{BridgePiece, BridgeRenderer, BridgeTheme};
use wbs_obs_core::{pick, tap};

use crate::ffi::*;
use crate::{guard, log, text};

const GROUP: &std::ffi::CStr = c"group";
const PICK: &std::ffi::CStr = c"pick";
const THEME: &std::ffi::CStr = c"theme";
const PPM_STANDARD: &std::ffi::CStr = c"ppm_standard";
const REFERENCE_LEVEL: &std::ffi::CStr = c"ref_level";
const SHOW_BAR: &std::ffi::CStr = c"show_bargraph";
/// The piece of the bridge this source shows (core/src/render/piece.rs, BridgePiece): the whole bridge, the POD-22, a side, the VUs …
const PIECE: &std::ffi::CStr = c"piece";

/// 60 fps render cadence (about 16.67 milliseconds per video frame).
const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);
/// Audio ring poll cadence (5 milliseconds, matching the Tap's 5.3 millisecond block writes).
const LOOK: Duration = Duration::from_millis(5);
/// Keep-alive cadence for the Tap (sleeps after 20 s without a want).
const WANT: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq)]
struct MeterConfiguration {
    pick: Option<pick::Pick>,
    label: String,
    theme: BridgeTheme,
    ppm_standard: PpmStandard,
    reference_zero_vu_dbfs: f64,
    show_bargraph: bool,
    piece: BridgePiece,
}

impl Default for MeterConfiguration {
    fn default() -> Self {
        Self {
            pick: pick::Pick::parse("wbs-faders-master|0|2"),
            label: "MASTER".into(),
            theme: BridgeTheme::WardBeckCom,
            ppm_standard: PpmStandard::Type2Bbc,
            reference_zero_vu_dbfs: -18.0,
            show_bargraph: true,
            piece: BridgePiece::Bridge,
        }
    }
}

struct MeterSource {
    configuration: Arc<Mutex<MeterConfiguration>>,
    run: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

struct SourcePointer(*mut obs_source_t);
unsafe impl Send for SourcePointer {}

fn short_vfd_label(picked: Option<&pick::Pick>) -> String {
    let Some(picked) = picked else { return "NO INPUT".into() };
    if let Some((name, _)) = pick::console().into_iter().find(|(_, value)| value == &picked.text()) {
        return name;
    }
    if picked.flow == "wbs-faders-master" {
        return "MASTER".into();
    }
    let clean = picked
        .flow
        .trim_start_matches("wbs-")
        .trim_start_matches("obs-")
        .replace('-', " ")
        .to_uppercase();
    if clean.is_empty() { "XTM-4".into() } else { clean }
}

unsafe fn read_configuration(settings: *mut obs_data_t) -> MeterConfiguration {
    let pick_string = text(obs_data_get_string(settings, PICK.as_ptr()));
    let picked = pick::Pick::parse(&pick_string);
    let label = short_vfd_label(picked.as_ref());
    let theme = BridgeTheme::parse(&text(obs_data_get_string(settings, THEME.as_ptr())));
    let ppm_standard = PpmStandard::parse(&text(obs_data_get_string(settings, PPM_STANDARD.as_ptr())));
    let reference_string = text(obs_data_get_string(settings, REFERENCE_LEVEL.as_ptr()));
    let reference_zero_vu_dbfs = if reference_string == "-20" { -20.0 } else { -18.0 };
    let piece = BridgePiece::parse(&text(obs_data_get_string(settings, PIECE.as_ptr())));
    // a piece of the POD-22 needs the bargraph drawn, whatever the setting says
    let show_bargraph = obs_data_get_bool(settings, SHOW_BAR.as_ptr()) || piece.needs_bargraph();
    MeterConfiguration { pick: picked, label, theme, ppm_standard, reference_zero_vu_dbfs, show_bargraph, piece }
}

fn run_meter_loop(source_pointer: SourcePointer, shared_configuration: Arc<Mutex<MeterConfiguration>>, run: Arc<AtomicBool>) {
    let base = wbs_mxl::shared_memory_base();
    let mut plane_buffers = vec![vec![0.0f32; MAXIMUM_BLOCK]; MAX_AV_PLANES];
    let mut active_configuration = shared_configuration.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let mut ring: Option<Follow> = None;
    let mut looked: Option<Instant> = None;
    let mut last_audio = Instant::now();

    let mut dsp = MeterBridgeDsp::new(48_000, active_configuration.ppm_standard, active_configuration.reference_zero_vu_dbfs);
    let mut renderer = BridgeRenderer::new(active_configuration.theme, active_configuration.show_bargraph);
    let mut next_frame = Instant::now();
    // the piece cut out of the whole bridge's frame (none for the whole bridge)
    let mut piece_pixels: Vec<u8> = Vec::new();

    while run.load(Ordering::Acquire) {
        let configuration = shared_configuration.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if configuration.pick != active_configuration.pick {
            ring = None;
            looked = None;
        }
        if configuration.theme != active_configuration.theme || configuration.show_bargraph != active_configuration.show_bargraph {
            renderer.reconfigure(configuration.theme, configuration.show_bargraph);
        }
        let sample_rate = ring.as_ref().map(|follower| follower.flow.rate).unwrap_or(48_000);
        dsp.reconfigure(sample_rate, configuration.ppm_standard, configuration.reference_zero_vu_dbfs);
        active_configuration = configuration;

        // Open/refresh MXL ring at most every 500 milliseconds.
        if let Some(current_pick) = &active_configuration.pick {
            if looked.is_none_or(|time| time.elapsed() > Duration::from_millis(500)) {
                looked = Some(Instant::now());
                if ring.as_ref().is_some_and(|follower| !follower.current()) {
                    ring = None;
                }
                if ring.is_none() {
                    if let Some(follower) =
                        find_directory(&base, &current_pick.flow).and_then(|directory| Follow::open(&directory).ok())
                    {
                        dsp.reconfigure(follower.flow.rate, active_configuration.ppm_standard, active_configuration.reference_zero_vu_dbfs);
                        ring = Some(follower);
                    }
                }
            }

            if let Some(follower) = ring.as_mut() {
                let width = current_pick.width(follower.flow.channels);
                loop {
                    let frames = follower.read(current_pick.first, &mut plane_buffers[..width]);
                    if frames == 0 {
                        break;
                    }
                    last_audio = Instant::now();
                    if width >= 2 {
                        dsp.process_stereo(&plane_buffers[0][..frames], &plane_buffers[1][..frames]);
                    } else {
                        dsp.process_stereo(&plane_buffers[0][..frames], &plane_buffers[0][..frames]);
                    }
                    if frames < MAXIMUM_BLOCK {
                        break;
                    }
                }
            }
        }

        // Render and output one 60 fps BGRA video frame to OBS.
        let now = Instant::now();
        if now >= next_frame {
            if last_audio.elapsed() > Duration::from_millis(50) {
                // Smoothly decay needles & LEDs toward rest when the stream is idle/silent.
                let decay_frames = (sample_rate / 60).max(256) as usize;
                dsp.decay_silence(decay_frames);
            }
            let snap = dsp.snapshot();
            let (bridge_width, bridge_height) = (renderer.width(), renderer.height());
            let bridge_pixels = renderer.render_frame(&snap, &active_configuration.label);
            let (width, height, pixels): (u32, u32, &[u8]) = if active_configuration.piece == BridgePiece::Bridge {
                (bridge_width, bridge_height, bridge_pixels)
            } else {
                let (piece_width, piece_height) = active_configuration.piece.cut(bridge_pixels, bridge_width, active_configuration.show_bargraph, &mut piece_pixels);
                (piece_width, piece_height, &piece_pixels)
            };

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

        std::thread::sleep(LOOK);
    }
}

fn keep_wanting(shared_configuration: Arc<Mutex<MeterConfiguration>>, run: Arc<AtomicBool>) {
    let tap_address = std::env::var("WBS_TAP").unwrap_or_else(|_| tap::TAP.into());
    let (mut last, mut at) = (String::new(), None::<Instant>);
    while run.load(Ordering::Acquire) {
        let flow = shared_configuration
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pick
            .as_ref()
            .map(|picked| picked.flow.clone())
            .unwrap_or_default();
        if !flow.is_empty() && (flow != last || at.is_none_or(|time| time.elapsed() >= WANT)) {
            let ok = tap::want(&tap_address, &flow);
            if flow != last {
                log(
                    if ok { LOG_INFO } else { LOG_WARNING },
                    &format!("XTM-4 meters → {flow}: {}", if ok { "connected to Tap" } else { "waiting for Tap" }),
                );
            }
            (last, at) = (flow, Some(Instant::now()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

unsafe extern "C" fn get_name(_: *mut c_void) -> *const c_char {
    c"Ward-Beck Meters".as_ptr()
}

unsafe extern "C" fn create(settings: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    guard(std::ptr::null_mut(), || {
        let configuration = Arc::new(Mutex::new(read_configuration(settings)));
        let run = Arc::new(AtomicBool::new(true));
        let mut threads = Vec::new();
        let (meter_configuration, meter_run, pointer) = (configuration.clone(), run.clone(), SourcePointer(source));
        threads.extend(
            std::thread::Builder::new()
                .name("wbs-xtm4-meter".into())
                .spawn(move || guard((), || run_meter_loop(pointer, meter_configuration, meter_run))),
        );
        let (want_configuration, want_run) = (configuration.clone(), run.clone());
        threads.extend(
            std::thread::Builder::new()
                .name("wbs-xtm4-want".into())
                .spawn(move || guard((), || keep_wanting(want_configuration, want_run))),
        );
        Box::into_raw(Box::new(MeterSource { configuration: configuration, run, threads })) as *mut c_void
    })
}

unsafe extern "C" fn destroy(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    guard((), || {
        let source = Box::from_raw(data as *mut MeterSource);
        source.run.store(false, Ordering::Release);
        source.threads.into_iter().for_each(|thread| drop(thread.join()));
    })
}

unsafe extern "C" fn update(data: *mut c_void, settings: *mut obs_data_t) {
    if data.is_null() {
        return;
    }
    guard((), || {
        let new_configuration = read_configuration(settings);
        *(*(data as *mut MeterSource)).configuration.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = new_configuration;
    })
}

unsafe extern "C" fn defaults(settings: *mut obs_data_t) {
    obs_data_set_default_string(settings, GROUP.as_ptr(), c"CONSOLE".as_ptr());
    obs_data_set_default_string(settings, PICK.as_ptr(), c"wbs-faders-master|0|2".as_ptr());
    obs_data_set_default_string(settings, THEME.as_ptr(), c"wbs_com".as_ptr());
    obs_data_set_default_string(settings, PPM_STANDARD.as_ptr(), c"type2".as_ptr());
    obs_data_set_default_string(settings, REFERENCE_LEVEL.as_ptr(), c"-18".as_ptr());
    obs_data_set_default_bool(settings, SHOW_BAR.as_ptr(), true);
    obs_data_set_default_string(settings, PIECE.as_ptr(), c"bridge".as_ptr());
}

unsafe fn add(property: *mut obs_property_t, name: &str, value: &str) {
    if let (Ok(name_text), Ok(value_text)) = (CString::new(name), CString::new(value)) {
        obs_property_list_add_string(property, name_text.as_ptr(), value_text.as_ptr());
    }
}

unsafe extern "C" fn group_picked(
    property_list: *mut obs_properties_t,
    _: *mut obs_property_t,
    settings: *mut obs_data_t,
) -> bool {
    guard(false, || {
        let list = obs_properties_get(property_list, PICK.as_ptr());
        let group = text(obs_data_get_string(settings, GROUP.as_ptr()));
        let now = text(obs_data_get_string(settings, PICK.as_ptr()));
        let lines = pick::lines(&pick::all_streams(&wbs_mxl::shared_memory_base()), &group);
        obs_property_list_clear(list);
        if !lines.iter().any(|line| line.1 == now) {
            let was = pick::console()
                .into_iter()
                .find(|line| line.1 == now)
                .map(|line| line.0)
                .unwrap_or_else(|| now.split('|').next().unwrap_or("").into());
            add(list, &format!("({was})"), &now);
        }
        lines.iter().for_each(|(name, value)| add(list, name, value));
        true
    })
}

unsafe extern "C" fn properties(_: *mut c_void) -> *mut obs_properties_t {
    let properties = obs_properties_create();
    guard((), || {
        // the piece first: add this source once for each piece of the bridge to place apart (user, 2026-12-21)
        let piece_list = obs_properties_add_list(
            properties,
            PIECE.as_ptr(),
            c"Piece".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        for (_, value, name) in BridgePiece::ALL {
            add(piece_list, name, value);
        }
        let group_list = obs_properties_add_list(
            properties,
            GROUP.as_ptr(),
            c"Group".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        for group in pick::groups(&pick::all_streams(&wbs_mxl::shared_memory_base())) {
            add(group_list, &group, &group);
        }
        obs_properties_add_list(
            properties,
            PICK.as_ptr(),
            c"Stream".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        obs_property_set_modified_callback(group_list, group_picked);

        let theme_list = obs_properties_add_list(
            properties,
            THEME.as_ptr(),
            c"Faceplate Style".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        add(theme_list, "Ward-Beck.com (Modern Green / VFD)", "wbs_com");
        add(theme_list, "Ward-Beck.ca (Vintage DR Dial)", "wbs_ca");

        let ppm_list = obs_properties_add_list(
            properties,
            PPM_STANDARD.as_ptr(),
            c"PPM Ballistics".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        add(ppm_list, "WBS M433 / BBC Type II (10 ms / 2.8 s)", "type2");
        add(ppm_list, "DIN 45406 Type I (10 ms / 1.5 s)", "type1");
        add(ppm_list, "Nordic N9 (5 ms / 2.0 s)", "nordic");
        add(ppm_list, "Fast Digital Peak (1 ms / 1.0 s)", "fast_peak");

        let reference_list = obs_properties_add_list(
            properties,
            REFERENCE_LEVEL.as_ptr(),
            c"0 VU Reference".as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_STRING,
        );
        add(reference_list, "-18 dBFS (EBU / Ward-Beck)", "-18");
        add(reference_list, "-20 dBFS (SMPTE RP155)", "-20");

        obs_properties_add_bool(properties, SHOW_BAR.as_ptr(), c"Show POD-22 LED Bargraph".as_ptr());
    });
    properties
}

pub fn register() {
    let source_type = obs_source_info {
        id: c"wbs_xtm4_meters".as_ptr(),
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
    // SAFETY: OBS copies the struct; the strings and function pointers live for the module lifetime.
    unsafe { obs_register_source_s(&source_type, std::mem::size_of::<obs_source_info>()) };
}
