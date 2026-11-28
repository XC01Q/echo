# Echo AI — Google Gemini API & Live API Technical Research

**Verification Date:** `2026-11-25`  
**Research Agent:** R1 — Gemini API Research Agent  
**Official Sources:**
- Live API Overview: https://ai.google.dev/gemini-api/docs/live
- Live API Guide: https://ai.google.dev/gemini-api/docs/live-guide
- Live API Tools & Session Management: https://ai.google.dev/gemini-api/docs/live-tools | https://ai.google.dev/gemini-api/docs/live-session
- Live API WebSocket Reference: https://ai.google.dev/api/live
- Models & Deprecations: https://ai.google.dev/gemini-api/docs/models | https://ai.google.dev/gemini-api/docs/deprecations
- Pricing & Rate Limits: https://ai.google.dev/gemini-api/docs/pricing | https://ai.google.dev/gemini-api/docs/rate-limits | https://aistudio.google.com/rate-limit
- Files / Caching / File Search: https://ai.google.dev/gemini-api/docs/files | https://ai.google.dev/gemini-api/docs/caching | https://ai.google.dev/gemini-api/docs/file-search

---

## 1. Current Gemini Live API Model IDs (Verified 2026-11-25)

### Active Live Models
| Model ID | Status | Free Tier? | Key Capabilities |
| :--- | :--- | :--- | :--- |
| `gemini-3.8-live` | **Active (Default)** | **Yes** | Low-latency native audio-to-audio, video/image frames, built-in affective dialogue, proactive audio permanently enabled by default, dynamic multilingual switching, non-blocking tool calling. |
| `gemini-3.8-live-extended-thinking` | **Active** | **Yes** | Background extended reasoning (`thinkingConfig`), conversational fillers during multi-step tools, requires `NON_BLOCKING` function declarations. |

### Legacy / Shut-Down Models (Do Not Use as Default)
| Model ID | Status | Free Tier? | Notes |
| :--- | :--- | :--- | :--- |
| `gemini-2.5-flash-native-audio-preview-12-2025` | Legacy (shutdown 2027-03-31) | **No (Paid Only)** | Excluded from FreeOnly allowlist. |
| `gemini-3.1-flash-live-preview` | **Shut Down (2026-11-17)** | N/A | Do not use. |
| `gemini-live-2.5-flash-preview` | **Shut Down (2025-12-09)** | N/A | Do not use. |
| `gemini-2.0-flash-live-001` | **Shut Down (2025-12-09)** | N/A | Do not use. |

### Companion Non-Live Models (Text Assistant / Silent Generation)
- `gemini-3.8-flash` (`generateContent` / `streamGenerateContent`)
- `gemini-3.5-flash-lite`
- `gemini-2.5-flash`
- Embeddings (File Search): `gemini-embedding-2`, `gemini-embedding-001`

---

## 2. WebSocket Endpoint & Authentication

- **Standard Production (`v1beta`):**
  `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`
- **Alpha (`v1alpha`):**
  `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1alpha.GenerativeService.BidiGenerateContent`
- **Authentication:**
  Echo uses the **`x-goog-api-key`** HTTP upgrade header (preferred over `?key=` query string so the API key never appears in proxy or URL logs).

---

## 3. Live API WebSocket Protocol

### Client -> Server (`BidiGenerateContentClientMessage`)
Each JSON frame must have **exactly one** top-level field: `setup`, `realtimeInput`, `clientContent`, or `toolResponse`.

1. **`setup`** (first message; wait for `setupComplete` before streaming):
   - `model`: `"models/gemini-3.8-live"` (or `"models/gemini-3.8-live-extended-thinking"`).
   - `generationConfig`: `{ "responseModalities": ["AUDIO"] }` (plus optional `thinkingConfig` for extended-thinking variant).
     - **Unsupported / Error fields on `gemini-3.8-live`:** Do **not** pass `["TEXT"]`, `["AUDIO", "TEXT"]`, `enableAffectiveDialog`, `languageCode`, `responseSchema`, `responseJsonSchema`, `responseMimeType`, `responseLogprobs`, `logprobs`, or `proactiveAudio: false`. Enforce response language via `systemInstruction`.
   - `systemInstruction`: `{ "parts": [{ "text": "..." }] }`
   - `inputAudioTranscription`: `{}` (user speech transcript)
   - `outputAudioTranscription`: `{}` (streaming text transcript of assistant answer)
   - `sessionResumption`: `{}` initially, or `{ "handle": "<newHandle>" }` on reconnect
   - `contextWindowCompression`: `{ "triggerTokens": 25000, "slidingWindow": { "targetTokens": 12500 } }`
   - `realtimeInputConfig`: `{ "automaticActivityDetection": { "disabled": false, "startOfSpeechSensitivity": "START_SENSITIVITY_LOW", "endOfSpeechSensitivity": "END_SENSITIVITY_LOW", "prefixPaddingMs": 300, "silenceDurationMs": 1000 } }`

2. **`realtimeInput`**:
   - `audio`: `{ "mimeType": "audio/pcm;rate=16000", "data": "<base64>" }`
   - `video`: `{ "mimeType": "image/jpeg", "data": "<base64>" }` (up to 1 FPS)
   - `text`: continuous text stream chunk
   - `activityStart`: `{}` / `activityEnd`: `{}` (only when `automaticActivityDetection.disabled = true`)
   - Note: `mediaChunks` is deprecated — use `audio` / `video`.

3. **`clientContent`**:
   - `{ "turns": [{ "role": "user", "parts": [{ "text": "..." }] }], "turnComplete": true }` (used for Manual Answer / "Answer Now" prompts or context injection; never for function responses).

4. **`toolResponse`**:
   - `{ "functionResponses": [{ "id": "...", "name": "...", "response": { ... } }] }`

### Server -> Client (`BidiGenerateContentServerMessage`)
- `setupComplete`: `{}`
- `serverContent`:
  - `modelTurn.parts[].inlineData` (`audio/pcm;rate=24000`) — discarded/muted by default in Echo
  - `inputTranscription.text` — user/system speech transcription
  - `outputTranscription.text` — streaming answer text displayed in Echo UI
  - `generationComplete`, `turnComplete`, `interrupted`
- `toolCall` / `toolCallCancellation`
- `goAway`: `{ "timeLeft": "..." }` (~60s warning before forced disconnect)
- `sessionResumptionUpdate`: `{ "newHandle": "...", "resumable": true|false }`
- `usageMetadata`: token counts (`promptTokenCount`, `responseTokenCount`, `totalTokenCount`)

---

## 4. Audio Specifications

- **Input (Client -> Server):** 16-bit signed PCM, **16000 Hz**, little-endian, **mono (1 channel)**, MIME `"audio/pcm;rate=16000"`, ~25 tokens/sec.
- **Output (Server -> Client):** 16-bit signed PCM, **24000 Hz**, little-endian, mono. Echo suppresses audio playback by default and renders `outputTranscription.text`.

---

## 5. Session Limits & Resumption

- **Context Window:** 128k tokens (~15 min audio-only or ~2 min audio+video without compression).
- **WebSocket Connection Cap:** ~10 minutes per connection even with compression enabled.
- **Mitigation:** Enable `contextWindowCompression` + `sessionResumption`, capture `sessionResumptionUpdate.newHandle`, and preemptively open a fresh WebSocket with `sessionResumption: { handle }` when `goAway` arrives.

---

## 6. Files API, Context Caching & File Search

- **Files API:** Free (20 GB/project, 2 GB/file, 48-hour retention). Supports `DELETE` via REST API.
- **Implicit Context Caching:** Enabled automatically on Gemini 2.5+/3.x+ (4,096 min tokens on 3.x).
- **Explicit Context Caching:** Restricted (`TotalCachedContentStorageTokensPerModelFreeTier = 0` on Free Tier) — do not attempt in `FreeOnly` mode.
- **File Search (RAG):** 1 GB store free, query embeddings free, indexing billed at embedding rate (check quota mode before invoking).

---

## 7. Rate Limits & Free Tier Notes

- Quotas are enforced per **Google Cloud project** (RPM, TPM, RPD, concurrent sessions).
- Exhaustion returns `429 RESOURCE_EXHAUSTED` with zero cost on an unbilled AI Studio project.
- Google does not publish static hardcoded Free Tier RPM/TPM/concurrent numbers for `gemini-3.8-live` in public docs — live project limits must be checked in Google AI Studio (`https://aistudio.google.com/rate-limit`).
- Paid pricing (`gemini-3.8-live`): Text In `$0.75/1M`, Audio In `$3.00/1M`, Image/Video In `$1.00/1M`, Text Out `$4.50/1M`, Audio Out `$12.00/1M`.
