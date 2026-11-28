# Echo AI — Security Model

## Secret Storage & Key Hygiene
- Google AI Studio API keys are stored exclusively via `crates/secure-storage` (`KeyringSecretStore`: Windows Credential Manager on Windows, `org.freedesktop.secrets` D-Bus Secret Service on Linux).
- Keys are never persisted to SQLite (`echo.db`, `echo_kb.db`), JSON settings, `localStorage`, Git, or diagnostic exports.
- Authentication uses the `x-goog-api-key` WebSocket HTTP upgrade header and REST request header rather than `?key=` URL query parameters.
- `gemini_client::SecretString` masks `Debug`/`Display` as `[REDACTED]`, and `diagnostics::redact_secrets` scrubs `AIza...`, `x-goog-api-key`, `Bearer`, and `?key=` patterns before storage or export.

## Untrusted Data & XSS Defense
- Spoken audio transcripts, screen captures, workspace documents, and Gemini replies are treated as **untrusted external data**.
- `SystemPromptBuilder` inserts explicit `[UNTRUSTED_DATA_BOUNDARY]` framing around external context.
- Frontend Markdown + math rendering (`src/components/MarkdownRenderer.tsx`) never uses `rehype-raw` or `dangerouslySetInnerHTML`. `rehypeSanitize` runs **before** `rehypeKatex` with `trust: false` to block HTML injection, `javascript:` URLs, and malicious LaTeX directives.

## Tauri 2 Least-Privilege Isolation
- Strict CSP in `src-tauri/tauri.conf.json` (`connect-src 'self' ipc: http://ipc.localhost;`).
- Separate capability files for `main` (`capabilities/default.json`) and `overlay` (`capabilities/overlay.json`), omitting shell or arbitrary filesystem wildcard grants.
- TLS uses pure-Rust `rustls` (`ring` crypto provider) with OS native certificate roots; TLS verification is never disabled.
