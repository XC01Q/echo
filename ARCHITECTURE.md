# Echo AI — System Architecture

## Data Pipelines

```text
System Audio / Mic / App Process
  -> audio-windows (WASAPI) / audio-linux (PipeWire)
  -> audio-engine (f32/i24/i16 -> mono 16kHz PCM16, bounded drop-oldest queue)
  -> session-manager (11-state FSM, goAway resumption, exponential backoff + jitter)
  -> gemini-client (wss://.../v1beta/...BidiGenerateContent, x-goog-api-key header)
  -> Cloud Gemini Live API (responseModalities: ["AUDIO"] + outputAudioTranscription)
  -> tauri::ipc::Channel<LiveEvent> (throttled 25 Hz audio meter + streaming text)
  -> React Frontend / #overlay (useRef+rAF meter, rehype-sanitize -> rehype-katex)
```

Optional Multimodal Screen Pipeline:
```text
Screen / Window / Region -> screen-capture (xcap + resize <= 1280px + JPEG + 32x32 luma diff)
  -> session-manager (realtimeInput.video) or REST streamGenerateContent
```

## Workspace Crates
- `crates/echo-core`: Shared data contracts, error taxonomy (`EchoError`), `AudioCaptureBackend` trait, 11-state `SessionState`, `LiveEvent`, and `SystemPromptBuilder`.
- `crates/audio-engine`: Sample conversion, multi-channel mono downmix, Hann-windowed sinc resampling to 16 kHz, RMS/peak metrics, bounded drop-oldest queue, `CombinedMixer`.
- `crates/audio-windows`: Windows WASAPI loopback, mic, process loopback (`ActivateAudioInterfaceAsync`), finite event waits (`wait_for_event(20)`), Bluetooth HFP & USB detection.
- `crates/audio-linux`: PipeWire/PulseAudio monitor & source capture, `pactl`/`wpctl` node enumeration.
- `crates/gemini-client`: Official `v1beta` WebSocket Live client (`tokio-tungstenite` + `rustls`), REST `models`, `streamGenerateContent` SSE, Files API upload/delete, `SecretString` redaction.
- `crates/session-manager`: 11-state FSM, `CancellationToken` lifecycle, `goAway` preemptive reconnect with `sessionResumption` handle, capped backoff+jitter, no retries on 429/auth errors.
- `crates/quota-manager`: `FreeOnly` strict allowlist & block rules, `CreditsPaid` local cost math, daily/session/USD thresholds, `is_local_estimate = true`.
- `crates/secure-storage`: `keyring` v3 OS secret store (`windows-native` / `sync-secret-service` + `crypto-rust`) + `InMemorySecretStore`.
- `crates/screen-capture`: `xcap` monitor/window/region capture (off by default), JPEG compression, luma thumbnail diffing.
- `crates/knowledge-base`: SQLite topic workspaces, local TXT/MD/Code/DOCX/PDF text extraction, Gemini Files API 48h TTL tracking & cleanup.
- `crates/diagnostics`: 7-component health registry, rolling latency averages, secret-redacting log ring buffer, anonymized JSON export.
- `src-tauri/`: Tauri 2 host, `AppDatabase` (`rusqlite` bundled WAL + `spawn_blocking`), IPC commands, system tray, global shortcuts, `main` & `overlay` windows.
- `tests/mock-server/`: Local WebSocket + HTTP mock Gemini server for zero-quota integration and stress testing.
