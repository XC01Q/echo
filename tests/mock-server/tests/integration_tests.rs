use echo_core::{
    AppSettings, AudioFrame, ErrorCategory, GEMINI_INPUT_CHANNELS, GEMINI_INPUT_SAMPLE_RATE,
    LiveEvent, SessionState,
};
use gemini_client::{
    GeminiRestClient,
    rest_client::{ContentPart, GenerateContentRequest, RestContent},
};
use mock_server::{MockRestServer, MockWsScenario, MockWsServer};
use session_manager::{LiveSessionManager, SessionConfig};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn dummy_audio_frame(ts: u64) -> AudioFrame {
    AudioFrame {
        pcm_i16: vec![120i16; 640],
        sample_rate: GEMINI_INPUT_SAMPLE_RATE,
        channels: GEMINI_INPUT_CHANNELS,
        rms: 0.02,
        peak: 0.05,
        timestamp_ms: ts,
    }
}

#[tokio::test]
async fn normal_streaming_receives_transcriptions_usage_and_turn_complete() {
    let server = MockWsServer::start(MockWsScenario::NormalStreaming).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (audio_tx, audio_rx) = mpsc::channel(32);
    let (event_tx, mut event_rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();

    let start_ts = tokio::time::Instant::now();
    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel.clone());
    let _ = audio_tx.send(dummy_audio_frame(1)).await;

    let mut connect_setup_ms: Option<f64> = None;
    let mut first_delta_ms: Option<f64> = None;
    let mut got_input = false;
    let mut got_output_complete = false;
    let mut got_usage = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if got_input && got_output_complete && got_usage {
            break;
        }
        if let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            match ev {
                LiveEvent::StateChanged {
                    state: SessionState::Ready,
                    ..
                } if connect_setup_ms.is_none() => {
                    connect_setup_ms = Some(start_ts.elapsed().as_secs_f64() * 1000.0);
                }
                LiveEvent::OutputTranscriptDelta { .. } if first_delta_ms.is_none() => {
                    first_delta_ms = Some(start_ts.elapsed().as_secs_f64() * 1000.0);
                }
                LiveEvent::InputTranscript { text, .. } => {
                    assert_eq!(text, "What is Rust ownership?");
                    got_input = true;
                }
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    assert_eq!(full_text, "Rust ownership ensures memory safety.");
                    got_output_complete = true;
                }
                LiveEvent::UsageUpdate { snapshot } => {
                    assert_eq!(snapshot.total_tokens, 52);
                    got_usage = true;
                }
                _ => {}
            }
        }
    }

    println!(
        "[mock-ws-timing] connect_setup_ms={:.2} first_delta_ms={:.2}",
        connect_setup_ms.unwrap_or(-1.0),
        first_delta_ms.unwrap_or(-1.0)
    );

    assert!(got_input, "expected InputTranscript");
    assert!(got_output_complete, "expected OutputTurnComplete");
    assert!(got_usage, "expected UsageUpdate");

    let rec = server.recorder.lock().await;
    assert_eq!(
        rec.api_keys_seen.first().map(String::as_str),
        Some("AIzaTestKey1234567890")
    );
    drop(rec);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn go_away_triggers_preemptive_reconnect_with_resumption_handle() {
    let server = MockWsServer::start(MockWsScenario::GoAwayResumption).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (_audio_tx, audio_rx) = mpsc::channel(32);
    let (event_tx, mut event_rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel.clone());

    let mut saw_reconnecting = false;
    let mut saw_second_listening = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if saw_reconnecting && saw_second_listening {
            break;
        }
        if let Ok(Some(LiveEvent::StateChanged { state, .. })) =
            tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            if state == SessionState::Reconnecting {
                saw_reconnecting = true;
            } else if state == SessionState::Listening && saw_reconnecting {
                saw_second_listening = true;
            }
        }
    }

    assert!(saw_reconnecting, "expected Reconnecting on goAway");
    assert!(saw_second_listening, "expected Listening after resumption");

    let rec = server.recorder.lock().await;
    assert_eq!(rec.connection_attempts, 2);
    assert_eq!(
        rec.resumption_handles_seen,
        vec![None, Some("resume-handle-42".to_string())]
    );
    drop(rec);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn quota_exhausted_429_stops_cleanly_without_retry() {
    let server = MockWsServer::start(MockWsScenario::QuotaExhausted429).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();
    cfg.initial_backoff_ms = 50;

    let (_audio_tx, audio_rx) = mpsc::channel(8);
    let (event_tx, mut event_rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel);

    let mut saw_quota_state = false;
    let mut saw_quota_error = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if saw_quota_state && saw_quota_error {
            break;
        }
        if let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            match ev {
                LiveEvent::StateChanged {
                    state: SessionState::QuotaExceeded,
                    ..
                } => {
                    saw_quota_state = true;
                }
                LiveEvent::Error { error } => {
                    if matches!(
                        error.category,
                        ErrorCategory::QuotaExhausted | ErrorCategory::RateLimited
                    ) {
                        saw_quota_error = true;
                    }
                }
                _ => {}
            }
        }
    }

    assert!(saw_quota_state, "expected QuotaExceeded state");
    assert!(saw_quota_error, "expected QuotaExhausted/RateLimited error");

    let rec = server.recorder.lock().await;
    assert_eq!(rec.connection_attempts, 1, "must NOT retry on 429");
    drop(rec);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn auth_failure_401_stops_cleanly_without_retry() {
    let server = MockWsServer::start(MockWsScenario::AuthFailure401).await;
    let mut cfg = SessionConfig::new("AIzaBadKey", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (_audio_tx, audio_rx) = mpsc::channel(8);
    let (event_tx, mut event_rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel);

    let mut saw_auth_error = false;
    let mut saw_error_state = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if saw_auth_error && saw_error_state {
            break;
        }
        if let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            match ev {
                LiveEvent::StateChanged {
                    state: SessionState::Error,
                    ..
                } => {
                    saw_error_state = true;
                }
                LiveEvent::Error { error } if error.category == ErrorCategory::Authentication => {
                    saw_auth_error = true;
                    assert!(!error.message.contains("AIzaBadKey"));
                }
                _ => {}
            }
        }
    }

    assert!(saw_auth_error);
    assert!(saw_error_state);
    assert_eq!(server.recorder.lock().await.connection_attempts, 1);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn abrupt_disconnect_triggers_backoff_reconnect_and_recovers() {
    let server = MockWsServer::start(MockWsScenario::AbruptDisconnectThenRecover).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();
    cfg.initial_backoff_ms = 50;
    cfg.max_backoff_ms = 100;

    let (_audio_tx, audio_rx) = mpsc::channel(8);
    let (event_tx, mut event_rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel);

    let mut reconnecting_seen = false;
    let mut recovered = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if reconnecting_seen && recovered {
            break;
        }
        if let Ok(Some(LiveEvent::StateChanged { state, .. })) =
            tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            if state == SessionState::Reconnecting {
                reconnecting_seen = true;
            } else if state == SessionState::Listening && reconnecting_seen {
                recovered = true;
            }
        }
    }

    assert!(reconnecting_seen);
    assert!(recovered);
    assert_eq!(server.recorder.lock().await.connection_attempts, 2);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn pause_stops_forwarding_audio_and_resume_restores_it() {
    let server = MockWsServer::start(MockWsScenario::SinkOnly).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (audio_tx, audio_rx) = mpsc::channel(32);
    let (event_tx, mut event_rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel);

    // Wait for Listening state
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(LiveEvent::StateChanged {
            state: SessionState::Listening,
            ..
        })) = tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            break;
        }
    }

    assert!(handle.pause().await);
    // Wait for Paused state
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(LiveEvent::StateChanged {
            state: SessionState::Paused,
            ..
        })) = tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            break;
        }
    }

    // Send 10 audio frames while paused
    for i in 0..10 {
        let _ = audio_tx.send(dummy_audio_frame(i)).await;
    }
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(server.recorder.lock().await.audio_frames_received, 0);

    // Resume and send 5 frames
    assert!(handle.resume().await);
    tokio::time::sleep(Duration::from_millis(50)).await;
    for i in 10..15 {
        let _ = audio_tx.send(dummy_audio_frame(i)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(server.recorder.lock().await.audio_frames_received >= 5);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn rest_client_verify_stream_upload_and_delete_work_against_mock() {
    let rest = MockRestServer::start().await;
    let client = GeminiRestClient::with_base_url(
        "AIzaTestRestKey123",
        rest.base_url(),
        rest.upload_base_url(),
    )
    .unwrap();

    let models = client.verify_api_key().await.unwrap();
    assert_eq!(models.len(), 2);

    let (tx, mut rx) = mpsc::channel(16);
    let req = GenerateContentRequest {
        contents: vec![RestContent {
            role: Some("user".to_string()),
            parts: vec![ContentPart::text("Say hi")],
        }],
        system_instruction: None,
    };
    let full = client
        .stream_generate_content("gemini-3.8-flash", &req, tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(full, "Hello world!");
    assert_eq!(rx.recv().await.as_deref(), Some("Hello "));
    assert_eq!(rx.recv().await.as_deref(), Some("world!"));

    let uploaded = client
        .upload_file("notes.txt", "text/plain", b"hello".to_vec())
        .await
        .unwrap();
    assert_eq!(uploaded.name, "files/mock-123");

    client.delete_file(&uploaded.name).await.unwrap();
    rest.shutdown().await;
}

#[tokio::test]
async fn sse_preserves_multibyte_utf8_split_across_tcp_chunks() {
    let rest = MockRestServer::start().await;
    let client = GeminiRestClient::with_base_url(
        "AIzaTestRestKey123",
        rest.base_url(),
        rest.upload_base_url(),
    )
    .unwrap();

    let (tx, _rx) = mpsc::channel(16);
    let req = GenerateContentRequest {
        contents: vec![RestContent {
            role: Some("user".to_string()),
            parts: vec![ContentPart::text("Привіт")],
        }],
        system_instruction: None,
    };
    let full = client
        .stream_generate_content("split-utf8", &req, tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(full, "Привіт, світе!");
    rest.shutdown().await;
}

#[tokio::test]
async fn close_4029_without_keywords_transitions_to_quota_exceeded() {
    let server = MockWsServer::start(MockWsScenario::Close4029NoKeywords).await;
    let mut cfg = SessionConfig::new("AIzaTestKey1234567890", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (_audio_tx, audio_rx) = mpsc::channel(8);
    let (event_tx, mut event_rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel);

    let mut saw_quota = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(LiveEvent::StateChanged {
            state: SessionState::QuotaExceeded,
            ..
        })) = tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await
        {
            saw_quota = true;
            break;
        }
    }

    assert!(saw_quota, "expected QuotaExceeded on WS close 4029");
    assert_eq!(server.recorder.lock().await.connection_attempts, 1);

    handle.stop().await;
    server.shutdown().await;
}

#[tokio::test]
async fn stress_test_rapid_audio_frames_and_clean_shutdown() {
    let server = MockWsServer::start(MockWsScenario::SinkOnly).await;
    let mut cfg = SessionConfig::new("AIzaStressKey123", AppSettings::default());
    cfg.ws_url = server.ws_url();

    let (audio_tx, audio_rx) = mpsc::channel(256);
    let (event_tx, mut event_rx) = mpsc::channel(256);
    let cancel = CancellationToken::new();

    let handle = LiveSessionManager::start(cfg, audio_rx, event_tx, cancel.clone());

    // Drain events in background so channel never fills
    let drain_task = tokio::spawn(async move { while event_rx.recv().await.is_some() {} });

    // Rapidly push 300 audio frames
    for i in 0..300 {
        let _ = audio_tx.send(dummy_audio_frame(i)).await;
    }

    tokio::time::sleep(Duration::from_millis(250)).await;
    let received = server.recorder.lock().await.audio_frames_received;
    assert!(received > 0, "expected mock server to receive audio frames");

    // Clean shutdown with timeout to guarantee zero hung tasks
    tokio::time::timeout(Duration::from_secs(3), handle.stop())
        .await
        .expect("LiveSessionManager::stop must complete cleanly without hanging");
    let _ = tokio::time::timeout(Duration::from_secs(2), drain_task).await;
    server.shutdown().await;
}
