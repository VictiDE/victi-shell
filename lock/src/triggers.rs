//! What can make the daemon lock besides the seat going idle: a plain
//! `victi-lock` asking it over its socket (control.rs), and the system going
//! to sleep (sleep.rs). Both are looked at by the daemon's loops, while it
//! waits and while the screen is locked (a second order then is answered
//! `locked` at once).

use std::{os::fd::RawFd, os::unix::net::UnixStream};

use crate::{
    control::{self, Control},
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
    /// Clients waiting to hear the lock was confirmed.
    waiting: Vec<UnixStream>,
}

impl Triggers {
    /// None of them: the one-shot program.
    pub fn none() -> Self {
        Self::default()
    }

    pub fn new(control: Option<Control>, sleep: Option<Sleeper>) -> Self {
        Self {
            control,
            sleep,
            waiting: Vec::new(),
        }
    }

    /// Descriptors that wake the loop.
    pub fn fds(&self) -> Vec<RawFd> {
        let mut fds = Vec::new();
        if let Some(c) = &self.control {
            fds.push(c.fd());
        }
        if let Some(s) = &self.sleep {
            fds.push(s.wake_fd());
        }
        fds
    }

    /// Looks at what came in, with the screen as it is. True when a lock
    /// should start now (only ever with the screen open).
    pub fn poll(&mut self, screen: Screen) -> bool {
        let mut start = false;
        if let Some(c) = &self.control {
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
    }
}
