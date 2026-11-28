use crate::fsm::{SessionFsm, compute_backoff_with_jitter, is_retryable_error};
use echo_core::{
    AppSettings, AudioFrame, EchoError, GEMINI_LIVE_WS_URL, LiveEvent, PromptContext, SessionState,
    SystemPromptBuilder, UsageSnapshot,
};
use gemini_client::{ClientMessage, LiveClient, LiveClientConfig, LiveServerEvent, SecretString};
use std::time::{Duration, Instant};
use time::OffsetDateTime;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub ws_url: String,
    pub api_key: SecretString,
    pub settings: AppSettings,
    pub prompt_context: PromptContext,
    pub max_reconnect_attempts: u32,
    pub initial_backoff_ms: u64,
    pub max_backoff_ms: u64,
    pub session_duration_limit_secs: Option<u64>,
}

impl SessionConfig {
    pub fn new(api_key: impl Into<SecretString>, settings: AppSettings) -> Self {
        let limit_secs = if settings.usage_limits.stop_on_limit
            && settings.usage_limits.max_session_minutes > 0
        {
            Some(u64::from(settings.usage_limits.max_session_minutes) * 60)
        } else {
            None
        };

        let prompt_context = PromptContext {
            app_mode: settings.app_mode,
            answer_profile: settings.answer_profile,
            language: settings.response_language.clone(),
            custom_instructions: settings.custom_instructions.clone(),
            domain_topic: settings.domain_topic.clone(),
            workspace_summary: None,
            conversation_topic: None,
        };

        Self {
            ws_url: GEMINI_LIVE_WS_URL.to_string(),
            api_key: api_key.into(),
            settings,
            prompt_context,
            max_reconnect_attempts: 5,
            initial_backoff_ms: 500,
            max_backoff_ms: 30_000,
            session_duration_limit_secs: limit_secs,
        }
    }
}

#[derive(Debug)]
pub enum SessionCommand {
    Pause,
    Resume,
    AnswerNow { prompt: Option<String> },
    SendScreenFrame { jpeg_bytes: Vec<u8> },
    SendText { text: String },
    Stop,
}

pub struct SessionHandle {
    command_tx: mpsc::Sender<SessionCommand>,
    cancel: CancellationToken,
    join_handle: JoinHandle<()>,
}

impl SessionHandle {
    pub async fn pause(&self) -> bool {
        self.command_tx.send(SessionCommand::Pause).await.is_ok()
    }

    pub async fn resume(&self) -> bool {
        self.command_tx.send(SessionCommand::Resume).await.is_ok()
    }

    pub async fn answer_now(&self, prompt: Option<String>) -> bool {
        self.command_tx
            .send(SessionCommand::AnswerNow { prompt })
            .await
            .is_ok()
    }

    pub async fn send_screen_frame(&self, jpeg_bytes: Vec<u8>) -> bool {
        self.command_tx
            .send(SessionCommand::SendScreenFrame { jpeg_bytes })
            .await
            .is_ok()
    }

    pub async fn send_text(&self, text: String) -> bool {
        self.command_tx
            .send(SessionCommand::SendText { text })
            .await
            .is_ok()
    }

    /// Gracefully stop the session and await task completion.
    pub async fn stop(self) {
        let _ = self.command_tx.send(SessionCommand::Stop).await;
        self.cancel.cancel();
        let _ = self.join_handle.await;
    }
}

pub struct LiveSessionManager;

impl LiveSessionManager {
    /// Start the Live Session Manager task, consuming `audio_rx` and emitting `LiveEvent`s.
    pub fn start(
        config: SessionConfig,
        audio_rx: mpsc::Receiver<AudioFrame>,
        event_tx: mpsc::Sender<LiveEvent>,
        parent_cancel: CancellationToken,
    ) -> SessionHandle {
        let (command_tx, command_rx) = mpsc::channel(32);
        let cancel = parent_cancel.child_token();
        let task_cancel = cancel.clone();

        let join_handle = tokio::spawn(async move {
            Self::run_loop(config, audio_rx, command_rx, event_tx, task_cancel).await;
        });

        SessionHandle {
            command_tx,
            cancel,
            join_handle,
        }
    }

    async fn run_loop(
        config: SessionConfig,
        mut audio_rx: mpsc::Receiver<AudioFrame>,
        mut command_rx: mpsc::Receiver<SessionCommand>,
        event_tx: mpsc::Sender<LiveEvent>,
        cancel: CancellationToken,
    ) {
        let mut fsm = SessionFsm::new();
        let mut resumption_handle: Option<String> = None;
        let mut reconnect_attempt: u32 = 0;
        let mut consecutive_go_away: u32 = 0;
        const MAX_CONSECUTIVE_GO_AWAY: u32 = 10;
        let mut paused = false;
        let session_start = Instant::now();
        let mut usage = UsageSnapshot {
            billing_tier: config.settings.billing_tier,
            sessions_count: 1,
            is_local_estimate: true,
            ..Default::default()
        };

        let system_prompt = SystemPromptBuilder::build(&config.prompt_context);
        let thinking_budget = if config.settings.live_model.contains("extended-thinking") {
            Some(2048)
        } else {
            None
        };

        let mut duration_tick = tokio::time::interval(Duration::from_secs(1));
        duration_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            if cancel.is_cancelled() {
                fsm.transition(SessionState::Stopped, Some("Cancelled".into()), &event_tx)
                    .await;
                break;
            }

            if let Some(limit_secs) = config.session_duration_limit_secs
                && session_start.elapsed().as_secs() >= limit_secs
            {
                let err = EchoError::QuotaExhausted {
                    message: format!("Session duration limit ({limit_secs}s) reached."),
                };
                let _ = event_tx
                    .send(LiveEvent::Error {
                        error: err.to_payload(),
                    })
                    .await;
                fsm.transition(
                    SessionState::QuotaExceeded,
                    Some("Session duration limit reached".into()),
                    &event_tx,
                )
                .await;
                break;
            }

            fsm.transition(SessionState::Connecting, None, &event_tx)
                .await;

            let setup_msg = match ClientMessage::setup_for_model(
                &config.settings.live_model,
                Some(system_prompt.clone()),
                resumption_handle.clone(),
                thinking_budget,
            ) {
                Ok(ClientMessage::Setup(s)) => s,
                Ok(_) => unreachable!(),
                Err(err) => {
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(SessionState::Error, Some(err.to_string()), &event_tx)
                        .await;
                    break;
                }
            };

            let live_cfg = LiveClientConfig::new(config.api_key.clone(), setup_msg)
                .with_ws_url(config.ws_url.clone());

            let (conn, mut server_rx) = match LiveClient::connect(live_cfg, cancel.clone()).await {
                Ok(pair) => pair,
                Err(err) => {
                    if !is_retryable_error(&err) {
                        let next_state = match err {
                            EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. } => {
                                SessionState::QuotaExceeded
                            }
                            _ => SessionState::Error,
                        };
                        let _ = event_tx
                            .send(LiveEvent::Error {
                                error: err.to_payload(),
                            })
                            .await;
                        fsm.transition(next_state, Some(err.to_string()), &event_tx)
                            .await;
                        break;
                    }

                    reconnect_attempt += 1;
                    if reconnect_attempt > config.max_reconnect_attempts {
                        let _ = event_tx
                            .send(LiveEvent::Error {
                                error: err.to_payload(),
                            })
                            .await;
                        fsm.transition(
                            SessionState::Error,
                            Some("Max reconnect attempts exceeded".into()),
                            &event_tx,
                        )
                        .await;
                        break;
                    }

                    let backoff = compute_backoff_with_jitter(
                        reconnect_attempt,
                        config.initial_backoff_ms,
                        config.max_backoff_ms,
                    );
                    fsm.transition(
                        SessionState::Reconnecting,
                        Some(format!(
                            "Reconnect attempt {reconnect_attempt}/{} in {}ms",
                            config.max_reconnect_attempts,
                            backoff.as_millis()
                        )),
                        &event_tx,
                    )
                    .await;

                    let sleep_fut = tokio::time::sleep(backoff);
                    tokio::pin!(sleep_fut);
                    let mut stopped = false;
                    loop {
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                stopped = true;
                                break;
                            }
                            cmd = command_rx.recv() => {
                                match cmd {
                                    Some(SessionCommand::Stop) | None => {
                                        stopped = true;
                                        break;
                                    }
                                    Some(SessionCommand::Pause) => paused = true,
                                    Some(SessionCommand::Resume) => paused = false,
                                    Some(_) => {}
                                }
                            }
                            _ = &mut sleep_fut => {
                                break;
                            }
                        }
                    }
                    if stopped {
                        fsm.transition(SessionState::Stopped, None, &event_tx).await;
                        return;
                    }
                    continue;
                }
            };

            // Connected & setupComplete received
            let conn_started_at = Instant::now();
            reconnect_attempt = 0;
            fsm.transition(SessionState::Ready, None, &event_tx).await;
            if paused {
                fsm.transition(SessionState::Paused, None, &event_tx).await;
            } else {
                fsm.transition(SessionState::Listening, None, &event_tx)
                    .await;
            }

            let mut current_turn_id: Option<String> = None;
            let mut current_output_text = String::new();
            let mut last_level_emit = Instant::now() - Duration::from_millis(50);
            let mut preemptive_go_away = false;
            let mut should_exit = false;
            let mut should_backoff = false;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        should_exit = true;
                        break;
                    }
                    _ = duration_tick.tick() => {
                        if let Some(limit_secs) = config.session_duration_limit_secs
                            && session_start.elapsed().as_secs() >= limit_secs
                        {
                            let err = EchoError::QuotaExhausted {
                                message: format!("Session duration limit ({limit_secs}s) reached."),
                            };
                            let _ = event_tx.send(LiveEvent::Error { error: err.to_payload() }).await;
                            fsm.transition(SessionState::QuotaExceeded, Some("Duration limit reached".into()), &event_tx).await;
                            should_exit = true;
                            break;
                        }
                    }
                    cmd = command_rx.recv() => {
                        match cmd {
                            Some(SessionCommand::Pause) => {
                                paused = true;
                                fsm.transition(SessionState::Paused, None, &event_tx).await;
                            }
                            Some(SessionCommand::Resume) => {
                                paused = false;
                                fsm.transition(SessionState::Listening, None, &event_tx).await;
                            }
                            Some(SessionCommand::AnswerNow { prompt }) => {
                                let text = prompt.unwrap_or_else(|| {
                                    "Answer the latest question or summarize the current point now.".to_string()
                                });
                                fsm.transition(SessionState::Processing, None, &event_tx).await;
                                let _ = conn.send(ClientMessage::answer_now(text)).await;
                                usage.requests_count += 1;
                            }
                            Some(SessionCommand::SendScreenFrame { jpeg_bytes }) => {
                                if !paused {
                                    let _ = conn.try_send(ClientMessage::video_jpeg(&jpeg_bytes));
                                    usage.image_frames_sent += 1;
                                }
                            }
                            Some(SessionCommand::SendText { text }) => {
                                if !paused {
                                    fsm.transition(SessionState::Processing, None, &event_tx).await;
                                    let _ = conn.send(ClientMessage::answer_now(text)).await;
                                    usage.requests_count += 1;
                                }
                            }
                            Some(SessionCommand::Stop) | None => {
                                should_exit = true;
                                break;
                            }
                        }
                    }
                    maybe_frame = audio_rx.recv() => {
                        let Some(frame) = maybe_frame else {
                            // Audio channel closed
                            should_exit = true;
                            break;
                        };
                        if last_level_emit.elapsed() >= Duration::from_millis(40) {
                            last_level_emit = Instant::now();
                            let _ = event_tx.try_send(LiveEvent::AudioLevel {
                                rms: frame.rms,
                                peak: frame.peak,
                                active: frame.rms > 0.005,
                            });
                        }
                        // Do NOT forward audio while paused
                        if !paused {
                            let bytes = frame.to_le_bytes();
                            let _ = conn.try_send(ClientMessage::audio_pcm16(&bytes));
                        }
                    }
                    maybe_srv = server_rx.recv() => {
                        match maybe_srv {
                            None => {
                                should_backoff = true;
                                break;
                            }
                            Some(LiveServerEvent::LatencyRttMs(rtt)) => {
                                let _ = event_tx.try_send(LiveEvent::LatencyUpdate {
                                    capture_ms: 0.0,
                                    ws_rtt_ms: Some(rtt),
                                    first_token_ms: None,
                                });
                            }
                            Some(LiveServerEvent::Error(msg)) => {
                                warn!("Live server event error: {msg}");
                            }
                            Some(LiveServerEvent::Closed { code, recoverable, reason }) => {
                                let is_quota = code == Some(4029)
                                    || reason.to_uppercase().contains("RESOURCE_EXHAUSTED")
                                    || reason.to_uppercase().contains("QUOTA");
                                if is_quota || !recoverable {
                                    let err = if is_quota {
                                        EchoError::QuotaExhausted { message: reason.clone() }
                                    } else {
                                        EchoError::WebSocket { message: reason.clone(), recoverable: false }
                                    };
                                    let next_state = if matches!(err, EchoError::QuotaExhausted { .. }) {
                                        SessionState::QuotaExceeded
                                    } else {
                                        SessionState::Error
                                    };
                                    let _ = event_tx.send(LiveEvent::Error { error: err.to_payload() }).await;
                                    fsm.transition(next_state, Some(reason), &event_tx).await;
                                    should_exit = true;
                                } else {
                                    should_backoff = true;
                                }
                                break;
                            }
                            Some(LiveServerEvent::Message(msg)) => {
                                let msg = *msg;
                                if let Some(sru) = msg.session_resumption_update
                                    && sru.resumable != Some(false)
                                    && let Some(handle) = sru.new_handle
                                {
                                    debug!("Cached new sessionResumption handle");
                                    resumption_handle = Some(handle);
                                }

                                if let Some(go_away) = msg.go_away {
                                    info!(
                                        "Received goAway (timeLeft={:?}); triggering preemptive session resumption",
                                        go_away.time_left
                                    );
                                    let _ = event_tx.send(LiveEvent::Warning {
                                        code: "GO_AWAY_RESUMING".to_string(),
                                        message: "Gemini Live connection rotating; resuming seamlessly.".to_string(),
                                    }).await;
                                    fsm.transition(SessionState::Reconnecting, Some("goAway preemptive resume".into()), &event_tx).await;
                                    preemptive_go_away = true;
                                    break;
                                }

                                if let Some(meta) = msg.usage_metadata {
                                    usage.prompt_tokens = meta.prompt_token_count;
                                    usage.response_tokens = meta.response_token_count;
                                    usage.total_tokens = meta.total_token_count;
                                    let _ = event_tx.send(LiveEvent::UsageUpdate {
                                        snapshot: usage.clone(),
                                    }).await;
                                }

                                if let Some(sc) = msg.server_content {
                                    if let Some(in_tr) = sc.input_transcription
                                        && let Some(text) = in_tr.text
                                        && !text.is_empty()
                                    {
                                        let _ = event_tx.send(LiveEvent::InputTranscript {
                                            text,
                                            is_final: in_tr.finished.unwrap_or(false),
                                            timestamp_ms: (OffsetDateTime::now_utc()
                                                .unix_timestamp_nanos()
                                                / 1_000_000)
                                                as i64,
                                        }).await;
                                    }

                                    if let Some(out_tr) = sc.output_transcription
                                        && let Some(delta) = out_tr.text
                                        && !delta.is_empty()
                                    {
                                        let tid = current_turn_id
                                            .get_or_insert_with(|| Uuid::new_v4().to_string())
                                            .clone();
                                        if !paused {
                                            fsm.transition(SessionState::Responding, None, &event_tx).await;
                                        }
                                        current_output_text.push_str(&delta);
                                        let _ = event_tx.send(LiveEvent::OutputTranscriptDelta {
                                            turn_id: tid,
                                            delta,
                                        }).await;
                                    }

                                    if sc.interrupted == Some(true) {
                                        let tid = current_turn_id.take();
                                        current_output_text.clear();
                                        let _ = event_tx.send(LiveEvent::Interrupted { turn_id: tid }).await;
                                        if !paused {
                                            fsm.transition(SessionState::Listening, None, &event_tx).await;
                                        }
                                    }

                                    if sc.turn_complete == Some(true) || sc.generation_complete == Some(true) {
                                        if let Some(tid) = current_turn_id.take() {
                                            let full_text = std::mem::take(&mut current_output_text);
                                            let _ = event_tx.send(LiveEvent::OutputTurnComplete {
                                                turn_id: tid,
                                                full_text,
                                            }).await;
                                        }
                                        if !paused {
                                            fsm.transition(SessionState::Listening, None, &event_tx).await;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            conn.close().await;

            if should_exit {
                if !matches!(
                    fsm.state(),
                    SessionState::QuotaExceeded | SessionState::Error | SessionState::Stopped
                ) {
                    fsm.transition(SessionState::Stopped, None, &event_tx).await;
                }
                break;
            }

            if preemptive_go_away {
                if conn_started_at.elapsed() >= Duration::from_secs(5) {
                    consecutive_go_away = 1;
                } else {
                    consecutive_go_away += 1;
                }
                if consecutive_go_away > MAX_CONSECUTIVE_GO_AWAY {
                    let err = EchoError::WebSocket {
                        message: "Too many consecutive immediate goAway redirects".to_string(),
                        recoverable: false,
                    };
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(
                        SessionState::Error,
                        Some("Exceeded consecutive goAway limit".into()),
                        &event_tx,
                    )
                    .await;
                    break;
                }
                // Immediate seamless reconnect with cached resumption handle
                continue;
            }
            consecutive_go_away = 0;

            if should_backoff {
                reconnect_attempt += 1;
                if reconnect_attempt > config.max_reconnect_attempts {
                    let err = EchoError::WebSocket {
                        message: "Max reconnect attempts exceeded".to_string(),
                        recoverable: false,
                    };
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(
                        SessionState::Error,
                        Some("Max reconnect attempts exceeded".into()),
                        &event_tx,
                    )
                    .await;
                    break;
                }

                let backoff = compute_backoff_with_jitter(
                    reconnect_attempt,
                    config.initial_backoff_ms,
                    config.max_backoff_ms,
                );
                fsm.transition(
                    SessionState::Reconnecting,
                    Some(format!(
                        "Connection dropped; retrying {reconnect_attempt}/{} in {}ms",
                        config.max_reconnect_attempts,
                        backoff.as_millis()
                    )),
                    &event_tx,
                )
                .await;

                let sleep_fut = tokio::time::sleep(backoff);
                tokio::pin!(sleep_fut);
                let mut stopped = false;
                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            stopped = true;
                            break;
                        }
                        cmd = command_rx.recv() => {
                            match cmd {
                                Some(SessionCommand::Stop) | None => {
                                    stopped = true;
                                    break;
                                }
                                Some(SessionCommand::Pause) => paused = true,
                                Some(SessionCommand::Resume) => paused = false,
                                Some(_) => {}
                            }
                        }
                        _ = &mut sleep_fut => {
                            break;
                        }
                    }
                }
                if stopped {
                    fsm.transition(SessionState::Stopped, None, &event_tx).await;
                    break;
                }
            }
        }
    }
}
