//! Clock-drift-safe non-blocking mixer for Combined (System + Microphone) capture.

use std::collections::VecDeque;

use crate::convert::{f32_to_i16, i16_to_f32};

/// Configuration for [`CombinedMixer`].
#[derive(Debug, Clone, Copy)]
pub struct MixerConfig {
    /// Gain applied to system loopback audio (default `1.0`).
    pub system_gain: f32,
    /// Gain applied to microphone audio (default `1.0`).
    pub mic_gain: f32,
    /// Maximum buffered samples per stream before trimming oldest samples to bound clock drift.
    /// Default: 3200 samples (200 ms @ 16 kHz).
    pub max_drift_samples: usize,
}

impl Default for MixerConfig {
    fn default() -> Self {
        Self {
            system_gain: 1.0,
            mic_gain: 1.0,
            max_drift_samples: 3_200,
        }
    }
}

/// Soft-clip an `f32` sum using `tanh` so overlapping loud sources never harsh-clip.
#[inline]
pub fn soft_clip_f32(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    sample.tanh().clamp(-1.0, 1.0)
}

/// Mixes two independent 16 kHz mono `i16` streams (system loopback + microphone)
/// with soft-clipping and bounded drift buffers.
#[derive(Debug)]
pub struct CombinedMixer {
    config: MixerConfig,
    system_buf: VecDeque<i16>,
    mic_buf: VecDeque<i16>,
    system_trimmed: u64,
    mic_trimmed: u64,
}

impl CombinedMixer {
    pub fn new(config: MixerConfig) -> Self {
        let cap = config.max_drift_samples.max(640);
        Self {
            config,
            system_buf: VecDeque::with_capacity(cap),
            mic_buf: VecDeque::with_capacity(cap),
            system_trimmed: 0,
            mic_trimmed: 0,
        }
    }

    pub fn system_trimmed(&self) -> u64 {
        self.system_trimmed
    }

    pub fn mic_trimmed(&self) -> u64 {
        self.mic_trimmed
    }

    /// Push 16 kHz mono `i16` samples from the system loopback stream.
    pub fn push_system(&mut self, samples: &[i16]) {
        self.system_buf.extend(samples.iter().copied());
        let max = self.config.max_drift_samples.max(1);
        while self.system_buf.len() > max {
            self.system_buf.pop_front();
            self.system_trimmed += 1;
        }
    }

    /// Push 16 kHz mono `i16` samples from the microphone stream.
    pub fn push_mic(&mut self, samples: &[i16]) {
        self.mic_buf.extend(samples.iter().copied());
        let max = self.config.max_drift_samples.max(1);
        while self.mic_buf.len() > max {
            self.mic_buf.pop_front();
            self.mic_trimmed += 1;
        }
    }

    /// Mix up to `max_samples` available samples into `output` (cleared first).
    ///
    /// If both streams have data, mixes sample-by-sample with `tanh` soft clipping.
    /// If only one stream has data (e.g. due to clock drift or one side being silent),
    /// drains the available stream paired with silence (`0`) so neither stream stalls.
    pub fn drain_mixed(&mut self, max_samples: usize, output: &mut Vec<i16>) {
        output.clear();
        let available = self
            .system_buf
            .len()
            .max(self.mic_buf.len())
            .min(max_samples);
        output.reserve(available);
        for _ in 0..available {
            let sys = self.system_buf.pop_front().unwrap_or(0);
            let mic = self.mic_buf.pop_front().unwrap_or(0);
            let mixed =
                i16_to_f32(sys) * self.config.system_gain + i16_to_f32(mic) * self.config.mic_gain;
            output.push(f32_to_i16(soft_clip_f32(mixed)));
        }
    }

    /// Drain mixed samples only where both streams have aligned samples, or all if `flush_single` is true.
    pub fn drain_aligned(&mut self, output: &mut Vec<i16>) {
        output.clear();
        let common = self.system_buf.len().min(self.mic_buf.len());
        output.reserve(common);
        for _ in 0..common {
            let sys = self.system_buf.pop_front().unwrap_or(0);
            let mic = self.mic_buf.pop_front().unwrap_or(0);
            let mixed =
                i16_to_f32(sys) * self.config.system_gain + i16_to_f32(mic) * self.config.mic_gain;
            output.push(f32_to_i16(soft_clip_f32(mixed)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_soft_clipping_prevents_overflow() {
        let mut mixer = CombinedMixer::new(MixerConfig::default());
        // Both streams at max positive amplitude
        mixer.push_system(&[i16::MAX; 640]);
        mixer.push_mic(&[i16::MAX; 640]);

        let mut out = Vec::new();
        mixer.drain_aligned(&mut out);
        assert_eq!(out.len(), 640);
        // tanh(2.0) ~= 0.964 -> ~31588, never wraps negative!
        assert!(out[0] > 30_000);
    }

    #[test]
    fn test_clock_drift_trims_oldest_without_blocking() {
        let mut mixer = CombinedMixer::new(MixerConfig {
            max_drift_samples: 100,
            ..Default::default()
        });
        mixer.push_system(&[500i16; 150]);
        assert_eq!(mixer.system_trimmed(), 50);

        let mut out = Vec::new();
        mixer.drain_mixed(200, &mut out);
        assert_eq!(out.len(), 100);
    }
}
