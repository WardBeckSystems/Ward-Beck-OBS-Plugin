// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The POD-22 bargraph under the meters: the unlit wells and scale, and the lit segments.

use super::canvas::{Canvas, Rgba};
use super::{BridgeTheme, BRIDGE_HEIGHT_ONLY, BRIDGE_WIDTH};
use crate::meters::POD22_LABELS;

fn pod22_led_color(index: usize) -> Rgba {
    // Matches POD22.WBSps.ca/web/pod22/colors.ts (position = index as i32 - 8, highest = 48)
    let position = index as i32 - 8;
    if position == 48 {
        Rgba::opaque(220, 38, 38)   // peak overload deep red
    } else if position >= 40 {
        Rgba::opaque(239, 68, 68)   // DISTORTION RANGE (+15..+22)
    } else if position == 25 {
        Rgba::opaque(239, 68, 68)   // 0 VU (Volume Unit) red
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

pub(super) fn draw_pod22_static(canvas: &mut Canvas, theme: BridgeTheme, total_height: f32) {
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

pub(super) fn draw_pod22_live(canvas: &mut Canvas, bar_left: i32, bar_right: i32, peak_left: i32, peak_right: i32) {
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
