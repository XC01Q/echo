use diagnostics::redact_secrets;
use echo_core::{EchoError, ProviderError, Result};
use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::{Client, StatusCode, redirect};
use std::time::Duration;
use time::OffsetDateTime;

#[cfg(any(test, feature = "test-helpers"))]
use std::net::{Ipv4Addr, Ipv6Addr};
#[cfg(any(test, feature = "test-helpers"))]
use url::{Host, Url};

const CONNECT_TIMEOUT_SECS: u64 = 10;
const MIN_REQUEST_TIMEOUT_SECS: u64 = 5;
const MAX_REQUEST_TIMEOUT_SECS: u64 = 300;
const MAX_ERROR_BODY_BYTES: usize = 2048;

/// Build a hardened `reqwest::Client` for AI provider requests.
///
/// Security invariants:
/// - Installs the process-wide `rustls` ring crypto provider before any TLS call.
/// - Disables HTTP redirects (`redirect::Policy::none()`) so `Authorization` / `x-api-key`
///   headers can never be forwarded to a redirect target.
/// - Enforces a 10-second connect timeout and a clamped request timeout (`5..=300` seconds).
pub fn build_http_client(timeout_secs: u64) -> Result<Client> {
    gemini_client::ensure_rustls_provider();
    let clamped = timeout_secs.clamp(MIN_REQUEST_TIMEOUT_SECS, MAX_REQUEST_TIMEOUT_SECS);
    Client::builder()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
        .timeout(Duration::from_secs(clamped))
        .build()
        .map_err(|e| EchoError::Internal {
            message: format!(
                "Failed to build provider HTTP client: {}",
                redact_secrets(&e.to_string())
            ),
        })
}

/// Build a `reqwest::Client` specifically for local loopback inference servers.
/// Bypasses all system HTTP proxies (`no_proxy()`) so Strict Offline calls never traverse proxies.
pub fn build_loopback_http_client(timeout_secs: u64, connect_timeout_ms: u64) -> Result<Client> {
    gemini_client::ensure_rustls_provider();
    let clamped = timeout_secs.clamp(1, MAX_REQUEST_TIMEOUT_SECS);
    Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_millis(connect_timeout_ms.max(200)))
        .timeout(Duration::from_secs(clamped))
        .build()
        .map_err(|e| EchoError::Internal {
            message: format!(
                "Failed to build loopback provider HTTP client: {}",
                redact_secrets(&e.to_string())
            ),
        })
}

/// Redact both an optional caller-known secret and all standard provider key/header patterns.
pub fn redact_provider_text(input: &str, secret_hint: Option<&str>) -> String {
    let pre_redacted = if let Some(secret) = secret_hint {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            input.replace(trimmed, "[REDACTED]")
        } else {
            input.to_string()
        }
    } else {
        input.to_string()
    };
    redact_secrets(&pre_redacted)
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

fn parse_retry_after_ms(retry_after_header: Option<&str>) -> Option<u64> {
    let raw = retry_after_header?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(secs.saturating_mul(1000));
    }
    if let Ok(secs) = raw.parse::<f64>()
        && secs.is_finite()
        && secs >= 0.0
    {
        return Some((secs * 1000.0).round() as u64);
    }
    None
}

/// Extract the `Retry-After` HTTP header value if present and valid UTF-8.
pub fn retry_after_from_headers(headers: &HeaderMap) -> Option<&str> {
    headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok())
}

/// Classify a non-success HTTP response into a secret-redacted `ProviderError`.
pub fn classify_http_status(
    status: StatusCode,
    body: &str,
    secret_hint: Option<&str>,
    retry_after_header: Option<&str>,
) -> ProviderError {
    let clean_body = truncate_utf8(
        &redact_provider_text(body.trim(), secret_hint),
        MAX_ERROR_BODY_BYTES,
    );

    if status.is_redirection() {
        return ProviderError::Network {
            message: format!("HTTP {status}: HTTP redirects are blocked to protect API keys."),
            recoverable: false,
        };
    }

    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return ProviderError::Authentication(format!("HTTP {status}: {clean_body}"));
    }

    if status == StatusCode::TOO_MANY_REQUESTS {
        let lower = clean_body.to_ascii_lowercase();
        if lower.contains("resource_exhausted") || lower.contains("insufficient_quota") {
            return ProviderError::QuotaExhausted(format!("HTTP 429: {clean_body}"));
        }
        return ProviderError::RateLimited {
            message: format!("HTTP 429: {clean_body}"),
            retry_after_ms: parse_retry_after_ms(retry_after_header),
        };
    }

    if status.is_server_error() {
        return ProviderError::Network {
            message: format!("HTTP {status}: {clean_body}"),
            recoverable: true,
        };
    }

    ProviderError::Protocol(format!("HTTP {status}: {clean_body}"))
}

/// Classify a `reqwest::Error` into a secret-redacted `ProviderError`.
pub fn classify_reqwest_error(err: &reqwest::Error, secret_hint: Option<&str>) -> ProviderError {
    let clean = redact_provider_text(&err.to_string(), secret_hint);
    if err.is_timeout() {
        ProviderError::Timeout(clean)
    } else if err.is_redirect() {
        ProviderError::Network {
            message: "HTTP redirects are blocked to protect API keys.".to_string(),
            recoverable: false,
        }
    } else {
        ProviderError::Network {
            message: clean,
            recoverable: true,
        }
    }
}

/// Current UTC Unix timestamp in seconds.
pub fn unix_timestamp_now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Validate a loopback-only base URL for offline mock contract tests.
///
/// Strictly gated behind `#[cfg(any(test, feature = "test-helpers"))]` so release builds
/// never relax production `echo_core::validate_provider_base_url` rules.
/// Allows `http://` (or `https://`) ONLY on loopback hosts (`127.0.0.1`, `localhost`, `[::1]`).
#[cfg(any(test, feature = "test-helpers"))]
pub fn validate_loopback_test_url(raw: &str) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProviderError::InvalidUrl("Loopback test URL cannot be empty.".into()).into());
    }

    let parsed = Url::parse(trimmed).map_err(|e| {
        EchoError::from(ProviderError::InvalidUrl(format!(
            "Malformed loopback test URL: {e}"
        )))
    })?;

    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(ProviderError::InvalidUrl(format!(
            "Unsupported loopback test URL scheme '{}'; expected http or https.",
            parsed.scheme()
        ))
        .into());
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ProviderError::InvalidUrl(
            "Loopback test URL must not contain embedded credentials.".into(),
        )
        .into());
    }

    let Some(host) = parsed.host() else {
        return Err(
            ProviderError::InvalidUrl("Loopback test URL must include a host.".into()).into(),
        );
    };

    let is_loopback = match host {
        Host::Domain(domain) => domain.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(v4) => v4 == Ipv4Addr::LOCALHOST,
        Host::Ipv6(v6) => v6 == Ipv6Addr::LOCALHOST,
    };

    if !is_loopback {
        return Err(ProviderError::InvalidUrl(
            "Loopback test URL must target localhost, 127.0.0.1, or [::1] only.".into(),
        )
        .into());
    }

    Ok(parsed)
}

/// A parsed Server-Sent Events (SSE) frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Buffered, UTF-8-safe Server-Sent Events parser.
///
/// Accumulates raw bytes in a `Vec<u8>` buffer until `b'\n'` before decoding lines,
/// ensuring multi-byte UTF-8 sequences (e.g. Ukrainian/Cyrillic/emoji) split across
/// arbitrary TCP chunks are never corrupted.
#[derive(Debug, Default)]
pub struct SseParser {
    raw_buf: Vec<u8>,
    current_event: Option<String>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a raw TCP/HTTP byte chunk and return any completed SSE events.
    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.raw_buf.extend_from_slice(chunk);
        let mut events = Vec::new();

        while let Some(newline_idx) = self.raw_buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.raw_buf.drain(..=newline_idx).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(ev) = self.process_line(&line) {
                events.push(ev);
            }
        }

        events
    }

    /// Flush any remaining buffered bytes or pending event at stream EOF.
    pub fn finish(&mut self) -> Option<SseEvent> {
        if !self.raw_buf.is_empty() {
            let mut tail = std::mem::take(&mut self.raw_buf);
            if tail.last() == Some(&b'\r') {
                tail.pop();
            }
            let line = String::from_utf8_lossy(&tail);
            if let Some(ev) = self.process_line(&line) {
                return Some(ev);
            }
        }

        if !self.data_lines.is_empty() {
            let data = std::mem::take(&mut self.data_lines).join("\n");
            let event = self.current_event.take();
            return Some(SseEvent { event, data });
        }

        self.current_event = None;
        None
    }

    fn process_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            if !self.data_lines.is_empty() {
                let data = std::mem::take(&mut self.data_lines).join("\n");
                let event = self.current_event.take();
                return Some(SseEvent { event, data });
            }
            self.current_event = None;
            return None;
        }

        // SSE comment line
        if line.starts_with(':') {
            return None;
        }

        if let Some(rest) = line.strip_prefix("event:") {
            let value = rest.strip_prefix(' ').unwrap_or(rest);
            self.current_event = Some(value.to_string());
        } else if let Some(rest) = line.strip_prefix("data:") {
            let value = rest.strip_prefix(' ').unwrap_or(rest);
            self.data_lines.push(value.to_string());
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_http_status_handles_redirects_auth_rate_limit_quota_and_5xx() {
        let redirect = classify_http_status(
            StatusCode::FOUND,
            "Redirecting with sk-proj-1234567890abcdef1234",
            Some("sk-proj-1234567890abcdef1234"),
            None,
        );
        assert!(matches!(
            redirect,
            ProviderError::Network {
                recoverable: false,
                ..
            }
        ));
        assert!(
            redirect
                .to_string()
                .contains("HTTP redirects are blocked to protect API keys")
        );
        assert!(
            !redirect
                .to_string()
                .contains("sk-proj-1234567890abcdef1234")
        );

        let auth = classify_http_status(
            StatusCode::UNAUTHORIZED,
            "Invalid key sk-ant-api03-secretkey987654321",
            None,
            None,
        );
        assert!(matches!(auth, ProviderError::Authentication(_)));
        assert!(!auth.to_string().contains("sk-ant-api03-secretkey987654321"));

        let rate_limited = classify_http_status(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests",
            None,
            Some("12"),
        );
        assert!(matches!(
            rate_limited,
            ProviderError::RateLimited {
                retry_after_ms: Some(12_000),
                ..
            }
        ));

        let quota = classify_http_status(
            StatusCode::TOO_MANY_REQUESTS,
            r#"{"error":{"code":"insufficient_quota","message":"You exceeded quota"}}"#,
            None,
            Some("5"),
        );
        assert!(matches!(quota, ProviderError::QuotaExhausted(_)));

        let gemini_quota = classify_http_status(
            StatusCode::TOO_MANY_REQUESTS,
            r#"{"error":{"status":"RESOURCE_EXHAUSTED"}}"#,
            None,
            None,
        );
        assert!(matches!(gemini_quota, ProviderError::QuotaExhausted(_)));

        let server_err = classify_http_status(
            StatusCode::SERVICE_UNAVAILABLE,
            "upstream unavailable",
            None,
            None,
        );
        assert!(matches!(
            server_err,
            ProviderError::Network {
                recoverable: true,
                ..
            }
        ));
    }

    #[test]
    fn validate_loopback_test_url_accepts_only_loopback_hosts() {
        assert!(validate_loopback_test_url("http://127.0.0.1:8080/v1").is_ok());
        assert!(validate_loopback_test_url("http://localhost:11434/v1").is_ok());
        assert!(validate_loopback_test_url("http://[::1]:9000/v1").is_ok());
        assert!(validate_loopback_test_url("https://127.0.0.1:8443/v1").is_ok());

        assert!(validate_loopback_test_url("http://example.com/v1").is_err());
        assert!(validate_loopback_test_url("https://api.openai.com/v1").is_err());
        assert!(validate_loopback_test_url("http://169.254.169.254/latest").is_err());
        assert!(validate_loopback_test_url("http://user:pass@127.0.0.1:8080/v1").is_err());
        assert!(validate_loopback_test_url("ftp://127.0.0.1/v1").is_err());
    }

    #[test]
    fn sse_parser_reassembles_split_multibyte_utf8_across_chunks() {
        let mut parser = SseParser::new();
        let payload = "event: content_block_delta\r\ndata: {\"text\":\"Привіт 🚀 світ\"}\r\n\r\n";
        let bytes = payload.as_bytes();

        // Feed 1 byte at a time to stress-test multi-byte UTF-8 reassembly!
        let mut events = Vec::new();
        for b in bytes {
            events.extend(parser.push_chunk(&[*b]));
        }
        if let Some(last) = parser.finish() {
            events.push(last);
        }

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event.as_deref(), Some("content_block_delta"));
        assert_eq!(events[0].data, "{\"text\":\"Привіт 🚀 світ\"}");
    }

    #[test]
    fn sse_parser_flushes_trailing_event_without_final_blank_line() {
        let mut parser = SseParser::new();
        let evs = parser.push_chunk(b": keepalive\ndata: {\"ok\":true}");
        assert!(evs.is_empty());
        let last = parser.finish().expect("should flush trailing data at EOF");
        assert_eq!(last.event, None);
        assert_eq!(last.data, "{\"ok\":true}");
    }
}
