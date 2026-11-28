# Echo AI — Real-Time Multimodal Desktop Assistant

Echo AI is a cross-platform desktop assistant (**Windows 11 x64** and **Arch Linux / GNOME Wayland & X11**) that passively captures system audio, microphone audio, and optional screen context, streams it directly to the official **Google Gemini Live API** (`gemini-3.8-live`) using your own Google AI Studio API key, and renders streaming answers (Markdown, code blocks, and KaTeX formulas) in a low-latency desktop workspace and floating overlay.

## Core Principles
- **Cloud-Only Intelligence:** Zero local LLMs, zero Whisper, zero local embeddings, zero Ollama, and zero PyTorch/CUDA dependencies.
- **Official Google Gemini API:** Connects directly to official `v1beta` Live WebSocket (`BidiGenerateContent`) and REST (`streamGenerateContent`, `models`, Files API) endpoints with your Google AI Studio API key in `x-goog-api-key` headers.
- **Billing Safety First:** Starts in **Free Only** mode by default, blocking paid-only models (`gemini-2.5-flash-native-audio-preview-12-2025`), explicit context caching, and unconfirmed models, with hard stops on `429 RESOURCE_EXHAUSTED` (no auto-retry loops or key rotation).
- **Privacy & OS Keyring:** API keys are stored solely in Windows Credential Manager / Linux Secret Service (`gnome-keyring`), never in SQLite, JSON, `localStorage`, Git, or logs. Raw audio is never persisted to disk by default, and screen capture is disabled by default.

## Key Features
- **Audio Modes:** System Audio (WASAPI Loopback / PipeWire `.monitor`), Microphone, Combined (System + Mic soft-clipped mixer), and per-application process capture (`ActivateAudioInterfaceAsync` on Win11 / PipeWire node capture on Linux).
- **8 Operating Modes:** Auto Answer, Manual Answer (`Answer Now`), Live Transcription, Meeting Assistant, Study Assistant, Translation, Screen Assistant, and Text Assistant.
- **7 Answer Profiles:** Quick, Short, Detailed, Technical, Student, Professional, and Custom.
- **Knowledge Base:** Topic workspaces with local text extraction for TXT, Markdown, source code, DOCX, and basic PDF streams, plus Gemini Files API TTL tracking and deletion.
- **UI & Floating Overlay:** Graphite dark theme (default) + Light theme, English / Ukrainian / Russian localization, zero-lag `requestAnimationFrame` audio meter, reduced-power mode, system tray, and compact Always-on-Top overlay (`#overlay`).

## Getting a Google AI Studio API Key (Free Only Safety)
1. Visit [Google AI Studio](https://aistudio.google.com/apikey).
2. Create an API key inside a **new project with NO Google Cloud Billing account linked** to guarantee zero charges.
3. Understand Free Tier Terms (`docs/PRIVACY_RESEARCH.md`): on the unpaid Free Tier, Google may use submitted audio, screen frames, files, and outputs for product improvement and human review.

## Building & Running
See [DEVELOPMENT.md](./DEVELOPMENT.md) and platform guides:
- Windows: [packaging/windows/README.md](./packaging/windows/README.md)
- Linux (Arch / GNOME Wayland): [packaging/linux/README.md](./packaging/linux/README.md)
- Known Limitations: [docs/KNOWN_LIMITATIONS.md](./docs/KNOWN_LIMITATIONS.md)
