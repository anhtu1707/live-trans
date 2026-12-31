use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

use super::resampler::{downmix_to_mono, StreamingResampler, TARGET_SAMPLE_RATE};

pub struct MeterState {
    rms_bits: AtomicU32,
    peak_bits: AtomicU32,
}

impl Default for MeterState {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterState {
    pub fn new() -> Self {
        Self {
            rms_bits: AtomicU32::new(0f32.to_bits()),
            peak_bits: AtomicU32::new(0f32.to_bits()),
        }
    }

    pub fn update(&self, rms: f32, peak: f32) {
        let prev_rms = f32::from_bits(self.rms_bits.load(Ordering::Relaxed));
        let prev_peak = f32::from_bits(self.peak_bits.load(Ordering::Relaxed));
        let next_rms = rms.max(prev_rms * 0.82);
        let next_peak = peak.max(prev_peak * 0.9);
        self.rms_bits
            .store(next_rms.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
        self.peak_bits
            .store(next_peak.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }

    pub fn decay(&self) {
        let prev_rms = f32::from_bits(self.rms_bits.load(Ordering::Relaxed));
        let prev_peak = f32::from_bits(self.peak_bits.load(Ordering::Relaxed));
        self.rms_bits
            .store((prev_rms * 0.65).to_bits(), Ordering::Relaxed);
        self.peak_bits
            .store((prev_peak * 0.6).to_bits(), Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.rms_bits.store(0f32.to_bits(), Ordering::Relaxed);
        self.peak_bits.store(0f32.to_bits(), Ordering::Relaxed);
    }

    pub fn read(&self) -> (f32, f32) {
        (
            f32::from_bits(self.rms_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_bits.load(Ordering::Relaxed)),
        )
    }
}

pub struct AudioChannel {
    queue: Mutex<VecDeque<f32>>,
    capacity_samples: usize,
    dropped_samples: AtomicU64,
    notify: Notify,
}

impl AudioChannel {
    pub fn new(capacity_seconds: u32) -> Arc<Self> {
        let capacity_samples = (TARGET_SAMPLE_RATE as usize * capacity_seconds as usize).max(16_000);
        Arc::new(Self {
            queue: Mutex::new(VecDeque::with_capacity(capacity_samples)),
            capacity_samples,
            dropped_samples: AtomicU64::new(0),
            notify: Notify::new(),
        })
    }

    pub fn push(&self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        {
            let mut queue = match self.queue.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if samples.len() >= self.capacity_samples {
                let dropped = queue.len() + samples.len() - self.capacity_samples;
                queue.clear();
                queue.extend(samples[samples.len() - self.capacity_samples..].iter().copied());
                self.dropped_samples
                    .fetch_add(dropped as u64, Ordering::Relaxed);
            } else {
                let overflow = (queue.len() + samples.len()).saturating_sub(self.capacity_samples);
                if overflow > 0 {
                    for _ in 0..overflow {
                        queue.pop_front();
                    }
                    self.dropped_samples
                        .fetch_add(overflow as u64, Ordering::Relaxed);
                }
                queue.extend(samples.iter().copied());
            }
        }
        self.notify.notify_one();
    }

    pub fn try_drain(&self, out: &mut Vec<f32>, max_samples: usize) -> usize {
        let mut queue = match self.queue.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let count = queue.len().min(max_samples);
        out.extend(queue.drain(..count));
        count
    }

    pub async fn recv(&self, out: &mut Vec<f32>, max_samples: usize) -> usize {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let count = self.try_drain(out, max_samples);
            if count > 0 {
                return count;
            }
            notified.await;
        }
    }

    pub fn dropped_samples(&self) -> u64 {
        self.dropped_samples.load(Ordering::Relaxed)
    }

    pub fn reset_dropped(&self) {
        self.dropped_samples.store(0, Ordering::Relaxed);
    }

    pub fn clear(&self) {
        let mut queue = match self.queue.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        queue.clear();
    }
}

pub struct AudioProcessor {
    resampler: Option<StreamingResampler>,
    gain: f32,
    gate_threshold: Option<f32>,
    meter: Arc<MeterState>,
    duck_gain: Arc<AtomicU32>,
    channel: Arc<AudioChannel>,
    gate_was_open: bool,
}

impl AudioProcessor {
    pub fn new(
        source_rate: u32,
        gain_db: f32,
        noise_gate_db: f32,
        meter: Arc<MeterState>,
        duck_gain: Arc<AtomicU32>,
        channel: Arc<AudioChannel>,
    ) -> Self {
        let resampler = if source_rate == TARGET_SAMPLE_RATE {
            None
        } else {
            Some(StreamingResampler::new(source_rate, TARGET_SAMPLE_RATE))
        };
        let gate_threshold = if noise_gate_db > -90.0 {
            Some(10f32.powf(noise_gate_db / 20.0))
        } else {
            None
        };
        let gain = 10f32.powf(gain_db / 20.0);
        Self {
            resampler,
            gain,
            gate_threshold,
            meter,
            duck_gain,
            channel,
            gate_was_open: false,
        }
    }

    pub fn process_interleaved(&mut self, input: &[f32], channels: usize, source_rate: u32) {
        let mono = downmix_to_mono(input, channels.max(1));
        let processed = match &mut self.resampler {
            Some(resampler) => resampler.process(&mono),
            None if source_rate != TARGET_SAMPLE_RATE => {
                let mut resampler = StreamingResampler::new(source_rate, TARGET_SAMPLE_RATE);
                resampler.process(&mono)
            }
            None => mono,
        };
        self.process_16k_mono(&processed);
    }

    pub fn process_16k_mono(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let mut gated = Vec::with_capacity(samples.len());
        let gate_open = match self.gate_threshold {
            Some(threshold) => {
                let sum: f32 = samples.iter().map(|s| s * s).sum();
                let rms = (sum / samples.len() as f32).sqrt();
                rms >= threshold
            }
            None => true,
        };
        if gate_open || self.gate_was_open {
            let gain = if gate_open { self.gain } else { self.gain * 0.15 };
            gated.extend(samples.iter().map(|s| s * gain));
        } else {
            gated.resize(samples.len(), 0.0);
        }
        if gate_open != self.gate_was_open {
            self.gate_was_open = gate_open;
        }

        let mut sum_sq = 0.0f32;
        let mut peak = 0.0f32;
        for s in &gated {
            sum_sq += s * s;
            peak = peak.max(s.abs());
        }
        let rms = (sum_sq / gated.len() as f32).sqrt();
        self.meter.update(rms, peak);

        let duck = f32::from_bits(self.duck_gain.load(Ordering::Relaxed));
        if (duck - 1.0).abs() > 0.001 {
            for s in &mut gated {
                *s *= duck;
            }
        }
        self.channel.push(&gated);
    }
}
