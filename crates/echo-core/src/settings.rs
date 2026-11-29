use crate::audio::AudioMode;
use crate::models::{DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL};
use crate::provider::{DEFAULT_GEMINI_PROVIDER_ID, ProcessingMode};
use crate::quota::{BillingTier, UsageLimits};
use crate::session::{AnswerProfile, AppMode, LanguagePreference};
use serde::{Deserialize, Serialize};

pub const DEFAULT_STT_ENGINE: &str = "gemini_live";

fn default_active_llm_provider_id() -> Option<String> {
    Some(DEFAULT_GEMINI_PROVIDER_ID.to_string())
}

fn default_active_stt_engine() -> String {
    DEFAULT_STT_ENGINE.to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    En,
    Uk,
    Ru,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutSettings {
    pub toggle_listening: String,
    pub pause_resume: String,
    pub answer_now: String,
    pub toggle_overlay: String,
    pub capture_screenshot: String,
    pub clear_context: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_listening: "CommandOrControl+Shift+L".to_string(),
            pause_resume: "CommandOrControl+Shift+P".to_string(),
            answer_now: "CommandOrControl+Shift+Enter".to_string(),
            toggle_overlay: "CommandOrControl+Shift+O".to_string(),
            capture_screenshot: "CommandOrControl+Shift+S".to_string(),
            clear_context: "CommandOrControl+Shift+X".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySettings {
    pub always_on_top: bool,
    pub opacity: f32,
    pub font_size_px: u16,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub collapsed: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            always_on_top: true,
            opacity: 0.94,
            font_size_px: 14,
            x: None,
            y: None,
            width: 420,
            height: 300,
            collapsed: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenCaptureSettings {
    /// Disabled by default per privacy and quota safety rules.
    pub enabled: bool,
    pub interval_secs: u64,
    pub jpeg_quality: u8,
    pub max_dimension_px: u32,
    pub change_threshold: f32,
}

impl Default for ScreenCaptureSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 5,
            jpeg_quality: 75,
            max_dimension_px: 1280,
            change_threshold: 0.04,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacySettings {
    /// Never save raw audio to disk by default.
    pub save_raw_audio: bool,
    pub save_transcripts: bool,
    pub acknowledged_cloud_processing: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            save_raw_audio: false,
            save_transcripts: true,
            acknowledged_cloud_processing: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VadSettings {
    pub sensitivity: f32,
    pub speech_threshold: f32,
    pub silence_duration_ms: u32,
    pub pre_roll_ms: u32,
    pub post_roll_ms: u32,
    pub max_utterance_ms: u32,
}

impl Default for VadSettings {
    fn default() -> Self {
        Self {
            sensitivity: 0.6,
            speech_threshold: 0.015,
            silence_duration_ms: 700,
            pre_roll_ms: 300,
            post_roll_ms: 250,
            max_utterance_ms: 15000,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalSttBackendKind {
    #[default]
    WhisperServer,
    WhisperCli,
    WhisperInProcess,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LocalSttSettings {
    pub backend: LocalSttBackendKind,
    pub model_id: String,
    pub language: String,
    pub threads: u8,
    pub use_gpu: bool,
    pub server_url: Option<String>,
    pub cli_path: Option<String>,
    pub models_dir: Option<String>,
    pub hybrid_send_images: bool,
    pub question_debounce_ms: u32,
    pub context_window_turns: usize,
}

impl Default for LocalSttSettings {
    fn default() -> Self {
        Self {
            backend: LocalSttBackendKind::WhisperServer,
            model_id: "ggml-large-v3-turbo-q5_0".to_string(),
            language: "auto".to_string(),
            threads: 4,
            use_gpu: false,
            server_url: Some("http://127.0.0.1:8178".to_string()),
            cli_path: None,
            models_dir: None,
            hybrid_send_images: false,
            question_debounce_ms: 900,
            context_window_turns: 12,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerformancePreset {
    Eco,
    #[default]
    Balanced,
    Performance,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct OfflineAiSettings {
    pub strict_offline: bool,
    pub performance_preset: PerformancePreset,
    pub models_dir: Option<String>,
    pub active_llm_model_id: Option<String>,
    pub gpu_layers: Option<u32>,
    pub context_length: Option<u32>,
    pub allow_lan_local_endpoints: bool,
}

impl Default for OfflineAiSettings {
    fn default() -> Self {
        Self {
            strict_offline: true,
            performance_preset: PerformancePreset::Balanced,
            models_dir: None,
            active_llm_model_id: None,
            gpu_layers: None,
            context_length: None,
            allow_lan_local_endpoints: false,
        }
    }
}

/// Complete persisted non-secret settings (never stores API key).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub onboarding_completed: bool,
    pub billing_tier: BillingTier,
    pub live_model: String,
    pub text_model: String,
    pub app_mode: AppMode,
    pub answer_profile: AnswerProfile,
    pub response_language: LanguagePreference,
    pub ui_language: UiLanguage,
    pub theme: ThemeMode,
    pub reduced_power_mode: bool,
    pub custom_instructions: Option<String>,
    pub domain_topic: Option<String>,
    pub active_workspace_id: Option<String>,
    pub audio_mode: AudioMode,
    pub system_device_id: Option<String>,
    pub mic_device_id: Option<String>,
    pub overlay: OverlaySettings,
    pub shortcuts: ShortcutSettings,
    pub screen_capture: ScreenCaptureSettings,
    pub privacy: PrivacySettings,
    pub usage_limits: UsageLimits,
    /// Mute Gemini 24kHz audio output by default per spec.
    pub mute_model_audio_output: bool,
    /// High-level processing topology (`cloud`, `hybrid`, `offline`).
    #[serde(default)]
    pub processing_mode: ProcessingMode,
    /// Active LLM provider ID (defaults to built-in `"default-gemini"`).
    #[serde(default = "default_active_llm_provider_id")]
    pub active_llm_provider_id: Option<String>,
    /// Optional dedicated vision provider ID (falls back to active LLM provider when `None`).
    #[serde(default)]
    pub active_vision_provider_id: Option<String>,
    /// Active speech-to-text engine identifier (defaults to `"gemini_live"`).
    #[serde(default = "default_active_stt_engine")]
    pub active_stt_engine: String,
    /// Voice activity detection settings for local STT segmentation.
    #[serde(default)]
    pub vad: VadSettings,
    /// Local speech-to-text and hybrid intelligence settings.
    #[serde(default)]
    pub local_stt: LocalSttSettings,
    /// Fully offline AI hardware preset, local GGUF model, and strict loopback settings.
    #[serde(default)]
    pub offline_settings: OfflineAiSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            billing_tier: BillingTier::FreeOnly,
            live_model: DEFAULT_LIVE_MODEL.to_string(),
            text_model: DEFAULT_TEXT_MODEL.to_string(),
            app_mode: AppMode::AutoAnswer,
            answer_profile: AnswerProfile::Short,
            response_language: LanguagePreference::Auto,
            ui_language: UiLanguage::En,
            theme: ThemeMode::Dark,
            reduced_power_mode: false,
            custom_instructions: None,
            domain_topic: None,
            active_workspace_id: None,
            audio_mode: AudioMode::SystemAudio,
            system_device_id: None,
            mic_device_id: None,
            overlay: OverlaySettings::default(),
            shortcuts: ShortcutSettings::default(),
            screen_capture: ScreenCaptureSettings::default(),
            privacy: PrivacySettings::default(),
            usage_limits: UsageLimits::default(),
            mute_model_audio_output: true,
            processing_mode: ProcessingMode::Cloud,
            active_llm_provider_id: default_active_llm_provider_id(),
            active_vision_provider_id: None,
            active_stt_engine: default_active_stt_engine(),
            vad: VadSettings::default(),
            local_stt: LocalSttSettings::default(),
            offline_settings: OfflineAiSettings::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_verbatim_v011_app_settings_json_with_defaults() {
        // Verbatim v0.1.1 AppSettings fixture without the 4 v0.2.0 provider fields.
        let v011_json = r#"{
            "onboarding_completed": true,
            "billing_tier": "free_only",
            "live_model": "gemini-3.8-live",
            "text_model": "gemini-3.8-flash",
            "app_mode": "auto_answer",
            "answer_profile": "short",
            "response_language": { "kind": "auto" },
            "ui_language": "en",
            "theme": "dark",
            "reduced_power_mode": false,
            "custom_instructions": null,
            "domain_topic": "Rust",
            "active_workspace_id": "ws-1",
            "audio_mode": { "kind": "system_audio" },
            "system_device_id": "dev-sys",
            "mic_device_id": null,
            "overlay": {
                "always_on_top": true,
                "opacity": 0.94,
                "font_size_px": 14,
                "x": 100,
                "y": 120,
                "width": 420,
                "height": 300,
                "collapsed": false
            },
            "shortcuts": {
                "toggle_listening": "CommandOrControl+Shift+L",
                "pause_resume": "CommandOrControl+Shift+P",
                "answer_now": "CommandOrControl+Shift+Enter",
                "toggle_overlay": "CommandOrControl+Shift+O",
                "capture_screenshot": "CommandOrControl+Shift+S",
                "clear_context": "CommandOrControl+Shift+X"
            },
            "screen_capture": {
                "enabled": false,
                "interval_secs": 5,
                "jpeg_quality": 75,
                "max_dimension_px": 1280,
                "change_threshold": 0.04
            },
            "privacy": {
                "save_raw_audio": false,
                "save_transcripts": true,
                "acknowledged_cloud_processing": true
            },
            "usage_limits": {
                "max_session_minutes": 60,
                "max_daily_requests": 500,
                "max_estimated_usd": 1.0,
                "stop_on_limit": true
            },
            "mute_model_audio_output": true
        }"#;

        let parsed: AppSettings = serde_json::from_str(v011_json)
            .expect("v0.1.1 AppSettings JSON must deserialize cleanly");
        assert!(parsed.onboarding_completed);
        assert_eq!(parsed.billing_tier, BillingTier::FreeOnly);
        assert_eq!(parsed.live_model, "gemini-3.8-live");
        assert_eq!(parsed.text_model, "gemini-3.8-flash");
        assert_eq!(parsed.domain_topic.as_deref(), Some("Rust"));
        assert_eq!(parsed.active_workspace_id.as_deref(), Some("ws-1"));
        // Verify new v0.2.0 fields get exact documented defaults:
        assert_eq!(parsed.processing_mode, ProcessingMode::Cloud);
        assert_eq!(
            parsed.active_llm_provider_id.as_deref(),
            Some("default-gemini")
        );
        assert_eq!(parsed.active_vision_provider_id, None);
        assert_eq!(parsed.active_stt_engine, "gemini_live");
        assert_eq!(parsed.vad, VadSettings::default());
        assert_eq!(parsed.local_stt, LocalSttSettings::default());
    }

    #[test]
    fn deserializes_v020_app_settings_json_with_vad_and_local_stt_defaults() {
        let v020_json = r#"{
            "onboarding_completed": true,
            "billing_tier": "free_only",
            "live_model": "gemini-3.8-live",
            "text_model": "gemini-3.8-flash",
            "app_mode": "auto_answer",
            "answer_profile": "short",
            "response_language": { "kind": "auto" },
            "ui_language": "en",
            "theme": "dark",
            "reduced_power_mode": false,
            "custom_instructions": null,
            "domain_topic": "Rust",
            "active_workspace_id": "ws-1",
            "audio_mode": { "kind": "system_audio" },
            "system_device_id": "dev-sys",
            "mic_device_id": null,
            "overlay": {
                "always_on_top": true,
                "opacity": 0.94,
                "font_size_px": 14,
                "x": 100,
                "y": 120,
                "width": 420,
                "height": 300,
                "collapsed": false
            },
            "shortcuts": {
                "toggle_listening": "CommandOrControl+Shift+L",
                "pause_resume": "CommandOrControl+Shift+P",
                "answer_now": "CommandOrControl+Shift+Enter",
                "toggle_overlay": "CommandOrControl+Shift+O",
                "capture_screenshot": "CommandOrControl+Shift+S",
                "clear_context": "CommandOrControl+Shift+X"
            },
            "screen_capture": {
                "enabled": false,
                "interval_secs": 5,
                "jpeg_quality": 75,
                "max_dimension_px": 1280,
                "change_threshold": 0.04
            },
            "privacy": {
                "save_raw_audio": false,
                "save_transcripts": true,
                "acknowledged_cloud_processing": true
            },
            "usage_limits": {
                "max_session_minutes": 60,
                "max_daily_requests": 500,
                "max_estimated_usd": 1.0,
                "stop_on_limit": true
            },
            "mute_model_audio_output": true,
            "processing_mode": "hybrid",
            "active_llm_provider_id": "default-gemini",
            "active_vision_provider_id": null,
            "active_stt_engine": "whisper_local"
        }"#;

        let parsed: AppSettings = serde_json::from_str(v020_json)
            .expect("v0.2.0 AppSettings JSON must deserialize cleanly");
        assert_eq!(parsed.processing_mode, ProcessingMode::Hybrid);
        assert_eq!(parsed.active_stt_engine, "whisper_local");
        assert_eq!(parsed.vad, VadSettings::default());
        assert!((parsed.vad.sensitivity - 0.6).abs() < f32::EPSILON);
        assert!((parsed.vad.speech_threshold - 0.015).abs() < f32::EPSILON);
        assert_eq!(parsed.vad.silence_duration_ms, 700);
        assert_eq!(parsed.vad.pre_roll_ms, 300);
        assert_eq!(parsed.vad.post_roll_ms, 250);
        assert_eq!(parsed.vad.max_utterance_ms, 15000);

        assert_eq!(parsed.local_stt, LocalSttSettings::default());
        assert_eq!(parsed.local_stt.backend, LocalSttBackendKind::WhisperServer);
        assert_eq!(parsed.local_stt.model_id, "ggml-large-v3-turbo-q5_0");
        assert_eq!(parsed.local_stt.language, "auto");
        assert_eq!(parsed.local_stt.threads, 4);
        assert!(!parsed.local_stt.use_gpu);
        assert_eq!(
            parsed.local_stt.server_url.as_deref(),
            Some("http://127.0.0.1:8178")
        );
        assert_eq!(parsed.local_stt.cli_path, None);
        assert_eq!(parsed.local_stt.models_dir, None);
        assert!(!parsed.local_stt.hybrid_send_images);
        assert_eq!(parsed.local_stt.question_debounce_ms, 900);
        assert_eq!(parsed.local_stt.context_window_turns, 12);

        assert_eq!(parsed.offline_settings, OfflineAiSettings::default());
        assert!(parsed.offline_settings.strict_offline);
        assert_eq!(
            parsed.offline_settings.performance_preset,
            PerformancePreset::Balanced
        );
        assert_eq!(parsed.offline_settings.models_dir, None);
        assert_eq!(parsed.offline_settings.active_llm_model_id, None);
        assert_eq!(parsed.offline_settings.gpu_layers, None);
        assert_eq!(parsed.offline_settings.context_length, None);
        assert!(!parsed.offline_settings.allow_lan_local_endpoints);
    }
}
