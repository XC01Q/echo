# Echo AI — Architecture & Technology Stack Research

**Verification Date:** `2026-11-25`  
**Research Agent:** R3 — Architecture Researcher  
**Official Sources:**
- Tauri v2 Architecture, IPC, Capabilities & Plugins: https://v2.tauri.app/
- `tokio-tungstenite` / `rustls` / `reqwest` / `rusqlite`: https://docs.rs/

---

## 1. Core Stack Decisions
- **Backend:** Rust (stable), Tokio async runtime, Serde, `tokio-tungstenite` (`rustls-tls-native-roots`), `reqwest` (`rustls`), `rusqlite` (`bundled`), `keyring` (`3.6`), Tauri 2 (`tray-icon`, `tauri-plugin-global-shortcut`).
- **TLS Safety:** Avoid `openssl-sys` across Windows & Arch Linux by using `rustls`. Initialize `rustls::crypto::ring::default_provider().install_default().ok()` at app startup before spawning async tasks.
- **Frontend:** React + TypeScript + Vite + Tailwind CSS v4 + `lucide-react` + `katex` + `react-markdown` + `remark-gfm` + `remark-math` + `rehype-sanitize` + `rehype-katex`.

## 2. Low-Latency Streaming & Zero-Bloat UI
- **`tauri::ipc::Channel<LiveEvent>`** is used for session streaming (transcripts, answer deltas, throttled 25 Hz RMS audio levels). `app.emit_to()` is reserved for infrequent window state sync.
- Audio RMS/peak values are aggregated in Rust (20–30 Hz, silence-gated) and stored in a React `useRef` driving a `requestAnimationFrame` DOM `transform: scaleY(...)` / `<canvas>` meter — zero React tree re-renders during live audio.
- Every `rusqlite` SQLite query runs inside `tauri::async_runtime::spawn_blocking` with `WAL` journal mode, `busy_timeout = 5000`, and `foreign_keys = ON`.

## 3. Tauri 2 Capabilities & XSS Defense
- Split capabilities per window: `capabilities/default.json` (`"main"`) and `capabilities/overlay.json` (`"overlay"`). Never use broad wildcards.
- Strict CSP in `tauri.conf.json` (`connect-src 'self' ipc: http://ipc.localhost; style-src 'self' 'unsafe-inline'; font-src 'self' data:;`).
- **Markdown + KaTeX XSS Defense:**
  - Never use `rehype-raw` or `dangerouslySetInnerHTML`.
  - Pipeline order: `remarkPlugins={[remarkGfm, remarkMath]}`, `rehypePlugins={[[rehypeSanitize, mathSanitizeSchema], [rehypeKatex, { trust: false, strict: 'ignore' }]]}`.
  - Running `rehypeSanitize` *before* `rehypeKatex` with `math-inline`/`math-display` whitelisted on `<code>` strips injected HTML/scripts while allowing math rendering, and `trust: false` blocks `\href{javascript:...}` inside LaTeX.
