// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The console of the test (test/run.sh): writes a stand-in for the AUX bus (wbs-faders-aux, 4 channels, a tone of its
//! own on each), then compares what OBS sends back with what it wrote.
//!
//! Usage: console <seconds> <AUX that OBS plays, 1 … 4>

use std::collections::HashMap;
use std::time::{Duration, Instant};
use wbs_mxl::{shm_base, FlowSpec, Writer};
use wbs_obs_core::follow::{find_dir, Follow, MAX_BLOCK};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (secs, aux): (u64, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let base = shm_base();
    assert!(!base.starts_with("/dev/shm/mxl"), "set WBS_SHM_BASE: this is not for the live Tap");
    let spec = FlowSpec { id: "wbs-faders-aux".into(), label: "FADERS AUX 1-4".into(), description: String::new(), channels: 4, rate: 48000, ring_len: 0, quantum: 256 };
    let mut w = Writer::create(&base, &spec).unwrap();
    let tone = |c: usize, i: u64| ((i as f64 * (200.0 + 100.0 * c as f64) * std::f64::consts::TAU / 48000.0).sin() * 0.1 * (c + 1) as f64) as f32;
    let (t0, mut sent) = (Instant::now(), 0u64);
    let mut sent_aux: Vec<f32> = Vec::new();
    let mut seen: HashMap<String, (Option<Follow>, Vec<f32>, String)> = HashMap::new();
    let mut out = vec![vec![0.0f32; MAX_BLOCK]; 1];
    let mut looked = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        std::thread::sleep(Duration::from_millis(2));
        while sent + 256 <= t0.elapsed().as_millis() as u64 * 48 {
            let b: Vec<Vec<f32>> = (0..4).map(|c| (sent..sent + 256).map(|i| tone(c, i)).collect()).collect();
            w.write(&b.iter().map(|v| v.as_slice()).collect::<Vec<_>>());
            sent_aux.extend(&b[aux - 1]);
            sent += 256;
        }
        if looked.elapsed() > Duration::from_millis(500) {
            looked = Instant::now();
            for f in wbs_mxl::list_flows(&base).into_iter().filter(|f| f.label.starts_with("OBS ")) {
                let e = seen.entry(f.id.clone()).or_insert_with(|| (None, Vec::new(), String::new()));
                if e.2 != f.label {
                    println!("{:6.1} s  {} ({} ch, {} Hz)", t0.elapsed().as_secs_f32(), f.label, f.channels, f.rate);
                    e.2 = f.label.clone();
                }
                if e.0.is_none() {
                    e.0 = find_dir(&base, &f.id).and_then(|d| Follow::open(&d).ok());
                }
            }
        }
        for (f, v, _) in seen.values_mut() {
            if let Some(f) = f {
                let n = f.read(0, &mut out);
                v.extend(&out[0][..n]);
            }
        }
    }
    let mut all: Vec<_> = seen.values().collect();
    all.sort_by(|a, b| a.2.cmp(&b.2));
    for (_, v, label) in all {
        let tail = &v[v.len().saturating_sub(48000 * 3)..];
        let peak = tail.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let hz = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (tail.len().max(1) as f32 / 48000.0);
        print!("{label}: {} samples, the last 3 s: peak {peak:.3}, {hz:.0} Hz", v.len());
        // Where in what was sent is this? Then every sample from there.
        if peak > 0.0 {
            let key = &tail[..64.min(tail.len())];
            let from = sent_aux.len().saturating_sub(48000 * 8);
            let at = (from..sent_aux.len().saturating_sub(tail.len())).rev().find(|&i| sent_aux[i..i + 64] == *key);
            match at {
                Some(i) => {
                    let bad = tail.iter().zip(&sent_aux[i..]).filter(|(a, b)| a != b).count();
                    print!("; the same samples as AUX {aux}, {bad} differ of {}", tail.len());
                }
                None => print!("; not the samples of AUX {aux}"),
            }
        }
        println!();
    }
}
