use crate::params::BackendMode;

#[cfg(feature = "dfn3")]
use super::ml_worker::Dfn3Worker;

/// Pluggable neural speech enhancement backend trait.
/// Both `Fast (DeepFilterNet 3)` and `HQ (DPDFNet / ONNX)` sit behind this interface.
pub trait EnhancerBackend: Send {
    fn mode(&self) -> BackendMode;
    fn latency_samples(&self) -> usize;
    fn is_available(&self) -> bool;
    fn reset(&mut self);
    /// Process a single sample for `ch` with all 3 hero controls in `0.0..=1.0`.
    /// Returns `(processed_sample, reduction_estimate_0_to_1)`.
    fn process_sample(
        &mut self,
        ch: usize,
        input: f32,
        background: f32,
        reverb: f32,
        voice: f32,
    ) -> (f32, f32);
}

/// Fast (DeepFilterNet 3) backend with **one independent worker per channel**
/// so stereo L/R audio never interleaves into a single STFT state.
pub struct Dfn3Backend {
    latency: usize,
    sample_rate: f32,
    #[cfg(feature = "dfn3")]
    workers: Vec<Dfn3Worker>,
}

impl Dfn3Backend {
    /// Lightweight constructor (does not spin up ML threads until `initialize()`).
    pub fn uninitialized(sample_rate: f32) -> Self {
        #[cfg(feature = "dfn3")]
        {
            Self {
                latency: 0,
                sample_rate,
                workers: Vec::new(),
            }
        }
        #[cfg(not(feature = "dfn3"))]
        {
            Self {
                latency: 0,
                sample_rate,
            }
        }
    }

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let ch_count = channels.max(1);
        #[cfg(feature = "dfn3")]
        {
            let mut workers = Vec::with_capacity(ch_count);
            for _ in 0..ch_count {
                if let Ok(w) = Dfn3Worker::new(sample_rate) {
                    workers.push(w);
                }
            }
            let latency = workers.first().map(|w| w.latency_samples()).unwrap_or(0);
            Self {
                latency,
                sample_rate,
                workers,
            }
        }
        #[cfg(not(feature = "dfn3"))]
        {
            let _ = ch_count;
            Self {
                latency: 0,
                sample_rate,
            }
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
        #[cfg(feature = "dfn3")]
        {
            !self.workers.is_empty()
        }
        #[cfg(not(feature = "dfn3"))]
        {
            false
        }
    }

    fn reset(&mut self) {
        #[cfg(feature = "dfn3")]
        for w in &mut self.workers {
            w.reset();
        }
    }

    fn process_sample(
        &mut self,
        ch: usize,
        input: f32,
        background: f32,
        reverb: f32,
        voice: f32,
    ) -> (f32, f32) {
        #[cfg(feature = "dfn3")]
        if let Some(w) = self.workers.get_mut(ch) {
            return w.process_sample(input, background, reverb, voice);
        }
        let _ = (ch, background, reverb, voice);
        (input, 0.0)
    }
}

#[cfg(feature = "dpdfnet")]
use super::dpdfnet_worker::DpdfnetWorker;

/// HQ (DPDFNet 48 kHz / ONNX Runtime) backend slot (Phase 5).
/// Checks for downloaded ONNX model weights on disk and reports availability to the UI.
/// When compiled with `--features dpdfnet`, runs real per-channel DPDFNet inference.
pub struct HqOnnxBackend {
    available: bool,
    latency: usize,
    model_path: Option<std::path::PathBuf>,
    #[cfg(feature = "dpdfnet")]
    workers: Vec<DpdfnetWorker>,
}

impl HqOnnxBackend {
    pub fn default_model_path() -> Option<std::path::PathBuf> {
        let user_path = std::env::var_os("HOME").map(|home| {
            std::path::PathBuf::from(home)
                .join("Library/Application Support/ClearerVoice/models/dpdfnet.onnx")
        });
        if let Some(ref p) = user_path {
            if p.is_file() {
                return user_path;
            }
        }
        let sys_path =
            std::path::PathBuf::from("/Library/Application Support/ClearerVoice/models/dpdfnet.onnx");
        if sys_path.is_file() {
            return Some(sys_path);
        }
        user_path.or(Some(sys_path))
    }

    pub fn new() -> Self {
        let model_path = Self::default_model_path();
        let available = model_path.as_ref().map(|p| p.is_file()).unwrap_or(false);
        Self {
            available,
            latency: 0,
            model_path,
            #[cfg(feature = "dpdfnet")]
            workers: Vec::new(),
        }
    }

    pub fn init_workers(&mut self, sample_rate: f32, channels: usize) {
        #[cfg(feature = "dpdfnet")]
        {
            self.workers.clear();
            self.latency = 0;
            if let Some(path) = self.model_path.as_deref() {
                if path.is_file() {
                    let ch_count = channels.max(1);
                    for _ in 0..ch_count {
                        if let Ok(w) = DpdfnetWorker::new(sample_rate, path) {
                            self.workers.push(w);
                        }
                    }
                    self.latency = self.workers.first().map(|w| w.latency_samples()).unwrap_or(0);
                    self.available = !self.workers.is_empty();
                }
            }
        }
        #[cfg(not(feature = "dpdfnet"))]
        let _ = (sample_rate, channels);
    }

    pub fn model_path(&self) -> Option<&std::path::Path> {
        self.model_path.as_deref()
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
        self.latency
    }

    fn is_available(&self) -> bool {
        self.available
    }

    fn reset(&mut self) {
        #[cfg(feature = "dpdfnet")]
        for w in &mut self.workers {
            w.reset();
        }
    }

    fn process_sample(
        &mut self,
        ch: usize,
        input: f32,
        background: f32,
        reverb: f32,
        _voice: f32,
    ) -> (f32, f32) {
        #[cfg(feature = "dpdfnet")]
        if let Some(w) = self.workers.get_mut(ch) {
            return w.process_sample(input, background.max(reverb));
        }
        let _ = (ch, background, reverb);
        (input, 0.0)
    }
}
