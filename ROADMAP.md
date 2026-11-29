# Echo AI — Roadmap

> [!NOTE]
> Everything beyond the current implemented milestone represents **planned future work** and architectural direction—not committed release dates or guaranteed features.

---

## `v0.1.0` & `v0.1.1` — Foundation & Security Hardening *(Completed)*
- Multi-crate Rust + Tauri 2 + React 19 desktop architecture
- Official Google Gemini Live API (`gemini-3.8-live`) WebSocket client with `outputAudioTranscription`, `goAway` preemption, and `sessionResumption`
- Windows 11 x64 WASAPI loopback, microphone, soft-clipped `CombinedMixer`, and experimental per-process loopback
- `FreeOnly` billing guardrails (`QuotaManager`), OS keyring storage (`KeyringSecretStore`), and secret-redacting diagnostics
- 8 operating modes, 7 answer profiles, Knowledge Base (`echo_kb.db`), optional `xcap` screen capture, EN/UK/RU UI, Always-on-Top `#overlay`, and `v0.1.1` dependency/DOCX hardening

---

## `v0.2.0` — Universal AI Provider Engine *(Completed — Milestone 1)*
- **Provider Abstraction (`echo-core::provider` + `crates/ai-providers`):**
  - Unified `AiProvider`, `TextGenerationProvider`, `VisionProvider`, `RealtimeAudioProvider`, `SpeechToTextProvider`, and `ModelDiscovery` traits
  - Backward-compatible Google Gemini Live (`BidiGenerateContent`) + Gemini REST adapter (`GeminiProviderAdapter`)
  - Cloud adapters for **OpenAI**, **Anthropic Claude**, **OpenRouter**, **Groq**, **DeepSeek**, and **Generic OpenAI-Compatible** endpoints
- **Multi-Provider Billing & Security:**
  - `PricingTier` (`LocalFree`, `VerifiedFreeTier`, `PotentiallyPaid`, `UnknownPricing`) and `QuotaManager` per-provider guardrails
  - SSRF/URL validation (`validate_provider_base_url`), `redirect::Policy::none()`, multi-entry `KeyringSecretStore`, and expanded `diagnostics::redact_secrets`
  - Transactional SQLite `schema_migrations` (`v1_baseline`, `v2_multi_provider`) preserving `v0.1.x` data
- **Capability-Aware UI:** `ProvidersView` with per-provider health checks, model discovery, keyring management, and capability badges
- **Experimental Linux:** `audio-linux` PipeWire, XDG Portal, `ubuntu-24.04` baseline AppImage CI, and Arch `PKGBUILD` (real-host verification tracked in [`docs/LINUX_RUNTIME_TEST_PLAN.md`](./docs/LINUX_RUNTIME_TEST_PLAN.md))

---

## `v0.3.0` — Hybrid Intelligence *(Completed — Milestone 2)*
- **Local Speech-to-Text (`crates/local-stt`):**
  - Optional local Whisper STT via loopback `whisper-server` (`http://127.0.0.1:8178/inference`) or `whisper-cli` subprocess (`WhisperServerStt` and `WhisperCliStt`)
  - Official `ggerganov/whisper.cpp` GGML `.bin` catalog (`ggml-tiny-q5_1` through `ggml-large-v3-q5_0`), resumable HTTPS HuggingFace downloads, SHA-256 verification, and safe manual `.bin` import (`LocalModelsView`)
  - `whisper_in_process` remains **planned/unsupported** in `v0.3.0` (returns an explicit configuration error)
- **Pure-Rust Two-Stage VAD (`SpeechSegmenter`):** Adaptive RMS noise-floor tracking + Zero-Crossing Rate (ZCR) speech gate with bounded pre-roll, hangover silence, post-roll, and `max_utterance_ms` capping
- **Hybrid Orchestration (`HybridSessionManager`):**
  - Multilingual (`EN` / `UK` / `RU`) `QuestionDetector` + debounced, deduplicated `ConversationContextManager`
  - Privacy-preserving routing (`ProcessingMode::Hybrid`): raw audio stays 100% on-device (`audio_seconds_sent == 0`); only sanitized text transcripts and bounded conversation context are sent to the configured text LLM (`hybrid_send_images` disabled by default). Verified with offline mock loopback `whisper-server` integration tests (`tests/mock-server/tests/hybrid_pipeline_tests.rs`); live use requires user-installed `whisper-server` or `whisper-cli` plus a downloaded GGML `.bin` model
- **Persistence (`v3_hybrid_stt`):** Transactional SQLite migration adding `local_models` alongside `VadSettings` and `LocalSttSettings`

---

## `v0.4.0` — Fully Offline AI *(Implemented — Milestone 3)*
- **Local LLM Inference Engines:** First-class loopback integration for **Ollama** (`/api/tags` + SSE/NDJSON), **LM Studio** (`/v1/models` + SSE), and **`llama.cpp`** (`llama-server` `/health` + `/v1/models` + SSE) with `detect_local_llm_engines` auto-discovery and `ProcessingMode::Offline` strict zero-external-network enforcement
- **Hardware & GPU Acceleration (`crates/local-llm`):** Runtime `sysinfo` + `ash` (`features = ["loaded"]`) Vulkan probing targeting **AMD Radeon 780M** / RDNA3 UMA APUs and discrete GPUs, enforcing `Whisper + LLM + KV <= 60%` RAM (`50%` in `Eco`) and `>= 4 GB` OS headroom
- **Built-In GGUF Model Manager:** Curated 7-model GGUF (`Q4_K_M`, `1.5B`–`8B`) catalog with verified HuggingFace Git-LFS `sha256` digests, disk-space pre-checks, resumable downloads, and `b"GGUF"` magic-header import validation
- **Offline Knowledge Base & Persistence:** Local `build_offline_workspace_summary` retrieval with zero external network calls, plus transactional `v4_offline_ai` SQLite migration (`local_models.metadata_json`)

---

## Future *(Planned Exploration)*
- Initial **macOS** platform research (ScreenCaptureKit / CoreAudio permissions, packaging, and notarization requirements)
- Windows Authenticode / community code-signing exploration to reduce SmartScreen friction
- Plugin/extension hooks for custom post-processing, Markdown/Obsidian export, and community localizations
