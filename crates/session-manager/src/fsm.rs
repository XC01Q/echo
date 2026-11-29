use echo_core::{EchoError, LiveEvent, SessionState};
use rand::Rng;
use std::time::Duration;
use tokio::sync::mpsc;

/// Finite State Machine managing the 11-state Live Session lifecycle.
#[derive(Debug, Clone)]
pub struct SessionFsm {
    state: SessionState,
}

impl Default for SessionFsm {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionFsm {
    pub fn new() -> Self {
        Self {
            state: SessionState::Idle,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    /// Check whether a transition from `self.state` to `next` is valid.
    pub fn can_transition(&self, next: SessionState) -> bool {
        if self.state == next {
            return true;
        }
        use SessionState::*;
        match (self.state, next) {
            // Terminal states can only stay or reset if explicitly restarted from Idle
            (Stopped, _) => false,
            // Any non-Stopped state can transition to Stopped, Error, or QuotaExceeded
            (_, Stopped) | (_, Error) | (_, QuotaExceeded) => true,
            (Idle, Connecting) => true,
            (Connecting, Ready | Listening | Reconnecting) => true,
            (Ready, Listening | Processing | Paused | Reconnecting) => true,
            (Listening, Processing | Responding | Paused | Reconnecting) => true,
            (Processing, Responding | Listening | Paused | Reconnecting) => true,
            (Responding, Listening | Processing | Paused | Reconnecting) => true,
            (Paused, Listening | Ready | Processing | Responding | Reconnecting) => true,
            (Reconnecting, Connecting | Ready | Listening) => true,
            _ => false,
        }
    }

    /// Transition to `next` and emit `LiveEvent::StateChanged` if the state changed.
    pub async fn transition(
        &mut self,
        next: SessionState,
        detail: Option<String>,
        event_tx: &mpsc::Sender<LiveEvent>,
    ) -> bool {
        if !self.can_transition(next) {
            return false;
        }
        if self.state == next && detail.is_none() {
            return true;
        }
        self.state = next;
        let _ = event_tx
            .send(LiveEvent::StateChanged {
                state: next,
                detail,
            })
            .await;
        true
    }
}

/// Returns true ONLY for transient errors that may be retried with backoff.
/// Never retries `QuotaExhausted`, `RateLimited`, `Authentication`, or `BillingBlocked`.
pub fn is_retryable_error(err: &EchoError) -> bool {
    match err {
        EchoError::QuotaExhausted { .. }
        | EchoError::RateLimited { .. }
        | EchoError::Authentication { .. }
        | EchoError::BillingBlocked { .. }
        | EchoError::Configuration { .. }
        | EchoError::Protocol { .. } => false,
        EchoError::Network { recoverable, .. } | EchoError::WebSocket { recoverable, .. } => {
            *recoverable
        }
        _ => false,
    }
}

/// Compute exponential backoff with full/equal jitter, capped at `max_backoff_ms`.
pub fn compute_backoff_with_jitter(
    attempt: u32,
    initial_backoff_ms: u64,
    max_backoff_ms: u64,
) -> Duration {
    let shift = attempt.saturating_sub(1).min(20);
    let exp_ms = initial_backoff_ms.saturating_mul(1u64 << shift);
    let capped_ms = exp_ms.min(max_backoff_ms).max(1);
    // Equal jitter: [capped/2, capped]
    let half = (capped_ms / 2).max(1);
    let jitter = rand::rng().random_range(half..=capped_ms);
    Duration::from_millis(jitter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fsm_transitions_through_all_11_states() {
        let (tx, mut rx) = mpsc::channel(32);
        let mut fsm = SessionFsm::new();
        assert_eq!(fsm.state(), SessionState::Idle);

        assert!(fsm.transition(SessionState::Connecting, None, &tx).await);
        assert!(fsm.transition(SessionState::Ready, None, &tx).await);
        assert!(fsm.transition(SessionState::Listening, None, &tx).await);
        assert!(fsm.transition(SessionState::Processing, None, &tx).await);
        assert!(fsm.transition(SessionState::Responding, None, &tx).await);
        assert!(fsm.transition(SessionState::Paused, None, &tx).await);
        assert!(fsm.transition(SessionState::Processing, None, &tx).await);
        assert!(fsm.transition(SessionState::Paused, None, &tx).await);
        assert!(fsm.transition(SessionState::Responding, None, &tx).await);
        assert!(fsm.transition(SessionState::Paused, None, &tx).await);
        assert!(fsm.transition(SessionState::Listening, None, &tx).await);
        assert!(fsm.transition(SessionState::Reconnecting, None, &tx).await);
        assert!(fsm.transition(SessionState::Connecting, None, &tx).await);
        assert!(fsm.transition(SessionState::QuotaExceeded, None, &tx).await);
        assert!(fsm.transition(SessionState::Error, None, &tx).await);
        assert!(fsm.transition(SessionState::Stopped, None, &tx).await);

        // Cannot transition out of Stopped
        assert!(!fsm.transition(SessionState::Connecting, None, &tx).await);
        assert_eq!(fsm.state(), SessionState::Stopped);

        let mut count = 0;
        while rx.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 16);
    }

    #[test]
    fn backoff_is_capped_at_max() {
        for attempt in 1..=20 {
            let d = compute_backoff_with_jitter(attempt, 200, 5_000);
            assert!(d.as_millis() <= 5_000);
            assert!(d.as_millis() >= 1);
        }
    }

    #[test]
    fn never_retries_quota_rate_limit_or_auth() {
        assert!(!is_retryable_error(&EchoError::QuotaExhausted {
            message: "429".into()
        }));
        assert!(!is_retryable_error(&EchoError::RateLimited {
            message: "429".into(),
            retry_after_ms: None
        }));
        assert!(!is_retryable_error(&EchoError::Authentication {
            message: "401".into()
        }));
        assert!(!is_retryable_error(&EchoError::BillingBlocked {
            message: "paid".into()
        }));
        assert!(is_retryable_error(&EchoError::WebSocket {
            message: "drop".into(),
            recoverable: true
        }));
    }
}
