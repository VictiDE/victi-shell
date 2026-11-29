//! Checking passwords off the UI's thread.
//!
//! The UI hands a password to [`Checker::check`] and goes on drawing; a
//! worker thread asks the authenticator (PAM, or the test stand-in) and
//! sends the verdict back, writing a byte to a pipe so the UI's poll wakes.
//! The password is dropped (wiped) on the worker as soon as it is checked.

use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    sync::mpsc::{Receiver, Sender, channel},
};

use crate::{secret::Secret, state::Verdict};

/// Something that can say whether a password is right.
pub trait Authenticator: Send + 'static {
    fn check(&mut self, password: &Secret) -> Verdict;
}

/// PAM, with a service name and the user.
pub struct Pam {
    pub service: String,
    pub user: String,
}

impl Authenticator for Pam {
    fn check(&mut self, password: &Secret) -> Verdict {
        crate::pam::check(&self.service, &self.user, password)
    }
}

/// The test stand-in (feature `test-auth`): right is what
/// `VICTI_LOCK_TEST_PASSWORD` says, after a short wait like PAM's.
#[cfg(feature = "test-auth")]
pub struct TestAuth {
    pub expected: Secret,
}

#[cfg(feature = "test-auth")]
impl TestAuth {
    pub fn from_env() -> Option<Self> {
        let value = std::env::var("VICTI_LOCK_TEST_PASSWORD").ok()?;
        let mut expected = Secret::new();
        expected.push_str(&value);
        Some(Self { expected })
    }
}

#[cfg(feature = "test-auth")]
impl Authenticator for TestAuth {
    fn check(&mut self, password: &Secret) -> Verdict {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if password.bytes() == self.expected.bytes() {
            Verdict::Right
        } else {
            Verdict::Wrong
        }
    }
}

/// The worker and the way back from it.
pub struct Checker {
    to_worker: Sender<Secret>,
    verdicts: Receiver<Verdict>,
    wake_read: OwnedFd,
}

impl Checker {
    pub fn start(mut auth: Box<dyn Authenticator>) -> std::io::Result<Self> {
        let mut fds = [0 as RawFd; 2];
        // SAFETY: a two-element array for pipe2.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: fresh descriptors from pipe2, owned here.
        let (wake_read, wake_write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let (to_worker, passwords) = channel::<Secret>();
        let (to_ui, verdicts) = channel();
        std::thread::Builder::new()
            .name("victi-lock auth".into())
            .spawn(move || {
                while let Ok(password) = passwords.recv() {
                    let verdict = auth.check(&password);
                    drop(password);
                    if to_ui.send(verdict).is_err() {
                        return;
                    }
                    // SAFETY: one byte from a valid buffer to our pipe.
                    unsafe { libc::write(wake_write.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
                }
            })?;
        Ok(Self {
            to_worker,
            verdicts,
            wake_read,
        })
    }

    pub fn check(&self, password: Secret) {
        let _ = self.to_worker.send(password);
    }

    /// The descriptor that becomes readable when a verdict is waiting.
    pub fn wake_fd(&self) -> RawFd {
        self.wake_read.as_raw_fd()
    }

    /// A verdict, if one came.
    pub fn verdict(&self) -> Option<Verdict> {
        let mut byte = [0u8; 16];
        // SAFETY: reading into our buffer from our non-blocking pipe.
        unsafe { libc::read(self.wake_read.as_raw_fd(), byte.as_mut_ptr().cast(), byte.len()) };
        self.verdicts.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Fixed(&'static [u8]);
    impl Authenticator for Fixed {
        fn check(&mut self, password: &Secret) -> Verdict {
            std::thread::sleep(Duration::from_millis(50));
            if password.bytes() == self.0 {
                Verdict::Right
            } else {
                Verdict::Wrong
            }
        }
    }

    fn wait(checker: &Checker) -> Verdict {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = checker.verdict() {
                return v;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn verdicts_come_back_without_blocking_the_caller() {
        let checker = Checker::start(Box::new(Fixed(b"right"))).unwrap();
        let mut s = Secret::new();
        s.push_str("wrong");
        let sent = std::time::Instant::now();
        checker.check(s);
        assert!(sent.elapsed() < Duration::from_millis(40), "check blocked");
        assert_eq!(checker.verdict(), None);
        assert_eq!(wait(&checker), Verdict::Wrong);
        let mut s = Secret::new();
        s.push_str("right");
        checker.check(s);
        assert_eq!(wait(&checker), Verdict::Right);
    }

    /// The real PAM, with a password that is wrong on purpose: a service
    /// that runs pam_unix (`VICTI_LOCK_PAM_SERVICE`, default `vlock`, which
    /// Arch ships with pam_unix alone) must say it is wrong. Skipped where
    /// that service does not exist.
    #[test]
    fn pam_says_a_wrong_password_is_wrong() {
        let service = std::env::var("VICTI_LOCK_PAM_SERVICE").unwrap_or_else(|_| "vlock".to_owned());
        if !std::path::Path::new("/etc/pam.d").join(&service).exists() {
            eprintln!("skipped: no /etc/pam.d/{service}");
            return;
        }
        let user = crate::pam::user_name().expect("who am I");
        let mut s = Secret::new();
        s.push_str("victi-lock: certainly not the password");
        let started = std::time::Instant::now();
        let verdict = crate::pam::check(&service, &user, &s);
        eprintln!("PAM ({service}) said {verdict:?} after {:?}", started.elapsed());
        assert_eq!(verdict, Verdict::Wrong);
    }

    #[test]
    fn pam_with_a_service_that_does_not_exist_denies() {
        let user = crate::pam::user_name().expect("who am I");
        let mut s = Secret::new();
        s.push_str("anything");
        // Linux-PAM falls back to /etc/pam.d/other, which denies.
        let verdict = crate::pam::check("victi-lock-no-such-service", &user, &s);
        assert_ne!(verdict, Verdict::Right);
    }
}
