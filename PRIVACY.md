# Echo AI — Privacy Notice & Data Handling

This document explains what data Echo AI captures, what is stored locally, what is transmitted to third-party AI providers, and your responsibilities when using the application.

---

## 1. Audio & Screen Capture Behavior

- **Audio Capture:** Echo AI only captures audio when you explicitly start an audio device test or a live session. An always-visible indicator shows active capture state. Raw audio (`16 kHz` PCM16) is streamed in memory and is **never saved to disk by default**.
- **Screen Capture:** Disabled by default (`screen_capture.enabled = false`). When enabled or manually triggered, frames are downscaled (`<= 1280px`), JPEG-compressed, and deduplicated (`32x32` luma diff) before transmission. Unchanged frames are skipped.

---

## 2. What Is Transmitted to Configured AI Providers

Echo AI has **no intermediary backend server**—your desktop connects directly to the AI provider endpoints you configure (via `HTTPS`, or `http://localhost` / `127.0.0.1` / `[::1]` strictly for local loopback servers) using your own API keys:
- **Google Gemini Live (`BidiGenerateContent`):** Streams 16 kHz mono PCM16 audio, optional JPEG screen frames, prompts, and Knowledge Base context to `generativelanguage.googleapis.com` (and optional Gemini Files API uploads with a 48-hour TTL).
- **Cloud REST/SSE Providers (Gemini REST, OpenAI, Anthropic Claude, OpenRouter, Groq, DeepSeek, OpenAI-Compatible):** Transmit text prompts, conversation history, active Knowledge Base workspace context, and optional JPEG screen frames (when vision is enabled and triggered).
- **Hybrid Mode (`ProcessingMode::Hybrid`, `v0.3.0`):**
  - **Raw audio stays 100% local:** Audio is segmented on-device by `SpeechSegmenter` and transcribed locally by `whisper-server` (strictly validated to loopback `localhost` / `127.0.0.1` / `[::1]`) or `whisper-cli`. Zero raw audio is ever uploaded to any cloud LLM (`audio_seconds_sent == 0`).
  - **Screen images are off by default:** `local_stt.hybrid_send_images` defaults to `false` (`image_frames_sent == 0`).
  - **Important Cloud Text Disclosure:** Local STT keeps **raw audio** on your machine, **not** your text queries. Once speech is transcribed to text, sanitized transcript text and the bounded rolling conversation context (`context_window_turns`) are still sent to your configured Cloud LLM provider (unless you use `LiveTranscription` mode, which makes zero LLM calls, or wait for `v0.4.0` Offline Mode with a local LLM). Do not send confidential or PII-heavy conversations to free-tier or untrusted cloud text APIs.
- **Fully Offline Mode (`ProcessingMode::Offline`, `v0.4.0`):**
  - **Zero External Network Calls:** When Strict Offline (`offline_settings.strict_offline = true`, default) is active, audio capture, `SpeechSegmenter` VAD, local Whisper STT, Knowledge Base context (`build_offline_workspace_summary`), and LLM inference (`Ollama`, `LM Studio`, `llama.cpp`) all stay strictly on loopback (`localhost` / `127.0.0.1` / `[::1]`) with system HTTP proxies bypassed (`.no_proxy()`).
  - **Cloud & Remote Endpoints Blocked:** Cloud providers, non-loopback URLs, remote Knowledge Base file deletions, and remote screen-frame uploads are rejected in `ProcessingMode::Offline` (`audio_seconds_sent == 0`). Hardware/Vulkan probing (`sysinfo` + `ash`) inspects only local machine resources.

---

## 3. Multi-Provider API Key Storage & Local Databases

- **Multi-Key OS Keyring Storage:** Each configured provider's API key is stored exclusively in your operating system's native secret store via `KeyringSecretStore` (Windows Credential Manager on Windows, `org.freedesktop.secrets` D-Bus Secret Service on Linux) under validated per-provider entry IDs (`[a-zA-Z0-9_-]`, max 64 chars). API keys are never written to SQLite, JSON settings, `localStorage`, or diagnostic exports.
- **Local SQLite Databases:** Provider configurations (excluding secrets), conversation transcripts, session metadata, and Knowledge Base workspaces are stored locally in `echo.db` and `echo_kb.db` inside your OS app data directory (`%APPDATA%\ai.echo.assistant` on Windows; `$XDG_DATA_HOME/ai.echo.assistant` on Linux).
- **History Deletion:** You can delete individual conversation sessions, clear history, remove provider configurations and their keyring secrets, or delete Knowledge Base workspaces and remote Gemini Files API uploads at any time from the UI.

---

## 4. Multi-Provider Billing Tiers & Terms of Service

Third-party AI providers have different pricing, rate limits, and data-retention policies:

- **Billing Tiers in Echo AI (`PricingTier`):**
  - `LocalFree`: Local inference on your own hardware (zero provider billing).
  - `VerifiedFreeTier`: Verified free cloud tier (e.g., Google Gemini Free Tier allowlist or OpenRouter `:free` models).
  - `PotentiallyPaid`: Cloud providers or models that may incur charges (e.g., OpenAI, Anthropic, Groq, DeepSeek, or paid Gemini/OpenRouter models).
  - `UnknownPricing`: Custom or unverified endpoints; treated conservatively as potentially billable.
- **Free Tier Data Usage Notice:** Free-tier cloud APIs (such as Google Gemini Free Tier without Cloud Billing linked) may allow the provider to use submitted inputs and outputs for product improvement or model training under that vendor's terms. **Do not stream confidential, personal (PII), regulated, or proprietary data on free-tier cloud APIs.**
- **Paid Tier & Regional Terms (EEA, UK, Switzerland):** Review each vendor's current Terms of Service and regional requirements (for example, Google's Gemini API Additional Terms specify Paid Services for users in the EEA, UK, or Switzerland).
- **No Remote Billing Verification:** Echo AI enforces local `FreeOnly` allowlists and `429` hard stops, but cannot remotely query any vendor to verify whether a supplied API key is linked to a billed account.

---

## 5. Legal Consent Responsibility

Recording, capturing, or transcribing meetings, calls, or conversations may be subject to two-party or all-party consent laws in your jurisdiction. **You are solely responsible for informing participants and obtaining required consent before capturing or transcribing any conversation.**
