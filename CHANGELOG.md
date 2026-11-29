# Changelog

All notable changes to Echo AI will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased] / [0.2.0]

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
