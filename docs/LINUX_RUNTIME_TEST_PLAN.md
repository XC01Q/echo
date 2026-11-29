# Echo AI — Linux Runtime Test Plan (Arch Linux / GNOME Wayland)

> [!NOTE]
> **Current Status:** Linux support (`audio-linux`, XDG Desktop Portal integration, `packaging/linux/PKGBUILD`, and the `ubuntu-24.04` baseline AppImage CI build) is **Experimental**. Compilation and AppImage packaging are verified in CI, but full interactive Wayland/PipeWire/WebKitGTK runtime verification on a real Arch Linux desktop has **not** yet been completed.

This document provides an actionable verification checklist for testing Echo AI on **Arch Linux + GNOME Wayland**.

---

## 1. Prerequisites

### Runtime Packages (from `packaging/linux/PKGBUILD`)
Ensure the following Arch Linux packages are installed:
```bash
sudo pacman -S --needed \
  webkit2gtk-4.1 gtk3 libsoup3 cairo gdk-pixbuf2 glib2 pango \
  hicolor-icon-theme libappindicator-gtk3 librsvg \
  pipewire pipewire-pulse wireplumber alsa-lib dbus \
  wayland mesa libdrm libxcb \
  xdg-desktop-portal xdg-desktop-portal-gnome gnome-keyring
```

### Build Dependencies (only if building from source / `makepkg`)
```bash
sudo pacman -S --needed base-devel rust cargo nodejs npm clang cmake pkgconf
```

### Session Pre-Checks
Confirm you are running inside an active GNOME Wayland session with PipeWire and Secret Service:
```bash
echo "XDG_SESSION_TYPE=$XDG_SESSION_TYPE"
echo "XDG_CURRENT_DESKTOP=$XDG_CURRENT_DESKTOP"
systemctl --user status pipewire pipewire-pulse wireplumber xdg-desktop-portal xdg-desktop-portal-gnome
```
**Expected:** `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP=GNOME`, and all listed user services `active (running)`.

---

## 2. PipeWire Audio Loopback & Microphone Checks (`audio-linux`)

Verify PipeWire node enumeration and capture sources before launching Echo AI:

```bash
# 1. List PipeWire audio nodes (sinks, sources, and monitor streams)
pw-cli ls Node

# 2. Inspect default sink & source via WirePlumber
wpctl status

# 3. Verify PulseAudio compatibility layer (used by pactl/audio-linux enumeration)
pactl info
pactl list short sources
pactl list short sinks
```

### Audio Capture Test Procedure in Echo AI
1. Play a local audio file or browser video so a render sink is active.
2. Open **Echo AI → Audio Capture**.
3. Test **Microphone** mode: speak into the mic and confirm the 25 Hz audio level meter responds without clipping or dropouts.
4. Test **System Audio (Loopback / Monitor)** mode: confirm the PipeWire monitor source appears, captures playback audio, and feeds the level meter.
5. Test **Combined** mode: speak while system audio plays and confirm `CombinedMixer` blends both streams cleanly.

**Pass Criteria:**
- PipeWire/PulseAudio sources enumerate without errors.
- Level meter updates smoothly at ~25 Hz (`AudioLevel` events) for Mic, System Loopback, and Combined modes.
- Disconnecting/reconnecting a USB or Bluetooth headset does not hang or panic the app.

---

## 3. XDG Desktop Portal ScreenCast & GNOME Keyring Checks

### XDG Desktop Portal ScreenCast (Wayland Screen Capture)
1. Verify portal D-Bus services are reachable:
   ```bash
   busctl --user list | grep -E 'freedesktop\.portal|freedesktop\.secrets'
   ```
2. In **Echo AI → Settings**, enable **Screen Capture** (`screen_capture.enabled = true`).
3. Trigger a screen capture (Monitor / Window / Region).
4. Confirm the GNOME Wayland **Screen Share / ScreenCast** portal permission dialog appears and grants access, and that subsequent captures respect the granted session/token.

### GNOME Keyring (`org.freedesktop.secrets`)
1. Open **Echo AI → Providers** (or Onboarding) and save a test API key for a provider (e.g., `default-gemini` or OpenAI).
2. Restart Echo AI and verify the key remains configured (masked, e.g., `AIza...xxxx`).
3. Inspect the keyring entry metadata (without printing secrets) or delete the key from Echo AI **Providers** and confirm removal persists across restart.

**Pass Criteria:**
- Wayland ScreenCast portal prompt succeeds and delivers JPEG frames (`<= 1280px`) without crashing WebKitGTK.
- `KeyringSecretStore` saves, loads, and deletes per-provider secrets via `org.freedesktop.secrets` without falling back to plaintext storage.

---

## 4. AppImage & `makepkg` Build / Launch Checks

### Option A: AppImage Launch Check (from CI artifact or local build)
```bash
chmod +x EchoAI-*-Linux_x86_64.AppImage
./EchoAI-*-Linux_x86_64.AppImage
```
*(If WebKitGTK rendering issues occur on specific GPU drivers, note whether `WEBKIT_DISABLE_DMABUF_RENDERER=1` is needed and record it in the test report.)*

### Option B: Arch Linux `makepkg` Build & Install Check
```bash
# From a source tarball prepared for PKGBUILD:
cd packaging/linux
makepkg -si
echo-ai
```

**Pass Criteria:**
- Main window and Always-on-Top `#overlay` window render cleanly under GNOME Wayland.
- System tray icon (`libappindicator-gtk3`) and window controls work as expected.
- No WebKitGTK blank-screen crashes, PipeWire deadlocks, or unhandled D-Bus errors in terminal logs.
