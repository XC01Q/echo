use crate::error::EchoErrorPayload;
use crate::quota::UsageSnapshot;
use crate::session::SessionState;
use serde::{Deserialize, Serialize};

/// Events streamed from Rust backend to React UI via `tauri::ipc::Channel`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveEvent {
    StateChanged {
        state: SessionState,
        detail: Option<String>,
    },
    /// Throttled (~25 Hz) audio signal meter update.
    AudioLevel { rms: f32, peak: f32, active: bool },
    /// Transcribed incoming speech from system audio or microphone.
    InputTranscript {
        text: String,
        is_final: bool,
        timestamp_ms: i64,
    },
    /// Detected meaningful question extracted or signaled during conversation.
    QuestionDetected { turn_id: String, question: String },
    /// Streaming answer delta from Gemini Live outputTranscription or streamGenerateContent.
    OutputTranscriptDelta { turn_id: String, delta: String },
    /// Completion of an assistant turn.
    OutputTurnComplete { turn_id: String, full_text: String },
    /// Model turn interrupted by incoming user speech or user stop action.
    Interrupted { turn_id: Option<String> },
    /// Updated session/local usage snapshot.
    UsageUpdate { snapshot: UsageSnapshot },
    /// Latency measurement update for diagnostics.
    LatencyUpdate {
        capture_ms: f32,
        ws_rtt_ms: Option<f32>,
        first_token_ms: Option<f32>,
    },
    /// Non-fatal operational warning (e.g., Bluetooth HFP switch, session resuming).
    Warning { code: String, message: String },
    /// Classified error event.
    Error { error: EchoErrorPayload },
}
