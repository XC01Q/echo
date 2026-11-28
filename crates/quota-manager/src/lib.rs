use echo_core::{BillingTier, EchoError, QuotaDecision, Result, UsageLimits, UsageSnapshot};
use serde::{Deserialize, Serialize};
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
}
