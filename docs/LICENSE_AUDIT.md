# Echo AI — License Audit & Legal Compliance Report

**Audit Date:** `2026-11-28`  
**Project Version:** `0.1.0`  
**Project License:** `MIT` ([`LICENSE`](../LICENSE) — `Copyright (c) 2026 Echo AI Contributors`)  
**Attribution File:** [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md)

> **Disclaimer:** This document is a technical open-source licensing and compliance audit prepared from package metadata (`cargo metadata --format-version 1`, `Cargo.lock`, `package-lock.json`, and `node_modules/`). It is provided for engineering compliance hygiene and is not formal legal counsel.

---

## 1. Executive Summary & Compatibility Verdict

### Overall Compatibility Verdict under MIT: **PASS (Compliant with Attribution & Notice Requirements)**

| Audit Dimension | Result | Findings Summary |
| :--- | :--- | :--- |
| **Workspace Crates (13)** | **PASS** | All 13 Rust workspace crates explicitly declare `license = "MIT"`. |
| **Rust Third-Party Dependencies** | **PASS** | **672 crate entries** (571 unique crates across `Cargo.lock`; 352 active on Windows x64, 505 active on Linux x64). **0** unknown/missing licenses, **0** GPL/AGPL crates, **0** proprietary/non-commercial crates. 5 active (7 lockfile) `MPL-2.0` crates are file-level weak copyleft and fully compatible with MIT when unmodified with source-availability notices. |
| **npm Production Dependencies** | **PASS** | **128 production packages** (10 direct, 118 transitive) bundled into `dist/`. **100% strictly permissive** (`MIT`, `ISC`, `Apache-2.0 OR MIT`, `BSD-2-Clause`). **0** missing, **0** copyleft, **0** non-commercial. |
| **npm Dev/Build Dependencies** | **PASS** | **247 dev/build/test packages** (not shipped in release binaries). Includes `MPL-2.0` (`lightningcss*`, build-time CSS compiler), `CC-BY-4.0` (`caniuse-lite`, build-time DB), and `BlueOak-1.0.0` (`graceful-fs`), none of which enter runtime binaries. |
| **Bundled Resources & Assets** | **PASS** | KaTeX code (`MIT`) + 60 KaTeX font files (`OFL-1.1`), `lucide-react` (`ISC` / Feather `MIT`), bundled SQLite `3.54.1` (**Public Domain**) via `rusqlite` (`MIT`), and original Echo AI icons in `src-tauri/icons/` (`MIT`). |
| **Google Gemini API Terms & Trademarks** | **PASS (with disclosures)** | Echo AI is an independent BYOK API client, distributes zero Gemini models/SDKs, enforces Free Tier privacy & honest billing disclosures, avoids Google/Gemini logos, and requires clear non-affiliation and regional/TOS notices. |

### Key Compliance Obligations & Maintenance Notes
1. **Include `LICENSE` and `THIRD_PARTY_NOTICES.md` in all source and binary distributions** (GitHub releases, Windows NSIS installer, and Linux AppImage metadata) to satisfy MIT, Apache-2.0 §4, MPL-2.0 §3.2(a), Unicode-3.0, ISC, BSD, and SIL OFL-1.1 attribution rules.
2. **Keep `Echo AI Contributors` placeholder note intact until formal owner designation:** Root [`LICENSE`](../LICENSE) currently lists `Copyright (c) 2026 Echo AI Contributors`. Do not fabricate a personal or corporate copyright holder; maintainers may optionally replace this placeholder with their legal name/entity before public release.
3. **Optional hygiene improvements (non-blocking):**
   - Root [`package.json`](../package.json) sets `"private": true` without an explicit `"license"` field; adding `"license": "MIT"` in a future maintenance pass keeps npm tooling aligned with `Cargo.toml`.
   - Root [`Cargo.toml`](../Cargo.toml) enables `rustls = { version = "0.23", features = ["ring"] }` without `default-features = false`, so Rustls's default `aws_lc_rs` feature also pulls `aws-lc-rs`/`aws-lc-sys` into the build graph alongside `ring`. Both are permissive and compliant, though disabling unused default features would shrink the cryptographic dependency footprint.

---

## 2. Complete License Inventory

### 2.1 First-Party Echo AI Workspace Packages

| Package | Path | Type | Declared License |
| :--- | :--- | :--- | :--- |
| `echo-ai` | `src-tauri/Cargo.toml` | Tauri Desktop App | `MIT` |
| `echo-core` | `crates/echo-core/Cargo.toml` | Core Types & Config | `MIT` |
| `audio-engine` | `crates/audio-engine/Cargo.toml` | Audio Abstraction & Mixer | `MIT` |
| `audio-windows` | `crates/audio-windows/Cargo.toml` | Windows WASAPI Capture | `MIT` |
| `audio-linux` | `crates/audio-linux/Cargo.toml` | Linux PipeWire Capture | `MIT` |
| `gemini-client` | `crates/gemini-client/Cargo.toml` | Gemini Live WS & REST Client | `MIT` |
| `session-manager` | `crates/session-manager/Cargo.toml` | Session FSM & Resumption | `MIT` |
| `quota-manager` | `crates/quota-manager/Cargo.toml` | FreeOnly / Quota Guardrails | `MIT` |
| `screen-capture` | `crates/screen-capture/Cargo.toml` | Cross-Platform Screen Capture | `MIT` |
| `knowledge-base` | `crates/knowledge-base/Cargo.toml` | Local Extraction & Files API | `MIT` |
| `secure-storage` | `crates/secure-storage/Cargo.toml` | OS Keyring Integration | `MIT` |
| `diagnostics` | `crates/diagnostics/Cargo.toml` | Redacted Diagnostic Export | `MIT` |
| `mock-server` | `tests/mock-server/Cargo.toml` | Local Test Harness (not shipped) | `MIT` |
| `echo-ai-frontend` | `package.json` | React/Vite UI (`private: true`) | Root `LICENSE` (`MIT`) |

---

### 2.2 Rust Third-Party Dependency License Breakdown

Audited via `cargo metadata --format-version 1` (full cross-platform `Cargo.lock` plus target-filtered graphs for both release platforms):

- **Full `Cargo.lock` Graph:** `685` total packages (`13` workspace + `672` third-party instances; `571` unique crate names; `625` runtime-reachable, `47` build-only, `0` dev-only).
- **Windows x64 Release Target (`x86_64-pc-windows-msvc`):** `365` total (`13` workspace + `352` third-party).
- **Linux x64 Release Target (`x86_64-unknown-linux-gnu`):** `518` total (`13` workspace + `505` third-party).

| SPDX License Expression | Full `Cargo.lock` | Windows x64 | Linux x64 | Category | MIT Compatible? |
| :--- | :---: | :---: | :---: | :--- | :--- |
| `MIT OR Apache-2.0` (incl. `Apache-2.0 OR MIT`, `MIT/Apache-2.0`, `Apache-2.0/MIT`, `Apache-2.0 / MIT`) | 376 | 207 | 273 | Permissive (dual) | **Yes** (elect MIT) |
| `MIT` | 172 | 71 | 146 | Permissive | **Yes** |
| `Zlib OR Apache-2.0 OR MIT` (incl. `MIT OR Apache-2.0 OR Zlib`, `MIT OR Zlib OR Apache-2.0`) | 30 | 9 | 10 | Permissive (multi) | **Yes** (elect MIT) |
| `Unicode-3.0` | 18 | 18 | 18 | Permissive | **Yes** (notice req.) |
| `Unlicense OR MIT` (incl. `Unlicense/MIT`) | 17 | 15 | 10 | Permissive / PD | **Yes** (elect MIT) |
| `Apache-2.0` | 9 | 4 | 9 | Permissive | **Yes** (notice + text) |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 8 | 0 | 5 | Permissive (multi) | **Yes** (elect MIT) |
| `MPL-2.0` | 7 | 5 | 5 | Weak Copyleft (file) | **Yes** (Larger Work + source notice) |
| `BSD-3-Clause` | 4 | 3 | 4 | Permissive | **Yes** (notice req.) |
| `ISC` | 4 | 2 | 4 | Permissive | **Yes** (notice req.) |
| `Apache-2.0 OR ISC OR MIT` | 3 | 3 | 3 | Permissive (multi) | **Yes** (elect MIT) |
| `Zlib` | 2 | 2 | 2 | Permissive | **Yes** |
| `BSD-3-Clause OR Apache-2.0` | 2 | 2 | 2 | Permissive (dual) | **Yes** |
| `BSD-3-Clause OR MIT OR Apache-2.0` | 2 | 0 | 0 | Permissive (multi) | **Yes** (elect MIT) |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 | 1 | 1 | Permissive (multi) | **Yes** (elect MIT) |
| `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (`r-efi`, UEFI-only) | 2 | 0 | 0 | Permissive option | **Yes** (elect MIT; inactive on desktop) |
| `Apache-2.0 WITH LLVM-exception` (`target-lexicon`, build-only) | 2 | 0 | 2 | Permissive | **Yes** (build-only) |
| `BSD-2-Clause` | 1 | 0 | 1 | Permissive | **Yes** (notice req.) |
| `0BSD OR MIT OR Apache-2.0` | 1 | 1 | 1 | Permissive | **Yes** |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 1 | 1 | 1 | Permissive / PD | **Yes** |
| `BSD-3-Clause AND MIT` / `BSD-3-Clause/MIT` | 2 | 2 | 2 | Permissive | **Yes** (satisfy both) |
| `Apache-2.0 AND MIT` (`dpi`) | 1 | 1 | 1 | Permissive | **Yes** (satisfy both) |
| `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 1 | 1 | 1 | Permissive | **Yes** (satisfy MIT + BSD-3) |
| `Apache-2.0 AND ISC` (`ring`) | 1 | 1 | 1 | Permissive | **Yes** (satisfy both) |
| `ISC AND (Apache-2.0 OR ISC)` (`aws-lc-rs`) | 1 | 1 | 1 | Permissive | **Yes** (satisfy ISC) |
| `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND ...` (`aws-lc-sys`) | 1 | 1 | 1 | Permissive (compound) | **Yes** (satisfy all permissive terms) |
| `(MIT OR Apache-2.0) AND Unicode-3.0` (`unicode-ident`) | 1 | 1 | 1 | Permissive | **Yes** (satisfy MIT + Unicode-3.0) |
| `CDLA-Permissive-2.0` (`webpki-root-certs`, wasm32-only) | 1 | 0 | 0 | Permissive Data | **Yes** (inactive on desktop) |
| **Missing / Unknown / GPL / AGPL / Non-Commercial** | **0** | **0** | **0** | — | **None found** |
| **Total Third-Party Crates** | **672** | **352** | **505** | | **100% Compatible** |

---

### 2.3 npm Dependency License Breakdown

Audited from `package-lock.json` and cross-checked against `node_modules/**/package.json`:

- **Total npm Entries:** `375` (`367` unique packages)
  - **Production (Runtime-Bundled in `dist/`):** `128` packages (`10` direct + `118` transitive)
  - **Development / Build / Test (Not Shipped):** `247` packages (`11` direct + `236` transitive)

| SPDX License Expression | Production (Shipped) | Dev / Build (Not Shipped) | Total | Category | MIT Compatible? |
| :--- | :---: | :---: | :---: | :--- | :--- |
| `MIT` | 123 | 201 | 324 | Permissive | **Yes** |
| `Apache-2.0 OR MIT` | 1 | 12 | 13 | Permissive (dual) | **Yes** (elect MIT) |
| `MPL-2.0` (`lightningcss*` via Tailwind v4) | 0 | 12 | 12 | Weak Copyleft (build tool) | **Yes** (dev-only; CSS output unaffected) |
| `ISC` | 3 | 8 | 11 | Permissive | **Yes** |
| `Apache-2.0` | 0 | 6 | 6 | Permissive | **Yes** (dev-only) |
| `BSD-2-Clause` | 1 | 2 | 3 | Permissive | **Yes** |
| `BSD-3-Clause` | 0 | 2 | 2 | Permissive | **Yes** (dev-only) |
| `CC-BY-4.0` (`caniuse-lite`) | 0 | 1 | 1 | Attribution Data | **Yes** (dev-only; not bundled) |
| `BlueOak-1.0.0` (`graceful-fs`) | 0 | 1 | 1 | Permissive | **Yes** (dev-only) |
| `MIT-0` | 0 | 1 | 1 | Permissive (no attr.) | **Yes** (dev-only) |
| `0BSD` | 0 | 1 | 1 | Permissive (no attr.) | **Yes** (dev-only) |
| **Missing / Unknown / GPL / AGPL / Non-Commercial** | **0** | **0** | **0** | — | **None found** |
| **Total npm Packages** | **128** | **247** | **375** | | **100% Compatible** |

#### Direct Production npm Dependencies (10)
`@tauri-apps/api@2.12.5` (`Apache-2.0 OR MIT`), `katex@0.16.47` (`MIT` code + `OFL-1.1` fonts), `lucide-react@0.511.0` (`ISC`), `react@19.3.1` (`MIT`), `react-dom@19.3.1` (`MIT`), `react-markdown@10.1.0` (`MIT`), `rehype-katex@7.0.1` (`MIT`), `rehype-sanitize@6.0.0` (`MIT`), `remark-gfm@4.0.1` (`MIT`), `remark-math@6.0.0` (`MIT`).

---

### 2.4 Bundled Resources, Fonts, Icons & Embedded Libraries

| Resource | Exact Scope in Echo AI | License | Compliance Verdict & Obligations |
| :--- | :--- | :--- | :--- |
| **KaTeX Fonts** (`dist/assets/KaTeX_*.{woff2,woff,ttf}`) | 60 font files across 20 math faces bundled by Vite from `katex@0.16.47` | `OFL-1.1` (SIL Open Font License 1.1) | **Compatible.** OFL-1.1 permits bundling unmodified fonts in an MIT application aggregate provided: (1) fonts are not sold standalone, (2) Reserved Font Names are not used on modified versions, and (3) copyright & OFL-1.1 notice are included in `THIRD_PARTY_NOTICES.md`. |
| **`lucide-react` UI Icons** | Tree-shaken SVG icon components from `lucide-react@0.511.0` | `ISC` (portions `MIT` from Feather) | **Compatible.** Preserve ISC copyright/permission notice (including Cole Bemis / Feather attribution) in `THIRD_PARTY_NOTICES.md`. |
| **Bundled SQLite** (`rusqlite@0.43.0` + `libsqlite3-sys@0.40.0`) | SQLite `3.54.1` C amalgamation statically compiled via `features = ["bundled"]` | **Public Domain** (SQLite) + `MIT` (`rusqlite`) | **Compatible.** Zero legal restrictions on SQLite; MIT notice preserved for `rusqlite`/`libsqlite3-sys`; SQLite blessing acknowledged in `THIRD_PARTY_NOTICES.md`. |
| **Echo AI App Icons & Branding** (`src-tauri/icons/*`, `assets/branding/*`) | `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, plus SVG/PNG branding assets | `MIT` (`Echo AI Contributors`) | **Original artwork.** Created specifically for Echo AI; contains no Google, Gemini, Amazon, or third-party trademarks. |
| **UI Body / Code Fonts** (`src/index.css`) | System font stacks (`Inter`, OS sans-serif, OS monospace) | System / OS-provided | **No bundling obligations.** Zero UI webfonts bundled; Tauri CSP (`font-src 'self' data:`) prevents external font CDN fetches. |
| **Linux OS Shared Libraries** (runtime dynamic links) | GTK3 / WebKitGTK (LGPL-2.1/BSD), PipeWire (`MIT`), D-Bus / Secret Service | OS-managed dynamic libraries | **Compatible via dynamic linking / IPC.** `tauri.conf.json` sets `"bundleMediaFramework": false`. If future AppImage packaging bundles LGPL `.so` files, preserve upstream LGPL notices and dynamic-relinking ability. |

---

## 3. Deep-Dive Review of Flagged & Notable Licenses

No **GPL**, **AGPL**, **SSPL**, **unknown**, or **non-commercial** licenses exist anywhere in Echo AI's dependency trees. The following notable licenses were specifically audited:

### 3.1 Weak File-Level Copyleft (`MPL-2.0`)
- **Active Rust crates (5 on Windows & Linux desktop):**
  - `cssparser@0.37.0`, `cssparser-macros@0.7.1`, `dtoa-short@0.3.5`, `selectors@0.38.0` — pulled in transitively via `tauri@2.12.7 -> tauri-utils@2.10.4 -> dom_query@0.28.0`.
  - `option-ext@0.2.0` — pulled in transitively via `tauri@2.12.7 -> dirs@7.0.0 -> dirs-sys@0.5.0`.
- **Inactive Rust crates in cross-platform `Cargo.lock` (2, Android-only):**
  - `cssparser@0.38.0` and `selectors@0.41.0` — gated behind `wry@0.57.3 [cfg(target_os = "android")]`; never compiled on Windows or Linux desktop builds.
- **Dev-only npm packages (12):**
  - `lightningcss@1.33.0` and its 11 platform-specific binary packages, pulled in by `@tailwindcss/vite@4.3.5` strictly at CSS compilation time. Compiled CSS output is not a derivative of `lightningcss`.
- **Legal Assessment:** MPL-2.0 is a **file-level** weak copyleft license. Section 3.3 explicitly permits combining unmodified MPL-2.0 files with MIT-licensed code in a **Larger Work** distributed under MIT, without converting Echo AI to MPL-2.0.
- **Compliance Action Taken:** Section 2 of [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) lists every MPL-2.0 crate with its upstream source repository URL and crates.io link per MPL-2.0 Section 3.2(a), and includes the MPL-2.0 text.

### 3.2 Disjunctive LGPL (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`)
- **Crates:** `r-efi@5.3.0` and `r-efi@6.0.0` (pulled in via `getrandom` under `cfg(all(target_os = "uefi", getrandom_backend = "efi_rng"))`).
- **Legal Assessment:** Double-safe — (1) never compiled into Windows x64 or Linux x64 binaries, and (2) offers a disjunctive `OR` choice of **MIT** or **Apache-2.0**. Echo AI elects **MIT**; LGPL-2.1-or-later does not apply.

### 3.3 Apache-2.0-Only & Compound Cryptographic Crates
- **Apache-2.0-only crates (9 total; 4 on Windows x64, 9 on Linux x64):** `xcap@0.9.10` (direct), `tao@0.37.3`, `zopfli@0.8.4`, `sync_wrapper@1.0.2`, plus Linux-only `gethostname@1.1.0`, `gl@0.14.0`, `gl_generator@0.14.0` (build), `khronos_api@3.1.0` (build), `clang-sys@1.9.1` (build), plus build-only `target-lexicon@0.12.16`/`0.13.5` (`Apache-2.0 WITH LLVM-exception`) and `dpi@0.1.2` (`Apache-2.0 AND MIT`).
- **Cryptography crates:** `ring@0.17.14` (`Apache-2.0 AND ISC`), `aws-lc-rs@1.19.0` (`ISC AND (Apache-2.0 OR ISC)`), `aws-lc-sys@0.47.0` (compound permissive `ISC`/`Apache-2.0`/`MIT`/`BSD-3-Clause`/`MIT-0`).
- **NOTICE File Audit:** Inspected all 672 Rust crates and 375 npm packages for `NOTICE*` files. None of the runtime Apache-2.0 crates contain a `NOTICE` file. Two MIT crates (`cfg_aliases@0.2.2` `NOTICES.md` and `uds_windows@1.2.1` `THIRDPARTYNOTICES`) include upstream notices, both of which are preserved verbatim in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) alongside the full Apache-2.0 license text.

### 3.4 Data & Specialty Permissive Licenses
- **`Unicode-3.0` (19 Rust crates: `icu_*`, `zerovec*`, `yoke*`, `litemap`, `tinystr`, `writeable`, `potential_utf`, `zerotrie`, `zerofrom*`, `unicode-ident`):** Permissive OSI-approved license used by `idna` / `url`. Full Unicode License v3 notice is preserved in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md).
- **`CDLA-Permissive-2.0` (`webpki-root-certs@1.0.12`):** Gated to `cfg(target_arch = "wasm32")` via `rustls-platform-verifier`; never compiled into desktop builds, and permissive regardless.
- **`CC-BY-4.0` (`caniuse-lite@1.0.30001828`) & `BlueOak-1.0.0` (`graceful-fs@4.2.12`):** Strictly dev/build-time npm dependencies; never bundled into `dist/`.

---

## 4. License Comparison for Echo AI: MIT vs. Apache-2.0 vs. GPL-3.0 vs. AGPL-3.0

### 4.1 Side-by-Side Comparison

| Criterion | **MIT** *(Current)* | **Apache-2.0** | **GPL-3.0** | **AGPL-3.0** |
| :--- | :--- | :--- | :--- | :--- |
| **License Family** | Permissive | Permissive (modern) | Strong Copyleft | Network Strong Copyleft |
| **Explicit Patent Grant & Retaliation** | No (implied at best) | **Yes** (§3 explicit grant + termination on patent litigation) | **Yes** (§11 explicit grant + anti-tivoization) | **Yes** (§11 explicit grant) |
| **Trademark Non-Grant Clause** | No | **Yes** (§6 explicitly excludes trademark rights) | No (handled outside license) | No (handled outside license) |
| **Copyleft / Share-Alike** | None | None | **Strong** — derivative works distributed must be GPL-3.0 with source | **Strongest** — even remote network/SaaS use triggers §13 source disclosure |
| **Closed-Source / Commercial Forks** | Permitted | Permitted (must retain `NOTICE` & mark changes) | Prohibited unless dual-licensed | Prohibited even for hosted SaaS forks |
| **Binary Distribution Requirements** | Include copyright & MIT notice | Include Apache-2.0 text, `NOTICE` file, and change log if modified | Provide full corresponding source code & build scripts for all covered code | Same as GPL-3.0 + network source offer for modified server deployments |
| **Compatibility with ALL Current Echo AI Dependencies** | **100% Compatible** | **100% Compatible** | **100% Compatible** (Apache-2.0, MPL-2.0, MIT, ISC, BSD, Unicode-3.0 are GPL-3.0-compatible; OFL-1.1 fonts remain separate aggregate assets) | **100% Compatible** (same dependency compatibility as GPL-3.0; OFL-1.1 fonts remain separate aggregate assets) |
| **Contributor / Adoption Friction** | **Lowest** — industry standard for desktop OSS & Rust/JS ecosystems | **Low** — preferred by enterprise legal teams | **Medium** — some corporate contributors avoid GPL repos | **High** — frequently banned by corporate legal policies |
| **Best Fit for Echo AI** | **Recommended (Current)** — maximizes adoption & contribution velocity | Strongest enterprise-grade alternative if patent/trademark clauses become priorities | Suitable only if maintainers explicitly want to block proprietary forks | Generally unnecessary for a local desktop BYOK client without a hosted backend |

### 4.2 Dependency Compatibility Matrix Across Candidate Project Licenses

| Dependency License Present in Echo AI | Under **MIT** | Under **Apache-2.0** | Under **GPL-3.0** | Under **AGPL-3.0** |
| :--- | :---: | :---: | :---: | :---: |
| `MIT` / `ISC` / `BSD-2/3` / `Zlib` / `0BSD` / `MIT-0` / `Unlicense` / `CC0-1.0` | Compatible | Compatible | Compatible | Compatible |
| `Apache-2.0` / `Apache-2.0 WITH LLVM-exception` | Compatible | Compatible | Compatible (one-way into GPLv3) | Compatible (one-way into AGPLv3) |
| `MPL-2.0` (unmodified Rust crates in Larger Work) | Compatible (§3.3) | Compatible (§3.3) | Compatible (§3.3 Secondary License) | Compatible (§3.3 Secondary License) |
| `Unicode-3.0` | Compatible | Compatible | Compatible (GPLv3-compatible per FSF/Unicode) | Compatible |
| `OFL-1.1` (KaTeX font files) | Compatible (bundled unmodified) | Compatible (bundled unmodified) | Compatible (bundled aggregate; fonts stay OFL-1.1) | Compatible (bundled aggregate; fonts stay OFL-1.1) |
| **Public Domain** (Bundled SQLite `3.54.1`) | Compatible | Compatible | Compatible | Compatible |

### 4.3 Recommendation
- **Keep `MIT`** for Echo AI `v0.1.0`: it is already consistently declared in root [`LICENSE`](../LICENSE) and all 13 workspace `Cargo.toml` manifests, has zero dependency conflicts, aligns with the Tauri/Rust/React ecosystems, and minimizes friction for contributors and end users.
- **When to reconsider:**
  - Switch to **`Apache-2.0`** (or dual `MIT OR Apache-2.0`) if Echo AI grows into an organization-backed project seeking explicit patent protection (§3) and an explicit trademark exclusion (§6).
  - Switch to **`GPL-3.0`** only if maintainers prioritize preventing commercial closed-source repackaging over maximal permissive adoption (requires agreement from all copyright holders/contributors).

---

## 5. Google Gemini API Terms of Service & Trademark Compliance

Reference terms:
- **Gemini API Additional Terms of Service:** <https://ai.google.dev/gemini-api/terms>
- **Google APIs Terms of Service:** <https://developers.google.com/terms>
- **Generative AI Prohibited Use Policy:** <https://policies.google.com/terms/generative-ai/use-policy>
- **Project Privacy & Billing Research:** [`docs/PRIVACY_RESEARCH.md`](./PRIVACY_RESEARCH.md)

### 5.1 Architectural Non-Distribution & Independence
- **Independent Open-Source Client:** Echo AI is an independent community desktop client. It is **not** affiliated with, endorsed by, or sponsored by Google LLC.
- **No Google Model Weights or Proprietary SDKs:** Echo AI contains zero Google model files, zero local weights, and zero Google proprietary binary SDKs. It communicates strictly over documented HTTPS/WebSocket APIs (`generativelanguage.googleapis.com`) using user-supplied API keys (`x-goog-api-key` header).
- **BYOK Responsibility:** Each end user obtains their own API key from Google AI Studio and enters into a direct agreement with Google under the Gemini API Additional Terms of Service. Echo AI never embeds, shares, sells, or proxies maintainer API keys.

### 5.2 Gemini API Terms Compliance Matrix

| Terms Area | Requirement / Risk | Echo AI Compliance Status |
| :--- | :--- | :--- |
| **API Key Handling & Quotas** | Users must supply their own keys and respect project rate limits; no quota evasion or key rotation. | **Compliant.** Single user-supplied key stored in OS keyring (`secure-storage`), sent exclusively via `x-goog-api-key` header; `quota-manager` enforces hard stop on `429 RESOURCE_EXHAUSTED` with zero key rotation or retry-bypass loops. |
| **Free Tier vs. Paid Tier Data Usage** | Under Unpaid Services (Free Tier), Google may use submitted audio, images, files, prompts, and outputs to improve Google products and allow human review. Under Paid Services, Google does not use prompts/outputs to train models. | **Compliant.** Echo AI discloses Free Tier data training and human-review risks in onboarding, Settings, and [`PRIVACY.md`](../PRIVACY.md) / [`docs/PRIVACY_RESEARCH.md`](./PRIVACY_RESEARCH.md), and never claims Free Tier processing is private. |
| **Billing Boundary Honesty** | Clients cannot remotely query whether an arbitrary API key has Google Cloud Billing linked. | **Compliant.** Echo AI recommends an unbilled AI Studio project for zero-cost safety, enforces `FreeOnly` model allowlists by default, and honestly discloses that remote billing state cannot be cryptographically verified by the client. |
| **Regional Restrictions (EEA / UK / Switzerland)** | Gemini API Additional Terms state: *"You may use only Paid Services when making API Clients available to users in the European Economic Area, Switzerland, or the United Kingdom."* | **User-Directed Notice Required.** Because Echo AI is distributed as open-source BYOK desktop software (not a hosted service calling Google on users' behalf), users located in the EEA, UK, or Switzerland should be reminded in documentation/onboarding to use Paid Services or verify current regional eligibility under Google's terms. |
| **Developer / Professional Scope & Prohibited Uses** | Gemini API & AI Studio are intended for developer/business use and subject to Google's Generative AI Prohibited Use Policy and applicable law (including AI output disclosure and local audio-recording consent laws). | **Compliant (with user notice).** Echo AI clearly labels outputs as AI-generated responses from Gemini models, disables screen capture by default, does not persist raw audio by default, and reminds users they are responsible for legal consent when capturing meetings/calls and for complying with Google's Prohibited Use Policy. |

### 5.3 Trademark & Brand Hygiene
1. **Nominative Fair Use Only:** Echo AI references *"Google"*, *"Gemini"*, *"Gemini Live API"*, and *"Google AI Studio"* solely to describe technical interoperability.
2. **Mandatory Non-Affiliation Statement:** Included in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) and recommended for `README.md` / About UI:
   > *"Echo AI is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Google LLC. Google, Gemini, and Google AI Studio are trademarks of Google LLC."*
3. **Original Visual Identity:** Echo AI's icons (`src-tauri/icons/*`) and graphite/indigo UI theme do not copy, incorporate, or imitate Google's "G" logo, Gemini sparkle mark, or Google brand trade dress.
4. **Third-Party Naming Precaution:** The name *"Echo"* overlaps with unrelated consumer hardware trademarks (e.g., Amazon Echo smart speakers). Echo AI mitigates confusion by using original developer-tool branding, qualifying the project as *"Echo AI — Real-Time Multimodal Desktop Assistant"*, and making zero reference to or implication of affiliation with Amazon.

---

## 6. Repeatable Compliance Verification & Release Checklist

Before cutting any tagged release (`v*`):
1. **Re-run Cargo & npm license scans** after any `Cargo.lock` or `package-lock.json` change to confirm:
   - Zero missing/unknown licenses
   - Zero `GPL-*`, `AGPL-*`, `SSPL-*`, or non-commercial licenses
   - Any new `MPL-2.0`, `Apache-2.0`, `Unicode-3.0`, or `OFL-1.1` dependency is added to [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) along with any upstream `NOTICE` files
2. **Ship attribution files with release binaries:** Ensure both [`LICENSE`](../LICENSE) and [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) are included in GitHub Releases and referenced/bundled in Windows NSIS and Linux AppImage packaging.
3. **Copyright holder review:** Verify whether `Copyright (c) 2026 Echo AI Contributors` in [`LICENSE`](../LICENSE) should remain as-is or be updated by the repository owner prior to public launch.
