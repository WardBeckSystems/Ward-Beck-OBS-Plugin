// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Shows what the source `WBS TAP` offers on this machine, or follows one stream for 5 seconds. It only reads.
//!
//! Usage: look            the groups and their lines
//!        look <pick>     for example: look "wbs-faders-aux|2|1"

use std::time::{Duration, Instant};
use wbs_obs_core::{clock::BlockClock, follow, pick, tap};

fn main() {
    let base = wbs_mxl::shared_memory_base();
    if let Some(chosen) = std::env::args().nth(1).and_then(|argument| pick::Pick::parse(&argument)) {
        println!("want: {}", tap::want(tap::TAP, &chosen.flow));
        std::thread::sleep(Duration::from_millis(500));
        let mut follower = follow::find_directory(&base, &chosen.flow).and_then(|folder| follow::Follow::open(&folder).ok()).expect("no ring");
        let mut out = vec![vec![0.0; follow::MAXIMUM_BLOCK]; chosen.width(follower.flow.channels)];
        let (started, mut clock, mut frame_total, mut blocks, mut most) = (Instant::now(), BlockClock::new(follower.flow.rate), 0, 0, 0);
        let (mut last, mut step, mut peak) = (None::<(u64, usize)>, 0i64, 0.0f32);
        while started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
            let frame_count = follower.read(chosen.first, &mut out);
            if frame_count > 0 {
                let stamp = clock.stamp(1_000_000_000 + started.elapsed().as_nanos() as u64, frame_count);
                if let Some((last_stamp, last_frames)) = last {
                    step = step.max((stamp as i64 - last_stamp as i64 - last_frames as i64 * 1_000_000_000 / follower.flow.rate as i64).abs());
                }
                last = Some((stamp, frame_count));
                (frame_total, blocks, most) = (frame_total + frame_count, blocks + 1, most.max(frame_count));
                peak = out.iter().flat_map(|channel| &channel[..frame_count]).fold(peak, |running, sample| running.max(sample.abs()));
            }
        }
        println!("{} | {} ch | {:.0} frames/s in {blocks} blocks, the largest {most} | time steps within {:.2} ms | peak {peak:.4}", follower.flow.label, out.len(), frame_total as f64 / started.elapsed().as_secs_f64(), step as f64 / 1e6);
        return;
    }
    let stream_list = pick::streams(&base);
    for group in pick::groups(&stream_list) {
        let group_lines = pick::lines(&stream_list, &group);
        println!("{group} ({}): {}", group_lines.len(), group_lines.iter().take(22).map(|line| line.0.as_str()).collect::<Vec<_>>().join(", "));
    }
}
