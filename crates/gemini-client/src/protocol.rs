use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use echo_core::{EchoError, GEMINI_INPUT_MIME_TYPE, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Shut-down Live models that must NEVER be used.
pub const SHUTDOWN_LIVE_MODELS: &[&str] = &[
    "gemini-2.0-flash-live-001",
    "gemini-live-2.5-flash-preview",
    "gemini-3.1-flash-live-preview",
];

/// Empty JSON object `{}` used for enabling Live API feature flags.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmptyObject {}

/// Top-level Client -> Server Live API message (`BidiGenerateContentClientMessage`).
/// Every serialized frame has exactly ONE top-level field.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ClientMessage {
    Setup(BidiGenerateContentSetup),
    RealtimeInput(BidiGenerateContentRealtimeInput),
    ClientContent(BidiGenerateContentClientContent),
    ToolResponse(BidiGenerateContentToolResponse),
}

impl ClientMessage {
    /// Build a compliant `setup` frame for `gemini-3.8-live` (or `gemini-3.8-live-extended-thinking`).
    /// Enforces `responseModalities: ["AUDIO"]`, enables `inputAudioTranscription` &
    /// `outputAudioTranscription`, `sessionResumption`, and `contextWindowCompression`.
    pub fn setup_for_model(
        model_id: &str,
        system_instruction_text: Option<String>,
        resumption_handle: Option<String>,
        thinking_budget: Option<u32>,
    ) -> Result<Self> {
        let bare_id = model_id.strip_prefix("models/").unwrap_or(model_id);
        if SHUTDOWN_LIVE_MODELS.contains(&bare_id) {
            return Err(EchoError::Configuration {
                message: format!(
                    "Model '{bare_id}' has been shut down and cannot be used. Use 'gemini-3.8-live'."
                ),
            });
        }

        let full_model = if model_id.starts_with("models/") {
            model_id.to_string()
        } else {
            format!("models/{model_id}")
        };

        let thinking_config = thinking_budget.map(|budget| ThinkingConfig {
            thinking_budget: budget,
        });

        let setup = BidiGenerateContentSetup {
            model: full_model,
            generation_config: LiveGenerationConfig {
                response_modalities: vec!["AUDIO".to_string()],
                thinking_config,
            },
            system_instruction: system_instruction_text.map(|text| Content {
                role: None,
                parts: vec![Part::text(text)],
            }),
            input_audio_transcription: Some(EmptyObject {}),
            output_audio_transcription: Some(EmptyObject {}),
            session_resumption: Some(SessionResumptionConfig {
                handle: resumption_handle,
            }),
            context_window_compression: Some(ContextWindowCompressionConfig {
                trigger_tokens: 25_000,
                sliding_window: SlidingWindowConfig {
                    target_tokens: 12_500,
                },
            }),
            realtime_input_config: Some(RealtimeInputConfig {
                automatic_activity_detection: AutomaticActivityDetection {
                    disabled: Some(false),
                    start_of_speech_sensitivity: Some("START_SENSITIVITY_LOW".to_string()),
                    end_of_speech_sensitivity: Some("END_SENSITIVITY_LOW".to_string()),
                    prefix_padding_ms: Some(300),
                    silence_duration_ms: Some(1000),
                },
            }),
            tools: None,
        };

        Ok(Self::Setup(setup))
    }

    /// Build a `realtimeInput` audio frame (16 kHz mono 16-bit LE PCM).
    pub fn audio_pcm16(pcm_le_bytes: &[u8]) -> Self {
        Self::RealtimeInput(BidiGenerateContentRealtimeInput {
            audio: Some(MediaBlob {
                mime_type: GEMINI_INPUT_MIME_TYPE.to_string(),
                data: BASE64.encode(pcm_le_bytes),
            }),
            video: None,
            text: None,
            activity_start: None,
            activity_end: None,
        })
    }

    /// Build a `realtimeInput` video/screen frame (`image/jpeg`).
    pub fn video_jpeg(jpeg_bytes: &[u8]) -> Self {
        Self::RealtimeInput(BidiGenerateContentRealtimeInput {
            audio: None,
            video: Some(MediaBlob {
                mime_type: "image/jpeg".to_string(),
                data: BASE64.encode(jpeg_bytes),
            }),
            text: None,
            activity_start: None,
            activity_end: None,
        })
    }

    /// Build a `clientContent` turn for "Answer Now" or manual user text prompt.
    pub fn answer_now(prompt: impl Into<String>) -> Self {
        Self::ClientContent(BidiGenerateContentClientContent {
            turns: vec![Content {
                role: Some("user".to_string()),
                parts: vec![Part::text(prompt)],
            }],
            turn_complete: true,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BidiGenerateContentSetup {
    pub model: String,
    pub generation_config: LiveGenerationConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_instruction: Option<Content>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_audio_transcription: Option<EmptyObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_audio_transcription: Option<EmptyObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_resumption: Option<SessionResumptionConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window_compression: Option<ContextWindowCompressionConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realtime_input_config: Option<RealtimeInputConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Value>>,
}

/// Live generation config.
/// Intentionally omits `enableAffectiveDialog`, `languageCode`, `responseSchema`,
/// `responseMimeType`, and `proactiveAudio` which cause WS 1007 errors on `gemini-3.8-live`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveGenerationConfig {
    pub response_modalities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_config: Option<ThinkingConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingConfig {
    pub thinking_budget: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionResumptionConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContextWindowCompressionConfig {
    pub trigger_tokens: u32,
    pub sliding_window: SlidingWindowConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SlidingWindowConfig {
    pub target_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RealtimeInputConfig {
    pub automatic_activity_detection: AutomaticActivityDetection,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticActivityDetection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_of_speech_sensitivity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_of_speech_sensitivity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix_padding_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silence_duration_ms: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BidiGenerateContentRealtimeInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<MediaBlob>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<MediaBlob>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity_start: Option<EmptyObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity_end: Option<EmptyObject>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaBlob {
    pub mime_type: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BidiGenerateContentClientContent {
    pub turns: Vec<Content>,
    pub turn_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_data: Option<MediaBlob>,
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            inline_data: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BidiGenerateContentToolResponse {
    pub function_responses: Vec<FunctionResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FunctionResponse {
    pub id: String,
    pub name: String,
    pub response: Value,
}

/// Top-level Server -> Client Live API message (`BidiGenerateContentServerMessage`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerMessage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_complete: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_content: Option<ServerContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<ToolCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_cancellation: Option<ToolCallCancellation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go_away: Option<GoAway>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_resumption_update: Option<SessionResumptionUpdate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_metadata: Option<UsageMetadata>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_turn: Option<Content>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_transcription: Option<Transcription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_transcription: Option<Transcription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interrupted: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Transcription {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    #[serde(default)]
    pub function_calls: Vec<FunctionCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FunctionCall {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallCancellation {
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GoAway {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_left: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionResumptionUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumable: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UsageMetadata {
    #[serde(default)]
    pub prompt_token_count: u64,
    #[serde(default)]
    pub response_token_count: u64,
    #[serde(default)]
    pub total_token_count: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use echo_core::DEFAULT_LIVE_MODEL;

    #[test]
    fn setup_payload_obeys_gemini_3_8_live_rules() {
        let msg = ClientMessage::setup_for_model(
            DEFAULT_LIVE_MODEL,
            Some("System instructions".to_string()),
            None,
            None,
        )
        .expect("setup should succeed");

        let json = serde_json::to_string(&msg).expect("serialize");
        let parsed: Value = serde_json::from_str(&json).expect("parse");

        // Exactly one top-level key: "setup"
        let obj = parsed.as_object().expect("top-level object");
        assert_eq!(obj.len(), 1);
        assert!(obj.contains_key("setup"));

        let setup = &obj["setup"];
        assert_eq!(setup["model"], "models/gemini-3.8-live");
        assert_eq!(
            setup["generationConfig"]["responseModalities"],
            serde_json::json!(["AUDIO"])
        );
        assert!(setup.get("inputAudioTranscription").is_some());
        assert!(setup.get("outputAudioTranscription").is_some());
        assert!(setup.get("sessionResumption").is_some());
        assert_eq!(setup["contextWindowCompression"]["triggerTokens"], 25000);
        assert_eq!(
            setup["contextWindowCompression"]["slidingWindow"]["targetTokens"],
            12500
        );

        // Forbidden fields that cause WS 1007 on gemini-3.8-live
        assert!(!json.contains("\"TEXT\""));
        assert!(!json.contains("mediaChunks"));
        assert!(!json.contains("languageCode"));
        assert!(!json.contains("enableAffectiveDialog"));
        assert!(!json.contains("proactiveAudio"));
        assert!(!json.contains("responseSchema"));
    }

    #[test]
    fn rejects_shutdown_models() {
        for dead in SHUTDOWN_LIVE_MODELS {
            let err = ClientMessage::setup_for_model(dead, None, None, None).unwrap_err();
            assert!(matches!(err, EchoError::Configuration { .. }));
        }
    }

    #[test]
    fn realtime_input_uses_audio_and_video_not_mediachunks() {
        let audio = ClientMessage::audio_pcm16(&[0x01, 0x02, 0x03, 0x04]);
        let audio_json = serde_json::to_string(&audio).unwrap();
        assert!(audio_json.contains("\"realtimeInput\""));
        assert!(audio_json.contains("\"audio/pcm;rate=16000\""));
        assert!(!audio_json.contains("mediaChunks"));

        let video = ClientMessage::video_jpeg(&[0xFF, 0xD8, 0xFF]);
        let video_json = serde_json::to_string(&video).unwrap();
        assert!(video_json.contains("\"video\""));
        assert!(video_json.contains("\"image/jpeg\""));
        assert!(!video_json.contains("mediaChunks"));
    }

    #[test]
    fn deserializes_server_messages() {
        let setup_complete: ServerMessage =
            serde_json::from_str(r#"{"setupComplete":{}}"#).unwrap();
        assert!(setup_complete.setup_complete.is_some());

        let transcript: ServerMessage = serde_json::from_str(
            r#"{
                "serverContent": {
                    "inputTranscription": { "text": "Hello?" },
                    "outputTranscription": { "text": "Hi there!" },
                    "turnComplete": true
                },
                "usageMetadata": {
                    "promptTokenCount": 100,
                    "responseTokenCount": 50,
                    "totalTokenCount": 150
                }
            }"#,
        )
        .unwrap();
        let sc = transcript.server_content.unwrap();
        assert_eq!(
            sc.input_transcription.unwrap().text.as_deref(),
            Some("Hello?")
        );
        assert_eq!(
            sc.output_transcription.unwrap().text.as_deref(),
            Some("Hi there!")
        );
        assert_eq!(sc.turn_complete, Some(true));
        assert_eq!(transcript.usage_metadata.unwrap().total_token_count, 150);

        let go_away: ServerMessage = serde_json::from_str(
            r#"{
                "goAway": { "timeLeft": "55s" },
                "sessionResumptionUpdate": { "newHandle": "abc123", "resumable": true }
            }"#,
        )
        .unwrap();
        assert_eq!(go_away.go_away.unwrap().time_left.as_deref(), Some("55s"));
        let sru = go_away.session_resumption_update.unwrap();
        assert_eq!(sru.new_handle.as_deref(), Some("abc123"));
        assert_eq!(sru.resumable, Some(true));
    }
}
