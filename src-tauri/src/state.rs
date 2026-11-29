use crate::db::AppDatabase;
use diagnostics::DiagnosticsEngine;
use echo_core::{AppSettings, LiveEvent, ProviderConfig};
use knowledge_base::KnowledgeBaseStore;
use quota_manager::QuotaManager;
use secure_storage::KeyringSecretStore;
use session_manager::{HybridSessionHandle, SessionHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

/// Active audio meter test task handle.
pub struct AudioTestHandle {
    pub cancel: CancellationToken,
}

/// Unified session runtime driver supporting both Cloud Gemini Live WebSocket
/// and Hybrid (Local STT + Cloud/Local Text LLM) sessions.
pub enum SessionDriver {
    Live(SessionHandle),
    Hybrid(HybridSessionHandle),
}

impl SessionDriver {
    pub async fn pause(&self) -> bool {
        match self {
            Self::Live(h) => h.pause().await,
            Self::Hybrid(h) => h.pause().await,
        }
    }

    pub async fn resume(&self) -> bool {
        match self {
            Self::Live(h) => h.resume().await,
            Self::Hybrid(h) => h.resume().await,
        }
    }

    pub async fn answer_now(&self, prompt: Option<String>) -> bool {
        match self {
            Self::Live(h) => h.answer_now(prompt).await,
            Self::Hybrid(h) => h.answer_now(prompt).await,
        }
    }

    pub async fn send_text(&self, text: String) -> bool {
        match self {
            Self::Live(h) => h.send_text(text).await,
            Self::Hybrid(h) => h.send_text(text).await,
        }
    }

    pub async fn send_screen_frame(&self, jpeg_bytes: Vec<u8>) -> bool {
        match self {
            Self::Live(h) => h.send_screen_frame(jpeg_bytes).await,
            // Hybrid pipeline is strictly text-only; screen capture frames are gated separately.
            Self::Hybrid(_) => false,
        }
    }

    pub async fn clear_context(&self) -> bool {
        match self {
            Self::Live(h) => {
                h.send_text(
                    "Context reset by user. Disregard prior topic unless asked again.".to_string(),
                )
                .await
            }
            Self::Hybrid(h) => h.clear_context().await,
        }
    }

    pub async fn stop(self) {
        match self {
            Self::Live(h) => h.stop().await,
            Self::Hybrid(h) => h.stop().await,
        }
    }

    pub fn is_hybrid(&self) -> bool {
        matches!(self, Self::Hybrid(_))
    }
}

/// Active live or hybrid session runtime handle + metadata.
pub struct ActiveSessionRuntime {
    pub session_id: String,
    pub cancel: CancellationToken,
    pub handle: SessionDriver,
    pub paused: Arc<AtomicBool>,
    pub started_at: std::time::Instant,
    pub provider_id: String,
    pub provider_config: ProviderConfig,
    pub model_id: String,
    pub event_forwarder: tokio::task::JoinHandle<()>,
}

/// Shared application state managed by Tauri 2 (`app.manage(AppState)`).
pub struct AppState {
    pub app_data_dir: PathBuf,
    pub db: AppDatabase,
    pub kb: KnowledgeBaseStore,
    pub kb_cache_dir: PathBuf,
    pub quota: QuotaManager,
    pub secrets: KeyringSecretStore,
    pub diagnostics: DiagnosticsEngine,
    pub settings: Arc<Mutex<AppSettings>>,
    pub active_session: Arc<AsyncMutex<Option<ActiveSessionRuntime>>>,
    /// Serializes session startup across `start_live_session` and `start_hybrid_session_internal`
    /// so rapid double-starts cannot both tear down and spawn competing session pipelines.
    pub session_start_lock: Arc<AsyncMutex<()>>,
    pub audio_test: Arc<AsyncMutex<Option<AudioTestHandle>>>,
    /// Active in-flight local STT model download cancellation tokens keyed by model ID.
    pub model_downloads: Arc<AsyncMutex<HashMap<String, CancellationToken>>>,
    /// Active in-flight local LLM (GGUF) model download cancellation tokens keyed by model ID.
    pub llm_model_downloads: Arc<AsyncMutex<HashMap<String, CancellationToken>>>,
    /// Keeps the latest session channel sink for global shortcut / tray triggers.
    pub latest_live_event_sink: Arc<Mutex<Option<tauri::ipc::Channel<LiveEvent>>>>,
    /// Last frame luma thumbnail for screen-capture deduplication.
    pub last_screen_thumb: Arc<Mutex<Option<Vec<u8>>>>,
    /// Guards clean async shutdown on window close / tray quit.
    pub is_shutting_down: Arc<AtomicBool>,
}

impl AppState {
    pub fn settings_snapshot(&self) -> AppSettings {
        self.settings.lock().expect("settings lock").clone()
    }

    /// Resolve the default local STT models directory (`<app_data_dir>/models`).
    pub fn default_models_dir(app_data_dir: &Path) -> PathBuf {
        app_data_dir.join("models")
    }

    /// Resolve the active models directory, honoring user-configured `settings.local_stt.models_dir`
    /// when non-empty and falling back to `<app_data_dir>/models`.
    pub fn resolve_models_dir(&self, settings: &AppSettings) -> PathBuf {
        settings
            .local_stt
            .models_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_models_dir(&self.app_data_dir))
    }

    /// Resolve the default local LLM (GGUF) models directory (`<app_data_dir>/llm_models`).
    pub fn default_llm_models_dir(app_data_dir: &Path) -> PathBuf {
        app_data_dir.join("llm_models")
    }

    /// Resolve the active local LLM models directory, honoring
    /// `settings.offline_settings.models_dir` when non-empty and falling back to `<app_data_dir>/llm_models`.
    pub fn resolve_llm_models_dir(&self, settings: &AppSettings) -> PathBuf {
        settings
            .offline_settings
            .models_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_llm_models_dir(&self.app_data_dir))
    }
}
