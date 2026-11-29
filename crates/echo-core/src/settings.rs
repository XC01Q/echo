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
    }
}
