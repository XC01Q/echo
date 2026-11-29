# Echo AI — Security Policy

## Supported Versions

| Version | Supported | Notes |
| :--- | :--- | :--- |
| `0.4.x` | **Yes** | Current target milestone (`v0.4.0` — Fully Offline AI) |
| `0.3.x` | **Yes** | Hybrid Intelligence (`v0.3.0`) |
| `0.2.x` | **Yes** | Universal AI Provider Engine (`v0.2.0`) |
| `0.1.x` | **Yes** | Initial public release (`v0.1.0` / `v0.1.1`) |
| `< 0.1.0` | No | Pre-release development snapshots |

---

## Reporting a Vulnerability

Please report security vulnerabilities privately using **GitHub Private Vulnerability Reporting** (`Security` tab → `Advisories` → `Report a vulnerability` on the repository).

> [!CAUTION]
> **Do NOT open public GitHub issues for security vulnerabilities.**
> Never post API keys (`AIza...`, `sk-...`, `sk-ant-...`, `sk-or-...`, `gsk_...`), authentication tokens, unredacted diagnostic logs, local SQLite databases, or private conversation transcripts in public issues, discussions, or pull requests.

### Responsible Disclosure Timeline
- **Acknowledgment:** Within **72 hours** of receiving a private report.
- **Triage & Severity Assessment:** Within **7 days**, including reproduction confirmation and affected version scope.
- **Fix & Coordinated Disclosure:** Maintainers will work with the reporter on a fix and release advisory before public disclosure (targeting **30–90 days** depending on severity and complexity).

---

## Implemented Security Controls

### 1. Multi-Provider Secret Storage & Extended Redaction (`secure-storage`, `ai-providers`, `diagnostics`)
- All provider API keys are stored exclusively in the OS keyring via `KeyringSecretStore` (Windows Credential Manager on Windows, `org.freedesktop.secrets` D-Bus Secret Service on Linux) using validated entry IDs (`1..=64` ASCII `[a-zA-Z0-9_-]`) and Windows 2,560-byte UTF-16LE bounds checking.
- Keys are never persisted to SQLite (`echo.db`, `echo_kb.db`), JSON settings, `localStorage`, Git, or diagnostic exports.
- Authentication uses HTTP/WebSocket headers (`x-goog-api-key`, `x-api-key`, `Authorization: Bearer`)—never URL query parameters.
- `gemini_client::SecretString` masks `Debug`/`Display` output as `[REDACTED]`, and `diagnostics::redact_secrets` scrubs `AIza...`, Anthropic (`sk-ant-...`), OpenRouter (`sk-or-...`), OpenAI/DeepSeek (`sk-...`), Groq (`gsk_...`), `x-goog-api-key`, `x-api-key`, `Bearer`, and `?key=`/`&key=` patterns before log retention or export.

### 2. SSRF Protection & Redirect Blocking (`echo-core::provider`, `ai-providers`)
- `validate_provider_base_url` enforces:
  - `https://` required for all remote provider endpoints.
  - `http://` permitted **strictly** on loopback (`localhost`, `127.0.0.1`, `[::1]`) for `Ollama`, `LmStudio`, `LlamaCppServer`, and `OpenAiCompatible`.
  - Rejection of embedded credentials (`https://user:pass@...`), non-`http`/`https` schemes, `metadata.google.internal`/`metadata.goog`, and link-local/unspecified/multicast IPs (`169.254.0.0/16`, `0.0.0.0/8`, `fe80::/10`, and IPv4-mapped/IPv4-compatible IPv6 variants).
- `ai_providers::http::build_http_client` sets `redirect::Policy::none()` so `Authorization`, `x-api-key`, and `x-goog-api-key` headers are never forwarded to an HTTP redirect target.
- `local_stt::validate_loopback_stt_url` restricts `whisper-server` to loopback hosts (`localhost`, `127.0.0.1`, `[::1]`) with no embedded credentials and `redirect::Policy::none()`, ensuring raw audio never leaves the device.
- `local_stt::validate_model_download_url` restricts model downloads to `https://huggingface.co` and `https://*.hf.co`, while `local-stt::ModelManager` and `local-llm::LlmModelManager` enforce `Content-Range` resume validation, download/import byte caps (`2.5 GiB` / `4 GiB` for Whisper `.bin`; `16 GiB` / `32 GiB` for `.gguf`), SHA-256 verification, `b"GGUF"` magic-header checks on `.gguf` imports, symlink refusal, and `..` path-traversal rejection.
- `echo_core::validate_strict_offline_url` and `ai_providers::build_loopback_http_client` (`.no_proxy()`, `redirect::Policy::none()`) enforce strict loopback-only communication in `ProcessingMode::Offline`, rejecting all cloud providers across sessions, text queries, Knowledge Base retrieval, and screen capture. All mutating, download, import, delete, and preset Tauri commands enforce `require_main_window(&window)?`.

### 3. Untrusted Data, DOCX Hardening & XSS Defense (`echo-core`, `knowledge-base`, `src/`)
- Spoken audio transcripts, screen captures, workspace documents, and AI replies are treated as **untrusted external data** with `[UNTRUSTED_DATA_BOUNDARY]` prompt framing.
- `knowledge-base` enforces strict size, entry-count, and XML depth/containment limits for DOCX/ZIP/XML ingestion.
- Frontend Markdown + math rendering (`src/components/MarkdownRenderer.tsx`) never uses `rehype-raw` or `dangerouslySetInnerHTML`; `rehype-sanitize` runs **before** `rehype-katex` with `trust: false`.

### 4. Tauri 2 Least-Privilege Isolation (`src-tauri/`)
- Strict Content Security Policy in `src-tauri/tauri.conf.json` (`connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none';`).
- Separate capability files for `main` (`capabilities/default.json`) and `overlay` (`capabilities/overlay.json`), omitting shell or arbitrary filesystem wildcard grants.
- TLS uses pure-Rust `rustls` with OS native certificate roots; certificate verification is never disabled.
