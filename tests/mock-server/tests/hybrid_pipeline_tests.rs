use ai_providers::{OpenAiCompatibleProvider, SecretString};
use echo_core::{
    AppMode, AppSettings, AudioFrame, LiveEvent, PricingTier, ProviderConfig, ProviderKind,
    SessionState, TextGenerationProvider, VadSettings,
};
use local_stt::{VAD_SAMPLE_RATE, WhisperServerConfig, WhisperServerStt};
use mock_server::providers_mock::{MockProviderScenario, MockProviderServer};
use serde_json::Value;
use session_manager::{HybridSessionConfig, HybridSessionManager};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn make_openai_loopback_config(v1_base_url: String, model: &str) -> ProviderConfig {
    ProviderConfig {
        id: "test-openai-loopback".to_string(),
        name: "Mock OpenAI".to_string(),
        kind: ProviderKind::OpenAi,
        enabled: true,
        base_url: Some(v1_base_url),
        default_model: model.to_string(),
        live_model: None,
        pricing_tier: PricingTier::PotentiallyPaid,
        paid_consent_acknowledged: true,
        timeout_secs: 10,
        temperature: Some(0.2),
        max_output_tokens: Some(256),
        secret_key_id: "test_openai_key".to_string(),
    }
}

fn make_loopback_llm(v1_base_url: String, model: &str) -> Arc<dyn TextGenerationProvider> {
    let cfg = make_openai_loopback_config(v1_base_url, model);
    Arc::new(
        OpenAiCompatibleProvider::new_for_loopback_test(
            cfg,
            Some(SecretString::new("sk-test-hybrid-key".to_string())),
        )
        .expect("construct loopback OpenAiCompatibleProvider"),
    )
}

fn make_whisper_stt(root_url: String, language: &str) -> Arc<WhisperServerStt> {
    Arc::new(
        WhisperServerStt::new(WhisperServerConfig {
            server_url: root_url,
            language: language.to_string(),
            timeout_secs: 10,
        })
        .expect("construct loopback WhisperServerStt"),
    )
}

fn hybrid_settings(mode: AppMode) -> AppSettings {
    let mut settings = AppSettings {
        app_mode: mode,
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
    settings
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
        pcm_i16: vec![0i16; len],
        sample_rate: VAD_SAMPLE_RATE,
        channels: 1,
        rms: 0.0,
        peak: 0.0,
        timestamp_ms,
    }
}

fn rms_peak_i16(samples: &[i16]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f32;
    for &s in samples {
        let norm = (f32::from(s) / 32768.0).abs();
        peak = peak.max(norm);
        sum_sq += f64::from(norm) * f64::from(norm);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    (rms, peak)
}

async fn push_speech_burst(audio_tx: &mpsc::Sender<AudioFrame>, start_ms: u64) -> u64 {
    let mut ts = start_ms;
    for _ in 0..10 {
        audio_tx
            .send(make_tone_frame(40, 440.0, 0.30, ts))
            .await
            .expect("send speech frame");
        ts += 40;
    }
    for _ in 0..10 {
        audio_tx
            .send(make_silence_frame(40, ts))
            .await
            .expect("send silence frame");
        ts += 40;
    }
    ts
}

fn assert_cloud_llm_received_only_text_json(
    requests: &[mock_server::providers_mock::RecordedHttpRequest],
) {
    assert!(
        !requests.is_empty(),
        "expected at least one request to Cloud LLM mock"
    );
    for req in requests {
        assert_eq!(req.method, "POST");
        assert!(
            req.path.ends_with("/chat/completions"),
            "unexpected Cloud LLM path: {}",
            req.path
        );
        assert!(
            !req.is_multipart(),
            "Cloud LLM must never receive multipart uploads"
        );
        assert!(
            !req.contains_wav_header(),
            "Cloud LLM must never receive RIFF/WAVE audio bytes"
        );
        let lower_body = req.body.to_ascii_lowercase();
        assert!(
            !lower_body.contains("audio/wav")
                && !lower_body.contains("audio/pcm")
                && !lower_body.contains("inline_data"),
            "Cloud LLM body must not contain audio MIME types or inline_data: {}",
            req.body
        );
        let parsed: Value =
            serde_json::from_str(&req.body).expect("Cloud LLM request body must be valid JSON");
        assert!(
            parsed.get("messages").and_then(Value::as_array).is_some(),
            "Cloud LLM JSON must contain messages array"
        );
    }
}

#[tokio::test]
async fn end_to_end_hybrid_auto_answer_en_uk_ru_and_strict_audio_isolation() {
    let cases = [
        ("en", "What is the capital of France?"),
        ("uk", "Яка столиця Франції?"),
        ("ru", "Какая столица Франции?"),
    ];

    for (lang, transcript) in cases {
        let whisper_server = MockProviderServer::start(MockProviderScenario::WhisperInference {
            transcript: transcript.to_string(),
        })
        .await;
        let llm_server = MockProviderServer::start(MockProviderScenario::OpenAiNormal).await;

        let stt = make_whisper_stt(whisper_server.root_url(), lang);
        let llm = make_loopback_llm(llm_server.v1_base_url(), "gpt-4o-mini");

        let cfg = HybridSessionConfig::new(
            hybrid_settings(AppMode::AutoAnswer),
            stt,
            llm,
            "gpt-4o-mini",
        );

        let (audio_tx, audio_rx) = mpsc::channel(64);
        let (event_tx, mut event_rx) = mpsc::channel(128);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        let _ = push_speech_burst(&audio_tx, 1_000).await;

        let mut saw_input_transcript = false;
        let mut saw_question_detected = false;
        let mut collected_deltas = String::new();
        let mut saw_turn_complete = None;
        let mut saw_usage = None;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(250), event_rx.recv()).await {
                Ok(Some(ev)) => match ev {
                    LiveEvent::InputTranscript { text, is_final, .. } => {
                        assert!(is_final);
                        assert_eq!(text, transcript);
                        saw_input_transcript = true;
                    }
                    LiveEvent::QuestionDetected { question, .. } => {
                        assert_eq!(question, transcript);
                        saw_question_detected = true;
                    }
                    LiveEvent::OutputTranscriptDelta { delta, .. } => {
                        collected_deltas.push_str(&delta);
                    }
                    LiveEvent::OutputTurnComplete { full_text, .. } => {
                        saw_turn_complete = Some(full_text);
                    }
                    LiveEvent::UsageUpdate { snapshot } => {
                        saw_usage = Some(snapshot);
                    }
                    LiveEvent::StateChanged {
                        state: SessionState::Listening,
                        ..
                    } if saw_turn_complete.is_some() => break,
                    _ => {}
                },
                Ok(None) => break,
                Err(_) => {
                    if saw_turn_complete.is_some() && saw_usage.is_some() {
                        break;
                    }
                }
            }
        }

        handle.stop().await;

        assert!(saw_input_transcript, "missing InputTranscript for {lang}");
        assert!(saw_question_detected, "missing QuestionDetected for {lang}");
        assert_eq!(collected_deltas, "Hello world!");
        assert_eq!(saw_turn_complete.as_deref(), Some("Hello world!"));
        let usage = saw_usage.expect("missing UsageUpdate");
        assert_eq!(usage.audio_seconds_sent, 0);
        assert_eq!(usage.image_frames_sent, 0);
        assert_eq!(usage.requests_count, 1);

        // Verify Whisper mock received the multipart WAV upload.
        let whisper_rec = whisper_server.recorder.lock().await;
        assert_eq!(whisper_rec.request_count, 1);
        let w_req = &whisper_rec.requests[0];
        assert_eq!(w_req.method, "POST");
        assert_eq!(w_req.path, "/inference");
        assert!(w_req.is_multipart());
        assert_eq!(w_req.multipart_filenames(), vec!["audio.wav".to_string()]);
        assert!(
            w_req
                .multipart_part_content_types()
                .iter()
                .any(|ct| ct.eq_ignore_ascii_case("audio/wav")),
            "expected audio/wav part content-type, got {:?}",
            w_req.multipart_part_content_types()
        );
        assert!(w_req.contains_wav_header());
        drop(whisper_rec);

        // Verify Cloud LLM mock received ONLY text JSON and zero audio bytes.
        let llm_rec = llm_server.recorder.lock().await;
        assert_eq!(llm_rec.request_count, 1);
        assert_cloud_llm_received_only_text_json(&llm_rec.requests);
        assert!(
            llm_rec.requests[0].body.contains(transcript),
            "expected transcript in Cloud LLM JSON body"
        );
        drop(llm_rec);

        whisper_server.shutdown().await;
        llm_server.shutdown().await;
    }
}

#[tokio::test]
async fn live_transcription_mode_transcribes_locally_with_zero_llm_requests() {
    let transcript = "Local transcription only, do not send to LLM.";
    let whisper_server = MockProviderServer::start(MockProviderScenario::WhisperInference {
        transcript: transcript.to_string(),
    })
    .await;
    let llm_server = MockProviderServer::start(MockProviderScenario::OpenAiNormal).await;

    let stt = make_whisper_stt(whisper_server.root_url(), "en");
    let llm = make_loopback_llm(llm_server.v1_base_url(), "gpt-4o-mini");

    let cfg = HybridSessionConfig::new(
        hybrid_settings(AppMode::LiveTranscription),
        stt,
        llm,
        "gpt-4o-mini",
    );

    let (audio_tx, audio_rx) = mpsc::channel(64);
    let (event_tx, mut event_rx) = mpsc::channel(128);
    let cancel = CancellationToken::new();

    let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
    let _ = push_speech_burst(&audio_tx, 1_000).await;

    let mut saw_transcript = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await {
            Ok(Some(LiveEvent::InputTranscript { text, .. })) => {
                assert_eq!(text, transcript);
                saw_transcript = true;
                break;
            }
            Ok(Some(LiveEvent::OutputTranscriptDelta { .. })) => {
                panic!("LiveTranscription must never emit OutputTranscriptDelta");
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {}
        }
    }

    // Allow a brief grace window to ensure no delayed LLM call is dispatched.
    tokio::time::sleep(Duration::from_millis(150)).await;
    handle.stop().await;

    assert!(saw_transcript, "expected InputTranscript");
    let whisper_rec = whisper_server.recorder.lock().await;
    assert_eq!(whisper_rec.request_count, 1);
    drop(whisper_rec);

    let llm_rec = llm_server.recorder.lock().await;
    assert_eq!(
        llm_rec.request_count, 0,
        "LiveTranscription must make 0 requests to Cloud LLM"
    );
    drop(llm_rec);

    whisper_server.shutdown().await;
    llm_server.shutdown().await;
}

#[tokio::test]
async fn manual_answer_mode_buffers_transcript_until_answer_now() {
    let transcript = "Explain Rust ownership and borrowing.";
    let whisper_server = MockProviderServer::start(MockProviderScenario::WhisperInference {
        transcript: transcript.to_string(),
    })
    .await;
    let llm_server = MockProviderServer::start(MockProviderScenario::OpenAiNormal).await;

    let stt = make_whisper_stt(whisper_server.root_url(), "en");
    let llm = make_loopback_llm(llm_server.v1_base_url(), "gpt-4o-mini");

    let cfg = HybridSessionConfig::new(
        hybrid_settings(AppMode::ManualAnswer),
        stt,
        llm,
        "gpt-4o-mini",
    );

    let (audio_tx, audio_rx) = mpsc::channel(64);
    let (event_tx, mut event_rx) = mpsc::channel(128);
    let cancel = CancellationToken::new();

    let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
    let _ = push_speech_burst(&audio_tx, 1_000).await;

    let mut saw_transcript = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await {
            Ok(Some(LiveEvent::InputTranscript { text, .. })) => {
                assert_eq!(text, transcript);
                saw_transcript = true;
                break;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {}
        }
    }
    assert!(saw_transcript, "expected InputTranscript before AnswerNow");

    // Confirm 0 LLM requests were made while buffering in ManualAnswer mode.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        llm_server.recorder.lock().await.request_count,
        0,
        "ManualAnswer must not invoke Cloud LLM before AnswerNow"
    );

    assert!(handle.answer_now(None).await);

    let mut saw_turn_complete = None;
    let mut saw_usage = None;
    let answer_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < answer_deadline {
        match tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await {
            Ok(Some(LiveEvent::OutputTurnComplete { full_text, .. })) => {
                saw_turn_complete = Some(full_text);
            }
            Ok(Some(LiveEvent::UsageUpdate { snapshot })) => {
                saw_usage = Some(snapshot);
            }
            Ok(Some(_)) => {
                if saw_turn_complete.is_some() && saw_usage.is_some() {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                if saw_turn_complete.is_some() && saw_usage.is_some() {
                    break;
                }
            }
        }
    }

    handle.stop().await;

    assert_eq!(saw_turn_complete.as_deref(), Some("Hello world!"));
    assert!(saw_usage.is_some());

    let llm_rec = llm_server.recorder.lock().await;
    assert_eq!(llm_rec.request_count, 1);
    assert_cloud_llm_received_only_text_json(&llm_rec.requests);
    assert!(llm_rec.requests[0].body.contains(transcript));
    drop(llm_rec);

    whisper_server.shutdown().await;
    llm_server.shutdown().await;
}

#[tokio::test]
async fn mid_stream_cancellation_interrupts_stale_request_cleanly() {
    let whisper_server = MockProviderServer::start(MockProviderScenario::WhisperInference {
        transcript: "Unused".to_string(),
    })
    .await;
    let llm_server = MockProviderServer::start(MockProviderScenario::SlowStream).await;

    let stt = make_whisper_stt(whisper_server.root_url(), "en");
    let llm = make_loopback_llm(llm_server.v1_base_url(), "gpt-4o-mini");

    let cfg = HybridSessionConfig::new(
        hybrid_settings(AppMode::ManualAnswer),
        stt,
        llm,
        "gpt-4o-mini",
    );

    let (_audio_tx, audio_rx) = mpsc::channel(16);
    let (event_tx, mut event_rx) = mpsc::channel(128);
    let cancel = CancellationToken::new();

    let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
    assert!(handle.send_text("First slow question?".to_string()).await);

    // Wait for the first chunk of the slow stream to arrive.
    let mut saw_first_chunk = false;
    let first_deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < first_deadline {
        match tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await {
            Ok(Some(LiveEvent::OutputTranscriptDelta { delta, .. })) => {
                if delta.contains("First chunk") {
                    saw_first_chunk = true;
                    break;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {}
        }
    }
    assert!(saw_first_chunk, "expected first chunk from SlowStream");

    // Trigger replacement mid-stream via AnswerNow.
    assert!(
        handle
            .answer_now(Some("Interrupt and answer this instead.".to_string()))
            .await
    );

    let mut saw_interrupted = false;
    let mut saw_second_chunk = false;
    let cancel_deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < cancel_deadline {
        match tokio::time::timeout(Duration::from_millis(200), event_rx.recv()).await {
            Ok(Some(LiveEvent::Interrupted { .. })) => {
                saw_interrupted = true;
            }
            Ok(Some(LiveEvent::OutputTranscriptDelta { delta, .. })) => {
                if delta.contains("First chunk") {
                    saw_second_chunk = true;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {}
        }
        if saw_interrupted && saw_second_chunk {
            break;
        }
    }

    handle.stop().await;

    assert!(
        saw_interrupted,
        "expected Interrupted event on mid-stream replacement"
    );
    assert!(saw_second_chunk, "expected replacement stream to start");
    assert_eq!(llm_server.recorder.lock().await.request_count, 2);

    whisper_server.shutdown().await;
    llm_server.shutdown().await;
}

#[test]
fn whisper_server_stt_rejects_non_loopback_urls() {
    for bad_url in [
        "https://cloud.example.com/inference",
        "http://192.168.1.50:8080/inference",
        "http://8.8.8.8:8080",
    ] {
        let res = WhisperServerStt::new(WhisperServerConfig {
            server_url: bad_url.to_string(),
            language: "en".to_string(),
            timeout_secs: 10,
        });
        assert!(
            res.is_err(),
            "WhisperServerStt::new must reject non-loopback URL: {bad_url}"
        );
    }
}
