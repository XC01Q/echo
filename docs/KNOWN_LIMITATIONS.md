# Echo AI — Known Limitations

This document tracks verified technical, API, and platform limitations in Echo AI `v0.1.0`.

---

## 1. Gemini API, Quotas & Live WebSocket Limitations

- **Native Audio Protocol (`AUDIO` + `outputAudioTranscription`):** Active Live models (`gemini-3.8-live`) only accept `responseModalities: ["AUDIO"]`. Echo AI requests `outputAudioTranscription: {}` to stream text silently into the UI and discards 24 kHz output audio by default.
- **No Structured JSON Schema on Live WebSocket:** `responseSchema`, `responseJsonSchema`, and `responseMimeType` are unsupported on the `BidiGenerateContent` Live WebSocket endpoint. Strict structured outputs require the REST `generateContent` endpoint.
- **Server-Side Transcription:** Audio transcription is performed server-side by the Gemini Live API during active sessions; there is no local offline Whisper/STT engine in `v0.1.0`.
- **Internet & API Key Dependency:** Echo AI is a cloud-only BYOK client in `v0.1.0`. An active internet connection and a valid Google AI Studio API key are required for live answers and transcription.
- **~10-Minute WebSocket Connection Lifetime:** Live WebSocket connections terminate after approximately 10 minutes, preceded by a ~60-second `goAway` notice. Echo AI uses `sessionResumptionUpdate.newHandle` and sliding-window `contextWindowCompression` to reconnect preemptively, though brief reconnection latency can occur.
- **Quotas & No Remote Billing Verification API:** Google AI Studio does not expose a client API to verify whether Cloud Billing is linked to a project. Echo AI's `FreeOnly` mode enforces Free Tier model allowlists, disables paid-only features, and hard-stops on `429 RESOURCE_EXHAUSTED`, while advising users to use a dedicated unbilled project. Consumer subscriptions (such as Google AI Pro) do not grant unlimited API quota.
- **Free Tier Data Terms & Regional Rules:** Under Google's Free Tier (unpaid), Google may use submitted audio, screen frames, files, and outputs to improve products and train models (including human review). Users in the **EEA, UK, or Switzerland** are subject to Google's Paid Services rules for API clients. See [`PRIVACY.md`](../PRIVACY.md).

---

## 2. Windows 11 Limitations

- **Per-Process Audio Loopback (`Win11` / Build `20348+`):** Application-specific loopback (`ActivateAudioInterfaceAsync`) requires Windows 10 Build 20348+ or Windows 11. Older Windows builds fall back to full system render-endpoint WASAPI loopback. Per-process loopback is currently marked experimental pending broader driver testing.
- **Bluetooth Headsets (A2DP vs. HFP):** Opening a Bluetooth headset microphone forces classic Bluetooth audio devices from stereo A2DP into 8/16 kHz mono Hands-Free Profile (HFP), degrading playback quality and invalidating the render endpoint. Use a wired, USB, or built-in laptop microphone when listening over classic Bluetooth headphones.
- **Legacy USB Interfaces (e.g., TASCAM US-122L):** May lock hardware sample rates (e.g., `44.1 kHz`) and use 24-bit-in-32-bit PCM frames; Echo AI dynamically resamples to `16 kHz` mono PCM16.
- **Windows SmartScreen Warning:** `v0.1.0` Windows installers are unsigned (no Authenticode certificate), so SmartScreen may warn about an unknown publisher until verified via `SHA256SUMS.txt`.
- **WGC Yellow Capture Border:** Windows 11 draws a yellow border around Windows Graphics Capture targets unless permitted by OS settings.

---

## 3. Linux / Arch Linux / Wayland Limitations

- **Unverified Runtime Scenarios:** Development and primary runtime testing for `v0.1.0` were performed on Windows 11 x64. The Linux `audio-linux` PipeWire backend, `PKGBUILD`, and `ubuntu-22.04` CI AppImage build have **not** yet undergone full interactive runtime verification on Arch Linux / GNOME Wayland.
- **No Client Window Positioning:** Wayland (`xdg-shell`) forbids client applications from setting global window coordinates (`set_position` is a no-op under native GNOME Wayland).
- **No Always-on-Top via Client API:** GNOME Mutter ignores `gtk_window_set_keep_above` and does not implement `wlr-layer-shell`. Users on native GNOME Wayland must use the window titlebar **"Always on Top"** menu or launch under XWayland (`GDK_BACKEND=x11`).
- **Global Shortcuts (`GlobalShortcuts` Portal):** Requires `org.freedesktop.portal.GlobalShortcuts` (supported on GNOME 48+, KDE Plasma 5.27+, and Hyprland; unsupported on GNOME `< 48`). Echo AI provides graceful degradation and a `--toggle` single-instance CLI flag for compositor keybindings.
- **Screen Capture on Wayland:** Requires interactive user consent via the XDG Desktop Portal ScreenCast (`ashpd`) with `PersistMode::Persistent` and a rotating `restore_token`.
- **WebKitGTK Transparency:** Certain Mesa/NVIDIA drivers on Wayland require `WEBKIT_DISABLE_DMABUF_RENDERER=1` for clean transparent `#overlay` rendering.
