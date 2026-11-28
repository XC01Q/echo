use serde::{Deserialize, Serialize};

/// Verified Gemini model catalog entry (2026-11-25).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub display_name: String,
    pub supports_live_api: bool,
    pub supports_native_audio: bool,
    pub supports_text_endpoint: bool,
    pub supports_vision: bool,
    pub supports_thinking: bool,
    pub free_tier_available: bool,
    pub deprecated: bool,
    pub notes: String,
}

/// Default verified Free Tier Live API model.
pub const DEFAULT_LIVE_MODEL: &str = "gemini-3.8-live";
/// Default verified Free Tier companion text/multimodal REST model.
pub const DEFAULT_TEXT_MODEL: &str = "gemini-3.8-flash";

/// Official Live API v1beta WebSocket endpoint.
pub const GEMINI_LIVE_WS_URL: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

/// Official Gemini REST API base URL.
pub const GEMINI_REST_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// Curated verified catalog matching `docs/API_RESEARCH.md` (verified 2026-11-25).
pub fn verified_model_catalog() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gemini-3.8-live".to_string(),
            display_name: "Gemini 3.8 Live".to_string(),
            supports_live_api: true,
            supports_native_audio: true,
            supports_text_endpoint: false,
            supports_vision: true,
            supports_thinking: false,
            free_tier_available: true,
            deprecated: false,
            notes: "Flagship low-latency Live API model (AUDIO modality + server outputAudioTranscription).".to_string(),
        },
        ModelInfo {
            id: "gemini-3.8-live-extended-thinking".to_string(),
            display_name: "Gemini 3.8 Live (Extended Thinking)".to_string(),
            supports_live_api: true,
            supports_native_audio: true,
            supports_text_endpoint: false,
            supports_vision: true,
            supports_thinking: true,
            free_tier_available: true,
            deprecated: false,
            notes: "Background reasoning Live API variant; higher latency, deeper analysis.".to_string(),
        },
        ModelInfo {
            id: "gemini-3.8-flash".to_string(),
            display_name: "Gemini 3.8 Flash".to_string(),
            supports_live_api: false,
            supports_native_audio: false,
            supports_text_endpoint: true,
            supports_vision: true,
            supports_thinking: true,
            free_tier_available: true,
            deprecated: false,
            notes: "Fast companion REST model for Text Assistant and silent screen analysis.".to_string(),
        },
        ModelInfo {
            id: "gemini-3.5-flash-lite".to_string(),
            display_name: "Gemini 3.5 Flash Lite".to_string(),
            supports_live_api: false,
            supports_native_audio: false,
            supports_text_endpoint: true,
            supports_vision: true,
            supports_thinking: false,
            free_tier_available: true,
            deprecated: false,
            notes: "Lightweight REST text/multimodal model with generous Free Tier limits.".to_string(),
        },
        ModelInfo {
            id: "gemini-2.5-flash".to_string(),
            display_name: "Gemini 2.5 Flash".to_string(),
            supports_live_api: false,
            supports_native_audio: false,
            supports_text_endpoint: true,
            supports_vision: true,
            supports_thinking: true,
            free_tier_available: true,
            deprecated: false,
            notes: "Stable previous-generation REST multimodal model.".to_string(),
        },
        ModelInfo {
            id: "gemini-2.5-flash-native-audio-preview-12-2025".to_string(),
            display_name: "Gemini 2.5 Flash Native Audio (Legacy)".to_string(),
            supports_live_api: true,
            supports_native_audio: true,
            supports_text_endpoint: false,
            supports_vision: true,
            supports_thinking: false,
            free_tier_available: false,
            deprecated: true,
            notes: "Paid Tier only; blocked in Free Only mode. Scheduled shutdown 2027-03-31.".to_string(),
        },
    ]
}
