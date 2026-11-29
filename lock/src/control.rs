//! Telling a running `victi-lock --daemon` to lock now.
//!
//! The daemon listens on a Unix socket (`$XDG_RUNTIME_DIR/victi-lock-DISPLAY.sock`,
//! DISPLAY named as scaena names it, so two sessions in one runtime directory
//! each have their own daemon; or `$VICTI_LOCK_SOCKET`). A plain `victi-lock` (or `--lock-now`) first
//! tries it: one line, `lock`, and the daemon answers with one line once the
//! compositor has confirmed the lock (`locked`), or `refused`. If nobody
//! listens, the program asks the session launcher (`VICTI_SESSION_SOCKET`,
//! the same one line): under limen's launcher channel only a lock program
//! the launcher started may lock. With neither, it locks the session itself,
//! as it always did. So a key binding can run `victi-lock` whether or not
//! the daemon is up, and never starts a second program that fights the
//! daemon for the session lock.

// The supervisor's rule for the display, compiled in so there is one.
#[path = "../../supervisor/src/display.rs"]
mod display;

use std::{
    io::{BufRead, BufReader, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};

/// Where the daemon listens.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VICTI_LOCK_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    Some(PathBuf::from(dir).join(format!("victi-lock-{}.sock", display::socket_display())))
}

/// Where the session launcher takes requests (`VICTI_SESSION_SOCKET`, set
/// by `victi-session` for every part but its own lock programs): asked to
/// `lock`, it starts a lock program it trusts and answers `locked` once
/// that one says so.
pub fn launcher_socket() -> Option<PathBuf> {
    std::env::var_os("VICTI_SESSION_SOCKET")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// Where the shell's supervisor listens (`victi-shell msg`): the same rule
/// as its own `control.rs`.
fn shell_socket() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VICTI_SHELL_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    Some(PathBuf::from(dir).join(format!("victi-shell-{}.sock", display::socket_display())))
}

/// Tells the shell the session is locked (`session locked`: it forgets the
/// clipboard history). On a thread of its own and with short timeouts, so
/// a shell that is missing or slow never holds the lock up; whatever goes
/// wrong is left at that.
pub fn tell_shell_locked() -> Option<std::thread::JoinHandle<()>> {
    let path = shell_socket()?;
    std::thread::Builder::new()
        .name("tell-shell".into())
        .spawn(move || {
            let Ok(mut s) = UnixStream::connect(&path) else { return };
            let _ = s.set_write_timeout(Some(Duration::from_millis(500)));
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            if s.write_all(b"session locked\n").is_ok() {
                let mut reply = String::new();
                let _ = BufReader::new(s).read_line(&mut reply);
            }
        })
        .ok()
}

/// The daemon's end: a socket that is removed when it goes.
pub struct Control {
    listener: UnixListener,
    path: PathBuf,
}

impl Control {
    /// Listens at `path`. A socket left by a daemon that died is replaced;
    /// one that answers means a daemon is already running, which is an error.
    pub fn bind(path: &Path) -> Result<Control, String> {
        let listener = match UnixListener::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Err(format!("another victi-lock is listening at {}", path.display()));
                }
                let _ = std::fs::remove_file(path);
                UnixListener::bind(path).map_err(|e| format!("{}: {e}", path.display()))?
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        Ok(Control {
            listener,
            path: path.to_owned(),
        })
    }

    /// Readable when somebody connected.
    pub fn fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }

    /// The orders that came in; each with the stream to answer on. An order
    /// that is not understood is answered at once.
    pub fn accept(&self) -> Vec<UnixStream> {
        let mut locks = Vec::new();
        while let Ok((stream, _)) = self.listener.accept() {
            // The client writes its line at once; a silent one is let go
            // after a moment rather than holding the lock screen's loop.
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut line = String::new();
            let read = BufReader::new(&stream).read_line(&mut line);
            match (read, line.trim()) {
                (Ok(_), "lock") => locks.push(stream),
                (Ok(_), other) => {
                    let _ = (&stream).write_all(format!("error: unknown order '{other}'\n").as_bytes());
                }
                (Err(_), _) => {}
            }
        }
        locks
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Says one line to a client; a client that went away does not matter.
pub fn answer(stream: &UnixStream, line: &str) {
    let _ = (&*stream).write_all(format!("{line}\n").as_bytes());
}

/// What asking the daemon came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// Nobody listens: lock it yourself.
    NoDaemon,
    /// The daemon's answer: `locked`, `refused`, or an error.
    Answer(String),
    /// Somebody listens but did not answer in time (or the line broke).
    Failed(String),
}

/// Asks the daemon at `path` to lock, waiting at most `wait` for its answer.
pub fn ask(path: &Path, wait: Duration) -> Asked {
    let stream = match UnixStream::connect(path) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Asked::NoDaemon;
        }
        Err(e) => return Asked::Failed(e.to_string()),
    };
    let _ = stream.set_read_timeout(Some(wait));
    if let Err(e) = (&stream).write_all(b"lock\n") {
        return Asked::Failed(e.to_string());
    }
    let mut line = String::new();
    match BufReader::new(&stream).read_line(&mut line) {
        Ok(0) => Asked::Failed("the daemon closed the connection".into()),
        Ok(_) => Asked::Answer(line.trim().to_owned()),
        Err(e) => Asked::Failed(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock.sock");
        (dir, path)
    }

    #[test]
    fn the_shell_is_told_when_the_session_locks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shell.sock");
        let listener = UnixListener::bind(&path).unwrap();
        // SAFETY: only this test reads VICTI_SHELL_SOCKET.
        unsafe { std::env::set_var("VICTI_SHELL_SOCKET", &path) };
        let told = tell_shell_locked().expect("a socket to tell");
        let (stream, _) = listener.accept().unwrap();
        let mut w = stream.try_clone().unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        assert_eq!(line, "session locked\n");
        writeln!(w, "ok").unwrap();
        told.join().unwrap();
        // With nobody there it gives up quietly.
        drop(listener);
        let _ = std::fs::remove_file(&path);
        tell_shell_locked().unwrap().join().unwrap();
    }

    #[test]
    fn nobody_listening_means_lock_it_yourself() {
        let (_dir, path) = socket();
        assert_eq!(ask(&path, Duration::from_millis(200)), Asked::NoDaemon);
        // A socket file left behind by a dead daemon is the same.
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        assert_eq!(ask(&path, Duration::from_millis(200)), Asked::NoDaemon);
    }

    #[test]
    fn a_lock_order_is_taken_and_answered() {
        let (_dir, path) = socket();
        let control = Control::bind(&path).unwrap();
        let client = std::thread::spawn({
            let path = path.clone();
            move || ask(&path, Duration::from_secs(5))
        });
        let mut got = Vec::new();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while got.is_empty() && std::time::Instant::now() < end {
            got = control.accept();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got.len(), 1);
        answer(&got[0], "locked");
        assert_eq!(client.join().unwrap(), Asked::Answer("locked".into()));
    }

    #[test]
    fn a_dead_daemons_socket_is_replaced_and_a_live_one_is_not() {
        let (_dir, path) = socket();
        drop(UnixListener::bind(&path).unwrap());
        let first = Control::bind(&path).expect("the stale socket is replaced");
        assert!(Control::bind(&path).is_err(), "a second daemon must not start");
        drop(first);
        assert!(!path.exists(), "the socket goes with the daemon");
    }

    #[test]
    fn an_unknown_order_is_answered_and_not_taken() {
        let (_dir, path) = socket();
        let control = Control::bind(&path).unwrap();
        let mut stream = UnixStream::connect(&path).unwrap();
        stream.write_all(b"explode\n").unwrap();
        let mut got = Vec::new();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < end {
            got.extend(control.accept());
            if std::fs::metadata(&path).is_ok() && got.is_empty() {
                let mut line = String::new();
                stream.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
                if BufReader::new(&stream).read_line(&mut line).is_ok() && !line.is_empty() {
                    assert!(line.starts_with("error"), "{line}");
                    return;
                }
            }
        }
        panic!("no answer to an unknown order (locks: {})", got.len());
    }
}
