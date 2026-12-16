// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Shows what the source "WBS TAP" offers on this machine, or follows one stream for 5 s. It only reads.
//!
//! Usage: look            the groups and their lines
//!        look <pick>     for example: look "wbs-faders-aux|2|1"

use std::time::{Duration, Instant};
use wbs_obs_core::{clock::BlockClock, follow, pick, tap};

fn main() {
    let base = wbs_mxl::shm_base();
    if let Some(p) = std::env::args().nth(1).and_then(|s| pick::Pick::parse(&s)) {
        println!("want: {}", tap::want(tap::TAP, &p.flow));
        std::thread::sleep(Duration::from_millis(500));
        let mut f = follow::find_dir(&base, &p.flow).and_then(|d| follow::Follow::open(&d).ok()).expect("no ring");
        let mut out = vec![vec![0.0; follow::MAX_BLOCK]; p.width(f.info.channels)];
        let (t0, mut clock, mut n, mut blocks, mut most) = (Instant::now(), BlockClock::new(f.info.rate), 0, 0, 0);
        let (mut last, mut step, mut peak) = (None::<(u64, usize)>, 0i64, 0.0f32);
        while t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
            let k = f.read(p.first, &mut out);
            if k > 0 {
                let ts = clock.stamp(1_000_000_000 + t0.elapsed().as_nanos() as u64, k);
                if let Some((l, m)) = last {
                    step = step.max((ts as i64 - l as i64 - m as i64 * 1_000_000_000 / f.info.rate as i64).abs());
                }
                last = Some((ts, k));
                (n, blocks, most) = (n + k, blocks + 1, most.max(k));
                peak = out.iter().flat_map(|c| &c[..k]).fold(peak, |a, b| a.max(b.abs()));
            }
        }
        println!("{} | {} ch | {:.0} frames/s in {blocks} blocks, the largest {most} | time steps within {:.2} ms | peak {peak:.4}", f.info.label, out.len(), n as f64 / t0.elapsed().as_secs_f64(), step as f64 / 1e6);
        return;
    }
    let v = pick::streams(&base);
    for g in pick::groups(&v) {
        let l = pick::lines(&v, &g);
        println!("{g} ({}): {}", l.len(), l.iter().take(22).map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "));
    }
}
