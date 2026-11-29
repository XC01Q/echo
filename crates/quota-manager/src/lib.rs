use echo_core::{
    BillingTier, EchoError, PricingTier, ProviderConfig, ProviderKind, ProviderUsageSnapshot,
    QuotaDecision, Result, UsageLimits, UsageMetadata, UsageSnapshot,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use time::{Date, OffsetDateTime};
use tracing::{info, warn};

/// Strict Free-Tier model allowlist (verified 2026-11-25 against `docs/API_RESEARCH.md`).
pub const FREE_TIER_ALLOWLIST: &[&str] = &[
    "gemini-3.8-live",
    "gemini-3.8-live-extended-thinking",
    "gemini-3.8-flash",
    "gemini-3.5-flash-lite",
    "gemini-2.5-flash",
];

/// Models explicitly known to be Paid-only or deprecated/unsupported for FreeOnly mode.
pub const PAID_ONLY_MODELS: &[&str] = &["gemini-2.5-flash-native-audio-preview-12-2025"];

/// Approximate tokens per second of 16kHz mono PCM16 audio (~25 tokens/sec per `docs/API_RESEARCH.md`).
pub const AUDIO_TOKENS_PER_SECOND: u64 = 25;
/// Approximate tokens per JPEG image frame sent at <= 1280px (~258 tokens/frame).
pub const IMAGE_TOKENS_PER_FRAME: u64 = 258;

/// Verified USD pricing per 1,000,000 tokens (from `docs/API_RESEARCH.md`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ModelPricing {
    pub text_input_per_1m: f64,
    pub audio_input_per_1m: f64,
    pub image_input_per_1m: f64,
    pub text_output_per_1m: f64,
    pub audio_output_per_1m: f64,
}

impl ModelPricing {
    /// Lookup verified pricing for a model ID (normalizes optional `models/` prefix).
    pub fn for_model(model_id: &str) -> Self {
        let id = normalize_model_id(model_id);
        match id {
            "gemini-3.8-live" | "gemini-3.8-live-extended-thinking" => Self {
                text_input_per_1m: 0.75,
                audio_input_per_1m: 3.00,
                image_input_per_1m: 1.00,
                text_output_per_1m: 4.50,
                audio_output_per_1m: 12.00,
            },
            "gemini-3.8-flash" => Self {
                text_input_per_1m: 0.30,
                audio_input_per_1m: 1.00,
                image_input_per_1m: 0.50,
                text_output_per_1m: 2.50,
                audio_output_per_1m: 2.50,
            },
            "gemini-3.5-flash-lite" => Self {
                text_input_per_1m: 0.10,
                audio_input_per_1m: 0.30,
                image_input_per_1m: 0.15,
                text_output_per_1m: 0.40,
                audio_output_per_1m: 0.40,
            },
            "gemini-2.5-flash" => Self {
                text_input_per_1m: 0.30,
                audio_input_per_1m: 1.00,
                image_input_per_1m: 0.50,
                text_output_per_1m: 2.50,
                audio_output_per_1m: 2.50,
            },
            // Legacy paid-only native audio preview or unknown models: conservative Live pricing
            _ => Self {
                text_input_per_1m: 0.75,
                audio_input_per_1m: 3.00,
                image_input_per_1m: 1.00,
                text_output_per_1m: 4.50,
                audio_output_per_1m: 12.00,
            },
        }
    }
}

/// Normalize `"models/gemini-3.8-live"` -> `"gemini-3.8-live"`.
pub fn normalize_model_id(model_id: &str) -> &str {
    model_id.strip_prefix("models/").unwrap_or(model_id).trim()
}

/// Returns true if `model_id` is in the strict Free Tier allowlist.
pub fn is_free_tier_allowed(model_id: &str) -> bool {
    let id = normalize_model_id(model_id);
    FREE_TIER_ALLOWLIST.contains(&id)
}

/// Returns true if an OpenRouter model ID carries the verified `:free` tier suffix.
pub fn is_openrouter_free_model(model_id: &str) -> bool {
    let trimmed = model_id.trim();
    trimmed.len() > ":free".len() && trimmed.ends_with(":free")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderBlockKind {
    Configuration,
    Billing,
    Quota,
}

#[derive(Debug, Clone)]
struct ProviderUsageEntry {
    requests_count: u64,
    prompt_tokens: u64,
    response_tokens: u64,
    total_tokens: u64,
    estimated_cost_usd: f64,
    halted_429: bool,
    halt_reason: Option<String>,
}

impl Default for ProviderUsageEntry {
    fn default() -> Self {
        Self {
            requests_count: 0,
            prompt_tokens: 0,
            response_tokens: 0,
            total_tokens: 0,
            estimated_cost_usd: 0.0,
            halted_429: false,
            halt_reason: None,
        }
    }
}

#[derive(Debug, Clone)]
struct QuotaState {
    billing_tier: BillingTier,
    limits: UsageLimits,
    sessions_count: u64,
    audio_seconds_sent: u64,
    image_frames_sent: u64,
    requests_count: u64,
    daily_requests_count: u64,
    daily_reset_date: Date,
    prompt_tokens: u64,
    response_tokens: u64,
    total_tokens: u64,
    estimated_cost_usd: f64,
    halted_429: bool,
    halt_reason: Option<String>,
    active_session_started_at: Option<OffsetDateTime>,
    provider_usage: BTreeMap<String, ProviderUsageEntry>,
}

impl QuotaState {
    fn new(billing_tier: BillingTier, limits: UsageLimits) -> Self {
        Self {
            billing_tier,
            limits,
            sessions_count: 0,
            audio_seconds_sent: 0,
            image_frames_sent: 0,
            requests_count: 0,
            daily_requests_count: 0,
            daily_reset_date: OffsetDateTime::now_utc().date(),
            prompt_tokens: 0,
            response_tokens: 0,
            total_tokens: 0,
            estimated_cost_usd: 0.0,
            halted_429: false,
            halt_reason: None,
            active_session_started_at: None,
            provider_usage: BTreeMap::new(),
        }
    }

    fn maybe_roll_day(&mut self, now: OffsetDateTime) {
        let today = now.date();
        if today != self.daily_reset_date {
            self.daily_reset_date = today;
            self.daily_requests_count = 0;
            // Clear 429 halt only on a new UTC day or explicit user reset
        }
    }
}

/// Thread-safe local quota, billing-tier, and cost-estimation manager.
///
/// Local estimates are ALWAYS marked `is_local_estimate = true` and are never
/// presented as actual Google server quota or billing balance.
#[derive(Debug, Clone)]
pub struct QuotaManager {
    inner: Arc<RwLock<QuotaState>>,
}

impl Default for QuotaManager {
    fn default() -> Self {
        Self::new(BillingTier::FreeOnly, UsageLimits::default())
    }
}

impl QuotaManager {
    pub fn new(billing_tier: BillingTier, limits: UsageLimits) -> Self {
        Self {
            inner: Arc::new(RwLock::new(QuotaState::new(billing_tier, limits))),
        }
    }

    pub fn billing_tier(&self) -> BillingTier {
        self.inner.read().expect("quota lock").billing_tier
    }

    pub fn set_billing_tier(&self, tier: BillingTier) {
        let mut guard = self.inner.write().expect("quota lock");
        info!(?tier, "Updated billing tier");
        guard.billing_tier = tier;
    }

    pub fn set_limits(&self, limits: UsageLimits) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.limits = limits;
    }

    pub fn is_halted(&self) -> bool {
        self.inner.read().expect("quota lock").halted_429
    }

    /// Clear a 429 halt state ONLY when explicitly requested by the user (never auto-retried).
    pub fn clear_halt(&self) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.halted_429 = false;
        guard.halt_reason = None;
    }

    /// Restore persisted usage counters on startup.
    pub fn restore_from_snapshot(&self, snap: UsageSnapshot) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.maybe_roll_day(OffsetDateTime::now_utc());
        guard.sessions_count = snap.sessions_count;
        guard.audio_seconds_sent = snap.audio_seconds_sent;
        guard.image_frames_sent = snap.image_frames_sent;
        guard.requests_count = snap.requests_count;
        guard.daily_requests_count = snap.requests_count;
        guard.prompt_tokens = snap.prompt_tokens;
        guard.response_tokens = snap.response_tokens;
        guard.total_tokens = snap.total_tokens;
        guard.estimated_cost_usd = snap.estimated_cost_usd;
    }

    /// Reset all daily/session counters, estimated cost, and any 429 halt state.
    pub fn reset_counters(&self) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.sessions_count = 0;
        guard.audio_seconds_sent = 0;
        guard.image_frames_sent = 0;
        guard.requests_count = 0;
        guard.daily_requests_count = 0;
        guard.daily_reset_date = OffsetDateTime::now_utc().date();
        guard.prompt_tokens = 0;
        guard.response_tokens = 0;
        guard.total_tokens = 0;
        guard.estimated_cost_usd = 0.0;
        guard.halted_429 = false;
        guard.halt_reason = None;
        guard.active_session_started_at = None;
        guard.provider_usage.clear();
    }

    /// Check whether a model is permitted under the active billing tier.
    pub fn check_model(&self, model_id: &str) -> QuotaDecision {
        let guard = self.inner.read().expect("quota lock");
        Self::evaluate_model(&guard, model_id)
    }

    /// Enforce model permission, returning `EchoError::BillingBlocked` or `EchoError::QuotaExhausted`.
    pub fn require_model(&self, model_id: &str) -> Result<()> {
        let guard = self.inner.read().expect("quota lock");
        if guard.halted_429 {
            return Err(EchoError::QuotaExhausted {
                message: guard
                    .halt_reason
                    .clone()
                    .unwrap_or_else(|| "Halted after HTTP 429 RESOURCE_EXHAUSTED".to_string()),
            });
        }
        match Self::evaluate_model(&guard, model_id) {
            QuotaDecision::Allowed | QuotaDecision::AllowedWithWarning(_) => Ok(()),
            QuotaDecision::Blocked(reason) => Err(EchoError::BillingBlocked { message: reason }),
        }
    }

    /// Explicit context caching is forbidden in `FreeOnly` mode (`TotalCachedContentStorageTokensPerModelFreeTier = 0`).
    pub fn check_explicit_caching(&self) -> QuotaDecision {
        let guard = self.inner.read().expect("quota lock");
        match guard.billing_tier {
            BillingTier::FreeOnly => QuotaDecision::Blocked(
                "Explicit context caching is blocked in Free Only mode (Free Tier storage quota is 0).".to_string(),
            ),
            BillingTier::CreditsPaid => QuotaDecision::Allowed,
        }
    }

    pub fn require_explicit_caching(&self) -> Result<()> {
        match self.check_explicit_caching() {
            QuotaDecision::Allowed | QuotaDecision::AllowedWithWarning(_) => Ok(()),
            QuotaDecision::Blocked(msg) => Err(EchoError::BillingBlocked { message: msg }),
        }
    }

    /// Evaluate whether an API operation (session start, request, audio/image chunk) may proceed.
    pub fn check_operation(&self, model_id: &str) -> QuotaDecision {
        let mut guard = self.inner.write().expect("quota lock");
        guard.maybe_roll_day(OffsetDateTime::now_utc());

        if guard.halted_429 {
            return QuotaDecision::Blocked(guard.halt_reason.clone().unwrap_or_else(|| {
                "Quota halted due to HTTP 429 RESOURCE_EXHAUSTED (no auto-retry).".to_string()
            }));
        }

        if let QuotaDecision::Blocked(reason) = Self::evaluate_model(&guard, model_id) {
            return QuotaDecision::Blocked(reason);
        }

        if let Some(reason) = Self::check_limits_exceeded(&guard, OffsetDateTime::now_utc()) {
            if guard.limits.stop_on_limit {
                return QuotaDecision::Blocked(reason);
            } else {
                return QuotaDecision::AllowedWithWarning(reason);
            }
        }

        if let Some(warning) = Self::check_soft_warning(&guard) {
            return QuotaDecision::AllowedWithWarning(warning);
        }

        QuotaDecision::Allowed
    }

    /// Enforce operation permission, returning a typed `EchoError` if blocked.
    pub fn require_operation(&self, model_id: &str) -> Result<()> {
        let decision = self.check_operation(model_id);
        match decision {
            QuotaDecision::Allowed | QuotaDecision::AllowedWithWarning(_) => Ok(()),
            QuotaDecision::Blocked(reason) => {
                let guard = self.inner.read().expect("quota lock");
                if guard.billing_tier == BillingTier::FreeOnly && !is_free_tier_allowed(model_id) {
                    Err(EchoError::BillingBlocked { message: reason })
                } else {
                    Err(EchoError::QuotaExhausted { message: reason })
                }
            }
        }
    }

    /// Record the start of a new session.
    pub fn record_session_start(&self, model_id: &str) -> Result<()> {
        self.require_operation(model_id)?;
        let mut guard = self.inner.write().expect("quota lock");
        guard.sessions_count += 1;
        guard.active_session_started_at = Some(OffsetDateTime::now_utc());
        Ok(())
    }

    /// Record the start of a new multi-provider / hybrid session without applying
    /// Gemini-only `FREE_TIER_ALLOWLIST` checks to non-Gemini providers.
    pub fn record_provider_session_start(
        &self,
        provider: &ProviderConfig,
        model_id: &str,
    ) -> Result<()> {
        self.require_provider_request(provider, model_id)?;
        let mut guard = self.inner.write().expect("quota lock");
        guard.sessions_count += 1;
        guard.active_session_started_at = Some(OffsetDateTime::now_utc());
        Ok(())
    }

    /// Record the end of an active session.
    pub fn record_session_end(&self) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.active_session_started_at = None;
    }

    /// Record a request (REST call or Live turn).
    pub fn record_request(&self) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.maybe_roll_day(OffsetDateTime::now_utc());
        guard.requests_count += 1;
        guard.daily_requests_count += 1;
    }

    /// Record audio seconds streamed to Gemini and update local cost estimate in `CreditsPaid` mode.
    pub fn record_audio_seconds(&self, model_id: &str, seconds: u64) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.audio_seconds_sent += seconds;
        if guard.billing_tier == BillingTier::CreditsPaid {
            let pricing = ModelPricing::for_model(model_id);
            let tokens = (seconds * AUDIO_TOKENS_PER_SECOND) as f64;
            guard.estimated_cost_usd += (tokens / 1_000_000.0) * pricing.audio_input_per_1m;
        }
    }

    /// Record image frames streamed to Gemini and update local cost estimate in `CreditsPaid` mode.
    pub fn record_image_frames(&self, model_id: &str, frames: u64) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.image_frames_sent += frames;
        if guard.billing_tier == BillingTier::CreditsPaid {
            let pricing = ModelPricing::for_model(model_id);
            let tokens = (frames * IMAGE_TOKENS_PER_FRAME) as f64;
            guard.estimated_cost_usd += (tokens / 1_000_000.0) * pricing.image_input_per_1m;
        }
    }

    /// Record server `usageMetadata` token counts and update local cost estimate in `CreditsPaid` mode.
    pub fn record_tokens(
        &self,
        model_id: &str,
        prompt_tokens: u64,
        response_tokens: u64,
        total_tokens: Option<u64>,
    ) {
        let mut guard = self.inner.write().expect("quota lock");
        let computed_total = total_tokens.unwrap_or(prompt_tokens + response_tokens);
        guard.prompt_tokens += prompt_tokens;
        guard.response_tokens += response_tokens;
        guard.total_tokens += computed_total;

        if guard.billing_tier == BillingTier::CreditsPaid {
            let pricing = ModelPricing::for_model(model_id);
            let in_cost = (prompt_tokens as f64 / 1_000_000.0) * pricing.text_input_per_1m;
            let out_cost = (response_tokens as f64 / 1_000_000.0) * pricing.text_output_per_1m;
            guard.estimated_cost_usd += in_cost + out_cost;
        }
    }

    /// Record cumulative `usageMetadata` token updates using deltas `(new - prev).saturating_sub`
    /// so repeated cumulative frames never double-count tokens or USD cost.
    pub fn record_token_delta(
        &self,
        model_id: &str,
        prev_prompt: u64,
        prev_response: u64,
        new_prompt: u64,
        new_response: u64,
        new_total: Option<u64>,
    ) {
        let delta_prompt = new_prompt.saturating_sub(prev_prompt);
        let delta_response = new_response.saturating_sub(prev_response);
        let delta_total = new_total
            .map(|t| t.saturating_sub(prev_prompt.saturating_add(prev_response)))
            .or(Some(delta_prompt + delta_response));
        if delta_prompt > 0 || delta_response > 0 || delta_total.unwrap_or(0) > 0 {
            self.record_tokens(model_id, delta_prompt, delta_response, delta_total);
        }
    }

    /// Trip hard-stop on HTTP 429 / RESOURCE_EXHAUSTED without auto-retrying or key rotation.
    pub fn trip_429(&self, detail: impl Into<String>) -> EchoError {
        let msg = detail.into();
        let mut guard = self.inner.write().expect("quota lock");
        guard.halted_429 = true;
        guard.halt_reason = Some(format!(
            "Rate/quota limit reached (429): {msg}. Stopped without auto-retry or key rotation."
        ));
        warn!(reason = %msg, "QuotaManager tripped 429 hard-stop");
        EchoError::QuotaExhausted {
            message: guard.halt_reason.clone().unwrap_or(msg),
        }
    }

    /// Evaluate whether a request to a specific multi-provider configuration and model may proceed.
    pub fn check_provider_request(
        &self,
        provider: &ProviderConfig,
        model_id: &str,
    ) -> QuotaDecision {
        let mut guard = self.inner.write().expect("quota lock");
        let now = OffsetDateTime::now_utc();
        guard.maybe_roll_day(now);
        Self::evaluate_provider_request(&guard, provider, model_id, now).0
    }

    /// Enforce multi-provider billing, consent, 429-halt, and local limit policy.
    pub fn require_provider_request(
        &self,
        provider: &ProviderConfig,
        model_id: &str,
    ) -> Result<()> {
        let mut guard = self.inner.write().expect("quota lock");
        let now = OffsetDateTime::now_utc();
        guard.maybe_roll_day(now);
        let (decision, block_kind) =
            Self::evaluate_provider_request(&guard, provider, model_id, now);
        match decision {
            QuotaDecision::Allowed | QuotaDecision::AllowedWithWarning(_) => Ok(()),
            QuotaDecision::Blocked(reason) => match block_kind {
                Some(ProviderBlockKind::Configuration) => {
                    Err(EchoError::Configuration { message: reason })
                }
                Some(ProviderBlockKind::Billing) => {
                    Err(EchoError::BillingBlocked { message: reason })
                }
                Some(ProviderBlockKind::Quota) | None => {
                    Err(EchoError::QuotaExhausted { message: reason })
                }
            },
        }
    }

    /// Record usage counters and local cost estimate for a specific provider.
    pub fn record_provider_usage(&self, provider_id: &str, usage: &UsageMetadata) {
        let mut guard = self.inner.write().expect("quota lock");
        guard.maybe_roll_day(OffsetDateTime::now_utc());

        let computed_total = if usage.total_tokens > 0 {
            usage.total_tokens
        } else {
            usage.prompt_tokens.saturating_add(usage.response_tokens)
        };
        let added_cost = if guard.billing_tier == BillingTier::CreditsPaid {
            usage
                .estimated_cost_usd
                .filter(|c| c.is_finite() && *c > 0.0)
                .unwrap_or(0.0)
        } else {
            0.0
        };

        guard.requests_count += 1;
        guard.daily_requests_count += 1;
        guard.prompt_tokens += usage.prompt_tokens;
        guard.response_tokens += usage.response_tokens;
        guard.total_tokens += computed_total;
        guard.estimated_cost_usd += added_cost;

        let entry = guard
            .provider_usage
            .entry(provider_id.to_string())
            .or_default();
        entry.requests_count += 1;
        entry.prompt_tokens += usage.prompt_tokens;
        entry.response_tokens += usage.response_tokens;
        entry.total_tokens += computed_total;
        entry.estimated_cost_usd += added_cost;
    }

    /// Trip hard-stop on HTTP 429 for a specific provider without auto-retry or key rotation.
    pub fn trip_provider_429(&self, provider_id: &str, detail: impl Into<String>) -> EchoError {
        let msg = detail.into();
        let reason = format!(
            "Provider '{provider_id}' rate/quota limit reached (429): {msg}. Stopped without auto-retry or key rotation."
        );
        let mut guard = self.inner.write().expect("quota lock");
        let entry = guard
            .provider_usage
            .entry(provider_id.to_string())
            .or_default();
        entry.halted_429 = true;
        entry.halt_reason = Some(reason.clone());
        warn!(provider_id = %provider_id, reason = %msg, "QuotaManager tripped per-provider 429 hard-stop");
        EchoError::QuotaExhausted { message: reason }
    }

    /// Clear a per-provider 429 halt state ONLY when explicitly requested by the user.
    pub fn clear_provider_halt(&self, provider_id: &str) {
        let mut guard = self.inner.write().expect("quota lock");
        if let Some(entry) = guard.provider_usage.get_mut(provider_id) {
            entry.halted_429 = false;
            entry.halt_reason = None;
        }
    }

    /// Return real-time per-provider usage snapshots (`is_local_estimate` is ALWAYS `true`).
    pub fn provider_usage_snapshots(&self) -> Vec<ProviderUsageSnapshot> {
        let guard = self.inner.read().expect("quota lock");
        guard
            .provider_usage
            .iter()
            .map(|(provider_id, entry)| ProviderUsageSnapshot {
                provider_id: provider_id.clone(),
                requests_count: entry.requests_count,
                prompt_tokens: entry.prompt_tokens,
                response_tokens: entry.response_tokens,
                total_tokens: entry.total_tokens,
                estimated_cost_usd: entry.estimated_cost_usd,
                is_local_estimate: true,
                halted_429: entry.halted_429,
            })
            .collect()
    }

    /// Restore persisted per-provider usage snapshots on startup.
    pub fn restore_provider_usage(&self, snapshots: Vec<ProviderUsageSnapshot>) {
        let mut guard = self.inner.write().expect("quota lock");
        for snap in snapshots {
            let cost = if snap.estimated_cost_usd.is_finite() && snap.estimated_cost_usd >= 0.0 {
                snap.estimated_cost_usd
            } else {
                0.0
            };
            guard.provider_usage.insert(
                snap.provider_id,
                ProviderUsageEntry {
                    requests_count: snap.requests_count,
                    prompt_tokens: snap.prompt_tokens,
                    response_tokens: snap.response_tokens,
                    total_tokens: snap.total_tokens,
                    estimated_cost_usd: cost,
                    halted_429: snap.halted_429,
                    halt_reason: if snap.halted_429 {
                        Some(
                            "Provider halted after HTTP 429 RESOURCE_EXHAUSTED (persisted)."
                                .to_string(),
                        )
                    } else {
                        None
                    },
                },
            );
        }
    }

    /// Return a real-time local usage snapshot (`is_local_estimate` is ALWAYS `true`).
    pub fn snapshot(&self) -> UsageSnapshot {
        let mut guard = self.inner.write().expect("quota lock");
        let now = OffsetDateTime::now_utc();
        guard.maybe_roll_day(now);
        let limit_warning = guard
            .halt_reason
            .clone()
            .or_else(|| Self::check_limits_exceeded(&guard, now))
            .or_else(|| Self::check_soft_warning(&guard));

        UsageSnapshot {
            billing_tier: guard.billing_tier,
            sessions_count: guard.sessions_count,
            audio_seconds_sent: guard.audio_seconds_sent,
            image_frames_sent: guard.image_frames_sent,
            requests_count: guard.requests_count,
            prompt_tokens: guard.prompt_tokens,
            response_tokens: guard.response_tokens,
            total_tokens: guard.total_tokens,
            estimated_cost_usd: if guard.billing_tier == BillingTier::FreeOnly {
                0.0
            } else {
                guard.estimated_cost_usd
            },
            is_local_estimate: true,
            limit_warning,
        }
    }

    fn evaluate_model(state: &QuotaState, model_id: &str) -> QuotaDecision {
        let id = normalize_model_id(model_id);
        if id.is_empty() {
            return QuotaDecision::Blocked("Model ID cannot be empty.".to_string());
        }

        if state.billing_tier == BillingTier::FreeOnly {
            if PAID_ONLY_MODELS.contains(&id) {
                return QuotaDecision::Blocked(format!(
                    "Model '{id}' is Paid Tier only and is blocked in Free Only mode."
                ));
            }
            if !is_free_tier_allowed(id) {
                return QuotaDecision::Blocked(format!(
                    "Model '{id}' is not in the verified Free Tier allowlist and is blocked in Free Only mode."
                ));
            }
        }

        QuotaDecision::Allowed
    }

    fn is_eligible_for_local_free(provider: &ProviderConfig) -> bool {
        if provider.kind.is_local() {
            return true;
        }
        if provider.kind == ProviderKind::OpenAiCompatible {
            return provider
                .effective_base_url()
                .map(|raw| echo_core::is_loopback_provider_url(raw, provider.kind))
                .unwrap_or(false);
        }
        false
    }

    fn evaluate_provider_request(
        state: &QuotaState,
        provider: &ProviderConfig,
        model_id: &str,
        now: OffsetDateTime,
    ) -> (QuotaDecision, Option<ProviderBlockKind>) {
        if !provider.enabled {
            return (
                QuotaDecision::Blocked(format!("Provider '{}' is disabled.", provider.name)),
                Some(ProviderBlockKind::Configuration),
            );
        }

        if let Some(entry) = state.provider_usage.get(&provider.id)
            && entry.halted_429
        {
            return (
                QuotaDecision::Blocked(entry.halt_reason.clone().unwrap_or_else(|| {
                    format!(
                        "Provider '{}' halted due to HTTP 429 (no auto-retry).",
                        provider.id
                    )
                })),
                Some(ProviderBlockKind::Quota),
            );
        }

        if provider.kind == ProviderKind::Gemini && state.halted_429 {
            return (
                QuotaDecision::Blocked(state.halt_reason.clone().unwrap_or_else(|| {
                    "Quota halted due to HTTP 429 RESOURCE_EXHAUSTED (no auto-retry).".to_string()
                })),
                Some(ProviderBlockKind::Quota),
            );
        }

        let trimmed_model = model_id.trim();
        if trimmed_model.is_empty() {
            return (
                QuotaDecision::Blocked("Model ID cannot be empty.".to_string()),
                Some(ProviderBlockKind::Configuration),
            );
        }

        // LocalFree is permitted ONLY for local inference engines or loopback OpenAiCompatible URLs.
        if provider.pricing_tier == PricingTier::LocalFree {
            if Self::is_eligible_for_local_free(provider) {
                return (QuotaDecision::Allowed, None);
            }
            return (
                QuotaDecision::Blocked(format!(
                    "Provider '{}' cannot use LocalFree pricing because it is not a local engine or loopback endpoint.",
                    provider.name
                )),
                Some(ProviderBlockKind::Billing),
            );
        }

        match state.billing_tier {
            BillingTier::FreeOnly => match provider.pricing_tier {
                PricingTier::LocalFree => {
                    unreachable!("LocalFree handled before billing tier match")
                }
                PricingTier::VerifiedFreeTier => match provider.kind {
                    ProviderKind::Gemini => {
                        if let QuotaDecision::Blocked(reason) =
                            Self::evaluate_model(state, trimmed_model)
                        {
                            return (
                                QuotaDecision::Blocked(reason),
                                Some(ProviderBlockKind::Billing),
                            );
                        }
                    }
                    ProviderKind::OpenRouter => {
                        if !is_openrouter_free_model(trimmed_model) {
                            return (
                                QuotaDecision::Blocked(format!(
                                    "OpenRouter model '{trimmed_model}' is not a verified ':free' model and is blocked in Free Only mode."
                                )),
                                Some(ProviderBlockKind::Billing),
                            );
                        }
                    }
                    ProviderKind::Ollama
                    | ProviderKind::LmStudio
                    | ProviderKind::LlamaCppServer => {}
                    _ => {
                        return (
                            QuotaDecision::Blocked(format!(
                                "Provider '{}' ({:?}) is not a verified Free Tier cloud provider and is blocked in Free Only mode.",
                                provider.name, provider.kind
                            )),
                            Some(ProviderBlockKind::Billing),
                        );
                    }
                },
                PricingTier::PotentiallyPaid => {
                    return (
                        QuotaDecision::Blocked(format!(
                            "Provider '{}' is marked potentially paid and is blocked in Free Only mode.",
                            provider.name
                        )),
                        Some(ProviderBlockKind::Billing),
                    );
                }
                PricingTier::UnknownPricing => {
                    return (
                        QuotaDecision::Blocked(format!(
                            "Provider '{}' has unknown pricing and is blocked in Free Only mode.",
                            provider.name
                        )),
                        Some(ProviderBlockKind::Billing),
                    );
                }
            },
            BillingTier::CreditsPaid => {
                if matches!(
                    provider.pricing_tier,
                    PricingTier::PotentiallyPaid | PricingTier::UnknownPricing
                ) && !provider.paid_consent_acknowledged
                {
                    return (
                        QuotaDecision::Blocked(format!(
                            "Provider '{}' requires explicit paid consent acknowledgment before use.",
                            provider.name
                        )),
                        Some(ProviderBlockKind::Billing),
                    );
                }
            }
        }

        if let Some(reason) = Self::check_limits_exceeded(state, now) {
            if state.limits.stop_on_limit {
                return (
                    QuotaDecision::Blocked(reason),
                    Some(ProviderBlockKind::Quota),
                );
            } else {
                return (QuotaDecision::AllowedWithWarning(reason), None);
            }
        }

        if let Some(warning) = Self::check_soft_warning(state) {
            return (QuotaDecision::AllowedWithWarning(warning), None);
        }

        (QuotaDecision::Allowed, None)
    }

    fn check_limits_exceeded(state: &QuotaState, now: OffsetDateTime) -> Option<String> {
        if state.limits.max_daily_requests > 0
            && state.daily_requests_count >= state.limits.max_daily_requests as u64
        {
            return Some(format!(
                "Local daily request limit reached ({}/{}).",
                state.daily_requests_count, state.limits.max_daily_requests
            ));
        }

        if state.limits.max_session_minutes > 0
            && let Some(started) = state.active_session_started_at
        {
            let elapsed_mins = (now - started).whole_minutes().max(0) as u32;
            if elapsed_mins >= state.limits.max_session_minutes {
                return Some(format!(
                    "Local session duration limit reached ({} / {} min).",
                    elapsed_mins, state.limits.max_session_minutes
                ));
            }
        }

        if state.billing_tier == BillingTier::CreditsPaid
            && state.limits.max_estimated_usd > 0.0
            && state.estimated_cost_usd >= state.limits.max_estimated_usd
        {
            return Some(format!(
                "Local estimated spend cap reached (${:.4} / ${:.2}).",
                state.estimated_cost_usd, state.limits.max_estimated_usd
            ));
        }

        None
    }

    fn check_soft_warning(state: &QuotaState) -> Option<String> {
        if state.limits.max_daily_requests > 0 {
            let ratio = state.daily_requests_count as f64 / state.limits.max_daily_requests as f64;
            if ratio >= 0.8 {
                return Some(format!(
                    "Approaching local daily request limit ({}/{}).",
                    state.daily_requests_count, state.limits.max_daily_requests
                ));
            }
        }
        if state.billing_tier == BillingTier::CreditsPaid && state.limits.max_estimated_usd > 0.0 {
            let ratio = state.estimated_cost_usd / state.limits.max_estimated_usd;
            if ratio >= 0.8 {
                return Some(format!(
                    "Approaching local estimated spend cap (${:.4} / ${:.2}).",
                    state.estimated_cost_usd, state.limits.max_estimated_usd
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    #[test]
    fn free_only_allows_verified_models_and_blocks_paid_or_unknown() {
        let qm = QuotaManager::default();
        assert_eq!(qm.billing_tier(), BillingTier::FreeOnly);

        for allowed in FREE_TIER_ALLOWLIST {
            assert_eq!(qm.check_model(allowed), QuotaDecision::Allowed);
            assert!(qm.require_model(allowed).is_ok());
        }
        assert_eq!(
            qm.check_model("models/gemini-3.8-live"),
            QuotaDecision::Allowed
        );

        let paid_err = qm
            .require_model("gemini-2.5-flash-native-audio-preview-12-2025")
            .unwrap_err();
        assert!(matches!(paid_err, EchoError::BillingBlocked { .. }));

        let unknown_err = qm.require_model("gemini-99-ultra-unconfirmed").unwrap_err();
        assert!(matches!(unknown_err, EchoError::BillingBlocked { .. }));

        let cache_err = qm.require_explicit_caching().unwrap_err();
        assert!(matches!(cache_err, EchoError::BillingBlocked { .. }));
    }

    #[test]
    fn credits_paid_computes_cost_math_and_marks_local_estimate() {
        let limits = UsageLimits {
            max_session_minutes: 60,
            max_daily_requests: 500,
            max_estimated_usd: 5.0,
            stop_on_limit: true,
        };
        let qm = QuotaManager::new(BillingTier::CreditsPaid, limits);

        // Allowed in CreditsPaid
        assert!(qm.require_explicit_caching().is_ok());
        assert!(
            qm.require_model("gemini-2.5-flash-native-audio-preview-12-2025")
                .is_ok()
        );

        // 1,000,000 text input tokens ($0.75) + 1,000,000 text output tokens ($4.50) = $5.25
        // Let's test 100,000 in ($0.075) + 100,000 out ($0.45) = $0.525
        qm.record_tokens("gemini-3.8-live", 100_000, 100_000, None);
        // 40 seconds audio = 1,000 audio tokens * $3.00 / 1M = $0.003
        qm.record_audio_seconds("gemini-3.8-live", 40);
        // 10 frames = 2,580 image tokens * $1.00 / 1M = $0.00258
        qm.record_image_frames("gemini-3.8-live", 10);

        let snap = qm.snapshot();
        assert!(snap.is_local_estimate);
        assert_eq!(snap.prompt_tokens, 100_000);
        assert_eq!(snap.response_tokens, 100_000);
        assert_eq!(snap.total_tokens, 200_000);
        assert_eq!(snap.audio_seconds_sent, 40);
        assert_eq!(snap.image_frames_sent, 10);

        let expected = 0.075 + 0.45 + 0.003 + 0.00258;
        assert!((snap.estimated_cost_usd - expected).abs() < 1e-6);
    }

    #[test]
    fn enforces_daily_requests_usd_and_session_duration_limits() {
        let limits = UsageLimits {
            max_session_minutes: 10,
            max_daily_requests: 2,
            max_estimated_usd: 0.50,
            stop_on_limit: true,
        };
        let qm = QuotaManager::new(BillingTier::CreditsPaid, limits);

        qm.record_request();
        assert!(matches!(
            qm.check_operation("gemini-3.8-live"),
            QuotaDecision::Allowed
        ));
        qm.record_request();
        assert!(matches!(
            qm.check_operation("gemini-3.8-live"),
            QuotaDecision::Blocked(_)
        ));

        // Test USD limit
        let qm_usd = QuotaManager::new(
            BillingTier::CreditsPaid,
            UsageLimits {
                max_session_minutes: 60,
                max_daily_requests: 500,
                max_estimated_usd: 0.10,
                stop_on_limit: true,
            },
        );
        qm_usd.record_tokens("gemini-3.8-live", 200_000, 0, None); // $0.15 > $0.10
        assert!(matches!(
            qm_usd.require_operation("gemini-3.8-live"),
            Err(EchoError::QuotaExhausted { .. })
        ));

        // Test session duration limit
        let qm_time = QuotaManager::new(
            BillingTier::FreeOnly,
            UsageLimits {
                max_session_minutes: 5,
                max_daily_requests: 500,
                max_estimated_usd: 1.0,
                stop_on_limit: true,
            },
        );
        {
            let mut guard = qm_time.inner.write().unwrap();
            guard.active_session_started_at =
                Some(OffsetDateTime::now_utc() - Duration::minutes(6));
        }
        assert!(matches!(
            qm_time.check_operation("gemini-3.8-live"),
            QuotaDecision::Blocked(_)
        ));
    }

    #[test]
    fn trip_429_halts_without_retry() {
        let qm = QuotaManager::default();
        assert!(!qm.is_halted());

        let err = qm.trip_429("RESOURCE_EXHAUSTED");
        assert!(matches!(err, EchoError::QuotaExhausted { .. }));
        assert!(qm.is_halted());

        let blocked = qm.require_operation("gemini-3.8-live").unwrap_err();
        assert!(matches!(blocked, EchoError::QuotaExhausted { .. }));
        assert!(qm.snapshot().limit_warning.is_some());
    }

    #[test]
    fn restore_from_snapshot_reset_counters_and_token_delta() {
        let qm = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());

        // Simulate cumulative usageMetadata frames: (100, 50) then (250, 120)
        qm.record_token_delta("gemini-3.8-live", 0, 0, 100, 50, Some(150));
        qm.record_token_delta("gemini-3.8-live", 100, 50, 250, 120, Some(370));
        // Duplicate/stale frame should not add anything
        qm.record_token_delta("gemini-3.8-live", 250, 120, 200, 100, Some(300));

        let snap = qm.snapshot();
        assert_eq!(snap.prompt_tokens, 250);
        assert_eq!(snap.response_tokens, 120);
        assert_eq!(snap.total_tokens, 370);

        // Restore into a fresh QuotaManager
        let qm2 = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());
        qm2.restore_from_snapshot(snap.clone());
        let restored = qm2.snapshot();
        assert_eq!(restored.prompt_tokens, 250);
        assert_eq!(restored.response_tokens, 120);
        assert_eq!(restored.total_tokens, 370);
        assert!((restored.estimated_cost_usd - snap.estimated_cost_usd).abs() < 1e-9);

        // Trip 429 then reset_counters
        qm2.trip_429("RESOURCE_EXHAUSTED");
        assert!(qm2.is_halted());
        qm2.reset_counters();
        assert!(!qm2.is_halted());
        let after_reset = qm2.snapshot();
        assert_eq!(after_reset.prompt_tokens, 0);
        assert_eq!(after_reset.response_tokens, 0);
        assert_eq!(after_reset.total_tokens, 0);
        assert_eq!(after_reset.requests_count, 0);
        assert_eq!(after_reset.estimated_cost_usd, 0.0);
    }

    fn make_provider(
        id: &str,
        kind: ProviderKind,
        enabled: bool,
        pricing_tier: PricingTier,
        paid_consent_acknowledged: bool,
    ) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            name: format!("Test {id}"),
            kind,
            enabled,
            base_url: ProviderConfig::default_base_url(kind).map(str::to_string),
            default_model: "default-model".to_string(),
            live_model: None,
            pricing_tier,
            paid_consent_acknowledged,
            timeout_secs: 60,
            temperature: None,
            max_output_tokens: None,
            secret_key_id: format!("{id}_key"),
        }
    }

    #[test]
    fn provider_request_enforces_disabled_local_free_only_and_paid_consent() {
        let qm_free = QuotaManager::default();
        assert_eq!(qm_free.billing_tier(), BillingTier::FreeOnly);

        // Disabled provider -> Blocked (Configuration error)
        let disabled = make_provider(
            "ollama-off",
            ProviderKind::Ollama,
            false,
            PricingTier::LocalFree,
            false,
        );
        assert!(matches!(
            qm_free.check_provider_request(&disabled, "llama3"),
            QuotaDecision::Blocked(_)
        ));
        assert!(matches!(
            qm_free.require_provider_request(&disabled, "llama3"),
            Err(EchoError::Configuration { .. })
        ));

        // LocalFree -> Allowed in FreeOnly without consent
        let local = make_provider(
            "ollama-local",
            ProviderKind::Ollama,
            true,
            PricingTier::LocalFree,
            false,
        );
        assert_eq!(
            qm_free.check_provider_request(&local, "llama3.2:latest"),
            QuotaDecision::Allowed
        );
        assert!(
            qm_free
                .require_provider_request(&local, "llama3.2:latest")
                .is_ok()
        );

        // FreeOnly + Gemini allowlist -> Allowed; paid Gemini model -> BillingBlocked
        let gemini = ProviderConfig::default_gemini("gemini-3.8-live", "gemini-3.8-flash");
        assert_eq!(
            qm_free.check_provider_request(&gemini, "gemini-3.8-flash"),
            QuotaDecision::Allowed
        );
        assert!(matches!(
            qm_free
                .require_provider_request(&gemini, "gemini-2.5-flash-native-audio-preview-12-2025"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // FreeOnly + OpenRouter VerifiedFreeTier -> allows `:free`, blocks non-`:free`
        let openrouter_free = make_provider(
            "openrouter-free",
            ProviderKind::OpenRouter,
            true,
            PricingTier::VerifiedFreeTier,
            false,
        );
        assert_eq!(
            qm_free
                .check_provider_request(&openrouter_free, "meta-llama/llama-3.3-70b-instruct:free"),
            QuotaDecision::Allowed
        );
        assert!(matches!(
            qm_free.require_provider_request(&openrouter_free, "openai/gpt-4o"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // FreeOnly blocks PotentiallyPaid and UnknownPricing even if consent is true
        let openai_paid = make_provider(
            "openai",
            ProviderKind::OpenAi,
            true,
            PricingTier::PotentiallyPaid,
            true,
        );
        assert!(matches!(
            qm_free.require_provider_request(&openai_paid, "gpt-4o-mini"),
            Err(EchoError::BillingBlocked { .. })
        ));

        let custom_unknown = make_provider(
            "custom",
            ProviderKind::OpenAiCompatible,
            true,
            PricingTier::UnknownPricing,
            true,
        );
        assert!(matches!(
            qm_free.require_provider_request(&custom_unknown, "my-model"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // CreditsPaid requires paid_consent_acknowledged == true for PotentiallyPaid / UnknownPricing
        let qm_paid = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());
        let openai_unconsented = make_provider(
            "openai",
            ProviderKind::OpenAi,
            true,
            PricingTier::PotentiallyPaid,
            false,
        );
        assert!(matches!(
            qm_paid.require_provider_request(&openai_unconsented, "gpt-4o-mini"),
            Err(EchoError::BillingBlocked { .. })
        ));

        let custom_unconsented = make_provider(
            "custom",
            ProviderKind::OpenAiCompatible,
            true,
            PricingTier::UnknownPricing,
            false,
        );
        assert!(matches!(
            qm_paid.require_provider_request(&custom_unconsented, "custom-llm"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // Consented PotentiallyPaid and UnknownPricing succeed in CreditsPaid
        assert!(
            qm_paid
                .require_provider_request(&openai_paid, "gpt-4o-mini")
                .is_ok()
        );
        assert!(
            qm_paid
                .require_provider_request(&custom_unknown, "my-model")
                .is_ok()
        );
        // VerifiedFreeTier & LocalFree also succeed in CreditsPaid without paid consent
        assert!(
            qm_paid
                .require_provider_request(&gemini, "gemini-3.8-flash")
                .is_ok()
        );
        assert!(qm_paid.require_provider_request(&local, "llama3").is_ok());
    }

    #[test]
    fn per_provider_usage_halt_isolation_and_restore() {
        let qm = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());
        let openai = make_provider(
            "openai-1",
            ProviderKind::OpenAi,
            true,
            PricingTier::PotentiallyPaid,
            true,
        );
        let anthropic = make_provider(
            "anthropic-1",
            ProviderKind::Anthropic,
            true,
            PricingTier::PotentiallyPaid,
            true,
        );

        qm.record_provider_usage(
            "openai-1",
            &UsageMetadata {
                prompt_tokens: 1000,
                response_tokens: 500,
                total_tokens: 1500,
                estimated_cost_usd: Some(0.012),
                is_local_estimate: true,
            },
        );
        let err = qm.trip_provider_429("openai-1", "rate limit exceeded");
        assert!(matches!(err, EchoError::QuotaExhausted { .. }));

        // openai-1 is halted, but anthropic-1 remains allowed
        assert!(matches!(
            qm.require_provider_request(&openai, "gpt-4o-mini"),
            Err(EchoError::QuotaExhausted { .. })
        ));
        assert!(
            qm.require_provider_request(&anthropic, "claude-3-5-sonnet")
                .is_ok()
        );

        let snaps = qm.provider_usage_snapshots();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].provider_id, "openai-1");
        assert_eq!(snaps[0].requests_count, 1);
        assert_eq!(snaps[0].prompt_tokens, 1000);
        assert_eq!(snaps[0].response_tokens, 500);
        assert_eq!(snaps[0].total_tokens, 1500);
        assert!((snaps[0].estimated_cost_usd - 0.012).abs() < 1e-9);
        assert!(snaps[0].is_local_estimate);
        assert!(snaps[0].halted_429);

        // Restore into a fresh QuotaManager
        let qm2 = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());
        qm2.restore_provider_usage(snaps);
        assert!(matches!(
            qm2.require_provider_request(&openai, "gpt-4o-mini"),
            Err(EchoError::QuotaExhausted { .. })
        ));

        // Clear provider halt restores access
        qm2.clear_provider_halt("openai-1");
        assert!(qm2.require_provider_request(&openai, "gpt-4o-mini").is_ok());
        let restored = qm2.provider_usage_snapshots();
        assert!(!restored[0].halted_429);
        assert!(restored[0].is_local_estimate);
    }

    #[test]
    fn local_free_blocks_cloud_and_remote_compat_but_allows_local_and_loopback() {
        let qm_free = QuotaManager::default();
        let qm_paid = QuotaManager::new(BillingTier::CreditsPaid, UsageLimits::default());

        // Cloud provider spoofing LocalFree must be blocked even in FreeOnly or CreditsPaid
        let spoofed_openai = make_provider(
            "openai-spoof",
            ProviderKind::OpenAi,
            true,
            PricingTier::LocalFree,
            true,
        );
        assert!(matches!(
            qm_free.require_provider_request(&spoofed_openai, "gpt-4o"),
            Err(EchoError::BillingBlocked { .. })
        ));
        assert!(matches!(
            qm_paid.require_provider_request(&spoofed_openai, "gpt-4o"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // Remote OpenAiCompatible with LocalFree must be blocked
        let mut remote_compat = make_provider(
            "remote-compat",
            ProviderKind::OpenAiCompatible,
            true,
            PricingTier::LocalFree,
            false,
        );
        remote_compat.base_url = Some("https://api.example.com/v1".to_string());
        assert!(matches!(
            qm_free.require_provider_request(&remote_compat, "custom-llm"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // OpenAiCompatible with no base_url and LocalFree must be blocked
        let missing_url_compat = make_provider(
            "missing-compat",
            ProviderKind::OpenAiCompatible,
            true,
            PricingTier::LocalFree,
            false,
        );
        assert!(matches!(
            qm_free.require_provider_request(&missing_url_compat, "custom-llm"),
            Err(EchoError::BillingBlocked { .. })
        ));

        // Local engines (Ollama, LmStudio, LlamaCppServer) with LocalFree are allowed
        for (id, kind) in [
            ("ollama", ProviderKind::Ollama),
            ("lmstudio", ProviderKind::LmStudio),
            ("llamacpp", ProviderKind::LlamaCppServer),
        ] {
            let local = make_provider(id, kind, true, PricingTier::LocalFree, false);
            assert_eq!(
                qm_free.check_provider_request(&local, "local-model"),
                QuotaDecision::Allowed
            );
            assert!(
                qm_free
                    .require_provider_request(&local, "local-model")
                    .is_ok()
            );
        }

        // Loopback OpenAiCompatible with LocalFree is allowed
        for loopback_url in [
            "http://127.0.0.1:8080/v1",
            "http://localhost:11434/v1",
            "http://[::1]:8080/v1",
        ] {
            let mut loopback_compat = make_provider(
                "loopback-compat",
                ProviderKind::OpenAiCompatible,
                true,
                PricingTier::LocalFree,
                false,
            );
            loopback_compat.base_url = Some(loopback_url.to_string());
            assert_eq!(
                qm_free.check_provider_request(&loopback_compat, "local-model"),
                QuotaDecision::Allowed,
                "Expected loopback URL {loopback_url} to be allowed for LocalFree"
            );
        }
    }

    #[test]
    fn provider_session_start_tracks_counts_and_skips_gemini_allowlist_for_other_providers() {
        let qm_free = QuotaManager::default();
        let openrouter = make_provider(
            "or-free",
            ProviderKind::OpenRouter,
            true,
            PricingTier::VerifiedFreeTier,
            false,
        );
        qm_free
            .record_provider_session_start(&openrouter, "meta-llama/llama-3.3-70b-instruct:free")
            .expect("non-Gemini verified free provider must not require Gemini allowlist");
        assert_eq!(qm_free.snapshot().sessions_count, 1);
        assert!(
            qm_free
                .inner
                .read()
                .expect("quota lock")
                .active_session_started_at
                .is_some()
        );
        qm_free.record_session_end();
        assert!(
            qm_free
                .inner
                .read()
                .expect("quota lock")
                .active_session_started_at
                .is_none()
        );
        assert_eq!(qm_free.snapshot().sessions_count, 1);

        // Gemini in FreeOnly still enforces FREE_TIER_ALLOWLIST.
        let gemini = make_provider(
            "default-gemini",
            ProviderKind::Gemini,
            true,
            PricingTier::VerifiedFreeTier,
            false,
        );
        assert!(matches!(
            qm_free.record_provider_session_start(&gemini, "gemini-2.5-pro"),
            Err(EchoError::BillingBlocked { .. })
        ));
    }
}
