use crate::db::LocalModelRecord;
use crate::state::{ActiveSessionRuntime, AppState, AudioTestHandle, SessionDriver};
use async_trait::async_trait;
use audio_engine::DEFAULT_SILENCE_THRESHOLD;
use base64::Engine;
use diagnostics::{ComponentId, EventSeverity, HealthStatus, redact_secrets};
use echo_core::{
    AppSettings, AudioCaptureBackend, AudioCaptureConfig, AudioDeviceInfo, AudioFrame,
    AudioProcessInfo, BillingTier, ChatMessage, ChatRole, ConversationTurn,
    DEFAULT_GEMINI_PROVIDER_ID, DEFAULT_GEMINI_SECRET_KEY_ID, DEFAULT_PROVIDER_TIMEOUT_SECS,
    DEFAULT_STT_ENGINE, DiscoveredModel, EchoError, LiveEvent, LocalLlmEngineStatus,
    LocalSttBackendKind, ModelInfo, OverlaySettings, PerformancePreset, PricingTier,
    ProcessingMode, PromptContext, ProviderCapabilities, ProviderConfig, ProviderHealth,
    ProviderHealthStatus, ProviderKind, ProviderUsageSnapshot, SessionRecord, SessionState,
    SpeechToTextProvider, StreamingResponse, SystemPromptBuilder, TextGenerationRequest,
    UsageMetadata, UsageSnapshot, validate_provider_base_url, validate_strict_offline_provider,
    validate_strict_offline_url, verified_model_catalog,
};
use gemini_client::{
    ContentPart, GeminiRestClient, GenerateContentRequest, InlineDataPart, RestContent,
    SecretString,
};
use knowledge_base::{DocumentKind, MAX_LOCAL_EXTRACT_BYTES, RemoteFileDeleter};
use local_llm::{
    HardwareProfile, LlmModelCatalog, LlmModelManager, LocalLlmModelEntry, MemoryBudgetCheck,
};
use local_stt::{ModelManager, ModelStatus, WhisperCliStt, WhisperModelCatalog, WhisperServerStt};
use quota_manager::is_free_tier_allowed;
use screen_capture::{CaptureTarget, CaptureTargetKind};
use secure_storage::{
    MAX_SECRET_ENTRY_ID_LEN, SecretStore, mask_api_key, validate_secret_entry_id,
};
use serde::{Deserialize, Serialize};
use session_manager::{
    HybridSessionConfig, HybridSessionManager, LiveSessionManager, SessionConfig,
};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, Window};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyStatus {
    pub configured: bool,
    pub masked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyVerificationResult {
    pub valid: bool,
    pub message: String,
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: i64,
    pub document_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceDocumentDto {
    pub id: String,
    pub workspace_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub files_api_uri: Option<String>,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenTargetDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureNowResult {
    pub width: u32,
    pub height: u32,
    pub bytes_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealthDto {
    pub name: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticLogEntryDto {
    pub timestamp: i64,
    pub level: String,
    pub component: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticsSnapshotDto {
    pub components: Vec<ComponentHealthDto>,
    pub capture_latency_ms: Option<f32>,
    pub ws_rtt_ms: Option<f32>,
    pub first_token_ms: Option<f32>,
    pub dropped_audio_frames: u64,
    pub logs: Vec<DiagnosticLogEntryDto>,
    pub platform: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderSummaryDto {
    pub config: ProviderConfig,
    pub capabilities: ProviderCapabilities,
    pub has_secret: bool,
    pub secret_masked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalSttModelDto {
    pub id: String,
    pub filename: String,
    pub display_name: String,
    pub size_bytes: u64,
    pub ram_required_mb: u32,
    pub languages: Vec<String>,
    pub license: String,
    pub recommended: bool,
    pub installed: bool,
    pub installed_path: Option<String>,
    pub installed_bytes: Option<u64>,
    pub download_url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDownloadProgressEvent {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalSttStatusDto {
    pub ok: bool,
    pub backend: LocalSttBackendKind,
    pub message: String,
    pub latency_ms: Option<u64>,
}

struct GeminiRemoteDeleter {
    api_key: SecretString,
}

#[async_trait]
impl RemoteFileDeleter for GeminiRemoteDeleter {
    async fn delete_remote_file(&self, gemini_file_name: &str) -> echo_core::Result<()> {
        let client = GeminiRestClient::new(self.api_key.clone())?;
        client.delete_file(gemini_file_name).await
    }
}

fn err_str(e: EchoError) -> String {
    serde_json::to_string(&e.to_payload()).unwrap_or_else(|_| e.to_string())
}

fn require_main_window(window: &Window) -> Result<(), String> {
    if window.label() != "main" {
        return Err(err_str(EchoError::Configuration {
            message: "Operation is restricted to the main Echo AI window.".to_string(),
        }));
    }
    Ok(())
}

fn sanitize_upload_filename(raw: &str) -> Result<String, String> {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("document.txt")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let cleaned = cleaned.trim_matches('.').to_string();
    let stem_upper = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if cleaned.is_empty() || reserved.contains(&stem_upper.as_str()) {
        return Err(err_str(EchoError::Configuration {
            message: "Invalid or reserved upload filename.".to_string(),
        }));
    }
    Ok(cleaned)
}

fn dispatch_live_event(app: &AppHandle, _state: &AppState, ev: LiveEvent) {
    // Broadcast via Tauri event bus so standalone REST queries and session stops reach both windows once.
    let _ = app.emit("echo://live-event", &ev);
}

fn provider_kind_slug(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Gemini => "gemini",
        ProviderKind::OpenAi => "openai",
        ProviderKind::Anthropic => "anthropic",
        ProviderKind::OpenRouter => "openrouter",
        ProviderKind::Groq => "groq",
        ProviderKind::DeepSeek => "deepseek",
        ProviderKind::OpenAiCompatible => "openai_compat",
        ProviderKind::Ollama => "ollama",
        ProviderKind::LmStudio => "lm_studio",
        ProviderKind::LlamaCppServer => "llama_cpp",
    }
}

fn derive_secret_key_id(provider_id: &str) -> String {
    let sanitized: String = provider_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches('_');
    let base = if trimmed.is_empty() {
        "custom"
    } else {
        trimmed
    };
    let candidate = format!("provider_{base}");
    candidate.chars().take(MAX_SECRET_ENTRY_ID_LEN).collect()
}

fn is_loopback_host_str(host: &str) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    lower == "localhost" || lower == "127.0.0.1" || lower == "[::1]" || lower == "::1"
}

fn normalize_provider_config(mut config: ProviderConfig) -> echo_core::Result<ProviderConfig> {
    let trimmed_id = config.id.trim().to_string();
    config.id = if trimmed_id.is_empty() {
        let suffix = &uuid::Uuid::new_v4().simple().to_string()[..8];
        format!("{}-{suffix}", provider_kind_slug(config.kind))
    } else {
        trimmed_id
    };

    let trimmed_name = config.name.trim().to_string();
    config.name = if trimmed_name.is_empty() {
        config.kind.display_name().to_string()
    } else {
        trimmed_name
    };

    // Always assign secret_key_id server-side so no provider can alias "gemini_api_key"
    // or another provider's keyring entry.
    if config.id == DEFAULT_GEMINI_PROVIDER_ID {
        config.kind = ProviderKind::Gemini;
        config.secret_key_id = DEFAULT_GEMINI_SECRET_KEY_ID.to_string();
    } else {
        let derived_secret = derive_secret_key_id(&config.id);
        validate_secret_entry_id(&derived_secret)?;
        config.secret_key_id = derived_secret;
    }

    config.base_url = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if config.kind == ProviderKind::OpenAiCompatible && config.base_url.is_none() {
        return Err(EchoError::Configuration {
            message: "OpenAI-Compatible providers require an explicit base URL (HTTPS, or http://localhost / 127.0.0.1 for local endpoints)."
                .to_string(),
        });
    }

    let validated_url = if let Some(url) = config.effective_base_url() {
        Some(validate_provider_base_url(url, config.kind)?)
    } else {
        None
    };

    if config.pricing_tier == PricingTier::LocalFree {
        let allowed_local = config.kind.is_local()
            || (config.kind == ProviderKind::OpenAiCompatible
                && validated_url
                    .as_ref()
                    .and_then(|u| u.host_str())
                    .is_some_and(is_loopback_host_str));
        if !allowed_local {
            return Err(EchoError::Configuration {
                message: format!(
                    "Pricing tier 'local_free' is only permitted for local inference engines or loopback OpenAI-Compatible endpoints (not '{}' / {:?}).",
                    config.name, config.kind
                ),
            });
        }
    }

    if config.timeout_secs == 0 {
        config.timeout_secs = DEFAULT_PROVIDER_TIMEOUT_SECS;
    }

    config.default_model = config.default_model.trim().to_string();
    config.live_model = config
        .live_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    Ok(config)
}

fn redact_with_raw_secret(text: &str, raw_secret: Option<&str>) -> String {
    let mut cleaned = redact_secrets(text);
    if let Some(secret) = raw_secret.map(str::trim).filter(|s| s.len() >= 4) {
        cleaned = cleaned.replace(secret, "[REDACTED_API_KEY]");
    }
    cleaned
}

fn is_provider_halted(state: &AppState, config: &ProviderConfig) -> bool {
    if config.kind == ProviderKind::Gemini && state.quota.is_halted() {
        return true;
    }
    state
        .quota
        .provider_usage_snapshots()
        .into_iter()
        .any(|s| s.provider_id == config.id && s.halted_429)
}

async fn persist_provider_usage(state: &AppState, provider_id: &str) {
    if let Some(provider_snap) = state
        .quota
        .provider_usage_snapshots()
        .into_iter()
        .find(|p| p.provider_id == provider_id)
    {
        let db = state.db.clone();
        let _ =
            tauri::async_runtime::spawn_blocking(move || db.save_provider_usage(&provider_snap))
                .await;
    }
}

async fn build_provider_summary(state: &AppState, config: ProviderConfig) -> ProviderSummaryDto {
    let capabilities = ProviderCapabilities::for_kind(config.kind);
    let (has_secret, secret_masked) = match state.secrets.load_secret(&config.secret_key_id).await {
        Ok(Some(secret)) => (true, Some(mask_api_key(&secret))),
        Ok(None) => (false, None),
        Err(e) => {
            warn!(
                provider_id = %config.id,
                error = %redact_secrets(&e.to_string()),
                "Failed to inspect keyring secret for provider"
            );
            (false, None)
        }
    };
    ProviderSummaryDto {
        config,
        capabilities,
        has_secret,
        secret_masked,
    }
}

async fn resolve_active_llm_provider(
    state: &AppState,
    settings: &AppSettings,
) -> Result<ProviderConfig, String> {
    let desired_id = settings
        .active_llm_provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GEMINI_PROVIDER_ID)
        .to_string();

    let db = state.db.clone();
    let fallback_live = settings.live_model.clone();
    let fallback_text = settings.text_model.clone();

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(cfg) = db.get_provider(&desired_id)? {
            return Ok::<_, EchoError>(cfg);
        }
        if desired_id != DEFAULT_GEMINI_PROVIDER_ID
            && let Some(default_cfg) = db.get_provider(DEFAULT_GEMINI_PROVIDER_ID)?
        {
            return Ok(default_cfg);
        }
        Ok(ProviderConfig::default_gemini(fallback_live, fallback_text))
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

fn validate_live_session_provider(
    settings: &AppSettings,
    provider: &ProviderConfig,
) -> echo_core::Result<()> {
    if settings.processing_mode != ProcessingMode::Cloud
        || settings.active_stt_engine != DEFAULT_STT_ENGINE
    {
        return Err(EchoError::Configuration {
            message: format!(
                "Native Live Audio requires Cloud mode with Google Gemini Live (current mode '{:?}', STT engine '{}'). Switch to Hybrid Mode in AI Providers to pair Local Whisper STT with any text LLM, or select Cloud Mode with Google Gemini Live. Echo AI will not silently switch providers.",
                settings.processing_mode, settings.active_stt_engine
            ),
        });
    }

    if !provider.enabled {
        return Err(EchoError::Configuration {
            message: format!(
                "Provider '{}' is disabled. Enable it in AI Providers before starting a live session.",
                provider.name
            ),
        });
    }

    let caps = ProviderCapabilities::for_kind(provider.kind);
    if !caps.native_audio {
        return Err(EchoError::Configuration {
            message: format!(
                "Provider '{}' ({}) does not support native real-time Live Audio. Native Live Audio requires Google Gemini Live in Cloud mode, or switch to Hybrid Mode in AI Providers to use this provider with Local Whisper STT (Offline Mode is planned for v0.4.0). Echo AI will not silently switch providers.",
                provider.name,
                provider.kind.display_name()
            ),
        });
    }

    Ok(())
}

async fn resolve_live_audio_provider(
    state: &AppState,
    settings: &AppSettings,
) -> Result<ProviderConfig, String> {
    let desired_id = settings
        .active_llm_provider_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GEMINI_PROVIDER_ID)
        .to_string();

    let db = state.db.clone();
    let fallback_live = settings.live_model.clone();
    let fallback_text = settings.text_model.clone();

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(cfg) = db.get_provider(&desired_id)? {
            return Ok::<_, EchoError>(cfg);
        }
        if desired_id == DEFAULT_GEMINI_PROVIDER_ID {
            return Ok(ProviderConfig::default_gemini(fallback_live, fallback_text));
        }
        Err(EchoError::Configuration {
            message: format!(
                "Active provider '{desired_id}' was not found. Select Google Gemini Live in AI Providers for native Live Audio."
            ),
        })
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

fn resolve_catalog_model_id(raw_id: &str) -> String {
    let trimmed = raw_id.trim();
    if WhisperModelCatalog::find(trimmed).is_some() {
        return trimmed.to_string();
    }
    let prefixed = format!("ggml-{trimmed}");
    if let Some(info) = WhisperModelCatalog::find(&prefixed) {
        return info.id;
    }
    trimmed.to_string()
}

fn model_status_to_dto(status: ModelStatus, db_sha256: Option<String>) -> LocalSttModelDto {
    let sha256 = status.info.sha256.or(db_sha256).unwrap_or_default();
    LocalSttModelDto {
        id: status.info.id,
        filename: status.info.filename,
        display_name: status.info.display_name,
        size_bytes: status.info.size_bytes,
        ram_required_mb: status.info.ram_required_mb,
        languages: status.info.languages,
        license: status.info.license,
        recommended: status.info.recommended,
        installed: status.installed,
        installed_path: status.local_path,
        installed_bytes: status.file_size_bytes,
        download_url: status.info.download_url,
        sha256,
    }
}

async fn build_hybrid_stt_provider(
    settings: &AppSettings,
    models_dir: &Path,
) -> echo_core::Result<Arc<dyn SpeechToTextProvider>> {
    match settings.local_stt.backend {
        LocalSttBackendKind::WhisperServer => {
            let stt = WhisperServerStt::from_settings(&settings.local_stt)?;
            Ok(Arc::new(stt))
        }
        LocalSttBackendKind::WhisperCli => {
            let canonical_model_id = resolve_catalog_model_id(&settings.local_stt.model_id);
            let mgr = ModelManager::new(models_dir);
            let model_path = mgr.resolve_model_path(&canonical_model_id)?;
            match tokio::fs::symlink_metadata(&model_path).await {
                Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(EchoError::Configuration {
                        message: format!(
                            "Refusing to load symlinked Whisper model file '{}'.",
                            model_path.display()
                        ),
                    });
                }
                _ => {
                    return Err(EchoError::Configuration {
                        message: format!(
                            "Whisper GGML model '{}' is not installed at '{}'. Download or import it in Local Models before starting Hybrid Mode.",
                            canonical_model_id,
                            model_path.display()
                        ),
                    });
                }
            }
            let stt = WhisperCliStt::from_settings(&settings.local_stt, model_path)?;
            Ok(Arc::new(stt))
        }
        LocalSttBackendKind::WhisperInProcess => Err(EchoError::Configuration {
            message: "In-process Whisper STT is not bundled in v0.3.0. Please configure an external local 'whisper-server' or 'whisper-cli' backend in Local Models settings."
                .to_string(),
        }),
    }
}

fn enforce_text_query_privacy(
    settings: &AppSettings,
    provider: &ProviderConfig,
) -> echo_core::Result<()> {
    if settings.processing_mode == ProcessingMode::Offline {
        if settings.offline_settings.strict_offline
            || !settings.offline_settings.allow_lan_local_endpoints
        {
            validate_strict_offline_provider(provider)?;
        } else if !provider.kind.is_local() {
            return Err(EchoError::Configuration {
                message: format!(
                    "Offline Mode blocks cloud provider '{}' ({}). Select a local Ollama, LM Studio, or llama.cpp provider.",
                    provider.name,
                    provider.kind.display_name()
                ),
            });
        }
    }
    Ok(())
}

fn build_provider_bundle_for_settings(
    settings: &AppSettings,
    cfg: ProviderConfig,
    secret: Option<SecretString>,
) -> echo_core::Result<ai_providers::ProviderBundle> {
    if settings.processing_mode == ProcessingMode::Offline
        && settings.offline_settings.strict_offline
    {
        ai_providers::build_strict_offline_provider_bundle(cfg, secret)
    } else {
        ai_providers::build_provider_bundle(cfg, secret)
    }
}

fn offline_connection_test_block(settings: &AppSettings) -> Option<ConnectionTestResult> {
    if settings.processing_mode == ProcessingMode::Offline {
        Some(ConnectionTestResult {
            ok: false,
            latency_ms: 0,
            message: "Cloud connection test disabled in Offline Mode.".to_string(),
        })
    } else {
        None
    }
}

fn enforce_screen_capture_privacy(settings: &AppSettings) -> echo_core::Result<()> {
    match settings.processing_mode {
        ProcessingMode::Hybrid if !settings.local_stt.hybrid_send_images => {
            Err(EchoError::Configuration {
                message: "Screen capture in Hybrid Mode is disabled by default for privacy. Enable it in Hybrid settings if desired."
                    .to_string(),
            })
        }
        ProcessingMode::Offline => Err(EchoError::Configuration {
            message: "Screen capture to cloud providers is disabled in Offline Mode."
                .to_string(),
        }),
        _ => Ok(()),
    }
}

async fn resolve_active_vision_provider(
    state: &AppState,
    settings: &AppSettings,
) -> Result<ProviderConfig, String> {
    let desired_id = settings
        .active_vision_provider_id
        .as_deref()
        .or(settings.active_llm_provider_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GEMINI_PROVIDER_ID)
        .to_string();

    let db = state.db.clone();
    let fallback_live = settings.live_model.clone();
    let fallback_text = settings.text_model.clone();

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(cfg) = db.get_provider(&desired_id)? {
            return Ok::<_, EchoError>(cfg);
        }
        if desired_id != DEFAULT_GEMINI_PROVIDER_ID
            && let Some(default_cfg) = db.get_provider(DEFAULT_GEMINI_PROVIDER_ID)?
        {
            return Ok(default_cfg);
        }
        Ok(ProviderConfig::default_gemini(fallback_live, fallback_text))
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

fn active_audio_backend() -> Box<dyn AudioCaptureBackend> {
    #[cfg(target_os = "windows")]
    {
        Box::new(audio_windows::WindowsAudioBackend::new())
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(audio_linux::LinuxAudioBackend::new())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Box::new(audio_windows::WindowsAudioBackend::new())
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings_snapshot())
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    window: Window,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    require_main_window(&window)?;

    if settings.billing_tier == BillingTier::FreeOnly {
        if !is_free_tier_allowed(&settings.live_model) {
            return Err(err_str(EchoError::BillingBlocked {
                message: format!(
                    "Live model '{}' is not verified for Free Only mode.",
                    settings.live_model
                ),
            }));
        }
        if !is_free_tier_allowed(&settings.text_model) {
            return Err(err_str(EchoError::BillingBlocked {
                message: format!(
                    "Text model '{}' is not verified for Free Only mode.",
                    settings.text_model
                ),
            }));
        }

        // Stop active session if it was running a paid-only model/provider when switching to FreeOnly
        let active_paid = {
            let guard = state.active_session.lock().await;
            guard
                .as_ref()
                .map(|rt| {
                    if rt.handle.is_hybrid() {
                        let temp_quota = quota_manager::QuotaManager::new(
                            BillingTier::FreeOnly,
                            settings.usage_limits.clone(),
                        );
                        temp_quota
                            .require_provider_request(&rt.provider_config, &rt.model_id)
                            .is_err()
                    } else {
                        !is_free_tier_allowed(&rt.model_id)
                    }
                })
                .unwrap_or(false)
        };
        if active_paid {
            stop_session_internal(&app, &state).await;
        }
    }

    state.quota.set_billing_tier(settings.billing_tier);
    state.quota.set_limits(settings.usage_limits.clone());

    let prev_settings = state.settings_snapshot();
    let db = state.db.clone();
    let to_save = settings.clone();
    let sync_default_gemini = prev_settings.live_model != settings.live_model
        || prev_settings.text_model != settings.text_model;
    tauri::async_runtime::spawn_blocking(move || {
        db.save_settings(&to_save)?;
        if sync_default_gemini
            && let Some(mut default_gemini) = db.get_provider(DEFAULT_GEMINI_PROVIDER_ID)?
        {
            default_gemini.live_model = Some(to_save.live_model.clone());
            default_gemini.default_model = to_save.text_model.clone();
            db.upsert_provider(&default_gemini)?;
        }
        Ok::<_, EchoError>(())
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

    {
        let mut guard = state.settings.lock().expect("settings lock");
        *guard = settings.clone();
    }
    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Database,
        "Updated application settings",
    );
    Ok(settings)
}

#[tauri::command]
pub async fn get_api_key_status(state: State<'_, AppState>) -> Result<ApiKeyStatus, String> {
    match state.secrets.load_api_key().await {
        Ok(Some(key)) => {
            state.diagnostics.set_component_health(
                ComponentId::SecureStorage,
                HealthStatus::Healthy,
                Some("Key configured"),
            );
            Ok(ApiKeyStatus {
                configured: true,
                masked: Some(mask_api_key(&key)),
            })
        }
        Ok(None) => Ok(ApiKeyStatus {
            configured: false,
            masked: None,
        }),
        Err(e) => {
            state.diagnostics.set_component_health(
                ComponentId::SecureStorage,
                HealthStatus::Unhealthy,
                Some(&redact_secrets(&e.to_string())),
            );
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn save_api_key(
    window: Window,
    state: State<'_, AppState>,
    api_key: String,
) -> Result<ApiKeyStatus, String> {
    require_main_window(&window)?;
    state
        .secrets
        .save_api_key(&api_key)
        .await
        .map_err(err_str)?;
    let masked = mask_api_key(&api_key);
    state.diagnostics.set_component_health(
        ComponentId::SecureStorage,
        HealthStatus::Healthy,
        Some("API key stored in OS keyring"),
    );
    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::SecureStorage,
        format!("API key updated ({masked})"),
    );
    Ok(ApiKeyStatus {
        configured: true,
        masked: Some(masked),
    })
}

#[tauri::command]
pub async fn delete_api_key(
    window: Window,
    state: State<'_, AppState>,
) -> Result<ApiKeyStatus, String> {
    require_main_window(&window)?;
    state.secrets.delete_api_key().await.map_err(err_str)?;
    state.diagnostics.set_component_health(
        ComponentId::SecureStorage,
        HealthStatus::Unknown,
        Some("API key removed"),
    );
    Ok(ApiKeyStatus {
        configured: false,
        masked: None,
    })
}

#[tauri::command]
pub async fn verify_api_key(
    state: State<'_, AppState>,
    api_key: Option<String>,
) -> Result<ApiKeyVerificationResult, String> {
    if state.quota.is_halted() {
        return Ok(ApiKeyVerificationResult {
            valid: false,
            message: "Quota halted after HTTP 429 RESOURCE_EXHAUSTED. Reset halt in Usage view before re-checking.".to_string(),
            latency_ms: None,
        });
    }

    let key = match api_key {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => match state.secrets.load_api_key().await.map_err(err_str)? {
            Some(k) => k,
            None => {
                return Ok(ApiKeyVerificationResult {
                    valid: false,
                    message: "No API key configured in OS keyring.".to_string(),
                    latency_ms: None,
                });
            }
        },
    };

    let started = std::time::Instant::now();
    let client = GeminiRestClient::new(SecretString::new(key)).map_err(err_str)?;
    match client.verify_api_key().await {
        Ok(models) => {
            let elapsed = started.elapsed().as_millis() as u64;
            state.quota.record_request();
            let snap = state.quota.snapshot();
            let db = state.db.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || db.save_usage(&snap)).await;

            state.diagnostics.set_component_health(
                ComponentId::GeminiWs,
                HealthStatus::Healthy,
                Some("REST key check passed"),
            );
            Ok(ApiKeyVerificationResult {
                valid: true,
                message: format!(
                    "Verified with Google Gemini API ({} models visible).",
                    models.len()
                ),
                latency_ms: Some(elapsed),
            })
        }
        Err(e) => {
            let clean = redact_secrets(&e.to_string());
            if matches!(
                e,
                EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
            ) {
                state.quota.trip_429(&clean);
            }
            state.diagnostics.record_event(
                EventSeverity::Warn,
                ComponentId::GeminiWs,
                format!("API key verification failed: {clean}"),
            );
            Ok(ApiKeyVerificationResult {
                valid: false,
                message: clean,
                latency_ms: Some(started.elapsed().as_millis() as u64),
            })
        }
    }
}

#[tauri::command]
pub async fn list_audio_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioDeviceInfo>, String> {
    let backend = active_audio_backend();
    match backend.list_devices().await {
        Ok(devices) => {
            state.diagnostics.set_component_health(
                ComponentId::Audio,
                HealthStatus::Healthy,
                Some(&format!("{} audio devices found", devices.len())),
            );
            Ok(devices)
        }
        Err(e) => {
            state.diagnostics.set_component_health(
                ComponentId::Audio,
                HealthStatus::Degraded,
                Some(&redact_secrets(&e.to_string())),
            );
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn list_audio_processes() -> Result<Vec<AudioProcessInfo>, String> {
    let backend = active_audio_backend();
    backend.list_processes().await.map_err(err_str)
}

#[tauri::command]
pub async fn start_audio_test(
    state: State<'_, AppState>,
    on_event: Channel<LiveEvent>,
) -> Result<(), String> {
    {
        let mut guard = state.audio_test.lock().await;
        if let Some(prev) = guard.take() {
            prev.cancel.cancel();
        }
    }

    let settings = state.settings_snapshot();
    let cancel = CancellationToken::new();
    let child_cancel = cancel.child_token();
    let (frame_tx, mut frame_rx) = mpsc::channel::<AudioFrame>(32);

    let cfg = AudioCaptureConfig {
        mode: settings.audio_mode.clone(),
        system_device_id: settings.system_device_id.clone(),
        mic_device_id: settings.mic_device_id.clone(),
        chunk_ms: 40,
    };

    let backend = active_audio_backend();
    let diag = state.diagnostics.clone();
    let err_event = on_event.clone();
    tokio::spawn(async move {
        if let Err(e) = backend.start_capture(cfg, frame_tx, child_cancel).await {
            diag.record_event(
                EventSeverity::Warn,
                ComponentId::Audio,
                redact_secrets(&e.to_string()),
            );
            let _ = err_event.send(LiveEvent::Error {
                error: e.to_payload(),
            });
        }
    });

    let meter_cancel = cancel.child_token();
    tokio::spawn(async move {
        while let Some(frame) = tokio::select! {
            _ = meter_cancel.cancelled() => None,
            f = frame_rx.recv() => f,
        } {
            let _ = on_event.send(LiveEvent::AudioLevel {
                rms: frame.rms,
                peak: frame.peak,
                active: frame.rms > DEFAULT_SILENCE_THRESHOLD,
            });
        }
    });

    let mut guard = state.audio_test.lock().await;
    *guard = Some(AudioTestHandle { cancel });
    Ok(())
}

#[tauri::command]
pub async fn stop_audio_test(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.audio_test.lock().await;
    if let Some(prev) = guard.take() {
        prev.cancel.cancel();
    }
    Ok(())
}

#[tauri::command]
pub async fn start_live_session(
    app: AppHandle,
    window: Window,
    state: State<'_, AppState>,
    on_event: Channel<LiveEvent>,
) -> Result<(), String> {
    let start_guard = state.session_start_lock.lock().await;

    let peer_window: &'static str = if window.label() == "overlay" {
        "main"
    } else {
        "overlay"
    };

    let settings = state.settings_snapshot();

    match settings.processing_mode {
        ProcessingMode::Offline | ProcessingMode::Hybrid => {
            return start_hybrid_session_internal(
                app,
                state.clone(),
                settings,
                peer_window,
                on_event,
                start_guard,
            )
            .await;
        }
        ProcessingMode::Cloud => {}
    }

    let active_provider = resolve_live_audio_provider(&state, &settings).await?;
    validate_live_session_provider(&settings, &active_provider).map_err(err_str)?;

    let live_model = active_provider
        .live_model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| settings.live_model.clone());

    stop_audio_test(state.clone()).await?;
    stop_session_internal(&app, &state).await;

    state
        .quota
        .require_provider_request(&active_provider, &live_model)
        .map_err(err_str)?;
    state.quota.require_model(&live_model).map_err(err_str)?;
    state
        .quota
        .record_session_start(&live_model)
        .map_err(err_str)?;

    let api_key = state
        .secrets
        .load_secret(&active_provider.secret_key_id)
        .await
        .map_err(|e| {
            state.quota.record_session_end();
            err_str(e)
        })?
        .ok_or_else(|| {
            state.quota.record_session_end();
            err_str(EchoError::Authentication {
                message: "No API key configured. Please add your Google AI Studio API key in Settings or Onboarding.".to_string(),
            })
        })?;

    let workspace_summary = if let Some(ws_id) = settings.active_workspace_id.clone() {
        let kb = state.kb.clone();
        tauri::async_runtime::spawn_blocking(move || kb.build_workspace_summary(&ws_id, 3500))
            .await
            .ok()
            .and_then(|r| r.ok())
    } else {
        None
    };

    let db = state.db.clone();
    let mode = settings.app_mode;
    let model_id = live_model.clone();
    let ws_id = settings.active_workspace_id.clone();
    let provider_id_for_db = active_provider.id.clone();
    let session_rec = tauri::async_runtime::spawn_blocking(move || {
        let fmt = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
        let now_str = time::OffsetDateTime::now_utc()
            .format(fmt)
            .unwrap_or_else(|_| "UTC".to_string());
        let title = format!("Echo Session ({now_str})");
        db.create_session_with_provider(title, mode, model_id, ws_id, Some(provider_id_for_db))
    })
    .await
    .map_err(|e| {
        state.quota.record_session_end();
        format!("DB task failed: {e}")
    })?
    .map_err(|e| {
        state.quota.record_session_end();
        err_str(e)
    })?;

    {
        let mut sink_guard = state.latest_live_event_sink.lock().expect("sink lock");
        *sink_guard = Some(on_event.clone());
    }

    let cancel = CancellationToken::new();
    let paused_flag = Arc::new(AtomicBool::new(false));
    let (raw_audio_tx, mut raw_audio_rx) = mpsc::channel::<AudioFrame>(64);
    let (session_audio_tx, session_audio_rx) = mpsc::channel::<AudioFrame>(64);
    let (event_tx, mut event_rx) = mpsc::channel::<LiveEvent>(128);

    // Start OS audio capture
    let audio_cfg = AudioCaptureConfig {
        mode: settings.audio_mode.clone(),
        system_device_id: settings.system_device_id.clone(),
        mic_device_id: settings.mic_device_id.clone(),
        chunk_ms: 40,
    };
    let backend = active_audio_backend();
    let audio_cancel = cancel.child_token();
    let audio_diag = state.diagnostics.clone();
    let audio_err_tx = event_tx.clone();
    tokio::spawn(async move {
        if let Err(e) = backend
            .start_capture(audio_cfg, raw_audio_tx, audio_cancel)
            .await
        {
            audio_diag.set_component_health(
                ComponentId::Audio,
                HealthStatus::Unhealthy,
                Some(&redact_secrets(&e.to_string())),
            );
            audio_diag.record_event(
                EventSeverity::Error,
                ComponentId::Audio,
                redact_secrets(&e.to_string()),
            );
            let _ = audio_err_tx
                .send(LiveEvent::Error {
                    error: e.to_payload(),
                })
                .await;
        }
    });

    // Bridge raw audio frames -> pause-aware quota metering & limit enforcement -> session audio channel
    let quota_audio = state.quota.clone();
    let model_for_audio = live_model.clone();
    let audio_bridge_cancel = cancel.child_token();
    let session_cancel_for_quota = cancel.clone();
    let paused_audio = Arc::clone(&paused_flag);
    let quota_err_tx = event_tx.clone();
    tokio::spawn(async move {
        let mut accum_samples: usize = 0;
        while let Some(frame) = tokio::select! {
            _ = audio_bridge_cancel.cancelled() => None,
            f = raw_audio_rx.recv() => f,
        } {
            if !paused_audio.load(Ordering::Relaxed) {
                accum_samples += frame.pcm_i16.len();
                if accum_samples >= 16_000 {
                    let secs = (accum_samples / 16_000) as u64;
                    accum_samples %= 16_000;
                    quota_audio.record_audio_seconds(&model_for_audio, secs);
                    if let Err(limit_err) = quota_audio.require_operation(&model_for_audio) {
                        let _ = quota_err_tx
                            .send(LiveEvent::Error {
                                error: limit_err.to_payload(),
                            })
                            .await;
                        let _ = quota_err_tx
                            .send(LiveEvent::StateChanged {
                                state: SessionState::QuotaExceeded,
                                detail: Some(limit_err.to_string()),
                            })
                            .await;
                        session_cancel_for_quota.cancel();
                        break;
                    }
                }
            }
            let _ = session_audio_tx.try_send(frame);
        }
    });

    let mut effective_settings = settings.clone();
    effective_settings.live_model = live_model.clone();
    let mut session_cfg = SessionConfig::new(SecretString::new(api_key), effective_settings);
    session_cfg.prompt_context = PromptContext {
        app_mode: settings.app_mode,
        answer_profile: settings.answer_profile,
        language: settings.response_language.clone(),
        custom_instructions: settings.custom_instructions.clone(),
        domain_topic: settings.domain_topic.clone(),
        workspace_summary,
        conversation_topic: None,
    };

    let handle = LiveSessionManager::start(session_cfg, session_audio_rx, event_tx, cancel.clone());

    let db_fwd = state.db.clone();
    let quota_fwd = state.quota.clone();
    let diag_fwd = state.diagnostics.clone();
    let app_fwd = app.clone();
    let session_id_fwd = session_rec.id.clone();
    let model_fwd = live_model.clone();
    let provider_id_fwd = active_provider.id.clone();
    let save_transcripts = settings.privacy.save_transcripts;
    let fwd_cancel = cancel.clone();

    let event_forwarder = tokio::spawn(async move {
        let mut prev_prompt_tokens: u64 = 0;
        let mut prev_response_tokens: u64 = 0;

        while let Some(ev) = event_rx.recv().await {
            match &ev {
                LiveEvent::StateChanged { state: st, detail } => {
                    let health = match st {
                        SessionState::Listening
                        | SessionState::Responding
                        | SessionState::Ready => HealthStatus::Healthy,
                        SessionState::Reconnecting | SessionState::QuotaExceeded => {
                            HealthStatus::Degraded
                        }
                        SessionState::Error => HealthStatus::Unhealthy,
                        _ => HealthStatus::Unknown,
                    };
                    diag_fwd.set_component_health(ComponentId::Session, health, detail.as_deref());
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                LiveEvent::InputTranscript {
                    text,
                    is_final: true,
                    ..
                } if save_transcripts => {
                    let db_c = db_fwd.clone();
                    let sid = session_id_fwd.clone();
                    let txt = text.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = db_c.add_turn(&sid, "user", &txt, None);
                    })
                    .await;
                }
                LiveEvent::OutputTranscriptDelta { .. } | LiveEvent::Interrupted { .. } => {
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                    if save_transcripts && !full_text.trim().is_empty() {
                        let db_c = db_fwd.clone();
                        let sid = session_id_fwd.clone();
                        let txt = full_text.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            let _ = db_c.add_turn(&sid, "assistant", &txt, None);
                        })
                        .await;
                    }
                }
                LiveEvent::UsageUpdate { snapshot } => {
                    // Gemini Live `usageMetadata` is cumulative across a connection; if it resets
                    // after a reconnect, treat the new value as the fresh baseline.
                    let delta_in = if snapshot.prompt_tokens >= prev_prompt_tokens {
                        snapshot.prompt_tokens - prev_prompt_tokens
                    } else {
                        snapshot.prompt_tokens
                    };
                    let delta_out = if snapshot.response_tokens >= prev_response_tokens {
                        snapshot.response_tokens - prev_response_tokens
                    } else {
                        snapshot.response_tokens
                    };
                    prev_prompt_tokens = snapshot.prompt_tokens;
                    prev_response_tokens = snapshot.response_tokens;

                    quota_fwd.record_tokens(&model_fwd, delta_in, delta_out, None);
                    let merged = quota_fwd.snapshot();
                    let db_c = db_fwd.clone();
                    let merged_c = merged.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = db_c.save_usage(&merged_c);
                    })
                    .await;
                    let merged_ev = LiveEvent::UsageUpdate { snapshot: merged };
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &merged_ev);
                    let _ = on_event.send(merged_ev);

                    if let Err(limit_err) = quota_fwd.require_operation(&model_fwd) {
                        let err_ev = LiveEvent::Error {
                            error: limit_err.to_payload(),
                        };
                        let state_ev = LiveEvent::StateChanged {
                            state: SessionState::QuotaExceeded,
                            detail: Some(limit_err.to_string()),
                        };
                        let _ = app_fwd.emit_to(peer_window, "echo://live-event", &err_ev);
                        let _ = app_fwd.emit_to(peer_window, "echo://live-event", &state_ev);
                        let _ = on_event.send(err_ev);
                        let _ = on_event.send(state_ev);
                        fwd_cancel.cancel();
                        break;
                    }
                    continue;
                }
                LiveEvent::LatencyUpdate {
                    capture_ms,
                    ws_rtt_ms,
                    first_token_ms,
                } => {
                    if *capture_ms > 0.0 {
                        diag_fwd.record_capture_ms(*capture_ms);
                    }
                    if let Some(rtt) = ws_rtt_ms {
                        diag_fwd.record_ws_rtt_ms(*rtt);
                    }
                    if let Some(ft) = first_token_ms {
                        diag_fwd.record_first_token_ms(*ft);
                    }
                }
                LiveEvent::Error { error } => {
                    let msg = redact_secrets(&error.message);
                    diag_fwd.record_event(EventSeverity::Error, ComponentId::GeminiWs, &msg);
                    if error.code == "QUOTA_EXCEEDED" || error.code == "RATE_LIMITED_429" {
                        quota_fwd.trip_429(&msg);
                        quota_fwd.trip_provider_429(&provider_id_fwd, &msg);
                    }
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                _ => {}
            }

            let _ = on_event.send(ev);
        }
    });

    let mut active_guard = state.active_session.lock().await;
    *active_guard = Some(ActiveSessionRuntime {
        session_id: session_rec.id,
        cancel,
        handle: SessionDriver::Live(handle),
        paused: paused_flag,
        started_at: std::time::Instant::now(),
        provider_id: active_provider.id.clone(),
        provider_config: active_provider,
        model_id: live_model,
        event_forwarder,
    });

    info!("Live session started");
    Ok(())
}

async fn start_hybrid_session_internal(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
    peer_window: &'static str,
    on_event: Channel<LiveEvent>,
    _start_guard: tokio::sync::MutexGuard<'_, ()>,
) -> Result<(), String> {
    let is_offline = settings.processing_mode == ProcessingMode::Offline;
    let llm_cfg = resolve_active_llm_provider(&state, &settings).await?;
    if is_offline {
        if settings.offline_settings.strict_offline
            || !settings.offline_settings.allow_lan_local_endpoints
        {
            validate_strict_offline_provider(&llm_cfg).map_err(err_str)?;
        } else if !llm_cfg.kind.is_local() {
            return Err(err_str(EchoError::Configuration {
                message: format!(
                    "Offline Mode requires a local LLM provider (Ollama, LM Studio, or llama.cpp); '{}' is a cloud provider.",
                    llm_cfg.name
                ),
            }));
        }
    }

    let llm_model = if !llm_cfg.default_model.trim().is_empty() {
        llm_cfg.default_model.trim().to_string()
    } else if is_offline {
        settings
            .offline_settings
            .active_llm_model_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| settings.text_model.clone())
    } else {
        settings.text_model.clone()
    };

    state
        .quota
        .require_provider_request(&llm_cfg, &llm_model)
        .map_err(err_str)?;

    let secret = state
        .secrets
        .load_secret(&llm_cfg.secret_key_id)
        .await
        .map_err(err_str)?
        .filter(|s| !s.trim().is_empty())
        .map(SecretString::new);

    let bundle =
        build_provider_bundle_for_settings(&settings, llm_cfg.clone(), secret).map_err(err_str)?;
    let models_dir = state.resolve_models_dir(&settings);
    let stt = build_hybrid_stt_provider(&settings, &models_dir)
        .await
        .map_err(err_str)?;

    stop_audio_test(state.clone()).await?;
    stop_session_internal(&app, &state).await;

    state
        .quota
        .record_provider_session_start(&llm_cfg, &llm_model)
        .map_err(err_str)?;

    let workspace_summary = if let Some(ws_id) = settings.active_workspace_id.clone() {
        let kb = state.kb.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if is_offline {
                kb.build_offline_workspace_summary(&ws_id, None, 3500)
            } else {
                kb.build_workspace_summary(&ws_id, 3500)
            }
        })
        .await
        .ok()
        .and_then(|r| r.ok())
    } else {
        None
    };

    let db = state.db.clone();
    let mode = settings.app_mode;
    let model_id = llm_model.clone();
    let ws_id = settings.active_workspace_id.clone();
    let provider_id_for_db = llm_cfg.id.clone();
    let session_rec = tauri::async_runtime::spawn_blocking(move || {
        let fmt = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
        let now_str = time::OffsetDateTime::now_utc()
            .format(fmt)
            .unwrap_or_else(|_| "UTC".to_string());
        let title = if is_offline {
            format!("Echo Offline Session ({now_str})")
        } else {
            format!("Echo Hybrid Session ({now_str})")
        };
        db.create_session_with_provider(title, mode, model_id, ws_id, Some(provider_id_for_db))
    })
    .await
    .map_err(|e| {
        state.quota.record_session_end();
        format!("DB task failed: {e}")
    })?
    .map_err(|e| {
        state.quota.record_session_end();
        err_str(e)
    })?;

    {
        let mut sink_guard = state.latest_live_event_sink.lock().expect("sink lock");
        *sink_guard = Some(on_event.clone());
    }

    let cancel = CancellationToken::new();
    let paused_flag = Arc::new(AtomicBool::new(false));
    let (raw_audio_tx, mut raw_audio_rx) = mpsc::channel::<AudioFrame>(64);
    let (session_audio_tx, session_audio_rx) = mpsc::channel::<AudioFrame>(64);
    let (event_tx, mut event_rx) = mpsc::channel::<LiveEvent>(128);

    // Start OS audio capture (16 kHz mono PCM16, processed strictly on-device by Local STT).
    let audio_cfg = AudioCaptureConfig {
        mode: settings.audio_mode.clone(),
        system_device_id: settings.system_device_id.clone(),
        mic_device_id: settings.mic_device_id.clone(),
        chunk_ms: 40,
    };
    let backend = active_audio_backend();
    let audio_cancel = cancel.child_token();
    let audio_diag = state.diagnostics.clone();
    let audio_err_tx = event_tx.clone();
    tokio::spawn(async move {
        if let Err(e) = backend
            .start_capture(audio_cfg, raw_audio_tx, audio_cancel)
            .await
        {
            audio_diag.set_component_health(
                ComponentId::Audio,
                HealthStatus::Unhealthy,
                Some(&redact_secrets(&e.to_string())),
            );
            audio_diag.record_event(
                EventSeverity::Error,
                ComponentId::Audio,
                redact_secrets(&e.to_string()),
            );
            let _ = audio_err_tx
                .send(LiveEvent::Error {
                    error: e.to_payload(),
                })
                .await;
        }
    });

    // Hybrid audio bridge: forwards raw PCM frames strictly to local VAD/STT.
    // PRIVACY INVARIANT: NEVER calls `quota.record_audio_seconds` because zero audio is sent to cloud.
    let audio_bridge_cancel = cancel.child_token();
    tokio::spawn(async move {
        while let Some(frame) = tokio::select! {
            _ = audio_bridge_cancel.cancelled() => None,
            f = raw_audio_rx.recv() => f,
        } {
            let _ = session_audio_tx.try_send(frame);
        }
    });

    let stt_engine_id = stt.engine_id().to_string();
    let hybrid_cfg = HybridSessionConfig::from_provider_bundle(
        settings.clone(),
        stt,
        &bundle,
        llm_model.clone(),
    )
    .with_workspace_summary(workspace_summary)
    .with_generation_params(llm_cfg.temperature, llm_cfg.max_output_tokens);

    let handle =
        HybridSessionManager::start(hybrid_cfg, session_audio_rx, event_tx, cancel.clone());

    let db_fwd = state.db.clone();
    let quota_fwd = state.quota.clone();
    let diag_fwd = state.diagnostics.clone();
    let app_fwd = app.clone();
    let session_id_fwd = session_rec.id.clone();
    let model_fwd = llm_model.clone();
    let provider_id_fwd = llm_cfg.id.clone();
    let provider_cfg_fwd = llm_cfg.clone();
    let save_transcripts = settings.privacy.save_transcripts;
    let fwd_cancel = cancel.clone();

    let event_forwarder = tokio::spawn(async move {
        let mut prev_prompt_tokens: u64 = 0;
        let mut prev_response_tokens: u64 = 0;
        let mut prev_total_tokens: u64 = 0;
        let mut prev_cost_usd: f64 = 0.0;

        while let Some(ev) = event_rx.recv().await {
            match &ev {
                LiveEvent::StateChanged { state: st, detail } => {
                    let health = match st {
                        SessionState::Listening
                        | SessionState::Processing
                        | SessionState::Responding
                        | SessionState::Ready => HealthStatus::Healthy,
                        SessionState::Reconnecting | SessionState::QuotaExceeded => {
                            HealthStatus::Degraded
                        }
                        SessionState::Error => HealthStatus::Unhealthy,
                        _ => HealthStatus::Unknown,
                    };
                    diag_fwd.set_component_health(ComponentId::Session, health, detail.as_deref());
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                LiveEvent::InputTranscript {
                    text,
                    is_final: true,
                    ..
                } if save_transcripts => {
                    let db_c = db_fwd.clone();
                    let sid = session_id_fwd.clone();
                    let txt = text.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = db_c.add_turn(&sid, "user", &txt, None);
                    })
                    .await;
                }
                LiveEvent::QuestionDetected { .. }
                | LiveEvent::OutputTranscriptDelta { .. }
                | LiveEvent::Interrupted { .. } => {
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                    if save_transcripts && !full_text.trim().is_empty() {
                        let db_c = db_fwd.clone();
                        let sid = session_id_fwd.clone();
                        let txt = full_text.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            let _ = db_c.add_turn(&sid, "assistant", &txt, None);
                        })
                        .await;
                    }
                }
                LiveEvent::UsageUpdate { snapshot } => {
                    // HybridSessionManager emits cumulative session LLM token totals; convert to
                    // per-turn deltas so QuotaManager records exact per-provider LLM usage without
                    // ever counting audio seconds.
                    let delta_in = snapshot.prompt_tokens.saturating_sub(prev_prompt_tokens);
                    let delta_out = snapshot
                        .response_tokens
                        .saturating_sub(prev_response_tokens);
                    let delta_total = snapshot.total_tokens.saturating_sub(prev_total_tokens);
                    let delta_cost = (snapshot.estimated_cost_usd - prev_cost_usd).max(0.0);
                    prev_prompt_tokens = snapshot.prompt_tokens;
                    prev_response_tokens = snapshot.response_tokens;
                    prev_total_tokens = snapshot.total_tokens;
                    prev_cost_usd = snapshot.estimated_cost_usd;

                    let meta = UsageMetadata {
                        prompt_tokens: delta_in,
                        response_tokens: delta_out,
                        total_tokens: delta_total,
                        estimated_cost_usd: if delta_cost > 0.0 {
                            Some(delta_cost)
                        } else {
                            None
                        },
                        is_local_estimate: true,
                    };
                    quota_fwd.record_provider_usage(&provider_id_fwd, &meta);

                    let merged = quota_fwd.snapshot();
                    let provider_snap = quota_fwd
                        .provider_usage_snapshots()
                        .into_iter()
                        .find(|p| p.provider_id == provider_id_fwd);
                    let db_c = db_fwd.clone();
                    let merged_c = merged.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = db_c.save_usage(&merged_c);
                        if let Some(ps) = provider_snap {
                            let _ = db_c.save_provider_usage(&ps);
                        }
                    })
                    .await;

                    let merged_ev = LiveEvent::UsageUpdate { snapshot: merged };
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &merged_ev);
                    let _ = on_event.send(merged_ev);

                    if let Err(limit_err) =
                        quota_fwd.require_provider_request(&provider_cfg_fwd, &model_fwd)
                    {
                        let err_ev = LiveEvent::Error {
                            error: limit_err.to_payload(),
                        };
                        let state_ev = LiveEvent::StateChanged {
                            state: SessionState::QuotaExceeded,
                            detail: Some(limit_err.to_string()),
                        };
                        let _ = app_fwd.emit_to(peer_window, "echo://live-event", &err_ev);
                        let _ = app_fwd.emit_to(peer_window, "echo://live-event", &state_ev);
                        let _ = on_event.send(err_ev);
                        let _ = on_event.send(state_ev);
                        fwd_cancel.cancel();
                        break;
                    }
                    continue;
                }
                LiveEvent::LatencyUpdate {
                    capture_ms,
                    ws_rtt_ms,
                    first_token_ms,
                } => {
                    if *capture_ms > 0.0 {
                        diag_fwd.record_capture_ms(*capture_ms);
                    }
                    if let Some(rtt) = ws_rtt_ms {
                        diag_fwd.record_ws_rtt_ms(*rtt);
                    }
                    if let Some(ft) = first_token_ms {
                        diag_fwd.record_first_token_ms(*ft);
                    }
                }
                LiveEvent::Warning { code, message } => {
                    let clean = redact_secrets(message);
                    let component = if code.contains("STT") {
                        ComponentId::Audio
                    } else {
                        ComponentId::Session
                    };
                    diag_fwd.record_event(
                        EventSeverity::Warn,
                        component,
                        format!("[{code}] {clean}"),
                    );
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                LiveEvent::Error { error } => {
                    let msg = redact_secrets(&error.message);
                    diag_fwd.record_event(EventSeverity::Error, ComponentId::Session, &msg);
                    if error.code == "QUOTA_EXCEEDED" || error.code == "RATE_LIMITED_429" {
                        quota_fwd.trip_provider_429(&provider_id_fwd, &msg);
                        if provider_cfg_fwd.kind == ProviderKind::Gemini {
                            quota_fwd.trip_429(&msg);
                        }
                        if let Some(provider_snap) = quota_fwd
                            .provider_usage_snapshots()
                            .into_iter()
                            .find(|p| p.provider_id == provider_id_fwd)
                        {
                            let db_c = db_fwd.clone();
                            let _ = tauri::async_runtime::spawn_blocking(move || {
                                let _ = db_c.save_provider_usage(&provider_snap);
                            })
                            .await;
                        }
                    }
                    let _ = app_fwd.emit_to(peer_window, "echo://live-event", &ev);
                }
                _ => {}
            }

            let _ = on_event.send(ev);
        }
    });

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Session,
        format!(
            "Hybrid session started (local STT: {stt_engine_id}, LLM provider: {}, model: {llm_model})",
            llm_cfg.id
        ),
    );

    let mut active_guard = state.active_session.lock().await;
    *active_guard = Some(ActiveSessionRuntime {
        session_id: session_rec.id,
        cancel,
        handle: SessionDriver::Hybrid(handle),
        paused: paused_flag,
        started_at: std::time::Instant::now(),
        provider_id: llm_cfg.id.clone(),
        provider_config: llm_cfg,
        model_id: llm_model,
        event_forwarder,
    });

    info!("Hybrid session started (Local STT + Cloud/Text LLM)");
    Ok(())
}

pub async fn stop_session_internal(app: &AppHandle, state: &AppState) {
    let runtime = {
        let mut guard = state.active_session.lock().await;
        guard.take()
    };

    if let Some(rt) = runtime {
        let duration_secs = rt.started_at.elapsed().as_secs();
        rt.cancel.cancel();
        rt.handle.stop().await;
        let _ = rt.event_forwarder.await;
        state.quota.record_session_end();
        let snap = state.quota.snapshot();

        let db = state.db.clone();
        let sid = rt.session_id.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = db.finish_session(&sid, duration_secs, snap.total_tokens);
            let _ = db.save_usage(&snap);
        })
        .await;

        let stopped_ev = LiveEvent::StateChanged {
            state: SessionState::Stopped,
            detail: None,
        };
        dispatch_live_event(app, state, stopped_ev);
        info!(session_id = %rt.session_id, duration_secs, "Live session stopped cleanly");
    }
}

#[tauri::command]
pub async fn pause_session(state: State<'_, AppState>) -> Result<(), String> {
    let guard = state.active_session.lock().await;
    if let Some(rt) = guard.as_ref() {
        rt.paused.store(true, Ordering::Relaxed);
        rt.handle.pause().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn resume_session(state: State<'_, AppState>) -> Result<(), String> {
    let guard = state.active_session.lock().await;
    if let Some(rt) = guard.as_ref() {
        rt.paused.store(false, Ordering::Relaxed);
        rt.handle.resume().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn stop_session(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _start_guard = state.session_start_lock.lock().await;
    stop_session_internal(&app, &state).await;
    Ok(())
}

#[tauri::command]
pub async fn answer_now(state: State<'_, AppState>) -> Result<(), String> {
    let guard = state.active_session.lock().await;
    if let Some(rt) = guard.as_ref() {
        if rt.handle.is_hybrid() {
            state
                .quota
                .require_provider_request(&rt.provider_config, &rt.model_id)
                .map_err(err_str)?;
        } else {
            state
                .quota
                .require_operation(&rt.model_id)
                .map_err(err_str)?;
            state.quota.record_request();
        }
        rt.handle.answer_now(None).await;
        Ok(())
    } else {
        Err(err_str(EchoError::Configuration {
            message: "No active live session. Click Start Listening first.".to_string(),
        }))
    }
}

#[tauri::command]
pub async fn send_text_query(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
) -> Result<(), String> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return Ok(());
    }

    // If a Live or Hybrid session is active, route directly through the active session driver
    {
        let guard = state.active_session.lock().await;
        if let Some(rt) = guard.as_ref() {
            if rt.handle.is_hybrid() {
                state
                    .quota
                    .require_provider_request(&rt.provider_config, &rt.model_id)
                    .map_err(err_str)?;
            } else {
                state
                    .quota
                    .require_operation(&rt.model_id)
                    .map_err(err_str)?;
                state.quota.record_request();
            }
            rt.handle.send_text(trimmed).await;
            return Ok(());
        }
    }

    // Otherwise execute via the active multi-provider LLM adapter
    let settings = state.settings_snapshot();
    let is_offline = settings.processing_mode == ProcessingMode::Offline;
    let cfg = resolve_active_llm_provider(&state, &settings).await?;
    enforce_text_query_privacy(&settings, &cfg).map_err(err_str)?;
    let model = if !cfg.default_model.trim().is_empty() {
        cfg.default_model.trim().to_string()
    } else {
        settings.text_model.clone()
    };

    state
        .quota
        .require_provider_request(&cfg, &model)
        .map_err(err_str)?;

    let secret = state
        .secrets
        .load_secret(&cfg.secret_key_id)
        .await
        .map_err(err_str)?
        .filter(|s| !s.trim().is_empty())
        .map(SecretString::new);

    let bundle =
        build_provider_bundle_for_settings(&settings, cfg.clone(), secret).map_err(err_str)?;

    let ws_summary = if let Some(ws_id) = settings.active_workspace_id.clone() {
        let kb = state.kb.clone();
        let query_text = trimmed.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if is_offline {
                kb.build_offline_workspace_summary(&ws_id, Some(&query_text), 3500)
            } else {
                kb.build_workspace_summary(&ws_id, 3500)
            }
        })
        .await
        .ok()
        .and_then(|r| r.ok())
    } else {
        None
    };

    let sys_prompt = SystemPromptBuilder::build(&PromptContext {
        app_mode: echo_core::AppMode::TextAssistant,
        answer_profile: settings.answer_profile,
        language: settings.response_language.clone(),
        custom_instructions: settings.custom_instructions.clone(),
        domain_topic: settings.domain_topic.clone(),
        workspace_summary: ws_summary,
        conversation_topic: None,
    });

    let req = TextGenerationRequest {
        model,
        system_instruction: Some(sys_prompt),
        messages: vec![ChatMessage::text(ChatRole::User, trimmed.clone())],
        temperature: cfg.temperature,
        max_output_tokens: cfg.max_output_tokens,
    };

    let turn_id = uuid::Uuid::new_v4().to_string();
    dispatch_live_event(
        &app,
        &state,
        LiveEvent::QuestionDetected {
            turn_id: turn_id.clone(),
            question: trimmed,
        },
    );
    dispatch_live_event(
        &app,
        &state,
        LiveEvent::StateChanged {
            state: SessionState::Responding,
            detail: None,
        },
    );

    let (delta_tx, mut delta_rx) = mpsc::channel::<StreamingResponse>(64);
    let cancel = CancellationToken::new();
    let app_fwd = app.clone();
    let tid_fwd = turn_id.clone();
    let fwd_task = tokio::spawn(async move {
        while let Some(chunk) = delta_rx.recv().await {
            if !chunk.delta.is_empty() {
                let ev = LiveEvent::OutputTranscriptDelta {
                    turn_id: tid_fwd.clone(),
                    delta: chunk.delta,
                };
                let _ = app_fwd.emit("echo://live-event", &ev);
            }
        }
    });

    match bundle.text.stream_text(req, delta_tx, cancel).await {
        Ok(output) => {
            let _ = fwd_task.await;
            let usage = output.usage.unwrap_or(UsageMetadata {
                is_local_estimate: true,
                ..Default::default()
            });
            state.quota.record_provider_usage(&cfg.id, &usage);

            let snap = state.quota.snapshot();
            let provider_snap = state
                .quota
                .provider_usage_snapshots()
                .into_iter()
                .find(|p| p.provider_id == cfg.id);
            let db = state.db.clone();
            let snap_c = snap.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let _ = db.save_usage(&snap_c);
                if let Some(ps) = provider_snap {
                    let _ = db.save_provider_usage(&ps);
                }
            })
            .await;

            dispatch_live_event(
                &app,
                &state,
                LiveEvent::OutputTurnComplete {
                    turn_id,
                    full_text: output.full_text,
                },
            );
            dispatch_live_event(&app, &state, LiveEvent::UsageUpdate { snapshot: snap });
            dispatch_live_event(
                &app,
                &state,
                LiveEvent::StateChanged {
                    state: SessionState::Idle,
                    detail: None,
                },
            );
            Ok(())
        }
        Err(e) => {
            let _ = fwd_task.await;
            let clean = redact_secrets(&e.to_string());
            if matches!(
                e,
                EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
            ) {
                state.quota.trip_provider_429(&cfg.id, &clean);
                if cfg.kind == ProviderKind::Gemini {
                    state.quota.trip_429(&clean);
                }
                persist_provider_usage(&state, &cfg.id).await;
            }
            dispatch_live_event(
                &app,
                &state,
                LiveEvent::Error {
                    error: e.to_payload(),
                },
            );
            dispatch_live_event(
                &app,
                &state,
                LiveEvent::StateChanged {
                    state: SessionState::Error,
                    detail: None,
                },
            );
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn clear_context(state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut thumb = state.last_screen_thumb.lock().expect("thumb lock");
        *thumb = None;
    }
    let guard = state.active_session.lock().await;
    if let Some(rt) = guard.as_ref() {
        if rt.handle.is_hybrid() {
            rt.handle.clear_context().await;
        } else {
            state
                .quota
                .require_operation(&rt.model_id)
                .map_err(err_str)?;
            state.quota.record_request();
            rt.handle.clear_context().await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn list_models() -> Result<Vec<ModelInfo>, String> {
    Ok(verified_model_catalog())
}

#[tauri::command]
pub async fn get_usage_snapshot(state: State<'_, AppState>) -> Result<UsageSnapshot, String> {
    Ok(state.quota.snapshot())
}

#[tauri::command]
pub async fn reset_daily_usage(
    window: Window,
    state: State<'_, AppState>,
) -> Result<UsageSnapshot, String> {
    require_main_window(&window)?;
    state.quota.reset_counters();
    let snap = state.quota.snapshot();
    let db = state.db.clone();
    let snap_c = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = db.save_usage(&snap_c);
        let _ = db.clear_provider_usage();
    })
    .await;
    Ok(snap)
}

#[tauri::command]
pub async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<SessionRecord>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.list_sessions(200))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_session_turns(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<ConversationTurn>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_session_turns(&session_id))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)
}

#[tauri::command]
pub async fn delete_session(
    window: Window,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.delete_session(&session_id))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)
}

#[tauri::command]
pub async fn export_session_markdown(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<String, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.export_session_markdown(&session_id))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)
}

#[tauri::command]
pub async fn list_workspaces(state: State<'_, AppState>) -> Result<Vec<WorkspaceDto>, String> {
    let kb = state.kb.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let workspaces = kb.list_workspaces()?;
        let mut out = Vec::with_capacity(workspaces.len());
        for ws in workspaces {
            let docs = kb.list_documents(&ws.id)?;
            out.push(WorkspaceDto {
                id: ws.id,
                name: ws.name,
                description: ws.description,
                created_at: ws.created_at,
                document_count: docs.len(),
            });
        }
        Ok::<_, EchoError>(out)
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

#[tauri::command]
pub async fn create_workspace(
    window: Window,
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> Result<WorkspaceDto, String> {
    require_main_window(&window)?;
    let kb = state.kb.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ws = kb.create_workspace(name, None, description)?;
        Ok::<_, EchoError>(WorkspaceDto {
            id: ws.id,
            name: ws.name,
            description: ws.description,
            created_at: ws.created_at,
            document_count: 0,
        })
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

#[tauri::command]
pub async fn delete_workspace(
    window: Window,
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let is_offline = state.settings_snapshot().processing_mode == ProcessingMode::Offline;
    let deleter = if is_offline {
        None
    } else {
        state
            .secrets
            .load_api_key()
            .await
            .ok()
            .flatten()
            .map(|k| GeminiRemoteDeleter {
                api_key: SecretString::new(k),
            })
    };
    state
        .kb
        .delete_workspace(
            &workspace_id,
            deleter.as_ref().map(|d| d as &dyn RemoteFileDeleter),
        )
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn list_documents(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<WorkspaceDocumentDto>, String> {
    let kb = state.kb.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let docs = kb.list_documents(&workspace_id)?;
        Ok::<_, EchoError>(
            docs.into_iter()
                .map(|d| WorkspaceDocumentDto {
                    id: d.id,
                    workspace_id: d.workspace_id,
                    filename: d.title,
                    mime_type: d.kind.as_str().to_string(),
                    size_bytes: d.size_bytes,
                    files_api_uri: d.gemini_file_uri,
                    status: if d.extracted_text.is_some() {
                        "indexed_local".to_string()
                    } else {
                        "stored".to_string()
                    },
                    created_at: d.created_at,
                })
                .collect(),
        )
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)
}

#[tauri::command]
pub async fn upload_document(
    window: Window,
    state: State<'_, AppState>,
    workspace_id: String,
    filename: String,
    mime_type: String,
    bytes: Vec<u8>,
) -> Result<WorkspaceDocumentDto, String> {
    require_main_window(&window)?;
    if bytes.len() as u64 > MAX_LOCAL_EXTRACT_BYTES {
        return Err(err_str(EchoError::Configuration {
            message: format!(
                "Uploaded document exceeds max allowed size ({} bytes).",
                MAX_LOCAL_EXTRACT_BYTES
            ),
        }));
    }

    let safe_name = sanitize_upload_filename(&filename)?;
    let kb = state.kb.clone();
    let cache_dir = state.kb_cache_dir.clone();

    let doc = tauri::async_runtime::spawn_blocking(move || {
        let kind = DocumentKind::infer_from_path(std::path::Path::new(&safe_name));
        std::fs::create_dir_all(&cache_dir).map_err(|e| EchoError::Storage {
            message: format!("Failed to create KB cache directory: {e}"),
        })?;
        let tmp_path = cache_dir.join(format!("{}_{}", uuid::Uuid::new_v4(), safe_name));
        std::fs::write(&tmp_path, &bytes).map_err(|e| EchoError::Storage {
            message: format!("Failed to write uploaded document: {e}"),
        })?;
        let extracted = knowledge_base::extract_text_from_file(&tmp_path, kind)
            .ok()
            .flatten();
        kb.insert_document(
            &workspace_id,
            safe_name,
            kind,
            None,
            Some(tmp_path.to_string_lossy().to_string()),
            bytes.len() as u64,
            extracted,
        )
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

    let _ = mime_type;
    Ok(WorkspaceDocumentDto {
        id: doc.id,
        workspace_id: doc.workspace_id,
        filename: doc.title,
        mime_type: doc.kind.as_str().to_string(),
        size_bytes: doc.size_bytes,
        files_api_uri: doc.gemini_file_uri,
        status: if doc.extracted_text.is_some() {
            "indexed_local".to_string()
        } else {
            "stored".to_string()
        },
        created_at: doc.created_at,
    })
}

#[tauri::command]
pub async fn delete_document(
    window: Window,
    state: State<'_, AppState>,
    document_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let is_offline = state.settings_snapshot().processing_mode == ProcessingMode::Offline;
    let deleter = if is_offline {
        None
    } else {
        state
            .secrets
            .load_api_key()
            .await
            .ok()
            .flatten()
            .map(|k| GeminiRemoteDeleter {
                api_key: SecretString::new(k),
            })
    };
    state
        .kb
        .delete_document(
            &document_id,
            deleter.as_ref().map(|d| d as &dyn RemoteFileDeleter),
        )
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn list_screen_targets() -> Result<Vec<ScreenTargetDto>, String> {
    let targets = screen_capture::list_targets().await.map_err(err_str)?;
    Ok(targets
        .into_iter()
        .map(|t| {
            let (prefix, kind) = match t.kind {
                CaptureTargetKind::Monitor => ("monitor", "display"),
                CaptureTargetKind::Window => ("window", "window"),
            };
            ScreenTargetDto {
                id: format!("{prefix}:{}", t.id),
                name: t.name,
                kind: kind.to_string(),
                width: t.width,
                height: t.height,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn capture_screen_now(
    app: AppHandle,
    state: State<'_, AppState>,
    target_id: Option<String>,
) -> Result<CaptureNowResult, String> {
    let settings = state.settings_snapshot();
    enforce_screen_capture_privacy(&settings).map_err(err_str)?;

    let target = match target_id.as_deref() {
        Some(s) if s.starts_with("window:") => {
            let id = s.trim_start_matches("window:").parse::<u32>().unwrap_or(0);
            CaptureTarget::Window { id }
        }
        Some(s) if s.starts_with("monitor:") => {
            let id = s.trim_start_matches("monitor:").parse::<u32>().unwrap_or(0);
            CaptureTarget::Monitor { id }
        }
        _ => CaptureTarget::PrimaryMonitor,
    };

    let frame = screen_capture::capture_frame(&settings.screen_capture, &target, None, true)
        .await
        .map_err(err_str)?;

    let bytes_len = frame.jpeg_bytes.len();
    let width = frame.width;
    let height = frame.height;

    let should_send = {
        let mut prev_guard = state.last_screen_thumb.lock().expect("thumb lock");
        let (changed, _) = screen_capture::should_send_frame(
            prev_guard.as_deref(),
            &frame.luma_thumb,
            settings.screen_capture.change_threshold,
        );
        if changed {
            *prev_guard = Some(frame.luma_thumb);
        }
        changed
    };

    if should_send {
        let active_rt_info = {
            let guard = state.active_session.lock().await;
            guard
                .as_ref()
                .map(|rt| (rt.model_id.clone(), rt.handle.is_hybrid()))
        };

        if let Some((live_model, false)) = active_rt_info {
            state
                .quota
                .require_operation(&live_model)
                .map_err(err_str)?;
            state.quota.record_image_frames(&live_model, 1);
            let guard = state.active_session.lock().await;
            if let Some(rt) = guard.as_ref() {
                rt.handle.send_screen_frame(frame.jpeg_bytes).await;
            }
        } else if settings.processing_mode == ProcessingMode::Hybrid {
            // Opt-in Hybrid vision analysis (`hybrid_send_images == true` verified above).
            let vision_cfg = resolve_active_vision_provider(&state, &settings).await?;
            let vision_model = if !vision_cfg.default_model.trim().is_empty() {
                vision_cfg.default_model.trim().to_string()
            } else {
                settings.text_model.clone()
            };
            state
                .quota
                .require_provider_request(&vision_cfg, &vision_model)
                .map_err(err_str)?;

            let secret = state
                .secrets
                .load_secret(&vision_cfg.secret_key_id)
                .await
                .map_err(err_str)?
                .filter(|s| !s.trim().is_empty())
                .map(SecretString::new);
            let bundle =
                ai_providers::build_provider_bundle(vision_cfg.clone(), secret).map_err(err_str)?;
            let vision = bundle.vision.ok_or_else(|| {
                err_str(EchoError::Configuration {
                    message: format!(
                        "Active provider '{}' does not support vision image analysis.",
                        vision_cfg.name
                    ),
                })
            })?;

            let sys_prompt = SystemPromptBuilder::build(&PromptContext {
                app_mode: echo_core::AppMode::ScreenAssistant,
                answer_profile: settings.answer_profile,
                language: settings.response_language.clone(),
                custom_instructions: settings.custom_instructions.clone(),
                domain_topic: settings.domain_topic.clone(),
                workspace_summary: None,
                conversation_topic: None,
            });
            let b64 = base64::engine::general_purpose::STANDARD.encode(&frame.jpeg_bytes);
            let turn_id = uuid::Uuid::new_v4().to_string();

            dispatch_live_event(
                &app,
                &state,
                LiveEvent::StateChanged {
                    state: SessionState::Responding,
                    detail: None,
                },
            );

            match vision
                .analyze_image(
                    &vision_model,
                    "Analyze this captured screen context concisely and answer any visible question.",
                    "image/jpeg",
                    &b64,
                    Some(&sys_prompt),
                    CancellationToken::new(),
                )
                .await
            {
                Ok(output) => {
                    state.quota.record_image_frames(&vision_model, 1);
                    let usage = output.usage.unwrap_or(UsageMetadata {
                        is_local_estimate: true,
                        ..Default::default()
                    });
                    state.quota.record_provider_usage(&vision_cfg.id, &usage);
                    let snap = state.quota.snapshot();
                    let provider_snap = state
                        .quota
                        .provider_usage_snapshots()
                        .into_iter()
                        .find(|p| p.provider_id == vision_cfg.id);
                    let db = state.db.clone();
                    let snap_c = snap.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = db.save_usage(&snap_c);
                        if let Some(ps) = provider_snap {
                            let _ = db.save_provider_usage(&ps);
                        }
                    })
                    .await;

                    dispatch_live_event(
                        &app,
                        &state,
                        LiveEvent::OutputTurnComplete {
                            turn_id,
                            full_text: output.full_text,
                        },
                    );
                    dispatch_live_event(&app, &state, LiveEvent::UsageUpdate { snapshot: snap });
                    let next_state = if active_rt_info.is_some() {
                        SessionState::Listening
                    } else {
                        SessionState::Idle
                    };
                    dispatch_live_event(
                        &app,
                        &state,
                        LiveEvent::StateChanged {
                            state: next_state,
                            detail: None,
                        },
                    );
                }
                Err(e) => {
                    let clean = redact_secrets(&e.to_string());
                    if matches!(
                        e,
                        EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
                    ) {
                        state.quota.trip_provider_429(&vision_cfg.id, &clean);
                        if vision_cfg.kind == ProviderKind::Gemini {
                            state.quota.trip_429(&clean);
                        }
                        persist_provider_usage(&state, &vision_cfg.id).await;
                    }
                    dispatch_live_event(
                        &app,
                        &state,
                        LiveEvent::Error {
                            error: e.to_payload(),
                        },
                    );
                    return Err(err_str(e));
                }
            }
        } else if settings.screen_capture.enabled {
            state
                .quota
                .require_operation(&settings.text_model)
                .map_err(err_str)?;

            if let Ok(Some(key)) = state.secrets.load_api_key().await {
                state.quota.record_request();
                state.quota.record_image_frames(&settings.text_model, 1);

                let sys_prompt = SystemPromptBuilder::build(&PromptContext {
                    app_mode: echo_core::AppMode::ScreenAssistant,
                    answer_profile: settings.answer_profile,
                    language: settings.response_language.clone(),
                    custom_instructions: settings.custom_instructions.clone(),
                    domain_topic: settings.domain_topic.clone(),
                    workspace_summary: None,
                    conversation_topic: None,
                });

                let b64 = base64::engine::general_purpose::STANDARD.encode(&frame.jpeg_bytes);
                let client = GeminiRestClient::new(SecretString::new(key)).map_err(err_str)?;
                let req = GenerateContentRequest {
                    contents: vec![RestContent {
                        role: Some("user".to_string()),
                        parts: vec![
                            ContentPart::text(
                                "Analyze this captured screen context concisely and answer any visible question.",
                            ),
                            ContentPart {
                                text: None,
                                inline_data: Some(InlineDataPart {
                                    mime_type: "image/jpeg".to_string(),
                                    data: b64,
                                }),
                                file_data: None,
                            },
                        ],
                    }],
                    system_instruction: Some(RestContent {
                        role: None,
                        parts: vec![ContentPart::text(sys_prompt)],
                    }),
                };

                let turn_id = uuid::Uuid::new_v4().to_string();
                dispatch_live_event(
                    &app,
                    &state,
                    LiveEvent::StateChanged {
                        state: SessionState::Responding,
                        detail: None,
                    },
                );
                let (tx, mut rx) = mpsc::channel::<String>(32);
                let app_c = app.clone();
                let tid_c = turn_id.clone();
                let fwd = tokio::spawn(async move {
                    while let Some(delta) = rx.recv().await {
                        let ev = LiveEvent::OutputTranscriptDelta {
                            turn_id: tid_c.clone(),
                            delta,
                        };
                        let _ = app_c.emit("echo://live-event", &ev);
                    }
                });

                match client
                    .stream_generate_content(
                        &settings.text_model,
                        &req,
                        tx,
                        CancellationToken::new(),
                    )
                    .await
                {
                    Ok(full_text) => {
                        let _ = fwd.await;
                        let snap = state.quota.snapshot();
                        let db = state.db.clone();
                        let snap_c = snap.clone();
                        let _ =
                            tauri::async_runtime::spawn_blocking(move || db.save_usage(&snap_c))
                                .await;
                        dispatch_live_event(
                            &app,
                            &state,
                            LiveEvent::OutputTurnComplete { turn_id, full_text },
                        );
                        dispatch_live_event(
                            &app,
                            &state,
                            LiveEvent::UsageUpdate { snapshot: snap },
                        );
                        dispatch_live_event(
                            &app,
                            &state,
                            LiveEvent::StateChanged {
                                state: SessionState::Idle,
                                detail: None,
                            },
                        );
                    }
                    Err(e) => {
                        let _ = fwd.await;
                        if matches!(
                            e,
                            EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
                        ) {
                            state.quota.trip_429(redact_secrets(&e.to_string()));
                        }
                        dispatch_live_event(
                            &app,
                            &state,
                            LiveEvent::Error {
                                error: e.to_payload(),
                            },
                        );
                        return Err(err_str(e));
                    }
                }
            }
        }
    }

    Ok(CaptureNowResult {
        width,
        height,
        bytes_len,
    })
}

#[tauri::command]
pub async fn get_diagnostics(state: State<'_, AppState>) -> Result<DiagnosticsSnapshotDto, String> {
    let report = state.diagnostics.snapshot_report();
    let components = report
        .components
        .into_iter()
        .map(|(cid, health)| {
            let status = match health.status {
                HealthStatus::Healthy => "ok",
                HealthStatus::Degraded => "degraded",
                HealthStatus::Unhealthy => "error",
                HealthStatus::Unknown | HealthStatus::Disabled => "idle",
            };
            ComponentHealthDto {
                name: format!("{cid:?}"),
                status: status.to_string(),
                detail: health.detail.unwrap_or_else(|| "Ready".to_string()),
            }
        })
        .collect();

    let logs = report
        .recent_events
        .into_iter()
        .map(|e| DiagnosticLogEntryDto {
            timestamp: e.timestamp,
            level: match e.severity {
                EventSeverity::Info => "info".to_string(),
                EventSeverity::Warn => "warn".to_string(),
                EventSeverity::Error => "error".to_string(),
            },
            component: format!("{:?}", e.component),
            message: e.message,
        })
        .collect();

    Ok(DiagnosticsSnapshotDto {
        components,
        capture_latency_ms: report.latency.capture_ms_avg,
        ws_rtt_ms: report.latency.ws_rtt_ms_avg,
        first_token_ms: report.latency.first_token_ms_avg,
        dropped_audio_frames: 0,
        logs,
        platform: format!("{}/{}", report.os, report.arch),
        app_version: report.app_version,
    })
}

#[tauri::command]
pub async fn export_diagnostics(
    window: Window,
    state: State<'_, AppState>,
) -> Result<String, String> {
    require_main_window(&window)?;
    state
        .diagnostics
        .export_anonymized_report()
        .map_err(err_str)
}

#[tauri::command]
pub async fn run_connection_test(
    state: State<'_, AppState>,
) -> Result<ConnectionTestResult, String> {
    let settings = state.settings_snapshot();
    if let Some(blocked) = offline_connection_test_block(&settings) {
        return Ok(blocked);
    }
    let check = verify_api_key(state, None).await?;
    Ok(ConnectionTestResult {
        ok: check.valid,
        latency_ms: check.latency_ms.unwrap_or(0),
        message: check.message,
    })
}

#[tauri::command]
pub async fn toggle_overlay(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not configured".to_string())?;
    let visible = win.is_visible().unwrap_or(false);
    if visible {
        win.hide().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        Ok(true)
    }
}

#[tauri::command]
pub async fn update_overlay_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    overlay: OverlaySettings,
) -> Result<OverlaySettings, String> {
    if let Some(win) = app.get_webview_window("overlay") {
        if let Err(e) = win.set_always_on_top(overlay.always_on_top) {
            warn!("Overlay always_on_top unsupported on current window manager: {e}");
        }
        let _ = win.set_size(tauri::LogicalSize::new(overlay.width, overlay.height));
        if let (Some(x), Some(y)) = (overlay.x, overlay.y) {
            let _ = win.set_position(tauri::LogicalPosition::new(x, y));
        }
    }

    let mut next_settings = state.settings_snapshot();
    next_settings.overlay = overlay.clone();
    let db = state.db.clone();
    let to_save = next_settings.clone();
    tauri::async_runtime::spawn_blocking(move || db.save_settings(&to_save))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;
    {
        let mut guard = state.settings.lock().expect("settings lock");
        *guard = next_settings;
    }
    Ok(overlay)
}

#[tauri::command]
pub async fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderSummaryDto>, String> {
    let db = state.db.clone();
    let providers = tauri::async_runtime::spawn_blocking(move || db.list_providers())
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    let mut summaries = Vec::with_capacity(providers.len());
    for cfg in providers {
        summaries.push(build_provider_summary(&state, cfg).await);
    }
    Ok(summaries)
}

#[tauri::command]
pub async fn save_provider(
    window: Window,
    state: State<'_, AppState>,
    config: ProviderConfig,
    api_key: Option<String>,
) -> Result<ProviderSummaryDto, String> {
    require_main_window(&window)?;
    let normalized = normalize_provider_config(config).map_err(err_str)?;

    if let Some(raw_key) = api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        state
            .secrets
            .save_secret(&normalized.secret_key_id, raw_key)
            .await
            .map_err(err_str)?;
        let masked = mask_api_key(raw_key);
        state.diagnostics.set_component_health(
            ComponentId::SecureStorage,
            HealthStatus::Healthy,
            Some("Provider secret stored in OS keyring"),
        );
        state.diagnostics.record_event(
            EventSeverity::Info,
            ComponentId::SecureStorage,
            format!("Provider '{}' secret updated ({masked})", normalized.id),
        );
    }

    let db = state.db.clone();
    let cfg_to_save = normalized.clone();
    tauri::async_runtime::spawn_blocking(move || db.upsert_provider(&cfg_to_save))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Database,
        format!("Saved AI provider '{}'", normalized.id),
    );

    Ok(build_provider_summary(&state, normalized).await)
}

#[tauri::command]
pub async fn delete_provider(
    window: Window,
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    if provider_id == DEFAULT_GEMINI_PROVIDER_ID {
        return Err(err_str(EchoError::Configuration {
            message: format!("Built-in provider '{DEFAULT_GEMINI_PROVIDER_ID}' cannot be deleted."),
        }));
    }

    let db = state.db.clone();
    let pid_lookup = provider_id.clone();
    let existing = tauri::async_runtime::spawn_blocking(move || db.get_provider(&pid_lookup))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    if let Some(cfg) = existing
        && cfg.secret_key_id != DEFAULT_GEMINI_SECRET_KEY_ID
    {
        state
            .secrets
            .delete_secret(&cfg.secret_key_id)
            .await
            .map_err(err_str)?;
    }

    let db = state.db.clone();
    let pid_delete = provider_id.clone();
    tauri::async_runtime::spawn_blocking(move || db.delete_provider(&pid_delete))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    let mut next_settings = state.settings_snapshot();
    let mut settings_changed = false;
    if next_settings.active_llm_provider_id.as_deref() == Some(provider_id.as_str()) {
        next_settings.active_llm_provider_id = Some(DEFAULT_GEMINI_PROVIDER_ID.to_string());
        settings_changed = true;
    }
    if next_settings.active_vision_provider_id.as_deref() == Some(provider_id.as_str()) {
        next_settings.active_vision_provider_id = None;
        settings_changed = true;
    }
    if settings_changed {
        let db = state.db.clone();
        let to_save = next_settings.clone();
        tauri::async_runtime::spawn_blocking(move || db.save_settings(&to_save))
            .await
            .map_err(|e| format!("DB task failed: {e}"))?
            .map_err(err_str)?;
        let mut guard = state.settings.lock().expect("settings lock");
        *guard = next_settings;
    }

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Database,
        format!("Deleted AI provider '{provider_id}'"),
    );
    Ok(())
}

#[tauri::command]
pub async fn set_provider_enabled(
    window: Window,
    state: State<'_, AppState>,
    provider_id: String,
    enabled: bool,
) -> Result<ProviderSummaryDto, String> {
    require_main_window(&window)?;
    let db = state.db.clone();
    let pid = provider_id.clone();
    let updated = tauri::async_runtime::spawn_blocking(move || {
        let mut cfg = db
            .get_provider(&pid)?
            .ok_or_else(|| EchoError::Configuration {
                message: format!("Provider '{pid}' not found."),
            })?;
        cfg.enabled = enabled;
        db.upsert_provider(&cfg)?;
        Ok::<_, EchoError>(cfg)
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

    Ok(build_provider_summary(&state, updated).await)
}

#[tauri::command]
pub async fn test_provider_connection(
    window: Window,
    state: State<'_, AppState>,
    provider_id: String,
    api_key: Option<String>,
) -> Result<ProviderHealth, String> {
    require_main_window(&window)?;
    let db = state.db.clone();
    let pid = provider_id.clone();
    let cfg = tauri::async_runtime::spawn_blocking(move || {
        db.get_provider(&pid)?
            .ok_or_else(|| EchoError::Configuration {
                message: format!("Provider '{pid}' not found."),
            })
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

    let settings = state.settings_snapshot();
    enforce_text_query_privacy(&settings, &cfg).map_err(err_str)?;

    let checked_at = time::OffsetDateTime::now_utc().unix_timestamp();

    if is_provider_halted(&state, &cfg) {
        return Ok(ProviderHealth {
            provider_id: cfg.id,
            status: ProviderHealthStatus::Degraded,
            latency_ms: None,
            message: "Provider halted after HTTP 429 rate/quota limit. Reset halt in Usage view before re-checking."
                .to_string(),
            checked_at,
        });
    }

    if !cfg.enabled {
        return Ok(ProviderHealth {
            provider_id: cfg.id,
            status: ProviderHealthStatus::Disabled,
            latency_ms: None,
            message: "Provider is disabled. Enable it before testing connection.".to_string(),
            checked_at,
        });
    }

    if cfg.kind == ProviderKind::OpenAiCompatible && cfg.effective_base_url().is_none() {
        return Err(err_str(EchoError::Configuration {
            message: "OpenAI-Compatible providers require an explicit base URL.".to_string(),
        }));
    }
    if let Some(url) = cfg.effective_base_url() {
        validate_provider_base_url(url, cfg.kind).map_err(err_str)?;
    }

    let raw_key_opt = match api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(override_key) => Some(override_key.to_string()),
        None => state
            .secrets
            .load_secret(&cfg.secret_key_id)
            .await
            .map_err(err_str)?
            .filter(|k| !k.trim().is_empty()),
    };

    let started = std::time::Instant::now();
    let bundle = match build_provider_bundle_for_settings(
        &settings,
        cfg.clone(),
        raw_key_opt.clone().map(SecretString::new),
    ) {
        Ok(b) => b,
        Err(e) => {
            let clean = redact_with_raw_secret(&e.to_string(), raw_key_opt.as_deref());
            return Ok(ProviderHealth {
                provider_id: cfg.id,
                status: ProviderHealthStatus::Unhealthy,
                latency_ms: Some(started.elapsed().as_millis() as u64),
                message: clean,
                checked_at,
            });
        }
    };

    match bundle.ai.health_check().await {
        Ok(mut health) => {
            health.message = redact_with_raw_secret(&health.message, raw_key_opt.as_deref());
            state.diagnostics.record_event(
                EventSeverity::Info,
                ComponentId::GeminiWs,
                format!("Provider '{}' health check passed", cfg.id),
            );
            Ok(health)
        }
        Err(e) => {
            let clean = redact_with_raw_secret(&e.to_string(), raw_key_opt.as_deref());
            if matches!(
                e,
                EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
            ) {
                state.quota.trip_provider_429(&cfg.id, &clean);
                if cfg.kind == ProviderKind::Gemini {
                    state.quota.trip_429(&clean);
                }
                persist_provider_usage(&state, &cfg.id).await;
            }
            state.diagnostics.record_event(
                EventSeverity::Warn,
                ComponentId::GeminiWs,
                format!("Provider '{}' health check failed: {clean}", cfg.id),
            );
            Ok(ProviderHealth {
                provider_id: cfg.id,
                status: ProviderHealthStatus::Unhealthy,
                latency_ms: Some(started.elapsed().as_millis() as u64),
                message: clean,
                checked_at,
            })
        }
    }
}

#[tauri::command]
pub async fn discover_provider_models(
    window: Window,
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<DiscoveredModel>, String> {
    require_main_window(&window)?;
    let db = state.db.clone();
    let pid = provider_id.clone();
    let cfg = tauri::async_runtime::spawn_blocking(move || {
        db.get_provider(&pid)?
            .ok_or_else(|| EchoError::Configuration {
                message: format!("Provider '{pid}' not found."),
            })
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

    let settings = state.settings_snapshot();
    enforce_text_query_privacy(&settings, &cfg).map_err(err_str)?;

    if is_provider_halted(&state, &cfg) {
        return Err(err_str(EchoError::QuotaExhausted {
            message: format!(
                "Provider '{}' is halted after HTTP 429 rate/quota limit. Reset halt in Usage view before discovering models.",
                cfg.id
            ),
        }));
    }

    if cfg.kind == ProviderKind::OpenAiCompatible && cfg.effective_base_url().is_none() {
        return Err(err_str(EchoError::Configuration {
            message: "OpenAI-Compatible providers require an explicit base URL.".to_string(),
        }));
    }
    if let Some(url) = cfg.effective_base_url() {
        validate_provider_base_url(url, cfg.kind).map_err(err_str)?;
    }

    let raw_key_opt = state
        .secrets
        .load_secret(&cfg.secret_key_id)
        .await
        .map_err(err_str)?
        .filter(|k| !k.trim().is_empty());

    let bundle = build_provider_bundle_for_settings(
        &settings,
        cfg.clone(),
        raw_key_opt.map(SecretString::new),
    )
    .map_err(err_str)?;

    let discovery = bundle.discovery.ok_or_else(|| {
        err_str(EchoError::Configuration {
            message: format!("Provider '{}' does not support model discovery.", cfg.name),
        })
    })?;

    match discovery.list_models().await {
        Ok(models) => Ok(models),
        Err(e) => {
            let clean = redact_secrets(&e.to_string());
            if matches!(
                e,
                EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. }
            ) {
                state.quota.trip_provider_429(&cfg.id, &clean);
                if cfg.kind == ProviderKind::Gemini {
                    state.quota.trip_429(&clean);
                }
                persist_provider_usage(&state, &cfg.id).await;
            }
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn get_provider_usage(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderUsageSnapshot>, String> {
    Ok(state.quota.provider_usage_snapshots())
}

#[tauri::command]
pub async fn list_stt_models(state: State<'_, AppState>) -> Result<Vec<LocalSttModelDto>, String> {
    let settings = state.settings_snapshot();
    let models_dir = state.resolve_models_dir(&settings);
    let db = state.db.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let mgr = ModelManager::new(models_dir);
        let statuses = mgr.list_models_status()?;
        let db_hashes: HashMap<String, Option<String>> = db
            .list_local_models()
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.id, r.sha256))
            .collect();

        Ok::<_, EchoError>(
            statuses
                .into_iter()
                .map(|st| {
                    let db_sha = db_hashes.get(&st.info.id).cloned().flatten();
                    model_status_to_dto(st, db_sha)
                })
                .collect(),
        )
    })
    .await
    .map_err(|e| format!("STT model listing task failed: {e}"))?
    .map_err(err_str)
}

#[tauri::command]
pub async fn download_stt_model(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
    on_progress: Channel<ModelDownloadProgressEvent>,
) -> Result<LocalSttModelDto, String> {
    require_main_window(&window)?;
    let canonical_id = resolve_catalog_model_id(&model_id);
    let catalog_info = WhisperModelCatalog::find(&canonical_id).ok_or_else(|| {
        err_str(EchoError::Configuration {
            message: format!("Unknown Whisper model ID: '{model_id}'."),
        })
    })?;

    let settings = state.settings_snapshot();
    let models_dir = state.resolve_models_dir(&settings);
    let cancel = CancellationToken::new();

    {
        let mut downloads = state.model_downloads.lock().await;
        if let Some(prev) = downloads.insert(canonical_id.clone(), cancel.clone()) {
            prev.cancel();
        }
    }

    let _ = on_progress.send(ModelDownloadProgressEvent {
        model_id: canonical_id.clone(),
        downloaded_bytes: 0,
        total_bytes: Some(catalog_info.size_bytes),
        status: "downloading".to_string(),
        error: None,
    });

    let mgr = ModelManager::new(models_dir);
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_downloaded: u64 = 0;
    let mut last_total: Option<u64> = Some(catalog_info.size_bytes);
    let progress_channel = on_progress.clone();

    let result = mgr
        .download_model(
            &canonical_id,
            |prog| {
                last_downloaded = prog.downloaded_bytes;
                last_total = prog.total_bytes;
                let now = Instant::now();
                let is_complete = prog
                    .total_bytes
                    .is_some_and(|total| total > 0 && prog.downloaded_bytes >= total);
                if is_complete || now.duration_since(last_emit) >= Duration::from_millis(100) {
                    last_emit = now;
                    let _ = progress_channel.send(ModelDownloadProgressEvent {
                        model_id: prog.model_id,
                        downloaded_bytes: prog.downloaded_bytes,
                        total_bytes: prog.total_bytes,
                        status: "downloading".to_string(),
                        error: None,
                    });
                }
            },
            cancel.clone(),
        )
        .await;

    {
        let mut downloads = state.model_downloads.lock().await;
        if !cancel.is_cancelled() {
            downloads.remove(&canonical_id);
        }
    }

    match result {
        Ok(final_path) => {
            let installed_bytes = tokio::fs::metadata(&final_path)
                .await
                .map(|m| m.len())
                .unwrap_or(catalog_info.size_bytes);
            let path_str = final_path.to_string_lossy().into_owned();
            let now = time::OffsetDateTime::now_utc().unix_timestamp();

            let db_record = LocalModelRecord {
                id: catalog_info.id.clone(),
                kind: "stt_whisper_ggml".to_string(),
                filename: catalog_info.filename.clone(),
                path: path_str.clone(),
                size_bytes: installed_bytes,
                sha256: catalog_info.sha256.clone(),
                license: catalog_info.license.clone(),
                installed_at: now,
            };
            let db = state.db.clone();
            tauri::async_runtime::spawn_blocking(move || db.upsert_local_model(&db_record))
                .await
                .map_err(|e| format!("DB task failed: {e}"))?
                .map_err(err_str)?;

            let _ = on_progress.send(ModelDownloadProgressEvent {
                model_id: canonical_id.clone(),
                downloaded_bytes: installed_bytes,
                total_bytes: Some(installed_bytes),
                status: "completed".to_string(),
                error: None,
            });

            state.diagnostics.record_event(
                EventSeverity::Info,
                ComponentId::Audio,
                format!(
                    "Downloaded local Whisper STT model '{}' ({installed_bytes} bytes)",
                    catalog_info.id
                ),
            );

            Ok(LocalSttModelDto {
                id: catalog_info.id,
                filename: catalog_info.filename,
                display_name: catalog_info.display_name,
                size_bytes: catalog_info.size_bytes,
                ram_required_mb: catalog_info.ram_required_mb,
                languages: catalog_info.languages,
                license: catalog_info.license,
                recommended: catalog_info.recommended,
                installed: true,
                installed_path: Some(path_str),
                installed_bytes: Some(installed_bytes),
                download_url: catalog_info.download_url,
                sha256: catalog_info.sha256.unwrap_or_default(),
            })
        }
        Err(e) => {
            let clean = redact_secrets(&e.to_string());
            if cancel.is_cancelled() {
                let _ = on_progress.send(ModelDownloadProgressEvent {
                    model_id: canonical_id.clone(),
                    downloaded_bytes: last_downloaded,
                    total_bytes: last_total,
                    status: "cancelled".to_string(),
                    error: None,
                });
                state.diagnostics.record_event(
                    EventSeverity::Info,
                    ComponentId::Audio,
                    format!("Cancelled local Whisper STT model download '{canonical_id}'"),
                );
            } else {
                let _ = on_progress.send(ModelDownloadProgressEvent {
                    model_id: canonical_id.clone(),
                    downloaded_bytes: last_downloaded,
                    total_bytes: last_total,
                    status: "error".to_string(),
                    error: Some(clean.clone()),
                });
                state.diagnostics.record_event(
                    EventSeverity::Warn,
                    ComponentId::Audio,
                    format!("Failed local Whisper STT model download '{canonical_id}': {clean}"),
                );
            }
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn cancel_model_download(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let canonical_id = resolve_catalog_model_id(&model_id);
    let raw_trimmed = model_id.trim().to_string();

    let mut cancelled_any = false;
    {
        let mut downloads = state.model_downloads.lock().await;
        if let Some(tok) = downloads.remove(&canonical_id) {
            tok.cancel();
            cancelled_any = true;
        }
        if raw_trimmed != canonical_id
            && let Some(tok) = downloads.remove(&raw_trimmed)
        {
            tok.cancel();
            cancelled_any = true;
        }
    }

    if cancelled_any {
        state.diagnostics.record_event(
            EventSeverity::Info,
            ComponentId::Audio,
            format!("Requested cancellation for STT model download '{canonical_id}'"),
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_stt_model(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let canonical_id = resolve_catalog_model_id(&model_id);

    {
        let mut downloads = state.model_downloads.lock().await;
        if let Some(tok) = downloads.remove(&canonical_id) {
            tok.cancel();
        }
    }

    let settings = state.settings_snapshot();
    let models_dir = state.resolve_models_dir(&settings);
    let mgr = ModelManager::new(models_dir);
    mgr.delete_model(&canonical_id).await.map_err(err_str)?;

    let db = state.db.clone();
    let id_for_db = canonical_id.clone();
    tauri::async_runtime::spawn_blocking(move || db.delete_local_model(&id_for_db))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Audio,
        format!("Deleted local Whisper STT model '{canonical_id}'"),
    );
    Ok(())
}

#[tauri::command]
pub async fn import_local_stt_model(
    window: Window,
    state: State<'_, AppState>,
    source_path: String,
) -> Result<LocalSttModelDto, String> {
    require_main_window(&window)?;
    let settings = state.settings_snapshot();
    let models_dir = state.resolve_models_dir(&settings);
    let mgr = ModelManager::new(models_dir);

    let info = mgr
        .import_local_model(Path::new(&source_path))
        .await
        .map_err(err_str)?;
    let final_path = mgr.resolve_model_path(&info.id).map_err(err_str)?;
    let path_str = final_path.to_string_lossy().into_owned();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();

    let db_record = LocalModelRecord {
        id: info.id.clone(),
        kind: "stt_whisper_ggml".to_string(),
        filename: info.filename.clone(),
        path: path_str.clone(),
        size_bytes: info.size_bytes,
        sha256: info.sha256.clone(),
        license: info.license.clone(),
        installed_at: now,
    };
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.upsert_local_model(&db_record))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Audio,
        format!(
            "Imported local Whisper STT model '{}' ({} bytes)",
            info.id, info.size_bytes
        ),
    );

    Ok(LocalSttModelDto {
        id: info.id,
        filename: info.filename,
        display_name: info.display_name,
        size_bytes: info.size_bytes,
        ram_required_mb: info.ram_required_mb,
        languages: info.languages,
        license: info.license,
        recommended: info.recommended,
        installed: true,
        installed_path: Some(path_str),
        installed_bytes: Some(info.size_bytes),
        download_url: info.download_url,
        sha256: info.sha256.unwrap_or_default(),
    })
}

#[tauri::command]
pub async fn test_local_stt(
    window: Window,
    state: State<'_, AppState>,
) -> Result<LocalSttStatusDto, String> {
    require_main_window(&window)?;
    let settings = state.settings_snapshot();
    let backend = settings.local_stt.backend;
    let started = Instant::now();

    match backend {
        LocalSttBackendKind::WhisperServer => {
            let stt = match WhisperServerStt::from_settings(&settings.local_stt) {
                Ok(s) => s,
                Err(e) => {
                    let clean = redact_secrets(&e.to_string());
                    state.diagnostics.record_event(
                        EventSeverity::Warn,
                        ComponentId::Audio,
                        format!("Local whisper-server configuration invalid: {clean}"),
                    );
                    return Ok(LocalSttStatusDto {
                        ok: false,
                        backend,
                        message: clean,
                        latency_ms: Some(started.elapsed().as_millis() as u64),
                    });
                }
            };

            match stt.health_check(CancellationToken::new()).await {
                Ok(()) => {
                    let latency = started.elapsed().as_millis() as u64;
                    state.diagnostics.set_component_health(
                        ComponentId::Audio,
                        HealthStatus::Healthy,
                        Some("Local whisper-server reachable"),
                    );
                    state.diagnostics.record_event(
                        EventSeverity::Info,
                        ComponentId::Audio,
                        format!("Local whisper-server health check passed ({latency} ms)"),
                    );
                    Ok(LocalSttStatusDto {
                        ok: true,
                        backend,
                        message: format!(
                            "Connected to local whisper-server ({}).",
                            stt.inference_url()
                        ),
                        latency_ms: Some(latency),
                    })
                }
                Err(e) => {
                    let clean = redact_secrets(&e.to_string());
                    let latency = started.elapsed().as_millis() as u64;
                    state.diagnostics.record_event(
                        EventSeverity::Warn,
                        ComponentId::Audio,
                        format!("Local whisper-server health check failed: {clean}"),
                    );
                    Ok(LocalSttStatusDto {
                        ok: false,
                        backend,
                        message: clean,
                        latency_ms: Some(latency),
                    })
                }
            }
        }
        LocalSttBackendKind::WhisperCli => {
            let Some(cli_path) = settings
                .local_stt
                .cli_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
            else {
                return Ok(LocalSttStatusDto {
                    ok: false,
                    backend,
                    message: "whisper-cli executable path is not configured.".to_string(),
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                });
            };

            let models_dir = state.resolve_models_dir(&settings);
            let canonical_model_id = resolve_catalog_model_id(&settings.local_stt.model_id);
            let model_path = match ModelManager::new(models_dir)
                .resolve_model_path(&canonical_model_id)
            {
                Ok(p) => p,
                Err(e) => {
                    return Ok(LocalSttStatusDto {
                        ok: false,
                        backend,
                        message: redact_secrets(&e.to_string()),
                        latency_ms: Some(started.elapsed().as_millis() as u64),
                    });
                }
            };

            let model_exists = tokio::fs::symlink_metadata(&model_path)
                .await
                .map(|m| m.is_file() && !m.file_type().is_symlink())
                .unwrap_or(false);
            if !model_exists {
                return Ok(LocalSttStatusDto {
                    ok: false,
                    backend,
                    message: format!(
                        "Selected Whisper model '{}' is not installed at '{}'. Download or import it first.",
                        canonical_model_id,
                        model_path.display()
                    ),
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                });
            }

            let mut cmd = tokio::process::Command::new(&cli_path);
            cmd.arg("--help")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);

            #[cfg(windows)]
            {
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }

            match cmd.spawn() {
                Ok(child) => {
                    let wait_res =
                        tokio::time::timeout(Duration::from_secs(5), child.wait_with_output())
                            .await;
                    let latency = started.elapsed().as_millis() as u64;
                    match wait_res {
                        Ok(Ok(_)) => {
                            state.diagnostics.record_event(
                                EventSeverity::Info,
                                ComponentId::Audio,
                                format!("whisper-cli health check passed ({latency} ms)"),
                            );
                            Ok(LocalSttStatusDto {
                                ok: true,
                                backend,
                                message: format!(
                                    "whisper-cli executable verified and model '{}' is ready.",
                                    canonical_model_id
                                ),
                                latency_ms: Some(latency),
                            })
                        }
                        Ok(Err(e)) => Ok(LocalSttStatusDto {
                            ok: false,
                            backend,
                            message: format!("Failed waiting for whisper-cli: {e}"),
                            latency_ms: Some(latency),
                        }),
                        Err(_) => Ok(LocalSttStatusDto {
                            ok: false,
                            backend,
                            message: "whisper-cli health check timed out after 5 seconds."
                                .to_string(),
                            latency_ms: Some(latency),
                        }),
                    }
                }
                Err(e) => Ok(LocalSttStatusDto {
                    ok: false,
                    backend,
                    message: format!("Failed to launch whisper-cli '{cli_path}': {e}"),
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                }),
            }
        }
        LocalSttBackendKind::WhisperInProcess => Ok(LocalSttStatusDto {
            ok: false,
            backend,
            message: "In-process Whisper engine is not bundled in v0.3.0. Please configure an external local 'whisper-server' or 'whisper-cli' backend."
                .to_string(),
            latency_ms: Some(0),
        }),
    }
}

#[tauri::command]
pub async fn detect_local_llm_engines() -> Result<Vec<LocalLlmEngineStatus>, String> {
    Ok(ai_providers::detect_local_llm_engines().await)
}

#[tauri::command]
pub async fn get_hardware_profile() -> Result<HardwareProfile, String> {
    tauri::async_runtime::spawn_blocking(local_llm::detect_hardware_profile)
        .await
        .map_err(|e| format!("Hardware detection task failed: {e}"))
}

#[tauri::command]
pub async fn check_offline_memory_budget(
    whisper_ram_mb: u64,
    llm_ram_mb: u64,
    kv_cache_mb: u64,
    preset: Option<PerformancePreset>,
) -> Result<MemoryBudgetCheck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        local_llm::check_offline_memory_budget(whisper_ram_mb, llm_ram_mb, kv_cache_mb, preset)
    })
    .await
    .map_err(|e| format!("Memory budget check task failed: {e}"))
}

#[tauri::command]
pub async fn list_local_llm_models(
    state: State<'_, AppState>,
) -> Result<Vec<LocalLlmModelEntry>, String> {
    let settings = state.settings_snapshot();
    let llm_dir = state.resolve_llm_models_dir(&settings);
    let db = state.db.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let mgr = LlmModelManager::new(llm_dir);
        let mut entries = mgr.list_models()?;
        let db_hashes: HashMap<String, Option<String>> = db
            .list_local_models()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.kind == "llm_gguf")
            .map(|r| (r.id, r.sha256))
            .collect();
        for entry in &mut entries {
            if entry.sha256.is_none()
                && let Some(db_sha) = db_hashes.get(&entry.id).cloned().flatten()
            {
                entry.sha256 = Some(db_sha);
            }
        }
        Ok::<_, EchoError>(entries)
    })
    .await
    .map_err(|e| format!("Local LLM model listing task failed: {e}"))?
    .map_err(err_str)
}

#[tauri::command]
pub async fn download_local_llm_model(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
    on_progress: Channel<ModelDownloadProgressEvent>,
) -> Result<LocalLlmModelEntry, String> {
    require_main_window(&window)?;
    let spec = LlmModelCatalog::find(&model_id).ok_or_else(|| {
        err_str(EchoError::Configuration {
            message: format!("Unknown curated GGUF model ID: '{model_id}'."),
        })
    })?;

    let canonical_id = spec.id.clone();
    let settings = state.settings_snapshot();
    let llm_dir = state.resolve_llm_models_dir(&settings);
    let cancel = CancellationToken::new();

    {
        let mut downloads = state.llm_model_downloads.lock().await;
        if let Some(prev) = downloads.insert(canonical_id.clone(), cancel.clone()) {
            prev.cancel();
        }
    }

    let _ = on_progress.send(ModelDownloadProgressEvent {
        model_id: canonical_id.clone(),
        downloaded_bytes: 0,
        total_bytes: Some(spec.size_bytes),
        status: "downloading".to_string(),
        error: None,
    });

    let mgr = LlmModelManager::new(llm_dir);
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_downloaded: u64 = 0;
    let mut last_total: Option<u64> = Some(spec.size_bytes);
    let progress_channel = on_progress.clone();

    let result = mgr
        .download_model(
            &canonical_id,
            |prog| {
                last_downloaded = prog.downloaded_bytes;
                last_total = prog.total_bytes;
                let now = Instant::now();
                let is_complete = prog
                    .total_bytes
                    .is_some_and(|total| total > 0 && prog.downloaded_bytes >= total);
                if is_complete || now.duration_since(last_emit) >= Duration::from_millis(100) {
                    last_emit = now;
                    let _ = progress_channel.send(ModelDownloadProgressEvent {
                        model_id: prog.model_id,
                        downloaded_bytes: prog.downloaded_bytes,
                        total_bytes: prog.total_bytes,
                        status: "downloading".to_string(),
                        error: None,
                    });
                }
            },
            cancel.clone(),
        )
        .await;

    {
        let mut downloads = state.llm_model_downloads.lock().await;
        if !cancel.is_cancelled() {
            downloads.remove(&canonical_id);
        }
    }

    match result {
        Ok(entry) => {
            let installed_bytes = entry.installed_bytes.unwrap_or(entry.size_bytes);
            let path_str = entry.installed_path.clone().unwrap_or_default();
            let now = time::OffsetDateTime::now_utc().unix_timestamp();

            let db_record = LocalModelRecord {
                id: entry.id.clone(),
                kind: "llm_gguf".to_string(),
                filename: entry.filename.clone(),
                path: path_str,
                size_bytes: installed_bytes,
                sha256: entry.sha256.clone(),
                license: entry.license.clone(),
                installed_at: now,
            };
            let db = state.db.clone();
            tauri::async_runtime::spawn_blocking(move || db.upsert_local_model(&db_record))
                .await
                .map_err(|e| format!("DB task failed: {e}"))?
                .map_err(err_str)?;

            let _ = on_progress.send(ModelDownloadProgressEvent {
                model_id: canonical_id.clone(),
                downloaded_bytes: installed_bytes,
                total_bytes: Some(installed_bytes),
                status: "completed".to_string(),
                error: None,
            });

            state.diagnostics.record_event(
                EventSeverity::Info,
                ComponentId::Session,
                format!(
                    "Downloaded local GGUF LLM model '{}' ({installed_bytes} bytes)",
                    entry.id
                ),
            );

            Ok(entry)
        }
        Err(e) => {
            let clean = redact_secrets(&e.to_string());
            if cancel.is_cancelled() {
                let _ = on_progress.send(ModelDownloadProgressEvent {
                    model_id: canonical_id.clone(),
                    downloaded_bytes: last_downloaded,
                    total_bytes: last_total,
                    status: "cancelled".to_string(),
                    error: None,
                });
                state.diagnostics.record_event(
                    EventSeverity::Info,
                    ComponentId::Session,
                    format!("Cancelled GGUF model download '{canonical_id}'"),
                );
            } else {
                let _ = on_progress.send(ModelDownloadProgressEvent {
                    model_id: canonical_id.clone(),
                    downloaded_bytes: last_downloaded,
                    total_bytes: last_total,
                    status: "error".to_string(),
                    error: Some(clean.clone()),
                });
                state.diagnostics.record_event(
                    EventSeverity::Warn,
                    ComponentId::Session,
                    format!("Failed GGUF model download '{canonical_id}': {clean}"),
                );
            }
            Err(err_str(e))
        }
    }
}

#[tauri::command]
pub async fn cancel_local_llm_download(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<bool, String> {
    require_main_window(&window)?;
    let trimmed = model_id.trim().to_string();
    let canonical_id = LlmModelCatalog::find(&trimmed)
        .map(|s| s.id)
        .unwrap_or_else(|| trimmed.clone());

    let mut cancelled = false;
    {
        let mut downloads = state.llm_model_downloads.lock().await;
        if let Some(tok) = downloads.remove(&canonical_id) {
            tok.cancel();
            cancelled = true;
        }
        if trimmed != canonical_id
            && let Some(tok) = downloads.remove(&trimmed)
        {
            tok.cancel();
            cancelled = true;
        }
    }

    if cancelled {
        state.diagnostics.record_event(
            EventSeverity::Info,
            ComponentId::Session,
            format!("Requested cancellation for GGUF download '{canonical_id}'"),
        );
    }
    Ok(cancelled)
}

#[tauri::command]
pub async fn import_local_gguf_model(
    window: Window,
    state: State<'_, AppState>,
    source_path: String,
) -> Result<LocalLlmModelEntry, String> {
    require_main_window(&window)?;
    let settings = state.settings_snapshot();
    let llm_dir = state.resolve_llm_models_dir(&settings);
    let mgr = LlmModelManager::new(llm_dir);

    let entry = mgr
        .import_local_gguf_model(Path::new(&source_path))
        .await
        .map_err(err_str)?;

    let installed_bytes = entry.installed_bytes.unwrap_or(entry.size_bytes);
    let path_str = entry.installed_path.clone().unwrap_or_default();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();

    let db_record = LocalModelRecord {
        id: entry.id.clone(),
        kind: "llm_gguf".to_string(),
        filename: entry.filename.clone(),
        path: path_str,
        size_bytes: installed_bytes,
        sha256: entry.sha256.clone(),
        license: entry.license.clone(),
        installed_at: now,
    };
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.upsert_local_model(&db_record))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Session,
        format!("Imported local GGUF LLM model '{}'", entry.id),
    );
    Ok(entry)
}

#[tauri::command]
pub async fn delete_local_llm_model(
    window: Window,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<bool, String> {
    require_main_window(&window)?;
    let trimmed = model_id.trim().to_string();
    let canonical_id = LlmModelCatalog::find(&trimmed)
        .map(|s| s.id)
        .unwrap_or_else(|| trimmed.clone());

    {
        let mut downloads = state.llm_model_downloads.lock().await;
        if let Some(tok) = downloads.remove(&canonical_id) {
            tok.cancel();
        }
    }

    let settings = state.settings_snapshot();
    let llm_dir = state.resolve_llm_models_dir(&settings);
    let mgr = LlmModelManager::new(llm_dir);
    let deleted = mgr.delete_model(&canonical_id).await.map_err(err_str)?;

    let db = state.db.clone();
    let id_for_db = canonical_id.clone();
    tauri::async_runtime::spawn_blocking(move || db.delete_local_model(&id_for_db))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Session,
        format!("Deleted local GGUF LLM model '{canonical_id}'"),
    );
    Ok(deleted)
}

fn build_offline_preset_config(
    settings: &AppSettings,
    kind: ProviderKind,
    base_url: Option<String>,
    default_model: Option<String>,
) -> echo_core::Result<ProviderConfig> {
    if !kind.is_local() {
        return Err(EchoError::Configuration {
            message: format!(
                "Offline provider preset requires a local engine (Ollama, LM Studio, or llama.cpp Server), not {:?}.",
                kind
            ),
        });
    }

    let resolved_url = base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| ProviderConfig::default_base_url(kind).map(str::to_string));

    if let Some(ref raw) = resolved_url {
        if settings.offline_settings.strict_offline
            || !settings.offline_settings.allow_lan_local_endpoints
        {
            validate_strict_offline_url(raw)?;
        } else {
            validate_provider_base_url(raw, kind)?;
        }
    }

    let resolved_model = default_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            settings
                .offline_settings
                .active_llm_model_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| match kind {
            ProviderKind::Ollama => "qwen2.5:3b".to_string(),
            ProviderKind::LmStudio => "local-model".to_string(),
            ProviderKind::LlamaCppServer => "default".to_string(),
            _ => "local-model".to_string(),
        });

    let cfg = ProviderConfig {
        id: format!("offline-{}", provider_kind_slug(kind)),
        name: kind.display_name().to_string(),
        kind,
        enabled: true,
        base_url: resolved_url,
        default_model: resolved_model,
        live_model: None,
        pricing_tier: PricingTier::LocalFree,
        paid_consent_acknowledged: false,
        timeout_secs: DEFAULT_PROVIDER_TIMEOUT_SECS,
        temperature: Some(0.4),
        max_output_tokens: Some(2048),
        secret_key_id: String::new(),
    };

    normalize_provider_config(cfg)
}

#[tauri::command]
pub async fn create_offline_provider_preset(
    window: Window,
    state: State<'_, AppState>,
    kind: ProviderKind,
    base_url: Option<String>,
    default_model: Option<String>,
) -> Result<ProviderConfig, String> {
    require_main_window(&window)?;
    let settings = state.settings_snapshot();
    let normalized =
        build_offline_preset_config(&settings, kind, base_url, default_model).map_err(err_str)?;

    let db = state.db.clone();
    let to_save = normalized.clone();
    tauri::async_runtime::spawn_blocking(move || db.upsert_provider(&to_save))
        .await
        .map_err(|e| format!("DB task failed: {e}"))?
        .map_err(err_str)?;

    state.diagnostics.record_event(
        EventSeverity::Info,
        ComponentId::Session,
        format!("Configured offline provider preset '{}'", normalized.id),
    );
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use echo_core::{DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL};

    fn sample_provider(id: &str, kind: ProviderKind, base_url: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            name: kind.display_name().to_string(),
            kind,
            enabled: true,
            base_url: base_url.map(str::to_string),
            default_model: "test-model".to_string(),
            live_model: None,
            pricing_tier: PricingTier::PotentiallyPaid,
            paid_consent_acknowledged: true,
            timeout_secs: 30,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: String::new(),
        }
    }

    #[test]
    fn normalize_provider_validates_urls_and_secret_key_ids() {
        // Default Gemini always preserves gemini_api_key and Gemini kind.
        let mut gem = ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL);
        gem.secret_key_id = "tampered".to_string();
        let norm_gem = normalize_provider_config(gem).expect("default gemini valid");
        assert_eq!(norm_gem.secret_key_id, DEFAULT_GEMINI_SECRET_KEY_ID);
        assert_eq!(norm_gem.kind, ProviderKind::Gemini);

        // OpenAiCompatible requires explicit base_url.
        let compat_no_url = sample_provider("compat-1", ProviderKind::OpenAiCompatible, None);
        assert!(matches!(
            normalize_provider_config(compat_no_url),
            Err(EchoError::Configuration { .. })
        ));

        // OpenAiCompatible allows loopback HTTP and remote HTTPS, rejects remote HTTP & SSRF.
        let compat_local = sample_provider(
            "compat-local",
            ProviderKind::OpenAiCompatible,
            Some("http://127.0.0.1:8080/v1"),
        );
        let norm_local = normalize_provider_config(compat_local).expect("loopback http allowed");
        assert_eq!(norm_local.secret_key_id, "provider_compat-local");

        let compat_remote_http = sample_provider(
            "compat-bad",
            ProviderKind::OpenAiCompatible,
            Some("http://api.example.com/v1"),
        );
        assert!(normalize_provider_config(compat_remote_http).is_err());

        let compat_ssrf = sample_provider(
            "compat-ssrf",
            ProviderKind::OpenAiCompatible,
            Some("https://169.254.169.254/latest/meta-data"),
        );
        assert!(normalize_provider_config(compat_ssrf).is_err());

        // Caller-supplied secret_key_id is always ignored and derived server-side so no custom
        // provider can alias "gemini_api_key" or another provider's secret.
        let mut aliased_secret = sample_provider("openai-1", ProviderKind::OpenAi, None);
        aliased_secret.secret_key_id = DEFAULT_GEMINI_SECRET_KEY_ID.to_string();
        let norm_aliased =
            normalize_provider_config(aliased_secret).expect("server-side secret id derived");
        assert_eq!(norm_aliased.secret_key_id, "provider_openai-1");
        assert_ne!(norm_aliased.secret_key_id, DEFAULT_GEMINI_SECRET_KEY_ID);

        let mut traversal_secret = sample_provider("openai-2", ProviderKind::OpenAi, None);
        traversal_secret.secret_key_id = "../etc/passwd".to_string();
        let norm_traversal =
            normalize_provider_config(traversal_secret).expect("caller secret_key_id overwritten");
        assert_eq!(norm_traversal.secret_key_id, "provider_openai-2");
    }

    #[test]
    fn normalize_provider_restricts_local_free_to_local_or_loopback_endpoints() {
        // Cloud providers must NEVER be allowed to declare LocalFree.
        for kind in [
            ProviderKind::Gemini,
            ProviderKind::OpenAi,
            ProviderKind::Anthropic,
            ProviderKind::OpenRouter,
            ProviderKind::Groq,
            ProviderKind::DeepSeek,
        ] {
            let mut cloud = sample_provider("cloud-1", kind, None);
            cloud.pricing_tier = PricingTier::LocalFree;
            let err =
                normalize_provider_config(cloud).expect_err("cloud provider must reject LocalFree");
            assert!(matches!(err, EchoError::Configuration { .. }));
        }

        // Remote OpenAiCompatible must reject LocalFree.
        let mut remote_compat = sample_provider(
            "compat-remote",
            ProviderKind::OpenAiCompatible,
            Some("https://api.example.com/v1"),
        );
        remote_compat.pricing_tier = PricingTier::LocalFree;
        assert!(matches!(
            normalize_provider_config(remote_compat),
            Err(EchoError::Configuration { .. })
        ));

        // Local engine kinds allow LocalFree.
        for kind in [
            ProviderKind::Ollama,
            ProviderKind::LmStudio,
            ProviderKind::LlamaCppServer,
        ] {
            let mut local = sample_provider("local-1", kind, None);
            local.pricing_tier = PricingTier::LocalFree;
            let norm = normalize_provider_config(local).expect("local engine allows LocalFree");
            assert_eq!(norm.pricing_tier, PricingTier::LocalFree);
        }

        // Loopback OpenAiCompatible allows LocalFree.
        for url in [
            "http://127.0.0.1:8080/v1",
            "http://localhost:8000/v1",
            "http://[::1]:8080/v1",
        ] {
            let mut loop_compat =
                sample_provider("compat-loop", ProviderKind::OpenAiCompatible, Some(url));
            loop_compat.pricing_tier = PricingTier::LocalFree;
            let norm = normalize_provider_config(loop_compat)
                .expect("loopback OpenAiCompatible allows LocalFree");
            assert_eq!(norm.pricing_tier, PricingTier::LocalFree);
        }
    }

    #[test]
    fn live_session_provider_gating_never_silently_switches_providers() {
        let settings = AppSettings::default();
        let gemini = ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL);
        assert!(validate_live_session_provider(&settings, &gemini).is_ok());

        for kind in [
            ProviderKind::OpenAi,
            ProviderKind::Anthropic,
            ProviderKind::Groq,
            ProviderKind::DeepSeek,
            ProviderKind::OpenRouter,
            ProviderKind::Ollama,
        ] {
            let provider = sample_provider("non-live", kind, None);
            let err = validate_live_session_provider(&settings, &provider)
                .expect_err("non-native-audio provider must be rejected");
            assert!(matches!(err, EchoError::Configuration { .. }));
            let msg = err.to_string();
            assert!(msg.contains("Google Gemini Live"));
            assert!(msg.contains("Hybrid Mode"));
            assert!(!msg.contains("coming in v0.3.0"));
        }

        let hybrid_settings = AppSettings {
            processing_mode: ProcessingMode::Hybrid,
            ..Default::default()
        };
        let err = validate_live_session_provider(&hybrid_settings, &gemini)
            .expect_err("native Cloud Live Audio validation must reject Hybrid mode settings");
        assert!(matches!(err, EchoError::Configuration { .. }));
        assert!(err.to_string().contains("Hybrid Mode"));
        assert!(!err.to_string().contains("coming in v0.3.0"));
    }

    #[test]
    fn standalone_text_query_enforces_offline_mode() {
        let cloud_settings = AppSettings::default();
        let gemini = ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL);
        assert!(enforce_text_query_privacy(&cloud_settings, &gemini).is_ok());

        let hybrid_settings = AppSettings {
            processing_mode: ProcessingMode::Hybrid,
            ..Default::default()
        };
        assert!(enforce_text_query_privacy(&hybrid_settings, &gemini).is_ok());

        let offline_settings = AppSettings {
            processing_mode: ProcessingMode::Offline,
            ..Default::default()
        };
        let err = enforce_text_query_privacy(&offline_settings, &gemini)
            .expect_err("Offline mode must block cloud text queries");
        assert!(matches!(err, EchoError::Configuration { .. }));

        let local_ollama = ProviderConfig {
            id: "offline-ollama".to_string(),
            name: "Ollama (Local)".to_string(),
            kind: ProviderKind::Ollama,
            enabled: true,
            base_url: Some("http://127.0.0.1:11434".to_string()),
            default_model: "qwen2.5:3b".to_string(),
            live_model: None,
            pricing_tier: PricingTier::LocalFree,
            paid_consent_acknowledged: false,
            timeout_secs: 30,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: "provider_offline-ollama".to_string(),
        };
        assert!(enforce_text_query_privacy(&offline_settings, &local_ollama).is_ok());

        let mut remote_ollama = local_ollama.clone();
        remote_ollama.base_url = Some("https://ollama.example.com".to_string());
        assert!(enforce_text_query_privacy(&offline_settings, &remote_ollama).is_err());

        // Strict offline provider bundle builder rejects cloud providers and remote local URLs
        assert!(build_provider_bundle_for_settings(&offline_settings, gemini, None).is_err());
        assert!(
            build_provider_bundle_for_settings(&offline_settings, remote_ollama, None).is_err()
        );
        assert!(build_provider_bundle_for_settings(&offline_settings, local_ollama, None).is_ok());

        // Cloud connection test is blocked in Offline Mode
        assert!(offline_connection_test_block(&cloud_settings).is_none());
        let blocked = offline_connection_test_block(&offline_settings)
            .expect("Offline mode must block cloud connection test");
        assert!(!blocked.ok);
        assert_eq!(blocked.latency_ms, 0);
        assert!(blocked.message.contains("disabled in Offline Mode"));
    }

    #[test]
    fn create_offline_preset_config_validates_local_only_and_loopback() {
        let settings = AppSettings::default();
        let preset = build_offline_preset_config(
            &settings,
            ProviderKind::LlamaCppServer,
            Some("http://127.0.0.1:9931/v1".to_string()),
            Some("qwen2.5-3b".to_string()),
        )
        .expect("loopback llama.cpp preset should succeed");
        assert_eq!(preset.id, "offline-llama_cpp");
        assert_eq!(preset.pricing_tier, PricingTier::LocalFree);
        assert_eq!(preset.default_model, "qwen2.5-3b");

        // Rejects cloud kinds
        assert!(build_offline_preset_config(&settings, ProviderKind::OpenAi, None, None).is_err());
        // Rejects non-loopback URL in strict offline mode
        assert!(
            build_offline_preset_config(
                &settings,
                ProviderKind::Ollama,
                Some("https://192.168.1.25:11434".to_string()),
                None
            )
            .is_err()
        );
    }

    #[test]
    fn redact_with_raw_secret_strips_prefixed_and_custom_keys() {
        let raw = "custom-unprefixed-secret-987654";
        let msg = format!("Failed call with key {raw} and sk-ant-api03-abcdef1234567890_xyz");
        let cleaned = redact_with_raw_secret(&msg, Some(raw));
        assert!(!cleaned.contains(raw));
        assert!(!cleaned.contains("sk-ant-api03-abcdef1234567890_xyz"));
        assert!(cleaned.contains("[REDACTED_API_KEY]"));
    }

    #[test]
    fn hybrid_screen_capture_privacy_is_enforced_by_default() {
        // Cloud mode allows screen capture.
        let cloud_settings = AppSettings::default();
        assert!(enforce_screen_capture_privacy(&cloud_settings).is_ok());

        // Hybrid mode blocks screen capture by default (`hybrid_send_images == false`).
        let mut hybrid_settings = AppSettings {
            processing_mode: ProcessingMode::Hybrid,
            ..Default::default()
        };
        assert!(!hybrid_settings.local_stt.hybrid_send_images);
        let err = enforce_screen_capture_privacy(&hybrid_settings)
            .expect_err("Hybrid mode must block screen capture by default");
        assert!(matches!(err, EchoError::Configuration { .. }));
        assert!(
            err.to_string()
                .contains("Screen capture in Hybrid Mode is disabled by default for privacy")
        );

        // Opting in explicitly permits screen capture in Hybrid mode.
        hybrid_settings.local_stt.hybrid_send_images = true;
        assert!(enforce_screen_capture_privacy(&hybrid_settings).is_ok());

        // Offline mode always rejects cloud screen capture.
        let offline_settings = AppSettings {
            processing_mode: ProcessingMode::Offline,
            ..Default::default()
        };
        let offline_err = enforce_screen_capture_privacy(&offline_settings)
            .expect_err("Offline mode must block cloud screen capture");
        assert!(matches!(offline_err, EchoError::Configuration { .. }));
    }

    #[tokio::test]
    async fn build_hybrid_stt_provider_validates_backends_and_loopback() {
        let tmp_models =
            std::env::temp_dir().join(format!("echo_hybrid_stt_test_{}", uuid::Uuid::new_v4()));

        // Default loopback WhisperServer succeeds.
        let settings = AppSettings::default();
        let stt = build_hybrid_stt_provider(&settings, &tmp_models)
            .await
            .expect("loopback whisper-server should build");
        assert_eq!(stt.engine_id(), "whisper_server");
        assert!(stt.is_local());

        // Non-loopback WhisperServer URL is strictly rejected.
        let mut remote_server = AppSettings::default();
        remote_server.local_stt.server_url = Some("https://stt.example.com".to_string());
        let remote_err = build_hybrid_stt_provider(&remote_server, &tmp_models)
            .await
            .err()
            .expect("remote whisper-server URL must be rejected");
        assert!(matches!(remote_err, EchoError::Configuration { .. }));

        // WhisperCli rejects missing model file clearly.
        let mut cli_settings = AppSettings::default();
        cli_settings.local_stt.backend = LocalSttBackendKind::WhisperCli;
        cli_settings.local_stt.cli_path = Some("whisper-cli".to_string());
        let cli_err = build_hybrid_stt_provider(&cli_settings, &tmp_models)
            .await
            .err()
            .expect("missing model file must be rejected for whisper_cli");
        assert!(matches!(cli_err, EchoError::Configuration { .. }));

        // WhisperInProcess returns a clear v0.3.0 Configuration error.
        let mut in_proc = AppSettings::default();
        in_proc.local_stt.backend = LocalSttBackendKind::WhisperInProcess;
        let in_proc_err = build_hybrid_stt_provider(&in_proc, &tmp_models)
            .await
            .err()
            .expect("whisper_in_process must return clear error in v0.3.0");
        assert!(matches!(in_proc_err, EchoError::Configuration { .. }));
        assert!(in_proc_err.to_string().contains("v0.3.0"));
    }

    #[test]
    fn resolve_catalog_model_id_and_default_models_dir() {
        assert_eq!(
            resolve_catalog_model_id("ggml-large-v3-turbo-q5_0"),
            "ggml-large-v3-turbo-q5_0"
        );
        assert_eq!(
            resolve_catalog_model_id("large-v3-turbo-q5_0"),
            "ggml-large-v3-turbo-q5_0"
        );
        assert_eq!(
            resolve_catalog_model_id("custom-imported"),
            "custom-imported"
        );

        let dir = AppState::default_models_dir(Path::new("/var/lib/echo-ai"));
        assert_eq!(dir, Path::new("/var/lib/echo-ai").join("models"));
    }
}
