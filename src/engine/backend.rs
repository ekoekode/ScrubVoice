use crate::params::BackendMode;

/// Pluggable neural speech enhancement backend trait.
/// Both `Fast (DeepFilterNet 3)` and `HQ (DPDFNet / ONNX)` sit behind this interface.
pub trait EnhancerBackend: Send {
    fn mode(&self) -> BackendMode;
    fn latency_samples(&self) -> usize;
    fn is_available(&self) -> bool;
    fn reset(&mut self);
    /// Process a mono sample at the host rate with `background_amount` in `0.0..=1.0`.
    /// Returns `(processed_sample, reduction_estimate_0_to_1)`.
    fn process_sample(&mut self, input: f32, background_amount: f32) -> (f32, f32);
}

/// Placeholder Fast (DFN3) backend used when compiled without `--features dfn3`
/// so DSP tests and UI development stay fast.
/// When `--features dfn3` is enabled in Phase 2, swap in the `tract` lock-free worker.
pub struct Dfn3Backend {
    latency: usize,
    sample_rate: f32,
}

impl Dfn3Backend {
    pub fn new(sample_rate: f32) -> Self {
        let latency = if cfg!(feature = "dfn3") {
            (sample_rate * 0.030).round() as usize // ~30 ms DFN3 algorithmic latency
        } else {
            0
        };
        Self {
            latency,
            sample_rate,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }
}

impl EnhancerBackend for Dfn3Backend {
    fn mode(&self) -> BackendMode {
        BackendMode::FastDfn3
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }

    fn is_available(&self) -> bool {
        cfg!(feature = "dfn3")
    }

    fn reset(&mut self) {}

    fn process_sample(&mut self, input: f32, _background_amount: f32) -> (f32, f32) {
        // Exact passthrough when `dfn3` feature is off, so Invert nulls to < -90 dBFS.
        (input, 0.0)
    }
}

/// HQ (DPDFNet / ONNX Runtime) backend slot (Phase 5).
/// Reports `is_available() == false` until model weights exist on disk.
pub struct HqOnnxBackend {
    available: bool,
}

impl HqOnnxBackend {
    pub fn new() -> Self {
        Self { available: false }
    }
}

impl Default for HqOnnxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EnhancerBackend for HqOnnxBackend {
    fn mode(&self) -> BackendMode {
        BackendMode::HqOnnx
    }

    fn latency_samples(&self) -> usize {
        0
    }

    fn is_available(&self) -> bool {
        self.available
    }

    fn reset(&mut self) {}

    fn process_sample(&mut self, input: f32, _background_amount: f32) -> (f32, f32) {
        (input, 0.0)
    }
}
