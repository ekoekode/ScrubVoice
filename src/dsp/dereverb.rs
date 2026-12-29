use crate::params::ReverbDecay;

/// Adaptive transient/tail suppressor (v1 DSP de-reverb).
/// Tracks fast vocal onset energy vs. slow diffuse tail energy and gently
/// attenuates lingering room decay between syllables.
/// Behind a self-contained struct so a neural DPDFNet stage can replace/assist it in HQ mode.
#[derive(Debug, Clone)]
pub struct DeReverb {
    sr: f32,
    fast_env: f32,
    slow_env: f32,
    gain_smooth: f32,
    fast_atk: f32,
    fast_rel: f32,
    slow_atk: f32,
    slow_rel: f32,
    gain_coeff: f32,
}

impl DeReverb {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr,
            fast_env: 0.0,
            slow_env: 0.0,
            gain_smooth: 1.0,
            fast_atk: 0.0,
            fast_rel: 0.0,
            slow_atk: 0.0,
            slow_rel: 0.0,
            gain_coeff: (-1.0 / (0.012 * sr)).exp(),
        };
        s.set_decay(ReverbDecay::Medium);
        s
    }

    pub fn set_decay(&mut self, decay: ReverbDecay) {
        let sr = self.sr.max(1.0);
        self.fast_atk = (-1.0 / (0.004 * sr)).exp();
        self.fast_rel = (-1.0 / (0.035 * sr)).exp();
        self.slow_atk = (-1.0 / (0.030 * sr)).exp();
        self.slow_rel = (-1.0 / ((decay.release_ms() * 0.001) * sr)).exp();
    }

    pub fn reset(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
        self.gain_smooth = 1.0;
    }

    /// Returns `(processed_sample, reduction_0_to_1)`.
    #[inline]
    pub fn process(&mut self, x: f32, amount: f32) -> (f32, f32) {
        if amount <= 0.0001 {
            self.gain_smooth = 1.0;
            return (x, 0.0);
        }
        let mag = x.abs();
        let fc = if mag > self.fast_env { self.fast_atk } else { self.fast_rel };
        self.fast_env = fc * self.fast_env + (1.0 - fc) * mag;

        let sc = if mag > self.slow_env { self.slow_atk } else { self.slow_rel };
        self.slow_env = sc * self.slow_env + (1.0 - sc) * mag;

        // Tail indicator: slow energy lingering well above fast direct speech
        let tail_ratio = if self.slow_env > 1e-5 {
            ((self.slow_env - self.fast_env * 0.85) / self.slow_env).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let max_cut = amount * 0.85; // caps around ~-16 dB to stay natural
        let target_gain = (1.0 - tail_ratio * max_cut).clamp(0.15, 1.0);
        self.gain_smooth = self.gain_coeff * self.gain_smooth + (1.0 - self.gain_coeff) * target_gain;
        (x * self.gain_smooth, (1.0 - self.gain_smooth).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dereverb_zero_nulls_and_attenuates_tail() {
        let sr = 48_000.0;
        let mut dr = DeReverb::new(sr);
        let (y, red) = dr.process(0.42, 0.0);
        assert!((y - 0.42).abs() < 1e-7);
        assert_eq!(red, 0.0);

        // Loud transient followed by decaying reverb tail
        let mut dr_wet = DeReverb::new(sr);
        let mut tail_in = 0.0_f32;
        let mut tail_out = 0.0_f32;
        for i in 0..14_400 {
            let t = i as f32 / sr;
            let x = if i < 1_200 {
                0.7 * (2.0 * std::f32::consts::PI * 300.0 * t).sin()
            } else {
                0.25 * (-((i - 1_200) as f32) / 6_000.0).exp() * (2.0 * std::f32::consts::PI * 300.0 * t).sin()
            };
            let (out, _) = dr_wet.process(x, 1.0);
            if i >= 2_400 {
                tail_in += x * x;
                tail_out += out * out;
            }
        }
        assert!(tail_out < tail_in * 0.75, "Expected tail attenuation: in={tail_in}, out={tail_out}");
    }
}
