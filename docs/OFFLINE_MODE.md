# Fully Offline AI Mode (`v0.4.0`)

**Offline Mode** (`ProcessingMode::Offline`) runs the entire Echo AI pipeline **100% locally on your machine** with zero external network traffic:
- **On-Device Audio & STT:** `audio-windows` / `audio-linux` → `audio-engine` (`16 kHz` mono PCM16) → `SpeechSegmenter` VAD → local Whisper STT (`whisper-server` or `whisper-cli`).
- **On-Device Knowledge Base:** `knowledge-base::build_offline_workspace_summary` retrieves local `echo_kb.db` context with zero remote URIs or external calls.
- **On-Device LLM Inference:** Loopback-only connection to your local **Ollama**, **LM Studio**, or **`llama.cpp` (`llama-server`)** runtime via `OpenAiCompatibleProvider::new_strict_offline` (`.no_proxy()`, strict loopback validation).

---

## 1. Strict Offline Security & Privacy Guarantees

When `offline_settings.strict_offline` is enabled (the **default**):
- **Loopback-Only Enforcement (`validate_strict_offline_url`):** Only `ProviderKind::Ollama`, `ProviderKind::LmStudio`, and `ProviderKind::LlamaCppServer` are permitted, and only on loopback hosts (`http://` or `https://` on `localhost`, `127.0.0.1`, or `[::1]`) without embedded credentials or redirects (`redirect::Policy::none()`).
- **Proxy Bypass (`.no_proxy()`):** `build_loopback_http_client` explicitly disables system HTTP proxies so local LLM prompts can never leak to a corporate or misconfigured proxy.
- **Cloud Providers Blocked:** Attempting to start a live session (`start_live_session`), send a text query (`send_text_query`), upload KB documents remotely, or capture/transmit screen frames (`enforce_screen_capture_privacy`) against any cloud provider is rejected in `ProcessingMode::Offline`.
- **Zero Audio Upload (`audio_seconds_sent == 0`):** Raw audio never leaves your device.

---

## 2. Supported Local Inference Engines (`detect_local_llm_engines`)

Echo AI automatically probes default loopback ports (in **Providers** → **Local Inference Engines**) and offers 1-click setup presets:

| Engine | `ProviderKind` | Default Loopback URL | Discovery / Health Endpoint | Streaming Protocol |
| :--- | :--- | :--- | :--- | :--- |
| **Ollama** | `ollama` | `http://127.0.0.1:11434` | `GET /api/tags` | `/v1/chat/completions` SSE & `/api/chat` NDJSON |
| **LM Studio** | `lm_studio` | `http://127.0.0.1:1234/v1` | `GET /v1/models` | `/v1/chat/completions` SSE |
| **`llama.cpp` (`llama-server`)** | `llama_cpp_server` | `http://127.0.0.1:9931` (or `:8080`) | `GET /health` (`200 OK` / `503 Loading`) + `GET /v1/models` | `/v1/chat/completions` SSE |

Example `llama-server` launch command with Vulkan GPU offloading:
```bash
llama-server -m ./models/qwen2.5-3b-instruct-q4_k_m.gguf --host 127.0.0.1 --port 9931 -ngl 99 -c 4096
```

---

## 3. Built-In GGUF Model Manager (`crates/local-llm`)

In **Local Models** → **Offline LLM (GGUF) & Hardware**, `LlmModelCatalog` curates 7 official GGUF (`Q4_K_M`) models with verified HuggingFace Git-LFS `sha256` digests and exact `size_bytes`:

| Model ID | Size | Est. RAM | License | Recommended Use |
| :--- | ---: | ---: | :--- | :--- |
| `qwen2.5-1.5b-instruct-q4_k_m` | ~1.04 GiB | ~1,650 MB | `Apache-2.0` | **Eco** preset / `< 12 GB` RAM laptops |
| `gemma-2-2b-it-q4_k_m` | ~1.59 GiB | ~2,300 MB | `Gemma Terms of Use` | Compact general assistant |
| **`qwen2.5-3b-instruct-q4_k_m`** | **~1.96 GiB** | **~2,800 MB** | `Qwen Research License` | **Recommended (`Balanced`, 16 GB RAM)** |
| `llama-3.2-3b-instruct-q4_k_m` | ~1.88 GiB | ~2,700 MB | `Llama 3.2 Community License` | Balanced alternative (`3B`) |
| `phi-3.5-mini-instruct-q4_k_m` | ~2.23 GiB | ~3,100 MB | `MIT` | Code & reasoning (`3.8B`, permissive MIT) |
| `qwen2.5-7b-instruct-q4_k_m` | ~4.36 GiB | ~5,500 MB | `Apache-2.0` | **Performance** (`>= 24 GB` RAM) |
| `meta-llama-3.1-8b-instruct-q4_k_m` | ~4.58 GiB | ~5,800 MB | `Llama 3.1 Community License` | **Performance** (`>= 24 GB` RAM) |

### Security & Integrity Controls
- **Allowlisted HTTPS Downloads:** Restricted to `https://huggingface.co` and `https://*.hf.co`, with disk-space pre-checks (`sysinfo::Disks`), `Content-Range` validation on `206` resume, a `16 GiB` download cap, and automatic SHA-256 verification before atomic promotion.
- **Safe Manual `.gguf` Import:** `import_local_gguf_model` validates `b"GGUF"` 4-byte magic headers, rejects `..` path traversal and symlinks, and enforces a `32 GiB` (`MAX_GGUF_IMPORT_BYTES`) limit.
- **Main-Window IPC Enforcement:** All download, cancel, import, delete, and preset creation Tauri commands enforce `require_main_window(&window)?`.

---

## 4. Hardware Detection, Memory Budget & AMD Radeon 780M (Vulkan UMA)

`crates/local-llm/src/hardware.rs` probes CPU/RAM via `sysinfo` and runtime Vulkan devices via `ash` (`features = ["loaded"]`, requiring **no** Vulkan SDK at build time or runtime).

### Safe AI Memory Budget (`check_offline_memory_budget`)
Unified Memory Architecture (UMA) APUs share system RAM between the OS, Whisper STT, the LLM weights, and the KV cache. Echo AI enforces two simultaneous safety invariants:
1. **`total_ai_mb <= 60%` of total RAM** (`50%` in `Eco` preset), where `total_ai_mb = whisper_ram_mb + llm_ram_mb + kv_cache_mb`.
2. **`>= 4,096 MB` (`4 GiB`) OS Headroom** reserved for Windows/Linux, desktop compositor, and WebView2/WebKitGTK.

| Preset (`PerformancePreset`) | Budget Cap | Typical Hardware Target | Recommended Pairing |
| :--- | :--- | :--- | :--- |
| **`Eco`** | `50%` RAM (min `4 GiB` OS headroom) | `< 12 GB` RAM or battery | `ggml-small-q5_1` + `1.5B–3B Q4_K_M` |
| **`Balanced`** *(Default)* | `60%` RAM (min `4 GiB` OS headroom) | `12–23 GB` RAM (e.g. `16 GB` UMA laptops) | `ggml-large-v3-turbo-q5_0` + `3B Q4_K_M` |
| **`Performance`** | `60%` RAM (min `4 GiB` OS headroom) | `>= 24 GB` RAM or discrete GPU | `ggml-large-v3-turbo-q5_0` + `7B–8B Q4_K_M` |
| **`Custom`** | `60%` RAM (min `4 GiB` OS headroom) | Manual `gpu_layers` / `context_length` tuning | User-defined |

### AMD Radeon 780M (RDNA3 UMA) Platform Tuning
- **Windows 11 (WDDM Shared Memory):** Windows WDDM dynamically shares up to half of system RAM with the Radeon 780M iGPU even if BIOS UMA Frame Buffer Size is set to `512 MB`–`2 GB`. Leaving BIOS UMA at `Auto` or `2 GB` avoids starving CPU-side Whisper/OS memory while allowing Vulkan (`llama-server -ngl 99` / Ollama Vulkan) to allocate shared buffers.
- **Linux (`amdgpu` / `amdgpu.gttsize`):** On Linux kernels with `16 GB`–`32 GB` UMA APUs (Ryzen 7040/8040 series), the default `amdgpu` GTT limit can cap Vulkan allocations below what `3B`–`8B` models need. To increase the GTT pool (for example, to `12 GiB` on a `16 GiB`–`32 GB` machine), add `amdgpu.gttsize=12288` (in MiB) to your kernel command line (GRUB/systemd-boot) and reboot, and ensure `mesa-vulkan-drivers` / `vulkan-radeon` is installed.
