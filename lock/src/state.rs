//! What the lock screen is doing, without any I/O: keys in, actions and the
//! facts the scene shows out. Time is passed in, so tests step it.
//!
//! - Typing adds to the password (shown as dots), Backspace removes the last
//!   character, Escape (or Ctrl+U) clears it.
//! - Enter hands the password to the authenticator, which runs elsewhere;
//!   until it answers, keys are ignored.
//! - A wrong password clears the field and says so. From the third failure
//!   in a row on, the next try waits: 5 s, then doubling, at most 60 s.
//!   Typing is allowed while waiting; Enter is not.
//! - A right password ends the lock.

use std::time::{Duration, Instant};

use crate::secret::Secret;

/// What a key means here.
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    /// Text the key produced (one character, usually): a piece of the
    /// password, wiped when the key is dropped.
    Text(String),
    Backspace,
    Enter,
    /// Escape, Ctrl+U: clear.
    Clear,
}

impl Drop for Key {
    fn drop(&mut self) {
        if let Key::Text(text) = self {
            // SAFETY: zeros are valid UTF-8.
            crate::secret::wipe(unsafe { text.as_bytes_mut() });
        }
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Key::Text(_) => "Text(..)",
            Key::Backspace => "Backspace",
            Key::Enter => "Enter",
            Key::Clear => "Clear",
        })
    }
}

/// Where the lock screen is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the password.
    Entry,
    /// The authenticator has it.
    Checking,
    /// The last try was wrong; typing goes on.
    Failed,
    /// Too many failures: the next try waits.
    Waiting,
    /// The password was right.
    Unlocked,
}

impl Phase {
    /// The name the scene's `phase` fact uses.
    pub fn name(self) -> &'static str {
        match self {
            Phase::Entry => "entry",
            Phase::Checking => "checking",
            Phase::Failed => "failed",
            Phase::Waiting => "waiting",
            Phase::Unlocked => "unlocked",
        }
    }
}

/// What the authenticator said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Wrong,
    /// It could not check (PAM is broken, the service does not exist): said
    /// to the user, and counted as a failure.
    Error(String),
}

/// What the caller must do after a call.
pub enum Action {
    Nothing,
    /// Something shown changed.
    Redraw,
    /// Check this password.
    Check(Secret),
    /// Unlock the session.
    Unlock,
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Action::Nothing => f.write_str("Nothing"),
            Action::Redraw => f.write_str("Redraw"),
            // Never the password itself.
            Action::Check(_) => f.write_str("Check(..)"),
            Action::Unlock => f.write_str("Unlock"),
        }
    }
}

/// The facts the scene shows; see `lock.scn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub phase: Phase,
    /// How many characters the field holds.
    pub dots: usize,
    /// One line for the user: what went wrong, how long to wait.
    pub message: String,
    pub failures: u32,
}

/// Failures in a row that are free; from the next one on, each waits.
pub const FREE_FAILURES: u32 = 2;
pub const FIRST_WAIT: Duration = Duration::from_secs(5);
pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How long to wait after the `failures`th failure in a row.
pub fn wait_after(failures: u32) -> Duration {
    if failures <= FREE_FAILURES {
        return Duration::ZERO;
    }
    let doublings = (failures - FREE_FAILURES - 1).min(8);
    (FIRST_WAIT * 2u32.pow(doublings)).min(LONGEST_WAIT)
}

pub struct Lock {
    password: Secret,
    phase: Phase,
    failures: u32,
    /// When the next try is allowed, while waiting.
    wait_until: Option<Instant>,
    /// Why the last check could not be made.
    error: Option<String>,
}

impl Default for Lock {
    fn default() -> Self {
        Self::new()
    }
}

impl Lock {
    pub fn new() -> Self {
        Self {
            password: Secret::new(),
            phase: Phase::Entry,
            failures: 0,
            wait_until: None,
            error: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// A key was pressed (or repeated).
    pub fn key(&mut self, key: Key, now: Instant) -> Action {
        self.tick(now);
        match self.phase {
            Phase::Checking | Phase::Unlocked => return Action::Nothing,
            Phase::Entry | Phase::Failed | Phase::Waiting => {}
        }
        match &key {
            Key::Text(text) => {
                if text.chars().any(char::is_control) || text.is_empty() {
                    return Action::Nothing;
                }
                if !self.password.push_str(text) {
                    return Action::Nothing;
                }
                Action::Redraw
            }
            Key::Backspace => {
                if self.password.is_empty() {
                    return Action::Nothing;
                }
                self.password.pop();
                Action::Redraw
            }
            Key::Clear => {
                self.password.clear();
                if self.phase == Phase::Failed {
                    self.phase = Phase::Entry;
                    self.error = None;
                }
                Action::Redraw
            }
            Key::Enter => {
                if self.password.is_empty() || self.phase == Phase::Waiting {
                    return Action::Nothing;
                }
                self.phase = Phase::Checking;
                self.error = None;
                Action::Check(self.password.take())
            }
        }
    }

    /// The authenticator answered.
    pub fn verdict(&mut self, verdict: Verdict, now: Instant) -> Action {
        if self.phase != Phase::Checking {
            return Action::Nothing;
        }
        match verdict {
            Verdict::Right => {
                self.phase = Phase::Unlocked;
                self.failures = 0;
                Action::Unlock
            }
            Verdict::Wrong | Verdict::Error(_) => {
                if let Verdict::Error(e) = verdict {
                    self.error = Some(e);
                }
                self.failures += 1;
                let wait = wait_after(self.failures);
                if wait.is_zero() {
                    self.phase = Phase::Failed;
                } else {
                    self.phase = Phase::Waiting;
                    self.wait_until = Some(now + wait);
                }
                Action::Redraw
            }
        }
    }

    /// Time went by: a wait may be over. Returns whether anything shown
    /// changed (the countdown counts as a change once a second).
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.phase == Phase::Waiting
            && let Some(until) = self.wait_until
            && now >= until
        {
            self.phase = Phase::Failed;
            self.wait_until = None;
            return true;
        }
        self.phase == Phase::Waiting
    }

    /// When `tick` should be called next, if it should.
    pub fn next_tick(&self, now: Instant) -> Option<Instant> {
        let until = self.wait_until.filter(|_| self.phase == Phase::Waiting)?;
        let left = until.saturating_duration_since(now);
        // On the next whole second of the countdown, or the end.
        let fraction = Duration::from_nanos((left.as_nanos() % 1_000_000_000) as u64);
        Some(
            now + if fraction.is_zero() {
                Duration::from_secs(1).min(left)
            } else {
                fraction
            },
        )
    }

    /// Seconds left to wait, rounded up.
    pub fn seconds_left(&self, now: Instant) -> u64 {
        match self.wait_until {
            Some(until) if self.phase == Phase::Waiting => {
                let left = until.saturating_duration_since(now);
                left.as_secs() + u64::from(left.subsec_nanos() > 0)
            }
            _ => 0,
        }
    }

    pub fn shown(&self, now: Instant) -> Shown {
        let wrong = if self.error.is_some() {
            "Cannot check the password"
        } else {
            "Wrong password"
        };
        let message = match self.phase {
            Phase::Entry | Phase::Unlocked => String::new(),
            Phase::Checking => "Checking…".to_owned(),
            Phase::Failed => wrong.to_owned(),
            Phase::Waiting => {
                format!("{wrong}. Try again in {} s", self.seconds_left(now))
            }
        };
        Shown {
            phase: self.phase,
            dots: self.password.chars(),
            message,
            failures: self.failures,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(lock: &mut Lock, text: &str, now: Instant) {
        for c in text.chars() {
            lock.key(Key::Text(c.to_string()), now);
        }
    }

    fn submit(lock: &mut Lock, now: Instant) -> Secret {
        match lock.key(Key::Enter, now) {
            Action::Check(secret) => secret,
            other => panic!("Enter did not submit: {other:?}"),
        }
    }

    #[test]
    fn typing_editing_and_clearing() {
        let now = Instant::now();
        let mut lock = Lock::new();
        typed(&mut lock, "abc", now);
        assert_eq!(lock.shown(now).dots, 3);
        lock.key(Key::Backspace, now);
        assert_eq!(lock.shown(now).dots, 2);
        lock.key(Key::Clear, now);
        assert_eq!(lock.shown(now).dots, 0);
        assert!(matches!(lock.key(Key::Backspace, now), Action::Nothing));
        // Control characters are not text.
        assert!(matches!(lock.key(Key::Text("\u{8}".into()), now), Action::Nothing));
        assert_eq!(lock.shown(now).dots, 0);
        // Nothing to submit.
        assert!(matches!(lock.key(Key::Enter, now), Action::Nothing));
        assert_eq!(lock.phase(), Phase::Entry);
    }

    #[test]
    fn a_right_password_unlocks() {
        let now = Instant::now();
        let mut lock = Lock::new();
        typed(&mut lock, "pässword", now);
        let secret = submit(&mut lock, now);
        assert_eq!(secret.bytes(), "pässword".as_bytes());
        assert_eq!(lock.phase(), Phase::Checking);
        assert_eq!(lock.shown(now).dots, 0, "the field still holds the password");
        // Keys while checking do nothing.
        assert!(matches!(lock.key(Key::Text("x".into()), now), Action::Nothing));
        assert!(matches!(lock.key(Key::Enter, now), Action::Nothing));
        assert!(matches!(lock.verdict(Verdict::Right, now), Action::Unlock));
        assert_eq!(lock.phase(), Phase::Unlocked);
        assert!(matches!(lock.key(Key::Text("x".into()), now), Action::Nothing));
    }

    #[test]
    fn a_wrong_password_says_so_and_typing_goes_on() {
        let now = Instant::now();
        let mut lock = Lock::new();
        typed(&mut lock, "wrong", now);
        submit(&mut lock, now);
        assert!(matches!(lock.verdict(Verdict::Wrong, now), Action::Redraw));
        let shown = lock.shown(now);
        assert_eq!(shown.phase, Phase::Failed);
        assert_eq!(shown.message, "Wrong password");
        assert_eq!(shown.dots, 0);
        // Escape takes the message away.
        lock.key(Key::Clear, now);
        assert_eq!(lock.shown(now).message, "");
        typed(&mut lock, "again", now);
        submit(&mut lock, now);
        assert!(matches!(lock.verdict(Verdict::Right, now), Action::Unlock));
    }

    #[test]
    fn repeated_failures_back_off() {
        assert_eq!(wait_after(1), Duration::ZERO);
        assert_eq!(wait_after(2), Duration::ZERO);
        assert_eq!(wait_after(3), Duration::from_secs(5));
        assert_eq!(wait_after(4), Duration::from_secs(10));
        assert_eq!(wait_after(5), Duration::from_secs(20));
        assert_eq!(wait_after(6), Duration::from_secs(40));
        assert_eq!(wait_after(7), Duration::from_secs(60));
        assert_eq!(wait_after(40), Duration::from_secs(60));

        let start = Instant::now();
        let mut lock = Lock::new();
        for _ in 0..3 {
            typed(&mut lock, "nope", start);
            submit(&mut lock, start);
            lock.verdict(Verdict::Wrong, start);
        }
        assert_eq!(lock.phase(), Phase::Waiting);
        assert_eq!(lock.shown(start).message, "Wrong password. Try again in 5 s");
        // Typing is allowed, Enter is not.
        typed(&mut lock, "next", start);
        assert!(matches!(lock.key(Key::Enter, start), Action::Nothing));
        let later = start + Duration::from_millis(2500);
        assert_eq!(lock.seconds_left(later), 3);
        assert_eq!(lock.next_tick(later), Some(later + Duration::from_millis(500)));
        assert!(lock.tick(later), "the countdown changed");
        let done = start + Duration::from_secs(5);
        assert!(lock.tick(done));
        assert_eq!(lock.phase(), Phase::Failed);
        assert_eq!(lock.next_tick(done), None);
        // The text typed while waiting is kept and can be sent now.
        assert_eq!(submit(&mut lock, done).bytes(), b"next");
        lock.verdict(Verdict::Wrong, done);
        assert_eq!(lock.phase(), Phase::Waiting);
        assert_eq!(lock.seconds_left(done), 10);
        // A right password resets the count.
        let after = done + Duration::from_secs(10);
        typed(&mut lock, "right", after);
        submit(&mut lock, after);
        assert!(matches!(lock.verdict(Verdict::Right, after), Action::Unlock));
        assert_eq!(lock.shown(after).failures, 0);
    }

    #[test]
    fn an_authenticator_error_is_a_failure_with_its_own_message() {
        let now = Instant::now();
        let mut lock = Lock::new();
        typed(&mut lock, "x", now);
        submit(&mut lock, now);
        lock.verdict(Verdict::Error("no such service".into()), now);
        assert_eq!(lock.phase(), Phase::Failed);
        assert_eq!(lock.shown(now).message, "Cannot check the password");
        assert_eq!(lock.error.as_deref(), Some("no such service"));
    }

    #[test]
    fn a_late_verdict_is_ignored() {
        let now = Instant::now();
        let mut lock = Lock::new();
        assert!(matches!(lock.verdict(Verdict::Right, now), Action::Nothing));
        assert_eq!(lock.phase(), Phase::Entry);
    }

    #[test]
    fn the_password_is_never_in_debug_output() {
        let now = Instant::now();
        let mut lock = Lock::new();
        typed(&mut lock, "hunter2", now);
        let action = lock.key(Key::Enter, now);
        assert_eq!(format!("{action:?}"), "Check(..)");
        assert!(!format!("{:?}", lock.shown(now)).contains("hunter2"));
    }
}
