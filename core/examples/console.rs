// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The console of the test (test/run.sh): writes a stand-in for the auxiliary bus (wbs-faders-aux, 4 channels, a tone of its
//! own on each), then compares what OBS (Open Broadcaster Software) sends back with what it wrote.
//!
//! Usage: console <seconds> <auxiliary bus that OBS plays, 1 … 4>

use std::collections::HashMap;
use std::time::{Duration, Instant};
use wbs_mxl::{shared_memory_base, FlowSpecification, Writer};
use wbs_obs_core::follow::{find_directory, Follow, MAXIMUM_BLOCK};

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let (seconds, auxiliary_bus): (u64, usize) = (arguments[1].parse().unwrap(), arguments[2].parse().unwrap());
    let base = shared_memory_base();
    assert!(!base.starts_with("/dev/shm/mxl"), "set WBS_SHM_BASE: this is not for the live Tap");
    let flow_specification = FlowSpecification { id: "wbs-faders-aux".into(), label: "FADERS AUX 1-4".into(), description: String::new(), channels: 4, rate: 48000, ring_length: 0, quantum: 256 };
    let mut writer = Writer::create(&base, &flow_specification).unwrap();
    let tone = |channel: usize, sample_index: u64| ((sample_index as f64 * (200.0 + 100.0 * channel as f64) * std::f64::consts::TAU / 48000.0).sin() * 0.1 * (channel + 1) as f64) as f32;
    let (started, mut sent) = (Instant::now(), 0u64);
    let mut sent_auxiliary: Vec<f32> = Vec::new();
    let mut seen: HashMap<String, (Option<Follow>, Vec<f32>, String)> = HashMap::new();
    let mut out = vec![vec![0.0f32; MAXIMUM_BLOCK]; 1];
    let mut looked = Instant::now();
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(2));
        while sent + 256 <= started.elapsed().as_millis() as u64 * 48 {
            let block: Vec<Vec<f32>> = (0..4).map(|channel| (sent..sent + 256).map(|sample_index| tone(channel, sample_index)).collect()).collect();
            writer.write(&block.iter().map(|channel_samples| channel_samples.as_slice()).collect::<Vec<_>>());
            sent_auxiliary.extend(&block[auxiliary_bus - 1]);
            sent += 256;
        }
        if looked.elapsed() > Duration::from_millis(500) {
            looked = Instant::now();
            for flow in wbs_mxl::list_flows(&base).into_iter().filter(|flow| flow.label.starts_with("OBS ")) {
                let entry = seen.entry(flow.id.clone()).or_insert_with(|| (None, Vec::new(), String::new()));
                if entry.2 != flow.label {
                    println!("{:6.1} s  {} ({} ch, {} Hz)", started.elapsed().as_secs_f32(), flow.label, flow.channels, flow.rate);
                    entry.2 = flow.label.clone();
                }
                if entry.0.is_none() {
                    entry.0 = find_directory(&base, &flow.id).and_then(|folder| Follow::open(&folder).ok());
                }
            }
        }
        for (follower, received, _) in seen.values_mut() {
            if let Some(follower) = follower {
                let frame_count = follower.read(0, &mut out);
                received.extend(&out[0][..frame_count]);
            }
        }
    }
    let mut all: Vec<_> = seen.values().collect();
    all.sort_by(|first, second| first.2.cmp(&second.2));
    for (_, received, label) in all {
        let tail = &received[received.len().saturating_sub(48000 * 3)..];
        let peak = tail.iter().fold(0.0f32, |most, sample| most.max(sample.abs()));
        let crossings_per_second = tail.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count() as f32 / (tail.len().max(1) as f32 / 48000.0);
        print!("{label}: {} samples, the last 3 s: peak {peak:.3}, {crossings_per_second:.0} Hz", received.len());
        // Where in what was sent is this? Then every sample from there.
        if peak > 0.0 {
            let key = &tail[..64.min(tail.len())];
            let from = sent_auxiliary.len().saturating_sub(48000 * 8);
            let at = (from..sent_auxiliary.len().saturating_sub(tail.len())).rev().find(|&offset| sent_auxiliary[offset..offset + 64] == *key);
            match at {
                Some(offset) => {
                    let bad = tail.iter().zip(&sent_auxiliary[offset..]).filter(|(received_sample, sent_sample)| received_sample != sent_sample).count();
                    print!("; the same samples as AUX {auxiliary_bus}, {bad} differ of {}", tail.len());
                }
                None => print!("; not the samples of AUX {auxiliary_bus}"),
            }
        }
        println!();
    }
}
