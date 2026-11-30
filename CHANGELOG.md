# Changelog

All notable changes to Echo AI will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.0] - Unreleased (Fully Offline AI)

### Added
- **Hardware Profiling & GGUF Model Manager (`crates/local-llm`):**
  - Added `detect_hardware_profile` using `sysinfo` + `ash` (`features = ["loaded"]`, zero Vulkan SDK build/runtime dependency) with AMD Radeon 780M / RDNA3 UMA APU detection (`is_amd_radeon_780m_name`) and `Eco`/`Balanced`/`Performance`/`Custom` presets.
  - Added `check_offline_memory_budget` enforcing combined `Whisper + LLM + KV cache <= 60%` total RAM (`50%` in `Eco`) and `>= 4,096 MB` OS headroom.
  - Added `LlmModelCatalog` with 7 curated GGUF (`Q4_K_M`, `1.5B`–`8B`) models carrying verified HuggingFace Git-LFS `sha256` digests and exact `size_bytes`, plus resumable HTTPS downloads, disk-space pre-checks, and `GGUF` magic header (`b"GGUF"`) import validation.
- **Local LLM Engine Detection & Strict Offline Mode (`crates/echo-core`, `crates/ai-providers`, `crates/knowledge-base`, `src-tauri`):**
  - Added `OfflineAiSettings`, `PerformancePreset`, `LocalLlmEngineStatus`, and `validate_strict_offline_url` / `validate_strict_offline_provider`.
  - Upgraded `Ollama` (`/api/tags` + `/v1/chat/completions` SSE + `/api/chat` NDJSON fallback), `LmStudio` (`/v1/models` + SSE), and `LlamaCppServer` (`/health` `200`/`503` + `/v1/models` + `9931`/`8080` probe + SSE), plus `detect_local_llm_engines`.
  - Enabled `ProcessingMode::Offline` end-to-end across `start_live_session` (Local Audio → VAD → Whisper → Local Loopback LLM), `send_text_query`, `build_offline_workspace_summary` (zero external network calls in `knowledge-base`), and `enforce_screen_capture_privacy`.
  - Added transactional `v4_offline_ai` SQLite migration (`local_models.metadata_json` + index) and 9 Tauri IPC commands (`detect_local_llm_engines`, `get_hardware_profile`, `check_offline_memory_budget`, `list_local_llm_models`, `download_local_llm_model`, `cancel_local_llm_download`, `import_local_gguf_model`, `delete_local_llm_model`, `create_offline_provider_preset`).
- **Offline Desktop UI & Tests (`src/`, `tests/mock-server`):**
  - Added `src/components/OfflineLlmPanel.tsx` and integrated Hardware/UMA Budget & GGUF Model Manager into `LocalModelsView`, Local Engine Auto-Detect & 1-Click Setup into `ProvidersView`, and Strict Offline indicators/controls into `DashboardView` and `LiveSessionView` across `EN`/`UK`/`RU`.
  - Added `tests/mock-server/tests/offline_pipeline_tests.rs` and `src/__tests__/offline.test.ts`.
- **Documentation & Notices:**
  - Added [`docs/OFFLINE_MODE.md`](./docs/OFFLINE_MODE.md) and updated [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md) (`sysinfo`, `ash`, `llama.cpp`, `Ollama`).

### Security
- **Strict Offline Loopback & Proxy Boundary:** `build_loopback_http_client` sets `.no_proxy()` and `redirect::Policy::none()`; `ProcessingMode::Offline` rejects all cloud providers and non-loopback URLs across sessions, text queries, KB operations, and screen capture.
- **GGUF Download/Import & IPC Hardening:** Enforced `https://huggingface.co` / `*.hf.co` allowlist, `16 GiB` download / `32 GiB` import byte caps, `Content-Range` resume checks, `b"GGUF"` header validation, symlink refusal, and `require_main_window(&window)?` on all mutating/download/import/delete/preset Tauri commands.

## [0.3.0] - 2026-11-30

### Added
- **Local Speech-to-Text & Model Management (`crates/local-stt`):**
  - Added `WhisperServerStt` (loopback `http://127.0.0.1:8178/inference` multipart WAV client with `redirect::Policy::none()`) and `WhisperCliStt` (`whisper-cli` subprocess runner). `whisper_in_process` remains planned/unsupported in `v0.3.0` and returns a clear configuration error.
  - Added pure-Rust two-stage `SpeechSegmenter` VAD (adaptive RMS noise-floor tracking + Zero-Crossing Rate gate, bounded pre-roll, silence hangover, post-roll, and `max_utterance_ms` hard cap).
  - Added multilingual (`EN` / `UK` / `RU`) `QuestionDetector` and debounced, deduplicated `ConversationContextManager`.
  - Added `WhisperModelCatalog` (`ggml-tiny-q5_1` through `ggml-large-v3-q5_0`, recommending `ggml-large-v3-turbo-q5_0` for `en`/`uk`/`ru`) with verified official `ggerganov/whisper.cpp` HuggingFace Git-LFS `sha256` digests, resumable HTTPS downloads, `Sha256Hasher` verification, and safe manual `.bin` import.
- **Hybrid Session Orchestration (`crates/session-manager/src/hybrid.rs`):**
  - Added `HybridSessionManager` wiring `SpeechSegmenter` → local `SpeechToTextProvider` → `QuestionDetector` / `ConversationContextManager` → `TextGenerationProvider` with mode-specific behavior (`LiveTranscription` 0 LLM calls, `ManualAnswer` `AnswerNow`-only, and debounced/deduplicated auto-answering for `AutoAnswer`/`MeetingAssistant`/`StudyAssistant`/`Translation`/`ScreenAssistant`), `CancellationToken` cancellation, `Paused -> Processing | Responding` resume transitions, and `audio_seconds_sent == 0` / `image_frames_sent == 0` accounting.
  - Verified end-to-end with offline mock loopback `whisper-server` + LLM integration tests (`tests/mock-server/tests/hybrid_pipeline_tests.rs`).
- **Persistence & Desktop UI (`src-tauri`, `src/`):**
  - Added `v3_hybrid_stt` transactional SQLite migration (`local_models` table), `VadSettings`, and `LocalSttSettings` (`hybrid_send_images = false` by default).
  - Added `src/views/LocalModelsView.tsx` for catalog management, model download/import, VAD tuning, and `whisper-server` / `whisper-cli` setup (with automatic SHA-256 verification in `crates/local-stt` / `ModelManager` for all 7 built-in catalog models), plus Hybrid mode controls in `DashboardView`, `LiveSessionView`, and `ProvidersView`.
- **Documentation & Notices:**
  - Added [`docs/LOCAL_STT.md`](./docs/LOCAL_STT.md) and [`docs/HYBRID_MODE.md`](./docs/HYBRID_MODE.md), and added MIT attributions for `whisper.cpp` and OpenAI Whisper models to [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md).

### Security
- **Loopback-Only Audio Boundary (`validate_loopback_stt_url`):** Enforced strict `http://` / `https://` on `localhost` / `127.0.0.1` / `[::1]` (no embedded credentials, no redirects) for `whisper-server` so raw audio never leaves the device.
- **Allowlisted Model Downloads, Byte Caps & Safe Imports:** Restricted model downloads to `https://huggingface.co` and `https://*.hf.co`, enforced `size_bytes + 5%` (`2.5 GiB` hard cap) download limits and strict `206 Partial Content` `Content-Range` validation on resume, enforced a `4 GiB` cap with symlink and path-traversal (`..`) rejection on manual `.bin` imports, serialized session startup (`session_start_lock`), and enforced `ProcessingMode::Offline` in standalone `send_text_query`.

## [0.2.0] - 2026-11-29

### Added
- **Universal AI Provider Engine (`echo-core::provider` & `crates/ai-providers`):**
  - Added provider-agnostic traits (`AiProvider`, `TextGenerationProvider`, `VisionProvider`, `ModelDiscovery`, `RealtimeAudioProvider`, `SpeechToTextProvider`), `ProcessingMode`, `ProviderKind`, `PricingTier`, and `ProviderCapabilities`.
  - Implemented `GeminiProviderAdapter` (backward-compatible Gemini Live WebSocket + REST SSE), `AnthropicProvider` (Claude Messages API), and `OpenAiCompatibleProvider` (OpenAI, OpenRouter, Groq, DeepSeek, and Generic OpenAI-Compatible endpoints).
  - Added `ProviderBundle` factory (`build_provider_bundle`) and offline mock-server contract tests across all provider adapters.
- **Multi-Provider Billing Guardrails (`quota-manager`):**
  - Added `PricingTier` classification (`LocalFree`, `VerifiedFreeTier`, `PotentiallyPaid`, `UnknownPricing`), OpenRouter `:free` model detection, and per-provider usage snapshots (`ProviderUsageSnapshot`).
  - Enforced `FreeOnly` blocking for potentially paid or unverified providers unless explicitly switched to `CreditsPaid`.
- **Multi-Provider Keyring & Transactional SQLite Migrations (`secure-storage`, `src-tauri`):**
  - Extended `KeyringSecretStore` and `InMemorySecretStore` with multi-entry `save_secret`/`load_secret`/`delete_secret`/`has_secret` and strict ASCII entry ID validation.
  - Added transactional `schema_migrations` (`v1_baseline`, `v2_multi_provider`) in `AppDatabase`, creating `ai_providers`, adding `sessions.provider_id`, and seeding `default-gemini` without losing `v0.1.x` data.
- **Capability-Aware Providers UI (`src/views/ProvidersView.tsx`):**
  - Added `ProvidersView` for configuring providers, storing per-provider API keys in the OS keyring, running health checks, discovering models, and viewing capability & pricing badges across EN/UK/RU localizations.
- **Documentation & CI Hardening:**
  - Added [`docs/AI_PROVIDERS.md`](./docs/AI_PROVIDERS.md) and [`docs/LINUX_RUNTIME_TEST_PLAN.md`](./docs/LINUX_RUNTIME_TEST_PLAN.md).
  - Updated CI & Security workflow concurrency rules to avoid cancelling `main` branch runs.

### Security
- **SSRF & Redirect Protection:** Added `validate_provider_base_url` (requiring `https://` for remote hosts, permitting `http://` strictly on loopback for local/compatible engines, and blocking `169.254.0.0/16`, `0.0.0.0/8`, `fe80::/10`, and cloud metadata hostnames) and `redirect::Policy::none()` in `ai_providers::http::build_http_client`.
- **Extended Secret Redaction:** Expanded `diagnostics::redact_secrets` to scrub `sk-ant-...`, `sk-or-...`, `sk-...`, `gsk_...`, and `x-api-key` in addition to `AIza...`, `x-goog-api-key`, `Bearer`, and `?key=`/`&key=`.

## [0.1.1] - 2026-11-28

### Security
- **Dependency Vulnerability Patches:** Updated `zip` (`2.6.1` → `9.9.x`) and `quick-xml` (`0.37.5` → `0.42.x`) to remediate known security advisories.
- **Unmaintained Crate Removal:** Replaced `chrono` with `time` (`0.3`).
- **DOCX / ZIP / XML Hardening:** Added strict parsing limits and path/containment checks for DOCX, ZIP, and XML document ingestion in `knowledge-base`.
- **Release Audit Gate:** Enforced `cargo audit` gating in the release workflow.

### Fixed
- **Linux CI Clippy:** Resolved `cargo clippy` failure in `audio-linux`.
- **CI/CD & Dependabot:** Updated GitHub Actions workflows and Dependabot configuration.

### Changed
- **Version & Docs Synchronization:** Bumped application and package versions to `0.1.1`, resolved repository URLs to `XC01Q/echo`, and added `v0.1.1` release notes.

## [0.1.0] - 2026-11-28

### Added
- **Multi-Crate Rust Architecture:** Workspace comprising `echo-core`, `audio-engine`, `audio-windows`, `audio-linux`, `gemini-client`, `session-manager`, `quota-manager`, `screen-capture`, `knowledge-base`, `secure-storage`, `diagnostics`, `src-tauri`, and `tests/mock-server`.
- **Audio Capture & Resampling:** Windows WASAPI loopback, microphone capture, soft-clipped `CombinedMixer`, experimental Windows 11 per-process loopback (`ActivateAudioInterfaceAsync`), Linux PipeWire/PulseAudio backend, Hann-windowed sinc resampling to 16 kHz mono PCM16, bounded drop-oldest queue, and Bluetooth HFP / USB sample-rate detection.
- **Gemini Live API & REST Integration:** Official `v1beta` WebSocket client (`BidiGenerateContent`) with `x-goog-api-key` header auth, `outputAudioTranscription` streaming, `goAway` preemptive reconnection, `sessionResumption`, `contextWindowCompression`, REST `models` / `streamGenerateContent` SSE, and Gemini Files API support.
- **11-State Session FSM:** Full lifecycle management (`Idle`, `Connecting`, `Ready`, `Listening`, `Processing`, `Responding`, `Paused`, `Reconnecting`, `QuotaExceeded`, `Error`, `Stopped`) with capped exponential backoff + jitter and hard stops on `429`/auth errors.
- **Billing Safety & Security:** `QuotaManager` defaulting to `FreeOnly` allowlist mode, `KeyringSecretStore` OS keyring integration, `[UNTRUSTED_DATA_BOUNDARY]` prompt framing, XSS-safe Markdown + KaTeX rendering (`rehype-sanitize` before `rehype-katex`), and secret-redacting diagnostic exports.
- **Desktop UI & Floating Overlay:** React 19 + TypeScript + Tailwind v4 UI with 10-step Onboarding, 8 operating modes, 7 answer profiles, Knowledge Base topic workspaces (`echo_kb.db`), English/Ukrainian/Russian localization, `rAF` 25 Hz audio meter, system tray, global shortcuts, and Always-on-Top `#overlay` window.
- **Testing, CI & Packaging:** Offline `mock-server` integration tests, GitHub Actions CI (`ci.yml`, `release.yml`, `security.yml`), Windows NSIS installer packaging, and Arch Linux `PKGBUILD` + AppImage configuration.
