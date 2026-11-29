# Echo AI — Universal AI Provider Engine (`v0.2.0`)

Echo AI `v0.2.0` introduces the **Universal AI Provider Engine** (`crates/echo-core/src/provider.rs` and `crates/ai-providers`), decoupling session, UI, and quota management from any single vendor while preserving backward compatibility with the Google Gemini Live API.

---

## 1. Supported Providers & Protocol Endpoints

| Provider (`ProviderKind`) | Adapter | Default Base URL | Auth Header | Protocols |
| :--- | :--- | :--- | :--- | :--- |
| **Google Gemini (`gemini`)** | `GeminiProviderAdapter` | `https://generativelanguage.googleapis.com/v1beta` | `x-goog-api-key` | Live WebSocket (`BidiGenerateContent`) + REST `streamGenerateContent` SSE + `/models` |
| **OpenAI (`openai`)** | `OpenAiCompatibleProvider` | `https://api.openai.com/v1` | `Authorization: Bearer` | REST `/chat/completions` (SSE) + `/models` |
| **Anthropic Claude (`anthropic`)** | `AnthropicProvider` | `https://api.anthropic.com/v1` | `x-api-key` (`anthropic-version: 2023-06-01`) | REST `/messages` (SSE) + `/models` |
| **OpenRouter (`open_router`)** | `OpenAiCompatibleProvider` | `https://openrouter.ai/api/v1` | `Authorization: Bearer` (+ `HTTP-Referer`, `X-Title`) | REST `/chat/completions` (SSE) + `/models` |
| **Groq (`groq`)** | `OpenAiCompatibleProvider` | `https://api.groq.com/openai/v1` | `Authorization: Bearer` | REST `/chat/completions` (SSE) + `/models` |
| **DeepSeek (`deep_seek`)** | `OpenAiCompatibleProvider` | `https://api.deepseek.com/v1` | `Authorization: Bearer` | REST `/chat/completions` (SSE) + `/models` |
| **OpenAI-Compatible (`open_ai_compatible`)** | `OpenAiCompatibleProvider` | User-specified (`https://` remote or `http://` loopback) | Optional `Authorization: Bearer` | REST `/chat/completions` (SSE) + `/models` |

> [!NOTE]
> **Upcoming Local Engines (`v0.4.0`):** `ProviderKind::Ollama` (`http://127.0.0.1:11434`), `ProviderKind::LmStudio` (`http://127.0.0.1:1234/v1`), and `ProviderKind::LlamaCppServer` (`http://127.0.0.1:8080/v1`) are modeled in `echo-core` and routed through `OpenAiCompatibleProvider` for future offline support, with full local Model Manager and AMD Radeon 780M Vulkan integration planned for `v0.4.0`.

---

## 2. Capability Matrix (`ProviderCapabilities`)

| Provider | Native Audio (Live WS) | Text Input / Output | Vision (Screen) | SSE Streaming | Function Calling | Session Resumption | Model Discovery | Default Max Context |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Google Gemini** | Yes | Yes | Yes | Yes | Yes | Yes | Yes | `1,048,576` |
| **OpenAI** | No | Yes | Yes | Yes | Yes | No | Yes | `128,000` |
| **Anthropic Claude** | No | Yes | Yes | Yes | Yes | No | Yes | `200,000` |
| **OpenRouter** | No | Yes | Yes | Yes | Yes | No | Yes | Provider-defined |
| **Groq** | No | Yes | Yes | Yes | Yes | No | Yes | `131,072` |
| **DeepSeek** | No | Yes | No | Yes | Yes | No | Yes | `64,000` |
| **OpenAI-Compatible** | No | Yes | No | Yes | No | No | Yes | Provider-defined |

- **Live Audio Fallback:** Only `ProviderKind::Gemini` currently supports `native_audio` (`BidiGenerateContent` WebSocket). Non-audio cloud providers support text, SSE streaming, and vision (where enabled) via `TextGenerationProvider` and `VisionProvider`; local STT pre-transcription (`Whisper.cpp` + VAD) for routing spoken audio to any text provider is planned for `v0.3.0`.

---

## 3. Billing Guardrails: `FreeOnly` vs `CreditsPaid`

Echo AI's `QuotaManager` (`crates/quota-manager`) classifies every provider and model using `PricingTier`:

- **`LocalFree`:** Local loopback inference on user hardware (`Ollama`, `LmStudio`, `LlamaCppServer`).
- **`VerifiedFreeTier`:** Models verified to offer a free tier:
  - Google Gemini Free Tier allowlist (`gemini-3.8-live`, `gemini-3.8-live-extended-thinking`, `gemini-3.8-flash`, `gemini-3.5-flash-lite`, `gemini-2.5-flash`).
  - OpenRouter models ending with `:free`.
- **`PotentiallyPaid`:** Providers or models that may incur vendor charges (e.g., OpenAI, Anthropic, Groq, DeepSeek, or non-`:free` OpenRouter models).
- **`UnknownPricing`:** Custom `OpenAiCompatible` endpoints or unrecognized models.

### Guardrail Behavior
- **`FreeOnly` (Default):**
  - Allows `LocalFree` and `VerifiedFreeTier` models only.
  - Blocks `PotentiallyPaid` and `UnknownPricing` providers/models before any request is sent.
  - Hard-stops on `429` rate-limit responses with zero automatic retry loops or key rotation.
- **`CreditsPaid`:**
  - Requires explicit user opt-in (`paid_consent_acknowledged`) and tracks local token/USD estimates (`is_local_estimate = true`) against configurable daily and per-session thresholds.
  - **No Remote Billing Guarantee:** Echo AI cannot query third-party billing APIs to verify whether a key is attached to a billed account.

---

## 4. URL Validation, Redirect & Secret Security

- **SSRF & Scheme Validation (`validate_provider_base_url` in `crates/echo-core/src/provider.rs`):**
  - Rejects empty/malformed URLs and embedded credentials (`https://user:pass@...`).
  - Requires `https://` for all remote endpoints.
  - Permits `http://` **strictly** on loopback (`localhost`, `127.0.0.1`, `[::1]`) for `Ollama`, `LmStudio`, `LlamaCppServer`, and `OpenAiCompatible`.
  - Blocks `metadata.google.internal`, `metadata.goog`, and link-local/unspecified/multicast IPs (`169.254.0.0/16`, `0.0.0.0/8`, `fe80::/10`, and IPv4-mapped/compatible IPv6 addresses).
- **No Credential-Leaking Redirects (`crates/ai-providers/src/http.rs`):**
  - `build_http_client` configures `reqwest::redirect::Policy::none()` so `Authorization`, `x-api-key`, and `x-goog-api-key` headers are never forwarded to an HTTP redirect target.
- **OS Keyring & Log Redaction:**
  - Secrets are stored per provider in `KeyringSecretStore` (`crates/secure-storage`) using validated ASCII IDs (`1..=64` `[a-zA-Z0-9_-]`), never in SQLite or JSON.
  - `diagnostics::redact_secrets` scrubs `AIza...`, `sk-ant-...`, `sk-or-...`, `sk-...`, `gsk_...`, `x-goog-api-key`, `x-api-key`, `Bearer`, and `?key=`/`&key=` before log retention or export.

---

## 5. Mock Contract Test Scope vs. Real Vendor APIs

- **Offline Contract Tests:** All workspace tests (`cargo test --workspace --locked`) run against local loopback mock servers (`tests/mock-server` and `ai-providers` loopback test helpers) covering Gemini, Anthropic, and OpenAI-compatible request formatting, SSE streaming, error classification, `429` hard stops, and secret redaction.
- **No Live Paid API Calls in CI:** CI never calls live Google, OpenAI, Anthropic, OpenRouter, Groq, or DeepSeek endpoints and requires zero vendor API keys. Real-vendor behavior should be verified manually with your own API key and desired billing tier.
