//! Audio level metering (RMS, peak) and silence detection.

/// Default RMS threshold below which a frame is considered silent (~ -60 dBFS).
pub const DEFAULT_SILENCE_THRESHOLD: f32 = 0.001;

/// Computed signal level metrics for an audio frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioMetrics {
    /// Root-mean-square level normalized to `0.0..=1.0`.
    pub rms: f32,
    /// Peak absolute sample amplitude normalized to `0.0..=1.0`.
    pub peak: f32,
    /// Whether the frame's RMS is below the configured silence threshold.
    pub is_silent: bool,
}

/// Compute normalized `(rms, peak)` in `0.0..=1.0` for `i16` PCM samples.
pub fn compute_rms_peak_i16(samples: &[i16]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq: f64 = 0.0;
    let mut peak: f32 = 0.0;
    for &s in samples {
        let norm = (s as f32 / 32768.0).abs().min(1.0);
        if norm > peak {
            peak = norm;
        }
        let n64 = norm as f64;
        sum_sq += n64 * n64;
    }
    let rms = ((sum_sq / samples.len() as f64).sqrt() as f32).clamp(0.0, 1.0);
    (rms, peak.clamp(0.0, 1.0))
}

/// Compute normalized `(rms, peak)` in `0.0..=1.0` for `f32` PCM samples.
pub fn compute_rms_peak_f32(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq: f64 = 0.0;
    let mut peak: f32 = 0.0;
    for &s in samples {
        let norm = if s.is_finite() { s.abs().min(1.0) } else { 0.0 };
        if norm > peak {
            peak = norm;
        }
        let n64 = norm as f64;
        sum_sq += n64 * n64;
    }
    let rms = ((sum_sq / samples.len() as f64).sqrt() as f32).clamp(0.0, 1.0);
    (rms, peak.clamp(0.0, 1.0))
}

/// Return `true` if `rms` is at or below `threshold`.
#[inline]
pub fn is_silent(rms: f32, threshold: f32) -> bool {
    rms <= threshold
}

/// Analyze `i16` PCM samples into [`AudioMetrics`].
pub fn analyze_i16(samples: &[i16], silence_threshold: f32) -> AudioMetrics {
    let (rms, peak) = compute_rms_peak_i16(samples);
    AudioMetrics {
        rms,
        peak,
        is_silent: is_silent(rms, silence_threshold),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_silence_and_empty() {
        assert_eq!(compute_rms_peak_i16(&[]), (0.0, 0.0));
        let zeros = vec![0i16; 640];
        let m = analyze_i16(&zeros, DEFAULT_SILENCE_THRESHOLD);
        assert_eq!(m.rms, 0.0);
        assert_eq!(m.peak, 0.0);
        assert!(m.is_silent);
    }

    #[test]
    fn test_full_scale_square_wave() {
        let wave = vec![32767i16, -32768, 32767, -32768];
        let m = analyze_i16(&wave, DEFAULT_SILENCE_THRESHOLD);
        assert!((m.peak - 1.0).abs() < 1e-4);
        assert!((m.rms - 1.0).abs() < 1e-4);
        assert!(!m.is_silent);
    }

    #[test]
    fn test_sine_wave_rms_and_peak() {
        let mut wave = Vec::with_capacity(1600);
        for i in 0..1600 {
            let s = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 16000.0).sin() * 0.5;
            wave.push((s * 32767.0) as i16);
        }
        let (rms, peak) = compute_rms_peak_i16(&wave);
        assert!((peak - 0.5).abs() < 0.01);
        // RMS of sine with amplitude 0.5 is 0.5 / sqrt(2) ~= 0.3535
        assert!((rms - 0.3535).abs() < 0.01);
    }
}
