// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The WBS (Ward-Beck Systems) Score source: one game as a board of lit dots.

use super::canvas::{Canvas, Rgba};
use super::font::dot_matrix_rows;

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
/// Why: user, 2026-12-21: "i dont see the WBS score ... the score should always be there": a source of OBS (Open Broadcaster Software) that is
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
            let lit = !idle && score.possession == side as i64;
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
