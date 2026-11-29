# Echo AI — Performance Architecture & Benchmarks

**Updated:** `2026-11-30`

## 1. Architecture & Optimizations Implemented
- **Optional Local AI & Hardware-Aware Memory Budgeting (`crates/local-stt`, `crates/local-llm`):**
  - Cloud mode performs zero local neural inference; Hybrid (`v0.3.0`) and Offline (`v0.4.0`) modes delegate Whisper STT and LLM inference to external loopback engines (`whisper-server`/`whisper-cli` and `Ollama`/`LM Studio`/`llama-server`) rather than bloating the Echo AI binary.
  - `crates/local-llm/src/hardware.rs` probes CPU/RAM via `sysinfo` and runtime Vulkan devices via `ash` (`features = ["loaded"]`, zero Vulkan SDK build/runtime dependency) with AMD Radeon 780M / RDNA3 UMA detection.
  - `check_offline_memory_budget` enforces `Whisper + LLM + KV cache <= 60%` of total RAM (`50%` in `Eco`) and `>= 4,096 MB` OS headroom across `Eco`, `Balanced`, `Performance`, and `Custom` presets.
- **Audio Engine (`crates/audio-engine`):**
  - Scratch buffers (`Vec<f32>`, `Vec<i16>`) are reused across chunks inside `StreamingResampler` and capture loops to avoid hot-path allocations.
  - Multi-channel audio is downmixed directly to mono before resampling (`16000 Hz`, `i16` little-endian).
  - Bounded `BoundedFrameQueue` and `tokio::sync::mpsc::try_send` drop oldest frames on backpressure so the OS audio callback thread never blocks.
- **Low-Latency IPC & UI (`src-tauri`, `src/components/AudioMeter.tsx`):**
  - Session events and audio levels stream over a scoped `tauri::ipc::Channel<LiveEvent>` rather than saturating the global pub/sub event bus.
  - Audio level events are throttled in `session-manager` to ~25 Hz (every 40 ms).
  - `AudioMeter.tsx` writes incoming RMS/peak levels into a `useRef` and renders via `requestAnimationFrame` (`transform: scaleY(...)` GPU compositing), causing **zero React VDOM re-renders** during audio streaming and pausing automatically when hidden or when `reduced_power_mode` is active.
- **Database & Network:**
  - `rusqlite` runs with `PRAGMA journal_mode = WAL`, `synchronous = NORMAL`, `busy_timeout = 5000`, and every query runs via `tauri::async_runtime::spawn_blocking`.
  - Screen Capture runs only when explicitly enabled/triggered, downscales frames (`<= 1280px`), encodes JPEG, and skips duplicate frames using a `32x32` luma diff threshold (`should_send_frame`).

## 2. Telemetry Instrumentation (`crates/diagnostics`)
`DiagnosticsEngine` tracks rolling 32-sample averages for:
- `capture_ms_avg` (Audio Capture Latency)
- `conversion_ms_avg` (Resampling & Format Conversion Latency)
- `ws_rtt_ms_avg` (WebSocket Ping/Pong RTT, cleanly separated from model inference latency)
- `first_token_ms_avg` (Time to First Visible Text)
- `total_response_ms_avg` (Total Response Time)

## 3. Observed Measurements (Phase 2 — Windows 11 x64)
- **Frontend Build (`vite build`):** Completed in `3.63s` (`npm.cmd run build` exit 0); Vitest unit suite (`2` files, `5` tests) passed.
- **Real Windows WASAPI Hardware Probe (`cargo test -p audio-windows -- --ignored --nocapture`):**
  - Enumerated `24` WASAPI audio endpoints and `250` desktop processes.
  - `SystemAudio` loopback: `62` frames in `2.515s`, avg cadence `40.57 ms` (~24.6 Hz target frame pacing), `max_rms=0.2257`, `max_peak=0.4798`.
  - `Microphone` input: `29` frames in `1.203s`, `max_rms=0.0001`, `max_peak=0.0002`.
  - `Combined` (loopback + mic mix): `34` frames in `1.206s`, `max_rms=0.2168`, `max_peak=0.2961`.
- **Local Mock Gemini WebSocket Timing (`tests/mock-server`):**
  - Loopback handshake + setup ack (`connect_setup_ms`): `3.09 ms`; first streamed text delta (`first_delta_ms`): `3.09 ms`.
- **Desktop GUI Smoke Launch (`target/release/echo-ai.exe`):**
  - Main Tauri process working set: `56.53 MB` (`10.3 MB` private bytes, `0.219s` CPU after launch).
  - Embedded WebView2 child process (`1` process observed at startup): `117.68 MB` working set.
  - Binary sizes: `echo-ai.exe` `19.26 MB`, NSIS installer `Echo AI_0.1.0_x64-setup.exe` `5.83 MiB`.
- **Unmeasured Items:** Live Google Cloud Gemini Live API RTT (no live AI Studio API key provided) and Linux PipeWire/GNOME Wayland runtime metrics (Windows 11 host). No estimated or fabricated runtime latency numbers are claimed.
