use crate::db::AppDatabase;
use diagnostics::DiagnosticsEngine;
use echo_core::{AppSettings, LiveEvent};
use knowledge_base::KnowledgeBaseStore;
use quota_manager::QuotaManager;
use secure_storage::KeyringSecretStore;
use session_manager::SessionHandle;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

/// Active audio meter test task handle.
pub struct AudioTestHandle {
    pub cancel: CancellationToken,
}

/// Active live session runtime handle + metadata.
pub struct ActiveSessionRuntime {
    pub session_id: String,
    pub cancel: CancellationToken,
    pub handle: SessionHandle,
    pub paused: Arc<AtomicBool>,
    pub started_at: std::time::Instant,
    pub provider_id: String,
    pub model_id: String,
    pub event_forwarder: tokio::task::JoinHandle<()>,
}

/// Shared application state managed by Tauri 2 (`app.manage(AppState)`).
pub struct AppState {
    pub db: AppDatabase,
    pub kb: KnowledgeBaseStore,
    pub kb_cache_dir: PathBuf,
    pub quota: QuotaManager,
    pub secrets: KeyringSecretStore,
    pub diagnostics: DiagnosticsEngine,
    pub settings: Arc<Mutex<AppSettings>>,
    pub active_session: Arc<AsyncMutex<Option<ActiveSessionRuntime>>>,
    pub audio_test: Arc<AsyncMutex<Option<AudioTestHandle>>>,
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
}
