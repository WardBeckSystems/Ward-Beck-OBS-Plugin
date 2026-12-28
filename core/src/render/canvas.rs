// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The framebuffer of BGRA (blue, green, red, alpha) pixels and its antialiased drawing primitives.

use std::f32::consts::PI;

use super::font::glyph_strokes;

#[derive(Clone, Copy)]
pub(super) struct Rgba(pub(super) u8, pub(super) u8, pub(super) u8, pub(super) u8);

impl Rgba {
    pub(super) const fn opaque(red: u8, green: u8, blue: u8) -> Self {
        Self(red, green, blue, 255)
    }
    pub(super) const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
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
pub(super) struct Canvas {
    pub(super) width: u32,
    pub(super) height: u32,
    /// BGRA byte order (matches `VIDEO_FORMAT_BGRA`).
    pub(super) pixels: Vec<u8>,
    clip: ClipRectangle,
}

impl Canvas {
    pub(super) fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height * 4) as usize],
            clip: ClipRectangle { left: 0, top: 0, right: width as i32, bottom: height as i32 },
        }
    }

    pub(super) fn set_clip(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        self.clip = ClipRectangle {
            left: (left.floor() as i32).max(0),
            top: (top.floor() as i32).max(0),
            right: (right.ceil() as i32).min(self.width as i32),
            bottom: (bottom.ceil() as i32).min(self.height as i32),
        };
    }

    pub(super) fn reset_clip(&mut self) {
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

    pub(super) fn fill_vertical_gradient(&mut self, left: f32, top: f32, width: f32, height: f32, top_colour: Rgba, bottom_colour: Rgba) {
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

    pub(super) fn fill_rounded_rectangle(&mut self, left: f32, top: f32, width: f32, height: f32, corner_radius: f32, color: Rgba) {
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

    pub(super) fn stroke_rounded_rectangle(&mut self, left: f32, top: f32, width: f32, height: f32, corner_radius: f32, thickness: f32, color: Rgba) {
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

    pub(super) fn fill_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, color: Rgba) {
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

    pub(super) fn stroke_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, thickness: f32, color: Rgba) {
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

    pub(super) fn fill_radial_rounded_rectangle(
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

    pub(super) fn fill_radial_circle(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, glow_horizontal: f32, glow_vertical: f32, glow_radius: f32, stops: &[(f32, Rgba)]) {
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
    pub(super) fn draw_line(&mut self, start_horizontal: f32, start_vertical: f32, end_horizontal: f32, end_vertical: f32, width: f32, color: Rgba) {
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

    /// Antialiased tapered capsule (used for the authentic M405 teardrop/tapered VU (Volume Unit) needle).
    pub(super) fn draw_tapered_line(&mut self, start_horizontal: f32, start_vertical: f32, start_radius: f32, end_horizontal: f32, end_vertical: f32, end_radius: f32, color: Rgba) {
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

    /// Antialiased circular arc from `from_degrees` to `to_degrees` (degrees from vertical: 0° = straight up, -45° = left, +45° = right).
    pub(super) fn draw_arc(&mut self, centre_horizontal: f32, centre_vertical: f32, radius: f32, from_degrees: f32, to_degrees: f32, width: f32, color: Rgba) {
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
    pub(super) fn draw_text_centered(&mut self, text: &str, centre_horizontal: f32, centre_vertical: f32, height: f32, stroke: f32, color: Rgba, rotation_degrees: f32) {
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
pub(super) fn polar(centre_horizontal: f32, centre_vertical: f32, angle_degrees: f32, radius: f32) -> (f32, f32) {
    let radians = angle_degrees * PI / 180.0;
    (centre_horizontal + radius * radians.sin(), centre_vertical - radius * radians.cos())
}
