// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The pieces of the meter bridge that OBS (Open Broadcaster Software) can place on their own.

use super::{BRIDGE_HEIGHT_ONLY, BRIDGE_HEIGHT_WITH_BAR, BRIDGE_WIDTH, METER_CENTRES};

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

/// Half the width of one meter's piece around its centre (`METER_CENTRES`), in pixels of the bridge: the housing and its shadow.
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
