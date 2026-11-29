use crate::whisper::ensure_rustls_provider;
use diagnostics::redact_secrets;
use echo_core::{EchoError, Result};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, StatusCode, redirect};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

const MODEL_LICENSE: &str = "MIT (OpenAI Whisper / whisper.cpp)";
const HF_BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
const MAX_DOWNLOAD_REDIRECTS: usize = 5;
const DOWNLOAD_CONNECT_TIMEOUT_SECS: u64 = 15;
const DOWNLOAD_READ_TIMEOUT_SECS: u64 = 60;
const HASH_CHUNK_BYTES: usize = 64 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 2_684_354_560; // 2.5 GiB hard cap
const MAX_IMPORT_BYTES: u64 = 4_294_967_296; // 4 GiB hard cap

/// Metadata for a curated official `ggerganov/whisper.cpp` GGML model or user-imported `.bin` model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WhisperModelInfo {
    pub id: String,
    pub display_name: String,
    pub filename: String,
    pub size_bytes: u64,
    pub ram_required_mb: u32,
    pub languages: Vec<String>,
    pub license: String,
    pub recommended: bool,
    pub download_url: String,
    pub sha256: Option<String>,
}

/// Installation status of a Whisper GGML model in the local models directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelStatus {
    pub info: WhisperModelInfo,
    pub installed: bool,
    pub local_path: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub partial_bytes: Option<u64>,
}

/// Incremental progress update emitted during model downloads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub resumed: bool,
}

/// Official `ggerganov/whisper.cpp` GGML `.bin` model catalog.
pub struct WhisperModelCatalog;

impl WhisperModelCatalog {
    /// Return all curated official Whisper GGML models.
    pub fn builtin() -> Vec<WhisperModelInfo> {
        let multilingual = || {
            vec![
                "multilingual".to_string(),
                "en".to_string(),
                "uk".to_string(),
                "ru".to_string(),
            ]
        };

        vec![
            WhisperModelInfo {
                id: "ggml-tiny-q5_1".to_string(),
                display_name: "Whisper Tiny (Q5_1 — Fastest)".to_string(),
                filename: "ggml-tiny-q5_1.bin".to_string(),
                size_bytes: 32_152_673,
                ram_required_mb: 125,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-tiny-q5_1.bin"),
                sha256: Some(
                    "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-base-q5_1".to_string(),
                display_name: "Whisper Base (Q5_1 — Lightweight)".to_string(),
                filename: "ggml-base-q5_1.bin".to_string(),
                size_bytes: 59_707_625,
                ram_required_mb: 210,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-base-q5_1.bin"),
                sha256: Some(
                    "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-small-q5_1".to_string(),
                display_name: "Whisper Small (Q5_1 — Balanced)".to_string(),
                filename: "ggml-small-q5_1.bin".to_string(),
                size_bytes: 190_085_487,
                ram_required_mb: 520,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-small-q5_1.bin"),
                sha256: Some(
                    "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-medium-q5_0".to_string(),
                display_name: "Whisper Medium (Q5_0 — High Accuracy)".to_string(),
                filename: "ggml-medium-q5_0.bin".to_string(),
                size_bytes: 539_212_467,
                ram_required_mb: 1_300,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-medium-q5_0.bin"),
                sha256: Some(
                    "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-large-v3-turbo-q5_0".to_string(),
                display_name: "Whisper Large v3 Turbo (Q5_0 — Recommended EN/UK/RU)".to_string(),
                filename: "ggml-large-v3-turbo-q5_0.bin".to_string(),
                size_bytes: 574_041_195,
                ram_required_mb: 1_400,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: true,
                download_url: format!("{HF_BASE_URL}/ggml-large-v3-turbo-q5_0.bin"),
                sha256: Some(
                    "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-large-v3-turbo-q8_0".to_string(),
                display_name: "Whisper Large v3 Turbo (Q8_0 — High Fidelity)".to_string(),
                filename: "ggml-large-v3-turbo-q8_0.bin".to_string(),
                size_bytes: 874_188_075,
                ram_required_mb: 1_900,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-large-v3-turbo-q8_0.bin"),
                sha256: Some(
                    "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1".to_string(),
                ),
            },
            WhisperModelInfo {
                id: "ggml-large-v3-q5_0".to_string(),
                display_name: "Whisper Large v3 (Q5_0 — Maximum Accuracy)".to_string(),
                filename: "ggml-large-v3-q5_0.bin".to_string(),
                size_bytes: 1_081_140_203,
                ram_required_mb: 2_200,
                languages: multilingual(),
                license: MODEL_LICENSE.to_string(),
                recommended: false,
                download_url: format!("{HF_BASE_URL}/ggml-large-v3-q5_0.bin"),
                sha256: Some(
                    "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1".to_string(),
                ),
            },
        ]
    }

    /// Look up a curated model by exact `id`.
    pub fn find(model_id: &str) -> Option<WhisperModelInfo> {
        Self::builtin().into_iter().find(|m| m.id == model_id)
    }

    /// Return the default recommended multilingual model (`ggml-large-v3-turbo-q5_0`).
    pub fn recommended() -> WhisperModelInfo {
        Self::builtin()
            .into_iter()
            .find(|m| m.recommended)
            .expect("catalog always includes a recommended model")
    }
}

/// Strictly validate a model download URL against the HuggingFace HTTPS allowlist.
///
/// Allowed hosts (strictly `https://`, no embedded credentials):
/// - `huggingface.co`
/// - `*.hf.co` (including `cdn-lfs*.hf.co` and XetHub/CDN subdomains under `.hf.co`)
pub fn validate_model_download_url(raw: &str) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EchoError::Configuration {
            message: "Model download URL cannot be empty.".to_string(),
        });
    }

    let parsed = Url::parse(trimmed).map_err(|e| EchoError::Configuration {
        message: format!("Malformed model download URL: {e}"),
    })?;

    if parsed.scheme() != "https" {
        return Err(EchoError::Configuration {
            message: format!(
                "Model downloads strictly require https:// (got '{}').",
                parsed.scheme()
            ),
        });
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(EchoError::Configuration {
            message: "Model download URL must not contain embedded credentials.".to_string(),
        });
    }

    let Some(Host::Domain(domain)) = parsed.host() else {
        return Err(EchoError::Configuration {
            message: "Model download URL must use an allowlisted HuggingFace domain name."
                .to_string(),
        });
    };

    let lower = domain.trim_end_matches('.').to_ascii_lowercase();
    let allowed = lower == "huggingface.co"
        || (lower.ends_with(".hf.co") && lower.len() > ".hf.co".len() && !lower.starts_with('.'));

    if !allowed {
        return Err(EchoError::Configuration {
            message: format!(
                "Model download host '{lower}' is not allowlisted (only huggingface.co and *.hf.co are permitted)."
            ),
        });
    }

    Ok(parsed)
}

/// Safe manager for listing, downloading, resuming, verifying, importing, and deleting
/// local Whisper GGML `.bin` models.
#[derive(Debug, Clone)]
pub struct ModelManager {
    models_dir: PathBuf,
    catalog: Vec<WhisperModelInfo>,
}

impl ModelManager {
    /// Create a `ModelManager` storing `.bin` models under `models_dir`.
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
            catalog: WhisperModelCatalog::builtin(),
        }
    }

    /// Configured local models directory.
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// List status of every curated catalog model plus any user-imported `.bin` models in `models_dir`.
    pub fn list_models_status(&self) -> Result<Vec<ModelStatus>> {
        let mut statuses = Vec::with_capacity(self.catalog.len());
        let mut known_filenames = std::collections::HashSet::new();

        for info in &self.catalog {
            known_filenames.insert(info.filename.to_ascii_lowercase());
            let final_path = self.models_dir.join(&info.filename);
            let part_path = part_path_for(&final_path);

            let (installed, local_path, file_size_bytes) =
                match std::fs::symlink_metadata(&final_path) {
                    Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => (
                        true,
                        Some(final_path.to_string_lossy().into_owned()),
                        Some(meta.len()),
                    ),
                    _ => (false, None, None),
                };

            let partial_bytes = match std::fs::symlink_metadata(&part_path) {
                Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => Some(meta.len()),
                _ => None,
            };

            statuses.push(ModelStatus {
                info: info.clone(),
                installed,
                local_path,
                file_size_bytes,
                partial_bytes,
            });
        }

        // Also surface any user-imported `.bin` models present in `models_dir`.
        if let Ok(entries) = std::fs::read_dir(&self.models_dir) {
            let mut imported: Vec<ModelStatus> = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if !meta.is_file() || meta.file_type().is_symlink() {
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !is_safe_bin_filename(fname) {
                    continue;
                }
                if known_filenames.contains(&fname.to_ascii_lowercase()) {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(fname)
                    .to_string();
                imported.push(ModelStatus {
                    info: WhisperModelInfo {
                        id: stem.clone(),
                        display_name: format!("{stem} (Imported)"),
                        filename: fname.to_string(),
                        size_bytes: meta.len(),
                        ram_required_mb: ((meta.len() / (1024 * 1024)).saturating_mul(2))
                            .clamp(128, 16_384) as u32,
                        languages: vec!["multilingual".to_string()],
                        license: "User Imported".to_string(),
                        recommended: false,
                        download_url: String::new(),
                        sha256: None,
                    },
                    installed: true,
                    local_path: Some(path.to_string_lossy().into_owned()),
                    file_size_bytes: Some(meta.len()),
                    partial_bytes: None,
                });
            }
            imported.sort_by(|a, b| a.info.filename.cmp(&b.info.filename));
            statuses.extend(imported);
        }

        Ok(statuses)
    }

    /// Resolve a safe local `.bin` path inside `models_dir` for a catalog or imported `model_id`.
    pub fn resolve_model_path(&self, model_id: &str) -> Result<PathBuf> {
        let filename = self.filename_for_model_id(model_id)?;
        Ok(self.models_dir.join(filename))
    }

    /// Download a curated model from the official HuggingFace catalog with:
    /// - strict HTTPS allowlist (`huggingface.co`, `*.hf.co`) enforced on initial URL AND every redirect (max 5),
    /// - zero authentication headers sent,
    /// - `.part` temp file + HTTP `Range` resume support,
    /// - optional SHA-256 integrity verification,
    /// - atomic rename to final `.bin` path upon completion.
    pub async fn download_model<F>(
        &self,
        model_id: &str,
        progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        let info = self
            .catalog
            .iter()
            .find(|m| m.id == model_id)
            .cloned()
            .ok_or_else(|| EchoError::Configuration {
                message: format!("Unknown Whisper model ID: '{model_id}'."),
            })?;

        let validated_url = validate_model_download_url(&info.download_url)?;
        let client = build_download_client(true)?;

        self.download_model_internal(&client, &info, validated_url, progress_cb, cancel)
            .await
    }

    /// Test-only helper allowing loopback mock HTTP download/resume/SHA-256 verification tests.
    #[cfg(any(test, feature = "test-helpers"))]
    pub async fn download_model_from_loopback_for_test<F>(
        &self,
        info: &WhisperModelInfo,
        loopback_url: &str,
        progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        let validated = crate::whisper::validate_loopback_stt_url(loopback_url)?;
        let client = build_download_client(false)?;
        self.download_model_internal(&client, info, validated, progress_cb, cancel)
            .await
    }

    async fn download_model_internal<F>(
        &self,
        client: &Client,
        info: &WhisperModelInfo,
        url: Url,
        mut progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        if !is_safe_bin_filename(&info.filename) {
            return Err(EchoError::Configuration {
                message: format!("Invalid model filename '{}'.", info.filename),
            });
        }

        let max_allowed_bytes = if info.size_bytes > 0 {
            info.size_bytes
                .saturating_add(info.size_bytes.div_ceil(20))
                .min(MAX_DOWNLOAD_BYTES)
        } else {
            MAX_DOWNLOAD_BYTES
        };

        if cancel.is_cancelled() {
            return Err(EchoError::Network {
                message: "Model download cancelled.".to_string(),
                recoverable: true,
            });
        }

        tokio::fs::create_dir_all(&self.models_dir)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!(
                    "Failed to create models directory '{}': {e}",
                    self.models_dir.display()
                ),
            })?;

        let final_path = self.models_dir.join(&info.filename);
        let part_path = part_path_for(&final_path);

        // Check existing `.part` file for Range resume.
        let mut existing_bytes = match tokio::fs::symlink_metadata(&part_path).await {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(EchoError::Storage {
                    message: "Refusing to write to symlinked .part file.".to_string(),
                });
            }
            Ok(meta) if meta.is_file() => {
                if meta.len() > max_allowed_bytes {
                    let _ = tokio::fs::remove_file(&part_path).await;
                    return Err(EchoError::Protocol {
                        message: format!(
                            "Partial download for '{}' ({} bytes) exceeds maximum allowed size ({max_allowed_bytes} bytes).",
                            info.id,
                            meta.len()
                        ),
                    });
                }
                meta.len()
            }
            _ => 0,
        };

        // Never attach any Authorization or Cookie headers to model download requests.
        let mut req = client.get(url.clone());
        if existing_bytes > 0 {
            req = req.header(RANGE, format!("bytes={existing_bytes}-"));
        }

        let mut response = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(EchoError::Network {
                    message: "Model download cancelled.".to_string(),
                    recoverable: true,
                });
            }
            res = req.send() => res.map_err(|e| EchoError::Network {
                message: format!(
                    "Failed to start model download for '{}': {}",
                    info.id,
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?,
        };

        // If the server responds 416 Range Not Satisfiable (stale partial file), restart cleanly once.
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE && existing_bytes > 0 {
            let _ = tokio::fs::remove_file(&part_path).await;
            existing_bytes = 0;
            response = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(EchoError::Network {
                        message: "Model download cancelled.".to_string(),
                        recoverable: true,
                    });
                }
                res = client.get(url).send() => res.map_err(|e| EchoError::Network {
                    message: format!(
                        "Failed to restart model download for '{}': {}",
                        info.id,
                        redact_secrets(&e.to_string())
                    ),
                    recoverable: true,
                })?,
            };
        }

        let status = response.status();
        if status != StatusCode::OK && status != StatusCode::PARTIAL_CONTENT {
            return Err(EchoError::Network {
                message: format!(
                    "Model download for '{}' failed with HTTP {status}.",
                    info.id
                ),
                recoverable: status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS,
            });
        }

        let (resumed, content_range_total) = if status == StatusCode::PARTIAL_CONTENT {
            if existing_bytes == 0 {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Unexpected HTTP 206 Partial Content for '{}' without a Range request.",
                        info.id
                    ),
                });
            }
            let content_range_raw = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| EchoError::Protocol {
                    message: format!(
                        "HTTP 206 Partial Content response for '{}' missing valid Content-Range header.",
                        info.id
                    ),
                })?;
            let (range_start, range_end, range_total) = parse_content_range(content_range_raw)
                .ok_or_else(|| EchoError::Protocol {
                    message: format!(
                        "Invalid Content-Range header '{content_range_raw}' for '{}'.",
                        info.id
                    ),
                })?;
            if range_start != existing_bytes {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Content-Range start ({range_start}) does not match partial file offset ({existing_bytes}) for '{}'.",
                        info.id
                    ),
                });
            }
            let range_len = range_end - range_start + 1;
            if let Some(total) = range_total
                && total > max_allowed_bytes
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Model '{}' total size ({total} bytes) exceeds maximum allowed size ({max_allowed_bytes} bytes).",
                        info.id
                    ),
                });
            }
            if existing_bytes
                .checked_add(range_len)
                .is_none_or(|n| n > max_allowed_bytes)
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Resumed download for '{}' exceeds maximum allowed size ({max_allowed_bytes} bytes).",
                        info.id
                    ),
                });
            }
            if let Some(cl) = response.content_length()
                && cl != range_len
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Content-Length ({cl}) does not match Content-Range length ({range_len}) for '{}'.",
                        info.id
                    ),
                });
            }
            (true, range_total)
        } else {
            (false, None)
        };

        if let Some(cl) = response.content_length() {
            let projected = if resumed {
                existing_bytes.checked_add(cl)
            } else {
                Some(cl)
            };
            if projected.is_none_or(|total| total > max_allowed_bytes) {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Model download for '{}' Content-Length exceeds maximum allowed size ({max_allowed_bytes} bytes).",
                        info.id
                    ),
                });
            }
        }

        let mut downloaded_bytes = if resumed { existing_bytes } else { 0 };
        let total_bytes = content_range_total
            .or_else(|| {
                response
                    .content_length()
                    .map(|cl| if resumed { existing_bytes + cl } else { cl })
            })
            .or(if info.size_bytes > 0 {
                Some(info.size_bytes)
            } else {
                None
            });

        let mut file = if resumed {
            tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part_path)
                .await
        } else {
            tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&part_path)
                .await
        }
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to open temporary download file: {e}"),
        })?;

        emit_progress(
            &mut progress_cb,
            &info.id,
            downloaded_bytes,
            total_bytes,
            resumed,
        );

        let mut stream = response.bytes_stream();
        loop {
            let next_chunk = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    let _ = file.flush().await;
                    return Err(EchoError::Network {
                        message: "Model download cancelled (partial file kept for resume).".to_string(),
                        recoverable: true,
                    });
                }
                item = stream.next() => item,
            };

            let Some(chunk_res) = next_chunk else {
                break;
            };
            let chunk = chunk_res.map_err(|e| EchoError::Network {
                message: format!(
                    "Model download stream interrupted: {}",
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?;

            let Some(next_downloaded) = downloaded_bytes
                .checked_add(chunk.len() as u64)
                .filter(|&n| n <= max_allowed_bytes)
            else {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(EchoError::Protocol {
                    message: format!(
                        "Model download for '{}' exceeded maximum allowed size ({max_allowed_bytes} bytes).",
                        info.id
                    ),
                });
            };

            file.write_all(&chunk)
                .await
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed writing model chunk to disk: {e}"),
                })?;

            downloaded_bytes = next_downloaded;
            emit_progress(
                &mut progress_cb,
                &info.id,
                downloaded_bytes,
                total_bytes,
                resumed,
            );
        }

        file.flush().await.map_err(|e| EchoError::Storage {
            message: format!("Failed flushing downloaded model file: {e}"),
        })?;
        file.sync_all().await.map_err(|e| EchoError::Storage {
            message: format!("Failed syncing downloaded model file: {e}"),
        })?;
        drop(file);

        if downloaded_bytes == 0 {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(EchoError::Protocol {
                message: "Downloaded model file was empty (0 bytes).".to_string(),
            });
        }

        // Optional SHA-256 verification before atomic promotion.
        if let Some(expected_sha) = info
            .sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let actual_sha = sha256_file_hex(&part_path).await?;
            if !actual_sha.eq_ignore_ascii_case(expected_sha) {
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(EchoError::Protocol {
                    message: format!(
                        "SHA-256 verification failed for '{}': expected {expected_sha}, got {actual_sha}.",
                        info.id
                    ),
                });
            }
        }

        atomic_replace_file(&part_path, &final_path).await?;
        Ok(final_path)
    }

    /// Safely import a user-supplied local `.bin` Whisper GGML model into `models_dir`.
    ///
    /// Security invariants:
    /// - Rejects path traversal (`..` components).
    /// - Rejects symlinks and non-regular files via `symlink_metadata`.
    /// - Rejects non-`.bin` extensions and unsafe filenames.
    /// - Copies via `.part` temp file and atomically renames into `models_dir`.
    pub async fn import_local_model(&self, source_path: &Path) -> Result<WhisperModelInfo> {
        if source_path.as_os_str().is_empty() {
            return Err(EchoError::Configuration {
                message: "Model import source path cannot be empty.".to_string(),
            });
        }

        for comp in source_path.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(EchoError::Configuration {
                    message: "Model import path must not contain '..' traversal segments."
                        .to_string(),
                });
            }
        }

        let meta = tokio::fs::symlink_metadata(source_path)
            .await
            .map_err(|e| EchoError::Configuration {
                message: format!("Cannot read model source '{}': {e}", source_path.display()),
            })?;

        if meta.file_type().is_symlink() {
            return Err(EchoError::Configuration {
                message: "Refusing to import symlinked model file.".to_string(),
            });
        }
        if !meta.is_file() {
            return Err(EchoError::Configuration {
                message: "Model import path must refer to a regular .bin file.".to_string(),
            });
        }
        validate_import_size(meta.len())?;

        let filename = source_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| EchoError::Configuration {
                message: "Model import path has an invalid UTF-8 filename.".to_string(),
            })?;

        if !is_safe_bin_filename(filename) {
            return Err(EchoError::Configuration {
                message: format!(
                    "Invalid model filename '{filename}': must be a safe '.bin' filename."
                ),
            });
        }

        tokio::fs::create_dir_all(&self.models_dir)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create models directory: {e}"),
            })?;

        let dest_path = self.models_dir.join(filename);
        let part_path = part_path_for(&dest_path);

        if let Ok(dest_meta) = tokio::fs::symlink_metadata(&dest_path).await
            && dest_meta.file_type().is_symlink()
        {
            return Err(EchoError::Storage {
                message: "Refusing to overwrite symlink in models directory.".to_string(),
            });
        }

        if let Ok(part_meta) = tokio::fs::symlink_metadata(&part_path).await {
            if part_meta.file_type().is_symlink() {
                return Err(EchoError::Storage {
                    message: "Refusing to write to symlinked .part file.".to_string(),
                });
            }
            if !part_meta.is_file() {
                return Err(EchoError::Storage {
                    message: "Refusing to overwrite non-file .part path in models directory."
                        .to_string(),
                });
            }
        }

        tokio::fs::copy(source_path, &part_path)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to copy model into models directory: {e}"),
            })?;

        if let Err(err) = atomic_replace_file(&part_path, &dest_path).await {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(err);
        }

        let stem = dest_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename)
            .to_string();

        if let Some(mut catalog_info) = self
            .catalog
            .iter()
            .find(|m| m.filename.eq_ignore_ascii_case(filename))
            .cloned()
        {
            catalog_info.size_bytes = meta.len();
            return Ok(catalog_info);
        }

        Ok(WhisperModelInfo {
            id: stem.clone(),
            display_name: format!("{stem} (Imported)"),
            filename: filename.to_string(),
            size_bytes: meta.len(),
            ram_required_mb: ((meta.len() / (1024 * 1024)).saturating_mul(2)).clamp(128, 16_384)
                as u32,
            languages: vec!["multilingual".to_string()],
            license: "User Imported".to_string(),
            recommended: false,
            download_url: String::new(),
            sha256: None,
        })
    }

    /// Delete an installed (or partially downloaded) model safely from `models_dir`.
    pub async fn delete_model(&self, model_id: &str) -> Result<()> {
        let filename = self.filename_for_model_id(model_id)?;
        let final_path = self.models_dir.join(&filename);
        let part_path = part_path_for(&final_path);

        let mut removed_any = false;

        if let Ok(meta) = tokio::fs::symlink_metadata(&final_path).await {
            if meta.file_type().is_symlink() {
                return Err(EchoError::Storage {
                    message: "Refusing to delete symlinked file in models directory.".to_string(),
                });
            }
            tokio::fs::remove_file(&final_path)
                .await
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to delete model '{}': {e}", info_name(model_id)),
                })?;
            removed_any = true;
        }

        if let Ok(meta) = tokio::fs::symlink_metadata(&part_path).await {
            if meta.file_type().is_symlink() {
                return Err(EchoError::Storage {
                    message: "Refusing to delete symlinked .part file in models directory."
                        .to_string(),
                });
            }
            tokio::fs::remove_file(&part_path)
                .await
                .map_err(|e| EchoError::Storage {
                    message: format!(
                        "Failed to delete partial download for '{}': {e}",
                        info_name(model_id)
                    ),
                })?;
            removed_any = true;
        }

        if !removed_any {
            return Err(EchoError::Configuration {
                message: format!("Model '{model_id}' is not installed."),
            });
        }

        Ok(())
    }

    fn filename_for_model_id(&self, model_id: &str) -> Result<String> {
        let trimmed = model_id.trim();
        if trimmed.is_empty() {
            return Err(EchoError::Configuration {
                message: "Model ID cannot be empty.".to_string(),
            });
        }

        if let Some(info) = self.catalog.iter().find(|m| m.id == trimmed) {
            return Ok(info.filename.clone());
        }

        // Allow safe user-imported model IDs (either stem or `<stem>.bin`).
        let candidate = if trimmed.to_ascii_lowercase().ends_with(".bin") {
            trimmed.to_string()
        } else {
            format!("{trimmed}.bin")
        };

        if !is_safe_bin_filename(&candidate) {
            return Err(EchoError::Configuration {
                message: format!("Invalid or unsafe model ID '{trimmed}'."),
            });
        }

        Ok(candidate)
    }
}

fn info_name(id: &str) -> &str {
    id.trim()
}

pub fn part_path_for(final_path: &Path) -> PathBuf {
    let mut os = final_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn is_safe_bin_filename(filename: &str) -> bool {
    if filename.is_empty()
        || filename.len() > 128
        || filename.starts_with('.')
        || filename.contains("..")
        || filename.contains('/')
        || filename.contains('\\')
    {
        return false;
    }
    if !filename.to_ascii_lowercase().ends_with(".bin") {
        return false;
    }
    filename
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn validate_import_size(len: u64) -> Result<()> {
    if len == 0 {
        return Err(EchoError::Configuration {
            message: "Refusing to import empty (0-byte) model file.".to_string(),
        });
    }
    if len > MAX_IMPORT_BYTES {
        return Err(EchoError::Configuration {
            message: format!(
                "Refusing to import model file exceeding maximum allowed size of 4 GiB ({len} bytes)."
            ),
        });
    }
    Ok(())
}

pub fn parse_content_range(header_val: &str) -> Option<(u64, u64, Option<u64>)> {
    let trimmed = header_val.trim();
    if trimmed.len() < 6 || !trimmed[..6].eq_ignore_ascii_case("bytes ") {
        return None;
    }
    let rest = trimmed[6..].trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let (start_str, end_str) = range_part.split_once('-')?;
    let start: u64 = start_str.trim().parse().ok()?;
    let end: u64 = end_str.trim().parse().ok()?;
    if end < start {
        return None;
    }
    let total = if total_part.trim() == "*" {
        None
    } else {
        let t: u64 = total_part.trim().parse().ok()?;
        if end >= t {
            return None;
        }
        Some(t)
    };
    Some((start, end, total))
}

pub async fn atomic_replace_file(src: &Path, dst: &Path) -> Result<()> {
    match tokio::fs::rename(src, dst).await {
        Ok(()) => Ok(()),
        Err(first_err) => {
            // On Windows, `rename` fails if destination already exists; inspect via symlink_metadata
            // so we neither block the async runtime nor follow a pre-existing symlink.
            match tokio::fs::symlink_metadata(dst).await {
                Ok(dst_meta) if dst_meta.file_type().is_symlink() => Err(EchoError::Storage {
                    message: format!(
                        "Refusing to overwrite symlinked model file '{}'.",
                        dst.display()
                    ),
                }),
                Ok(_) => {
                    tokio::fs::remove_file(dst)
                        .await
                        .map_err(|e| EchoError::Storage {
                            message: format!(
                                "Failed to replace existing model file '{}': {e}",
                                dst.display()
                            ),
                        })?;
                    tokio::fs::rename(src, dst)
                        .await
                        .map_err(|e| EchoError::Storage {
                            message: format!(
                                "Failed to finalize model file '{}': {e}",
                                dst.display()
                            ),
                        })
                }
                Err(_) => Err(EchoError::Storage {
                    message: format!(
                        "Failed to finalize model file '{}': {first_err}",
                        dst.display()
                    ),
                }),
            }
        }
    }
}

pub fn emit_progress<F>(
    cb: &mut F,
    model_id: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    resumed: bool,
) where
    F: FnMut(DownloadProgress),
{
    let percent = match total_bytes {
        Some(total) if total > 0 => {
            ((downloaded_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
        _ => 0.0,
    };
    cb(DownloadProgress {
        model_id: model_id.to_string(),
        downloaded_bytes,
        total_bytes,
        percent,
        resumed,
    });
}

pub fn build_download_client(enforce_hf_allowlist: bool) -> Result<Client> {
    ensure_rustls_provider();

    let policy = if enforce_hf_allowlist {
        redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_DOWNLOAD_REDIRECTS {
                return attempt.error("Too many redirects during model download (max 5).");
            }
            if let Err(err) = validate_model_download_url(attempt.url().as_str()) {
                return attempt.error(err.to_string());
            }
            attempt.follow()
        })
    } else {
        redirect::Policy::limited(MAX_DOWNLOAD_REDIRECTS)
    };

    Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(DOWNLOAD_CONNECT_TIMEOUT_SECS))
        .read_timeout(Duration::from_secs(DOWNLOAD_READ_TIMEOUT_SECS))
        .build()
        .map_err(|e| EchoError::Internal {
            message: format!(
                "Failed to build model download HTTP client: {}",
                redact_secrets(&e.to_string())
            ),
        })
}

// ============================================================================
// Pure-Rust FIPS 180-4 SHA-256 implementation (zero extra third-party crates)
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const SHA256_H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// Streaming pure-Rust FIPS 180-4 SHA-256 hasher.
#[derive(Debug, Clone)]
pub struct Sha256Hasher {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bytes: u64,
}

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256Hasher {
    pub fn new() -> Self {
        Self {
            state: SHA256_H0,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bytes: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);

        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];

            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_bytes.wrapping_mul(8);

        // Append 0x80 byte
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        if self.buffer_len > 56 {
            self.buffer[self.buffer_len..64].fill(0);
            let block = self.buffer;
            self.compress(&block);
            self.buffer_len = 0;
        }

        self.buffer[self.buffer_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let final_block = self.buffer;
        self.compress(&final_block);

        let mut digest = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        digest
    }

    pub fn finalize_hex(self) -> String {
        let digest = self.finalize();
        let mut out = String::with_capacity(64);
        for byte in digest {
            use std::fmt::Write;
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

/// Compute lowercase hex-encoded FIPS 180-4 SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256Hasher::new();
    hasher.update(data);
    hasher.finalize_hex()
}

/// Stream a file in 64 KiB chunks and compute its lowercase hex-encoded SHA-256 digest.
pub async fn sha256_file_hex(path: &Path) -> Result<String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|e| EchoError::Storage {
            message: format!(
                "Failed to open '{}' for SHA-256 hashing: {e}",
                path.display()
            ),
        })?;

    let mut hasher = Sha256Hasher::new();
    let mut buf = vec![0u8; HASH_CHUNK_BYTES];
    loop {
        let n = file.read(&mut buf).await.map_err(|e| EchoError::Storage {
            message: format!(
                "Failed reading '{}' for SHA-256 hashing: {e}",
                path.display()
            ),
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use uuid::Uuid;

    #[test]
    fn sha256_hex_matches_nist_fips_180_4_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn whisper_model_catalog_contains_all_required_official_models() {
        let models = WhisperModelCatalog::builtin();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "ggml-tiny-q5_1",
                "ggml-base-q5_1",
                "ggml-small-q5_1",
                "ggml-medium-q5_0",
                "ggml-large-v3-turbo-q5_0",
                "ggml-large-v3-turbo-q8_0",
                "ggml-large-v3-q5_0",
            ]
        );
        for m in &models {
            assert_eq!(m.license, "MIT (OpenAI Whisper / whisper.cpp)");
            assert!(m.filename.ends_with(".bin"));
            assert!(validate_model_download_url(&m.download_url).is_ok());
            let sha = m
                .sha256
                .as_deref()
                .expect("official catalog model must have verified sha256");
            assert_eq!(sha.len(), 64);
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
        }
        let rec = WhisperModelCatalog::recommended();
        assert_eq!(rec.id, "ggml-large-v3-turbo-q5_0");
        assert!(rec.recommended);
    }

    #[test]
    fn validate_model_download_url_enforces_strict_hf_https_allowlist() {
        assert!(
            validate_model_download_url(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin"
            )
            .is_ok()
        );
        assert!(validate_model_download_url("https://cdn-lfs.hf.co/repos/model.bin").is_ok());
        assert!(validate_model_download_url("https://cdn-lfs-us-1.hf.co/obj/123").is_ok());

        // Reject plaintext HTTP, non-HF domains, lookalike domains, IPs, credentials.
        assert!(validate_model_download_url("http://huggingface.co/ggerganov/model.bin").is_err());
        assert!(validate_model_download_url("https://evil-huggingface.co/model.bin").is_err());
        assert!(validate_model_download_url("https://hf.co.evil.com/model.bin").is_err());
        assert!(validate_model_download_url("https://127.0.0.1/model.bin").is_err());
        assert!(validate_model_download_url("https://user:pass@huggingface.co/model.bin").is_err());
        assert!(validate_model_download_url("file:///tmp/model.bin").is_err());
    }

    fn temp_models_dir() -> PathBuf {
        std::env::temp_dir().join(format!("echo-test-models-{}", Uuid::new_v4().simple()))
    }

    #[tokio::test]
    async fn import_and_delete_model_validates_extension_and_traversal() {
        let dir = temp_models_dir();
        let src_dir = temp_models_dir();
        tokio::fs::create_dir_all(&src_dir).await.unwrap();
        let mgr = ModelManager::new(&dir);

        // Reject non-.bin extension
        let bad_ext = src_dir.join("model.txt");
        tokio::fs::write(&bad_ext, b"fake").await.unwrap();
        assert!(mgr.import_local_model(&bad_ext).await.is_err());

        // Reject path traversal
        let traversal = src_dir.join("..").join("evil.bin");
        assert!(mgr.import_local_model(&traversal).await.is_err());
        assert!(mgr.delete_model("../escape").await.is_err());

        // Valid .bin import succeeds and appears in list_models_status
        let good_src = src_dir.join("custom-whisper.bin");
        tokio::fs::write(&good_src, b"GGML_TEST_PAYLOAD")
            .await
            .unwrap();
        let imported = mgr.import_local_model(&good_src).await.unwrap();
        assert_eq!(imported.id, "custom-whisper");
        assert_eq!(imported.filename, "custom-whisper.bin");

        let statuses = mgr.list_models_status().unwrap();
        let found = statuses
            .iter()
            .find(|s| s.info.id == "custom-whisper")
            .expect("imported model must appear in list_models_status");
        assert!(found.installed);
        assert_eq!(found.file_size_bytes, Some(17));

        // Delete removes model cleanly
        mgr.delete_model("custom-whisper").await.unwrap();
        let statuses_after = mgr.list_models_status().unwrap();
        assert!(!statuses_after.iter().any(|s| s.info.id == "custom-whisper"));

        let _ = tokio::fs::remove_dir_all(&dir).await;
        let _ = tokio::fs::remove_dir_all(&src_dir).await;
    }

    #[tokio::test]
    async fn import_local_model_rejects_symlink_or_non_file_part_path() {
        let dir = temp_models_dir();
        let src_dir = temp_models_dir();
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::create_dir_all(&src_dir).await.unwrap();
        let mgr = ModelManager::new(&dir);

        let src_model = src_dir.join("part-guard-test.bin");
        tokio::fs::write(&src_model, b"GGML_PART_GUARD")
            .await
            .unwrap();

        let part_path = dir.join("part-guard-test.bin.part");

        // 1. Pre-existing directory at `.part` must be rejected cleanly on all platforms.
        tokio::fs::create_dir(&part_path).await.unwrap();
        let err = mgr.import_local_model(&src_model).await.unwrap_err();
        assert!(
            err.to_string().contains("non-file .part path"),
            "unexpected error for directory .part: {err}"
        );
        tokio::fs::remove_dir(&part_path).await.unwrap();

        // 2. Pre-existing symlink at `.part` must be rejected without modifying the symlink target.
        let target_file = src_dir.join("do-not-overwrite.txt");
        tokio::fs::write(&target_file, b"ORIGINAL").await.unwrap();

        #[cfg(unix)]
        let symlink_res = std::os::unix::fs::symlink(&target_file, &part_path);
        #[cfg(windows)]
        let symlink_res = std::os::windows::fs::symlink_file(&target_file, &part_path);

        if symlink_res.is_ok() {
            let err = mgr.import_local_model(&src_model).await.unwrap_err();
            assert!(
                err.to_string().contains("symlinked .part file"),
                "unexpected error for symlinked .part: {err}"
            );
            let untouched = tokio::fs::read(&target_file).await.unwrap();
            assert_eq!(untouched, b"ORIGINAL");
        }

        let _ = tokio::fs::remove_dir_all(&dir).await;
        let _ = tokio::fs::remove_dir_all(&src_dir).await;
    }

    #[tokio::test]
    async fn download_model_supports_range_resume_sha256_verify_and_atomic_rename() {
        let payload = b"GGML_RESUMED_MODEL_BYTES_0123456789_ABCDEF".to_vec();
        let expected_sha = sha256_hex(&payload);
        let dir = temp_models_dir();
        tokio::fs::create_dir_all(&dir).await.unwrap();

        // Pre-seed first 12 bytes in `.part` to verify Range resume.
        let part_file = dir.join("ggml-tiny-q5_1.bin.part");
        tokio::fs::write(&part_file, &payload[..12]).await.unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_payload = payload.clone();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 2048];
            let n = socket.read(&mut req_buf).await.unwrap();
            let req_str = String::from_utf8_lossy(&req_buf[..n]);
            assert!(
                req_str.to_ascii_lowercase().contains("range: bytes=12-"),
                "expected Range: bytes=12- header, got:\n{req_str}"
            );
            let remainder = &server_payload[12..];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 12-{}/{}\r\nConnection: close\r\n\r\n",
                remainder.len(),
                server_payload.len() - 1,
                server_payload.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(remainder).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let mut info = WhisperModelCatalog::find("ggml-tiny-q5_1").unwrap();
        info.size_bytes = payload.len() as u64;
        info.sha256 = Some(expected_sha);

        let mgr = ModelManager::new(&dir);
        let mut updates = Vec::new();
        let installed_path = mgr
            .download_model_from_loopback_for_test(
                &info,
                &format!("http://{addr}/ggml-tiny-q5_1.bin"),
                |p| updates.push(p),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        server.await.unwrap();
        assert!(installed_path.exists());
        assert!(!part_file.exists(), ".part file must be renamed atomically");
        let on_disk = tokio::fs::read(&installed_path).await.unwrap();
        assert_eq!(on_disk, payload);
        assert!(updates.iter().any(|p| p.resumed));
        assert_eq!(
            updates.last().map(|p| p.downloaded_bytes),
            Some(payload.len() as u64)
        );

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn download_model_rejects_sha256_mismatch_and_cleans_up_part() {
        let payload = b"CORRUPTED_GGML_PAYLOAD".to_vec();
        let dir = temp_models_dir();
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_payload = payload.clone();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = socket.read(&mut req_buf).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&server_payload).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let mut info = WhisperModelCatalog::find("ggml-tiny-q5_1").unwrap();
        info.size_bytes = payload.len() as u64;
        info.sha256 = Some("0".repeat(64));

        let mgr = ModelManager::new(&dir);
        let err = mgr
            .download_model_from_loopback_for_test(
                &info,
                &format!("http://{addr}/ggml-tiny-q5_1.bin"),
                |_| {},
                CancellationToken::new(),
            )
            .await
            .unwrap_err();

        server.await.unwrap();
        assert!(err.to_string().contains("SHA-256 verification failed"));
        assert!(!dir.join("ggml-tiny-q5_1.bin").exists());
        assert!(!dir.join("ggml-tiny-q5_1.bin.part").exists());

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[test]
    fn import_size_validation_enforces_4gib_cap() {
        assert!(validate_import_size(0).is_err());
        assert!(validate_import_size(1).is_ok());
        assert!(validate_import_size(MAX_IMPORT_BYTES).is_ok());
        assert!(validate_import_size(MAX_IMPORT_BYTES + 1).is_err());
    }

    #[tokio::test]
    async fn download_model_rejects_oversized_payload_and_bad_content_range() {
        let dir = temp_models_dir();
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let mgr = ModelManager::new(&dir);

        // 1. Oversized streaming payload (no Content-Length) exceeds size_bytes + 5%.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = socket.read(&mut req_buf).await;
            let body = vec![b'A'; 200];
            let header = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let mut info = WhisperModelCatalog::find("ggml-tiny-q5_1").unwrap();
        info.size_bytes = 100; // max_allowed = 105
        info.sha256 = None;
        let err = mgr
            .download_model_from_loopback_for_test(
                &info,
                &format!("http://{addr}/ggml-tiny-q5_1.bin"),
                |_| {},
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        server.await.unwrap();
        assert!(err.to_string().contains("exceeded maximum allowed size"));
        assert!(!dir.join("ggml-tiny-q5_1.bin.part").exists());

        // 2. 206 Partial Content with mismatched Content-Range offset is rejected.
        let part_file = dir.join("ggml-tiny-q5_1.bin.part");
        tokio::fs::write(&part_file, b"0123456789").await.unwrap();

        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let server2 = tokio::spawn(async move {
            let (mut socket, _) = listener2.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = socket.read(&mut req_buf).await;
            let header = "HTTP/1.1 206 Partial Content\r\nContent-Length: 10\r\nContent-Range: bytes 0-9/20\r\nConnection: close\r\n\r\n";
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(b"0123456789").await.unwrap();
            let _ = socket.shutdown().await;
        });

        let err2 = mgr
            .download_model_from_loopback_for_test(
                &info,
                &format!("http://{addr2}/ggml-tiny-q5_1.bin"),
                |_| {},
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        server2.await.unwrap();
        assert!(err2.to_string().contains("Content-Range start"));

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
