use ai_providers::{build_strict_offline_provider_bundle, detect_local_llm_engines_at};
use echo_core::{
    AppMode, AppSettings, AudioFrame, ChatMessage, ChatRole, LiveEvent, PricingTier,
    ProcessingMode, ProviderConfig, ProviderHealthStatus, ProviderKind, SessionState,
    StreamingResponse, TextGenerationRequest, VadSettings,
};
use knowledge_base::{DocumentKind, KnowledgeBaseStore};
use local_stt::{VAD_SAMPLE_RATE, WhisperServerConfig, WhisperServerStt};
use session_manager::{HybridSessionConfig, HybridSessionManager};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn local_provider_cfg(kind: ProviderKind, base_url: String, model: &str) -> ProviderConfig {
    ProviderConfig {
        id: format!("offline-{kind:?}"),
        name: kind.display_name().to_string(),
        kind,
        enabled: true,
        base_url: Some(base_url),
        default_model: model.to_string(),
        live_model: None,
        pricing_tier: PricingTier::LocalFree,
        paid_consent_acknowledged: false,
        timeout_secs: 10,
        temperature: Some(0.2),
        max_output_tokens: Some(256),
        secret_key_id: format!("provider_offline_{kind:?}"),
    }
}

async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let mut expected_total: Option<usize> = None;

    loop {
        let n = match tokio::time::timeout(Duration::from_secs(2), socket.read(&mut tmp)).await {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => n,
            Ok(Err(_)) => break,
        };
        buf.extend_from_slice(&tmp[..n]);

        if expected_total.is_none()
            && let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let hdr_str = String::from_utf8_lossy(&buf[..hdr_end]);
            let content_len = hdr_str
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            expected_total = Some(hdr_end + 4 + content_len);
        }

        if let Some(total) = expected_total
            && buf.len() >= total
        {
            break;
        }
    }

    String::from_utf8_lossy(&buf).into_owned()
}

fn rms_peak_i16(samples: &[i16]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    for &s in samples {
        let f = f32::from(s) / 32768.0;
        let a = f.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += f64::from(f) * f64::from(f);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    (rms, peak)
}

fn make_tone_frame(ms: u32, freq_hz: f32, amplitude: f32, timestamp_ms: u64) -> AudioFrame {
    let len = ((ms as u64 * u64::from(VAD_SAMPLE_RATE)) / 1000) as usize;
    let pcm_i16: Vec<i16> = (0..len)
        .map(|i| {
            let t = i as f32 / VAD_SAMPLE_RATE as f32;
            let sample = (2.0 * std::f32::consts::PI * freq_hz * t).sin() * amplitude * 32767.0;
            sample.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
        })
        .collect();
    let (rms, peak) = rms_peak_i16(&pcm_i16);
    AudioFrame {
        pcm_i16,
        sample_rate: VAD_SAMPLE_RATE,
        channels: 1,
        rms,
        peak,
        timestamp_ms,
    }
}

fn make_silence_frame(ms: u32, timestamp_ms: u64) -> AudioFrame {
    let len = ((ms as u64 * u64::from(VAD_SAMPLE_RATE)) / 1000) as usize;
    AudioFrame {
        pcm_i16: vec![0; len],
        sample_rate: VAD_SAMPLE_RATE,
        channels: 1,
        rms: 0.0,
        peak: 0.0,
        timestamp_ms,
    }
}

#[tokio::test]
async fn ollama_tags_health_discovery_and_ndjson_chat_contract() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for _ in 0..4 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let req = read_http_request(&mut socket).await;
            let first_line = req.lines().next().unwrap_or("");
            if first_line.starts_with("GET /api/tags ") {
                let body = r#"{"models":[{"name":"qwen2.5:3b","size":2104932768,"details":{"parameter_size":"3B","quantization_level":"Q4_K_M"}}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket.write_all(resp.as_bytes()).await.unwrap();
            } else if first_line.starts_with("POST /v1/chat/completions ") {
                let body = r#"{"error":"not found"}"#;
                let resp = format!(
                    "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket.write_all(resp.as_bytes()).await.unwrap();
            } else if first_line.starts_with("POST /api/chat ") {
                let ndjson = concat!(
                    "{\"model\":\"qwen2.5:3b\",\"message\":{\"role\":\"assistant\",\"content\":\"Offline \"},\"done\":false}\n",
                    "{\"model\":\"qwen2.5:3b\",\"message\":{\"role\":\"assistant\",\"content\":\"NDJSON OK\"},\"done\":false}\n",
                    "{\"model\":\"qwen2.5:3b\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":11,\"eval_count\":4}\n"
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    ndjson.len(),
                    ndjson
                );
                socket.write_all(resp.as_bytes()).await.unwrap();
            }
            let _ = socket.shutdown().await;
        }
    });

    let cfg = local_provider_cfg(ProviderKind::Ollama, format!("http://{addr}"), "qwen2.5:3b");
    let bundle = build_strict_offline_provider_bundle(cfg, None).unwrap();

    let health = bundle.ai.health_check().await.unwrap();
    assert_eq!(health.status, ProviderHealthStatus::Healthy);
    assert!(health.message.contains("1 local model(s)"));

    let models = bundle
        .discovery
        .as_ref()
        .unwrap()
        .list_models()
        .await
        .unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "qwen2.5:3b");
    assert_eq!(models[0].pricing_tier, PricingTier::LocalFree);
    assert!(models[0].notes.contains("Q4_K_M"));

    let (tx, mut rx) = mpsc::channel::<StreamingResponse>(16);
    let out = bundle
        .text
        .stream_text(
            TextGenerationRequest {
                model: "qwen2.5:3b".into(),
                system_instruction: Some("Be concise".into()),
                messages: vec![ChatMessage::text(ChatRole::User, "Ping")],
                temperature: None,
                max_output_tokens: None,
            },
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    let mut deltas = String::new();
    while let Ok(chunk) = rx.try_recv() {
        deltas.push_str(&chunk.delta);
    }
    assert_eq!(deltas, "Offline NDJSON OK");
    assert_eq!(out.full_text, "Offline NDJSON OK");
    assert_eq!(out.usage.unwrap().total_tokens, 15);

    server.await.unwrap();
}

#[tokio::test]
async fn llamacpp_health_200_and_503_loading_plus_engine_detection() {
    // 1. Ollama mock
    let ollama_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ollama_addr = ollama_l.local_addr().unwrap();
    let ollama_srv = tokio::spawn(async move {
        if let Ok((mut s, _)) = ollama_l.accept().await {
            let _ = read_http_request(&mut s).await;
            let body = r#"{"models":[{"name":"llama3.2:3b"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });

    // 2. LM Studio mock
    let lms_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lms_addr = lms_l.local_addr().unwrap();
    let lms_srv = tokio::spawn(async move {
        if let Ok((mut s, _)) = lms_l.accept().await {
            let _ = read_http_request(&mut s).await;
            let body = r#"{"data":[{"id":"qwen2.5-3b-instruct"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });

    // 3. llama-server 503 Loading mock (checked via health_check + detect_local_llm_engines_at)
    let llama_503_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let llama_503_addr = llama_503_l.local_addr().unwrap();
    let llama_503_srv = tokio::spawn(async move {
        for _ in 0..2 {
            if let Ok((mut s, _)) = llama_503_l.accept().await {
                let _ = read_http_request(&mut s).await;
                let body = r#"{"error":{"code":503,"message":"Loading model"}}"#;
                let resp = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
            }
        }
    });

    // Check Provider health_check for 503 Loading
    let llama_cfg = local_provider_cfg(
        ProviderKind::LlamaCppServer,
        format!("http://{llama_503_addr}/v1"),
        "default",
    );
    let llama_bundle = build_strict_offline_provider_bundle(llama_cfg, None).unwrap();
    let h503 = llama_bundle.ai.health_check().await.unwrap();
    assert_eq!(h503.status, ProviderHealthStatus::Degraded);
    assert!(h503.message.to_ascii_lowercase().contains("loading"));

    // Check detect_local_llm_engines_at
    let statuses = detect_local_llm_engines_at(
        &format!("http://{ollama_addr}"),
        &format!("http://{lms_addr}/v1"),
        &[&format!("http://{llama_503_addr}")],
    )
    .await
    .unwrap();
    assert_eq!(statuses.len(), 3);
    assert!(statuses[0].reachable && !statuses[0].loading);
    assert_eq!(statuses[0].models, vec!["llama3.2:3b".to_string()]);
    assert!(statuses[1].reachable && !statuses[1].loading);
    assert_eq!(statuses[1].models, vec!["qwen2.5-3b-instruct".to_string()]);
    assert!(statuses[2].reachable && statuses[2].loading);

    let _ = tokio::join!(ollama_srv, lms_srv, llama_503_srv);

    // Check llama-server 200 OK
    let llama_200_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let llama_200_addr = llama_200_l.local_addr().unwrap();
    let llama_200_srv = tokio::spawn(async move {
        if let Ok((mut s, _)) = llama_200_l.accept().await {
            let _ = read_http_request(&mut s).await;
            let body = r#"{"status":"ok"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });
    let llama_ok_cfg = local_provider_cfg(
        ProviderKind::LlamaCppServer,
        format!("http://{llama_200_addr}/v1"),
        "default",
    );
    let llama_ok = build_strict_offline_provider_bundle(llama_ok_cfg, None).unwrap();
    let h200 = llama_ok.ai.health_check().await.unwrap();
    assert_eq!(h200.status, ProviderHealthStatus::Healthy);
    llama_200_srv.await.unwrap();
}

#[test]
fn strict_offline_rejects_cloud_kinds_and_remote_urls() {
    let gemini = ProviderConfig::default_gemini("gemini-live", "gemini-flash");
    assert!(build_strict_offline_provider_bundle(gemini, None).is_err());

    let openai = local_provider_cfg(
        ProviderKind::OpenAi,
        "https://api.openai.com/v1".into(),
        "gpt-4o-mini",
    );
    assert!(build_strict_offline_provider_bundle(openai, None).is_err());

    let compat_loopback = local_provider_cfg(
        ProviderKind::OpenAiCompatible,
        "http://127.0.0.1:8080/v1".into(),
        "local",
    );
    assert!(build_strict_offline_provider_bundle(compat_loopback, None).is_err());

    let remote_ollama = local_provider_cfg(
        ProviderKind::Ollama,
        "https://ollama.example.com".into(),
        "qwen2.5:3b",
    );
    assert!(build_strict_offline_provider_bundle(remote_ollama, None).is_err());
}

#[tokio::test]
async fn end_to_end_offline_audio_vad_whisper_kb_and_local_llm_pipeline() {
    // Mock loopback whisper-server
    let stt_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stt_addr = stt_listener.local_addr().unwrap();
    let stt_server = tokio::spawn(async move {
        if let Ok((mut s, _)) = stt_listener.accept().await {
            let _ = read_http_request(&mut s).await;
            let body = r#"{"text":"What is the safe UMA memory limit for Radeon 780M?"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });

    // Mock loopback llama-server SSE endpoint capturing request payload
    let captured_body = Arc::new(Mutex::new(String::new()));
    let captured_clone = Arc::clone(&captured_body);
    let llm_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let llm_addr = llm_listener.local_addr().unwrap();
    let llm_server = tokio::spawn(async move {
        if let Ok((mut s, _)) = llm_listener.accept().await {
            let req = read_http_request(&mut s).await;
            if let Some((_, body)) = req.split_once("\r\n\r\n") {
                *captured_clone.lock().unwrap() = body.to_string();
            }
            let sse = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Keep Whisper + LLM + KV \"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"within 60% RAM.\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":20,\"completion_tokens\":9,\"total_tokens\":29}}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sse.len(),
                sse
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });

    // Offline KB summary with zero remote URIs
    let kb = KnowledgeBaseStore::open_in_memory().unwrap();
    let ws = kb
        .create_workspace("Hardware Spec", Some("Local AI".into()), None)
        .unwrap();
    kb.insert_document(
        &ws.id,
        "uma_budget.md",
        DocumentKind::Markdown,
        None,
        None,
        64,
        Some("Radeon 780M UMA budget rule: <= 60% RAM and >= 4 GB OS headroom.".into()),
    )
    .unwrap();
    let offline_summary = kb
        .build_offline_workspace_summary(&ws.id, Some("Radeon 780M UMA"), 2000)
        .unwrap();

    let stt = Arc::new(
        WhisperServerStt::new(WhisperServerConfig {
            server_url: format!("http://{stt_addr}"),
            language: "en".into(),
            timeout_secs: 10,
        })
        .unwrap(),
    );
    let llm_cfg = local_provider_cfg(
        ProviderKind::LlamaCppServer,
        format!("http://{llm_addr}/v1"),
        "qwen2.5-3b-instruct-q4_k_m",
    );
    let bundle = build_strict_offline_provider_bundle(llm_cfg, None).unwrap();

    let mut settings = AppSettings {
        processing_mode: ProcessingMode::Offline,
        app_mode: AppMode::AutoAnswer,
        vad: VadSettings {
            sensitivity: 0.6,
            speech_threshold: 0.015,
            silence_duration_ms: 200,
            pre_roll_ms: 80,
            post_roll_ms: 80,
            max_utterance_ms: 10_000,
        },
        ..AppSettings::default()
    };
    settings.local_stt.question_debounce_ms = 50;

    let cfg = HybridSessionConfig::new(settings, stt, bundle.text, "qwen2.5-3b-instruct-q4_k_m")
        .with_workspace_summary(Some(offline_summary));

    let (audio_tx, audio_rx) = mpsc::channel(64);
    let (event_tx, mut event_rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();

    let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);

    // Push voiced speech burst + trailing silence to trigger VAD + STT + local LLM
    let mut ts = 1_000_u64;
    for _ in 0..10 {
        audio_tx
            .send(make_tone_frame(40, 440.0, 0.25, ts))
            .await
            .unwrap();
        ts += 40;
    }
    for _ in 0..10 {
        audio_tx.send(make_silence_frame(40, ts)).await.unwrap();
        ts += 40;
    }

    let mut transcript = None;
    let mut answer = None;
    let mut last_usage = None;
    let mut saw_listening = false;

    while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(4), event_rx.recv()).await {
        match ev {
            LiveEvent::StateChanged {
                state: SessionState::Listening,
                ..
            } => saw_listening = true,
            LiveEvent::InputTranscript {
                text,
                is_final: true,
                ..
            } => transcript = Some(text),
            LiveEvent::OutputTurnComplete { full_text, .. } => {
                answer = Some(full_text);
                if last_usage.is_some() {
                    break;
                }
            }
            LiveEvent::UsageUpdate { snapshot } => {
                last_usage = Some(snapshot);
                if answer.is_some() {
                    break;
                }
            }
            _ => {}
        }
    }

    handle.stop().await;
    let _ = tokio::join!(stt_server, llm_server);

    assert!(saw_listening);
    assert_eq!(
        transcript.as_deref(),
        Some("What is the safe UMA memory limit for Radeon 780M?")
    );
    assert_eq!(
        answer.as_deref(),
        Some("Keep Whisper + LLM + KV within 60% RAM.")
    );
    let usage = last_usage.expect("expected usage snapshot");
    assert_eq!(
        usage.audio_seconds_sent, 0,
        "Offline mode must NEVER send raw audio to cloud"
    );
    let body_sent = captured_body.lock().unwrap().clone();
    assert!(body_sent.contains("Radeon 780M UMA budget rule"));
}

#[tokio::test]
async fn lm_studio_v1_models_and_sse_streaming_contract() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut s, _) = listener.accept().await.unwrap();
            let req = read_http_request(&mut s).await;
            let first = req.lines().next().unwrap_or("");
            if first.starts_with("GET /v1/models ") {
                let body = r#"{"data":[{"id":"qwen2.5-3b-instruct","owned_by":"lmstudio"}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            } else if first.starts_with("POST /v1/chat/completions ") {
                let sse = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"LM Studio \"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"SSE OK\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":6,\"completion_tokens\":4,\"total_tokens\":10}}\n\n",
                    "data: [DONE]\n\n"
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    sse.len(),
                    sse
                );
                s.write_all(resp.as_bytes()).await.unwrap();
            }
            let _ = s.shutdown().await;
        }
    });

    let cfg = local_provider_cfg(
        ProviderKind::LmStudio,
        format!("http://{addr}/v1"),
        "qwen2.5-3b-instruct",
    );
    let bundle = build_strict_offline_provider_bundle(cfg, None).unwrap();
    let models = bundle
        .discovery
        .as_ref()
        .unwrap()
        .list_models()
        .await
        .unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].pricing_tier, PricingTier::LocalFree);

    let (tx, mut rx) = mpsc::channel(8);
    let out = bundle
        .text
        .stream_text(
            TextGenerationRequest {
                model: "qwen2.5-3b-instruct".into(),
                system_instruction: None,
                messages: vec![ChatMessage::text(ChatRole::User, "Hello")],
                temperature: None,
                max_output_tokens: None,
            },
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let mut streamed = String::new();
    while let Ok(chunk) = rx.try_recv() {
        streamed.push_str(&chunk.delta);
    }
    assert_eq!(streamed, "LM Studio SSE OK");
    assert_eq!(out.full_text, "LM Studio SSE OK");
    assert_eq!(out.usage.unwrap().total_tokens, 10);
    server.await.unwrap();
}
