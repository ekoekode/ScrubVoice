/// Lightweight dual-RMS loudness tracker for `Match Loudness` A/B bypass
/// and Platform Target chips (-14 / -16 / -24 LUFS approximations).
#[derive(Debug, Clone)]
pub struct LoudnessMatcher {
    in_sq: f32,
    out_sq: f32,
    coeff: f32,
    match_gain: f32,
}

impl LoudnessMatcher {
    pub fn new(sr: f32) -> Self {
        Self {
            in_sq: 1e-4,
            out_sq: 1e-4,
            coeff: (-1.0 / (0.35 * sr)).exp(),
            match_gain: 1.0,
        }
    }

    pub fn reset(&mut self) {
        self.in_sq = 1e-4;
        self.out_sq = 1e-4;
        self.match_gain = 1.0;
    }

    #[inline]
    pub fn update_and_match(&mut self, dry: f32, wet: f32, match_enabled: bool) -> f32 {
        self.in_sq = self.coeff * self.in_sq + (1.0 - self.coeff) * (dry * dry);
        self.out_sq = self.coeff * self.out_sq + (1.0 - self.coeff) * (wet * wet);

        if !match_enabled {
            return wet;
        }
        let target = if self.out_sq > 1e-7 && self.in_sq > 1e-7 {
            (self.in_sq / self.out_sq).sqrt().clamp(0.25, 4.0)
        } else {
            1.0
        };
        self.match_gain = 0.999 * self.match_gain + 0.001 * target;
        wet * self.match_gain
    }
}
