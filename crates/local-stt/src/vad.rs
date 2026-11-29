use audio_engine::compute_rms_peak_i16;
use echo_core::{AudioFrame, GEMINI_INPUT_SAMPLE_RATE, VadSettings};
use std::collections::VecDeque;

/// Default canonical VAD sample rate (16 kHz mono PCM16).
pub const VAD_SAMPLE_RATE: u32 = GEMINI_INPUT_SAMPLE_RATE;

/// Internal analysis frame window (20 ms = 320 samples at 16 kHz).
const SUBFRAME_MS: u32 = 20;
/// Minimum active speech samples required to emit an utterance (40 ms = 640 samples at 16 kHz).
const MIN_SPEECH_MS: u32 = 40;
/// Lower bound for adaptive noise floor estimate.
const MIN_NOISE_FLOOR: f32 = 0.0005;
/// Upper bound for adaptive noise floor estimate.
const MAX_NOISE_FLOOR: f32 = 0.25;
/// Standard minimum zero-crossing rate for human speech (rejects DC / sub-30 Hz rumble).
const SPEECH_ZCR_MIN: f32 = 0.004;
/// Standard maximum zero-crossing rate for human speech (rejects Nyquist ultrasonic hiss).
const SPEECH_ZCR_MAX: f32 = 0.65;
/// Relaxed ZCR bounds when frame energy is strongly above onset threshold (2.5x).
const LOUD_SPEECH_ZCR_MIN: f32 = 0.002;
const LOUD_SPEECH_ZCR_MAX: f32 = 0.75;

/// Events emitted by [`SpeechSegmenter`] as PCM16 audio streams through the two-stage VAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VadEvent {
    /// Voice onset was detected (pre-roll has been prepended to the active utterance buffer).
    SpeechStarted,
    /// A bounded, complete utterance is ready for local STT transcription.
    UtteranceReady {
        pcm_i16: Vec<i16>,
        duration_ms: u32,
        started_at_ms: i64,
    },
    /// Active speech segment ended (either via silence hangover, `max_utterance_ms` cap, or flush).
    SpeechEnded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegmentState {
    Idle,
    Speaking {
        started_at_ms: i64,
        active_speech_samples: usize,
        silence_samples: usize,
    },
}

/// Pure-Rust 16 kHz PCM16 Two-Stage Voice Activity Detector & bounded utterance segmenter.
///
/// Stage 1: Adaptive RMS energy gate with exponential moving noise-floor tracking and hysteresis.
/// Stage 2: Zero-Crossing Rate (ZCR) speech discriminator rejecting DC/sub-30 Hz hum and ultrasonic hiss.
///
/// Buffering invariants:
/// - Pre-roll ring buffer (`pre_roll_ms`) is strictly bounded so initial syllables are preserved
///   without unbounded memory growth during long silence.
/// - Hangover timer (`silence_duration_ms`) keeps natural intra-word/intra-sentence pauses intact.
/// - Post-roll (`post_roll_ms`) retains a small trailing tail when trimming hangover silence.
/// - Hard utterance cap (`max_utterance_ms`) flushes sustained speech cleanly so memory is always bounded.
#[derive(Debug, Clone)]
pub struct SpeechSegmenter {
    settings: VadSettings,
    sample_rate: u32,
    state: SegmentState,
    noise_floor: f32,
    pre_roll: VecDeque<i16>,
    utterance_buf: Vec<i16>,
}

impl SpeechSegmenter {
    /// Construct a `SpeechSegmenter` operating at the canonical 16 kHz mono sample rate.
    pub fn new(settings: VadSettings) -> Self {
        Self::with_sample_rate(settings, VAD_SAMPLE_RATE)
    }

    /// Construct a `SpeechSegmenter` for a specific mono PCM16 sample rate (clamped to `>= 8000` Hz).
    pub fn with_sample_rate(settings: VadSettings, sample_rate: u32) -> Self {
        let safe_sr = sample_rate.max(8_000);
        let pre_roll_cap = ms_to_samples(settings.pre_roll_ms, safe_sr);
        let init_noise_floor = (settings.speech_threshold * 0.25).clamp(MIN_NOISE_FLOOR, 0.05);
        Self {
            settings,
            sample_rate: safe_sr,
            state: SegmentState::Idle,
            noise_floor: init_noise_floor,
            pre_roll: VecDeque::with_capacity(pre_roll_cap),
            utterance_buf: Vec::new(),
        }
    }

    /// Update VAD parameters live (trims pre-roll if the new cap is smaller).
    pub fn update_settings(&mut self, settings: VadSettings) {
        self.settings = settings;
        let pre_roll_cap = self.pre_roll_max_samples();
        while self.pre_roll.len() > pre_roll_cap {
            self.pre_roll.pop_front();
        }
    }

    /// Current VAD settings.
    pub fn settings(&self) -> &VadSettings {
        &self.settings
    }

    /// Configured sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Returns `true` when currently inside an active speech segment.
    pub fn is_speaking(&self) -> bool {
        matches!(self.state, SegmentState::Speaking { .. })
    }

    /// Current adaptive background noise floor estimate (normalized `[0.0, 1.0]`).
    pub fn noise_floor(&self) -> f32 {
        self.noise_floor
    }

    /// Number of PCM samples currently buffered in the active utterance.
    pub fn buffered_samples(&self) -> usize {
        self.utterance_buf.len()
    }

    /// Number of PCM samples currently buffered in the pre-roll ring buffer.
    pub fn pre_roll_samples(&self) -> usize {
        self.pre_roll.len()
    }

    /// Reset internal state and clear all audio buffers.
    pub fn reset(&mut self) {
        self.state = SegmentState::Idle;
        self.pre_roll.clear();
        self.utterance_buf.clear();
        self.noise_floor = (self.settings.speech_threshold * 0.25).clamp(MIN_NOISE_FLOOR, 0.05);
    }

    /// Convenience wrapper accepting an [`echo_core::AudioFrame`].
    pub fn push_audio_frame(&mut self, frame: &AudioFrame) -> Vec<VadEvent> {
        let ts = i64::try_from(frame.timestamp_ms).unwrap_or(i64::MAX);
        self.push_pcm(&frame.pcm_i16, ts)
    }

    /// Feed a slice of mono PCM16 samples starting at `timestamp_ms`.
    ///
    /// Automatically splits large chunks into internal 20 ms analysis sub-frames so pre-roll,
    /// hangover silence, and `max_utterance_ms` limits remain exact regardless of caller chunk size.
    pub fn push_pcm(&mut self, pcm_i16: &[i16], timestamp_ms: i64) -> Vec<VadEvent> {
        if pcm_i16.is_empty() {
            return Vec::new();
        }

        let subframe_samples = ms_to_samples(SUBFRAME_MS, self.sample_rate).max(1);
        let mut events = Vec::new();
        let mut offset = 0usize;

        while offset < pcm_i16.len() {
            let end = (offset + subframe_samples).min(pcm_i16.len());
            let sub = &pcm_i16[offset..end];
            let sub_ts = timestamp_ms.saturating_add(samples_to_ms_i64(offset, self.sample_rate));
            self.process_subframe(sub, sub_ts, &mut events);
            offset = end;
        }

        events
    }

    /// Force-finalize any in-progress speech segment (e.g., on session stop or manual "Answer Now").
    pub fn flush(&mut self, _timestamp_ms: i64) -> Vec<VadEvent> {
        let mut events = Vec::new();
        if let SegmentState::Speaking {
            started_at_ms,
            active_speech_samples,
            silence_samples,
        } = self.state
        {
            self.finalize_utterance(
                started_at_ms,
                active_speech_samples,
                silence_samples,
                &mut events,
            );
        }
        events
    }

    fn process_subframe(&mut self, sub: &[i16], sub_ts: i64, events: &mut Vec<VadEvent>) {
        let (rms, _peak) = compute_rms_peak_i16(sub);
        let zcr = compute_zero_crossing_rate(sub);

        let onset_threshold = self.effective_onset_threshold();
        let continue_threshold = onset_threshold * 0.75;
        let is_speaking = self.is_speaking();
        let energy_threshold = if is_speaking {
            continue_threshold
        } else {
            onset_threshold
        };

        let is_speech =
            classify_speech_frame(rms, zcr, sub.len(), energy_threshold, onset_threshold);

        match self.state {
            SegmentState::Idle => {
                if is_speech {
                    let pre_roll_len = self.pre_roll.len();
                    let pre_roll_ms = samples_to_ms_i64(pre_roll_len, self.sample_rate);
                    let started_at_ms = sub_ts.saturating_sub(pre_roll_ms);

                    self.utterance_buf.clear();
                    self.utterance_buf.reserve(pre_roll_len + sub.len());
                    self.utterance_buf.extend(self.pre_roll.drain(..));
                    self.utterance_buf.extend_from_slice(sub);

                    self.state = SegmentState::Speaking {
                        started_at_ms,
                        active_speech_samples: sub.len(),
                        silence_samples: 0,
                    };
                    events.push(VadEvent::SpeechStarted);

                    // Enforce hard cap even if pre-roll + first frame immediately reaches max.
                    let max_samples = self.max_utterance_samples();
                    if self.utterance_buf.len() >= max_samples {
                        self.utterance_buf.truncate(max_samples);
                        self.finalize_utterance(started_at_ms, sub.len(), 0, events);
                    }
                } else {
                    self.update_noise_floor(rms);
                    self.push_pre_roll(sub);
                }
            }
            SegmentState::Speaking {
                started_at_ms,
                mut active_speech_samples,
                mut silence_samples,
            } => {
                let max_samples = self.max_utterance_samples();
                let remaining_cap = max_samples.saturating_sub(self.utterance_buf.len());
                let take_len = sub.len().min(remaining_cap);
                self.utterance_buf.extend_from_slice(&sub[..take_len]);

                if is_speech {
                    active_speech_samples = active_speech_samples.saturating_add(take_len);
                    silence_samples = 0;
                } else {
                    silence_samples = silence_samples.saturating_add(take_len);
                    // Slowly adapt noise floor only when energy is clearly below onset.
                    if rms < onset_threshold * 0.6 {
                        self.update_noise_floor(rms);
                    }
                }

                // 1. Hard cap check: strictly bound utterance memory.
                if self.utterance_buf.len() >= max_samples {
                    self.finalize_utterance(
                        started_at_ms,
                        active_speech_samples,
                        silence_samples,
                        events,
                    );
                    // If the subframe had leftover samples beyond the cap, process them in Idle state.
                    if take_len < sub.len() {
                        let rem_ts =
                            sub_ts.saturating_add(samples_to_ms_i64(take_len, self.sample_rate));
                        self.process_subframe(&sub[take_len..], rem_ts, events);
                    }
                    return;
                }

                // 2. Silence hangover completion check.
                let hangover_samples = self.silence_hangover_samples();
                if silence_samples >= hangover_samples {
                    self.finalize_utterance(
                        started_at_ms,
                        active_speech_samples,
                        silence_samples,
                        events,
                    );
                    return;
                }

                self.state = SegmentState::Speaking {
                    started_at_ms,
                    active_speech_samples,
                    silence_samples,
                };
            }
        }
    }

    fn finalize_utterance(
        &mut self,
        started_at_ms: i64,
        active_speech_samples: usize,
        silence_samples: usize,
        events: &mut Vec<VadEvent>,
    ) {
        let post_roll_samples = self.post_roll_samples();
        let trim_silence = silence_samples.saturating_sub(post_roll_samples);
        if trim_silence > 0 && trim_silence < self.utterance_buf.len() {
            let new_len = self.utterance_buf.len() - trim_silence;
            self.utterance_buf.truncate(new_len);
        }

        let min_speech_samples = ms_to_samples(MIN_SPEECH_MS, self.sample_rate);
        let pcm_i16 = std::mem::take(&mut self.utterance_buf);
        self.state = SegmentState::Idle;

        if active_speech_samples >= min_speech_samples && !pcm_i16.is_empty() {
            let duration_ms = samples_to_ms_u32(pcm_i16.len(), self.sample_rate);
            events.push(VadEvent::UtteranceReady {
                pcm_i16,
                duration_ms,
                started_at_ms,
            });
        }
        events.push(VadEvent::SpeechEnded);
    }

    fn effective_onset_threshold(&self) -> f32 {
        let base_threshold = self.settings.speech_threshold.clamp(0.001, 0.5);
        let sensitivity = self.settings.sensitivity.clamp(0.0, 1.0);
        // sensitivity 0.0 -> 4.0x noise floor; 0.6 -> 2.44x; 1.0 -> 1.4x.
        let snr_multiplier = 4.0 - sensitivity * 2.6;
        base_threshold.max(self.noise_floor * snr_multiplier)
    }

    fn update_noise_floor(&mut self, rms: f32) {
        if !rms.is_finite() || rms < 0.0 {
            return;
        }
        // Track downward noise drops faster than upward noise bursts so speech onset doesn't pull floor up.
        let alpha = if rms < self.noise_floor { 0.15 } else { 0.04 };
        self.noise_floor = ((1.0 - alpha) * self.noise_floor + alpha * rms)
            .clamp(MIN_NOISE_FLOOR, MAX_NOISE_FLOOR);
    }

    fn push_pre_roll(&mut self, samples: &[i16]) {
        let cap = self.pre_roll_max_samples();
        if cap == 0 {
            self.pre_roll.clear();
            return;
        }
        if samples.len() >= cap {
            self.pre_roll.clear();
            self.pre_roll
                .extend(samples[samples.len() - cap..].iter().copied());
            return;
        }
        let overflow = self
            .pre_roll
            .len()
            .saturating_add(samples.len())
            .saturating_sub(cap);
        if overflow > 0 {
            self.pre_roll.drain(..overflow);
        }
        self.pre_roll.extend(samples.iter().copied());
    }

    fn pre_roll_max_samples(&self) -> usize {
        // Cap pre-roll to <= 2000 ms to guarantee bounded ring buffer memory.
        ms_to_samples(self.settings.pre_roll_ms.min(2_000), self.sample_rate)
    }

    fn post_roll_samples(&self) -> usize {
        ms_to_samples(self.settings.post_roll_ms.min(2_000), self.sample_rate)
    }

    fn silence_hangover_samples(&self) -> usize {
        ms_to_samples(self.settings.silence_duration_ms.max(100), self.sample_rate)
    }

    fn max_utterance_samples(&self) -> usize {
        // Hard upper ceiling of 60 seconds even if misconfigured, minimum 500 ms.
        let clamped_ms = self.settings.max_utterance_ms.clamp(500, 60_000);
        ms_to_samples(clamped_ms, self.sample_rate)
    }
}

/// Compute normalized Zero-Crossing Rate (`[0.0, 1.0]`) for a PCM16 slice.
pub fn compute_zero_crossing_rate(samples: &[i16]) -> f32 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut crossings = 0usize;
    for window in samples.windows(2) {
        let a = window[0];
        let b = window[1];
        if (a >= 0 && b < 0) || (a < 0 && b >= 0) {
            crossings += 1;
        }
    }
    crossings as f32 / (samples.len() - 1) as f32
}

fn classify_speech_frame(
    rms: f32,
    zcr: f32,
    frame_len: usize,
    energy_threshold: f32,
    onset_threshold: f32,
) -> bool {
    // Stage 1: Energy gate
    if !rms.is_finite() || rms < energy_threshold {
        return false;
    }

    // Stage 2: Zero-Crossing Rate discriminator
    if frame_len < 8 {
        return true;
    }
    if rms >= onset_threshold * 2.5 {
        (LOUD_SPEECH_ZCR_MIN..=LOUD_SPEECH_ZCR_MAX).contains(&zcr)
    } else {
        (SPEECH_ZCR_MIN..=SPEECH_ZCR_MAX).contains(&zcr)
    }
}

fn ms_to_samples(ms: u32, sample_rate: u32) -> usize {
    ((ms as u64 * sample_rate as u64) / 1000) as usize
}

fn samples_to_ms_u32(samples: usize, sample_rate: u32) -> u32 {
    ((samples as u64 * 1000) / sample_rate as u64) as u32
}

fn samples_to_ms_i64(samples: usize, sample_rate: u32) -> i64 {
    ((samples as u64 * 1000) / sample_rate as u64) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn silence_ms(ms: u32) -> Vec<i16> {
        vec![0i16; ms_to_samples(ms, VAD_SAMPLE_RATE)]
    }

    /// Generate a synthetic speech-like voiced sine burst at `freq_hz` with amplitude in `[0.0, 1.0]`.
    fn tone_ms(ms: u32, freq_hz: f32, amplitude: f32) -> Vec<i16> {
        let len = ms_to_samples(ms, VAD_SAMPLE_RATE);
        (0..len)
            .map(|i| {
                let t = i as f32 / VAD_SAMPLE_RATE as f32;
                let s = (TAU * freq_hz * t).sin() * amplitude * 32_767.0;
                s.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
            })
            .collect()
    }

    #[test]
    fn digital_silence_produces_zero_utterances() {
        let mut vad = SpeechSegmenter::new(VadSettings::default());
        let mut events = Vec::new();
        let chunk = silence_ms(40);
        for i in 0..100 {
            events.extend(vad.push_pcm(&chunk, i * 40));
        }
        events.extend(vad.flush(4000));
        assert!(
            events.is_empty(),
            "digital silence must produce 0 events, got: {events:?}"
        );
        assert!(!vad.is_speaking());
    }

    #[test]
    fn speech_burst_includes_pre_roll_and_post_roll() {
        let settings = VadSettings {
            pre_roll_ms: 300,
            post_roll_ms: 200,
            silence_duration_ms: 500,
            max_utterance_ms: 15_000,
            ..VadSettings::default()
        };
        let mut vad = SpeechSegmenter::new(settings);
        let mut events = Vec::new();

        // Feed 400 ms of quiet ambient lead-in (low non-zero marker samples below speech threshold).
        let quiet_lead = vec![12i16; ms_to_samples(400, VAD_SAMPLE_RATE)];
        events.extend(vad.push_pcm(&quiet_lead, 0));
        assert!(events.is_empty());
        assert_eq!(vad.pre_roll_samples(), ms_to_samples(300, VAD_SAMPLE_RATE));

        // Feed 400 ms of speech at 440 Hz.
        let speech = tone_ms(400, 440.0, 0.25);
        events.extend(vad.push_pcm(&speech, 400));
        assert!(events.contains(&VadEvent::SpeechStarted));
        assert!(vad.is_speaking());

        // Feed 600 ms of trailing silence (> silence_duration_ms = 500 ms).
        let tail = silence_ms(600);
        events.extend(vad.push_pcm(&tail, 800));
        assert!(!vad.is_speaking());

        let utterances: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                VadEvent::UtteranceReady {
                    pcm_i16,
                    duration_ms,
                    started_at_ms,
                } => Some((pcm_i16, *duration_ms, *started_at_ms)),
                _ => None,
            })
            .collect();
        assert_eq!(utterances.len(), 1);
        let (pcm, duration_ms, started_at_ms) = utterances[0];
        // Pre-roll (300 ms) + speech (400 ms) + post-roll (200 ms) = 900 ms.
        assert_eq!(
            started_at_ms, 100,
            "started_at_ms should include 300 ms pre-roll"
        );
        assert!(
            (860..=940).contains(&duration_ms),
            "expected ~900 ms utterance including pre-roll & post-roll, got {duration_ms} ms"
        );
        // Verify pre-roll marker samples are at the very start of the utterance.
        assert_eq!(pcm[0], 12);
        assert_eq!(pcm[100], 12);
    }

    #[test]
    fn brief_intra_word_pause_stays_single_utterance() {
        let settings = VadSettings {
            pre_roll_ms: 200,
            post_roll_ms: 150,
            silence_duration_ms: 700,
            max_utterance_ms: 15_000,
            ..VadSettings::default()
        };
        let mut vad = SpeechSegmenter::new(settings);
        let mut events = Vec::new();

        // Word 1 (300 ms) + short pause (300 ms < 700 ms) + Word 2 (300 ms) + final silence (800 ms)
        events.extend(vad.push_pcm(&tone_ms(300, 350.0, 0.25), 0));
        events.extend(vad.push_pcm(&silence_ms(300), 300));
        assert!(vad.is_speaking(), "must stay speaking during brief pause");
        events.extend(vad.push_pcm(&tone_ms(300, 500.0, 0.25), 600));
        events.extend(vad.push_pcm(&silence_ms(800), 900));

        let utterance_count = events
            .iter()
            .filter(|e| matches!(e, VadEvent::UtteranceReady { .. }))
            .count();
        assert_eq!(
            utterance_count, 1,
            "brief pause must remain a single utterance"
        );
    }

    #[test]
    fn sustained_speech_exceeding_max_utterance_flushes_cleanly_with_bounded_buffer() {
        let settings = VadSettings {
            pre_roll_ms: 100,
            post_roll_ms: 100,
            silence_duration_ms: 700,
            max_utterance_ms: 2_000,
            ..VadSettings::default()
        };
        let max_samples = ms_to_samples(2_000, VAD_SAMPLE_RATE);
        let mut vad = SpeechSegmenter::new(settings);
        let mut events = Vec::new();

        // Feed 5.2 seconds of continuous speech in 40 ms chunks.
        let chunk = tone_ms(40, 440.0, 0.30);
        for i in 0..130 {
            let evs = vad.push_pcm(&chunk, i * 40);
            // Buffer must NEVER exceed max_samples.
            assert!(
                vad.buffered_samples() <= max_samples,
                "buffer exceeded max_samples: {} > {}",
                vad.buffered_samples(),
                max_samples
            );
            events.extend(evs);
        }
        events.extend(vad.flush(130 * 40));

        let utterances: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                VadEvent::UtteranceReady {
                    pcm_i16,
                    duration_ms,
                    ..
                } => Some((pcm_i16.len(), *duration_ms)),
                _ => None,
            })
            .collect();

        assert!(
            utterances.len() >= 2,
            "expected >= 2 bounded utterances for 5.2s speech with 2s cap, got {}",
            utterances.len()
        );
        for (len, dur) in utterances {
            assert!(len <= max_samples, "utterance length {len} > {max_samples}");
            assert!(dur <= 2_000, "utterance duration {dur} > 2000 ms");
        }
    }

    #[test]
    fn zcr_rejects_pure_dc_offset_signal() {
        let mut vad = SpeechSegmenter::new(VadSettings::default());
        // Constant DC offset has high RMS (~0.3) but ZCR = 0.0 -> rejected by Stage 2!
        let dc_block = vec![10_000i16; ms_to_samples(1_000, VAD_SAMPLE_RATE)];
        let events = vad.push_pcm(&dc_block, 0);
        assert!(
            events.is_empty(),
            "pure DC offset must be rejected by ZCR stage"
        );
    }
}
