//! The connection to greetd, on a thread of its own.
//!
//! greetd answers each request only when PAM has moved on, and PAM can take
//! its time (pam_unix waits two seconds after a wrong password, a
//! fingerprint reader waits for a finger), so the screen never waits for it:
//! the loop hands an [`Order`] to [`Link::send`] and goes on drawing; the
//! worker writes it, reads the response and sends it back, writing a byte to
//! a pipe so the loop's poll wakes up. An answer is dropped (wiped) on the
//! worker as soon as it is written.

use std::{
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
    path::Path,
    sync::mpsc::{Receiver, Sender, channel},
};

use crate::{ipc, secret::Secret};

/// What to tell greetd.
pub enum Order {
    Create(String),
    /// The answer to the last question; `None` for an info or error message.
    Answer(Option<Secret>),
    Start {
        cmd: Vec<String>,
        env: Vec<String>,
    },
    Cancel,
}

impl std::fmt::Debug for Order {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // Never the user's name (a password typed into the name field by
            // mistake would be printed) nor an answer.
            Order::Create(_) => f.write_str("Create(..)"),
            Order::Answer(Some(_)) => f.write_str("Answer(..)"),
            Order::Answer(None) => f.write_str("Answer(None)"),
            Order::Start { cmd, env } => f.debug_struct("Start").field("cmd", cmd).field("env", env).finish(),
            Order::Cancel => f.write_str("Cancel"),
        }
    }
}

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Reply(ipc::Response),
    /// The connection is gone: greetd stopped, or sent something unreadable.
    Broken(String),
}

/// A pipe whose read end wakes a poll.
pub struct Wake {
    read: OwnedFd,
    write: OwnedFd,
}

impl Wake {
    pub fn new() -> std::io::Result<Self> {
        let mut fds = [0 as RawFd; 2];
        // SAFETY: a two-element array for pipe2.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: fresh descriptors from pipe2, owned here.
        let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        Ok(Self { read, write })
    }

    /// A writer for another thread.
    pub fn waker(&self) -> std::io::Result<OwnedFd> {
        self.write.try_clone()
    }

    pub fn fd(&self) -> RawFd {
        self.read.as_raw_fd()
    }

    /// Empties the pipe.
    pub fn drain(&self) {
        let mut buf = [0u8; 64];
        // SAFETY: reading into our buffer from our non-blocking pipe.
        while unsafe { libc::read(self.read.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
    }
}

/// Writes one byte to a waker.
pub fn wake(fd: &OwnedFd) {
    // SAFETY: one byte from a valid buffer to our pipe.
    unsafe { libc::write(fd.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
}

pub struct Link {
    to_worker: Sender<Order>,
    heard: Receiver<Heard>,
    wake: Wake,
}

impl Link {
    /// Connects to greetd's socket (`$GREETD_SOCK`).
    pub fn connect(path: &Path) -> std::io::Result<Self> {
        let stream = UnixStream::connect(path)?;
        Self::over(stream)
    }

    /// Talks over an open stream (tests hand it one end of a pair).
    pub fn over(stream: UnixStream) -> std::io::Result<Self> {
        let wake = Wake::new()?;
        let waker = wake.waker()?;
        let (to_worker, orders) = channel::<Order>();
        let (to_ui, heard) = channel();
        std::thread::Builder::new()
            .name("victi-greeter greetd".into())
            .spawn(move || {
                let mut stream = stream;
                while let Ok(order) = orders.recv() {
                    let written = match &order {
                        Order::Create(user) => ipc::create_session(&mut stream, user),
                        Order::Answer(answer) => ipc::answer(&mut stream, answer.as_ref().map(Secret::bytes)),
                        Order::Start { cmd, env } => ipc::start_session(&mut stream, cmd, env),
                        Order::Cancel => ipc::cancel_session(&mut stream),
                    };
                    drop(order);
                    let heard = match written.and_then(|()| ipc::read_response(&mut stream)) {
                        Ok(r) => Heard::Reply(r),
                        Err(e) => Heard::Broken(e.to_string()),
                    };
                    let broken = matches!(heard, Heard::Broken(_));
                    if to_ui.send(heard).is_err() {
                        return;
                    }
                    self::wake(&waker);
                    if broken {
                        return;
                    }
                }
            })?;
        Ok(Self { to_worker, heard, wake })
    }

    pub fn send(&self, order: Order) {
        let _ = self.to_worker.send(order);
    }

    /// The descriptor that becomes readable when something was heard.
    pub fn wake_fd(&self) -> RawFd {
        self.wake.fd()
    }

    /// What came back, if anything.
    pub fn heard(&self) -> Option<Heard> {
        self.wake.drain();
        self.heard.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(link: &Link) -> Heard {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(h) = link.heard() {
                return h;
            }
            assert!(Instant::now() < end, "nothing heard");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The other end speaks greetd's own codec.
    #[test]
    fn orders_go_out_and_replies_come_back() {
        use greetd_ipc::codec::SyncCodec;
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let link = Link::over(ours).unwrap();
        let server = std::thread::spawn(move || {
            let mut got = Vec::new();
            for reply in [
                greetd_ipc::Response::AuthMessage {
                    auth_message_type: greetd_ipc::AuthMessageType::Secret,
                    auth_message: "Password:".into(),
                },
                greetd_ipc::Response::Success,
                greetd_ipc::Response::Success,
            ] {
                let req = greetd_ipc::Request::read_from(&mut theirs).unwrap();
                got.push(format!("{req:?}"));
                reply.write_to(&mut theirs).unwrap();
            }
            got
        });
        link.send(Order::Create("alice".into()));
        assert!(matches!(wait(&link), Heard::Reply(ipc::Response::AuthMessage { .. })));
        let mut s = Secret::new();
        s.push_str("pw");
        link.send(Order::Answer(Some(s)));
        assert_eq!(wait(&link), Heard::Reply(ipc::Response::Success));
        link.send(Order::Start {
            cmd: vec!["x".into()],
            env: vec![],
        });
        assert_eq!(wait(&link), Heard::Reply(ipc::Response::Success));
        let got = server.join().unwrap();
        assert!(got[0].contains("alice"));
        assert!(got[1].contains("\"pw\""));
        assert!(got[2].contains("StartSession"));
    }

    #[test]
    fn a_closed_socket_is_broken() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let link = Link::over(ours).unwrap();
        drop(theirs);
        link.send(Order::Cancel);
        assert!(matches!(wait(&link), Heard::Broken(_)));
    }

    #[test]
    fn nothing_secret_in_debug_output() {
        let mut s = Secret::new();
        s.push_str("hunter2");
        assert_eq!(format!("{:?}", Order::Answer(Some(s))), "Answer(..)");
        assert_eq!(format!("{:?}", Order::Create("hunter2".into())), "Create(..)");
    }
}
