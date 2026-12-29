use atomic_float::AtomicF32;
use ort::session::Session;
use ort::value::Tensor;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use rtrb::{Consumer, Producer, RingBuffer};
use std::f32::consts::PI;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const DPDF_SR: f32 = 48_000.0;
const WIN_LEN: usize = 960;
const HOP_LEN: usize = 480;
const N_FREQS: usize = WIN_LEN / 2 + 1; // 481
const RING_CAP: usize = 96_000;

/// Real-time lock-free worker wrapping **DPDFNet 48 kHz** (`Ceva-IP/DPDFNet`, Apache-2.0)
/// via ONNX Runtime (`ort`). Runs one channel per worker with exact Vorbis STFT/ISTFT
/// matching `ceva-ip/DPDFNet/real_time_demo.py`.
pub struct DpdfnetWorker {
    in_tx: Producer<f32>,
    out_rx: Consumer<f32>,
    wet_mix: Arc<AtomicF32>,
    last_reduction: Arc<AtomicF32>,
    last_out: f32,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    latency_samples: usize,
    #[allow(dead_code)]
    host_hop: usize,
}

impl DpdfnetWorker {
    pub fn new(host_sample_rate: f32, model_path: &Path) -> Result<Self, String> {
        let host_sr = host_sample_rate.max(1.0);
        let path_owned = model_path.to_path_buf();

        let (in_tx, in_rx) = RingBuffer::new(RING_CAP);
        let (mut out_tx, out_rx) = RingBuffer::new(RING_CAP);

        let wet_mix = Arc::new(AtomicF32::new(0.0));
        let last_reduction = Arc::new(AtomicF32::new(0.0));
        let shutdown = Arc::new(AtomicBool::new(false));

        let wet_c = wet_mix.clone();
        let red_c = last_reduction.clone();
        let shut_c = shutdown.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(usize, usize), String>>(1);

        let worker = thread::Builder::new()
            .name("clearer-voice-dpdfnet".to_string())
            .spawn(move || {
                let env = match ort::init().with_name("clearer-voice").build() {
                    Ok(e) => e,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Failed to init ORT environment: {e}")));
                        return;
                    }
                };
                let mut session = match Session::builder(&env)
                    .map_err(|e| e.to_string())
                    .and_then(|b| b.with_intra_threads(1).map_err(|e| e.to_string()))
                    .and_then(|b| b.with_inter_threads(1).map_err(|e| e.to_string()))
                    .and_then(|mut b| b.commit_from_file(&path_owned).map_err(|e| e.to_string()))
                {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Failed to load DPDFNet ONNX: {e}")));
                        return;
                    }
                };

                let init_state = match load_initial_state(&session) {
                    Ok(st) => st,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };

                let host_hop = ((HOP_LEN as f32) * (host_sr / DPDF_SR)).round().max(1.0) as usize;
                let prime = host_hop * 6;
                for _ in 0..prime {
                    let _ = out_tx.push(0.0);
                }
                let latency_samples =
                    ((WIN_LEN as f32) * (host_sr / DPDF_SR)).round() as usize + prime;
                let _ = ready_tx.send(Ok((latency_samples, host_hop)));

                run_dpdfnet_loop(
                    &mut session,
                    init_state,
                    in_rx,
                    out_tx,
                    wet_c,
                    red_c,
                    shut_c,
                    host_sr,
                    host_hop,
                );
            })
            .map_err(|e| format!("Failed to spawn DPDFNet worker: {e}"))?;

        let (latency_samples, host_hop) = ready_rx
            .recv()
            .map_err(|_| "DPDFNet worker exited during init".to_string())??;

        Ok(Self {
            in_tx,
            out_rx,
            wet_mix,
            last_reduction,
            last_out: 0.0,
            shutdown,
            worker: Some(worker),
            latency_samples,
            host_hop,
        })
    }

    pub fn latency_samples(&self) -> usize {
        self.latency_samples
    }

    /// Real-time-safe single-sample push/pop. `reverb_amount` blends between dry input and
    /// DPDFNet-enhanced output smoothly (0.0 = untouched, 1.0 = full AI de-reverb/enhancement).
    #[inline]
    pub fn process_sample(&mut self, input: f32, reverb_amount: f32) -> (f32, f32) {
        self.wet_mix.store(reverb_amount.clamp(0.0, 1.0), Ordering::Relaxed);
        let _ = self.in_tx.push(input);
        let out = match self.out_rx.pop() {
            Ok(s) => {
                self.last_out = s;
                s
            }
            Err(_) => {
                self.last_out *= 0.998;
                self.last_out
            }
        };
        (out, self.last_reduction.load(Ordering::Relaxed))
    }

    pub fn reset(&mut self) {
        self.last_out = 0.0;
        // Keep prebuffer intact to avoid silent holes on timeline seeks/restarts.
    }
}

impl Drop for DpdfnetWorker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

fn vorbis_window(win_len: usize) -> Vec<f32> {
    let half = win_len as f32 * 0.5;
    (0..win_len)
        .map(|i| {
            let s = (0.5 * PI * (i as f32 + 0.5) / half).sin();
            (0.5 * PI * s * s).sin()
        })
        .collect()
}

fn load_initial_state(session: &Session) -> Result<Vec<f32>, String> {
    let meta = session.metadata().map_err(|e| format!("ONNX metadata error: {e}"))?;
    let get = |k: &str| {
        meta.custom(k)
            .ok_or_else(|| format!("DPDFNet ONNX missing metadata key '{k}'"))
    };
    let state_size: usize = get("state_size")?
        .parse()
        .map_err(|_| "Invalid state_size".to_string())?;
    let erb_sz: usize = get("erb_norm_state_size")?
        .parse()
        .map_err(|_| "Invalid erb_norm_state_size".to_string())?;
    let spec_sz: usize = get("spec_norm_state_size")?
        .parse()
        .map_err(|_| "Invalid spec_norm_state_size".to_string())?;

    let mut state = vec![0.0_f32; state_size];
    for (i, v) in get("erb_norm_init")?.split(',').enumerate().take(erb_sz) {
        if let Ok(x) = v.trim().parse::<f32>() {
            state[i] = x;
        }
    }
    for (i, v) in get("spec_norm_init")?.split(',').enumerate().take(spec_sz) {
        if let Ok(x) = v.trim().parse::<f32>() {
            state[erb_sz + i] = x;
        }
    }
    Ok(state)
}

#[allow(clippy::too_many_arguments)]
fn run_dpdfnet_loop(
    session: &mut Session,
    mut state: Vec<f32>,
    mut in_rx: Consumer<f32>,
    mut out_tx: Producer<f32>,
    wet_mix: Arc<AtomicF32>,
    last_reduction: Arc<AtomicF32>,
    shutdown: Arc<AtomicBool>,
    host_sr: f32,
    #[allow(dead_code)]
    host_hop: usize,
) {
    let window = vorbis_window(WIN_LEN);
    let mut planner = RealFftPlanner::<f32>::new();
    let r2c: Arc<dyn RealToComplex<f32>> = planner.plan_fft_forward(WIN_LEN);
    let c2r: Arc<dyn ComplexToReal<f32>> = planner.plan_fft_inverse(WIN_LEN);

    let mut in_buf = vec![0.0_f32; WIN_LEN];
    let mut ola_buf = vec![0.0_f32; WIN_LEN];
    let mut fft_in = r2c.make_input_vec();
    let mut fft_spec = r2c.make_output_vec();
    let mut ifft_spec = c2r.make_input_vec();
    let mut ifft_out = c2r.make_output_vec();
    let mut spec_tensor_data = vec![0.0_f32; N_FREQS * 2];

    let mut host_in = vec![0.0_f32; host_hop];
    let mut host_out = vec![0.0_f32; host_hop];
    let mut hop_48k = vec![0.0_f32; HOP_LEN];
    let mut enh_48k = vec![0.0_f32; HOP_LEN];
    let mut filled = 0_usize;
    let needs_resample = (host_sr - DPDF_SR).abs() > 1.0;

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

        if needs_resample {
            linear_resample(&host_in, &mut hop_48k);
        } else {
            hop_48k.copy_from_slice(&host_in);
        }

        let mix = wet_mix.load(Ordering::Relaxed);
        if mix < 0.005 {
            enh_48k.copy_from_slice(&hop_48k);
            last_reduction.store(0.0, Ordering::Relaxed);
        } else {
            // STFT shift + Vorbis window
            in_buf.copy_within(HOP_LEN.., 0);
            in_buf[HOP_LEN..].copy_from_slice(&hop_48k);
            for i in 0..WIN_LEN {
                fft_in[i] = in_buf[i] * window[i];
            }
            let _ = r2c.process(&mut fft_in, &mut fft_spec);
            for (i, c) in fft_spec.iter().enumerate() {
                spec_tensor_data[i * 2] = c.re;
                spec_tensor_data[i * 2 + 1] = c.im;
            }

            let state_len = state.len();
            let spec_val = Tensor::from_array(([1usize, 1, N_FREQS, 2], spec_tensor_data.clone()));
            let state_val = Tensor::from_array(([state_len], state.clone()));

            if let (Ok(sv), Ok(stv)) = (spec_val, state_val) {
                if let Ok(outputs) = session.run(ort::inputs![sv, stv]) {
                    if let Ok((_, enh_slice)) = outputs[0].try_extract_tensor::<f32>() {
                        for i in 0..N_FREQS {
                            ifft_spec[i].re = enh_slice[i * 2];
                            ifft_spec[i].im = enh_slice[i * 2 + 1];
                        }
                    }
                    if let Ok((_, next_state)) = outputs[1].try_extract_tensor::<f32>() {
                        state.copy_from_slice(&next_state[..state_len]);
                    }
                }
            }

            // ISTFT + Vorbis overlap-add
            let _ = c2r.process(&mut ifft_spec, &mut ifft_out);
            let norm = 1.0 / (WIN_LEN as f32);
            ola_buf.copy_within(HOP_LEN.., 0);
            ola_buf[HOP_LEN..].fill(0.0);
            for i in 0..WIN_LEN {
                ola_buf[i] += ifft_out[i] * norm * window[i];
            }

            let in_e: f32 = hop_48k.iter().map(|x| x * x).sum();
            for i in 0..HOP_LEN {
                enh_48k[i] = hop_48k[i] + (ola_buf[i] - hop_48k[i]) * mix;
            }
            let out_e: f32 = enh_48k.iter().map(|x| x * x).sum();
            if in_e > 1e-8 {
                let red = ((in_e.sqrt() - out_e.sqrt()) / in_e.sqrt()).clamp(0.0, 1.0);
                last_reduction.store(red, Ordering::Relaxed);
            }
        }

        if needs_resample {
            linear_resample(&enh_48k, &mut host_out);
        } else {
            host_out.copy_from_slice(&enh_48k);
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
