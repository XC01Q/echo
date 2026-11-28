//! Linux PipeWire / PulseAudio capture backend implementing [`echo_core::AudioCaptureBackend`].
//!
//! ## Architecture Choice
//! Rather than linking `libpulse-binding` / `libpulse-sys` (which requires system C headers
//! and can break headless CI or cross-platform builds), `audio-linux` integrates with PipeWire
//! and PulseAudio via `pw-record` / `parec` for raw 16 kHz mono s16le PCM streaming and
//! `pactl` / `wpctl` for device and per-app stream discovery. This guarantees zero C-bindgen
//! build failures while supporting monitor sources (`@DEFAULT_MONITOR@`), microphones,
//! combined mode, and PipeWire per-application stream capture.

pub mod parser;

use async_trait::async_trait;
use echo_core::{
    AudioCaptureBackend, AudioCaptureConfig, AudioDeviceInfo, AudioFrame, AudioProcessInfo,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(target_os = "linux")]
mod imp;

/// Linux PipeWire / PulseAudio implementation of [`AudioCaptureBackend`].
#[derive(Debug, Default, Clone)]
pub struct LinuxAudioBackend;

impl LinuxAudioBackend {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AudioCaptureBackend for LinuxAudioBackend {
    async fn list_devices(&self) -> echo_core::Result<Vec<AudioDeviceInfo>> {
        #[cfg(target_os = "linux")]
        {
            imp::list_devices_async().await
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Vec::new())
        }
    }

    async fn list_processes(&self) -> echo_core::Result<Vec<AudioProcessInfo>> {
        #[cfg(target_os = "linux")]
        {
            imp::list_processes_async().await
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Vec::new())
        }
    }

    async fn start_capture(
        &self,
        config: AudioCaptureConfig,
        frame_tx: mpsc::Sender<AudioFrame>,
        cancel: CancellationToken,
    ) -> echo_core::Result<()> {
        #[cfg(target_os = "linux")]
        {
            imp::start_capture_async(config, frame_tx, cancel).await
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (config, frame_tx, cancel);
            Err(echo_core::EchoError::Configuration {
                message: "LinuxAudioBackend is only supported on Linux".to_string(),
            })
        }
    }
}
