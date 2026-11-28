# Echo AI — Security Policy

## Supported Versions

| Version | Supported | Notes |
| :--- | :--- | :--- |
| `0.1.x` | **Yes** | Active security fixes and dependency updates |
| `< 0.1.0` | No | Pre-release development snapshots |

---

## Reporting a Vulnerability

Please report security vulnerabilities privately using **GitHub Private Vulnerability Reporting** (`Security` tab → `Advisories` → `Report a vulnerability` on the repository).

> [!CAUTION]
> **Do NOT open public GitHub issues for security vulnerabilities.**
> Never post API keys (`AIza...`), authentication tokens, unredacted diagnostic logs, local SQLite databases, or private conversation transcripts in public issues, discussions, or pull requests.

### Responsible Disclosure Timeline
- **Acknowledgment:** Within **72 hours** of receiving a private report.
- **Triage & Severity Assessment:** Within **7 days**, including reproduction confirmation and affected version scope.
- **Fix & Coordinated Disclosure:** Maintainers will work with the reporter on a fix and release advisory before public disclosure (targeting **30–90 days** depending on severity and complexity).

---

## Implemented Security Controls

### 1. Secret Storage & Key Hygiene (`secure-storage`, `gemini-client`, `diagnostics`)
- Google AI Studio API keys are stored exclusively in the OS keyring via `KeyringSecretStore` (Windows Credential Manager on Windows, `org.freedesktop.secrets` D-Bus Secret Service on Linux).
- Keys are never persisted to SQLite (`echo.db`, `echo_kb.db`), JSON settings, `localStorage`, Git, or diagnostic exports.
- Authentication uses the `x-goog-api-key` WebSocket HTTP upgrade header and REST request header rather than `?key=` URL query parameters.
- `gemini_client::SecretString` masks `Debug`/`Display` output as `[REDACTED]`, and `diagnostics::redact_secrets` scrubs `AIza...`, `x-goog-api-key`, `Bearer`, and `?key=` patterns before storage or export.

### 2. Untrusted Data & XSS Defense (`echo-core`, `src/`)
- Spoken audio transcripts, screen captures, workspace documents, and Gemini replies are treated as **untrusted external data**.
- `SystemPromptBuilder` inserts explicit `[UNTRUSTED_DATA_BOUNDARY]` framing around external context.
- Frontend Markdown + math rendering (`src/components/MarkdownRenderer.tsx`) never uses `rehype-raw` or `dangerouslySetInnerHTML`. `rehype-sanitize` runs **before** `rehype-katex` with `trust: false` to block HTML injection, `javascript:` URLs, and malicious LaTeX directives.

### 3. Tauri 2 Least-Privilege Isolation (`src-tauri/`)
- Strict Content Security Policy in `src-tauri/tauri.conf.json` (`connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none';`).
- Separate capability files for `main` (`capabilities/default.json`) and `overlay` (`capabilities/overlay.json`), omitting shell or arbitrary filesystem wildcard grants.
- TLS uses pure-Rust `rustls` with OS native certificate roots; certificate verification is never disabled.
