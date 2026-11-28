# Echo AI — Known Limitations

**Date:** `2026-11-25`

## 1. Gemini API & Live API Limitations
- **Native Audio Only (`gemini-3.8-live`):** Active `gemini-3.8-live` models only accept `responseModalities: ["AUDIO"]`. Echo requests `outputAudioTranscription: {}` to render streaming text silently and discards 24 kHz output audio by default.
- **No Structured JSON Schema in Live API:** `responseSchema`, `responseJsonSchema`, and `responseMimeType` are unsupported on the Live WebSocket endpoint; strict structured outputs require the REST `generateContent` endpoint.
- **Connection Lifetime:** Live WebSocket connections terminate after ~10 minutes (with ~60s `goAway` notice). Session resumption (`sessionResumptionUpdate.newHandle`) and sliding-window `contextWindowCompression` mitigate disconnects, though brief reconnection latency can occur.
- **No Remote Billing Verification API:** Google AI Studio does not provide a client API to verify whether Cloud Billing is attached to a project. Echo's `FreeOnly` mode strictly enforces Free Tier model allowlists, disables paid-only features, and stops on `429`, while advising users to use a project without billing linked.
- **Free Tier Privacy:** On Free Tier (unbilled), Google's Terms allow Google to use submitted audio, screen frames, files, and outputs to improve products and train models (subject to human review). Users in the EEA, UK, or Switzerland face additional Paid Services distribution rules under Gemini API Terms.

## 2. Windows 11 Limitations
- **Process-Specific Audio Loopback:** Requires Windows 10 Build 20348+ / Windows 11. Older Windows builds fall back to full system render-endpoint WASAPI loopback.
- **Bluetooth Headsets (A2DP vs. HFP):** Opening a Bluetooth headset microphone switches classic Bluetooth devices from stereo A2DP to 8/16 kHz mono HFP, degrading playback quality and invalidating the render endpoint. Use a wired/USB/laptop mic when listening over classic Bluetooth headphones.
- **Legacy USB Interfaces (e.g., TASCAM US-122L):** May lock hardware sample rates (44.1 kHz) and use 24-bit-in-32-bit PCM frames; Echo resamples dynamically to 16 kHz mono.
- **WGC Yellow Privacy Border:** Windows 11 draws a yellow border around WGC-captured windows unless permitted by OS settings/capability.

## 3. Linux / Arch Linux / GNOME Wayland Limitations
- **No Client Window Positioning:** Wayland (`xdg-shell`) forbids client apps from setting global coordinates (`set_position` is a no-op under native GNOME Wayland).
- **No Always-on-Top via Client API:** GNOME Mutter ignores `gtk_window_set_keep_above` and does not implement `wlr-layer-shell`. Users on native GNOME Wayland must use the window titlebar "Always on Top" option or launch under XWayland (`GDK_BACKEND=x11`).
- **Global Shortcuts:** Requires `org.freedesktop.portal.GlobalShortcuts` (supported on GNOME 48+, KDE 5.27+, Hyprland; unsupported on GNOME < 48). Echo supports graceful degradation and a `--toggle` single-instance CLI trigger for compositor keybindings.
- **Screen Capture:** GNOME Wayland requires interactive user consent via XDG Desktop Portal ScreenCast (`ashpd`) with `PersistMode::Persistent` + rotating `restore_token`. Point-in-time screenshot APIs can re-prompt on Wayland.
- **WebKitGTK Transparency:** Certain Mesa/NVIDIA drivers on Wayland require `WEBKIT_DISABLE_DMABUF_RENDERER=1` for clean transparent overlay rendering.
- **Linux Runtime Verification:** Development and build verification in this environment ran on Windows 11 x64; Linux runtime execution on Arch Linux / GNOME Wayland requires testing on the target Arch system.
