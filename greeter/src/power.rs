//! Suspend, restart and power off, through logind on the system bus
//! (`org.freedesktop.login1.Manager`), on a thread of its own so a slow bus
//! never holds the screen.
//!
//! At start it asks `CanSuspend`, `CanReboot` and `CanPowerOff`; a button
//! shows only for an answer of `yes` (`challenge` would need a password
//! through polkit, which nobody can type into the login screen; `no` and
//! `na` are no). The call itself is made with `interactive` false. Without a
//! system bus there are no buttons, and the log says why once.

use std::{
    os::fd::{OwnedFd, RawFd},
    sync::mpsc::{Receiver, Sender, channel},
};

use crate::{
    link::{Wake, wake},
    state::Power,
};

const LOGIND: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

enum Ask {
    Do(Power),
}

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// Whether each of suspend, restart, power off is allowed.
    Can([bool; 3]),
    Done(Power, Result<(), String>),
}

pub struct Logind {
    to_worker: Sender<Ask>,
    told: Receiver<Told>,
    wake: Wake,
}

fn method(p: Power) -> (&'static str, &'static str) {
    match p {
        Power::Suspend => ("CanSuspend", "Suspend"),
        Power::Reboot => ("CanReboot", "Reboot"),
        Power::Off => ("CanPowerOff", "PowerOff"),
    }
}

/// logind's answer to a `Can…` as a yes or no.
pub fn allowed(answer: &str) -> bool {
    answer == "yes"
}

fn worker(asks: Receiver<Ask>, to_ui: Sender<Told>, waker: OwnedFd) {
    let tell = |t: Told| {
        let ok = to_ui.send(t).is_ok();
        wake(&waker);
        ok
    };
    let proxy = zbus::blocking::Connection::system()
        .map_err(|e| e.to_string())
        .and_then(|c| zbus::blocking::Proxy::new(&c, LOGIND, PATH, MANAGER).map_err(|e| e.to_string()));
    let proxy = match proxy {
        Ok(p) => p,
        Err(e) => {
            eprintln!("victi-greeter: no system bus ({e}): no suspend, restart or power off");
            tell(Told::Can([false; 3]));
            return;
        }
    };
    let mut can = [false; 3];
    for (i, p) in [Power::Suspend, Power::Reboot, Power::Off].into_iter().enumerate() {
        match proxy.call::<_, _, String>(method(p).0, &()) {
            Ok(answer) => can[i] = allowed(&answer),
            Err(e) => eprintln!("victi-greeter: logind's {}: {e}", method(p).0),
        }
    }
    if !tell(Told::Can(can)) {
        return;
    }
    while let Ok(Ask::Do(p)) = asks.recv() {
        let result = proxy
            .call::<_, _, ()>(method(p).1, &(false,))
            .map_err(|e| e.to_string());
        if !tell(Told::Done(p, result)) {
            return;
        }
    }
}

impl Logind {
    pub fn start() -> std::io::Result<Self> {
        let wake = Wake::new()?;
        let waker = wake.waker()?;
        let (to_worker, asks) = channel();
        let (to_ui, told) = channel();
        std::thread::Builder::new()
            .name("victi-greeter logind".into())
            .spawn(move || worker(asks, to_ui, waker))?;
        Ok(Self { to_worker, told, wake })
    }

    pub fn ask(&self, p: Power) {
        let _ = self.to_worker.send(Ask::Do(p));
    }

    pub fn wake_fd(&self) -> RawFd {
        self.wake.fd()
    }

    pub fn told(&self) -> Option<Told> {
        self.wake.drain();
        self.told.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_yes_is_yes() {
        assert!(super::allowed("yes"));
        for a in ["no", "na", "challenge", ""] {
            assert!(!super::allowed(a));
        }
    }
}
