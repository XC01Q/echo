use crate::state::{ActiveSessionRuntime, AppState, AudioTestHandle};
use async_trait::async_trait;
use audio_engine::DEFAULT_SILENCE_THRESHOLD;
use base64::Engine;
use diagnostics::{ComponentId, EventSeverity, HealthStatus, redact_secrets};
use echo_core::{
    AppSettings, AudioCaptureBackend, AudioCaptureConfig, AudioDeviceInfo, AudioFrame,
    AudioProcessInfo, BillingTier, ConversationTurn, EchoError, LiveEvent, ModelInfo,
    OverlaySettings, PromptContext, SessionRecord, SessionState, SystemPromptBuilder,
    UsageSnapshot, verified_model_catalog,
};
use gemini_client::{
    ContentPart, GeminiRestClient, GenerateContentRequest, InlineDataPart, RestContent,
    SecretString,
};
use knowledge_base::{DocumentKind, MAX_LOCAL_EXTRACT_BYTES, RemoteFileDeleter};
use quota_manager::is_free_tier_allowed;
use screen_capture::{CaptureTarget, CaptureTargetKind};
use secure_storage::{SecretStore, mask_api_key};
use serde::{Deserialize, Serialize};
use session_manager::{LiveSessionManager, SessionConfig};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

        // Stop active session if it was running a paid-only model when switching to FreeOnly
        let active_paid = {
            let guard = state.active_session.lock().await;
            guard
                .as_ref()
                .map(|rt| !is_free_tier_allowed(&rt.model_id))
                .unwrap_or(false)
        };
        if active_paid {
            stop_session_internal(&app, &state).await;
        }
    }

    state.quota.set_billing_tier(settings.billing_tier);
    state.quota.set_limits(settings.usage_limits.clone());

    let db = state.db.clone();
    let to_save = settings.clone();
    tauri::async_runtime::spawn_blocking(move || db.save_settings(&to_save))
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
    let peer_window: &'static str = if window.label() == "overlay" {
        "main"
    } else {
        "overlay"
    };
    stop_audio_test(state.clone()).await?;
    stop_session_internal(&app, &state).await;

    let settings = state.settings_snapshot();
    state
        .quota
        .require_model(&settings.live_model)
        .map_err(err_str)?;
    state
        .quota
        .record_session_start(&settings.live_model)
        .map_err(err_str)?;

    let api_key = state
        .secrets
        .load_api_key()
        .await
        .map_err(err_str)?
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
    let model_id = settings.live_model.clone();
    let ws_id = settings.active_workspace_id.clone();
    let session_rec = tauri::async_runtime::spawn_blocking(move || {
        let fmt = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
        let now_str = time::OffsetDateTime::now_utc()
            .format(fmt)
            .unwrap_or_else(|_| "UTC".to_string());
        let title = format!("Echo Session ({now_str})");
        db.create_session(title, mode, model_id, ws_id)
    })
    .await
    .map_err(|e| format!("DB task failed: {e}"))?
    .map_err(err_str)?;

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
    let model_for_audio = settings.live_model.clone();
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

    let mut session_cfg = SessionConfig::new(SecretString::new(api_key), settings.clone());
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
    let model_fwd = settings.live_model.clone();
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
        handle,
        paused: paused_flag,
        started_at: std::time::Instant::now(),
        model_id: settings.live_model,
        event_forwarder,
    });

    info!("Live session started");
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
    stop_session_internal(&app, &state).await;
    Ok(())
}

#[tauri::command]
pub async fn answer_now(state: State<'_, AppState>) -> Result<(), String> {
    let guard = state.active_session.lock().await;
    if let Some(rt) = guard.as_ref() {
        state
            .quota
            .require_operation(&rt.model_id)
            .map_err(err_str)?;
        state.quota.record_request();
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

    // If a Live session is active, send via Live WebSocket
    {
        let guard = state.active_session.lock().await;
        if let Some(rt) = guard.as_ref() {
            state
                .quota
                .require_operation(&rt.model_id)
                .map_err(err_str)?;
            state.quota.record_request();
            rt.handle.send_text(trimmed).await;
            return Ok(());
        }
    }

    // Otherwise execute via REST Text Assistant (`streamGenerateContent`)
    let settings = state.settings_snapshot();
    state
        .quota
        .require_operation(&settings.text_model)
        .map_err(err_str)?;
    state.quota.record_request();

    let api_key = state
        .secrets
        .load_api_key()
        .await
        .map_err(err_str)?
        .ok_or_else(|| {
            err_str(EchoError::Authentication {
                message: "No API key configured.".to_string(),
            })
        })?;

    let ws_summary = if let Some(ws_id) = settings.active_workspace_id.clone() {
        let kb = state.kb.clone();
        tauri::async_runtime::spawn_blocking(move || kb.build_workspace_summary(&ws_id, 3500))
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

    let client = GeminiRestClient::new(SecretString::new(api_key)).map_err(err_str)?;
    let req = GenerateContentRequest {
        contents: vec![RestContent {
            role: Some("user".to_string()),
            parts: vec![ContentPart::text(trimmed.clone())],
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

    let (delta_tx, mut delta_rx) = mpsc::channel::<String>(64);
    let cancel = CancellationToken::new();
    let app_fwd = app.clone();
    let tid_fwd = turn_id.clone();
    let fwd_task = tokio::spawn(async move {
        while let Some(delta) = delta_rx.recv().await {
            let ev = LiveEvent::OutputTranscriptDelta {
                turn_id: tid_fwd.clone(),
                delta,
            };
            let _ = app_fwd.emit("echo://live-event", &ev);
        }
    });

    match client
        .stream_generate_content(&settings.text_model, &req, delta_tx, cancel)
        .await
    {
        Ok(full_text) => {
            let _ = fwd_task.await;
            let snap = state.quota.snapshot();
            let db = state.db.clone();
            let snap_c = snap.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || db.save_usage(&snap_c)).await;
            dispatch_live_event(
                &app,
                &state,
                LiveEvent::OutputTurnComplete { turn_id, full_text },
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
        state
            .quota
            .require_operation(&rt.model_id)
            .map_err(err_str)?;
        state.quota.record_request();
        rt.handle
            .send_text(
                "Context reset by user. Disregard prior topic unless asked again.".to_string(),
            )
            .await;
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
    let _ = tauri::async_runtime::spawn_blocking(move || db.save_usage(&snap_c)).await;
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
    let deleter = state
        .secrets
        .load_api_key()
        .await
        .ok()
        .flatten()
        .map(|k| GeminiRemoteDeleter {
            api_key: SecretString::new(k),
        });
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
    let deleter = state
        .secrets
        .load_api_key()
        .await
        .ok()
        .flatten()
        .map(|k| GeminiRemoteDeleter {
            api_key: SecretString::new(k),
        });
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
        let active_rt_model = {
            let guard = state.active_session.lock().await;
            guard.as_ref().map(|rt| rt.model_id.clone())
        };

        if let Some(live_model) = active_rt_model {
            state
                .quota
                .require_operation(&live_model)
                .map_err(err_str)?;
            state.quota.record_image_frames(&live_model, 1);
            let guard = state.active_session.lock().await;
            if let Some(rt) = guard.as_ref() {
                rt.handle.send_screen_frame(frame.jpeg_bytes).await;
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
