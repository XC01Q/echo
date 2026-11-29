# Echo AI — System Architecture

This document is the technical reference for Echo AI's workspace crates, Universal AI Provider Engine, real-time audio and screen pipelines, Tauri 2 IPC layer, persistence migrations, and security boundaries.

---

## 1. High-Level Data Flow

```mermaid
flowchart LR
    subgraph Audio["Audio Capture Layer"]
        W["audio-windows (WASAPI)"]
        L["audio-linux (PipeWire/Pulse)"]
    end
    AE["audio-engine\n(Resample 16 kHz Mono PCM16 + Drop-Oldest Queue)"]
    VAD["local-stt (Hybrid / Offline)\n(SpeechSegmenter VAD + WhisperServer/CLI + QuestionDetector)"]
    SM["session-manager\n(11-State FSM + HybridSessionManager)"]
    LLM["local-llm (Offline)\n(Hardware/Vulkan UMA Probe + GGUF Manager)"]
    AP["ai-providers / gemini-client\n(Live WS + Provider REST/SSE + Strict Loopback)"]
    API["Configured AI Provider\n(Cloud or Local Ollama / LM Studio / llama.cpp)"]
    IPC["src-tauri\n(Channel<LiveEvent> + Scoped emit_to)"]
    UI["React 19 UI & #overlay\n(ProvidersView + LocalModelsView + OfflineLlmPanel + rAF Meter)"]

    W --> AE
    L --> AE
    AE -->|Cloud Mode| SM
    AE -->|Hybrid / Offline Mode| VAD
    VAD -->|Sanitized Text + Context| SM
    LLM --> IPC
    SM --> AP
    AP <--> API
    SM --> IPC
    IPC --> UI
```

Optional Multimodal Screen Pipeline:
```text
Monitor / Window / Region
  -> screen-capture (xcap + resize <= 1280px + JPEG + 32x32 luma diff)
  -> session-manager (realtimeInput.video on Gemini Live WS or VisionProvider REST/SSE)
```

---

## 2. Workspace Crates

Echo AI is organized as a Cargo workspace (`Cargo.toml`) with 14 library crates, 1 offline test server, and 1 Tauri host binary:

| Crate / Package | Path | Responsibility |
| :--- | :--- | :--- |
| `echo-core` | `crates/echo-core` | Shared data contracts, `EchoError` / `ProviderError`, `crates/echo-core/src/provider.rs` (`ProcessingMode`, `ProviderKind`, `PricingTier`, `ProviderCapabilities`, `ProviderConfig`, `AiProvider` traits, `validate_provider_base_url`, `validate_strict_offline_url`), `OfflineAiSettings`, `PerformancePreset`, `LocalLlmEngineStatus`, 11-state `SessionState`, `LiveEvent`, `AppMode`, `AnswerProfile`, `SystemPromptBuilder`. |
| `ai-providers` | `crates/ai-providers` | Universal AI Provider Engine: `ProviderBundle`, `build_provider_bundle`, `build_strict_offline_provider_bundle`, `detect_local_llm_engines`, `GeminiProviderAdapter`, `AnthropicProvider`, `OpenAiCompatibleProvider` (SSE + Ollama `/api/chat` NDJSON), hardened `reqwest` HTTP clients (`redirect::Policy::none()`, `.no_proxy()` on loopback). |
| `audio-engine` | `crates/audio-engine` | Sample format conversion (`f32`/`i24`/`i16`), multi-channel mono downmix, Hann-windowed sinc resampling to 16 kHz, RMS/peak metrics, bounded drop-oldest queue, `CombinedMixer`. |
| `audio-windows` | `crates/audio-windows` | Windows WASAPI loopback, microphone capture, per-process loopback (`ActivateAudioInterfaceAsync`), finite event waits (`wait_for_event(20)`), Bluetooth HFP & USB device detection. |
| `audio-linux` | `crates/audio-linux` | Linux PipeWire/PulseAudio monitor & source capture, `pactl`/`wpctl` node enumeration. |
| `gemini-client` | `crates/gemini-client` | Official `v1beta` WebSocket Live client (`tokio-tungstenite` + `rustls`), REST `models`, `streamGenerateContent` SSE, Files API upload/delete, `SecretString` redaction. |
| `local-stt` | `crates/local-stt` | Pure-Rust two-stage VAD (`SpeechSegmenter`), WAV/multipart encoder, loopback `WhisperServerStt` (`http://127.0.0.1:8178/inference`) & `WhisperCliStt` backends, multilingual (`EN`/`UK`/`RU`) `QuestionDetector`, `ConversationContextManager`, and `WhisperModelCatalog` / `ModelManager`. |
| `local-llm` | `crates/local-llm` | Host CPU/RAM (`sysinfo`) and runtime Vulkan (`ash` `loaded`) hardware profiling, AMD Radeon 780M / UMA memory budget evaluation (`Whisper + LLM + KV <= 60%` RAM, `>= 4 GB` OS headroom), curated GGUF catalog (`LlmModelCatalog`), resumable HuggingFace downloads, and `b"GGUF"`-validated imports (`LlmModelManager`). |
| `session-manager` | `crates/session-manager` | 11-state FSM, `CancellationToken` lifecycle, `goAway` preemptive reconnect with `sessionResumption` handle, `HybridSessionManager` (shared by Hybrid & Offline VAD → local STT → question detection → text LLM), capped exponential backoff + jitter, hard-stop on `429`/auth errors. |
| `quota-manager` | `crates/quota-manager` | `FreeOnly` vs `CreditsPaid` guardrails, `PricingTier` enforcement (`LocalFree`, `VerifiedFreeTier`, `PotentiallyPaid`, `UnknownPricing`), per-provider usage tracking, daily/session/USD thresholds, `is_local_estimate = true`. |
| `secure-storage` | `crates/secure-storage` | Multi-entry `keyring` v3 OS secret store (`windows-native` / `sync-secret-service` + `crypto-rust`), `validate_secret_entry_id` (`1..=64` `[a-zA-Z0-9_-]`), Windows 2560-byte UTF-16LE guard, and `InMemorySecretStore` for tests. |
| `screen-capture` | `crates/screen-capture` | `xcap` monitor/window/region capture (off by default), JPEG compression, `32x32` luma thumbnail diffing. |
| `knowledge-base` | `crates/knowledge-base` | SQLite topic workspaces (`echo_kb.db`), local TXT/MD/Code/DOCX/PDF text extraction with ZIP/XML safety limits, offline local-only `build_offline_workspace_summary`, and Gemini Files API 48h TTL tracking & cleanup. |
| `diagnostics` | `crates/diagnostics` | 7-component health registry, rolling latency averages, secret-redacting log ring buffer (`redact_secrets`), anonymized JSON export. |
| `echo-ai` | `src-tauri` | Tauri 2 host, `AppDatabase` (`rusqlite` bundled WAL + transactional `schema_migrations` + `spawn_blocking`), IPC commands (`require_main_window` checks), system tray, global shortcuts, `main` & `overlay` windows. |
| `mock-server` | `tests/mock-server` | Offline WebSocket + HTTP mock server for zero-quota contract, hybrid, offline, and stress testing. |

---

## 3. Universal AI Provider Engine (`echo-core/src/provider.rs` & `crates/ai-providers`)

- **Core Contracts (`crates/echo-core/src/provider.rs`):**
  - `ProcessingMode`: `Cloud` (default), `Hybrid` (`v0.3.0`), and `Offline` (`v0.4.0`).
  - `ProviderKind`: `Gemini`, `OpenAi`, `Anthropic`, `OpenRouter`, `Groq`, `DeepSeek`, `OpenAiCompatible`, and local engines `Ollama`, `LmStudio`, `LlamaCppServer`.
  - `ProviderCapabilities`: Declares `native_audio`, `text_input`, `text_output`, `vision`, `streaming`, `function_calling`, `session_resumption`, `transcription`, `usage_accounting`, `local_inference`, `model_discovery`, and `max_context_tokens`.
  - Traits: `AiProvider`, `TextGenerationProvider`, `VisionProvider`, `ModelDiscovery`, `RealtimeAudioProvider`, and `SpeechToTextProvider`.
- **Provider Adapters (`crates/ai-providers`):**
  - `build_provider_bundle(config, api_key)` constructs a `ProviderBundle` containing trait objects (`ai`, `text`, `discovery`, `vision`) for any configured `ProviderKind`.
  - `GeminiProviderAdapter` (`crates/ai-providers/src/gemini.rs`): Bridges `gemini-client` REST/SSE and preserves native `BidiGenerateContent` WebSocket streaming for Live Audio sessions.
  - `AnthropicProvider` (`crates/ai-providers/src/anthropic.rs`): Implements Anthropic Messages API (`/v1/messages`, `anthropic-version: 2023-06-01`, `x-api-key` header) with SSE streaming and vision blocks.
  - `OpenAiCompatibleProvider` (`crates/ai-providers/src/openai_compat.rs`): Unified adapter for `OpenAi`, `OpenRouter`, `Groq`, `DeepSeek`, `OpenAiCompatible`, `Ollama`, `LmStudio`, and `LlamaCppServer` using `/chat/completions`, `/models`, and SSE delta parsing.
- **URL & HTTP Hardening (`validate_provider_base_url` & `crates/ai-providers/src/http.rs`):**
  - Rejects empty/malformed URLs, embedded credentials (`user:pass@`), non-`http`/`https` schemes, `metadata.google.internal`/`metadata.goog`, and link-local/unspecified/multicast IPs (`169.254.0.0/16`, `0.0.0.0/8`, `fe80::/10`, and IPv4-mapped/compatible IPv6 variants).
  - Requires `https://` for all remote endpoints; permits `http://` strictly for loopback (`localhost`, `127.0.0.1`, `[::1]`) on `Ollama`, `LmStudio`, `LlamaCppServer`, and `OpenAiCompatible`.
  - `build_http_client` enforces `redirect::Policy::none()`, 10s connect timeout, clamped 5–300s request timeout, and `rustls` ring crypto provider.

---

## 4. Audio Engine (`audio-engine`, `audio-windows`, `audio-linux`)

- **Target Wire Format:** `16,000 Hz`, mono, signed 16-bit little-endian PCM (`PCM16`).
- **Format Normalization & Resampling:** Normalizes `f32`/`i24`/`i16` to float, downmixes to mono, and applies Hann-windowed sinc resampling to `16 kHz`.
- **Bounded Drop-Oldest Queue & `CombinedMixer`:** Bounds end-to-end latency under backpressure and soft-clips combined system + microphone audio.
- **Platform Backends:**
  - **Windows (`audio-windows`):** WASAPI with finite event waits (`wait_for_event(20)`), per-process loopback (`ActivateAudioInterfaceAsync` on Windows 10 Build 20348+ / Windows 11), and Bluetooth HFP / USB sample-rate detection.
  - **Linux (`audio-linux`):** PipeWire/PulseAudio monitor and source streams with `pactl`/`wpctl` node enumeration.

---

## 5. Session Manager & 11-State FSM (`session-manager`)

`SessionState` (`crates/echo-core/src/session.rs`) defines an explicit 11-state finite state machine:
`Idle` → `Connecting` → `Ready` → `Listening` ↔ `Processing` ↔ `Responding`, with `Paused`, `Reconnecting`, `QuotaExceeded`, `Error`, and `Stopped`.
- Managed via `CancellationToken` for clean abort across capture, queue, and network tasks.
- Preemptive `goAway` handling (~60s before Gemini Live's ~10-minute limit) reconnects using `sessionResumptionUpdate.newHandle`.
- `429 RESOURCE_EXHAUSTED` and auth errors transition directly to `QuotaExceeded` or `Error` with zero retry loops or key rotation.

---

## 6. Persistence, Tauri 2 IPC & Frontend (`src-tauri` & `src/`)

- **Transactional SQLite Migrations (`src-tauri/src/db.rs`):**
  - `AppDatabase` runs `rusqlite` (bundled SQLite, WAL mode) inside `tokio::task::spawn_blocking`.
  - `schema_migrations` tracks applied versions transactionally:
    - `1` (`v1_baseline`): Creates `app_settings`, `sessions`, and `conversation_turns`.
    - `2` (`v2_multi_provider`): Adds `ai_providers` table, `sessions.provider_id` column, and seeds `default-gemini` from existing `app_settings` so `v0.1.x` user data migrates cleanly.
    - `3` (`v3_hybrid_stt`): Adds `local_models` table for tracking installed/imported Whisper GGML `.bin` models alongside `VadSettings` and `LocalSttSettings`.
    - `4` (`v4_offline_ai`): Adds `metadata_json` column and `idx_local_models_kind` index on `local_models` for offline GGUF model metadata.
- **Tauri 2 IPC & Least-Privilege Capabilities:**
  - `LiveEvent` updates stream via `tauri::ipc::Channel<LiveEvent>`; `#overlay` updates use scoped `emit_to`.
  - Mutating, download, import, delete, and preset-creation commands enforce `require_main_window(&window)?`.
  - `src-tauri/tauri.conf.json` enforces strict CSP (`connect-src 'self' ipc: http://ipc.localhost;`) and separates `main` (`capabilities/default.json`) and `overlay` (`capabilities/overlay.json`).
- **Frontend (`src/`):**
  - `src/views/ProvidersView.tsx`: Capability-aware provider management UI (Cloud / Hybrid / Strict Offline mode selector, local engine auto-detection & 1-click presets, OS keyring secret save/delete, health check, model discovery, `PricingTier` badges, and `FreeOnly` warnings).
  - `src/views/LocalModelsView.tsx` & `src/components/OfflineLlmPanel.tsx`: Local Whisper GGML `.bin` catalog + VAD tuning, plus Offline LLM (`.gguf`) catalog/import and Hardware / AMD Radeon 780M Vulkan UMA memory budget bar (`Eco`/`Balanced`/`Performance`/`Custom`).
  - `useRef` + `requestAnimationFrame` (`rAF`) audio meter at 25 Hz.
  - `MarkdownRenderer.tsx` chains `rehype-sanitize` **before** `rehype-katex` (`trust: false`, no `rehype-raw`, no `dangerouslySetInnerHTML`).

---

## 7. Security, Keyring, Quota & Diagnostics Subsystems

- **`KeyringSecretStore` (`secure-storage`):** Supports both legacy `save_api_key`/`load_api_key` (`gemini_api_key`) and multi-provider `save_secret(entry_id, secret)` / `load_secret(entry_id)` / `delete_secret(entry_id)` / `has_secret(entry_id)` with strict ASCII ID validation.
- **`QuotaManager` (`quota-manager`):** Enforces `FreeOnly` vs `CreditsPaid`, tracks per-provider usage snapshots (`ProviderUsageSnapshot`), and blocks `PotentiallyPaid` / `UnknownPricing` providers in `FreeOnly` mode.
- **`diagnostics::redact_secrets` (`diagnostics`):** Scrubs `AIza...`, Anthropic (`sk-ant-...`), OpenRouter (`sk-or-...`), OpenAI/DeepSeek (`sk-...`), Groq (`gsk_...`), `x-goog-api-key`, `x-api-key`, `Bearer`, and `?key=`/`&key=` patterns before log retention or JSON export.
- **`ScreenCapture` (`screen-capture`):** Disabled by default (`screen_capture.enabled = false`), `<= 1280px` JPEG with `32x32` luma-diff deduplication.
- **`KnowledgeBase` (`knowledge-base`):** Local `echo_kb.db` with hardened DOCX/ZIP/XML extraction and Gemini Files API 48h TTL tracking.
