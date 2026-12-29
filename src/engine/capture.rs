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
                // Phase 5 hooks the background BSS worker here.
                self.shared.separate_status.store(1, Ordering::Relaxed);
            }
        }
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
}
