//! Locking before the system sleeps.
//!
//! logind lets a program hold a *delay inhibitor* on `sleep`: when the
//! machine is about to suspend or hibernate it sends `PrepareForSleep(true)`
//! and waits (up to `InhibitDelayMaxSec`, 5 s by default) until every delay
//! inhibitor is released. victi-lock, running as a daemon, holds one, locks
//! the session when the signal comes, waits until the compositor has
//! confirmed the lock (`locked`: from then on nothing of the session is
//! shown) and releases the inhibitor, so the machine wakes up locked and
//! never shows the session for a moment. After the machine is back
//! (`PrepareForSleep(false)`) a new inhibitor is taken for the next sleep.
//!
//! [`Machine`] is the state machine, with no I/O and tested on its own;
//! [`Sleeper`] is its driver over the system bus.

use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    sync::mpsc::{Receiver, channel},
};

/// Where the delay inhibitor stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// None held: not taken yet, or logind would not give one.
    Unarmed,
    /// Held; the system is not going to sleep.
    Armed,
    /// The system is going to sleep, the lock is on its way, the inhibitor is
    /// still held.
    Locking,
    /// Given back, because the lock is there (or will not come); the
    /// machine is asleep or about to be.
    Released,
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// An inhibitor was asked for: whether logind gave one.
    Taken(bool),
    /// `PrepareForSleep(true)`.
    Sleeping,
    /// `PrepareForSleep(false)`.
    Resumed,
    /// The compositor confirmed the session lock.
    Locked,
    /// The lock is over: unlocked, or the compositor refused it (another
    /// program holds the session lock) or ended it.
    LockEnded,
}

/// What to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Ask logind for a delay inhibitor (answer with [`Event::Taken`]).
    Take,
    /// Close the inhibitor's descriptor.
    Release,
    /// Lock the session now.
    Lock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    stage: Stage,
    locked: bool,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

impl Machine {
    pub fn new() -> Self {
        Self {
            stage: Stage::Unarmed,
            locked: false,
        }
    }

    #[cfg(test)]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// What to do first: take the inhibitor.
    pub fn start(&self) -> Vec<Act> {
        vec![Act::Take]
    }

    pub fn on(&mut self, event: Event) -> Vec<Act> {
        use Stage::*;
        match event {
            Event::Taken(true) => {
                // An inhibitor taken while the system is going down (a
                // resume that came late) is of no use: nothing waits for it.
                if self.stage == Unarmed {
                    self.stage = Armed;
                }
                vec![]
            }
            Event::Taken(false) => {
                self.stage = Unarmed;
                vec![]
            }
            Event::Sleeping => match (self.stage, self.locked) {
                // Already locked: nothing to wait for.
                (Armed, true) => {
                    self.stage = Released;
                    vec![Act::Release]
                }
                (Armed, false) => {
                    self.stage = Locking;
                    vec![Act::Lock]
                }
                // No inhibitor to hold the system back: lock as fast as
                // possible all the same.
                (Unarmed, false) => vec![Act::Lock],
                _ => vec![],
            },
            Event::Resumed => match self.stage {
                Released | Unarmed => {
                    self.stage = Unarmed;
                    vec![Act::Take]
                }
                // The system did not sleep after all (or it was quick):
                // the inhibitor is still held.
                Locking => {
                    self.stage = Armed;
                    vec![]
                }
                Armed => vec![],
            },
            Event::Locked => {
                self.locked = true;
                if self.stage == Locking {
                    self.stage = Released;
                    vec![Act::Release]
                } else {
                    vec![]
                }
            }
            Event::LockEnded => {
                self.locked = false;
                // Never hold the system back for a lock that is not coming.
                if self.stage == Locking {
                    self.stage = Released;
                    vec![Act::Release]
                } else {
                    vec![]
                }
            }
        }
    }
}

/// The line said when there is no system bus (or logind is not on it).
pub fn no_bus_message(error: &str) -> String {
    format!(
        "victi-lock: lock before sleep: no connection to the system bus ({error}); the screen will not be locked before the system sleeps"
    )
}

/// The line said when logind will not give a delay inhibitor.
pub fn no_inhibitor_message(error: &str) -> String {
    format!(
        "victi-lock: lock before sleep: logind gave no sleep inhibitor ({error}); locking when it announces a sleep, without holding it back"
    )
}

const LOGIND: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// The machine over logind's D-Bus interface: a thread that forwards
/// `PrepareForSleep` (waking the loop through a pipe), and the inhibitor.
pub struct Sleeper {
    machine: Machine,
    proxy: zbus::blocking::Proxy<'static>,
    inhibitor: Option<OwnedFd>,
    signals: Receiver<bool>,
    wake_read: OwnedFd,
}

impl Sleeper {
    /// Connects to the system bus and takes the first inhibitor. `None` (and
    /// a line on stderr saying why) when there is no system bus.
    pub fn start() -> Option<Sleeper> {
        match Self::connect() {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("{}", no_bus_message(&e));
                None
            }
        }
    }

    fn connect() -> Result<Sleeper, String> {
        let connection = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
        let proxy = zbus::blocking::Proxy::new(&connection, LOGIND, PATH, MANAGER).map_err(|e| e.to_string())?;
        // Subscribed before the first inhibitor is taken, so no signal is lost.
        let mut iterator = proxy.receive_signal("PrepareForSleep").map_err(|e| e.to_string())?;
        let mut fds = [0 as RawFd; 2];
        // SAFETY: a two-element array for pipe2.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: fresh descriptors from pipe2, owned here.
        let (wake_read, wake_write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let (tx, signals) = channel();
        std::thread::Builder::new()
            .name("victi-lock sleep".into())
            .spawn(move || {
                for message in &mut iterator {
                    let Ok((start,)) = message.body().deserialize::<(bool,)>() else {
                        continue;
                    };
                    if tx.send(start).is_err() {
                        return;
                    }
                    // SAFETY: one byte from a valid buffer to our pipe.
                    unsafe { libc::write(wake_write.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
                }
            })
            .map_err(|e| e.to_string())?;
        let mut sleeper = Sleeper {
            machine: Machine::new(),
            proxy,
            inhibitor: None,
            signals,
            wake_read,
        };
        let acts = sleeper.machine.start();
        sleeper.run(acts);
        Ok(sleeper)
    }

    /// The descriptor that becomes readable when a signal came.
    pub fn wake_fd(&self) -> RawFd {
        self.wake_read.as_raw_fd()
    }

    /// Takes what came in; whether the session should be locked now.
    pub fn poll(&mut self) -> bool {
        let mut byte = [0u8; 16];
        // SAFETY: reading into our buffer from our non-blocking pipe.
        unsafe { libc::read(self.wake_read.as_raw_fd(), byte.as_mut_ptr().cast(), byte.len()) };
        let mut lock = false;
        while let Ok(start) = self.signals.try_recv() {
            let event = if start { Event::Sleeping } else { Event::Resumed };
            if start {
                eprintln!("victi-lock: the system is going to sleep: locking first");
            }
            lock |= self.step(event);
        }
        lock
    }

    /// The compositor confirmed the lock.
    pub fn locked(&mut self) {
        self.step(Event::Locked);
    }

    /// The lock ended (unlocked, refused or taken away).
    pub fn lock_ended(&mut self) {
        self.step(Event::LockEnded);
    }

    /// Feeds the machine; true if it says to lock.
    fn step(&mut self, event: Event) -> bool {
        let acts = self.machine.on(event);
        self.run(acts)
    }

    fn run(&mut self, mut acts: Vec<Act>) -> bool {
        let mut lock = false;
        while let Some(act) = acts.pop() {
            match act {
                Act::Lock => lock = true,
                Act::Release => self.inhibitor = None,
                Act::Take => match self.inhibit() {
                    Ok(fd) => {
                        self.inhibitor = Some(fd);
                        acts.extend(self.machine.on(Event::Taken(true)));
                    }
                    Err(e) => {
                        eprintln!("{}", no_inhibitor_message(&e));
                        acts.extend(self.machine.on(Event::Taken(false)));
                    }
                },
            }
        }
        lock
    }

    fn inhibit(&self) -> Result<OwnedFd, String> {
        let fd: zbus::zvariant::OwnedFd = self
            .proxy
            .call(
                "Inhibit",
                &(
                    "sleep",
                    "victi-lock",
                    "Lock the screen before the system sleeps",
                    "delay",
                ),
            )
            .map_err(|e| e.to_string())?;
        Ok(fd.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armed() -> Machine {
        let mut m = Machine::new();
        assert_eq!(m.start(), [Act::Take]);
        m.on(Event::Taken(true));
        assert_eq!(m.stage(), Stage::Armed);
        m
    }

    #[test]
    fn the_inhibitor_is_held_until_the_lock_is_confirmed() {
        let mut m = armed();
        // Going to sleep: lock, and keep the inhibitor.
        assert_eq!(m.on(Event::Sleeping), [Act::Lock]);
        assert_eq!(m.stage(), Stage::Locking);
        // Not released before `locked`.
        assert_eq!(m.on(Event::Sleeping), []);
        assert_eq!(m.stage(), Stage::Locking);
        // Locked: let the system go.
        assert_eq!(m.on(Event::Locked), [Act::Release]);
        assert_eq!(m.stage(), Stage::Released);
        // Back: a new inhibitor for the next sleep.
        assert_eq!(m.on(Event::Resumed), [Act::Take]);
        assert_eq!(m.on(Event::Taken(true)), []);
        assert_eq!(m.stage(), Stage::Armed);
    }

    #[test]
    fn an_already_locked_session_lets_the_system_go_at_once() {
        let mut m = armed();
        assert_eq!(m.on(Event::Locked), []);
        assert_eq!(m.on(Event::Sleeping), [Act::Release]);
        assert_eq!(m.stage(), Stage::Released);
        // The lock ends while asleep: nothing to do.
        assert_eq!(m.on(Event::LockEnded), []);
    }

    #[test]
    fn a_lock_that_does_not_come_does_not_hold_the_system_back() {
        let mut m = armed();
        assert_eq!(m.on(Event::Sleeping), [Act::Lock]);
        // The compositor refused (another program holds the lock).
        assert_eq!(m.on(Event::LockEnded), [Act::Release]);
        assert_eq!(m.stage(), Stage::Released);
    }

    #[test]
    fn a_sleep_that_was_called_off_keeps_the_inhibitor() {
        let mut m = armed();
        assert_eq!(m.on(Event::Sleeping), [Act::Lock]);
        assert_eq!(m.on(Event::Resumed), []);
        assert_eq!(m.stage(), Stage::Armed);
        // The lock that was on its way arrives later: the next sleep finds it.
        assert_eq!(m.on(Event::Locked), []);
        assert_eq!(m.on(Event::Sleeping), [Act::Release]);
    }

    #[test]
    fn without_an_inhibitor_it_still_locks_and_tries_again_on_resume() {
        let mut m = Machine::new();
        assert_eq!(m.on(Event::Taken(false)), []);
        assert_eq!(m.stage(), Stage::Unarmed);
        assert_eq!(m.on(Event::Sleeping), [Act::Lock]);
        // Nothing to release, ever.
        assert_eq!(m.on(Event::Locked), []);
        assert_eq!(m.on(Event::Resumed), [Act::Take]);
        assert_eq!(m.on(Event::Taken(true)), []);
        assert_eq!(m.stage(), Stage::Armed);
    }

    #[test]
    fn a_late_inhibitor_is_not_taken_for_an_armed_machine_twice() {
        let mut m = armed();
        assert_eq!(m.on(Event::Resumed), []);
        assert_eq!(m.on(Event::Taken(true)), []);
        assert_eq!(m.stage(), Stage::Armed);
    }

    #[test]
    fn the_messages_say_what_is_missing() {
        let m = no_bus_message("no such file");
        assert!(m.contains("system bus") && m.contains("will not be locked before the system sleeps"));
        assert!(no_inhibitor_message("denied").contains("denied"));
    }
}
