# Hybrid Intelligence Mode (`v0.3.0`)

**Hybrid Mode** (`ProcessingMode::Hybrid`) separates **speech recognition** from **AI reasoning**:
- **On-Device:** Audio capture, two-stage Voice Activity Detection (`SpeechSegmenter`), and Whisper speech-to-text (`WhisperServerStt` or `WhisperCliStt`) run strictly on your machine.
- **Configured LLM:** Only sanitized text transcripts and bounded rolling conversation context are sent to your configured `TextGenerationProvider` (cloud or local-compatible).

> [!NOTE]
> **Verification & Requirements:** The end-to-end Hybrid pipeline is verified with offline mock loopback `whisper-server` + LLM integration tests (`tests/mock-server/tests/hybrid_pipeline_tests.rs`). Live use requires a user-installed `whisper-server` or `whisper-cli` binary and a GGML `.bin` model (see [`docs/LOCAL_STT.md`](./LOCAL_STT.md)).

---

## 1. Step-by-Step Hybrid Pipeline

```mermaid
flowchart LR
    A["System Audio / Mic\n(audio-windows / audio-linux)"] --> B["audio-engine\n(16 kHz Mono PCM16)"]
    B --> C["SpeechSegmenter VAD\n(RMS + ZCR, Pre-roll, Max Utterance Cap)"]
    C -->|UtteranceReady| D["Local SpeechToTextProvider\n(whisper-server 127.0.0.1:8178 or whisper-cli)"]
    D --> E["sanitize_whisper_transcript\n(Strip BLANK_AUDIO / silence tags)"]
    E --> F["LiveEvent::InputTranscript\n(UI & #overlay)"]
    E --> G["QuestionDetector (EN / UK / RU)\n& ConversationContextManager"]
    G -->|Mode & Debounce/Dedup Gate| H["TextGenerationProvider\n(Gemini / OpenAI / Anthropic / OpenRouter / Groq / DeepSeek / Compatible)"]
    H -->|SSE Stream| I["LiveEvent::OutputTranscriptDelta\n& OutputTurnComplete"]
```

1. **Audio Capture & Normalization:** `audio-windows` / `audio-linux` + `audio-engine` deliver 16 kHz mono PCM16 `AudioFrame`s and emit 25 Hz (`40 ms`) audio level metering.
2. **Two-Stage VAD Segmentation:** `SpeechSegmenter` buffers a bounded `pre_roll_ms` (`300 ms`), detects speech onset, tolerates brief pauses (`silence_duration_ms = 700 ms`), caps long monologues (`max_utterance_ms = 15000 ms`), and emits `VadEvent::UtteranceReady`.
3. **Local Whisper Transcription:** `HybridSessionManager` enqueues the bounded utterance (queue capacity `8`) to `WhisperServerStt` (loopback `POST /inference`) or `WhisperCliStt`.
4. **Sanitization & Transcript Emission:** `sanitize_whisper_transcript` strips Whisper noise/silence markers (`[BLANK_AUDIO]`, `(silence)`, `[music]`, `♪`, etc.). Non-empty text is immediately emitted via `LiveEvent::InputTranscript`.
5. **Multilingual Question Detection & Context Management:**
   - `QuestionDetector` (`crates/local-stt/src/context.rs`) classifies utterances (`Question`, `HelpRequest`, `Statement`, `Ignore`) across **English (`EN`)**, **Ukrainian (`UK`)**, and **Russian (`RU`)**—detecting both explicit `?` punctuation and spoken interrogatives / help requests (e.g., *"what is..."*, *"як працює..."*, *"поясни..."*, *"что такое..."*, *"объясни..."*).
   - `ConversationContextManager` maintains a bounded rolling window (`local_stt.context_window_turns`, default `12` turns / `16,000` chars), applies a trailing debounce (`local_stt.question_debounce_ms`, default `900 ms`), and deduplicates repeated questions within a `30 s` window.
6. **LLM Streaming:** When triggered, `HybridSessionManager` emits `LiveEvent::QuestionDetected` and streams the response from `TextGenerationProvider` via `LiveEvent::OutputTranscriptDelta` and `LiveEvent::OutputTurnComplete`.

---

## 2. Operating Mode Behavior in Hybrid Mode

`HybridSessionManager` (`crates/session-manager/src/hybrid.rs`) enforces distinct LLM triggering rules per `AppMode`:

| `AppMode` | Local STT | Context Recording | When `TextGenerationProvider` Is Called |
| :--- | :--- | :--- | :--- |
| **`LiveTranscription`** | Active | Local only | **Never (`0` LLM calls).** Ideal for pure local captions/notes with zero cloud text transmission. |
| **`ManualAnswer`** | Active | Local rolling window | **Only on explicit `AnswerNow`** (hotkey or button) or `SendText`. |
| **`TextAssistant`** | Active (if audio running) | Local rolling window | **Only on explicit `AnswerNow` or `SendText`.** |
| **`AutoAnswer`** | Active | Local rolling window | Automatically on debounced, deduplicated `Question` / `HelpRequest` detection (or `AnswerNow`). |
| **`MeetingAssistant`** | Active | Local rolling window | Automatically on debounced, deduplicated `Question` / `HelpRequest` detection (or `AnswerNow`). |
| **`StudyAssistant`** | Active | Local rolling window | Automatically on debounced, deduplicated `Question` / `HelpRequest` detection (or `AnswerNow`). |
| **`Translation`** | Active | Local rolling window | Automatically on debounced, deduplicated triggers (or `AnswerNow`). |
| **`ScreenAssistant`** | Active | Local rolling window | Automatically on debounced, deduplicated triggers (or `AnswerNow`). |

---

## 3. Cancellation & Session Controls

`HybridSessionManager` supports responsive cooperative cancellation via `tokio_util::sync::CancellationToken`:
- **Preemption on New Question / `AnswerNow`:** If an LLM response is still streaming when a new question triggers or the user presses **Answer Now**, `cancel_active_turn` cancels the previous turn's `CancellationToken` immediately so stale answers do not overwrite newer context.
- **Session Controls (`HybridCommand`):**
  - `Pause` / `Resume`: Pauses/resumes audio ingestion and VAD without tearing down the session.
  - `ClearContext`: Resets `ConversationContextManager` rolling history and deduplication state.
  - `Stop`: Cancels the root `CancellationToken`, drains/aborts in-flight STT and LLM tasks, and transitions cleanly to `Stopped`.

---

## 4. Billing & Usage Separation

Because audio never leaves your machine in Hybrid Mode, usage accounting (`UsageSnapshot` emitted via `LiveEvent::UsageUpdate`) cleanly separates local STT from LLM billing:
- **`audio_seconds_sent` is always `0`:** Local Whisper inference incurs zero audio upload minutes or audio-token charges.
- **`image_frames_sent` is `0` by default:** `local_stt.hybrid_send_images` defaults to `false`.
- **LLM Token & Request Accounting:** `requests_count`, `prompt_tokens`, `response_tokens`, `total_tokens`, and `estimated_cost_usd` track only `TextGenerationProvider` calls.
- **Quota Guardrails:** `QuotaManager` (`FreeOnly` vs `CreditsPaid`), `max_daily_requests`, `max_session_minutes`, and `429` hard stops still apply to the configured `TextGenerationProvider`. In `LiveTranscription` mode, zero LLM requests are made.

---

## 5. Honest Privacy Boundaries

> [!IMPORTANT]
> **What Hybrid Mode Protects—and What It Does Not:**
> - **Protected (100% Local):** Raw microphone/system audio (`16 kHz` PCM16) never leaves your device. `whisper-server` URLs are strictly validated to loopback (`localhost`, `127.0.0.1`, `[::1]`) with redirects disabled. Screen capture frames are **not** attached in Hybrid Mode by default (`hybrid_send_images = false`).
> - **NOT Private Against Cloud LLM Providers:** Local STT does **not** make your text queries private when paired with a cloud LLM. Once speech is transcribed to text, sanitized transcript text and the bounded rolling conversation context (`context_window_turns`) are transmitted to your configured Cloud LLM provider (OpenAI, Anthropic, Gemini REST, Groq, DeepSeek, OpenRouter, etc.) under that provider's privacy policy and terms.
> - **How to Keep Text Local Too:** Use **`LiveTranscription`** mode (`0` LLM calls), or wait for **`v0.4.0` Offline Mode** (local LLM via Ollama / LM Studio / `llama.cpp`).
