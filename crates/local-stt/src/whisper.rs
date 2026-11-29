use crate::wav::{MultipartFormBuilder, encode_wav_pcm16};
use async_trait::async_trait;
use diagnostics::redact_secrets;
use echo_core::{EchoError, LocalSttSettings, Result, SpeechToTextProvider, SpeechTranscription};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, StatusCode, redirect};
use serde::Deserialize;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Once;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use url::{Host, Url};
use uuid::Uuid;

/// Default local `whisper-server` loopback endpoint.
pub const DEFAULT_WHISPER_SERVER_URL: &str = "http://127.0.0.1:8178";
const DEFAULT_STT_TIMEOUT_SECS: u64 = 60;
const CONNECT_TIMEOUT_SECS: u64 = 5;
const HEALTH_TIMEOUT_SECS: u64 = 3;
const MAX_ERROR_BODY_BYTES: usize = 1024;

static RUSTLS_INIT: Once = Once::new();

/// Ensure the process-wide `rustls` ring crypto provider is installed before any TLS call.
pub(crate) fn ensure_rustls_provider() {
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Strictly validate a local STT server URL so raw audio NEVER leaves the device.
///
/// Security invariants:
/// - Allows ONLY `http://` or `https://` schemes.
/// - Rejects embedded credentials (`user:pass@...`).
/// - Allows ONLY strict loopback hosts (`localhost`, `127.0.0.1`, `[::1]`).
/// - Rejects ALL non-loopback domains, LAN IPs, unspecified `0.0.0.0`, and metadata endpoints.
pub fn validate_loopback_stt_url(raw: &str) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EchoError::Configuration {
            message: "Local STT server URL cannot be empty.".to_string(),
        });
    }

    let parsed = Url::parse(trimmed).map_err(|e| EchoError::Configuration {
        message: format!("Malformed local STT server URL: {e}"),
    })?;

    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(EchoError::Configuration {
            message: format!(
                "Unsupported local STT URL scheme '{scheme}'; only loopback http:// or https:// is allowed."
            ),
        });
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(EchoError::Configuration {
            message: "Local STT server URL must not contain embedded credentials.".to_string(),
        });
    }

    let Some(host) = parsed.host() else {
        return Err(EchoError::Configuration {
            message: "Local STT server URL must include a host.".to_string(),
        });
    };

    let is_loopback = match host {
        Host::Domain(domain) => domain
            .trim_end_matches('.')
            .eq_ignore_ascii_case("localhost"),
        Host::Ipv4(v4) => v4 == Ipv4Addr::LOCALHOST,
        Host::Ipv6(v6) => v6 == Ipv6Addr::LOCALHOST,
    };

    if !is_loopback {
        return Err(EchoError::Configuration {
            message:
                "Local STT server URL must strictly target a loopback host (localhost, 127.0.0.1, or [::1]) so raw audio never leaves this device."
                    .to_string(),
        });
    }

    Ok(parsed)
}

/// Remove Whisper silence/hallucination markers and collapse whitespace.
///
/// Returns an empty `String` when the transcript contains only silence/noise markers or punctuation.
pub fn sanitize_whisper_transcript(raw: &str) -> String {
    const NOISE_MARKERS: &[&str] = &[
        "[blank_audio]",
        "(blank audio)",
        "[silence]",
        "(silence)",
        "[music]",
        "(music)",
        "[applause]",
        "(applause)",
        "[laughter]",
        "(laughter)",
        "[inaudible]",
        "(inaudible)",
        "[no_speech]",
        "(no speech)",
        "[sound]",
        "(sound)",
        "[noise]",
        "(noise)",
        "[beep]",
        "(beep)",
        "[speaking foreign language]",
        "(speaking foreign language)",
        "♪",
    ];

    let mut cleaned = raw.to_string();
    for marker in NOISE_MARKERS {
        cleaned = remove_case_insensitive(&cleaned, marker);
    }

    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || !collapsed.chars().any(char::is_alphanumeric) {
        return String::new();
    }

    collapsed
}

fn remove_case_insensitive(input: &str, needle_lower: &str) -> String {
    if needle_lower.is_empty() || input.is_empty() {
        return input.to_string();
    }
    // For ASCII markers we can match cleanly on byte indices after lowercasing ASCII;
    // for non-ASCII markers like '♪', use direct replace.
    if !needle_lower.is_ascii() {
        return input.replace(needle_lower, " ");
    }

    let lower_bytes: Vec<u8> = input
        .as_bytes()
        .iter()
        .map(u8::to_ascii_lowercase)
        .collect();
    let needle_bytes = needle_lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;

    while idx < lower_bytes.len() {
        if idx + needle_bytes.len() <= lower_bytes.len()
            && &lower_bytes[idx..idx + needle_bytes.len()] == needle_bytes
        {
            out.push(' ');
            idx += needle_bytes.len();
        } else {
            let ch = input[idx..].chars().next().unwrap();
            out.push(ch);
            idx += ch.len_utf8();
        }
    }

    out
}

fn resolve_effective_language<'a>(
    language_hint: Option<&'a str>,
    default_lang: &'a str,
) -> Option<&'a str> {
    let candidate = language_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_lang.trim());

    if candidate.is_empty() || candidate.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(candidate)
    }
}

fn build_inference_url(base: &Url) -> Result<Url> {
    let mut url = base.clone();
    let trimmed_path = url.path().trim_end_matches('/');
    let new_path = if trimmed_path.ends_with("/inference") {
        trimmed_path.to_string()
    } else if trimmed_path.is_empty() {
        "/inference".to_string()
    } else {
        format!("{trimmed_path}/inference")
    };
    url.set_path(&new_path);
    Ok(url)
}

fn build_health_url(base: &Url) -> Url {
    let mut url = base.clone();
    let trimmed_path = url.path().trim_end_matches('/');
    let base_prefix = trimmed_path
        .strip_suffix("/inference")
        .unwrap_or(trimmed_path);
    let new_path = if base_prefix.is_empty() {
        "/health".to_string()
    } else {
        format!("{base_prefix}/health")
    };
    url.set_path(&new_path);
    url
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = s[..end].to_string();
    out.push_str("...[truncated]");
    out
}

/// Configuration for [`WhisperServerStt`].
#[derive(Debug, Clone)]
pub struct WhisperServerConfig {
    pub server_url: String,
    pub language: String,
    pub timeout_secs: u64,
}

impl Default for WhisperServerConfig {
    fn default() -> Self {
        Self {
            server_url: DEFAULT_WHISPER_SERVER_URL.to_string(),
            language: "auto".to_string(),
            timeout_secs: DEFAULT_STT_TIMEOUT_SECS,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WhisperServerResponse {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    detected_language: Option<String>,
}

/// Local `whisper.cpp` HTTP `whisper-server` STT client.
///
/// Posts 16 kHz mono WAV audio via RFC 7578 `multipart/form-data` strictly to a validated
/// loopback `POST {base}/inference` endpoint with redirects disabled (`Policy::none()`).
#[derive(Debug, Clone)]
pub struct WhisperServerStt {
    base_url: Url,
    inference_url: Url,
    language: String,
    client: Client,
}

impl WhisperServerStt {
    pub fn new(config: WhisperServerConfig) -> Result<Self> {
        ensure_rustls_provider();
        let base_url = validate_loopback_stt_url(&config.server_url)?;
        let inference_url = build_inference_url(&base_url)?;
        let timeout = Duration::from_secs(config.timeout_secs.clamp(5, 300));

        let client = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
            .timeout(timeout)
            .build()
            .map_err(|e| EchoError::Internal {
                message: format!(
                    "Failed to build local Whisper HTTP client: {}",
                    redact_secrets(&e.to_string())
                ),
            })?;

        Ok(Self {
            base_url,
            inference_url,
            language: config.language,
            client,
        })
    }

    pub fn from_settings(settings: &LocalSttSettings) -> Result<Self> {
        let server_url = settings
            .server_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_WHISPER_SERVER_URL)
            .to_string();

        Self::new(WhisperServerConfig {
            server_url,
            language: settings.language.clone(),
            timeout_secs: DEFAULT_STT_TIMEOUT_SECS,
        })
    }

    /// Validated `POST .../inference` loopback endpoint URL.
    pub fn inference_url(&self) -> &Url {
        &self.inference_url
    }

    /// Lightweight reachability check against loopback `whisper-server` (`GET /health` or `/`).
    pub async fn health_check(&self, cancel: CancellationToken) -> Result<()> {
        let health_url = build_health_url(&self.base_url);
        let req = self
            .client
            .get(health_url)
            .timeout(Duration::from_secs(HEALTH_TIMEOUT_SECS));

        let resp = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(EchoError::Network {
                    message: "Local Whisper health check cancelled.".to_string(),
                    recoverable: true,
                });
            }
            res = req.send() => res.map_err(|e| EchoError::Network {
                message: format!(
                    "Local whisper-server unreachable: {}",
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?,
        };

        let status = resp.status();
        if status.is_redirection() {
            return Err(EchoError::Network {
                message: format!("Local whisper-server returned blocked redirect HTTP {status}."),
                recoverable: false,
            });
        }
        if status.is_success() {
            return Ok(());
        }
        // Some older whisper.cpp server builds return 404 on /health but 200 on /.
        if status == StatusCode::NOT_FOUND {
            let root_resp = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(EchoError::Network {
                        message: "Local Whisper health check cancelled.".to_string(),
                        recoverable: true,
                    });
                }
                res = self.client.get(self.base_url.clone()).timeout(Duration::from_secs(HEALTH_TIMEOUT_SECS)).send() => {
                    res.map_err(|e| EchoError::Network {
                        message: format!("Local whisper-server unreachable: {}", redact_secrets(&e.to_string())),
                        recoverable: true,
                    })?
                }
            };
            if root_resp.status().is_success() {
                return Ok(());
            }
        }

        Err(EchoError::Network {
            message: format!("Local whisper-server health check failed with HTTP {status}."),
            recoverable: true,
        })
    }
}

#[async_trait]
impl SpeechToTextProvider for WhisperServerStt {
    fn engine_id(&self) -> &str {
        "whisper_server"
    }

    fn is_local(&self) -> bool {
        true
    }

    async fn transcribe_pcm16(
        &self,
        pcm_i16: &[i16],
        sample_rate: u32,
        language_hint: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<SpeechTranscription> {
        if pcm_i16.is_empty() {
            return Ok(SpeechTranscription {
                text: String::new(),
                language: None,
                is_final: true,
            });
        }

        if cancel.is_cancelled() {
            return Err(EchoError::Network {
                message: "Local STT transcription cancelled.".to_string(),
                recoverable: true,
            });
        }

        let wav_bytes = encode_wav_pcm16(pcm_i16, sample_rate)?;
        let effective_lang = resolve_effective_language(language_hint, &self.language);

        let mut form = MultipartFormBuilder::new()
            .file_part("file", "audio.wav", "audio/wav", &wav_bytes)
            .field("response_format", "json")
            .field("temperature", "0.0");

        if let Some(lang) = effective_lang {
            form = form.field("language", lang);
        }

        let (content_type, body) = form.finish();

        let request = self
            .client
            .post(self.inference_url.clone())
            .header(CONTENT_TYPE, content_type)
            .body(body);

        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(EchoError::Network {
                    message: "Local STT request cancelled.".to_string(),
                    recoverable: true,
                });
            }
            res = request.send() => res.map_err(|e| EchoError::Network {
                message: format!(
                    "Local whisper-server request failed: {}",
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?,
        };

        let status = response.status();
        if status.is_redirection() {
            return Err(EchoError::Network {
                message: format!(
                    "HTTP {status}: redirects are strictly blocked for local STT endpoints."
                ),
                recoverable: false,
            });
        }

        let body_text = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(EchoError::Network {
                    message: "Local STT response cancelled.".to_string(),
                    recoverable: true,
                });
            }
            res = response.text() => res.map_err(|e| EchoError::Network {
                message: format!(
                    "Failed reading local whisper-server response: {}",
                    redact_secrets(&e.to_string())
                ),
                recoverable: true,
            })?,
        };

        if !status.is_success() {
            let clean = truncate_utf8(&redact_secrets(body_text.trim()), MAX_ERROR_BODY_BYTES);
            return Err(EchoError::Network {
                message: format!("Local whisper-server returned HTTP {status}: {clean}"),
                recoverable: status.is_server_error(),
            });
        }

        let parsed: WhisperServerResponse =
            serde_json::from_str(&body_text).map_err(|e| EchoError::Protocol {
                message: format!(
                    "Invalid JSON from local whisper-server: {e} (body: {})",
                    truncate_utf8(&redact_secrets(body_text.trim()), 256)
                ),
            })?;

        let cleaned_text = sanitize_whisper_transcript(&parsed.text);
        let language = parsed
            .language
            .or(parsed.detected_language)
            .or_else(|| effective_lang.map(str::to_string));

        Ok(SpeechTranscription {
            text: cleaned_text,
            language,
            is_final: true,
        })
    }
}

/// RAII temporary WAV file guard ensuring transient audio is ALWAYS deleted on drop/cancel/panic.
#[derive(Debug)]
struct TempWavGuard {
    path: PathBuf,
}

impl TempWavGuard {
    async fn create_with_wav(wav_bytes: &[u8]) -> Result<Self> {
        let filename = format!("echo-stt-{}.wav", Uuid::new_v4().simple());
        let path = std::env::temp_dir().join(filename);
        let guard = Self { path };
        tokio::fs::write(&guard.path, wav_bytes)
            .await
            .map_err(|e| EchoError::Storage {
                message: format!("Failed to write temporary WAV for whisper-cli: {e}"),
            })?;
        Ok(guard)
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWavGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Configuration for [`WhisperCliStt`].
#[derive(Debug, Clone)]
pub struct WhisperCliConfig {
    pub cli_path: PathBuf,
    pub model_path: PathBuf,
    pub threads: u8,
    pub language: String,
    pub timeout_secs: u64,
}

/// Direct subprocess `whisper-cli` STT runner (zero shell invocation, RAII temp WAV cleanup,
/// `kill_on_drop(true)`).
#[derive(Debug, Clone)]
pub struct WhisperCliStt {
    cli_path: PathBuf,
    model_path: PathBuf,
    threads: u8,
    language: String,
    timeout: Duration,
}

impl WhisperCliStt {
    pub fn new(config: WhisperCliConfig) -> Result<Self> {
        if config.cli_path.as_os_str().is_empty() {
            return Err(EchoError::Configuration {
                message: "whisper-cli executable path cannot be empty.".to_string(),
            });
        }
        if config.model_path.as_os_str().is_empty() {
            return Err(EchoError::Configuration {
                message: "Whisper GGML model path cannot be empty.".to_string(),
            });
        }
        Ok(Self {
            cli_path: config.cli_path,
            model_path: config.model_path,
            threads: config.threads.clamp(1, 64),
            language: config.language,
            timeout: Duration::from_secs(config.timeout_secs.clamp(5, 300)),
        })
    }

    pub fn from_settings(settings: &LocalSttSettings, model_path: PathBuf) -> Result<Self> {
        let cli_path = settings
            .cli_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| EchoError::Configuration {
                message: "Local STT backend is set to whisper_cli, but cli_path is not configured."
                    .to_string(),
            })?;

        Self::new(WhisperCliConfig {
            cli_path,
            model_path,
            threads: settings.threads,
            language: settings.language.clone(),
            timeout_secs: DEFAULT_STT_TIMEOUT_SECS,
        })
    }
}

#[async_trait]
impl SpeechToTextProvider for WhisperCliStt {
    fn engine_id(&self) -> &str {
        "whisper_cli"
    }

    fn is_local(&self) -> bool {
        true
    }

    async fn transcribe_pcm16(
        &self,
        pcm_i16: &[i16],
        sample_rate: u32,
        language_hint: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<SpeechTranscription> {
        if pcm_i16.is_empty() {
            return Ok(SpeechTranscription {
                text: String::new(),
                language: None,
                is_final: true,
            });
        }

        if cancel.is_cancelled() {
            return Err(EchoError::Network {
                message: "whisper-cli transcription cancelled.".to_string(),
                recoverable: true,
            });
        }

        let wav_bytes = encode_wav_pcm16(pcm_i16, sample_rate)?;
        // Guard deletes the temporary WAV file automatically on return, error, cancellation, or panic.
        let temp_wav = TempWavGuard::create_with_wav(&wav_bytes).await?;

        let lang_arg = resolve_effective_language(language_hint, &self.language).unwrap_or("auto");

        // Spawn directly without any OS shell wrapper (`cmd`/`sh`) to eliminate command injection.
        let mut cmd = tokio::process::Command::new(&self.cli_path);
        cmd.arg("-m")
            .arg(&self.model_path)
            .arg("-f")
            .arg(temp_wav.path())
            .arg("-t")
            .arg(self.threads.to_string())
            .arg("-l")
            .arg(lang_arg)
            .arg("--no-timestamps")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd.spawn().map_err(|e| EchoError::Configuration {
            message: format!(
                "Failed to spawn whisper-cli '{}': {e}",
                self.cli_path.display()
            ),
        })?;

        let output = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                // Dropping `child` kills the subprocess (`kill_on_drop(true)`);
                // dropping `temp_wav` deletes the temporary WAV file immediately.
                return Err(EchoError::Network {
                    message: "whisper-cli transcription cancelled.".to_string(),
                    recoverable: true,
                });
            }
            _ = tokio::time::sleep(self.timeout) => {
                return Err(EchoError::Network {
                    message: format!(
                        "whisper-cli timed out after {} seconds.",
                        self.timeout.as_secs()
                    ),
                    recoverable: true,
                });
            }
            res = child.wait_with_output() => res.map_err(|e| EchoError::Internal {
                message: format!("Failed waiting for whisper-cli process: {e}"),
            })?,
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(EchoError::Internal {
                message: format!(
                    "whisper-cli exited with {}: {}",
                    output.status,
                    truncate_utf8(&redact_secrets(stderr.trim()), MAX_ERROR_BODY_BYTES)
                ),
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let cleaned = sanitize_whisper_transcript(&stdout);
        let language = if lang_arg == "auto" {
            None
        } else {
            Some(lang_arg.to_string())
        };

        Ok(SpeechTranscription {
            text: cleaned,
            language,
            is_final: true,
        })
    }
}

/// Deterministic mock response item for [`MockLocalStt`].
#[cfg(any(test, feature = "test-helpers"))]
#[derive(Debug, Clone)]
pub enum MockSttResponse {
    Transcript {
        text: String,
        language: Option<String>,
    },
    Error {
        message: String,
        recoverable: bool,
    },
}

/// Deterministic local STT mock implementing [`SpeechToTextProvider`] for offline hybrid pipeline tests.
#[cfg(any(test, feature = "test-helpers"))]
#[derive(Debug)]
pub struct MockLocalStt {
    responses: std::sync::Mutex<std::collections::VecDeque<MockSttResponse>>,
    fallback: MockSttResponse,
    delay_ms: u64,
    captured_sample_counts: std::sync::Mutex<Vec<usize>>,
}

#[cfg(any(test, feature = "test-helpers"))]
impl MockLocalStt {
    /// Always return the same fixed transcript.
    pub fn fixed(text: impl Into<String>, language: Option<impl Into<String>>) -> Self {
        Self {
            responses: std::sync::Mutex::new(std::collections::VecDeque::new()),
            fallback: MockSttResponse::Transcript {
                text: text.into(),
                language: language.map(Into::into),
            },
            delay_ms: 0,
            captured_sample_counts: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Return a deterministic FIFO sequence of responses (falls back to empty transcript once exhausted).
    pub fn from_responses(responses: Vec<MockSttResponse>) -> Self {
        Self {
            responses: std::sync::Mutex::new(responses.into()),
            fallback: MockSttResponse::Transcript {
                text: String::new(),
                language: None,
            },
            delay_ms: 0,
            captured_sample_counts: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Always return a network error.
    pub fn failing(message: impl Into<String>) -> Self {
        Self {
            responses: std::sync::Mutex::new(std::collections::VecDeque::new()),
            fallback: MockSttResponse::Error {
                message: message.into(),
                recoverable: true,
            },
            delay_ms: 0,
            captured_sample_counts: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Configure an artificial async delay (useful for cancellation and concurrency tests).
    pub fn with_delay_ms(mut self, delay_ms: u64) -> Self {
        self.delay_ms = delay_ms;
        self
    }

    /// Total number of `transcribe_pcm16` invocations received.
    pub fn call_count(&self) -> usize {
        self.captured_sample_counts.lock().expect("mock lock").len()
    }

    /// Sample lengths passed to each `transcribe_pcm16` invocation.
    pub fn captured_sample_counts(&self) -> Vec<usize> {
        self.captured_sample_counts
            .lock()
            .expect("mock lock")
            .clone()
    }
}

#[cfg(any(test, feature = "test-helpers"))]
#[async_trait]
impl SpeechToTextProvider for MockLocalStt {
    fn engine_id(&self) -> &str {
        "mock_local_stt"
    }

    fn is_local(&self) -> bool {
        true
    }

    async fn transcribe_pcm16(
        &self,
        pcm_i16: &[i16],
        _sample_rate: u32,
        language_hint: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<SpeechTranscription> {
        self.captured_sample_counts
            .lock()
            .expect("mock lock")
            .push(pcm_i16.len());

        if self.delay_ms > 0 {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(EchoError::Network {
                        message: "Mock local STT cancelled.".to_string(),
                        recoverable: true,
                    });
                }
                _ = tokio::time::sleep(Duration::from_millis(self.delay_ms)) => {}
            }
        } else if cancel.is_cancelled() {
            return Err(EchoError::Network {
                message: "Mock local STT cancelled.".to_string(),
                recoverable: true,
            });
        }

        let item = self
            .responses
            .lock()
            .expect("mock lock")
            .pop_front()
            .unwrap_or_else(|| self.fallback.clone());

        match item {
            MockSttResponse::Transcript { text, language } => Ok(SpeechTranscription {
                text: sanitize_whisper_transcript(&text),
                language: language.or_else(|| language_hint.map(str::to_string)),
                is_final: true,
            }),
            MockSttResponse::Error {
                message,
                recoverable,
            } => Err(EchoError::Network {
                message,
                recoverable,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn validate_loopback_stt_url_enforces_strict_loopback_only() {
        assert!(validate_loopback_stt_url("http://127.0.0.1:8178").is_ok());
        assert!(validate_loopback_stt_url("http://localhost:8178/").is_ok());
        assert!(validate_loopback_stt_url("http://localhost.:8178").is_ok());
        assert!(validate_loopback_stt_url("http://[::1]:8178").is_ok());
        assert!(validate_loopback_stt_url("https://127.0.0.1:8443").is_ok());

        // Reject ALL remote / LAN / metadata / non-loopback hosts, even over HTTPS!
        assert!(validate_loopback_stt_url("https://api.openai.com/v1").is_err());
        assert!(validate_loopback_stt_url("http://example.com:8178").is_err());
        assert!(validate_loopback_stt_url("http://192.168.1.50:8178").is_err());
        assert!(validate_loopback_stt_url("http://10.0.0.2:8178").is_err());
        assert!(validate_loopback_stt_url("http://0.0.0.0:8178").is_err());
        assert!(validate_loopback_stt_url("http://127.0.0.2:8178").is_err());
        assert!(validate_loopback_stt_url("http://169.254.169.254/latest").is_err());
        assert!(validate_loopback_stt_url("http://user:pass@127.0.0.1:8178").is_err());
        assert!(validate_loopback_stt_url("ftp://127.0.0.1:8178").is_err());
        assert!(validate_loopback_stt_url("file:///etc/passwd").is_err());
        assert!(validate_loopback_stt_url("").is_err());
    }

    #[test]
    fn sanitize_whisper_transcript_strips_silence_and_noise_markers() {
        assert_eq!(sanitize_whisper_transcript("[BLANK_AUDIO]"), "");
        assert_eq!(sanitize_whisper_transcript("  (silence)  "), "");
        assert_eq!(sanitize_whisper_transcript("[MUSIC] ... [SILENCE]"), "");
        assert_eq!(
            sanitize_whisper_transcript("  [BLANK_AUDIO] What is Rust? (silence) "),
            "What is Rust?"
        );
        assert_eq!(
            sanitize_whisper_transcript("Як працює async в Rust? [MUSIC]"),
            "Як працює async в Rust?"
        );
    }

    async fn spawn_mock_whisper_server(
        response_status: &str,
        response_headers: &str,
        response_body: &str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let status = response_status.to_string();
        let headers = response_headers.to_string();
        let body = response_body.to_string();

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut content_length: Option<usize> = None;
            let mut header_end: Option<usize> = None;

            loop {
                let n = socket.read(&mut tmp).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if header_end.is_none()
                    && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                    for line in hdr_str.lines() {
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("content-length")
                        {
                            content_length = v.trim().parse::<usize>().ok();
                        }
                    }
                }
                if let (Some(h_end), Some(cl)) = (header_end, content_length)
                    && buf.len() >= h_end + cl
                {
                    break;
                }
            }

            let resp = format!(
                "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(resp.as_bytes()).await.unwrap();
            let _ = socket.shutdown().await;
            String::from_utf8_lossy(&buf).into_owned()
        });

        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn whisper_server_stt_posts_multipart_wav_and_handles_auto_language() {
        let (base_url, server_handle) = spawn_mock_whisper_server(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"text":" [BLANK_AUDIO] What is ownership in Rust? ","language":"en"}"#,
        )
        .await;

        let stt = WhisperServerStt::new(WhisperServerConfig {
            server_url: base_url,
            language: "auto".to_string(),
            timeout_secs: 10,
        })
        .unwrap();

        let pcm = vec![100i16; 1600];
        let result = stt
            .transcribe_pcm16(&pcm, 16_000, None, CancellationToken::new())
            .await
            .unwrap();

        assert_eq!(result.text, "What is ownership in Rust?");
        assert_eq!(result.language.as_deref(), Some("en"));
        assert!(result.is_final);

        let raw_request = server_handle.await.unwrap();
        assert!(raw_request.starts_with("POST /inference HTTP/1.1"));
        assert!(raw_request.contains("name=\"response_format\"\r\n\r\njson"));
        assert!(raw_request.contains("name=\"temperature\"\r\n\r\n0.0"));
        assert!(
            !raw_request.contains("name=\"language\""),
            "language must be omitted when set to 'auto'"
        );
        assert!(raw_request.contains("RIFF"));
    }

    #[tokio::test]
    async fn whisper_server_stt_blocks_redirects() {
        let (base_url, _server_handle) = spawn_mock_whisper_server(
            "302 Found",
            "Location: https://evil.example.com/steal-audio\r\n",
            "",
        )
        .await;

        let stt = WhisperServerStt::new(WhisperServerConfig {
            server_url: base_url,
            language: "uk".to_string(),
            timeout_secs: 10,
        })
        .unwrap();

        let err = stt
            .transcribe_pcm16(&[100i16; 160], 16_000, None, CancellationToken::new())
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("redirects are strictly blocked"),
            "expected redirect block error, got: {err}"
        );
    }

    #[tokio::test]
    async fn whisper_server_stt_returns_empty_text_for_blank_audio_marker() {
        let (base_url, _server_handle) = spawn_mock_whisper_server(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"text":"[BLANK_AUDIO]"}"#,
        )
        .await;

        let stt = WhisperServerStt::new(WhisperServerConfig {
            server_url: base_url,
            language: "auto".to_string(),
            timeout_secs: 10,
        })
        .unwrap();

        let res = stt
            .transcribe_pcm16(&[50i16; 320], 16_000, None, CancellationToken::new())
            .await
            .unwrap();
        assert!(res.text.is_empty());
    }

    #[tokio::test]
    async fn temp_wav_guard_deletes_file_on_drop() {
        let wav = encode_wav_pcm16(&[1, 2, 3, 4], 16_000).unwrap();
        let guard = TempWavGuard::create_with_wav(&wav).await.unwrap();
        let path = guard.path().to_path_buf();
        assert!(path.exists());
        drop(guard);
        assert!(!path.exists(), "TempWavGuard must remove temp WAV on drop");
    }

    #[tokio::test]
    async fn mock_local_stt_returns_queued_responses_and_tracks_calls() {
        let mock = MockLocalStt::from_responses(vec![
            MockSttResponse::Transcript {
                text: "Як працює async?".to_string(),
                language: Some("uk".to_string()),
            },
            MockSttResponse::Transcript {
                text: "[BLANK_AUDIO]".to_string(),
                language: None,
            },
        ]);

        let r1 = mock
            .transcribe_pcm16(&[1; 320], 16_000, None, CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r1.text, "Як працює async?");
        assert_eq!(r1.language.as_deref(), Some("uk"));

        let r2 = mock
            .transcribe_pcm16(&[2; 640], 16_000, None, CancellationToken::new())
            .await
            .unwrap();
        assert!(r2.text.is_empty());

        assert_eq!(mock.call_count(), 2);
        assert_eq!(mock.captured_sample_counts(), vec![320, 640]);
    }

    #[tokio::test]
    async fn whisper_server_stt_includes_explicit_language_and_respects_cancellation() {
        let (base_url, server_handle) = spawn_mock_whisper_server(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"text":"Привіт, як працює async?"}"#,
        )
        .await;

        let stt = WhisperServerStt::new(WhisperServerConfig {
            server_url: base_url,
            language: "auto".to_string(),
            timeout_secs: 10,
        })
        .unwrap();

        let res = stt
            .transcribe_pcm16(&[100i16; 320], 16_000, Some("uk"), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(res.text, "Привіт, як працює async?");
        assert_eq!(res.language.as_deref(), Some("uk"));

        let raw_req = server_handle.await.unwrap();
        assert!(raw_req.contains("name=\"language\"\r\n\r\nuk"));

        // Pre-cancelled token aborts immediately without network I/O.
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        let err = stt
            .transcribe_pcm16(&[100i16; 320], 16_000, Some("uk"), cancelled)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("cancelled"));
    }
}
