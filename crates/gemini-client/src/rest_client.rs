use crate::{SecretString, redact_secrets};
use echo_core::{EchoError, GEMINI_REST_BASE_URL, Result};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelInfo {
    pub name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub supported_generation_methods: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ListModelsResponse {
    #[serde(default)]
    models: Vec<RemoteModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentPart {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_data: Option<InlineDataPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_data: Option<FileDataPart>,
}

impl ContentPart {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            inline_data: None,
            file_data: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineDataPart {
    pub mime_type: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDataPart {
    pub mime_type: String,
    pub file_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub parts: Vec<ContentPart>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateContentRequest {
    pub contents: Vec<RestContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_instruction: Option<RestContent>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateContentResponse {
    #[serde(default)]
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub content: Option<RestContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFileInfo {
    pub name: String,
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UploadFileResponse {
    file: UploadedFileInfo,
}

fn validate_url_segment(segment: &str, label: &str) -> Result<()> {
    if segment.is_empty()
        || segment.contains("..")
        || segment.contains('?')
        || segment.contains('#')
        || segment.contains('/')
        || segment.contains('\\')
        || segment.chars().any(char::is_whitespace)
    {
        return Err(EchoError::Configuration {
            message: format!("Invalid {label} for Gemini REST URL"),
        });
    }
    Ok(())
}

/// Async REST client for Gemini API (`verify_api_key`, `streamGenerateContent`, Files API).
/// Always sends `x-goog-api-key` in HTTP headers (never in URL query parameters).
#[derive(Clone)]
pub struct GeminiRestClient {
    http: Client,
    api_key: SecretString,
    base_url: String,
    upload_base_url: String,
}

impl GeminiRestClient {
    pub fn new(api_key: impl Into<SecretString>) -> Result<Self> {
        Self::with_base_url(
            api_key,
            GEMINI_REST_BASE_URL,
            "https://generativelanguage.googleapis.com/upload/v1beta",
        )
    }

    pub fn with_base_url(
        api_key: impl Into<SecretString>,
        base_url: impl Into<String>,
        upload_base_url: impl Into<String>,
    ) -> Result<Self> {
        crate::ensure_rustls_provider();
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| EchoError::Internal {
                message: format!("Failed to build HTTP client: {e}"),
            })?;

        Ok(Self {
            http,
            api_key: api_key.into(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            upload_base_url: upload_base_url.into().trim_end_matches('/').to_string(),
        })
    }

    fn auth_headers(&self) -> Result<HeaderMap> {
        if self.api_key.is_empty() {
            return Err(EchoError::Authentication {
                message: "API key is empty".to_string(),
            });
        }
        let mut headers = HeaderMap::new();
        let val =
            HeaderValue::from_str(self.api_key.expose()).map_err(|_| EchoError::Configuration {
                message: "API key contains invalid HTTP header characters".to_string(),
            })?;
        headers.insert("x-goog-api-key", val);
        Ok(headers)
    }

    /// Minimal-cost key verification & model discovery via `GET /v1beta/models?pageSize=20`.
    pub async fn verify_api_key(&self) -> Result<Vec<RemoteModelInfo>> {
        let url = format!("{}/models?pageSize=20", self.base_url);
        let resp = self
            .http
            .get(&url)
            .headers(self.auth_headers()?)
            .send()
            .await
            .map_err(|e| EchoError::Network {
                message: redact_secrets(&e.to_string(), Some(self.api_key.expose())),
                recoverable: true,
            })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(self.classify_http_error(status, &body));
        }

        let parsed: ListModelsResponse = resp.json().await.map_err(|e| EchoError::Protocol {
            message: format!(
                "Failed to parse models response: {}",
                redact_secrets(&e.to_string(), Some(self.api_key.expose()))
            ),
        })?;
        Ok(parsed.models)
    }

    /// Stream text/multimodal responses from `POST /v1beta/models/{model}:streamGenerateContent?alt=sse`.
    /// Buffers raw bytes until `\n` before UTF-8 decoding so multi-byte characters split across
    /// TCP chunks (e.g. Ukrainian/Russian) are never corrupted.
    pub async fn stream_generate_content(
        &self,
        model: &str,
        request: &GenerateContentRequest,
        delta_tx: mpsc::Sender<String>,
        cancel: CancellationToken,
    ) -> Result<String> {
        let bare_model = model.strip_prefix("models/").unwrap_or(model);
        validate_url_segment(bare_model, "model id")?;

        let url = format!(
            "{}/models/{}:streamGenerateContent?alt=sse",
            self.base_url, bare_model
        );

        let resp = self
            .http
            .post(&url)
            .headers(self.auth_headers()?)
            .json(request)
            .send()
            .await
            .map_err(|e| EchoError::Network {
                message: redact_secrets(&e.to_string(), Some(self.api_key.expose())),
                recoverable: true,
            })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(self.classify_http_error(status, &body));
        }

        let mut stream = resp.bytes_stream();
        let mut raw_buf: Vec<u8> = Vec::new();
        let mut full_text = String::new();

        loop {
            let chunk = tokio::select! {
                _ = cancel.cancelled() => {
                    break;
                }
                next = stream.next() => next,
            };

            let Some(item) = chunk else {
                break;
            };

            let bytes = item.map_err(|e| EchoError::Network {
                message: redact_secrets(&e.to_string(), Some(self.api_key.expose())),
                recoverable: true,
            })?;

            raw_buf.extend_from_slice(&bytes);

            while let Some(newline_idx) = raw_buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = raw_buf.drain(..=newline_idx).collect();
                let line = String::from_utf8_lossy(&line_bytes).trim().to_string();

                if let Some(json_str) = line.strip_prefix("data:") {
                    let payload = json_str.trim();
                    if payload.is_empty() || payload == "[DONE]" {
                        continue;
                    }
                    if let Ok(parsed) = serde_json::from_str::<GenerateContentResponse>(payload) {
                        for candidate in parsed.candidates {
                            if let Some(content) = candidate.content {
                                for part in content.parts {
                                    if let Some(text) = part.text
                                        && !text.is_empty()
                                    {
                                        full_text.push_str(&text);
                                        let _ = delta_tx.send(text).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(full_text)
    }

    /// Upload a file to the Gemini Files API (`POST /upload/v1beta/files`).
    pub async fn upload_file(
        &self,
        display_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> Result<UploadedFileInfo> {
        let url = format!("{}/files", self.upload_base_url);
        let mut headers = self.auth_headers()?;
        headers.insert("X-Goog-Upload-Protocol", HeaderValue::from_static("raw"));
        if let Ok(name_val) = HeaderValue::from_str(display_name) {
            headers.insert("X-Goog-Upload-File-Name", name_val);
        }
        if let Ok(ct_val) = HeaderValue::from_str(mime_type) {
            headers.insert(CONTENT_TYPE, ct_val);
        }

        let resp = self
            .http
            .post(&url)
            .headers(headers)
            .body(bytes)
            .send()
            .await
            .map_err(|e| EchoError::Network {
                message: redact_secrets(&e.to_string(), Some(self.api_key.expose())),
                recoverable: true,
            })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(self.classify_http_error(status, &body));
        }

        let parsed: UploadFileResponse = resp.json().await.map_err(|e| EchoError::Protocol {
            message: format!(
                "Failed to parse upload response: {}",
                redact_secrets(&e.to_string(), Some(self.api_key.expose()))
            ),
        })?;
        Ok(parsed.file)
    }

    /// Delete a file from the Gemini Files API (`DELETE /v1beta/files/{id}`).
    pub async fn delete_file(&self, file_name: &str) -> Result<()> {
        let normalized = file_name.strip_prefix('/').unwrap_or(file_name);
        let file_id = normalized.strip_prefix("files/").unwrap_or(normalized);
        validate_url_segment(file_id, "file name")?;
        let url = format!("{}/files/{}", self.base_url, file_id);

        let resp = self
            .http
            .delete(&url)
            .headers(self.auth_headers()?)
            .send()
            .await
            .map_err(|e| EchoError::Network {
                message: redact_secrets(&e.to_string(), Some(self.api_key.expose())),
                recoverable: true,
            })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(self.classify_http_error(status, &body));
        }

        Ok(())
    }

    fn classify_http_error(&self, status: StatusCode, body: &str) -> EchoError {
        let clean = redact_secrets(body, Some(self.api_key.expose()));
        if status.is_redirection() {
            EchoError::Network {
                message: format!("HTTP {status}: HTTP redirects are blocked to protect API keys"),
                recoverable: false,
            }
        } else if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            EchoError::Authentication {
                message: format!("HTTP {status}: {clean}"),
            }
        } else if status == StatusCode::TOO_MANY_REQUESTS {
            if clean.contains("RESOURCE_EXHAUSTED") || clean.to_lowercase().contains("quota") {
                EchoError::QuotaExhausted {
                    message: format!("429 RESOURCE_EXHAUSTED: {clean}"),
                }
            } else {
                EchoError::RateLimited {
                    message: format!("HTTP 429: {clean}"),
                    retry_after_ms: None,
                }
            }
        } else {
            EchoError::Network {
                message: format!("HTTP {status}: {clean}"),
                recoverable: status.is_server_error(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_model_and_file_segments() {
        assert!(validate_url_segment("gemini-3.8-flash", "model").is_ok());
        assert!(validate_url_segment("../models", "model").is_err());
        assert!(validate_url_segment("gemini?key=1", "model").is_err());
        assert!(validate_url_segment("foo/bar", "file").is_err());
        assert!(validate_url_segment("", "file").is_err());
    }

    #[test]
    fn classifies_http_redirects_as_blocked_non_recoverable() {
        let client = GeminiRestClient::with_base_url(
            "AIzaSyTestKey1234567890abcdef123456",
            "https://generativelanguage.googleapis.com/v1beta",
            "https://generativelanguage.googleapis.com/upload/v1beta",
        )
        .unwrap();
        let err = client.classify_http_error(StatusCode::FOUND, "redirect");
        match err {
            EchoError::Network {
                message,
                recoverable,
            } => {
                assert!(!recoverable);
                assert!(message.contains("redirects are blocked"));
            }
            other => panic!("expected Network error for redirect, got {other:?}"),
        }
    }
}
