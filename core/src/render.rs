// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Software renderer for the WBS (Ward-Beck Systems) XTM-4 Meter Bridge (BGRA8, 1600×300 / 1600×215).
//!
//! Pre-renders the static meter bridge faceplate (bezel, amber M405 VU (Volume Unit) faces, black M433/M434 PPM (Peak Programme Meter) faces,
//! center console, and unlit POD-22 bargraph wells) once, then composites only the live needles, phase LEDs,
//! VFD (Vacuum Fluorescent Display) dot-matrix readout, DR knob pointer, and lit POD-22 LED segments at 60 fps with zero per-frame allocations.

use std::f32::consts::PI;

use crate::meters::{vu_angle_deg, vu_frac, wbs_ppm_dial_angle_deg, MeterSnapshot, POD22_LABELS};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeTheme {
    /// Ward-Beck.com modern dark chassis, signature green center plate, 8 phase LEDs, and cyan VFD display.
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

#[derive(Clone, Copy)]
struct Rgba(u8, u8, u8, u8);

impl Rgba {
    const fn opaque(red: u8, green: u8, blue: u8) -> Self {
        Self(red, green, blue, 255)
    }
    const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self(red, green, blue, alpha)
    }
}

#[derive(Clone, Copy)]
struct ClipRectangle {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// BGRA8 framebuffer with fast antialiased 2D vector drawing primitives.
struct Canvas {
    width: u32,
    height: u32,
    /// BGRA byte order (matches `VIDEO_FORMAT_BGRA`).
    pixels: Vec<u8>,
    clip: ClipRectangle,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height * 4) as usize],
            clip: ClipRectangle { left: 0, top: 0, right: width as i32, bottom: height as i32 },
        }
    }

    fn set_clip(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        self.clip = ClipRectangle {
            left: (left.floor() as i32).max(0),
            top: (top.floor() as i32).max(0),
            right: (right.ceil() as i32).min(self.width as i32),
            bottom: (bottom.ceil() as i32).min(self.height as i32),
        };
    }

    fn reset_clip(&mut self) {
        self.clip = ClipRectangle { left: 0, top: 0, right: self.width as i32, bottom: self.height as i32 };
    }

    #[inline(always)]
    fn blend_pixel(&mut self, column: i32, row: i32, color: Rgba, coverage: f32) {
        if column < self.clip.left || column >= self.clip.right || row < self.clip.top || row >= self.clip.bottom {
            return;
        }
        let alpha = (color.3 as f32 * coverage.clamp(0.0, 1.0)) / 255.0;
        if alpha <= 0.001 {
            return;
        }
        let index = ((row as u32 * self.width + column as u32) * 4) as usize;
        if alpha >= 0.999 {
            self.pixels[index] = color.2;
            self.pixels[index + 1] = color.1;
            self.pixels[index + 2] = color.0;
            self.pixels[index + 3] = 255;
        } else {
            let remainder = 1.0 - alpha;
            self.pixels[index] = (color.2 as f32 * alpha + self.pixels[index] as f32 * remainder + 0.5) as u8;
            self.pixels[index + 1] = (color.1 as f32 * alpha + self.pixels[index + 1] as f32 * remainder + 0.5) as u8;
            self.pixels[index + 2] = (color.0 as f32 * alpha + self.pixels[index + 2] as f32 * remainder + 0.5) as u8;
            let destination_alpha = self.pixels[index + 3] as f32 / 255.0;
            let output_alpha = (alpha + destination_alpha * remainder).min(1.0);
            self.pixels[index + 3] = (output_alpha * 255.0 + 0.5) as u8;
        }
    }

    fn fill_vertical_gradient(&mut self, left: f32, top: f32, width: f32, height: f32, top_colour: Rgba, bottom_colour: Rgba) {
        let first_column = (left.floor() as i32).max(self.clip.left);
        let first_row = (top.floor() as i32).max(self.clip.top);
        let end_column = ((left + width).ceil() as i32).min(self.clip.right);
        let end_row = ((top + height).ceil() as i32).min(self.clip.bottom);
        let height_reciprocal = 1.0 / height.max(1.0);
        for row in first_row..end_row {
            let fraction = ((row as f32 + 0.5 - top) * height_reciprocal).clamp(0.0, 1.0);
            let colour = blend_colours(top_colour, bottom_colour, fraction);
            for column in first_column..end_column {
                self.blend_pixel(column, row, colour, 1.0);
            }
        }
    }

    fn fill_rounded_rectangle(&mut self, left: f32, top: f32, width: f32, height: f32, corner_radius: f32, color: Rgba) {
        let radius = corner_radius.min(width * 0.5).min(height * 0.5);
        let first_column = ((left - 1.0).floor() as i32).max(self.clip.left);
        let first_row = ((top - 1.0).floor() as i32).max(self.clip.top);
        let end_column = ((left + width + 1.0).ceil() as i32).min(self.clip.right);
        let end_row = ((top + height + 1.0).ceil() as i32).min(self.clip.bottom);
        let centre_horizontal = left + width * 0.5;
        let centre_vertical = top + height * 0.5;
        let straight_half_width = width * 0.5 - radius;
        let straight_half_height = height * 0.5 - radius;
        for row in first_row..end_row {
            let delta_vertical = (row as f32 + 0.5 - centre_vertical).abs() - straight_half_height;
            for column in first_column..end_column {
                let delta_horizontal = (column as f32 + 0.5 - centre_horizontal).abs() - straight_half_width;
                let distance = delta_horizontal.max(0.0).hypot(delta_vertical.max(0.0)) + delta_horizontal.max(delta_vertical).min(0.0) - radius;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    fn stroke_rounded_rectangle(&mut self, left: f32, top: f32, width: f32, height: f32, corner_radius: f32, thickness: f32, color: Rgba) {
        let radius = corner_radius.min(width * 0.5).min(height * 0.5);
        let half = thickness * 0.5;
        let pad = half + 1.5;
        let first_column = ((left - pad).floor() as i32).max(self.clip.left);
        let first_row = ((top - pad).floor() as i32).max(self.clip.top);
        let end_column = ((left + width + pad).ceil() as i32).min(self.clip.right);
        let end_row = ((top + height + pad).ceil() as i32).min(self.clip.bottom);
        let centre_horizontal = left + width * 0.5;
        let centre_vertical = top + height * 0.5;
        let straight_half_width = width * 0.5 - radius;
        let straight_half_height = height * 0.5 - radius;
        for row in first_row..end_row {
            let delta_vertical = (row as f32 + 0.5 - centre_vertical).abs() - straight_half_height;
            for column in first_column..end_column {
                let delta_horizontal = (column as f32 + 0.5 - centre_horizontal).abs() - straight_half_width;
                let signed_distance = delta_horizontal.max(0.0).hypot(delta_vertical.max(0.0)) + delta_horizontal.max(delta_vertical).min(0.0) - radius;
                let distance = signed_distance.abs() - half;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    fn fill_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, color: Rgba) {
        let first_column = ((centre_horizontal - radius - 1.5).floor() as i32).max(self.clip.left);
        let first_row = ((centre_vertical - radius - 1.5).floor() as i32).max(self.clip.top);
        let end_column = ((centre_horizontal + radius + 1.5).ceil() as i32).min(self.clip.right);
        let end_row = ((centre_vertical + radius + 1.5).ceil() as i32).min(self.clip.bottom);
        for row in first_row..end_row {
            let delta_vertical = row as f32 + 0.5 - centre_vertical;
            for column in first_column..end_column {
                let delta_horizontal = column as f32 + 0.5 - centre_horizontal;
                let distance = delta_horizontal.hypot(delta_vertical) - radius;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    fn stroke_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, thickness: f32, color: Rgba) {
        let half = thickness * 0.5;
        let pad = radius + half + 1.5;
        let first_column = ((centre_horizontal - pad).floor() as i32).max(self.clip.left);
        let first_row = ((centre_vertical - pad).floor() as i32).max(self.clip.top);
        let end_column = ((centre_horizontal + pad).ceil() as i32).min(self.clip.right);
        let end_row = ((centre_vertical + pad).ceil() as i32).min(self.clip.bottom);
        for row in first_row..end_row {
            let delta_vertical = row as f32 + 0.5 - centre_vertical;
            for column in first_column..end_column {
                let delta_horizontal = column as f32 + 0.5 - centre_horizontal;
                let distance = (delta_horizontal.hypot(delta_vertical) - radius).abs() - half;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    fn fill_radial_rounded_rectangle(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        corner_radius: f32,
        glow_horizontal: f32,
        glow_vertical: f32,
        glow_radius: f32,
        stops: &[(f32, Rgba)],
    ) {
        let radius = corner_radius.min(width * 0.5).min(height * 0.5);
        let first_column = ((left - 1.0).floor() as i32).max(self.clip.left);
        let first_row = ((top - 1.0).floor() as i32).max(self.clip.top);
        let end_column = ((left + width + 1.0).ceil() as i32).min(self.clip.right);
        let end_row = ((top + height + 1.0).ceil() as i32).min(self.clip.bottom);
        let centre_horizontal = left + width * 0.5;
        let centre_vertical = top + height * 0.5;
        let straight_half_width = width * 0.5 - radius;
        let straight_half_height = height * 0.5 - radius;
        let glow_reciprocal = 1.0 / glow_radius.max(1.0);
        for row in first_row..end_row {
            let sample_vertical = row as f32 + 0.5;
            let delta_vertical = (sample_vertical - centre_vertical).abs() - straight_half_height;
            let glow_delta_vertical = sample_vertical - glow_vertical;
            for column in first_column..end_column {
                let sample_horizontal = column as f32 + 0.5;
                let delta_horizontal = (sample_horizontal - centre_horizontal).abs() - straight_half_width;
                let distance = delta_horizontal.max(0.0).hypot(delta_vertical.max(0.0)) + delta_horizontal.max(delta_vertical).min(0.0) - radius;
                if distance < 0.75 {
                    let fraction = ((sample_horizontal - glow_horizontal).hypot(glow_delta_vertical) * glow_reciprocal).clamp(0.0, 1.0);
                    let colour = sample_stops(stops, fraction);
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, colour, coverage);
                }
            }
        }
    }

    fn fill_radial_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, glow_horizontal: f32, glow_vertical: f32, glow_radius: f32, stops: &[(f32, Rgba)]) {
        let first_column = ((centre_horizontal - radius - 1.5).floor() as i32).max(self.clip.left);
        let first_row = ((centre_vertical - radius - 1.5).floor() as i32).max(self.clip.top);
        let end_column = ((centre_horizontal + radius + 1.5).ceil() as i32).min(self.clip.right);
        let end_row = ((centre_vertical + radius + 1.5).ceil() as i32).min(self.clip.bottom);
        let glow_reciprocal = 1.0 / glow_radius.max(1.0);
        for row in first_row..end_row {
            let sample_vertical = row as f32 + 0.5;
            let delta_vertical = sample_vertical - centre_vertical;
            let glow_delta_vertical = sample_vertical - glow_vertical;
            for column in first_column..end_column {
                let sample_horizontal = column as f32 + 0.5;
                let delta_horizontal = sample_horizontal - centre_horizontal;
                let distance = delta_horizontal.hypot(delta_vertical) - radius;
                if distance < 0.75 {
                    let fraction = ((sample_horizontal - glow_horizontal).hypot(glow_delta_vertical) * glow_reciprocal).clamp(0.0, 1.0);
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, sample_stops(stops, fraction), coverage);
                }
            }
        }
    }

    /// Antialiased line segment with rounded caps.
    fn draw_line(&mut self, start_horizontal: f32, start_vertical: f32, end_horizontal: f32, end_vertical: f32, width: f32, color: Rgba) {
        let half = width * 0.5;
        let pad = half + 1.5;
        let lowest_column = (start_horizontal.min(end_horizontal) - pad).floor() as i32;
        let highest_column = (start_horizontal.max(end_horizontal) + pad).ceil() as i32;
        let lowest_row = (start_vertical.min(end_vertical) - pad).floor() as i32;
        let highest_row = (start_vertical.max(end_vertical) + pad).ceil() as i32;
        let first_column = lowest_column.max(self.clip.left);
        let end_column = highest_column.min(self.clip.right);
        let first_row = lowest_row.max(self.clip.top);
        let end_row = highest_row.min(self.clip.bottom);
        let along_horizontal = end_horizontal - start_horizontal;
        let along_vertical = end_vertical - start_vertical;
        let length_squared = along_horizontal * along_horizontal + along_vertical * along_vertical;
        for row in first_row..end_row {
            let sample_vertical = row as f32 + 0.5 - start_vertical;
            for column in first_column..end_column {
                let sample_horizontal = column as f32 + 0.5 - start_horizontal;
                let fraction = if length_squared > 1e-6 { ((sample_horizontal * along_horizontal + sample_vertical * along_vertical) / length_squared).clamp(0.0, 1.0) } else { 0.0 };
                let distance = (sample_horizontal - fraction * along_horizontal).hypot(sample_vertical - fraction * along_vertical) - half;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    /// Antialiased tapered capsule (used for the authentic M405 teardrop/tapered VU needle).
    fn draw_tapered_line(&mut self, start_horizontal: f32, start_vertical: f32, start_radius: f32, end_horizontal: f32, end_vertical: f32, end_radius: f32, color: Rgba) {
        let pad = start_radius.max(end_radius) + 1.5;
        let first_column = ((start_horizontal.min(end_horizontal) - pad).floor() as i32).max(self.clip.left);
        let end_column = ((start_horizontal.max(end_horizontal) + pad).ceil() as i32).min(self.clip.right);
        let first_row = ((start_vertical.min(end_vertical) - pad).floor() as i32).max(self.clip.top);
        let end_row = ((start_vertical.max(end_vertical) + pad).ceil() as i32).min(self.clip.bottom);
        let along_horizontal = end_horizontal - start_horizontal;
        let along_vertical = end_vertical - start_vertical;
        let length_squared = along_horizontal * along_horizontal + along_vertical * along_vertical;
        for row in first_row..end_row {
            let sample_vertical = row as f32 + 0.5 - start_vertical;
            for column in first_column..end_column {
                let sample_horizontal = column as f32 + 0.5 - start_horizontal;
                let fraction = if length_squared > 1e-6 { ((sample_horizontal * along_horizontal + sample_vertical * along_vertical) / length_squared).clamp(0.0, 1.0) } else { 0.0 };
                let radius = start_radius + (end_radius - start_radius) * fraction;
                let distance = (sample_horizontal - fraction * along_horizontal).hypot(sample_vertical - fraction * along_vertical) - radius;
                if distance < 0.75 {
                    let coverage = (0.5 - distance).clamp(0.0, 1.0);
                    self.blend_pixel(column, row, color, coverage);
                }
            }
        }
    }

    /// Antialiased circular arc from `a0_deg` to `a1_deg` (degrees from vertical: 0° = straight up, -45° = left, +45° = right).
    fn draw_arc(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, from_degrees: f32, to_degrees: f32, width: f32, color: Rgba) {
        let steps = (((to_degrees - from_degrees).abs() * 1.4).ceil() as usize).max(8);
        let mut previous = polar(centre_horizontal, centre_vertical, from_degrees, radius);
        for step in 1..=steps {
            let fraction = step as f32 / steps as f32;
            let current = polar(centre_horizontal, centre_vertical, from_degrees + (to_degrees - from_degrees) * fraction, radius);
            self.draw_line(previous.0, previous.1, current.0, current.1, width, color);
            previous = current;
        }
    }

    /// Draws clean vector text centered at (`centre_horizontal`, `centre_vertical`) with optional rotation in degrees.
    fn draw_text_centered(&mut self, text: &str, centre_horizontal: f32, centre_vertical: f32, height: f32, stroke: f32, color: Rgba, rotation_degrees: f32) {
        let character_width = height * 0.58;
        let gap = height * 0.16;
        let count = text.chars().count();
        if count == 0 {
            return;
        }
        let total_width = count as f32 * character_width + (count.saturating_sub(1) as f32) * gap;
        let radians = rotation_degrees * PI / 180.0;
        let (sine, cosine) = radians.sin_cos();

        let rotated = |local_horizontal: f32, local_vertical: f32| -> (f32, f32) {
            (centre_horizontal + local_horizontal * cosine - local_vertical * sine, centre_vertical + local_horizontal * sine + local_vertical * cosine)
        };

        let mut cursor_horizontal = -total_width * 0.5;
        let top = -height * 0.5;
        for character in text.chars() {
            for &(from_horizontal, from_vertical, to_horizontal, to_vertical) in glyph_strokes(character) {
                let start = rotated(cursor_horizontal + from_horizontal * character_width, top + from_vertical * height);
                let end = rotated(cursor_horizontal + to_horizontal * character_width, top + to_vertical * height);
                self.draw_line(start.0, start.1, end.0, end.1, stroke, color);
            }
            cursor_horizontal += character_width + gap;
        }
    }
}

fn blend_colours(from: Rgba, to: Rgba, fraction: f32) -> Rgba {
    let fraction = fraction.clamp(0.0, 1.0);
    Rgba(
        (from.0 as f32 + (to.0 as f32 - from.0 as f32) * fraction + 0.5) as u8,
        (from.1 as f32 + (to.1 as f32 - from.1 as f32) * fraction + 0.5) as u8,
        (from.2 as f32 + (to.2 as f32 - from.2 as f32) * fraction + 0.5) as u8,
        (from.3 as f32 + (to.3 as f32 - from.3 as f32) * fraction + 0.5) as u8,
    )
}

fn sample_stops(stops: &[(f32, Rgba)], fraction: f32) -> Rgba {
    if stops.is_empty() {
        return Rgba::opaque(0, 0, 0);
    }
    if fraction <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        if fraction <= pair[1].0 {
            let span = (pair[1].0 - pair[0].0).max(1e-5);
            return blend_colours(pair[0].1, pair[1].1, (fraction - pair[0].0) / span);
        }
    }
    stops[stops.len() - 1].1
}

/// Converts polar angle (degrees from vertical: 0° = straight up, negative = left, positive = right) to canvas (x, y).
#[inline]
fn polar(centre_horizontal: f32, centre_vertical: f32, angle_degrees: f32, radius: f32) -> (f32, f32) {
    let radians = angle_degrees * PI / 180.0;
    (centre_horizontal + radius * radians.sin(), centre_vertical - radius * radians.cos())
}

/// A piece of the meter bridge, so that OBS (Open Broadcaster Software) can place each on its own (user, 2026-12-21:
/// "in the obs i would like to have the pod 22 and the left and the right and the vu and the ppm all breakable
/// elements", "pieces to add"). Each piece is one or more rectangles of the whole bridge's frame, set side by side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BridgePiece {
    Bridge,
    Pod22,
    Pod22Left,
    Pod22Right,
    Left,
    Right,
    Centre,
    VuPair,
    PpmPair,
    VuLeft,
    VuRight,
    PpmLeft,
    PpmRight,
}

/// Half the width of one meter's piece around its centre (`MX`), in pixels of the bridge: the housing and its shadow.
const METER_HALF_WIDTH: u32 = 155;

impl BridgePiece {
    /// Every piece: its value in the source's settings, and its name in the OBS list.
    pub const ALL: [(BridgePiece, &'static str, &'static str); 13] = [
        (BridgePiece::Bridge, "bridge", "The whole meter bridge"),
        (BridgePiece::Pod22, "pod22", "POD-22 bargraph (left and right)"),
        (BridgePiece::Pod22Left, "pod22_left", "POD-22 left row"),
        (BridgePiece::Pod22Right, "pod22_right", "POD-22 right row"),
        (BridgePiece::Left, "left", "Left: VU and PPM"),
        (BridgePiece::Right, "right", "Right: VU and PPM"),
        (BridgePiece::Centre, "centre", "Centre (phase and display, or the DR dial)"),
        (BridgePiece::VuPair, "vu", "VU: left and right"),
        (BridgePiece::PpmPair, "ppm", "PPM: left and right"),
        (BridgePiece::VuLeft, "vu_left", "VU left"),
        (BridgePiece::VuRight, "vu_right", "VU right"),
        (BridgePiece::PpmLeft, "ppm_left", "PPM left"),
        (BridgePiece::PpmRight, "ppm_right", "PPM right"),
    ];

    /// The piece of a settings value (the whole bridge when it is none of them).
    pub fn parse(text: &str) -> Self {
        BridgePiece::ALL.iter().find(|(_, value, _)| *value == text).map(|(piece, _, _)| *piece).unwrap_or(BridgePiece::Bridge)
    }

    /// True when the piece is (part of) the POD-22 bargraph: the bridge is drawn with it whatever the setting.
    pub fn needs_bargraph(self) -> bool {
        matches!(self, BridgePiece::Pod22 | BridgePiece::Pod22Left | BridgePiece::Pod22Right)
    }

    /// The rectangles (x, y, width, height) of the bridge's frame that make the piece, left to right.
    pub fn rectangles(self, show_bargraph: bool) -> Vec<(u32, u32, u32, u32)> {
        let meters_height = BRIDGE_HEIGHT_ONLY;
        let meter = |index: usize| (METER_CENTRES[index] as u32 - METER_HALF_WIDTH, 0, METER_HALF_WIDTH * 2, meters_height);
        let centre_left = METER_CENTRES[1] as u32 + METER_HALF_WIDTH;
        let centre_right = METER_CENTRES[2] as u32 - METER_HALF_WIDTH;
        let full_height = if show_bargraph { BRIDGE_HEIGHT_WITH_BAR } else { BRIDGE_HEIGHT_ONLY };
        match self {
            BridgePiece::Bridge => vec![(0, 0, BRIDGE_WIDTH, full_height)],
            BridgePiece::Pod22 => vec![(0, BRIDGE_HEIGHT_ONLY, BRIDGE_WIDTH, BRIDGE_HEIGHT_WITH_BAR - BRIDGE_HEIGHT_ONLY)],
            // the left row (223) with the scale between the rows (253); the right row (262) with the range legend (291)
            BridgePiece::Pod22Left => vec![(0, BRIDGE_HEIGHT_ONLY, BRIDGE_WIDTH, 44)],
            BridgePiece::Pod22Right => vec![(0, 257, BRIDGE_WIDTH, BRIDGE_HEIGHT_WITH_BAR - 257)],
            BridgePiece::Left => vec![(0, 0, centre_left, meters_height)],
            BridgePiece::Right => vec![(centre_right, 0, BRIDGE_WIDTH - centre_right, meters_height)],
            BridgePiece::Centre => vec![(centre_left, 0, centre_right - centre_left, meters_height)],
            BridgePiece::VuPair => vec![meter(0), meter(2)],
            BridgePiece::PpmPair => vec![meter(1), meter(3)],
            BridgePiece::VuLeft => vec![meter(0)],
            BridgePiece::VuRight => vec![meter(2)],
            BridgePiece::PpmLeft => vec![meter(1)],
            BridgePiece::PpmRight => vec![meter(3)],
        }
    }

    /// The size of the piece's picture: its rectangles side by side.
    pub fn size(self, show_bargraph: bool) -> (u32, u32) {
        let rectangles = self.rectangles(show_bargraph);
        (rectangles.iter().map(|rectangle| rectangle.2).sum(), rectangles.iter().map(|rectangle| rectangle.3).max().unwrap_or(0))
    }

    /// Copies the piece out of a whole bridge frame (BGRA, `frame_width` wide) into `output`, and gives its size.
    pub fn cut(self, frame: &[u8], frame_width: u32, show_bargraph: bool, output: &mut Vec<u8>) -> (u32, u32) {
        let (width, height) = self.size(show_bargraph);
        output.clear();
        output.resize((width * height * 4) as usize, 0);
        let mut placed_at = 0u32;
        for (left, top, rectangle_width, rectangle_height) in self.rectangles(show_bargraph) {
            for row in 0..rectangle_height {
                let from = (((top + row) * frame_width + left) * 4) as usize;
                let to = ((row * width + placed_at) * 4) as usize;
                let length = (rectangle_width * 4) as usize;
                if from + length <= frame.len() && to + length <= output.len() {
                    output[to..to + length].copy_from_slice(&frame[from..from + length]);
                }
            }
            placed_at += rectangle_width;
        }
        (width, height)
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

        // 1. Draw the 4 moving analog needles (L VU, L PPM, R VU, R PPM), clipped to each open meter aperture.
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

fn draw_meter_housing(canvas: &mut Canvas, centre_horizontal: f32, is_ppm: bool, theme: BridgeTheme) {
    let window_left = centre_horizontal - WINDOW_WIDTH * 0.5;
    let window_top = METER_CENTRE_VERTICAL - WINDOW_HEIGHT * 0.5;

    // Outer molded black meter case (top bezel + lower black chin with zero-adjust screw)
    let case_left = window_left - 8.0;
    let case_top = window_top - 16.0;
    let case_width = WINDOW_WIDTH + 16.0;
    let case_height = WINDOW_HEIGHT + 52.0;

    canvas.fill_rounded_rectangle(case_left + 2.0, case_top + 3.0, case_width, case_height, 7.0, Rgba::rgba(0, 0, 0, 120));
    canvas.fill_rounded_rectangle(case_left, case_top, case_width, case_height, 6.0, Rgba::opaque(18, 20, 24));
    canvas.stroke_rounded_rectangle(case_left, case_top, case_width, case_height, 6.0, 1.5, Rgba::opaque(46, 50, 58));

    // Recessed window lip
    canvas.fill_rounded_rectangle(window_left - 3.0, window_top - 3.0, WINDOW_WIDTH + 6.0, WINDOW_HEIGHT + 6.0, 5.0, Rgba::opaque(8, 9, 12));

    // Dial face fill (amber radial lamp for VU, European black radial for PPM)
    if is_ppm {
        let stops = [
            (0.00, Rgba::opaque(40, 46, 56)),
            (0.35, Rgba::opaque(24, 28, 34)),
            (0.75, Rgba::opaque(14, 16, 20)),
            (1.00, Rgba::opaque(5, 6, 8)),
        ];
        canvas.fill_radial_rounded_rectangle(window_left, window_top, WINDOW_WIDTH, WINDOW_HEIGHT, 4.0, centre_horizontal, window_top + WINDOW_HEIGHT * 0.38, WINDOW_WIDTH * 0.65, &stops);
    } else if theme == BridgeTheme::WardBeckCa {
        let stops = [
            (0.00, Rgba::opaque(255, 234, 160)),
            (0.35, Rgba::opaque(254, 216, 118)),
            (0.68, Rgba::opaque(245, 173, 43)),
            (0.90, Rgba::opaque(226, 140, 18)),
            (1.00, Rgba::opaque(204, 116, 8)),
        ];
        canvas.fill_radial_rounded_rectangle(window_left, window_top, WINDOW_WIDTH, WINDOW_HEIGHT, 4.0, centre_horizontal, window_top + WINDOW_HEIGHT * 0.65, WINDOW_WIDTH * 0.68, &stops);
    } else {
        let stops = [
            (0.00, Rgba::opaque(255, 246, 204)),
            (0.18, Rgba::opaque(255, 223, 122)),
            (0.42, Rgba::opaque(251, 176, 36)),
            (0.68, Rgba::opaque(234, 122, 8)),
            (0.90, Rgba::opaque(184, 81, 4)),
            (1.00, Rgba::opaque(105, 40, 2)),
        ];
        canvas.fill_radial_rounded_rectangle(window_left, window_top, WINDOW_WIDTH, WINDOW_HEIGHT, 4.0, centre_horizontal, window_top + WINDOW_HEIGHT * 0.38, WINDOW_WIDTH * 0.62, &stops);
    }

    // Subtle top interior bezel shadow inside the meter window
    canvas.set_clip(window_left, window_top, window_left + WINDOW_WIDTH, window_top + WINDOW_HEIGHT);
    canvas.fill_vertical_gradient(window_left, window_top, WINDOW_WIDTH, 10.0, Rgba::rgba(0, 0, 0, 110), Rgba::rgba(0, 0, 0, 0));

    // Scale markings
    if is_ppm {
        draw_wbs_ppm_scale(canvas, centre_horizontal);
    } else {
        draw_volume_unit_scale(canvas, centre_horizontal, window_left, window_top);
    }

    // Subtle glass rim stroke
    canvas.reset_clip();
    canvas.stroke_rounded_rectangle(window_left, window_top, WINDOW_WIDTH, WINDOW_HEIGHT, 4.0, 1.5, Rgba::rgba(0, 0, 0, 170));

    // Chin bevel line + recessed slotted zero-adjust screw
    let chin_row = window_top + WINDOW_HEIGHT + 7.0;
    canvas.draw_line(case_left + 4.0, chin_row, case_left + case_width - 4.0, chin_row, 1.0, Rgba::rgba(255, 255, 255, 16));
    let screw_row = window_top + WINDOW_HEIGHT + 20.0;
    canvas.fill_circle(centre_horizontal, screw_row, 6.5, Rgba::opaque(10, 12, 15));
    canvas.stroke_circle(centre_horizontal, screw_row, 6.0, 1.0, Rgba::opaque(52, 56, 64));
    canvas.fill_circle(centre_horizontal, screw_row, 4.2, Rgba::opaque(26, 29, 34));
    canvas.draw_line(centre_horizontal - 2.8, screw_row + 2.2, centre_horizontal + 2.8, screw_row - 2.2, 1.3, Rgba::opaque(8, 9, 11));
}

fn draw_volume_unit_scale(canvas: &mut Canvas, centre_horizontal: f32, window_left: f32, window_top: f32) {
    let ink = Rgba::opaque(20, 16, 8);
    let vu_red = Rgba::opaque(200, 26, 26);

    // 1. Black arc (-20 .. 0 VU)
    canvas.draw_arc(centre_horizontal, PIVOT_VERTICAL, SCALE_RADIUS, vu_angle_deg(vu_frac(-20.0)), vu_angle_deg(vu_frac(0.0)), 2.0, ink);
    // 2. Red overload bar (0 .. +3 VU)
    canvas.draw_arc(centre_horizontal, PIVOT_VERTICAL, SCALE_RADIUS + 1.5, vu_angle_deg(vu_frac(0.0)), vu_angle_deg(vu_frac(3.0)), 5.0, vu_red);

    // 3. Intermediate ticks
    let minors: [f64; 10] = [-15.0, -8.5, -6.0, -4.0, -2.5, -1.5, -0.5, 0.5, 1.5, 2.5];
    for value in minors {
        let angle = vu_angle_deg(vu_frac(value));
        let length = if value.abs() <= 3.0 { 6.0 } else { 7.0 };
        let colour = if value > 0.0 { vu_red } else { ink };
        let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS);
        let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + length);
        canvas.draw_line(start.0, start.1, end.0, end.1, 1.4, colour);
    }

    // 4. Major ticks & numerals
    let majors: [(f64, &str); 11] = [
        (-20.0, "-20"), (-10.0, "-10"), (-7.0, "-7"), (-5.0, "-5"), (-3.0, "-3"),
        (-2.0, "-2"), (-1.0, "-1"), (0.0, "0"), (1.0, "+1"), (2.0, "+2"), (3.0, "+3"),
    ];
    for (value, label) in majors {
        let angle = vu_angle_deg(vu_frac(value));
        let colour = if value > 0.0 { vu_red } else { ink };
        let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS);
        let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 12.0);
        canvas.draw_line(start.0, start.1, end.0, end.1, 2.1, colour);
        let point = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 24.5);
        canvas.draw_text_centered(label, point.0, point.1, 10.2, 1.55, colour, 0.0);
    }

    // 5. Modulation percent dots & numerals (20 .. 100)
    let percentages: [(f64, &str); 5] = [(-14.0, "20"), (-8.0, "40"), (-4.4, "60"), (-1.9, "80"), (0.0, "100")];
    for (value, label) in percentages {
        let angle = vu_angle_deg(vu_frac(value));
        let dot = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS - 5.5);
        canvas.fill_circle(dot.0, dot.1, 2.0, ink);
        let point = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS - 17.0);
        canvas.draw_text_centered(label, point.0, point.1, 8.2, 1.3, ink, 0.0);
    }

    // 6. Tilted "VU" legends (-26° left black, +26° right red)
    canvas.draw_text_centered("VU", window_left + 30.0, window_top + 24.0, 12.5, 1.8, ink, -26.0);
    canvas.draw_text_centered("VU", window_left + WINDOW_WIDTH - 30.0, window_top + 24.0, 12.5, 1.8, vu_red, 26.0);

    // 7. WBS cartouche logo
    draw_wbs_cartouche(canvas, centre_horizontal, window_top + WINDOW_HEIGHT - 26.0, ink);
}

fn draw_wbs_ppm_scale(canvas: &mut Canvas, centre_horizontal: f32) {
    let ink = Rgba::opaque(244, 247, 251);
    let yellow = Rgba::opaque(250, 204, 21);
    let dark = Rgba::opaque(20, 21, 23);

    // 1. Base white arc (-20 .. +6 decibels)
    canvas.draw_arc(centre_horizontal, PIVOT_VERTICAL, SCALE_RADIUS, wbs_ppm_dial_angle_deg(-20.0), wbs_ppm_dial_angle_deg(6.0), 1.9, ink);
    // 2. Yellow warning band (0 .. +6 decibels)
    canvas.draw_arc(centre_horizontal, PIVOT_VERTICAL, SCALE_RADIUS + 4.0, wbs_ppm_dial_angle_deg(0.0), wbs_ppm_dial_angle_deg(6.0), 7.5, yellow);

    // 3. Minor ticks (2 decibel steps)
    for dial in [-18.0, -14.0, -10.0, -6.0, -2.0, 2.0] {
        let angle = wbs_ppm_dial_angle_deg(dial);
        let colour = if dial == 2.0 { dark } else { ink };
        let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS);
        let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 7.0);
        canvas.draw_line(start.0, start.1, end.0, end.1, 1.4, colour);
    }

    // 4. Major ticks & numerals (-20 .. +4 decibels)
    let majors: [(f64, &str); 7] = [
        (-20.0, "-20"), (-16.0, "-16"), (-12.0, "-12"), (-8.0, "-8"), (-4.0, "-4"), (0.0, "0"), (4.0, "+4"),
    ];
    for (dial, label) in majors {
        let angle = wbs_ppm_dial_angle_deg(dial);
        if dial == -8.0 {
            let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS - 7.0);
            let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 12.0);
            canvas.draw_line(start.0, start.1, end.0, end.1, 2.0, ink);
        } else if dial == 0.0 || dial == 4.0 {
            let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS);
            let middle = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 8.0);
            let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 12.0);
            canvas.draw_line(start.0, start.1, middle.0, middle.1, 2.0, dark);
            canvas.draw_line(middle.0, middle.1, end.0, end.1, 2.0, yellow);
        } else {
            let start = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS);
            let end = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 12.0);
            canvas.draw_line(start.0, start.1, end.0, end.1, 2.0, ink);
        }
        let point = polar(centre_horizontal, PIVOT_VERTICAL, angle, SCALE_RADIUS + 25.0);
        let colour = if dial >= 0.0 { yellow } else { ink };
        canvas.draw_text_centered(label, point.0, point.1, 10.5, 1.55, colour, 0.0);
    }

    // +6 end tick
    let end_angle = wbs_ppm_dial_angle_deg(6.0);
    let end_tick_start = polar(centre_horizontal, PIVOT_VERTICAL, end_angle, SCALE_RADIUS);
    let end_tick_end = polar(centre_horizontal, PIVOT_VERTICAL, end_angle, SCALE_RADIUS + 8.0);
    canvas.draw_line(end_tick_start.0, end_tick_start.1, end_tick_end.0, end_tick_end.1, 2.0, dark);

    // 5. "R" and decibel legends under -8
    let reference_point = polar(centre_horizontal, PIVOT_VERTICAL, 0.0, SCALE_RADIUS - 17.0);
    canvas.draw_text_centered("R", reference_point.0, reference_point.1, 9.5, 1.5, ink, 0.0);
    let decibel_point = polar(centre_horizontal, PIVOT_VERTICAL, 0.0, SCALE_RADIUS - 30.0);
    canvas.draw_text_centered("DB", decibel_point.0, decibel_point.1, 8.5, 1.3, ink, 0.0);

    // 6. WBS cartouche logo
    draw_wbs_cartouche(canvas, centre_horizontal, (METER_CENTRE_VERTICAL + WINDOW_HEIGHT * 0.5) - 26.0, ink);
}

fn draw_wbs_cartouche(canvas: &mut Canvas, centre_horizontal: f32, centre_vertical: f32, ink: Rgba) {
    canvas.stroke_rounded_rectangle(centre_horizontal - 21.0, centre_vertical - 7.5, 42.0, 15.0, 4.0, 1.3, ink);
    canvas.draw_text_centered("WBS", centre_horizontal, centre_vertical, 8.2, 1.4, ink, 0.0);
}

fn draw_vu_needle(canvas: &mut Canvas, centre_horizontal: f32, angle_degrees: f32) {
    let window_left = centre_horizontal - WINDOW_WIDTH * 0.5;
    let window_top = METER_CENTRE_VERTICAL - WINDOW_HEIGHT * 0.5;
    canvas.set_clip(window_left, window_top, window_left + WINDOW_WIDTH, window_top + WINDOW_HEIGHT);

    let tip_radius = SCALE_RADIUS + 12.0;
    let bulb_radius = SCALE_RADIUS - 1.0;
    let base = polar(centre_horizontal, PIVOT_VERTICAL, angle_degrees, 18.0);
    let bulb = polar(centre_horizontal, PIVOT_VERTICAL, angle_degrees, bulb_radius);
    let tip = polar(centre_horizontal, PIVOT_VERTICAL, angle_degrees, tip_radius);

    // Soft drop shadow
    let shadow = Rgba::rgba(0, 0, 0, 78);
    canvas.draw_tapered_line(base.0 + 2.0, base.1 + 2.0, 1.3, bulb.0 + 2.0, bulb.1 + 2.0, 2.3, shadow);
    canvas.draw_tapered_line(bulb.0 + 2.0, bulb.1 + 2.0, 2.3, tip.0 + 2.0, tip.1 + 2.0, 0.5, shadow);

    // Orange M405 VU needle (R244 G144 B44) with slight teardrop tip and specular ridge
    let orange = Rgba::opaque(244, 144, 44);
    let edge = Rgba::opaque(175, 86, 16);
    canvas.draw_tapered_line(base.0, base.1, 1.4, bulb.0, bulb.1, 2.5, edge);
    canvas.draw_tapered_line(bulb.0, bulb.1, 2.5, tip.0, tip.1, 0.55, edge);
    canvas.draw_tapered_line(base.0, base.1, 0.9, bulb.0, bulb.1, 1.8, orange);
    canvas.draw_tapered_line(bulb.0, bulb.1, 1.8, tip.0, tip.1, 0.4, orange);
    canvas.draw_line(base.0, base.1, tip.0, tip.1, 0.7, Rgba::rgba(255, 255, 255, 110));

    canvas.reset_clip();
}

fn draw_ppm_needle(canvas: &mut Canvas, centre_horizontal: f32, angle_degrees: f32) {
    let window_left = centre_horizontal - WINDOW_WIDTH * 0.5;
    let window_top = METER_CENTRE_VERTICAL - WINDOW_HEIGHT * 0.5;
    canvas.set_clip(window_left, window_top, window_left + WINDOW_WIDTH, window_top + WINDOW_HEIGHT);

    let base = polar(centre_horizontal, PIVOT_VERTICAL, angle_degrees, 18.0);
    let tip = polar(centre_horizontal, PIVOT_VERTICAL, angle_degrees, SCALE_RADIUS + 13.5);
    let orange = Rgba::opaque(244, 144, 44);

    // Warm translucent halo + crisp glowing orange PPM pointer
    canvas.draw_line(base.0, base.1, tip.0, tip.1, 5.0, Rgba::rgba(244, 144, 44, 65));
    canvas.draw_line(base.0, base.1, tip.0, tip.1, 1.8, orange);
    canvas.draw_line(base.0, base.1, tip.0, tip.1, 0.6, Rgba::rgba(255, 232, 195, 140));

    canvas.reset_clip();
}

fn draw_modern_center_static(canvas: &mut Canvas) {
    // Phase row legends (0° and 180° at y=21)
    let muted = Rgba::opaque(148, 163, 184);
    canvas.draw_text_centered("0", 695.0, 21.0, 8.5, 1.3, muted, 0.0);
    canvas.draw_text_centered("180", 906.0, 21.0, 8.5, 1.3, muted, 0.0);

    // Signature Ward-Beck solid green center plate (#15803d)
    canvas.fill_rounded_rectangle(677.5, 35.0, 245.0, 172.0, 6.0, Rgba::opaque(21, 128, 61));
    canvas.stroke_rounded_rectangle(677.5, 35.0, 245.0, 172.0, 6.0, 1.4, Rgba::opaque(15, 92, 44));

    // Recessed VFD display window
    canvas.fill_rounded_rectangle(690.0, 42.0, 220.0, 49.0, 4.0, Rgba::opaque(4, 6, 5));
    canvas.stroke_rounded_rectangle(690.0, 42.0, 220.0, 49.0, 4.0, 1.4, Rgba::opaque(5, 46, 22));

    // 4 front-panel engraved keys (MODE, SOURCE, DOWN, UP)
    let keys = [(692.5, "MODE"), (749.5, "SRC"), (806.5, "DOWN"), (863.5, "UP")];
    for (key_left, label) in keys {
        canvas.fill_rounded_rectangle(key_left, 112.0, 47.0, 67.0, 3.5, Rgba::opaque(17, 21, 26));
        canvas.stroke_rounded_rectangle(key_left, 112.0, 47.0, 67.0, 3.5, 1.2, Rgba::opaque(55, 65, 81));
        canvas.fill_vertical_gradient(key_left + 2.0, 114.0, 43.0, 24.0, Rgba::rgba(255, 255, 255, 18), Rgba::rgba(255, 255, 255, 0));
        canvas.draw_text_centered(label, key_left + 23.5, 104.5, 7.5, 1.2, Rgba::opaque(226, 232, 240), 0.0);
        // Subtle green LED bar on key face
        canvas.fill_rounded_rectangle(key_left + 14.0, 123.0, 19.0, 3.5, 1.5, Rgba::opaque(20, 60, 34));
    }

    // Small Ward-Beck Systems branding under the keys
    canvas.draw_text_centered("WARD-BECK  XTM-4", 800.0, 194.0, 8.0, 1.2, Rgba::opaque(220, 252, 231), 0.0);
}

fn draw_phase_leds(canvas: &mut Canvas, correlation: f32, signal_present: bool) {
    // 8 phase LEDs: index 0 = 0° (correlation +1.0, green) .. index 7 = 180° (correlation -1.0, red)
    let active_index: Option<usize> = if signal_present {
        let nearest = ((1.0 - correlation.clamp(-1.0, 1.0)) * 0.5 * 7.0).round() as usize;
        Some(nearest.min(7))
    } else {
        None
    };

    for index in 0..8 {
        let lamp_horizontal = 719.0 + index as f32 * 23.0;
        let lamp_vertical = 21.0;
        let lit = active_index == Some(index);
        let (on_colour, off_colour) = if index <= 2 {
            (Rgba::opaque(34, 197, 94), Rgba::opaque(14, 42, 24))
        } else if index <= 4 {
            (Rgba::opaque(250, 204, 21), Rgba::opaque(52, 42, 12))
        } else {
            (Rgba::opaque(239, 68, 68), Rgba::opaque(56, 16, 16))
        };
        canvas.fill_circle(lamp_horizontal, lamp_vertical, 5.2, Rgba::opaque(10, 12, 15));
        if lit {
            canvas.fill_circle(lamp_horizontal, lamp_vertical, 7.5, Rgba::rgba(on_colour.0, on_colour.1, on_colour.2, 70));
            canvas.fill_circle(lamp_horizontal, lamp_vertical, 4.0, on_colour);
            canvas.fill_circle(lamp_horizontal - 1.0, lamp_vertical - 1.0, 1.4, Rgba::rgba(255, 255, 255, 180));
        } else {
            canvas.fill_circle(lamp_horizontal, lamp_vertical, 4.0, off_colour);
        }
    }
}

fn draw_vfd_text(canvas: &mut Canvas, label: &str) {
    // 8-character 5x7 dot-matrix Vacuum Fluorescent Display inside x=690..910, y=42..91
    let clean: String = label
        .to_uppercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.' | '+' | '/' | ':'))
        .take(8)
        .collect();
    let padded = format!("{clean:^8}");
    let dot_pitch = 4.1;
    let char_step = 25.0;
    let start_horizontal = 702.0;
    let start_vertical = 52.0;
    let on_dot = Rgba::opaque(52, 245, 197);
    let glow_dot = Rgba::rgba(52, 245, 197, 65);
    let off_dot = Rgba::opaque(10, 28, 22);

    for (position, character) in padded.chars().take(8).enumerate() {
        let rows = dot_matrix_rows(character);
        let origin = start_horizontal + position as f32 * char_step;
        for (row, &mask) in rows.iter().enumerate() {
            let dot_row = start_vertical + row as f32 * dot_pitch;
            for column in 0..5 {
                let dot_column = origin + column as f32 * dot_pitch;
                let lit = (mask & (1 << (4 - column))) != 0;
                if lit {
                    canvas.fill_circle(dot_column, dot_row, 2.7, glow_dot);
                    canvas.fill_circle(dot_column, dot_row, 1.45, on_dot);
                } else {
                    canvas.fill_circle(dot_column, dot_row, 1.1, off_dot);
                }
            }
        }
    }
}

fn draw_vintage_center_static(canvas: &mut Canvas) {
    let centre_horizontal = 800.0;
    let centre_vertical = 88.0;
    let ink = Rgba::opaque(42, 43, 42);

    // DR dial markings & scale ticks
    canvas.draw_text_centered("DR", centre_horizontal, centre_vertical - 73.0, 9.5, 1.5, ink, 0.0);
    canvas.draw_text_centered("- 0 +", centre_horizontal, centre_vertical - 62.0, 7.5, 1.2, ink, 0.0);

    for (degrees, label) in [
        (-180.0, "50"), (-144.0, "40"), (-108.0, "30"), (-72.0, "20"), (-36.0, "10"),
        (0.0, ""), (36.0, "10"), (72.0, "20"), (108.0, "30"),
    ] {
        let start = polar(centre_horizontal, centre_vertical, degrees, 46.0);
        let end = polar(centre_horizontal, centre_vertical, degrees, 58.0);
        canvas.draw_line(start.0, start.1, end.0, end.1, 1.4, ink);
        if !label.is_empty() {
            let point = polar(centre_horizontal, centre_vertical, degrees, 66.0);
            canvas.draw_text_centered(label, point.0, point.1, 7.2, 1.1, ink, 0.0);
        }
    }
    // Subdivision dots every 7.2 degrees
    for step in -24..=15 {
        if step % 5 == 0 {
            continue;
        }
        let dot = polar(centre_horizontal, centre_vertical, step as f32 * 7.2, 52.0);
        canvas.fill_circle(dot.0, dot.1, 1.1, ink);
    }

    // Black Bakelite skirted instrument knob
    let skirt_stops = [
        (0.0, Rgba::opaque(46, 50, 56)),
        (0.65, Rgba::opaque(20, 22, 26)),
        (1.0, Rgba::opaque(8, 9, 11)),
    ];
    canvas.fill_circle(centre_horizontal + 2.0, centre_vertical + 3.0, 48.0, Rgba::rgba(0, 0, 0, 95));
    canvas.fill_radial_circle(centre_horizontal, centre_vertical, 48.0, centre_horizontal - 12.0, centre_vertical - 14.0, 56.0, &skirt_stops);
    canvas.stroke_circle(centre_horizontal, centre_vertical, 48.0, 1.2, Rgba::opaque(12, 14, 17));
    // Fluted barrel & glossy cap
    let cap_stops = [
        (0.0, Rgba::opaque(64, 68, 76)),
        (0.55, Rgba::opaque(28, 30, 35)),
        (1.0, Rgba::opaque(11, 12, 15)),
    ];
    canvas.fill_radial_circle(centre_horizontal, centre_vertical, 31.0, centre_horizontal - 8.0, centre_vertical - 10.0, 38.0, &cap_stops);
    canvas.stroke_circle(centre_horizontal, centre_vertical, 31.0, 1.0, Rgba::opaque(78, 84, 94));
    canvas.fill_radial_circle(centre_horizontal, centre_vertical, 24.0, centre_horizontal - 6.0, centre_vertical - 7.0, 30.0, &cap_stops);

    // AC jewel pilot lamp (at centre_horizontal=892, centre_vertical=90)
    let lamp_horizontal = 892.0;
    let lamp_vertical = 90.0;
    canvas.fill_circle(lamp_horizontal, lamp_vertical, 12.0, Rgba::rgba(245, 158, 11, 75));
    canvas.fill_circle(lamp_horizontal - 1.5, lamp_vertical, 10.0, Rgba::opaque(160, 166, 174));
    canvas.stroke_circle(lamp_horizontal - 1.5, lamp_vertical, 10.0, 1.0, Rgba::opaque(70, 74, 82));
    let lens_stops = [
        (0.0, Rgba::opaque(255, 252, 224)),
        (0.45, Rgba::opaque(251, 191, 36)),
        (1.0, Rgba::opaque(180, 83, 9)),
    ];
    canvas.fill_radial_circle(lamp_horizontal + 1.5, lamp_vertical + 1.0, 7.0, lamp_horizontal, lamp_vertical - 1.0, 8.5, &lens_stops);
    canvas.draw_text_centered("AC", lamp_horizontal, lamp_vertical + 20.0, 7.5, 1.2, ink, 0.0);

    // INPUT SELECTOR header + 4-gang wink switch cluster
    canvas.draw_line(702.0, 169.0, 754.0, 169.0, 1.0, Rgba::opaque(138, 134, 120));
    canvas.draw_text_centered("INPUT SELECTOR", 800.0, 169.0, 6.5, 1.0, ink, 0.0);
    canvas.draw_line(846.0, 169.0, 898.0, 169.0, 1.0, Rgba::opaque(138, 134, 120));

    let switches_left = 722.0;
    let switches_top = 180.0;
    let switch_width = 39.0;
    let switch_height = 20.0;
    canvas.fill_rounded_rectangle(switches_left - 2.0, switches_top - 2.0, switch_width * 4.0 + 4.0, switch_height + 4.0, 3.0, Rgba::opaque(12, 14, 17));
    for index in 0..4 {
        let switch_left = switches_left + index as f32 * switch_width;
        let active = index == 0;
        let fill = if active { Rgba::opaque(22, 163, 74) } else { Rgba::opaque(42, 48, 58) };
        canvas.fill_rounded_rectangle(switch_left + 0.8, switches_top + 0.8, switch_width - 1.6, switch_height - 1.6, 2.0, fill);
        let text_colour = if active { Rgba::opaque(255, 255, 255) } else { Rgba::opaque(148, 163, 184) };
        let number = ["1", "2", "3", "4"][index];
        canvas.draw_text_centered(number, switch_left + switch_width * 0.5, switches_top + switch_height * 0.5, 9.0, 1.5, text_colour, 0.0);
    }
}

fn draw_vintage_dr_pointer(canvas: &mut Canvas, centre_horizontal: f32, centre_vertical: f32, degrees: f32) {
    let inner = polar(centre_horizontal, centre_vertical, degrees, 3.0);
    let middle = polar(centre_horizontal, centre_vertical, degrees, 34.0);
    let tip = polar(centre_horizontal, centre_vertical, degrees, 46.0);
    canvas.draw_line(inner.0, inner.1, middle.0, middle.1, 2.4, Rgba::opaque(242, 240, 234));
    canvas.draw_tapered_line(middle.0, middle.1, 4.5, tip.0, tip.1, 0.8, Rgba::opaque(236, 234, 226));
}

fn pod22_led_color(index: usize) -> Rgba {
    // Matches POD22.WBSps.ca/web/pod22/colors.ts (position = index as i32 - 8, highest = 48)
    let position = index as i32 - 8;
    if position == 48 {
        Rgba::opaque(220, 38, 38)   // peak overload deep red
    } else if position >= 40 {
        Rgba::opaque(239, 68, 68)   // DISTORTION RANGE (+15..+22)
    } else if position == 25 {
        Rgba::opaque(239, 68, 68)   // 0 VU red
    } else if position == 24 || position == 26 {
        Rgba::opaque(250, 204, 21)  // -1 / +1 yellow
    } else if position < 0 {
        Rgba::opaque(16, 185, 129)  // INFINITE SILENCE emerald
    } else if position <= 18 {
        Rgba::opaque(34, 197, 94)   // VU green (-42..-7)
    } else if position <= 23 {
        Rgba::opaque(245, 158, 11)  // Caution amber (-6..-2)
    } else if position <= 33 {
        Rgba::opaque(249, 115, 22)  // Peak orange (+2..+8)
    } else {
        Rgba::opaque(239, 68, 68)   // Peak red (+9..+14)
    }
}

fn pod22_segment_rectangle(index: usize, row: usize) -> (f32, f32, f32, f32) {
    let margin = 34.0;
    let usable_width = BRIDGE_WIDTH as f32 - margin * 2.0;
    let pitch = usable_width / 57.0;
    let left = margin + index as f32 * pitch + 2.0;
    let width = (pitch - 4.5).max(8.0);
    let top = if row == 0 { 223.0 } else { 262.0 };
    let height = 22.0;
    (left, top, width, height)
}

fn draw_pod22_static(canvas: &mut Canvas, theme: BridgeTheme, total_height: f32) {
    let bar_top = BRIDGE_HEIGHT_ONLY as f32;
    let bar_height = total_height - bar_top;
    let (background_top, background_bottom, label_ink) = match theme {
        BridgeTheme::WardBeckCom => (Rgba::opaque(16, 19, 24), Rgba::opaque(11, 13, 17), Rgba::opaque(160, 174, 192)),
        BridgeTheme::WardBeckCa => (Rgba::opaque(214, 210, 198), Rgba::opaque(198, 194, 182), Rgba::opaque(46, 48, 52)),
    };
    canvas.fill_vertical_gradient(0.0, bar_top, BRIDGE_WIDTH as f32, bar_height, background_top, background_bottom);
    canvas.draw_line(0.0, bar_top + 1.0, BRIDGE_WIDTH as f32, bar_top + 1.0, 1.5, Rgba::rgba(0, 0, 0, 100));

    // L / R channel markers on left
    canvas.draw_text_centered("L", 17.0, 234.0, 9.5, 1.6, label_ink, 0.0);
    canvas.draw_text_centered("R", 17.0, 273.0, 9.5, 1.6, label_ink, 0.0);

    // 57 unlit LED wells for L and R + scale numerals in the center gap
    for index in 0..57 {
        for row in 0..2 {
            let (left, top, width, height) = pod22_segment_rectangle(index, row);
            canvas.fill_rounded_rectangle(left, top, width, height, 2.5, Rgba::opaque(17, 19, 23));
            canvas.stroke_rounded_rectangle(left, top, width, height, 2.5, 0.9, Rgba::rgba(255, 255, 255, 18));
        }
        // Print key scale labels between rows so they stay crisp & readable
        let label = POD22_LABELS[index];
        let show = matches!(
            index,
            0 | 2 | 4 | 7 | 8 | 9 | 11 | 15 | 18 | 21 | 23 | 26 | 28 | 30 | 32 | 33 | 34 | 36 | 39 | 42 | 45 | 47 | 50 | 53 | 56
        );
        if show {
            let (left, _, width, _) = pod22_segment_rectangle(index, 0);
            let colour = if index == 33 || index == 56 || index >= 48 {
                Rgba::opaque(239, 68, 68)
            } else if index == 32 || index == 34 {
                if theme == BridgeTheme::WardBeckCa { Rgba::opaque(161, 98, 7) } else { Rgba::opaque(234, 179, 8) }
            } else if index < 8 {
                Rgba::opaque(16, 185, 129)
            } else {
                label_ink
            };
            canvas.draw_text_centered(label, left + width * 0.5, 253.5, 6.2, 1.0, colour, 0.0);
        }
    }

    // Bottom range legend lines & titles
    let ranges: [(usize, usize, &str, Rgba); 4] = [
        (0, 7, "INFINITE SILENCE", Rgba::opaque(16, 185, 129)),
        (8, 33, "VU RANGE", Rgba::opaque(34, 197, 94)),
        (34, 47, "PEAK RANGE", Rgba::opaque(249, 115, 22)),
        (48, 56, "DISTORTION", Rgba::opaque(239, 68, 68)),
    ];
    for (first, last, title, colour) in ranges {
        let (first_left, _, _, _) = pod22_segment_rectangle(first, 1);
        let (last_left, _, last_width, _) = pod22_segment_rectangle(last, 1);
        let right = last_left + last_width;
        let mid = (first_left + right) * 0.5;
        let half_text = title.len() as f32 * 2.5 + 8.0;
        if mid - half_text > first_left + 4.0 {
            canvas.draw_line(first_left, 291.5, mid - half_text, 291.5, 1.3, colour);
            canvas.draw_line(mid + half_text, 291.5, right, 291.5, 1.3, colour);
        }
        canvas.draw_text_centered(title, mid, 291.5, 6.5, 1.0, colour, 0.0);
    }
}

fn draw_pod22_live(canvas: &mut Canvas, bar_left: i32, bar_right: i32, peak_left: i32, peak_right: i32) {
    for (row, (bar, peak)) in [(bar_left, peak_left), (bar_right, peak_right)].into_iter().enumerate() {
        for index in 0..57 {
            let segment = index as i32;
            let is_bar = segment <= bar;
            let is_peak = peak >= 0 && segment == peak && segment > bar;
            if !is_bar && !is_peak {
                continue;
            }
            let (left, top, width, height) = pod22_segment_rectangle(index, row);
            let colour = pod22_led_color(index);
            let glow = Rgba::rgba(colour.0, colour.1, colour.2, if is_peak { 110 } else { 70 });
            canvas.fill_rounded_rectangle(left - 1.2, top - 1.2, width + 2.4, height + 2.4, 3.0, glow);
            canvas.fill_rounded_rectangle(left + 0.6, top + 0.6, width - 1.2, height - 1.2, 2.0, colour);
            // Subtle glossy top highlight inside lit LED
            canvas.fill_rounded_rectangle(left + 2.0, top + 2.0, width - 4.0, 4.0, 1.0, Rgba::rgba(255, 255, 255, 75));
        }
    }
}

/// Clean geometric vector stroke font (coordinates in normalized [0..1] × [0..1] glyph box).
fn glyph_strokes(character: char) -> &'static [(f32, f32, f32, f32)] {
    match character.to_ascii_uppercase() {
        '0' => &[(0.15,0.0,0.85,0.0),(0.85,0.0,1.0,0.2),(1.0,0.2,1.0,0.8),(1.0,0.8,0.85,1.0),(0.85,1.0,0.15,1.0),(0.15,1.0,0.0,0.8),(0.0,0.8,0.0,0.2),(0.0,0.2,0.15,0.0)],
        '1' => &[(0.25,0.2,0.55,0.0),(0.55,0.0,0.55,1.0),(0.2,1.0,0.9,1.0)],
        '2' => &[(0.05,0.2,0.25,0.0),(0.25,0.0,0.8,0.0),(0.8,0.0,1.0,0.2),(1.0,0.2,1.0,0.38),(1.0,0.38,0.0,1.0),(0.0,1.0,1.0,1.0)],
        '3' => &[(0.05,0.12,0.25,0.0),(0.25,0.0,0.8,0.0),(0.8,0.0,1.0,0.2),(1.0,0.2,1.0,0.38),(1.0,0.38,0.78,0.48),(0.4,0.48,0.78,0.48),(0.78,0.48,1.0,0.62),(1.0,0.62,1.0,0.82),(1.0,0.82,0.8,1.0),(0.8,1.0,0.25,1.0),(0.25,1.0,0.05,0.88)],
        '4' => &[(0.78,1.0,0.78,0.0),(0.78,0.0,0.0,0.68),(0.0,0.68,1.0,0.68)],
        '5' => &[(0.95,0.0,0.1,0.0),(0.1,0.0,0.05,0.45),(0.05,0.45,0.78,0.45),(0.78,0.45,1.0,0.6),(1.0,0.6,1.0,0.82),(1.0,0.82,0.78,1.0),(0.78,1.0,0.2,1.0),(0.2,1.0,0.0,0.86)],
        '6' => &[(0.88,0.08,0.7,0.0),(0.7,0.0,0.25,0.0),(0.25,0.0,0.0,0.25),(0.0,0.25,0.0,0.8),(0.0,0.8,0.2,1.0),(0.2,1.0,0.8,1.0),(0.8,1.0,1.0,0.8),(1.0,0.8,1.0,0.6),(1.0,0.6,0.8,0.45),(0.8,0.45,0.0,0.45)],
        '7' => &[(0.0,0.0,1.0,0.0),(1.0,0.0,0.35,1.0)],
        '8' => &[(0.2,0.0,0.8,0.0),(0.8,0.0,0.95,0.18),(0.95,0.18,0.95,0.34),(0.95,0.34,0.8,0.48),(0.8,0.48,0.2,0.48),(0.2,0.48,0.05,0.34),(0.05,0.34,0.05,0.18),(0.05,0.18,0.2,0.0),(0.2,0.48,0.0,0.64),(0.0,0.64,0.0,0.82),(0.0,0.82,0.2,1.0),(0.2,1.0,0.8,1.0),(0.8,1.0,1.0,0.82),(1.0,0.82,1.0,0.64),(1.0,0.64,0.8,0.48)],
        '9' => &[(0.12,0.92,0.3,1.0),(0.3,1.0,0.75,1.0),(0.75,1.0,1.0,0.75),(1.0,0.75,1.0,0.2),(1.0,0.2,0.8,0.0),(0.8,0.0,0.2,0.0),(0.2,0.0,0.0,0.2),(0.0,0.2,0.0,0.4),(0.0,0.4,0.2,0.55),(0.2,0.55,1.0,0.55)],
        '-' => &[(0.1,0.5,0.9,0.5)],
        '+' => &[(0.1,0.5,0.9,0.5),(0.5,0.15,0.5,0.85)],
        'A' => &[(0.0,1.0,0.5,0.0),(0.5,0.0,1.0,1.0),(0.2,0.66,0.8,0.66)],
        'B' => &[(0.0,0.0,0.0,1.0),(0.0,0.0,0.72,0.0),(0.72,0.0,0.92,0.15),(0.92,0.15,0.92,0.35),(0.92,0.35,0.72,0.48),(0.0,0.48,0.75,0.48),(0.75,0.48,1.0,0.62),(1.0,0.62,1.0,0.85),(1.0,0.85,0.75,1.0),(0.75,1.0,0.0,1.0)],
        'C' => &[(1.0,0.2,0.8,0.0),(0.8,0.0,0.2,0.0),(0.2,0.0,0.0,0.2),(0.0,0.2,0.0,0.8),(0.0,0.8,0.2,1.0),(0.2,1.0,0.8,1.0),(0.8,1.0,1.0,0.8)],
        'D' => &[(0.0,0.0,0.0,1.0),(0.0,0.0,0.65,0.0),(0.65,0.0,1.0,0.25),(1.0,0.25,1.0,0.75),(1.0,0.75,0.65,1.0),(0.65,1.0,0.0,1.0)],
        'E' => &[(1.0,0.0,0.0,0.0),(0.0,0.0,0.0,1.0),(0.0,1.0,1.0,1.0),(0.0,0.5,0.8,0.5)],
        'F' => &[(1.0,0.0,0.0,0.0),(0.0,0.0,0.0,1.0),(0.0,0.5,0.8,0.5)],
        'G' => &[(1.0,0.2,0.8,0.0),(0.8,0.0,0.2,0.0),(0.2,0.0,0.0,0.2),(0.0,0.2,0.0,0.8),(0.0,0.8,0.2,1.0),(0.2,1.0,0.8,1.0),(0.8,1.0,1.0,0.8),(1.0,0.8,1.0,0.52),(1.0,0.52,0.55,0.52)],
        'H' => &[(0.0,0.0,0.0,1.0),(1.0,0.0,1.0,1.0),(0.0,0.5,1.0,0.5)],
        'I' => &[(0.2,0.0,0.8,0.0),(0.5,0.0,0.5,1.0),(0.2,1.0,0.8,1.0)],
        'K' => &[(0.0,0.0,0.0,1.0),(1.0,0.0,0.0,0.55),(0.25,0.42,1.0,1.0)],
        'L' => &[(0.0,0.0,0.0,1.0),(0.0,1.0,0.95,1.0)],
        'M' => &[(0.0,1.0,0.0,0.0),(0.0,0.0,0.5,0.55),(0.5,0.55,1.0,0.0),(1.0,0.0,1.0,1.0)],
        'N' => &[(0.0,1.0,0.0,0.0),(0.0,0.0,1.0,1.0),(1.0,1.0,1.0,0.0)],
        'O' => &[(0.2,0.0,0.8,0.0),(0.8,0.0,1.0,0.2),(1.0,0.2,1.0,0.8),(1.0,0.8,0.8,1.0),(0.8,1.0,0.2,1.0),(0.2,1.0,0.0,0.8),(0.0,0.8,0.0,0.2),(0.0,0.2,0.2,0.0)],
        'P' => &[(0.0,1.0,0.0,0.0),(0.0,0.0,0.75,0.0),(0.75,0.0,1.0,0.18),(1.0,0.18,1.0,0.4),(1.0,0.4,0.75,0.55),(0.75,0.55,0.0,0.55)],
        'R' => &[(0.0,1.0,0.0,0.0),(0.0,0.0,0.75,0.0),(0.75,0.0,1.0,0.18),(1.0,0.18,1.0,0.38),(1.0,0.38,0.75,0.52),(0.75,0.52,0.0,0.52),(0.55,0.52,1.0,1.0)],
        'S' => &[(0.95,0.15,0.75,0.0),(0.75,0.0,0.25,0.0),(0.25,0.0,0.05,0.18),(0.05,0.18,0.05,0.36),(0.05,0.36,0.25,0.48),(0.25,0.48,0.75,0.52),(0.75,0.52,0.95,0.66),(0.95,0.66,0.95,0.84),(0.95,0.84,0.75,1.0),(0.75,1.0,0.25,1.0),(0.25,1.0,0.05,0.85)],
        'T' => &[(0.0,0.0,1.0,0.0),(0.5,0.0,0.5,1.0)],
        'U' => &[(0.0,0.0,0.0,0.78),(0.0,0.78,0.22,1.0),(0.22,1.0,0.78,1.0),(0.78,1.0,1.0,0.78),(1.0,0.78,1.0,0.0)],
        'V' => &[(0.0,0.0,0.5,1.0),(0.5,1.0,1.0,0.0)],
        'W' => &[(0.0,0.0,0.22,1.0),(0.22,1.0,0.5,0.4),(0.5,0.4,0.78,1.0),(0.78,1.0,1.0,0.0)],
        'X' => &[(0.0,0.0,1.0,1.0),(1.0,0.0,0.0,1.0)],
        'Y' => &[(0.0,0.0,0.5,0.52),(1.0,0.0,0.5,0.52),(0.5,0.52,0.5,1.0)],
        'Z' => &[(0.0,0.0,1.0,0.0),(1.0,0.0,0.0,1.0),(0.0,1.0,1.0,1.0)],
        _ => &[],
    }
}

/// Standard 5×7 dot-matrix glyphs for the Ward-Beck.com VFD readout.
fn dot_matrix_rows(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0E, 0x11, 0x10, 0x0E, 0x01, 0x11, 0x0E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x04, 0x04, 0x08, 0x10, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

// ───────────────────────────────────────── the WBS Score source

/// One game as the score board draws it (what the Tap says in GET /api/sports/outputs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreSnapshot {
    /// The sport's name ("HOCKEY"), or "" when no game exists yet.
    pub sport: String,
    /// The venue's name ("ARENA").
    pub venue: String,
    pub clock: String,
    pub home: i64,
    pub visitor: i64,
    pub period: i64,
    pub running: bool,
    /// The side that has the ball, puck or serve: 0 home, 1 visitor, -1 none.
    pub possession: i64,
    pub goal_light: bool,
    pub period_end_light: bool,
}

pub const SCORE_WIDTH: u32 = 1280;
pub const SCORE_HEIGHT: u32 = 360;

/// Draws `text` in lit dots (the 5×7 font) with its left edge at `left` and its top at `top`; gives its width.
fn draw_dot_text(canvas: &mut Canvas, text: &str, left: f32, top: f32, pitch: f32, on_colour: Rgba, off_colour: Rgba) -> f32 {
    let step = pitch * 6.4;
    for (position, character) in text.chars().enumerate() {
        let rows = dot_matrix_rows(character);
        let origin = left + position as f32 * step;
        for (row, mask) in rows.iter().enumerate() {
            for column in 0..5 {
                let (horizontal, vertical) = (origin + column as f32 * pitch, top + row as f32 * pitch);
                if mask & (1 << (4 - column)) != 0 {
                    canvas.fill_circle(horizontal, vertical, pitch * 0.42, Rgba::rgba(on_colour.0, on_colour.1, on_colour.2, 70));
                    canvas.fill_circle(horizontal, vertical, pitch * 0.34, on_colour);
                } else {
                    canvas.fill_circle(horizontal, vertical, pitch * 0.22, off_colour);
                }
            }
        }
    }
    text.chars().count() as f32 * step
}

/// The width of `text` drawn by [`draw_dot_text`] at `pitch`.
fn dot_text_width(text: &str, pitch: f32) -> f32 {
    text.chars().count() as f32 * pitch * 6.4 - pitch * 1.4
}

/// Draws the WBS Score board: HOME and VISITOR scores, the game clock, the period, possession and the two lights.
///
/// Why: user, 2026-12-21: "i dont see the WBS score ... the score should always be there": a source of OBS that is
/// listed whether or not a game exists, and draws the game the Tap tells it (rust/src/sports_outputs.rs).
pub struct ScoreRenderer {
    canvas: Canvas,
}

impl Default for ScoreRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ScoreRenderer {
    pub fn new() -> Self {
        Self { canvas: Canvas::new(SCORE_WIDTH, SCORE_HEIGHT) }
    }

    pub fn width(&self) -> u32 {
        SCORE_WIDTH
    }

    pub fn height(&self) -> u32 {
        SCORE_HEIGHT
    }

    /// Renders one BGRA8 frame of the board for `score` and returns it.
    pub fn render_frame(&mut self, score: &ScoreSnapshot) -> &[u8] {
        let canvas = &mut self.canvas;
        canvas.pixels.fill(0);
        canvas.reset_clip();
        let (width, height) = (SCORE_WIDTH as f32, SCORE_HEIGHT as f32);
        canvas.fill_rounded_rectangle(0.0, 0.0, width, height, 22.0, Rgba::opaque(10, 12, 16));
        canvas.stroke_rounded_rectangle(3.0, 3.0, width - 6.0, height - 6.0, 20.0, 3.0, Rgba::opaque(52, 60, 72));
        let idle = score.sport.is_empty();
        let off = Rgba::opaque(36, 20, 14);
        let amber = Rgba::opaque(255, 150, 40);
        let red = Rgba::opaque(255, 56, 40);
        let green = Rgba::opaque(60, 230, 120);
        let ink = Rgba::opaque(190, 200, 214);
        // the sport and the venue, over the middle
        let title = if idle { "WBS SCORE".to_string() } else { format!("{} {}", score.sport, score.venue) };
        let title: String = title.to_uppercase().chars().filter(|character| character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '.' | '/' | '&')).take(30).collect();
        let title_pitch = 4.4;
        let title_width = dot_text_width(&title, title_pitch);
        draw_dot_text(canvas, &title, (width - title_width) / 2.0, 22.0, title_pitch, ink, Rgba::opaque(20, 24, 30));
        // the scores
        let score_pitch = 12.0;
        for (side, value, label) in [(0usize, score.home, "HOME"), (1usize, score.visitor, "VISITOR")] {
            let text = if idle { "--".to_string() } else { format!("{:>3}", value.clamp(0, 999)) };
            let text_width = dot_text_width(&text, score_pitch);
            let centre = if side == 0 { 230.0 } else { width - 230.0 };
            draw_dot_text(canvas, &text, centre - text_width / 2.0, 120.0, score_pitch, if idle { Rgba::opaque(70, 40, 24) } else { red }, off);
            canvas.draw_text_centered(label, centre, 80.0, 24.0, 2.4, ink, 0.0);
            // the possession lamp under the score
            let lit = score.possession == side as i64;
            canvas.fill_circle(centre, 250.0, 10.0, if lit { amber } else { Rgba::opaque(40, 30, 20) });
        }
        // the game clock
        let clock = if idle { "--:--".to_string() } else { score.clock.clone() };
        let clock_pitch = 9.0;
        let clock_width = dot_text_width(&clock, clock_pitch);
        draw_dot_text(canvas, &clock, (width - clock_width) / 2.0, 116.0, clock_pitch, if score.running { amber } else { Rgba::opaque(200, 120, 40) }, off);
        // the period
        let period_text = if idle { "PERIOD -".to_string() } else { format!("PERIOD {}", score.period) };
        let period_width = dot_text_width(&period_text, 5.0);
        draw_dot_text(canvas, &period_text, (width - period_width) / 2.0, 228.0, 5.0, ink, Rgba::opaque(20, 24, 30));
        // the lights: GOAL red, END OF PERIOD green
        let (goal_horizontal, end_horizontal, lamp_vertical) = (width / 2.0 - 110.0, width / 2.0 + 110.0, 305.0);
        canvas.fill_circle(goal_horizontal, lamp_vertical, 16.0, if score.goal_light { red } else { Rgba::opaque(48, 16, 14) });
        canvas.fill_circle(end_horizontal, lamp_vertical, 16.0, if score.period_end_light { green } else { Rgba::opaque(14, 44, 26) });
        canvas.draw_text_centered("GOAL", goal_horizontal + 66.0, lamp_vertical, 16.0, 1.6, ink, 0.0);
        canvas.draw_text_centered("END", end_horizontal + 54.0, lamp_vertical, 16.0, 1.6, ink, 0.0);
        &self.canvas.pixels
    }
}

#[cfg(test)]
mod score_tests {
    use super::*;

    #[test]
    fn the_board_draws_with_no_game_and_with_a_game() {
        let mut renderer = ScoreRenderer::new();
        let idle: Vec<u8> = renderer.render_frame(&ScoreSnapshot::default()).to_vec();
        assert_eq!(idle.len(), (SCORE_WIDTH * SCORE_HEIGHT * 4) as usize);
        assert!(idle.chunks(4).any(|pixel| pixel[2] > 150), "something is lit even with no game");
        let live = renderer.render_frame(&ScoreSnapshot { sport: "HOCKEY".into(), venue: "ARENA".into(), clock: "12:34".into(), home: 3, visitor: 2, period: 2, running: true, possession: 0, goal_light: true, period_end_light: false }).to_vec();
        assert_ne!(idle, live);
    }
}
