use crate::profiles::ProfileCurve;

/// Smooth RMS voice leveler + soft peak limiter ceiling (-1 dBTP).
#[derive(Debug, Clone)]
pub struct Leveler {
    rms_sq: f32,
    gain_smooth: f32,
    rms_coeff: f32,
    gain_atk: f32,
    gain_rel: f32,
}

impl Leveler {
    pub fn new(sr: f32) -> Self {
        Self {
            rms_sq: 0.0,
            gain_smooth: 1.0,
            rms_coeff: (-1.0 / (0.040 * sr)).exp(),
            gain_atk: (-1.0 / (0.008 * sr)).exp(),
            gain_rel: (-1.0 / (0.140 * sr)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.rms_sq = 0.0;
        self.gain_smooth = 1.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32, voice_amount: f32, density: f32, curve: ProfileCurve) -> f32 {
        let drive = (voice_amount * (0.4 + density * 1.2)).clamp(0.0, 1.0);
        if drive <= 0.0001 {
            self.gain_smooth = 1.0;
            return x;
        }

        self.rms_sq = self.rms_coeff * self.rms_sq + (1.0 - self.rms_coeff) * (x * x);
        let rms = self.rms_sq.sqrt().max(1e-6);
        let rms_db = 20.0 * rms.log10();

        let ratio = 1.0 + (curve.leveler_max_ratio - 1.0) * drive;
        let gr_db = if rms_db > curve.leveler_threshold_db {
            (curve.leveler_threshold_db - rms_db) * (1.0 - 1.0 / ratio)
        } else {
            0.0
        };
        // Only apply gentle makeup while actual speech is present (above -38 dBFS)
        // so noise floors / pauses never swell up loud then slam down.
        let speech_gate = ((rms_db + 42.0) / 14.0).clamp(0.0, 1.0);
        let makeup_db = (curve.target_makeup_db * 0.55) * drive * speech_gate;
        let target_gain = 10.0_f32.powf((gr_db + makeup_db).clamp(-14.0, 4.0) / 20.0);

        let coeff = if target_gain < self.gain_smooth { self.gain_atk } else { self.gain_rel };
        self.gain_smooth = coeff * self.gain_smooth + (1.0 - coeff) * target_gain;

        let y = x * self.gain_smooth;
        // Soft ceiling at -1 dBFS (~0.891)
        let ceiling = 0.89125;
        if y.abs() > ceiling {
            y.signum() * (ceiling + (y.abs() - ceiling).tanh() * (1.0 - ceiling))
        } else {
            y
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::VoiceProfile;

    #[test]
    fn leveler_respects_soft_ceiling() {
        let mut lvl = Leveler::new(48_000.0);
        let curve = VoiceProfile::BroadcastRadio.curve();
        for i in 0..9_600 {
            let x = 1.5 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 48_000.0).sin();
            let y = lvl.process(x, 1.0, 1.0, curve);
            assert!(y.abs() <= 1.0, "Leveler exceeded 0 dBFS: {y}");
        }
    }
}
