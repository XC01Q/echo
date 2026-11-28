use echo_core::{
    AppMode, AppSettings, ConversationTurn, EchoError, Result, SessionRecord, UsageSnapshot,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;
use uuid::Uuid;

/// Thread-safe SQLite database handle (non-secret app state, sessions, turns, and usage counters).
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

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;

             CREATE TABLE IF NOT EXISTS app_settings (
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
            message: format!("Failed to run SQLite migrations: {e}"),
        })?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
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

    pub fn create_session(
        &self,
        title: impl Into<String>,
        mode: AppMode,
        model_id: impl Into<String>,
        workspace_id: Option<String>,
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
                "INSERT INTO sessions (id, title, mode, model_id, workspace_id, started_at, ended_at, duration_secs, total_tokens)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0, 0)",
                params![rec.id, rec.title, mode_str, rec.model_id, rec.workspace_id, rec.started_at],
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
            md.push_str(&format!("# {}\n\n- Model: `{}`\n- Duration: {}s\n- Total tokens (local/session): {}\n\n---\n\n", s.title, s.model_id, s.duration_secs, s.total_tokens));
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
