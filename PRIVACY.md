# Echo AI — Privacy Notice & Data Handling

This document explains what data Echo AI captures, what is stored locally, what is transmitted to Google's Gemini API, and your responsibilities when using the application.

---

## 1. Audio & Screen Capture Behavior

- **Audio Capture:** Echo AI only captures audio when you explicitly start an audio device test or a live session. An always-visible indicator shows active capture state. Raw audio (`16 kHz` PCM16) is streamed in memory and is **never saved to disk by default**.
- **Screen Capture:** Disabled by default (`screen_capture.enabled = false`). When enabled or manually triggered, frames are downscaled (`<= 1280px`), JPEG-compressed, and deduplicated (`32x32` luma diff) before transmission. Unchanged frames are skipped.

---

## 2. What Is Transmitted to Google

When listening, analyzing screen context, or sending a query, Echo AI connects directly from your machine to Google's official endpoints (`generativelanguage.googleapis.com`) and transmits:
- Selected audio streams (16 kHz mono PCM16) during active Live sessions
- Optional JPEG screen frames (only when screen capture is enabled or triggered)
- Typed text prompts and active Knowledge Base workspace context (or files explicitly uploaded to the Gemini Files API, which carry a 48-hour TTL)

Echo AI has no intermediary backend server—your data goes directly from your desktop to Google using your own API key.

---

## 3. API Key Storage & Local Databases

- **OS Keyring Storage:** Your Google AI Studio API key is stored exclusively in your operating system's native secret store via `KeyringSecretStore` (Windows Credential Manager on Windows, `org.freedesktop.secrets` Secret Service on Linux). It is never written to SQLite, JSON settings, or `localStorage`.
- **Local SQLite Databases:** Conversation transcripts, session metadata, and Knowledge Base workspaces are stored locally in `echo.db` and `echo_kb.db` inside your OS app data directory (`%APPDATA%\ai.echo.assistant` on Windows; `$XDG_DATA_HOME/ai.echo.assistant` on Linux).
- **History Deletion:** You can delete individual conversation sessions, clear history, or delete Knowledge Base workspaces and remote Gemini Files API uploads at any time from the UI.

---

## 4. Google Gemini API Terms: Free Tier vs. Paid Tier

Per Google's Gemini API Additional Terms of Service (`docs/PRIVACY_RESEARCH.md`):

- **Free Tier (Unpaid Services / no Cloud Billing linked):** Google may use submitted inputs (audio, screen frames, files, prompts) and model outputs to improve Google products and train models, and disconnected samples may be reviewed by human reviewers. **Do not stream confidential, personal (PII), regulated, or proprietary data on the Free Tier.**
- **Paid Tier (Paid Services / Cloud Billing linked):** Google states that prompts and outputs submitted under Paid Services are not used to improve Google products or train models.
- **EEA, UK & Switzerland Notice:** Google's Gemini API Additional Terms state that Paid Services must be used when making API clients available to users in the **European Economic Area (EEA), Switzerland, or the United Kingdom**. Users in those regions must configure a Paid Services project or verify current regional eligibility under Google's terms.

---

## 5. Privacy Limitations & Participant Consent

- **No Remote Billing Verification:** Echo AI cannot remotely query Google to verify whether a supplied API key is linked to a billed or unbilled project.
- **Legal Consent Responsibility:** Recording, capturing, or transcribing meetings, calls, or conversations may be subject to two-party or all-party consent laws in your jurisdiction. **You are solely responsible for informing participants and obtaining required consent before capturing or transcribing any conversation.**
