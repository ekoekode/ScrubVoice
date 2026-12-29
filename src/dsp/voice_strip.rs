use super::biquad::Biquad;
use crate::profiles::ProfileCurve;

/// Complete speech intelligibility strip:
/// HPF -> Dynamic De-Mud -> Warmth Shelf -> Presence Tilt -> Dynamic De-Esser -> Breath Expander.
#[derive(Debug, Clone)]
pub struct VoiceStrip {
    sr: f32,
    hpf: Biquad,
    demud_detect: Biquad,
    demud_eq: Biquad,
    warmth_eq: Biquad,
    presence_eq: Biquad,
    deess_detect: Biquad,
    deess_eq: Biquad,

    demud_env: f32,
    deess_env: f32,
    breath_env: f32,
    breath_gain: f32,

    fast_atk: f32,
    fast_rel: f32,
    breath_atk: f32,
    breath_rel: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct VoiceStripParams {
    pub voice: f32,        // 0..1
    pub warmth: f32,       // -1..1
    pub breath: f32,       // 0..1
    pub demud_trim: f32,   // 0..1 (0.5 neutral)
    pub presence_trim: f32,// 0..1 (0.5 neutral)
    pub deess_trim: f32,   // 0..1 (0.5 neutral)
    pub solo_demud: bool,
    pub solo_deess: bool,
}

impl VoiceStrip {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            hpf: Biquad::identity(),
            demud_detect: Biquad::identity(),
            demud_eq: Biquad::identity(),
            warmth_eq: Biquad::identity(),
            presence_eq: Biquad::identity(),
            deess_detect: Biquad::identity(),
            deess_eq: Biquad::identity(),
            demud_env: 0.0,
            deess_env: 0.0,
            breath_env: 0.0,
            breath_gain: 1.0,
            fast_atk: (-1.0 / (0.004 * sr)).exp(),
            fast_rel: (-1.0 / (0.065 * sr)).exp(),
            breath_atk: (-1.0 / (0.006 * sr)).exp(),
            breath_rel: (-1.0 / (0.095 * sr)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.hpf.reset();
        self.demud_detect.reset();
        self.demud_eq.reset();
        self.warmth_eq.reset();
        self.presence_eq.reset();
        self.deess_detect.reset();
        self.deess_eq.reset();
        self.demud_env = 0.0;
        self.deess_env = 0.0;
        self.breath_env = 0.0;
        self.breath_gain = 1.0;
    }

    /// Update static filter coefficients once per block (cheap, click-free).
    pub fn update_filters(&mut self, curve: ProfileCurve, p: VoiceStripParams) {
        self.hpf.set_highpass(self.sr, curve.hpf_hz, 0.707);
        self.demud_detect.set_bandpass(self.sr, curve.demud_hz, curve.demud_q);
        self.deess_detect.set_bandpass(self.sr, curve.deess_hz, 2.2);

        let warmth_db = p.warmth * curve.warmth_max_db;
        self.warmth_eq.set_low_shelf(self.sr, curve.warmth_hz, warmth_db);

        let presence_scale = (p.presence_trim * 2.0).clamp(0.0, 2.0);
        let presence_db = p.voice * curve.presence_max_boost_db * presence_scale;
        self.presence_eq
            .set_peaking(self.sr, curve.presence_hz, curve.presence_q, presence_db);
    }

    /// Returns `(processed_sample, reduction_estimate_0_to_1)`.
    #[inline]
    pub fn process(&mut self, x: f32, curve: ProfileCurve, p: VoiceStripParams) -> (f32, f32) {
        let is_bypassed = p.voice <= 0.0001
            && p.warmth.abs() <= 0.0001
            && p.breath <= 0.0001
            && !p.solo_demud
            && !p.solo_deess;
        if is_bypassed {
            return (x, 0.0);
        }

        // Band solo monitoring for the Advanced drawer
        if p.solo_demud {
            return (self.demud_detect.process(x), 0.0);
        }
        if p.solo_deess {
            return (self.deess_detect.process(x), 0.0);
        }

        let mut s = if p.voice > 0.0001 {
            self.hpf.process(x)
        } else {
            x
        };

        // Dynamic De-Mud (200-450 Hz)
        let mud_band = self.demud_detect.process(s).abs();
        let mc = if mud_band > self.demud_env { self.fast_atk } else { self.fast_rel };
        self.demud_env = mc * self.demud_env + (1.0 - mc) * mud_band;
        let demud_scale = (p.demud_trim * 2.0).clamp(0.0, 2.0);
        let mud_excess = ((self.demud_env - 0.035) / 0.14).clamp(0.0, 1.0);
        let demud_cut_db = -(p.voice * curve.demud_max_cut_db * demud_scale * mud_excess);
        if demud_cut_db.abs() > 0.05 {
            self.demud_eq.set_peaking(self.sr, curve.demud_hz, curve.demud_q, demud_cut_db);
            s = self.demud_eq.process(s);
        }

        // Warmth shelf + Presence boost
        s = self.warmth_eq.process(s);
        s = self.presence_eq.process(s);

        // Dynamic De-Esser (5-9 kHz)
        let sib_band = self.deess_detect.process(s).abs();
        let sc = if sib_band > self.deess_env { self.fast_atk } else { self.fast_rel };
        self.deess_env = sc * self.deess_env + (1.0 - sc) * sib_band;
        let deess_scale = (p.deess_trim * 2.0).clamp(0.0, 2.0);
        let sib_excess = ((self.deess_env - 0.03) / 0.12).clamp(0.0, 1.0);
        let deess_cut_db = -(p.voice * curve.deess_max_cut_db * deess_scale * sib_excess);
        if deess_cut_db.abs() > 0.05 {
            self.deess_eq.set_peaking(self.sr, curve.deess_hz, 2.0, deess_cut_db);
            s = self.deess_eq.process(s);
        }

        // Breath / Mouth gentle envelope expander
        let mut reduction = (demud_cut_db.abs() + deess_cut_db.abs()) / 16.0;
        if p.breath > 0.0001 {
            let mag = s.abs();
            let bc = if mag > self.breath_env { self.breath_atk } else { self.breath_rel };
            self.breath_env = bc * self.breath_env + (1.0 - bc) * mag;
            let threshold = 0.025 + p.breath * 0.035;
            let target_gain = if self.breath_env < threshold {
                let ratio = (self.breath_env / threshold).clamp(0.0, 1.0);
                (ratio.powf(1.5 * p.breath)).clamp(0.15, 1.0)
            } else {
                1.0
            };
            self.breath_gain = self.breath_rel * self.breath_gain + (1.0 - self.breath_rel) * target_gain;
            s *= self.breath_gain;
            reduction = reduction.max(1.0 - self.breath_gain);
        }

        (s, reduction.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::VoiceProfile;

    #[test]
    fn voice_strip_all_profiles_finite_and_tame_sibilance() {
        let sr = 48_000.0;
        let p = VoiceStripParams {
            voice: 0.85,
            warmth: 0.1,
            breath: 0.3,
            demud_trim: 0.5,
            presence_trim: 0.5,
            deess_trim: 0.7,
            solo_demud: false,
            solo_deess: false,
        };

        for prof in VoiceProfile::ALL {
            let curve = prof.curve();
            let mut strip = VoiceStrip::new(sr);
            strip.update_filters(curve, p);
            for i in 0..4_800 {
                let x = 0.25 * (2.0 * std::f32::consts::PI * 240.0 * i as f32 / sr).sin();
                let (y, _) = strip.process(x, curve, p);
                assert!(y.is_finite(), "Non-finite output for profile {prof:?}");
            }
        }

        // Verify de-esser ducks strong 6.6 kHz sibilance tone
        let curve = VoiceProfile::Natural.curve();
        let mut strip = VoiceStrip::new(sr);
        let s_params = VoiceStripParams {
            voice: 1.0,
            warmth: 0.0,
            breath: 0.0,
            demud_trim: 0.5,
            presence_trim: 0.5,
            deess_trim: 1.0,
            solo_demud: false,
            solo_deess: false,
        };
        strip.update_filters(curve, s_params);
        let mut in_e = 0.0_f32;
        let mut out_e = 0.0_f32;
        for i in 0..9_600 {
            let x = 0.3 * (2.0 * std::f32::consts::PI * 6600.0 * i as f32 / sr).sin();
            let (y, _) = strip.process(x, curve, s_params);
            if i > 2_400 {
                in_e += x * x;
                out_e += y * y;
            }
        }
        assert!(out_e < in_e * 0.5, "De-esser should duck sibilance: in={in_e}, out={out_e}");
    }
}
