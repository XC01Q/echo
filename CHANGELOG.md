# Changelog

## [0.1.0] - 2026-11-25
### Added
- Multi-crate Rust architecture (`echo-core`, `audio-engine`, `audio-windows`, `audio-linux`, `gemini-client`, `session-manager`, `quota-manager`, `screen-capture`, `knowledge-base`, `secure-storage`, `diagnostics`).
- Official Gemini Live API (`gemini-3.8-live`) WebSocket client with `x-goog-api-key` auth, `outputAudioTranscription` streaming, `goAway` preemption, `sessionResumption`, and `contextWindowCompression`.
- Free-Only billing safety guard (`QuotaManager`), OS keyring storage (`KeyringSecretStore`), and secret-redacting diagnostics.
- React 19 + TypeScript + Tailwind v4 desktop UI with 10-step Onboarding, 8 functional views, EN/UK/RU localization, XSS-safe Markdown + KaTeX rendering, `rAF` audio meter, and compact `#overlay` window.
- Local Mock Gemini WS/HTTP test server (`tests/mock-server`), GitHub Actions CI, Windows NSIS & Arch Linux `PKGBUILD` packaging configs.
