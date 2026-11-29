use crate::http::unix_timestamp_now;
use async_trait::async_trait;
use echo_core::{
    AiProvider, ChatMessage, ChatPart, ChatRole, DiscoveredModel, GEMINI_REST_BASE_URL,
    ModelDiscovery, PricingTier, ProviderCapabilities, ProviderConfig, ProviderError,
    ProviderHealth, ProviderHealthStatus, ProviderKind, RealtimeAudioProvider, Result,
    StreamingResponse, TextGenerationOutput, TextGenerationProvider, TextGenerationRequest,
    VisionProvider, validate_provider_base_url, verified_model_catalog,
};
use gemini_client::{
    ContentPart, GeminiRestClient, GenerateContentRequest, InlineDataPart, RestContent,
    SecretString,
};
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(any(test, feature = "test-helpers"))]
use crate::http::validate_loopback_test_url;

const DEFAULT_GEMINI_UPLOAD_BASE_URL: &str =
    "https://generativelanguage.googleapis.com/upload/v1beta";

/// Provider adapter wrapping `gemini_client::GeminiRestClient` while keeping the existing
/// `gemini-client` WebSocket Live API path completely untouched.
#[derive(Clone)]
pub struct GeminiProviderAdapter {
    config: ProviderConfig,
    rest: GeminiRestClient,
}

impl GeminiProviderAdapter {
    /// Production constructor validating the REST base URL via `echo_core::validate_provider_base_url`.
    pub fn new(config: ProviderConfig, api_key: SecretString) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        if api_key.is_empty() {
            return Err(ProviderError::Authentication(format!(
                "API key is required for Gemini provider '{}'.",
                config.id
            ))
            .into());
        }

        let raw_url = config.effective_base_url().unwrap_or(GEMINI_REST_BASE_URL);
        let parsed = validate_provider_base_url(raw_url, ProviderKind::Gemini)?;
        let base_url = parsed.as_str().trim_end_matches('/').to_string();
        let upload_url = if base_url == GEMINI_REST_BASE_URL {
            DEFAULT_GEMINI_UPLOAD_BASE_URL.to_string()
        } else {
            format!("{base_url}/upload")
        };

        let rest = GeminiRestClient::with_base_url(api_key, base_url, upload_url)?;
        Ok(Self { config, rest })
    }

    /// Loopback-only constructor for offline mock contract tests.
    #[cfg(any(test, feature = "test-helpers"))]
    pub fn new_for_loopback_test(config: ProviderConfig, api_key: SecretString) -> Result<Self> {
        Self::validate_kind(config.kind)?;
        if api_key.is_empty() {
            return Err(ProviderError::Authentication(format!(
                "API key is required for Gemini provider '{}'.",
                config.id
            ))
            .into());
        }

        let raw_url = config.effective_base_url().ok_or_else(|| {
            ProviderError::InvalidUrl("Loopback Gemini test requires a base URL.".into())
        })?;
        let parsed = validate_loopback_test_url(raw_url)?;
        let base_url = parsed.as_str().trim_end_matches('/').to_string();
        let upload_url = format!("{base_url}/upload");

        let rest = GeminiRestClient::with_base_url(api_key, base_url, upload_url)?;
        Ok(Self { config, rest })
    }

    /// Access the underlying `GeminiRestClient` for Files API or low-level calls.
    pub fn rest_client(&self) -> &GeminiRestClient {
        &self.rest
    }

    fn validate_kind(kind: ProviderKind) -> Result<()> {
        if kind != ProviderKind::Gemini {
            return Err(ProviderError::Configuration(format!(
                "GeminiProviderAdapter requires ProviderKind::Gemini, got {kind:?}."
            ))
            .into());
        }
        Ok(())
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
                "No model specified for Gemini provider '{}'.",
                self.config.id
            ))
            .into());
        }
        Ok(model.to_string())
    }
}

fn build_gemini_request(request: &TextGenerationRequest) -> GenerateContentRequest {
    let mut system_parts: Vec<String> = Vec::new();
    if let Some(ref sys) = request.system_instruction {
        let trimmed = sys.trim();
        if !trimmed.is_empty() {
            system_parts.push(trimmed.to_string());
        }
    }

    let mut contents = Vec::new();
    for msg in &request.messages {
        match msg.role {
            ChatRole::System => {
                for part in &msg.parts {
                    if let ChatPart::Text(t) = part {
                        let trimmed = t.trim();
                        if !trimmed.is_empty() {
                            system_parts.push(trimmed.to_string());
                        }
                    }
                }
            }
            ChatRole::User | ChatRole::Assistant => {
                let role = match msg.role {
                    ChatRole::Assistant => "model",
                    ChatRole::User | ChatRole::System => "user",
                };
                let parts = msg
                    .parts
                    .iter()
                    .map(|p| match p {
                        ChatPart::Text(t) => ContentPart::text(t.clone()),
                        ChatPart::ImageBase64 { mime_type, data } => ContentPart {
                            text: None,
                            inline_data: Some(InlineDataPart {
                                mime_type: mime_type.clone(),
                                data: data.clone(),
                            }),
                            file_data: None,
                        },
                    })
                    .collect();

                contents.push(RestContent {
                    role: Some(role.to_string()),
                    parts,
                });
            }
        }
    }

    let system_instruction = if system_parts.is_empty() {
        None
    } else {
        Some(RestContent {
            role: None,
            parts: vec![ContentPart::text(system_parts.join("\n\n"))],
        })
    };

    GenerateContentRequest {
        contents,
        system_instruction,
    }
}

#[async_trait]
impl AiProvider for GeminiProviderAdapter {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::for_kind(ProviderKind::Gemini)
    }

    async fn health_check(&self) -> Result<ProviderHealth> {
        let start = Instant::now();
        let models = self.rest.verify_api_key().await?;
        let latency_ms = start.elapsed().as_millis() as u64;
        Ok(ProviderHealth {
            provider_id: self.config.id.clone(),
            status: ProviderHealthStatus::Healthy,
            latency_ms: Some(latency_ms),
            message: format!("Connected ({} models, {} ms)", models.len(), latency_ms),
            checked_at: unix_timestamp_now(),
        })
    }
}

#[async_trait]
impl ModelDiscovery for GeminiProviderAdapter {
    async fn list_models(&self) -> Result<Vec<DiscoveredModel>> {
        let remote = self.rest.verify_api_key().await?;
        let catalog: HashMap<String, _> = verified_model_catalog()
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect();

        let default_caps = self.capabilities();
        let models = remote
            .into_iter()
            .map(|info| {
                let id = info
                    .name
                    .strip_prefix("models/")
                    .unwrap_or(&info.name)
                    .to_string();
                if let Some(known) = catalog.get(&id) {
                    let mut caps = default_caps.clone();
                    caps.native_audio = known.supports_native_audio;
                    caps.vision = known.supports_vision;
                    caps.session_resumption = known.supports_live_api;
                    caps.transcription = known.supports_live_api;

                    DiscoveredModel {
                        id,
                        display_name: known.display_name.clone(),
                        provider_id: self.config.id.clone(),
                        capabilities: caps,
                        pricing_tier: if known.free_tier_available {
                            PricingTier::VerifiedFreeTier
                        } else {
                            PricingTier::PotentiallyPaid
                        },
                        deprecated: known.deprecated,
                        notes: known.notes.clone(),
                    }
                } else {
                    let mut caps = default_caps.clone();
                    let supports_live = info
                        .supported_generation_methods
                        .iter()
                        .any(|m| m.eq_ignore_ascii_case("bidiGenerateContent"));
                    caps.native_audio = supports_live;
                    caps.session_resumption = supports_live;
                    caps.transcription = supports_live;

                    let display_name = info
                        .display_name
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| id.clone());

                    DiscoveredModel {
                        id,
                        display_name,
                        provider_id: self.config.id.clone(),
                        capabilities: caps,
                        pricing_tier: PricingTier::UnknownPricing,
                        deprecated: false,
                        notes: String::new(),
                    }
                }
            })
            .collect();

        Ok(models)
    }
}

#[async_trait]
impl TextGenerationProvider for GeminiProviderAdapter {
    async fn generate_text(
        &self,
        request: TextGenerationRequest,
        cancel: CancellationToken,
    ) -> Result<TextGenerationOutput> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let model = self.resolve_model(&request.model)?;
        let gemini_req = build_gemini_request(&request);
        let (tx, mut rx) = mpsc::channel::<String>(64);

        let drain_handle = tokio::spawn(async move { while rx.recv().await.is_some() {} });

        let call_fut = self
            .rest
            .stream_generate_content(&model, &gemini_req, tx, cancel.clone());
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                drain_handle.abort();
                return Err(ProviderError::Cancelled.into());
            }
            res = call_fut => res,
        };

        let _ = drain_handle.await;

        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let full_text = result?;
        Ok(TextGenerationOutput {
            full_text,
            usage: None,
        })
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

        let model = self.resolve_model(&request.model)?;
        let gemini_req = build_gemini_request(&request);
        let (raw_tx, mut raw_rx) = mpsc::channel::<String>(64);

        let forward_handle = tokio::spawn(async move {
            while let Some(delta) = raw_rx.recv().await {
                if delta_tx
                    .send(StreamingResponse {
                        delta,
                        usage: None,
                        finish_reason: None,
                    })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        let call_fut =
            self.rest
                .stream_generate_content(&model, &gemini_req, raw_tx, cancel.clone());
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                forward_handle.abort();
                return Err(ProviderError::Cancelled.into());
            }
            res = call_fut => res,
        };

        let _ = forward_handle.await;

        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled.into());
        }

        let full_text = result?;
        Ok(TextGenerationOutput {
            full_text,
            usage: None,
        })
    }
}

#[async_trait]
impl VisionProvider for GeminiProviderAdapter {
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

#[async_trait]
impl RealtimeAudioProvider for GeminiProviderAdapter {
    async fn validate_realtime_ready(&self) -> Result<()> {
        if let Some(ref live_model) = self.config.live_model
            && live_model.trim().is_empty()
        {
            return Err(ProviderError::Configuration(
                "Gemini live_model cannot be empty when configured.".into(),
            )
            .into());
        }

        let _ = self.rest.verify_api_key().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use echo_core::{DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL};

    #[test]
    fn gemini_adapter_validates_url_and_key() {
        let mut cfg = ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL);
        assert!(GeminiProviderAdapter::new(cfg.clone(), SecretString::new("")).is_err());

        let ok = GeminiProviderAdapter::new(
            cfg.clone(),
            SecretString::new("AIzaSyTestDummyKey1234567890abcd"),
        );
        assert!(ok.is_ok());

        cfg.base_url = Some("http://127.0.0.1:8080/v1beta".to_string());
        assert!(
            GeminiProviderAdapter::new(
                cfg.clone(),
                SecretString::new("AIzaSyTestDummyKey1234567890abcd"),
            )
            .is_err()
        );
        assert!(
            GeminiProviderAdapter::new_for_loopback_test(
                cfg,
                SecretString::new("AIzaSyTestDummyKey1234567890abcd"),
            )
            .is_ok()
        );
    }

    #[test]
    fn build_gemini_request_maps_roles_system_and_inline_images() {
        let req = TextGenerationRequest {
            model: DEFAULT_TEXT_MODEL.to_string(),
            system_instruction: Some("System A".to_string()),
            messages: vec![
                ChatMessage::text(ChatRole::System, "System B"),
                ChatMessage {
                    role: ChatRole::User,
                    parts: vec![
                        ChatPart::Text("Inspect".to_string()),
                        ChatPart::ImageBase64 {
                            mime_type: "image/png".to_string(),
                            data: "AAAA".to_string(),
                        },
                    ],
                },
                ChatMessage::text(ChatRole::Assistant, "Looks good"),
            ],
            temperature: None,
            max_output_tokens: None,
        };

        let built = build_gemini_request(&req);
        assert_eq!(
            built
                .system_instruction
                .as_ref()
                .and_then(|s| s.parts.first())
                .and_then(|p| p.text.as_deref()),
            Some("System A\n\nSystem B")
        );
        assert_eq!(built.contents.len(), 2);
        assert_eq!(built.contents[0].role.as_deref(), Some("user"));
        assert_eq!(
            built.contents[0].parts[1]
                .inline_data
                .as_ref()
                .map(|i| i.mime_type.as_str()),
            Some("image/png")
        );
        assert_eq!(built.contents[1].role.as_deref(), Some("model"));
    }
}
