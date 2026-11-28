# Echo AI — Arch Linux, GNOME & Wayland/X11 Platform Research

**Verification Date:** `2026-11-25`  
**Research Agent:** R2-Linux  
**Official Sources:**
- ArchWiki PipeWire & WirePlumber: https://wiki.archlinux.org/title/PipeWire | https://wiki.archlinux.org/title/WirePlumber
- XDG Desktop Portal Specification: https://flatpak.github.io/xdg-desktop-portal/docs/
- Tauri v2 Linux Prerequisites & AppImage: https://v2.tauri.app/start/prerequisites/ | https://v2.tauri.app/distribute/appimage/
- Crate Docs: https://docs.rs/cpal | https://docs.rs/pipewire | https://docs.rs/libpulse-binding | https://docs.rs/ashpd | https://docs.rs/keyring

---

## 1. PipeWire & `pipewire-pulse` Audio Capture
- Arch Linux uses `pipewire`, `pipewire-audio`, `pipewire-pulse`, `pipewire-alsa`, `wireplumber`.
- System audio is captured passively via sink `.monitor` sources (`@DEFAULT_MONITOR@` / `@DEFAULT_SINK@.monitor` or `*.monitor` enumerated via `libpulse-binding` / `cpal` `pipewire` backend).
- Per-app isolation on PipeWire uses `pw-record -P "stream.capture.sink=true" --target <object.serial|node.name>` or `pipewire` crate `PW_KEY_TARGET_OBJECT`.
- **TASCAM US-122L:** Supported natively by Linux kernel module `snd_usb_us122l` (USB `0644`); `alsamixer` showing no software controls is expected (physical gain knobs on hardware).
- **Bluetooth:** WirePlumber auto-switches BT headsets from A2DP to HFP when a mic stream opens (`bluetooth.autoswitch-to-headset-profile`).

## 2. Screen Capture (GNOME Wayland vs. X11)
- Direct framebuffer scraping fails on GNOME Wayland (Mutter omits `zwlr_screencopy_v1`).
- **Official Wayland path:** `org.freedesktop.portal.ScreenCast` (`ashpd` crate) with `PersistMode::Persistent` + single-use rotating `restore_token` -> PipeWire video stream. Point-in-time screenshot utilities like `xcap` may trigger GNOME's permission prompt on every invocation under Wayland, whereas X11 (`XDG_SESSION_TYPE=x11`) works directly.

## 3. Secret Service (`keyring`)
- Use `keyring` `3.x` with `features = ["sync-secret-service", "crypto-rust"]` (`default-features = false`).
- **Never** use `linux-native` (`keyutils`) alone — kernel keyrings are volatile in-memory and lost on reboot. Secret Service persists in `gnome-keyring-daemon` / `KWallet` over D-Bus.

## 4. Floating Overlay & Global Shortcuts on GNOME Wayland
| Capability | X11 / XWayland | Native GNOME Wayland (Mutter) | Fallback / Documentation |
| :--- | :--- | :--- | :--- |
| `set_position` | Supported | **Ignored** by Wayland `xdg-shell` | Compositor placement or `GDK_BACKEND=x11`. |
| `alwaysOnTop` | Supported | **Ignored** (`wlr-layer-shell` also unsupported on Mutter) | User titlebar *"Always on Top"* or `GDK_BACKEND=x11`. |
| Global Shortcuts | Works via `XGrabKey` | Requires XDG `GlobalShortcuts` portal (**GNOME 48+**, reverse-DNS `bundle.identifier`) | Graceful error handling + `--toggle` CLI / GNOME Settings shortcut binding. |
| Transparency | Supported | Supported (watch WebKitGTK DMA-BUF glitches -> `WEBKIT_DISABLE_DMABUF_RENDERER=1`) | Document env var workaround. |

## 5. Arch Linux & AppImage Packaging
- Dependencies: `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `libappindicator-gtk3`, `pipewire`, `pipewire-pulse`, `alsa-lib`, `dbus`. Optional: `xdg-desktop-portal`, `xdg-desktop-portal-gnome`, `gnome-keyring`.
- AppImage build requires `NO_STRIP=true` so `linuxdeploy` preserves `__TAURI_BUNDLE_TYPE`, and release AppImages should be built on an older baseline (`ubuntu-22.04` CI) for `glibc` compatibility.
