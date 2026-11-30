use crate::http::build_loopback_http_client;
use echo_core::{LocalLlmEngineStatus, ProviderKind, Result, validate_strict_offline_url};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use std::time::Instant;

const PROBE_TIMEOUT_SECS: u64 = 2;
const PROBE_CONNECT_TIMEOUT_MS: u64 = 750;

pub const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";
pub const DEFAULT_LM_STUDIO_URL: &str = "http://127.0.0.1:1234/v1";
pub const DEFAULT_LLAMACPP_URLS: &[&str] = &["http://127.0.0.1:9931", "http://127.0.0.1:8080"];

#[derive(Debug, Deserialize)]
struct OllamaTagsPayload {
    #[serde(default)]
    models: Vec<OllamaTagEntry>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagEntry {
    name: String,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelsPayload {
    #[serde(default)]
    data: Vec<OpenAiModelId>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelId {
    id: String,
}

/// Probe default local loopback LLM engines (`Ollama` on 11434, `LM Studio` on 1234,
/// and `llama.cpp` server on 9931 / 8080) concurrently without using any system proxy.
pub async fn detect_local_llm_engines() -> Vec<LocalLlmEngineStatus> {
    detect_local_llm_engines_at(
        DEFAULT_OLLAMA_URL,
        DEFAULT_LM_STUDIO_URL,
        DEFAULT_LLAMACPP_URLS,
    )
    .await
    .unwrap_or_default()
}

/// Probe local loopback LLM engines at explicit validated loopback URLs (also used in tests).
pub async fn detect_local_llm_engines_at(
    ollama_url: &str,
    lmstudio_url: &str,
    llamacpp_urls: &[&str],
) -> Result<Vec<LocalLlmEngineStatus>> {
    let ollama_parsed = validate_strict_offline_url(ollama_url)?;
    let lmstudio_parsed = validate_strict_offline_url(lmstudio_url)?;
    let mut llamacpp_parsed = Vec::with_capacity(llamacpp_urls.len());
    for raw in llamacpp_urls {
        llamacpp_parsed.push(validate_strict_offline_url(raw)?);
    }

    let client = build_loopback_http_client(PROBE_TIMEOUT_SECS, PROBE_CONNECT_TIMEOUT_MS)?;

    let (ollama, lmstudio, llamacpp) = tokio::join!(
        probe_ollama(&client, ollama_parsed.as_str().trim_end_matches('/')),
        probe_lmstudio(&client, lmstudio_parsed.as_str().trim_end_matches('/')),
        probe_llamacpp(&client, &llamacpp_parsed),
    );

    Ok(vec![ollama, lmstudio, llamacpp])
}

async fn probe_ollama(client: &Client, base_url: &str) -> LocalLlmEngineStatus {
    let root = base_url.strip_suffix("/v1").unwrap_or(base_url);
    let tags_url = format!("{root}/api/tags");
    let started = Instant::now();

    match client.get(&tags_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let models = resp
                .json::<OllamaTagsPayload>()
                .await
                .map(|p| p.models.into_iter().map(|m| m.name).collect::<Vec<_>>())
                .unwrap_or_default();
            let count = models.len();
            LocalLlmEngineStatus {
                kind: ProviderKind::Ollama,
                name: ProviderKind::Ollama.display_name().to_string(),
                base_url: root.to_string(),
                reachable: true,
                loading: false,
                status_message: format!("Running ({count} model(s) ready, {latency_ms} ms)"),
                models,
                latency_ms: Some(latency_ms),
            }
        }
        Ok(resp) => LocalLlmEngineStatus {
            kind: ProviderKind::Ollama,
            name: ProviderKind::Ollama.display_name().to_string(),
            base_url: root.to_string(),
            reachable: false,
            loading: false,
            status_message: format!("Responded HTTP {} at {tags_url}", resp.status()),
            models: Vec::new(),
            latency_ms: Some(started.elapsed().as_millis() as u64),
        },
        Err(_) => LocalLlmEngineStatus {
            kind: ProviderKind::Ollama,
            name: ProviderKind::Ollama.display_name().to_string(),
            base_url: root.to_string(),
            reachable: false,
            loading: false,
            status_message: "Not running on 127.0.0.1:11434".to_string(),
            models: Vec::new(),
            latency_ms: None,
        },
    }
}

async fn probe_lmstudio(client: &Client, base_url: &str) -> LocalLlmEngineStatus {
    let v1_url = if base_url.ends_with("/v1") {
        base_url.to_string()
    } else {
        format!("{base_url}/v1")
    };
    let models_url = format!("{v1_url}/models");
    let started = Instant::now();

    match client.get(&models_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let models = resp
                .json::<OpenAiModelsPayload>()
                .await
                .map(|p| p.data.into_iter().map(|m| m.id).collect::<Vec<_>>())
                .unwrap_or_default();
            let count = models.len();
            LocalLlmEngineStatus {
                kind: ProviderKind::LmStudio,
                name: ProviderKind::LmStudio.display_name().to_string(),
                base_url: v1_url,
                reachable: true,
                loading: false,
                status_message: format!("Running ({count} model(s) loaded, {latency_ms} ms)"),
                models,
                latency_ms: Some(latency_ms),
            }
        }
        Ok(resp) => LocalLlmEngineStatus {
            kind: ProviderKind::LmStudio,
            name: ProviderKind::LmStudio.display_name().to_string(),
            base_url: v1_url,
            reachable: false,
            loading: false,
            status_message: format!("Responded HTTP {} at {models_url}", resp.status()),
            models: Vec::new(),
            latency_ms: Some(started.elapsed().as_millis() as u64),
        },
        Err(_) => LocalLlmEngineStatus {
            kind: ProviderKind::LmStudio,
            name: ProviderKind::LmStudio.display_name().to_string(),
            base_url: v1_url,
            reachable: false,
            loading: false,
            status_message: "Not running on 127.0.0.1:1234".to_string(),
            models: Vec::new(),
            latency_ms: None,
        },
    }
}

async fn probe_llamacpp(client: &Client, candidates: &[url::Url]) -> LocalLlmEngineStatus {
    for candidate in candidates {
        let raw = candidate.as_str().trim_end_matches('/');
        let root = raw.strip_suffix("/v1").unwrap_or(raw);
        let v1_url = format!("{root}/v1");
        let health_url = format!("{root}/health");
        let started = Instant::now();

        match client.get(&health_url).send().await {
            Ok(resp) => {
                let status = resp.status();
                let latency_ms = started.elapsed().as_millis() as u64;
                if status == StatusCode::OK {
                    let models = fetch_openai_models(client, &v1_url).await;
                    let count = models.len();
                    return LocalLlmEngineStatus {
                        kind: ProviderKind::LlamaCppServer,
                        name: ProviderKind::LlamaCppServer.display_name().to_string(),
                        base_url: v1_url,
                        reachable: true,
                        loading: false,
                        status_message: format!(
                            "Ready on {root} ({count} model(s), {latency_ms} ms)"
                        ),
                        models,
                        latency_ms: Some(latency_ms),
                    };
                }
                if status == StatusCode::SERVICE_UNAVAILABLE {
                    let body = resp.text().await.unwrap_or_default();
                    let lower = body.to_ascii_lowercase();
                    let is_loading = lower.contains("loading") || body.trim().is_empty();
                    return LocalLlmEngineStatus {
                        kind: ProviderKind::LlamaCppServer,
                        name: ProviderKind::LlamaCppServer.display_name().to_string(),
                        base_url: v1_url,
                        reachable: true,
                        loading: is_loading,
                        status_message: if is_loading {
                            format!("Loading model on {root} (HTTP 503)...")
                        } else {
                            format!("llama.cpp server busy on {root} (HTTP 503)")
                        },
                        models: Vec::new(),
                        latency_ms: Some(latency_ms),
                    };
                }
                if status == StatusCode::NOT_FOUND {
                    let models = fetch_openai_models(client, &v1_url).await;
                    if !models.is_empty() {
                        return LocalLlmEngineStatus {
                            kind: ProviderKind::LlamaCppServer,
                            name: ProviderKind::LlamaCppServer.display_name().to_string(),
                            base_url: v1_url,
                            reachable: true,
                            loading: false,
                            status_message: format!(
                                "Ready on {root} ({} model(s), {latency_ms} ms)",
                                models.len()
                            ),
                            models,
                            latency_ms: Some(latency_ms),
                        };
                    }
                }
            }
            Err(_) => continue,
        }
    }

    let fallback_v1 = candidates
        .last()
        .map(|u| {
            let r = u.as_str().trim_end_matches('/');
            let root = r.strip_suffix("/v1").unwrap_or(r);
            format!("{root}/v1")
        })
        .unwrap_or_else(|| "http://127.0.0.1:8080/v1".to_string());

    LocalLlmEngineStatus {
        kind: ProviderKind::LlamaCppServer,
        name: ProviderKind::LlamaCppServer.display_name().to_string(),
        base_url: fallback_v1,
        reachable: false,
        loading: false,
        status_message: "Not running on 127.0.0.1:9931 or 127.0.0.1:8080".to_string(),
        models: Vec::new(),
        latency_ms: None,
    }
}

async fn fetch_openai_models(client: &Client, v1_url: &str) -> Vec<String> {
    let url = format!("{v1_url}/models");
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => resp
            .json::<OpenAiModelsPayload>()
            .await
            .map(|p| p.data.into_iter().map(|m| m.id).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}
