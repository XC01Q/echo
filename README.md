<div align="center">
  <img src="assets/branding/banner.svg" alt="Echo AI Banner" width="760" />

  <h1>Echo AI</h1>
  <p><strong>Real-Time Multimodal AI Desktop Assistant</strong></p>
  <p>
    Echo AI — an open-source real-time desktop AI assistant with cloud, hybrid, and offline intelligence. Bring your own AI. Choose your own privacy level. No mandatory subscriptions.
  </p>

  <p>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Target-v0.4.0-indigo.svg" alt="Target v0.4.0" />
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4.svg" alt="Windows 11 x64" />
    <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%2B%20Rust-FFC131.svg" alt="Tauri 2 + Rust" />
    <a href="https://github.com/XC01Q/echo/actions/workflows/ci.yml"><img src="https://github.com/XC01Q/echo/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  </p>
</div>

---

> **Pricing & API Notice:** Echo AI is free and open-source software with no mandatory subscriptions. Third-party AI provider APIs are **not** all free—each provider's usage is subject to its own pricing, quotas, and rate limits. Echo AI enforces local billing guardrails (`FreeOnly` by default) and `429` hard stops, but cannot remotely guarantee zero charges on billed accounts.

---

## Overview

Echo AI is a lightweight, native desktop assistant built with **Tauri 2**, **Rust**, and **React 19**. Unlike traditional web chat interfaces where you must manually copy, paste, or type context into a prompt box, Echo AI passively listens to selected audio streams (system audio, microphone, or a combined mix) and optionally analyzes screen context—routing through a unified **Universal AI Provider Engine (`crates/ai-providers`)** using your own API keys stored in your OS keyring.

### Permitted & Intended Scenarios
Echo AI is designed for transparent, ethical, and productive workflows:
- **Meetings & Discussions:** Live transcription, topic tracking, and structured summaries.
- **Permitted Interview Prep & Coaching:** Practice sessions, mock technical Q&A, and study feedback.
- **Studying & Education:** Lecture comprehension, math/code explanations (with KaTeX rendering), and document-grounded Q&A.
- **Technical Discussions & Accessibility:** Real-time captions, terminology clarification, and cross-language translation.
- **Screen Understanding & Personal Productivity:** On-demand visual analysis of IDE errors, diagrams, or slides.

> [!IMPORTANT]
> Echo AI is **not** designed or endorsed for covert exam cheating, proctoring bypass, or unauthorized recording. Always comply with local laws and obtain participant consent before capturing or transcribing conversations.

---

## Feature Status: Stable, Experimental & Planned

### Stable (`v0.2.0` — Universal AI Provider Engine)
- **Multi-Provider Cloud Intelligence (`ai-providers` + `echo-core`):**
  - **Google Gemini Live & REST:** Backward-compatible `v1beta` WebSocket (`BidiGenerateContent`) for native real-time audio streaming, plus REST `streamGenerateContent` SSE and Files API.
  - **Additional Cloud Providers:** **OpenAI**, **Anthropic Claude**, **OpenRouter**, **Groq**, **DeepSeek**, and **Generic OpenAI-Compatible** HTTPS/loopback endpoints (text, SSE streaming, model discovery, and vision where supported).
  - See [`docs/AI_PROVIDERS.md`](./docs/AI_PROVIDERS.md) for the complete provider protocol and capability matrix.
- **Billing Safety (`quota-manager`):**
  - Classifies providers and models into `LocalFree`, `VerifiedFreeTier`, `PotentiallyPaid`, and `UnknownPricing`.
  - Defaults to **`FreeOnly`** mode: permits verified free-tier models (e.g., Gemini Free Tier allowlist, OpenRouter `:free` models) and blocks potentially paid or unverified providers unless explicitly switched to `CreditsPaid` with consent. Hard-stops on `429` rate limits with zero key rotation.
- **Real-Time Audio Engine (`audio-engine` + `audio-windows`):**
  - Captures system audio (WASAPI loopback), microphone input, or a soft-clipped combined mix (`CombinedMixer`), resampling to **16 kHz mono PCM16** via Hann-windowed sinc resampling with a bounded drop-oldest queue and `25 Hz` throttled metering.
- **Multi-Provider OS Keyring & Versioned Persistence (`secure-storage`, `src-tauri`):**
  - Stores per-provider secrets in Windows Credential Manager or Linux Secret Service (`org.freedesktop.secrets`), never in SQLite or JSON.
  - Transactional `schema_migrations` in `echo.db` (`v1_baseline`, `v2_multi_provider`, `v3_hybrid_stt`, and `v4_offline_ai`) preserving existing `v0.1.x`–`v0.3.x` user data.
- **Capability-Aware Desktop UI & Floating Overlay (`src/`):**
  - React 19 UI with `ProvidersView`, `LocalModelsView`, `OfflineLlmPanel`, capability badges (`Native Audio`, `Vision`, `Streaming`), English / Ukrainian / Russian localization, 8 operating modes, 7 answer profiles, Knowledge Base (`echo_kb.db`), optional `xcap` screen capture, and Always-on-Top `#overlay` window.
- **Windows Packaging:** Compiled and packaged as a Windows 11 x64 NSIS installer.

### Stable (`v0.3.0` — Hybrid Intelligence)
- **Local Whisper STT & Model Manager (`local-stt` + `LocalModelsView`):**
  - Optional local speech-to-text via loopback `whisper-server` (`http://127.0.0.1:8178/inference`) or `whisper-cli` subprocess (`whisper_in_process` remains **planned/unsupported**).
  - Curated official `ggerganov/whisper.cpp` GGML `.bin` catalog (`ggml-tiny-q5_1` through `ggml-large-v3-q5_0`, recommending `ggml-large-v3-turbo-q5_0` for `EN`/`UK`/`RU`) with verified HuggingFace Git-LFS SHA-256 digests, resumable HTTPS downloads, and manual `.bin` import.
  - **Live vs. Mock Verification:** Verified end-to-end with offline mock loopback `whisper-server` integration tests; live use requires user-installed `whisper-server` or `whisper-cli` plus a downloaded GGML `.bin` model. See [`docs/LOCAL_STT.md`](./docs/LOCAL_STT.md).
- **Pure-Rust Two-Stage VAD & Multilingual Question Detection (`local-stt` + `session-manager`):**
  - `SpeechSegmenter` (adaptive RMS noise floor + Zero-Crossing Rate gate, bounded pre-roll, hangover silence, `max_utterance_ms` cap) feeds `QuestionDetector` (`EN`/`UK`/`RU`) and debounced, bounded `ConversationContextManager`.
  - **Hybrid Privacy Guarantee:** Raw audio stays **100% local** (`audio_seconds_sent == 0`), and `hybrid_send_images` is **disabled by default**. However, sanitized transcript text and bounded rolling context are still sent to your configured Cloud LLM (unless using `LiveTranscription` or `v0.4.0` Offline Mode). See [`docs/HYBRID_MODE.md`](./docs/HYBRID_MODE.md).

### Newly Implemented (`v0.4.0` — Fully Offline AI)
- **Local LLM Engines & Strict Offline Mode (`ai-providers` + `echo-core` + `knowledge-base`):**
  - Auto-detection (`detect_local_llm_engines`) and 1-click setup presets for **Ollama** (`11434`, SSE + `/api/chat` NDJSON), **LM Studio** (`1234`), and **`llama.cpp` (`llama-server` on `9931`/`8080`)**.
  - **Strict Offline Guarantee (`ProcessingMode::Offline`):** Zero external network traffic—enforces strict loopback URLs (`localhost`/`127.0.0.1`/`[::1]`), bypasses system proxies (`.no_proxy()`), disables cloud providers and remote KB calls (`build_offline_workspace_summary`), and keeps both raw audio and text reasoning on-device. See [`docs/OFFLINE_MODE.md`](./docs/OFFLINE_MODE.md).
- **Hardware Profiling & GGUF Model Manager (`local-llm` + `OfflineLlmPanel`):**
  - Runtime CPU/RAM (`sysinfo`) and Vulkan (`ash` `loaded`, zero Vulkan SDK dep) detection with **AMD Radeon 780M** / RDNA3 UMA APU awareness, `Eco` / `Balanced` / `Performance` / `Custom` presets, and `Whisper + LLM + KV <= 60%` RAM (`>= 4 GB` OS headroom) budget checks.
  - Curated 7-model GGUF (`Q4_K_M`, `1.5B`–`8B`) catalog with verified HuggingFace Git-LFS SHA-256 digests, disk-space pre-checks, resumable HTTPS downloads, and `b"GGUF"`-validated imports.

### Experimental
- **Linux (`audio-linux`, Wayland, AppImage & Arch `PKGBUILD`):**
  - PipeWire/PulseAudio audio capture (`audio-linux`), XDG Desktop Portal ScreenCast integration, `ubuntu-24.04` baseline AppImage CI build, and `packaging/linux/PKGBUILD` are implemented.
  - **Not yet verified on a real Linux host:** Full interactive Wayland/PipeWire runtime testing on Arch Linux GNOME Wayland has not been completed in CI. See [`docs/LINUX_RUNTIME_TEST_PLAN.md`](./docs/LINUX_RUNTIME_TEST_PLAN.md) for the manual verification plan.
- **Windows 11 Per-Process Audio Loopback:** Implemented via `ActivateAudioInterfaceAsync` (requires Windows 10 Build 20348+ / Windows 11); falls back to full render-endpoint WASAPI loopback on older builds.

### Planned
- **`whisper_in_process`:** Optional in-process `whisper-rs` / FFI bindings remain planned/unsupported (use `whisper-server` or `whisper-cli`).
- **macOS Exploration & Code Signing:** Initial macOS research, Windows Authenticode signing, and community plugins/exports in [`ROADMAP.md`](./ROADMAP.md).

---

## Screenshots

All screenshots below were captured from the Echo AI frontend (dark graphite theme, zero API keys or PII).

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/dashboard.png" alt="Echo AI Dashboard" /><br />
      <sub><strong>Dashboard</strong> — Quick session launch, mode &amp; profile overview</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/live-session.png" alt="Echo AI Live Session" /><br />
      <sub><strong>Live Session</strong> — Streaming transcript, answers &amp; audio meter</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/audio-devices.png" alt="Echo AI Audio Capture" /><br />
      <sub><strong>Audio Capture</strong> — Source mode &amp; hardware device selection</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings.png" alt="Echo AI Settings" /><br />
      <sub><strong>Settings</strong> — API key keyring, quota guardrails &amp; preferences</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/knowledge-base.png" alt="Echo AI Knowledge Base" /><br />
      <sub><strong>Knowledge Base</strong> — Topic workspaces &amp; local document ingestion</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/floating-overlay.png" alt="Echo AI Floating Overlay" /><br />
      <sub><strong>Floating Overlay (<code>#overlay</code>)</strong> — Compact always-on-top answer window</sub>
    </td>
  </tr>
</table>

---

## Download & Checksums

Pre-built release binaries are published on **GitHub Releases** (`https://github.com/XC01Q/echo/releases`):
- **Windows 11 x64 Installer:** `EchoAI-v<version>-Windows-x64-Setup.exe`
- **Linux x86_64 AppImage (Experimental):** `EchoAI-v<version>-Linux-x86_64.AppImage`
- **Checksums:** `SHA256SUMS.txt`

```powershell
Get-FileHash .\EchoAI-v*-Windows-x64-Setup.exe -Algorithm SHA256
```

> [!WARNING]
> **Windows SmartScreen Notice:** Windows installers are currently **unsigned** (no Authenticode code-signing certificate). Always verify the SHA-256 hash against `SHA256SUMS.txt` before choosing **More info → Run anyway**.

---

## Quick Start

1. **Install & Launch Echo AI** using the Windows NSIS installer (or build from source).
2. **Choose an AI Provider:**
   - For **Google Gemini** (including Live Audio), generate an API key at [Google AI Studio](https://aistudio.google.com/apikey) inside a dedicated project with no Cloud Billing linked if you intend to stay on the Free Tier.
   - Or configure **OpenAI**, **Anthropic Claude**, **OpenRouter**, **Groq**, **DeepSeek**, or an **OpenAI-Compatible** endpoint in **Providers**.
3. **Store Credentials Securely:** Save each provider's API key into your OS keyring via Onboarding or **Providers** (never stored in SQLite or JSON).
4. **Verify Quota Guardrails:** Keep **Free Only** mode enabled in Settings to block potentially paid providers/models and enforce hard stops on `429` rate limits.
5. **Select Audio Source & Mode:** Choose System Audio, Microphone, or Combined in **Audio Capture**, pick an operating mode and answer profile, and click **Start Listening**.

---

## Supported Platforms

| Platform | Status | Notes |
| :--- | :--- | :--- |
| **Windows 11 x64** | **Supported** | Compiled, packaged (NSIS), and verified on Windows 11 with WASAPI capture. |
| **Linux / Arch Linux (x86_64)** | **Experimental** | `audio-linux` (PipeWire), XDG Portal support, `packaging/linux/PKGBUILD`, and `ubuntu-24.04` baseline AppImage CI build; real-host runtime verification pending ([`docs/LINUX_RUNTIME_TEST_PLAN.md`](./docs/LINUX_RUNTIME_TEST_PLAN.md)). |
| **macOS** | **Not Supported** | Planned for future exploration in [`ROADMAP.md`](./ROADMAP.md). |

---

## Architecture

```mermaid
flowchart LR
    A["System Audio / Microphone"] --> B["audio-windows / audio-linux"]
    B --> C["audio-engine (16 kHz PCM16)"]
    C --> D["local-stt (Optional VAD + Whisper) / session-manager"]
    D --> E["ai-providers / gemini-client / local-llm"]
    E --> F["Cloud Provider or Loopback Ollama / LM Studio / llama.cpp"]
    F --> E
    E --> D
    D --> G["Tauri IPC (Channel&lt;LiveEvent&gt;)"]
    G --> H["React 19 UI &amp; #overlay"]
```

For a detailed technical breakdown of all workspace crates, provider traits, SSRF validation, transactional SQLite migrations, and security boundaries, see [`ARCHITECTURE.md`](./ARCHITECTURE.md).

---

## Build from Source

### Windows 11 x64
Prerequisites: Rust stable (`>= 1.85`), Node.js LTS (`>= 20`), Visual Studio 2022 Build Tools (**Desktop development with C++** + Windows 10/11 SDK), and WebView2 Runtime.

> **PowerShell Tip:** If PowerShell execution policy blocks `npm.ps1`, run `npm.cmd` instead of `npm`.

```powershell
git clone https://github.com/XC01Q/echo.git
cd echo
npm.cmd install
npm.cmd run build
cargo build --workspace
npx tauri build --bundles nsis
```

### Linux (Arch Linux / Ubuntu)
Prerequisites: Rust stable (`>= 1.85`), Node.js LTS (`>= 20`), and Tauri/GTK/PipeWire system packages (see [`DEVELOPMENT.md`](./DEVELOPMENT.md)).

```bash
git clone https://github.com/XC01Q/echo.git
cd echo
npm ci
npm run build
cargo test --workspace
NO_STRIP=true npx tauri build --bundles appimage
```

---

## Documentation & Community

- **AI Providers Guide:** [`docs/AI_PROVIDERS.md`](./docs/AI_PROVIDERS.md)
- **Local Speech-to-Text (Whisper.cpp & VAD):** [`docs/LOCAL_STT.md`](./docs/LOCAL_STT.md)
- **Hybrid Mode Architecture & Privacy:** [`docs/HYBRID_MODE.md`](./docs/HYBRID_MODE.md)
- **Fully Offline AI Mode & Radeon 780M Guide:** [`docs/OFFLINE_MODE.md`](./docs/OFFLINE_MODE.md)
- **Linux Runtime Test Plan:** [`docs/LINUX_RUNTIME_TEST_PLAN.md`](./docs/LINUX_RUNTIME_TEST_PLAN.md)
- **Architecture:** [`ARCHITECTURE.md`](./ARCHITECTURE.md)
- **Development Setup:** [`DEVELOPMENT.md`](./DEVELOPMENT.md)
- **Known Limitations:** [`docs/KNOWN_LIMITATIONS.md`](./docs/KNOWN_LIMITATIONS.md)
- **Privacy Notice:** [`PRIVACY.md`](./PRIVACY.md)
- **Security Policy:** [`SECURITY.md`](./SECURITY.md)
- **Security Advisories:** [`docs/SECURITY_ADVISORIES.md`](./docs/SECURITY_ADVISORIES.md)
- **Roadmap:** [`ROADMAP.md`](./ROADMAP.md)
- **Changelog:** [`CHANGELOG.md`](./CHANGELOG.md)
- **Contributing:** [`CONTRIBUTING.md`](./CONTRIBUTING.md) & [`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md)
- **License & Notices:** Licensed under the **MIT License** ([`LICENSE`](./LICENSE)). See [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md) and [`docs/LICENSE_AUDIT.md`](./docs/LICENSE_AUDIT.md).

---

## Disclaimer

Echo AI is an independent open-source project and is **not** an official Google, OpenAI, or Anthropic product, is **not** affiliated with or endorsed by Google LLC, OpenAI, Anthropic, or Amazon (Amazon Echo), and does **not** include, bundle, or redistribute proprietary model weights or vendor SDKs. All third-party product names and trademarks belong to their respective owners.
