# Windows 11 x64 Packaging & Build Guide

## Prerequisites
1. **Visual Studio 2022 Build Tools** with workload **Desktop development with C++** (`Microsoft.VisualStudio.Workload.VCTools`) and **Windows 10/11 SDK**:
   ```powershell
   winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
2. **Rust stable (`x86_64-pc-windows-msvc`)** and **Node.js LTS (`>= 20`)**.
3. **WebView2 Runtime** (pre-installed on Windows 11).

## Build Commands
```powershell
npm.cmd install
npm.cmd run build
npx tauri build --bundles nsis
```

## Output Artifacts
- Executable: `target/release/echo-ai.exe`
- NSIS Installer (`currentUser`): `target/release/bundle/nsis/Echo AI_0.1.0_x64-setup.exe`

## Runtime Data Directory
User databases, configuration, and local diagnostics are stored under `%APPDATA%\ai.echo.assistant`.

> **Note on MSI (WiX Toolset v3):** NSIS (`-setup.exe`) is configured as the primary installer because WiX v3 `.msi` packaging requires the legacy Windows `VBSCRIPT` optional feature, which is deprecated/disabled on fresh Windows 11 24H2+ installations.
