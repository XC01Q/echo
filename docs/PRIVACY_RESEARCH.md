# Echo AI — Privacy, Terms of Service & Billing Safety Research

**Verification Date:** `2026-11-25`  
**Official Sources:**
- Gemini API Additional Terms of Service: https://ai.google.dev/gemini-api/terms
- Gemini API Pricing: https://ai.google.dev/gemini-api/docs/pricing
- Google Developer Program: https://developers.google.com/program
- Google AI Studio: https://aistudio.google.com

---

## 1. Free Tier vs. Paid Tier Data Privacy

| Aspect | Free Tier (Unbilled AI Studio Project) | Paid Tier (Billing Linked) |
| :--- | :--- | :--- |
| **Model Training / Product Improvement** | **YES** — Inputs (audio, screen frames, uploaded files, prompts) and outputs may be used to improve Google products and train ML models. | **NO** — Inputs and outputs are not used to improve Google products or train models. |
| **Human Review** | **YES** — Human reviewers may read/annotate disconnected samples. | **NO** (transient abuse/debugging retention only). |
| **Confidential / PII Suitability** | **NOT SAFE** — Users must be explicitly warned before streaming mic, screen captures, or private documents on Free Tier. | Suitable under Paid Terms. |
| **EEA / UK / Switzerland** | Terms state: *"You may use only Paid Services when making API Clients available to users in the European Economic Area, Switzerland, or the United Kingdom."* | Permitted for distribution. |

Echo must never claim that Free Tier processing is private or excluded from Google training. Every onboarding and Settings screen must show an accurate Privacy Tier Indicator.

---

## 2. Billing Safety Rules (`FreeOnly` vs. `CreditsPaid`)

- **Zero-Cost Guarantee Boundary:** Echo recommends creating a dedicated Google AI Studio project **without any Google Cloud Billing account linked**. Because the Gemini API does not expose a client-callable endpoint to verify whether an arbitrary API key has Cloud Billing attached, Echo **cannot** cryptographically guarantee zero billing if the user supplies a key from a billed project. Echo must display this honestly and enforce strict local allowlists + `429` hard-stop in `FreeOnly` mode.
- **No Auto-Escalation:** In `FreeOnly` mode (default), Echo blocks paid-only models (`gemini-2.5-flash-native-audio-preview-12-2025`), blocks explicit context caching, never switches keys, and stops retrying on `429 RESOURCE_EXHAUSTED`.
- **Google AI Pro & Developer Program Credits:**
  - Consumer **Google AI Pro** subscriptions do **not** provide unlimited Gemini API access.
  - Linking Google AI Pro to a **Google Developer Program** profile provides **$10 USD/month** in Cloud/Gemini promotional credits (12-month validity per monthly grant), redeemed via AI Studio by setting up a Prepay Cloud Billing account (minimum **$5 USD** prepay deposit). That project operates under **Paid Tier** billing and privacy rules.
