<div align="center">
  <img src="assets/branding/banner.svg" alt="Echo AI Banner" width="760" />

  <h1>Echo AI</h1>
  <p><strong>Real-Time Multimodal AI Desktop Assistant</strong></p>
  <p>
    An open-source, cross-platform, real-time multimodal AI desktop assistant with live audio understanding, contextual answers, transcription, screen analysis, and bring-your-own-key AI integration.
  </p>

  <p>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Version-v0.1.0-indigo.svg" alt="Version v0.1.0" />
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4.svg" alt="Windows 11 x64" />
    <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%2B%20Rust-FFC131.svg" alt="Tauri 2 + Rust" />
    <a href="https://github.com/<OWNER>/<REPO>/actions/workflows/ci.yml"><img src="https://github.com/<OWNER>/<REPO>/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  </p>

  <p>
    <sub><em>Note: Replace <code>&lt;OWNER&gt;/&lt;REPO&gt;</code> in the CI badge and release links with your target GitHub repository slug after publishing.</em></sub>
  </p>
</div>

---

> **Pricing & API Notice:** The application is free and open source. AI provider usage is subject to the provider's pricing and rate limits. Gemini Free Tier may be used where available.

---

## Overview

Echo AI is a lightweight, native desktop assistant built with **Tauri 2**, **Rust**, and **React 19**. Unlike traditional web chat interfaces where you must manually copy, paste, or type context into a prompt box, Echo AI passively listens to selected audio streams (system audio, microphone, or a combined mix) and optionally analyzes screen context—streaming directly to the **Google Gemini Live API** using your own Google AI Studio API key.

### Why Gemini Live API?
- **Bidirectional Low-Latency Streaming:** Streams 16 kHz mono PCM16 audio over WebSockets (`BidiGenerateContent`) and receives real-time `outputAudioTranscription` text deltas as the model responds.
- **No Heavy Local ML Runtime:** Zero bundled LLMs, Whisper models, Ollama, PyTorch, or CUDA dependencies.
- **Bring-Your-Own-Key (BYOK):** Connects directly from your desktop to Google's official endpoints (`generativelanguage.googleapis.com`) using an API key stored in your operating system's native keyring.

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

## Features

### Verified & Implemented (`v0.1.0`)
- **Real-Time Audio Engine (`audio-engine` + `audio-windows`):**
  - Captures system audio (WASAPI loopback), microphone input, or a soft-clipped combined mix.
  - Dynamically converts and resamples (`f32`/`i24`/`i16`, Hann-windowed sinc resampling) to **16 kHz mono PCM16** with a bounded drop-oldest queue and `25 Hz` throttled RMS/peak metering.
  - Detects Bluetooth HFP profile switches and legacy USB audio sample-rate quirks.
- **8 Operating Modes & 7 Answer Profiles:**
  - Modes: `Auto Answer`, `Manual Answer` (`Answer Now`), `Live Transcription`, `Meeting Assistant`, `Study Assistant`, `Translation`, `Screen Assistant`, and `Text Assistant`.
  - Profiles: `Quick`, `Short`, `Detailed`, `Technical`, `Student`, `Professional`, and `Custom`.
- **Gemini Live API & REST Integration (`gemini-client` + `session-manager`):**
  - 11-state session FSM with `goAway` preemptive reconnection, `sessionResumption` handles, and sliding-window `contextWindowCompression`.
  - Automatic `x-goog-api-key` header authentication (never passed in URL query strings).
- **Billing Safety (`quota-manager`):**
  - Defaults to **Free Only** mode, enforcing a Free Tier model allowlist, blocking paid-only models (`gemini-2.5-flash-native-audio-preview-12-2025`), and hard-stopping on `429 RESOURCE_EXHAUSTED` with zero key rotation.
- **Knowledge Base (`knowledge-base`):**
  - Topic workspaces backed by local SQLite (`echo_kb.db`) with local text extraction for TXT, Markdown, source code, DOCX, and basic PDF streams, plus Gemini Files API 48-hour TTL tracking and deletion.
- **Screen Capture (`screen-capture`):**
  - Disabled by default (`screen_capture.enabled = false`); supports monitor, window, or region capture via `xcap` with `<= 1280px` downscaling, JPEG compression, and `32x32` luma-diff deduplication.
- **Security & Privacy (`secure-storage`, `diagnostics`):**
  - OS keyring API key storage (Windows Credential Manager / Linux Secret Service), `[UNTRUSTED_DATA_BOUNDARY]` prompt framing, XSS-safe Markdown + KaTeX rendering (`rehype-sanitize` before `rehype-katex`), and secret-redacting diagnostic exports.
- **Desktop UI & Floating Overlay:**
  - Graphite dark theme (default) + Light theme, English / Ukrainian / Russian localization, 10-step Onboarding, system tray, global shortcuts, and an Always-on-Top `#overlay` window.

### Experimental / Pending Runtime Verification
- **Windows 11 Per-Process Audio Loopback:** Implemented via `ActivateAudioInterfaceAsync` (requires Windows 10 Build 20348+ / Windows 11); falls back to full render-endpoint WASAPI loopback on older builds or unsupported targets.
- **Linux / Arch Linux (`audio-linux` & Wayland):** Cross-platform PipeWire/PulseAudio backend, `PKGBUILD`, and CI AppImage build are implemented, but full interactive runtime verification on Arch Linux / GNOME Wayland is pending.

---

## Screenshots

All screenshots below were captured from the live Echo AI frontend (dark graphite theme, zero API keys or PII).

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

## Download

Pre-built binaries for `v0.1.0` are published on **GitHub Releases** (`https://github.com/<OWNER>/<REPO>/releases/tag/v0.1.0`):

- **Windows 11 x64 Installer:** `EchoAI-v0.1.0-Windows-x64-Setup.exe`
- **Checksums:** `SHA256SUMS.txt`
- **Linux x86_64 AppImage (Experimental):** `EchoAI-v0.1.0-Linux-x86_64.AppImage`

### Verify Checksums (Windows PowerShell)
```powershell
Get-FileHash .\EchoAI-v0.1.0-Windows-x64-Setup.exe -Algorithm SHA256
```
Compare the output hash against the corresponding line in `SHA256SUMS.txt` downloaded from the same release.

> [!WARNING]
> **Windows SmartScreen Notice:** The `v0.1.0` Windows installer is currently **unsigned** (no Authenticode code-signing certificate). Windows Defender SmartScreen may display an *"Windows protected your PC / Unknown publisher"* warning. Always verify the SHA-256 hash against `SHA256SUMS.txt` before choosing **More info → Run anyway**.

---

## Quick Start

1. **Install & Launch Echo AI** using `EchoAI-v0.1.0-Windows-x64-Setup.exe` (or build from source).
2. **Generate a Gemini API Key** at [Google AI Studio](https://aistudio.google.com/apikey) inside a dedicated project **with no Google Cloud Billing linked**.
3. **Complete Onboarding:** Paste your API key into the onboarding wizard (stored directly in your OS keyring, never in SQLite or JSON).
4. **Verify Quota Guardrails:** Keep **Free Only** mode enabled in Settings to block paid-only models and enforce hard stops on `429` rate limits.
5. **Select Audio Source:** Open **Audio Capture** to choose System Audio, Microphone, or Combined, and test your signal level.
6. **Pick Mode & Profile:** Choose an operating mode (e.g., `Auto Answer`, `Live Transcription`, `Meeting Assistant`) and answer profile (`Short`, `Detailed`, `Technical`).
7. **Start Listening:** Click **Start Listening** (or toggle the `#overlay` window) to stream live audio and view real-time responses.

---

## Free Tier & Billing Safety

- **No Mandatory Subscription:** Echo AI has no paid tier, license server, or subscription fee.
- **Provider Quotas Apply:** Google Gemini API usage is governed by Google's pricing and rate limits. Note that consumer subscriptions such as **Google AI Pro** do **not** grant unlimited Google AI Studio / Gemini API quota.
- **Dedicated Unbilled Project Recommended:** Create a fresh project in Google AI Studio with **no Cloud Billing account linked** to ensure zero charges.
- **No Remote Billing Guarantee:** Google's API does not provide a client endpoint to verify whether billing is attached to an arbitrary key. Echo AI enforces local model allowlists and stops on `429`, but **cannot remotely guarantee zero charges** if you supply a key from a billed project.

---

## Supported Platforms

| Platform | Status | Notes |
| :--- | :--- | :--- |
| **Windows 11 x64** | **Supported** | Compiled, packaged (NSIS), and tested with real WASAPI capture + live Gemini API. |
| **Linux / Arch Linux (x86_64)** | **Experimental** | Cross-platform codebase, `packaging/linux/PKGBUILD`, and CI AppImage build; full Wayland/PipeWire runtime testing is still pending. |
| **macOS** | **Not Supported (`v0.1.0`)** | Planned for future research in [`ROADMAP.md`](./ROADMAP.md). |

---

## Architecture

```mermaid
flowchart LR
    A["System Audio / Microphone"] --> B["audio-windows / audio-linux"]
    B --> C["audio-engine (16 kHz PCM16)"]
    C --> D["session-manager (11-State FSM)"]
    D --> E["gemini-client (WebSocket + REST)"]
    E --> F["Google Gemini Live API"]
    F --> E
    E --> D
    D --> G["Tauri IPC (Channel&lt;LiveEvent&gt;)"]
    G --> H["React UI &amp; #overlay"]
```

For a deep technical breakdown of all 13 workspace crates, audio resampling, WebSocket resumption, IPC channels, and security boundaries, see [`ARCHITECTURE.md`](./ARCHITECTURE.md).

---

## Build from Source

### Windows 11 x64
Prerequisites: Rust stable (`>= 1.85`), Node.js LTS (`>= 20`), Visual Studio 2022 Build Tools (**Desktop development with C++** + Windows 10/11 SDK), and WebView2 Runtime.

> **PowerShell Tip:** If PowerShell execution policy blocks `npm.ps1`, run `npm.cmd` instead of `npm`.

```powershell
git clone https://github.com/<OWNER>/<REPO>.git
cd Echo
npm.cmd install
npm.cmd run build
cargo build --workspace
npx tauri build --bundles nsis
```

### Linux (Arch Linux / Ubuntu)
Prerequisites: Rust stable (`>= 1.85`), Node.js LTS (`>= 20`), and Tauri/GTK/PipeWire system packages (see [`DEVELOPMENT.md`](./DEVELOPMENT.md)).

```bash
git clone https://github.com/<OWNER>/<REPO>.git
cd Echo
npm ci
npm run build
cargo test --workspace
NO_STRIP=true npx tauri build --bundles appimage
```

---

## Documentation & Community

- **Architecture:** [`ARCHITECTURE.md`](./ARCHITECTURE.md)
- **Development Setup:** [`DEVELOPMENT.md`](./DEVELOPMENT.md)
- **Known Limitations:** [`docs/KNOWN_LIMITATIONS.md`](./docs/KNOWN_LIMITATIONS.md)
- **Privacy Notice:** [`PRIVACY.md`](./PRIVACY.md) — Echo AI stores API keys in the OS keyring, disables screen capture by default, and never persists raw audio by default.
- **Security Policy:** [`SECURITY.md`](./SECURITY.md)
- **Roadmap:** [`ROADMAP.md`](./ROADMAP.md) — Planned future milestones (`v0.2.0`–`v0.5.0+`).
- **Contributing:** [`CONTRIBUTING.md`](./CONTRIBUTING.md) & [`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md)
- **License & Notices:** Licensed under the **MIT License** ([`LICENSE`](./LICENSE)). See [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md) and [`docs/LICENSE_AUDIT.md`](./docs/LICENSE_AUDIT.md) for complete third-party attributions.

---

## Disclaimer

Echo AI is an independent open-source project and is **not** an official Google product, is **not** affiliated with or endorsed by Google LLC or Amazon (Amazon Echo), and does **not** include, bundle, or redistribute Gemini model weights or proprietary Google SDKs. "Google", "Gemini", "Gemini Live API", and "Google AI Studio" are trademarks of Google LLC.
