# Echo AI — Development Guide

## Prerequisites
- **Rust stable** (`>= 1.85`; tested with `1.100.0`) with `rustfmt` and `clippy`.
- **Node.js LTS** (`>= 20`; tested with `26.13.1`) and `npm`.
- **Windows 11 x64:** Visual Studio 2022 Build Tools (**Desktop development with C++** + Windows 10/11 SDK) and WebView2 Runtime.
  - Note on Windows PowerShell: if script execution policy blocks `npm.ps1`, invoke `npm.cmd`.
- **Arch Linux:** `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `libappindicator-gtk3`, `pipewire`, `pipewire-pulse`, `wireplumber`, `alsa-lib`, `dbus`, `clang`, `pkgconf`, `base-devel`.

## Commands

### Frontend
```bash
npm.cmd install
npm.cmd run typecheck
npm.cmd test
npm.cmd run build
```

### Rust Workspace
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Tauri Desktop App
```bash
npx tauri dev
npx tauri build
```
