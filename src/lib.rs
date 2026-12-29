pub mod dsp;
pub mod editor;
pub mod engine;
pub mod params;
pub mod profiles;

use nih_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use dsp::dereverb::DeReverb;
use dsp::leveler::Leveler;
use dsp::loudness::LoudnessMatcher;
use dsp::plosive::PlosiveCatcher;
use dsp::voice_strip::{VoiceStrip, VoiceStripParams};
use editor::Meters;
use engine::backend::{Dfn3Backend, EnhancerBackend, HqOnnxBackend};
use engine::capture::{CaptureBuffer, CaptureShared};
use engine::dry_align::DryAlign;
use params::{BackendMode, ClearerVoiceParams, InvertScope};

const MAX_CHANNELS: usize = 2;

pub struct ClearerVoice {
    params: Arc<ClearerVoiceParams>,
    meters: Arc<Meters>,
    capture_shared: Arc<CaptureShared>,

    sample_rate: f32,
    dry_align: DryAlign,
    capture: CaptureBuffer,

    fast_backend: Dfn3Backend,
    hq_backend: HqOnnxBackend,
    active_mode: BackendMode,
    is_offline: bool,

    plosives: [PlosiveCatcher; MAX_CHANNELS],
    dereverbs: [DeReverb; MAX_CHANNELS],
    voice_strips: [VoiceStrip; MAX_CHANNELS],
    levelers: [Leveler; MAX_CHANNELS],
    loudness: [LoudnessMatcher; MAX_CHANNELS],
}

impl Default for ClearerVoice {
    fn default() -> Self {
        let sr = 48_000.0;
        let capture_shared = Arc::new(CaptureShared::default());
        Self {
            params: Arc::new(ClearerVoiceParams::default()),
            meters: Arc::new(Meters::default()),
            capture: CaptureBuffer::new(sr, 30.0, capture_shared.clone()),
            capture_shared,
            sample_rate: sr,
            dry_align: DryAlign::new(MAX_CHANNELS, 16_384),
            fast_backend: Dfn3Backend::uninitialized(sr),
            hq_backend: HqOnnxBackend::new(),
            active_mode: BackendMode::FastDfn3,
            is_offline: false,
            plosives: [PlosiveCatcher::new(sr), PlosiveCatcher::new(sr)],
            dereverbs: [DeReverb::new(sr), DeReverb::new(sr)],
            voice_strips: [VoiceStrip::new(sr), VoiceStrip::new(sr)],
            levelers: [Leveler::new(sr), Leveler::new(sr)],
            loudness: [LoudnessMatcher::new(sr), LoudnessMatcher::new(sr)],
        }
    }
}

impl Plugin for ClearerVoice {
    const NAME: &'static str = "ScrubVoice";
    const VENDOR: &'static str = "Personal Audio";
    const URL: &'static str = "https://ekoekode.github.io/ScrubVoice/";
    const EMAIL: &'static str = "dev@example.invalid";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(
            self.params.clone(),
            self.meters.clone(),
            self.capture_shared.clone(),
        )
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = buffer_config.sample_rate.max(1.0);
        self.sample_rate = sr;
        self.is_offline = buffer_config.process_mode == ProcessMode::Offline;
        self.dry_align = DryAlign::new(MAX_CHANNELS, (sr * 0.5).ceil() as usize + 64);
        self.capture = CaptureBuffer::new(
            sr,
            self.params.capture_limit.value().seconds(),
            self.capture_shared.clone(),
        );
        let ch_count = _audio_io_layout
            .main_output_channels
            .map(|n| n.get() as usize)
            .unwrap_or(2)
            .clamp(1, MAX_CHANNELS);
        // Use ONE shared worker for speech (2x faster CPU, zero L/R async drift).
        self.fast_backend = Dfn3Backend::new(sr, 1);
        self.hq_backend = HqOnnxBackend::new();
        self.hq_backend.init_workers(sr, 1);
        let _ = ch_count;
        self.plosives = [PlosiveCatcher::new(sr), PlosiveCatcher::new(sr)];
        self.dereverbs = [DeReverb::new(sr), DeReverb::new(sr)];
        self.voice_strips = [VoiceStrip::new(sr), VoiceStrip::new(sr)];
        self.levelers = [Leveler::new(sr), Leveler::new(sr)];
        self.loudness = [LoudnessMatcher::new(sr), LoudnessMatcher::new(sr)];

        let lat = self.current_latency();
        self.dry_align.set_delay_samples(lat);
        context.set_latency_samples(lat as u32);
        self.meters.sample_rate.store(sr, Ordering::Relaxed);
        self.meters.latency_samples.store(lat as f32, Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        self.dry_align.reset();
        self.fast_backend.reset();
        self.hq_backend.reset();
        for ch in 0..MAX_CHANNELS {
            self.plosives[ch].reset();
            self.dereverbs[ch].reset();
            self.voice_strips[ch].reset();
            self.levelers[ch].reset();
            self.loudness[ch].reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Update capture limit & UI button actions
        self.capture
            .set_limit_seconds(self.params.capture_limit.value().seconds());
        self.capture.check_ui_requests();

        let requested_mode = match self.params.backend_mode.value() {
            BackendMode::Auto => {
                if self.is_offline && self.hq_backend.is_available() {
                    BackendMode::HqOnnx
                } else {
                    BackendMode::FastDfn3
                }
            }
            other => other,
        };
        if requested_mode != self.active_mode {
            self.active_mode = requested_mode;
            let lat = self.current_latency();
            self.dry_align.set_delay_samples(lat);
            context.set_latency_samples(lat as u32);
            self.meters.latency_samples.store(lat as f32, Ordering::Relaxed);
        }

        let curve = self.params.voice_profile.value().curve();
        let decay = self.params.reverb_decay.value();
        for ch in 0..MAX_CHANNELS {
            self.dereverbs[ch].set_decay(decay);
        }

        let bg_bypass = self.params.background_bypass.value();
        let rev_bypass = self.params.reverb_bypass.value();
        let voice_bypass = self.params.voice_bypass.value();
        let global_bypass = self.params.bypass.value();
        let invert = self.params.invert.value();
        let scope = self.params.invert_scope.value();
        let match_loud = self.params.match_loudness.value();
        let plosive_guard = self.params.plosive_guard.value();
        let solo_demud = self.params.solo_demud.value();
        let solo_deess = self.params.solo_deess.value();
        let demud_trim = self.params.demud_trim.value();
        let presence_trim = self.params.presence_trim.value();
        let deess_trim = self.params.deess_trim.value();
        let level_density = self.params.level_density.value();
        let analyze_enabled = self.params.analyze_capture.value();
        let playing = context.transport().playing;

        let target_gain = match self.params.platform_target.value().target_lufs() {
            None => 1.0,
            Some(lufs) => {
                // Gentle static offset relative to -16 LUFS nominal voice level
                10.0_f32.powf(((lufs + 16.0).clamp(-10.0, 6.0)) / 20.0)
            }
        };

        let mut in_peak = 0.0_f32;
        let mut out_peak = 0.0_f32;
        let mut bg_red_peak = 0.0_f32;
        let mut rev_red_peak = 0.0_f32;
        let mut voice_red_peak = 0.0_f32;

        // Pre-update static filter coefficients once per block
        let init_vp = VoiceStripParams {
            voice: if voice_bypass { 0.0 } else { self.params.voice.value() },
            warmth: if voice_bypass { 0.0 } else { self.params.warmth.value() },
            breath: if voice_bypass { 0.0 } else { self.params.breath.value() },
            demud_trim,
            presence_trim,
            deess_trim,
            solo_demud,
            solo_deess,
        };
        for ch in 0..MAX_CHANNELS {
            self.voice_strips[ch].update_filters(curve, init_vp);
        }

        for mut channel_samples in buffer.iter_samples() {
            let bg_amt = if bg_bypass { 0.0 } else { self.params.background.smoothed.next() };
            let rev_amt = if rev_bypass { 0.0 } else { self.params.reverb.smoothed.next() };
            let voice_amt = if voice_bypass { 0.0 } else { self.params.voice.smoothed.next() };
            let warmth = if voice_bypass { 0.0 } else { self.params.warmth.smoothed.next() };
            let breath = if voice_bypass { 0.0 } else { self.params.breath.smoothed.next() };
            let mix = self.params.mix.smoothed.next();
            let in_gain = util::db_to_gain(self.params.input_gain_db.smoothed.next());
            let out_gain = util::db_to_gain(self.params.output_gain_db.smoothed.next());

            let vp = VoiceStripParams {
                voice: voice_amt,
                warmth,
                breath,
                demud_trim,
                presence_trim,
                deess_trim,
                solo_demud,
                solo_deess,
            };

            let num_ch = channel_samples.len().min(MAX_CHANNELS);
            let mut mono_sum = 0.0_f32;
            let mut mid_in = 0.0_f32;
            for (ch, sample) in channel_samples.iter_mut().enumerate() {
                if ch >= MAX_CHANNELS {
                    break;
                }
                mid_in += *sample;
            }
            if num_ch > 0 {
                mid_in = (mid_in / num_ch as f32) * in_gain;
            }

            // Single shared AI inference on mono mid-channel (2x faster CPU, zero L/R async drift)
            let mid_after_plosive = self.plosives[0].process(mid_in, plosive_guard && bg_amt > 0.0001);
            let (mid_after_bg, bg_red) = if global_bypass {
                (mid_after_plosive, 0.0)
            } else if self.active_mode == BackendMode::HqOnnx && self.hq_backend.is_available() {
                self.hq_backend.process_sample(0, mid_after_plosive, bg_amt, rev_amt, voice_amt)
            } else {
                self.fast_backend.process_sample(0, mid_after_plosive, bg_amt, rev_amt, voice_amt)
            };
            bg_red_peak = bg_red_peak.max(bg_red);

            for (ch, sample) in channel_samples.iter_mut().enumerate() {
                if ch >= MAX_CHANNELS {
                    break;
                }
                let raw = *sample;
                in_peak = in_peak.max(raw.abs());
                mono_sum += raw;

                let dry_aligned = self.dry_align.process_sample(
                    ch,
                    if global_bypass { raw } else { mid_after_plosive },
                );

                if global_bypass {
                    *sample = dry_aligned;
                    out_peak = out_peak.max(dry_aligned.abs());
                    continue;
                }

                let _after_plosive = mid_after_plosive;
                let after_bg = mid_after_bg;

                // Stage 2: De-Reverb
                let (after_rev, rev_red) = self.dereverbs[ch].process(after_bg, rev_amt);
                rev_red_peak = rev_red_peak.max(rev_red);

                // Stage 3: Voice Intelligibility Strip + Leveler
                let (after_strip, v_red) = self.voice_strips[ch].process(after_rev, curve, vp);
                let after_voice = self.levelers[ch].process(after_strip, voice_amt, level_density, curve);
                voice_red_peak = voice_red_peak.max(v_red);

                // Normal vs. Invert (Delta) routing — always compare latency-aligned signals
                let out = if invert {
                    match scope {
                        InvertScope::FullChain => dry_aligned - after_voice,
                        InvertScope::Background => dry_aligned - after_bg,
                        InvertScope::Reverb => after_bg - after_rev,
                        InvertScope::Voice => after_rev - after_voice,
                    }
                } else {
                    let matched = self.loudness[ch].update_and_match(
                        dry_aligned,
                        after_voice,
                        match_loud && (bg_amt > 0.0 || rev_amt > 0.0 || voice_amt > 0.0),
                    );
                    let blended = dry_aligned + (matched - dry_aligned) * mix;
                    blended * target_gain * out_gain
                };

                *sample = out;
                out_peak = out_peak.max(out.abs());
            }

            if num_ch > 0 {
                self.capture
                    .push_frame(mono_sum / num_ch as f32, analyze_enabled, playing);
            }
            self.dry_align.advance();
        }

        self.meters.in_peak.store(in_peak, Ordering::Relaxed);
        self.meters.out_peak.store(out_peak, Ordering::Relaxed);
        self.meters.bg_reduction.store(bg_red_peak, Ordering::Relaxed);
        self.meters.reverb_reduction.store(rev_red_peak, Ordering::Relaxed);
        self.meters.voice_reduction.store(voice_red_peak, Ordering::Relaxed);

        ProcessStatus::Normal
    }
}

impl ClearerVoice {
    fn current_latency(&self) -> usize {
        if self.active_mode == BackendMode::HqOnnx && self.hq_backend.is_available() {
            self.hq_backend.latency_samples()
        } else {
            self.fast_backend.latency_samples()
        }
    }
}

impl ClapPlugin for ClearerVoice {
    const CLAP_ID: &'static str = "com.personal.scrub-voice";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("🧽 ScrubVoice — AI speech clarity plugin (DeepFilterNet 3-LL + DPDFNet 48 kHz)");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Restoration,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for ClearerVoice {
    const VST3_CLASS_ID: [u8; 16] = *b"ScrubVoice000001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Restoration, Vst3SubCategory::Tools];
}

nih_export_clap!(ClearerVoice);
nih_export_vst3!(ClearerVoice);
