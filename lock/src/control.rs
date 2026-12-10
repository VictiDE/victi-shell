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
// And its rule for a runtime directory of the user's alone.
#[path = "../../supervisor/src/rundir.rs"]
#[allow(dead_code)]
mod rundir;

use std::{
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};

/// The runtime directory, if it is the user's alone (mode 0700); said once
/// if it is not. Without it there is no socket: a name in a shared folder
/// could be another user's.
pub(crate) fn runtime_dir() -> Option<PathBuf> {
    match rundir::runtime_dir() {
        Ok(d) => Some(d),
        Err(why) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| eprintln!("victi-lock: {why}: no lock socket"));
            None
        }
    }
}

/// Where the daemon listens.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VICTI_LOCK_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(runtime_dir()?.join(format!("victi-lock-{}.sock", display::socket_display())))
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
    Some(runtime_dir()?.join(format!("victi-shell-{}.sock", display::socket_display())))
}

/// Tells the shell the session is locked (`session locked`: it forgets the
/// clipboard history, and its polkit dialog keeps out of sight). On a thread
/// of its own and with short timeouts, so a shell that is missing or slow
/// never holds the lock up; whatever goes wrong is left at that.
pub fn tell_shell_locked() -> Option<std::thread::JoinHandle<()>> {
    tell_shell("session locked\n")
}

/// Tells the shell the session was unlocked (`session unlocked`: its polkit
/// dialog may show again what waited while it was locked). The same way as
/// [`tell_shell_locked`]; only an unlock says it, never a lock that was
/// refused or lost (the session stays as locked as it was).
pub fn tell_shell_unlocked() -> Option<std::thread::JoinHandle<()>> {
    tell_shell("session unlocked\n")
}

fn tell_shell(line: &'static str) -> Option<std::thread::JoinHandle<()>> {
    let path = shell_socket()?;
    std::thread::Builder::new()
        .name("tell-shell".into())
        .spawn(move || {
            let Ok(mut s) = crate::sockpath::connect(&path) else {
                return;
            };
            let _ = s.set_write_timeout(Some(Duration::from_millis(500)));
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            if s.write_all(line.as_bytes()).is_ok() {
                let mut reply = String::new();
                let _ = BufReader::new(s).read_line(&mut reply);
            }
        })
        .ok()
}

/// How long a client may take to send its line.
const PATIENCE: Duration = Duration::from_secs(2);
/// Connections waiting for their line at once; more are closed.
const MAX_PENDING: usize = 16;
/// The longest order.
const MAX_LINE: usize = 64;

/// A connection whose line has not all come.
struct Pending {
    stream: UnixStream,
    line: Vec<u8>,
    since: std::time::Instant,
}

/// The daemon's end: a socket that is removed when it goes. Nothing on it
/// ever blocks the lock screen's loop: connections
/// are read without blocking, a line at a time, and one that says nothing
/// is let go after a while.
pub struct Control {
    listener: UnixListener,
    path: PathBuf,
    pending: Vec<Pending>,
    /// The lock on `owner_path`, held while the daemon listens (and while
    /// `drop` removes the socket).
    _owner: std::fs::File,
}

/// The file whose lock says who owns the socket at `path`: the socket's
/// name with `.lock` added, next to it. It stays when the daemon goes;
/// removing it would let two daemons each lock a file of that name.
fn owner_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

/// Takes the lock that makes this process the socket's owner, without
/// waiting; `None` if another process holds it.
fn own(path: &Path) -> Result<Option<std::fs::File>, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let lock = owner_path(path);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW)
        .open(&lock)
        .map_err(|e| format!("{}: {e}", lock.display()))?;
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    match std::io::Error::last_os_error() {
        e if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        e => Err(format!("{}: {e}", lock.display())),
    }
}

impl Control {
    /// Listens at `path`. A socket left by a daemon that died is replaced;
    /// a daemon already running is an error.
    ///
    /// Which daemon may replace the socket is decided by a lock on a file
    /// next to it (`owner_path`), held for the daemon's life. Without it two
    /// daemons starting at once could both find the old socket dead, and the
    /// second would remove the first's new socket and bind its own: two
    /// daemons, one of them unreachable, and its exit removing the other's
    /// socket. A socket that answers although its lock is free (a daemon
    /// from before the lock file) still means a daemon is running.
    pub fn bind(path: &Path) -> Result<Control, String> {
        let busy = || format!("another victi-lock is listening at {}", path.display());
        let owner = own(path)?.ok_or_else(busy)?;
        // However long the runtime directory (`sockpath`).
        let listener = match crate::sockpath::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if crate::sockpath::connect(path).is_ok() {
                    return Err(busy());
                }
                let _ = std::fs::remove_file(path);
                crate::sockpath::bind(path).map_err(|e| format!("{}: {e}", path.display()))?
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        Ok(Control {
            listener,
            path: path.to_owned(),
            pending: Vec::new(),
            _owner: owner,
        })
    }

    /// Readable when somebody connected, or a waiting connection wrote.
    pub fn fds(&self) -> Vec<RawFd> {
        std::iter::once(self.listener.as_raw_fd())
            .chain(self.pending.iter().map(|p| p.stream.as_raw_fd()))
            .collect()
    }

    /// The orders that came in; each with the stream to answer on. An order
    /// that is not understood is answered at once. Never blocks.
    pub fn accept(&mut self) -> Vec<UnixStream> {
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            if self.pending.len() >= MAX_PENDING {
                self.pending.remove(0);
            }
            self.pending.push(Pending {
                stream,
                line: Vec::new(),
                since: std::time::Instant::now(),
            });
        }
        let now = std::time::Instant::now();
        let mut locks = Vec::new();
        let mut kept = Vec::new();
        for mut p in std::mem::take(&mut self.pending) {
            let mut buf = [0u8; MAX_LINE];
            let ended = match (&p.stream).read(&mut buf) {
                Ok(0) => true,
                Ok(n) => {
                    p.line.extend_from_slice(&buf[..n]);
                    false
                }
                Err(e) => e.kind() != std::io::ErrorKind::WouldBlock,
            };
            if let Some(end) = p.line.iter().position(|b| *b == b'\n') {
                let line = String::from_utf8_lossy(&p.line[..end]).trim().to_owned();
                if line == "lock" {
                    locks.push(p.stream);
                } else if let Some(said) = test_order(&line) {
                    answer(&p.stream, &said);
                } else {
                    answer(&p.stream, &format!("error: unknown order '{line}'"));
                }
            } else if p.line.len() >= MAX_LINE {
                answer(&p.stream, "error: order too long");
            } else if !ended && now.duration_since(p.since) < PATIENCE {
                kept.push(p);
            }
        }
        self.pending = kept;
        locks
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The test build's orders (feature `test-auth`, never installed): `memory`
/// answers the daemon's memory by bucket, `trim` gives malloc's free memory
/// back first (`crate::memstats`), `turns` the lock screen's loop's turns
/// so far (`crate::app::TURNS`). Any other build has no other order.
#[cfg(feature = "test-auth")]
fn test_order(line: &str) -> Option<String> {
    match line {
        "memory" => Some(crate::memstats::report()),
        "turns" => Some(format!(
            "turns {}",
            crate::app::TURNS.load(std::sync::atomic::Ordering::Relaxed)
        )),
        "trim" => {
            crate::memstats::trim();
            Some(crate::memstats::report())
        }
        _ => None,
    }
}

#[cfg(not(feature = "test-auth"))]
fn test_order(_line: &str) -> Option<String> {
    None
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
    let stream = match crate::sockpath::connect(path) {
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

    /// Leaves at `path` what a daemon that died leaves: a socket file nobody
    /// listens on. Not by dropping a `UnixListener`: while another test of
    /// this process starts a program (rundir's test runs `true`, PAM's
    /// pam_unix its `unix_chkpwd` helper), the child holds a copy of every
    /// descriptor until it execs, and a listener dropped here in that time
    /// still takes connections through the copy (these two tests failed
    /// about one run in twenty that way, one in seven with the PAM test). A
    /// socket that was bound and never listened on refuses them, whoever
    /// holds a copy.
    fn stale_socket(path: &Path) {
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        // SAFETY: plain socket calls on a descriptor this function owns and
        // closes; the address is zeroed and the path fits with its NUL.
        unsafe {
            let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
            let mut addr: libc::sockaddr_un = std::mem::zeroed();
            addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
            assert!(bytes.len() < addr.sun_path.len(), "path too long");
            for (d, s) in addr.sun_path.iter_mut().zip(bytes) {
                *d = *s as libc::c_char;
            }
            let bound = libc::bind(
                fd,
                (&raw const addr).cast::<libc::sockaddr>(),
                std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t,
            );
            let why = std::io::Error::last_os_error();
            libc::close(fd);
            assert_eq!(bound, 0, "bind {}: {why}", path.display());
        }
        assert!(path.exists());
    }

    #[test]
    fn the_shell_is_told_when_the_session_locks_and_unlocks() {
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
        let told = tell_shell_unlocked().expect("a socket to tell");
        let (stream, _) = listener.accept().unwrap();
        let mut w = stream.try_clone().unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        assert_eq!(line, "session unlocked\n");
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
        stale_socket(&path);
        assert_eq!(ask(&path, Duration::from_millis(200)), Asked::NoDaemon);
    }

    #[test]
    fn a_lock_order_is_taken_and_answered() {
        let (_dir, path) = socket();
        let mut control = Control::bind(&path).unwrap();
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

    /// The daemon's socket in a runtime directory of 200 characters, past
    /// the 107 bytes a socket address holds: listened on, and a plain
    /// `victi-lock` reaches it (`sockpath`). Before, the daemon could not
    /// bind it and no key could lock the session through it.
    #[test]
    fn a_lock_order_reaches_a_daemon_in_a_long_runtime_directory() {
        let dir = tempfile::tempdir().unwrap();
        let mut long = dir.path().to_path_buf();
        while long.as_os_str().len() < 200 {
            long.push("a-rather-long-runtime-directory");
        }
        std::fs::create_dir_all(&long).unwrap();
        let path = long.join("victi-lock-wayland-1.sock");
        assert!(path.as_os_str().len() > crate::sockpath::MAX_PATH);
        let mut control = Control::bind(&path).unwrap();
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

    /// Silent connections never hold the loop up:
    /// sixteen of them, then a real order, all looked at without waiting.
    #[test]
    fn silent_connections_cost_nothing_and_are_let_go() {
        let (_dir, path) = socket();
        let mut control = Control::bind(&path).unwrap();
        let silent: Vec<UnixStream> = (0..20).map(|_| UnixStream::connect(&path).unwrap()).collect();
        let begun = std::time::Instant::now();
        assert!(control.accept().is_empty());
        assert!(
            begun.elapsed() < Duration::from_millis(50),
            "accept waited {:?}",
            begun.elapsed()
        );
        assert!(control.fds().len() <= 1 + MAX_PENDING);
        // A line that comes in pieces is put together.
        let mut slow = UnixStream::connect(&path).unwrap();
        slow.write_all(b"lo").unwrap();
        assert!(control.accept().is_empty());
        slow.write_all(b"ck\n").unwrap();
        let mut got = Vec::new();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while got.is_empty() && std::time::Instant::now() < end {
            got = control.accept();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got.len(), 1);
        // The silent ones are let go after their patience.
        std::thread::sleep(PATIENCE + Duration::from_millis(100));
        control.accept();
        assert_eq!(control.fds().len(), 1, "silent connections kept");
        let mut s = silent.into_iter().last().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut buf = [0u8; 8];
        assert_eq!(s.read(&mut buf).unwrap_or(0), 0, "closed");
    }

    #[test]
    fn a_dead_daemons_socket_is_replaced_and_a_live_one_is_not() {
        let (_dir, path) = socket();
        stale_socket(&path);
        let first = Control::bind(&path).expect("the stale socket is replaced");
        assert!(Control::bind(&path).is_err(), "a second daemon must not start");
        drop(first);
        assert!(!path.exists(), "the socket goes with the daemon");
    }

    /// Daemons starting at once over a dead daemon's socket: exactly one
    /// listens, and it is the one the socket file leads to. (Without the
    /// owner's lock, two could each find the old socket dead and the second
    /// remove the first's new one.)
    #[test]
    fn of_daemons_starting_at_once_one_listens_and_it_is_the_reachable_one() {
        for _ in 0..50 {
            let (_dir, path) = socket();
            stale_socket(&path);
            let start = std::sync::Arc::new(std::sync::Barrier::new(8));
            let tries: Vec<_> = (0..8)
                .map(|_| {
                    let (path, start) = (path.clone(), start.clone());
                    std::thread::spawn(move || {
                        start.wait();
                        Control::bind(&path).ok()
                    })
                })
                .collect();
            let mut won: Vec<Control> = tries.into_iter().filter_map(|t| t.join().unwrap()).collect();
            assert_eq!(won.len(), 1, "daemons listening");
            let mut control = won.pop().unwrap();
            let client = std::thread::spawn({
                let path = path.clone();
                move || ask(&path, Duration::from_secs(5))
            });
            let end = std::time::Instant::now() + Duration::from_secs(5);
            let mut got = Vec::new();
            while got.is_empty() && std::time::Instant::now() < end {
                got = control.accept();
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(got.len(), 1, "the socket file leads to the daemon that listens");
            answer(&got[0], "locked");
            assert_eq!(client.join().unwrap(), Asked::Answer("locked".into()));
        }
    }

    #[test]
    fn an_unknown_order_is_answered_and_not_taken() {
        let (_dir, path) = socket();
        let mut control = Control::bind(&path).unwrap();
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
