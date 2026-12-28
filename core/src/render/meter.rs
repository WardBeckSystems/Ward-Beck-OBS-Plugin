// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The four meters: the black case and dial face, the VU (Volume Unit) and PPM (Peak Programme Meter) scales, and the
//! needles.

use super::canvas::{polar, Canvas, Rgba};
use super::{BridgeTheme, METER_CENTRE_VERTICAL, PIVOT_VERTICAL, SCALE_RADIUS, WINDOW_HEIGHT, WINDOW_WIDTH};
use crate::meters::{vu_angle_deg, vu_frac, wbs_ppm_dial_angle_deg};

pub(super) fn draw_meter_housing(canvas: &mut Canvas, centre_horizontal: f32, is_ppm: bool, theme: BridgeTheme) {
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

    // 7. WBS (Ward-Beck Systems) cartouche logo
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

pub(super) fn draw_vu_needle(canvas: &mut Canvas, centre_horizontal: f32, angle_degrees: f32) {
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

pub(super) fn draw_ppm_needle(canvas: &mut Canvas, centre_horizontal: f32, angle_degrees: f32) {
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
