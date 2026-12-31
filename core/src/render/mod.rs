// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Software renderer for the WBS (Ward-Beck Systems) XTM-4 Meter Bridge (BGRA8, 1600×300 / 1600×215).
//!
//! Pre-renders the static meter bridge faceplate (bezel, amber M405 VU (Volume Unit) faces, black M433/M434 PPM (Peak Programme Meter) faces,
//! center console, and unlit POD-22 bargraph wells) once, then composites only the live needles, phase LEDs,
//! VFD (Vacuum Fluorescent Display) dot-matrix readout, DR knob pointer, and lit POD-22 LED segments at 60 fps with zero per-frame allocations.
//!
//! The drawing units:
//! - canvas.rs: the framebuffer and its drawing primitives.
//! - font.rs: the stroke font and the dot-matrix glyphs.
//! - bridge.rs: the themes, the renderer of the meter bridge and its static faceplate.
//! - piece.rs: the pieces of the bridge that can be placed on their own.
//! - meter.rs: the meter housings, their scales and the needles.
//! - centre.rs: the center console of both themes.
//! - pod22.rs: the POD-22 bargraph.
//! - score.rs: the WBS (Ward-Beck Systems) Score board.

mod bridge;
mod canvas;
mod centre;
mod font;
mod meter;
mod piece;
mod pod22;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod reference_tests;
mod score;

pub use bridge::{BridgeRenderer, BridgeTheme};
pub use piece::BridgePiece;
pub use score::{ScoreRenderer, ScoreSnapshot, SCORE_HEIGHT, SCORE_WIDTH};

pub const BRIDGE_WIDTH: u32 = 1600;
pub const BRIDGE_HEIGHT_ONLY: u32 = 215;
pub const BRIDGE_HEIGHT_WITH_BAR: u32 = 300;

// Exact half-scale of XTM.WBSps.ca/src/views/xtm/layout/wbs-layout.ts (3200 x 430 -> 1600 x 215)
const METER_CENTRES: [f32; 4] = [186.5, 501.0, 1099.0, 1413.5];
const METER_CENTRE_VERTICAL: f32 = 105.0;
const WINDOW_WIDTH: f32 = 290.0;
const WINDOW_HEIGHT: f32 = 145.0;
const PIVOT_VERTICAL: f32 = 205.0;
const SCALE_RADIUS: f32 = 132.5;
