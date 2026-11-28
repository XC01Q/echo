# Echo AI — Windows 11 x64 Platform Research

**Verification Date:** `2026-11-25`  
**Research Agent:** R2-Win  
**Official Sources:**
- WASAPI Loopback Recording: https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording
- `IAudioClient`: https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nn-audioclient-iaudioclient
- `ActivateAudioInterfaceAsync` / Process Loopback: https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nf-mmdeviceapi-activateaudiointerfaceasync
- `IMMNotificationClient`: https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nn-mmdeviceapi-immnotificationclient
- Windows Graphics Capture (`IsBorderRequired`): https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired
- `CredWriteW`: https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew
- Tauri v2 Prerequisites & Installers: https://v2.tauri.app/start/prerequisites/ | https://v2.tauri.app/distribute/windows-installer/

---

## 1. WASAPI Loopback & Microphone Capture
- Initialize COM in MTA (`COINIT_MULTITHREADED`) via `wasapi::initialize_mta()`.
- Endpoint loopback uses `AUDCLNT_SHAREMODE_SHARED` + `AUDCLNT_STREAMFLAGS_LOOPBACK` on default or selected render endpoint (`Direction::Render` opened in capture/loopback mode).
- **Silent-Endpoint Stall Pitfall:** When no audio plays on a render endpoint, Windows stops signaling the WASAPI event handle. Use a finite timeout (`WaitForSingleObject` / `wait_for_event(20ms)`) and emit zero-filled silence frames when timed out rather than blocking forever.
- **`AUDCLNT_BUFFERFLAGS_SILENT`:** Treat flagged buffers as digital silence (`0.0f` / `0i16`); never read raw buffer bytes.
- **Format Diversity:** `GetMixFormat()` usually returns `WAVEFORMATEXTENSIBLE` (IEEE float32 at 48 kHz or 44.1 kHz, 2..8 channels) or PCM 16 / 24-in-32. Never assume 48 kHz stereo.

## 2. Process-Specific Audio Loopback
- Supported on **Windows 10 Build 20348+ / Windows 11**.
- Uses `ActivateAudioInterfaceAsync` with `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` and `AUDIOCLIENT_ACTIVATION_PARAMS` (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE` or `EXCLUDE`).
- Exposed safely in `wasapi` v0.27 (`AudioClient::new_application_loopback_client(pid, include_tree)`).
- Virtual process loopback does **not** support `GetMixFormat()` (`E_NOTIMPL`), so the caller must supply an explicit `WaveFormat` to `Initialize()`.

## 3. Device Hot-Plug, USB Interfaces (TASCAM US-122L) & Bluetooth HFP
- Catch `AUDCLNT_E_DEVICE_INVALIDATED` (`0x88890004`) on device unplug or default device change and re-initialize capture cleanly.
- **USB Audio (e.g., TASCAM US-122L):** Expect hardware-locked 44.1 kHz sample rates, 24-bit packed in 32-bit containers, and asymmetric mic/line inputs.
- **Bluetooth Headsets:** Classic Bluetooth cannot run A2DP stereo playback and HFP mic capture simultaneously; opening a BT headset mic switches Windows into 8/16 kHz mono HFP mode, invalidating the render endpoint and degrading sound. Detect `Hands-Free` / `HFP` endpoints and warn the user in Combined mode.

## 4. Recommended Crates
- Audio: `wasapi` (`0.27`), `windows` (`0.62`), `rubato` / custom windowed-sinc/linear resampler to 16 kHz mono PCM16.
- Screen Capture: `xcap` (`0.9`) — DXGI Desktop Duplication / WGC / GDI fallback. Note Per-Monitor DPI Awareness v2 and WGC yellow privacy border behavior.
- Secrets: `keyring` (`3.6`, `windows-native` feature) storing up to `CRED_MAX_CREDENTIAL_BLOB_SIZE` (2,560 bytes UTF-16LE — plenty for AI Studio API keys).
- Installer: Prefer **NSIS (`-setup.exe`)** over WiX `.msi` because WiX requires Windows optional `VBSCRIPT` feature which is disabled/deprecated on Windows 11 24H2+.
