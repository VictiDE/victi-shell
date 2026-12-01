//! A supervisor killed at any moment, again and again: the next one must
//! always bring the whole shell back (found in a soak run). The real
//! `victi-shell`, with `tests/fake_host.py` for `scaena`: a host that keeps
//! its sockets answering for up to 1.5 s after it is told to go (and, now
//! and then, one that does not go until SIGKILL), so each successor starts
//! while its predecessor's hosts still hold their names.
//!
//! Each round starts a supervisor and kills it with SIGKILL, a third of the
//! time at a random moment of its start (before it is whole), otherwise at
//! a random moment once it is. After every kill the next supervisor must,
//! within 30 s: run every scene of the default shell.toml in its two hosts,
//! each scene under its own name, the hosts and every scene's socket
//! answering, and no host process left but its own. A process left by a
//! dead supervisor of another session (another display, the same runtime
//! directory) is never touched. `VICTI_TAKEOVER_ROUNDS` (default 12) sets
//! the rounds; what a soak run found took 100.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SCENES: [&str; 9] = [
    "bar",
    "notifications",
    "launcher",
    "wallpaper",
    "osd",
    "session",
    "screenshot",
    "clipboard",
    "polkit",
];
const SOCKETS: [&str; 9] = [
    "victi-bar",
    "victi-notifications",
    "victi-launcher",
    "victi-wallpaper",
    "victi-osd",
    "victi-session-menu",
    "victi-screenshot",
    "victi-clipboard",
    "victi-polkit",
];

/// The supervisor running, killed if the test fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl std::ops::Deref for Running {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl std::ops::DerefMut for Running {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

struct Session {
    run: tempfile::TempDir,
    fake: PathBuf,
    log: PathBuf,
}

impl Session {
    fn new() -> Session {
        let run = tempfile::Builder::new().prefix("victi-takeover-").tempdir().unwrap();
        std::fs::set_permissions(run.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        for d in ["sockets", "config", "home"] {
            std::fs::create_dir(run.path().join(d)).unwrap();
        }
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_host.py");
        let log = run.path().join("supervisors.log");
        Session { run, fake, log }
    }

    fn command(&self, args: &[&str]) -> Command {
        let r = self.run.path();
        let mut c = Command::new(env!("CARGO_BIN_EXE_victi-shell"));
        c.args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", r.join("home"))
            .env("XDG_RUNTIME_DIR", r)
            .env("XDG_CONFIG_HOME", r.join("config"))
            .env("XDG_CACHE_HOME", r.join("home/cache"))
            .env("XDG_STATE_HOME", r.join("home/state"))
            .env("PLEAMAR_SOCKETS", r.join("sockets"))
            // No compositor: the name only names the session's sockets.
            .env("WAYLAND_DISPLAY", "takeover")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", r.join("no-bus").display()),
            )
            .env("FAKE_HOST_LINGER_MS", "200-1500")
            .env("FAKE_HOST_DEAF_ONE_IN", "8")
            .env("FAKE_HOST_SLOW_START_MS", "0-300");
        c
    }

    fn supervisor(&self) -> Running {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .unwrap();
        let scenes = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        self.command(&[
            "--scenes",
            scenes.to_str().unwrap(),
            "--scaena",
            self.fake.to_str().unwrap(),
            "--config-dir",
            self.run.path().join("config").to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .spawn()
        .map(Running)
        .unwrap()
    }

    fn status(&self) -> Option<String> {
        let out = self.command(&["msg", "status"]).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The fake hosts running in this runtime directory: (pid, parent).
    fn hosts(&self) -> Vec<(i32, i32)> {
        let want = format!("XDG_RUNTIME_DIR={}", self.run.path().display());
        let mut out = Vec::new();
        for e in std::fs::read_dir("/proc").unwrap().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|p| p.parse::<i32>().ok()) else {
                continue;
            };
            let (Ok(env), Ok(cmd), Ok(stat)) = (
                std::fs::read(format!("/proc/{pid}/environ")),
                std::fs::read(format!("/proc/{pid}/cmdline")),
                std::fs::read_to_string(format!("/proc/{pid}/stat")),
            ) else {
                continue;
            };
            let fields: Vec<&str> = stat[stat.rfind(')').unwrap() + 1..].split_whitespace().collect();
            if fields[0] == "Z" || !env.split(|b| *b == 0).any(|v| v == want.as_bytes()) {
                continue;
            }
            // `python3 …/fake_host.py host …` (not the supervisor, which names it).
            if String::from_utf8_lossy(&cmd).contains("fake_host.py\0host\0") {
                out.push((pid, fields[1].parse().unwrap()));
            }
        }
        out
    }

    /// What is not whole yet, or `None` when it is.
    fn missing(&self, supervisor: u32) -> Option<String> {
        let Some(status) = self.status() else {
            return Some("no answer to msg status".into());
        };
        for role in ["victi-host", "victi-host-private"] {
            let key = format!("host:{role}: pid ");
            if !status
                .lines()
                .any(|l| l.starts_with(&key) && l.contains(" · answers as "))
            {
                return Some(format!("{role} not answering:\n{status}"));
            }
        }
        for scene in SCENES {
            let ok = status.lines().any(|l| {
                l.starts_with(&format!("{scene}:")) && l.contains("running gen") && !l.contains("another program has")
            });
            if !ok {
                return Some(format!("{scene} not running under its own name:\n{status}"));
            }
        }
        for s in SOCKETS {
            let path = self.run.path().join("sockets").join(format!("{s}.sock"));
            if std::os::unix::net::UnixStream::connect(&path).is_err() {
                return Some(format!("{s}.sock does not answer"));
            }
        }
        let strays: Vec<(i32, i32)> = self
            .hosts()
            .into_iter()
            .filter(|(_, parent)| *parent != supervisor as i32)
            .collect();
        if !strays.is_empty() {
            return Some(format!("hosts of another supervisor still run: {strays:?}"));
        }
        if self.hosts().len() != 2 {
            return Some(format!("{} hosts, not 2", self.hosts().len()));
        }
        None
    }

    fn whole(&self, supervisor: &mut Running, round: usize) {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            match self.missing(supervisor.id()) {
                None => return,
                Some(why) => {
                    if let Ok(Some(st)) = supervisor.try_wait() {
                        panic!("round {round}: the supervisor exited ({st}) before it was whole: {why}");
                    }
                    if Instant::now() > end {
                        let log = std::fs::read_to_string(&self.log).unwrap_or_default();
                        let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("takeover.log");
                        let _ = std::fs::write(&kept, &log);
                        eprintln!("takeover: the supervisors' log is kept in {}", kept.display());
                        let tail: Vec<&str> = log.lines().rev().take(60).collect();
                        let tail: Vec<&str> = tail.into_iter().rev().collect();
                        panic!(
                            "round {round}: not whole 30 s after the start: {why}\n--- log ---\n{}",
                            tail.join("\n")
                        );
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

/// A test that fails leaves no fake host behind (one in eight ignores
/// SIGTERM, and its supervisor may be gone).
impl Drop for Session {
    fn drop(&mut self) {
        for (pid, _) in self.hosts() {
            // SAFETY: a process of this test's own runtime directory.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

/// A small generator of its own (no dependency for it): xorshift.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// What a dead supervisor of another session left: a folder whose record
/// names a process that still runs (a `sleep`, here).
fn another_sessions_leftover(run: &Path) -> Child {
    let neighbour = Command::new("sleep").arg("600").spawn().unwrap();
    let pid = neighbour.id();
    let end = Instant::now() + Duration::from_secs(5);
    let exe = loop {
        if let Ok(e) = std::fs::read_link(format!("/proc/{pid}/exe"))
            && e.to_string_lossy().ends_with("sleep")
        {
            break e;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    };
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = stat[stat.rfind(')').unwrap() + 1..]
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_owned();
    // A pid that is free now: the dead supervisor's.
    let mut gone = Command::new("true").spawn().unwrap();
    let dead = gone.id();
    gone.wait().unwrap();
    let dir = run.join(format!("victi-shell-{dead}"));
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(
        dir.join("children"),
        format!(
            "supervisor {dead} 1\ndisplay another\nchild {pid} {start} {}\n",
            exe.display()
        ),
    )
    .unwrap();
    neighbour
}

#[test]
fn a_supervisor_killed_anywhere_comes_back_whole() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("no python3: the takeover test needs it for its fake host");
        return;
    }
    let rounds: usize = std::env::var("VICTI_TAKEOVER_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(12);
    let s = Session::new();
    let mut neighbour = another_sessions_leftover(s.run.path());
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        | 1;
    eprintln!("takeover: {rounds} rounds, seed {seed}");
    let mut rng = Rng(seed);
    let mut supervisor = s.supervisor();
    let mut early = 0;
    for round in 0..rounds {
        if rng.below(3) == 0 {
            // While it starts (it may be taking over from the one before).
            early += 1;
            std::thread::sleep(Duration::from_millis(rng.below(2500)));
        } else {
            s.whole(&mut supervisor, round);
            std::thread::sleep(Duration::from_millis(rng.below(1200)));
        }
        supervisor.kill().unwrap();
        supervisor.wait().unwrap();
        // The next one must be whole, whatever the moment of the kill (the
        // next round's look, unless that kills it early too).
        supervisor = s.supervisor();
    }
    s.whole(&mut supervisor, rounds);
    // The last one stops cleanly and leaves nothing.
    // SAFETY: a signal to the child this test started.
    unsafe { libc::kill(supervisor.id() as i32, libc::SIGTERM) };
    let st = supervisor.wait().unwrap();
    assert!(st.success(), "the last supervisor exited with {st}");
    let end = Instant::now() + Duration::from_secs(10);
    while !s.hosts().is_empty() {
        assert!(
            Instant::now() < end,
            "hosts left after the supervisor stopped: {:?}",
            s.hosts()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // Another session's leftover was not touched.
    assert!(
        neighbour.try_wait().unwrap().is_none(),
        "another session's process was stopped"
    );
    neighbour.kill().unwrap();
    neighbour.wait().unwrap();
    eprintln!("takeover: {rounds} rounds whole ({early} killed while starting)");
}
