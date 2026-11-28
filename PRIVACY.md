# Echo AI — Privacy Notice & Data Handling

## What Echo AI Captures
- **Audio:** Only captures when you explicitly start an audio test or live session. An always-visible indicator shows active capture. Raw audio is **never saved to disk by default**.
- **Screen Context:** Disabled by default (`screen_capture.enabled = false`). Frames are captured only when enabled or manually triggered, downscaled (`<= 1280px`), compressed, and deduplicated before sending.
- **Local History & Workspaces:** Conversation transcripts and knowledge-base metadata are stored locally in SQLite inside the OS app data directory (`echo.db`, `echo_kb.db`), and can be deleted per item or per workspace at any time.

## What Is Sent to Google
When listening or querying, Echo transmits selected audio streams (16 kHz PCM), optional screen JPEG frames, typed text queries, and active workspace context to official Google Gemini API endpoints (`generativelanguage.googleapis.com`).

## Free Tier vs. Paid Tier Privacy Terms
Per Google's Gemini API Terms of Service (`docs/PRIVACY_RESEARCH.md`):
- **Free Tier (unbilled project):** Google may use inputs (audio, screen frames, files, prompts) and outputs to improve Google products and train models, including human review of disconnected samples. **Do not stream confidential, PII, or proprietary data on Free Tier.**
- **Paid Tier (Cloud Billing linked):** Google states inputs and outputs are not used to improve products or train models.
- **EEA / UK / Switzerland:** Google's Gemini API Terms require Paid Services when distributing API clients to users in those regions.
