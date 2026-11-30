//! When a group that exited is started again, and when to stop trying.
//!
//! Two counts: quick failures in a row (a run shorter than `stable_after`)
//! double the wait and end in giving up; and exits in the last
//! `burst_window`, whatever each run lasted: more than `burst_exits` of
//! them (a host that a scene breaks every twenty seconds runs "long enough"
//! each time) and the wait is at least `burst_backoff`, doubling while it
//! goes on, so a group never restarts in a tight loop.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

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
    /// More exits than this within `burst_window` and the wait grows.
    pub burst_exits: u32,
    pub burst_window: Duration,
    /// The least wait in a burst; it doubles with each exit in it, up to
    /// `burst_max`.
    pub burst_backoff: Duration,
    pub burst_max: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            initial_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(10),
            stable_after: Duration::from_secs(10),
            max_quick_failures: 5,
            burst_exits: 3,
            burst_window: Duration::from_secs(60),
            burst_backoff: Duration::from_secs(15),
            burst_max: Duration::from_secs(120),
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
    /// When it exited, within the last `burst_window`.
    exits: VecDeque<Instant>,
}

impl Backoff {
    pub fn new(policy: Policy) -> Self {
        Backoff {
            policy,
            quick_failures: 0,
            exits: VecDeque::new(),
        }
    }

    /// [`Backoff::on_exit_at`], now.
    pub fn on_exit(&mut self, ran_for: Duration) -> Decision {
        self.on_exit_at(ran_for, Instant::now())
    }

    /// How many times it exited within the last `burst_window`, when it is
    /// more than `burst_exits` (its restarts are slowed down); else `None`.
    pub fn burst(&self) -> Option<usize> {
        (self.exits.len() > self.policy.burst_exits as usize).then_some(self.exits.len())
    }

    /// Records that the group exited at `now` after running for `ran_for`:
    /// [`Backoff::on_quick_exit`], with the wait raised to the burst's when
    /// it exited more than `burst_exits` times within `burst_window`.
    pub fn on_exit_at(&mut self, ran_for: Duration, now: Instant) -> Decision {
        let p = self.policy;
        self.exits.push_back(now);
        while self
            .exits
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > p.burst_window)
        {
            self.exits.pop_front();
        }
        let decision = self.on_quick_exit(ran_for);
        let Some(n) = self.burst() else {
            return decision;
        };
        let over = (n - p.burst_exits as usize - 1).min(30) as u32;
        let floor = p.burst_backoff.saturating_mul(1u32 << over).min(p.burst_max);
        match decision {
            Decision::Restart { after } => Decision::Restart {
                after: after.max(floor),
            },
            give_up => give_up,
        }
    }

    /// Records that the group exited after running for `ran_for`.
    ///
    /// A group that ran long enough is restarted after the initial wait and
    /// its failure count starts again. Otherwise the wait doubles with each
    /// quick failure in a row, up to the maximum, and the group is given up
    /// once there are `max_quick_failures` of them.
    fn on_quick_exit(&mut self, ran_for: Duration) -> Decision {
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

    /// Without the burst rule: these exits come all at once here, which
    /// is a burst; the rule has tests of its own below.
    fn quick_only() -> Policy {
        Policy {
            burst_exits: u32::MAX,
            ..Policy::default()
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn waits_double_after_each_quick_failure() {
        let mut b = Backoff::new(quick_only());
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
            ..quick_only()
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
        let mut b = Backoff::new(quick_only());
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

    /// A group that runs long enough each time but exits again and again
    /// (a host a scene breaks every few seconds): after three exits in a
    /// minute the fourth waits 15 s, the next 30 s, then 60 s and 120 s at
    /// most; a minute without an exit and it is back to the plain wait.
    #[test]
    fn exits_in_a_burst_slow_the_restarts_down() {
        let mut b = Backoff::new(Policy::default());
        let t0 = Instant::now();
        let long = Duration::from_secs(12);
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert_eq!(b.on_exit_at(long, at(0)), Decision::Restart { after: ms(500) });
        assert_eq!(b.on_exit_at(long, at(13)), Decision::Restart { after: ms(500) });
        assert_eq!(b.on_exit_at(long, at(26)), Decision::Restart { after: ms(500) });
        assert_eq!(b.burst(), None);
        assert_eq!(b.on_exit_at(long, at(39)), Decision::Restart { after: ms(15_000) });
        assert_eq!(b.burst(), Some(4));
        assert_eq!(b.on_exit_at(long, at(52)), Decision::Restart { after: ms(30_000) });
        assert_eq!(b.on_exit_at(long, at(58)), Decision::Restart { after: ms(60_000) });
        // 0 and 13 are out of the minute now: 26, 39, 52, 58 and 80.
        assert_eq!(b.on_exit_at(long, at(80)), Decision::Restart { after: ms(30_000) });
        let mut b = Backoff::new(Policy::default());
        for s in 0..10 {
            b.on_exit_at(long, at(s));
        }
        assert_eq!(b.on_exit_at(long, at(10)), Decision::Restart { after: ms(120_000) });
        // A quiet minute: the plain wait again.
        assert_eq!(b.on_exit_at(long, at(200)), Decision::Restart { after: ms(500) });
        assert_eq!(b.burst(), None);
    }

    /// Quick failures in a burst still end in giving up, and their own
    /// doubling wait holds when it is the longer one.
    #[test]
    fn a_burst_of_quick_failures_still_gives_up() {
        let mut b = Backoff::new(Policy {
            initial_backoff: Duration::from_secs(20),
            max_backoff: Duration::from_secs(300),
            ..Policy::default()
        });
        let t0 = Instant::now();
        for (i, s) in [0u64, 1, 2].into_iter().enumerate() {
            let want = Duration::from_secs(20 << i);
            assert_eq!(
                b.on_exit_at(QUICK, t0 + Duration::from_secs(s)),
                Decision::Restart { after: want }
            );
        }
        // The fourth exit in the window: max(160 s of doubling, 15 s of the burst).
        assert_eq!(
            b.on_exit_at(QUICK, t0 + Duration::from_secs(3)),
            Decision::Restart {
                after: Duration::from_secs(160)
            }
        );
        assert_eq!(
            b.on_exit_at(QUICK, t0 + Duration::from_secs(4)),
            Decision::GiveUp { failures: 5 }
        );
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
