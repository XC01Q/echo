use ai_providers::{AnthropicProvider, OpenAiCompatibleProvider, SecretString};
use echo_core::{
    AiProvider, ChatMessage, ChatRole, EchoError, ModelDiscovery, PricingTier, ProviderConfig,
    ProviderHealthStatus, ProviderKind, StreamingResponse, TextGenerationProvider,
    TextGenerationRequest,
};
use mock_server::providers_mock::{MockProviderScenario, MockProviderServer};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn make_config(
    kind: ProviderKind,
    base_url: Option<String>,
    default_model: &str,
) -> ProviderConfig {
    ProviderConfig {
        id: format!(
            "test-{}",
            kind.display_name().to_ascii_lowercase().replace(' ', "-")
        ),
        name: kind.display_name().to_string(),
        kind,
        enabled: true,
        base_url,
        default_model: default_model.to_string(),
        live_model: None,
        pricing_tier: if kind.is_local() {
            PricingTier::LocalFree
        } else {
            PricingTier::PotentiallyPaid
        },
        paid_consent_acknowledged: true,
        timeout_secs: 10,
        temperature: Some(0.2),
        max_output_tokens: Some(256),
        secret_key_id: "test_secret_key".to_string(),
    }
}

fn make_request(model: &str) -> TextGenerationRequest {
    TextGenerationRequest {
        model: model.to_string(),
        system_instruction: Some("You are concise.".to_string()),
        messages: vec![ChatMessage::text(ChatRole::User, "Say hello")],
        temperature: Some(0.2),
        max_output_tokens: Some(128),
    }
}

#[tokio::test]
async fn openai_compatible_families_stream_headers_usage_and_models() {
    for kind in [
        ProviderKind::OpenAi,
        ProviderKind::Groq,
        ProviderKind::DeepSeek,
        ProviderKind::OpenAiCompatible,
    ] {
        let server = MockProviderServer::start(MockProviderScenario::OpenAiNormal).await;
        let cfg = make_config(kind, Some(server.v1_base_url()), "gpt-4o");
        let provider = OpenAiCompatibleProvider::new_for_loopback_test(
            cfg,
            Some(SecretString::new("sk-test-openai-key".to_string())),
        )
        .expect("construct loopback OpenAiCompatibleProvider");

        let health = provider.health_check().await.expect("health check");
        assert_eq!(health.status, ProviderHealthStatus::Healthy);

        let models = provider.list_models().await.expect("list_models");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-4o");
        assert_eq!(models[1].id, "gpt-4o-mini");

        let (tx, mut rx) = mpsc::channel::<StreamingResponse>(16);
        let cancel = CancellationToken::new();
        let output = provider
            .stream_text(make_request("gpt-4o"), tx, cancel.clone())
            .await
            .expect("stream_text");

        let mut collected = String::new();
        while let Some(chunk) = rx.recv().await {
            collected.push_str(&chunk.delta);
        }

        assert_eq!(collected, "Hello world!");
        assert_eq!(output.full_text, "Hello world!");
        let usage = output.usage.expect("usage metadata");
        assert_eq!(usage.prompt_tokens, 15);
        assert_eq!(usage.response_tokens, 8);
        assert_eq!(usage.total_tokens, 23);

        // Non-streaming generate_text should also succeed cleanly.
        let sync_out = provider
            .generate_text(make_request("gpt-4o"), cancel)
            .await
            .expect("generate_text");
        assert_eq!(sync_out.full_text, "Hello world!");

        let rec = server.recorder.lock().await;
        assert_eq!(rec.request_count, 4);
        for req in &rec.requests {
            assert_eq!(
                req.header("authorization"),
                Some("Bearer sk-test-openai-key"),
                "missing Bearer auth header for {kind:?}"
            );
        }
        drop(rec);

        server.shutdown().await;
    }
}

#[tokio::test]
async fn openai_stream_handles_split_multibyte_utf8_chunks() {
    let server = MockProviderServer::start(MockProviderScenario::OpenAiSplitUtf8).await;
    let cfg = make_config(ProviderKind::OpenAi, Some(server.v1_base_url()), "gpt-4o");
    let provider = OpenAiCompatibleProvider::new_for_loopback_test(
        cfg,
        Some(SecretString::new("sk-utf8-test".to_string())),
    )
    .expect("construct provider");

    let (tx, mut rx) = mpsc::channel(16);
    let output = provider
        .stream_text(make_request("gpt-4o"), tx, CancellationToken::new())
        .await
        .expect("stream_text with split UTF-8");

    let mut streamed = String::new();
    while let Some(chunk) = rx.recv().await {
        streamed.push_str(&chunk.delta);
    }

    assert_eq!(streamed, "Привіт, світе! 🚀");
    assert_eq!(output.full_text, "Привіт, світе! 🚀");
    let usage = output.usage.expect("usage");
    assert_eq!(usage.total_tokens, 15);

    server.shutdown().await;
}

#[tokio::test]
async fn openrouter_classifies_free_vs_paid_models_and_sends_attribution_headers() {
    let server = MockProviderServer::start(MockProviderScenario::OpenRouterDiscovery).await;
    let cfg = make_config(
        ProviderKind::OpenRouter,
        Some(server.v1_base_url()),
        "meta-llama/llama-3.3-70b-instruct:free",
    );
    let provider = OpenAiCompatibleProvider::new_for_loopback_test(
        cfg,
        Some(SecretString::new("sk-or-test-key".to_string())),
    )
    .expect("construct OpenRouter provider");

    let models = provider.list_models().await.expect("list_models");
    assert_eq!(models.len(), 2);

    let free_model = models
        .iter()
        .find(|m| m.id == "meta-llama/llama-3.3-70b-instruct:free")
        .expect("free model present");
    assert_eq!(free_model.pricing_tier, PricingTier::VerifiedFreeTier);

    let paid_model = models
        .iter()
        .find(|m| m.id == "openai/gpt-4o")
        .expect("paid model present");
    assert_eq!(paid_model.pricing_tier, PricingTier::PotentiallyPaid);

    let (tx, mut rx) = mpsc::channel(16);
    let output = provider
        .stream_text(
            make_request("meta-llama/llama-3.3-70b-instruct:free"),
            tx,
            CancellationToken::new(),
        )
        .await
        .expect("OpenRouter stream_text");

    let mut streamed = String::new();
    while let Some(chunk) = rx.recv().await {
        streamed.push_str(&chunk.delta);
    }
    assert_eq!(streamed, "OpenRouter OK");
    assert_eq!(output.full_text, "OpenRouter OK");

    let rec = server.recorder.lock().await;
    assert_eq!(rec.request_count, 2);
    for req in &rec.requests {
        assert_eq!(
            req.header("http-referer"),
            Some("https://github.com/XC01Q/echo")
        );
        assert_eq!(req.header("x-title"), Some("Echo AI"));
        assert_eq!(req.header("authorization"), Some("Bearer sk-or-test-key"));
    }
    drop(rec);

    server.shutdown().await;
}

#[tokio::test]
async fn anthropic_messages_sse_headers_and_usage() {
    let server = MockProviderServer::start(MockProviderScenario::AnthropicNormal).await;
    let cfg = make_config(
        ProviderKind::Anthropic,
        Some(server.v1_base_url()),
        "claude-3-7-sonnet-20250219",
    );
    let provider = AnthropicProvider::new_for_loopback_test(
        cfg,
        SecretString::new("sk-ant-test-key".to_string()),
    )
    .expect("construct AnthropicProvider");

    let models = provider.list_models().await.expect("list_models");
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "claude-3-7-sonnet-20250219");

    let (tx, mut rx) = mpsc::channel(16);
    let output = provider
        .stream_text(
            make_request("claude-3-7-sonnet-20250219"),
            tx,
            CancellationToken::new(),
        )
        .await
        .expect("Anthropic stream_text");

    let mut streamed = String::new();
    while let Some(chunk) = rx.recv().await {
        streamed.push_str(&chunk.delta);
    }
    assert_eq!(streamed, "Hello from Claude!");
    assert_eq!(output.full_text, "Hello from Claude!");
    let usage = output.usage.expect("Anthropic usage");
    assert_eq!(usage.prompt_tokens, 25);
    assert_eq!(usage.response_tokens, 14);
    assert_eq!(usage.total_tokens, 39);

    let rec = server.recorder.lock().await;
    assert_eq!(rec.request_count, 2);
    for req in &rec.requests {
        assert_eq!(req.header("x-api-key"), Some("sk-ant-test-key"));
        assert_eq!(req.header("anthropic-version"), Some("2023-06-01"));
        assert!(req.header("authorization").is_none());
    }
    drop(rec);

    server.shutdown().await;
}

#[tokio::test]
async fn auth_failure_401_stops_without_retries() {
    let server = MockProviderServer::start(MockProviderScenario::AuthFailure401).await;

    let openai_cfg = make_config(ProviderKind::OpenAi, Some(server.v1_base_url()), "gpt-4o");
    let openai = OpenAiCompatibleProvider::new_for_loopback_test(
        openai_cfg,
        Some(SecretString::new("bad-key".to_string())),
    )
    .unwrap();
    let (tx1, _rx1) = mpsc::channel(8);
    let err1 = openai
        .stream_text(make_request("gpt-4o"), tx1, CancellationToken::new())
        .await
        .expect_err("expected 401 auth error");
    assert!(
        matches!(err1, EchoError::Authentication { .. }),
        "unexpected error: {err1:?}"
    );

    let ant_cfg = make_config(
        ProviderKind::Anthropic,
        Some(server.v1_base_url()),
        "claude-3-7-sonnet-20250219",
    );
    let anthropic =
        AnthropicProvider::new_for_loopback_test(ant_cfg, SecretString::new("bad-key".to_string()))
            .unwrap();
    let (tx2, _rx2) = mpsc::channel(8);
    let err2 = anthropic
        .stream_text(
            make_request("claude-3-7-sonnet-20250219"),
            tx2,
            CancellationToken::new(),
        )
        .await
        .expect_err("expected 401 auth error");
    assert!(
        matches!(err2, EchoError::Authentication { .. }),
        "unexpected error: {err2:?}"
    );

    // Exactly 1 request per provider call (no automatic retries).
    let rec = server.recorder.lock().await;
    assert_eq!(rec.request_count, 2);
    drop(rec);

    server.shutdown().await;
}

#[tokio::test]
async fn rate_limit_429_preserves_retry_after_and_does_not_retry() {
    let server = MockProviderServer::start(MockProviderScenario::RateLimit429 {
        retry_after_secs: 42,
    })
    .await;

    let openai_cfg = make_config(ProviderKind::OpenAi, Some(server.v1_base_url()), "gpt-4o");
    let openai = OpenAiCompatibleProvider::new_for_loopback_test(
        openai_cfg,
        Some(SecretString::new("sk-rate-limit".to_string())),
    )
    .unwrap();
    let (tx1, _rx1) = mpsc::channel(8);
    let err1 = openai
        .stream_text(make_request("gpt-4o"), tx1, CancellationToken::new())
        .await
        .expect_err("expected 429 rate limit");
    match err1 {
        EchoError::RateLimited { retry_after_ms, .. } => {
            assert_eq!(retry_after_ms, Some(42_000));
        }
        other => panic!("expected RateLimited, got {other:?}"),
    }

    let ant_cfg = make_config(
        ProviderKind::Anthropic,
        Some(server.v1_base_url()),
        "claude-3-7-sonnet-20250219",
    );
    let anthropic = AnthropicProvider::new_for_loopback_test(
        ant_cfg,
        SecretString::new("sk-ant-rate-limit".to_string()),
    )
    .unwrap();
    let (tx2, _rx2) = mpsc::channel(8);
    let err2 = anthropic
        .stream_text(
            make_request("claude-3-7-sonnet-20250219"),
            tx2,
            CancellationToken::new(),
        )
        .await
        .expect_err("expected 429 rate limit");
    match err2 {
        EchoError::RateLimited { retry_after_ms, .. } => {
            assert_eq!(retry_after_ms, Some(42_000));
        }
        other => panic!("expected RateLimited, got {other:?}"),
    }

    let rec = server.recorder.lock().await;
    assert_eq!(rec.request_count, 2);
    drop(rec);

    server.shutdown().await;
}

#[tokio::test]
async fn cancellation_token_aborts_slow_stream_promptly() {
    let server = MockProviderServer::start(MockProviderScenario::SlowStream).await;
    let cfg = make_config(ProviderKind::OpenAi, Some(server.v1_base_url()), "gpt-4o");
    let provider = OpenAiCompatibleProvider::new_for_loopback_test(
        cfg,
        Some(SecretString::new("sk-slow".to_string())),
    )
    .unwrap();

    let (tx, mut rx) = mpsc::channel(8);
    let cancel = CancellationToken::new();
    let cancel_trigger = cancel.clone();

    let start = tokio::time::Instant::now();
    let task = tokio::spawn(async move {
        provider
            .stream_text(make_request("gpt-4o"), tx, cancel)
            .await
    });

    // Wait for first chunk, then cancel immediately.
    let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for first chunk")
        .expect("expected first chunk");
    assert_eq!(first.delta, "First chunk...");

    cancel_trigger.cancel();
    let res = tokio::time::timeout(Duration::from_millis(500), task)
        .await
        .expect("stream_text did not cancel promptly")
        .expect("join task");

    assert!(res.is_err(), "expected cancellation error, got Ok({res:?})");
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "cancellation took too long: {:?}",
        start.elapsed()
    );

    server.shutdown().await;
}

#[tokio::test]
async fn redirect_302_is_blocked_and_never_forwards_api_key_to_target() {
    let target = MockProviderServer::start(MockProviderScenario::OpenAiNormal).await;
    let redirector = MockProviderServer::start(MockProviderScenario::Redirect302 {
        location: format!("{}/chat/completions", target.v1_base_url()),
    })
    .await;

    let openai_cfg = make_config(
        ProviderKind::OpenAi,
        Some(redirector.v1_base_url()),
        "gpt-4o",
    );
    let openai = OpenAiCompatibleProvider::new_for_loopback_test(
        openai_cfg,
        Some(SecretString::new("sk-secret-do-not-leak".to_string())),
    )
    .unwrap();

    let (tx, _rx) = mpsc::channel(8);
    let err = openai
        .stream_text(make_request("gpt-4o"), tx, CancellationToken::new())
        .await
        .expect_err("expected 302 redirect to be blocked");

    match err {
        EchoError::Network {
            message,
            recoverable,
        } => {
            assert!(!recoverable);
            assert!(
                message.to_ascii_lowercase().contains("redirect"),
                "expected redirect error message, got: {message}"
            );
        }
        other => panic!("expected non-recoverable Network error, got {other:?}"),
    }

    assert_eq!(redirector.recorder.lock().await.request_count, 1);
    assert_eq!(
        target.recorder.lock().await.request_count,
        0,
        "API key must never be forwarded to redirect target"
    );

    redirector.shutdown().await;
    target.shutdown().await;
}

#[test]
fn production_constructors_reject_non_loopback_http_urls() {
    let remote_http_openai = make_config(
        ProviderKind::OpenAi,
        Some("http://api.example.com/v1".to_string()),
        "gpt-4o",
    );
    assert!(matches!(
        OpenAiCompatibleProvider::new(
            remote_http_openai,
            Some(SecretString::new("sk-test".to_string())),
        ),
        Err(EchoError::Configuration { .. })
    ));

    // Cloud OpenAi kind also rejects loopback http:// in production constructor.
    let loopback_http_openai = make_config(
        ProviderKind::OpenAi,
        Some("http://127.0.0.1:8080/v1".to_string()),
        "gpt-4o",
    );
    assert!(matches!(
        OpenAiCompatibleProvider::new(
            loopback_http_openai,
            Some(SecretString::new("sk-test".to_string())),
        ),
        Err(EchoError::Configuration { .. })
    ));

    let remote_http_anthropic = make_config(
        ProviderKind::Anthropic,
        Some("http://api.example.com/v1".to_string()),
        "claude-3-7-sonnet-20250219",
    );
    assert!(matches!(
        AnthropicProvider::new(
            remote_http_anthropic,
            SecretString::new("sk-ant-test".to_string()),
        ),
        Err(EchoError::Configuration { .. })
    ));

    let loopback_http_anthropic = make_config(
        ProviderKind::Anthropic,
        Some("http://127.0.0.1:8080/v1".to_string()),
        "claude-3-7-sonnet-20250219",
    );
    assert!(matches!(
        AnthropicProvider::new(
            loopback_http_anthropic,
            SecretString::new("sk-ant-test".to_string()),
        ),
        Err(EchoError::Configuration { .. })
    ));

    // Local provider kinds (e.g. Ollama) legitimately allow loopback http:// in production.
    let local_ollama = make_config(
        ProviderKind::Ollama,
        Some("http://127.0.0.1:11434".to_string()),
        "llama3.2",
    );
    assert!(OpenAiCompatibleProvider::new(local_ollama, None).is_ok());
}
