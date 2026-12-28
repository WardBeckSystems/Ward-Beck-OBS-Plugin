// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The meter bridge: its two themes, the static faceplate that is drawn once, and the live parts of each frame.

use super::canvas::{Canvas, Rgba};
use super::centre::{draw_modern_center_static, draw_phase_leds, draw_vfd_text, draw_vintage_center_static, draw_vintage_dr_pointer};
use super::meter::{draw_meter_housing, draw_ppm_needle, draw_vu_needle};
use super::pod22::{draw_pod22_live, draw_pod22_static};
use super::{BRIDGE_HEIGHT_ONLY, BRIDGE_HEIGHT_WITH_BAR, BRIDGE_WIDTH, METER_CENTRES};
use crate::meters::MeterSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeTheme {
    /// Ward-Beck.com modern dark chassis, signature green center plate, 8 phase LEDs, and cyan VFD (Vacuum Fluorescent Display) display.
    WardBeckCom,
    /// Ward-Beck.ca vintage warm stone chassis, DR vernier knob, amber AC pilot lamp, and 4-gang wink switches.
    WardBeckCa,
}

impl BridgeTheme {
    pub fn parse(value: &str) -> Self {
        match value {
            "wbs_ca" | "vintage" | "ca" => Self::WardBeckCa,
            _ => Self::WardBeckCom,
        }
    }
}

/// Pre-rendered faceplate + fast per-frame live meter bridge compositor.
pub struct BridgeRenderer {
    theme: BridgeTheme,
    show_bargraph: bool,
    width: u32,
    height: u32,
    static_background: Vec<u8>,
    frame: Canvas,
}

impl BridgeRenderer {
    pub fn new(theme: BridgeTheme, show_bargraph: bool) -> Self {
        let width = BRIDGE_WIDTH;
        let height = if show_bargraph { BRIDGE_HEIGHT_WITH_BAR } else { BRIDGE_HEIGHT_ONLY };
        let mut background = Canvas::new(width, height);
        paint_static_faceplate(&mut background, theme, show_bargraph);
        let static_background = background.pixels.clone();
        Self { theme, show_bargraph, width, height, static_background, frame: background }
    }

    pub fn reconfigure(&mut self, theme: BridgeTheme, show_bargraph: bool) {
        if self.theme != theme || self.show_bargraph != show_bargraph {
            *self = Self::new(theme, show_bargraph);
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Renders one complete BGRA8 frame into the internal buffer and returns a slice to it.
    pub fn render_frame(&mut self, snapshot: &MeterSnapshot, stream_label: &str) -> &[u8] {
        self.frame.pixels.copy_from_slice(&self.static_background);
        self.frame.reset_clip();

        // 1. Draw the 4 moving analog needles (L VU (Volume Unit), L PPM (Peak Programme Meter), R VU, R PPM), clipped to each open meter aperture.
        draw_vu_needle(&mut self.frame, METER_CENTRES[0], snapshot.vu_angle_l);
        draw_ppm_needle(&mut self.frame, METER_CENTRES[1], snapshot.ppm_angle_l);
        draw_vu_needle(&mut self.frame, METER_CENTRES[2], snapshot.vu_angle_r);
        draw_ppm_needle(&mut self.frame, METER_CENTRES[3], snapshot.ppm_angle_r);

        // 2. Center console live indicators.
        match self.theme {
            BridgeTheme::WardBeckCom => {
                draw_phase_leds(&mut self.frame, snapshot.correlation, snapshot.signal_present);
                draw_vfd_text(&mut self.frame, stream_label);
            }
            BridgeTheme::WardBeckCa => {
                // DR knob pointer reflects live crest / DR decibels (-10 .. +30 mapped at 3.6 degrees for each decibel).
                let dr_degrees = (snapshot.dr_db * 3.6).clamp(-108.0, 108.0);
                draw_vintage_dr_pointer(&mut self.frame, 800.0, 88.0, dr_degrees);
            }
        }

        // 3. Bottom POD-22 57-segment stereo LED bargraph.
        if self.show_bargraph {
            draw_pod22_live(&mut self.frame, snapshot.pod22_bar_l, snapshot.pod22_bar_r, snapshot.pod22_peak_l, snapshot.pod22_peak_r);
        }

        &self.frame.pixels
    }
}

fn paint_static_faceplate(canvas: &mut Canvas, theme: BridgeTheme, show_bargraph: bool) {
    let height = canvas.height as f32;
    let width = canvas.width as f32;

    // 1. Main chassis background
    match theme {
        BridgeTheme::WardBeckCom => {
            canvas.fill_vertical_gradient(0.0, 0.0, width, BRIDGE_HEIGHT_ONLY as f32, Rgba::opaque(34, 38, 46), Rgba::opaque(20, 23, 29));
            canvas.draw_line(0.0, 1.0, width, 1.0, 2.0, Rgba::rgba(255, 255, 255, 24));
            canvas.draw_line(0.0, BRIDGE_HEIGHT_ONLY as f32 - 1.5, width, BRIDGE_HEIGHT_ONLY as f32 - 1.5, 2.0, Rgba::opaque(8, 10, 13));
        }
        BridgeTheme::WardBeckCa => {
            canvas.fill_vertical_gradient(0.0, 0.0, width, BRIDGE_HEIGHT_ONLY as f32, Rgba::opaque(220, 217, 206), Rgba::opaque(197, 193, 181));
            canvas.draw_line(0.0, 1.0, width, 1.0, 2.0, Rgba::rgba(255, 255, 255, 90));
            canvas.draw_line(0.0, BRIDGE_HEIGHT_ONLY as f32 - 1.5, width, BRIDGE_HEIGHT_ONLY as f32 - 1.5, 2.5, Rgba::opaque(112, 108, 98));
        }
    }

    // 2. Four recessed meter housings (L VU, L PPM, R VU, R PPM)
    for (index, &centre_horizontal) in METER_CENTRES.iter().enumerate() {
        let is_ppm = index == 1 || index == 3;
        draw_meter_housing(canvas, centre_horizontal, is_ppm, theme);
    }

    // 3. Center console static faceplate
    match theme {
        BridgeTheme::WardBeckCom => draw_modern_center_static(canvas),
        BridgeTheme::WardBeckCa => draw_vintage_center_static(canvas),
    }

    // 4. Bottom POD-22 bargraph tray & static labels
    if show_bargraph {
        draw_pod22_static(canvas, theme, height);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BridgePiece, BridgeRenderer, BridgeTheme};
    use crate::meters::MeterSnapshot;

    #[test]
    fn every_piece_is_cut_inside_the_bridge() {
        let snapshot = MeterSnapshot::default();
        let mut renderer = BridgeRenderer::new(BridgeTheme::WardBeckCom, true);
        let (frame_width, frame_height) = (renderer.width(), renderer.height());
        let frame = renderer.render_frame(&snapshot, "MASTER").to_vec();
        let mut output = Vec::new();
        for (piece, value, _) in BridgePiece::ALL {
            assert_eq!(BridgePiece::parse(value), piece);
            for (left, top, width, height) in piece.rectangles(true) {
                assert!(left + width <= frame_width && top + height <= frame_height, "{value} leaves the bridge");
            }
            let (width, height) = piece.cut(&frame, frame_width, true, &mut output);
            assert_eq!(output.len(), (width * height * 4) as usize);
            assert_eq!(output[3], 255, "{value}: the faceplate is opaque");
        }
        assert_eq!(BridgePiece::VuPair.size(true), (620, 215));
        assert_eq!(BridgePiece::Pod22.size(true), (1600, 85));
    }

    #[test]
    fn renders_both_themes_with_expected_dimensions() {
        let snapshot = MeterSnapshot {
            vu_angle_l: 18.7,
            vu_angle_r: 12.0,
            ppm_angle_l: 0.0,
            ppm_angle_r: -10.0,
            correlation: 0.9,
            signal_present: true,
            dr_db: 8.5,
            pod22_bar_l: 33,
            pod22_bar_r: 30,
            pod22_peak_l: 38,
            pod22_peak_r: 35,
            ..MeterSnapshot::default()
        };
        for theme in [BridgeTheme::WardBeckCom, BridgeTheme::WardBeckCa] {
            let mut renderer = BridgeRenderer::new(theme, true);
            assert_eq!(renderer.width(), 1600);
            assert_eq!(renderer.height(), 300);
            let frame = renderer.render_frame(&snapshot, "MASTER");
            assert_eq!(frame.len(), (1600 * 300 * 4) as usize);
            // Alpha channel should be opaque on the faceplate
            assert_eq!(frame[3], 255);
        }
    }
}
