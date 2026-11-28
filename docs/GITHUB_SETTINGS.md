# GitHub Repository Settings & Launch Checklist

Use this guide when creating and configuring the public GitHub repository for Echo AI.

---

## 1. Repository Naming Analysis

- **Collision Note:** `aguiarsc/echo-ai-assistant` already exists on GitHub as an unrelated repository. Under a different GitHub owner/organization (`<OWNER>`), `echo-ai-assistant` is still valid, but choosing a distinct slug avoids search ambiguity.
- **Recommended Repository Names:**
  1. `echo-ai-assistant` *(primary recommendation if under your own `<OWNER>`)*
  2. `echo-ai-desktop` *(strongest alternative for search clarity)*
  3. `echo-ai-live` *(alternative emphasizing Gemini Live API)*

---

## 2. Recommended Repository Metadata

- **Description:**
  > `Open-source, cross-platform, real-time multimodal AI desktop assistant with live audio understanding, transcription, screen analysis, and BYOK Gemini Live API integration.`
- **Topics:**
  `ai-assistant`, `gemini`, `gemini-live-api`, `tauri`, `rust`, `react`, `typescript`, `desktop-app`, `audio-capture`, `wasapi`, `pipewire`, `multimodal`, `open-source`
- **Social Preview Image:**
  Upload `assets/branding/social-preview.png` under **Settings → General → Social preview**.

---

## 3. Repository Features & Security Settings

Enable the following in **Settings**:
- **Features:**
  - [x] **Issues**
  - [x] **Discussions** (recommended for Q&A, Linux testing reports, and feature ideas)
  - [ ] Wikis (unneeded; documentation lives in `README.md` and `docs/`)
- **Code security and analysis (`Settings → Code security`):**
  - [x] **Private vulnerability reporting** (required by `SECURITY.md`)
  - [x] **Dependabot alerts**
  - [x] **Dependabot security updates**
  - [x] **Secret scanning** + **Push protection** (prevents accidental commits of `AIza...` keys)

---

## 4. Branch Protection Rules (`main` / `master`)

Under **Settings → Branches → Add branch protection rule** for `main` (and/or `master`):
- [x] **Require a pull request before merging** (at least 1 approval for team repos)
- [x] **Require status checks to pass before merging**:
  - `Frontend (Typecheck, Test, Build)`
  - `Rust (Format, Clippy, Workspace Tests - windows-latest)`
  - `Rust (Format, Clippy, Workspace Tests - ubuntu-22.04)`
- [x] **Require branches to be up to date before merging**
- [x] **Do not allow bypassing the above settings** (recommended)
- [x] **Restrict force pushes** and **Do not allow deletions**

---

## 5. `<OWNER>/<REPO>` Placeholder Replacement Checklist

After creating the repository on GitHub, replace `<OWNER>/<REPO>` with your actual `owner/repo` slug in:
- [ ] [`README.md`](../README.md) (CI status badge, GitHub Releases download link, and `git clone` examples)
- [ ] [`CONTRIBUTING.md`](../CONTRIBUTING.md) (fork/clone instructions)
- [ ] [`docs/RELEASE_NOTES_v0.1.0.md`](./RELEASE_NOTES_v0.1.0.md) (if adding direct links)
