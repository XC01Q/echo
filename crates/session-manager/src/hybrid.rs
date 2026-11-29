use crate::fsm::SessionFsm;
use ai_providers::ProviderBundle;
use audio_engine::compute_rms_peak_i16;
use echo_core::{
    AppMode, AppSettings, AudioFrame, ChatMessage, ChatPart, ChatRole, EchoError, LiveEvent,
    PromptContext, Result, SessionState, SpeechToTextProvider, SpeechTranscription,
    StreamingResponse, SystemPromptBuilder, TextGenerationOutput, TextGenerationProvider,
    TextGenerationRequest, UsageMetadata, UsageSnapshot,
};
use local_stt::{
    ConversationContextManager, IntentKind, QuestionDetector, SpeechSegmenter, TranscriptDecision,
    VAD_SAMPLE_RATE, VadEvent, sanitize_whisper_transcript,
};
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use time::OffsetDateTime;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

const AUDIO_LEVEL_INTERVAL: Duration = Duration::from_millis(40);
const STT_QUEUE_CAPACITY: usize = 8;
const LLM_DELTA_QUEUE_CAPACITY: usize = 64;
const DEFAULT_ANSWER_NOW_PROMPT: &str =
    "Answer the latest question or summarize the current point now.";

/// Runtime configuration for a Hybrid (Local STT + Cloud/Local Text LLM) session.
///
/// Privacy invariant: Raw audio is processed strictly by the local [`SpeechToTextProvider`]
/// and NEVER leaves the device; only sanitized text transcripts and bounded rolling text
/// conversation history are sent to [`TextGenerationProvider`].
#[derive(Clone)]
pub struct HybridSessionConfig {
    pub settings: AppSettings,
    pub prompt_context: PromptContext,
    pub stt: Arc<dyn SpeechToTextProvider>,
    pub llm: Arc<dyn TextGenerationProvider>,
    pub llm_model: String,
    pub workspace_summary: Option<String>,
    pub llm_temperature: Option<f32>,
    pub llm_max_output_tokens: Option<u32>,
    pub session_duration_limit_secs: Option<u64>,
}

impl fmt::Debug for HybridSessionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HybridSessionConfig")
            .field("app_mode", &self.settings.app_mode)
            .field("processing_mode", &self.settings.processing_mode)
            .field("stt_engine_id", &self.stt.engine_id())
            .field("stt_is_local", &self.stt.is_local())
            .field("llm_provider_id", &self.llm.id())
            .field("llm_provider_kind", &self.llm.kind())
            .field("llm_model", &self.llm_model)
            .field("has_workspace_summary", &self.workspace_summary.is_some())
            .field("llm_temperature", &self.llm_temperature)
            .field("llm_max_output_tokens", &self.llm_max_output_tokens)
            .field(
                "session_duration_limit_secs",
                &self.session_duration_limit_secs,
            )
            .finish()
    }
}

impl HybridSessionConfig {
    /// Construct a `HybridSessionConfig` deriving `PromptContext` and session duration limit
    /// from `settings`.
    pub fn new(
        settings: AppSettings,
        stt: Arc<dyn SpeechToTextProvider>,
        llm: Arc<dyn TextGenerationProvider>,
        llm_model: impl Into<String>,
    ) -> Self {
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
            settings,
            prompt_context,
            stt,
            llm,
            llm_model: llm_model.into(),
            workspace_summary: None,
            llm_temperature: None,
            llm_max_output_tokens: None,
            session_duration_limit_secs: limit_secs,
        }
    }

    /// Construct a `HybridSessionConfig` directly from an [`ai_providers::ProviderBundle`].
    pub fn from_provider_bundle(
        settings: AppSettings,
        stt: Arc<dyn SpeechToTextProvider>,
        bundle: &ProviderBundle,
        llm_model: impl Into<String>,
    ) -> Self {
        Self::new(settings, stt, Arc::clone(&bundle.text), llm_model)
    }

    /// Override the derived [`PromptContext`].
    pub fn with_prompt_context(mut self, prompt_context: PromptContext) -> Self {
        self.prompt_context = prompt_context;
        self
    }

    /// Attach an optional workspace reference summary to the system instruction.
    pub fn with_workspace_summary(mut self, summary: Option<String>) -> Self {
        self.workspace_summary = summary.clone();
        self.prompt_context.workspace_summary = summary;
        self
    }

    /// Configure optional LLM temperature and maximum output token budget.
    pub fn with_generation_params(
        mut self,
        temperature: Option<f32>,
        max_output_tokens: Option<u32>,
    ) -> Self {
        self.llm_temperature = temperature;
        self.llm_max_output_tokens = max_output_tokens;
        self
    }

    /// Override the maximum session duration limit in seconds.
    pub fn with_session_duration_limit_secs(mut self, limit_secs: Option<u64>) -> Self {
        self.session_duration_limit_secs = limit_secs;
        self
    }
}

/// Control commands accepted by a running [`HybridSessionManager`].
#[derive(Debug)]
pub enum HybridCommand {
    Pause,
    Resume,
    AnswerNow { prompt: Option<String> },
    SendText { text: String },
    ClearContext,
    Stop,
}

/// Async runtime handle for driving an active Hybrid session.
///
/// Exposes the same core controls as [`crate::SessionHandle`] (`pause`, `resume`, `answer_now`,
/// `send_text`, `stop`) plus `clear_context` for resetting the local rolling conversation window.
pub struct HybridSessionHandle {
    command_tx: mpsc::Sender<HybridCommand>,
    cancel: CancellationToken,
    join_handle: JoinHandle<()>,
}

impl HybridSessionHandle {
    pub async fn pause(&self) -> bool {
        self.command_tx.send(HybridCommand::Pause).await.is_ok()
    }

    pub async fn resume(&self) -> bool {
        self.command_tx.send(HybridCommand::Resume).await.is_ok()
    }

    pub async fn answer_now(&self, prompt: Option<String>) -> bool {
        self.command_tx
            .send(HybridCommand::AnswerNow { prompt })
            .await
            .is_ok()
    }

    pub async fn send_text(&self, text: String) -> bool {
        self.command_tx
            .send(HybridCommand::SendText { text })
            .await
            .is_ok()
    }

    pub async fn clear_context(&self) -> bool {
        self.command_tx
            .send(HybridCommand::ClearContext)
            .await
            .is_ok()
    }

    /// Gracefully stop the hybrid session and await background task completion.
    pub async fn stop(self) {
        let _ = self.command_tx.send(HybridCommand::Stop).await;
        self.cancel.cancel();
        let _ = self.join_handle.await;
    }
}

struct PendingUtterance {
    pcm_i16: Vec<i16>,
    timestamp_ms: i64,
}

struct SttOutcome {
    timestamp_ms: i64,
    result: Result<SpeechTranscription>,
}

struct ActiveLlmTurn {
    turn_id: String,
    started_at: Instant,
    first_token_emitted: bool,
    accumulated_text: String,
    latest_usage: Option<UsageMetadata>,
    cancel: CancellationToken,
    delta_rx: mpsc::Receiver<StreamingResponse>,
    task: JoinHandle<Result<TextGenerationOutput>>,
}

/// Orchestrates the Hybrid Intelligence pipeline:
/// `AudioFrame (16 kHz PCM16)` -> `Local VAD (SpeechSegmenter)` -> `Local STT (SpeechToTextProvider)`
/// -> `ConversationContextManager + QuestionDetector` -> `Text-Only TextGenerationProvider`.
pub struct HybridSessionManager;

impl HybridSessionManager {
    /// Start the Hybrid Session Manager background task, consuming `audio_rx` and emitting
    /// [`LiveEvent`] updates until stopped, cancelled, or a terminal error occurs.
    pub fn start(
        config: HybridSessionConfig,
        audio_rx: mpsc::Receiver<AudioFrame>,
        event_tx: mpsc::Sender<LiveEvent>,
        parent_cancel: CancellationToken,
    ) -> HybridSessionHandle {
        let (command_tx, command_rx) = mpsc::channel(32);
        let cancel = parent_cancel.child_token();
        let task_cancel = cancel.clone();

        let join_handle = tokio::spawn(async move {
            Self::run_loop(config, audio_rx, command_rx, event_tx, task_cancel).await;
        });

        HybridSessionHandle {
            command_tx,
            cancel,
            join_handle,
        }
    }

    async fn run_loop(
        config: HybridSessionConfig,
        mut audio_rx: mpsc::Receiver<AudioFrame>,
        mut command_rx: mpsc::Receiver<HybridCommand>,
        event_tx: mpsc::Sender<LiveEvent>,
        cancel: CancellationToken,
    ) {
        let mut fsm = SessionFsm::new();

        if cancel.is_cancelled() {
            fsm.transition(SessionState::Stopped, Some("Cancelled".into()), &event_tx)
                .await;
            return;
        }

        // Strict privacy guard: Hybrid pipeline MUST use a local SpeechToTextProvider so raw audio
        // never leaves the user's machine.
        if !config.stt.is_local() {
            let err = EchoError::Configuration {
                message: format!(
                    "Hybrid session requires a local SpeechToTextProvider, but '{}' is not local.",
                    config.stt.engine_id()
                ),
            };
            let _ = event_tx
                .send(LiveEvent::Error {
                    error: err.to_payload(),
                })
                .await;
            fsm.transition(SessionState::Error, Some(err.to_string()), &event_tx)
                .await;
            return;
        }

        fsm.transition(
            SessionState::Connecting,
            Some("Initializing local STT and hybrid pipeline".into()),
            &event_tx,
        )
        .await;
        fsm.transition(SessionState::Ready, None, &event_tx).await;
        fsm.transition(SessionState::Listening, None, &event_tx)
            .await;

        let mut prompt_context = config.prompt_context.clone();
        if prompt_context.workspace_summary.is_none()
            && let Some(ref ws) = config.workspace_summary
        {
            prompt_context.workspace_summary = Some(ws.clone());
        }
        let system_prompt = SystemPromptBuilder::build(&prompt_context);

        let mut vad = SpeechSegmenter::new(config.settings.vad.clone());
        let mut context =
            ConversationContextManager::from_local_stt_settings(&config.settings.local_stt);
        let mut usage = UsageSnapshot {
            billing_tier: config.settings.billing_tier,
            sessions_count: 1,
            audio_seconds_sent: 0,
            image_frames_sent: 0,
            is_local_estimate: true,
            ..Default::default()
        };

        let stt_language_hint = resolve_stt_language_hint(&config.settings);
        let (utterance_tx, stt_result_rx, stt_worker_handle) =
            spawn_stt_worker(Arc::clone(&config.stt), stt_language_hint, cancel.clone());
        let mut utterance_tx = Some(utterance_tx);
        let mut stt_result_rx = stt_result_rx;

        let session_start = Instant::now();
        let mut duration_tick = tokio::time::interval(Duration::from_secs(1));
        duration_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut last_level_emit = Instant::now() - Duration::from_millis(50);
        let mut paused = false;
        let mut audio_closed = false;
        let mut stt_closed = false;
        let mut stt_in_flight: usize = 0;
        let mut fallback_audio_ms: i64 = 0;
        let mut last_audio_ts_ms: i64 = 0;
        let mut pending_answer_now: Option<Option<String>> = None;
        let mut active_llm: Option<ActiveLlmTurn> = None;
        let mut cancelled_llm_tasks: Vec<JoinHandle<Result<TextGenerationOutput>>> = Vec::new();

        info!(
            stt_engine = config.stt.engine_id(),
            llm_provider = config.llm.id(),
            llm_model = %config.llm_model,
            app_mode = ?config.settings.app_mode,
            "Hybrid session pipeline started"
        );

        loop {
            // Reap finished previously cancelled LLM tasks so the list stays bounded.
            cancelled_llm_tasks.retain(|h| !h.is_finished());

            tokio::select! {
                biased;

                _ = cancel.cancelled() => {
                    break;
                }

                _ = duration_tick.tick() => {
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
                }

                cmd = command_rx.recv() => {
                    match cmd {
                        Some(HybridCommand::Pause) => {
                            paused = true;
                            vad.reset();
                            fsm.transition(SessionState::Paused, None, &event_tx).await;
                        }
                        Some(HybridCommand::Resume) => {
                            paused = false;
                            let next = match active_llm.as_ref() {
                                Some(turn) if turn.first_token_emitted => SessionState::Responding,
                                Some(_) => SessionState::Processing,
                                None => SessionState::Listening,
                            };
                            fsm.transition(next, None, &event_tx).await;
                        }
                        Some(HybridCommand::ClearContext) => {
                            if let Some(prev) = active_llm.take() {
                                cancel_active_turn(prev, &event_tx, &mut cancelled_llm_tasks).await;
                                if !paused {
                                    fsm.transition(SessionState::Listening, None, &event_tx).await;
                                }
                            }
                            pending_answer_now = None;
                            context.clear();
                            debug!("Cleared hybrid conversation context");
                        }
                        Some(HybridCommand::AnswerNow { prompt }) => {
                            if config.settings.app_mode == AppMode::LiveTranscription {
                                let _ = event_tx
                                    .send(LiveEvent::Warning {
                                        code: "LIVE_TRANSCRIPTION_NO_LLM".to_string(),
                                        message: "Live Transcription mode transcribes locally without invoking an LLM.".to_string(),
                                    })
                                    .await;
                                continue;
                            }

                            // If speech is currently buffered in VAD, flush it first so the user's
                            // just-spoken question is transcribed before triggering the LLM.
                            if !paused && vad.is_speaking() {
                                let flushed = vad.flush(last_audio_ts_ms);
                                enqueue_vad_utterances(
                                    flushed,
                                    &utterance_tx,
                                    &mut stt_in_flight,
                                    &event_tx,
                                )
                                .await;
                            }

                            if stt_in_flight > 0 {
                                pending_answer_now = Some(prompt);
                            } else {
                                let turn_id = Uuid::new_v4().to_string();
                                trigger_manual_answer(
                                    &config,
                                    &system_prompt,
                                    &mut context,
                                    prompt,
                                    turn_id,
                                    paused,
                                    &mut fsm,
                                    &mut active_llm,
                                    &mut cancelled_llm_tasks,
                                    &event_tx,
                                    &cancel,
                                )
                                .await;
                            }
                        }
                        Some(HybridCommand::SendText { text }) => {
                            if config.settings.app_mode == AppMode::LiveTranscription {
                                let _ = event_tx
                                    .send(LiveEvent::Warning {
                                        code: "LIVE_TRANSCRIPTION_NO_LLM".to_string(),
                                        message: "Live Transcription mode transcribes locally without invoking an LLM.".to_string(),
                                    })
                                    .await;
                                continue;
                            }

                            let trimmed = text.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            let turn_id = Uuid::new_v4().to_string();
                            trigger_manual_answer(
                                &config,
                                &system_prompt,
                                &mut context,
                                Some(trimmed.to_string()),
                                turn_id,
                                paused,
                                &mut fsm,
                                &mut active_llm,
                                &mut cancelled_llm_tasks,
                                &event_tx,
                                &cancel,
                            )
                            .await;
                        }
                        Some(HybridCommand::Stop) | None => {
                            break;
                        }
                    }
                }

                maybe_delta = async {
                    match active_llm.as_mut() {
                        Some(turn) => turn.delta_rx.recv().await,
                        None => std::future::pending().await,
                    }
                }, if active_llm.is_some() => {
                    match maybe_delta {
                        Some(chunk) => {
                            if let Some(turn) = active_llm.as_mut() {
                                if let Some(chunk_usage) = chunk.usage {
                                    turn.latest_usage = Some(chunk_usage);
                                }
                                if !chunk.delta.is_empty() {
                                    if !turn.first_token_emitted {
                                        turn.first_token_emitted = true;
                                        let first_token_ms =
                                            turn.started_at.elapsed().as_secs_f32() * 1000.0;
                                        let _ = event_tx.try_send(LiveEvent::LatencyUpdate {
                                            capture_ms: 0.0,
                                            ws_rtt_ms: None,
                                            first_token_ms: Some(first_token_ms),
                                        });
                                        if !paused {
                                            fsm.transition(SessionState::Responding, None, &event_tx).await;
                                        }
                                    }
                                    turn.accumulated_text.push_str(&chunk.delta);
                                    let _ = event_tx
                                        .send(LiveEvent::OutputTranscriptDelta {
                                            turn_id: turn.turn_id.clone(),
                                            delta: chunk.delta,
                                        })
                                        .await;
                                }
                            }
                        }
                        None => {
                            if let Some(turn) = active_llm.take() {
                                let should_hard_stop = finalize_llm_turn(
                                    turn,
                                    &config,
                                    &mut context,
                                    &mut usage,
                                    paused,
                                    &mut fsm,
                                    &event_tx,
                                )
                                .await;
                                if should_hard_stop {
                                    break;
                                }
                            }
                            if audio_closed && stt_closed && stt_in_flight == 0 && active_llm.is_none() {
                                break;
                            }
                        }
                    }
                }

                maybe_stt = stt_result_rx.recv(), if !stt_closed => {
                    match maybe_stt {
                        None => {
                            stt_closed = true;
                            if audio_closed && active_llm.is_none() {
                                break;
                            }
                        }
                        Some(outcome) => {
                            stt_in_flight = stt_in_flight.saturating_sub(1);
                            match outcome.result {
                                Ok(transcription) => {
                                    let cleaned = sanitize_whisper_transcript(&transcription.text);
                                    if !cleaned.is_empty() {
                                        let _ = event_tx
                                            .send(LiveEvent::InputTranscript {
                                                text: cleaned.clone(),
                                                is_final: transcription.is_final,
                                                timestamp_ms: outcome.timestamp_ms,
                                            })
                                            .await;

                                        match config.settings.app_mode {
                                            AppMode::LiveTranscription => {
                                                // Strict privacy & mode invariant: transcribe locally,
                                                // record context locally, NEVER invoke TextGenerationProvider.
                                                let detection = QuestionDetector::analyze(&cleaned);
                                                if detection.intent != IntentKind::Ignore {
                                                    context.record_user_turn(
                                                        detection.cleaned_text,
                                                        outcome.timestamp_ms,
                                                        detection.detected_language.or(transcription.language),
                                                    );
                                                }
                                            }
                                            AppMode::ManualAnswer | AppMode::TextAssistant => {
                                                // Transcribe + retain in local rolling context;
                                                // invoke TextGenerationProvider ONLY on AnswerNow / SendText.
                                                let detection = QuestionDetector::analyze(&cleaned);
                                                if detection.intent != IntentKind::Ignore {
                                                    context.record_user_turn(
                                                        detection.cleaned_text,
                                                        outcome.timestamp_ms,
                                                        detection.detected_language.or(transcription.language),
                                                    );
                                                }
                                            }
                                            AppMode::AutoAnswer
                                            | AppMode::MeetingAssistant
                                            | AppMode::StudyAssistant
                                            | AppMode::Translation
                                            | AppMode::ScreenAssistant => {
                                                let decision = context.ingest_transcript(
                                                    &cleaned,
                                                    outcome.timestamp_ms,
                                                );
                                                if let TranscriptDecision::TriggerAnswer {
                                                    question,
                                                    ..
                                                } = decision
                                                    && pending_answer_now.is_none()
                                                {
                                                    let turn_id = Uuid::new_v4().to_string();
                                                    if let Some(prev) = active_llm.take() {
                                                        cancel_active_turn(
                                                            prev,
                                                            &event_tx,
                                                            &mut cancelled_llm_tasks,
                                                        )
                                                        .await;
                                                    }
                                                    let _ = event_tx
                                                        .send(LiveEvent::QuestionDetected {
                                                            turn_id: turn_id.clone(),
                                                            question,
                                                        })
                                                        .await;
                                                    start_llm_turn(
                                                        &config,
                                                        &system_prompt,
                                                        &context,
                                                        turn_id,
                                                        paused,
                                                        &mut fsm,
                                                        &mut active_llm,
                                                        &event_tx,
                                                        &cancel,
                                                    )
                                                    .await;
                                                }
                                            }
                                        }
                                    }
                                }
                                Err(err) => {
                                    if cancel.is_cancelled() {
                                        break;
                                    }
                                    if err.recoverable() {
                                        warn!("Transient local STT error: {err}");
                                        let _ = event_tx
                                            .send(LiveEvent::Warning {
                                                code: "LOCAL_STT_ERROR".to_string(),
                                                message: err.to_string(),
                                            })
                                            .await;
                                    } else {
                                        let _ = event_tx
                                            .send(LiveEvent::Error {
                                                error: err.to_payload(),
                                            })
                                            .await;
                                        fsm.transition(
                                            SessionState::Error,
                                            Some(err.to_string()),
                                            &event_tx,
                                        )
                                        .await;
                                        break;
                                    }
                                }
                            }

                            if stt_in_flight == 0
                                && let Some(prompt) = pending_answer_now.take()
                            {
                                let turn_id = Uuid::new_v4().to_string();
                                trigger_manual_answer(
                                    &config,
                                    &system_prompt,
                                    &mut context,
                                    prompt,
                                    turn_id,
                                    paused,
                                    &mut fsm,
                                    &mut active_llm,
                                    &mut cancelled_llm_tasks,
                                    &event_tx,
                                    &cancel,
                                )
                                .await;
                            }
                        }
                    }
                }

                maybe_frame = audio_rx.recv(), if !audio_closed => {
                    match maybe_frame {
                        None => {
                            audio_closed = true;
                            if !paused {
                                let flushed = vad.flush(last_audio_ts_ms);
                                enqueue_vad_utterances(
                                    flushed,
                                    &utterance_tx,
                                    &mut stt_in_flight,
                                    &event_tx,
                                )
                                .await;
                            }
                            // Signal STT worker that no more utterances will arrive.
                            utterance_tx = None;
                            if stt_in_flight == 0 && active_llm.is_none() {
                                break;
                            }
                        }
                        Some(frame) => {
                            let (rms, peak) = compute_rms_peak_i16(&frame.pcm_i16);
                            if last_level_emit.elapsed() >= AUDIO_LEVEL_INTERVAL {
                                last_level_emit = Instant::now();
                                let _ = event_tx.try_send(LiveEvent::AudioLevel {
                                    rms,
                                    peak,
                                    active: rms > 0.005,
                                });
                            }

                            let frame_ts_ms = if frame.timestamp_ms > 0 {
                                i64::try_from(frame.timestamp_ms).unwrap_or(i64::MAX)
                            } else {
                                fallback_audio_ms
                            };
                            let frame_dur_ms =
                                ((frame.pcm_i16.len() as u64 * 1000) / u64::from(VAD_SAMPLE_RATE)) as i64;
                            fallback_audio_ms = fallback_audio_ms.saturating_add(frame_dur_ms.max(1));
                            last_audio_ts_ms = frame_ts_ms.saturating_add(frame_dur_ms);

                            if !paused {
                                let vad_events = vad.push_pcm(&frame.pcm_i16, frame_ts_ms);
                                enqueue_vad_utterances(
                                    vad_events,
                                    &utterance_tx,
                                    &mut stt_in_flight,
                                    &event_tx,
                                )
                                .await;
                            }
                        }
                    }
                }
            }
        }

        // Clean shutdown: cancel all child work and await termination cleanly.
        cancel.cancel();
        drop(utterance_tx.take());

        if let Some(turn) = active_llm.take() {
            turn.cancel.cancel();
            drop(turn.delta_rx);
            let _ = turn.task.await;
        }
        for handle in cancelled_llm_tasks {
            handle.abort();
        }
        let _ = stt_worker_handle.await;

        if !matches!(
            fsm.state(),
            SessionState::QuotaExceeded | SessionState::Error | SessionState::Stopped
        ) {
            fsm.transition(SessionState::Stopped, None, &event_tx).await;
        }
    }
}

fn spawn_stt_worker(
    stt: Arc<dyn SpeechToTextProvider>,
    language_hint: Option<String>,
    session_cancel: CancellationToken,
) -> (
    mpsc::Sender<PendingUtterance>,
    mpsc::Receiver<SttOutcome>,
    JoinHandle<()>,
) {
    let (utterance_tx, mut utterance_rx) = mpsc::channel::<PendingUtterance>(STT_QUEUE_CAPACITY);
    let (result_tx, result_rx) = mpsc::channel::<SttOutcome>(STT_QUEUE_CAPACITY);

    let handle = tokio::spawn(async move {
        while let Some(utterance) = tokio::select! {
            biased;
            _ = session_cancel.cancelled() => None,
            item = utterance_rx.recv() => item,
        } {
            let stt_cancel = session_cancel.child_token();
            let result = stt
                .transcribe_pcm16(
                    &utterance.pcm_i16,
                    VAD_SAMPLE_RATE,
                    language_hint.as_deref(),
                    stt_cancel,
                )
                .await;

            if result_tx
                .send(SttOutcome {
                    timestamp_ms: utterance.timestamp_ms,
                    result,
                })
                .await
                .is_err()
            {
                break;
            }
        }
    });

    (utterance_tx, result_rx, handle)
}

async fn enqueue_vad_utterances(
    vad_events: Vec<VadEvent>,
    utterance_tx: &Option<mpsc::Sender<PendingUtterance>>,
    stt_in_flight: &mut usize,
    event_tx: &mpsc::Sender<LiveEvent>,
) {
    let Some(tx) = utterance_tx.as_ref() else {
        return;
    };
    for event in vad_events {
        if let VadEvent::UtteranceReady {
            pcm_i16,
            started_at_ms,
            ..
        } = event
        {
            match tx.try_send(PendingUtterance {
                pcm_i16,
                timestamp_ms: started_at_ms,
            }) {
                Ok(()) => {
                    *stt_in_flight = stt_in_flight.saturating_add(1);
                }
                Err(mpsc::error::TrySendError::Full(_)) => {
                    warn!(
                        "Local STT queue full; dropping oldest-overflow utterance for backpressure safety"
                    );
                    let _ = event_tx.try_send(LiveEvent::Warning {
                        code: "STT_BACKPRESSURE".to_string(),
                        message: "Local speech-to-text queue is busy; skipped one utterance to preserve real-time latency.".to_string(),
                    });
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn trigger_manual_answer(
    config: &HybridSessionConfig,
    system_prompt: &str,
    context: &mut ConversationContextManager,
    prompt: Option<String>,
    turn_id: String,
    paused: bool,
    fsm: &mut SessionFsm,
    active_llm: &mut Option<ActiveLlmTurn>,
    cancelled_llm_tasks: &mut Vec<JoinHandle<Result<TextGenerationOutput>>>,
    event_tx: &mpsc::Sender<LiveEvent>,
    session_cancel: &CancellationToken,
) {
    if let Some(prev) = active_llm.take() {
        cancel_active_turn(prev, event_tx, cancelled_llm_tasks).await;
    }

    if let Some(p) = prompt {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            context.record_user_turn(trimmed.to_string(), now_unix_ms(), None);
        }
    }

    start_llm_turn(
        config,
        system_prompt,
        context,
        turn_id,
        paused,
        fsm,
        active_llm,
        event_tx,
        session_cancel,
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn start_llm_turn(
    config: &HybridSessionConfig,
    system_prompt: &str,
    context: &ConversationContextManager,
    turn_id: String,
    paused: bool,
    fsm: &mut SessionFsm,
    active_llm: &mut Option<ActiveLlmTurn>,
    event_tx: &mpsc::Sender<LiveEvent>,
    session_cancel: &CancellationToken,
) {
    let request = build_text_only_request(config, system_prompt, context);
    if !paused {
        fsm.transition(SessionState::Processing, None, event_tx)
            .await;
    }

    let turn_cancel = session_cancel.child_token();
    let task_cancel = turn_cancel.clone();
    let llm = Arc::clone(&config.llm);
    let (delta_tx, delta_rx) = mpsc::channel(LLM_DELTA_QUEUE_CAPACITY);

    let task = tokio::spawn(async move { llm.stream_text(request, delta_tx, task_cancel).await });

    *active_llm = Some(ActiveLlmTurn {
        turn_id,
        started_at: Instant::now(),
        first_token_emitted: false,
        accumulated_text: String::new(),
        latest_usage: None,
        cancel: turn_cancel,
        delta_rx,
        task,
    });
}

async fn cancel_active_turn(
    turn: ActiveLlmTurn,
    event_tx: &mpsc::Sender<LiveEvent>,
    cancelled_llm_tasks: &mut Vec<JoinHandle<Result<TextGenerationOutput>>>,
) {
    turn.cancel.cancel();
    drop(turn.delta_rx);
    cancelled_llm_tasks.push(turn.task);
    let _ = event_tx
        .send(LiveEvent::Interrupted {
            turn_id: Some(turn.turn_id),
        })
        .await;
}

/// Finalize an LLM turn after its delta stream closes.
/// Returns `true` if the session must hard-stop immediately (401/403/429/quota/non-recoverable).
async fn finalize_llm_turn(
    turn: ActiveLlmTurn,
    config: &HybridSessionConfig,
    context: &mut ConversationContextManager,
    usage: &mut UsageSnapshot,
    paused: bool,
    fsm: &mut SessionFsm,
    event_tx: &mpsc::Sender<LiveEvent>,
) -> bool {
    let task_res = match turn.task.await {
        Ok(res) => res,
        Err(join_err) => Err(EchoError::Internal {
            message: format!("Hybrid LLM task failed unexpectedly: {join_err}"),
        }),
    };

    match task_res {
        Ok(output) => {
            let full_text = if !turn.accumulated_text.is_empty() {
                turn.accumulated_text
            } else {
                if !output.full_text.is_empty() {
                    if !paused {
                        fsm.transition(SessionState::Responding, None, event_tx)
                            .await;
                    }
                    let _ = event_tx
                        .send(LiveEvent::OutputTranscriptDelta {
                            turn_id: turn.turn_id.clone(),
                            delta: output.full_text.clone(),
                        })
                        .await;
                }
                output.full_text
            };

            context.record_assistant_reply(&full_text, now_unix_ms());

            let _ = event_tx
                .send(LiveEvent::OutputTurnComplete {
                    turn_id: turn.turn_id,
                    full_text,
                })
                .await;

            usage.requests_count = usage.requests_count.saturating_add(1);
            if let Some(meta) = output.usage.or(turn.latest_usage) {
                usage.prompt_tokens = usage.prompt_tokens.saturating_add(meta.prompt_tokens);
                usage.response_tokens = usage.response_tokens.saturating_add(meta.response_tokens);
                usage.total_tokens = usage.total_tokens.saturating_add(meta.total_tokens);
                if let Some(cost) = meta.estimated_cost_usd {
                    usage.estimated_cost_usd += cost;
                }
                usage.is_local_estimate = meta.is_local_estimate;
            }
            // Strict privacy accounting: hybrid pipeline never uploads raw audio or images.
            usage.audio_seconds_sent = 0;
            usage.image_frames_sent = 0;

            let _ = event_tx
                .send(LiveEvent::UsageUpdate {
                    snapshot: usage.clone(),
                })
                .await;

            if config.settings.usage_limits.stop_on_limit
                && config.settings.usage_limits.max_daily_requests > 0
                && usage.requests_count
                    >= u64::from(config.settings.usage_limits.max_daily_requests)
            {
                let err = EchoError::QuotaExhausted {
                    message: format!(
                        "Daily request limit ({}) reached.",
                        config.settings.usage_limits.max_daily_requests
                    ),
                };
                let _ = event_tx
                    .send(LiveEvent::Error {
                        error: err.to_payload(),
                    })
                    .await;
                fsm.transition(
                    SessionState::QuotaExceeded,
                    Some("Daily request limit reached".into()),
                    event_tx,
                )
                .await;
                return true;
            }

            if !paused {
                fsm.transition(SessionState::Listening, None, event_tx)
                    .await;
            }
            false
        }
        Err(err) => {
            if turn.cancel.is_cancelled() {
                return false;
            }

            match err {
                // Hard stop on 401/403 authentication errors — ZERO retries.
                EchoError::Authentication { .. } => {
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(SessionState::Error, Some(err.to_string()), event_tx)
                        .await;
                    true
                }
                // Hard stop on 429 rate-limit / quota exhaustion — ZERO retries.
                EchoError::QuotaExhausted { .. } | EchoError::RateLimited { .. } => {
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(SessionState::QuotaExceeded, Some(err.to_string()), event_tx)
                        .await;
                    true
                }
                // Hard stop on billing safety policy block — ZERO retries.
                EchoError::BillingBlocked { .. } => {
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: err.to_payload(),
                        })
                        .await;
                    fsm.transition(SessionState::Error, Some(err.to_string()), event_tx)
                        .await;
                    true
                }
                // Transient recoverable errors warn and return to Listening without retry loops.
                other if other.recoverable() => {
                    warn!("Transient hybrid LLM error (no auto-retry): {other}");
                    let _ = event_tx
                        .send(LiveEvent::Warning {
                            code: "LLM_TRANSIENT_ERROR".to_string(),
                            message: other.to_string(),
                        })
                        .await;
                    if !paused {
                        fsm.transition(SessionState::Listening, None, event_tx)
                            .await;
                    }
                    false
                }
                // Any other non-recoverable error hard-stops the session.
                other => {
                    let _ = event_tx
                        .send(LiveEvent::Error {
                            error: other.to_payload(),
                        })
                        .await;
                    fsm.transition(SessionState::Error, Some(other.to_string()), event_tx)
                        .await;
                    true
                }
            }
        }
    }
}

/// Build a strictly text-only [`TextGenerationRequest`] from system prompt and bounded rolling context.
///
/// Privacy guarantee: EVERY part in the resulting request is guaranteed to be [`ChatPart::Text`];
/// zero audio bytes and zero images are ever attached.
fn build_text_only_request(
    config: &HybridSessionConfig,
    system_prompt: &str,
    context: &ConversationContextManager,
) -> TextGenerationRequest {
    let mut messages = coalesce_text_messages(context.build_chat_messages());
    if messages.last().is_none_or(|msg| msg.role != ChatRole::User) {
        messages.push(ChatMessage::text(ChatRole::User, DEFAULT_ANSWER_NOW_PROMPT));
    }

    TextGenerationRequest {
        model: config.llm_model.clone(),
        system_instruction: Some(system_prompt.to_string()),
        messages,
        temperature: config.llm_temperature,
        max_output_tokens: config.llm_max_output_tokens,
    }
}

/// Sanitize and normalize chat messages for universal multi-provider compatibility:
/// 1. Strips any non-text parts (defense-in-depth strict privacy invariant).
/// 2. Coalesces consecutive messages sharing the same role (required by Anthropic & Gemini).
/// 3. Drops any leading orphan `Assistant` turns caused by rolling window eviction.
fn coalesce_text_messages(raw_messages: Vec<ChatMessage>) -> Vec<ChatMessage> {
    let mut out: Vec<(ChatRole, String)> = Vec::with_capacity(raw_messages.len());

    for msg in raw_messages {
        if msg.role == ChatRole::System {
            continue;
        }
        let text = msg
            .parts
            .into_iter()
            .filter_map(|part| match part {
                ChatPart::Text(t) => {
                    let trimmed = t.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                }
                ChatPart::ImageBase64 { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n");

        if text.is_empty() {
            continue;
        }

        if let Some((last_role, last_text)) = out.last_mut()
            && *last_role == msg.role
        {
            last_text.push('\n');
            last_text.push_str(&text);
            continue;
        }
        out.push((msg.role, text));
    }

    while out
        .first()
        .is_some_and(|(role, _)| *role == ChatRole::Assistant)
    {
        out.remove(0);
    }

    out.into_iter()
        .map(|(role, text)| ChatMessage::text(role, text))
        .collect()
}

fn resolve_stt_language_hint(settings: &AppSettings) -> Option<String> {
    let trimmed = settings.local_stt.language.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn now_unix_ms() -> i64 {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use echo_core::{
        AiProvider, ProviderCapabilities, ProviderHealth, ProviderHealthStatus, ProviderKind,
        VadSettings,
    };
    use local_stt::{MockLocalStt, MockSttResponse};
    use std::collections::VecDeque;
    use std::f32::consts::TAU;
    use std::sync::Mutex;

    #[derive(Clone)]
    enum MockLlmBehavior {
        StreamChunks {
            chunks: Vec<String>,
            delay_per_chunk_ms: u64,
            usage: UsageMetadata,
        },
        Error(fn() -> EchoError),
    }

    struct MockTextLlm {
        behaviors: Mutex<VecDeque<MockLlmBehavior>>,
        fallback: MockLlmBehavior,
        received_requests: Mutex<Vec<TextGenerationRequest>>,
        cancelled_count: Mutex<usize>,
    }

    impl MockTextLlm {
        fn fixed_stream(chunks: Vec<&str>) -> Self {
            Self {
                behaviors: Mutex::new(VecDeque::new()),
                fallback: MockLlmBehavior::StreamChunks {
                    chunks: chunks.into_iter().map(str::to_string).collect(),
                    delay_per_chunk_ms: 0,
                    usage: UsageMetadata {
                        prompt_tokens: 42,
                        response_tokens: 18,
                        total_tokens: 60,
                        estimated_cost_usd: Some(0.0),
                        is_local_estimate: true,
                    },
                },
                received_requests: Mutex::new(Vec::new()),
                cancelled_count: Mutex::new(0),
            }
        }

        fn from_behaviors(behaviors: Vec<MockLlmBehavior>) -> Self {
            Self {
                behaviors: Mutex::new(behaviors.into()),
                fallback: MockLlmBehavior::StreamChunks {
                    chunks: vec!["fallback".to_string()],
                    delay_per_chunk_ms: 0,
                    usage: UsageMetadata::default(),
                },
                received_requests: Mutex::new(Vec::new()),
                cancelled_count: Mutex::new(0),
            }
        }

        fn failing(factory: fn() -> EchoError) -> Self {
            Self {
                behaviors: Mutex::new(VecDeque::new()),
                fallback: MockLlmBehavior::Error(factory),
                received_requests: Mutex::new(Vec::new()),
                cancelled_count: Mutex::new(0),
            }
        }

        fn call_count(&self) -> usize {
            self.received_requests.lock().expect("lock").len()
        }

        fn requests(&self) -> Vec<TextGenerationRequest> {
            self.received_requests.lock().expect("lock").clone()
        }

        fn cancelled_count(&self) -> usize {
            *self.cancelled_count.lock().expect("lock")
        }
    }

    #[async_trait]
    impl AiProvider for MockTextLlm {
        fn id(&self) -> &str {
            "mock-llm"
        }

        fn kind(&self) -> ProviderKind {
            ProviderKind::OpenAiCompatible
        }

        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities::for_kind(ProviderKind::OpenAiCompatible)
        }

        async fn health_check(&self) -> Result<ProviderHealth> {
            Ok(ProviderHealth {
                provider_id: self.id().to_string(),
                status: ProviderHealthStatus::Healthy,
                latency_ms: Some(1),
                message: "ok".to_string(),
                checked_at: 0,
            })
        }
    }

    #[async_trait]
    impl TextGenerationProvider for MockTextLlm {
        async fn generate_text(
            &self,
            request: TextGenerationRequest,
            cancel: CancellationToken,
        ) -> Result<TextGenerationOutput> {
            let (tx, _rx) = mpsc::channel(16);
            self.stream_text(request, tx, cancel).await
        }

        async fn stream_text(
            &self,
            request: TextGenerationRequest,
            delta_tx: mpsc::Sender<StreamingResponse>,
            cancel: CancellationToken,
        ) -> Result<TextGenerationOutput> {
            self.received_requests.lock().expect("lock").push(request);
            let behavior = self
                .behaviors
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or_else(|| self.fallback.clone());

            match behavior {
                MockLlmBehavior::Error(factory) => Err(factory()),
                MockLlmBehavior::StreamChunks {
                    chunks,
                    delay_per_chunk_ms,
                    usage,
                } => {
                    let mut full = String::new();
                    for chunk in chunks {
                        if delay_per_chunk_ms > 0 {
                            tokio::select! {
                                biased;
                                _ = cancel.cancelled() => {
                                    *self.cancelled_count.lock().expect("lock") += 1;
                                    return Err(EchoError::Network {
                                        message: "cancelled".into(),
                                        recoverable: true,
                                    });
                                }
                                _ = tokio::time::sleep(Duration::from_millis(delay_per_chunk_ms)) => {}
                            }
                        } else if cancel.is_cancelled() {
                            *self.cancelled_count.lock().expect("lock") += 1;
                            return Err(EchoError::Network {
                                message: "cancelled".into(),
                                recoverable: true,
                            });
                        }

                        full.push_str(&chunk);
                        let _ = delta_tx
                            .send(StreamingResponse {
                                delta: chunk,
                                usage: None,
                                finish_reason: None,
                            })
                            .await;
                    }
                    Ok(TextGenerationOutput {
                        full_text: full,
                        usage: Some(usage),
                    })
                }
            }
        }
    }

    struct NonLocalStt;

    #[async_trait]
    impl SpeechToTextProvider for NonLocalStt {
        fn engine_id(&self) -> &str {
            "cloud_stt"
        }

        fn is_local(&self) -> bool {
            false
        }

        async fn transcribe_pcm16(
            &self,
            _pcm_i16: &[i16],
            _sample_rate: u32,
            _language_hint: Option<&str>,
            _cancel: CancellationToken,
        ) -> Result<SpeechTranscription> {
            unreachable!("non-local STT must never be called in hybrid pipeline")
        }
    }

    fn make_tone_frame(ms: u32, freq_hz: f32, amplitude: f32, timestamp_ms: u64) -> AudioFrame {
        let len = ((ms as u64 * u64::from(VAD_SAMPLE_RATE)) / 1000) as usize;
        let pcm_i16: Vec<i16> = (0..len)
            .map(|i| {
                let t = i as f32 / VAD_SAMPLE_RATE as f32;
                let s = (TAU * freq_hz * t).sin() * amplitude * 32_767.0;
                s.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
            })
            .collect();
        let (rms, peak) = compute_rms_peak_i16(&pcm_i16);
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

    async fn push_speech_burst(audio_tx: &mpsc::Sender<AudioFrame>, start_ms: u64) -> u64 {
        let mut ts = start_ms;
        // 400 ms speech burst
        for _ in 0..10 {
            audio_tx
                .send(make_tone_frame(40, 440.0, 0.30, ts))
                .await
                .unwrap();
            ts += 40;
        }
        // 400 ms trailing silence (> configured 200 ms hangover)
        for _ in 0..10 {
            audio_tx.send(make_silence_frame(40, ts)).await.unwrap();
            ts += 40;
        }
        ts
    }

    fn fast_hybrid_settings(mode: AppMode) -> AppSettings {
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

    #[tokio::test]
    async fn hybrid_auto_answer_full_pipeline_and_strict_text_only_privacy() {
        let stt = Arc::new(MockLocalStt::fixed(
            "What is the capital of France?",
            Some("en"),
        ));
        let llm = Arc::new(MockTextLlm::fixed_stream(vec!["Paris ", "is the capital."]));

        let settings = fast_hybrid_settings(AppMode::AutoAnswer);
        let cfg = HybridSessionConfig::new(settings, stt.clone(), llm.clone(), "gpt-4o-mini")
            .with_workspace_summary(Some("Geography reference notes".into()));

        let (audio_tx, audio_rx) = mpsc::channel(64);
        let (event_tx, mut event_rx) = mpsc::channel(128);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        let _ = push_speech_burst(&audio_tx, 1_000).await;

        let mut saw_audio_level = false;
        let mut saw_input_transcript = false;
        let mut saw_question_detected = false;
        let mut saw_processing = false;
        let mut saw_responding = false;
        let mut saw_deltas = String::new();
        let mut saw_turn_complete = None;
        let mut saw_usage = None;
        let mut returned_to_listening = false;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
            else {
                break;
            };
            match ev {
                LiveEvent::AudioLevel { .. } => saw_audio_level = true,
                LiveEvent::InputTranscript { text, is_final, .. } => {
                    assert!(is_final);
                    assert_eq!(text, "What is the capital of France?");
                    saw_input_transcript = true;
                }
                LiveEvent::QuestionDetected { question, .. } => {
                    assert_eq!(question, "What is the capital of France?");
                    saw_question_detected = true;
                }
                LiveEvent::StateChanged { state, .. } => match state {
                    SessionState::Processing => saw_processing = true,
                    SessionState::Responding => saw_responding = true,
                    SessionState::Listening if saw_turn_complete.is_some() => {
                        returned_to_listening = true;
                        break;
                    }
                    _ => {}
                },
                LiveEvent::OutputTranscriptDelta { delta, .. } => saw_deltas.push_str(&delta),
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    saw_turn_complete = Some(full_text);
                }
                LiveEvent::UsageUpdate { snapshot } => {
                    saw_usage = Some(snapshot);
                }
                _ => {}
            }
        }

        handle.stop().await;

        assert!(saw_audio_level);
        assert!(saw_input_transcript);
        assert!(saw_question_detected);
        assert!(saw_processing);
        assert!(saw_responding);
        assert_eq!(saw_deltas, "Paris is the capital.");
        assert_eq!(saw_turn_complete.as_deref(), Some("Paris is the capital."));
        assert!(returned_to_listening);

        let snapshot = saw_usage.expect("UsageUpdate must be emitted");
        assert_eq!(snapshot.requests_count, 1);
        assert_eq!(snapshot.total_tokens, 60);
        assert_eq!(snapshot.audio_seconds_sent, 0);
        assert_eq!(snapshot.image_frames_sent, 0);

        // Strict privacy assertion: LLM request contains ONLY text parts and includes workspace summary.
        let reqs = llm.requests();
        assert_eq!(reqs.len(), 1);
        assert!(
            reqs[0]
                .system_instruction
                .as_deref()
                .unwrap_or_default()
                .contains("Geography reference notes")
        );
        for msg in &reqs[0].messages {
            for part in &msg.parts {
                assert!(
                    matches!(part, ChatPart::Text(_)),
                    "strict privacy violation: non-text part found in LLM request"
                );
            }
        }
    }

    #[tokio::test]
    async fn live_transcription_mode_never_invokes_llm() {
        let stt = Arc::new(MockLocalStt::fixed(
            "How does Rust borrow checking work?",
            Some("en"),
        ));
        let llm = Arc::new(MockTextLlm::fixed_stream(vec!["Should never be called"]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::LiveTranscription),
            stt.clone(),
            llm.clone(),
            "gpt-4o-mini",
        );

        let (audio_tx, audio_rx) = mpsc::channel(64);
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        let _ = push_speech_burst(&audio_tx, 1_000).await;

        let mut got_transcript = false;
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(500), event_rx.recv()).await
        {
            if let LiveEvent::InputTranscript { text, .. } = ev {
                assert_eq!(text, "How does Rust borrow checking work?");
                got_transcript = true;
                break;
            }
        }

        // Even explicit AnswerNow / SendText must NOT invoke LLM in LiveTranscription mode.
        assert!(handle.answer_now(None).await);
        assert!(handle.send_text("Tell me anyway".into()).await);
        tokio::time::sleep(Duration::from_millis(100)).await;

        handle.stop().await;

        assert!(got_transcript);
        assert_eq!(stt.call_count(), 1);
        assert_eq!(
            llm.call_count(),
            0,
            "LiveTranscription mode must NEVER invoke TextGenerationProvider"
        );
    }

    #[tokio::test]
    async fn manual_answer_mode_buffers_context_until_answer_now() {
        let stt = Arc::new(MockLocalStt::fixed(
            "Explain Tokio work stealing?",
            Some("en"),
        ));
        let llm = Arc::new(MockTextLlm::fixed_stream(vec![
            "Work stealing balances tasks.",
        ]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::ManualAnswer),
            stt.clone(),
            llm.clone(),
            "claude-sonnet-4-5",
        );

        let (audio_tx, audio_rx) = mpsc::channel(64);
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        let _ = push_speech_burst(&audio_tx, 1_000).await;

        let mut got_transcript = false;
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(500), event_rx.recv()).await
        {
            if let LiveEvent::InputTranscript { text, .. } = ev {
                assert_eq!(text, "Explain Tokio work stealing?");
                got_transcript = true;
                break;
            }
        }
        assert!(got_transcript);
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(
            llm.call_count(),
            0,
            "ManualAnswer must NOT auto-invoke LLM before AnswerNow"
        );

        assert!(handle.answer_now(None).await);

        let mut completed = None;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if let LiveEvent::OutputTurnComplete { full_text, .. } = ev {
                completed = Some(full_text);
                break;
            }
        }

        handle.stop().await;

        assert_eq!(completed.as_deref(), Some("Work stealing balances tasks."));
        assert_eq!(llm.call_count(), 1);
        let reqs = llm.requests();
        assert!(matches!(
            &reqs[0].messages[0].parts[0],
            ChatPart::Text(t) if t.contains("Explain Tokio work stealing?")
        ));
    }

    #[tokio::test]
    async fn mid_stream_cancellation_interrupts_stale_turn_and_keeps_session_alive() {
        let stt = Arc::new(MockLocalStt::fixed("", None::<String>));
        let llm = Arc::new(MockTextLlm::from_behaviors(vec![
            MockLlmBehavior::StreamChunks {
                chunks: vec![
                    "Slow-1 ".into(),
                    "Slow-2 ".into(),
                    "Slow-3 ".into(),
                    "Slow-4".into(),
                ],
                delay_per_chunk_ms: 80,
                usage: UsageMetadata::default(),
            },
            MockLlmBehavior::StreamChunks {
                chunks: vec!["Fast replacement answer.".into()],
                delay_per_chunk_ms: 0,
                usage: UsageMetadata {
                    prompt_tokens: 10,
                    response_tokens: 5,
                    total_tokens: 15,
                    estimated_cost_usd: None,
                    is_local_estimate: true,
                },
            },
        ]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::AutoAnswer),
            stt,
            llm.clone(),
            "gpt-4o-mini",
        );

        let (_audio_tx, audio_rx) = mpsc::channel(16);
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        assert!(handle.send_text("First slow question?".into()).await);

        // Wait for the first delta of the slow turn, then interrupt with a new SendText.
        let mut first_turn_id = None;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if let LiveEvent::OutputTranscriptDelta { turn_id, delta } = ev {
                assert_eq!(delta, "Slow-1 ");
                first_turn_id = Some(turn_id);
                break;
            }
        }
        let first_turn_id = first_turn_id.expect("expected first delta from slow stream");

        assert!(handle.send_text("Interrupting question?".into()).await);

        let mut saw_interrupted = false;
        let mut second_complete = None;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            match ev {
                LiveEvent::Interrupted { turn_id } => {
                    assert_eq!(turn_id.as_deref(), Some(first_turn_id.as_str()));
                    saw_interrupted = true;
                }
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    second_complete = Some(full_text);
                    break;
                }
                _ => {}
            }
        }

        handle.stop().await;

        assert!(saw_interrupted, "must emit Interrupted for superseded turn");
        assert_eq!(second_complete.as_deref(), Some("Fast replacement answer."));
        assert_eq!(llm.call_count(), 2);
        assert_eq!(llm.cancelled_count(), 1);
    }

    #[tokio::test]
    async fn hard_stop_on_401_and_429_with_zero_retries() {
        // Case 1: 401/403 Authentication error -> SessionState::Error, 0 retries.
        {
            let stt = Arc::new(MockLocalStt::fixed("", None::<String>));
            let llm = Arc::new(MockTextLlm::failing(|| EchoError::Authentication {
                message: "HTTP 401 Invalid API key".into(),
            }));
            let cfg = HybridSessionConfig::new(
                fast_hybrid_settings(AppMode::AutoAnswer),
                stt,
                llm.clone(),
                "gpt-4o-mini",
            );
            let (_audio_tx, audio_rx) = mpsc::channel(16);
            let (event_tx, mut event_rx) = mpsc::channel(64);
            let cancel = CancellationToken::new();

            let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
            assert!(handle.send_text("Trigger auth error".into()).await);

            let mut terminal_state = None;
            while let Ok(Some(ev)) =
                tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
            {
                if let LiveEvent::StateChanged { state, .. } = ev
                    && matches!(state, SessionState::Error | SessionState::QuotaExceeded)
                {
                    terminal_state = Some(state);
                    break;
                }
            }
            handle.stop().await;

            assert_eq!(terminal_state, Some(SessionState::Error));
            assert_eq!(llm.call_count(), 1, "401 must hard-stop with zero retries");
        }

        // Case 2: 429 RateLimited -> SessionState::QuotaExceeded, 0 retries.
        {
            let stt = Arc::new(MockLocalStt::fixed("", None::<String>));
            let llm = Arc::new(MockTextLlm::failing(|| EchoError::RateLimited {
                message: "HTTP 429 Too Many Requests".into(),
                retry_after_ms: Some(1_000),
            }));
            let cfg = HybridSessionConfig::new(
                fast_hybrid_settings(AppMode::AutoAnswer),
                stt,
                llm.clone(),
                "gpt-4o-mini",
            );
            let (_audio_tx, audio_rx) = mpsc::channel(16);
            let (event_tx, mut event_rx) = mpsc::channel(64);
            let cancel = CancellationToken::new();

            let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
            assert!(handle.send_text("Trigger 429".into()).await);

            let mut terminal_state = None;
            while let Ok(Some(ev)) =
                tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
            {
                if let LiveEvent::StateChanged { state, .. } = ev
                    && matches!(state, SessionState::Error | SessionState::QuotaExceeded)
                {
                    terminal_state = Some(state);
                    break;
                }
            }
            handle.stop().await;

            assert_eq!(terminal_state, Some(SessionState::QuotaExceeded));
            assert_eq!(llm.call_count(), 1, "429 must hard-stop with zero retries");
        }
    }

    #[tokio::test]
    async fn pause_suppresses_vad_and_clear_context_resets_history() {
        let stt = Arc::new(MockLocalStt::from_responses(vec![
            MockSttResponse::Transcript {
                text: "Remember the secret word banana.".into(),
                language: Some("en".into()),
            },
        ]));
        let llm = Arc::new(MockTextLlm::fixed_stream(vec!["OK"]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::ManualAnswer),
            stt.clone(),
            llm.clone(),
            "gpt-4o-mini",
        );

        let (audio_tx, audio_rx) = mpsc::channel(64);
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);

        // Pause first; audio pushed while paused must NOT trigger STT.
        assert!(handle.pause().await);
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(500), event_rx.recv()).await
        {
            if matches!(
                ev,
                LiveEvent::StateChanged {
                    state: SessionState::Paused,
                    ..
                }
            ) {
                break;
            }
        }
        let ts = push_speech_burst(&audio_tx, 1_000).await;
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(stt.call_count(), 0, "paused session must not run STT");

        // Resume, capture a statement, then ClearContext before SendText.
        assert!(handle.resume().await);
        let _ = push_speech_burst(&audio_tx, ts + 200).await;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if matches!(ev, LiveEvent::InputTranscript { .. }) {
                break;
            }
        }
        assert_eq!(stt.call_count(), 1);

        assert!(handle.clear_context().await);
        assert!(handle.send_text("Fresh question only?".into()).await);
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if matches!(ev, LiveEvent::OutputTurnComplete { .. }) {
                break;
            }
        }

        handle.stop().await;

        let reqs = llm.requests();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].messages.len(), 1);
        assert!(matches!(
            &reqs[0].messages[0].parts[0],
            ChatPart::Text(t) if t == "Fresh question only?"
        ));
    }

    #[tokio::test]
    async fn rejects_non_local_stt_provider() {
        let stt = Arc::new(NonLocalStt);
        let llm = Arc::new(MockTextLlm::fixed_stream(vec!["unused"]));
        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::AutoAnswer),
            stt,
            llm.clone(),
            "gpt-4o-mini",
        );

        let (_audio_tx, audio_rx) = mpsc::channel(8);
        let (event_tx, mut event_rx) = mpsc::channel(16);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);

        let mut saw_error_state = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if matches!(
                ev,
                LiveEvent::StateChanged {
                    state: SessionState::Error,
                    ..
                }
            ) {
                saw_error_state = true;
                break;
            }
        }
        handle.stop().await;

        assert!(saw_error_state);
        assert_eq!(llm.call_count(), 0);
    }

    #[tokio::test]
    async fn statement_stays_context_only_and_duplicate_question_is_suppressed() {
        let stt = Arc::new(MockLocalStt::from_responses(vec![
            MockSttResponse::Transcript {
                text: "We are deploying Echo on Ubuntu 24.".into(),
                language: Some("en".into()),
            },
            MockSttResponse::Transcript {
                text: "What OS are we deploying on?".into(),
                language: Some("en".into()),
            },
            MockSttResponse::Transcript {
                text: "What OS are we deploying on?".into(),
                language: Some("en".into()),
            },
        ]));
        let llm = Arc::new(MockTextLlm::fixed_stream(vec!["Ubuntu 24."]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::AutoAnswer),
            stt.clone(),
            llm.clone(),
            "gpt-4o-mini",
        );

        let (audio_tx, audio_rx) = mpsc::channel(128);
        let (event_tx, mut event_rx) = mpsc::channel(128);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);

        let ts = push_speech_burst(&audio_tx, 1_000).await;
        let ts = push_speech_burst(&audio_tx, ts + 200).await;
        let _ = push_speech_burst(&audio_tx, ts + 200).await;

        let mut transcripts = Vec::new();
        let mut completions = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(250), event_rx.recv()).await {
                Ok(Some(LiveEvent::InputTranscript { text, .. })) => transcripts.push(text),
                Ok(Some(LiveEvent::OutputTurnComplete { full_text, .. })) => {
                    completions.push(full_text);
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => {
                    if transcripts.len() >= 3 && !completions.is_empty() {
                        break;
                    }
                }
            }
        }

        handle.stop().await;

        assert_eq!(transcripts.len(), 3);
        assert_eq!(completions, vec!["Ubuntu 24.".to_string()]);
        assert_eq!(
            llm.call_count(),
            1,
            "statement must stay context-only and repeat question must be deduplicated"
        );
        let reqs = llm.requests();
        assert!(matches!(
            &reqs[0].messages[0].parts[0],
            ChatPart::Text(t)
                if t.contains("We are deploying Echo on Ubuntu 24.")
                    && t.contains("What OS are we deploying on?")
        ));
    }

    #[test]
    fn coalesce_text_messages_strips_images_and_leading_assistant() {
        let raw = vec![
            ChatMessage::text(ChatRole::Assistant, "Orphan reply"),
            ChatMessage::text(ChatRole::User, "First sentence."),
            ChatMessage {
                role: ChatRole::User,
                parts: vec![
                    ChatPart::Text("Second question?".into()),
                    ChatPart::ImageBase64 {
                        mime_type: "image/jpeg".into(),
                        data: "AAAA".into(),
                    },
                ],
            },
            ChatMessage::text(ChatRole::Assistant, "Answer."),
        ];

        let coalesced = coalesce_text_messages(raw);
        assert_eq!(coalesced.len(), 2);
        assert_eq!(coalesced[0].role, ChatRole::User);
        assert_eq!(
            coalesced[0].parts,
            vec![ChatPart::Text("First sentence.\nSecond question?".into())]
        );
        assert_eq!(coalesced[1].role, ChatRole::Assistant);
        assert_eq!(coalesced[1].parts, vec![ChatPart::Text("Answer.".into())]);
    }

    #[tokio::test]
    async fn resume_during_active_llm_turn_transitions_to_responding_and_completes() {
        let stt = Arc::new(MockLocalStt::fixed("", None::<String>));
        let llm = Arc::new(MockTextLlm::from_behaviors(vec![
            MockLlmBehavior::StreamChunks {
                chunks: vec![
                    "Part-1 ".into(),
                    "Part-2 ".into(),
                    "Part-3 ".into(),
                    "Part-4".into(),
                ],
                delay_per_chunk_ms: 80,
                usage: UsageMetadata {
                    prompt_tokens: 8,
                    response_tokens: 4,
                    total_tokens: 12,
                    estimated_cost_usd: None,
                    is_local_estimate: true,
                },
            },
        ]));

        let cfg = HybridSessionConfig::new(
            fast_hybrid_settings(AppMode::AutoAnswer),
            stt,
            llm,
            "gpt-4o-mini",
        );

        let (_audio_tx, audio_rx) = mpsc::channel(16);
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();

        let handle = HybridSessionManager::start(cfg, audio_rx, event_tx, cancel);
        assert!(handle.send_text("Long streaming question?".into()).await);

        // Wait until first delta arrives (first_token_emitted = true, state = Responding).
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if let LiveEvent::OutputTranscriptDelta { delta, .. } = ev {
                assert_eq!(delta, "Part-1 ");
                break;
            }
        }

        // Pause mid-stream, confirm Paused, then immediately Resume while active_llm is still streaming.
        assert!(handle.pause().await);
        let mut saw_paused = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), event_rx.recv()).await
        {
            if matches!(
                ev,
                LiveEvent::StateChanged {
                    state: SessionState::Paused,
                    ..
                }
            ) {
                saw_paused = true;
                break;
            }
        }
        assert!(saw_paused, "expected Paused state transition");

        assert!(handle.resume().await);
        let mut saw_resumed_responding = false;
        let mut completed = None;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(3), event_rx.recv()).await
        {
            match ev {
                LiveEvent::StateChanged {
                    state: SessionState::Responding,
                    ..
                } => {
                    saw_resumed_responding = true;
                }
                LiveEvent::OutputTurnComplete { full_text, .. } => {
                    completed = Some(full_text);
                    break;
                }
                _ => {}
            }
        }

        handle.stop().await;
        assert!(
            saw_resumed_responding,
            "resuming an active streaming LLM turn must transition Paused -> Responding"
        );
        assert_eq!(completed.as_deref(), Some("Part-1 Part-2 Part-3 Part-4"));
    }
}
