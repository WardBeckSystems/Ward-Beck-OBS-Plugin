// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Software renderer for the Ward-Beck Systems XTM-4 Meter Bridge (BGRA8, 1600×300 / 1600×215).
//!
//! Pre-renders the static meter bridge faceplate (bezel, amber M405 VU faces, black M433/M434 PPM faces,
//! center console, and unlit POD-22 bargraph wells) once, then composites only the live needles, phase LEDs,
//! VFD dot-matrix readout, DR knob pointer, and lit POD-22 LED segments at 60 fps with zero per-frame allocations.

use std::f32::consts::PI;

use crate::meters::{vu_angle_deg, vu_frac, wbs_ppm_dial_angle_deg, MeterSnapshot, POD22_LABELS};

pub const BRIDGE_WIDTH: u32 = 1600;
pub const BRIDGE_HEIGHT_ONLY: u32 = 215;
pub const BRIDGE_HEIGHT_WITH_BAR: u32 = 300;

// Exact half-scale of XTM.WBSps.ca/src/views/xtm/layout/wbs-layout.ts (3200 x 430 -> 1600 x 215)
const MX: [f32; 4] = [186.5, 501.0, 1099.0, 1413.5];
const MYC: f32 = 105.0;
const MW: f32 = 290.0;
const MH: f32 = 145.0;
const PY: f32 = 205.0;
const R: f32 = 132.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeTheme {
    /// Ward-Beck.com modern dark chassis, signature green center plate, 8 phase LEDs, and cyan VFD display.
    WardBeckCom,
    /// Ward-Beck.ca vintage warm stone chassis, DR vernier knob, amber AC pilot lamp, and 4-gang wink switches.
    WardBeckCa,
}

impl BridgeTheme {
    pub fn parse(s: &str) -> Self {
        match s {
            "wbs_ca" | "vintage" | "ca" => Self::WardBeckCa,
            _ => Self::WardBeckCom,
        }
    }
}

#[derive(Clone, Copy)]
struct Rgba(u8, u8, u8, u8);

impl Rgba {
    const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(r, g, b, 255)
    }
    const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(r, g, b, a)
    }
}

#[derive(Clone, Copy)]
struct ClipRect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

/// BGRA8 framebuffer with fast antialiased 2D vector drawing primitives.
struct Canvas {
    w: u32,
    h: u32,
    /// BGRA byte order (matches `VIDEO_FORMAT_BGRA`).
    buf: Vec<u8>,
    clip: ClipRect,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            buf: vec![0u8; (w * h * 4) as usize],
            clip: ClipRect { x0: 0, y0: 0, x1: w as i32, y1: h as i32 },
        }
    }

    fn set_clip(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.clip = ClipRect {
            x0: (x0.floor() as i32).max(0),
            y0: (y0.floor() as i32).max(0),
            x1: (x1.ceil() as i32).min(self.w as i32),
            y1: (y1.ceil() as i32).min(self.h as i32),
        };
    }

    fn reset_clip(&mut self) {
        self.clip = ClipRect { x0: 0, y0: 0, x1: self.w as i32, y1: self.h as i32 };
    }

    #[inline(always)]
    fn blend_px(&mut self, x: i32, y: i32, color: Rgba, cov: f32) {
        if x < self.clip.x0 || x >= self.clip.x1 || y < self.clip.y0 || y >= self.clip.y1 {
            return;
        }
        let a = (color.3 as f32 * cov.clamp(0.0, 1.0)) / 255.0;
        if a <= 0.001 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        if a >= 0.999 {
            self.buf[idx] = color.2;
            self.buf[idx + 1] = color.1;
            self.buf[idx + 2] = color.0;
            self.buf[idx + 3] = 255;
        } else {
            let inv = 1.0 - a;
            self.buf[idx] = (color.2 as f32 * a + self.buf[idx] as f32 * inv + 0.5) as u8;
            self.buf[idx + 1] = (color.1 as f32 * a + self.buf[idx + 1] as f32 * inv + 0.5) as u8;
            self.buf[idx + 2] = (color.0 as f32 * a + self.buf[idx + 2] as f32 * inv + 0.5) as u8;
            let da = self.buf[idx + 3] as f32 / 255.0;
            let oa = (a + da * inv).min(1.0);
            self.buf[idx + 3] = (oa * 255.0 + 0.5) as u8;
        }
    }

    fn fill_vgrad(&mut self, x: f32, y: f32, w: f32, h: f32, top: Rgba, bot: Rgba) {
        let x0 = (x.floor() as i32).max(self.clip.x0);
        let y0 = (y.floor() as i32).max(self.clip.y0);
        let x1 = ((x + w).ceil() as i32).min(self.clip.x1);
        let y1 = ((y + h).ceil() as i32).min(self.clip.y1);
        let inv_h = 1.0 / h.max(1.0);
        for py in y0..y1 {
            let t = ((py as f32 + 0.5 - y) * inv_h).clamp(0.0, 1.0);
            let c = lerp_rgba(top, bot, t);
            for px in x0..x1 {
                self.blend_px(px, py, c, 1.0);
            }
        }
    }

    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, color: Rgba) {
        let r = rad.min(w * 0.5).min(h * 0.5);
        let x0 = ((x - 1.0).floor() as i32).max(self.clip.x0);
        let y0 = ((y - 1.0).floor() as i32).max(self.clip.y0);
        let x1 = ((x + w + 1.0).ceil() as i32).min(self.clip.x1);
        let y1 = ((y + h + 1.0).ceil() as i32).min(self.clip.y1);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let bx = w * 0.5 - r;
        let by = h * 0.5 - r;
        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - by;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - bx;
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    fn stroke_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, thickness: f32, color: Rgba) {
        let r = rad.min(w * 0.5).min(h * 0.5);
        let half = thickness * 0.5;
        let pad = half + 1.5;
        let x0 = ((x - pad).floor() as i32).max(self.clip.x0);
        let y0 = ((y - pad).floor() as i32).max(self.clip.y0);
        let x1 = ((x + w + pad).ceil() as i32).min(self.clip.x1);
        let y1 = ((y + h + pad).ceil() as i32).min(self.clip.y1);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let bx = w * 0.5 - r;
        let by = h * 0.5 - r;
        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - by;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - bx;
                let sdf = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                let dist = sdf.abs() - half;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, rad: f32, color: Rgba) {
        let x0 = ((cx - rad - 1.5).floor() as i32).max(self.clip.x0);
        let y0 = ((cy - rad - 1.5).floor() as i32).max(self.clip.y0);
        let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.clip.x1);
        let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.clip.y1);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let dist = dx.hypot(dy) - rad;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, rad: f32, thickness: f32, color: Rgba) {
        let half = thickness * 0.5;
        let pad = rad + half + 1.5;
        let x0 = ((cx - pad).floor() as i32).max(self.clip.x0);
        let y0 = ((cy - pad).floor() as i32).max(self.clip.y0);
        let x1 = ((cx + pad).ceil() as i32).min(self.clip.x1);
        let y1 = ((cy + pad).ceil() as i32).min(self.clip.y1);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let dist = (dx.hypot(dy) - rad).abs() - half;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    fn fill_radial_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        gcx: f32,
        gcy: f32,
        gr: f32,
        stops: &[(f32, Rgba)],
    ) {
        let r = rad.min(w * 0.5).min(h * 0.5);
        let x0 = ((x - 1.0).floor() as i32).max(self.clip.x0);
        let y0 = ((y - 1.0).floor() as i32).max(self.clip.y0);
        let x1 = ((x + w + 1.0).ceil() as i32).min(self.clip.x1);
        let y1 = ((y + h + 1.0).ceil() as i32).min(self.clip.y1);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let bx = w * 0.5 - r;
        let by = h * 0.5 - r;
        let inv_gr = 1.0 / gr.max(1.0);
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let dy = (fy - cy).abs() - by;
            let gdy = fy - gcy;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let dx = (fx - cx).abs() - bx;
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                if dist < 0.75 {
                    let t = ((fx - gcx).hypot(gdy) * inv_gr).clamp(0.0, 1.0);
                    let c = sample_stops(stops, t);
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    fn fill_radial_circle(&mut self, cx: f32, cy: f32, rad: f32, gcx: f32, gcy: f32, gr: f32, stops: &[(f32, Rgba)]) {
        let x0 = ((cx - rad - 1.5).floor() as i32).max(self.clip.x0);
        let y0 = ((cy - rad - 1.5).floor() as i32).max(self.clip.y0);
        let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.clip.x1);
        let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.clip.y1);
        let inv_gr = 1.0 / gr.max(1.0);
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let dy = fy - cy;
            let gdy = fy - gcy;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let dx = fx - cx;
                let dist = dx.hypot(dy) - rad;
                if dist < 0.75 {
                    let t = ((fx - gcx).hypot(gdy) * inv_gr).clamp(0.0, 1.0);
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, sample_stops(stops, t), cov);
                }
            }
        }
    }

    /// Antialiased line segment with rounded caps.
    fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgba) {
        let half = width * 0.5;
        let pad = half + 1.5;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;
        let bx0 = min_x.max(self.clip.x0);
        let bx1 = max_x.min(self.clip.x1);
        let by0 = min_y.max(self.clip.y0);
        let by1 = max_y.min(self.clip.y1);
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for py in by0..by1 {
            let fy = py as f32 + 0.5 - y0;
            for px in bx0..bx1 {
                let fx = px as f32 + 0.5 - x0;
                let t = if len2 > 1e-6 { ((fx * vx + fy * vy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let dist = (fx - t * vx).hypot(fy - t * vy) - half;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    /// Antialiased tapered capsule (used for the authentic M405 teardrop/tapered VU needle).
    fn draw_tapered_line(&mut self, x0: f32, y0: f32, r0: f32, x1: f32, y1: f32, r1: f32, color: Rgba) {
        let pad = r0.max(r1) + 1.5;
        let bx0 = ((x0.min(x1) - pad).floor() as i32).max(self.clip.x0);
        let bx1 = ((x0.max(x1) + pad).ceil() as i32).min(self.clip.x1);
        let by0 = ((y0.min(y1) - pad).floor() as i32).max(self.clip.y0);
        let by1 = ((y0.max(y1) + pad).ceil() as i32).min(self.clip.y1);
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for py in by0..by1 {
            let fy = py as f32 + 0.5 - y0;
            for px in bx0..bx1 {
                let fx = px as f32 + 0.5 - x0;
                let t = if len2 > 1e-6 { ((fx * vx + fy * vy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let rad = r0 + (r1 - r0) * t;
                let dist = (fx - t * vx).hypot(fy - t * vy) - rad;
                if dist < 0.75 {
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, color, cov);
                }
            }
        }
    }

    /// Antialiased circular arc from `a0_deg` to `a1_deg` (degrees from vertical: 0° = straight up, -45° = left, +45° = right).
    fn draw_arc(&mut self, cx: f32, cy: f32, radius: f32, a0_deg: f32, a1_deg: f32, width: f32, color: Rgba) {
        let steps = (((a1_deg - a0_deg).abs() * 1.4).ceil() as usize).max(8);
        let mut prev = polar(cx, cy, a0_deg, radius);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let cur = polar(cx, cy, a0_deg + (a1_deg - a0_deg) * t, radius);
            self.draw_line(prev.0, prev.1, cur.0, cur.1, width, color);
            prev = cur;
        }
    }

    /// Draws clean vector text centered at `(cx, cy)` with optional rotation in degrees.
    fn draw_text_centered(&mut self, text: &str, cx: f32, cy: f32, height: f32, stroke: f32, color: Rgba, rot_deg: f32) {
        let char_w = height * 0.58;
        let gap = height * 0.16;
        let count = text.chars().count();
        if count == 0 {
            return;
        }
        let total_w = count as f32 * char_w + (count.saturating_sub(1) as f32) * gap;
        let rad = rot_deg * PI / 180.0;
        let (sin_a, cos_a) = rad.sin_cos();

        let xform = |lx: f32, ly: f32| -> (f32, f32) {
            (cx + lx * cos_a - ly * sin_a, cy + lx * sin_a + ly * cos_a)
        };

        let mut cursor_x = -total_w * 0.5;
        let top_y = -height * 0.5;
        for ch in text.chars() {
            for &(ax, ay, bx, by) in glyph_strokes(ch) {
                let p0 = xform(cursor_x + ax * char_w, top_y + ay * height);
                let p1 = xform(cursor_x + bx * char_w, top_y + by * height);
                self.draw_line(p0.0, p0.1, p1.0, p1.1, stroke, color);
            }
            cursor_x += char_w + gap;
        }
    }
}

fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba(
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t + 0.5) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t + 0.5) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t + 0.5) as u8,
        (a.3 as f32 + (b.3 as f32 - a.3 as f32) * t + 0.5) as u8,
    )
}

fn sample_stops(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    if stops.is_empty() {
        return Rgba::rgb(0, 0, 0);
    }
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-5);
            return lerp_rgba(w[0].1, w[1].1, (t - w[0].0) / span);
        }
    }
    stops[stops.len() - 1].1
}

/// Converts polar angle (degrees from vertical: 0° = straight up, negative = left, positive = right) to canvas (x, y).
#[inline]
fn polar(cx: f32, cy: f32, angle_deg: f32, radius: f32) -> (f32, f32) {
    let rad = angle_deg * PI / 180.0;
    (cx + radius * rad.sin(), cy - radius * rad.cos())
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
        let meter = |index: usize| (MX[index] as u32 - METER_HALF_WIDTH, 0, METER_HALF_WIDTH * 2, meters_height);
        let centre_left = MX[1] as u32 + METER_HALF_WIDTH;
        let centre_right = MX[2] as u32 - METER_HALF_WIDTH;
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
    static_bg: Vec<u8>,
    frame: Canvas,
}

impl BridgeRenderer {
    pub fn new(theme: BridgeTheme, show_bargraph: bool) -> Self {
        let width = BRIDGE_WIDTH;
        let height = if show_bargraph { BRIDGE_HEIGHT_WITH_BAR } else { BRIDGE_HEIGHT_ONLY };
        let mut bg = Canvas::new(width, height);
        paint_static_faceplate(&mut bg, theme, show_bargraph);
        let static_bg = bg.buf.clone();
        Self { theme, show_bargraph, width, height, static_bg, frame: bg }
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
    pub fn render_frame(&mut self, snap: &MeterSnapshot, stream_label: &str) -> &[u8] {
        self.frame.buf.copy_from_slice(&self.static_bg);
        self.frame.reset_clip();

        // 1. Draw the 4 moving analog needles (L VU, L PPM, R VU, R PPM), clipped to each open meter aperture.
        draw_vu_needle(&mut self.frame, MX[0], snap.vu_angle_l);
        draw_ppm_needle(&mut self.frame, MX[1], snap.ppm_angle_l);
        draw_vu_needle(&mut self.frame, MX[2], snap.vu_angle_r);
        draw_ppm_needle(&mut self.frame, MX[3], snap.ppm_angle_r);

        // 2. Center console live indicators.
        match self.theme {
            BridgeTheme::WardBeckCom => {
                draw_phase_leds(&mut self.frame, snap.correlation, snap.signal_present);
                draw_vfd_text(&mut self.frame, stream_label);
            }
            BridgeTheme::WardBeckCa => {
                // DR knob pointer reflects live crest / DR dB (-10 .. +30 mapped at 3.6 deg/dB).
                let dr_deg = (snap.dr_db * 3.6).clamp(-108.0, 108.0);
                draw_vintage_dr_pointer(&mut self.frame, 800.0, 88.0, dr_deg);
            }
        }

        // 3. Bottom POD-22 57-segment stereo LED bargraph.
        if self.show_bargraph {
            draw_pod22_live(&mut self.frame, snap.pod22_bar_l, snap.pod22_bar_r, snap.pod22_peak_l, snap.pod22_peak_r);
        }

        &self.frame.buf
    }
}

fn paint_static_faceplate(c: &mut Canvas, theme: BridgeTheme, show_bargraph: bool) {
    let h = c.h as f32;
    let w = c.w as f32;

    // 1. Main chassis background
    match theme {
        BridgeTheme::WardBeckCom => {
            c.fill_vgrad(0.0, 0.0, w, BRIDGE_HEIGHT_ONLY as f32, Rgba::rgb(34, 38, 46), Rgba::rgb(20, 23, 29));
            c.draw_line(0.0, 1.0, w, 1.0, 2.0, Rgba::rgba(255, 255, 255, 24));
            c.draw_line(0.0, BRIDGE_HEIGHT_ONLY as f32 - 1.5, w, BRIDGE_HEIGHT_ONLY as f32 - 1.5, 2.0, Rgba::rgb(8, 10, 13));
        }
        BridgeTheme::WardBeckCa => {
            c.fill_vgrad(0.0, 0.0, w, BRIDGE_HEIGHT_ONLY as f32, Rgba::rgb(220, 217, 206), Rgba::rgb(197, 193, 181));
            c.draw_line(0.0, 1.0, w, 1.0, 2.0, Rgba::rgba(255, 255, 255, 90));
            c.draw_line(0.0, BRIDGE_HEIGHT_ONLY as f32 - 1.5, w, BRIDGE_HEIGHT_ONLY as f32 - 1.5, 2.5, Rgba::rgb(112, 108, 98));
        }
    }

    // 2. Four recessed meter housings (L VU, L PPM, R VU, R PPM)
    for (idx, &cx) in MX.iter().enumerate() {
        let is_ppm = idx == 1 || idx == 3;
        draw_meter_housing(c, cx, is_ppm, theme);
    }

    // 3. Center console static faceplate
    match theme {
        BridgeTheme::WardBeckCom => draw_modern_center_static(c),
        BridgeTheme::WardBeckCa => draw_vintage_center_static(c),
    }

    // 4. Bottom POD-22 bargraph tray & static labels
    if show_bargraph {
        draw_pod22_static(c, theme, h);
    }
}

fn draw_meter_housing(c: &mut Canvas, cx: f32, is_ppm: bool, theme: BridgeTheme) {
    let win_x = cx - MW * 0.5;
    let win_y = MYC - MH * 0.5;

    // Outer molded black meter case (top bezel + lower black chin with zero-adjust screw)
    let case_x = win_x - 8.0;
    let case_y = win_y - 16.0;
    let case_w = MW + 16.0;
    let case_h = MH + 52.0;

    c.fill_rounded_rect(case_x + 2.0, case_y + 3.0, case_w, case_h, 7.0, Rgba::rgba(0, 0, 0, 120));
    c.fill_rounded_rect(case_x, case_y, case_w, case_h, 6.0, Rgba::rgb(18, 20, 24));
    c.stroke_rounded_rect(case_x, case_y, case_w, case_h, 6.0, 1.5, Rgba::rgb(46, 50, 58));

    // Recessed window lip
    c.fill_rounded_rect(win_x - 3.0, win_y - 3.0, MW + 6.0, MH + 6.0, 5.0, Rgba::rgb(8, 9, 12));

    // Dial face fill (amber radial lamp for VU, European black radial for PPM)
    if is_ppm {
        let stops = [
            (0.00, Rgba::rgb(40, 46, 56)),
            (0.35, Rgba::rgb(24, 28, 34)),
            (0.75, Rgba::rgb(14, 16, 20)),
            (1.00, Rgba::rgb(5, 6, 8)),
        ];
        c.fill_radial_rounded_rect(win_x, win_y, MW, MH, 4.0, cx, win_y + MH * 0.38, MW * 0.65, &stops);
    } else if theme == BridgeTheme::WardBeckCa {
        let stops = [
            (0.00, Rgba::rgb(255, 234, 160)),
            (0.35, Rgba::rgb(254, 216, 118)),
            (0.68, Rgba::rgb(245, 173, 43)),
            (0.90, Rgba::rgb(226, 140, 18)),
            (1.00, Rgba::rgb(204, 116, 8)),
        ];
        c.fill_radial_rounded_rect(win_x, win_y, MW, MH, 4.0, cx, win_y + MH * 0.65, MW * 0.68, &stops);
    } else {
        let stops = [
            (0.00, Rgba::rgb(255, 246, 204)),
            (0.18, Rgba::rgb(255, 223, 122)),
            (0.42, Rgba::rgb(251, 176, 36)),
            (0.68, Rgba::rgb(234, 122, 8)),
            (0.90, Rgba::rgb(184, 81, 4)),
            (1.00, Rgba::rgb(105, 40, 2)),
        ];
        c.fill_radial_rounded_rect(win_x, win_y, MW, MH, 4.0, cx, win_y + MH * 0.38, MW * 0.62, &stops);
    }

    // Subtle top interior bezel shadow inside the meter window
    c.set_clip(win_x, win_y, win_x + MW, win_y + MH);
    c.fill_vgrad(win_x, win_y, MW, 10.0, Rgba::rgba(0, 0, 0, 110), Rgba::rgba(0, 0, 0, 0));

    // Scale markings
    if is_ppm {
        draw_wbs_ppm_scale(c, cx);
    } else {
        draw_wbs_m405_vu_scale(c, cx, win_x, win_y);
    }

    // Subtle glass rim stroke
    c.reset_clip();
    c.stroke_rounded_rect(win_x, win_y, MW, MH, 4.0, 1.5, Rgba::rgba(0, 0, 0, 170));

    // Chin bevel line + recessed slotted zero-adjust screw
    let chin_y = win_y + MH + 7.0;
    c.draw_line(case_x + 4.0, chin_y, case_x + case_w - 4.0, chin_y, 1.0, Rgba::rgba(255, 255, 255, 16));
    let screw_y = win_y + MH + 20.0;
    c.fill_circle(cx, screw_y, 6.5, Rgba::rgb(10, 12, 15));
    c.stroke_circle(cx, screw_y, 6.0, 1.0, Rgba::rgb(52, 56, 64));
    c.fill_circle(cx, screw_y, 4.2, Rgba::rgb(26, 29, 34));
    c.draw_line(cx - 2.8, screw_y + 2.2, cx + 2.8, screw_y - 2.2, 1.3, Rgba::rgb(8, 9, 11));
}

fn draw_wbs_m405_vu_scale(c: &mut Canvas, cx: f32, win_x: f32, win_y: f32) {
    let ink = Rgba::rgb(20, 16, 8);
    let vu_red = Rgba::rgb(200, 26, 26);

    // 1. Black arc (-20 .. 0 VU)
    c.draw_arc(cx, PY, R, vu_angle_deg(vu_frac(-20.0)), vu_angle_deg(vu_frac(0.0)), 2.0, ink);
    // 2. Red overload bar (0 .. +3 VU)
    c.draw_arc(cx, PY, R + 1.5, vu_angle_deg(vu_frac(0.0)), vu_angle_deg(vu_frac(3.0)), 5.0, vu_red);

    // 3. Intermediate ticks
    let minors: [f64; 10] = [-15.0, -8.5, -6.0, -4.0, -2.5, -1.5, -0.5, 0.5, 1.5, 2.5];
    for v in minors {
        let ang = vu_angle_deg(vu_frac(v));
        let len = if v.abs() <= 3.0 { 6.0 } else { 7.0 };
        let col = if v > 0.0 { vu_red } else { ink };
        let p0 = polar(cx, PY, ang, R);
        let p1 = polar(cx, PY, ang, R + len);
        c.draw_line(p0.0, p0.1, p1.0, p1.1, 1.4, col);
    }

    // 4. Major ticks & numerals
    let majors: [(f64, &str); 11] = [
        (-20.0, "-20"), (-10.0, "-10"), (-7.0, "-7"), (-5.0, "-5"), (-3.0, "-3"),
        (-2.0, "-2"), (-1.0, "-1"), (0.0, "0"), (1.0, "+1"), (2.0, "+2"), (3.0, "+3"),
    ];
    for (v, label) in majors {
        let ang = vu_angle_deg(vu_frac(v));
        let col = if v > 0.0 { vu_red } else { ink };
        let p0 = polar(cx, PY, ang, R);
        let p1 = polar(cx, PY, ang, R + 12.0);
        c.draw_line(p0.0, p0.1, p1.0, p1.1, 2.1, col);
        let pt = polar(cx, PY, ang, R + 24.5);
        c.draw_text_centered(label, pt.0, pt.1, 10.2, 1.55, col, 0.0);
    }

    // 5. Modulation percent dots & numerals (20 .. 100)
    let pcts: [(f64, &str); 5] = [(-14.0, "20"), (-8.0, "40"), (-4.4, "60"), (-1.9, "80"), (0.0, "100")];
    for (v, label) in pcts {
        let ang = vu_angle_deg(vu_frac(v));
        let pd = polar(cx, PY, ang, R - 5.5);
        c.fill_circle(pd.0, pd.1, 2.0, ink);
        let pt = polar(cx, PY, ang, R - 17.0);
        c.draw_text_centered(label, pt.0, pt.1, 8.2, 1.3, ink, 0.0);
    }

    // 6. Tilted "VU" legends (-26° left black, +26° right red)
    c.draw_text_centered("VU", win_x + 30.0, win_y + 24.0, 12.5, 1.8, ink, -26.0);
    c.draw_text_centered("VU", win_x + MW - 30.0, win_y + 24.0, 12.5, 1.8, vu_red, 26.0);

    // 7. WBS cartouche logo
    draw_wbs_cartouche(c, cx, win_y + MH - 26.0, ink);
}

fn draw_wbs_ppm_scale(c: &mut Canvas, cx: f32) {
    let ink = Rgba::rgb(244, 247, 251);
    let yellow = Rgba::rgb(250, 204, 21);
    let dark = Rgba::rgb(20, 21, 23);

    // 1. Base white arc (-20 .. +6 dB)
    c.draw_arc(cx, PY, R, wbs_ppm_dial_angle_deg(-20.0), wbs_ppm_dial_angle_deg(6.0), 1.9, ink);
    // 2. Yellow warning band (0 .. +6 dB)
    c.draw_arc(cx, PY, R + 4.0, wbs_ppm_dial_angle_deg(0.0), wbs_ppm_dial_angle_deg(6.0), 7.5, yellow);

    // 3. Minor ticks (2 dB steps)
    for dial in [-18.0, -14.0, -10.0, -6.0, -2.0, 2.0] {
        let ang = wbs_ppm_dial_angle_deg(dial);
        let col = if dial == 2.0 { dark } else { ink };
        let p0 = polar(cx, PY, ang, R);
        let p1 = polar(cx, PY, ang, R + 7.0);
        c.draw_line(p0.0, p0.1, p1.0, p1.1, 1.4, col);
    }

    // 4. Major ticks & numerals (-20 .. +4 dB)
    let majors: [(f64, &str); 7] = [
        (-20.0, "-20"), (-16.0, "-16"), (-12.0, "-12"), (-8.0, "-8"), (-4.0, "-4"), (0.0, "0"), (4.0, "+4"),
    ];
    for (dial, label) in majors {
        let ang = wbs_ppm_dial_angle_deg(dial);
        if dial == -8.0 {
            let p0 = polar(cx, PY, ang, R - 7.0);
            let p1 = polar(cx, PY, ang, R + 12.0);
            c.draw_line(p0.0, p0.1, p1.0, p1.1, 2.0, ink);
        } else if dial == 0.0 || dial == 4.0 {
            let p0 = polar(cx, PY, ang, R);
            let pm = polar(cx, PY, ang, R + 8.0);
            let p1 = polar(cx, PY, ang, R + 12.0);
            c.draw_line(p0.0, p0.1, pm.0, pm.1, 2.0, dark);
            c.draw_line(pm.0, pm.1, p1.0, p1.1, 2.0, yellow);
        } else {
            let p0 = polar(cx, PY, ang, R);
            let p1 = polar(cx, PY, ang, R + 12.0);
            c.draw_line(p0.0, p0.1, p1.0, p1.1, 2.0, ink);
        }
        let pt = polar(cx, PY, ang, R + 25.0);
        let col = if dial >= 0.0 { yellow } else { ink };
        c.draw_text_centered(label, pt.0, pt.1, 10.5, 1.55, col, 0.0);
    }

    // +6 end tick
    let end_ang = wbs_ppm_dial_angle_deg(6.0);
    let pe0 = polar(cx, PY, end_ang, R);
    let pe1 = polar(cx, PY, end_ang, R + 8.0);
    c.draw_line(pe0.0, pe0.1, pe1.0, pe1.1, 2.0, dark);

    // 5. "R" and "dB" legends under -8
    let pr = polar(cx, PY, 0.0, R - 17.0);
    c.draw_text_centered("R", pr.0, pr.1, 9.5, 1.5, ink, 0.0);
    let pdb = polar(cx, PY, 0.0, R - 30.0);
    c.draw_text_centered("DB", pdb.0, pdb.1, 8.5, 1.3, ink, 0.0);

    // 6. WBS cartouche logo
    draw_wbs_cartouche(c, cx, (MYC + MH * 0.5) - 26.0, ink);
}

fn draw_wbs_cartouche(c: &mut Canvas, cx: f32, cy: f32, ink: Rgba) {
    c.stroke_rounded_rect(cx - 21.0, cy - 7.5, 42.0, 15.0, 4.0, 1.3, ink);
    c.draw_text_centered("WBS", cx, cy, 8.2, 1.4, ink, 0.0);
}

fn draw_vu_needle(c: &mut Canvas, cx: f32, angle_deg: f32) {
    let win_x = cx - MW * 0.5;
    let win_y = MYC - MH * 0.5;
    c.set_clip(win_x, win_y, win_x + MW, win_y + MH);

    let tip_r = R + 12.0;
    let bulb_r = R - 1.0;
    let p_base = polar(cx, PY, angle_deg, 18.0);
    let p_bulb = polar(cx, PY, angle_deg, bulb_r);
    let p_tip = polar(cx, PY, angle_deg, tip_r);

    // Soft drop shadow
    let sh = Rgba::rgba(0, 0, 0, 78);
    c.draw_tapered_line(p_base.0 + 2.0, p_base.1 + 2.0, 1.3, p_bulb.0 + 2.0, p_bulb.1 + 2.0, 2.3, sh);
    c.draw_tapered_line(p_bulb.0 + 2.0, p_bulb.1 + 2.0, 2.3, p_tip.0 + 2.0, p_tip.1 + 2.0, 0.5, sh);

    // Orange M405 VU needle (R244 G144 B44) with slight teardrop tip and specular ridge
    let orange = Rgba::rgb(244, 144, 44);
    let edge = Rgba::rgb(175, 86, 16);
    c.draw_tapered_line(p_base.0, p_base.1, 1.4, p_bulb.0, p_bulb.1, 2.5, edge);
    c.draw_tapered_line(p_bulb.0, p_bulb.1, 2.5, p_tip.0, p_tip.1, 0.55, edge);
    c.draw_tapered_line(p_base.0, p_base.1, 0.9, p_bulb.0, p_bulb.1, 1.8, orange);
    c.draw_tapered_line(p_bulb.0, p_bulb.1, 1.8, p_tip.0, p_tip.1, 0.4, orange);
    c.draw_line(p_base.0, p_base.1, p_tip.0, p_tip.1, 0.7, Rgba::rgba(255, 255, 255, 110));

    c.reset_clip();
}

fn draw_ppm_needle(c: &mut Canvas, cx: f32, angle_deg: f32) {
    let win_x = cx - MW * 0.5;
    let win_y = MYC - MH * 0.5;
    c.set_clip(win_x, win_y, win_x + MW, win_y + MH);

    let p_base = polar(cx, PY, angle_deg, 18.0);
    let p_tip = polar(cx, PY, angle_deg, R + 13.5);
    let orange = Rgba::rgb(244, 144, 44);

    // Warm translucent halo + crisp glowing orange PPM pointer
    c.draw_line(p_base.0, p_base.1, p_tip.0, p_tip.1, 5.0, Rgba::rgba(244, 144, 44, 65));
    c.draw_line(p_base.0, p_base.1, p_tip.0, p_tip.1, 1.8, orange);
    c.draw_line(p_base.0, p_base.1, p_tip.0, p_tip.1, 0.6, Rgba::rgba(255, 232, 195, 140));

    c.reset_clip();
}

fn draw_modern_center_static(c: &mut Canvas) {
    // Phase row legends (0° and 180° at y=21)
    let muted = Rgba::rgb(148, 163, 184);
    c.draw_text_centered("0", 695.0, 21.0, 8.5, 1.3, muted, 0.0);
    c.draw_text_centered("180", 906.0, 21.0, 8.5, 1.3, muted, 0.0);

    // Signature Ward-Beck solid green center plate (#15803d)
    c.fill_rounded_rect(677.5, 35.0, 245.0, 172.0, 6.0, Rgba::rgb(21, 128, 61));
    c.stroke_rounded_rect(677.5, 35.0, 245.0, 172.0, 6.0, 1.4, Rgba::rgb(15, 92, 44));

    // Recessed VFD display window
    c.fill_rounded_rect(690.0, 42.0, 220.0, 49.0, 4.0, Rgba::rgb(4, 6, 5));
    c.stroke_rounded_rect(690.0, 42.0, 220.0, 49.0, 4.0, 1.4, Rgba::rgb(5, 46, 22));

    // 4 front-panel engraved keys (MODE, SOURCE, DOWN, UP)
    let keys = [(692.5, "MODE"), (749.5, "SRC"), (806.5, "DOWN"), (863.5, "UP")];
    for (kx, label) in keys {
        c.fill_rounded_rect(kx, 112.0, 47.0, 67.0, 3.5, Rgba::rgb(17, 21, 26));
        c.stroke_rounded_rect(kx, 112.0, 47.0, 67.0, 3.5, 1.2, Rgba::rgb(55, 65, 81));
        c.fill_vgrad(kx + 2.0, 114.0, 43.0, 24.0, Rgba::rgba(255, 255, 255, 18), Rgba::rgba(255, 255, 255, 0));
        c.draw_text_centered(label, kx + 23.5, 104.5, 7.5, 1.2, Rgba::rgb(226, 232, 240), 0.0);
        // Subtle green LED bar on key face
        c.fill_rounded_rect(kx + 14.0, 123.0, 19.0, 3.5, 1.5, Rgba::rgb(20, 60, 34));
    }

    // Small Ward-Beck Systems branding under the keys
    c.draw_text_centered("WARD-BECK  XTM-4", 800.0, 194.0, 8.0, 1.2, Rgba::rgb(220, 252, 231), 0.0);
}

fn draw_phase_leds(c: &mut Canvas, correlation: f32, signal_present: bool) {
    // 8 phase LEDs: index 0 = 0° (corr +1.0, green) .. index 7 = 180° (corr -1.0, red)
    let active_idx: Option<usize> = if signal_present {
        let norm = ((1.0 - correlation.clamp(-1.0, 1.0)) * 0.5 * 7.0).round() as usize;
        Some(norm.min(7))
    } else {
        None
    };

    for i in 0..8 {
        let lx = 719.0 + i as f32 * 23.0;
        let ly = 21.0;
        let lit = active_idx == Some(i);
        let (on_col, off_col) = if i <= 2 {
            (Rgba::rgb(34, 197, 94), Rgba::rgb(14, 42, 24))
        } else if i <= 4 {
            (Rgba::rgb(250, 204, 21), Rgba::rgb(52, 42, 12))
        } else {
            (Rgba::rgb(239, 68, 68), Rgba::rgb(56, 16, 16))
        };
        c.fill_circle(lx, ly, 5.2, Rgba::rgb(10, 12, 15));
        if lit {
            c.fill_circle(lx, ly, 7.5, Rgba::rgba(on_col.0, on_col.1, on_col.2, 70));
            c.fill_circle(lx, ly, 4.0, on_col);
            c.fill_circle(lx - 1.0, ly - 1.0, 1.4, Rgba::rgba(255, 255, 255, 180));
        } else {
            c.fill_circle(lx, ly, 4.0, off_col);
        }
    }
}

fn draw_vfd_text(c: &mut Canvas, label: &str) {
    // 8-character 5x7 dot-matrix Vacuum Fluorescent Display inside x=690..910, y=42..91
    let clean: String = label
        .to_uppercase()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.' | '+' | '/' | ':'))
        .take(8)
        .collect();
    let padded = format!("{clean:^8}");
    let dot_pitch = 4.1;
    let char_step = 25.0;
    let start_x = 702.0;
    let start_y = 52.0;
    let on_dot = Rgba::rgb(52, 245, 197);
    let glow_dot = Rgba::rgba(52, 245, 197, 65);
    let off_dot = Rgba::rgb(10, 28, 22);

    for (ci, ch) in padded.chars().take(8).enumerate() {
        let bits = font5x7(ch);
        let ox = start_x + ci as f32 * char_step;
        for (row, &mask) in bits.iter().enumerate() {
            let py = start_y + row as f32 * dot_pitch;
            for col in 0..5 {
                let px = ox + col as f32 * dot_pitch;
                let lit = (mask & (1 << (4 - col))) != 0;
                if lit {
                    c.fill_circle(px, py, 2.7, glow_dot);
                    c.fill_circle(px, py, 1.45, on_dot);
                } else {
                    c.fill_circle(px, py, 1.1, off_dot);
                }
            }
        }
    }
}

fn draw_vintage_center_static(c: &mut Canvas) {
    let cx = 800.0;
    let cy = 88.0;
    let ink = Rgba::rgb(42, 43, 42);

    // DR dial markings & scale ticks
    c.draw_text_centered("DR", cx, cy - 73.0, 9.5, 1.5, ink, 0.0);
    c.draw_text_centered("- 0 +", cx, cy - 62.0, 7.5, 1.2, ink, 0.0);

    for (deg, lbl) in [
        (-180.0, "50"), (-144.0, "40"), (-108.0, "30"), (-72.0, "20"), (-36.0, "10"),
        (0.0, ""), (36.0, "10"), (72.0, "20"), (108.0, "30"),
    ] {
        let p0 = polar(cx, cy, deg, 46.0);
        let p1 = polar(cx, cy, deg, 58.0);
        c.draw_line(p0.0, p0.1, p1.0, p1.1, 1.4, ink);
        if !lbl.is_empty() {
            let pt = polar(cx, cy, deg, 66.0);
            c.draw_text_centered(lbl, pt.0, pt.1, 7.2, 1.1, ink, 0.0);
        }
    }
    // Subdivision dots every 7.2 deg
    for step in -24..=15 {
        if step % 5 == 0 {
            continue;
        }
        let pd = polar(cx, cy, step as f32 * 7.2, 52.0);
        c.fill_circle(pd.0, pd.1, 1.1, ink);
    }

    // Black Bakelite skirted instrument knob
    let skirt_stops = [
        (0.0, Rgba::rgb(46, 50, 56)),
        (0.65, Rgba::rgb(20, 22, 26)),
        (1.0, Rgba::rgb(8, 9, 11)),
    ];
    c.fill_circle(cx + 2.0, cy + 3.0, 48.0, Rgba::rgba(0, 0, 0, 95));
    c.fill_radial_circle(cx, cy, 48.0, cx - 12.0, cy - 14.0, 56.0, &skirt_stops);
    c.stroke_circle(cx, cy, 48.0, 1.2, Rgba::rgb(12, 14, 17));
    // Fluted barrel & glossy cap
    let cap_stops = [
        (0.0, Rgba::rgb(64, 68, 76)),
        (0.55, Rgba::rgb(28, 30, 35)),
        (1.0, Rgba::rgb(11, 12, 15)),
    ];
    c.fill_radial_circle(cx, cy, 31.0, cx - 8.0, cy - 10.0, 38.0, &cap_stops);
    c.stroke_circle(cx, cy, 31.0, 1.0, Rgba::rgb(78, 84, 94));
    c.fill_radial_circle(cx, cy, 24.0, cx - 6.0, cy - 7.0, 30.0, &cap_stops);

    // AC jewel pilot lamp (at cx=892, cy=90)
    let lx = 892.0;
    let ly = 90.0;
    c.fill_circle(lx, ly, 12.0, Rgba::rgba(245, 158, 11, 75));
    c.fill_circle(lx - 1.5, ly, 10.0, Rgba::rgb(160, 166, 174));
    c.stroke_circle(lx - 1.5, ly, 10.0, 1.0, Rgba::rgb(70, 74, 82));
    let lens_stops = [
        (0.0, Rgba::rgb(255, 252, 224)),
        (0.45, Rgba::rgb(251, 191, 36)),
        (1.0, Rgba::rgb(180, 83, 9)),
    ];
    c.fill_radial_circle(lx + 1.5, ly + 1.0, 7.0, lx, ly - 1.0, 8.5, &lens_stops);
    c.draw_text_centered("AC", lx, ly + 20.0, 7.5, 1.2, ink, 0.0);

    // INPUT SELECTOR header + 4-gang wink switch cluster
    c.draw_line(702.0, 169.0, 754.0, 169.0, 1.0, Rgba::rgb(138, 134, 120));
    c.draw_text_centered("INPUT SELECTOR", 800.0, 169.0, 6.5, 1.0, ink, 0.0);
    c.draw_line(846.0, 169.0, 898.0, 169.0, 1.0, Rgba::rgb(138, 134, 120));

    let sx0 = 722.0;
    let sy = 180.0;
    let sw = 39.0;
    let sh = 20.0;
    c.fill_rounded_rect(sx0 - 2.0, sy - 2.0, sw * 4.0 + 4.0, sh + 4.0, 3.0, Rgba::rgb(12, 14, 17));
    for i in 0..4 {
        let bx = sx0 + i as f32 * sw;
        let active = i == 0;
        let fill = if active { Rgba::rgb(22, 163, 74) } else { Rgba::rgb(42, 48, 58) };
        c.fill_rounded_rect(bx + 0.8, sy + 0.8, sw - 1.6, sh - 1.6, 2.0, fill);
        let txt_col = if active { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(148, 163, 184) };
        let num = ["1", "2", "3", "4"][i];
        c.draw_text_centered(num, bx + sw * 0.5, sy + sh * 0.5, 9.0, 1.5, txt_col, 0.0);
    }
}

fn draw_vintage_dr_pointer(c: &mut Canvas, cx: f32, cy: f32, deg: f32) {
    let p_in = polar(cx, cy, deg, 3.0);
    let p_mid = polar(cx, cy, deg, 34.0);
    let p_tip = polar(cx, cy, deg, 46.0);
    c.draw_line(p_in.0, p_in.1, p_mid.0, p_mid.1, 2.4, Rgba::rgb(242, 240, 234));
    c.draw_tapered_line(p_mid.0, p_mid.1, 4.5, p_tip.0, p_tip.1, 0.8, Rgba::rgb(236, 234, 226));
}

fn pod22_led_color(index: usize) -> Rgba {
    // Matches POD22.WBSps.ca/web/pod22/colors.ts (position = index as i32 - 8, highest = 48)
    let pos = index as i32 - 8;
    if pos == 48 {
        Rgba::rgb(220, 38, 38)   // PK overload deep red
    } else if pos >= 40 {
        Rgba::rgb(239, 68, 68)   // DISTORTION RANGE (+15..+22)
    } else if pos == 25 {
        Rgba::rgb(239, 68, 68)   // 0 VU red
    } else if pos == 24 || pos == 26 {
        Rgba::rgb(250, 204, 21)  // -1 / +1 yellow
    } else if pos < 0 {
        Rgba::rgb(16, 185, 129)  // INFINITE SILENCE emerald
    } else if pos <= 18 {
        Rgba::rgb(34, 197, 94)   // VU green (-42..-7)
    } else if pos <= 23 {
        Rgba::rgb(245, 158, 11)  // Caution amber (-6..-2)
    } else if pos <= 33 {
        Rgba::rgb(249, 115, 22)  // Peak orange (+2..+8)
    } else {
        Rgba::rgb(239, 68, 68)   // Peak red (+9..+14)
    }
}

fn pod22_seg_rect(index: usize, row: usize) -> (f32, f32, f32, f32) {
    let margin_x = 34.0;
    let usable_w = BRIDGE_WIDTH as f32 - margin_x * 2.0;
    let pitch = usable_w / 57.0;
    let x = margin_x + index as f32 * pitch + 2.0;
    let w = (pitch - 4.5).max(8.0);
    let y = if row == 0 { 223.0 } else { 262.0 };
    let h = 22.0;
    (x, y, w, h)
}

fn draw_pod22_static(c: &mut Canvas, theme: BridgeTheme, total_h: f32) {
    let top_y = BRIDGE_HEIGHT_ONLY as f32;
    let bar_h = total_h - top_y;
    let (bg_top, bg_bot, label_ink) = match theme {
        BridgeTheme::WardBeckCom => (Rgba::rgb(16, 19, 24), Rgba::rgb(11, 13, 17), Rgba::rgb(160, 174, 192)),
        BridgeTheme::WardBeckCa => (Rgba::rgb(214, 210, 198), Rgba::rgb(198, 194, 182), Rgba::rgb(46, 48, 52)),
    };
    c.fill_vgrad(0.0, top_y, BRIDGE_WIDTH as f32, bar_h, bg_top, bg_bot);
    c.draw_line(0.0, top_y + 1.0, BRIDGE_WIDTH as f32, top_y + 1.0, 1.5, Rgba::rgba(0, 0, 0, 100));

    // L / R channel markers on left
    c.draw_text_centered("L", 17.0, 234.0, 9.5, 1.6, label_ink, 0.0);
    c.draw_text_centered("R", 17.0, 273.0, 9.5, 1.6, label_ink, 0.0);

    // 57 unlit LED wells for L and R + scale numerals in the center gap
    for i in 0..57 {
        for row in 0..2 {
            let (x, y, w, h) = pod22_seg_rect(i, row);
            c.fill_rounded_rect(x, y, w, h, 2.5, Rgba::rgb(17, 19, 23));
            c.stroke_rounded_rect(x, y, w, h, 2.5, 0.9, Rgba::rgba(255, 255, 255, 18));
        }
        // Print key scale labels between rows so they stay crisp & readable
        let lbl = POD22_LABELS[i];
        let show = matches!(
            i,
            0 | 2 | 4 | 7 | 8 | 9 | 11 | 15 | 18 | 21 | 23 | 26 | 28 | 30 | 32 | 33 | 34 | 36 | 39 | 42 | 45 | 47 | 50 | 53 | 56
        );
        if show {
            let (x, _, w, _) = pod22_seg_rect(i, 0);
            let col = if i == 33 || i == 56 || i >= 48 {
                Rgba::rgb(239, 68, 68)
            } else if i == 32 || i == 34 {
                if theme == BridgeTheme::WardBeckCa { Rgba::rgb(161, 98, 7) } else { Rgba::rgb(234, 179, 8) }
            } else if i < 8 {
                Rgba::rgb(16, 185, 129)
            } else {
                label_ink
            };
            c.draw_text_centered(lbl, x + w * 0.5, 253.5, 6.2, 1.0, col, 0.0);
        }
    }

    // Bottom range legend lines & titles
    let ranges: [(usize, usize, &str, Rgba); 4] = [
        (0, 7, "INFINITE SILENCE", Rgba::rgb(16, 185, 129)),
        (8, 33, "VU RANGE", Rgba::rgb(34, 197, 94)),
        (34, 47, "PEAK RANGE", Rgba::rgb(249, 115, 22)),
        (48, 56, "DISTORTION", Rgba::rgb(239, 68, 68)),
    ];
    for (s, e, title, col) in ranges {
        let (x0, _, _, _) = pod22_seg_rect(s, 1);
        let (x1, _, w1, _) = pod22_seg_rect(e, 1);
        let right = x1 + w1;
        let mid = (x0 + right) * 0.5;
        let half_txt = title.len() as f32 * 2.5 + 8.0;
        if mid - half_txt > x0 + 4.0 {
            c.draw_line(x0, 291.5, mid - half_txt, 291.5, 1.3, col);
            c.draw_line(mid + half_txt, 291.5, right, 291.5, 1.3, col);
        }
        c.draw_text_centered(title, mid, 291.5, 6.5, 1.0, col, 0.0);
    }
}

fn draw_pod22_live(c: &mut Canvas, bar_l: i32, bar_r: i32, peak_l: i32, peak_r: i32) {
    for (row, (bar, peak)) in [(bar_l, peak_l), (bar_r, peak_r)].into_iter().enumerate() {
        for i in 0..57 {
            let idx = i as i32;
            let is_bar = idx <= bar;
            let is_peak = peak >= 0 && idx == peak && idx > bar;
            if !is_bar && !is_peak {
                continue;
            }
            let (x, y, w, h) = pod22_seg_rect(i, row);
            let col = pod22_led_color(i);
            let glow = Rgba::rgba(col.0, col.1, col.2, if is_peak { 110 } else { 70 });
            c.fill_rounded_rect(x - 1.2, y - 1.2, w + 2.4, h + 2.4, 3.0, glow);
            c.fill_rounded_rect(x + 0.6, y + 0.6, w - 1.2, h - 1.2, 2.0, col);
            // Subtle glossy top highlight inside lit LED
            c.fill_rounded_rect(x + 2.0, y + 2.0, w - 4.0, 4.0, 1.0, Rgba::rgba(255, 255, 255, 75));
        }
    }
}

/// Clean geometric vector stroke font (coordinates in normalized [0..1] × [0..1] glyph box).
fn glyph_strokes(ch: char) -> &'static [(f32, f32, f32, f32)] {
    match ch.to_ascii_uppercase() {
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
fn font5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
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
        let snap = MeterSnapshot {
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
            let mut r = BridgeRenderer::new(theme, true);
            assert_eq!(r.width(), 1600);
            assert_eq!(r.height(), 300);
            let buf = r.render_frame(&snap, "MASTER");
            assert_eq!(buf.len(), (1600 * 300 * 4) as usize);
            // Alpha channel should be opaque on the faceplate
            assert_eq!(buf[3], 255);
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
        let rows = font5x7(character);
        let origin = left + position as f32 * step;
        for (row, mask) in rows.iter().enumerate() {
            for column in 0..5 {
                let (x, y) = (origin + column as f32 * pitch, top + row as f32 * pitch);
                if mask & (1 << (4 - column)) != 0 {
                    canvas.fill_circle(x, y, pitch * 0.42, Rgba::rgba(on_colour.0, on_colour.1, on_colour.2, 70));
                    canvas.fill_circle(x, y, pitch * 0.34, on_colour);
                } else {
                    canvas.fill_circle(x, y, pitch * 0.22, off_colour);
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
        canvas.buf.fill(0);
        canvas.reset_clip();
        let (width, height) = (SCORE_WIDTH as f32, SCORE_HEIGHT as f32);
        canvas.fill_rounded_rect(0.0, 0.0, width, height, 22.0, Rgba::rgb(10, 12, 16));
        canvas.stroke_rounded_rect(3.0, 3.0, width - 6.0, height - 6.0, 20.0, 3.0, Rgba::rgb(52, 60, 72));
        let idle = score.sport.is_empty();
        let off = Rgba::rgb(36, 20, 14);
        let amber = Rgba::rgb(255, 150, 40);
        let red = Rgba::rgb(255, 56, 40);
        let green = Rgba::rgb(60, 230, 120);
        let ink = Rgba::rgb(190, 200, 214);
        // the sport and the venue, over the middle
        let title = if idle { "WBS SCORE".to_string() } else { format!("{} {}", score.sport, score.venue) };
        let title: String = title.to_uppercase().chars().filter(|character| character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '.' | '/' | '&')).take(30).collect();
        let title_pitch = 4.4;
        let title_width = dot_text_width(&title, title_pitch);
        draw_dot_text(canvas, &title, (width - title_width) / 2.0, 22.0, title_pitch, ink, Rgba::rgb(20, 24, 30));
        // the scores
        let score_pitch = 12.0;
        for (side, value, label) in [(0usize, score.home, "HOME"), (1usize, score.visitor, "VISITOR")] {
            let text = if idle { "--".to_string() } else { format!("{:>3}", value.clamp(0, 999)) };
            let text_width = dot_text_width(&text, score_pitch);
            let centre = if side == 0 { 230.0 } else { width - 230.0 };
            draw_dot_text(canvas, &text, centre - text_width / 2.0, 120.0, score_pitch, if idle { Rgba::rgb(70, 40, 24) } else { red }, off);
            canvas.draw_text_centered(label, centre, 80.0, 24.0, 2.4, ink, 0.0);
            // the possession lamp under the score
            let lit = score.possession == side as i64;
            canvas.fill_circle(centre, 250.0, 10.0, if lit { amber } else { Rgba::rgb(40, 30, 20) });
        }
        // the game clock
        let clock = if idle { "--:--".to_string() } else { score.clock.clone() };
        let clock_pitch = 9.0;
        let clock_width = dot_text_width(&clock, clock_pitch);
        draw_dot_text(canvas, &clock, (width - clock_width) / 2.0, 116.0, clock_pitch, if score.running { amber } else { Rgba::rgb(200, 120, 40) }, off);
        // the period
        let period_text = if idle { "PERIOD -".to_string() } else { format!("PERIOD {}", score.period) };
        let period_width = dot_text_width(&period_text, 5.0);
        draw_dot_text(canvas, &period_text, (width - period_width) / 2.0, 228.0, 5.0, ink, Rgba::rgb(20, 24, 30));
        // the lights: GOAL red, END OF PERIOD green
        let (goal_x, end_x, lamp_y) = (width / 2.0 - 110.0, width / 2.0 + 110.0, 305.0);
        canvas.fill_circle(goal_x, lamp_y, 16.0, if score.goal_light { red } else { Rgba::rgb(48, 16, 14) });
        canvas.fill_circle(end_x, lamp_y, 16.0, if score.period_end_light { green } else { Rgba::rgb(14, 44, 26) });
        canvas.draw_text_centered("GOAL", goal_x + 66.0, lamp_y, 16.0, 1.6, ink, 0.0);
        canvas.draw_text_centered("END", end_x + 54.0, lamp_y, 16.0, 1.6, ink, 0.0);
        &self.canvas.buf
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
