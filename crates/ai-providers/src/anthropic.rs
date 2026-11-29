use crate::http::{
    SseEvent, SseParser, build_http_client, classify_http_status, classify_reqwest_error,
    redact_provider_text, retry_after_from_headers, unix_timestamp_now,
};
use async_trait::async_trait;
use echo_core::{
    AiProvider, ChatMessage, ChatPart, ChatRole, DiscoveredModel, ModelDiscovery, PricingTier,
    ProviderCapabilities, ProviderConfig, ProviderError, ProviderHealth, ProviderHealthStatus,
    ProviderKind, Result, StreamingResponse, TextGenerationOutput, TextGenerationProvider,
    TextGenerationRequest, UsageMetadata, VisionProvider, validate_provider_base_url,
};
use futures_util::StreamExt;
use gemini_client::SecretString;
use reqwest::Client;
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(any(test, feature = "test-helpers"))]
use crate::http::validate_loopback_test_url;

const ANTHROPIC_API_VERSION: &str = "2023-06-01";
const DEFAULT_ANTHROPIC_MAX_TOKENS: u32 = 1024;

/// Anthropic Claude Messages API provider adapter.
#[derive(Clone)]
pub struct AnthropicProvider {
    config: ProviderConfig,
    base_url: String,
    api_key: SecretString,
    http: Client,
}

impl AnthropicProvider {
    /// Production constructor validating the base URL via `echo_core::validate_provider_base_url`
    /// and enforcing a non-empty Anthropic API key.
    pub fn new(config: ProviderConfig, api_key: SecretString) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        let raw_url = config.effective_base_url().ok_or_else(|| {
            ProviderError::InvalidUrl("Anthropic provider requires a base URL.".into())
        })?;
        let parsed = validate_provider_base_url(raw_url, ProviderKind::Anthropic)?;
        Self::finish_init(config, parsed, api_key)
    }

    /// Loopback-only constructor for offline mock contract tests.
    #[cfg(any(test, feature = "test-helpers"))]
    pub fn new_for_loopback_test(config: ProviderConfig, api_key: SecretString) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        let raw_url = config.effective_base_url().ok_or_else(|| {
            ProviderError::InvalidUrl("Anthropic provider requires a base URL.".into())
        })?;
        let parsed = validate_loopback_test_url(raw_url)?;
        Self::finish_init(config, parsed, api_key)
    }

    fn validate_kind(kind: ProviderKind) -> Result<()> {
        if kind != ProviderKind::Anthropic {
            return Err(ProviderError::Configuration(format!(
                "AnthropicProvider requires ProviderKind::Anthropic, got {kind:?}."
            ))
            .into());
        }
        Ok(())
    }

    fn finish_init(
        config: ProviderConfig,
        parsed_url: url::Url,
        api_key: SecretString,
    ) -> Result<Self> {
        if api_key.is_empty() {
            return Err(ProviderError::Authentication(format!(
                "API key is required for Anthropic provider '{}'.",
                config.id
            ))
            .into());
        }
        let base_url = parsed_url.as_str().trim_end_matches('/').to_string();
        let http = build_http_client(config.timeout_secs)?;
        Ok(Self {
            config,
            base_url,
            api_key,
            http,
        })
    }

    fn build_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        let key_val = HeaderValue::from_str(self.api_key.expose()).map_err(|_| {
            ProviderError::Configuration(
                "Anthropic API key contains invalid HTTP header characters.".into(),
            )
        })?;
        headers.insert(HeaderName::from_static("x-api-key"), key_val);
        headers.insert(
            HeaderName::from_static("anthropic-version"),
            HeaderValue::from_static(ANTHROPIC_API_VERSION),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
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
                "No model specified for Anthropic provider '{}'.",
                self.config.id
            ))
            .into());
        }
        Ok(model.to_string())
    }

    fn build_messages_request(
        &self,
        request: &TextGenerationRequest,
        stream: bool,
    ) -> Result<AnthropicMessagesRequest> {
        let model = self.resolve_model(&request.model)?;
        let max_tokens = request
            .max_output_tokens
            .or(self.config.max_output_tokens)
            .unwrap_or(DEFAULT_ANTHROPIC_MAX_TOKENS);

        let mut system_parts: Vec<String> = Vec::new();
        if let Some(ref sys) = request.system_instruction {
            let trimmed = sys.trim();
            if !trimmed.is_empty() {
                system_parts.push(trimmed.to_string());
            }
        }

        let mut messages = Vec::new();
        for msg in &request.messages {
            match msg.role {
                ChatRole::System => {
                    let sys_text = msg
                        .parts
                        .iter()
                        .filter_map(|p| match p {
                            ChatPart::Text(t) => Some(t.trim()),
                            ChatPart::ImageBase64 { .. } => None,
                        })
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !sys_text.is_empty() {
                        system_parts.push(sys_text);
                    }
                }
                ChatRole::User | ChatRole::Assistant => {
                    messages.push(convert_anthropic_message(msg));
                }
            }
        }

        let system = if system_parts.is_empty() {
            None
        } else {
            Some(system_parts.join("\n\n"))
        };

        Ok(AnthropicMessagesRequest {
            model,
            max_tokens,
            system,
            messages,
            temperature: request.temperature.or(self.config.temperature),
            stream,
        })
    }
}

fn convert_anthropic_message(msg: &ChatMessage) -> AnthropicMessage {
    let role = match msg.role {
        ChatRole::Assistant => "assistant",
        ChatRole::User | ChatRole::System => "user",
    }
    .to_string();

    let has_image = msg
        .parts
        .iter()
        .any(|p| matches!(p, ChatPart::ImageBase64 { .. }));

    if !has_image {
        let text = msg
            .parts
            .iter()
            .filter_map(|p| match p {
                ChatPart::Text(t) => Some(t.as_str()),
                ChatPart::ImageBase64 { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        return AnthropicMessage {
            role,
            content: AnthropicMessageContent::Text(text),
        };
    }

    let blocks = msg
        .parts
        .iter()
        .map(|p| match p {
            ChatPart::Text(text) => AnthropicContentBlock::Text { text: text.clone() },
            ChatPart::ImageBase64 { mime_type, data } => AnthropicContentBlock::Image {
                source: AnthropicImageSource {
                    source_type: "base64",
                    media_type: mime_type.clone(),
                    data: data.clone(),
                },
            },
        })
        .collect();

    AnthropicMessage {
        role,
        content: AnthropicMessageContent::Blocks(blocks),
    }
}

#[derive(Debug, Serialize)]
struct AnthropicMessagesRequest {
    model: String,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
}

#[derive(Debug, Serialize)]
struct AnthropicMessage {
    role: String,
    content: AnthropicMessageContent,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AnthropicMessageContent {
    Text(String),
    Blocks(Vec<AnthropicContentBlock>),
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnthropicContentBlock {
    Text { text: String },
    Image { source: AnthropicImageSource },
}

#[derive(Debug, Serialize)]
struct AnthropicImageSource {
    #[serde(rename = "type")]
    source_type: &'static str,
    media_type: String,
    data: String,
}

#[derive(Debug, Deserialize)]
struct AnthropicModelsResponse {
    #[serde(default)]
    data: Vec<AnthropicModelEntry>,
}

#[derive(Debug, Deserialize)]
struct AnthropicModelEntry {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnthropicUsage {
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct AnthropicMessagesResponse {
    #[serde(default)]
    content: Vec<AnthropicResponseBlock>,
    #[serde(default)]
    usage: Option<AnthropicUsage>,
}

#[derive(Debug, Deserialize)]
struct AnthropicResponseBlock {
    #[serde(rename = "type", default)]
    block_type: String,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamEnvelope {
    #[serde(rename = "type", default)]
    event_type: Option<String>,
    #[serde(default)]
    message: Option<AnthropicStartMessage>,
    #[serde(default)]
    delta: Option<AnthropicDelta>,
    #[serde(default)]
    usage: Option<AnthropicUsage>,
    #[serde(default)]
    error: Option<AnthropicStreamError>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStartMessage {
    #[serde(default)]
    usage: Option<AnthropicUsage>,
}

#[derive(Debug, Deserialize)]
struct AnthropicDelta {
    #[serde(rename = "type", default)]
    delta_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamError {
    #[serde(rename = "type", default)]
    error_type: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Default)]
struct AnthropicStreamState {
    full_text: String,
    prompt_tokens: u64,
    response_tokens: u64,
    saw_usage: bool,
}

impl AnthropicStreamState {
    fn current_usage(&self) -> Option<UsageMetadata> {
        if !self.saw_usage {
            return None;
        }
        Some(UsageMetadata {
            prompt_tokens: self.prompt_tokens,
            response_tokens: self.response_tokens,
            total_tokens: self.prompt_tokens.saturating_add(self.response_tokens),
            estimated_cost_usd: None,
            is_local_estimate: false,
        })
    }
}

enum StreamAction {
    Continue,
    Stop,
}

async fn handle_anthropic_sse_event(
    ev: &SseEvent,
    state: &mut AnthropicStreamState,
    delta_tx: &mpsc::Sender<StreamingResponse>,
    secret_hint: &str,
) -> Result<StreamAction> {
    let trimmed = ev.data.trim();
    if trimmed.is_empty() {
        return Ok(StreamAction::Continue);
    }

    let Ok(parsed) = serde_json::from_str::<AnthropicStreamEnvelope>(trimmed) else {
        return Ok(StreamAction::Continue);
    };

    let event_name = ev
        .event
        .as_deref()
        .or(parsed.event_type.as_deref())
        .unwrap_or("");

    match event_name {
        "message_start" => {
            if let Some(msg) = parsed.message
                && let Some(usage) = msg.usage
            {
                if let Some(input) = usage.input_tokens {
                    state.prompt_tokens = input;
                    state.saw_usage = true;
                }
                if let Some(output) = usage.output_tokens {
                    state.response_tokens = output;
                    state.saw_usage = true;
                }
            }
            Ok(StreamAction::Continue)
        }
        "content_block_delta" => {
            if let Some(delta) = parsed.delta
                && delta.delta_type.as_deref() == Some("text_delta")
                && let Some(text) = delta.text
                && !text.is_empty()
            {
                state.full_text.push_str(&text);
                let _ = delta_tx
                    .send(StreamingResponse {
                        delta: text,
                        usage: None,
                        finish_reason: None,
                    })
                    .await;
            }
            Ok(StreamAction::Continue)
        }
        "message_delta" => {
            if let Some(usage) = parsed.usage {
                if let Some(input) = usage.input_tokens {
                    state.prompt_tokens = input;
                }
                if let Some(output) = usage.output_tokens {
                    state.response_tokens = output;
                }
                state.saw_usage = true;
            }
            let finish_reason = parsed.delta.and_then(|d| d.stop_reason);
            let usage = state.current_usage();
            if usage.is_some() || finish_reason.is_some() {
                let _ = delta_tx
                    .send(StreamingResponse {
                        delta: String::new(),
                        usage,
                        finish_reason,
                    })
                    .await;
            }
            Ok(StreamAction::Continue)
        }
        "message_stop" => Ok(StreamAction::Stop),
        "error" => {
            let err_type = parsed
                .error
                .as_ref()
                .and_then(|e| e.error_type.as_deref())
                .unwrap_or("api_error");
            let raw_msg = parsed
                .error
                .as_ref()
                .and_then(|e| e.message.as_deref())
                .unwrap_or(trimmed);
            let clean_msg = redact_provider_text(raw_msg, Some(secret_hint));
            let err = match err_type {
                "authentication_error" | "permission_error" => {
                    ProviderError::Authentication(format!("Anthropic {err_type}: {clean_msg}"))
                }
                "rate_limit_error" => ProviderError::RateLimited {
                    message: format!("Anthropic {err_type}: {clean_msg}"),
                    retry_after_ms: None,
                },
                "overloaded_error" => ProviderError::Network {
                    message: format!("Anthropic {err_type}: {clean_msg}"),
                    recoverable: true,
                },
                _ => ProviderError::Protocol(format!("Anthropic {err_type}: {clean_msg}")),
            };
            Err(err.into())
        }
        _ => Ok(StreamAction::Continue),
    }
}

#[async_trait]
impl AiProvider for AnthropicProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::for_kind(ProviderKind::Anthropic)
    }

    async fn health_check(&self) -> Result<ProviderHealth> {
        let start = Instant::now();
        let url = format!("{}/models", self.base_url);
        let headers = self.build_headers()?;

        let resp = self
            .http
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?;

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                Some(self.api_key.expose()),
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
impl ModelDiscovery for AnthropicProvider {
    async fn list_models(&self) -> Result<Vec<DiscoveredModel>> {
        let url = format!("{}/models", self.base_url);
        let headers = self.build_headers()?;

        let resp = self
            .http
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?;

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                Some(self.api_key.expose()),
                retry_after.as_deref(),
            )
            .into());
        }

        let parsed: AnthropicModelsResponse = resp.json().await.map_err(|e| {
            ProviderError::Protocol(format!(
                "Failed to parse Anthropic models response: {}",
                redact_provider_text(&e.to_string(), Some(self.api_key.expose()))
            ))
        })?;

        let caps = self.capabilities();
        let models = parsed
            .data
            .into_iter()
            .map(|entry| {
                let display_name = entry
                    .display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| entry.id.clone());

                DiscoveredModel {
                    id: entry.id,
                    display_name,
                    provider_id: self.config.id.clone(),
                    capabilities: caps.clone(),
                    pricing_tier: PricingTier::PotentiallyPaid,
                    deprecated: false,
                    notes: String::new(),
                }
            })
            .collect();

        Ok(models)
    }
}

#[async_trait]
impl TextGenerationProvider for AnthropicProvider {
    async fn generate_text(
        &self,
        request: TextGenerationRequest,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let payload = self.build_messages_request(&request, false)?;
        let url = format!("{}/messages", self.base_url);
        let headers = self.build_headers()?;

        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?,
        };

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        let body_text = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = resp.text() => res.map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?,
        };

        if !status.is_success() {
            return Err(classify_http_status(
                status,
                &body_text,
                Some(self.api_key.expose()),
                retry_after.as_deref(),
            )
            .into());
        }

        let parsed: AnthropicMessagesResponse = serde_json::from_str(&body_text).map_err(|e| {
            ProviderError::Protocol(format!(
                "Failed to parse Anthropic messages response: {}",
                redact_provider_text(&e.to_string(), Some(self.api_key.expose()))
            ))
        })?;

        let full_text = parsed
            .content
            .into_iter()
            .filter(|b| b.block_type == "text")
            .filter_map(|b| b.text)
            .collect::<Vec<_>>()
            .join("");

        let usage = parsed.usage.map(|u| {
            let prompt = u.input_tokens.unwrap_or(0);
            let response = u.output_tokens.unwrap_or(0);
            UsageMetadata {
                prompt_tokens: prompt,
                response_tokens: response,
                total_tokens: prompt.saturating_add(response),
                estimated_cost_usd: None,
                is_local_estimate: false,
            }
        });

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

        let payload = self.build_messages_request(&request, true)?;
        let url = format!("{}/messages", self.base_url);
        let headers = self.build_headers()?;

        let send_fut = self.http.post(&url).headers(headers).json(&payload).send();
        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
            res = send_fut => res.map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?,
        };

        let status = resp.status();
        let retry_after = retry_after_from_headers(resp.headers()).map(str::to_string);
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(classify_http_status(
                status,
                &body,
                Some(self.api_key.expose()),
                retry_after.as_deref(),
            )
            .into());
        }

        let mut stream = resp.bytes_stream();
        let mut parser = SseParser::new();
        let mut state = AnthropicStreamState::default();
        let mut stopped = false;

        while !stopped {
            let next_item = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled.into()),
                item = stream.next() => item,
            };

            let Some(item) = next_item else {
                break;
            };

            let bytes =
                item.map_err(|e| classify_reqwest_error(&e, Some(self.api_key.expose())))?;
            for ev in parser.push_chunk(&bytes) {
                match handle_anthropic_sse_event(&ev, &mut state, &delta_tx, self.api_key.expose())
                    .await?
                {
                    StreamAction::Continue => {}
                    StreamAction::Stop => {
                        stopped = true;
                        break;
                    }
                }
            }
        }

        if !stopped && let Some(ev) = parser.finish() {
            let _ = handle_anthropic_sse_event(&ev, &mut state, &delta_tx, self.api_key.expose())
                .await?;
        }

        let usage = state.current_usage();
        Ok(TextGenerationOutput {
            full_text: state.full_text,
            usage,
        })
    }
}

#[async_trait]
impl VisionProvider for AnthropicProvider {
    async fn analyze_image(
        &self,
        model: &str,
        prompt: &str,
        mime_type: &str,
        image_base64: &str,
        system_instruction: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        let request = TextGenerationRequest {
            model: model.to_string(),
            system_instruction: system_instruction.map(str::to_string),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                parts: vec![
                    ChatPart::ImageBase64 {
                        mime_type: mime_type.to_string(),
                        data: image_base64.to_string(),
                    },
                    ChatPart::Text(prompt.to_string()),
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

    fn anthropic_config(base_url: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            id: "test-anthropic".to_string(),
            name: "Anthropic Claude".to_string(),
            kind: ProviderKind::Anthropic,
            enabled: true,
            base_url: base_url.map(str::to_string),
            default_model: "claude-sonnet-4-20250514".to_string(),
            live_model: None,
            pricing_tier: PricingTier::PotentiallyPaid,
            paid_consent_acknowledged: true,
            timeout_secs: 45,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: "anthropic_api_key".to_string(),
        }
    }

    #[test]
    fn production_constructor_rejects_http_and_empty_key() {
        let http_cfg = anthropic_config(Some("http://127.0.0.1:8080/v1"));
        assert!(AnthropicProvider::new(http_cfg, SecretString::new("sk-ant-test")).is_err());

        let https_cfg = anthropic_config(Some("https://api.anthropic.com/v1"));
        assert!(AnthropicProvider::new(https_cfg.clone(), SecretString::new("   ")).is_err());

        let provider =
            AnthropicProvider::new(https_cfg, SecretString::new("sk-ant-api03-valid123456"))
                .unwrap();
        let headers = provider.build_headers().unwrap();
        assert_eq!(headers.get("anthropic-version").unwrap(), "2023-06-01");
        assert_eq!(headers.get(CONTENT_TYPE).unwrap(), "application/json");
        assert!(headers.get("x-api-key").is_some());
    }

    #[test]
    fn messages_request_sets_default_max_tokens_top_level_system_and_vision_blocks() {
        let provider = AnthropicProvider::new(
            anthropic_config(Some("https://api.anthropic.com/v1")),
            SecretString::new("sk-ant-api03-valid123456"),
        )
        .unwrap();

        let req = TextGenerationRequest {
            model: String::new(),
            system_instruction: Some("Top system".to_string()),
            messages: vec![
                ChatMessage::text(ChatRole::System, "Extra system"),
                ChatMessage {
                    role: ChatRole::User,
                    parts: vec![
                        ChatPart::ImageBase64 {
                            mime_type: "image/jpeg".to_string(),
                            data: "QUFB".to_string(),
                        },
                        ChatPart::Text("What is in this screenshot?".to_string()),
                    ],
                },
            ],
            temperature: Some(0.2),
            max_output_tokens: None,
        };

        let built = provider.build_messages_request(&req, true).unwrap();
        let json = serde_json::to_value(&built).unwrap();
        assert_eq!(json["model"], "claude-sonnet-4-20250514");
        assert_eq!(json["max_tokens"], 1024);
        assert_eq!(json["system"], "Top system\n\nExtra system");
        assert_eq!(json["stream"], true);
        assert_eq!(json["messages"][0]["role"], "user");
        assert_eq!(json["messages"][0]["content"][0]["type"], "image");
        assert_eq!(
            json["messages"][0]["content"][0]["source"]["type"],
            "base64"
        );
        assert_eq!(
            json["messages"][0]["content"][0]["source"]["media_type"],
            "image/jpeg"
        );
        assert_eq!(json["messages"][0]["content"][0]["source"]["data"], "QUFB");
    }

    #[tokio::test]
    async fn anthropic_sse_parser_handles_full_event_lifecycle_and_errors() {
        let mut parser = SseParser::new();
        let mut state = AnthropicStreamState::default();
        let (tx, mut rx) = mpsc::channel(16);

        let stream_payload = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":14,\"output_tokens\":0}}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello \"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Claude\"}}\n\n",
            "event: message_delta\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":9}}\n\n",
            "event: message_stop\n",
            "data: {\"type\":\"message_stop\"}\n\n"
        );

        let mut stopped = false;
        for ev in parser.push_chunk(stream_payload.as_bytes()) {
            if matches!(
                handle_anthropic_sse_event(&ev, &mut state, &tx, "sk-ant-secret")
                    .await
                    .unwrap(),
                StreamAction::Stop
            ) {
                stopped = true;
                break;
            }
        }
        assert!(stopped);
        assert_eq!(state.full_text, "Hello Claude");
        let usage = state.current_usage().unwrap();
        assert_eq!(usage.prompt_tokens, 14);
        assert_eq!(usage.response_tokens, 9);
        assert_eq!(usage.total_tokens, 23);

        drop(tx);
        let mut received = Vec::new();
        while let Some(item) = rx.recv().await {
            received.push(item);
        }
        assert_eq!(received.len(), 3);
        assert_eq!(received[0].delta, "Hello ");
        assert_eq!(received[1].delta, "Claude");
        assert_eq!(received[2].finish_reason.as_deref(), Some("end_turn"));

        // Verify SSE `error` event redacts secrets and maps to typed EchoError
        let err_event = SseEvent {
            event: Some("error".to_string()),
            data: r#"{"type":"error","error":{"type":"rate_limit_error","message":"limit hit for sk-ant-api03-mysecret99999"}}"#.to_string(),
        };
        let (tx2, _rx2) = mpsc::channel(4);
        let err =
            handle_anthropic_sse_event(&err_event, &mut state, &tx2, "sk-ant-api03-mysecret99999")
                .await
                .err()
                .expect("error event must fail stream");
        assert!(matches!(err, echo_core::EchoError::RateLimited { .. }));
        assert!(!err.to_string().contains("sk-ant-api03-mysecret99999"));
    }
}
