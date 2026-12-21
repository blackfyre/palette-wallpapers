//! Device-loss recovery policy (handover §4.3; G6).
//!
//! On device loss the output degrades at once: failed resources are released
//! and the poster or native fallback shows. At most one bounded recovery
//! attempt follows. A device change, an output change or an explicit Retry
//! grants one further attempt. A loss without such a trigger since the last
//! attempt leaves the output degraded, and nothing retries by itself.
//!
//! Interpretation recorded in the pull request: the first loss gets one
//! automatic attempt, because the spec scenario "lost, recovery attempted, lost
//! again" stops automatic recovery only after the second loss.

/// What grants a further recovery attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryTrigger {
    /// A GPU device appeared, disappeared or changed.
    DeviceChange,
    /// The output changed: mode, scale, transform or reconnect.
    OutputChange,
    /// The user asked to retry.
    Retry,
}

/// What to do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryDecision {
    /// Make one recovery attempt now.
    Attempt,
    /// Stay degraded; do not retry.
    StayDegraded,
    /// Nothing to recover.
    Healthy,
}

/// The recovery state of one output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryPolicy {
    allowance: bool,
    degraded: bool,
    /// An attempt was granted and has not run yet.
    pending: bool,
    attempts: u64,
}

impl Default for RecoveryPolicy {
    fn default() -> Self {
        RecoveryPolicy::new()
    }
}

impl RecoveryPolicy {
    /// A healthy output with one recovery attempt available.
    pub fn new() -> RecoveryPolicy {
        RecoveryPolicy {
            allowance: true,
            degraded: false,
            pending: false,
            attempts: 0,
        }
    }

    /// Whether the output is degraded.
    pub fn is_degraded(&self) -> bool {
        self.degraded
    }

    /// Recovery attempts granted so far.
    pub fn attempts(&self) -> u64 {
        self.attempts
    }

    /// The current decision, without granting anything: `Attempt` while a
    /// granted attempt has not run yet.
    pub fn decision(&self) -> RecoveryDecision {
        if self.pending {
            RecoveryDecision::Attempt
        } else if self.degraded {
            RecoveryDecision::StayDegraded
        } else {
            RecoveryDecision::Healthy
        }
    }

    fn take(&mut self) -> RecoveryDecision {
        if self.pending {
            return RecoveryDecision::Attempt;
        }
        if self.allowance {
            self.allowance = false;
            self.pending = true;
            self.attempts += 1;
            RecoveryDecision::Attempt
        } else {
            RecoveryDecision::StayDegraded
        }
    }

    /// The device was lost.
    pub fn lost(&mut self) -> RecoveryDecision {
        self.degraded = true;
        self.take()
    }

    /// A recovery attempt failed. The output stays degraded until a trigger.
    pub fn attempt_failed(&mut self) {
        self.degraded = true;
        self.pending = false;
    }

    /// A recovery attempt succeeded. The used attempt is not given back: a
    /// further loss stays degraded until a trigger. A new assignment that
    /// replaces a degraded scene also counts as recovered.
    pub fn recovered(&mut self) {
        self.degraded = false;
        self.pending = false;
    }

    /// A device change, output change or explicit Retry.
    pub fn trigger(&mut self, _trigger: RecoveryTrigger) -> RecoveryDecision {
        self.allowance = true;
        if self.degraded {
            self.take()
        } else {
            RecoveryDecision::Healthy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_loss_stays_degraded_until_a_trigger() {
        let mut policy = RecoveryPolicy::new();
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
        policy.recovered();
        assert!(!policy.is_degraded());
        // Lost again: no further automatic recovery.
        assert_eq!(policy.lost(), RecoveryDecision::StayDegraded);
        assert_eq!(policy.lost(), RecoveryDecision::StayDegraded);
        assert!(policy.is_degraded());
        assert_eq!(policy.attempts(), 1);
        // An explicit Retry grants exactly one attempt.
        assert_eq!(
            policy.trigger(RecoveryTrigger::Retry),
            RecoveryDecision::Attempt
        );
        policy.attempt_failed();
        assert_eq!(policy.lost(), RecoveryDecision::StayDegraded);
        assert_eq!(
            policy.trigger(RecoveryTrigger::OutputChange),
            RecoveryDecision::Attempt
        );
        assert_eq!(policy.attempts(), 3);
    }

    #[test]
    fn a_failed_first_attempt_does_not_retry() {
        let mut policy = RecoveryPolicy::new();
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
        policy.attempt_failed();
        assert!(policy.is_degraded());
        assert_eq!(policy.lost(), RecoveryDecision::StayDegraded);
        assert_eq!(
            policy.trigger(RecoveryTrigger::DeviceChange),
            RecoveryDecision::Attempt
        );
    }

    #[test]
    fn a_granted_attempt_stays_pending_until_it_runs() {
        let mut policy = RecoveryPolicy::new();
        assert_eq!(policy.decision(), RecoveryDecision::Healthy);
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
        // Later frames before the attempt runs still report it.
        assert_eq!(policy.decision(), RecoveryDecision::Attempt);
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
        assert_eq!(policy.attempts(), 1);
        policy.attempt_failed();
        assert_eq!(policy.decision(), RecoveryDecision::StayDegraded);
    }

    #[test]
    fn a_trigger_while_healthy_restores_the_allowance() {
        let mut policy = RecoveryPolicy::new();
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
        policy.recovered();
        assert_eq!(
            policy.trigger(RecoveryTrigger::DeviceChange),
            RecoveryDecision::Healthy
        );
        assert_eq!(policy.lost(), RecoveryDecision::Attempt);
    }
}
