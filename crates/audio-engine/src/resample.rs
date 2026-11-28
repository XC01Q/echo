//! Streaming windowed-sinc / linear-interpolation resampler to canonical 16 kHz mono PCM.

use echo_core::GEMINI_INPUT_SAMPLE_RATE;

use crate::convert::f32_to_i16;

/// Half-width of the Hann-windowed sinc kernel (total 2 * SINC_RADIUS = 8 taps).
const SINC_RADIUS: usize = 4;

/// Streaming resampler that converts mono `f32` audio from any `source_rate`
/// to `target_rate` (typically [`GEMINI_INPUT_SAMPLE_RATE`] = 16000 Hz)
/// seamlessly across chunk boundaries without allocations in hot loops.
#[derive(Debug, Clone)]
pub struct StreamingResampler {
    source_rate: u32,
    target_rate: u32,
    /// Source samples per output sample (`source_rate / target_rate`).
    step: f64,
    /// Current fractional read position relative to the start of the current input slice.
    phase: f64,
    /// Trailing samples from the previous chunk for cross-boundary interpolation.
    history: Vec<f32>,
    /// Reusable scratch buffer holding `history + current input`.
    scratch: Vec<f32>,
}

impl StreamingResampler {
    /// Create a new resampler targeting [`GEMINI_INPUT_SAMPLE_RATE`] (16 kHz).
    pub fn new_to_gemini(source_rate: u32) -> Self {
        Self::new(source_rate, GEMINI_INPUT_SAMPLE_RATE)
    }

    /// Create a new resampler from `source_rate` to `target_rate`.
    pub fn new(source_rate: u32, target_rate: u32) -> Self {
        let src = source_rate.max(1);
        let dst = target_rate.max(1);
        let step = (src as f64) / (dst as f64);
        Self {
            source_rate: src,
            target_rate: dst,
            step,
            phase: 0.0,
            history: vec![0.0; SINC_RADIUS],
            scratch: Vec::with_capacity(4096 + SINC_RADIUS),
        }
    }

    pub fn source_rate(&self) -> u32 {
        self.source_rate
    }

    pub fn target_rate(&self) -> u32 {
        self.target_rate
    }

    /// Reset internal phase and history state (e.g. on device reconnect).
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.history.fill(0.0);
        self.scratch.clear();
    }

    /// Resample mono `f32` `input` samples into `i16` `output` samples.
    ///
    /// Clears `output` before appending. When `output` has sufficient preallocated
    /// capacity, no heap allocations occur during processing.
    pub fn process_f32_to_i16(&mut self, input: &[f32], output: &mut Vec<i16>) {
        output.clear();
        if input.is_empty() {
            return;
        }

        if self.source_rate == self.target_rate {
            output.reserve(input.len());
            for &s in input {
                output.push(f32_to_i16(s));
            }
            return;
        }

        // Build contiguous view: [history (SINC_RADIUS) | input]
        self.scratch.clear();
        self.scratch.extend_from_slice(&self.history);
        self.scratch.extend_from_slice(input);

        let total_len = self.scratch.len();
        // We need at least SINC_RADIUS lookahead samples after the integer index to evaluate
        // the symmetric kernel cleanly, so stop when idx + SINC_RADIUS >= total_len.
        let limit = total_len.saturating_sub(SINC_RADIUS) as f64;

        // `pos` is in `scratch` coordinates, starting at `SINC_RADIUS + self.phase`.
        let mut pos = (SINC_RADIUS as f64) + self.phase;

        // For downsampling (step > 1.0), scale sinc cutoff by 1/step to attenuate aliasing.
        let cutoff = if self.step > 1.0 {
            1.0 / self.step
        } else {
            1.0
        };

        while pos < limit {
            let center = pos.floor() as isize;
            let frac = pos - (center as f64);

            let sample = if self.step <= 1.0 {
                // Upsampling or near-1:1: linear interpolation is crisp and exact
                let i0 = center as usize;
                let i1 = (i0 + 1).min(total_len - 1);
                let s0 = self.scratch[i0] as f64;
                let s1 = self.scratch[i1] as f64;
                s0 + (s1 - s0) * frac
            } else {
                // Downsampling: Hann-windowed sinc kernel
                let mut acc = 0.0_f64;
                let mut weight_sum = 0.0_f64;
                let radius = SINC_RADIUS as isize;
                for k in (-radius + 1)..=radius {
                    let idx = center + k;
                    if idx >= 0 && (idx as usize) < total_len {
                        let x = (k as f64) - frac;
                        let w = hann_window(x, SINC_RADIUS as f64) * sinc(x * cutoff);
                        acc += (self.scratch[idx as usize] as f64) * w;
                        weight_sum += w;
                    }
                }
                if weight_sum.abs() > 1e-9 {
                    acc / weight_sum
                } else {
                    self.scratch[center as usize] as f64
                }
            };

            output.push(f32_to_i16(sample as f32));
            pos += self.step;
        }

        // Advance phase relative to the end of `input` (next chunk's index 0).
        // `total_len - SINC_RADIUS` is the start of the next chunk in `scratch` coords,
        // wait: next chunk's sample 0 will sit at `scratch[SINC_RADIUS]`, and we consumed
        // up to `input.len()`, so the next position in `input`-relative coords is:
        let consumed = (total_len - SINC_RADIUS) as f64;
        self.phase = (pos - (SINC_RADIUS as f64)) - consumed;

        // Save last SINC_RADIUS samples into history.
        if total_len >= SINC_RADIUS {
            let start = total_len - SINC_RADIUS;
            self.history
                .copy_from_slice(&self.scratch[start..total_len]);
        }
    }
}

#[inline]
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-8 {
        1.0
    } else {
        let pix = std::f64::consts::PI * x;
        pix.sin() / pix
    }
}

#[inline]
fn hann_window(x: f64, radius: f64) -> f64 {
    if x.abs() >= radius {
        0.0
    } else {
        0.5 * (1.0 + (std::f64::consts::PI * x / radius).cos())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_passthrough_16khz() {
        let mut r = StreamingResampler::new_to_gemini(16_000);
        let input = vec![0.25_f32, -0.5, 0.0, 0.75];
        let mut out = Vec::new();
        r.process_f32_to_i16(&input, &mut out);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], f32_to_i16(0.25));
        assert_eq!(out[1], f32_to_i16(-0.5));
    }

    #[test]
    fn test_48khz_to_16khz_frame_count_across_chunks() {
        let mut r = StreamingResampler::new_to_gemini(48_000);
        // 1 second of 48 kHz = 48000 samples in 100 chunks of 480 samples
        let mut total_out = 0usize;
        let mut out = Vec::with_capacity(512);
        let chunk = vec![0.1_f32; 480];
        for _ in 0..100 {
            r.process_f32_to_i16(&chunk, &mut out);
            total_out += out.len();
        }
        // Expect ~16000 samples (within SINC_RADIUS lookahead tail = 4 samples)
        assert!((total_out as isize - 16_000).abs() <= 5, "got {total_out}");
    }

    #[test]
    fn test_44100hz_to_16khz_frame_count_and_tone_preservation() {
        let mut r = StreamingResampler::new_to_gemini(44_100);
        // 1 second of 440 Hz sine wave at 44100 Hz, fed in 441-sample chunks
        let mut total_out = 0usize;
        let mut out = Vec::with_capacity(512);
        let mut all_out = Vec::with_capacity(16_500);
        for chunk_idx in 0..100 {
            let mut chunk = Vec::with_capacity(441);
            for i in 0..441 {
                let sample_idx = chunk_idx * 441 + i;
                let s = (2.0 * std::f32::consts::PI * 440.0 * (sample_idx as f32) / 44_100.0).sin()
                    * 0.5;
                chunk.push(s);
            }
            r.process_f32_to_i16(&chunk, &mut out);
            total_out += out.len();
            all_out.extend_from_slice(&out);
        }
        assert!((total_out as isize - 16_000).abs() <= 5, "got {total_out}");

        // Verify signal energy is preserved (not zeroed or exploded)
        let (rms, peak) = crate::metrics::compute_rms_peak_i16(&all_out[100..]);
        assert!((peak - 0.5).abs() < 0.05, "peak={peak}");
        assert!((rms - 0.3535).abs() < 0.05, "rms={rms}");
    }
}
