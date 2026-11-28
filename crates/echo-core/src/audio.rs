use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Canonical Gemini Live API input audio sample rate (16 kHz).
pub const GEMINI_INPUT_SAMPLE_RATE: u32 = 16_000;
/// Canonical Gemini Live API input channel count (mono).
pub const GEMINI_INPUT_CHANNELS: u16 = 1;
/// Canonical Gemini Live API input MIME type.
pub const GEMINI_INPUT_MIME_TYPE: &str = "audio/pcm;rate=16000";
/// Canonical Gemini Live API output audio sample rate (24 kHz).
pub const GEMINI_OUTPUT_SAMPLE_RATE: u32 = 24_000;

/// Supported audio capture modes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioMode {
    /// Passive loopback of system playback output only.
    #[default]
    SystemAudio,
    /// Microphone capture only.
    Microphone,
    /// Mixed system playback loopback + microphone capture.
    Combined,
    /// Capture audio from a specific application process tree (where OS supports it).
    ApplicationProcess { pid: u32, name: String },
}

/// Kind of physical or virtual audio endpoint.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioDeviceKind {
    RenderLoopback,
    Microphone,
    MonitorSource,
}

/// Metadata describing an available audio device.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: AudioDeviceKind,
    pub is_default: bool,
    pub is_bluetooth_hfp: bool,
    pub is_usb_interface: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Active capture configuration passed to audio backends.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioCaptureConfig {
    pub mode: AudioMode,
    pub system_device_id: Option<String>,
    pub mic_device_id: Option<String>,
    pub chunk_ms: u32,
}

impl Default for AudioCaptureConfig {
    fn default() -> Self {
        Self {
            mode: AudioMode::SystemAudio,
            system_device_id: None,
            mic_device_id: None,
            chunk_ms: 40,
        }
    }
}

/// Canonical 16 kHz mono 16-bit signed little-endian PCM frame ready for streaming.
#[derive(Debug, Clone)]
pub struct AudioFrame {
    pub pcm_i16: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u16,
    pub rms: f32,
    pub peak: f32,
    pub timestamp_ms: u64,
}

impl AudioFrame {
    /// Convert PCM16 samples to little-endian bytes for base64 encoding.
    pub fn to_le_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.pcm_i16.len() * 2);
        for sample in &self.pcm_i16 {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }
}

/// Information about a capturable application audio source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioProcessInfo {
    pub pid: u32,
    pub name: String,
}

/// Abstract audio capture backend implemented per OS (`audio-windows`, `audio-linux`).
#[async_trait]
pub trait AudioCaptureBackend: Send + Sync {
    /// Enumerate available render/loopback and microphone devices.
    async fn list_devices(&self) -> crate::Result<Vec<AudioDeviceInfo>>;

    /// List processes or audio nodes eligible for isolated capture where supported.
    async fn list_processes(&self) -> crate::Result<Vec<AudioProcessInfo>>;

    /// Start non-blocking passive audio capture streaming canonical frames to `frame_tx`.
    async fn start_capture(
        &self,
        config: AudioCaptureConfig,
        frame_tx: mpsc::Sender<AudioFrame>,
        cancel: CancellationToken,
    ) -> crate::Result<()>;
}
