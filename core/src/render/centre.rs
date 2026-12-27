// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The center console: the phase LEDs, the VFD (Vacuum Fluorescent Display) and the keys of the modern theme, and
//! the DR knob, pilot lamp and switches of the vintage one.

use super::canvas::{polar, Canvas, Rgba};
use super::font::dot_matrix_rows;

pub(super) fn draw_modern_center_static(canvas: &mut Canvas) {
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

pub(super) fn draw_phase_leds(canvas: &mut Canvas, correlation: f32, signal_present: bool) {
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

pub(super) fn draw_vfd_text(canvas: &mut Canvas, label: &str) {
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

pub(super) fn draw_vintage_center_static(canvas: &mut Canvas) {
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

pub(super) fn draw_vintage_dr_pointer(canvas: &mut Canvas, centre_horizontal: f32, centre_vertical: f32, degrees: f32) {
    let inner = polar(centre_horizontal, centre_vertical, degrees, 3.0);
    let middle = polar(centre_horizontal, centre_vertical, degrees, 34.0);
    let tip = polar(centre_horizontal, centre_vertical, degrees, 46.0);
    canvas.draw_line(inner.0, inner.1, middle.0, middle.1, 2.4, Rgba::opaque(242, 240, 234));
    canvas.draw_tapered_line(middle.0, middle.1, 4.5, tip.0, tip.1, 0.8, Rgba::opaque(236, 234, 226));
}
