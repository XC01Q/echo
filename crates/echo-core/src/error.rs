use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, EchoError>;

/// High-level error classification for UI recovery flows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Authentication,
    QuotaExhausted,
    RateLimited,
    BillingBlocked,
    Network,
    WebSocket,
    AudioDevice,
    ScreenCapture,
    Storage,
    Configuration,
    Protocol,
    Internal,
}

/// User-facing serialized error payload (never contains secrets).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EchoErrorPayload {
    pub category: ErrorCategory,
    pub code: String,
    pub message: String,
    pub recovery_hint: Option<String>,
    pub recoverable: bool,
}

/// Unified typed error across all Echo crates.
#[derive(Debug, Error)]
pub enum EchoError {
    #[error("Authentication failed: {message}")]
    Authentication { message: String },

    #[error("Quota exceeded: {message}")]
    QuotaExhausted { message: String },

    #[error("Rate limited (HTTP 429): {message}")]
    RateLimited {
        message: String,
        retry_after_ms: Option<u64>,
    },

    #[error("Operation blocked in Free Only billing mode: {message}")]
    BillingBlocked { message: String },

    #[error("Network error: {message}")]
    Network { message: String, recoverable: bool },

    #[error("WebSocket protocol error: {message}")]
    WebSocket { message: String, recoverable: bool },

    #[error("Audio device error ({code}): {message}")]
    AudioDevice {
        code: String,
        message: String,
        recoverable: bool,
    },

    #[error("Screen capture error: {message}")]
    ScreenCapture { message: String },

    #[error("Secure or database storage error: {message}")]
    Storage { message: String },

    #[error("Invalid configuration: {message}")]
    Configuration { message: String },

    #[error("Gemini API protocol error: {message}")]
    Protocol { message: String },

    #[error("Internal error: {message}")]
    Internal { message: String },
}

impl EchoError {
    pub fn category(&self) -> ErrorCategory {
        match self {
            Self::Authentication { .. } => ErrorCategory::Authentication,
            Self::QuotaExhausted { .. } => ErrorCategory::QuotaExhausted,
            Self::RateLimited { .. } => ErrorCategory::RateLimited,
            Self::BillingBlocked { .. } => ErrorCategory::BillingBlocked,
            Self::Network { .. } => ErrorCategory::Network,
            Self::WebSocket { .. } => ErrorCategory::WebSocket,
            Self::AudioDevice { .. } => ErrorCategory::AudioDevice,
            Self::ScreenCapture { .. } => ErrorCategory::ScreenCapture,
            Self::Storage { .. } => ErrorCategory::Storage,
            Self::Configuration { .. } => ErrorCategory::Configuration,
            Self::Protocol { .. } => ErrorCategory::Protocol,
            Self::Internal { .. } => ErrorCategory::Internal,
        }
    }

    pub fn recoverable(&self) -> bool {
        match self {
            Self::Authentication { .. }
            | Self::QuotaExhausted { .. }
            | Self::BillingBlocked { .. }
            | Self::Configuration { .. } => false,
            Self::RateLimited { .. } => false,
            Self::Network { recoverable, .. }
            | Self::WebSocket { recoverable, .. }
            | Self::AudioDevice { recoverable, .. } => *recoverable,
            Self::ScreenCapture { .. }
            | Self::Storage { .. }
            | Self::Protocol { .. }
            | Self::Internal { .. } => false,
        }
    }

    pub fn to_payload(&self) -> EchoErrorPayload {
        let (code, recovery_hint) = match self {
            Self::Authentication { .. } => (
                "AUTH_INVALID_KEY",
                Some("Verify your Google AI Studio API key in Settings.".to_string()),
            ),
            Self::QuotaExhausted { .. } => (
                "QUOTA_EXCEEDED",
                Some("Free Tier quota or local limit reached. Wait for quota reset.".to_string()),
            ),
            Self::RateLimited { .. } => (
                "RATE_LIMITED_429",
                Some("Project rate limit hit. Pause briefly before resuming.".to_string()),
            ),
            Self::BillingBlocked { .. } => (
                "BILLING_BLOCKED_FREE_ONLY",
                Some(
                    "Blocked to guarantee Free Only safety. Select a Free Tier model.".to_string(),
                ),
            ),
            Self::Network { .. } => (
                "NETWORK_ERROR",
                Some(
                    "Check internet connectivity; session will attempt recovery if transient."
                        .to_string(),
                ),
            ),
            Self::WebSocket { .. } => (
                "WEBSOCKET_ERROR",
                Some("Live connection interrupted; attempting session resumption.".to_string()),
            ),
            Self::AudioDevice { code, .. } => (
                code.as_str(),
                Some("Check selected audio device or switch source in Settings.".to_string()),
            ),
            Self::ScreenCapture { .. } => (
                "SCREEN_CAPTURE_ERROR",
                Some("Check OS screen recording permissions or Wayland portal access.".to_string()),
            ),
            Self::Storage { .. } => (
                "STORAGE_ERROR",
                Some(
                    "Check OS keyring / Secret Service or app data directory permissions."
                        .to_string(),
                ),
            ),
            Self::Configuration { .. } => ("CONFIG_ERROR", None),
            Self::Protocol { .. } => ("PROTOCOL_ERROR", None),
            Self::Internal { .. } => ("INTERNAL_ERROR", None),
        };

        EchoErrorPayload {
            category: self.category(),
            code: code.to_string(),
            message: self.to_string(),
            recovery_hint,
            recoverable: self.recoverable(),
        }
    }
}
