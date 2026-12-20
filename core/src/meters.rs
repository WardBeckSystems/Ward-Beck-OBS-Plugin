// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Ballistics and metering DSP for the Ward-Beck Systems XTM-4 Meter Bridge:
//! - M405 Extended Range VU Meter (ANSI C16.5-1942 2nd-order bilinear biquad)
//! - M433/M434 Peak Programme Meter (IEC 60268-10 quasi-peak: Type II BBC, DIN, Nordic N9, Fast Peak)
//! - Stereo Phase Correlation (8-LED 0°..180° indicator)
//! - Dynamic Range / Crest Factor (`PPM - VU`)
//! - POD-22 Extended 57-Segment Stereo LED Bargraph (-100 dB .. PK)

use std::f64::consts::PI;

/// ANSI C16.5 classic amber movement (300 ms to 99%, slight overshoot): f0 = 2.16 Hz, zeta = 0.815.
pub const VU_F0_HZ: f64 = 2.16;
pub const VU_ZETA: f64 = 0.815;

/// VU average scale factor calibrated so a -18 dBFS sine wave settles at 0.000 VU (p = 10^(-3/20) = 0.70795).
pub const VU_K_AVG: f64 = 8.8458296;

/// PPM reference offset so a -18 dBFS sine wave reads 0 dB relative (-8 dB "R" vertical on the M433/M434 dial).
pub const PPM_REFERENCE_OFFSET_DB: f64 = 18.465;

/// Extended POD-22 bargraph segment thresholds in dB relative to 0 VU (-18 dBFS).
pub const POD22_THRESHOLDS: [f32; 57] = [
    -100.0, -90.0, -80.0, -70.0, -60.0, -55.0, -50.0, -45.0,
     -42.0, -36.0, -32.0, -28.0, -26.0, -24.0, -22.0, -20.0, -18.0, -16.0,
     -15.0, -14.0, -13.0, -12.0, -11.0, -10.0,  -9.0,  -8.0,  -7.0,  -6.0,
      -5.0,  -4.0,  -3.0,  -2.0,  -1.0,   0.0,   1.0,   2.0,   3.0,   4.0,
       5.0,   6.0,   7.0,   8.0,   9.0,  10.0,  11.0,  12.0,  13.0,  14.0,
      15.0,  16.0,  17.0,  18.0,  19.0,  20.0,  21.0,  22.0,  24.0,
];

/// Extended POD-22 bargraph labels matching `POD22.WBSps.ca/web/pod22/scale.ts`.
pub const POD22_LABELS: [&str; 57] = [
    "-100", "-90", "-80", "-70", "-60", "-55", "-50", "-45",
      "PR", "-36", "-32", "-28", "-26", "-24", "-22", "-20", "-18", "-16",
     "-15", "-14", "-13", "-12", "-11", "-10",  "-9",  "-8",  "-7",  "-6",
      "-5",  "-4",  "-3",  "-2",  "-1",   "0",  "+1",  "+2",  "+3",  "+4",
      "+5",  "+6",  "+7",  "+8",  "+9", "+10", "+11", "+12", "+13", "+14",
     "+15", "+16", "+17", "+18", "+19", "+20", "+21", "+22",  "PK",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PpmStandard {
    /// WBS M433/M434 & BBC BS 4297 / IEC Type II (10 ms attack, 2.8 s / 24 dB decay).
    Type2Bbc,
    /// DIN 45406 Type I (10 ms attack, 1.5 s / 20 dB decay).
    Type1Din,
    /// Nordic N9 (5 ms attack, 2.0 s / 20 dB decay).
    NordicN9,
    /// Fast digital quasi-peak (1 ms attack, 1.0 s / 20 dB decay).
    FastPeak,
}

impl PpmStandard {
    pub fn parse(s: &str) -> Self {
        match s {
            "type1" | "din" => Self::Type1Din,
            "nordic" => Self::NordicN9,
            "fast_peak" | "fast" => Self::FastPeak,
            _ => Self::Type2Bbc,
        }
    }

    pub fn attack_s(self) -> f64 {
        match self {
            Self::Type2Bbc | Self::Type1Din => 0.010,
            Self::NordicN9 => 0.005,
            Self::FastPeak => 0.001,
        }
    }

    pub fn tau_decay_s(self) -> f64 {
        let ln10 = std::f64::consts::LN_10;
        match self {
            Self::Type2Bbc => (20.0 * 2.8) / (24.0 * ln10),
            Self::Type1Din => 1.5 / ln10,
            Self::NordicN9 => 2.0 / ln10,
            Self::FastPeak => 1.0 / ln10,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct VuChannel {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
    pos: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct PpmChannel {
    env: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Pod22Channel {
    env: f64,
    peak_hold_env: f64,
    peak_hold_frames: u32,
}

/// Snapshot of all meter readings ready for rendering one video frame.
#[derive(Clone, Copy, Debug)]
pub struct MeterSnapshot {
    /// Left/Right VU needle angle in degrees from vertical (-45° left .. +45° right).
    pub vu_angle_l: f32,
    pub vu_angle_r: f32,
    /// Left/Right PPM needle angle in degrees from vertical (-45° at -20 dB .. 0° at -8 dB 'R' .. +45° at +4 dB .. +52.5° at +6 dB).
    pub ppm_angle_l: f32,
    pub ppm_angle_r: f32,
    /// Left/Right VU readings in dB (0.0 = 0 VU).
    pub vu_db_l: f32,
    pub vu_db_r: f32,
    /// Left/Right PPM readings in dB relative (0.0 = -8 dB 'R' on M433 dial).
    pub ppm_db_l: f32,
    pub ppm_db_r: f32,
    /// Stereo phase correlation in [-1.0, +1.0] (+1.0 = 0° in-phase, -1.0 = 180° inverted).
    pub correlation: f32,
    /// True when measurable audio is present (for lighting phase LEDs).
    pub signal_present: bool,
    /// Smoothed crest / dynamic range estimate in dB (PPM - VU), clamped for the DR dial.
    pub dr_db: f32,
    /// Highest lit POD-22 segment index (0..56), or -1 if off.
    pub pod22_bar_l: i32,
    pub pod22_bar_r: i32,
    /// Peak-hold LED index (0..56), or -1 if off.
    pub pod22_peak_l: i32,
    pub pod22_peak_r: i32,
}

impl Default for MeterSnapshot {
    fn default() -> Self {
        Self {
            vu_angle_l: -45.0,
            vu_angle_r: -45.0,
            ppm_angle_l: -50.4,
            ppm_angle_r: -50.4,
            vu_db_l: f32::NEG_INFINITY,
            vu_db_r: f32::NEG_INFINITY,
            ppm_db_l: f32::NEG_INFINITY,
            ppm_db_r: f32::NEG_INFINITY,
            correlation: 1.0,
            signal_present: false,
            dr_db: 0.0,
            pod22_bar_l: -1,
            pod22_bar_r: -1,
            pod22_peak_l: -1,
            pod22_peak_r: -1,
        }
    }
}

/// Converts a VU level in dB to movement fraction (0 VU = 10^(-3/20) ≈ 0.708).
pub fn vu_frac(db: f64) -> f64 {
    10.0_f64.powf((db - 3.0) / 20.0)
}

/// Converts VU movement fraction to needle angle in degrees (-45° .. +45° nominal, stops at -47.7° .. +52.2°).
pub fn vu_angle_deg(pos: f64) -> f32 {
    (-45.0 + 90.0 * pos.clamp(-0.03, 1.08)) as f32
}

/// Converts relative PPM dB (-12 .. +12 dB -> 0.0 .. 1.0, +14 dB -> +6 dB dial warn end) to angle in degrees.
pub fn ppm_angle_deg(ppm_db: f64) -> f32 {
    let frac = if !ppm_db.is_finite() {
        -0.12
    } else if ppm_db >= -12.0 {
        (ppm_db + 12.0) / 24.0
    } else {
        -0.12 * (1.0 - 10.0_f64.powf((ppm_db + 12.0) / 20.0))
    };
    (-45.0 + 90.0 * frac.clamp(-0.13, 1.0833)) as f32
}

/// Converts M433/M434 dial dB (-20 .. +6) to angle in degrees (-45° at -20, 0° at -8, +45° at +4, +52.5° at +6).
pub fn wbs_ppm_dial_angle_deg(dial_db: f64) -> f32 {
    let frac = (dial_db + 20.0) / 24.0;
    (-45.0 + 90.0 * frac.clamp(-0.13, 1.0833)) as f32
}

pub fn pod22_segment_index(db: f32) -> i32 {
    if !db.is_finite() || db < -110.0 {
        return -1;
    }
    let mut reached = -1;
    for (idx, &thresh) in POD22_THRESHOLDS.iter().enumerate() {
        if db >= thresh {
            reached = idx as i32;
        } else {
            break;
        }
    }
    reached
}

/// Real-time stereo metering engine matching the XTM-4 math.
pub struct MeterBridgeDsp {
    sample_rate: u32,
    ppm_standard: PpmStandard,
    /// Calibration offset in dB (0.0 for -18 dBFS = 0 VU; +2.0 for -20 dBFS = 0 VU).
    ref_trim_db: f64,
    ref_linear_gain: f64,

    // ANSI C16.5 VU biquad coefficients
    vu_b0: f64,
    vu_b1: f64,
    vu_b2: f64,
    vu_a1: f64,
    vu_a2: f64,

    // IEC 60268-10 PPM envelope coefficients
    ppm_att: f64,
    ppm_dec: f64,

    // POD-22 bargraph fast-peak + decay coefficients
    pod_att: f64,
    pod_dec: f64,
    pod_peak_dec: f64,
    pod_hold_samples: u32,

    // Correlation smoother
    corr_alpha: f64,
    corr_lr: f64,
    corr_ll: f64,
    corr_rr: f64,

    // Smoothed DR (PPM - VU)
    dr_smooth: f64,

    vu: [VuChannel; 2],
    ppm: [PpmChannel; 2],
    pod: [Pod22Channel; 2],
}

impl MeterBridgeDsp {
    pub fn new(sample_rate: u32, ppm_standard: PpmStandard, ref_zero_vu_dbfs: f64) -> Self {
        let mut dsp = Self {
            sample_rate: sample_rate.max(8000),
            ppm_standard,
            ref_trim_db: -18.0 - ref_zero_vu_dbfs,
            ref_linear_gain: 1.0,
            vu_b0: 0.0,
            vu_b1: 0.0,
            vu_b2: 0.0,
            vu_a1: 0.0,
            vu_a2: 0.0,
            ppm_att: 0.0,
            ppm_dec: 0.0,
            pod_att: 0.0,
            pod_dec: 0.0,
            pod_peak_dec: 0.0,
            pod_hold_samples: 0,
            corr_alpha: 0.0,
            corr_lr: 0.0,
            corr_ll: 0.0,
            corr_rr: 0.0,
            dr_smooth: 0.0,
            vu: [VuChannel::default(); 2],
            ppm: [PpmChannel::default(); 2],
            pod: [Pod22Channel::default(); 2],
        };
        dsp.recompute();
        dsp
    }

    pub fn reconfigure(&mut self, sample_rate: u32, ppm_standard: PpmStandard, ref_zero_vu_dbfs: f64) {
        let sr = sample_rate.max(8000);
        let trim = -18.0 - ref_zero_vu_dbfs;
        if sr != self.sample_rate || ppm_standard != self.ppm_standard || (trim - self.ref_trim_db).abs() > 1e-6 {
            self.sample_rate = sr;
            self.ppm_standard = ppm_standard;
            self.ref_trim_db = trim;
            self.recompute();
        }
    }

    fn recompute(&mut self) {
        let fs = self.sample_rate as f64;
        self.ref_linear_gain = 10.0_f64.powf(self.ref_trim_db / 20.0);

        // Bilinear transform of H(s) = w0^2 / (s^2 + 2*zeta*w0*s + w0^2)
        let k = 2.0 * fs;
        let w0 = 2.0 * PI * VU_F0_HZ;
        let d0 = k * k + 2.0 * VU_ZETA * w0 * k + w0 * w0;
        self.vu_b0 = (w0 * w0) / d0;
        self.vu_b1 = (2.0 * w0 * w0) / d0;
        self.vu_b2 = self.vu_b0;
        self.vu_a1 = (2.0 * (w0 * w0 - k * k)) / d0;
        self.vu_a2 = (k * k - 2.0 * VU_ZETA * w0 * k + w0 * w0) / d0;

        // PPM quasi-peak
        self.ppm_att = 1.0 - (-1.0 / (self.ppm_standard.attack_s() * fs)).exp();
        self.ppm_dec = (-1.0 / (self.ppm_standard.tau_decay_s() * fs)).exp();

        // POD-22 bargraph (fast 1 ms attack, Type 2 3.0 s / 24 dB decay, 1.5 s peak hold)
        let pod_tau = (20.0 * 3.0) / (24.0 * std::f64::consts::LN_10);
        self.pod_att = 1.0 - (-1.0 / (0.001 * fs)).exp();
        self.pod_dec = (-1.0 / (pod_tau * fs)).exp();
        self.pod_peak_dec = (-1.0 / (1.2 * fs)).exp();
        self.pod_hold_samples = (1.5 * fs) as u32;

        // Stereo correlation (~150 ms time constant)
        self.corr_alpha = 1.0 - (-1.0 / (0.15 * fs)).exp();
    }

    /// Processes a block of stereo samples (pass the same slice for L and R on mono streams).
    pub fn process_stereo(&mut self, left: &[f32], right: &[f32]) {
        let frames = left.len().min(right.len());
        let vu_scale = VU_K_AVG * self.ref_linear_gain;

        for i in 0..frames {
            let l = if left[i].is_finite() { left[i] as f64 } else { 0.0 };
            let r = if right[i].is_finite() { right[i] as f64 } else { 0.0 };
            let abs_l = l.abs();
            let abs_r = r.abs();

            // VU biquad (full-wave rectified, calibrated)
            for (ch, abs_s) in self.vu.iter_mut().zip([abs_l, abs_r]) {
                let x = abs_s * vu_scale;
                let y = self.vu_b0 * x + self.vu_b1 * ch.x1 + self.vu_b2 * ch.x2
                    - self.vu_a1 * ch.y1 - self.vu_a2 * ch.y2;
                ch.x2 = ch.x1;
                ch.x1 = x;
                ch.y2 = ch.y1;
                ch.y1 = y;
                ch.pos = y.clamp(-0.03, 1.15);
            }

            // PPM quasi-peak envelope
            for (ch, abs_s) in self.ppm.iter_mut().zip([abs_l, abs_r]) {
                if abs_s > ch.env {
                    ch.env += (abs_s - ch.env) * self.ppm_att;
                } else {
                    ch.env *= self.ppm_dec;
                }
            }

            // POD-22 bargraph + peak hold
            for (ch, abs_s) in self.pod.iter_mut().zip([abs_l, abs_r]) {
                if abs_s > ch.env {
                    ch.env += (abs_s - ch.env) * self.pod_att;
                } else {
                    ch.env *= self.pod_dec;
                }
                if abs_s >= ch.peak_hold_env {
                    ch.peak_hold_env = abs_s;
                    ch.peak_hold_frames = self.pod_hold_samples;
                } else if ch.peak_hold_frames > 0 {
                    ch.peak_hold_frames -= 1;
                } else {
                    ch.peak_hold_env *= self.pod_peak_dec;
                }
            }

            // Stereo phase correlation
            let a = self.corr_alpha;
            self.corr_lr += a * (l * r - self.corr_lr);
            self.corr_ll += a * (l * l - self.corr_ll);
            self.corr_rr += a * (r * r - self.corr_rr);
        }

        // Update smoothed DR (crest factor = PPM - VU) once per block
        let snap_vu = self.vu_db(0).max(self.vu_db(1));
        let snap_ppm = self.ppm_db(0).max(self.ppm_db(1));
        if snap_vu.is_finite() && snap_ppm.is_finite() {
            let inst_dr = (snap_ppm - snap_vu).clamp(-10.0, 30.0);
            self.dr_smooth += 0.08 * (inst_dr - self.dr_smooth);
        } else {
            self.dr_smooth *= 0.94;
        }
    }

    /// Feeds silence so needles and bargraph decay gracefully when no audio frames arrive.
    pub fn decay_silence(&mut self, frames: usize) {
        let zeros = [0.0f32; 256];
        let mut left = frames;
        while left > 0 {
            let n = left.min(zeros.len());
            self.process_stereo(&zeros[..n], &zeros[..n]);
            left -= n;
        }
    }

    fn vu_db(&self, ch: usize) -> f64 {
        let p = self.vu[ch].pos;
        if p > 0.005 { 20.0 * p.log10() + 3.0 } else { f64::NEG_INFINITY }
    }

    fn ppm_db(&self, ch: usize) -> f64 {
        let e = self.ppm[ch].env;
        if e > 1e-6 {
            20.0 * e.log10() + PPM_REFERENCE_OFFSET_DB + self.ref_trim_db
        } else {
            f64::NEG_INFINITY
        }
    }

    fn pod_db(&self, env: f64) -> f32 {
        if env > 1e-7 {
            (20.0 * env.log10() + 18.0 + self.ref_trim_db) as f32
        } else {
            f32::NEG_INFINITY
        }
    }

    pub fn snapshot(&self) -> MeterSnapshot {
        let vu_db_l = self.vu_db(0);
        let vu_db_r = self.vu_db(1);
        let ppm_db_l = self.ppm_db(0);
        let ppm_db_r = self.ppm_db(1);

        let denom = (self.corr_ll * self.corr_rr).sqrt();
        let signal_present = denom > 1e-8;
        let correlation = if signal_present {
            (self.corr_lr / denom).clamp(-1.0, 1.0) as f32
        } else {
            1.0
        };

        let pod_l = self.pod_db(self.pod[0].env);
        let pod_r = self.pod_db(self.pod[1].env);
        let peak_l = self.pod_db(self.pod[0].peak_hold_env);
        let peak_r = self.pod_db(self.pod[1].peak_hold_env);

        MeterSnapshot {
            vu_angle_l: vu_angle_deg(self.vu[0].pos),
            vu_angle_r: vu_angle_deg(self.vu[1].pos),
            ppm_angle_l: ppm_angle_deg(ppm_db_l),
            ppm_angle_r: ppm_angle_deg(ppm_db_r),
            vu_db_l: vu_db_l as f32,
            vu_db_r: vu_db_r as f32,
            ppm_db_l: ppm_db_l as f32,
            ppm_db_r: ppm_db_r as f32,
            correlation,
            signal_present,
            dr_db: self.dr_smooth as f32,
            pod22_bar_l: pod22_segment_index(pod_l),
            pod22_bar_r: pod22_segment_index(pod_r),
            pod22_peak_l: pod22_segment_index(peak_l),
            pod22_peak_r: pod22_segment_index(peak_r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_minus_18_dbfs_sine_hits_zero_vu_and_center_ppm() {
        let fs = 48000u32;
        let mut dsp = MeterBridgeDsp::new(fs, PpmStandard::Type2Bbc, -18.0);
        // XTM-4 POD-33 reference: -18 dBFS sine wave (peak amplitude = 10^(-18/20) = 0.12589).
        let peak = 10.0_f64.powf(-18.0 / 20.0);
        let mut buf = vec![0.0f32; 48000];
        for (i, s) in buf.iter_mut().enumerate() {
            *s = (peak * (2.0 * PI * 1000.0 * i as f64 / fs as f64).sin()) as f32;
        }
        dsp.process_stereo(&buf, &buf);
        let snap = dsp.snapshot();
        // 0 VU sits at 0.00 VU and PPM sits near 0.00 dB relative (-8 dB 'R' vertical on M433 dial).
        assert!(snap.vu_db_l.abs() < 0.2, "vu_db_l={}", snap.vu_db_l);
        assert!(snap.ppm_db_l.abs() < 0.8, "ppm_db_l={}", snap.ppm_db_l);
        assert!(snap.correlation > 0.99, "corr={}", snap.correlation);
        assert!(snap.pod22_bar_l >= 32, "pod22_bar_l={}", snap.pod22_bar_l);
    }

    #[test]
    fn inverted_phase_gives_negative_correlation() {
        let fs = 48000u32;
        let mut dsp = MeterBridgeDsp::new(fs, PpmStandard::Type2Bbc, -18.0);
        let mut l = vec![0.0f32; 24000];
        let mut r = vec![0.0f32; 24000];
        for i in 0..l.len() {
            let v = (0.15 * (2.0 * PI * 440.0 * i as f64 / fs as f64).sin()) as f32;
            l[i] = v;
            r[i] = -v;
        }
        dsp.process_stereo(&l, &r);
        let snap = dsp.snapshot();
        assert!(snap.signal_present);
        assert!(snap.correlation < -0.98, "corr={}", snap.correlation);
    }
}
