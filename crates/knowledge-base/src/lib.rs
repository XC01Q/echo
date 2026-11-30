use async_trait::async_trait;
use echo_core::{EchoError, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use time::{Duration, OffsetDateTime};
use tracing::{info, warn};
use uuid::Uuid;

/// Maximum raw file size read for local text extraction (16 MiB).
pub const MAX_LOCAL_EXTRACT_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum number of entries allowed inside a `.docx` ZIP archive.
pub const MAX_DOCX_ARCHIVE_ENTRIES: usize = 1_024;
/// Maximum uncompressed `word/document.xml` size (8 MiB) for ZIP-bomb protection.
pub const MAX_DOCX_XML_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum XML element nesting depth allowed while parsing `word/document.xml`.
pub const MAX_DOCX_XML_DEPTH: usize = 128;
/// Maximum total XML parser events allowed per `word/document.xml` (CPU DoS guard).
pub const MAX_DOCX_XML_EVENTS: usize = 250_000;
/// Maximum attributes allowed on a single XML start/empty tag.
pub const MAX_DOCX_TAG_ATTRS: usize = 64;
/// Maximum namespace declarations (`xmlns` / `xmlns:*`) allowed on a single XML tag.
pub const MAX_DOCX_NS_DECLS: usize = 64;
/// Maximum total namespace declarations (`xmlns` / `xmlns:*`) allowed across a document.
pub const MAX_DOCX_TOTAL_NS_DECLS: usize = 512;
/// Uncompressed XML size threshold above which suspicious compression ratios are rejected.
const DOCX_RATIO_CHECK_THRESHOLD_BYTES: u64 = 256 * 1024;
/// Maximum allowed uncompressed/compressed ratio above `DOCX_RATIO_CHECK_THRESHOLD_BYTES`.
const MAX_DOCX_COMPRESSION_RATIO: u64 = 200;
/// Maximum extracted text stored per document in SQLite (200,000 chars).
pub const MAX_EXTRACTED_CHARS: usize = 200_000;
/// Gemini Files API retention TTL (48 hours per `docs/API_RESEARCH.md`).
pub const GEMINI_FILES_TTL_HOURS: i64 = 48;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Pdf,
    Docx,
    Txt,
    Markdown,
    Image,
    SourceCode,
}

impl DocumentKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Txt => "txt",
            Self::Markdown => "markdown",
            Self::Image => "image",
            Self::SourceCode => "source_code",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "pdf" => Self::Pdf,
            "docx" => Self::Docx,
            "txt" => Self::Txt,
            "markdown" => Self::Markdown,
            "image" => Self::Image,
            _ => Self::SourceCode,
        }
    }

    pub fn infer_from_path(path: &Path) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "pdf" => Self::Pdf,
            "docx" => Self::Docx,
            "txt" | "log" | "csv" => Self::Txt,
            "md" | "markdown" => Self::Markdown,
            "png" | "jpg" | "jpeg" | "webp" | "gif" => Self::Image,
            _ => Self::SourceCode,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub domain: Option<String>,
    pub description: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeDocument {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub kind: DocumentKind,
    pub source_path: Option<String>,
    pub cache_path: Option<String>,
    pub size_bytes: u64,
    pub extracted_text: Option<String>,
    pub gemini_file_uri: Option<String>,
    pub gemini_file_name: Option<String>,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

/// Optional async hook for deleting a file from the Gemini Files API (`DELETE /v1beta/{name}`).
#[async_trait]
pub trait RemoteFileDeleter: Send + Sync {
    async fn delete_remote_file(&self, gemini_file_name: &str) -> Result<()>;
}

/// SQLite-backed knowledge-base store for topic workspaces and documents.
#[derive(Clone)]
pub struct KnowledgeBaseStore {
    conn: Arc<Mutex<Connection>>,
    store_dir: Option<PathBuf>,
    allowed_cache_dirs: Arc<Mutex<Vec<PathBuf>>>,
}

impl KnowledgeBaseStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| EchoError::Storage {
                message: format!("Failed to create knowledge-base directory: {e}"),
            })?;
        }
        let conn = Connection::open(db_path).map_err(|e| EchoError::Storage {
            message: format!("Failed to open knowledge-base SQLite DB: {e}"),
        })?;
        let store_dir = db_path.parent().and_then(|parent| {
            if parent.as_os_str().is_empty() {
                std::env::current_dir()
                    .ok()
                    .and_then(|cwd| std::fs::canonicalize(cwd).ok())
            } else {
                std::fs::canonicalize(parent).ok()
            }
        });
        Self::from_connection(conn, store_dir)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| EchoError::Storage {
            message: format!("Failed to open in-memory SQLite DB: {e}"),
        })?;
        Self::from_connection(conn, None)
    }

    fn from_connection(conn: Connection, store_dir: Option<PathBuf>) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS kb_workspaces (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 domain TEXT,
                 description TEXT,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS kb_documents (
                 id TEXT PRIMARY KEY,
                 workspace_id TEXT NOT NULL,
                 title TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 source_path TEXT,
                 cache_path TEXT,
                 size_bytes INTEGER NOT NULL,
                 extracted_text TEXT,
                 gemini_file_uri TEXT,
                 gemini_file_name TEXT,
                 expires_at INTEGER,
                 created_at INTEGER NOT NULL,
                 FOREIGN KEY(workspace_id) REFERENCES kb_workspaces(id) ON DELETE CASCADE
             );
             CREATE INDEX IF NOT EXISTS idx_kb_documents_workspace ON kb_documents(workspace_id);",
        )
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to initialize knowledge-base schema: {e}"),
        })?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            store_dir,
            allowed_cache_dirs: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn register_cache_dir(&self, canon_dir: PathBuf) {
        let mut guard = self.allowed_cache_dirs.lock().expect("kb cache dirs lock");
        if !guard.iter().any(|existing| existing == &canon_dir) {
            guard.push(canon_dir);
        }
    }

    pub fn create_workspace(
        &self,
        name: impl Into<String>,
        domain: Option<String>,
        description: Option<String>,
    ) -> Result<Workspace> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(EchoError::Configuration {
                message: "Workspace name cannot be empty.".to_string(),
            });
        }
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let ws = Workspace {
            id: Uuid::new_v4().to_string(),
            name,
            domain,
            description,
            created_at: now,
            updated_at: now,
        };

        let guard = self.conn.lock().expect("kb db lock");
        guard
            .execute(
                "INSERT INTO kb_workspaces (id, name, domain, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    ws.id,
                    ws.name,
                    ws.domain,
                    ws.description,
                    ws.created_at,
                    ws.updated_at
                ],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to insert workspace: {e}"),
            })?;
        Ok(ws)
    }

    pub fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        let guard = self.conn.lock().expect("kb db lock");
        let mut stmt = guard
            .prepare(
                "SELECT id, name, domain, description, created_at, updated_at
                 FROM kb_workspaces ORDER BY updated_at DESC, name ASC",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare workspace query: {e}"),
            })?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Workspace {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    domain: row.get(2)?,
                    description: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to query workspaces: {e}"),
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to decode workspace row: {e}"),
            })
    }

    pub fn get_workspace(&self, workspace_id: &str) -> Result<Option<Workspace>> {
        let guard = self.conn.lock().expect("kb db lock");
        guard
            .query_row(
                "SELECT id, name, domain, description, created_at, updated_at
                 FROM kb_workspaces WHERE id = ?1",
                params![workspace_id],
                |row| {
                    Ok(Workspace {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        domain: row.get(2)?,
                        description: row.get(3)?,
                        created_at: row.get(4)?,
                        updated_at: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to fetch workspace: {e}"),
            })
    }

    /// Add a file from disk into a workspace, extracting local text where supported.
    pub fn add_document_from_file(
        &self,
        workspace_id: &str,
        path: &Path,
        cache_dir: Option<&Path>,
    ) -> Result<KnowledgeDocument> {
        let meta = std::fs::metadata(path).map_err(|e| EchoError::Storage {
            message: format!("Failed to stat document '{}': {e}", path.display()),
        })?;
        let size_bytes = meta.len();
        let kind = DocumentKind::infer_from_path(path);
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let extracted_text = if size_bytes <= MAX_LOCAL_EXTRACT_BYTES {
            extract_text_from_file(path, kind)?
        } else {
            warn!(path = %path.display(), size_bytes, "Skipping local extraction for oversized file");
            None
        };

        let cache_path = if let Some(dir) = cache_dir {
            std::fs::create_dir_all(dir).map_err(|e| EchoError::Storage {
                message: format!("Failed to create cache dir: {e}"),
            })?;
            let canon_dir = std::fs::canonicalize(dir).map_err(|e| EchoError::Storage {
                message: format!("Failed to canonicalize cache dir '{}': {e}", dir.display()),
            })?;
            let safe_name = sanitize_cache_filename(&title);
            let dest = canon_dir.join(format!("{}_{}", Uuid::new_v4(), safe_name));
            if dest.parent() != Some(canon_dir.as_path())
                || dest.components().any(|c| matches!(c, Component::ParentDir))
            {
                return Err(EchoError::Storage {
                    message: "Refusing to write cache file outside cache directory.".to_string(),
                });
            }
            std::fs::copy(path, &dest).map_err(|e| EchoError::Storage {
                message: format!("Failed to copy file to local cache: {e}"),
            })?;
            let canon_dest = std::fs::canonicalize(&dest).map_err(|e| {
                let _ = std::fs::remove_file(&dest);
                EchoError::Storage {
                    message: format!("Failed to verify cached file path: {e}"),
                }
            })?;
            if !canon_dest.starts_with(&canon_dir) || canon_dest == canon_dir {
                let _ = std::fs::remove_file(&dest);
                return Err(EchoError::Storage {
                    message: "Cached file destination escaped cache directory.".to_string(),
                });
            }
            self.register_cache_dir(canon_dir);
            Some(canon_dest.to_string_lossy().to_string())
        } else {
            None
        };

        self.insert_document(
            workspace_id,
            title,
            kind,
            Some(path.to_string_lossy().to_string()),
            cache_path,
            size_bytes,
            extracted_text,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_document(
        &self,
        workspace_id: &str,
        title: impl Into<String>,
        kind: DocumentKind,
        source_path: Option<String>,
        cache_path: Option<String>,
        size_bytes: u64,
        extracted_text: Option<String>,
    ) -> Result<KnowledgeDocument> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let doc = KnowledgeDocument {
            id: Uuid::new_v4().to_string(),
            workspace_id: workspace_id.to_string(),
            title: title.into(),
            kind,
            source_path,
            cache_path,
            size_bytes,
            extracted_text: extracted_text.map(|t| truncate_chars(&t, MAX_EXTRACTED_CHARS)),
            gemini_file_uri: None,
            gemini_file_name: None,
            expires_at: None,
            created_at: now,
        };

        let guard = self.conn.lock().expect("kb db lock");
        guard
            .execute(
                "INSERT INTO kb_documents
                 (id, workspace_id, title, kind, source_path, cache_path, size_bytes, extracted_text,
                  gemini_file_uri, gemini_file_name, expires_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    doc.id,
                    doc.workspace_id,
                    doc.title,
                    doc.kind.as_str(),
                    doc.source_path,
                    doc.cache_path,
                    doc.size_bytes as i64,
                    doc.extracted_text,
                    doc.gemini_file_uri,
                    doc.gemini_file_name,
                    doc.expires_at,
                    doc.created_at
                ],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to insert document: {e}"),
            })?;
        guard
            .execute(
                "UPDATE kb_workspaces SET updated_at = ?1 WHERE id = ?2",
                params![now, doc.workspace_id],
            )
            .ok();

        Ok(doc)
    }

    pub fn list_documents(&self, workspace_id: &str) -> Result<Vec<KnowledgeDocument>> {
        let guard = self.conn.lock().expect("kb db lock");
        let mut stmt = guard
            .prepare(
                "SELECT id, workspace_id, title, kind, source_path, cache_path, size_bytes,
                        extracted_text, gemini_file_uri, gemini_file_name, expires_at, created_at
                 FROM kb_documents WHERE workspace_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to prepare document query: {e}"),
            })?;
        let rows = stmt
            .query_map(params![workspace_id], |row| {
                let kind_str: String = row.get(3)?;
                let size_i64: i64 = row.get(6)?;
                Ok(KnowledgeDocument {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    title: row.get(2)?,
                    kind: DocumentKind::from_db_str(&kind_str),
                    source_path: row.get(4)?,
                    cache_path: row.get(5)?,
                    size_bytes: size_i64.max(0) as u64,
                    extracted_text: row.get(7)?,
                    gemini_file_uri: row.get(8)?,
                    gemini_file_name: row.get(9)?,
                    expires_at: row.get(10)?,
                    created_at: row.get(11)?,
                })
            })
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to query documents: {e}"),
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to decode document row: {e}"),
            })
    }

    /// Record Gemini Files API metadata with 48h TTL.
    pub fn set_gemini_file_metadata(
        &self,
        document_id: &str,
        gemini_file_uri: &str,
        gemini_file_name: &str,
        expires_at: Option<i64>,
    ) -> Result<()> {
        let ttl = expires_at.unwrap_or_else(|| {
            (OffsetDateTime::now_utc() + Duration::hours(GEMINI_FILES_TTL_HOURS)).unix_timestamp()
        });
        let guard = self.conn.lock().expect("kb db lock");
        guard
            .execute(
                "UPDATE kb_documents
                 SET gemini_file_uri = ?1, gemini_file_name = ?2, expires_at = ?3
                 WHERE id = ?4",
                params![gemini_file_uri, gemini_file_name, ttl, document_id],
            )
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to update Gemini file metadata: {e}"),
            })?;
        Ok(())
    }

    /// Delete a document from SQLite, remove its local cache file if present,
    /// and invoke the remote Gemini Files API delete hook if `gemini_file_name` is set.
    pub async fn delete_document(
        &self,
        document_id: &str,
        remote_deleter: Option<&dyn RemoteFileDeleter>,
    ) -> Result<()> {
        let conn = self.conn.clone();
        let doc_id = document_id.to_string();
        let lookup: Option<(Option<String>, Option<String>)> =
            tokio::task::spawn_blocking(move || {
                let guard = conn.lock().expect("kb db lock");
                guard
                    .query_row(
                        "SELECT cache_path, gemini_file_name FROM kb_documents WHERE id = ?1",
                        params![doc_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| EchoError::Storage {
                        message: format!("Failed to look up document for deletion: {e}"),
                    })
            })
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Knowledge-base lookup task panicked: {e}"),
            })??;

        let (cache_path, gemini_file_name) = match lookup {
            Some(pair) => pair,
            None => return Ok(()),
        };

        if let (Some(deleter), Some(remote_name)) = (remote_deleter, gemini_file_name.as_deref()) {
            deleter.delete_remote_file(remote_name).await?;
        }

        let conn = self.conn.clone();
        let store_dir = self.store_dir.clone();
        let allowed_cache_dirs = self
            .allowed_cache_dirs
            .lock()
            .expect("kb cache dirs lock")
            .clone();
        let doc_id = document_id.to_string();
        tokio::task::spawn_blocking(move || {
            if let Some(path) = cache_path {
                let pb = PathBuf::from(&path);
                if pb.symlink_metadata().is_ok() {
                    if is_safe_cache_file(&pb, store_dir.as_deref(), &allowed_cache_dirs) {
                        std::fs::remove_file(&pb).map_err(|e| EchoError::Storage {
                            message: format!(
                                "Failed to remove cached file '{}': {e}",
                                pb.display()
                            ),
                        })?;
                    } else {
                        warn!(
                            path = %pb.display(),
                            "Skipping deletion of out-of-scope or unsafe cache path"
                        );
                    }
                }
            }

            let guard = conn.lock().expect("kb db lock");
            guard
                .execute("DELETE FROM kb_documents WHERE id = ?1", params![doc_id])
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to delete document record: {e}"),
                })?;
            Ok::<(), EchoError>(())
        })
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Knowledge-base delete task panicked: {e}"),
        })??;

        info!(document_id, "Deleted knowledge-base document");
        Ok(())
    }

    /// Delete an entire workspace, cleaning up all cached files and remote Gemini Files API entries.
    pub async fn delete_workspace(
        &self,
        workspace_id: &str,
        remote_deleter: Option<&dyn RemoteFileDeleter>,
    ) -> Result<()> {
        let store = self.clone();
        let ws_id = workspace_id.to_string();
        let docs = tokio::task::spawn_blocking(move || store.list_documents(&ws_id))
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Knowledge-base list task panicked: {e}"),
            })??;

        for doc in docs {
            self.delete_document(&doc.id, remote_deleter).await?;
        }

        let conn = self.conn.clone();
        let ws_id = workspace_id.to_string();
        tokio::task::spawn_blocking(move || {
            let guard = conn.lock().expect("kb db lock");
            guard
                .execute("DELETE FROM kb_workspaces WHERE id = ?1", params![ws_id])
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to delete workspace: {e}"),
                })?;
            Ok::<(), EchoError>(())
        })
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Knowledge-base workspace delete task panicked: {e}"),
        })??;

        info!(workspace_id, "Deleted knowledge-base workspace");
        Ok(())
    }

    /// Build a bounded workspace summary string suitable for `PromptContext.workspace_summary`.
    /// Never dumps unbounded raw files on every turn.
    pub fn build_workspace_summary(&self, workspace_id: &str, max_chars: usize) -> Result<String> {
        self.build_summary_internal(workspace_id, None, max_chars, true)
    }

    /// Build a strictly offline, zero-network workspace summary for `ProcessingMode::Offline`.
    /// Omits any remote `GeminiFile` URIs and prioritizes locally indexed documents matching `query`.
    pub fn build_offline_workspace_summary(
        &self,
        workspace_id: &str,
        query: Option<&str>,
        max_chars: usize,
    ) -> Result<String> {
        self.build_summary_internal(workspace_id, query, max_chars, false)
    }

    fn build_summary_internal(
        &self,
        workspace_id: &str,
        query: Option<&str>,
        max_chars: usize,
        include_remote_uris: bool,
    ) -> Result<String> {
        let ws = self
            .get_workspace(workspace_id)?
            .ok_or_else(|| EchoError::Storage {
                message: format!("Workspace '{workspace_id}' not found."),
            })?;
        let mut docs = self.list_documents(workspace_id)?;

        let mut out = String::new();
        out.push_str(&format!("Workspace: {}", ws.name));
        if let Some(domain) = &ws.domain {
            out.push_str(&format!(" | Domain: {domain}"));
        }
        if let Some(desc) = &ws.description {
            out.push_str(&format!("\nDescription: {}", truncate_chars(desc, 240)));
        }
        out.push_str(&format!("\nDocuments ({}):", docs.len()));

        if docs.is_empty() {
            return Ok(truncate_chars(&out, max_chars));
        }

        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            let terms: Vec<String> = q
                .split(|c: char| !c.is_alphanumeric())
                .map(|t| t.to_ascii_lowercase())
                .filter(|t| t.len() >= 2)
                .collect();
            if !terms.is_empty() {
                docs.sort_by_key(|doc| {
                    let hay_title = doc.title.to_ascii_lowercase();
                    let hay_text = doc
                        .extracted_text
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let score: usize = terms
                        .iter()
                        .map(|t| {
                            let mut pts = 0;
                            if hay_title.contains(t) {
                                pts += 3;
                            }
                            if hay_text.contains(t) {
                                pts += 1;
                            }
                            pts
                        })
                        .sum();
                    std::cmp::Reverse(score)
                });
            }
        }

        let remaining_budget = max_chars.saturating_sub(out.len());
        let per_doc_excerpt = (remaining_budget / docs.len().max(1)).clamp(80, 600);

        for doc in docs {
            if out.len() >= max_chars {
                break;
            }
            let mut entry = format!(
                "\n- [{}] {} ({} bytes)",
                doc.kind.as_str(),
                doc.title,
                doc.size_bytes
            );
            if include_remote_uris && let Some(uri) = &doc.gemini_file_uri {
                entry.push_str(&format!(" [GeminiFile: {uri}]"));
            }
            if let Some(text) = &doc.extracted_text {
                let compact: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !compact.is_empty() {
                    entry.push_str(&format!(": {}", truncate_chars(&compact, per_doc_excerpt)));
                }
            }
            out.push_str(&entry);
        }

        Ok(truncate_chars(&out, max_chars))
    }
}

/// Extract readable text locally for supported document formats.
pub fn extract_text_from_file(path: &Path, kind: DocumentKind) -> Result<Option<String>> {
    match kind {
        DocumentKind::Txt | DocumentKind::Markdown | DocumentKind::SourceCode => {
            let bytes = std::fs::read(path).map_err(|e| EchoError::Storage {
                message: format!("Failed to read text file '{}': {e}", path.display()),
            })?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            Ok(Some(truncate_chars(&text, MAX_EXTRACTED_CHARS)))
        }
        DocumentKind::Docx => {
            let meta = std::fs::metadata(path).map_err(|e| EchoError::Storage {
                message: format!("Failed to stat DOCX '{}': {e}", path.display()),
            })?;
            if meta.len() > MAX_LOCAL_EXTRACT_BYTES {
                return Err(EchoError::Storage {
                    message: format!(
                        "DOCX archive exceeds maximum allowed size ({MAX_LOCAL_EXTRACT_BYTES} bytes)."
                    ),
                });
            }
            let bytes = std::fs::read(path).map_err(|e| EchoError::Storage {
                message: format!("Failed to read DOCX '{}': {e}", path.display()),
            })?;
            extract_docx_text_from_bytes(&bytes).map(Some)
        }
        DocumentKind::Pdf => {
            let bytes = std::fs::read(path).map_err(|e| EchoError::Storage {
                message: format!("Failed to read PDF '{}': {e}", path.display()),
            })?;
            Ok(extract_pdf_literal_text(&bytes))
        }
        DocumentKind::Image => Ok(None),
    }
}

fn validate_docx_entry_name(name: &str, raw_name: &[u8]) -> Result<()> {
    if name.is_empty() || raw_name.is_empty() {
        return Err(EchoError::Storage {
            message: "DOCX archive contains an entry with an empty filename.".to_string(),
        });
    }
    if raw_name.contains(&0) || name.contains('\0') {
        return Err(EchoError::Storage {
            message: "DOCX archive entry contains a NUL byte.".to_string(),
        });
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(EchoError::Storage {
            message: format!("DOCX archive entry '{name}' uses an absolute path."),
        });
    }
    if name.contains('\\') {
        return Err(EchoError::Storage {
            message: format!("DOCX archive entry '{name}' contains forbidden backslash separator."),
        });
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(EchoError::Storage {
            message: format!("DOCX archive entry '{name}' contains a Windows drive prefix."),
        });
    }
    if name.split(['/', '\\']).any(|seg| seg == "..") {
        return Err(EchoError::Storage {
            message: format!("DOCX archive entry '{name}' contains path traversal ('..')."),
        });
    }
    Ok(())
}

fn inspect_tag_attributes(e: &BytesStart<'_>, total_ns_decls: &mut usize) -> Result<()> {
    let mut attr_count: usize = 0;
    let mut tag_ns_decls: usize = 0;

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| EchoError::Storage {
            message: format!("DOCX XML malformed attribute: {err}"),
        })?;
        attr_count += 1;
        if attr_count > MAX_DOCX_TAG_ATTRS {
            return Err(EchoError::Storage {
                message: format!(
                    "DOCX XML element exceeds maximum attribute count ({MAX_DOCX_TAG_ATTRS})."
                ),
            });
        }
        let key = attr.key.as_ref();
        if key == "xmlns" || key.starts_with("xmlns:") {
            tag_ns_decls += 1;
            *total_ns_decls += 1;
            if tag_ns_decls > MAX_DOCX_NS_DECLS {
                return Err(EchoError::Storage {
                    message: format!(
                        "DOCX XML element exceeds maximum namespace declarations ({MAX_DOCX_NS_DECLS})."
                    ),
                });
            }
            if *total_ns_decls > MAX_DOCX_TOTAL_NS_DECLS {
                return Err(EchoError::Storage {
                    message: format!(
                        "DOCX XML exceeds maximum total namespace declarations ({MAX_DOCX_TOTAL_NS_DECLS})."
                    ),
                });
            }
        }
        attr.normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| EchoError::Storage {
                message: format!("DOCX XML invalid attribute value: {err}"),
            })?;
    }

    Ok(())
}

fn sanitize_cache_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("document").trim();
    let mut cleaned: String = base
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
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    let cleaned = cleaned.trim_matches(['.', '_']).to_string();
    let stem_upper = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if cleaned.is_empty() || RESERVED.contains(&stem_upper.as_str()) {
        "document".to_string()
    } else {
        cleaned
    }
}

fn is_safe_cache_file(
    path: &Path,
    store_dir: Option<&Path>,
    allowed_cache_dirs: &[PathBuf],
) -> bool {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return false;
    }
    let Ok(canon_path) = std::fs::canonicalize(path) else {
        return false;
    };
    if allowed_cache_dirs
        .iter()
        .any(|dir| canon_path.starts_with(dir) && canon_path != *dir)
    {
        return true;
    }
    if let Some(base) = store_dir {
        return canon_path.starts_with(base)
            && canon_path
                .parent()
                .is_some_and(|parent| parent != base && parent.starts_with(base));
    }
    false
}

/// Pure-Rust hardened `.docx` text extractor: validates archive structure in memory,
/// reads ONLY `word/document.xml` with bounded decompression, and collects `<w:t>` text runs
/// with paragraph breaks on `</w:p>`. Never extracts any archive entries to disk.
pub fn extract_docx_text_from_bytes(bytes: &[u8]) -> Result<String> {
    if (bytes.len() as u64) > MAX_LOCAL_EXTRACT_BYTES {
        return Err(EchoError::Storage {
            message: format!(
                "DOCX archive exceeds maximum allowed size ({MAX_LOCAL_EXTRACT_BYTES} bytes)."
            ),
        });
    }

    let reader = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| EchoError::Storage {
        message: format!("Invalid DOCX archive: {e}"),
    })?;

    if archive.len() > MAX_DOCX_ARCHIVE_ENTRIES {
        return Err(EchoError::Storage {
            message: format!(
                "DOCX archive contains too many entries ({}, max {MAX_DOCX_ARCHIVE_ENTRIES}).",
                archive.len()
            ),
        });
    }

    // Central directory metadata pre-scan: reject path traversal and symlink entries before reading.
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| EchoError::Storage {
            message: format!("Invalid DOCX archive entry at index {i}: {e}"),
        })?;
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| (mode & 0o170000) == 0o120000)
            || ((entry.external_attributes() >> 16) & 0o170000) == 0o120000
        {
            return Err(EchoError::Storage {
                message: format!("DOCX archive contains forbidden symlink entry at index {i}."),
            });
        }
        let raw_name = entry.name_raw();
        let name = entry.name().map_err(|e| EchoError::Storage {
            message: format!("DOCX archive entry at index {i} has invalid filename: {e}"),
        })?;
        validate_docx_entry_name(name.as_ref(), raw_name)?;
        if entry.enclosed_name().is_none() {
            return Err(EchoError::Storage {
                message: format!("DOCX archive entry '{name}' resolves outside archive root."),
            });
        }
    }

    let doc_xml = archive
        .by_name("word/document.xml")
        .map_err(|e| EchoError::Storage {
            message: format!("DOCX missing word/document.xml: {e}"),
        })?;

    let declared_size = doc_xml.size();
    let compressed_size = doc_xml.compressed_size();

    if declared_size > MAX_DOCX_XML_BYTES {
        return Err(EchoError::Storage {
            message: format!(
                "DOCX word/document.xml exceeds maximum allowed uncompressed size ({MAX_DOCX_XML_BYTES} bytes)."
            ),
        });
    }
    if compressed_size > 0
        && declared_size > DOCX_RATIO_CHECK_THRESHOLD_BYTES
        && (declared_size / compressed_size) > MAX_DOCX_COMPRESSION_RATIO
    {
        return Err(EchoError::Storage {
            message: "DOCX word/document.xml has suspicious compression ratio (possible ZIP bomb)."
                .to_string(),
        });
    }

    // Reserve a small bounded initial capacity; never trust the archive header size blindly.
    let initial_cap = usize::try_from(declared_size.min(64 * 1024)).unwrap_or(64 * 1024);
    let mut xml_bytes = Vec::with_capacity(initial_cap);
    doc_xml
        .take(MAX_DOCX_XML_BYTES + 1)
        .read_to_end(&mut xml_bytes)
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to read word/document.xml: {e}"),
        })?;

    let actual_len = xml_bytes.len() as u64;
    if actual_len > MAX_DOCX_XML_BYTES {
        return Err(EchoError::Storage {
            message: format!(
                "DOCX word/document.xml exceeds maximum allowed uncompressed size ({MAX_DOCX_XML_BYTES} bytes)."
            ),
        });
    }
    if compressed_size > 0
        && actual_len > DOCX_RATIO_CHECK_THRESHOLD_BYTES
        && (actual_len / compressed_size) > MAX_DOCX_COMPRESSION_RATIO
    {
        return Err(EchoError::Storage {
            message: "DOCX word/document.xml has suspicious compression ratio (possible ZIP bomb)."
                .to_string(),
        });
    }

    let xml_str = String::from_utf8(xml_bytes).map_err(|e| EchoError::Storage {
        message: format!("DOCX word/document.xml is not valid UTF-8: {e}"),
    })?;

    let mut xml = Reader::from_str(&xml_str);
    xml.config_mut().trim_text(false);
    xml.config_mut().check_end_names = true;
    xml.config_mut().allow_unmatched_ends = false;
    xml.config_mut().allow_dangling_amp = false;

    let mut out = String::new();
    let max_out_bytes = MAX_EXTRACTED_CHARS.saturating_mul(4).saturating_add(64);
    let mut depth: usize = 0;
    let mut event_count: usize = 0;
    let mut total_ns_decls: usize = 0;
    let mut wt_depth: usize = 0;

    loop {
        event_count += 1;
        if event_count > MAX_DOCX_XML_EVENTS {
            return Err(EchoError::Storage {
                message: format!(
                    "DOCX XML exceeds maximum allowed event count ({MAX_DOCX_XML_EVENTS})."
                ),
            });
        }

        match xml.read_event() {
            Ok(Event::Start(ref e)) => {
                depth = depth.checked_add(1).ok_or_else(|| EchoError::Storage {
                    message: "DOCX XML nesting depth overflow.".to_string(),
                })?;
                if depth > MAX_DOCX_XML_DEPTH {
                    return Err(EchoError::Storage {
                        message: format!(
                            "DOCX XML exceeds maximum nesting depth ({MAX_DOCX_XML_DEPTH})."
                        ),
                    });
                }
                inspect_tag_attributes(e, &mut total_ns_decls)?;
                if e.local_name().as_ref() == "t" {
                    wt_depth += 1;
                }
            }
            Ok(Event::Empty(ref e)) => {
                if depth.saturating_add(1) > MAX_DOCX_XML_DEPTH {
                    return Err(EchoError::Storage {
                        message: format!(
                            "DOCX XML exceeds maximum nesting depth ({MAX_DOCX_XML_DEPTH})."
                        ),
                    });
                }
                inspect_tag_attributes(e, &mut total_ns_decls)?;
            }
            Ok(Event::End(ref e)) => {
                depth = depth.saturating_sub(1);
                let local = e.local_name();
                if local.as_ref() == "t" {
                    wt_depth = wt_depth.saturating_sub(1);
                } else if local.as_ref() == "p"
                    && !out.ends_with('\n')
                    && !out.is_empty()
                    && out.len() <= max_out_bytes
                {
                    out.push('\n');
                }
            }
            Ok(Event::Text(e)) if wt_depth > 0 => {
                if out.len() <= max_out_bytes {
                    out.push_str(&e.xml10_content());
                }
            }
            Ok(Event::CData(e)) if wt_depth > 0 => {
                if out.len() <= max_out_bytes {
                    out.push_str(&e.xml10_content());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if let Some(ch) = e.resolve_char_ref().map_err(|err| EchoError::Storage {
                    message: format!("DOCX XML invalid character reference: {err}"),
                })? {
                    if wt_depth > 0 && out.len() <= max_out_bytes {
                        out.push(ch);
                    }
                } else if let Some(resolved) = quick_xml::escape::resolve_xml_entity(e.as_ref()) {
                    if wt_depth > 0 && out.len() <= max_out_bytes {
                        out.push_str(resolved);
                    }
                } else {
                    return Err(EchoError::Storage {
                        message: format!(
                            "DOCX XML contains unsupported entity reference '&{};'.",
                            e.as_ref()
                        ),
                    });
                }
            }
            Ok(Event::DocType(_)) => {
                return Err(EchoError::Storage {
                    message: "DOCX XML must not contain DOCTYPE declarations.".to_string(),
                });
            }
            Ok(Event::Eof) => {
                if depth != 0 {
                    return Err(EchoError::Storage {
                        message: "DOCX XML ended with unclosed elements.".to_string(),
                    });
                }
                break;
            }
            Err(e) => {
                return Err(EchoError::Storage {
                    message: format!("DOCX XML parse error: {e}"),
                });
            }
            _ => {}
        }
    }

    Ok(truncate_chars(out.trim(), MAX_EXTRACTED_CHARS))
}

/// Lightweight best-effort PDF literal string extractor for uncompressed text streams.
/// Returns `None` if no readable text is found (caller can upload via Gemini Files API).
pub fn extract_pdf_literal_text(bytes: &[u8]) -> Option<String> {
    let raw = String::from_utf8_lossy(bytes);
    let mut collected = String::new();
    let mut in_paren = false;
    let mut escaped = false;
    let mut current = String::new();

    for c in raw.chars() {
        if !in_paren {
            if c == '(' {
                in_paren = true;
                current.clear();
            }
        } else if escaped {
            current.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ')' {
            in_paren = false;
            let trimmed = current.trim();
            if trimmed.len() >= 2 && trimmed.chars().all(|ch| !ch.is_control() || ch == ' ') {
                if !collected.is_empty() {
                    collected.push(' ');
                }
                collected.push_str(trimmed);
                if collected.len() >= MAX_EXTRACTED_CHARS {
                    break;
                }
            }
        } else {
            current.push(c);
        }
    }

    let trimmed = collected.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(truncate_chars(trimmed, MAX_EXTRACTED_CHARS))
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    struct MockRemoteDeleter {
        deleted: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl RemoteFileDeleter for MockRemoteDeleter {
        async fn delete_remote_file(&self, gemini_file_name: &str) -> Result<()> {
            self.deleted
                .lock()
                .unwrap()
                .push(gemini_file_name.to_string());
            Ok(())
        }
    }

    fn build_docx_with_xml(xml: &[u8], options: SimpleFileOptions) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.start_file("word/document.xml", options).unwrap();
            zip.write_all(xml).unwrap();
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn workspace_crud_and_bounded_context_builder() {
        let store = KnowledgeBaseStore::open_in_memory().unwrap();
        let ws = store
            .create_workspace(
                "Atomic Physics",
                Some("Quantum Mechanics".to_string()),
                Some("Lecture notes and Schrodinger equation derivations".to_string()),
            )
            .unwrap();

        let workspaces = store.list_workspaces().unwrap();
        assert_eq!(workspaces.len(), 1);
        assert_eq!(workspaces[0].name, "Atomic Physics");

        let huge_text = "Psi(x,t) ".repeat(1000);
        store
            .insert_document(
                &ws.id,
                "lecture1.md",
                DocumentKind::Markdown,
                None,
                None,
                huge_text.len() as u64,
                Some(huge_text),
            )
            .unwrap();

        let summary = store.build_workspace_summary(&ws.id, 400).unwrap();
        assert!(summary.contains("Atomic Physics"));
        assert!(summary.contains("lecture1.md"));
        assert!(summary.chars().count() <= 400);
    }

    #[test]
    fn extracts_txt_md_and_docx() {
        let tmp = std::env::temp_dir().join(format!("echo_kb_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let md_path = tmp.join("notes.md");
        std::fs::write(&md_path, "# Heading\n\nQuantum harmonic oscillator.").unwrap();
        let extracted_md = extract_text_from_file(&md_path, DocumentKind::Markdown)
            .unwrap()
            .unwrap();
        assert!(extracted_md.contains("Quantum harmonic oscillator."));

        // Build synthetic .docx with namespaces, directory entry, and XML entities.
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.add_directory("word/", SimpleFileOptions::default())
                .unwrap();
            zip.start_file("[Content_Types].xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(
                b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>",
            )
            .unwrap();
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document
                    xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                    xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
                  <w:body>
                    <w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:r><w:t>DOCX &amp; &lt;XML&gt; &#x21; &#65;</w:t></w:r></w:p>
                    <w:p><w:r><w:t>Second &quot;quoted&quot; &apos;paragraph&apos;</w:t></w:r></w:p>
                  </w:body>
                </w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let docx_text = extract_docx_text_from_bytes(&buf.into_inner()).unwrap();
        assert_eq!(
            docx_text,
            "Hello DOCX & <XML> ! A\nSecond \"quoted\" 'paragraph'"
        );

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[tokio::test]
    async fn deletion_cleans_db_local_cache_and_remote_hook() {
        let tmp = std::env::temp_dir().join(format!("echo_kb_del_{}", Uuid::new_v4()));
        let cache_dir = tmp.join("cache");
        std::fs::create_dir_all(&tmp).unwrap();

        let src_file = tmp.join("contract.txt");
        std::fs::write(&src_file, "Confidential clause 1").unwrap();

        let store = KnowledgeBaseStore::open(&tmp.join("kb.sqlite")).unwrap();
        let ws = store.create_workspace("Law", None, None).unwrap();
        let doc = store
            .add_document_from_file(&ws.id, &src_file, Some(&cache_dir))
            .unwrap();

        let cached_path = PathBuf::from(doc.cache_path.as_ref().unwrap());
        assert!(cached_path.exists());

        store
            .set_gemini_file_metadata(
                &doc.id,
                "https://generativelanguage.googleapis.com/v1beta/files/abc123",
                "files/abc123",
                None,
            )
            .unwrap();

        let deleted_remote = Arc::new(Mutex::new(Vec::new()));
        let deleter = MockRemoteDeleter {
            deleted: deleted_remote.clone(),
        };

        store
            .delete_document(&doc.id, Some(&deleter))
            .await
            .unwrap();

        assert!(!cached_path.exists());
        assert_eq!(
            deleted_remote.lock().unwrap().as_slice(),
            &["files/abc123".to_string()]
        );
        assert!(store.list_documents(&ws.id).unwrap().is_empty());

        drop(store);
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn rejects_corrupt_and_truncated_docx_archives() {
        let err_empty = extract_docx_text_from_bytes(b"").unwrap_err();
        assert!(matches!(err_empty, EchoError::Storage { .. }));

        let err_garbage = extract_docx_text_from_bytes(b"not a zip archive at all").unwrap_err();
        assert!(matches!(err_garbage, EchoError::Storage { .. }));

        let valid = build_docx_with_xml(
            b"<w:document><w:body><w:p><w:r><w:t>ok</w:t></w:r></w:p></w:body></w:document>",
            SimpleFileOptions::default(),
        );
        let truncated = &valid[..valid.len() / 2];
        let err_trunc = extract_docx_text_from_bytes(truncated).unwrap_err();
        assert!(matches!(err_trunc, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_oversized_input_docx_archive() {
        let oversized_input = vec![0u8; (MAX_LOCAL_EXTRACT_BYTES as usize) + 1];
        let err = extract_docx_text_from_bytes(&oversized_input).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_missing_document_xml() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.start_file("[Content_Types].xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"<Types/>").unwrap();
            zip.finish().unwrap();
        }
        let err = extract_docx_text_from_bytes(&buf.into_inner()).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_with_too_many_archive_entries() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file("word/document.xml", opts).unwrap();
            zip.write_all(b"<w:document/>").unwrap();
            for i in 0..=MAX_DOCX_ARCHIVE_ENTRIES {
                zip.start_file(format!("extra/f_{i}.txt"), opts).unwrap();
                zip.write_all(b"x").unwrap();
            }
            zip.finish().unwrap();
        }
        let err = extract_docx_text_from_bytes(&buf.into_inner()).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_path_traversal_entries() {
        for bad_name in [
            "../evil.txt",
            "word/../../escape.xml",
            "/etc/passwd",
            "C:\\Windows\\evil.txt",
            "word\\..\\..\\escape.xml",
        ] {
            let mut buf = Cursor::new(Vec::new());
            {
                let mut zip = ZipWriter::new(&mut buf);
                zip.start_file("word/document.xml", SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b"<w:document><w:body><w:p><w:r><w:t>hi</w:t></w:r></w:p></w:body></w:document>")
                    .unwrap();
                zip.start_file(bad_name, SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b"payload").unwrap();
                zip.finish().unwrap();
            }
            let err = extract_docx_text_from_bytes(&buf.into_inner()).unwrap_err();
            assert!(
                matches!(err, EchoError::Storage { .. }),
                "expected rejection for path traversal entry '{bad_name}'"
            );
        }
    }

    #[test]
    fn rejects_docx_symlink_entries() {
        // Case 1: Unix symlink mode bits (0o120777) in external attributes.
        let mut buf1 = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf1);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(
                b"<w:document><w:body><w:p><w:r><w:t>hi</w:t></w:r></w:p></w:body></w:document>",
            )
            .unwrap();
            let sym_opts = SimpleFileOptions::default().external_attributes(0o120777 << 16);
            zip.start_file("word/link.txt", sym_opts).unwrap();
            zip.write_all(b"/etc/passwd").unwrap();
            zip.finish().unwrap();
        }
        let err1 = extract_docx_text_from_bytes(&buf1.into_inner()).unwrap_err();
        assert!(matches!(err1, EchoError::Storage { .. }));

        // Case 2: Explicit ZipWriter::add_symlink.
        let mut buf2 = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf2);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(
                b"<w:document><w:body><w:p><w:r><w:t>hi</w:t></w:r></w:p></w:body></w:document>",
            )
            .unwrap();
            zip.add_symlink(
                "word/sym_target.xml",
                "/etc/shadow",
                SimpleFileOptions::default(),
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let err2 = extract_docx_text_from_bytes(&buf2.into_inner()).unwrap_err();
        assert!(matches!(err2, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_oversized_uncompressed_docx_xml_and_zip_bombs() {
        // Case 1: Declared uncompressed size exceeds MAX_DOCX_XML_BYTES.
        let oversized = vec![b'A'; (MAX_DOCX_XML_BYTES as usize) + 64];
        let zip_declared = build_docx_with_xml(&oversized, SimpleFileOptions::default());
        let err_declared = extract_docx_text_from_bytes(&zip_declared).unwrap_err();
        assert!(matches!(err_declared, EchoError::Storage { .. }));

        // Case 2: High compression ratio ZIP bomb under MAX_DOCX_XML_BYTES (512 KiB of spaces).
        let bomb_payload = vec![b' '; 512 * 1024];
        let zip_ratio = build_docx_with_xml(
            &bomb_payload,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        );
        let err_ratio = extract_docx_text_from_bytes(&zip_ratio).unwrap_err();
        assert!(matches!(err_ratio, EchoError::Storage { .. }));

        // Case 3: Forged header claiming tiny uncompressed size while actual stream overflows MAX_DOCX_XML_BYTES.
        let mut forged = build_docx_with_xml(
            &oversized,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        );
        let fake_size = 64u32.to_le_bytes();
        // Patch Local File Header (PK\x03\x04) uncompressed size at offset 22..26.
        assert_eq!(&forged[0..4], b"PK\x03\x04");
        forged[22..26].copy_from_slice(&fake_size);
        // Patch Central Directory Header (PK\x01\x02) uncompressed size at offset cd + 24..28.
        let cd_pos = forged
            .windows(4)
            .position(|w| w == b"PK\x01\x02")
            .expect("central directory signature");
        forged[cd_pos + 24..cd_pos + 28].copy_from_slice(&fake_size);

        let err_forged = extract_docx_text_from_bytes(&forged).unwrap_err();
        assert!(matches!(err_forged, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_with_excessive_xml_depth() {
        let mut xml = String::from("<w:document>");
        for _ in 0..=MAX_DOCX_XML_DEPTH {
            xml.push_str("<w:p>");
        }
        xml.push_str("<w:t>deep</w:t>");
        for _ in 0..=MAX_DOCX_XML_DEPTH {
            xml.push_str("</w:p>");
        }
        xml.push_str("</w:document>");

        let bytes = build_docx_with_xml(
            xml.as_bytes(),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        );
        let err = extract_docx_text_from_bytes(&bytes).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_with_excessive_xml_events() {
        let mut xml = String::with_capacity((MAX_DOCX_XML_EVENTS + 10) * 6 + 64);
        xml.push_str("<w:document>");
        for _ in 0..=MAX_DOCX_XML_EVENTS {
            xml.push_str("<w:r/>");
        }
        xml.push_str("</w:document>");

        let bytes = build_docx_with_xml(
            xml.as_bytes(),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        );
        let err = extract_docx_text_from_bytes(&bytes).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_docx_with_excessive_attributes_and_namespaces() {
        // Case 1: Single element exceeding MAX_DOCX_TAG_ATTRS.
        let mut xml_attrs = String::from("<w:document><w:p ");
        for i in 0..=MAX_DOCX_TAG_ATTRS {
            xml_attrs.push_str(&format!("a{i}=\"{i}\" "));
        }
        xml_attrs.push_str("/></w:document>");
        let err_attrs = extract_docx_text_from_bytes(&build_docx_with_xml(
            xml_attrs.as_bytes(),
            SimpleFileOptions::default(),
        ))
        .unwrap_err();
        assert!(matches!(err_attrs, EchoError::Storage { .. }));

        // Case 2: Total namespace declarations across elements exceeding MAX_DOCX_TOTAL_NS_DECLS.
        let mut xml_ns = String::from("<w:document>");
        let per_tag = 32;
        let tags = (MAX_DOCX_TOTAL_NS_DECLS / per_tag) + 2;
        for t in 0..tags {
            xml_ns.push_str("<w:p ");
            for i in 0..per_tag {
                xml_ns.push_str(&format!("xmlns:n{t}_{i}=\"urn:ns:{t}:{i}\" "));
            }
            xml_ns.push_str("/>");
        }
        xml_ns.push_str("</w:document>");
        let err_ns = extract_docx_text_from_bytes(&build_docx_with_xml(
            xml_ns.as_bytes(),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        ))
        .unwrap_err();
        assert!(matches!(err_ns, EchoError::Storage { .. }));
    }

    #[test]
    fn rejects_malformed_docx_xml() {
        let cases: &[&[u8]] = &[
            // Mismatched end tag
            b"<w:document><w:body><w:p></w:r></w:body></w:document>",
            // Unclosed elements at EOF
            b"<w:document><w:body><w:p><w:r><w:t>truncated",
            // Malformed attribute syntax
            b"<w:document><w:p badattr=unquoted/></w:document>",
            // Forbidden DOCTYPE declaration (XXE / entity expansion guard)
            b"<?xml version=\"1.0\"?><!DOCTYPE foo [<!ENTITY xxe \"boom\">]><w:document><w:p><w:t>&xxe;</w:t></w:p></w:document>",
            // Unsupported entity reference
            b"<w:document><w:p><w:t>&unknown_entity;</w:t></w:p></w:document>",
        ];

        for xml in cases {
            let bytes = build_docx_with_xml(xml, SimpleFileOptions::default());
            let err = extract_docx_text_from_bytes(&bytes).unwrap_err();
            assert!(matches!(err, EchoError::Storage { .. }));
        }
    }

    #[tokio::test]
    async fn safe_deletion_containment_protects_out_of_scope_paths() {
        assert_eq!(
            sanitize_cache_filename("../evil\\..\\secret.txt"),
            "secret.txt"
        );
        assert_eq!(sanitize_cache_filename("CON.txt"), "document");
        assert_eq!(sanitize_cache_filename(".."), "document");

        let root = std::env::temp_dir().join(format!("echo_kb_scope_{}", Uuid::new_v4()));
        let store_dir = root.join("store");
        let cache_dir = store_dir.join("kb_cache");
        let outside_dir = root.join("outside");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();

        let db_path = store_dir.join("kb.sqlite");
        let store = KnowledgeBaseStore::open(&db_path).unwrap();
        let ws = store.create_workspace("Security", None, None).unwrap();

        // Legitimate cached file inside store_dir/kb_cache (inserted directly like upload_document).
        let legit_cache = cache_dir.join(format!("{}_notes.txt", Uuid::new_v4()));
        std::fs::write(&legit_cache, "legitimate cache").unwrap();
        let legit_doc = store
            .insert_document(
                &ws.id,
                "notes.txt",
                DocumentKind::Txt,
                None,
                Some(legit_cache.to_string_lossy().to_string()),
                16,
                Some("legitimate cache".to_string()),
            )
            .unwrap();

        // Out-of-scope file in a sibling directory.
        let victim_outside = outside_dir.join("victim.txt");
        std::fs::write(&victim_outside, "do not delete").unwrap();
        let bad_outside_doc = store
            .insert_document(
                &ws.id,
                "outside.txt",
                DocumentKind::Txt,
                None,
                Some(victim_outside.to_string_lossy().to_string()),
                13,
                None,
            )
            .unwrap();

        // File directly inside store_dir (not in a cache subdirectory, e.g., sibling DB file).
        let sibling_db = store_dir.join("echo.db");
        std::fs::write(&sibling_db, "important db").unwrap();
        let bad_root_doc = store
            .insert_document(
                &ws.id,
                "echo.db",
                DocumentKind::Txt,
                None,
                Some(sibling_db.to_string_lossy().to_string()),
                12,
                None,
            )
            .unwrap();

        // Path traversal cache_path pointing out of cache_dir.
        let traversal_path = cache_dir
            .join("..")
            .join("..")
            .join("outside")
            .join("victim.txt");
        let bad_traversal_doc = store
            .insert_document(
                &ws.id,
                "traversal.txt",
                DocumentKind::Txt,
                None,
                Some(traversal_path.to_string_lossy().to_string()),
                13,
                None,
            )
            .unwrap();

        store.delete_document(&legit_doc.id, None).await.unwrap();
        store
            .delete_document(&bad_outside_doc.id, None)
            .await
            .unwrap();
        store.delete_document(&bad_root_doc.id, None).await.unwrap();
        store
            .delete_document(&bad_traversal_doc.id, None)
            .await
            .unwrap();

        // Legitimate cache file MUST be deleted; all out-of-scope files MUST remain intact.
        assert!(!legit_cache.exists());
        assert!(victim_outside.exists());
        assert!(sibling_db.exists());
        assert!(store.list_documents(&ws.id).unwrap().is_empty());

        drop(store);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn offline_workspace_summary_omits_gemini_uris_and_ranks_by_local_query() {
        let store = KnowledgeBaseStore::open_in_memory().unwrap();
        let ws = store
            .create_workspace("Offline Docs", Some("Systems".into()), None)
            .unwrap();
        let d1 = store
            .insert_document(
                &ws.id,
                "notes.txt",
                DocumentKind::Txt,
                None,
                None,
                50,
                Some("General meeting notes about coffee.".into()),
            )
            .unwrap();
        store
            .set_gemini_file_metadata(
                &d1.id,
                "https://generativelanguage.googleapis.com/v1beta/files/remote1",
                "files/remote1",
                None,
            )
            .unwrap();
        store
            .insert_document(
                &ws.id,
                "vulkan_guide.md",
                DocumentKind::Markdown,
                None,
                None,
                120,
                Some("AMD Radeon 780M Vulkan UMA memory budget and llama.cpp guide.".into()),
            )
            .unwrap();

        let summary = store
            .build_offline_workspace_summary(&ws.id, Some("Radeon 780M Vulkan"), 1500)
            .unwrap();
        assert!(!summary.contains("GeminiFile:"));
        assert!(!summary.contains("generativelanguage.googleapis.com"));
        let vulkan_pos = summary.find("vulkan_guide.md").unwrap();
        let notes_pos = summary.find("notes.txt").unwrap();
        assert!(
            vulkan_pos < notes_pos,
            "query-matching document should rank first in offline summary"
        );
    }
}
