pub mod anthropic;
pub mod gemini;
pub mod http;
pub mod local_detect;
pub mod openai_compat;

pub use anthropic::AnthropicProvider;
pub use gemini::GeminiProviderAdapter;
pub use gemini_client::SecretString;
pub use local_detect::{detect_local_llm_engines, detect_local_llm_engines_at};
pub use openai_compat::OpenAiCompatibleProvider;

use echo_core::{
    AiProvider, ModelDiscovery, ProviderConfig, ProviderError, ProviderKind, Result,
    TextGenerationProvider, VisionProvider,
};
use std::sync::Arc;

/// Unified trait-object bundle for a configured AI provider instance.
#[derive(Clone)]
pub struct ProviderBundle {
    pub ai: Arc<dyn AiProvider>,
    pub text: Arc<dyn TextGenerationProvider>,
    pub discovery: Option<Arc<dyn ModelDiscovery>>,
    pub vision: Option<Arc<dyn VisionProvider>>,
}

/// Construct a production `ProviderBundle` for any supported `ProviderKind`.
///
/// Validates URLs via `echo_core::validate_provider_base_url` and enforces API key
/// presence for cloud providers requiring credentials.
pub fn build_provider_bundle(
    config: ProviderConfig,
    api_key: Option<SecretString>,
) -> Result<ProviderBundle> {
    match config.kind {
        ProviderKind::Gemini => {
            let key = require_api_key(&config, api_key)?;
            let adapter = Arc::new(GeminiProviderAdapter::new(config, key)?);
            Ok(ProviderBundle {
                ai: adapter.clone(),
                text: adapter.clone(),
                discovery: Some(adapter.clone()),
                vision: Some(adapter),
            })
        }
        ProviderKind::Anthropic => {
            let key = require_api_key(&config, api_key)?;
            let provider = Arc::new(AnthropicProvider::new(config, key)?);
            Ok(ProviderBundle {
                ai: provider.clone(),
                text: provider.clone(),
                discovery: Some(provider.clone()),
                vision: Some(provider),
            })
        }
        ProviderKind::OpenAi
        | ProviderKind::OpenRouter
        | ProviderKind::Groq
        | ProviderKind::DeepSeek
        | ProviderKind::OpenAiCompatible
        | ProviderKind::Ollama
        | ProviderKind::LmStudio
        | ProviderKind::LlamaCppServer => {
            let provider = Arc::new(OpenAiCompatibleProvider::new(config, api_key)?);
            let vision: Option<Arc<dyn VisionProvider>> = if provider.capabilities().vision {
                Some(provider.clone())
            } else {
                None
            };
            Ok(ProviderBundle {
                ai: provider.clone(),
                text: provider.clone(),
                discovery: Some(provider),
                vision,
            })
        }
    }
}

/// Construct a Strict Offline `ProviderBundle`: rejects any non-local `ProviderKind`
/// (e.g., Gemini/OpenAI/Anthropic/OpenAiCompatible) and any non-loopback URL, and disables HTTP proxies.
pub fn build_strict_offline_provider_bundle(
    config: ProviderConfig,
    api_key: Option<SecretString>,
) -> Result<ProviderBundle> {
    let provider = Arc::new(OpenAiCompatibleProvider::new_strict_offline(
        config, api_key,
    )?);
    let vision: Option<Arc<dyn VisionProvider>> = if provider.capabilities().vision {
        Some(provider.clone())
    } else {
        None
    };
    Ok(ProviderBundle {
        ai: provider.clone(),
        text: provider.clone(),
        discovery: Some(provider),
        vision,
    })
}

/// Construct a `ProviderBundle` targeting a loopback mock server for offline contract tests.
#[cfg(any(test, feature = "test-helpers"))]
pub fn build_provider_bundle_for_loopback_test(
    config: ProviderConfig,
    api_key: Option<SecretString>,
) -> Result<ProviderBundle> {
    match config.kind {
        ProviderKind::Gemini => {
            let key = require_api_key(&config, api_key)?;
            let adapter = Arc::new(GeminiProviderAdapter::new_for_loopback_test(config, key)?);
            Ok(ProviderBundle {
                ai: adapter.clone(),
                text: adapter.clone(),
                discovery: Some(adapter.clone()),
                vision: Some(adapter),
            })
        }
        ProviderKind::Anthropic => {
            let key = require_api_key(&config, api_key)?;
            let provider = Arc::new(AnthropicProvider::new_for_loopback_test(config, key)?);
            Ok(ProviderBundle {
                ai: provider.clone(),
                text: provider.clone(),
                discovery: Some(provider.clone()),
                vision: Some(provider),
            })
        }
        ProviderKind::OpenAi
        | ProviderKind::OpenRouter
        | ProviderKind::Groq
        | ProviderKind::DeepSeek
        | ProviderKind::OpenAiCompatible
        | ProviderKind::Ollama
        | ProviderKind::LmStudio
        | ProviderKind::LlamaCppServer => {
            let provider = Arc::new(OpenAiCompatibleProvider::new_for_loopback_test(
                config, api_key,
            )?);
            let vision: Option<Arc<dyn VisionProvider>> = if provider.capabilities().vision {
                Some(provider.clone())
            } else {
                None
            };
            Ok(ProviderBundle {
                ai: provider.clone(),
                text: provider.clone(),
                discovery: Some(provider),
                vision,
            })
        }
    }
}

fn require_api_key(config: &ProviderConfig, api_key: Option<SecretString>) -> Result<SecretString> {
    match api_key {
        Some(key) if !key.is_empty() => Ok(key),
        _ => Err(ProviderError::Authentication(format!(
            "API key is required for provider '{}' ({:?}).",
            config.id, config.kind
        ))
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use echo_core::{DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL, PricingTier};

    fn make_config(kind: ProviderKind, base_url: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            id: format!("bundle-{kind:?}"),
            name: kind.display_name().to_string(),
            kind,
            enabled: true,
            base_url: base_url.map(str::to_string),
            default_model: "default-model".to_string(),
            live_model: None,
            pricing_tier: PricingTier::UnknownPricing,
            paid_consent_acknowledged: false,
            timeout_secs: 30,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: "key_id".to_string(),
        }
    }

    #[test]
    fn build_provider_bundle_routes_all_provider_kinds() {
        let gemini = build_provider_bundle(
            ProviderConfig::default_gemini(DEFAULT_LIVE_MODEL, DEFAULT_TEXT_MODEL),
            Some(SecretString::new("AIzaSyDummyKey1234567890abcdef")),
        )
        .unwrap();
        assert_eq!(gemini.ai.kind(), ProviderKind::Gemini);
        assert!(gemini.vision.is_some());
        assert!(gemini.discovery.is_some());

        let anthropic = build_provider_bundle(
            make_config(ProviderKind::Anthropic, None),
            Some(SecretString::new("sk-ant-api03-dummy1234567890")),
        )
        .unwrap();
        assert_eq!(anthropic.ai.kind(), ProviderKind::Anthropic);
        assert!(anthropic.vision.is_some());

        let deepseek = build_provider_bundle(
            make_config(ProviderKind::DeepSeek, None),
            Some(SecretString::new("sk-deepseek-dummy1234567890")),
        )
        .unwrap();
        assert_eq!(deepseek.ai.kind(), ProviderKind::DeepSeek);
        assert!(deepseek.vision.is_none());

        let ollama = build_provider_bundle(make_config(ProviderKind::Ollama, None), None).unwrap();
        assert_eq!(ollama.ai.kind(), ProviderKind::Ollama);
        assert!(ollama.vision.is_some());
    }
}
