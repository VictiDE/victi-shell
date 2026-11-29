//! The lock and logind's session object on the system bus.
//!
//! - **`LockedHint`.** After the compositor confirms the lock (`locked`)
//!   victi-lock sets the hint of its login session to true
//!   (`org.freedesktop.login1.Session.SetLockedHint`; the session's own
//!   user may, without polkit), and to false after the unlock. Programs
//!   that cannot see the lock read it there (victi-portal refuses every
//!   capture while it is set, `loginctl show-session -p LockedHint`). The
//!   calls run on a thread of their own: a missing or slow bus never holds
//!   the lock up, and a failure is said once.
//! - **`Lock` and `Unlock`.** The daemon listens to its session's `Lock`
//!   signal (`loginctl lock-session`, a power key's policy) and locks. The
//!   `Unlock` signal (`loginctl unlock-session`) is ignored, and said so:
//!   any process of the user may send it through logind, and an unlock
//!   without the password would make the lock worthless.
//!
//! The session is `$XDG_SESSION_ID` (`Manager.GetSession`), else the one
//! this process belongs to (`Manager.GetSessionByPID`). The bus is the
//! system bus, `$DBUS_SYSTEM_BUS_ADDRESS` if set (tests point it at a
//! private bus with a fake logind).

use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    sync::mpsc::{Receiver, Sender, channel},
    time::Duration,
};

use zbus::zvariant::OwnedObjectPath;

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";

/// Which session to ask logind for: `XDG_SESSION_ID` when it names one.
#[derive(Debug, PartialEq, Eq)]
pub enum Which {
    Id(String),
    Pid(u32),
}

pub fn which(session_id: Option<String>, pid: u32) -> Which {
    match session_id.filter(|id| !id.is_empty()) {
        Some(id) => Which::Id(id),
        None => Which::Pid(pid),
    }
}

/// The object path of this process's login session.
fn session_path(connection: &zbus::blocking::Connection) -> Result<OwnedObjectPath, String> {
    let manager = zbus::blocking::Proxy::new(connection, LOGIND, MANAGER_PATH, MANAGER).map_err(|e| e.to_string())?;
    match which(std::env::var("XDG_SESSION_ID").ok(), std::process::id()) {
        Which::Id(id) => manager.call("GetSession", &(id.as_str(),)),
        Which::Pid(pid) => manager.call("GetSessionByPID", &(pid,)),
    }
    .map_err(|e| e.to_string())
}

fn connect() -> Result<(zbus::blocking::Connection, OwnedObjectPath), String> {
    let connection = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
    let path = session_path(&connection)?;
    Ok((connection, path))
}

pub fn hint_failed_message(error: &str) -> String {
    format!(
        "victi-lock: cannot set logind's LockedHint ({error}); programs that ask logind (the portal) will not know the session is locked"
    )
}

pub fn no_signals_message(error: &str) -> String {
    format!("victi-lock: no logind session to listen to ({error}); `loginctl lock-session` will not lock")
}

pub const UNLOCK_IGNORED: &str =
    "victi-lock: logind asked to unlock (loginctl unlock-session): ignored, only the password unlocks";

/// Sets the session's `LockedHint` from a thread of its own.
pub struct Hint {
    tx: Option<Sender<bool>>,
    done: Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Hint {
    pub fn start() -> Hint {
        let (tx, rx) = channel::<bool>();
        let (done_tx, done) = channel();
        let thread = std::thread::Builder::new()
            .name("victi-lock hint".into())
            .spawn(move || {
                let mut bus: Option<(zbus::blocking::Connection, OwnedObjectPath)> = None;
                let mut warned = false;
                for locked in rx {
                    let result = (|| {
                        if bus.is_none() {
                            bus = Some(connect()?);
                        }
                        let (connection, path) = bus.as_ref().expect("connected");
                        let session = zbus::blocking::Proxy::new(connection, LOGIND, path.as_str(), SESSION)
                            .map_err(|e| e.to_string())?;
                        session
                            .call::<_, _, ()>("SetLockedHint", &(locked,))
                            .map_err(|e| e.to_string())
                    })();
                    match result {
                        Ok(()) => {}
                        Err(e) => {
                            // Connected again next time: logind may come back.
                            bus = None;
                            if !warned {
                                warned = true;
                                eprintln!("{}", hint_failed_message(&e));
                            }
                        }
                    }
                    let _ = done_tx.send(());
                }
            })
            .ok();
        Hint {
            tx: thread.is_some().then_some(tx),
            done,
            thread,
        }
    }

    /// Asks for the hint to be set; never waits.
    pub fn set(&self, locked: bool) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(locked);
        }
    }

    /// Waits at most `wait` for the calls asked for to be made (a program
    /// about to exit after its unlock).
    pub fn finish(mut self, wait: Duration) {
        let Some(tx) = self.tx.take() else {
            return;
        };
        drop(tx);
        let deadline = std::time::Instant::now() + wait;
        // One `done` per call; the thread ends when the queue is empty.
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.done.recv_timeout(left) {
                Ok(()) => continue,
                Err(_) => break,
            }
        }
        if let Some(t) = self.thread.take()
            && t.is_finished()
        {
            let _ = t.join();
        }
    }
}

/// What came from logind for the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Lock,
    Unlock,
}

/// The daemon's ear for its session's `Lock` and `Unlock` signals: a thread
/// that forwards them and wakes the loop through a pipe.
pub struct SessionSignals {
    asked: Receiver<Asked>,
    wake_read: OwnedFd,
}

impl SessionSignals {
    /// `None` (and a line saying why) when there is no logind session.
    pub fn start() -> Option<SessionSignals> {
        match Self::listen() {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("{}", no_signals_message(&e));
                None
            }
        }
    }

    fn listen() -> Result<SessionSignals, String> {
        let (connection, path) = connect()?;
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(SESSION)
            .map_err(|e| e.to_string())?
            .path(path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let iterator =
            zbus::blocking::MessageIterator::for_match_rule(rule, &connection, None).map_err(|e| e.to_string())?;
        let mut fds = [0 as RawFd; 2];
        // SAFETY: a two-element array for pipe2.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: fresh descriptors from pipe2, owned here.
        let (wake_read, wake_write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let (tx, asked) = channel();
        std::thread::Builder::new()
            .name("victi-lock logind".into())
            .spawn(move || {
                // Kept alive with the iterator.
                let _connection = connection;
                for message in iterator {
                    let Ok(message) = message else { continue };
                    let header = message.header();
                    let what = match header.member().map(|m| m.as_str()) {
                        Some("Lock") => Asked::Lock,
                        Some("Unlock") => Asked::Unlock,
                        _ => continue,
                    };
                    if tx.send(what).is_err() {
                        return;
                    }
                    // SAFETY: one byte from a valid buffer to our pipe.
                    unsafe { libc::write(wake_write.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(SessionSignals { asked, wake_read })
    }

    pub fn wake_fd(&self) -> RawFd {
        self.wake_read.as_raw_fd()
    }

    /// Whether logind asked for the lock since the last look. An `Unlock`
    /// is said and ignored.
    pub fn poll(&mut self) -> bool {
        let mut byte = [0u8; 16];
        // SAFETY: reading into our buffer from our non-blocking pipe.
        unsafe { libc::read(self.wake_read.as_raw_fd(), byte.as_mut_ptr().cast(), byte.len()) };
        let mut lock = false;
        while let Ok(asked) = self.asked.try_recv() {
            match asked {
                Asked::Lock => {
                    eprintln!("victi-lock: logind asked to lock the session");
                    lock = true;
                }
                Asked::Unlock => eprintln!("{UNLOCK_IGNORED}"),
            }
        }
        lock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_is_the_one_named_else_this_process_s() {
        assert_eq!(which(Some("c3".into()), 7), Which::Id("c3".into()));
        assert_eq!(which(Some(String::new()), 7), Which::Pid(7));
        assert_eq!(which(None, 7), Which::Pid(7));
    }

    #[test]
    fn the_messages_say_what_is_lost() {
        assert!(hint_failed_message("no bus").contains("LockedHint"));
        assert!(no_signals_message("x").contains("loginctl lock-session"));
        assert!(UNLOCK_IGNORED.contains("ignored"));
    }

    #[test]
    fn without_a_bus_the_hint_is_set_quietly_and_never_blocks() {
        // SAFETY: no other test of this binary reads the variable; the
        // address cannot be reached, so every call fails at once.
        unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/victi-lock-test-bus") };
        let hint = Hint::start();
        let begun = std::time::Instant::now();
        hint.set(true);
        hint.set(false);
        assert!(begun.elapsed() < Duration::from_millis(100), "set waited");
        hint.finish(Duration::from_secs(5));
        assert!(SessionSignals::listen().is_err());
    }
}
