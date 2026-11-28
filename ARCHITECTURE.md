# Echo AI — System Architecture

This document is the technical reference for Echo AI's workspace crates, real-time audio and screen pipelines, Gemini Live API integration, Tauri 2 IPC layer, security controls, and architectural boundaries.

---

## 1. High-Level Data Flow

```mermaid
flowchart LR
    subgraph Audio["Audio Capture Layer"]
        W["audio-windows (WASAPI)"]
        L["audio-linux (PipeWire/Pulse)"]
    end
    AE["audio-engine\n(Resample 16 kHz Mono PCM16 + Drop-Oldest Queue)"]
    SM["session-manager\n(11-State FSM + goAway Resumption)"]
    GC["gemini-client\n(WebSocket BidiGenerateContent + REST)"]
    API["Google Gemini API\n(generativelanguage.googleapis.com)"]
    IPC["src-tauri\n(Channel<LiveEvent> + Scoped emit_to)"]
    UI["React 19 UI & #overlay\n(rAF Meter + XSS-Safe Markdown/KaTeX)"]

    W --> AE
    L --> AE
    AE --> SM
    SM --> GC
    GC <--> API
    SM --> IPC
    IPC --> UI
```

Optional Multimodal Screen Pipeline:
```text
Monitor / Window / Region
  -> screen-capture (xcap + resize <= 1280px + JPEG + 32x32 luma diff)
  -> session-manager (realtimeInput.video on Live WS or REST streamGenerateContent)
```

---

## 2. Workspace Crates

Echo AI is organized as a Cargo workspace (`Cargo.toml`) with 11 library crates, 1 offline test server, and 1 Tauri host binary:

| Crate / Package | Path | Responsibility |
| :--- | :--- | :--- |
| `echo-core` | `crates/echo-core` | Shared data contracts, `EchoError` / `EchoErrorPayload`, `AudioCaptureBackend` trait, 11-state `SessionState`, `LiveEvent`, `AppMode`, `AnswerProfile`, `SystemPromptBuilder`. |
| `audio-engine` | `crates/audio-engine` | Sample format conversion (`f32`/`i24`/`i16`), multi-channel mono downmix, Hann-windowed sinc resampling to 16 kHz, RMS/peak metrics, bounded drop-oldest queue, `CombinedMixer`. |
| `audio-windows` | `crates/audio-windows` | Windows WASAPI loopback, microphone capture, per-process loopback (`ActivateAudioInterfaceAsync`), finite event waits (`wait_for_event(20)`), Bluetooth HFP & USB device detection. |
| `audio-linux` | `crates/audio-linux` | Linux PipeWire/PulseAudio monitor & source capture, `pactl`/`wpctl` node enumeration. |
| `gemini-client` | `crates/gemini-client` | Official `v1beta` WebSocket Live client (`tokio-tungstenite` + `rustls`), REST `models`, `streamGenerateContent` SSE, Files API upload/delete, `SecretString` redaction. |
| `session-manager` | `crates/session-manager` | 11-state FSM, `CancellationToken` lifecycle, `goAway` preemptive reconnect with `sessionResumption` handle, capped exponential backoff + jitter, hard-stop on `429`/auth errors. |
| `quota-manager` | `crates/quota-manager` | `FreeOnly` strict model allowlist & block rules, `CreditsPaid` local cost math, daily/session/USD thresholds, `is_local_estimate = true`. |
| `secure-storage` | `crates/secure-storage` | `keyring` v3 OS secret store (`windows-native` / `sync-secret-service` + `crypto-rust`) and `InMemorySecretStore` for tests. |
| `screen-capture` | `crates/screen-capture` | `xcap` monitor/window/region capture (off by default), JPEG compression, `32x32` luma thumbnail diffing. |
| `knowledge-base` | `crates/knowledge-base` | SQLite topic workspaces (`echo_kb.db`), local TXT/MD/Code/DOCX/PDF text extraction, Gemini Files API 48h TTL tracking & cleanup. |
| `diagnostics` | `crates/diagnostics` | 7-component health registry, rolling latency averages, secret-redacting log ring buffer, anonymized JSON export. |
| `echo-ai` | `src-tauri` | Tauri 2 host, `AppDatabase` (`rusqlite` bundled WAL + `spawn_blocking`), IPC commands, system tray, global shortcuts, `main` & `overlay` windows. |
| `mock-server` | `tests/mock-server` | Offline WebSocket + HTTP mock Gemini server for zero-quota integration and stress testing. |

---

## 3. Audio Engine (`audio-engine`, `audio-windows`, `audio-linux`)

- **Target Wire Format:** `16,000 Hz`, mono, signed 16-bit little-endian PCM (`PCM16`).
- **Format Normalization & Downmix:** Incoming frames (`f32`, `i24`-in-`i32`, `i16`) are normalized to floating-point samples and downmixed across arbitrary channel counts into mono.
- **Hann-Windowed Sinc Resampler:** Hardware sample rates (e.g., `44.1 kHz` on legacy USB interfaces or `48 kHz` WASAPI/PipeWire streams) are dynamically resampled to `16 kHz` using a Hann-windowed sinc filter.
- **Bounded Drop-Oldest Queue:** Audio chunks flow through a bounded queue that drops the oldest frames under backpressure, bounding end-to-end latency instead of accumulating stale audio.
- **Soft-Clipped `CombinedMixer`:** When capturing both system audio and microphone simultaneously, `CombinedMixer` sums both normalized mono streams and applies soft clipping to prevent harsh digital wrap-around distortion.
- **Platform Backends:**
  - **Windows (`audio-windows`):** Uses `wasapi` with finite event waits (`wait_for_event(20)`) to avoid deadlocks on device disconnect, supports per-process loopback via `ActivateAudioInterfaceAsync` (Windows 10 Build 20348+ / Windows 11), and detects Bluetooth HFP degradation.
  - **Linux (`audio-linux`):** Uses PipeWire/PulseAudio monitor and source streams with `pactl`/`wpctl` node enumeration.

---

## 4. Gemini Live WebSocket & REST Client (`gemini-client`)

- **Endpoint:** Official `v1beta` WebSocket endpoint (`BidiGenerateContent`) over TLS (`tokio-tungstenite` + pure-Rust `rustls` with OS native roots).
- **Authentication:** API keys are wrapped in `SecretString` (whose `Debug` and `Display` implementations render `[REDACTED]`) and sent exclusively in the `x-goog-api-key` HTTP upgrade/request header—never in URL query parameters.
- **Active Model Protocol Rules:**
  - Live sessions configure `responseModalities: ["AUDIO"]` alongside `outputAudioTranscription: {}`. Echo AI renders the streaming `outputAudioTranscription` text silently in the UI and discards 24 kHz output audio by default.
  - `contextWindowCompression` (sliding window) and `sessionResumption` are enabled to support long sessions.
- **Preemptive `goAway` Handling:** When the server sends a `goAway` notice (~60 seconds before the ~10-minute connection limit), `gemini-client` surfaces the event so `session-manager` can seamlessly reconnect using the latest `sessionResumptionUpdate.newHandle`.
- **REST Capabilities:** Supports `models` listing, `streamGenerateContent` SSE (for text/screen queries), and Gemini Files API upload/delete.

---

## 5. Session Manager & 11-State FSM (`session-manager`)

`SessionState` (`crates/echo-core/src/session.rs`) defines an explicit 11-state finite state machine:

```text
Idle -> Connecting -> Ready -> Listening -> Processing -> Responding
                                  ^            |             |
                                  |____________|_____________|
                                  |
                         Paused / Reconnecting / QuotaExceeded / Error -> Stopped
```

All 11 states:
1. `Idle`
2. `Connecting`
3. `Ready`
4. `Listening`
5. `Processing`
6. `Responding`
7. `Paused`
8. `Reconnecting`
9. `QuotaExceeded`
10. `Error`
11. `Stopped`

- **Lifecycle & Cancellation:** Managed via `tokio_util::sync::CancellationToken` so stopping or switching modes cleanly aborts capture, queue, and socket tasks.
- **Backoff & Hard-Stop Rules:** Transient network drops transition through `Reconnecting` with capped exponential backoff + jitter. `429 RESOURCE_EXHAUSTED` and authentication failures transition directly to `QuotaExceeded` or `Error` with **zero** automatic retry loops or key rotation.

---

## 6. Tauri 2 IPC & Frontend Architecture (`src-tauri` & `src/`)

- **Streaming Channel:** `LiveEvent` updates are streamed from Rust to React via `tauri::ipc::Channel<LiveEvent>`, including `StateChanged`, `AudioLevel` (throttled to ~25 Hz), `InputTranscript`, `QuestionDetected`, `OutputTranscriptDelta`, `OutputTurnComplete`, `Interrupted`, `UsageUpdate`, `LatencyUpdate`, `Warning`, and `Error`.
- **Scoped Window Messaging:** Cross-window updates to the floating `#overlay` window use scoped `emit_to` targeting rather than global broadcasts.
- **Persistence:** `AppDatabase` (`rusqlite` with bundled SQLite in WAL mode) runs blocking database operations inside `tokio::task::spawn_blocking`.
- **Frontend Rendering:**
  - Audio level meters update via `useRef` + `requestAnimationFrame` (`rAF`) to avoid React re-render overhead at 25 Hz.
  - `MarkdownRenderer.tsx` chains `rehype-sanitize` **before** `rehype-katex` (`trust: false`, no `rehype-raw`, no `dangerouslySetInnerHTML`) to prevent XSS and malicious LaTeX directives.
- **Least-Privilege Capabilities:** `src-tauri/tauri.conf.json` enforces a strict CSP (`connect-src 'self' ipc: http://ipc.localhost;`) and separates `main` (`capabilities/default.json`) and `overlay` (`capabilities/overlay.json`) permissions.

---

## 7. Security, Quota, Screen & Knowledge Subsystems

- **`QuotaManager` (`quota-manager`):** Enforces `FreeOnly` mode by default using an explicit Free Tier model allowlist, blocking paid-only models and explicit context caching. `CreditsPaid` mode tracks local token/USD estimates (`is_local_estimate = true`) against daily and per-session thresholds.
- **`KeyringSecretStore` (`secure-storage`):** Stores the Google AI Studio API key in Windows Credential Manager or Linux Secret Service (`org.freedesktop.secrets`), never in SQLite or JSON config files.
- **`ScreenCapture` (`screen-capture`):** Disabled by default (`screen_capture.enabled = false`). Captures via `xcap`, downscales to `<= 1280px`, encodes to JPEG, and skips duplicate frames using a `32x32` luma thumbnail diff.
- **`KnowledgeBase` (`knowledge-base`):** Stores topic workspaces and extracted text locally in `echo_kb.db` (TXT, MD, source code, DOCX, basic PDF streams) and tracks optional Gemini Files API uploads with 48-hour TTL cleanup.

---

## 8. Architectural Limitations

- **Cloud-Only Inference:** Requires an active internet connection and a valid Google AI Studio API key; no local LLM or offline STT fallback exists in `v0.1.0`.
- **No Remote Billing API:** Clients cannot query whether Cloud Billing is attached to an arbitrary Google API key; billing safety relies on `FreeOnly` allowlists and user project hygiene.
- **Platform Constraints:** See [`docs/KNOWN_LIMITATIONS.md`](./docs/KNOWN_LIMITATIONS.md) for Windows 11 Build 20348+ process-loopback requirements, Bluetooth HFP behavior, and Linux Wayland/PipeWire constraints.
