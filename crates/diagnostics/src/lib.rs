use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, RwLock};
use time::OffsetDateTime;

/// Default bounded ring-buffer capacity for diagnostic events.
pub const DEFAULT_LOG_CAPACITY: usize = 250;
/// Rolling window size for latency averages.
pub const LATENCY_WINDOW_SIZE: usize = 32;

/// Known subsystem identifiers in the health registry.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ComponentId {
    Audio,
    GeminiWs,
    Session,
    Quota,
    SecureStorage,
    ScreenCapture,
    Database,
}

impl ComponentId {
    pub const ALL: &'static [ComponentId] = &[
        Self::Audio,
        Self::GeminiWs,
        Self::Session,
        Self::Quota,
        Self::SecureStorage,
        Self::ScreenCapture,
        Self::Database,
    ];
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    #[default]
    Unknown,
    Healthy,
    Degraded,
    Unhealthy,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealth {
    pub status: HealthStatus,
    pub detail: Option<String>,
    pub updated_at: i64,
}

impl Default for ComponentHealth {
    fn default() -> Self {
        Self {
            status: HealthStatus::Unknown,
            detail: None,
            updated_at: OffsetDateTime::now_utc().unix_timestamp(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventSeverity {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticEvent {
    pub timestamp: i64,
    pub severity: EventSeverity,
    pub component: ComponentId,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
struct RollingMetric {
    samples: VecDeque<f32>,
}

impl RollingMetric {
    fn push(&mut self, value: f32) {
        if !value.is_finite() || value < 0.0 {
            return;
        }
        if self.samples.len() >= LATENCY_WINDOW_SIZE {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    fn avg(&self) -> Option<f32> {
        if self.samples.is_empty() {
            None
        } else {
            let sum: f32 = self.samples.iter().sum();
            Some(sum / self.samples.len() as f32)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LatencySummary {
    pub capture_ms_avg: Option<f32>,
    pub conversion_ms_avg: Option<f32>,
    pub ws_rtt_ms_avg: Option<f32>,
    pub first_token_ms_avg: Option<f32>,
    pub total_response_ms_avg: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnonymizedDiagnosticReport {
    pub generated_at: i64,
    pub os: String,
    pub arch: String,
    pub app_version: String,
    pub components: BTreeMap<ComponentId, ComponentHealth>,
    pub latency: LatencySummary,
    pub recent_events: Vec<DiagnosticEvent>,
}

#[derive(Debug)]
struct DiagnosticsState {
    log_capacity: usize,
    components: BTreeMap<ComponentId, ComponentHealth>,
    events: VecDeque<DiagnosticEvent>,
    capture_ms: RollingMetric,
    conversion_ms: RollingMetric,
    ws_rtt_ms: RollingMetric,
    first_token_ms: RollingMetric,
    total_response_ms: RollingMetric,
}

impl DiagnosticsState {
    fn new(log_capacity: usize) -> Self {
        let mut components = BTreeMap::new();
        for &id in ComponentId::ALL {
            components.insert(id, ComponentHealth::default());
        }
        Self {
            log_capacity: log_capacity.max(10),
            components,
            events: VecDeque::with_capacity(log_capacity.max(10)),
            capture_ms: RollingMetric::default(),
            conversion_ms: RollingMetric::default(),
            ws_rtt_ms: RollingMetric::default(),
            first_token_ms: RollingMetric::default(),
            total_response_ms: RollingMetric::default(),
        }
    }
}

/// Thread-safe diagnostics, health, latency, and secret-redacted event engine.
#[derive(Debug, Clone)]
pub struct DiagnosticsEngine {
    inner: Arc<RwLock<DiagnosticsState>>,
}

impl Default for DiagnosticsEngine {
    fn default() -> Self {
        Self::new(DEFAULT_LOG_CAPACITY)
    }
}

impl DiagnosticsEngine {
    pub fn new(log_capacity: usize) -> Self {
        Self {
            inner: Arc::new(RwLock::new(DiagnosticsState::new(log_capacity))),
        }
    }

    pub fn set_component_health(
        &self,
        component: ComponentId,
        status: HealthStatus,
        detail: Option<&str>,
    ) {
        let mut guard = self.inner.write().expect("diagnostics lock");
        guard.components.insert(
            component,
            ComponentHealth {
                status,
                detail: detail.map(redact_secrets),
                updated_at: OffsetDateTime::now_utc().unix_timestamp(),
            },
        );
    }

    pub fn record_event(
        &self,
        severity: EventSeverity,
        component: ComponentId,
        message: impl AsRef<str>,
    ) {
        let redacted = redact_secrets(message.as_ref());
        let mut guard = self.inner.write().expect("diagnostics lock");
        if guard.events.len() >= guard.log_capacity {
            guard.events.pop_front();
        }
        guard.events.push_back(DiagnosticEvent {
            timestamp: OffsetDateTime::now_utc().unix_timestamp(),
            severity,
            component,
            message: redacted,
        });
    }

    pub fn record_capture_ms(&self, ms: f32) {
        self.inner
            .write()
            .expect("diagnostics lock")
            .capture_ms
            .push(ms);
    }

    pub fn record_conversion_ms(&self, ms: f32) {
        self.inner
            .write()
            .expect("diagnostics lock")
            .conversion_ms
            .push(ms);
    }

    pub fn record_ws_rtt_ms(&self, ms: f32) {
        self.inner
            .write()
            .expect("diagnostics lock")
            .ws_rtt_ms
            .push(ms);
    }

    pub fn record_first_token_ms(&self, ms: f32) {
        self.inner
            .write()
            .expect("diagnostics lock")
            .first_token_ms
            .push(ms);
    }

    pub fn record_total_response_ms(&self, ms: f32) {
        self.inner
            .write()
            .expect("diagnostics lock")
            .total_response_ms
            .push(ms);
    }

    pub fn latency_summary(&self) -> LatencySummary {
        let guard = self.inner.read().expect("diagnostics lock");
        LatencySummary {
            capture_ms_avg: guard.capture_ms.avg(),
            conversion_ms_avg: guard.conversion_ms.avg(),
            ws_rtt_ms_avg: guard.ws_rtt_ms.avg(),
            first_token_ms_avg: guard.first_token_ms.avg(),
            total_response_ms_avg: guard.total_response_ms.avg(),
        }
    }

    pub fn recent_events(&self) -> Vec<DiagnosticEvent> {
        let guard = self.inner.read().expect("diagnostics lock");
        guard.events.iter().cloned().collect()
    }

    pub fn snapshot_report(&self) -> AnonymizedDiagnosticReport {
        let guard = self.inner.read().expect("diagnostics lock");
        AnonymizedDiagnosticReport {
            generated_at: OffsetDateTime::now_utc().unix_timestamp(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            components: guard.components.clone(),
            latency: LatencySummary {
                capture_ms_avg: guard.capture_ms.avg(),
                conversion_ms_avg: guard.conversion_ms.avg(),
                ws_rtt_ms_avg: guard.ws_rtt_ms.avg(),
                first_token_ms_avg: guard.first_token_ms.avg(),
                total_response_ms_avg: guard.total_response_ms.avg(),
            },
            recent_events: guard.events.iter().cloned().collect(),
        }
    }

    /// Export anonymized, secret-redacted diagnostic report as pretty JSON.
    pub fn export_anonymized_report(&self) -> echo_core::Result<String> {
        let report = self.snapshot_report();
        let json =
            serde_json::to_string_pretty(&report).map_err(|e| echo_core::EchoError::Internal {
                message: format!("Failed to serialize diagnostic report: {e}"),
            })?;
        // Defense-in-depth second pass redaction on final serialized JSON.
        Ok(redact_secrets(&json))
    }
}

/// Mandatory secret redaction for all diagnostic logs and exports.
/// Strips:
/// - Google API keys (`AIza[A-Za-z0-9_-]{20,}`)
/// - Anthropic (`sk-ant-...`), OpenRouter (`sk-or-...`), OpenAI/DeepSeek (`sk-...`), Groq (`gsk_...`)
/// - `x-goog-api-key` and `x-api-key` headers/values (case-insensitive)
/// - `Bearer <token>` authorization headers
/// - `?key=...` and `&key=...` URL query parameters
pub fn redact_secrets(input: &str) -> String {
    let mut s = redact_kv_secret(input, "x-goog-api-key");
    s = redact_kv_secret(&s, "x-api-key");
    s = redact_bearer(&s);
    s = redact_query_key(&s);
    s = redact_prefixed_keys(&s);
    s
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'_'
        || b == b'-'
        || b == b'.'
        || b == b'%'
        || b == b'+'
        || b == b'/'
        || b == b'='
}

fn is_key_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_prefix_boundary(bytes: &[u8], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let prev = bytes[i - 1];
    !(prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'-')
}

fn redact_prefixed_keys(input: &str) -> String {
    // Ordered longest-prefix-first so `sk-ant-` and `sk-or-` match before `sk-`.
    const PREFIXES: &[(&[u8], usize, bool)] = &[
        // (prefix, min_suffix_len, require_boundary)
        (b"AIza", 20, false),
        (b"sk-ant-", 8, true),
        (b"sk-or-", 8, true),
        (b"sk-", 12, true),
        (b"gsk_", 12, true),
    ];

    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let mut matched_end = None;
        for &(prefix, min_suffix, require_boundary) in PREFIXES {
            if i + prefix.len() + min_suffix <= bytes.len()
                && (!require_boundary || is_prefix_boundary(bytes, i))
                && &bytes[i..i + prefix.len()] == prefix
            {
                let mut j = i + prefix.len();
                while j < bytes.len() && is_key_char(bytes[j]) {
                    j += 1;
                }
                if j - (i + prefix.len()) >= min_suffix {
                    matched_end = Some(j);
                    break;
                }
            }
        }
        if let Some(end) = matched_end {
            out.push_str("[REDACTED_API_KEY]");
            i = end;
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_kv_secret(input: &str, key_name: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let key_lower = key_name.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;

    while let Some(pos) = lower[idx..].find(&key_lower) {
        let abs = idx + pos;
        let after_key = abs + key_lower.len();
        out.push_str(&input[idx..after_key]);

        let rest = &input[after_key..];
        let trimmed_ws = rest.trim_start_matches([' ', '\t', '"', '\'']);
        let ws_len = rest.len() - trimmed_ws.len();
        if let Some(sep_char) = trimmed_ws.chars().next()
            && (sep_char == ':' || sep_char == '=')
        {
            out.push_str(&rest[..ws_len + 1]);
            let after_sep = &trimmed_ws[1..];
            let val_ws_len =
                after_sep.len() - after_sep.trim_start_matches([' ', '\t', '"', '\'']).len();
            out.push_str(&after_sep[..val_ws_len]);
            let val_start = &after_sep[val_ws_len..];
            let val_len = val_start.bytes().take_while(|b| is_token_char(*b)).count();
            out.push_str("[REDACTED]");
            idx = after_key + ws_len + 1 + val_ws_len + val_len;
            continue;
        }
        idx = after_key;
    }

    out.push_str(&input[idx..]);
    out
}

fn redact_bearer(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let needle = "bearer ";
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;

    while let Some(pos) = lower[idx..].find(needle) {
        let abs = idx + pos;
        let after_bearer = abs + needle.len();
        out.push_str(&input[idx..after_bearer]);
        let val_start = &input[after_bearer..];
        let val_len = val_start.bytes().take_while(|b| is_token_char(*b)).count();
        if val_len > 0 {
            out.push_str("[REDACTED_TOKEN]");
            idx = after_bearer + val_len;
        } else {
            idx = after_bearer;
        }
    }

    out.push_str(&input[idx..]);
    out
}

fn redact_query_key(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;

    while idx < input.len() {
        let next_q = lower[idx..].find("?key=");
        let next_a = lower[idx..].find("&key=");
        let found = match (next_q, next_a) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let Some(pos) = found else {
            break;
        };

        let abs = idx + pos;
        let after_eq = abs + 5; // "?key=" or "&key="
        out.push_str(&input[idx..after_eq]);
        let val_start = &input[after_eq..];
        let val_len = val_start.bytes().take_while(|b| is_token_char(*b)).count();
        out.push_str("[REDACTED]");
        idx = after_eq + val_len;
    }

    out.push_str(&input[idx..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_all_secret_patterns_in_logs_and_exports() {
        let fake_aiza = "AIzaSyDummySecretKey1234567890abcdef";
        let raw_msg = format!(
            "Failed WS connect to wss://example.com/ws?key={fake_aiza}&foo=1 \
             with header x-goog-api-key: {fake_aiza} and Authorization: Bearer tok_secret_123.xyz"
        );

        let engine = DiagnosticsEngine::new(10);
        engine.set_component_health(
            ComponentId::GeminiWs,
            HealthStatus::Unhealthy,
            Some(&raw_msg),
        );
        engine.record_event(EventSeverity::Error, ComponentId::GeminiWs, &raw_msg);
        engine.record_ws_rtt_ms(42.0);
        engine.record_ws_rtt_ms(58.0);

        let events = engine.recent_events();
        assert_eq!(events.len(), 1);
        assert!(!events[0].message.contains(fake_aiza));
        assert!(!events[0].message.contains("tok_secret_123.xyz"));
        assert!(events[0].message.contains("[REDACTED"));

        let report_json = engine.export_anonymized_report().unwrap();
        assert!(!report_json.contains(fake_aiza));
        assert!(!report_json.contains("tok_secret_123.xyz"));
        assert!(report_json.contains("ws_rtt_ms_avg"));
        assert!(report_json.contains("50.0"));
    }

    #[test]
    fn ring_buffer_respects_capacity() {
        let engine = DiagnosticsEngine::new(10);
        for i in 0..25 {
            engine.record_event(
                EventSeverity::Info,
                ComponentId::Session,
                format!("evt {i}"),
            );
        }
        let events = engine.recent_events();
        assert_eq!(events.len(), 10);
        assert_eq!(events[0].message, "evt 15");
        assert_eq!(events[9].message, "evt 24");
    }

    #[test]
    fn redacts_url_encoded_and_base64_tokens_with_percent_plus_slash_equals() {
        let raw =
            "GET /ws?key=AIza%2BTest%2FKey%3D%3D&v=1 Authorization: Bearer YWJj+ZGVm/123==, next";
        let redacted = redact_secrets(raw);
        assert!(!redacted.contains("AIza%2BTest%2FKey%3D%3D"));
        assert!(!redacted.contains("YWJj+ZGVm/123=="));
        assert!(redacted.contains("&v=1"));
        assert!(redacted.contains(", next"));
    }

    #[test]
    fn redacts_multi_provider_keys_and_x_api_key_headers() {
        let anthropic = ["sk-ant-", "api03-abcdef1234567890_xyz"].concat();
        let openrouter = ["sk-or-", "v1-9876543210fedcba123456"].concat();
        let openai = ["sk-proj-", "1234567890abcdef123456"].concat();
        let deepseek = ["sk-", "0123456789abcdef", "0123456789abcdef"].concat();
        let groq = ["gsk_", "1234567890abcdef1234567890"].concat();
        let raw = format!(
            "err anthropic={anthropic} openrouter={openrouter} openai={openai} \
             deepseek={deepseek} groq={groq} X-API-Key: custom-secret-val-99 \
             x-api-key=another_secret_42 \"x-api-key\": \"json-secret-77\" \
             safe-word=task-1234567890123456"
        );
        let redacted = redact_secrets(&raw);
        assert!(!redacted.contains(&anthropic));
        assert!(!redacted.contains(&openrouter));
        assert!(!redacted.contains(&openai));
        assert!(!redacted.contains(&deepseek));
        assert!(!redacted.contains(&groq));
        assert!(!redacted.contains("custom-secret-val-99"));
        assert!(!redacted.contains("another_secret_42"));
        assert!(!redacted.contains("json-secret-77"));
        // Word-boundary check: identifier containing `sk-` must NOT be corrupted.
        assert!(redacted.contains("safe-word=task-1234567890123456"));
    }
}
