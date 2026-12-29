use super::biquad::Biquad;

/// Subtle sub-120 Hz transient catcher placed before the ML stage
/// so sudden P/B plosives and mic bumps do not destabilize inference.
#[derive(Debug, Clone)]
pub struct PlosiveCatcher {
    low_detect: Biquad,
    env: f32,
    attack: f32,
    release: f32,
}

impl PlosiveCatcher {
    pub fn new(sr: f32) -> Self {
        let mut low_detect = Biquad::identity();
        low_detect.set_bandpass(sr, 75.0, 0.7);
        Self {
            low_detect,
            env: 0.0,
            attack: (-1.0 / (0.002 * sr)).exp(),
            release: (-1.0 / (0.060 * sr)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.low_detect.reset();
        self.env = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32, enabled: bool) -> f32 {
        if !enabled {
            return x;
        }
        let low = self.low_detect.process(x);
        let mag = low.abs();
        let coeff = if mag > self.env { self.attack } else { self.release };
        self.env = coeff * self.env + (1.0 - coeff) * mag;

        // Only duck strong sub-120 Hz thumps above -14 dBFS
        let threshold = 0.2;
        if self.env > threshold {
            let excess = (self.env - threshold) / (self.env + 1e-6);
            let duck = (excess * 0.85).clamp(0.0, 0.75);
            x - low * duck
        } else {
            x
        }
    }
}
