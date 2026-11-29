//! When a group that exited is started again, and when to stop trying.

use std::time::Duration;

/// How restarts are paced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Wait before the first restart after a quick failure.
    pub initial_backoff: Duration,
    /// The wait never grows past this.
    pub max_backoff: Duration,
    /// A run at least this long is not a quick failure: it clears the count.
    pub stable_after: Duration,
    /// This many quick failures in a row and the group is given up.
    pub max_quick_failures: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            initial_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(10),
            stable_after: Duration::from_secs(10),
            max_quick_failures: 5,
        }
    }
}

/// What to do after the group exited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Restart { after: Duration },
    GiveUp { failures: u32 },
}

/// The restart state of one group.
#[derive(Debug, Clone)]
pub struct Backoff {
    policy: Policy,
    quick_failures: u32,
}

impl Backoff {
    pub fn new(policy: Policy) -> Self {
        Backoff {
            policy,
            quick_failures: 0,
        }
    }

    /// Records that the group exited after running for `ran_for`.
    ///
    /// A group that ran long enough is restarted after the initial wait and
    /// its failure count starts again. Otherwise the wait doubles with each
    /// quick failure in a row, up to the maximum, and the group is given up
    /// once there are `max_quick_failures` of them.
    pub fn on_exit(&mut self, ran_for: Duration) -> Decision {
        let p = &self.policy;
        if ran_for >= p.stable_after {
            self.quick_failures = 0;
            return Decision::Restart {
                after: p.initial_backoff,
            };
        }
        self.quick_failures += 1;
        if self.quick_failures >= p.max_quick_failures {
            return Decision::GiveUp {
                failures: self.quick_failures,
            };
        }
        let doublings = (self.quick_failures - 1).min(30);
        let wait = p.initial_backoff.saturating_mul(1u32 << doublings);
        Decision::Restart {
            after: wait.min(p.max_backoff),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUICK: Duration = Duration::from_millis(100);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn waits_double_after_each_quick_failure() {
        let mut b = Backoff::new(Policy::default());
        assert_eq!(b.on_exit(QUICK), Decision::Restart { after: ms(500) });
        assert_eq!(b.on_exit(QUICK), Decision::Restart { after: ms(1000) });
        assert_eq!(b.on_exit(QUICK), Decision::Restart { after: ms(2000) });
        assert_eq!(b.on_exit(QUICK), Decision::Restart { after: ms(4000) });
    }

    #[test]
    fn gives_up_after_repeated_quick_failures() {
        let mut b = Backoff::new(Policy::default());
        for _ in 0..4 {
            assert!(matches!(b.on_exit(QUICK), Decision::Restart { .. }));
        }
        assert_eq!(b.on_exit(QUICK), Decision::GiveUp { failures: 5 });
    }

    #[test]
    fn the_wait_is_capped() {
        let policy = Policy {
            max_quick_failures: 100,
            ..Policy::default()
        };
        let mut b = Backoff::new(policy);
        let mut last = Duration::ZERO;
        for _ in 0..40 {
            if let Decision::Restart { after } = b.on_exit(QUICK) {
                last = after;
            }
        }
        assert_eq!(last, policy.max_backoff);
    }

    #[test]
    fn a_stable_run_clears_the_count() {
        let mut b = Backoff::new(Policy::default());
        for _ in 0..4 {
            b.on_exit(QUICK);
        }
        // One more quick failure would give up; a long run first forgives them all.
        assert_eq!(b.on_exit(Duration::from_secs(60)), Decision::Restart { after: ms(500) });
        for _ in 0..4 {
            assert!(matches!(b.on_exit(QUICK), Decision::Restart { .. }));
        }
        assert!(matches!(b.on_exit(QUICK), Decision::GiveUp { .. }));
    }

    #[test]
    fn a_run_just_under_the_limit_is_still_quick() {
        let mut b = Backoff::new(Policy {
            max_quick_failures: 2,
            ..Policy::default()
        });
        assert!(matches!(
            b.on_exit(Duration::from_millis(9_999)),
            Decision::Restart { .. }
        ));
        assert!(matches!(
            b.on_exit(Duration::from_millis(9_999)),
            Decision::GiveUp { .. }
        ));
    }
}
