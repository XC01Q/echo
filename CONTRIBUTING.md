# Contributing to Echo AI

Thank you for your interest in contributing to Echo AI! We welcome bug reports, documentation improvements, and pull requests across the Rust backend and React/TypeScript frontend.

---

## 1. Getting Started

1. **Fork** the repository on GitHub and clone your fork locally:
   ```bash
   git clone https://github.com/<YOUR_USERNAME>/<REPO>.git
   cd Echo
   ```
2. Follow [`DEVELOPMENT.md`](./DEVELOPMENT.md) to install Rust, Node.js, and platform dependencies.
3. Create a descriptive branch from `main`:
   - New features: `feat/<short-description>` (e.g., `feat/pipewire-node-filter`)
   - Bug fixes: `fix/<short-description>` (e.g., `fix/wasapi-hfp-warning`)
   - Documentation: `docs/<short-description>`

---

## 2. Code Style & Quality Checks

Before opening a pull request, ensure all checks pass locally:

### Rust
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Frontend (TypeScript / React)
```bash
npm run typecheck
npm test
npm run build
```

*(On Windows PowerShell, use `npm.cmd` if script execution policy blocks `npm.ps1`.)*

---

## 3. Pull Request Checklist

- [ ] Code is formatted with `cargo fmt` and passes `cargo clippy -- -D warnings`.
- [ ] Frontend passes `npm run typecheck`, `npm test`, and `npm run build`.
- [ ] New behavior includes unit tests or `mock-server` integration tests where applicable.
- [ ] Documentation (`README.md`, `ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, or `CHANGELOG.md`) is updated if user-facing behavior or platform support changed.
- [ ] Any new third-party dependencies use MIT-compatible licenses (see [`docs/LICENSE_AUDIT.md`](./docs/LICENSE_AUDIT.md)) and are reflected in [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md) when required.

---

## 4. Security & Privacy Rules for Contributors

- **Never commit secrets:** Do not include Google AI Studio API keys (`AIza...`), tokens, `.env` files, or personal credentials in commits, tests, or screenshots.
- **Never commit logs or PII:** Do not attach unredacted session transcripts, diagnostic dumps, or local SQLite databases (`echo.db`, `echo_kb.db`) to issues or pull requests.
- **Respect security boundaries:** Do not bypass `QuotaManager` `FreeOnly` guardrails, `rehype-sanitize` XSS protections, or `[UNTRUSTED_DATA_BOUNDARY]` prompt framing.
- **Vulnerability reports:** Do **not** open public GitHub issues for security vulnerabilities. Follow [`SECURITY.md`](./SECURITY.md).

---

## 5. Community Standards

All contributors and maintainers are expected to follow [`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md).
