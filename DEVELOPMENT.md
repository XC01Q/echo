# Echo AI — Development Guide

This guide covers setting up a local development environment, running the offline test suite (including `mock-server`), building release installers, and troubleshooting common platform issues.

---

## 1. Prerequisites

- **Rust stable** (`>= 1.85`) with `rustfmt` and `clippy` (`rustup component add rustfmt clippy`).
- **Node.js LTS** (`>= 20`, CI uses Node `22`) and `npm`.
- **Windows 11 x64:**
  - Visual Studio 2022 Build Tools (**Desktop development with C++** + Windows 10/11 SDK).
  - Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).
  - **PowerShell Note:** If Windows execution policy blocks `npm.ps1`, invoke `npm.cmd` instead (e.g., `npm.cmd install`, `npm.cmd run build`).
- **Arch Linux:**
  ```bash
  sudo pacman -S --needed webkit2gtk-4.1 gtk3 libsoup3 libappindicator-gtk3 librsvg \
    pipewire pipewire-pulse wireplumber alsa-lib dbus \
    wayland mesa libdrm libxcb \
    clang cmake pkgconf base-devel
  ```
- **Ubuntu / Debian (`24.04+`, PipeWire `>= 1.0`):**
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    build-essential cmake pkg-config patchelf clang libclang-dev \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
    libssl-dev libasound2-dev \
    libpipewire-0.3-dev libspa-0.2-dev libdbus-1-dev \
    libwayland-dev libgbm-dev libdrm-dev libegl1-mesa-dev \
    libxcb1-dev libxcb-randr0-dev libxcb-render0-dev libxcb-shm0-dev
  ```

---

## 2. Development Mode

Install frontend dependencies and launch the Tauri desktop app in hot-reload dev mode:

```bash
npm install
npx tauri dev
```

*(On Windows PowerShell with restricted execution policy, use `npm.cmd install` and `npx.cmd tauri dev`.)*

---

## 3. Verification & Test Commands

### Frontend (TypeScript + Vitest + Vite)
```bash
npm run typecheck
npm test
npm run build
```

### Rust Workspace (Formatting, Clippy, Unit & Integration Tests)
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Offline Mock Gemini Server (`-p mock-server`)
Echo AI includes an offline WebSocket + HTTP mock Gemini server in `tests/mock-server` so you can run integration and stress tests without a real API key or network quota:

```bash
# Run mock-server tests and workspace integration tests
cargo test -p mock-server
cargo test -p session-manager
```

---

## 4. Building Release Bundles

### Windows x64 (NSIS Installer)
```powershell
npm.cmd run build
npx.cmd tauri build --bundles nsis
```
Output installer: `target/release/bundle/nsis/Echo AI_0.3.0_x64-setup.exe`.

### Linux x86_64 (AppImage)
`NO_STRIP=true` is required because `linuxdeploy` expects debug symbols during AppImage bundling (see `Cargo.toml` `[profile.release]`):

```bash
npm run build
NO_STRIP=true npx tauri build --bundles appimage
```

---

## 5. Troubleshooting

- **`npm.ps1 cannot be loaded because running scripts is disabled` (Windows PowerShell):**
  Use `npm.cmd` and `npx.cmd` instead of `npm` / `npx`.
- **Linux AppImage build fails in `linuxdeploy` / `strip`:**
  Ensure `NO_STRIP=true` is exported before running `npx tauri build --bundles appimage`.
- **Transparent `#overlay` glitches on Linux Wayland (NVIDIA / Mesa):**
  Launch with `WEBKIT_DISABLE_DMABUF_RENDERER=1` or run under XWayland (`GDK_BACKEND=x11`).
- **Missing `dist/` during `cargo test` or `cargo clippy`:**
  Run `npm run build` first so Tauri's `frontendDist` (`../dist`) exists when compiling `src-tauri`.

---

## 6. Build Storage & Cleanup

Rust workspace builds can grow `target/` to several gigabytes due to debug symbols and incremental compilation caches. Echo AI configures Cargo profiles to keep local disk usage lean without sacrificing fast incremental rebuilds.

### Development & Test Profile Defaults
- **`Cargo.toml` (`[profile.dev]`, `[profile.dev.package."*"]`, `[profile.test]`):**
  - `debug = 0` strips DWARF/PDB debuginfo across workspace crates, dependencies, and test binaries, cutting `target/debug` disk usage and link times substantially.
  - `incremental = true` keeps incremental compilation enabled so iterative edits remain fast.
- **`src-tauri/Cargo.toml` (`[lib]`):**
  - `crate-type = ["rlib"]` avoids generating redundant `staticlib` and `cdylib` artifacts on desktop targets.

### Per-Command Overrides
- **Restore full debug symbols** when using a debugger (`lldb`, `gdb`, Visual Studio, etc.):
  ```bash
  CARGO_PROFILE_DEV_DEBUG=2 cargo test -p session-manager
  ```
  *(PowerShell: `$env:CARGO_PROFILE_DEV_DEBUG = 2; cargo test -p session-manager`)*
- **Disable incremental caching** when disk space is tightest:
  ```bash
  CARGO_INCREMENTAL=0 cargo build
  ```
  *(PowerShell: `$env:CARGO_INCREMENTAL = 0; cargo build`)*

### Release Profile Settings (`[profile.release]`)
- `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `debug = 0` optimize release binaries for size and runtime performance.
- `strip = "debuginfo"` removes debuginfo while preserving symbol tables required by `linuxdeploy` during Linux AppImage bundling (`NO_STRIP=true`).
- `panic = "abort"` removes unwinding tables for a smaller binary; `std::panic::catch_unwind` is unused across the workspace, trading cross-FFI panic unwinding for reduced binary size.

### Cleaning Build Artifacts (`scripts/clean-build.*`)
Use the cleanup helper scripts to inspect and reclaim build storage safely (verified against `Cargo.toml` and `src-tauri/tauri.conf.json`; never touches source files, docs, user data, or `release-artifacts/`):

```powershell
# PowerShell (Windows) — preview what would be deleted
.\scripts\clean-build.ps1 -All -DryRun
.\scripts\clean-build.ps1 --all --dry-run

# Default: clean target/debug only (preserves target/release and installers)
.\scripts\clean-build.ps1

# Clean incremental compilation caches only
.\scripts\clean-build.ps1 --incremental-only

# Clean target/, dist/, and .vite/
.\scripts\clean-build.ps1 --all
```

```bash
# Bash (Linux / macOS / Git Bash) — preview what would be deleted
./scripts/clean-build.sh --all --dry-run

# Default: clean target/debug only (preserves target/release and installers)
./scripts/clean-build.sh

# Clean incremental compilation caches only
./scripts/clean-build.sh --incremental-only

# Clean target/, dist/, and .vite/
./scripts/clean-build.sh --all
```

*(Pass `-Force` / `--force` to skip the `[y/N]` confirmation prompt.)*

---

## Runtime Data Directory
Local SQLite databases, settings, and diagnostic exports are stored in the platform user-data directory:
- **Windows:** `%APPDATA%\ai.echo.assistant`
- **Linux:** `$XDG_DATA_HOME/ai.echo.assistant` (defaults to `~/.local/share/ai.echo.assistant`)
