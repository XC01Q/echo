# Changelog

All notable changes to Echo AI will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-11-28

### Added
- **Multi-Crate Rust Architecture:** Workspace comprising `echo-core`, `audio-engine`, `audio-windows`, `audio-linux`, `gemini-client`, `session-manager`, `quota-manager`, `screen-capture`, `knowledge-base`, `secure-storage`, `diagnostics`, `src-tauri`, and `tests/mock-server`.
- **Audio Capture & Resampling:** Windows WASAPI loopback, microphone capture, soft-clipped `CombinedMixer`, experimental Windows 11 per-process loopback (`ActivateAudioInterfaceAsync`), Linux PipeWire/PulseAudio backend, Hann-windowed sinc resampling to 16 kHz mono PCM16, bounded drop-oldest queue, and Bluetooth HFP / USB sample-rate detection.
- **Gemini Live API & REST Integration:** Official `v1beta` WebSocket client (`BidiGenerateContent`) with `x-goog-api-key` header auth, `outputAudioTranscription` streaming, `goAway` preemptive reconnection, `sessionResumption`, `contextWindowCompression`, REST `models` / `streamGenerateContent` SSE, and Gemini Files API support.
- **11-State Session FSM:** Full lifecycle management (`Idle`, `Connecting`, `Ready`, `Listening`, `Processing`, `Responding`, `Paused`, `Reconnecting`, `QuotaExceeded`, `Error`, `Stopped`) with capped exponential backoff + jitter and hard stops on `429`/auth errors.
- **Billing Safety & Security:** `QuotaManager` defaulting to `FreeOnly` allowlist mode, `KeyringSecretStore` OS keyring integration, `[UNTRUSTED_DATA_BOUNDARY]` prompt framing, XSS-safe Markdown + KaTeX rendering (`rehype-sanitize` before `rehype-katex`), and secret-redacting diagnostic exports.
- **Desktop UI & Floating Overlay:** React 19 + TypeScript + Tailwind v4 UI with 10-step Onboarding, 8 operating modes, 7 answer profiles, Knowledge Base topic workspaces (`echo_kb.db`), English/Ukrainian/Russian localization, `rAF` 25 Hz audio meter, system tray, global shortcuts, and Always-on-Top `#overlay` window.
- **Testing, CI & Packaging:** Offline `mock-server` integration tests, GitHub Actions CI (`ci.yml`, `release.yml`, `security.yml`), Windows NSIS installer packaging, and Arch Linux `PKGBUILD` + AppImage configuration.
