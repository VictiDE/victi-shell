//! victi-lock end to end, under a headless limen: lock, a wrong password
//! (the error is shown), the right one (unlocked, the session back), with
//! pictures; and the real PAM saying no, after which killing victi-lock
//! leaves the session locked.
//!
//! Built with the `test-auth` feature, which lets `VICTI_LOCK_TEST_PASSWORD`
//! stand in for PAM. Needs the programs it drives:
//!
//!     VICTI_LIMEN=.../limen VICTI_STUB_CLIENT=.../stub-client \
//!         cargo test --features test-auth --test e2e
//!
//! (from limen's `cargo build`). Without them the tests say so and pass.
//! Software Vulkan works (`VK_ICD_FILENAMES=.../lvp_icd.json`). Pictures go
//! to `target/e2e/`.

#[path = "skip/mod.rs"]
mod skip;
use std::{
    io::{BufRead, BufReader, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::{
            net::{UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

mod a11y;
mod faces;

use a11y::{Buses, bus_dir, remove_bus_dir, told};

const TIMEOUT: Duration = Duration::from_secs(90);
/// Test data, not anybody's password.
const PASSWORD: &str = "correct horse";
const SIZE: (u32, u32) = (1280, 720);

struct Proc {
    child: Child,
    lines: Arc<Mutex<Vec<String>>>,
    /// The lines of stdout with when they came.
    stamped: Arc<Mutex<Vec<(Instant, String)>>>,
    /// What it said on stderr.
    errors: Arc<Mutex<Vec<String>>>,
}

impl Proc {
    fn spawn(mut command: Command) -> Self {
        command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        Self::start(command)
    }

    fn start(mut command: Command) -> Self {
        let mut child = command.spawn().expect("spawning");
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let stamped = Arc::new(Mutex::new(Vec::new()));
        for (stream, sink, stamps) in [
            (
                Box::new(out) as Box<dyn std::io::Read + Send>,
                lines.clone(),
                Some(stamped.clone()),
            ),
            (Box::new(err), errors.clone(), None),
        ] {
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    if let Some(stamps) = &stamps {
                        stamps.lock().unwrap().push((Instant::now(), line.clone()));
                    }
                    sink.lock().unwrap().push(line);
                }
            });
        }
        Self {
            child,
            lines,
            stamped,
            errors,
        }
    }

    fn errors_have(&self, part: &str) -> bool {
        self.errors.lock().unwrap().iter().any(|l| l.contains(part))
    }

    fn has(&self, line: &str) -> bool {
        self.lines.lock().unwrap().iter().any(|l| l == line)
    }

    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().ok().flatten()
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if self.exited().is_none() {
            // SAFETY: a signal to our own child.
            unsafe { libc_kill(self.child.id() as i32, 15) };
            let deadline = Instant::now() + Duration::from_secs(3);
            while self.exited().is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            self.kill();
        }
    }
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
}

/// The programs, or `None` (the test is skipped).
fn programs() -> Option<(PathBuf, PathBuf)> {
    let limen = std::env::var_os("VICTI_LIMEN").map(PathBuf::from)?;
    let stub = std::env::var_os("VICTI_STUB_CLIENT").map(PathBuf::from)?;
    Some((limen, stub))
}

/// A session: headless limen with its debug socket, and a red window.
struct Session {
    dir: PathBuf,
    socket: PathBuf,
    debug: PathBuf,
    name: String,
    /// The launcher's end of limen's launcher channel, for sessions that
    /// have one ([`Session::start_with_channel`]).
    channel: Option<UnixStream>,
    // Clients before the compositor.
    _window: Proc,
    limen: Proc,
}

/// Lets a child keep `fd` across exec (in `pre_exec`).
fn inherit(command: &mut Command, fd: RawFd) {
    // SAFETY: only fcntl, which is async-signal-safe, between fork and exec.
    unsafe {
        command.pre_exec(move || {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// One message of limen's launcher channel: the role byte with one
/// descriptor (limen's `protocol::launcher::send_client`).
fn send_client(channel: &UnixStream, role: u8, fd: RawFd) {
    let byte = [role];
    let mut iov = libc::iovec {
        iov_base: byte.as_ptr() as *mut libc::c_void,
        iov_len: 1,
    };
    let mut control = [0u64; 4];
    // SAFETY: an all-zero msghdr is valid; the buffers outlive the call.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    // SAFETY: pure computations and writes into our control buffer.
    unsafe {
        msg.msg_controllen = libc::CMSG_SPACE(4) as _;
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(4) as _;
        std::ptr::write_unaligned(libc::CMSG_DATA(cmsg).cast::<RawFd>(), fd);
        assert_eq!(
            libc::sendmsg(channel.as_raw_fd(), &msg, 0),
            1,
            "sending over the channel"
        );
    }
}

impl Session {
    fn start(name: &str) -> Option<Self> {
        Self::start_opts(name, false, None)
    }

    /// A session whose limen has a launcher channel (`--launcher-fd`): only
    /// lock programs handed in over it may lock ([`Session::lock_handed`]).
    fn start_with_channel(name: &str) -> Option<Self> {
        Self::start_opts(name, true, None)
    }

    /// A session whose limen has this keyboard (`[input.keyboard]` of its
    /// `limen.toml`, in a directory of the test's).
    fn start_with_keyboard(name: &str, keyboard: &str) -> Option<Self> {
        Self::start_opts(name, false, Some(keyboard))
    }

    /// A session on these headless outputs (limen's `--outputs`).
    fn start_on(name: &str, outputs: &str) -> Option<Self> {
        Self::start_full(name, false, None, Some(outputs))
    }

    fn start_opts(name: &str, with_channel: bool, keyboard: Option<&str>) -> Option<Self> {
        Self::start_full(name, with_channel, keyboard, None)
    }

    fn start_full(name: &str, with_channel: bool, keyboard: Option<&str>, outputs: Option<&str>) -> Option<Self> {
        let Some((limen_bin, stub)) = programs() else {
            crate::skip::skipped(format_args!(
                "skipped: set VICTI_LIMEN and VICTI_STUB_CLIENT to limen's binaries"
            ));
            return None;
        };
        let dir = PathBuf::from(format!("/tmp/victi-lock-e2e-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("wayland");
        let debug = dir.join("debug");
        let mut limen = Command::new(limen_bin);
        limen.args(["--backend", "headless", "--fallback-placement"]);
        match outputs {
            Some(spec) => limen.arg("--outputs").arg(spec),
            None => limen.arg("--size").arg(format!("{}x{}", SIZE.0, SIZE.1)),
        };
        limen
            .arg("--socket")
            .arg(&socket)
            .arg("--debug-socket")
            .arg(&debug)
            .env("XDG_RUNTIME_DIR", &dir)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        if let Some(keyboard) = keyboard {
            let config = dir.join("limen-config");
            std::fs::create_dir_all(&config).unwrap();
            std::fs::write(
                config.join("limen.toml"),
                format!("version = 1\n\n[input.keyboard]\n{keyboard}\n"),
            )
            .unwrap();
            limen.arg("--config-dir").arg(&config);
        }
        let channel = with_channel.then(|| {
            let (ours, limens) = UnixStream::pair().unwrap();
            let fd = limens.as_raw_fd();
            limen.arg("--launcher-fd").arg(fd.to_string());
            inherit(&mut limen, fd);
            (ours, limens)
        });
        let limen = Proc::spawn(limen);
        // limen has its end now.
        let channel = channel.map(|(ours, _limens)| ours);
        let deadline = Instant::now() + TIMEOUT;
        while !limen.lines().iter().any(|l| l.starts_with("WAYLAND_DISPLAY=")) {
            assert!(Instant::now() < deadline, "limen did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut window = Command::new(stub);
        window
            .args(["--window", "red=ff0000"])
            .env("XDG_RUNTIME_DIR", &dir)
            .env("WAYLAND_DISPLAY", &socket);
        let session = Self {
            dir,
            socket,
            debug,
            name: name.to_owned(),
            channel,
            _window: Proc::spawn(window),
            limen,
        };
        session.wait("the window", |s| {
            s["settled"] == true && s["windows"][0]["visible"] == true
        });
        Some(session)
    }

    fn request(&self, line: &str) -> serde_json::Value {
        let mut stream = UnixStream::connect(&self.debug).expect("the debug socket");
        writeln!(stream, "{line}").unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        let value: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
        assert_eq!(value["ok"], true, "{line}: {reply}");
        value
    }

    fn state(&self) -> serde_json::Value {
        self.request("state")
    }

    fn wait(&self, what: &str, mut done: impl FnMut(&serde_json::Value) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let state = self.state();
            if done(&state) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {state}");
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Waits for the lock program's `locked`. On a timeout it says what the
    /// compositor saw too (limen's debug state: whether the session is
    /// locked per ext-session-lock, confirmed, its lock surfaces, and the
    /// clients), so a lock that never came is told from a `locked` line
    /// that was missed.
    fn wait_locked(&self, p: &Proc) {
        let deadline = Instant::now() + TIMEOUT;
        while !p.has("locked") {
            if Instant::now() >= deadline {
                let state = self.state();
                let said = p.lines();
                panic!(
                    "victi-lock never said \"locked\": {said:?} (stderr: {:?}); the compositor: {} \
                     (lock: {}; clients: {}); limen said: {:?}",
                    p.errors.lock().unwrap(),
                    if state["lock"]["locked"] == true {
                        "locked, the line was missed"
                    } else {
                        "NOT locked"
                    },
                    state["lock"],
                    state["clients"],
                    self.limen_said()
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The last lines limen said on stderr.
    fn limen_said(&self) -> Vec<String> {
        let errors = self.limen.errors.lock().unwrap();
        errors[errors.len().saturating_sub(30)..].to_vec()
    }

    /// Waits until nothing changes on screen for a while.
    fn quiet(&self) {
        let mut frames = -1;
        let mut since = Instant::now();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let state = self.state();
            let now = state["frames"].as_i64().unwrap_or(0);
            if now != frames || state["settled"] != true {
                frames = now;
                since = Instant::now();
            } else if since.elapsed() > Duration::from_millis(700) {
                return;
            }
            assert!(Instant::now() < deadline, "the screen never came to rest");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn key(&self, code: u32) {
        self.request(&format!("key {code} press"));
        self.request(&format!("key {code} release"));
    }

    fn type_text(&self, text: &str) {
        for c in text.chars() {
            self.key(keycode(c));
        }
    }

    /// The last frame, saved as `target/e2e/<name>-<label>.png`.
    fn picture(&self, label: &str) -> Picture {
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/e2e");
        std::fs::create_dir_all(&out).unwrap();
        let path = out.join(format!("{}-{label}.png", self.name));
        self.request(&format!("screenshot {}", path.display()));
        Picture::read(&path)
    }

    /// The last frame once `ready` holds for it (or the time is up): the
    /// screen can rest on the plain surface victi-lock shows before the
    /// scene's first frame, when the scene takes long to start (under load).
    fn picture_when(&self, label: &str, ready: impl Fn(&Picture) -> bool) -> Picture {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            self.quiet();
            let picture = self.picture(label);
            if ready(&picture) || Instant::now() > deadline {
                return picture;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn lock(&self, extra_env: &[(&str, &str)], args: &[&str]) -> Proc {
        Proc::spawn(self.lock_command(extra_env, args))
    }

    /// victi-lock with the session's display, and never the machine's
    /// buses: the system bus (logind's LockedHint and signals) and the
    /// session bus (assistive technologies) are ones that are not there
    /// unless the test names one.
    fn lock_command(&self, extra_env: &[(&str, &str)], args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_victi-lock"));
        command
            .arg("--scene")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("lock.scn"))
            .arg("--config-dir")
            .arg(self.dir.join("config"))
            .args(args)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("WAYLAND_DISPLAY", &self.socket)
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                format!("unix:path={}/no-system-bus", self.dir.display()),
            )
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/no-session-bus", self.dir.display()),
            )
            .env_remove("AT_SPI_BUS_ADDRESS")
            .env_remove("VICTI_LOCK_TEST_PASSWORD")
            .env_remove("VICTI_SESSION_SOCKET")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("XDG_SESSION_ID");
        for (k, v) in extra_env {
            command.env(k, v);
        }
        command
    }

    /// victi-lock as the session launcher starts it under the channel: a new
    /// connection, its other end handed to limen as the lock program's
    /// (role `l`), given as `WAYLAND_SOCKET`.
    fn lock_handed(&self, extra_env: &[(&str, &str)], args: &[&str]) -> Proc {
        let channel = self.channel.as_ref().expect("a session with a launcher channel");
        let (limens, theirs) = UnixStream::pair().unwrap();
        send_client(channel, b'l', limens.as_raw_fd());
        drop(limens);
        let fd = theirs.as_raw_fd();
        let mut command = self.lock_command(extra_env, args);
        command.env("WAYLAND_SOCKET", fd.to_string());
        inherit(&mut command, fd);
        let proc = Proc::spawn(command);
        drop(theirs);
        proc
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Picture {
    width: u32,
    rgba: Vec<u8>,
}

impl Picture {
    fn read(path: &Path) -> Self {
        let decoder = png::Decoder::new(BufReader::new(std::fs::File::open(path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        buf.truncate(info.buffer_size());
        Self {
            width: info.width,
            rgba: buf,
        }
    }

    fn count(&self, f: impl Fn([u8; 3]) -> bool) -> usize {
        self.rgba.chunks(4).filter(|p| f([p[0], p[1], p[2]])).count()
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }
}

/// The session's window colour.
fn is_session_red(p: [u8; 3]) -> bool {
    p[0] > 200 && p[1] < 40 && p[2] < 40
}

/// The lock's error colour (#ff8a80 in the dark scheme), loosely.
fn is_danger(p: [u8; 3]) -> bool {
    p[0] > 200 && (90..190).contains(&p[1]) && (80..180).contains(&p[2])
}

/// Linux key codes of the US layout.
fn keycode(c: char) -> u32 {
    const ROWS: [(&str, u32); 3] = [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
    if c == ' ' {
        return 57;
    }
    for (row, first) in ROWS {
        if let Some(i) = row.find(c) {
            return first + i as u32;
        }
    }
    panic!("no key for {c:?}");
}

const KEY_ENTER: u32 = 28;
const KEY_ESC: u32 = 1;
/// The key right of L on a US keyboard: `'`, a dead acute in US international.
const KEY_APOSTROPHE: u32 = 40;
const KEY_CAPSLOCK: u32 = 58;

/// limen's keyboard for the composed-text tests: US international (dead
/// keys), then Russian, Caps Lock going from one to the other.
const US_INTL_AND_RU: &str = "layout = \"us,ru\"\nvariant = \"intl,\"\noptions = \"grp:caps_toggle\"";
/// What the keys typed in the order below give (test data, nobody's password):
/// c a f, a dead acute and e, space, then the Russian layout's q and w.
const COMPOSED_PASSWORD: &str = "café йц";

/// Types [`COMPOSED_PASSWORD`] on [`US_INTL_AND_RU`] (from the US layout,
/// ending on the Russian one).
fn type_composed(session: &Session) {
    session.type_text("caf");
    session.key(KEY_APOSTROPHE);
    session.type_text("e ");
    session.key(KEY_CAPSLOCK);
    session.type_text("qw");
}

fn wait_line(p: &Proc, line: &str) {
    let deadline = Instant::now() + TIMEOUT;
    while !p.has(line) {
        assert!(
            Instant::now() < deadline,
            "victi-lock never said {line:?}: {:?} (stderr: {:?})",
            p.lines(),
            p.errors.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The password typed the moment the lock is confirmed, before the scene has
/// drawn a frame, is not lost: victi-lock commits a plain backdrop at once,
/// so limen gives its lock surface the keyboard (limen drops what is typed
/// while a lock surface has no buffer).
#[test]
fn keys_typed_right_after_locking_are_kept() {
    let Some(session) = Session::start("early") else {
        return;
    };
    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &["--lock-now"]);
    session.wait_locked(&lock);
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    let deadline = Instant::now() + TIMEOUT;
    while lock.exited().is_none() {
        assert!(Instant::now() < deadline, "victi-lock did not exit after unlocking");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Lock, a wrong password, the right one.
#[test]
fn lock_wrong_then_right_password() {
    let Some(session) = Session::start("password") else {
        return;
    };
    let before = session.picture("0-session");
    assert!(before.count(is_session_red) > 100_000, "the window is not on screen");

    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &["--lock-now"]);
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["confirmed"] == true && s["lock"]["surfaces"][0]["size"] == serde_json::json!([SIZE.0, SIZE.1])
    });
    // Not black: the lock's own backdrop and card are drawn (once its scene
    // has started and come in: on a busy machine the screen can rest on
    // the plain black surface a while first).
    wait_line(&lock, "shown");
    let drawn = |p: &Picture| p.count(|c| c != [0, 0, 0]) > (SIZE.0 * SIZE.1 / 2) as usize;
    let locked = session.picture_when("1-locked", drawn);
    assert_eq!(locked.count(is_session_red), 0, "the session shows through the lock");
    assert!(drawn(&locked), "the lock's backdrop is not drawn");
    assert_eq!(locked.count(is_danger), 0, "an error is shown before any try");

    // Something typed, then cleared with Escape: nothing to submit.
    session.type_text("abc");
    session.quiet();
    let typed = session.picture("2-typed");
    session.key(KEY_ESC);
    session.key(KEY_ENTER);
    session.quiet();
    assert!(!lock.has("checking"), "Enter on an empty field submitted");
    let cleared = session.picture("3-cleared");
    assert_ne!(typed.rgba, cleared.rgba, "the dots did not go with Escape");

    session.type_text("wrong");
    session.key(KEY_ENTER);
    wait_line(&lock, "failed 1");
    session.quiet();
    let wrong = session.picture("4-wrong");
    assert_eq!(wrong.count(is_session_red), 0);
    assert!(wrong.count(is_danger) > 200, "the error is not shown");
    assert!(session.state()["lock"]["locked"] == true);

    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        if let Some(s) = lock.exited() {
            break s;
        }
        assert!(Instant::now() < deadline, "victi-lock did not exit");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "victi-lock exited with {status}");
    session.wait("the session back", |s| {
        s["lock"]["locked"] == false && s["settled"] == true
    });
    let after = session.picture("5-unlocked");
    assert!(after.count(is_session_red) > 100_000, "the window did not come back");
    assert_eq!(after.pixel(640, 360), before.pixel(640, 360));
    // The password never reached the output.
    assert!(
        lock.lines()
            .iter()
            .all(|l| !l.contains(PASSWORD) && !l.contains("wrong"))
    );
}

/// The real PAM (service `vlock`, pam_unix alone, or `VICTI_LOCK_PAM_SERVICE`)
/// turns a wrong password down; victi-lock killed then leaves the session
/// locked and black.
#[test]
fn real_pam_says_no_and_a_dead_lock_stays_locked() {
    let service = std::env::var("VICTI_LOCK_PAM_SERVICE").unwrap_or_else(|_| "vlock".to_owned());
    if !Path::new("/etc/pam.d").join(&service).exists() {
        crate::skip::skipped(format_args!("skipped: no /etc/pam.d/{service}"));
        return;
    }
    let Some(session) = Session::start("pam") else {
        return;
    };
    let mut lock = session.lock(&[], &["--pam-service", &service]);
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text("not the password");
    session.key(KEY_ENTER);
    wait_line(&lock, "checking");
    // pam_unix waits about two seconds after a wrong password; the screen
    // keeps answering meanwhile (the debug socket is limen's, but the frames
    // are the lock's).
    wait_line(&lock, "failed 1");
    session.quiet();
    let wrong = session.picture("1-pam-wrong");
    assert!(wrong.count(is_danger) > 200, "the error is not shown");

    lock.kill();
    session.wait("the lock client gone", |s| {
        s["lock"]["client"] == false && s["settled"] == true
    });
    session.quiet();
    let dead = session.picture("2-lock-killed");
    assert!(
        session.state()["lock"]["locked"] == true,
        "killing the lock unlocked the session"
    );
    assert_eq!(dead.count(|p| p != [0, 0, 0]), 0, "not black after the lock died");

    // A new victi-lock takes over and is told `locked`.
    let mut again = session.lock(&[], &["--pam-service", &service]);
    session.wait_locked(&again);
    again.kill();
}

/// The shared settings reach the lock: light scheme, high contrast (a white
/// backdrop without the light, an opaque field), a bigger font (a bigger
/// field), reduced motion.
#[test]
fn settings_reach_the_lock() {
    let Some(session) = Session::start("settings") else {
        return;
    };
    std::fs::write(
        session.dir.join("config/victi.toml"),
        "version = 1\n[appearance]\nscheme = \"light\"\nhigh_contrast = true\nfont_size = 16\nreduced_motion = true\n",
    )
    .unwrap();
    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &[]);
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text("x");
    session.key(KEY_ENTER);
    wait_line(&lock, "failed 1");
    let picture = session.picture_when("1-high-contrast", |p| p.pixel(4, 4) == [255, 255, 255]);
    assert_eq!(
        picture.pixel(4, 4),
        [255, 255, 255],
        "the high-contrast backdrop is not white"
    );
    assert_eq!(picture.pixel(1270, 710), [255, 255, 255]);
    // No card: the password field (opaque, white in the light scheme, with
    // a full-strength border) is wider than at 11 pt: 312 * 16 / 11 = 454 px,
    // centred, below the middle.
    let edge = 640 - 454 / 2;
    let border = |x: u32| (360..560).any(|y| picture.pixel(x, y) != [255, 255, 255]);
    assert!(
        border(edge - 1) || border(edge) || border(edge + 1),
        "no field edge where a 16 pt field has one"
    );
    assert!(
        picture.count(|p| p[0] > 120 && p[1] < 30 && p[2] < 30) > 100,
        "the error is not shown"
    );
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    let _ = lock.exited();
}

fn wait_exit(p: &mut Proc) -> std::process::ExitStatus {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(s) = p.exited() {
            return s;
        }
        assert!(Instant::now() < deadline, "the program did not exit: {:?}", p.lines());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn count(p: &Proc, line: &str) -> usize {
    p.lines().iter().filter(|l| *l == line).count()
}

/// A plain `victi-lock` asks the running daemon to lock instead of starting
/// a second program that fights it for the session lock; asked again while
/// locked it answers at once; the daemon goes on after an unlock.
#[test]
fn a_running_daemon_is_asked_to_lock() {
    let Some(session) = Session::start("daemon") else {
        return;
    };
    let mut daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600"],
    );
    // Named after the session's display (WAYLAND_DISPLAY is `.../wayland`).
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    // Without a system bus the daemon says so, once, and goes on.
    wait_for("the system bus line", || {
        daemon.errors_have("no connection to the system bus")
    });

    let mut ask = session.lock(&[], &[]);
    assert!(
        wait_exit(&mut ask).success(),
        "asking the daemon failed: {:?}",
        ask.errors.lock().unwrap()
    );
    assert!(ask.has("locked (by the daemon)"), "{:?}", ask.lines());
    assert!(daemon.has("locked"), "the daemon did not lock: {:?}", daemon.lines());
    assert!(session.state()["lock"]["locked"] == true);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });

    // Again, locked: answered at once, and no second lock is taken.
    let mut again = session.lock(&[], &[]);
    assert!(wait_exit(&mut again).success());
    assert_eq!(
        count(&daemon, "locking"),
        1,
        "a second lock was started: {:?}",
        daemon.lines()
    );

    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&daemon, "unlocked");
    assert!(daemon.exited().is_none(), "the daemon went with the unlock");
    session.wait("the session back", |s| {
        s["lock"]["locked"] == false && s["settled"] == true
    });

    // And it locks again when asked again.
    let mut ask = session.lock(&[], &[]);
    assert!(wait_exit(&mut ask).success());
    wait_for("the second lock", || count(&daemon, "locked") == 2);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&daemon, "unlocked");
}

/// A person types the moment they see anything: the password typed as soon
/// as a running daemon answers that it locked (its scene not drawn yet, nor
/// its picture come in), then Enter, unlocks at the first try; three times,
/// the card let go of between locks (`--keep-warm 0`), so each lock's scene
/// starts from nothing. No key is lost, doubled or put out of order.
#[test]
fn keys_typed_the_moment_a_daemon_locks_unlock_at_the_first_try() {
    let Some(session) = Session::start("daemon-early") else {
        return;
    };
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", "0"],
    );
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    for n in 1..=3 {
        assert_eq!(ask_daemon(&socket), "locked", "lock {n}");
        session.type_text(PASSWORD);
        session.key(KEY_ENTER);
        wait_for("the unlock", || {
            count(&daemon, "unlocked") == n || daemon.has("failed 1")
        });
        assert!(
            !daemon.has("failed 1"),
            "lock {n}: the password typed at once was taken as wrong: {:?}",
            daemon.lines()
        );
        session.wait("the session back", |s| {
            s["lock"]["locked"] == false && s["settled"] == true
        });
    }
}

/// The names of the outputs limen has, and of those with a lock surface.
fn covered(session: &Session) -> (Vec<String>, Vec<String>) {
    let state = session.state();
    let names = |v: &serde_json::Value, key: &str| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|o| o[key].as_str().map(String::from)).collect())
            .unwrap_or_default()
    };
    (
        names(&state["outputs"], "name"),
        names(&state["lock"]["surfaces"], "output"),
    )
}

/// Locks through the daemon and waits until every output of limen has a
/// lock surface (limen gives a later monitor the registry name of one that
/// went: the daemon must not take it for the old one).
fn lock_every_output(session: &Session, daemon: &Proc, times: usize) {
    let mut ask = session.lock(&[], &[]);
    assert!(wait_exit(&mut ask).success(), "asking the daemon failed");
    wait_for("the daemon locked", || count(daemon, "locked") == times);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (outputs, surfaces) = covered(session);
        if outputs.iter().all(|o| surfaces.contains(o)) && !surfaces.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "locked with outputs {outputs:?} but lock surfaces only on {surfaces:?}: {:?}",
            daemon.lines()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Monitors unplugged and plugged in while the daemon waits between locks
/// (found in a soak run): every monitor there at the next lock gets a lock
/// surface, the new one that limen gives a gone one's registry name too,
/// and with only that one left the password still unlocks.
#[test]
fn monitors_that_change_while_the_daemon_waits_are_all_covered() {
    let Some(session) = Session::start("outputs") else {
        return;
    };
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600"],
    );
    wait_for("the daemon's socket", || {
        session.dir.join("victi-lock-wayland.sock").exists()
    });
    let x = SIZE.0;
    session.request(&format!("output-add 800x600+{x}+0:name=EXTRA-1"));
    // Locked and unlocked once with both: the daemon has seen EXTRA-1.
    lock_every_output(&session, &daemon, 1);
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_for("the first unlock", || count(&daemon, "unlocked") == 1);

    // While it waits: EXTRA-1 goes, EXTRA-2 comes (with EXTRA-1's registry
    // name, as limen hands them out).
    session.request("output-remove EXTRA-1");
    std::thread::sleep(Duration::from_millis(300));
    session.request(&format!("output-add 1024x768+{x}+0:name=EXTRA-2"));
    std::thread::sleep(Duration::from_millis(300));
    lock_every_output(&session, &daemon, 2);
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_for("the second unlock", || count(&daemon, "unlocked") == 2);

    // While it waits, the first monitor goes: EXTRA-2 is the only one left,
    // and its lock surface takes the password.
    session.request("output-remove HEADLESS-1");
    std::thread::sleep(Duration::from_millis(300));
    lock_every_output(&session, &daemon, 3);
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_for("the unlock on the one monitor left", || count(&daemon, "unlocked") == 3);
    session.wait("the session back", |s| s["lock"]["locked"] == false);
    assert!(!daemon.errors_have("panicked"), "{:?}", daemon.errors.lock().unwrap());
}

/// A private bus standing in for the system bus, with `fake_logind.py` on it.
struct FakeLogind {
    _bus: Proc,
    proc: Proc,
    address: String,
}

impl FakeLogind {
    fn start(session: &Session) -> Self {
        let address = format!("unix:path={}/system-bus", session.dir.display());
        let mut bus = Command::new("dbus-daemon");
        bus.args(["--session", "--nofork", "--nopidfile", &format!("--address={address}")])
            .env("XDG_RUNTIME_DIR", &session.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let bus = Proc::start(bus);
        wait_for("the private bus", || session.dir.join("system-bus").exists());
        let mut logind = Command::new("python3");
        logind
            .args([
                "-I",
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fake_logind.py")
                    .to_str()
                    .unwrap(),
                &address,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let logind = Proc::start(logind);
        wait_line(&logind, "ready");
        Self {
            _bus: bus,
            proc: logind,
            address,
        }
    }

    fn order(&mut self, word: &str) {
        let stdin = self.proc.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{word}").unwrap();
        stdin.flush().unwrap();
    }
}

/// logind's side of the lock: the hint is set once the compositor confirmed
/// the lock and cleared after the unlock; `loginctl lock-session` (the
/// session's `Lock`) makes the daemon lock; `loginctl unlock-session`
/// (`Unlock`) is ignored: only the password unlocks.
#[test]
fn logind_hears_the_lock_and_cannot_unlock_it() {
    if !dbus_tools() {
        crate::skip::skipped(format_args!("skipped: needs dbus-daemon and python3 with dbus and gi"));
        return;
    }
    let Some(session) = Session::start("logind") else {
        return;
    };
    let mut logind = FakeLogind::start(&session);
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", &logind.address),
            ("XDG_SESSION_ID", "c7"),
        ],
        &["--daemon", "--idle-after", "3600", "--no-lock-before-sleep"],
    );
    // The daemon found its session (by XDG_SESSION_ID) and listens.
    wait_line(&logind.proc, "session c7");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!daemon.has("locking"));

    logind.order("lock-session");
    session.wait_locked(&daemon);
    wait_line(&logind.proc, "hint true");
    assert!(daemon.errors_have("logind asked to lock"));
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    assert!(!logind.proc.has("hint false"));

    // Unlock by D-Bus: ignored, and said so.
    logind.order("unlock-session");
    wait_for("the word about the ignored unlock", || {
        daemon.errors_have("ignored, only the password unlocks")
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        session.state()["lock"]["locked"] == true,
        "an Unlock signal unlocked the session"
    );
    assert!(!daemon.has("unlocked"));
    assert!(!logind.proc.has("hint false"));

    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&daemon, "unlocked");
    wait_line(&logind.proc, "hint false");
    let lines = logind.proc.lines();
    let at = |l: &str| lines.iter().position(|x| x == l).unwrap();
    assert!(at("hint true") < at("hint false"), "{lines:?}");

    // A one-shot lock without XDG_SESSION_ID (and no daemon to ask): its
    // session by its pid, the hint set and cleared before it exits.
    drop(daemon);
    let mut once = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", &logind.address),
        ],
        &["--lock-now"],
    );
    session.wait_locked(&once);
    wait_for("the second hint", || count(&logind.proc, "hint true") == 2);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0 && s["lock"]["client"] == true
    });
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    assert!(wait_exit(&mut once).success());
    // Sent before it exited.
    wait_for("the second clearing", || count(&logind.proc, "hint false") == 2);
    assert!(logind.proc.has("session-by-pid"));
    logind.order("quit");
}

/// Without a system bus the hint cannot be set: said once, and the lock
/// works all the same.
#[test]
fn without_logind_the_lock_still_locks_and_says_so_once() {
    let Some(session) = Session::start("nologind") else {
        return;
    };
    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &["--lock-now"]);
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    assert!(wait_exit(&mut lock).success());
    let said = lock
        .errors
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("cannot set logind's LockedHint"))
        .count();
    assert_eq!(said, 1, "{:?}", lock.errors.lock().unwrap());
}

/// A stand-in for the session launcher's request socket: answers each
/// `lock` with `answer`; counts the requests.
fn fake_launcher(dir: &Path, answer: &'static str) -> (PathBuf, Arc<Mutex<usize>>) {
    let path = dir.join("victi-session-test.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let asked = Arc::new(Mutex::new(0));
    let count = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            if line.trim() == "lock" {
                *count.lock().unwrap() += 1;
            }
            let _ = (&stream).write_all(format!("{answer}\n").as_bytes());
        }
    });
    (path, asked)
}

/// A plain `victi-lock` with no daemon asks the session launcher, which
/// locks with a program of its own: this one does not lock.
#[test]
fn with_no_daemon_a_plain_lock_asks_the_session_launcher() {
    let Some(session) = Session::start("launcher") else {
        return;
    };
    let (socket, asked) = fake_launcher(&session.dir, "locked");
    let socket = socket.to_str().unwrap().to_owned();
    let mut plain = session.lock(&[("VICTI_SESSION_SOCKET", &socket)], &[]);
    assert!(wait_exit(&mut plain).success(), "{:?}", plain.errors.lock().unwrap());
    assert!(plain.has("locked (by the session)"), "{:?}", plain.lines());
    assert_eq!(*asked.lock().unwrap(), 1);
    assert!(!plain.has("locking"), "it locked by itself");
    assert!(session.state()["lock"]["locked"] == false);

    // The launcher's own lock program (handed WAYLAND_SOCKET) asks nobody;
    // here, without a channel, the variable names nothing it can use, so
    // it fails to connect rather than ask.
    let mut handed = session.lock(&[("VICTI_SESSION_SOCKET", &socket), ("WAYLAND_SOCKET", "99")], &[]);
    assert!(!wait_exit(&mut handed).success());
    assert_eq!(
        *asked.lock().unwrap(),
        1,
        "the launcher's own lock program asked the launcher"
    );
}

/// Under limen's launcher channel: a plain `victi-lock` that nobody helps
/// cannot lock, and says why; one the session launcher refuses neither;
/// the lock program handed in over the channel locks and unlocks.
#[test]
fn under_the_launcher_channel_only_the_handed_lock_program_locks() {
    let Some(session) = Session::start_with_channel("channel") else {
        return;
    };
    let mut plain = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &[]);
    assert!(!wait_exit(&mut plain).success());
    assert!(
        plain.errors_have("only the session's own lock program"),
        "{:?}",
        plain.errors.lock().unwrap()
    );
    assert!(plain.errors_have("VICTI_SESSION_SOCKET is not set"));
    assert!(session.state()["lock"]["locked"] == false);

    let (socket, asked) = fake_launcher(&session.dir, "error: this session has no lock program");
    let socket = socket.to_str().unwrap().to_owned();
    let mut refused = session.lock(&[("VICTI_SESSION_SOCKET", &socket)], &[]);
    assert!(!wait_exit(&mut refused).success());
    assert_eq!(*asked.lock().unwrap(), 1);
    assert!(
        refused
            .errors_have("the session launcher could not help: it answered 'error: this session has no lock program'"),
        "{:?}",
        refused.errors.lock().unwrap()
    );
    assert!(session.state()["lock"]["locked"] == false);

    let mut trusted = session.lock_handed(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &["--lock-now"]);
    session.wait_locked(&trusted);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["locked"] == true && s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&trusted, "unlocked");
    assert!(wait_exit(&mut trusted).success());
    session.wait("the session back", |s| s["lock"]["locked"] == false);
}

/// Whether the private system bus the sleep test needs can be made here.
fn dbus_tools() -> bool {
    let ok = |c: &mut Command| {
        c.stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    ok(Command::new("dbus-daemon").arg("--version")) && ok(Command::new("python3").args(["-c", "import dbus, gi"]))
}

/// Locking before sleep: the daemon holds logind's delay inhibitor, locks on
/// `PrepareForSleep(true)`, lets go of the inhibitor only once the
/// compositor confirmed the lock, and takes a new one after the resume. A
/// fake logind on a private bus stands in for the real one.
#[test]
fn the_screen_locks_before_sleep_and_the_inhibitor_goes_after() {
    if !dbus_tools() {
        crate::skip::skipped(format_args!("skipped: needs dbus-daemon and python3 with dbus and gi"));
        return;
    }
    let Some(session) = Session::start("sleep") else {
        return;
    };
    let FakeLogind {
        _bus,
        proc: mut logind,
        address,
    } = FakeLogind::start(&session);

    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", &address),
        ],
        &["--daemon", "--idle-after", "3600", "--lock-before-sleep"],
    );
    wait_for("the inhibitor, or a word from the daemon about it", || {
        logind.has("inhibit") || daemon.errors_have("lock before sleep")
    });
    assert!(
        logind.has("inhibit"),
        "no inhibitor taken; the daemon said {:?}, logind {:?} {:?}",
        daemon.errors.lock().unwrap(),
        logind.lines(),
        logind.errors.lock().unwrap()
    );
    assert!(!logind.has("released") && !daemon.has("locking"));

    let order = |logind: &mut Proc, word: &str| {
        let stdin = logind.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{word}").unwrap();
        stdin.flush().unwrap();
    };
    order(&mut logind, "sleep");
    session.wait_locked(&daemon);
    wait_line(&logind, "released");
    assert!(daemon.errors_have("going to sleep: locking first"));
    let lines = daemon.lines();
    assert!(
        lines.iter().position(|l| l == "locking") < lines.iter().position(|l| l == "locked"),
        "{lines:?}"
    );
    assert!(session.state()["lock"]["locked"] == true);

    // Awake again: a new inhibitor for the next sleep.
    order(&mut logind, "resume");
    wait_for("a second inhibitor", || count(&logind, "inhibit") == 2);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&daemon, "unlocked");
    // Unlocked and asleep again: the screen locks again, the inhibitor goes again.
    order(&mut logind, "sleep");
    wait_for("the second lock", || count(&daemon, "locked") == 2);
    wait_for("the second release", || count(&logind, "released") == 2);
    order(&mut logind, "quit");
}

/// The lock in each scheme, for people to look at (`target/e2e/schemes-*.png`)
/// and for the backdrop to be what the scheme says: dark, light, and high
/// contrast (black).
#[test]
fn the_lock_in_each_scheme() {
    let Some(session) = Session::start("schemes") else {
        return;
    };
    let cases = [
        ("dark", "version = 1\n[appearance]\nscheme = \"dark\"\n"),
        ("light", "version = 1\n[appearance]\nscheme = \"light\"\n"),
        (
            "contrast",
            "version = 1\n[appearance]\nscheme = \"dark\"\nhigh_contrast = true\n",
        ),
    ];
    for (name, toml) in cases {
        std::fs::write(session.dir.join("config/victi.toml"), toml).unwrap();
        let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &[]);
        session.wait_locked(&lock);
        session.wait("the lock surface drawn", |s| {
            s["lock"]["surfaces"][0]["size"][0] == SIZE.0
        });
        // The plain surface is black, as the dark backdrop nearly is.
        let picture = session.picture_when(name, |p| name != "light" || p.pixel(8, 8) != [0, 0, 0]);
        let corner = picture.pixel(8, 8);
        match name {
            "dark" => assert!(corner.iter().all(|c| *c < 40), "the dark backdrop is {corner:?}"),
            "light" => assert!(corner.iter().all(|c| *c > 180), "the light backdrop is {corner:?}"),
            _ => assert_eq!(corner, [0, 0, 0], "the high-contrast backdrop"),
        }
        session.type_text(PASSWORD);
        session.key(KEY_ENTER);
        wait_line(&lock, "unlocked");
        assert!(wait_exit(&mut lock).success());
        session.wait("the session back", |s| {
            s["lock"]["locked"] == false && s["settled"] == true
        });
    }
}

/// Composed text reaches the password: on limen's US international layout a
/// dead acute and an e type one é, and after Caps Lock (the layout switch)
/// the Russian layout's letters are typed; the password made so unlocks.
/// Keys turned into text without composing (`cafe` with a stray nothing for
/// the dead key, or Latin letters for the Russian ones) would be wrong.
#[test]
fn a_dead_key_and_a_non_latin_layout_type_into_the_password() {
    let Some(session) = Session::start_with_keyboard("composed", US_INTL_AND_RU) else {
        return;
    };
    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", COMPOSED_PASSWORD)], &["--lock-now"]);
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    // The same letters without the dead key: wrong.
    session.type_text("cafe ");
    session.key(KEY_CAPSLOCK);
    session.type_text("qw");
    session.key(KEY_CAPSLOCK);
    session.key(KEY_ENTER);
    wait_line(&lock, "failed 1");
    // Composed: right.
    type_composed(&session);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    assert!(wait_exit(&mut lock).success());
    assert!(
        lock.lines()
            .iter()
            .chain(lock.errors.lock().unwrap().iter())
            .all(|l| !l.contains("caf") && !l.contains('й'))
    );
}

/// The lock screen is read by a screen reader: one window of victi-lock's,
/// the dialog "Lock screen", with the password field named and focused (the
/// keys go there, so a screen reader says "password"), the user, the
/// hints, the layout in use and what went wrong; never anything typed, not
/// even how much (the tree is the same before and after typing), and nothing
/// of the session under the lock (victi-lock has no other window, and its
/// tree is its own scene). Skipped without AT-SPI's tools.
#[test]
fn the_lock_is_read_over_at_spi_and_tells_nothing_typed() {
    let dir = bus_dir("atspi");
    let Some(buses) = Buses::start(&dir) else {
        remove_bus_dir(&dir);
        crate::skip::skipped(format_args!("{}", a11y::SKIPPED));
        return;
    };
    let Some(session) = Session::start_with_keyboard("atspi", US_INTL_AND_RU) else {
        drop(buses);
        remove_bus_dir(&dir);
        return;
    };
    let address = buses.address.clone();
    let mut lock = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SESSION_BUS_ADDRESS", &address),
        ],
        &["--lock-now"],
    );
    session.wait_locked(&lock);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    session.quiet();

    let deadline = Instant::now() + TIMEOUT;
    let mut windows = buses.windows(&dir, "victi-lock");
    while windows.is_empty() {
        assert!(
            Instant::now() < deadline,
            "the lock is not on the bus: {:?}",
            lock.errors.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(200));
        windows = buses.windows(&dir, "victi-lock");
    }
    assert_eq!(windows, ["Lock screen"], "victi-lock's windows on the bus");

    let has = |nodes: &[serde_json::Value], what: &str| serde_json::to_string(nodes).unwrap().contains(what);
    let focused = |n: &serde_json::Value| n["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "focused"));
    let field_focused = |nodes: &[serde_json::Value]| {
        nodes
            .iter()
            .any(|n| n["name"].as_str().is_some_and(|n| n.starts_with("Password")) && focused(n))
    };
    let before = buses.tree_until(&dir, "Lock screen", |n| {
        has(n, "Password") && has(n, "Enter unlocks") && has(n, "English (US") && field_focused(n)
    });
    for n in &before {
        println!(
            "{}{} «{}» {}",
            "  ".repeat(n["depth"].as_u64().unwrap_or(0) as usize),
            n["role"].as_str().unwrap_or(""),
            n["name"].as_str().unwrap_or(""),
            n
        );
    }
    assert_eq!(before[0]["role"], "dialog", "{before:?}");
    // The field: named, with the layout in use (there are two).
    let field = before
        .iter()
        .find(|n| n["name"].as_str().is_some_and(|n| n.starts_with("Password")))
        .expect("the field is not named");
    assert!(
        field["name"].as_str().unwrap().starts_with("Password, English (US"),
        "{field}"
    );
    // Focused, and nothing else is.
    assert!(focused(field), "the field is not focused: {field}");
    let others: Vec<_> = before.iter().filter(|n| focused(n) && n != &field).collect();
    assert!(others.is_empty(), "something else is focused: {others:?}");
    assert!(has(&before, "Enter unlocks"), "the hint is not told: {before:?}");
    assert!(has(&before, "English (US"), "the layout is not told: {before:?}");
    let user = Command::new("id").arg("-un").output().unwrap();
    let user = String::from_utf8_lossy(&user.stdout).trim().to_owned();
    assert!(has(&before, &format!("\"{user}\"")), "the user is not told: {before:?}");

    // Typed: nothing of it is told, not even that something is.
    session.type_text("hunter");
    session.quiet();
    std::thread::sleep(Duration::from_millis(1500));
    let after = buses.tree_until(&dir, "Lock screen", |n| has(n, "Password"));
    assert!(!has(&after, "hunter"), "what was typed is told: {after:?}");
    assert_eq!(told(&before), told(&after), "typing changed what is told");

    // The other layout, and a wrong password: told.
    session.key(KEY_CAPSLOCK);
    buses.tree_until(&dir, "Lock screen", |n| has(n, "Russian"));
    session.key(KEY_CAPSLOCK);
    session.key(KEY_ENTER);
    wait_line(&lock, "failed 1");
    let wrong = buses.tree_until(&dir, "Lock screen", |n| has(n, "Wrong password"));
    assert!(has(&wrong, "Wrong password"), "the failure is not told: {wrong:?}");
    assert!(field_focused(&wrong), "the field lost the focus: {wrong:?}");
    // Still the lock's own window only: nothing of the session under it.
    assert_eq!(buses.windows(&dir, "victi-lock"), ["Lock screen"]);
    assert!(!has(&wrong, "hunter"), "{wrong:?}");

    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    assert!(wait_exit(&mut lock).success());
    drop(session);
    drop(buses);
    remove_bus_dir(&dir);
}

/// One `lock` on the daemon's socket, and its answer (`locked` once the
/// compositor has confirmed the lock).
fn ask_daemon(socket: &Path) -> String {
    ask_daemon_line(socket, "lock")
}

/// One line on the daemon's socket, and its answer.
fn ask_daemon_line(socket: &Path, line: &str) -> String {
    let mut stream = UnixStream::connect(socket).expect("the daemon's socket");
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    writeln!(stream, "{line}").unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).unwrap();
    answer.trim().to_owned()
}

/// The client of process `pid` in limen's debug state (`clients`: every
/// client's live objects, in all and by interface, the ten with the most).
fn client_of(session: &Session, pid: u32) -> serde_json::Value {
    let state = session.state();
    state["clients"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["pid"] == pid))
        .cloned()
        .unwrap_or_else(|| panic!("no client of pid {pid}: {}", state["clients"]))
}

/// How many `wl_registry` objects a client has. limen lists its ten
/// interfaces with the most objects: a registry not among them has at
/// most as many as the last of them, so the count is known when that is
/// one (every client has at least the registry its globals came from).
fn registries(client: &serde_json::Value) -> u64 {
    let interfaces = client["interfaces"].as_array().expect("interfaces");
    if let Some(n) = interfaces.iter().find(|i| i[0] == "wl_registry") {
        return n[1].as_u64().unwrap();
    }
    let least = interfaces.iter().filter_map(|i| i[1].as_u64()).min().unwrap_or(0);
    assert_eq!(
        least, 1,
        "wl_registry is not among the ten listed, and they do not tell how many there are: {client}"
    );
    1
}

/// One lock's numbers, read after its unlock.
struct Cycle {
    /// Asked → `locked`, asked → `shown`.
    locked: Duration,
    shown: Duration,
    /// The daemon's objects in limen, its registries, its interfaces with
    /// the most objects.
    objects: u64,
    registries: u64,
    interfaces: String,
    /// Its resident memory and the anonymous part of it (kB), and its
    /// threads (/proc/PID/status).
    rss: u64,
    anon: u64,
    threads: u64,
    /// What the daemon says of its memory (`memory` on its socket, the test
    /// build's; `src/memstats.rs`): PSS, the code lavapipe's LLVM made, malloc's
    /// arenas, the memfds mapped, its descriptors.
    memory: serde_json::Value,
}

/// A process's resident memory and the anonymous part of it in kB, and its
/// threads (/proc/PID/status).
fn memory_of(pid: u32) -> (u64, u64, u64) {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("RssAnon:"), field("Threads:"))
}

/// How many locks a test of many locks makes: `default`, or
/// `VICTI_LOCK_E2E_LOCKS` (200 for the soak in lock/README.md, "Memory
/// between locks").
fn locks_wanted(default: usize) -> usize {
    std::env::var("VICTI_LOCK_E2E_LOCKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The daemon's objects once its teardown after an unlock is over: read
/// until two readings 300 ms apart agree, for up to 5 s. Read once 300 ms
/// after `unlocked`, a machine loaded by other tests (load 30) caught it
/// halfway: 30 locks read 21 30 21 30 21 30 30 30 29 21 30 20 … 21 21, with
/// scaena as it is and as it was before 2026-12-03 alike, each lock back
/// to 20 or 21 after (a lock that kept what it made would stay above). The
/// 8 to 10 more were the lock face still there: its
/// `ext_session_lock_surface_v1`, two `wl_surface`s, four `wl_buffer`s and
/// up to two frame `wl_callback`s; the 21st, a second
/// `ext_idle_notification_v1`, is the wait for the next lock, asked for
/// once the unlock is over. Objects a lock keeps stay for good, and still
/// differ.
///
/// With `want` (the first lock's count), read until the count is that one
/// for up to 10 s: under a load of 18 the daemon had not yet made its
/// idle-after notification again (`wait_trigger`) at two readings 300 ms
/// apart (20 objects, the first 21). A count that stays apart from it is
/// still what is said.
fn settled_client(session: &Session, pid: u32, want: Option<&serde_json::Value>) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(if want.is_some() { 10 } else { 5 });
    std::thread::sleep(Duration::from_millis(300));
    let first = client_of(session, pid);
    let mut client = first.clone();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let again = client_of(session, pid);
        let settled = match want {
            Some(want) => again["objects"] == *want,
            None => again["objects"] == client["objects"],
        };
        if settled || Instant::now() > deadline {
            if again["objects"] != first["objects"] {
                println!(
                    "after the unlock, 300 ms: {} objects {}; then {} objects {}",
                    first["objects"], first["interfaces"], again["objects"], again["interfaces"]
                );
            }
            return again;
        }
        client = again;
    }
}

/// Locks through the daemon's socket `times` times, each unlocked with the
/// password: what each lock took (asked → `locked`, asked → `shown`) and
/// the daemon's objects in limen after each unlock. With `also`, that line
/// of the daemon's too before the unlock (`face shown`).
fn lock_cycles(session: &Session, daemon: &Proc, socket: &Path, times: usize, also: Option<&str>) -> Vec<Cycle> {
    lock_cycles_after(session, daemon, socket, times, also, Duration::ZERO)
}

/// [`lock_cycles`], each lock's numbers read `pause` after its unlock (past
/// `--keep-warm`: once the timer let go of the card).
fn lock_cycles_after(
    session: &Session,
    daemon: &Proc,
    socket: &Path,
    times: usize,
    also: Option<&str>,
    pause: Duration,
) -> Vec<Cycle> {
    let pid = daemon.child.id();
    let mut out = Vec::new();
    for i in 0..times {
        let asked = Instant::now();
        let answer = ask_daemon(socket);
        let locked = asked.elapsed();
        assert_eq!(answer, "locked", "lock {i}: {:?}", daemon.errors.lock().unwrap());
        wait_for("the lock's picture", || count(daemon, "shown") == i + 1);
        let shown = daemon
            .stamped
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, l)| l == "shown")
            .nth(i)
            .map(|(t, _)| t.saturating_duration_since(asked))
            .unwrap();
        session.wait("the lock surface drawn", |s| {
            s["lock"]["surfaces"][0]["size"][0] == SIZE.0
        });
        if let Some(line) = also {
            wait_for(line, || count(daemon, line) == i + 1);
        }
        session.type_text(PASSWORD);
        session.key(KEY_ENTER);
        wait_for("the unlock", || count(daemon, "unlocked") == i + 1);
        session.wait("the session back", |s| {
            s["lock"]["locked"] == false && s["settled"] == true
        });
        std::thread::sleep(pause);
        // The lock's teardown and the card let go of come right after
        // `unlocked`: looked at once they are done.
        let first = out.first().map(|c: &Cycle| serde_json::Value::from(c.objects));
        let client = settled_client(session, pid, first.as_ref());
        let (rss, anon, threads) = memory_of(pid);
        let memory = serde_json::from_str(&ask_daemon_line(socket, "memory")).unwrap_or_default();
        out.push(Cycle {
            locked,
            shown,
            objects: client["objects"].as_u64().unwrap(),
            registries: registries(&client),
            interfaces: client["interfaces"].to_string(),
            rss,
            anon,
            threads,
            memory,
        });
    }
    out
}

fn say_cycles(what: &str, cycles: &[Cycle]) {
    let mb = |m: &serde_json::Value, key: &str| m[key].as_u64().unwrap_or(0) / 1024;
    for (i, c) in cycles.iter().enumerate() {
        let m = &c.memory;
        println!(
            "{what} lock {i:3}: asked → locked {:4} ms, asked → shown {:4} ms; then {} objects, {} registry, \
             {} MB (PSS {}, anonymous {}, of it LLVM's code {}; malloc {} MB in use of {} in {} arenas; \
             memfds {} of {} MB), {} threads, {} fds",
            c.locked.as_millis(),
            c.shown.as_millis(),
            c.objects,
            c.registries,
            c.rss / 1024,
            mb(m, "pss"),
            c.anon / 1024,
            mb(m, "anon_exec_rss_kb"),
            mb(m, "malloc_used_kb"),
            mb(m, "malloc_system_kb"),
            m["malloc_arenas"],
            m["memfd_maps"],
            mb(m, "memfd_kb"),
            c.threads,
            m["fds"],
        );
    }
}

/// The daemon's anonymous memory after each unlock grows by at most
/// `bound` MB a lock: the least-squares slope of `RssAnon` from the sixth
/// lock on (the first opens what stays, and malloc and the scene's caches
/// settle over the first few: kept warm, 43 → 45 MB over locks 0 to 8,
/// then flat). Before 2026-12-06 it grew by 2 MB a lock on lavapipe, for
/// good (lock/README.md, "Growth per lock"); the bound is well under that
/// and over the noise of malloc's two arenas.
fn assert_anon_flat(what: &str, cycles: &[Cycle], bound: f64) {
    let points: Vec<(f64, f64)> = cycles
        .iter()
        .enumerate()
        .skip(SETTLING)
        .map(|(i, c)| (i as f64, c.anon as f64 / 1024.0))
        .collect();
    let n = points.len() as f64;
    let (mx, my) = (
        points.iter().map(|p| p.0).sum::<f64>() / n,
        points.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
        / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
    println!(
        "{what}: anonymous memory {slope:+.3} MB a lock over {} locks",
        points.len()
    );
    assert!(
        slope <= bound,
        "{what}: the daemon's anonymous memory grew by {slope:.2} MB a lock (at most {bound}): {:?} MB",
        cycles.iter().map(|c| c.anon / 1024).collect::<Vec<_>>()
    );
}

/// At most this many MB a lock of anonymous memory ([`assert_anon_flat`]).
const GROWTH_BOUND: f64 = 0.25;
/// The locks left out of [`assert_anon_flat`]'s slope, while things settle.
const SETTLING: usize = 5;

/// The daemon has one `wl_registry` on its connection (scaena binds through
/// its registry, `Host::with_globals`), and 30 locks one after another,
/// each letting go of what scaena held on the card at its unlock
/// (`--keep-warm 0`), leave as many objects in limen as the first did, and
/// its memory does not grow with them ([`assert_anon_flat`]; more locks with
/// `VICTI_LOCK_E2E_LOCKS`).
#[test]
fn thirty_locks_leave_one_registry_and_no_objects_behind() {
    let Some(session) = Session::start("cycles") else {
        return;
    };
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", "0"],
    );
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    let before = client_of(&session, daemon.child.id());
    assert_eq!(registries(&before), 1, "before the first lock: {before}");
    let (_, _, threads_before) = memory_of(daemon.child.id());
    let cycles = lock_cycles(&session, &daemon, &socket, locks_wanted(30), None);
    say_cycles("released", &cycles);
    assert_objects_same(&cycles);
    // The card's device and the driver's threads go at each unlock (a clone
    // of the device kept elsewhere once held them: 32 threads after).
    assert!(
        cycles.iter().all(|c| c.threads <= threads_before + 2),
        "the card was not let go of: threads {threads_before} before, then {:?}",
        cycles.iter().map(|c| c.threads).collect::<Vec<_>>()
    );
    assert_anon_flat("released", &cycles, GROWTH_BOUND);
    assert!(!daemon.errors_have("panicked"), "{:?}", daemon.errors.lock().unwrap());
}

/// Every lock left one registry and as many objects as the first.
fn assert_objects_same(cycles: &[Cycle]) {
    for (i, c) in cycles.iter().enumerate() {
        assert_eq!(c.registries, 1, "lock {i}: {} registries", c.registries);
        assert_eq!(
            c.objects, cycles[0].objects,
            "lock {i} left {} objects, the first {}: {} against {}",
            c.objects, cycles[0].objects, c.interfaces, cycles[0].interfaces
        );
    }
}

/// Kept warm (`--keep-warm 60`, the default): the card stays open between
/// locks in quick succession, the objects stay flat all the same, and so
/// does the memory. The times are printed (lock/README.md, "Memory between
/// locks").
#[test]
fn locks_in_quick_succession_while_kept_warm() {
    let Some(session) = Session::start("warm") else {
        return;
    };
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", "60"],
    );
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    let cycles = lock_cycles(&session, &daemon, &socket, locks_wanted(20), None);
    say_cycles("warm", &cycles);
    assert_objects_same(&cycles);
    assert_anon_flat("warm", &cycles, GROWTH_BOUND);
}

/// Kept warm and let go of by the timer: as with the default once locks
/// are more than `keep_warm` apart (a lock a few times a day), here
/// `--keep-warm 1` and each lock 2 s after the last unlock. The card is let
/// go of after each (the threads go back to what they were before the first
/// lock), and the memory does not grow with the locks.
#[test]
fn locks_let_go_of_by_the_keep_warm_timer_do_not_grow() {
    let Some(session) = Session::start("timer") else {
        return;
    };
    let daemon = session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", "1"],
    );
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    let (_, _, threads_before) = memory_of(daemon.child.id());
    let cycles = lock_cycles_after(
        &session,
        &daemon,
        &socket,
        locks_wanted(20),
        None,
        Duration::from_secs(2),
    );
    say_cycles("timer", &cycles);
    assert_objects_same(&cycles);
    assert!(
        cycles.iter().all(|c| c.threads <= threads_before + 2),
        "the card was not let go of: threads {threads_before} before, then {:?}",
        cycles.iter().map(|c| c.threads).collect::<Vec<_>>()
    );
    assert_anon_flat("timer", &cycles, GROWTH_BOUND);
}

/// The daemon's idle timeouts in order: locked after a second, the monitors
/// powered off after three (limen keeps the output in its layout and draws
/// nothing), and a key wakes them: limen powers them on at once, the key
/// reaches the lock (Escape: it clears the field), the daemon hears the
/// seat resume, and every frame limen draws from the wake on is a lock
/// frame (no flash of the desktop). The right password still unlocks.
#[test]
fn idle_locks_then_the_monitors_go_off_and_a_key_wakes_them_to_the_lock() {
    let Some(session) = Session::start("monitors-off") else {
        return;
    };
    let daemon = session.lock(
        &[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)],
        &[
            "--daemon",
            "--idle-after",
            "1",
            "--monitors-off-after",
            "3",
            "--no-lock-before-sleep",
        ],
    );
    session.wait_locked(&daemon);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["confirmed"] == true && s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
    wait_line(&daemon, "monitors off");
    session.wait("the output powered off", |s| {
        s["power"]["outputs"]["HEADLESS-1"] == "off"
    });
    let state = session.state();
    assert_eq!(state["power"]["asleep"], true);
    assert_eq!(state["power"]["controls"], 1, "{}", state["power"]);
    assert_eq!(state["lock"]["locked"], true);
    assert_eq!(
        state["outputs"].as_array().map(Vec::len),
        Some(1),
        "still in the layout"
    );
    // Nothing is drawn while off.
    let frames = state["frames"].clone();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(session.state()["frames"], frames, "drawn while the monitors are off");

    session.request("record-frames");
    session.key(KEY_ESC);
    session.wait("the output powered on", |s| s["power"]["outputs"]["HEADLESS-1"] == "on");
    wait_line(&daemon, "monitors on");
    session.quiet();
    let dir = session.dir.join("woken-frames");
    let recorded = session.request(&format!("recorded-frames {}", dir.display()));
    assert_eq!(
        recorded["dropped"].as_u64().unwrap_or(0),
        0,
        "frames limen did not keep"
    );
    let recorded = recorded["frames"].as_array().cloned().unwrap_or_default();
    assert!(!recorded.is_empty(), "no frame after the wake");
    for frame in &recorded {
        assert_eq!(frame["locked"], true, "a frame after the wake was not locked: {frame}");
        let picture = Picture::read(Path::new(frame["path"].as_str().unwrap()));
        assert_eq!(
            picture.count(is_session_red),
            0,
            "the session showed at the wake: {frame}"
        );
    }
    let woken = session.picture("woken");
    assert_eq!(woken.count(is_session_red), 0);
    assert!(
        woken.count(|p| p != [0, 0, 0]) > (SIZE.0 * SIZE.1 / 2) as usize,
        "the lock is not drawn"
    );

    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    // (It locks again a second later: the idle timeout is a second.)
    wait_line(&daemon, "unlocked");
}

/// The frames limen kept since `record-frames` (or the last call), with the
/// output each is of; saved under `DIR/` and copied to `target/e2e/<name>-<label>-N-<output>.png`
/// for people to look at.
fn recorded(session: &Session, label: &str) -> Vec<(String, bool, Picture)> {
    let dir = session.dir.join(label);
    let reply = session.request(&format!("recorded-frames {}", dir.display()));
    // Every frame is looked at, or a frame that showed the session could
    // be one limen did not keep (its budget, `record-frames`).
    assert_eq!(
        reply["dropped"].as_u64().unwrap_or(0),
        0,
        "{label}: frames limen did not keep"
    );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/e2e");
    std::fs::create_dir_all(&out).unwrap();
    let mut frames = Vec::new();
    for (i, f) in reply["frames"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let path = Path::new(f["path"].as_str().unwrap()).to_owned();
        let output = f["output"].as_str().unwrap_or("?").to_owned();
        let _ = std::fs::copy(&path, out.join(format!("{}-{label}-{i:03}-{output}.png", session.name)));
        frames.push((output, f["locked"] == true, Picture::read(&path)));
    }
    frames
}

/// How bright the backdrop is, left of the middle column (away from the
/// text, whose glyphs may come a frame after the rest).
fn backdrop(p: &Picture) -> f64 {
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in (300..420).step_by(4) {
        for x in (40..200).step_by(4) {
            sum += p.pixel(x, y).iter().map(|c| u64::from(*c)).sum::<u64>();
            n += 3;
        }
    }
    sum as f64 / n as f64
}

/// The lock comes in from black on both monitors: every frame from the
/// request until it rests is locked, has nothing of the session in it, and
/// some are on the way (darker than where it ends, brighter than black).
/// After the right password, the lock fades out over the session: no frame
/// shows the session's background bare where the window is.
#[test]
fn the_lock_comes_in_from_black_and_goes_out_over_the_session() {
    let Some(session) = Session::start_on("transitions", "1280x720,1280x720") else {
        return;
    };
    let before = session.picture("before");
    assert!(
        before.count(is_session_red) > 1000,
        "the window is not on the first monitor"
    );
    // Where the window is, and what is around it.
    let (mut wx, mut wy, mut n) = (0u64, 0u64, 0u64);
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            if is_session_red(before.pixel(x, y)) {
                (wx, wy, n) = (wx + u64::from(x), wy + u64::from(y), n + 1);
            }
        }
    }
    let centre = ((wx / n) as u32, (wy / n) as u32);

    // The entrance takes a fraction of a second: on a busy machine the lock
    // may draw no frame within it (black, then the lock at rest). Every
    // frame of every try is checked (locked, nothing of the session); a
    // frame on the way in is looked for in up to three tries.
    let mut tries = Vec::new();
    let mut lock = loop {
        session.request("record-frames off");
        session.request("record-frames");
        let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &[]);
        session.wait_locked(&lock);
        wait_line(&lock, "shown");
        session.quiet();
        let frames = recorded(&session, &format!("in-{}", tries.len() + 1));
        for (i, (output, locked, picture)) in frames.iter().enumerate() {
            assert!(*locked, "frame {i} ({output}) after the lock request was not locked");
            assert_eq!(
                picture.count(is_session_red),
                0,
                "frame {i} ({output}) shows the session"
            );
        }
        println!(
            "the way in, try {}: {} frames since the lock was asked, every one locked, none showing the session",
            tries.len() + 1,
            frames.len()
        );
        let mut on_the_way = false;
        for output in ["HEADLESS-1", "HEADLESS-2"] {
            let mine: Vec<&Picture> = frames.iter().filter(|f| f.0 == output).map(|f| &f.2).collect();
            assert!(!mine.is_empty(), "no frame of {output}");
            let end = backdrop(mine.last().unwrap());
            assert!(end > 4.0, "{output}: the lock is not drawn");
            if output == "HEADLESS-1" {
                on_the_way = mine.iter().any(|p| {
                    let b = backdrop(p);
                    b > 0.5 && b < end - 0.5
                });
                tries.push(mine.len());
            }
        }
        if on_the_way {
            break lock;
        }
        assert!(
            tries.len() < 3,
            "HEADLESS-1: no frame on the way in, in {} tries (frames of each: {tries:?})",
            tries.len()
        );
        session.type_text(PASSWORD);
        session.key(KEY_ENTER);
        wait_line(&lock, "unlocked");
        assert!(wait_exit(&mut lock).success());
        session.wait("the session back", |s| {
            s["lock"]["locked"] == false && s["settled"] == true
        });
    };
    if tries.len() > 1 {
        eprintln!(
            "a frame on the way in at try {} (frames of each: {tries:?})",
            tries.len()
        );
    }

    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    assert!(wait_exit(&mut lock).success());
    session.wait("the session back", |s| {
        s["lock"]["locked"] == false && s["settled"] == true
    });
    session.quiet();
    let frames = recorded(&session, "out");
    let after: Vec<&Picture> = frames
        .iter()
        .filter(|f| f.0 == "HEADLESS-1" && !f.1)
        .map(|f| &f.2)
        .collect();
    assert!(after.len() >= 2, "{} frames after the unlock", after.len());
    assert!(
        after.last().unwrap().count(is_session_red) > 1000,
        "the session is not back"
    );
    let bg = before.pixel(2, SIZE.1 - 2);
    for (i, p) in after.iter().enumerate() {
        let c = p.pixel(centre.0, centre.1);
        assert!(
            c.iter().zip(bg).any(|(a, b)| a.abs_diff(b) > 8) || is_session_red(bg),
            "frame {i} after the unlock shows the bare background where the window is: {c:?}"
        );
    }
    // The first frame after the unlock is still the lock (it fades out).
    assert_eq!(after[0].count(is_session_red), 0, "the session at once, no fade");
}

/// With reduced motion the lock is shown at once: no frame between black
/// and the lock as it rests.
#[test]
fn with_reduced_motion_the_lock_comes_at_once() {
    let Some(session) = Session::start("transitions-still") else {
        return;
    };
    std::fs::write(
        session.dir.join("config/victi.toml"),
        "version = 1\n[appearance]\nreduced_motion = true\n",
    )
    .unwrap();
    session.request("record-frames");
    let mut lock = session.lock(&[("VICTI_LOCK_TEST_PASSWORD", PASSWORD)], &[]);
    session.wait_locked(&lock);
    wait_line(&lock, "shown");
    session.quiet();
    let frames = recorded(&session, "in");
    let end = backdrop(&frames.last().unwrap().2);
    assert!(end > 4.0, "the lock is not drawn");
    for (i, (_, locked, p)) in frames.iter().enumerate() {
        assert!(*locked);
        let b = backdrop(p);
        // Black (the compositor's, or the plain surface), or the lock's
        // backdrop as it rests.
        assert!(
            b < 0.5 || (b - end).abs() < 1.0,
            "frame {i} is on the way in: {b} (the lock: {end})"
        );
    }
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_line(&lock, "unlocked");
    assert!(wait_exit(&mut lock).success());
}
