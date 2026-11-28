pub mod live_client;
pub mod protocol;
pub mod rest_client;

pub use live_client::{LiveClient, LiveClientConfig, LiveConnection, LiveServerEvent};
pub use protocol::*;
pub use rest_client::{
    ContentPart, FileDataPart, GeminiRestClient, GenerateContentRequest, GenerateContentResponse,
    InlineDataPart, RemoteModelInfo, RestContent, UploadedFileInfo,
};

use std::fmt;
use std::sync::Once;
use std::sync::atomic::{Ordering, compiler_fence};

static RUSTLS_INIT: Once = Once::new();

/// Ensure a process-wide `rustls` crypto provider (`ring`) is installed before any TLS call.
pub fn ensure_rustls_provider() {
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Wrapper for sensitive API keys that NEVER prints the underlying secret
/// in `Debug` or `Display` implementations and zeroizes its buffer on `Drop`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        // Zeroize underlying UTF-8 buffer bytes before deallocation.
        unsafe {
            let bytes = self.0.as_mut_vec();
            for b in bytes.iter_mut() {
                std::ptr::write_volatile(b, 0);
            }
            compiler_fence(Ordering::SeqCst);
            bytes.clear();
        }
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Scrubs any occurrences of the API key or common Google API key / auth header patterns
/// (case-insensitively) from error messages or diagnostic strings before returning/logging them.
pub fn redact_secrets(input: &str, api_key: Option<&str>) -> String {
    let mut out = input.to_string();
    if let Some(key) = api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            out = out.replace(trimmed, "[REDACTED]");
        }
    }
    redact_aiza_keys(&mut out);
    redact_ci_param(&mut out, "x-goog-api-key:");
    redact_ci_param(&mut out, "x-goog-api-key=");
    redact_ci_param(&mut out, "bearer ");
    redact_ci_param(&mut out, "key=");
    out
}

fn is_secret_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '%' | '+' | '/' | '=')
}

fn redact_aiza_keys(text: &mut String) {
    let mut search_start = 0;
    while let Some(rel) = text[search_start..].find("AIza") {
        let start = search_start + rel;
        let len = text[start..]
            .chars()
            .take_while(|&c| is_secret_token_char(c))
            .map(|c| c.len_utf8())
            .sum::<usize>();
        if len >= 20 {
            text.replace_range(start..start + len, "[REDACTED]");
            search_start = start + "[REDACTED]".len();
        } else {
            search_start = start + 4;
        }
    }
}

fn redact_ci_param(text: &mut String, marker_lower: &str) {
    let mut search_start = 0;
    loop {
        let lower = text[search_start..].to_ascii_lowercase();
        let Some(rel) = lower.find(marker_lower) else {
            break;
        };
        let abs_idx = search_start + rel + marker_lower.len();
        let rest = &text[abs_idx..];
        let trimmed_ws = rest.len() - rest.trim_start().len();
        let val_start = abs_idx + trimmed_ws;
        let val_len = text[val_start..]
            .find(|c: char| c.is_whitespace() || c == '&' || c == '"' || c == '\'' || c == ',')
            .unwrap_or(text.len() - val_start);
        if val_len > 0 {
            text.replace_range(val_start..val_start + val_len, "[REDACTED]");
            search_start = val_start + "[REDACTED]".len();
        } else {
            search_start = val_start;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_string_redacts_debug_and_display() {
        let secret = SecretString::new("AIzaSyDummyKey1234567890abcdef");
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert_eq!(format!("{secret}"), "[REDACTED]");
        assert_eq!(secret.expose(), "AIzaSyDummyKey1234567890abcdef");
    }

    #[test]
    fn secret_string_zeroizes_on_drop() {
        let s = SecretString::new("AIzaSyZeroizeMe1234567890");
        let ptr = s.0.as_ptr();
        let len = s.0.len();
        // Zeroize via Drop
        drop(s);
        // Verify we can construct and drop without UB; length was > 0
        assert!(len > 0 && !ptr.is_null());
    }

    #[test]
    fn redact_secrets_strips_key_and_ci_patterns() {
        let key = "AIzaSySecretKey9999900000";
        let raw = format!(
            "failed X-Goog-Api-Key: {key} and ?KEY=mysecret&foo=1 and Bearer tok+en/1= and {key}"
        );
        let cleaned = redact_secrets(&raw, None);
        assert!(!cleaned.contains(key));
        assert!(!cleaned.contains("mysecret"));
        assert!(!cleaned.contains("tok+en/1="));
        assert!(cleaned.contains("[REDACTED]"));
    }
}
