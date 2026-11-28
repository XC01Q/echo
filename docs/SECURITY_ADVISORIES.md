# Echo AI — RustSec Security Advisories & Dependency Audit

**Last Audited:** 2026-11-28 (Release `v0.1.1`)  
**Tooling:** `cargo audit` (RustSec Advisory Database) + `cargo tree`  
**Current Vulnerability Count:** `0` vulnerabilities (`9` non-blocking lockfile/Linux-only transitive warnings documented below; `chrono` is completely absent from compiled workspace targets)

---

## 1. Resolved Security Vulnerabilities (`v0.1.1`)

All **8 RustSec security vulnerabilities** identified in `v0.1.0` were eliminated in `v0.1.1` by upgrading direct dependencies in `crates/knowledge-base/Cargo.toml` (plus hardening local DOCX/ZIP/XML extraction limits):

| Advisory ID | Crate | Vulnerable Version | Fixed In (`v0.1.1`) | Severity | Summary |
| --- | --- | --- | --- | --- | --- |
| [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194) | `quick-xml` | `0.37.5` | `0.42.x` (`>=0.41.0`) | 7.5 (High) | Quadratic runtime when checking a start tag for duplicate attribute names. |
| [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195) | `quick-xml` | `0.37.5` | `0.42.x` (`>=0.41.0`) | 7.5 (High) | Unbounded namespace-declaration allocation in `NsReader` enables memory-exhaustion DoS. |
| [RUSTSEC-2026-0367](https://rustsec.org/advisories/RUSTSEC-2026-0367) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.0`) | 7.3 (High) | Insecure preservation of SUID/SGID bits during ZIP extraction leading to potential privilege escalation. |
| [RUSTSEC-2026-0368](https://rustsec.org/advisories/RUSTSEC-2026-0368) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.0`) | — | `ZipArchive::extract` creates symbolic links whose attacker-controlled targets are outside the destination directory. |
| [RUSTSEC-2026-0369](https://rustsec.org/advisories/RUSTSEC-2026-0369) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.0`) | 9.1 (Critical) | `ZipStreamReader::extract()` and `ZipArchive::extract()` apply Unix permissions through symlinks without confining the target. |
| [RUSTSEC-2026-0429](https://rustsec.org/advisories/RUSTSEC-2026-0429) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.0`) | 7.5 (High) | `ZipArchive::extract` aborts the process on a symlink entry with a large declared size. |
| [RUSTSEC-2026-0545](https://rustsec.org/advisories/RUSTSEC-2026-0545) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.0`) | 6.5 (Medium) | AES entries returned without checking their authentication code when the data ends early or is empty. |
| [RUSTSEC-2026-0548](https://rustsec.org/advisories/RUSTSEC-2026-0548) | `zip` | `2.6.1` | `9.9.x` (`>=9.0.5`) | — | `ZipStreamReader` extracts entries under local-header names that can differ from the central directory. |

### Notes on `zip` & `quick-xml` Resolution
- **`zip` `2.6.1` → `9.9.x` (`default-features = false, features = ["deflate"]`)**: Upgrading to the `9.9` series resolves all six advisories reported above as well as the broader `zip` 9.x security fix series (including earlier symlink/extraction advisories such as `0168`, `0546`, and `0547`). In addition, `knowledge-base` never invokes `ZipArchive::extract()` onto the filesystem—it only reads `word/document.xml` in memory with strict uncompressed-size bounds.
- **`quick-xml` `0.37.5` → `0.42.x`**: Eliminates `RUSTSEC-2026-0194` and `RUSTSEC-2026-0195` (both patched in `>=0.41.0`) and aligns `knowledge-base` with `quick-xml 0.42.0` already used by `plist` / `tauri-utils`. (On Linux, `wayland-scanner` uses `quick-xml 0.41.0`, which is also patched.)

---

## 2. Workspace Migration off Unmaintained `chrono` (`chrono` → `time`)

| Advisory ID | Crate | Status in Compiled Binary | Replacement | Summary |
| --- | --- | --- | --- | --- |
| [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543) | `chrono` (`0.4.45`) | **Not compiled** (`cargo tree --workspace --target all -i chrono` is empty) | `time 0.3` (`0.3.55`) | `chrono` was marked unmaintained in RustSec (2026-09-14). |

All workspace crates (`diagnostics`, `knowledge-base`, `quota-manager`, `session-manager`, and `src-tauri`) were migrated directly from `chrono` to `time = { version = "0.3", features = ["formatting", "macros"] }`. Because `time 0.3.55` was already present in `Cargo.lock` (via `cookie` and `plist` under `tauri`), the workspace migration eliminated all workspace `chrono` usage without adding any new time crate.

**Why `chrono 0.4.45` still appears as an allowed lockfile warning in `cargo audit`:**
`tauri-utils 2.10.4` depends on `serde_with 3.25.0` (features `alloc`, `std`, `macros`, `default` only), whose `alloc` feature declares weak optional feature propagation (`"chrono_0_4?/alloc"`). Cargo records weak optional crate resolutions in `Cargo.lock` even when `chrono_0_4` is disabled, so `chrono 0.4.45` appears in `Cargo.lock` (triggering the informational `RUSTSEC-2026-0543` lockfile warning) despite never being activated or compiled on Windows or Linux (`cargo tree --workspace --target all -i chrono` is empty).

---

## 3. Remaining Transitive Warnings (Linux / Lockfile-Only)

After resolving all 8 vulnerabilities and migrating all workspace crates off `chrono`, **9 non-vulnerability warnings** remain in `Cargo.lock` (`RUSTSEC-2026-0543` weak-optional lockfile entry noted above + 8 Linux/keyring transitive entries below). None are compiled into Windows (`x86_64-pc-windows-msvc`) binaries.

### 3.1 `glib 0.18.5` — [RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429) (`unsound`)
- **Title:** Unsoundness in `Iterator` and `DoubleEndedIterator` impls for `glib::VariantStrIter` (patched in `>=0.20.0`).
- **Exact Dependency Chain (`cargo tree --target x86_64-unknown-linux-gnu -i glib`):**
  ```text
  glib v0.18.5
  ├── atk v0.18.2 -> gtk v0.18.2
  ├── cairo-rs v0.18.5 -> gdk v0.18.2 / gtk v0.18.2 / webkit2gtk v2.0.2
  ├── gdk v0.18.2 / gdk-pixbuf v0.18.5 / gdkx11 v0.18.2
  ├── gio v0.18.4 -> pango v0.18.3 / soup3 v0.5.0 / gtk v0.18.2 / webkit2gtk v2.0.2
  ├── javascriptcore-rs v1.1.2 -> webkit2gtk v2.0.2 / wry v0.57.3
  ├── libappindicator v0.9.0 -> tray-icon v0.25.1 -> tauri v2.12.7 -> echo-ai
  └── gtk v0.18.2 / webkit2gtk v2.0.2
      ├── tao v0.37.3 -> tauri-runtime-wry v2.12.5 -> tauri v2.12.7 -> echo-ai
      ├── wry v0.57.3 -> tauri-runtime-wry v2.12.5 -> tauri v2.12.7 -> echo-ai
      ├── muda v0.20.0 -> tauri v2.12.7 / tray-icon v0.25.1 -> echo-ai
      └── tauri v2.12.7 / tauri-runtime v2.12.4 -> echo-ai
  ```
- **Applicability:** Echo AI does not depend on `glib` directly and never calls `glib::VariantStrIter`.
- **Impact on Windows:** **None.** Verified absent from `cargo tree --target x86_64-pc-windows-msvc -i glib`.
- **Impact on Linux:** Low/theoretical; `glib::VariantStrIter` is only triggered by iterating over invalid non-UTF-8 `GVariant` string arrays via that specific iterator API, which Echo AI does not use.
- **Tauri 2 Constraint:** Tauri `2.x` (`wry 0.57`, `tao 0.37`, `webkit2gtk 2.0`, `muda 0.20`, `tray-icon 0.25`) is hard-pinned to the `gtk-rs 0.18` (GTK3) crate family. Upgrading `glib` to `>=0.20` requires an upstream Tauri migration off `gtk 0.18` (e.g., Tauri v3 / GTK4).

### 3.2 `proc-macro-error 1.0.4` — [RUSTSEC-2024-0370](https://rustsec.org/advisories/RUSTSEC-2024-0370) (`unmaintained`)
- **Title:** `proc-macro-error` is unmaintained.
- **Exact Dependency Chain (`cargo tree --target x86_64-unknown-linux-gnu -i proc-macro-error`):**
  ```text
  proc-macro-error v1.0.4
  ├── glib-macros v0.18.5 (proc-macro) -> glib v0.18.5 -> [Tauri 2 GTK3 stack] -> echo-ai
  └── gtk3-macros v0.18.2 (proc-macro) -> gtk v0.18.2 -> [Tauri 2 GTK3 stack] -> echo-ai
  ```
- **Applicability:** Compile-time procedural macro helper only; no code from `proc-macro-error` is linked into the compiled Echo AI binary.
- **Impact on Windows:** **None.** Verified absent from `cargo tree --target x86_64-pc-windows-msvc -i proc-macro-error`.
- **Impact on Linux:** Build-time only; zero runtime attack surface. Constrained by the same Tauri 2 `gtk-rs 0.18` pin as `glib 0.18.5`.

### 3.3 `zbus_names 4.3.5`, `zvariant 5.15.1`, `zvariant_derive 5.15.1` — Unmaintained (`RUSTSEC-2026-0371`, `RUSTSEC-2026-0370`, `RUSTSEC-2026-0372`)
- **Title:** `zbus_names`, `zvariant`, and `zvariant_derive` (`zbus 5.x` line) marked unmaintained (2026-10-16).
- **Exact Dependency Chain (`cargo tree --target x86_64-unknown-linux-gnu -i <crate>`):**
  ```text
  zbus_names v4.3.5
  ├── zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai
  └── zbus_macros v5.19.0 (proc-macro) -> zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai

  zvariant v5.15.1
  ├── zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai
  ├── zbus_macros v5.19.0 (proc-macro) -> zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai
  └── zbus_names v4.3.5 -> zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai

  zvariant_derive v5.15.1 (proc-macro)
  └── zvariant v5.15.1 -> zbus v5.19.0 -> tauri-plugin-single-instance v2.5.5 -> echo-ai
  ```
- **Applicability:** Used exclusively by `tauri-plugin-single-instance 2.5.5` on Linux for D-Bus single-instance IPC (`ashpd` under `xcap` on Linux has already moved to `zbus 6.5.0`).
- **Impact on Windows:** **None.** Windows single-instance locking uses Win32 APIs; verified absent from `cargo tree --target x86_64-pc-windows-msvc`.
- **Impact on Linux:** Maintenance notice only (no known CVE or memory-safety defect). Will resolve automatically when `tauri-plugin-single-instance` upgrades from `zbus 5.x` to `zbus 6.x`.

### 3.4 `zbus_names 3.0.0`, `zvariant 4.2.0`, `zvariant_derive 4.2.0` — Unmaintained (`RUSTSEC-2026-0371`, `RUSTSEC-2026-0370`, `RUSTSEC-2026-0372`)
- **Title:** `zbus_names`, `zvariant`, and `zvariant_derive` (`zbus 4.x` line) marked unmaintained (2026-10-16).
- **Exact Dependency Chain (`Cargo.lock` reverse lookup):**
  ```text
  zbus_names v3.0.0 / zvariant v4.2.0 / zvariant_derive v4.2.0
  └── zbus v4.4.0
      └── secret-service v4.0.0
          └── keyring v3.6.3
              └── secure-storage v0.1.1 (crates/secure-storage)
                  └── echo-ai (src-tauri)
  ```
- **Applicability:** `crates/secure-storage/Cargo.toml` enables `windows-native` on Windows and `sync-secret-service` (backed by `dbus-secret-service 4.2.0`) on Linux. Cargo's workspace resolver records `keyring 3.6.3`'s cross-target optional `secret-service 4.0.0` graph in `Cargo.lock`, even though neither `x86_64-pc-windows-msvc` nor `x86_64-unknown-linux-gnu` compiles `zbus 4.4.0` (verified empty via `cargo tree --target x86_64-pc-windows-msvc` and `--target x86_64-unknown-linux-gnu`).
- **Impact on Windows:** **None.**
- **Impact on Linux:** **None** in compiled binaries (lockfile entry only). Will clear when `keyring` drops or upgrades `secret-service 4.0.0`.

---

## 4. Why Mass RustSec Ignore Exceptions Are Not Added

Echo AI intentionally does **not** add a `.cargo/audit.toml` ignore list to silence the transitive warnings above:

1. **Zero-vulnerability CI gate remains intact:** `cargo audit` already exits with status `0` when there are zero vulnerabilities while still printing unmaintained/unsound warnings, and fails hard (exit `1`) on any newly disclosed vulnerability.
2. **Preventing hidden escalations:** Blanket `ignore = ["RUSTSEC-..."]` rules risk masking future advisory updates or encouraging unreviewed suppressions for unrelated dependencies.
3. **Ongoing upstream visibility:** Keeping warnings visible in CI logs ensures maintainers immediately see when upstream Tauri (`tauri`, `tauri-plugin-single-instance`) or `keyring` releases resolve these transitive dependencies.
