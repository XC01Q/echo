//! Sample format conversion and multi-channel downmixing utilities.

/// Convert a normalized `f32` sample (`-1.0..=1.0`) to signed 16-bit PCM.
#[inline]
pub fn f32_to_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    let clamped = sample.clamp(-1.0, 1.0);
    if clamped <= -1.0 {
        i16::MIN
    } else if clamped >= 1.0 {
        i16::MAX
    } else {
        (clamped * 32767.0).round() as i16
    }
}

/// Convert a signed 16-bit PCM sample to normalized `f32` (`-1.0..=1.0`).
#[inline]
pub fn i16_to_f32(sample: i16) -> f32 {
    if sample == i16::MIN {
        -1.0
    } else {
        (sample as f32) / 32767.0
    }
}

/// Convert a slice of `f32` samples to `i16` into a reusable `output` buffer.
pub fn f32_slice_to_i16(input: &[f32], output: &mut Vec<i16>) {
    output.clear();
    output.reserve(input.len());
    for &s in input {
        output.push(f32_to_i16(s));
    }
}

/// Convert a slice of `i16` samples to normalized `f32` into a reusable `output` buffer.
pub fn i16_slice_to_f32(input: &[i16], output: &mut Vec<f32>) {
    output.clear();
    output.reserve(input.len());
    for &s in input {
        output.push(i16_to_f32(s));
    }
}

/// Convert a 24-bit signed PCM sample stored in the lower 24 bits of an `i32`
/// (right-justified / LSB-aligned, sign-extended) to `i16`.
#[inline]
pub fn i24_lsb_in_i32_to_i16(sample: i32) -> i16 {
    let clamped = sample.clamp(-8_388_608, 8_388_607);
    (clamped >> 8) as i16
}

/// Convert a 24-bit signed PCM sample stored in the upper 24 bits of an `i32`
/// (left-justified / MSB-aligned, e.g. WASAPI `wBitsPerSample=32, wValidBitsPerSample=24`) to `i16`.
#[inline]
pub fn i24_msb_in_i32_to_i16(sample: i32) -> i16 {
    (sample >> 16) as i16
}

/// Convert a slice of LSB-aligned 24-bit-in-32-bit PCM samples to `i16`.
pub fn i24_lsb_in_i32_slice_to_i16(input: &[i32], output: &mut Vec<i16>) {
    output.clear();
    output.reserve(input.len());
    for &s in input {
        output.push(i24_lsb_in_i32_to_i16(s));
    }
}

/// Convert a slice of MSB-aligned 24-bit-in-32-bit PCM samples to `i16`.
pub fn i24_msb_in_i32_slice_to_i16(input: &[i32], output: &mut Vec<i16>) {
    output.clear();
    output.reserve(input.len());
    for &s in input {
        output.push(i24_msb_in_i32_to_i16(s));
    }
}

/// Downmix interleaved multi-channel `f32` audio (1, 2, 4, 6, 8, etc. channels) to mono `f32`.
///
/// Averages all channels in each frame to prevent clipping across arbitrary channel layouts.
pub fn downmix_to_mono_f32(interleaved: &[f32], channels: u16, output: &mut Vec<f32>) {
    output.clear();
    let ch = channels.max(1) as usize;
    if ch == 1 {
        output.extend_from_slice(interleaved);
        return;
    }
    let frames = interleaved.len() / ch;
    output.reserve(frames);
    let inv = 1.0 / (ch as f32);
    for frame in interleaved.chunks_exact(ch) {
        let sum: f32 = frame.iter().copied().sum();
        output.push((sum * inv).clamp(-1.0, 1.0));
    }
}

/// Downmix interleaved multi-channel `i16` audio (1, 2, 4, 6, 8, etc. channels) to mono `i16`.
pub fn downmix_to_mono_i16(interleaved: &[i16], channels: u16, output: &mut Vec<i16>) {
    output.clear();
    let ch = channels.max(1) as usize;
    if ch == 1 {
        output.extend_from_slice(interleaved);
        return;
    }
    let frames = interleaved.len() / ch;
    output.reserve(frames);
    let ch_i32 = ch as i32;
    for frame in interleaved.chunks_exact(ch) {
        let sum: i32 = frame.iter().map(|&s| s as i32).sum();
        output.push((sum / ch_i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_f32_to_i16_bounds_and_nan() {
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(1.0), i16::MAX);
        assert_eq!(f32_to_i16(-1.0), i16::MIN);
        assert_eq!(f32_to_i16(2.5), i16::MAX);
        assert_eq!(f32_to_i16(-2.5), i16::MIN);
        assert_eq!(f32_to_i16(f32::NAN), 0);
        assert_eq!(f32_to_i16(f32::INFINITY), 0);
    }

    #[test]
    fn test_i24_in_i32_conversions() {
        // Max positive 24-bit LSB-aligned: 0x007F_FFFF -> 0x7FFF (32767)
        assert_eq!(i24_lsb_in_i32_to_i16(0x007F_FFFF), 32767);
        // Min negative 24-bit LSB-aligned: -8388608 -> -32768
        assert_eq!(i24_lsb_in_i32_to_i16(-8_388_608), -32768);
        assert_eq!(i24_lsb_in_i32_to_i16(0), 0);

        // MSB-aligned 24-bit-in-32-bit
        assert_eq!(i24_msb_in_i32_to_i16(0x7FFF_FF00u32 as i32), 32767);
        assert_eq!(i24_msb_in_i32_to_i16(i32::MIN), -32768);
        assert_eq!(i24_msb_in_i32_to_i16(0), 0);
    }

    #[test]
    fn test_stereo_and_5_1_downmix() {
        let mut out_f32 = Vec::new();
        // Stereo: (1.0, -1.0) -> 0.0, (0.5, 0.5) -> 0.5
        downmix_to_mono_f32(&[1.0, -1.0, 0.5, 0.5], 2, &mut out_f32);
        assert_eq!(out_f32.len(), 2);
        assert!((out_f32[0] - 0.0).abs() < 1e-6);
        assert!((out_f32[1] - 0.5).abs() < 1e-6);

        // 5.1 (6 channels): 2 frames
        let six_ch = [
            0.6, 0.6, 0.6, 0.0, 0.0, 0.0, // avg = 1.8 / 6 = 0.3
            -0.6, -0.6, -0.6, -0.6, -0.6, -0.6, // avg = -0.6
        ];
        downmix_to_mono_f32(&six_ch, 6, &mut out_f32);
        assert_eq!(out_f32.len(), 2);
        assert!((out_f32[0] - 0.3).abs() < 1e-5);
        assert!((out_f32[1] + 0.6).abs() < 1e-5);

        // 8-channel i16 downmix
        let mut out_i16 = Vec::new();
        let eight_ch = [8000i16, 8000, 8000, 8000, 0, 0, 0, 0];
        downmix_to_mono_i16(&eight_ch, 8, &mut out_i16);
        assert_eq!(out_i16, vec![4000]);
    }
}
