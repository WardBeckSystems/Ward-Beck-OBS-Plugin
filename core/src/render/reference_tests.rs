// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Compares each picture with the one that was looked at and accepted: every piece of the bridge in both themes, and the
//! score board. A picture is kept as its hash, so a wrong colour, place or glyph fails here.
//!
//! When a look is changed on purpose: run with `WBS_WRITE_PICTURES=<folder>`, look at the pictures (portable pixmap
//! files, `.ppm`), then put the hashes that the failed test prints in [`REFERENCES`].
//!
//! Only on Linux on x86-64: the sine and the cosine of another system's mathematics library can differ in their last bit,
//! and so can the edge of a needle.

use super::{BridgePiece, BridgeRenderer, BridgeTheme, ScoreRenderer, ScoreSnapshot, SCORE_WIDTH};
use crate::meters::MeterSnapshot;

/// The name and the hash of each accepted picture.
const REFERENCES: &[(&str, u64)] = &[
    ("com bridge", 0x90ce135b8150d6cb),
    ("com pod22", 0x636cad684dab062a),
    ("com pod22_left", 0x2b5babc488374d5b),
    ("com pod22_right", 0x2b698c932f1e4f28),
    ("com left", 0x98726218882c7e75),
    ("com right", 0x8e03f500f790c8d1),
    ("com centre", 0x5b274881b56c2c18),
    ("com vu", 0x73f7c29c081e37f3),
    ("com ppm", 0x0b6dba095f14cfc7),
    ("com vu_left", 0xadff5ee21d1bc4df),
    ("com vu_right", 0xa4121adebb91b6d1),
    ("com ppm_left", 0x0f032a3b4fa2770b),
    ("com ppm_right", 0x1f36d050ee7148d5),
    ("com at rest", 0x53bf295d8df04aaa),
    ("com without the bargraph", 0x277cb79efb0c09c0),
    ("ca bridge", 0xa4d90bad63dd6692),
    ("ca pod22", 0x67feff01d9e1aa83),
    ("ca pod22_left", 0x6f7d96dc99202f80),
    ("ca pod22_right", 0x766b59f77a3ed652),
    ("ca left", 0xee83014b39e07b55),
    ("ca right", 0x7b0fb06eccf7063b),
    ("ca centre", 0xb401292dd25dcaee),
    ("ca vu", 0x82ef563d92870fae),
    ("ca ppm", 0xc5e6c11a04aaf60c),
    ("ca vu_left", 0x13324e37e500d984),
    ("ca vu_right", 0xae1922f53fdd3a5b),
    ("ca ppm_left", 0x9caf9ef3d2a556a2),
    ("ca ppm_right", 0xdb860271033784f7),
    ("ca at rest", 0x3bb4d779c9c2c9a1),
    ("ca without the bargraph", 0xcacdd67deef50028),
    ("score with no game", 0xac4a8d54a4d26504),
    ("score in a game", 0xb3e8e39a72e2e388),
    ("score at the end of a period", 0xdb6b0507ed051b80),
];

/// FNV-1a (Fowler, Noll and Vo's hash, variant 1a) of 64 bits. Why not the standard library's: that one can change with the compiler.
fn hash_of(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Writes the picture (blue, green, red, alpha) as a portable pixmap file when WBS_WRITE_PICTURES names a folder.
fn write_when_asked(name: &str, pixels: &[u8], width: u32) {
    let Some(folder) = std::env::var_os("WBS_WRITE_PICTURES") else { return };
    let mut file = format!("P6 {width} {} 255\n", pixels.len() as u32 / 4 / width).into_bytes();
    file.extend(pixels.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]));
    std::fs::write(std::path::Path::new(&folder).join(format!("{name}.ppm")), file).expect("the picture is written");
}

/// Meters in use: each needle, bar and peak at a value of its own, so that two that change places are seen.
fn meters_in_use() -> MeterSnapshot {
    MeterSnapshot {
        vu_angle_l: 18.7,
        vu_angle_r: -12.0,
        ppm_angle_l: 5.0,
        ppm_angle_r: -25.0,
        correlation: 0.4,
        signal_present: true,
        dr_db: 8.5,
        pod22_bar_l: 33,
        pod22_bar_r: 24,
        pod22_peak_l: 45,
        pod22_peak_r: 38,
        ..MeterSnapshot::default()
    }
}

/// Draws every picture of the table: its name, its pixels and its width.
fn pictures() -> Vec<(String, Vec<u8>, u32)> {
    let mut drawn = Vec::new();
    for (theme, theme_name) in [(BridgeTheme::WardBeckCom, "com"), (BridgeTheme::WardBeckCa, "ca")] {
        let mut renderer = BridgeRenderer::new(theme, true);
        let frame_width = renderer.width();
        let frame = renderer.render_frame(&meters_in_use(), "MASTER").to_vec();
        for (piece, value, _) in BridgePiece::ALL {
            let mut pixels = Vec::new();
            let (width, _) = piece.cut(&frame, frame_width, true, &mut pixels);
            drawn.push((format!("{theme_name} {value}"), pixels, width));
        }
        let at_rest = renderer.render_frame(&MeterSnapshot::default(), "").to_vec();
        drawn.push((format!("{theme_name} at rest"), at_rest, frame_width));
        let mut without_bargraph = BridgeRenderer::new(theme, false);
        drawn.push((format!("{theme_name} without the bargraph"), without_bargraph.render_frame(&meters_in_use(), "MASTER").to_vec(), frame_width));
    }
    let game = ScoreSnapshot { sport: "HOCKEY".into(), venue: "ARENA".into(), clock: "12:34".into(), home: 3, visitor: 12, period: 2, running: true, possession: 0, goal_light: true, period_end_light: false };
    let end = ScoreSnapshot { running: false, possession: 1, goal_light: false, period_end_light: true, clock: "0:00".into(), ..game.clone() };
    for (name, score) in [("score with no game", ScoreSnapshot::default()), ("score in a game", game), ("score at the end of a period", end)] {
        drawn.push((name.into(), ScoreRenderer::new().render_frame(&score).to_vec(), SCORE_WIDTH));
    }
    drawn
}

#[test]
fn every_picture_is_the_accepted_one() {
    let mut drawn = Vec::new();
    for (name, pixels, width) in pictures() {
        write_when_asked(&name, &pixels, width);
        drawn.push((name, hash_of(&pixels)));
    }
    let table: String = drawn.iter().map(|(name, hash)| format!("    (\"{name}\", 0x{hash:016x}),\n")).collect();
    let changed: Vec<&str> = drawn.iter().filter(|(name, hash)| !REFERENCES.contains(&(name.as_str(), *hash))).map(|(name, _)| name.as_str()).collect();
    assert!(changed.is_empty() && drawn.len() == REFERENCES.len(), "not as accepted: {changed:?}\nThe pictures of now:\n{table}");
}
