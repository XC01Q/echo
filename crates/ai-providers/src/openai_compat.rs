use crate::http::{
    SseParser, build_http_client, build_loopback_http_client, classify_http_status,
    classify_reqwest_error, redact_provider_text, retry_after_from_headers, unix_timestamp_now,
};
use async_trait::async_trait;
use echo_core::{
    AiProvider, ChatMessage, ChatPart, ChatRole, DiscoveredModel, ModelDiscovery, PricingTier,
    ProviderCapabilities, ProviderConfig, ProviderError, ProviderHealth, ProviderHealthStatus,
    ProviderKind, Result, StreamingResponse, TextGenerationOutput, TextGenerationProvider,
    TextGenerationRequest, UsageMetadata, VisionProvider, validate_provider_base_url,
    validate_strict_offline_provider,
};
use futures_util::StreamExt;
use gemini_client::SecretString;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(any(test, feature = "test-helpers"))]
use crate::http::validate_loopback_test_url;

const OPENROUTER_REFERER: &str = "https://github.com/XC01Q/echo";
const OPENROUTER_TITLE: &str = "Echo AI";

/// Unified provider adapter for OpenAI-compatible REST / SSE APIs:
/// `OpenAi`, `OpenRouter`, `Groq`, `DeepSeek`, `OpenAiCompatible`,
/// `Ollama`, `LmStudio`, and `LlamaCppServer`.
#[derive(Clone)]
pub struct OpenAiCompatibleProvider {
    config: ProviderConfig,
    base_url: String,
    root_url: String,
    api_key: Option<SecretString>,
    http: Client,
}

impl OpenAiCompatibleProvider {
    /// Production constructor validating the base URL via `echo_core::validate_provider_base_url`
    /// and enforcing API key presence when `config.kind.requires_api_key()`.
    pub fn new(config: ProviderConfig, api_key: Option<SecretString>) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        let raw_url = config.effective_base_url().ok_or_else(|| {
            ProviderError::InvalidUrl(format!(
                "Provider '{}' ({:?}) requires a base URL.",
                config.id, config.kind
            ))
        })?;
        let parsed = validate_provider_base_url(raw_url, config.kind)?;
        Self::finish_init(config, parsed, api_key)
    }

    /// Strict Offline constructor: rejects any non-local `ProviderKind` and any non-loopback URL,
    /// and disables all HTTP proxies (`no_proxy()`).
    pub fn new_strict_offline(
        config: ProviderConfig,
        api_key: Option<SecretString>,
    ) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        let parsed = validate_strict_offline_provider(&config)?;
        Self::finish_init(config, parsed, api_key)
    }

    /// Loopback-only constructor for offline mock contract tests.
    #[cfg(any(test, feature = "test-helpers"))]
    pub fn new_for_loopback_test(
        config: ProviderConfig,
        api_key: Option<SecretString>,
    ) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        let raw_url = config.effective_base_url().ok_or_else(|| {
            ProviderError::InvalidUrl(format!(
                "Provider '{}' ({:?}) requires a base URL.",
                config.id, config.kind
            ))
        })?;
        let parsed = validate_loopback_test_url(raw_url)?;
        Self::finish_init(config, parsed, api_key)
    }

    fn validate_kind(kind: ProviderKind) -> Result<()> {
        match kind {
            ProviderKind::Gemini | ProviderKind::Anthropic => Err(ProviderError::Configuration(
                format!("ProviderKind::{kind:?} is not supported by OpenAiCompatibleProvider."),
            )
            .into()),
            _ => Ok(()),
        }
    }

    fn finish_init(
        config: ProviderConfig,
        parsed_url: url::Url,
        api_key: Option<SecretString>,
    ) -> Result<Self> {
        let normalized_key = api_key.filter(|k| !k.is_empty());
        if config.kind.requires_api_key() && normalized_key.is_none() {
            return Err(ProviderError::Authentication(format!(
                "API key is required for provider '{}' ({:?}).",
                config.id, config.kind
            ))
            .into());
        }

        let mut base_url = parsed_url.as_str().trim_end_matches('/').to_string();
        if config.kind.is_local() && (parsed_url.path().is_empty() || parsed_url.path() == "/") {
            base_url.push_str("/v1");
        }
        let root_url = base_url
            .strip_suffix("/v1")
            .unwrap_or(&base_url)
            .to_string();

        let http = if config.kind.is_local() {
            build_loopback_http_client(config.timeout_secs, 5_000)?
        } else {
            build_http_client(config.timeout_secs)?
        };
        Ok(Self {
            config,
            base_url,
            root_url,
            api_key: normalized_key,
            http,
        })
    }

    fn secret_hint(&self) -> Option<&str> {
        self.api_key.as_ref().map(SecretString::expose)
    }

    fn build_headers(&self, include_json_content_type: bool) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        if include_json_content_type {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        }

        if let Some(ref key) = self.api_key {
            let bearer = format!("Bearer {}", key.expose());
            let val = HeaderValue::from_str(&bearer).map_err(|_| {
                ProviderError::Configuration(
                    "API key contains invalid HTTP header characters.".into(),
                )
            })?;
            headers.insert(AUTHORIZATION, val);
        }

        if self.config.kind == ProviderKind::OpenRouter {
            headers.insert(
                HeaderName::from_static("http-referer"),
                HeaderValue::from_static(OPENROUTER_REFERER),
            );
            headers.insert(
                HeaderName::from_static("x-title"),
                HeaderValue::from_static(OPENROUTER_TITLE),
            );
        }

        Ok(headers)
    }

    fn resolve_model(&self, requested: &str) -> Result<String> {
        let trimmed = requested.trim();
        let model = if trimmed.is_empty() {
            self.config.default_model.trim()
        } else {
            trimmed
        };
        if model.is_empty() {
            return Err(ProviderError::Configuration(format!(
                "No model specified for provider '{}'.",
                self.config.id
            ))
            .into());
        }
        Ok(model.to_string())
    }

    fn build_chat_request(
        &self,
        request: &TextGenerationRequest,
        stream: bool,
    ) -> Result<OpenAiChatRequest> {
        let model = self.resolve_model(&request.model)?;
        let mut messages = Vec::new();

        if let Some(ref sys) = request.system_instruction {
            let trimmed = sys.trim();
            if !trimmed.is_empty() {
                messages.push(OpenAiMessage {
                    role: "system".to_string(),
                    content: OpenAiMessageContent::Text(trimmed.to_string()),
                });
            }
        }

        let caps = self.capabilities();
        for msg in &request.messages {
            messages.push(convert_chat_message(msg, caps.vision, &self.config.id)?);
        }

        let stream_options = if stream && self.config.kind != ProviderKind::LlamaCppServer {
            Some(OpenAiStreamOptions {
                include_usage: true,
            })
        } else {
            None
        };

        Ok(OpenAiChatRequest {
            model,
            messages,
            temperature: request.temperature.or(self.config.temperature),
            max_tokens: request.max_output_tokens.or(self.config.max_output_tokens),
            stream,
            stream_options,
        })
    }

    fn classify_discovered_pricing(&self, model_id: &str) -> PricingTier {
        if self.config.kind.is_local() {
            PricingTier::LocalFree
        } else if self.config.kind == ProviderKind::OpenRouter {
            if model_id.ends_with(":free") {
                PricingTier::VerifiedFreeTier
            } else {
                PricingTier::PotentiallyPaid
            }
        } else {
            match self.config.kind {
                ProviderKind::OpenAi | ProviderKind::DeepSeek => PricingTier::PotentiallyPaid,
                _ => self.config.pricing_tier,
            }
        }
    }

    fn build_ollama_chat_request(
        &self,
        request: &TextGenerationRequest,
        stream: bool,
    ) -> Result<OllamaChatRequest> {
        let model = self.resolve_model(&request.model)?;
        let mut messages = Vec::new();
        if let Some(ref sys) = request.system_instruction {
            let trimmed = sys.trim();
            if !trimmed.is_empty() {
                messages.push(OllamaChatMessage {
                    role: "system".to_string(),
                    content: trimmed.to_string(),
                    images: Vec::new(),
                });
            }
        }
        for msg in &request.messages {
            let role = match msg.role {
                ChatRole::System => "system",
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            }
            .to_string();
            let mut text_parts = Vec::new();
            let mut images = Vec::new();
            for part in &msg.parts {
                match part {
                    ChatPart::Text(t) => text_parts.push(t.as_str()),
                    ChatPart::ImageBase64 { data, .. } => images.push(data.clone()),
                }
            }
            messages.push(OllamaChatMessage {
                role,
                content: text_parts.join("\n"),
                images,
            });
        }
        let temperature = request.temperature.or(self.config.temperature);
        let num_predict = request.max_output_tokens.or(self.config.max_output_tokens);
        let options = if temperature.is_some() || num_predict.is_some() {
            Some(OllamaChatOptions {
                temperature,
                num_predict,
            })
        } else {
            None
        };
        Ok(OllamaChatRequest {
            model,
            messages,
            stream,
            options,
        })
    }

    async fn generate_ollama_native(
        &self,
        request: &TextGenerationRequest,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        let payload = self.build_ollama_chat_request(request, false)?;
        let url = format!("{}/api/chat", self.root_url);
        let headers = self.build_headers(true)?;
        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };
        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        let body_text = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = resp.text() => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };
        if !status.is_success() {
            return Err(classify_http_status(
                status,
                &body_text,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }
        let parsed: OllamaChatStreamChunk = serde_json::from_str(&body_text).map_err(|e| {
            ProviderError::Protocol(format!(
                "Failed to parse Ollama /api/chat response: {}",
                redact_provider_text(&e.to_string(), self.secret_hint())
            ))
        })?;
        let usage = ollama_usage_from_chunk(&parsed);
        let full_text = parsed.message.map(|m| m.content).unwrap_or_default();
        Ok(TextGenerationOutput { full_text, usage })
    }

    async fn stream_ollama_native(
        &self,
        request: &TextGenerationRequest,
        delta_tx: mpsc::Sender<StreamingResponse>,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        let payload = self.build_ollama_chat_request(request, true)?;
        let url = format!("{}/api/chat", self.root_url);
        let headers = self.build_headers(true)?;
        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };
        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }

        let mut stream = resp.bytes_stream();
        let mut line_buf = String::new();
        let mut full_text = String::new();
        let mut final_usage: Option<UsageMetadata> = None;

        while let Some(item) = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            item = stream.next() => item,
        } {
            let bytes = item.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;
            line_buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(nl) = line_buf.find('\n') {
                let line = line_buf[..nl].trim().to_string();
                line_buf.drain(..=nl);
                if process_ollama_ndjson_line(&line, &mut full_text, &mut final_usage, &delta_tx)
                    .await
                {
                    return Ok(TextGenerationOutput {
                        full_text,
                        usage: final_usage,
                    });
                }
            }
        }

        let rem = line_buf.trim();
        if !rem.is_empty() {
            let _ =
                process_ollama_ndjson_line(rem, &mut full_text, &mut final_usage, &delta_tx).await;
        }

        Ok(TextGenerationOutput {
            full_text,
            usage: final_usage,
        })
    }
}

fn ollama_usage_from_chunk(chunk: &OllamaChatStreamChunk) -> Option<UsageMetadata> {
    if chunk.prompt_eval_count.is_none() && chunk.eval_count.is_none() {
        return None;
    }
    let prompt_tokens = chunk.prompt_eval_count.unwrap_or(0);
    let response_tokens = chunk.eval_count.unwrap_or(0);
    Some(UsageMetadata {
        prompt_tokens,
        response_tokens,
        total_tokens: prompt_tokens.saturating_add(response_tokens),
        estimated_cost_usd: None,
        is_local_estimate: true,
    })
}

async fn process_ollama_ndjson_line(
    line: &str,
    full_text: &mut String,
    final_usage: &mut Option<UsageMetadata>,
    delta_tx: &mpsc::Sender<StreamingResponse>,
) -> bool {
    if line.is_empty() {
        return false;
    }
    let Ok(chunk) = serde_json::from_str::<OllamaChatStreamChunk>(line) else {
        return false;
    };
    let delta = chunk
        .message
        .as_ref()
        .map(|m| m.content.clone())
        .unwrap_or_default();
    if !delta.is_empty() {
        full_text.push_str(&delta);
    }
    let usage = ollama_usage_from_chunk(&chunk);
    if let Some(ref u) = usage {
        *final_usage = Some(u.clone());
    }
    let finish_reason = if chunk.done {
        chunk.done_reason.or_else(|| Some("stop".to_string()))
    } else {
        None
    };
    if !delta.is_empty() || usage.is_some() || finish_reason.is_some() {
        let _ = delta_tx
            .send(StreamingResponse {
                delta,
                usage,
                finish_reason,
            })
            .await;
    }
    chunk.done
}

fn convert_chat_message(
    msg: &ChatMessage,
    supports_vision: bool,
    provider_id: &str,
) -> Result<OpenAiMessage> {
    let role = match msg.role {
        ChatRole::System => "system",
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
    }
    .to_string();

    let has_image = msg
        .parts
        .iter()
        .any(|p| matches!(p, ChatPart::ImageBase64 { .. }));

    if has_image && !supports_vision {
        return Err(ProviderError::UnsupportedCapability(format!(
            "Provider '{provider_id}' does not support vision/image inputs."
        ))
        .into());
    }

    if !has_image {
        let joined = msg
            .parts
            .iter()
            .filter_map(|p| match p {
                ChatPart::Text(t) => Some(t.as_str()),
                ChatPart::ImageBase64 { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(OpenAiMessage {
            role,
            content: OpenAiMessageContent::Text(joined),
        });
    }

    let parts = msg
        .parts
        .iter()
        .map(|p| match p {
            ChatPart::Text(text) => OpenAiContentPart::Text { text: text.clone() },
            ChatPart::ImageBase64 { mime_type, data } => OpenAiContentPart::ImageUrl {
                image_url: OpenAiImageUrl {
                    url: format!("data:{mime_type};base64,{data}"),
                },
            },
        })
        .collect();

    Ok(OpenAiMessage {
        role,
        content: OpenAiMessageContent::Parts(parts),
    })
}

#[derive(Debug, Serialize)]
struct OpenAiChatRequest {
    model: String,
    messages: Vec<OpenAiMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<OpenAiStreamOptions>,
}

#[derive(Debug, Serialize)]
struct OpenAiStreamOptions {
    include_usage: bool,
}

#[derive(Debug, Serialize)]
struct OpenAiMessage {
    role: String,
    content: OpenAiMessageContent,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum OpenAiMessageContent {
    Text(String),
    Parts(Vec<OpenAiContentPart>),
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum OpenAiContentPart {
    Text { text: String },
    ImageUrl { image_url: OpenAiImageUrl },
}

#[derive(Debug, Serialize)]
struct OpenAiImageUrl {
    url: String,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelsResponse {
    #[serde(default)]
    data: Vec<OpenAiModelEntry>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelEntry {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    context_length: Option<u32>,
    #[serde(default)]
    owned_by: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
}

impl OpenAiUsage {
    fn into_metadata(self) -> UsageMetadata {
        let total = if self.total_tokens > 0 {
            self.total_tokens
        } else {
            self.prompt_tokens.saturating_add(self.completion_tokens)
        };
        UsageMetadata {
            prompt_tokens: self.prompt_tokens,
            response_tokens: self.completion_tokens,
            total_tokens: total,
            estimated_cost_usd: None,
            is_local_estimate: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct OpenAiChatResponse {
    #[serde(default)]
    choices: Vec<OpenAiChatChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChatChoice {
    #[serde(default)]
    message: Option<OpenAiResponseMessage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponseMessage {
    #[serde(default)]
    content: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChunk {
    #[serde(default)]
    choices: Vec<OpenAiStreamChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChoice {
    #[serde(default)]
    delta: Option<OpenAiStreamDelta>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamDelta {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaTagModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagModel {
    name: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    details: Option<OllamaTagDetails>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagDetails {
    #[serde(default)]
    parameter_size: Option<String>,
    #[serde(default)]
    quantization_level: Option<String>,
}

#[derive(Debug, Serialize)]
struct OllamaChatRequest {
    model: String,
    messages: Vec<OllamaChatMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<OllamaChatOptions>,
}

#[derive(Debug, Serialize)]
struct OllamaChatMessage {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,
}

#[derive(Debug, Serialize)]
struct OllamaChatOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    num_predict: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct OllamaChatStreamChunk {
    #[serde(default)]
    message: Option<OllamaChatChunkMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    done_reason: Option<String>,
    #[serde(default)]
    prompt_eval_count: Option<u64>,
    #[serde(default)]
    eval_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaChatChunkMessage {
    #[serde(default)]
    content: String,
}

fn extract_response_text(value: Option<serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(s)) => s,
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| {
                item.get("text")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

#[async_trait]
impl AiProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn kind(&self) -> ProviderKind {
        self.config.kind
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::for_kind(self.config.kind)
    }

    async fn health_check(&self) -> Result<ProviderHealth> {
        let start = Instant::now();
        let headers = self.build_headers(false)?;

        if self.config.kind == ProviderKind::Ollama {
            let tags_url = format!("{}/api/tags", self.root_url);
            let resp = self
                .http
                .get(&tags_url)
                .headers(headers.clone())
                .send()
                .await
                .map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;
            let status = resp.status();
            if status.is_success() {
                let tags: OllamaTagsResponse = resp
                    .json()
                    .await
                    .unwrap_or(OllamaTagsResponse { models: Vec::new() });
                let latency_ms = start.elapsed().as_millis() as u64;
                return Ok(ProviderHealth {
                    provider_id: self.config.id.clone(),
                    status: ProviderHealthStatus::Healthy,
                    latency_ms: Some(latency_ms),
                    message: format!(
                        "Connected ({} ms, {} local model(s))",
                        latency_ms,
                        tags.models.len()
                    ),
                    checked_at: unix_timestamp_now(),
                });
            }
            if status != StatusCode::NOT_FOUND {
                let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
                let body = resp.text().await.unwrap_or_default();
                return Err(classify_http_status(
                    status,
                    &body,
                    self.secret_hint(),
                    retry_after.as_deref(),
                )
                .into());
            }
        } else if self.config.kind == ProviderKind::LlamaCppServer {
            let health_url = format!("{}/health", self.root_url);
            let resp = self
                .http
                .get(&health_url)
                .headers(headers.clone())
                .send()
                .await
                .map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;
            let status = resp.status();
            if status == StatusCode::OK {
                let latency_ms = start.elapsed().as_millis() as u64;
                return Ok(ProviderHealth {
                    provider_id: self.config.id.clone(),
                    status: ProviderHealthStatus::Healthy,
                    latency_ms: Some(latency_ms),
                    message: format!("llama.cpp server ready ({latency_ms} ms)"),
                    checked_at: unix_timestamp_now(),
                });
            }
            if status == StatusCode::SERVICE_UNAVAILABLE {
                let latency_ms = start.elapsed().as_millis() as u64;
                let body = resp.text().await.unwrap_or_default();
                let clean = redact_provider_text(body.trim(), self.secret_hint());
                return Ok(ProviderHealth {
                    provider_id: self.config.id.clone(),
                    status: ProviderHealthStatus::Degraded,
                    latency_ms: Some(latency_ms),
                    message: if clean.is_empty() {
                        "llama.cpp server is loading model (HTTP 503)...".to_string()
                    } else {
                        format!("llama.cpp loading: {clean}")
                    },
                    checked_at: unix_timestamp_now(),
                });
            }
            if status != StatusCode::NOT_FOUND {
                let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
                let body = resp.text().await.unwrap_or_default();
                return Err(classify_http_status(
                    status,
                    &body,
                    self.secret_hint(),
                    retry_after.as_deref(),
                )
                .into());
            }
        }

        let url = format!("{}/models", self.base_url);
        let resp = self
            .http
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }

        let latency_ms = start.elapsed().as_millis() as u64;
        Ok(ProviderHealth {
            provider_id: self.config.id.clone(),
            status: ProviderHealthStatus::Healthy,
            latency_ms: Some(latency_ms),
            message: format!("Connected ({} ms)", latency_ms),
            checked_at: unix_timestamp_now(),
        })
    }
}

#[async_trait]
impl ModelDiscovery for OpenAiCompatibleProvider {
    async fn list_models(&self) -> Result<Vec<DiscoveredModel>> {
        let headers = self.build_headers(false)?;

        if self.config.kind == ProviderKind::Ollama {
            let tags_url = format!("{}/api/tags", self.root_url);
            let resp = self
                .http
                .get(&tags_url)
                .headers(headers.clone())
                .send()
                .await
                .map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;
            let status = resp.status();
            if status.is_success() {
                let parsed: OllamaTagsResponse = resp.json().await.map_err(|e| {
                    ProviderError::Protocol(format!(
                        "Failed to parse Ollama /api/tags response: {}",
                        redact_provider_text(&e.to_string(), self.secret_hint())
                    ))
                })?;
                let caps = self.capabilities();
                let models = parsed
                    .models
                    .into_iter()
                    .map(|m| {
                        let mut notes_parts = Vec::new();
                        if let Some(ref d) = m.details {
                            if let Some(ref p) = d.parameter_size {
                                notes_parts.push(p.clone());
                            }
                            if let Some(ref q) = d.quantization_level {
                                notes_parts.push(q.clone());
                            }
                        }
                        if let Some(sz) = m.size {
                            notes_parts.push(format!("{:.1} GB", sz as f64 / 1_073_741_824.0));
                        }
                        DiscoveredModel {
                            display_name: m.name.clone(),
                            id: m.name,
                            provider_id: self.config.id.clone(),
                            capabilities: caps.clone(),
                            pricing_tier: PricingTier::LocalFree,
                            deprecated: false,
                            notes: notes_parts.join(" • "),
                        }
                    })
                    .collect();
                return Ok(models);
            }
            if status != StatusCode::NOT_FOUND {
                let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
                let body = resp.text().await.unwrap_or_default();
                return Err(classify_http_status(
                    status,
                    &body,
                    self.secret_hint(),
                    retry_after.as_deref(),
                )
                .into());
            }
        }

        let url = format!("{}/models", self.base_url);
        let resp = self
            .http
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }

        let parsed: OpenAiModelsResponse = resp.json().await.map_err(|e| {
            ProviderError::Protocol(format!(
                "Failed to parse models response: {}",
                redact_provider_text(&e.to_string(), self.secret_hint())
            ))
        })?;

        let base_caps = self.capabilities();
        let models = parsed
            .data
            .into_iter()
            .map(|entry| {
                let mut caps = base_caps.clone();
                if let Some(ctx) = entry.context_length {
                    caps.max_context_tokens = Some(ctx);
                }
                let display_name = entry
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| entry.id.clone());
                let pricing_tier = self.classify_discovered_pricing(&entry.id);
                let notes = entry
                    .owned_by
                    .map(|owner| format!("Owner: {owner}"))
                    .unwrap_or_default();

                DiscoveredModel {
                    id: entry.id,
                    display_name,
                    provider_id: self.config.id.clone(),
                    capabilities: caps,
                    pricing_tier,
                    deprecated: false,
                    notes,
                }
            })
            .collect();

        Ok(models)
    }
}

#[async_trait]
impl TextGenerationProvider for OpenAiCompatibleProvider {
    async fn generate_text(
        &self,
        request: TextGenerationRequest,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let payload = self.build_chat_request(&request, false)?;
        let url = format!("{}/chat/completions", self.base_url);
        let headers = self.build_headers(true)?;

        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };

        let status = resp.status();
        if status == StatusCode::NOT_FOUND && self.config.kind == ProviderKind::Ollama {
            return self.generate_ollama_native(&request, cancel).await;
        }
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        let body_text = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = resp.text() => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };

        if !status.is_success() {
            return Err(classify_http_status(
                status,
                &body_text,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }

        let parsed: OpenAiChatResponse = serde_json::from_str(&body_text).map_err(|e| {
            ProviderError::Protocol(format!(
                "Failed to parse chat completion response: {}",
                redact_provider_text(&e.to_string(), self.secret_hint())
            ))
        })?;

        let full_text = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message)
            .map(|m| extract_response_text(m.content))
            .unwrap_or_default();

        let usage = parsed.usage.map(OpenAiUsage::into_metadata);
        Ok(TextGenerationOutput { full_text, usage })
    }

    async fn stream_text(
        &self,
        request: TextGenerationRequest,
        delta_tx: mpsc::Sender<StreamingResponse>,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let payload = self.build_chat_request(&request, true)?;
        let url = format!("{}/chat/completions", self.base_url);
        let headers = self.build_headers(true)?;

        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?,
        };

        let status = resp.status();
        if status == StatusCode::NOT_FOUND && self.config.kind == ProviderKind::Ollama {
            return self.stream_ollama_native(&request, delta_tx, cancel).await;
        }
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                self.secret_hint(),
                retry_after.as_deref(),
            )
            .into());
        }

        let mut stream = resp.bytes_stream();
        let mut parser = SseParser::new();
        let mut full_text = String::new();
        let mut final_usage: Option<UsageMetadata> = None;
        let mut done = false;

        while !done {
            let next_item = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
                item = stream.next() => item,
            };

            let Some(item) = next_item else {
                break;
            };

            let bytes = item.map_err(|e| classify_reqwest_error(&e, self.secret_hint()))?;
            let events = parser.push_chunk(&bytes);
            for ev in events {
                if handle_openai_sse_data(&ev.data, &mut full_text, &mut final_usage, &delta_tx)
                    .await
                {
                    done = true;
                    break;
                }
            }
        }

        if !done && let Some(ev) = parser.finish() {
            let _ =
                handle_openai_sse_data(&ev.data, &mut full_text, &mut final_usage, &delta_tx).await;
        }

        Ok(TextGenerationOutput {
            full_text,
            usage: final_usage,
        })
    }
}

/// Process an SSE event's `data` payload for OpenAI-compatible streaming.
/// Returns `true` when `[DONE]` is encountered.
async fn handle_openai_sse_data(
    raw_data: &str,
    full_text: &mut String,
    final_usage: &mut Option<UsageMetadata>,
    delta_tx: &mpsc::Sender<StreamingResponse>,
) -> bool {
    let trimmed = raw_data.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed == "[DONE]" {
        return true;
    }

    if let Ok(chunk) = serde_json::from_str::<OpenAiStreamChunk>(trimmed) {
        emit_openai_chunk(chunk, full_text, final_usage, delta_tx).await;
        return false;
    }

    // Fallback if a non-standard server omitted blank lines between consecutive `data:` lines.
    if trimmed.contains('\n') {
        for line in trimmed.lines() {
            let l = line.trim();
            if l == "[DONE]" {
                return true;
            }
            if let Ok(chunk) = serde_json::from_str::<OpenAiStreamChunk>(l) {
                emit_openai_chunk(chunk, full_text, final_usage, delta_tx).await;
            }
        }
    }

    false
}

async fn emit_openai_chunk(
    chunk: OpenAiStreamChunk,
    full_text: &mut String,
    final_usage: &mut Option<UsageMetadata>,
    delta_tx: &mpsc::Sender<StreamingResponse>,
) {
    let usage = chunk.usage.map(OpenAiUsage::into_metadata);
    if let Some(ref u) = usage {
        *final_usage = Some(u.clone());
    }

    let mut delta_text = String::new();
    let mut finish_reason = None;
    if let Some(choice) = chunk.choices.into_iter().next() {
        if let Some(d) = choice.delta
            && let Some(content) = d.content
        {
            delta_text = content;
        }
        finish_reason = choice.finish_reason;
    }

    if !delta_text.is_empty() {
        full_text.push_str(&delta_text);
    }

    if !delta_text.is_empty() || usage.is_some() || finish_reason.is_some() {
        let _ = delta_tx
            .send(StreamingResponse {
                delta: delta_text,
                usage,
                finish_reason,
            })
            .await;
    }
}

#[async_trait]
impl VisionProvider for OpenAiCompatibleProvider {
    async fn analyze_image(
        &self,
        model: &str,
        prompt: &str,
        mime_type: &str,
        image_base64: &str,
        system_instruction: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        if !self.capabilities().vision {
            return Err(ProviderError::UnsupportedCapability(format!(
                "Provider '{}' ({:?}) does not support vision/image analysis.",
                self.config.id, self.config.kind
            ))
            .into());
        }

        let request = TextGenerationRequest {
            model: model.to_string(),
            system_instruction: system_instruction.map(str::to_string),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                parts: vec![
                    ChatPart::Text(prompt.to_string()),
                    ChatPart::ImageBase64 {
                        mime_type: mime_type.to_string(),
                        data: image_base64.to_string(),
                    },
                ],
            }],
            temperature: self.config.temperature,
            max_output_tokens: self.config.max_output_tokens,
        };

        self.generate_text(request, cancel).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config(kind: ProviderKind, base_url: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            id: format!("test-{kind:?}"),
            name: kind.display_name().to_string(),
            kind,
            enabled: true,
            base_url: base_url.map(str::to_string),
            default_model: "gpt-4o-mini".to_string(),
            live_model: None,
            pricing_tier: PricingTier::UnknownPricing,
            paid_consent_acknowledged: false,
            timeout_secs: 30,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: "test_key".to_string(),
        }
    }

    #[test]
    fn production_constructor_enforces_https_and_api_key_rules() {
        // Cloud provider rejects plaintext http:// even on loopback
        let cfg = test_config(ProviderKind::OpenAi, Some("http://127.0.0.1:8080/v1"));
        assert!(OpenAiCompatibleProvider::new(cfg, Some(SecretString::new("sk-test"))).is_err());

        // Cloud provider rejects missing API key
        let cfg = test_config(ProviderKind::OpenAi, Some("https://api.openai.com/v1"));
        assert!(OpenAiCompatibleProvider::new(cfg, None).is_err());

        // Cloud provider succeeds with https + key
        let cfg = test_config(ProviderKind::OpenAi, Some("https://api.openai.com/v1"));
        assert!(OpenAiCompatibleProvider::new(cfg, Some(SecretString::new("sk-test"))).is_ok());

        // Local Ollama succeeds with loopback http and no API key, normalizing to /v1
        let cfg = test_config(ProviderKind::Ollama, Some("http://127.0.0.1:11434"));
        let provider = OpenAiCompatibleProvider::new(cfg, None).expect("ollama should init");
        assert_eq!(provider.base_url, "http://127.0.0.1:11434/v1");

        // Generic OpenAiCompatible rejects remote http://
        let cfg = test_config(
            ProviderKind::OpenAiCompatible,
            Some("http://192.168.1.50:8000/v1"),
        );
        assert!(OpenAiCompatibleProvider::new(cfg, None).is_err());
    }

    #[test]
    fn openrouter_headers_and_free_tier_classification() {
        let cfg = test_config(
            ProviderKind::OpenRouter,
            Some("https://openrouter.ai/api/v1"),
        );
        let provider =
            OpenAiCompatibleProvider::new(cfg, Some(SecretString::new("sk-or-v1-test123456")))
                .unwrap();

        let headers = provider.build_headers(true).unwrap();
        assert_eq!(
            headers.get("http-referer").unwrap(),
            "https://github.com/XC01Q/echo"
        );
        assert_eq!(headers.get("x-title").unwrap(), "Echo AI");
        assert!(headers.get(AUTHORIZATION).is_some());

        assert_eq!(
            provider.classify_discovered_pricing("meta-llama/llama-3.3-70b:free"),
            PricingTier::VerifiedFreeTier
        );
        assert_eq!(
            provider.classify_discovered_pricing("anthropic/claude-3.5-sonnet"),
            PricingTier::PotentiallyPaid
        );
    }

    #[test]
    fn llama_cpp_omits_stream_options_while_cloud_includes_it() {
        let req = TextGenerationRequest {
            model: "test-model".to_string(),
            system_instruction: Some("Be concise".to_string()),
            messages: vec![ChatMessage::text(ChatRole::User, "Hello")],
            temperature: None,
            max_output_tokens: None,
        };

        let llama = OpenAiCompatibleProvider::new(
            test_config(
                ProviderKind::LlamaCppServer,
                Some("http://127.0.0.1:8080/v1"),
            ),
            None,
        )
        .unwrap();
        let llama_body = llama.build_chat_request(&req, true).unwrap();
        assert!(llama_body.stream_options.is_none());

        let openai = OpenAiCompatibleProvider::new(
            test_config(ProviderKind::OpenAi, Some("https://api.openai.com/v1")),
            Some(SecretString::new("sk-proj-123456789012")),
        )
        .unwrap();
        let openai_body = openai.build_chat_request(&req, true).unwrap();
        assert!(openai_body.stream_options.is_some());
    }

    #[tokio::test]
    async fn deepseek_rejects_vision_with_unsupported_capability() {
        let deepseek = OpenAiCompatibleProvider::new(
            test_config(ProviderKind::DeepSeek, Some("https://api.deepseek.com/v1")),
            Some(SecretString::new("sk-deepseek-1234567890")),
        )
        .unwrap();

        let err = deepseek
            .analyze_image(
                "deepseek-chat",
                "describe",
                "image/png",
                "AAAA",
                None,
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, echo_core::EchoError::Configuration { .. }));
        assert!(err.to_string().contains("vision"));
    }
}
