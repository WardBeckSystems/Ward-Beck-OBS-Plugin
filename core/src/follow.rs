// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Follows the ring of one Tap stream in shared memory, sample by sample.
//!
//! Why not the reader of `wbs-mxl`: that one resamples to the host's block, for a DAW (Digital Audio Workstation) that pulls. OBS (Open Broadcaster Software) is pushed and
//! takes a time with each block, so each sample goes to OBS as the console wrote it, with nothing between.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{fence, Ordering};

use memmap2::{Mmap, MmapOptions};
use wbs_mxl::{flow_at, FlowInformation, Layout, HEAD_INDEX_AT};

/// The most frames of one block. Why: the buffers of the caller are this long.
pub const MAXIMUM_BLOCK: usize = 4800;

/// Gives the folder of stream `id` in any domain under `base`. Why: the Tap's own streams and the plugins' streams are
/// in different domains, with different folder names.
pub fn find_directory(base: &Path, id: &str) -> Option<PathBuf> {
    if !crate::names::safe_id(id) {
        return None;
    }
    let home = base.join("domain-wbs-dmf-01").join(id);
    if home.join("flow_def.json").is_file() {
        return Some(home);
    }
    let mut domains: Vec<PathBuf> = fs::read_dir(base).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    domains.sort();
    domains.iter().flat_map(|domain| [domain.join(id), domain.join(format!("{id}.mxl-flow"))]).find(|path| path.join("flow_def.json").is_file())
}

/// One stream that is open.
pub struct Follow {
    pub flow: FlowInformation,
    header_map: Mmap,
    ring: Mmap,
    /// The ring position of the next frame to read.
    cursor: usize,
    /// The file of the ring, to see that the Tap made it again.
    inode: u64,
}

impl Follow {
    /// Opens the ring in `directory`, at the writer's position now.
    pub fn open(directory: &Path) -> io::Result<Follow> {
        let flow = flow_at(directory, "").ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no ring yet"))?;
        let (header_name, ring_name, header_length) = match flow.layout {
            Layout::TapRing => ("ring.header", "ring.data", 64),
            Layout::Continuous => ("data", "channels", 0xD0),
        };
        let (header_file, ring_file) = (File::open(directory.join(header_name))?, File::open(directory.join(ring_name))?);
        let need = flow.channels.checked_mul(flow.ring_length).and_then(|product| product.checked_mul(4)).filter(|product| *product > 0).ok_or(io::ErrorKind::InvalidData)?;
        if (ring_file.metadata()?.len() as usize) < need || (header_file.metadata()?.len() as usize) < header_length {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the ring is shorter than its header says"));
        }
        // SAFETY: read-only maps. The Tap and the plugins never shrink a ring file in place (they rename a new one).
        let (header_map, ring) = unsafe { (MmapOptions::new().len(header_length).map(&header_file)?, MmapOptions::new().len(need).map(&ring_file)?) };
        let mut follow = Follow { flow, header_map, ring, cursor: 0, inode: ring_file.metadata()?.ino() };
        follow.cursor = follow.head();
        Ok(follow)
    }

    /// Gives the position of the writer in the ring.
    fn head(&self) -> usize {
        // SAFETY: both offsets are inside the header map, whose length `open` checked.
        let raw = unsafe {
            match self.flow.layout {
                Layout::Continuous => std::ptr::read_volatile(self.header_map.as_ptr().add(HEAD_INDEX_AT) as *const u64),
                Layout::TapRing => std::ptr::read_volatile(self.header_map.as_ptr().add(8) as *const u32) as u64,
            }
        };
        fence(Ordering::Acquire);
        (raw % self.flow.ring_length as u64) as usize
    }

    /// Tells if the ring is still the one on disk. Why: after a Tap roll, the old map has no writer any more.
    pub fn current(&self) -> bool {
        let ring_name = match self.flow.layout {
            Layout::TapRing => "ring.data",
            Layout::Continuous => "channels",
        };
        fs::metadata(self.flow.directory.join(ring_name)).is_ok_and(|metadata| metadata.ino() == self.inode)
    }

    /// Copies the new frames of channels `first` … into `out` and gives their number (0: nothing new). At most
    /// [`MAXIMUM_BLOCK`] and the length of `out`. A reader that is more than half a second late goes to the newest audio.
    pub fn read(&mut self, first: usize, out: &mut [Vec<f32>]) -> usize {
        let ring_length = self.flow.ring_length;
        let head = self.head();
        let mut frame_count = (head + ring_length - self.cursor) % ring_length;
        let cap = out.iter().map(|channel_buffer| channel_buffer.len()).min().unwrap_or(0).min(MAXIMUM_BLOCK);
        if frame_count == 0 || cap == 0 {
            return 0;
        }
        if frame_count > (self.flow.rate as usize / 2).min(ring_length / 2) {
            frame_count = cap.min(frame_count);
            self.cursor = (head + ring_length - frame_count) % ring_length;
        }
        let frame_count = frame_count.min(cap);
        for (channel_offset, channel_out) in out.iter_mut().enumerate() {
            let channel = first + channel_offset;
            if channel >= self.flow.channels {
                channel_out[..frame_count].fill(0.0);
                continue;
            }
            for (frame_offset, sample) in channel_out[..frame_count].iter_mut().enumerate() {
                let at = (channel * ring_length + (self.cursor + frame_offset) % ring_length) * 4;
                *sample = f32::from_le_bytes([self.ring[at], self.ring[at + 1], self.ring[at + 2], self.ring[at + 3]]);
            }
        }
        self.cursor = (self.cursor + frame_count) % ring_length;
        frame_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wbs_mxl::{FlowSpecification, Writer};

    fn base(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wbs-obs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }
    fn flow_specification(id: &str) -> FlowSpecification {
        FlowSpecification { id: id.into(), label: "T".into(), description: String::new(), channels: 3, rate: 48000, ring_length: 4000, quantum: 64 }
    }

    #[test]
    fn every_sample_one_time_in_order_over_the_wrap() {
        let base_folder = base("order");
        let mut writer = Writer::create(&base_folder, &flow_specification("x-1")).unwrap();
        writer.set_clock_locked(false);
        let mut follow = Follow::open(&find_directory(&base_folder, "x-1").unwrap()).unwrap();
        let (mut sent, mut got) = (0u32, Vec::new());
        let mut out = vec![vec![0.0; 1000]; 2];
        for block_index in 0..60 {
            let frame_count = 100 + (block_index * 37) % 300;
            let channel_ramp = |channel: u32| (0..frame_count).map(|sample_index| (sent + sample_index) as f32 + channel as f32 * 1e6).collect::<Vec<f32>>();
            writer.write(&[&channel_ramp(0), &channel_ramp(1), &channel_ramp(2)]);
            sent += frame_count;
            let read_count = follow.read(1, &mut out);
            assert_eq!(read_count, frame_count as usize);
            for frame_index in 0..read_count {
                assert_eq!(out[1][frame_index] - out[0][frame_index], 1e6, "channels 2 and 3 side by side");
            }
            got.extend(out[0][..read_count].iter().map(|value| value - 1e6));
        }
        assert_eq!(follow.read(1, &mut out), 0, "nothing new");
        assert!(got.iter().enumerate().all(|(frame_index, value)| *value == frame_index as f32));
        let _ = fs::remove_dir_all(&base_folder);
    }

    #[test]
    fn the_tap_ring_too_and_a_new_ring_is_seen() {
        let base_folder = base("tap");
        let flow_folder = base_folder.join("domain-wbs-dmf-01/wbs-faders-aux");
        fs::create_dir_all(&flow_folder).unwrap();
        fs::write(flow_folder.join("flow_def.json"), r#"{"flow_id":"wbs-faders-aux","label":"FADERS AUX 1-4","channel_count":4,"unborn":true}"#).unwrap();
        assert!(Follow::open(&find_directory(&base_folder, "wbs-faders-aux").unwrap()).is_err(), "unborn: no ring yet");
        let mut header = vec![0u8; 64];
        header[..4].copy_from_slice(&wbs_mxl::TAP_MAGIC.to_le_bytes());
        header[44..48].copy_from_slice(&48000u32.to_le_bytes());
        header[48..52].copy_from_slice(&4u32.to_le_bytes());
        header[52..56].copy_from_slice(&100u32.to_le_bytes());
        fs::write(flow_folder.join("ring.header"), &header).unwrap();
        let data: Vec<u8> = (0..400).flat_map(|sample_index| (sample_index as f32).to_le_bytes()).collect();
        fs::write(flow_folder.join("ring.data"), &data).unwrap();
        let mut follow = Follow::open(&flow_folder).unwrap();
        {
            use std::os::unix::fs::FileExt;
            fs::OpenOptions::new().write(true).open(flow_folder.join("ring.header")).unwrap().write_all_at(&10u32.to_le_bytes(), 8).unwrap();
        }
        let mut out = vec![vec![0.0; 50]; 1];
        assert_eq!(follow.read(2, &mut out), 10);
        assert_eq!((out[0][0], out[0][9]), (200.0, 209.0), "AUX 3 is the third channel");
        assert!(follow.current());
        fs::write(flow_folder.join("new"), &data).unwrap();
        fs::rename(flow_folder.join("new"), flow_folder.join("ring.data")).unwrap();
        assert!(!follow.current());
        assert!(find_directory(&base_folder, "../x").is_none());
        let _ = fs::remove_dir_all(&base_folder);
    }
}
