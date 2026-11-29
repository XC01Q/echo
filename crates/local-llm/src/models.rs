use diagnostics::redact_secrets;
use echo_core::{EchoError, Result};
use futures_util::StreamExt;
use local_stt::models::{
    atomic_replace_file, build_download_client, emit_progress, parse_content_range, part_path_for,
};
use local_stt::{DownloadProgress, sha256_file_hex, validate_model_download_url};
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use sysinfo::Disks;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use url::Url;

/// GGUF binary magic header (`b"GGUF"`).
pub const GGUF_MAGIC: &[u8; 4] = b"GGUF";
/// Hard upper bound for curated/catalog GGUF downloads (16 GiB).
pub const MAX_GGUF_DOWNLOAD_BYTES: u64 = 16 * 1024 * 1024 * 1024;
/// Hard upper bound for user-imported `.gguf` files (32 GiB).
pub const MAX_GGUF_IMPORT_BYTES: u64 = 32 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    Catalog,
    Imported,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalLlmModelEntry {
    pub id: String,
    pub filename: String,
    pub display_name: String,
    pub quantization: String,
    pub parameter_size: String,
    pub size_bytes: u64,
    pub ram_required_mb: u32,
    pub license: String,
    pub recommended: bool,
    pub installed: bool,
    pub installed_path: Option<String>,
    pub installed_bytes: Option<u64>,
    pub download_url: Option<String>,
    pub sha256: Option<String>,
    pub source: ModelSource,
}

#[derive(Debug, Clone)]
pub struct LlmCatalogSpec {
    pub id: String,
    pub filename: String,
    pub display_name: String,
    pub quantization: String,
    pub parameter_size: String,
    pub size_bytes: u64,
    pub ram_required_mb: u32,
    pub license: String,
    pub recommended: bool,
    pub download_url: String,
    pub sha256: Option<String>,
}

/// Curated GGUF catalog with exact HuggingFace Git-LFS `sha256` and `size_bytes`.
pub struct LlmModelCatalog;

impl LlmModelCatalog {
    pub fn builtin() -> Vec<LlmCatalogSpec> {
        vec![
            LlmCatalogSpec {
                id: "qwen2.5-1.5b-instruct-q4_k_m".to_string(),
                filename: "qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
                display_name: "Qwen 2.5 1.5B Instruct (Q4_K_M — Eco)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "1.5B".to_string(),
                size_bytes: 1_117_320_736,
                ram_required_mb: 1_650,
                license: "Apache-2.0".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
                sha256: Some("6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e".to_string()),
            },
            LlmCatalogSpec {
                id: "gemma-2-2b-it-q4_k_m".to_string(),
                filename: "gemma-2-2b-it-Q4_K_M.gguf".to_string(),
                display_name: "Gemma 2 2B IT (Q4_K_M — Compact)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "2B".to_string(),
                size_bytes: 1_708_582_752,
                ram_required_mb: 2_300,
                license: "Gemma Terms of Use".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/bartowski/gemma-2-2b-it-GGUF/resolve/main/gemma-2-2b-it-Q4_K_M.gguf".to_string(),
                sha256: Some("e0aee85060f168f0f2d8473d7ea41ce2f3230c1bc1374847505ea599288a7787".to_string()),
            },
            LlmCatalogSpec {
                id: "qwen2.5-3b-instruct-q4_k_m".to_string(),
                filename: "qwen2.5-3b-instruct-q4_k_m.gguf".to_string(),
                display_name: "Qwen 2.5 3B Instruct (Q4_K_M — Recommended Balanced)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "3B".to_string(),
                size_bytes: 2_104_932_768,
                ram_required_mb: 2_800,
                license: "Qwen Research License".to_string(),
                recommended: true,
                download_url: "https://huggingface.co/Qwen/Qwen2.5-3B-Instruct-GGUF/resolve/main/qwen2.5-3b-instruct-q4_k_m.gguf".to_string(),
                sha256: Some("626b4a6678b86442240e33df819e00132d3ba7dddfe1cdc4fbb18e0a9615c62d".to_string()),
            },
            LlmCatalogSpec {
                id: "llama-3.2-3b-instruct-q4_k_m".to_string(),
                filename: "Llama-3.2-3B-Instruct-Q4_K_M.gguf".to_string(),
                display_name: "Llama 3.2 3B Instruct (Q4_K_M — Balanced)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "3B".to_string(),
                size_bytes: 2_019_377_696,
                ram_required_mb: 2_700,
                license: "Llama 3.2 Community License".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/bartowski/Llama-3.2-3B-Instruct-GGUF/resolve/main/Llama-3.2-3B-Instruct-Q4_K_M.gguf".to_string(),
                sha256: Some("6c1a2b41161032677be168d354123594c0e6e67d2b9227c84f296ad037c728ff".to_string()),
            },
            LlmCatalogSpec {
                id: "phi-3.5-mini-instruct-q4_k_m".to_string(),
                filename: "Phi-3.5-mini-instruct-Q4_K_M.gguf".to_string(),
                display_name: "Phi 3.5 Mini Instruct (Q4_K_M — MIT)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "3.8B".to_string(),
                size_bytes: 2_393_232_672,
                ram_required_mb: 3_100,
                license: "MIT".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/bartowski/Phi-3.5-mini-instruct-GGUF/resolve/main/Phi-3.5-mini-instruct-Q4_K_M.gguf".to_string(),
                sha256: Some("e4165e3a71af97f1b4820da61079826d8752a2088e313af0c7d346796c38eff5".to_string()),
            },
            LlmCatalogSpec {
                id: "qwen2.5-7b-instruct-q4_k_m".to_string(),
                filename: "Qwen2.5-7B-Instruct-Q4_K_M.gguf".to_string(),
                display_name: "Qwen 2.5 7B Instruct (Q4_K_M — High Quality)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "7B".to_string(),
                size_bytes: 4_683_074_240,
                ram_required_mb: 5_500,
                license: "Apache-2.0".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF/resolve/main/Qwen2.5-7B-Instruct-Q4_K_M.gguf".to_string(),
                sha256: Some("65b8fcd92af6b4fefa935c625d1ac27ea29dcb6ee14589c55a8f115ceaaa1423".to_string()),
            },
            LlmCatalogSpec {
                id: "meta-llama-3.1-8b-instruct-q4_k_m".to_string(),
                filename: "Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf".to_string(),
                display_name: "Llama 3.1 8B Instruct (Q4_K_M — Performance)".to_string(),
                quantization: "Q4_K_M".to_string(),
                parameter_size: "8B".to_string(),
                size_bytes: 4_920_739_232,
                ram_required_mb: 5_800,
                license: "Llama 3.1 Community License".to_string(),
                recommended: false,
                download_url: "https://huggingface.co/bartowski/Meta-Llama-3.1-8B-Instruct-GGUF/resolve/main/Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf".to_string(),
                sha256: Some("7b064f5842bf9532c91456deda288a1b672397a54fa729aa665952863033557c".to_string()),
            },
        ]
    }

    pub fn find(model_id: &str) -> Option<LlmCatalogSpec> {
        let trimmed = model_id.trim();
        Self::builtin()
            .into_iter()
            .find(|m| m.id.eq_ignore_ascii_case(trimmed))
    }

    pub fn recommended() -> LlmCatalogSpec {
        Self::builtin()
            .into_iter()
            .find(|m| m.recommended)
            .expect("GGUF catalog includes a recommended model")
    }
}

/// Safe manager for curated and user-imported local `.gguf` LLM weights.
#[derive(Debug, Clone)]
pub struct LlmModelManager {
    models_dir: PathBuf,
    catalog: Vec<LlmCatalogSpec>,
}

impl LlmModelManager {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
            catalog: LlmModelCatalog::builtin(),
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn resolve_model_path(&self, model_id: &str) -> Result<PathBuf> {
        let filename = self.filename_for_model_id(model_id)?;
        Ok(self.models_dir.join(filename))
    }

    pub fn list_models(&self) -> Result<Vec<LocalLlmModelEntry>> {
        let mut out = Vec::new();
        let mut known_filenames = Vec::new();

        for spec in &self.catalog {
            known_filenames.push(spec.filename.to_ascii_lowercase());
            let path = self.models_dir.join(&spec.filename);
            let (installed, installed_path, installed_bytes) =
                match std::fs::symlink_metadata(&path) {
                    Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => (
                        true,
                        Some(path.to_string_lossy().into_owned()),
                        Some(meta.len()),
                    ),
                    _ => (false, None, None),
                };

            out.push(LocalLlmModelEntry {
                id: spec.id.clone(),
                filename: spec.filename.clone(),
                display_name: spec.display_name.clone(),
                quantization: spec.quantization.clone(),
                parameter_size: spec.parameter_size.clone(),
                size_bytes: spec.size_bytes,
                ram_required_mb: spec.ram_required_mb,
                license: spec.license.clone(),
                recommended: spec.recommended,
                installed,
                installed_path,
                installed_bytes,
                download_url: Some(spec.download_url.clone()),
                sha256: spec.sha256.clone(),
                source: ModelSource::Catalog,
            });
        }

        if let Ok(entries) = std::fs::read_dir(&self.models_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.is_file() {
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !is_safe_gguf_filename(fname) {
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
                let size_bytes = meta.len();
                let ram_mb =
                    ((size_bytes / (1024 * 1024)).saturating_add(700)).clamp(512, 32_768) as u32;
                out.push(LocalLlmModelEntry {
                    id: stem.clone(),
                    filename: fname.to_string(),
                    display_name: format!("{stem} (Imported)"),
                    quantization: infer_quant_from_filename(fname),
                    parameter_size: "Custom".to_string(),
                    size_bytes,
                    ram_required_mb: ram_mb,
                    license: "User Imported".to_string(),
                    recommended: false,
                    installed: true,
                    installed_path: Some(path.to_string_lossy().into_owned()),
                    installed_bytes: Some(size_bytes),
                    download_url: None,
                    sha256: None,
                    source: ModelSource::Imported,
                });
            }
        }

        Ok(out)
    }

    pub async fn download_model<F>(
        &self,
        model_id: &str,
        progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<LocalLlmModelEntry>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        let spec = LlmModelCatalog::find(model_id).ok_or_else(|| EchoError::Configuration {
            message: format!("Unknown curated GGUF model ID '{model_id}'."),
        })?;
        let validated = validate_model_download_url(&spec.download_url)?;
        let client = build_download_client(true)?;
        let final_path = self
            .download_model_internal(&client, &spec, validated, progress_cb, cancel)
            .await?;

        let installed_bytes = tokio::fs::metadata(&final_path)
            .await
            .map(|m| m.len())
            .unwrap_or(spec.size_bytes);

        Ok(LocalLlmModelEntry {
            id: spec.id,
            filename: spec.filename,
            display_name: spec.display_name,
            quantization: spec.quantization,
            parameter_size: spec.parameter_size,
            size_bytes: spec.size_bytes,
            ram_required_mb: spec.ram_required_mb,
            license: spec.license,
            recommended: spec.recommended,
            installed: true,
            installed_path: Some(final_path.to_string_lossy().into_owned()),
            installed_bytes: Some(installed_bytes),
            download_url: Some(spec.download_url),
            sha256: spec.sha256,
            source: ModelSource::Catalog,
        })
    }

    #[doc(hidden)]
    pub async fn download_model_from_loopback_for_test<F>(
        &self,
        spec: &LlmCatalogSpec,
        loopback_url: &str,
        progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        let parsed = Url::parse(loopback_url).map_err(|e| EchoError::Configuration {
            message: format!("Invalid test URL: {e}"),
        })?;
        let is_loopback = parsed
            .host_str()
            .is_some_and(|h| h == "127.0.0.1" || h == "localhost" || h == "[::1]");
        if parsed.scheme() != "http" || !is_loopback {
            return Err(EchoError::Configuration {
                message: "Test helper strictly requires loopback http:// URL.".to_string(),
            });
        }
        let client = build_download_client(false)?;
        self.download_model_internal(&client, spec, parsed, progress_cb, cancel)
            .await
    }

    async fn download_model_internal<F>(
        &self,
        client: &Client,
        spec: &LlmCatalogSpec,
        url: Url,
        mut progress_cb: F,
        cancel: CancellationToken,
    ) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress) + Send,
    {
        if !is_safe_gguf_filename(&spec.filename) {
            return Err(EchoError::Configuration {
                message: format!("Invalid GGUF model filename '{}'.", spec.filename),
            });
        }

        let max_allowed_bytes = if spec.size_bytes > 0 {
            spec.size_bytes
                .saturating_add(spec.size_bytes.div_ceil(20))
                .min(MAX_GGUF_DOWNLOAD_BYTES)
        } else {
            MAX_GGUF_DOWNLOAD_BYTES
        };

        if cancel.is_cancelled() {
            return Err(EchoError::Network {
                message: "GGUF model download cancelled.".to_string(),
                recoverable: true,
            });
        }

        tokio::fs::create_dir_all(&self.models_dir)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!(
                    "Failed to create local LLM models directory '{}': {e}",
                    self.models_dir.display()
                ),
            })?;

        let final_path = self.models_dir.join(&spec.filename);
        let part_path = part_path_for(&final_path);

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
                            "Partial GGUF download for '{}' ({} bytes) exceeds maximum allowed size ({max_allowed_bytes} bytes).",
                            spec.id,
                            meta.len()
                        ),
                    });
                }
                meta.len()
            }
            _ => 0,
        };

        let remaining_needed = spec.size_bytes.saturating_sub(existing_bytes);
        if remaining_needed > 0 {
            ensure_sufficient_disk_space(&self.models_dir, remaining_needed).await?;
        }

        let mut req = client.get(url.clone());
        if existing_bytes > 0 {
            req = req.header(RANGE, format!("bytes={existing_bytes}-"));
        }

        let mut response = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(EchoError::Network {
                    message: "GGUF model download cancelled.".to_string(),
                    recoverable: true,
                });
            }
            res = req.send() => res.map_err(|e| EchoError::Network {
                message: format!(
                    "Failed to start GGUF download for '{}': {}",
                    spec.id,
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?,
        };

        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE && existing_bytes > 0 {
            let _ = tokio::fs::remove_file(&part_path).await;
            existing_bytes = 0;
            if spec.size_bytes > 0 {
                ensure_sufficient_disk_space(&self.models_dir, spec.size_bytes).await?;
            }
            response = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(EchoError::Network {
                        message: "GGUF model download cancelled.".to_string(),
                        recoverable: true,
                    });
                }
                res = client.get(url).send() => res.map_err(|e| EchoError::Network {
                    message: format!(
                        "Failed to restart GGUF download for '{}': {}",
                        spec.id,
                        redact_secrets(&e.to_string())
                    ),
                    recoverable: true,
                })?,
            };
        }

        let status = response.status();
        if status != StatusCode::OK && status != StatusCode::PARTIAL_CONTENT {
            return Err(EchoError::Network {
                message: format!("GGUF download for '{}' failed with HTTP {status}.", spec.id),
                recoverable: status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS,
            });
        }

        let (resumed, content_range_total) = if status == StatusCode::PARTIAL_CONTENT {
            if existing_bytes == 0 {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Unexpected HTTP 206 Partial Content for '{}' without Range header.",
                        spec.id
                    ),
                });
            }
            let content_range_raw = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| EchoError::Protocol {
                    message: format!(
                        "HTTP 206 Partial Content for '{}' missing Content-Range header.",
                        spec.id
                    ),
                })?;
            let (range_start, range_end, range_total) = parse_content_range(content_range_raw)
                .ok_or_else(|| EchoError::Protocol {
                    message: format!(
                        "Invalid Content-Range header '{content_range_raw}' for '{}'.",
                        spec.id
                    ),
                })?;
            if range_start != existing_bytes {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Content-Range start ({range_start}) does not match partial file offset ({existing_bytes}) for '{}'.",
                        spec.id
                    ),
                });
            }
            let range_len = range_end - range_start + 1;
            if let Some(total) = range_total
                && total > max_allowed_bytes
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "GGUF model '{}' total size ({total} bytes) exceeds cap ({max_allowed_bytes} bytes).",
                        spec.id
                    ),
                });
            }
            if existing_bytes
                .checked_add(range_len)
                .is_none_or(|n| n > max_allowed_bytes)
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Resumed GGUF download for '{}' exceeds cap ({max_allowed_bytes} bytes).",
                        spec.id
                    ),
                });
            }
            if let Some(cl) = response.content_length()
                && cl != range_len
            {
                return Err(EchoError::Protocol {
                    message: format!(
                        "Content-Length ({cl}) does not match Content-Range length ({range_len}) for '{}'.",
                        spec.id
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
                        "GGUF download for '{}' Content-Length exceeds cap ({max_allowed_bytes} bytes).",
                        spec.id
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
            .or(if spec.size_bytes > 0 {
                Some(spec.size_bytes)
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
            message: format!("Failed to open temporary GGUF download file: {e}"),
        })?;

        emit_progress(
            &mut progress_cb,
            &spec.id,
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
                        message: "GGUF model download cancelled (partial file kept for resume).".to_string(),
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
                    "GGUF download stream interrupted: {}",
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
                        "GGUF download for '{}' exceeded maximum allowed size ({max_allowed_bytes} bytes).",
                        spec.id
                    ),
                });
            };

            file.write_all(&chunk)
                .await
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed writing GGUF model chunk: {e}"),
                })?;

            downloaded_bytes = next_downloaded;
            emit_progress(
                &mut progress_cb,
                &spec.id,
                downloaded_bytes,
                total_bytes,
                resumed,
            );
        }

        file.flush().await.map_err(|e| EchoError::Storage {
            message: format!("Failed flushing downloaded GGUF file: {e}"),
        })?;
        file.sync_all().await.map_err(|e| EchoError::Storage {
            message: format!("Failed syncing downloaded GGUF file: {e}"),
        })?;
        drop(file);

        if downloaded_bytes < 4 {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(EchoError::Protocol {
                message: "Downloaded GGUF file is empty or truncated (< 4 bytes).".to_string(),
            });
        }

        if let Err(err) = verify_gguf_magic_file(&part_path).await {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(err);
        }

        if let Some(expected_sha) = spec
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
                        spec.id
                    ),
                });
            }
        }

        atomic_replace_file(&part_path, &final_path).await?;
        Ok(final_path)
    }

    /// Safely import a local `.gguf` file into `models_dir`, verifying symlink safety,
    /// file size cap (<= 32 GiB), disk space, and the `GGUF` magic header before promotion.
    pub async fn import_local_gguf_model(&self, source_path: &Path) -> Result<LocalLlmModelEntry> {
        if source_path.as_os_str().is_empty() {
            return Err(EchoError::Configuration {
                message: "GGUF import source path cannot be empty.".to_string(),
            });
        }

        for comp in source_path.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(EchoError::Configuration {
                    message: "GGUF import path must not contain '..' traversal segments."
                        .to_string(),
                });
            }
        }

        let meta = tokio::fs::symlink_metadata(source_path)
            .await
            .map_err(|e| EchoError::Configuration {
                message: format!("Cannot read GGUF source '{}': {e}", source_path.display()),
            })?;

        if meta.file_type().is_symlink() {
            return Err(EchoError::Configuration {
                message: "Refusing to import symlinked GGUF model file.".to_string(),
            });
        }
        if !meta.is_file() {
            return Err(EchoError::Configuration {
                message: "GGUF import path must refer to a regular .gguf file.".to_string(),
            });
        }
        validate_import_gguf_size(meta.len())?;

        let filename = source_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| EchoError::Configuration {
                message: "GGUF import path has an invalid UTF-8 filename.".to_string(),
            })?;

        if !is_safe_gguf_filename(filename) {
            return Err(EchoError::Configuration {
                message: format!(
                    "Invalid GGUF model filename '{filename}': must be a safe '.gguf' filename."
                ),
            });
        }

        verify_gguf_magic_file(source_path).await?;

        tokio::fs::create_dir_all(&self.models_dir)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to create local LLM models directory: {e}"),
            })?;

        ensure_sufficient_disk_space(&self.models_dir, meta.len()).await?;

        let dest_path = self.models_dir.join(filename);
        let part_path = part_path_for(&dest_path);

        if let Ok(dest_meta) = tokio::fs::symlink_metadata(&dest_path).await
            && dest_meta.file_type().is_symlink()
        {
            return Err(EchoError::Storage {
                message: "Refusing to overwrite symlink in local LLM models directory.".to_string(),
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
                    message: "Refusing to overwrite non-file .part path.".to_string(),
                });
            }
        }

        tokio::fs::copy(source_path, &part_path)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to copy GGUF model: {e}"),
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

        if let Some(spec) = self
            .catalog
            .iter()
            .find(|m| m.filename.eq_ignore_ascii_case(filename))
        {
            return Ok(LocalLlmModelEntry {
                id: spec.id.clone(),
                filename: spec.filename.clone(),
                display_name: spec.display_name.clone(),
                quantization: spec.quantization.clone(),
                parameter_size: spec.parameter_size.clone(),
                size_bytes: meta.len(),
                ram_required_mb: spec.ram_required_mb,
                license: spec.license.clone(),
                recommended: spec.recommended,
                installed: true,
                installed_path: Some(dest_path.to_string_lossy().into_owned()),
                installed_bytes: Some(meta.len()),
                download_url: Some(spec.download_url.clone()),
                sha256: spec.sha256.clone(),
                source: ModelSource::Catalog,
            });
        }

        let ram_mb = ((meta.len() / (1024 * 1024)).saturating_add(700)).clamp(512, 32_768) as u32;
        Ok(LocalLlmModelEntry {
            id: stem.clone(),
            filename: filename.to_string(),
            display_name: format!("{stem} (Imported)"),
            quantization: infer_quant_from_filename(filename),
            parameter_size: "Custom".to_string(),
            size_bytes: meta.len(),
            ram_required_mb: ram_mb,
            license: "User Imported".to_string(),
            recommended: false,
            installed: true,
            installed_path: Some(dest_path.to_string_lossy().into_owned()),
            installed_bytes: Some(meta.len()),
            download_url: None,
            sha256: None,
            source: ModelSource::Imported,
        })
    }

    pub async fn delete_model(&self, model_id: &str) -> Result<bool> {
        let filename = self.filename_for_model_id(model_id)?;
        let final_path = self.models_dir.join(&filename);
        let part_path = part_path_for(&final_path);

        let mut removed_any = false;

        if let Ok(meta) = tokio::fs::symlink_metadata(&final_path).await {
            if meta.file_type().is_symlink() {
                return Err(EchoError::Storage {
                    message: "Refusing to delete symlinked GGUF file in models directory."
                        .to_string(),
                });
            }
            tokio::fs::remove_file(&final_path)
                .await
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to delete GGUF model '{}': {e}", model_id.trim()),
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
                        "Failed to delete partial GGUF download for '{}': {e}",
                        model_id.trim()
                    ),
                })?;
            removed_any = true;
        }

        if !removed_any {
            return Err(EchoError::Configuration {
                message: format!("GGUF model '{model_id}' is not installed."),
            });
        }

        Ok(true)
    }

    fn filename_for_model_id(&self, model_id: &str) -> Result<String> {
        let trimmed = model_id.trim();
        if trimmed.is_empty() {
            return Err(EchoError::Configuration {
                message: "GGUF model ID cannot be empty.".to_string(),
            });
        }

        if let Some(spec) = self
            .catalog
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(trimmed))
        {
            return Ok(spec.filename.clone());
        }

        let candidate = if trimmed.to_ascii_lowercase().ends_with(".gguf") {
            trimmed.to_string()
        } else {
            format!("{trimmed}.gguf")
        };

        if !is_safe_gguf_filename(&candidate) {
            return Err(EchoError::Configuration {
                message: format!("Invalid or unsafe GGUF model ID '{trimmed}'."),
            });
        }

        Ok(candidate)
    }
}

pub fn validate_gguf_header_bytes(header: &[u8]) -> Result<()> {
    if header.len() < 4 || &header[..4] != GGUF_MAGIC {
        return Err(EchoError::Configuration {
            message: "Invalid GGUF file: missing 'GGUF' magic header bytes.".to_string(),
        });
    }
    Ok(())
}

async fn verify_gguf_magic_file(path: &Path) -> Result<()> {
    let mut f = tokio::fs::File::open(path)
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Failed to open GGUF file '{}': {e}", path.display()),
        })?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)
        .await
        .map_err(|_| EchoError::Configuration {
            message: "Invalid GGUF file: file is shorter than 4-byte 'GGUF' header.".to_string(),
        })?;
    validate_gguf_header_bytes(&magic)
}

fn validate_import_gguf_size(len: u64) -> Result<()> {
    if len < 4 {
        return Err(EchoError::Configuration {
            message: "Refusing to import empty or truncated GGUF file (< 4 bytes).".to_string(),
        });
    }
    if len > MAX_GGUF_IMPORT_BYTES {
        return Err(EchoError::Configuration {
            message: format!(
                "Refusing to import GGUF file exceeding maximum allowed size of 32 GiB ({len} bytes)."
            ),
        });
    }
    Ok(())
}

async fn ensure_sufficient_disk_space(target_dir: &Path, required_bytes: u64) -> Result<()> {
    let dir = target_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let canonical = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        let Ok(disks) = Disks::new_with_refreshed_list() else {
            return Ok(());
        };
        let best_match = disks
            .iter()
            .filter(|d| canonical.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len());

        if let Some(disk) = best_match {
            // Leave at least 64 MiB safety margin on the target volume.
            let needed_with_margin = required_bytes.saturating_add(64 * 1024 * 1024);
            let available = disk.available_space();
            if available < needed_with_margin {
                return Err(EchoError::Storage {
                    message: format!(
                        "Insufficient disk space in '{}': need {:.2} GB (incl. 64 MB margin), only {:.2} GB available.",
                        dir.display(),
                        needed_with_margin as f64 / 1_073_741_824.0,
                        available as f64 / 1_073_741_824.0
                    ),
                });
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| EchoError::Storage {
        message: format!("Disk space check task failed: {e}"),
    })?
}

fn is_safe_gguf_filename(filename: &str) -> bool {
    if filename.is_empty()
        || filename.len() > 128
        || filename.starts_with('.')
        || filename.contains("..")
        || filename.contains('/')
        || filename.contains('\\')
    {
        return false;
    }
    if !filename.to_ascii_lowercase().ends_with(".gguf") {
        return false;
    }
    filename
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn infer_quant_from_filename(filename: &str) -> String {
    let upper = filename.to_ascii_uppercase();
    for q in [
        "Q4_K_M", "Q4_K_S", "Q5_K_M", "Q5_K_S", "Q6_K", "Q8_0", "Q4_0", "IQ4_XS",
    ] {
        if upper.contains(q) {
            return q.to_string();
        }
    }
    "Custom".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use local_stt::sha256_hex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn temp_llm_dir() -> PathBuf {
        std::env::temp_dir().join(format!("echo-test-llm-{}", uuid::Uuid::new_v4().simple()))
    }

    #[test]
    fn gguf_catalog_has_verified_sha256_and_hf_urls() {
        let catalog = LlmModelCatalog::builtin();
        assert!(catalog.len() >= 5);
        for spec in &catalog {
            assert!(spec.filename.ends_with(".gguf"));
            assert!(validate_model_download_url(&spec.download_url).is_ok());
            let sha = spec
                .sha256
                .as_deref()
                .expect("curated GGUF must have sha256");
            assert_eq!(sha.len(), 64);
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert_eq!(
            LlmModelCatalog::recommended().id,
            "qwen2.5-3b-instruct-q4_k_m"
        );
    }

    #[tokio::test]
    async fn import_local_gguf_validates_magic_header_traversal_and_delete() {
        let dir = temp_llm_dir();
        let src_dir = temp_llm_dir();
        tokio::fs::create_dir_all(&src_dir).await.unwrap();
        let mgr = LlmModelManager::new(&dir);

        // Reject missing GGUF magic header
        let bad_magic = src_dir.join("fake-model.gguf");
        tokio::fs::write(&bad_magic, b"NOT_GGUF_BYTES")
            .await
            .unwrap();
        let err = mgr.import_local_gguf_model(&bad_magic).await.unwrap_err();
        assert!(err.to_string().contains("magic header"));

        // Reject path traversal
        let traversal = src_dir.join("..").join("evil.gguf");
        assert!(mgr.import_local_gguf_model(&traversal).await.is_err());

        // Valid GGUF header succeeds
        let good = src_dir.join("my-custom-Q4_K_M.gguf");
        tokio::fs::write(&good, b"GGUF\x03\x00\x00\x00PAYLOAD")
            .await
            .unwrap();
        let entry = mgr.import_local_gguf_model(&good).await.unwrap();
        assert_eq!(entry.id, "my-custom-Q4_K_M");
        assert_eq!(entry.quantization, "Q4_K_M");
        assert_eq!(entry.source, ModelSource::Imported);
        assert!(entry.installed);

        assert!(mgr.delete_model("my-custom-Q4_K_M").await.unwrap());
        let listed = mgr.list_models().unwrap();
        assert!(!listed.iter().any(|m| m.id == "my-custom-Q4_K_M"));

        let _ = tokio::fs::remove_dir_all(&dir).await;
        let _ = tokio::fs::remove_dir_all(&src_dir).await;
    }

    #[tokio::test]
    async fn download_gguf_supports_resume_magic_check_and_sha256() {
        let mut payload = b"GGUF\x03\x00\x00\x00".to_vec();
        payload.extend_from_slice(b"MODEL_WEIGHTS_0123456789");
        let expected_sha = sha256_hex(&payload);

        let dir = temp_llm_dir();
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let part_path = dir.join("qwen2.5-1.5b-instruct-q4_k_m.gguf.part");
        tokio::fs::write(&part_path, &payload[..8]).await.unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_payload = payload.clone();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let n = socket.read(&mut req_buf).await.unwrap();
            let req = String::from_utf8_lossy(&req_buf[..n]);
            assert!(req.to_ascii_lowercase().contains("range: bytes=8-"));
            let rem = &srv_payload[8..];
            let hdr = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 8-{}/{}\r\nConnection: close\r\n\r\n",
                rem.len(),
                srv_payload.len() - 1,
                srv_payload.len()
            );
            socket.write_all(hdr.as_bytes()).await.unwrap();
            socket.write_all(rem).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let mut spec = LlmModelCatalog::find("qwen2.5-1.5b-instruct-q4_k_m").unwrap();
        spec.size_bytes = payload.len() as u64;
        spec.sha256 = Some(expected_sha);

        let mgr = LlmModelManager::new(&dir);
        let installed = mgr
            .download_model_from_loopback_for_test(
                &spec,
                &format!("http://{addr}/qwen2.5-1.5b-instruct-q4_k_m.gguf"),
                |_| {},
                CancellationToken::new(),
            )
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(tokio::fs::read(&installed).await.unwrap(), payload);

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
