//! Bounded audio frame chunker and non-blocking drop-oldest queue.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use echo_core::{AudioFrame, GEMINI_INPUT_CHANNELS, GEMINI_INPUT_SAMPLE_RATE};
use tokio::sync::mpsc;

use crate::metrics::compute_rms_peak_i16;

/// Statistics tracked by [`AudioPipeline`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PipelineStats {
    pub frames_emitted: u64,
    pub frames_dropped: u64,
}

/// Bounded ring queue of [`AudioFrame`]s that drops the oldest frame on overflow.
///
/// Never blocks the audio capture thread.
#[derive(Debug)]
pub struct BoundedFrameQueue {
    capacity: usize,
    queue: VecDeque<AudioFrame>,
    dropped_frames: AtomicU64,
}

impl BoundedFrameQueue {
    /// Create a new bounded queue with at least capacity 1.
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            queue: VecDeque::with_capacity(cap),
            dropped_frames: AtomicU64::new(0),
        }
    }

    /// Push a frame into the queue, dropping the oldest frame if at capacity.
    ///
    /// Returns `true` if an old frame had to be dropped.
    pub fn push_drop_oldest(&mut self, frame: AudioFrame) -> bool {
        let mut dropped = false;
        if self.queue.len() >= self.capacity {
            self.queue.pop_front();
            self.dropped_frames.fetch_add(1, Ordering::Relaxed);
            dropped = true;
        }
        self.queue.push_back(frame);
        dropped
    }

    /// Pop the oldest frame from the queue.
    pub fn pop(&mut self) -> Option<AudioFrame> {
        self.queue.pop_front()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped_frames.load(Ordering::Relaxed)
    }
}

/// Chunks canonical 16 kHz mono `i16` PCM samples into fixed-duration [`AudioFrame`]s
/// (default 40 ms = 640 samples) and dispatches them without blocking.
#[derive(Debug)]
pub struct AudioPipeline {
    chunk_samples: usize,
    buffer: Vec<i16>,
    frames_emitted: u64,
    frames_dropped: u64,
}

impl AudioPipeline {
    /// Create a pipeline with `chunk_ms` frame duration (defaults to 40 ms if 0).
    pub fn new(chunk_ms: u32) -> Self {
        let ms = if chunk_ms == 0 { 40 } else { chunk_ms };
        let chunk_samples = ((GEMINI_INPUT_SAMPLE_RATE as usize) * (ms as usize) / 1000).max(160);
        Self {
            chunk_samples,
            buffer: Vec::with_capacity(chunk_samples * 2),
            frames_emitted: 0,
            frames_dropped: 0,
        }
    }

    pub fn chunk_samples(&self) -> usize {
        self.chunk_samples
    }

    pub fn stats(&self) -> PipelineStats {
        PipelineStats {
            frames_emitted: self.frames_emitted,
            frames_dropped: self.frames_dropped,
        }
    }

    /// Clear any partial buffered samples.
    pub fn reset(&mut self) {
        self.buffer.clear();
    }

    /// Push canonical 16 kHz mono `i16` samples and emit complete [`AudioFrame`]s
    /// into a [`BoundedFrameQueue`] (dropping oldest on overflow).
    pub fn push_to_queue(
        &mut self,
        samples: &[i16],
        timestamp_ms: u64,
        queue: &mut BoundedFrameQueue,
    ) -> usize {
        self.buffer.extend_from_slice(samples);
        let mut emitted = 0;
        while self.buffer.len() >= self.chunk_samples {
            let chunk: Vec<i16> = self.buffer.drain(..self.chunk_samples).collect();
            let (rms, peak) = compute_rms_peak_i16(&chunk);
            let frame = AudioFrame {
                pcm_i16: chunk,
                sample_rate: GEMINI_INPUT_SAMPLE_RATE,
                channels: GEMINI_INPUT_CHANNELS,
                rms,
                peak,
                timestamp_ms,
            };
            if queue.push_drop_oldest(frame) {
                self.frames_dropped += 1;
            }
            self.frames_emitted += 1;
            emitted += 1;
        }
        emitted
    }

    /// Push canonical 16 kHz mono `i16` samples and non-blockingly send complete [`AudioFrame`]s
    /// to `frame_tx` using `try_send`. Returns `false` if the receiver was closed.
    pub fn push_and_send(
        &mut self,
        samples: &[i16],
        timestamp_ms: u64,
        frame_tx: &mpsc::Sender<AudioFrame>,
    ) -> bool {
        self.buffer.extend_from_slice(samples);
        while self.buffer.len() >= self.chunk_samples {
            let chunk: Vec<i16> = self.buffer.drain(..self.chunk_samples).collect();
            let (rms, peak) = compute_rms_peak_i16(&chunk);
            let frame = AudioFrame {
                pcm_i16: chunk,
                sample_rate: GEMINI_INPUT_SAMPLE_RATE,
                channels: GEMINI_INPUT_CHANNELS,
                rms,
                peak,
                timestamp_ms,
            };
            match frame_tx.try_send(frame) {
                Ok(()) => {
                    self.frames_emitted += 1;
                }
                Err(mpsc::error::TrySendError::Full(_)) => {
                    self.frames_dropped += 1;
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_40ms_chunk_size() {
        let pipeline = AudioPipeline::new(40);
        assert_eq!(pipeline.chunk_samples(), 640);
    }

    #[test]
    fn test_bounded_queue_drops_oldest_and_tracks_count() {
        let mut pipeline = AudioPipeline::new(40);
        let mut queue = BoundedFrameQueue::new(2);

        // Push 4 frames worth of samples (4 * 640 = 2560) with distinct values
        for i in 0..4i16 {
            let samples = vec![(i + 1) * 100; 640];
            pipeline.push_to_queue(&samples, (i as u64) * 40, &mut queue);
        }

        assert_eq!(queue.len(), 2);
        assert_eq!(queue.dropped_count(), 2);
        assert_eq!(pipeline.stats().frames_emitted, 4);
        assert_eq!(pipeline.stats().frames_dropped, 2);

        // Oldest frames (100, 200) were dropped; 300 and 400 remain
        let f1 = queue.pop().unwrap();
        let f2 = queue.pop().unwrap();
        assert_eq!(f1.pcm_i16[0], 300);
        assert_eq!(f2.pcm_i16[0], 400);
    }

    #[test]
    fn test_mpsc_nonblocking_backpressure() {
        let mut pipeline = AudioPipeline::new(40);
        let (tx, mut rx) = mpsc::channel(2);

        let samples = vec![1000i16; 640 * 5];
        assert!(pipeline.push_and_send(&samples, 0, &tx));
        assert_eq!(pipeline.stats().frames_emitted, 2);
        assert_eq!(pipeline.stats().frames_dropped, 3);

        // Drain channel and verify we never blocked
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
    }
}
