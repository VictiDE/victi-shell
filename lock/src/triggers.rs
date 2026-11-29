//! What can make the daemon lock besides the seat going idle: a plain
//! `victi-lock` asking it over its socket (control.rs), the system going
//! to sleep (sleep.rs), and logind's `Lock` signal for the session
//! (logind.rs). All are looked at by the daemon's loops, while it waits and
//! while the screen is locked (a second order then is answered `locked` at
//! once). And what is told when the lock comes and goes: the clients
//! waiting, the sleep inhibitor, logind's `LockedHint`.

use std::{os::fd::RawFd, os::unix::net::UnixStream, time::Duration};

use crate::{
    control::{self, Control},
    logind::{Hint, SessionSignals},
    sleep::Sleeper,
};

/// Where the screen is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Not locked and no lock on its way.
    Open,
    /// The lock was asked for; the compositor has not confirmed it.
    Locking,
    /// The compositor confirmed the lock.
    Locked,
}

#[derive(Default)]
pub struct Triggers {
    control: Option<Control>,
    sleep: Option<Sleeper>,
    logind: Option<SessionSignals>,
    /// logind's `LockedHint`, set when the lock is confirmed and cleared
    /// after the unlock.
    hint: Option<Hint>,
    /// Clients waiting to hear the lock was confirmed.
    waiting: Vec<UnixStream>,
}

impl Triggers {
    /// None of them: the one-shot program (it still sets the hint).
    pub fn one_shot(hint: Option<Hint>) -> Self {
        Self {
            hint,
            ..Self::default()
        }
    }

    pub fn new(
        control: Option<Control>,
        sleep: Option<Sleeper>,
        logind: Option<SessionSignals>,
        hint: Option<Hint>,
    ) -> Self {
        Self {
            control,
            sleep,
            logind,
            hint,
            waiting: Vec::new(),
        }
    }

    /// Lets the last calls to logind go out (at most `wait`), before the
    /// program exits.
    pub fn finish(self, wait: Duration) {
        if let Some(hint) = self.hint {
            hint.finish(wait);
        }
    }

    /// Descriptors that wake the loop.
    pub fn fds(&self) -> Vec<RawFd> {
        let mut fds = Vec::new();
        if let Some(c) = &self.control {
            fds.extend(c.fds());
        }
        if let Some(s) = &self.sleep {
            fds.push(s.wake_fd());
        }
        if let Some(l) = &self.logind {
            fds.push(l.wake_fd());
        }
        fds
    }

    /// Looks at what came in, with the screen as it is. True when a lock
    /// should start now (only ever with the screen open).
    pub fn poll(&mut self, screen: Screen) -> bool {
        let mut start = false;
        if let Some(c) = &mut self.control {
            for stream in c.accept() {
                match screen {
                    Screen::Locked => control::answer(&stream, "locked"),
                    Screen::Locking => self.waiting.push(stream),
                    Screen::Open => {
                        self.waiting.push(stream);
                        start = true;
                    }
                }
            }
        }
        if let Some(s) = &mut self.sleep {
            start |= s.poll();
        }
        if let Some(l) = &mut self.logind {
            start |= l.poll();
        }
        start && screen == Screen::Open
    }

    /// The compositor confirmed the lock.
    pub fn locked(&mut self) {
        for stream in self.waiting.drain(..) {
            control::answer(&stream, "locked");
        }
        if let Some(s) = &mut self.sleep {
            s.locked();
        }
        if let Some(h) = &self.hint {
            h.set(true);
        }
    }

    /// The lock is over. `refused`: the compositor would not give it (or took
    /// it away).
    pub fn ended(&mut self, refused: bool) {
        for stream in self.waiting.drain(..) {
            control::answer(&stream, if refused { "refused" } else { "unlocked" });
        }
        if let Some(s) = &mut self.sleep {
            s.lock_ended();
        }
        // Only an unlock clears it: a lock refused, or lost with the
        // compositor, leaves the session as locked as it was.
        if !refused && let Some(h) = &self.hint {
            h.set(false);
        }
    }
}
