# Local Speech-to-Text Setup (`whisper.cpp` & Pure-Rust VAD)

Echo AI `v0.3.0` (**Hybrid Intelligence**) introduces optional on-device speech-to-text via **`crates/local-stt`** and **`LocalModelsView`**. Raw audio is segmented locally by a pure-Rust two-stage Voice Activity Detector (`SpeechSegmenter`) and transcribed on your machine by a user-installed **`whisper-server`** or **`whisper-cli`** binary using official `ggerganov/whisper.cpp` GGML `.bin` weights.

> [!NOTE]
> **Live vs. Mock Verification:** Echo AI's local STT and Hybrid Mode pipeline is verified end-to-end in CI using offline mock loopback `whisper-server` integration tests (`tests/mock-server/tests/hybrid_pipeline_tests.rs`). For **live** transcription, you must install `whisper-server` or `whisper-cli` yourself and download (or import) a GGML `.bin` model. `whisper_in_process` (in-process FFI) is **planned/unsupported** in `v0.3.0` and returns an explicit configuration error if selected.

---

## 1. Local STT Backends (`LocalSttBackendKind`)

### Option A: `whisper-server` (Recommended — Loopback HTTP)
`WhisperServerStt` keeps a warm model loaded in memory for low-latency transcription over loopback HTTP (`POST {base}/inference`, multipart WAV PCM16).

1. Obtain `whisper-server` from the official [`ggml-org/whisper.cpp`](https://github.com/ggml-org/whisper.cpp/releases) releases (or build it from source with Vulkan/CUDA/CPU support).
2. Download a GGML `.bin` model (see [Section 2](#2-official-ggerganovwhispercpp-ggml-model-catalog)).
3. Start `whisper-server` bound strictly to loopback (`127.0.0.1:8178` by default):
   ```powershell
   .\whisper-server.exe -m .\models\ggml-large-v3-turbo-q5_0.bin --host 127.0.0.1 --port 8178 -l auto -t 4
   ```
4. In Echo AI (**Local Models** → **STT Backend**), select **`whisper_server`** and keep the default URL `http://127.0.0.1:8178`, then click **Test Connection** (calls `GET /health` or `/`).

**Security Invariant (`validate_loopback_stt_url`):**
- Only `http://` or `https://` on strict loopback hosts (`localhost`, `127.0.0.1`, `[::1]`) is permitted.
- Embedded credentials (`user:pass@...`), LAN/WAN IPs, `0.0.0.0`, and HTTP redirects (`redirect::Policy::none()`) are rejected so raw audio can never leave your device.

### Option B: `whisper-cli` (Subprocess Per Utterance)
`WhisperCliStt` spawns your local `whisper-cli` binary for each VAD utterance using a temporary WAV file.

1. Obtain `whisper-cli` from [`ggml-org/whisper.cpp`](https://github.com/ggml-org/whisper.cpp/releases).
2. In Echo AI (**Local Models** → **STT Backend**), select **`whisper_cli`**, set **CLI Path** (`local_stt.cli_path`) to your `whisper-cli` executable, and select an installed `.bin` model.
3. Note: Because each utterance spawns a process and loads the model from disk, `whisper-cli` has higher per-utterance startup latency than `whisper-server`.

### Option C: `whisper_in_process` (Planned / Unsupported in `v0.3.0`)
In-process `whisper-rs` / FFI execution is **not** shipped in `v0.3.0`. Selecting `whisper_in_process` returns an explicit `Configuration` error directing you to `whisper_server` or `whisper_cli`.

---

## 2. Official `ggerganov/whisper.cpp` GGML Model Catalog

Echo AI's `WhisperModelCatalog` curates 7 official multilingual GGML `.bin` models hosted on HuggingFace (`https://huggingface.co/ggerganov/whisper.cpp/resolve/main`):

| Model ID | Filename | Approx. Size | Est. RAM | Languages | Notes |
| :--- | :--- | ---: | ---: | :--- | :--- |
| `ggml-tiny-q5_1` | `ggml-tiny-q5_1.bin` | ~32.2 MB | ~125 MB | `multilingual`, `en`, `uk`, `ru` | Fastest; best for low-end CPUs or quick English tests. |
| `ggml-base-q5_1` | `ggml-base-q5_1.bin` | ~59.7 MB | ~210 MB | `multilingual`, `en`, `uk`, `ru` | Lightweight; noticeably weaker on Ukrainian/Russian inflection. |
| `ggml-small-q5_1` | `ggml-small-q5_1.bin` | ~190.1 MB | ~520 MB | `multilingual`, `en`, `uk`, `ru` | Balanced entry point for general English + basic multilingual use. |
| `ggml-medium-q5_0` | `ggml-medium-q5_0.bin` | ~539.2 MB | ~1,300 MB | `multilingual`, `en`, `uk`, `ru` | High accuracy, slower than `large-v3-turbo` on CPU. |
| **`ggml-large-v3-turbo-q5_0`** | `ggml-large-v3-turbo-q5_0.bin` | **~574.0 MB** | **~1,400 MB** | `multilingual`, `en`, `uk`, `ru` | **Recommended (`EN` / `UK` / `RU`).** Default in `LocalSttSettings`. |
| `ggml-large-v3-turbo-q8_0` | `ggml-large-v3-turbo-q8_0.bin` | ~874.0 MB | ~1,900 MB | `multilingual`, `en`, `uk`, `ru` | Higher-precision quantization of `large-v3-turbo`. |
| `ggml-large-v3-q5_0` | `ggml-large-v3-q5_0.bin` | ~1,080.0 MB | ~2,200 MB | `multilingual`, `en`, `uk`, `ru` | Maximum accuracy; highest compute & RAM cost. |

### Why `ggml-large-v3-turbo-q5_0` Is Recommended for `EN` / `UK` / `RU`
- **Ukrainian (`uk`) & Russian (`ru`) accuracy:** Smaller Whisper models (`tiny`, `base`, `small`) frequently confuse Cyrillic morphology, technical loanwords, and mixed-language (`EN`+`UK`/`RU`) speech. `large-v3-turbo` inherits `large-v3`'s multilingual acoustic encoder and vocabulary while pruning decoder layers for much faster inference.
- **`Q5_0` quantization efficiency:** At ~574 MB on disk (~1.4 GB RAM), `q5_0` preserves near-full `large-v3-turbo` transcription quality while fitting comfortably alongside a desktop browser and IDE.

---

## 3. Resumable Downloads, SHA-256 Verification & Manual Import

### Allowlisted Downloads & Resumption
- `validate_model_download_url` strictly requires `https://` and permits **only** `huggingface.co` and `*.hf.co` (including HuggingFace CDN/LFS subdomains), with up to 5 validated redirects.
- Downloads write to a `.part` file and support HTTP `Range` resumption with strict `206 Partial Content` `Content-Range` and `Content-Length` offset validation, then atomically rename to the final `.bin` path.
- Downloads enforce an upper byte limit of `info.size_bytes + 5%` (hard-capped at `2.5 GiB` / `2,684,354,560` bytes) to prevent unbounded disk exhaustion.

### SHA-256 Verification (`Sha256Hasher`)
- Echo AI includes a built-in pure-Rust `Sha256Hasher` (`sha256_file_hex`) in `crates/local-stt/src/models.rs`.
- All 7 built-in catalog entries in `WhisperModelCatalog::builtin()` ship with verified official `ggerganov/whisper.cpp` HuggingFace Git-LFS SHA-256 digests, so `ModelManager::download_model` automatically verifies the downloaded `.part` file before committing the final `.bin` (removing corrupted `.part` files on mismatch).
- For manually imported `.bin` files (where `sha256` is user-supplied or omitted), you can verify the digest yourself before importing:
  - Windows (PowerShell): `certutil -hashfile <file>.bin SHA256` (or `Get-FileHash <file>.bin -Algorithm SHA256`)
  - Linux: `sha256sum <file>.bin`

### Manual `.bin` Model Import Rules
If you already have a GGML `.bin` file on disk, you can import it via **Local Models** → **Import Model**. `ModelManager::import_local_model` enforces the following safety checks:
1. Source path must be non-empty and must **not** contain `..` parent-directory traversal segments.
2. Source must be a regular, non-empty file within the `4 GiB` (`4,294,967,296` bytes) maximum import cap—**symlinks are rejected** (both at source and destination).
3. Filename must be a safe `.bin` filename (`is_safe_bin_filename`).
4. Imported files are copied via a `.part` staging file and atomically placed into `models_dir`, and recorded in the `local_models` SQLite table (`v3_hybrid_stt` migration).

---

## 4. Pure-Rust Two-Stage VAD (`SpeechSegmenter`) Parameter Guide

`SpeechSegmenter` processes **16 kHz mono PCM16** frames in 20 ms subframes (`320` samples) using two stages:
1. **Stage 1 (Adaptive RMS Energy Gate):** Tracks an adaptive background `noise_floor` (`[0.0005, 0.25]`) with hysteresis so steady fan/room noise does not continuously trigger speech.
2. **Stage 2 (Zero-Crossing Rate Discriminator):** Rejects non-speech artifacts such as DC / sub-30 Hz hum (`ZCR < 0.004`) and ultrasonic/Nyquist hiss (`ZCR > 0.65`), with relaxed bounds (`0.002..=0.75`) for loud speech.

All parameters live in `VadSettings` (`crates/echo-core/src/settings.rs`) and can be tuned in **Local Models**:

| Parameter | Default | Range / Unit | Effect |
| :--- | ---: | :--- | :--- |
| `sensitivity` | `0.6` | `0.0` – `1.0` | Overall VAD sensitivity scaling relative to the adaptive noise floor. |
| `speech_threshold` | `0.015` | Normalized RMS (`0.0` – `1.0`) | Base RMS floor for speech onset. Raise in noisy rooms; lower for quiet microphones. |
| `silence_duration_ms` | `700` | Milliseconds | Hangover timer before ending an utterance. Increase (e.g., `900–1200 ms`) for slow speakers with mid-sentence pauses; decrease for snappier turn-taking. |
| `pre_roll_ms` | `300` | Milliseconds | Bounded ring buffer prepended on `SpeechStarted` so initial consonants/syllables are not clipped. |
| `post_roll_ms` | `250` | Milliseconds | Small trailing audio tail retained after hangover silence trimming. |
| `max_utterance_ms` | `15000` | Milliseconds | Hard memory & latency cap forcing `UtteranceReady` flush during continuous monologues. |
