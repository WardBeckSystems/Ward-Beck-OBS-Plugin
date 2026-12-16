// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Follows the ring of one Tap stream in shared memory, sample by sample.
//!
//! Why not the reader of `wbs-mxl`: that one resamples to the host's block, for a DAW that pulls. OBS is pushed and
//! takes a time with each block, so each sample goes to OBS as the console wrote it, with nothing between.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{fence, Ordering};

use memmap2::{Mmap, MmapOptions};
use wbs_mxl::{flow_at, FlowInfo, Layout, HEAD_INDEX_AT};

/// The most frames of one block. Why: the buffers of the caller are this long.
pub const MAX_BLOCK: usize = 4800;

/// Gives the folder of stream `id` in any domain under `base`. Why: the Tap's own streams and the plugins' streams are
/// in different domains, with different folder names.
pub fn find_dir(base: &Path, id: &str) -> Option<PathBuf> {
    if !crate::names::safe_id(id) {
        return None;
    }
    let home = base.join("domain-wbs-dmf-01").join(id);
    if home.join("flow_def.json").is_file() {
        return Some(home);
    }
    let mut doms: Vec<PathBuf> = fs::read_dir(base).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    doms.sort();
    doms.iter().flat_map(|d| [d.join(id), d.join(format!("{id}.mxl-flow"))]).find(|p| p.join("flow_def.json").is_file())
}

/// One stream that is open.
pub struct Follow {
    pub info: FlowInfo,
    hdr: Mmap,
    ring: Mmap,
    /// The ring position of the next frame to read.
    cur: usize,
    /// The file of the ring, to see that the Tap made it again.
    inode: u64,
}

impl Follow {
    /// Opens the ring in `dir`, at the writer's position now.
    pub fn open(dir: &Path) -> io::Result<Follow> {
        let info = flow_at(dir, "").ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no ring yet"))?;
        let (h, r, hlen) = match info.layout {
            Layout::TapRing => ("ring.header", "ring.data", 64),
            Layout::Continuous => ("data", "channels", 0xD0),
        };
        let (hf, rf) = (File::open(dir.join(h))?, File::open(dir.join(r))?);
        let need = info.channels.checked_mul(info.ring_len).and_then(|n| n.checked_mul(4)).filter(|n| *n > 0).ok_or(io::ErrorKind::InvalidData)?;
        if (rf.metadata()?.len() as usize) < need || (hf.metadata()?.len() as usize) < hlen {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the ring is shorter than its header says"));
        }
        // SAFETY: read-only maps. The Tap and the plugins never shrink a ring file in place (they rename a new one).
        let (hdr, ring) = unsafe { (MmapOptions::new().len(hlen).map(&hf)?, MmapOptions::new().len(need).map(&rf)?) };
        let mut f = Follow { info, hdr, ring, cur: 0, inode: rf.metadata()?.ino() };
        f.cur = f.head();
        Ok(f)
    }

    /// Gives the position of the writer in the ring.
    fn head(&self) -> usize {
        // SAFETY: both offsets are inside the header map, whose length `open` checked.
        let raw = unsafe {
            match self.info.layout {
                Layout::Continuous => std::ptr::read_volatile(self.hdr.as_ptr().add(HEAD_INDEX_AT) as *const u64),
                Layout::TapRing => std::ptr::read_volatile(self.hdr.as_ptr().add(8) as *const u32) as u64,
            }
        };
        fence(Ordering::Acquire);
        (raw % self.info.ring_len as u64) as usize
    }

    /// Tells if the ring is still the one on disk. Why: after a Tap roll, the old map has no writer any more.
    pub fn current(&self) -> bool {
        let r = match self.info.layout {
            Layout::TapRing => "ring.data",
            Layout::Continuous => "channels",
        };
        fs::metadata(self.info.dir.join(r)).is_ok_and(|m| m.ino() == self.inode)
    }

    /// Copies the new frames of channels `first` … into `out` and gives their number (0: nothing new). At most
    /// [`MAX_BLOCK`] and the length of `out`. A reader that is more than half a second late goes to the newest audio.
    pub fn read(&mut self, first: usize, out: &mut [Vec<f32>]) -> usize {
        let len = self.info.ring_len;
        let head = self.head();
        let mut n = (head + len - self.cur) % len;
        let cap = out.iter().map(|c| c.len()).min().unwrap_or(0).min(MAX_BLOCK);
        if n == 0 || cap == 0 {
            return 0;
        }
        if n > (self.info.rate as usize / 2).min(len / 2) {
            n = cap.min(n);
            self.cur = (head + len - n) % len;
        }
        let n = n.min(cap);
        for (k, o) in out.iter_mut().enumerate() {
            let c = first + k;
            if c >= self.info.channels {
                o[..n].fill(0.0);
                continue;
            }
            for (i, s) in o[..n].iter_mut().enumerate() {
                let at = (c * len + (self.cur + i) % len) * 4;
                *s = f32::from_le_bytes([self.ring[at], self.ring[at + 1], self.ring[at + 2], self.ring[at + 3]]);
            }
        }
        self.cur = (self.cur + n) % len;
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wbs_mxl::{FlowSpec, Writer};

    fn base(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wbs-obs-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn spec(id: &str) -> FlowSpec {
        FlowSpec { id: id.into(), label: "T".into(), description: String::new(), channels: 3, rate: 48000, ring_len: 4000, quantum: 64 }
    }

    #[test]
    fn every_sample_one_time_in_order_over_the_wrap() {
        let b = base("order");
        let mut w = Writer::create(&b, &spec("x-1")).unwrap();
        w.set_clock_locked(false);
        let mut f = Follow::open(&find_dir(&b, "x-1").unwrap()).unwrap();
        let (mut sent, mut got) = (0u32, Vec::new());
        let mut out = vec![vec![0.0; 1000]; 2];
        for k in 0..60 {
            let n = 100 + (k * 37) % 300;
            let ch = |c: u32| (0..n).map(|i| (sent + i) as f32 + c as f32 * 1e6).collect::<Vec<f32>>();
            w.write(&[&ch(0), &ch(1), &ch(2)]);
            sent += n;
            let r = f.read(1, &mut out);
            assert_eq!(r, n as usize);
            for i in 0..r {
                assert_eq!(out[1][i] - out[0][i], 1e6, "channels 2 and 3 side by side");
            }
            got.extend(out[0][..r].iter().map(|v| v - 1e6));
        }
        assert_eq!(f.read(1, &mut out), 0, "nothing new");
        assert!(got.iter().enumerate().all(|(i, v)| *v == i as f32));
        let _ = fs::remove_dir_all(&b);
    }

    #[test]
    fn the_tap_ring_too_and_a_new_ring_is_seen() {
        let b = base("tap");
        let d = b.join("domain-wbs-dmf-01/wbs-faders-aux");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("flow_def.json"), r#"{"flow_id":"wbs-faders-aux","label":"FADERS AUX 1-4","channel_count":4,"unborn":true}"#).unwrap();
        assert!(Follow::open(&find_dir(&b, "wbs-faders-aux").unwrap()).is_err(), "unborn: no ring yet");
        let mut h = vec![0u8; 64];
        h[..4].copy_from_slice(&wbs_mxl::TAP_MAGIC.to_le_bytes());
        h[44..48].copy_from_slice(&48000u32.to_le_bytes());
        h[48..52].copy_from_slice(&4u32.to_le_bytes());
        h[52..56].copy_from_slice(&100u32.to_le_bytes());
        fs::write(d.join("ring.header"), &h).unwrap();
        let data: Vec<u8> = (0..400).flat_map(|i| (i as f32).to_le_bytes()).collect();
        fs::write(d.join("ring.data"), &data).unwrap();
        let mut f = Follow::open(&d).unwrap();
        {
            use std::os::unix::fs::FileExt;
            fs::OpenOptions::new().write(true).open(d.join("ring.header")).unwrap().write_all_at(&10u32.to_le_bytes(), 8).unwrap();
        }
        let mut out = vec![vec![0.0; 50]; 1];
        assert_eq!(f.read(2, &mut out), 10);
        assert_eq!((out[0][0], out[0][9]), (200.0, 209.0), "AUX 3 is the third channel");
        assert!(f.current());
        fs::write(d.join("new"), &data).unwrap();
        fs::rename(d.join("new"), d.join("ring.data")).unwrap();
        assert!(!f.current());
        assert!(find_dir(&b, "../x").is_none());
        let _ = fs::remove_dir_all(&b);
    }
}
