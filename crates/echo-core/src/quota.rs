use serde::{Deserialize, Serialize};

/// Billing protection mode. Defaults strictly to `FreeOnly`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BillingTier {
    /// Default zero-cost mode: blocks paid-only models & features, stops on 429, never auto-escalates.
    #[default]
    FreeOnly,
    /// Explicitly consented paid/credit mode with local user spend caps and estimates.
    CreditsPaid,
}

/// User-configured local usage thresholds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLimits {
    pub max_session_minutes: u32,
    pub max_daily_requests: u32,
    pub max_estimated_usd: f64,
    pub stop_on_limit: bool,
}

impl Default for UsageLimits {
    fn default() -> Self {
        Self {
            max_session_minutes: 60,
            max_daily_requests: 500,
            max_estimated_usd: 1.0,
            stop_on_limit: true,
        }
    }
}

/// Real-time usage and local estimate snapshot.
/// Note: Local estimates are NEVER represented as actual Google server quota balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSnapshot {
    pub billing_tier: BillingTier,
    pub sessions_count: u64,
    pub audio_seconds_sent: u64,
    pub image_frames_sent: u64,
    pub requests_count: u64,
    pub prompt_tokens: u64,
    pub response_tokens: u64,
    pub total_tokens: u64,
    pub estimated_cost_usd: f64,
    pub is_local_estimate: bool,
    pub limit_warning: Option<String>,
}

impl Default for UsageSnapshot {
    fn default() -> Self {
        Self {
            billing_tier: BillingTier::FreeOnly,
            sessions_count: 0,
            audio_seconds_sent: 0,
            image_frames_sent: 0,
            requests_count: 0,
            prompt_tokens: 0,
            response_tokens: 0,
            total_tokens: 0,
            estimated_cost_usd: 0.0,
            is_local_estimate: true,
            limit_warning: None,
        }
    }
}

/// Per-provider real-time usage and local estimate snapshot.
/// Note: Local estimates are ALWAYS marked `is_local_estimate = true` and are NEVER
/// represented as authoritative provider billing or quota balances.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderUsageSnapshot {
    pub provider_id: String,
    pub requests_count: u64,
    pub prompt_tokens: u64,
    pub response_tokens: u64,
    pub total_tokens: u64,
    pub estimated_cost_usd: f64,
    pub is_local_estimate: bool,
    pub halted_429: bool,
}

impl ProviderUsageSnapshot {
    pub fn new(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            requests_count: 0,
            prompt_tokens: 0,
            response_tokens: 0,
            total_tokens: 0,
            estimated_cost_usd: 0.0,
            is_local_estimate: true,
            halted_429: false,
        }
    }
}

/// Quota evaluation outcome prior to executing an API operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuotaDecision {
    Allowed,
    AllowedWithWarning(String),
    Blocked(String),
}
