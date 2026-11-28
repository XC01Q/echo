use async_trait::async_trait;
use chrono::{Duration, Utc};
use echo_core::{EchoError, Result};
use quick_xml::Reader;
use quick_xml::events::Event;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing::{info, warn};
use uuid::Uuid;

/// Maximum raw file size read for local text extraction (16 MiB).
pub const MAX_LOCAL_EXTRACT_BYTES: u64 = 16 * 1024 * 1024;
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
}

impl KnowledgeBaseStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| EchoError::Storage {
                message: format!("Failed to create knowledge-base directory: {e}"),
            })?;
        }
        let conn = Connection::open(db_path).map_err(|e| EchoError::Storage {
            message: format!("Failed to open knowledge-base SQLite DB: {e}"),
        })?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| EchoError::Storage {
            message: format!("Failed to open in-memory SQLite DB: {e}"),
        })?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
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
        })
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
        let now = Utc::now().timestamp();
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
            let dest = dir.join(format!("{}_{}", Uuid::new_v4(), title));
            std::fs::copy(path, &dest).map_err(|e| EchoError::Storage {
                message: format!("Failed to copy file to local cache: {e}"),
            })?;
            Some(dest.to_string_lossy().to_string())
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
        let now = Utc::now().timestamp();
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
        let ttl = expires_at
            .unwrap_or_else(|| (Utc::now() + Duration::hours(GEMINI_FILES_TTL_HOURS)).timestamp());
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
        let doc_id = document_id.to_string();
        tokio::task::spawn_blocking(move || {
            if let Some(path) = cache_path {
                let pb = PathBuf::from(&path);
                if pb.exists() {
                    std::fs::remove_file(&pb).map_err(|e| EchoError::Storage {
                        message: format!("Failed to remove cached file '{}': {e}", pb.display()),
                    })?;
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
        let ws = self
            .get_workspace(workspace_id)?
            .ok_or_else(|| EchoError::Storage {
                message: format!("Workspace '{workspace_id}' not found."),
            })?;
        let docs = self.list_documents(workspace_id)?;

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
            if let Some(uri) = &doc.gemini_file_uri {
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

/// Pure-Rust lightweight `.docx` text extractor: reads `word/document.xml` from ZIP
/// and collects `<w:t>` text runs with paragraph breaks on `</w:p>`.
pub fn extract_docx_text_from_bytes(bytes: &[u8]) -> Result<String> {
    let reader = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| EchoError::Storage {
        message: format!("Invalid DOCX archive: {e}"),
    })?;
    let doc_xml = archive
        .by_name("word/document.xml")
        .map_err(|e| EchoError::Storage {
            message: format!("DOCX missing word/document.xml: {e}"),
        })?;
    let mut xml_str = String::new();
    doc_xml
        .take(MAX_LOCAL_EXTRACT_BYTES + 1)
        .read_to_string(&mut xml_str)
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to read word/document.xml: {e}"),
        })?;
    if (xml_str.len() as u64) > MAX_LOCAL_EXTRACT_BYTES {
        return Err(EchoError::Storage {
            message: format!(
                "DOCX word/document.xml exceeds maximum allowed uncompressed size ({MAX_LOCAL_EXTRACT_BYTES} bytes)."
            ),
        });
    }

    let mut xml = Reader::from_str(&xml_str);
    xml.config_mut().trim_text(false);
    let mut out = String::new();
    let mut in_wt = false;

    loop {
        match xml.read_event() {
            Ok(Event::Start(ref e)) => {
                if e.local_name().as_ref() == b"t" {
                    in_wt = true;
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                if local.as_ref() == b"t" {
                    in_wt = false;
                } else if local.as_ref() == b"p" && !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            }
            Ok(Event::Text(e)) if in_wt => {
                if let Ok(t) = e.unescape() {
                    out.push_str(&t);
                }
            }
            Ok(Event::Eof) => break,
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
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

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

        // Build synthetic .docx
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body>
                    <w:p><w:r><w:t>Hello </w:t></w:r><w:r><w:t>DOCX</w:t></w:r></w:p>
                    <w:p><w:r><w:t>Second paragraph</w:t></w:r></w:p>
                  </w:body>
                </w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let docx_text = extract_docx_text_from_bytes(&buf.into_inner()).unwrap();
        assert_eq!(docx_text, "Hello DOCX\nSecond paragraph");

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
    fn rejects_oversized_uncompressed_docx_xml() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            let oversized = vec![b'A'; (MAX_LOCAL_EXTRACT_BYTES as usize) + 64];
            zip.write_all(&oversized).unwrap();
            zip.finish().unwrap();
        }
        let err = extract_docx_text_from_bytes(&buf.into_inner()).unwrap_err();
        assert!(matches!(err, EchoError::Storage { .. }));
    }
}
