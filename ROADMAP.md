# Echo AI — Roadmap

> [!NOTE]
> Everything beyond `v0.1.0` in this document represents **planned future work** and architectural direction—not committed release dates or guaranteed features.

---

## `v0.1.0` — First Public Release *(Current)*
- Multi-crate Rust + Tauri 2 + React 19 desktop architecture
- Official Google Gemini Live API (`gemini-3.8-live`) WebSocket client with `outputAudioTranscription`, `goAway` preemption, and `sessionResumption`
- Windows 11 x64 WASAPI loopback, microphone, soft-clipped `CombinedMixer`, and experimental per-process loopback
- `FreeOnly` billing guardrails (`QuotaManager`), OS keyring storage (`KeyringSecretStore`), and secret-redacting diagnostics
- 8 operating modes, 7 answer profiles, Knowledge Base (`echo_kb.db`), optional `xcap` screen capture, EN/UK/RU UI, and Always-on-Top `#overlay`
- Experimental Linux / Arch Linux `PKGBUILD` and CI AppImage build

---

## `v0.2.0` — Stabilization & Linux Verification *(Planned)*
- Interactive runtime verification and polish on **Arch Linux / GNOME Wayland**, KDE Plasma, and X11 (`audio-linux` PipeWire node capture, XDG Desktop Portal ScreenCast `restore_token` flow, and `GlobalShortcuts` portal integration)
- Windows 11 per-process audio loopback (`ActivateAudioInterfaceAsync`) runtime validation across diverse audio drivers and Bluetooth headsets
- Improved session-resumption edge-case handling and UI polish from initial `v0.1.0` community feedback
- Exploration of Windows Authenticode / community code-signing options to reduce SmartScreen friction

---

## `v0.3.0` — Multi-Provider Architecture *(Planned)*
- Provider abstraction trait in `echo-core` so Echo AI is not tied exclusively to a single cloud vendor
- Optional BYOK support for additional real-time / streaming cloud providers (e.g., OpenAI Realtime API, Anthropic Claude, or OpenAI-compatible endpoints)
- Per-provider quota, pricing estimation, and capability detection in `quota-manager`
- Initial **macOS** platform research (ScreenCaptureKit / CoreAudio permissions, packaging, and notarization requirements)

---

## `v0.4.0` — Hybrid Intelligence *(Planned)*
- Optional local speech-to-text (e.g., **Whisper.cpp**) as an opt-in pre-transcription / VAD stage to reduce cloud audio bandwidth and improve local transcript accuracy
- Hybrid routing: send compact local transcripts to cloud LLMs for reasoning while keeping raw audio local when desired
- Configurable local audio/transcript retention controls

---

## `v0.5.0` — Fully Offline Intelligence *(Planned)*
- Optional fully local LLM inference backends (e.g., **Ollama**, **llama.cpp** with Vulkan/CUDA/Metal acceleration)
- Offline Knowledge Base embeddings and retrieval without external API calls
- Complete air-gapped / zero-cloud operating mode alongside existing BYOK cloud providers

---

## Future *(Planned Exploration)*
- Plugin/extension hooks for custom post-processing, note export (Markdown/Obsidian), and meeting action-item workflows
- Expanded accessibility features (customizable caption styling, hotkey profiles)
- Additional UI localizations contributed by the community
