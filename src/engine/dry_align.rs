/// Sample-exact multi-channel delay line for aligning the dry signal with
/// the processing path so `Mix` and `Invert` (`dry_aligned - wet`) null cleanly.
#[derive(Debug, Clone)]
pub struct DryAlign {
    buf: Vec<Vec<f32>>,
    write_pos: usize,
    delay_samples: usize,
}

impl DryAlign {
    pub fn new(channels: usize, max_delay_samples: usize) -> Self {
        let len = max_delay_samples.max(1);
        Self {
            buf: vec![vec![0.0; len]; channels.max(1)],
            write_pos: 0,
            delay_samples: 0,
        }
    }

    pub fn set_delay_samples(&mut self, delay: usize) {
        let max_len = self.buf[0].len().saturating_sub(1);
        self.delay_samples = delay.min(max_len);
    }

    pub fn delay_samples(&self) -> usize {
        self.delay_samples
    }

    pub fn reset(&mut self) {
        for ch in &mut self.buf {
            ch.fill(0.0);
        }
        self.write_pos = 0;
    }

    /// Push one frame's dry sample for `ch` and return the latency-aligned sample.
    #[inline]
    pub fn process_sample(&mut self, ch: usize, input: f32) -> f32 {
        let line = &mut self.buf[ch];
        let len = line.len();
        line[self.write_pos] = input;
        if self.delay_samples == 0 {
            return input;
        }
        let read_pos = (self.write_pos + len - self.delay_samples) % len;
        line[read_pos]
    }

    /// Advance frame cursor after all channels of a sample frame are processed.
    #[inline]
    pub fn advance(&mut self) {
        let len = self.buf[0].len();
        self.write_pos = (self.write_pos + 1) % len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_delay_nulls_exact() {
        let mut align = DryAlign::new(2, 64);
        align.set_delay_samples(0);
        for i in 0..32 {
            let s = (i as f32 * 0.1).sin();
            let d = align.process_sample(0, s);
            assert!((d - s).abs() < 1e-7);
            align.advance();
        }
    }

    #[test]
    fn nonzero_delay_aligns_and_nulls() {
        let delay = 7;
        let mut align = DryAlign::new(1, 32);
        align.set_delay_samples(delay);
        let input: Vec<f32> = (0..30).map(|i| i as f32).collect();
        let mut out = Vec::new();
        for &s in &input {
            out.push(align.process_sample(0, s));
            align.advance();
        }
        for i in delay..input.len() {
            assert!((out[i] - input[i - delay]).abs() < 1e-7);
        }
    }
}
