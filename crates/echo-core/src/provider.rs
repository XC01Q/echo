use crate::error::EchoError;
use crate::models::GEMINI_REST_BASE_URL;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

/// Default built-in Gemini provider identifier.
pub const DEFAULT_GEMINI_PROVIDER_ID: &str = "default-gemini";
/// Default built-in Gemini keyring secret entry ID (backward-compatible with v0.1.x).
pub const DEFAULT_GEMINI_SECRET_KEY_ID: &str = "gemini_api_key";
/// Default HTTP request timeout for provider calls (seconds).
pub const DEFAULT_PROVIDER_TIMEOUT_SECS: u64 = 60;

fn default_provider_timeout_secs() -> u64 {
    DEFAULT_PROVIDER_TIMEOUT_SECS
}

/// High-level processing topology for audio, transcription, and inference.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProcessingMode {
    /// Cloud-hosted providers (default; Gemini Live or cloud REST providers).
    #[default]
    Cloud,
    /// Local STT + Cloud LLM reasoning (zero raw audio leaves the device).
    Hybrid,
    /// Fully local STT + local LLM loopback inference (zero external network traffic).
    Offline,
}

/// Supported AI provider backend families.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Gemini,
    OpenAi,
    Anthropic,
    OpenRouter,
    Groq,
    DeepSeek,
    OpenAiCompatible,
    Ollama,
    LmStudio,
    LlamaCppServer,
}

impl ProviderKind {
    /// Returns `true` for local loopback inference engines.
    pub fn is_local(self) -> bool {
        matches!(self, Self::Ollama | Self::LmStudio | Self::LlamaCppServer)
    }

    /// Returns `true` if `http://` is permitted strictly on loopback hosts
    /// (`localhost`, `127.0.0.1`, `[::1]`).
    pub fn allows_loopback_http(self) -> bool {
        matches!(
            self,
            Self::Ollama | Self::LmStudio | Self::LlamaCppServer | Self::OpenAiCompatible
        )
    }

    /// Returns `true` if the provider typically requires an API key in secure storage.
    pub fn requires_api_key(self) -> bool {
        matches!(
            self,
            Self::Gemini
                | Self::OpenAi
                | Self::Anthropic
                | Self::OpenRouter
                | Self::Groq
                | Self::DeepSeek
        )
    }

    /// Human-readable display name for UI presentation.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Gemini => "Google Gemini",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic Claude",
            Self::OpenRouter => "OpenRouter",
            Self::Groq => "Groq",
            Self::DeepSeek => "DeepSeek",
            Self::OpenAiCompatible => "OpenAI-Compatible",
            Self::Ollama => "Ollama (Local)",
            Self::LmStudio => "LM Studio (Local)",
            Self::LlamaCppServer => "llama.cpp Server (Local)",
        }
    }
}

/// Billing and pricing safety classification for a provider or model.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PricingTier {
    /// Local inference on user hardware with zero provider billing.
    LocalFree,
    /// Verified free cloud tier (e.g., Gemini allowlist or OpenRouter `:free` models).
    VerifiedFreeTier,
    /// Provider or model that may incur cloud charges.
    PotentiallyPaid,
    /// Pricing could not be verified; treated conservatively as potentially billable.
    #[default]
    UnknownPricing,
}

/// Feature and modality capability matrix for an AI provider or model.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub native_audio: bool,
    pub text_input: bool,
    pub text_output: bool,
    pub vision: bool,
    pub streaming: bool,
    pub function_calling: bool,
    pub session_resumption: bool,
    pub transcription: bool,
    pub usage_accounting: bool,
    pub local_inference: bool,
    pub model_discovery: bool,
    pub max_context_tokens: Option<u32>,
}

impl ProviderCapabilities {
    /// Default capability profile for a given `ProviderKind`.
    pub fn for_kind(kind: ProviderKind) -> Self {
        match kind {
            ProviderKind::Gemini => Self {
                native_audio: true,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: true,
                transcription: true,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: Some(1_048_576),
            },
            ProviderKind::OpenAi => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: true,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: Some(128_000),
            },
            ProviderKind::Anthropic => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: Some(200_000),
            },
            ProviderKind::OpenRouter => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: None,
            },
            ProviderKind::Groq => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: true,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: Some(131_072),
            },
            ProviderKind::DeepSeek => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: false,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: Some(64_000),
            },
            ProviderKind::OpenAiCompatible => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: false,
                streaming: true,
                function_calling: false,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: false,
                model_discovery: true,
                max_context_tokens: None,
            },
            ProviderKind::Ollama => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: true,
                model_discovery: true,
                max_context_tokens: None,
            },
            ProviderKind::LmStudio => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: true,
                streaming: true,
                function_calling: true,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: true,
                model_discovery: true,
                max_context_tokens: None,
            },
            ProviderKind::LlamaCppServer => Self {
                native_audio: false,
                text_input: true,
                text_output: true,
                vision: false,
                streaming: true,
                function_calling: false,
                session_resumption: false,
                transcription: false,
                usage_accounting: true,
                local_inference: true,
                model_discovery: true,
                max_context_tokens: None,
            },
        }
    }
}

/// Non-secret provider configuration persisted in SQLite / settings.
///
/// SECURITY INVARIANT: This struct NEVER holds API keys or raw credentials.
/// `secret_key_id` is solely the OS keyring entry identifier (e.g., `"gemini_api_key"`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub enabled: bool,
    pub base_url: Option<String>,
    pub default_model: String,
    pub live_model: Option<String>,
    pub pricing_tier: PricingTier,
    #[serde(default)]
    pub paid_consent_acknowledged: bool,
    #[serde(default = "default_provider_timeout_secs")]
    pub timeout_secs: u64,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub secret_key_id: String,
}

impl ProviderConfig {
    /// Construct the default backward-compatible Google Gemini provider configuration.
    pub fn default_gemini(live_model: impl Into<String>, text_model: impl Into<String>) -> Self {
        Self {
            id: DEFAULT_GEMINI_PROVIDER_ID.to_string(),
            name: ProviderKind::Gemini.display_name().to_string(),
            kind: ProviderKind::Gemini,
            enabled: true,
            base_url: Self::default_base_url(ProviderKind::Gemini).map(str::to_string),
            default_model: text_model.into(),
            live_model: Some(live_model.into()),
            pricing_tier: PricingTier::VerifiedFreeTier,
            paid_consent_acknowledged: false,
            timeout_secs: DEFAULT_PROVIDER_TIMEOUT_SECS,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: DEFAULT_GEMINI_SECRET_KEY_ID.to_string(),
        }
    }

    /// Canonical default base URL for each provider family.
    pub fn default_base_url(kind: ProviderKind) -> Option<&'static str> {
        match kind {
            ProviderKind::Gemini => Some(GEMINI_REST_BASE_URL),
            ProviderKind::OpenAi => Some("https://api.openai.com/v1"),
            ProviderKind::Anthropic => Some("https://api.anthropic.com/v1"),
            ProviderKind::OpenRouter => Some("https://openrouter.ai/api/v1"),
            ProviderKind::Groq => Some("https://api.groq.com/openai/v1"),
            ProviderKind::DeepSeek => Some("https://api.deepseek.com/v1"),
            ProviderKind::OpenAiCompatible => None,
            ProviderKind::Ollama => Some("http://127.0.0.1:11434"),
            ProviderKind::LmStudio => Some("http://127.0.0.1:1234/v1"),
            ProviderKind::LlamaCppServer => Some("http://127.0.0.1:8080/v1"),
        }
    }

    /// Effective base URL, falling back to `default_base_url(self.kind)` if `base_url` is unset or blank.
    pub fn effective_base_url(&self) -> Option<&str> {
        self.base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| Self::default_base_url(self.kind))
    }
}

/// Connectivity and readiness status for a configured provider.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderHealthStatus {
    #[default]
    Unknown,
    Healthy,
    Degraded,
    Unhealthy,
    Disabled,
}

/// Health and discovery status of a local loopback inference server
/// (Ollama, LM Studio, or llama.cpp `llama-server`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalLlmEngineStatus {
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    pub reachable: bool,
    pub loading: bool,
    pub status_message: String,
    pub models: Vec<String>,
    pub latency_ms: Option<u64>,
}

/// Result of a provider health or connectivity check.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderHealth {
    pub provider_id: String,
    pub status: ProviderHealthStatus,
    pub latency_ms: Option<u64>,
    pub message: String,
    pub checked_at: i64,
}

/// Dynamically discovered or catalogued model exposed by a provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub display_name: String,
    pub provider_id: String,
    pub capabilities: ProviderCapabilities,
    pub pricing_tier: PricingTier,
    pub deprecated: bool,
    pub notes: String,
}

/// Token and optional local cost accounting returned from a provider call.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UsageMetadata {
    pub prompt_tokens: u64,
    pub response_tokens: u64,
    pub total_tokens: u64,
    pub estimated_cost_usd: Option<f64>,
    pub is_local_estimate: bool,
}

/// Role in a multi-turn chat message list.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

/// Multimodal content part in a chat message.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatPart {
    Text(String),
    ImageBase64 { mime_type: String, data: String },
}

/// A single chat message with one or more text/image parts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub parts: Vec<ChatPart>,
}

impl ChatMessage {
    pub fn text(role: ChatRole, content: impl Into<String>) -> Self {
        Self {
            role,
            parts: vec![ChatPart::Text(content.into())],
        }
    }
}

/// Provider-agnostic text / multimodal generation request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextGenerationRequest {
    pub model: String,
    pub system_instruction: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u32>,
}

/// Incremental streaming delta emitted during text generation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StreamingResponse {
    pub delta: String,
    pub usage: Option<UsageMetadata>,
    pub finish_reason: Option<String>,
}

/// Completed text generation result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextGenerationOutput {
    pub full_text: String,
    pub usage: Option<UsageMetadata>,
}

/// Speech-to-text transcription output from a local or cloud STT engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpeechTranscription {
    pub text: String,
    pub language: Option<String>,
    pub is_final: bool,
}

/// Provider-layer typed error mapped cleanly into `EchoError`.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("Provider authentication failed: {0}")]
    Authentication(String),

    #[error("Provider quota exhausted: {0}")]
    QuotaExhausted(String),

    #[error("Provider rate limited (HTTP 429): {message}")]
    RateLimited {
        message: String,
        retry_after_ms: Option<u64>,
    },

    #[error("Provider operation blocked by billing policy: {0}")]
    BillingBlocked(String),

    #[error("Provider network error: {message}")]
    Network { message: String, recoverable: bool },

    #[error("Invalid provider URL: {0}")]
    InvalidUrl(String),

    #[error("Provider request timed out: {0}")]
    Timeout(String),

    #[error("Provider request cancelled")]
    Cancelled,

    #[error("Provider protocol error: {0}")]
    Protocol(String),

    #[error("Unsupported provider capability: {0}")]
    UnsupportedCapability(String),

    #[error("Invalid provider configuration: {0}")]
    Configuration(String),
}

impl From<ProviderError> for EchoError {
    fn from(err: ProviderError) -> Self {
        match err {
            ProviderError::Authentication(message) => EchoError::Authentication { message },
            ProviderError::QuotaExhausted(message) => EchoError::QuotaExhausted { message },
            ProviderError::RateLimited {
                message,
                retry_after_ms,
            } => EchoError::RateLimited {
                message,
                retry_after_ms,
            },
            ProviderError::BillingBlocked(message) => EchoError::BillingBlocked { message },
            ProviderError::Network {
                message,
                recoverable,
            } => EchoError::Network {
                message,
                recoverable,
            },
            ProviderError::InvalidUrl(message) => EchoError::Configuration { message },
            ProviderError::Timeout(message) => EchoError::Network {
                message,
                recoverable: true,
            },
            ProviderError::Cancelled => EchoError::Network {
                message: "Provider request cancelled.".to_string(),
                recoverable: true,
            },
            ProviderError::Protocol(message) => EchoError::Protocol { message },
            ProviderError::UnsupportedCapability(message) => EchoError::Configuration { message },
            ProviderError::Configuration(message) => EchoError::Configuration { message },
        }
    }
}

/// Base contract implemented by all AI provider adapters.
#[async_trait]
pub trait AiProvider: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> ProviderKind;
    fn capabilities(&self) -> ProviderCapabilities;
    async fn health_check(&self) -> crate::Result<ProviderHealth>;
}

/// Optional dynamic model listing capability for a provider.
#[async_trait]
pub trait ModelDiscovery: Send + Sync {
    async fn list_models(&self) -> crate::Result<Vec<DiscoveredModel>>;
}

/// Provider supporting synchronous and streaming text generation.
#[async_trait]
pub trait TextGenerationProvider: AiProvider {
    async fn generate_text(
        &self,
        request: TextGenerationRequest,
        cancel: CancellationToken,
    ) -> crate::Result<TextGenerationOutput>;

    async fn stream_text(
        &self,
        request: TextGenerationRequest,
        delta_tx: mpsc::Sender<StreamingResponse>,
        cancel: CancellationToken,
    ) -> crate::Result<TextGenerationOutput>;
}

/// Provider supporting multimodal image / screenshot understanding.
#[async_trait]
pub trait VisionProvider: AiProvider {
    async fn analyze_image(
        &self,
        model: &str,
        prompt: &str,
        mime_type: &str,
        image_base64: &str,
        system_instruction: Option<&str>,
        cancel: CancellationToken,
    ) -> crate::Result<TextGenerationOutput>;
}

/// Provider supporting bidirectional native realtime audio sessions (e.g., Gemini Live).
#[async_trait]
pub trait RealtimeAudioProvider: AiProvider {
    fn supports_live_session(&self) -> bool {
        self.capabilities().native_audio
    }

    async fn validate_realtime_ready(&self) -> crate::Result<()>;
}

/// Local or cloud speech-to-text transcription engine contract.
#[async_trait]
pub trait SpeechToTextProvider: Send + Sync {
    fn engine_id(&self) -> &str;
    fn is_local(&self) -> bool;

    async fn transcribe_pcm16(
        &self,
        pcm_i16: &[i16],
        sample_rate: u32,
        language_hint: Option<&str>,
        cancel: CancellationToken,
    ) -> crate::Result<SpeechTranscription>;
}

fn is_blocked_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    // 0.0.0.0/8 (unspecified / "this network"), 169.254.0.0/16 (link-local / cloud metadata),
    // broadcast, and multicast.
    ip.is_unspecified()
        || octets[0] == 0
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
}

fn is_blocked_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() {
        return false;
    }
    if ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    // Link-local unicast fe80::/10
    if (ip.segments()[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    // IPv4-mapped IPv6 (::ffff:a.b.c.d)
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(mapped);
    }
    // Deprecated IPv4-compatible IPv6 (::a.b.c.d, excluding ::1 already returned above)
    if let Some(compat) = ip.to_ipv4() {
        return is_blocked_ipv4(compat);
    }
    false
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain
            .trim_end_matches('.')
            .eq_ignore_ascii_case("localhost"),
        Host::Ipv4(v4) => *v4 == Ipv4Addr::LOCALHOST,
        Host::Ipv6(v6) => *v6 == Ipv6Addr::LOCALHOST,
    }
}

/// Returns `true` iff `raw` is a valid provider URL whose host is strictly loopback
/// (`localhost`, `127.0.0.1`, or `[::1]`).
pub fn is_loopback_provider_url(raw: &str, kind: ProviderKind) -> bool {
    validate_provider_base_url(raw, kind)
        .ok()
        .and_then(|url| url.host().map(|h| is_loopback_host(&h)))
        .unwrap_or(false)
}

/// Strictly validate a URL for `Strict Offline` mode:
/// - Must be `http://` or `https://`
/// - Must not contain embedded credentials (`user:pass@...`)
/// - Host MUST be strictly loopback (`localhost`, `127.0.0.1`, `[::1]`)
pub fn validate_strict_offline_url(raw: &str) -> crate::Result<Url> {
    let parsed = validate_provider_base_url(raw, ProviderKind::LlamaCppServer)?;
    let Some(host) = parsed.host() else {
        return Err(ProviderError::InvalidUrl(
            "Strict Offline URL must include a loopback host.".into(),
        )
        .into());
    };
    if !is_loopback_host(&host) {
        return Err(ProviderError::InvalidUrl(format!(
            "Strict Offline mode blocks non-loopback host '{host}'. Only localhost, 127.0.0.1, or [::1] are permitted."
        ))
        .into());
    }
    Ok(parsed)
}

/// Strictly validate that a `ProviderConfig` is safe for `Strict Offline` mode:
/// rejects non-local `ProviderKind`s and any non-loopback URLs.
pub fn validate_strict_offline_provider(config: &ProviderConfig) -> crate::Result<Url> {
    if !config.kind.is_local() {
        return Err(ProviderError::Configuration(format!(
            "Strict Offline mode rejects non-local provider '{}' ({}). Select Ollama, LM Studio, or llama.cpp Server.",
            config.name,
            config.kind.display_name()
        ))
        .into());
    }
    let raw_url = config.effective_base_url().ok_or_else(|| {
        EchoError::from(ProviderError::InvalidUrl(format!(
            "Local provider '{}' requires a loopback base URL.",
            config.name
        )))
    })?;
    validate_strict_offline_url(raw_url)
}

/// Validate a provider base URL against SSRF, plaintext remote traffic, and credential leakage.
///
/// Rules:
/// - Rejects empty / malformed URLs.
/// - Rejects embedded `username` or `password` (`https://user:pass@...`).
/// - Rejects any scheme other than `http` or `https`.
/// - Rejects link-local/metadata/unspecified IPs (`169.254.0.0/16`, `0.0.0.0/8`, `fe80::/10`,
///   and IPv4-mapped/IPv4-compatible IPv6 variants) and `metadata.google.internal`.
/// - Allows `http://` ONLY for loopback (`localhost`, `127.0.0.1`, `[::1]`) when `kind` is
///   `Ollama`, `LmStudio`, `LlamaCppServer`, or `OpenAiCompatible`.
/// - Requires `https://` for all remote endpoints and all non-loopback-HTTP provider kinds.
pub fn validate_provider_base_url(raw: &str, kind: ProviderKind) -> crate::Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProviderError::InvalidUrl("Provider base URL cannot be empty.".into()).into());
    }

    let parsed = Url::parse(trimmed).map_err(|e| {
        EchoError::from(ProviderError::InvalidUrl(format!(
            "Malformed provider base URL: {e}"
        )))
    })?;

    let scheme = parsed.scheme();
    if scheme != "https" && scheme != "http" {
        return Err(ProviderError::InvalidUrl(format!(
            "Unsupported URL scheme '{scheme}'; only 'https' (or loopback 'http' for local providers) is allowed."
        ))
        .into());
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ProviderError::InvalidUrl(
            "Provider base URL must not contain embedded credentials.".into(),
        )
        .into());
    }

    let Some(host) = parsed.host() else {
        return Err(
            ProviderError::InvalidUrl("Provider base URL must include a host.".into()).into(),
        );
    };

    match &host {
        Host::Domain(domain) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            if lower == "metadata.google.internal" || lower == "metadata.goog" {
                return Err(ProviderError::InvalidUrl(
                    "Cloud metadata hostnames are blocked.".into(),
                )
                .into());
            }
        }
        Host::Ipv4(v4) => {
            if is_blocked_ip(IpAddr::V4(*v4)) {
                return Err(ProviderError::InvalidUrl(format!(
                    "Blocked link-local, unspecified, or metadata IP address: {v4}"
                ))
                .into());
            }
        }
        Host::Ipv6(v6) => {
            if is_blocked_ip(IpAddr::V6(*v6)) {
                return Err(ProviderError::InvalidUrl(format!(
                    "Blocked link-local, unspecified, or metadata IPv6 address: {v6}"
                ))
                .into());
            }
        }
    }

    if scheme == "http" {
        if !kind.allows_loopback_http() {
            return Err(ProviderError::InvalidUrl(format!(
                "Plaintext http:// is not allowed for provider '{:?}'; use https://.",
                kind
            ))
            .into());
        }
        if !is_loopback_host(&host) {
            return Err(ProviderError::InvalidUrl(
                "Plaintext http:// is permitted only for loopback hosts (localhost, 127.0.0.1, [::1]); use https:// for remote endpoints.".into(),
            )
            .into());
        }
    }

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL};

    #[test]
    fn default_gemini_config_preserves_v01_invariants() {
        let cfg = ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL);
        assert_eq!(cfg.id, "default-gemini");
        assert_eq!(cfg.secret_key_id, "gemini_api_key");
        assert_eq!(cfg.kind, ProviderKind::Gemini);
        assert_eq!(cfg.pricing_tier, PricingTier::VerifiedFreeTier);
        assert!(cfg.enabled);
        assert!(!cfg.paid_consent_acknowledged);
        assert_eq!(cfg.timeout_secs, 60);
        assert_eq!(cfg.default_model, DEFAULT_TEXT_MODEL);
        assert_eq!(cfg.live_model.as_deref(), Some(DEFAULT_LIVE_MODEL));
        assert_eq!(
            cfg.effective_base_url(),
            Some(crate::models::GEMINI_REST_BASE_URL)
        );
    }

    #[test]
    fn capabilities_reflect_provider_kinds() {
        let gemini = ProviderCapabilities::for_kind(ProviderKind::Gemini);
        assert!(gemini.native_audio);
        assert!(gemini.session_resumption);
        assert!(!gemini.local_inference);

        let ollama = ProviderCapabilities::for_kind(ProviderKind::Ollama);
        assert!(!ollama.native_audio);
        assert!(ollama.local_inference);
        assert!(ollama.streaming);

        let anthropic = ProviderCapabilities::for_kind(ProviderKind::Anthropic);
        assert!(anthropic.vision);
        assert!(!anthropic.native_audio);
    }

    #[test]
    fn provider_error_converts_to_echo_error_categories() {
        let e: EchoError = ProviderError::Authentication("bad key".into()).into();
        assert!(matches!(e, EchoError::Authentication { .. }));

        let e: EchoError = ProviderError::QuotaExhausted("limit".into()).into();
        assert!(matches!(e, EchoError::QuotaExhausted { .. }));

        let e: EchoError = ProviderError::RateLimited {
            message: "429".into(),
            retry_after_ms: Some(1000),
        }
        .into();
        assert!(matches!(
            e,
            EchoError::RateLimited {
                retry_after_ms: Some(1000),
                ..
            }
        ));

        let e: EchoError = ProviderError::BillingBlocked("paid".into()).into();
        assert!(matches!(e, EchoError::BillingBlocked { .. }));

        let e: EchoError = ProviderError::InvalidUrl("bad".into()).into();
        assert!(matches!(e, EchoError::Configuration { .. }));

        let e: EchoError = ProviderError::Timeout("60s".into()).into();
        assert!(matches!(
            e,
            EchoError::Network {
                recoverable: true,
                ..
            }
        ));

        let e: EchoError = ProviderError::Cancelled.into();
        assert!(matches!(
            e,
            EchoError::Network {
                recoverable: true,
                ..
            }
        ));

        let e: EchoError = ProviderError::Protocol("sse".into()).into();
        assert!(matches!(e, EchoError::Protocol { .. }));

        let e: EchoError = ProviderError::UnsupportedCapability("audio".into()).into();
        assert!(matches!(e, EchoError::Configuration { .. }));
    }

    #[test]
    fn validates_https_remote_and_loopback_http_rules() {
        // Remote HTTPS allowed for all kinds
        for kind in [
            ProviderKind::Gemini,
            ProviderKind::OpenAi,
            ProviderKind::Anthropic,
            ProviderKind::OpenRouter,
            ProviderKind::Groq,
            ProviderKind::DeepSeek,
            ProviderKind::OpenAiCompatible,
            ProviderKind::Ollama,
            ProviderKind::LmStudio,
            ProviderKind::LlamaCppServer,
        ] {
            assert!(
                validate_provider_base_url("https://api.example.com/v1", kind).is_ok(),
                "HTTPS should succeed for {kind:?}"
            );
        }

        // Loopback HTTP allowed ONLY for local + OpenAiCompatible
        for allowed_kind in [
            ProviderKind::Ollama,
            ProviderKind::LmStudio,
            ProviderKind::LlamaCppServer,
            ProviderKind::OpenAiCompatible,
        ] {
            for loopback in [
                "http://localhost:11434",
                "http://127.0.0.1:1234/v1",
                "http://[::1]:8080/v1",
            ] {
                assert!(
                    validate_provider_base_url(loopback, allowed_kind).is_ok(),
                    "Expected {loopback} allowed for {allowed_kind:?}"
                );
            }
            // Remote HTTP still rejected even for local/custom kinds
            assert!(validate_provider_base_url("http://api.example.com/v1", allowed_kind).is_err());
            assert!(validate_provider_base_url("http://192.168.1.50:11434", allowed_kind).is_err());
        }

        // Loopback HTTP rejected for cloud-only kinds
        for cloud_kind in [
            ProviderKind::Gemini,
            ProviderKind::OpenAi,
            ProviderKind::Anthropic,
            ProviderKind::OpenRouter,
            ProviderKind::Groq,
            ProviderKind::DeepSeek,
        ] {
            assert!(validate_provider_base_url("http://localhost:8080", cloud_kind).is_err());
            assert!(validate_provider_base_url("http://127.0.0.1:8080", cloud_kind).is_err());
            assert!(validate_provider_base_url("http://[::1]:8080", cloud_kind).is_err());
        }
    }

    #[test]
    fn rejects_empty_credentials_non_http_and_ssrf_metadata_ips() {
        let cases = [
            "",
            "   ",
            "not-a-url",
            "ftp://example.com/v1",
            "file:///etc/passwd",
            "ws://localhost:8080",
            "https://user:pass@api.openai.com/v1",
            "https://user@api.openai.com/v1",
            "https://:pass@api.openai.com/v1",
            "https://169.254.169.254/latest/meta-data/",
            "http://169.254.169.254/latest/meta-data/",
            "https://169.254.0.1/",
            "https://0.0.0.0/v1",
            "http://0.0.0.0:11434",
            "https://[fe80::1]/v1",
            "https://[fe80::abcd:1234]/v1",
            "https://[::]/v1",
            "https://[::ffff:169.254.169.254]/v1",
            "http://[::ffff:169.254.169.254]/v1",
            "https://[::ffff:0.0.0.0]/v1",
            "http://[::ffff:127.0.0.1]:8080/v1",
            "https://metadata.google.internal/computeMetadata/v1/",
            "https://metadata.google.internal./computeMetadata/v1/",
            "https://metadata.goog./computeMetadata/v1/",
        ];

        for bad in cases {
            assert!(
                validate_provider_base_url(bad, ProviderKind::OpenAiCompatible).is_err(),
                "Expected URL '{bad}' to be rejected"
            );
            assert!(
                validate_provider_base_url(bad, ProviderKind::Ollama).is_err(),
                "Expected URL '{bad}' to be rejected for Ollama"
            );
        }

        assert!(is_loopback_provider_url(
            "http://localhost.:11434",
            ProviderKind::Ollama
        ));
        assert!(is_loopback_provider_url(
            "http://127.0.0.1:8080/v1",
            ProviderKind::OpenAiCompatible
        ));
        assert!(!is_loopback_provider_url(
            "https://api.openai.com/v1",
            ProviderKind::OpenAiCompatible
        ));
    }

    #[test]
    fn strict_offline_validation_allows_only_local_providers_on_loopback() {
        for good in [
            "http://127.0.0.1:11434",
            "http://localhost:1234/v1",
            "http://[::1]:8080/v1",
            "https://127.0.0.1:8443/v1",
        ] {
            assert!(
                validate_strict_offline_url(good).is_ok(),
                "expected loopback {good} to pass"
            );
        }

        for bad in [
            "https://api.openai.com/v1",
            "https://192.168.1.20:11434",
            "http://192.168.1.20:11434",
            "https://user:pass@localhost:11434",
            "file:///tmp/model.gguf",
        ] {
            assert!(
                validate_strict_offline_url(bad).is_err(),
                "expected non-loopback/unsafe {bad} to fail"
            );
        }

        let local_ollama = ProviderConfig {
            id: "offline-ollama".into(),
            name: "Ollama".into(),
            kind: ProviderKind::Ollama,
            enabled: true,
            base_url: Some("http://127.0.0.1:11434".into()),
            default_model: "qwen2.5:3b".into(),
            live_model: None,
            pricing_tier: PricingTier::LocalFree,
            paid_consent_acknowledged: false,
            timeout_secs: 30,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: "provider_offline_ollama".into(),
        };
        assert!(validate_strict_offline_provider(&local_ollama).is_ok());

        let mut remote_ollama = local_ollama.clone();
        remote_ollama.base_url = Some("https://ollama.example.com".into());
        assert!(validate_strict_offline_provider(&remote_ollama).is_err());

        let cloud_gemini = ProviderConfig::default_gemini("gemini-live", "gemini-flash");
        assert!(validate_strict_offline_provider(&cloud_gemini).is_err());
    }
}
