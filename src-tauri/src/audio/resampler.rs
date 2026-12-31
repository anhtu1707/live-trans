use std::f32::consts::PI;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    let frames = interleaved.len() / channels;
    let mut out = Vec::with_capacity(frames);
    let scale = 1.0 / channels as f32;
    for frame in 0..frames {
        let base = frame * channels;
        let mut sum = 0.0f32;
        for ch in 0..channels {
            sum += interleaved[base + ch];
        }
        out.push(sum * scale);
    }
    out
}

pub fn offline_resample_mono(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    let mut resampler = StreamingResampler::new(in_rate, out_rate);
    resampler.process(input)
}

pub struct StreamingResampler {
    in_rate: u32,
    out_rate: u32,
    step: f64,
    t: f64,
    has_prev: bool,
    prev: f32,
    filter_state: f32,
    filter_alpha: f32,
    filter_initialized: bool,
    passthrough: bool,
}

impl StreamingResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let in_rate = in_rate.max(1);
        let out_rate = out_rate.max(1);
        let passthrough = in_rate == out_rate;
        let cutoff = if in_rate > out_rate {
            (out_rate as f32 * 0.45).min(in_rate as f32 * 0.45)
        } else {
            (in_rate as f32 * 0.45).min(out_rate as f32 * 0.45)
        }
        .max(20.0);
        let dt = 1.0 / in_rate as f32;
        let rc = 1.0 / (2.0 * PI * cutoff);
        let filter_alpha = dt / (rc + dt);
        Self {
            in_rate,
            out_rate,
            step: in_rate as f64 / out_rate as f64,
            t: 0.0,
            has_prev: false,
            prev: 0.0,
            filter_state: 0.0,
            filter_alpha,
            filter_initialized: false,
            passthrough,
        }
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }

    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.passthrough {
            return input.to_vec();
        }
        let mut out = Vec::with_capacity(((input.len() as f64) / self.step).ceil() as usize + 2);
        for &sample in input {
            if !sample.is_finite() {
                continue;
            }
            if !self.filter_initialized {
                self.filter_state = sample;
                self.filter_initialized = true;
            } else {
                self.filter_state += self.filter_alpha * (sample - self.filter_state);
            }
            let filtered = self.filter_state;
            if self.has_prev {
                while self.t < 1.0 {
                    let frac = self.t as f32;
                    out.push(self.prev + (filtered - self.prev) * frac);
                    self.t += self.step;
                }
                self.t -= 1.0;
            }
            self.prev = filtered;
            self.has_prev = true;
        }
        out
    }

    pub fn reset(&mut self) {
        self.t = 0.0;
        self.has_prev = false;
        self.prev = 0.0;
        self.filter_state = 0.0;
        self.filter_initialized = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, seconds: f32) -> Vec<f32> {
        let n = (rate as f32 * seconds) as usize;
        (0..n)
            .map(|i| (2.0 * PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        if x.is_empty() {
            return 0.0;
        }
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn downmix_averages_channels() {
        let stereo = [1.0, 0.0, 0.0, 1.0, 0.5, 0.5];
        assert_eq!(downmix_to_mono(&stereo, 2), vec![0.5, 0.5, 0.5]);
        assert_eq!(downmix_to_mono(&[0.25, -0.25], 1), vec![0.25, -0.25]);
    }

    #[test]
    fn resamples_48k_to_16k_with_expected_length_and_amplitude() {
        let input = sine(1_000.0, 48_000, 1.0);
        let out = offline_resample_mono(&input, 48_000, 16_000);
        assert!(
            (out.len() as i64 - 16_000).abs() <= 2,
            "unexpected output length {}",
            out.len()
        );
        let level = rms(&out[100..out.len() - 100]);
        assert!((level - 0.7071).abs() < 0.05, "unexpected rms {level}");
    }

    #[test]
    fn resamples_44100_to_16k_streaming_matches_single_pass() {
        let input = sine(440.0, 44_100, 0.5);
        let single = offline_resample_mono(&input, 44_100, 16_000);

        let mut resampler = StreamingResampler::new(44_100, 16_000);
        let mut chunked = Vec::new();
        for chunk in input.chunks(333) {
            chunked.extend(resampler.process(chunk));
        }
        assert_eq!(single.len(), chunked.len());
        for (a, b) in single.iter().zip(chunked.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
        assert!((chunked.len() as i64 - 8_000).abs() <= 2);
    }

    #[test]
    fn constant_dc_is_preserved() {
        let input = vec![1.0f32; 4_800];
        let out = offline_resample_mono(&input, 48_000, 16_000);
        assert!(out.len() > 1_500);
        for v in &out[1..] {
            assert!((*v - 1.0).abs() < 0.02, "dc drifted to {v}");
        }
    }

    #[test]
    fn equal_rate_is_exact_passthrough() {
        let input: Vec<f32> = (0..128).map(|i| i as f32 * 0.01).collect();
        let out = offline_resample_mono(&input, 16_000, 16_000);
        assert_eq!(input, out);
    }

    #[test]
    fn reset_clears_state() {
        let mut resampler = StreamingResampler::new(48_000, 16_000);
        let first = resampler.process(&[0.5f32; 480]);
        resampler.reset();
        let second = resampler.process(&[0.5f32; 480]);
        assert_eq!(first.len(), second.len());
        assert!(second.iter().all(|v| (*v - 0.5).abs() < 0.05));
    }
}
