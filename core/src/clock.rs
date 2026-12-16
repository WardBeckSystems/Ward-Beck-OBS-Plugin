// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The time of each block on the clock of OBS.
//!
//! Why: a block is seen up to one poll after the Tap wrote it. The time of the look jitters, the audio does not. This
//! counts the samples, and moves the count only toward the earliest looks, which are the nearest to the truth.

/// Nanoseconds that the count can be wrong before it starts again from the clock. Why: after a stop or a Tap roll the
/// old count means nothing. OBS itself puts the audio back in place when the time moves more than 70 ms.
const RESTART_NS: i64 = 100_000_000;
/// The time between two corrections. Why: in one second, at least one look comes directly after a write.
const WINDOW_NS: u64 = 1_000_000_000;

#[derive(Debug)]
pub struct BlockClock {
    rate: u64,
    /// The count: the time at which the next sample starts (None: no block yet).
    next: Option<u64>,
    /// The smallest error of the count in this window, in ns, and the start of the window.
    least: i64,
    since: u64,
}

impl BlockClock {
    pub fn new(rate: u32) -> Self {
        BlockClock { rate: rate.max(1) as u64, next: None, least: i64::MAX, since: 0 }
    }

    /// Forgets the count. Why: the stream was lost, or another one was picked.
    pub fn reset(&mut self) {
        self.next = None;
    }

    /// Gives the time of the first sample of a block of `frames` that was complete at `now` (ns).
    pub fn stamp(&mut self, now: u64, frames: usize) -> u64 {
        let len = frames as u64 * 1_000_000_000 / self.rate;
        let seen = now.saturating_sub(len);
        let start = match self.next {
            Some(n) if (seen as i64 - n as i64).abs() < RESTART_NS => n,
            _ => {
                self.least = i64::MAX;
                self.since = now;
                seen
            }
        };
        self.least = self.least.min(seen as i64 - start as i64);
        let mut next = start + len;
        if now.saturating_sub(self.since) >= WINDOW_NS {
            // A tenth of the error each second: too slow to hear, fast enough for any sound card's clock.
            next = next.saturating_add_signed(self.least / 10);
            self.least = i64::MAX;
            self.since = now;
        }
        self.next = Some(next);
        start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_of_the_look_does_not_reach_the_time() {
        let mut c = BlockClock::new(48000);
        let t0 = 5_000_000_000u64;
        let mut last = 0;
        for i in 0..6000u64 {
            let wrote = t0 + i * 10_000_000;
            let look = wrote + (i * 7919 % 5) * 1_000_000; // 0 … 4 ms late
            let ts = c.stamp(look, 480);
            if i > 0 {
                assert!((ts as i64 - last as i64 - 10_000_000).abs() <= 400_000, "block {i}: step {}", ts - last);
            }
            last = ts;
        }
        let truth = t0 + 5999 * 10_000_000 - 10_000_000;
        assert!((last as i64 - truth as i64).abs() < 1_000_000, "off by {}", last as i64 - truth as i64);
    }

    #[test]
    fn a_slow_writer_is_followed_and_a_stop_starts_again() {
        let mut c = BlockClock::new(48000);
        let mut now = 1_000_000_000u64;
        for _ in 0..60_000 {
            now += 10_002_000; // 200 ppm slow
            let ts = c.stamp(now, 480);
            assert!((now - 10_000_000).abs_diff(ts) < 4_000_000, "off by {}", (now - 10_000_000).abs_diff(ts));
        }
        now += 3_000_000_000;
        assert_eq!(c.stamp(now, 480), now - 10_000_000);
    }
}
