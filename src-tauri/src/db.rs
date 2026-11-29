use echo_core::{
    AppMode, AppSettings, ConversationTurn, DEFAULT_GEMINI_PROVIDER_ID, DEFAULT_LIVE_MODEL,
    DEFAULT_TEXT_MODEL, EchoError, ProviderConfig, ProviderKind, ProviderUsageSnapshot, Result,
    SessionRecord, UsageSnapshot,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;
use uuid::Uuid;

/// Persisted metadata for an installed local model (e.g., Whisper GGML `.bin` STT model).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalModelRecord {
    pub id: String,
    pub kind: String,
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub license: String,
    pub installed_at: i64,
}

fn provider_kind_to_str(kind: ProviderKind) -> String {
    serde_json::to_string(&kind)
        .unwrap_or_else(|_| "\"open_ai_compatible\"".to_string())
        .trim_matches('"')
        .to_string()
}

/// Thread-safe SQLite database handle (non-secret app state, sessions, turns, providers, and usage counters).
/// Never stores API keys or raw audio.
#[derive(Clone)]
pub struct AppDatabase {
    conn: Arc<Mutex<Connection>>,
}

impl AppDatabase {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| EchoError::Storage {
                message: format!("Failed to create app data directory: {e}"),
            })?;
        }
        let conn = Connection::open(db_path).map_err(|e| EchoError::Storage {
            message: format!("Failed to open SQLite database: {e}"),
        })?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| EchoError::Storage {
            message: format!("Failed to open in-memory SQLite database: {e}"),
        })?;
        Self::init(conn)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to configure SQLite PRAGMAs: {e}"),
        })?;

        Self::run_migrations(&mut conn)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn has_migration(conn: &Connection, version: i64) -> Result<bool> {
        let found: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = ?1",
                params![version],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to check schema migration v{version}: {e}"),
            })?;
        Ok(found.is_some())
    }

    fn run_migrations(conn: &mut Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                 version INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 applied_at INTEGER NOT NULL
             );",
        )
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to create schema_migrations table: {e}"),
        })?;

        if !Self::has_migration(conn, 1)? {
            let now = OffsetDateTime::now_utc().unix_timestamp();
            let tx = conn.transaction().map_err(|e| EchoError::Storage {
                message: format!("Failed to begin v1_baseline migration transaction: {e}"),
            })?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS app_settings (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE IF NOT EXISTS sessions (
                     id TEXT PRIMARY KEY,
                     title TEXT NOT NULL,
                     mode TEXT NOT NULL,
                     model_id TEXT NOT NULL,
                     workspace_id TEXT,
                     started_at INTEGER NOT NULL,
                     ended_at INTEGER,
                     duration_secs INTEGER NOT NULL DEFAULT 0,
                     total_tokens INTEGER NOT NULL DEFAULT 0
                 );

                 CREATE TABLE IF NOT EXISTS conversation_turns (
                     id TEXT PRIMARY KEY,
                     session_id TEXT NOT NULL,
                     role TEXT NOT NULL,
                     content TEXT NOT NULL,
                     detected_question TEXT,
                     created_at INTEGER NOT NULL,
                     FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
                 );

                 CREATE INDEX IF NOT EXISTS idx_turns_session ON conversation_turns(session_id, created_at);

                 CREATE TABLE IF NOT EXISTS usage_totals (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to apply v1_baseline migration: {e}"),
            })?;
            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![1_i64, "v1_baseline", now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to record v1_baseline migration: {e}"),
            })?;
            tx.commit().map_err(|e| EchoError::Storage {
                message: format!("Failed to commit v1_baseline migration: {e}"),
            })?;
        }

        if !Self::has_migration(conn, 2)? {
            let now = OffsetDateTime::now_utc().unix_timestamp();
            let tx = conn.transaction().map_err(|e| EchoError::Storage {
                message: format!("Failed to begin v2_multi_provider migration transaction: {e}"),
            })?;

            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS ai_providers (
                     id TEXT PRIMARY KEY,
                     kind TEXT NOT NULL,
                     enabled INTEGER NOT NULL DEFAULT 1,
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE IF NOT EXISTS provider_usage (
                     provider_id TEXT PRIMARY KEY,
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create v2_multi_provider tables: {e}"),
            })?;

            let has_provider_id_col = {
                let mut stmt =
                    tx.prepare("PRAGMA table_info(sessions)")
                        .map_err(|e| EchoError::Storage {
                            message: format!("Failed to inspect sessions table schema: {e}"),
                        })?;
                let cols = stmt
                    .query_map([], |r| r.get::<_, String>(1))
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to read sessions table columns: {e}"),
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to decode sessions column metadata: {e}"),
                    })?;
                cols.iter().any(|c| c == "provider_id")
            };

            if !has_provider_id_col {
                tx.execute("ALTER TABLE sessions ADD COLUMN provider_id TEXT", [])
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to add provider_id column to sessions: {e}"),
                    })?;
            }

            let provider_count: i64 = tx
                .query_row("SELECT COUNT(*) FROM ai_providers", [], |r| r.get(0))
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to count ai_providers rows: {e}"),
                })?;

            if provider_count == 0 {
                let existing_settings_json: Option<String> = tx
                    .query_row("SELECT json FROM app_settings WHERE id = 1", [], |r| {
                        r.get(0)
                    })
                    .optional()
                    .map_err(|e| EchoError::Storage {
                        message: format!(
                            "Failed to read existing app_settings during v2_multi_provider migration: {e}"
                        ),
                    })?;

                let (live_model, text_model) = match existing_settings_json
                    .as_deref()
                    .and_then(|raw| serde_json::from_str::<AppSettings>(raw).ok())
                {
                    Some(existing) => {
                        let live = if existing.live_model.trim().is_empty() {
                            DEFAULT_LIVE_MODEL.to_string()
                        } else {
                            existing.live_model
                        };
                        let text = if existing.text_model.trim().is_empty() {
                            DEFAULT_TEXT_MODEL.to_string()
                        } else {
                            existing.text_model
                        };
                        (live, text)
                    }
                    None => (
                        DEFAULT_LIVE_MODEL.to_string(),
                        DEFAULT_TEXT_MODEL.to_string(),
                    ),
                };

                let default_gemini = ProviderConfig::default_gemini(live_model, text_model);
                let json =
                    serde_json::to_string(&default_gemini).map_err(|e| EchoError::Storage {
                        message: format!("Failed to serialize default-gemini provider config: {e}"),
                    })?;
                let kind_str = provider_kind_to_str(default_gemini.kind);
                tx.execute(
                    "INSERT INTO ai_providers (id, kind, enabled, json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        default_gemini.id,
                        kind_str,
                        i64::from(default_gemini.enabled),
                        json,
                        now
                    ],
                )
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to seed default-gemini provider: {e}"),
                })?;
            }

            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![2_i64, "v2_multi_provider", now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to record v2_multi_provider migration: {e}"),
            })?;

            tx.commit().map_err(|e| EchoError::Storage {
                message: format!("Failed to commit v2_multi_provider migration: {e}"),
            })?;
        }

        if !Self::has_migration(conn, 3)? {
            let now = OffsetDateTime::now_utc().unix_timestamp();
            let tx = conn.transaction().map_err(|e| EchoError::Storage {
                message: format!("Failed to begin v3_hybrid_stt migration transaction: {e}"),
            })?;

            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS local_models (
                     id TEXT PRIMARY KEY,
                     kind TEXT NOT NULL,
                     filename TEXT NOT NULL,
                     path TEXT NOT NULL,
                     size_bytes INTEGER NOT NULL,
                     sha256 TEXT,
                     license TEXT NOT NULL,
                     installed_at INTEGER NOT NULL
                 );",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create v3_hybrid_stt tables: {e}"),
            })?;

            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![3_i64, "v3_hybrid_stt", now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to record v3_hybrid_stt migration: {e}"),
            })?;

            tx.commit().map_err(|e| EchoError::Storage {
                message: format!("Failed to commit v3_hybrid_stt migration: {e}"),
            })?;
        }

        if !Self::has_migration(conn, 4)? {
            let now = OffsetDateTime::now_utc().unix_timestamp();
            let tx = conn.transaction().map_err(|e| EchoError::Storage {
                message: format!("Failed to begin v4_offline_ai migration transaction: {e}"),
            })?;

            let has_metadata_col = {
                let mut stmt = tx.prepare("PRAGMA table_info(local_models)").map_err(|e| {
                    EchoError::Storage {
                        message: format!("Failed to inspect local_models schema: {e}"),
                    }
                })?;
                let cols: Vec<String> = stmt
                    .query_map([], |r| r.get::<_, String>(1))
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to query local_models columns: {e}"),
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to collect local_models columns: {e}"),
                    })?;
                cols.iter().any(|c| c == "metadata_json")
            };

            if !has_metadata_col {
                tx.execute("ALTER TABLE local_models ADD COLUMN metadata_json TEXT", [])
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to add metadata_json column to local_models: {e}"),
                    })?;
            }

            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_local_models_kind ON local_models(kind);",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create v4_offline_ai index: {e}"),
            })?;

            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![4_i64, "v4_offline_ai", now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to record v4_offline_ai migration: {e}"),
            })?;

            tx.commit().map_err(|e| EchoError::Storage {
                message: format!("Failed to commit v4_offline_ai migration: {e}"),
            })?;
        }

        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let guard = self.conn.lock().expect("db lock");
        let row: Option<String> = guard
            .query_row("SELECT json FROM app_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to load settings: {e}"),
            })?;

        match row {
            Some(json) => serde_json::from_str(&json).map_err(|e| EchoError::Storage {
                message: format!("Corrupt settings JSON in database: {e}"),
            }),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(settings).map_err(|e| EchoError::Storage {
            message: format!("Failed to serialize settings: {e}"),
        })?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO app_settings (id, json, updated_at) VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
                params![json, now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to save settings: {e}"),
            })?;
        Ok(())
    }

    pub fn load_usage(&self) -> Result<Option<UsageSnapshot>> {
        let guard = self.conn.lock().expect("db lock");
        let row: Option<String> = guard
            .query_row("SELECT json FROM usage_totals WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to load usage totals: {e}"),
            })?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json).map_err(|e| {
                EchoError::Storage {
                    message: format!("Corrupt usage totals JSON: {e}"),
                }
            })?)),
            None => Ok(None),
        }
    }

    pub fn save_usage(&self, snapshot: &UsageSnapshot) -> Result<()> {
        let json = serde_json::to_string(snapshot).map_err(|e| EchoError::Storage {
            message: format!("Failed to serialize usage snapshot: {e}"),
        })?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO usage_totals (id, json, updated_at) VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
                params![json, now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to save usage snapshot: {e}"),
            })?;
        Ok(())
    }

    pub fn list_providers(&self) -> Result<Vec<ProviderConfig>> {
        let guard = self.conn.lock().expect("db lock");
        let mut stmt = guard
            .prepare(
                "SELECT json FROM ai_providers
                 ORDER BY CASE WHEN id = ?1 THEN 0 ELSE 1 END, updated_at ASC, id ASC",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare providers query: {e}"),
            })?;
        let rows = stmt
            .query_map(params![DEFAULT_GEMINI_PROVIDER_ID], |r| {
                r.get::<_, String>(0)
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to query ai_providers: {e}"),
            })?;

        let mut providers = Vec::new();
        for row in rows {
            let json = row.map_err(|e| EchoError::Storage {
                message: format!("Failed to decode provider row: {e}"),
            })?;
            let cfg: ProviderConfig =
                serde_json::from_str(&json).map_err(|e| EchoError::Storage {
                    message: format!("Corrupt provider config JSON in database: {e}"),
                })?;
            providers.push(cfg);
        }
        Ok(providers)
    }

    pub fn get_provider(&self, provider_id: &str) -> Result<Option<ProviderConfig>> {
        let guard = self.conn.lock().expect("db lock");
        let row: Option<String> = guard
            .query_row(
                "SELECT json FROM ai_providers WHERE id = ?1",
                params![provider_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to load provider '{provider_id}': {e}"),
            })?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json).map_err(|e| {
                EchoError::Storage {
                    message: format!("Corrupt provider config JSON for '{provider_id}': {e}"),
                }
            })?)),
            None => Ok(None),
        }
    }

    pub fn upsert_provider(&self, config: &ProviderConfig) -> Result<()> {
        if config.id.trim().is_empty() {
            return Err(EchoError::Configuration {
                message: "Provider ID cannot be empty.".to_string(),
            });
        }
        let json = serde_json::to_string(config).map_err(|e| EchoError::Storage {
            message: format!("Failed to serialize provider config: {e}"),
        })?;
        let kind_str = provider_kind_to_str(config.kind);
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO ai_providers (id, kind, enabled, json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                     kind = excluded.kind,
                     enabled = excluded.enabled,
                     json = excluded.json,
                     updated_at = excluded.updated_at",
                params![config.id, kind_str, i64::from(config.enabled), json, now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to upsert provider '{}': {e}", config.id),
            })?;
        Ok(())
    }

    pub fn delete_provider(&self, provider_id: &str) -> Result<()> {
        if provider_id == DEFAULT_GEMINI_PROVIDER_ID {
            return Err(EchoError::Configuration {
                message: format!(
                    "Built-in provider '{DEFAULT_GEMINI_PROVIDER_ID}' cannot be deleted."
                ),
            });
        }
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "DELETE FROM ai_providers WHERE id = ?1",
                params![provider_id],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to delete provider '{provider_id}': {e}"),
            })?;
        Ok(())
    }

    pub fn list_provider_usage(&self) -> Result<Vec<ProviderUsageSnapshot>> {
        let guard = self.conn.lock().expect("db lock");
        let mut stmt = guard
            .prepare("SELECT json FROM provider_usage ORDER BY provider_id ASC")
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare provider_usage query: {e}"),
            })?;
        let rows =
            stmt.query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to query provider_usage: {e}"),
                })?;

        let mut snapshots = Vec::new();
        for row in rows {
            let json = row.map_err(|e| EchoError::Storage {
                message: format!("Failed to decode provider_usage row: {e}"),
            })?;
            let snap: ProviderUsageSnapshot =
                serde_json::from_str(&json).map_err(|e| EchoError::Storage {
                    message: format!("Corrupt provider_usage JSON in database: {e}"),
                })?;
            snapshots.push(snap);
        }
        Ok(snapshots)
    }

    pub fn save_provider_usage(&self, snapshot: &ProviderUsageSnapshot) -> Result<()> {
        let json = serde_json::to_string(snapshot).map_err(|e| EchoError::Storage {
            message: format!("Failed to serialize provider usage snapshot: {e}"),
        })?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO provider_usage (provider_id, json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(provider_id) DO UPDATE SET
                     json = excluded.json,
                     updated_at = excluded.updated_at",
                params![snapshot.provider_id, json, now],
            )
            .map_err(|e| EchoError::Storage {
                message: format!(
                    "Failed to save provider usage snapshot for '{}': {e}",
                    snapshot.provider_id
                ),
            })?;
        Ok(())
    }

    pub fn clear_provider_usage(&self) -> Result<()> {
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute("DELETE FROM provider_usage", [])
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to clear provider_usage rows: {e}"),
            })?;
        Ok(())
    }

    pub fn list_local_models(&self) -> Result<Vec<LocalModelRecord>> {
        let guard = self.conn.lock().expect("db lock");
        let mut stmt = guard
            .prepare(
                "SELECT id, kind, filename, path, size_bytes, sha256, license, installed_at
                 FROM local_models ORDER BY installed_at DESC, id ASC",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare local_models query: {e}"),
            })?;
        let rows = stmt
            .query_map([], |r| {
                let size_i64: i64 = r.get(4)?;
                Ok(LocalModelRecord {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    filename: r.get(2)?,
                    path: r.get(3)?,
                    size_bytes: size_i64.max(0) as u64,
                    sha256: r.get(5)?,
                    license: r.get(6)?,
                    installed_at: r.get(7)?,
                })
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to query local_models: {e}"),
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to decode local_models row: {e}"),
            })
    }

    pub fn upsert_local_model(&self, model: &LocalModelRecord) -> Result<()> {
        if model.id.trim().is_empty() {
            return Err(EchoError::Configuration {
                message: "Local model ID cannot be empty.".to_string(),
            });
        }
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO local_models (id, kind, filename, path, size_bytes, sha256, license, installed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                     kind = excluded.kind,
                     filename = excluded.filename,
                     path = excluded.path,
                     size_bytes = excluded.size_bytes,
                     sha256 = excluded.sha256,
                     license = excluded.license,
                     installed_at = excluded.installed_at",
                params![
                    model.id,
                    model.kind,
                    model.filename,
                    model.path,
                    model.size_bytes as i64,
                    model.sha256,
                    model.license,
                    model.installed_at,
                ],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to upsert local model '{}': {e}", model.id),
            })?;
        Ok(())
    }

    pub fn delete_local_model(&self, model_id: &str) -> Result<()> {
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute("DELETE FROM local_models WHERE id = ?1", params![model_id])
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to delete local model '{model_id}': {e}"),
            })?;
        Ok(())
    }

    pub fn create_session(
        &self,
        title: impl Into<String>,
        mode: AppMode,
        model_id: impl Into<String>,
        workspace_id: Option<String>,
    ) -> Result<SessionRecord> {
        self.create_session_with_provider(title, mode, model_id, workspace_id, None)
    }

    pub fn create_session_with_provider(
        &self,
        title: impl Into<String>,
        mode: AppMode,
        model_id: impl Into<String>,
        workspace_id: Option<String>,
        provider_id: Option<String>,
    ) -> Result<SessionRecord> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let mode_json =
            serde_json::to_string(&mode).unwrap_or_else(|_| "\"auto_answer\"".to_string());
        let mode_str = mode_json.trim_matches('"').to_string();
        let rec = SessionRecord {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            mode,
            model_id: model_id.into(),
            workspace_id,
            started_at: now,
            ended_at: None,
            duration_secs: 0,
            total_tokens: 0,
        };

        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO sessions (id, title, mode, model_id, workspace_id, started_at, ended_at, duration_secs, total_tokens, provider_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0, 0, ?7)",
                params![
                    rec.id,
                    rec.title,
                    mode_str,
                    rec.model_id,
                    rec.workspace_id,
                    rec.started_at,
                    provider_id
                ],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create session record: {e}"),
            })?;
        Ok(rec)
    }

    pub fn finish_session(
        &self,
        session_id: &str,
        duration_secs: u64,
        total_tokens: u64,
    ) -> Result<()> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "UPDATE sessions SET ended_at = ?1, duration_secs = ?2, total_tokens = ?3 WHERE id = ?4",
                params![now, duration_secs as i64, total_tokens as i64, session_id],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to finish session record: {e}"),
            })?;
        Ok(())
    }

    pub fn add_turn(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        detected_question: Option<String>,
    ) -> Result<ConversationTurn> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let turn = ConversationTurn {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            detected_question,
            created_at: now,
        };
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute(
                "INSERT INTO conversation_turns (id, session_id, role, content, detected_question, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    turn.id,
                    turn.session_id,
                    turn.role,
                    turn.content,
                    turn.detected_question,
                    turn.created_at
                ],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to save conversation turn: {e}"),
            })?;
        Ok(turn)
    }

    pub fn list_sessions(&self, limit: usize) -> Result<Vec<SessionRecord>> {
        let guard = self.conn.lock().expect("db lock");
        let mut stmt = guard
            .prepare(
                "SELECT id, title, mode, model_id, workspace_id, started_at, ended_at, duration_secs, total_tokens
                 FROM sessions ORDER BY started_at DESC LIMIT ?1",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare sessions query: {e}"),
            })?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let mode_str: String = r.get(2)?;
                let mode: AppMode =
                    serde_json::from_str(&format!("\"{mode_str}\"")).unwrap_or(AppMode::AutoAnswer);
                let dur: i64 = r.get(7)?;
                let toks: i64 = r.get(8)?;
                Ok(SessionRecord {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    mode,
                    model_id: r.get(3)?,
                    workspace_id: r.get(4)?,
                    started_at: r.get(5)?,
                    ended_at: r.get(6)?,
                    duration_secs: dur.max(0) as u64,
                    total_tokens: toks.max(0) as u64,
                })
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to list sessions: {e}"),
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to decode session row: {e}"),
            })
    }

    pub fn get_session_turns(&self, session_id: &str) -> Result<Vec<ConversationTurn>> {
        let guard = self.conn.lock().expect("db lock");
        let mut stmt = guard
            .prepare(
                "SELECT id, session_id, role, content, detected_question, created_at
                 FROM conversation_turns WHERE session_id = ?1 ORDER BY created_at ASC",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare turns query: {e}"),
            })?;
        let rows = stmt
            .query_map(params![session_id], |r| {
                Ok(ConversationTurn {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    detected_question: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to query turns: {e}"),
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to decode turn row: {e}"),
            })
    }

    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        let guard = self.conn.lock().expect("db lock");
        guard
            .execute("DELETE FROM sessions WHERE id = ?1", params![session_id])
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to delete session: {e}"),
            })?;
        Ok(())
    }

    pub fn export_session_markdown(&self, session_id: &str) -> Result<String> {
        let sessions = self.list_sessions(200)?;
        let session = sessions.into_iter().find(|s| s.id == session_id);
        let turns = self.get_session_turns(session_id)?;
        let mut md = String::new();
        if let Some(s) = session {
            md.push_str(&format!(
                "# {}\n\n- Model: `{}`\n- Duration: {}s\n- Total tokens (local/session): {}\n\n---\n\n",
                s.title, s.model_id, s.duration_secs, s.total_tokens
            ));
        } else {
            md.push_str(&format!("# Session {session_id}\n\n"));
        }
        for t in turns {
            let label = if t.role == "user" {
                "Input / Speech"
            } else {
                "Echo AI"
            };
            md.push_str(&format!("### {label}\n"));
            if let Some(q) = &t.detected_question {
                md.push_str(&format!("> **Question:** {q}\n\n"));
            }
            md.push_str(&format!("{}\n\n", t.content));
        }
        Ok(md)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use echo_core::{BillingTier, DEFAULT_GEMINI_SECRET_KEY_ID, PricingTier, ProcessingMode};

    fn cleanup_sqlite_files(path: &Path) {
        let _ = std::fs::remove_file(path);
        let wal = Path::new(&format!("{}-wal", path.display())).to_path_buf();
        let shm = Path::new(&format!("{}-shm", path.display())).to_path_buf();
        let _ = std::fs::remove_file(wal);
        let _ = std::fs::remove_file(shm);
    }

    #[test]
    fn migrates_synthetic_v0_1_1_database_without_data_loss() {
        let db_path =
            std::env::temp_dir().join(format!("echo_v0_1_1_migration_test_{}.db", Uuid::new_v4()));

        // 1. Create an exact v0.1.1 SQLite database on disk (no schema_migrations,
        //    no ai_providers, no provider_usage, no sessions.provider_id column).
        {
            let raw = Connection::open(&db_path).expect("open raw v0.1.1 sqlite");
            raw.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA foreign_keys = ON;

                 CREATE TABLE app_settings (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE sessions (
                     id TEXT PRIMARY KEY,
                     title TEXT NOT NULL,
                     mode TEXT NOT NULL,
                     model_id TEXT NOT NULL,
                     workspace_id TEXT,
                     started_at INTEGER NOT NULL,
                     ended_at INTEGER,
                     duration_secs INTEGER NOT NULL DEFAULT 0,
                     total_tokens INTEGER NOT NULL DEFAULT 0
                 );

                 CREATE TABLE conversation_turns (
                     id TEXT PRIMARY KEY,
                     session_id TEXT NOT NULL,
                     role TEXT NOT NULL,
                     content TEXT NOT NULL,
                     detected_question TEXT,
                     created_at INTEGER NOT NULL,
                     FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
                 );

                 CREATE INDEX idx_turns_session ON conversation_turns(session_id, created_at);

                 CREATE TABLE usage_totals (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );",
            )
            .expect("create v0.1.1 schema");

            // Exact v0.1.1 AppSettings JSON without the 4 new v0.2.0 fields.
            let v011_settings_json = r#"{
                "onboarding_completed": true,
                "billing_tier": "free_only",
                "live_model": "gemini-3.8-live",
                "text_model": "gemini-3.5-flash-lite",
                "app_mode": "auto_answer",
                "answer_profile": "short",
                "response_language": { "kind": "auto" },
                "ui_language": "en",
                "theme": "dark",
                "reduced_power_mode": false,
                "custom_instructions": "Be concise",
                "domain_topic": "Systems Engineering",
                "active_workspace_id": "ws-legacy",
                "audio_mode": { "kind": "system_audio" },
                "system_device_id": "sys-dev-1",
                "mic_device_id": null,
                "overlay": {
                    "always_on_top": true,
                    "opacity": 0.94,
                    "font_size_px": 14,
                    "x": 50,
                    "y": 60,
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

            raw.execute(
                "INSERT INTO app_settings (id, json, updated_at) VALUES (1, ?1, ?2)",
                params![v011_settings_json, 1_700_000_000_i64],
            )
            .expect("insert v0.1.1 settings");

            raw.execute(
                "INSERT INTO sessions (id, title, mode, model_id, workspace_id, started_at, ended_at, duration_secs, total_tokens)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    "sess-v011-1",
                    "Legacy Meeting",
                    "meeting_assistant",
                    "gemini-3.8-live",
                    Some("ws-legacy"),
                    1_700_000_100_i64,
                    Some(1_700_000_400_i64),
                    300_i64,
                    1420_i64
                ],
            )
            .expect("insert v0.1.1 session");

            raw.execute(
                "INSERT INTO conversation_turns (id, session_id, role, content, detected_question, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    "turn-1",
                    "sess-v011-1",
                    "user",
                    "How does WAL mode work?",
                    Some("How does WAL mode work?"),
                    1_700_000_110_i64
                ],
            )
            .expect("insert turn 1");

            raw.execute(
                "INSERT INTO conversation_turns (id, session_id, role, content, detected_question, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    "turn-2",
                    "sess-v011-1",
                    "assistant",
                    "WAL appends writes to a write-ahead log so readers do not block writers.",
                    None::<String>,
                    1_700_000_115_i64
                ],
            )
            .expect("insert turn 2");

            let usage_json = serde_json::to_string(&UsageSnapshot {
                billing_tier: BillingTier::FreeOnly,
                sessions_count: 3,
                audio_seconds_sent: 180,
                image_frames_sent: 2,
                requests_count: 14,
                prompt_tokens: 900,
                response_tokens: 520,
                total_tokens: 1420,
                estimated_cost_usd: 0.0,
                is_local_estimate: true,
                limit_warning: None,
            })
            .expect("serialize usage");

            raw.execute(
                "INSERT INTO usage_totals (id, json, updated_at) VALUES (1, ?1, ?2)",
                params![usage_json, 1_700_000_400_i64],
            )
            .expect("insert v0.1.1 usage");
        }

        // 2. Open with v0.2.0 AppDatabase::open and verify full migration without data loss.
        {
            let db = AppDatabase::open(&db_path).expect("migrate synthetic v0.1.1 db");

            let settings = db.load_settings().expect("load migrated settings");
            assert!(settings.onboarding_completed);
            assert_eq!(settings.billing_tier, BillingTier::FreeOnly);
            assert_eq!(settings.live_model, "gemini-3.8-live");
            assert_eq!(settings.text_model, "gemini-3.5-flash-lite");
            assert_eq!(
                settings.domain_topic.as_deref(),
                Some("Systems Engineering")
            );
            assert_eq!(settings.active_workspace_id.as_deref(), Some("ws-legacy"));
            assert_eq!(settings.processing_mode, ProcessingMode::Cloud);
            assert_eq!(
                settings.active_llm_provider_id.as_deref(),
                Some(DEFAULT_GEMINI_PROVIDER_ID)
            );
            assert_eq!(settings.active_vision_provider_id, None);
            assert_eq!(settings.active_stt_engine, "gemini_live");

            let sessions = db.list_sessions(20).expect("list sessions");
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].id, "sess-v011-1");
            assert_eq!(sessions[0].title, "Legacy Meeting");
            assert_eq!(sessions[0].mode, AppMode::MeetingAssistant);
            assert_eq!(sessions[0].duration_secs, 300);
            assert_eq!(sessions[0].total_tokens, 1420);

            let turns = db
                .get_session_turns("sess-v011-1")
                .expect("get migrated turns");
            assert_eq!(turns.len(), 2);
            assert_eq!(turns[0].role, "user");
            assert_eq!(
                turns[0].detected_question.as_deref(),
                Some("How does WAL mode work?")
            );
            assert_eq!(turns[1].role, "assistant");

            let usage = db
                .load_usage()
                .expect("load usage")
                .expect("usage snapshot present");
            assert_eq!(usage.sessions_count, 3);
            assert_eq!(usage.requests_count, 14);
            assert_eq!(usage.total_tokens, 1420);

            let providers = db.list_providers().expect("list seeded providers");
            assert_eq!(providers.len(), 1);
            let gemini = &providers[0];
            assert_eq!(gemini.id, DEFAULT_GEMINI_PROVIDER_ID);
            assert_eq!(gemini.kind, ProviderKind::Gemini);
            assert_eq!(gemini.secret_key_id, DEFAULT_GEMINI_SECRET_KEY_ID);
            assert_eq!(gemini.secret_key_id, "gemini_api_key");
            assert_eq!(gemini.live_model.as_deref(), Some("gemini-3.8-live"));
            assert_eq!(gemini.default_model, "gemini-3.5-flash-lite");
            assert!(gemini.enabled);

            // Verify schema_migrations and sessions.provider_id column exist.
            let guard = db.conn.lock().expect("db lock");
            let mut m_stmt = guard
                .prepare("SELECT version, name FROM schema_migrations ORDER BY version ASC")
                .expect("prepare migrations query");
            let migrations: Vec<(i64, String)> = m_stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .expect("query migrations")
                .collect::<std::result::Result<Vec<_>, _>>()
                .expect("collect migrations");
            assert_eq!(
                migrations,
                vec![
                    (1, "v1_baseline".to_string()),
                    (2, "v2_multi_provider".to_string()),
                    (3, "v3_hybrid_stt".to_string()),
                    (4, "v4_offline_ai".to_string()),
                ]
            );

            let mut col_stmt = guard
                .prepare("PRAGMA table_info(sessions)")
                .expect("table_info");
            let cols: Vec<String> = col_stmt
                .query_map([], |r| r.get(1))
                .expect("query table_info")
                .collect::<std::result::Result<Vec<_>, _>>()
                .expect("collect cols");
            assert!(cols.iter().any(|c| c == "provider_id"));
        }

        // 3. Re-opening must be strictly idempotent.
        {
            let db_again = AppDatabase::open(&db_path).expect("re-open migrated db");
            let providers = db_again.list_providers().expect("list providers again");
            assert_eq!(providers.len(), 1);
            assert_eq!(providers[0].id, DEFAULT_GEMINI_PROVIDER_ID);
            assert_eq!(providers[0].secret_key_id, "gemini_api_key");

            let sessions = db_again.list_sessions(20).expect("list sessions again");
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].id, "sess-v011-1");

            let turns = db_again
                .get_session_turns("sess-v011-1")
                .expect("get turns again");
            assert_eq!(turns.len(), 2);

            let guard = db_again.conn.lock().expect("db lock");
            let migration_count: i64 = guard
                .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
                .expect("count migrations");
            assert_eq!(migration_count, 4);
        }

        cleanup_sqlite_files(&db_path);
    }

    #[test]
    fn migrates_synthetic_v0_2_0_database_without_data_loss() {
        let db_path =
            std::env::temp_dir().join(format!("echo_v0_2_0_migration_test_{}.db", Uuid::new_v4()));

        // 1. Create an exact v0.2.0 SQLite database on disk (v1_baseline + v2_multi_provider,
        //    ai_providers, provider_usage, sessions.provider_id, NO local_models table).
        {
            let raw = Connection::open(&db_path).expect("open raw v0.2.0 sqlite");
            raw.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA foreign_keys = ON;

                 CREATE TABLE schema_migrations (
                     version INTEGER PRIMARY KEY,
                     name TEXT NOT NULL,
                     applied_at INTEGER NOT NULL
                 );

                 CREATE TABLE app_settings (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE sessions (
                     id TEXT PRIMARY KEY,
                     title TEXT NOT NULL,
                     mode TEXT NOT NULL,
                     model_id TEXT NOT NULL,
                     workspace_id TEXT,
                     started_at INTEGER NOT NULL,
                     ended_at INTEGER,
                     duration_secs INTEGER NOT NULL DEFAULT 0,
                     total_tokens INTEGER NOT NULL DEFAULT 0,
                     provider_id TEXT
                 );

                 CREATE TABLE conversation_turns (
                     id TEXT PRIMARY KEY,
                     session_id TEXT NOT NULL,
                     role TEXT NOT NULL,
                     content TEXT NOT NULL,
                     detected_question TEXT,
                     created_at INTEGER NOT NULL,
                     FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
                 );

                 CREATE INDEX idx_turns_session ON conversation_turns(session_id, created_at);

                 CREATE TABLE usage_totals (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE ai_providers (
                     id TEXT PRIMARY KEY,
                     kind TEXT NOT NULL,
                     enabled INTEGER NOT NULL DEFAULT 1,
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );

                 CREATE TABLE provider_usage (
                     provider_id TEXT PRIMARY KEY,
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );",
            )
            .expect("create v0.2.0 schema");

            raw.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (1, 'v1_baseline', ?1)",
                params![1_710_000_000_i64],
            )
            .expect("insert v1 migration");
            raw.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (2, 'v2_multi_provider', ?1)",
                params![1_710_000_001_i64],
            )
            .expect("insert v2 migration");

            // Exact v0.2.0 AppSettings JSON without v0.3.0 `vad` / `local_stt` fields.
            let v020_settings_json = r#"{
                "onboarding_completed": true,
                "billing_tier": "credits_paid",
                "live_model": "gemini-3.8-live",
                "text_model": "gemini-3.8-flash",
                "app_mode": "auto_answer",
                "answer_profile": "technical",
                "response_language": { "kind": "english" },
                "ui_language": "uk",
                "theme": "dark",
                "reduced_power_mode": false,
                "custom_instructions": "Prefer Rust idioms",
                "domain_topic": "Distributed Systems",
                "active_workspace_id": "ws-v020",
                "audio_mode": { "kind": "system_audio" },
                "system_device_id": "sys-dev-2",
                "mic_device_id": null,
                "overlay": {
                    "always_on_top": true,
                    "opacity": 0.92,
                    "font_size_px": 15,
                    "x": 100,
                    "y": 120,
                    "width": 440,
                    "height": 320,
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
                    "max_session_minutes": 90,
                    "max_daily_requests": 1000,
                    "max_estimated_usd": 5.0,
                    "stop_on_limit": true
                },
                "mute_model_audio_output": true,
                "processing_mode": "cloud",
                "active_llm_provider_id": "openai-prod",
                "active_vision_provider_id": "default-gemini",
                "active_stt_engine": "gemini_live"
            }"#;

            raw.execute(
                "INSERT INTO app_settings (id, json, updated_at) VALUES (1, ?1, ?2)",
                params![v020_settings_json, 1_710_000_100_i64],
            )
            .expect("insert v0.2.0 settings");

            let default_gemini =
                ProviderConfig::default_gemini("gemini-3.8-live", "gemini-3.8-flash");
            let openai_prod = ProviderConfig {
                id: "openai-prod".to_string(),
                name: "OpenAI Production".to_string(),
                kind: ProviderKind::OpenAi,
                enabled: true,
                base_url: Some("https://api.openai.com/v1".to_string()),
                default_model: "gpt-4o-mini".to_string(),
                live_model: None,
                pricing_tier: PricingTier::PotentiallyPaid,
                paid_consent_acknowledged: true,
                timeout_secs: 45,
                temperature: Some(0.3),
                max_output_tokens: Some(1500),
                secret_key_id: "provider_openai-prod".to_string(),
            };

            for cfg in [&default_gemini, &openai_prod] {
                let json = serde_json::to_string(cfg).expect("serialize provider");
                raw.execute(
                    "INSERT INTO ai_providers (id, kind, enabled, json, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![cfg.id, provider_kind_to_str(cfg.kind), i64::from(cfg.enabled), json, 1_710_000_110_i64],
                )
                .expect("insert provider");
            }

            let provider_usage = ProviderUsageSnapshot {
                provider_id: "openai-prod".to_string(),
                requests_count: 19,
                prompt_tokens: 4200,
                response_tokens: 1800,
                total_tokens: 6000,
                estimated_cost_usd: 0.045,
                is_local_estimate: true,
                halted_429: false,
            };
            let pu_json = serde_json::to_string(&provider_usage).expect("serialize provider usage");
            raw.execute(
                "INSERT INTO provider_usage (provider_id, json, updated_at) VALUES (?1, ?2, ?3)",
                params!["openai-prod", pu_json, 1_710_000_200_i64],
            )
            .expect("insert provider usage");

            raw.execute(
                "INSERT INTO sessions (id, title, mode, model_id, workspace_id, started_at, ended_at, duration_secs, total_tokens, provider_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    "sess-v020-1",
                    "Architecture Review",
                    "auto_answer",
                    "gpt-4o-mini",
                    Some("ws-v020"),
                    1_710_000_300_i64,
                    Some(1_710_000_900_i64),
                    600_i64,
                    6000_i64,
                    Some("openai-prod"),
                ],
            )
            .expect("insert v0.2.0 session");

            raw.execute(
                "INSERT INTO conversation_turns (id, session_id, role, content, detected_question, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    "turn-v020-1",
                    "sess-v020-1",
                    "user",
                    "How does Raft elect a leader?",
                    Some("How does Raft elect a leader?"),
                    1_710_000_310_i64,
                ],
            )
            .expect("insert v0.2.0 turn");
        }

        // 2. Open with v0.3.0 AppDatabase::open and verify v3_hybrid_stt migration without data loss.
        {
            let db = AppDatabase::open(&db_path).expect("migrate synthetic v0.2.0 db");

            let settings = db.load_settings().expect("load v0.2.0 settings");
            assert!(settings.onboarding_completed);
            assert_eq!(settings.billing_tier, BillingTier::CreditsPaid);
            assert_eq!(
                settings.active_llm_provider_id.as_deref(),
                Some("openai-prod")
            );
            assert_eq!(
                settings.active_vision_provider_id.as_deref(),
                Some(DEFAULT_GEMINI_PROVIDER_ID)
            );
            // v0.3.0 fields default cleanly without clobbering v0.2.0 data.
            assert_eq!(
                settings.local_stt.backend,
                echo_core::LocalSttBackendKind::WhisperServer
            );
            assert!(!settings.local_stt.hybrid_send_images);
            assert_eq!(settings.vad.silence_duration_ms, 700);

            let providers = db.list_providers().expect("list preserved providers");
            assert_eq!(providers.len(), 2);
            assert_eq!(providers[0].id, DEFAULT_GEMINI_PROVIDER_ID);
            assert_eq!(providers[1].id, "openai-prod");
            assert_eq!(providers[1].default_model, "gpt-4o-mini");

            let usages = db
                .list_provider_usage()
                .expect("list preserved provider usage");
            assert_eq!(usages.len(), 1);
            assert_eq!(usages[0].provider_id, "openai-prod");
            assert_eq!(usages[0].requests_count, 19);
            assert_eq!(usages[0].total_tokens, 6000);

            let sessions = db.list_sessions(20).expect("list preserved sessions");
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].id, "sess-v020-1");
            assert_eq!(sessions[0].total_tokens, 6000);

            let turns = db
                .get_session_turns("sess-v020-1")
                .expect("list preserved turns");
            assert_eq!(turns.len(), 1);
            assert_eq!(
                turns[0].detected_question.as_deref(),
                Some("How does Raft elect a leader?")
            );

            // Verify sessions.provider_id row value and v3_hybrid_stt migration entry.
            {
                let guard = db.conn.lock().expect("db lock");
                let sess_provider: Option<String> = guard
                    .query_row(
                        "SELECT provider_id FROM sessions WHERE id = 'sess-v020-1'",
                        [],
                        |r| r.get(0),
                    )
                    .expect("query preserved sessions.provider_id");
                assert_eq!(sess_provider.as_deref(), Some("openai-prod"));

                let mut m_stmt = guard
                    .prepare("SELECT version, name FROM schema_migrations ORDER BY version ASC")
                    .expect("prepare migrations query");
                let migrations: Vec<(i64, String)> = m_stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .expect("query migrations")
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .expect("collect migrations");
                assert_eq!(
                    migrations,
                    vec![
                        (1, "v1_baseline".to_string()),
                        (2, "v2_multi_provider".to_string()),
                        (3, "v3_hybrid_stt".to_string()),
                        (4, "v4_offline_ai".to_string()),
                    ]
                );
            }

            // Exercise local_models CRUD on the migrated DB.
            assert!(
                db.list_local_models()
                    .expect("list empty local models")
                    .is_empty()
            );
            let rec = LocalModelRecord {
                id: "ggml-large-v3-turbo-q5_0".to_string(),
                kind: "stt_whisper_ggml".to_string(),
                filename: "ggml-large-v3-turbo-q5_0.bin".to_string(),
                path: "/tmp/models/ggml-large-v3-turbo-q5_0.bin".to_string(),
                size_bytes: 574_000_000,
                sha256: Some("abc123".to_string()),
                license: "MIT".to_string(),
                installed_at: 1_720_000_000,
            };
            db.upsert_local_model(&rec).expect("upsert local model");
            let listed = db.list_local_models().expect("list local models");
            assert_eq!(listed, vec![rec.clone()]);

            // Upsert update replaces cleanly.
            let updated_rec = LocalModelRecord {
                size_bytes: 574_123_456,
                ..rec
            };
            db.upsert_local_model(&updated_rec)
                .expect("update local model");
            let listed_after = db.list_local_models().expect("list updated local models");
            assert_eq!(listed_after.len(), 1);
            assert_eq!(listed_after[0].size_bytes, 574_123_456);

            db.delete_local_model("ggml-large-v3-turbo-q5_0")
                .expect("delete local model");
            assert!(
                db.list_local_models()
                    .expect("list local models after delete")
                    .is_empty()
            );
        }

        // 3. Re-opening must be strictly idempotent.
        {
            let db_again = AppDatabase::open(&db_path).expect("re-open migrated v0.2.0 db");
            assert_eq!(db_again.list_providers().expect("providers").len(), 2);
            assert_eq!(db_again.list_provider_usage().expect("usage").len(), 1);
            assert_eq!(db_again.list_sessions(20).expect("sessions").len(), 1);

            let guard = db_again.conn.lock().expect("db lock");
            let migration_count: i64 = guard
                .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
                .expect("count migrations");
            assert_eq!(migration_count, 4);
        }

        cleanup_sqlite_files(&db_path);
    }

    #[test]
    fn migrates_synthetic_v0_3_0_database_without_data_loss() {
        let db_path =
            std::env::temp_dir().join(format!("echo_v0_3_0_migration_test_{}.db", Uuid::new_v4()));
        {
            let conn = Connection::open(&db_path).expect("create synthetic v0.3.0 db");
            conn.execute_batch(
                "CREATE TABLE schema_migrations (
                     version INTEGER PRIMARY KEY,
                     name TEXT NOT NULL,
                     applied_at INTEGER NOT NULL
                 );
                 INSERT INTO schema_migrations (version, name, applied_at) VALUES
                     (1, 'v1_baseline', 1700000000),
                     (2, 'v2_multi_provider', 1700000100),
                     (3, 'v3_hybrid_stt', 1700000200);
                 CREATE TABLE app_settings (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE usage_state (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE sessions (
                     id TEXT PRIMARY KEY,
                     title TEXT NOT NULL,
                     app_mode TEXT NOT NULL,
                     model_id TEXT NOT NULL,
                     workspace_id TEXT,
                     started_at INTEGER NOT NULL,
                     ended_at INTEGER,
                     duration_secs INTEGER NOT NULL DEFAULT 0,
                     total_tokens INTEGER NOT NULL DEFAULT 0,
                     provider_id TEXT
                 );
                 CREATE TABLE conversation_turns (
                     id TEXT PRIMARY KEY,
                     session_id TEXT NOT NULL,
                     role TEXT NOT NULL,
                     content TEXT NOT NULL,
                     detected_question TEXT,
                     created_at INTEGER NOT NULL
                 );
                 CREATE TABLE ai_providers (
                     id TEXT PRIMARY KEY,
                     kind TEXT NOT NULL,
                     enabled INTEGER NOT NULL DEFAULT 1,
                     json TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE provider_usage (
                     provider_id TEXT PRIMARY KEY,
                     requests_count INTEGER NOT NULL DEFAULT 0,
                     prompt_tokens INTEGER NOT NULL DEFAULT 0,
                     response_tokens INTEGER NOT NULL DEFAULT 0,
                     total_tokens INTEGER NOT NULL DEFAULT 0,
                     estimated_cost_usd REAL NOT NULL DEFAULT 0.0,
                     halted_429 INTEGER NOT NULL DEFAULT 0,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE local_models (
                     id TEXT PRIMARY KEY,
                     kind TEXT NOT NULL,
                     filename TEXT NOT NULL,
                     path TEXT NOT NULL,
                     size_bytes INTEGER NOT NULL,
                     sha256 TEXT,
                     license TEXT NOT NULL,
                     installed_at INTEGER NOT NULL
                 );
                 INSERT INTO local_models (id, kind, filename, path, size_bytes, sha256, license, installed_at)
                 VALUES ('ggml-tiny-q5_1', 'stt_whisper_ggml', 'ggml-tiny-q5_1.bin', '/tmp/ggml-tiny-q5_1.bin', 32152673, NULL, 'MIT', 1700000200);",
            )
            .expect("seed v0.3.0 schema");
        }

        let db = AppDatabase::open(&db_path).expect("migrate v0.3.0 db to v0.4.0");
        let models = db.list_local_models().expect("list migrated local_models");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "ggml-tiny-q5_1");

        {
            let guard = db.conn.lock().expect("db lock");
            let v4_applied: i64 = guard
                .query_row(
                    "SELECT COUNT(*) FROM schema_migrations WHERE version = 4",
                    [],
                    |r| r.get(0),
                )
                .expect("check v4 migration");
            assert_eq!(v4_applied, 1);
        }

        drop(db);
        cleanup_sqlite_files(&db_path);
    }

    #[test]
    fn provider_and_usage_crud_protects_default_gemini() {
        let db = AppDatabase::open_in_memory().expect("open in-memory db");

        // Fresh DB seeds default-gemini.
        let initial = db.list_providers().expect("list initial providers");
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].id, DEFAULT_GEMINI_PROVIDER_ID);

        // Deleting default-gemini is rejected.
        let del_err = db
            .delete_provider(DEFAULT_GEMINI_PROVIDER_ID)
            .expect_err("default-gemini must be protected");
        assert!(matches!(del_err, EchoError::Configuration { .. }));

        // Upsert custom provider.
        let openai = ProviderConfig {
            id: "openai-main".to_string(),
            name: "OpenAI".to_string(),
            kind: ProviderKind::OpenAi,
            enabled: true,
            base_url: Some("https://api.openai.com/v1".to_string()),
            default_model: "gpt-4o-mini".to_string(),
            live_model: None,
            pricing_tier: PricingTier::PotentiallyPaid,
            paid_consent_acknowledged: true,
            timeout_secs: 45,
            temperature: Some(0.2),
            max_output_tokens: Some(1024),
            secret_key_id: "provider_openai-main".to_string(),
        };
        db.upsert_provider(&openai).expect("upsert openai");

        let loaded = db
            .get_provider("openai-main")
            .expect("get provider")
            .expect("openai exists");
        assert_eq!(loaded, openai);

        let all = db.list_providers().expect("list all");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, DEFAULT_GEMINI_PROVIDER_ID);
        assert_eq!(all[1].id, "openai-main");

        // Save and list provider usage.
        let usage = ProviderUsageSnapshot {
            provider_id: "openai-main".to_string(),
            requests_count: 5,
            prompt_tokens: 1200,
            response_tokens: 450,
            total_tokens: 1650,
            estimated_cost_usd: 0.012,
            is_local_estimate: true,
            halted_429: false,
        };
        db.save_provider_usage(&usage).expect("save provider usage");
        let usages = db.list_provider_usage().expect("list provider usage");
        assert_eq!(usages, vec![usage]);

        // Deleting custom provider succeeds.
        db.delete_provider("openai-main")
            .expect("delete custom provider");
        assert!(
            db.get_provider("openai-main")
                .expect("get deleted")
                .is_none()
        );
    }
}
