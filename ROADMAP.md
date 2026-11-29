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

## `v0.2.0` — Universal AI Provider Engine *(Milestone 1)*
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

## `v0.3.0` — Hybrid Intelligence *(Planned)*
- **Local Speech-to-Text (`Whisper.cpp`):** Opt-in local audio transcription stage so raw audio never needs to leave the device
- **Voice Activity Detection (Silero / Rust VAD):** Local speech segmentation and silence suppression before transcription or cloud reasoning
- **Hybrid Routing:** Pair local STT with any configured cloud reasoning provider (`ProcessingMode::Hybrid`)
- **Linux Runtime Verification:** Interactive verification and polish on Arch Linux GNOME Wayland (`audio-linux` PipeWire, XDG Portal ScreenCast `restore_token`, GNOME Keyring)

---

## `v0.4.0` — Fully Offline AI *(Planned)*
- **Local LLM Inference Engines:** First-class runtime integration for **Ollama**, **LM Studio**, and **llama.cpp** (`ProcessingMode::Offline`)
- **GPU Acceleration:** Vulkan acceleration targeting **AMD Radeon 780M** and cross-vendor GPU backends
- **Built-In Model Manager:** Local model download, checksum verification, quantization selection, and disk-space management
- **Offline Knowledge Base:** Local embeddings and retrieval with zero external network calls

---

## Future *(Planned Exploration)*
- Initial **macOS** platform research (ScreenCaptureKit / CoreAudio permissions, packaging, and notarization requirements)
- Windows Authenticode / community code-signing exploration to reduce SmartScreen friction
- Plugin/extension hooks for custom post-processing, Markdown/Obsidian export, and community localizations
