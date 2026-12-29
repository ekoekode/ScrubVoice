use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// Thread-safe state shared between the audio thread and the egui UI
/// for Capture-on-Play `Analyze` mode.
#[derive(Debug)]
pub struct CaptureShared {
    pub captured_samples: AtomicUsize,
    pub max_samples: AtomicUsize,
    pub sample_rate: AtomicU32,
    pub is_recording: AtomicBool,
    pub clear_requested: AtomicBool,
    pub separate_requested: AtomicBool,
    pub separate_status: AtomicU32, // 0=idle, 1=ready, 2=running, 3=done (placeholder)
}

impl Default for CaptureShared {
    fn default() -> Self {
        Self {
            captured_samples: AtomicUsize::new(0),
            max_samples: AtomicUsize::new(48_000 * 30),
            sample_rate: AtomicU32::new(48_000),
            is_recording: AtomicBool::new(false),
            clear_requested: AtomicBool::new(false),
            separate_requested: AtomicBool::new(false),
            separate_status: AtomicU32::new(0),
        }
    }
}

impl CaptureShared {
    pub fn captured_seconds(&self) -> f32 {
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as f32;
        self.captured_samples.load(Ordering::Relaxed) as f32 / sr
    }

    pub fn max_seconds(&self) -> f32 {
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as f32;
        self.max_samples.load(Ordering::Relaxed) as f32 / sr
    }
}

/// Real-time-safe mono capture buffer that records ONLY while `playing` is true,
/// pausing automatically on stop/seek and appending across timeline positions.
pub struct CaptureBuffer {
    mono: Vec<f32>,
    write_pos: usize,
    sample_rate: f32,
    shared: Arc<CaptureShared>,
}

impl CaptureBuffer {
    pub fn new(sample_rate: f32, max_seconds: f32, shared: Arc<CaptureShared>) -> Self {
        let max_samples = (sample_rate * max_seconds).round().max(1.0) as usize;
        shared.max_samples.store(max_samples, Ordering::Relaxed);
        shared.sample_rate.store(sample_rate.round().max(1.0) as u32, Ordering::Relaxed);
        Self {
            mono: vec![0.0; max_samples],
            write_pos: 0,
            sample_rate,
            shared,
        }
    }

    pub fn set_limit_seconds(&mut self, seconds: f32) {
        let target = (self.sample_rate * seconds).round().max(1.0) as usize;
        if target != self.mono.len() {
            self.mono.resize(target, 0.0);
            if self.write_pos > target {
                self.write_pos = target;
            }
            self.shared.max_samples.store(target, Ordering::Relaxed);
            self.shared.captured_samples.store(self.write_pos, Ordering::Relaxed);
        }
    }

    pub fn check_ui_requests(&mut self) {
        if self.shared.clear_requested.swap(false, Ordering::AcqRel) {
            self.write_pos = 0;
            self.shared.captured_samples.store(0, Ordering::Relaxed);
            self.shared.separate_status.store(0, Ordering::Relaxed);
        }
        if self.shared.separate_requested.swap(false, Ordering::AcqRel) {
            if self.write_pos > 0 {
                // Export captured mono buffer as a 32-bit float WAV ready for offline BSS / audition.
                if let Some(home) = std::env::var_os("HOME") {
                    let dir = std::path::PathBuf::from(home)
                        .join("Library/Application Support/ClearerVoice/captures");
                    let _ = std::fs::create_dir_all(&dir);
                    let out = dir.join("latest_capture.wav");
                    let ok = write_wav_f32(&out, &self.mono[..self.write_pos], self.sample_rate as u32).is_ok();
                    self.shared.separate_status.store(if ok { 3 } else { 0 }, Ordering::Relaxed);
                } else {
                    self.shared.separate_status.store(1, Ordering::Relaxed);
                }
            }
        }
    }

    /// Analyze captured audio and suggest `(background, reverb, voice)` macro values (0.0..=1.0).
    pub fn auto_trim_suggestion(&self) -> (f32, f32, f32) {
        estimate_auto_trim(&self.mono[..self.write_pos], self.sample_rate)
    }

    /// Call once per sample frame. Captures only when `analyze_enabled && transport_playing`.
    #[inline]
    pub fn push_frame(&mut self, mono_sample: f32, analyze_enabled: bool, transport_playing: bool) {
        let active = analyze_enabled && transport_playing && self.write_pos < self.mono.len();
        self.shared.is_recording.store(active, Ordering::Relaxed);
        if active {
            self.mono[self.write_pos] = mono_sample;
            self.write_pos += 1;
            if self.write_pos % 256 == 0 || self.write_pos == self.mono.len() {
                self.shared.captured_samples.store(self.write_pos, Ordering::Relaxed);
            }
        }
    }
}

/// Estimate simple starting positions for `(background, reverb, voice)` from a mono snippet.
pub fn estimate_auto_trim(samples: &[f32], sample_rate: f32) -> (f32, f32, f32) {
    if samples.len() < 128 {
        return (0.0, 0.0, 0.0);
    }
    let frame_len = ((sample_rate * 0.020) as usize).max(32);
    let mut rms_frames: Vec<f32> = samples
        .chunks(frame_len)
        .map(|ch| {
            let e: f32 = ch.iter().map(|x| x * x).sum();
            (e / ch.len() as f32).sqrt()
        })
        .collect();
    rms_frames.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let noise_floor = rms_frames[(rms_frames.len() as f32 * 0.15) as usize];
    let peak_rms = rms_frames[(rms_frames.len() as f32 * 0.90) as usize].max(1e-5);
    let snr_ratio = (peak_rms / noise_floor.max(1e-6)).max(1.0);
    let snr_db = 20.0 * snr_ratio.log10();

    // Lower SNR -> more Background suppression
    let background = ((38.0 - snr_db) / 30.0).clamp(0.15, 0.90);
    // Higher sustained quiet-to-mid ratio -> slightly more Reverb control
    let mid_rms = rms_frames[rms_frames.len() / 2];
    let sustain = (mid_rms / peak_rms).clamp(0.0, 1.0);
    let reverb = ((sustain - 0.18) * 1.1).clamp(0.05, 0.65);
    // Always recommend tasteful Voice clarity scaling mildly with lower level
    let voice = ((0.22 - peak_rms).max(0.0) * 1.8 + 0.35).clamp(0.30, 0.75);
    (background, reverb, voice)
}

/// Minimal dependency-free IEEE 32-bit float mono WAV writer.
pub fn write_wav_f32(path: &std::path::Path, samples: &[f32], sample_rate: u32) -> std::io::Result<()> {
    use std::io::Write;
    let data_len = (samples.len() * 4) as u32;
    let mut f = std::fs::File::create(path)?;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVE")?;
    f.write_all(b"fmt ")?;
    f.write_all(&16u32.to_le_bytes())?; // PCM chunk size
    f.write_all(&3u16.to_le_bytes())?; // IEEE float
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&sample_rate.to_le_bytes())?;
    f.write_all(&(sample_rate * 4).to_le_bytes())?; // byte rate
    f.write_all(&4u16.to_le_bytes())?; // block align
    f.write_all(&32u16.to_le_bytes())?; // bits per sample
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for &s in samples {
        f.write_all(&s.to_le_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_only_when_playing_and_appends() {
        let shared = Arc::new(CaptureShared::default());
        let mut cap = CaptureBuffer::new(100.0, 1.0, shared.clone()); // 100 samples max

        // Stopped: should not advance
        for _ in 0..10 {
            cap.push_frame(0.5, true, false);
        }
        assert_eq!(cap.write_pos, 0);

        // Playing: captures 20 samples
        for _ in 0..20 {
            cap.push_frame(0.5, true, true);
        }
        assert_eq!(cap.write_pos, 20);

        // Pause / scrub: does not advance or overwrite
        for _ in 0..15 {
            cap.push_frame(0.2, true, false);
        }
        assert_eq!(cap.write_pos, 20);

        // Resume at new playhead position: appends
        for _ in 0..90 {
            cap.push_frame(0.8, true, true);
        }
        assert_eq!(cap.write_pos, 100); // clamped to cap
        assert!((shared.captured_seconds() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn auto_trim_detects_noisy_vs_clean() {
        let sr = 48_000.0;
        let mut clean = vec![0.0_f32; 48_000];
        let mut noisy = vec![0.0_f32; 48_000];
        let mut seed = 42u32;
        for i in 0..48_000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = ((seed >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
            let speech = if (i / 12_000) % 2 == 0 {
                0.25 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / sr).sin()
            } else {
                0.0
            };
            clean[i] = speech;
            noisy[i] = speech + n * 0.08;
        }
        let (bg_clean, _, _) = estimate_auto_trim(&clean, sr);
        let (bg_noisy, _, _) = estimate_auto_trim(&noisy, sr);
        assert!(bg_noisy > bg_clean, "noisy={bg_noisy} should exceed clean={bg_clean}");
    }
}
