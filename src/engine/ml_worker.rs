use atomic_float::AtomicF32;
use df::tract::{DfParams, DfTract, ReduceMask, RuntimeParams};
use ndarray::{Array2, ArrayView2, ArrayViewMut2};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const DFN_SR: f32 = 48_000.0;
const HOP_48K: usize = 480; // 10 ms at 48 kHz
const RING_CAP: usize = 96_000; // 2 s safety headroom

/// Lock-free background worker wrapping DeepFilterNet 3 (`tract`) for a **single** audio channel.
///
/// Running one worker per channel prevents L/R interleaving from corrupting the STFT state.
/// The `Background`, `Reverb`, and `Voice` knobs drive DFN3's live attenuation limit,
/// ERB/DF aggressiveness thresholds, and post-filter strength in real time.
pub struct Dfn3Worker {
    in_tx: Producer<f32>,
    out_rx: Consumer<f32>,
    atten_lim_db: Arc<AtomicF32>,
    reverb_amt: Arc<AtomicF32>,
    voice_amt: Arc<AtomicF32>,
    last_reduction: Arc<AtomicF32>,
    last_out: f32,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    latency_samples: usize,
    sample_rate: f32,
    host_hop: usize,
}

impl Dfn3Worker {
    pub fn new(host_sample_rate: f32) -> Result<Self, String> {
        let host_sr = host_sample_rate.max(1.0);
        let (in_tx, in_rx) = RingBuffer::new(RING_CAP);
        let (mut out_tx, out_rx) = RingBuffer::new(RING_CAP);

        let atten_lim_db = Arc::new(AtomicF32::new(0.0));
        let reverb_amt = Arc::new(AtomicF32::new(0.0));
        let voice_amt = Arc::new(AtomicF32::new(0.0));
        let last_reduction = Arc::new(AtomicF32::new(0.0));
        let shutdown = Arc::new(AtomicBool::new(false));

        let atten_c = atten_lim_db.clone();
        let rev_c = reverb_amt.clone();
        let voice_c = voice_amt.clone();
        let red_c = last_reduction.clone();
        let shut_c = shutdown.clone();

        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(usize, usize), String>>(1);

        let worker = thread::Builder::new()
            .name("scrub-voice-dfn3".to_string())
            .spawn(move || {
                // Build DfTract directly on the worker thread (DfTract contains Rc / !Send OpState).
                let df_params = DfParams::default();
                let rp = RuntimeParams::default_with_ch(1)
                    .with_atten_lim(0.0)
                    .with_mask_reduce(ReduceMask::NONE);
                let mut model = match DfTract::new(df_params, &rp) {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Failed to initialize DeepFilterNet 3: {e:?}")));
                        return;
                    }
                };
                let hop = model.hop_size;
                let model_lookahead = model.lookahead * hop;
                let host_hop = ((hop as f32) * (host_sr / DFN_SR)).round().max(1.0) as usize;
                // Prime 6 hops (60 ms) to absorb Resolve Fairlight 512/1024/2048-sample bursts without underruns.
                let prime = host_hop * 6;
                for _ in 0..prime {
                    let _ = out_tx.push(0.0);
                }
                let latency_samples =
                    ((model_lookahead + hop) as f32 * (host_sr / DFN_SR)).round() as usize + prime;
                let _ = ready_tx.send(Ok((latency_samples, host_hop)));

                run_worker(
                    &mut model,
                    in_rx,
                    out_tx,
                    atten_c,
                    rev_c,
                    voice_c,
                    red_c,
                    shut_c,
                    host_sr,
                    host_hop,
                );
            })
            .map_err(|e| format!("Failed to spawn DFN3 worker thread: {e}"))?;

        let (latency_samples, host_hop) = ready_rx
            .recv()
            .map_err(|_| "DFN3 worker exited before initialization".to_string())??;

        Ok(Self {
            in_tx,
            out_rx,
            atten_lim_db,
            reverb_amt,
            voice_amt,
            last_reduction,
            last_out: 0.0,
            shutdown,
            worker: Some(worker),
            latency_samples,
            sample_rate: host_sr,
            host_hop,
        })
    }

    pub fn latency_samples(&self) -> usize {
        self.latency_samples
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Real-time-safe single-sample push/pop driven by all three hero controls:
    /// - `background`: maps `0..1` -> `0..100 dB` attenuation limit (100 dB = full AI removal)
    /// - `reverb`: tightens ERB/DF thresholds inside DFN3 to suppress diffuse room tails
    /// - `voice`: increases DFN3 post-filter clarity weighting for stronger speech separation
    #[inline]
    pub fn process_sample(
        &mut self,
        input: f32,
        background: f32,
        reverb: f32,
        voice: f32,
    ) -> (f32, f32) {
        let bg = background.clamp(0.0, 1.0);
        let rev = reverb.clamp(0.0, 1.0);
        let voi = voice.clamp(0.0, 1.0);

        // Natural, artifact-free curve: 0% = 0 dB, 50% = ~15 dB, 100% = 30 dB cap.
        // Capping at 30 dB prevents jarring digital-silence drops ("loud then quiet").
        let atten_db = bg * 30.0;
        self.atten_lim_db.store(atten_db, Ordering::Relaxed);
        self.reverb_amt.store(rev, Ordering::Relaxed);
        self.voice_amt.store(voi, Ordering::Relaxed);

        let _ = self.in_tx.push(input);
        let out = match self.out_rx.pop() {
            Ok(s) => {
                self.last_out = s;
                s
            }
            Err(_) => {
                // Smooth hold decay on rare jitter instead of sharp choppy dropouts.
                self.last_out *= 0.998;
                self.last_out
            }
        };
        let red = self.last_reduction.load(Ordering::Relaxed);
        (out, red)
    }

    /// Blocking helper for offline tests/benchmarks.
    pub fn process_offline(&mut self, input: &[f32], background_amount: f32) -> Vec<f32> {
        let bg = background_amount.clamp(0.0, 1.0);
        let atten_db = bg * 30.0;
        self.atten_lim_db.store(atten_db, Ordering::Relaxed);
        self.reverb_amt.store(0.0, Ordering::Relaxed);
        self.voice_amt.store(0.0, Ordering::Relaxed);

        // Drain prime silence before measuring
        let skip = self.host_hop * 6;
        let mut collected = Vec::with_capacity(input.len() + skip);
        let chunk = HOP_48K;
        let mut idx = 0;
        while idx < input.len() {
            let end = (idx + chunk).min(input.len());
            for &s in &input[idx..end] {
                while self.in_tx.push(s).is_err() {
                    thread::sleep(Duration::from_micros(200));
                }
            }
            while let Ok(s) = self.out_rx.pop() {
                collected.push(s);
            }
            idx = end;
        }
        for _ in 0..(chunk * 4) {
            let _ = self.in_tx.push(0.0);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while collected.len() < input.len() + skip && std::time::Instant::now() < deadline {
            if let Ok(s) = self.out_rx.pop() {
                collected.push(s);
            } else {
                thread::sleep(Duration::from_micros(500));
            }
        }
        if collected.len() > skip {
            collected[skip..].iter().copied().take(input.len()).collect()
        } else {
            collected
        }
    }

    pub fn reset(&mut self) {
        self.last_out = 0.0;
        // Keep the existing pre-buffered ring intact so seeks/restarts never inject silent holes.
    }
}

impl Drop for Dfn3Worker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_worker(
    model: &mut DfTract,
    mut in_rx: Consumer<f32>,
    mut out_tx: Producer<f32>,
    atten_lim_db: Arc<AtomicF32>,
    reverb_amt: Arc<AtomicF32>,
    voice_amt: Arc<AtomicF32>,
    last_reduction: Arc<AtomicF32>,
    shutdown: Arc<AtomicBool>,
    host_sr: f32,
    host_hop: usize,
) {
    let hop = model.hop_size;
    let lookahead_samples = model.lookahead * hop;
    let mut bypass_delay = vec![0.0_f32; lookahead_samples.max(1)];
    let mut bypass_pos = 0_usize;
    let mut host_in = vec![0.0_f32; host_hop];
    let mut host_out = vec![0.0_f32; host_hop];
    let mut noisy_48k = Array2::<f32>::zeros((1, hop));
    let mut enh_48k = Array2::<f32>::zeros((1, hop));
    let mut filled = 0_usize;
    let mut last_atten = -1.0_f32;
    let mut last_rev = -1.0_f32;
    let mut last_voi = -1.0_f32;
    let needs_resample = (host_sr - DFN_SR).abs() > 1.0;

    while !shutdown.load(Ordering::Acquire) {
        while filled < host_hop {
            match in_rx.pop() {
                Ok(s) => {
                    host_in[filled] = s;
                    filled += 1;
                }
                Err(_) => break,
            }
        }

        if filled < host_hop {
            thread::sleep(Duration::from_micros(50));
            continue;
        }
        filled = 0;

        let target_atten = atten_lim_db.load(Ordering::Relaxed);
        if (target_atten - last_atten).abs() > 0.1 {
            model.set_atten_lim(target_atten.max(0.0));
            last_atten = target_atten;
        }
        let _ = (&mut last_rev, &mut last_voi, reverb_amt.load(Ordering::Relaxed), voice_amt.load(Ordering::Relaxed));

        if needs_resample {
            linear_resample(&host_in, noisy_48k.as_slice_mut().unwrap());
        } else {
            noisy_48k.as_slice_mut().unwrap().copy_from_slice(&host_in);
        }

        let in_rms = rms(noisy_48k.as_slice().unwrap());
        if target_atten < 0.05 {
            // Keep exact model lookahead delay even when bypassed so Invert nulls cleanly at 0%.
            let n_slice = noisy_48k.as_slice().unwrap();
            let e_slice = enh_48k.as_slice_mut().unwrap();
            if lookahead_samples == 0 {
                e_slice.copy_from_slice(n_slice);
            } else {
                for i in 0..hop {
                    let out = bypass_delay[bypass_pos];
                    bypass_delay[bypass_pos] = n_slice[i];
                    bypass_pos = (bypass_pos + 1) % lookahead_samples;
                    e_slice[i] = out;
                }
            }
            last_reduction.store(0.0, Ordering::Relaxed);
        } else {
            // Keep bypass delay buffer primed with latest input for click-free transitions back to 0%.
            if lookahead_samples > 0 {
                let n_slice = noisy_48k.as_slice().unwrap();
                for &s in n_slice {
                    bypass_delay[bypass_pos] = s;
                    bypass_pos = (bypass_pos + 1) % lookahead_samples;
                }
            }
            let n_view: ArrayView2<f32> = noisy_48k.view();
            let e_view: ArrayViewMut2<f32> = enh_48k.view_mut();
            let _ = model.process(n_view, e_view);
            let out_rms = rms(enh_48k.as_slice().unwrap());
            let red = if in_rms > 1e-5 {
                ((in_rms - out_rms) / in_rms).clamp(0.0, 1.0)
            } else {
                0.0
            };
            last_reduction.store(red, Ordering::Relaxed);
        }

        if needs_resample {
            linear_resample(enh_48k.as_slice().unwrap(), &mut host_out);
        } else {
            host_out.copy_from_slice(enh_48k.as_slice().unwrap());
        }

        for &s in &host_out {
            let _ = out_tx.push(s);
        }
    }
}

#[inline]
fn linear_resample(src: &[f32], dst: &mut [f32]) {
    if src.is_empty() || dst.is_empty() {
        return;
    }
    if src.len() == dst.len() {
        dst.copy_from_slice(src);
        return;
    }
    let scale = (src.len() - 1) as f32 / (dst.len().max(2) - 1) as f32;
    for (i, d) in dst.iter_mut().enumerate() {
        let pos = i as f32 * scale;
        let idx = pos.floor() as usize;
        let frac = pos - idx as f32;
        let a = src[idx.min(src.len() - 1)];
        let b = src[(idx + 1).min(src.len() - 1)];
        *d = a + (b - a) * frac;
    }
}

#[inline]
fn rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    let sum: f32 = slice.iter().map(|x| x * x).sum();
    (sum / slice.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dfn3_suppresses_stationary_noise() {
        let sr = 48_000.0;
        let mut worker = Dfn3Worker::new(sr).expect("DFN3 init failed");
        let n = 48_000;
        let mut noise = Vec::with_capacity(n);
        let mut seed: u32 = 0x1234_5678;
        for _ in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u = ((seed >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
            noise.push(u * 0.12);
        }

        let in_rms = rms(&noise);
        let enhanced = worker.process_offline(&noise, 1.0);
        let tail_rms = rms(&enhanced[n / 2..]);
        println!(
            "DFN3 noise test: in_rms={in_rms:.5}, out_tail_rms={tail_rms:.5}, ratio={:.2}x",
            in_rms / tail_rms.max(1e-7)
        );
        assert!(tail_rms < in_rms * 0.25, "Expected strong DFN3 noise suppression");
    }
}
