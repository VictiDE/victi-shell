//! One group of scenes: a child process that is kept running, restarted with
//! a back-off when it exits, given up on after repeated quick failures, told
//! its feeds whenever they change and its inbox as it fills, and followed
//! for what it asks of the shell.
//!
//! Or a scene in a `scaena host` (scaena's victi/host.md): added on the
//! host's socket (`add NAME ARGS`) instead of spawned, watched through the
//! host's `list` instead of `try_wait` (it restarts its scenes itself, and
//! tells a new run what was said to the old one), removed when stopped, and
//! added again when the host has lost it (the host itself started again).
//! Feeds, the inbox and the follow go to the scene's own socket either way.

use std::ffi::OsString;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::feed::{BELL, Feed, Inbox};
use crate::policy::{Backoff, Decision, Policy};
use crate::say::Say;

/// What the scene of a group says that the shell should hear: the facts and
/// texts whose names start with `prefixes`, each change as a line.
#[derive(Clone)]
pub struct Follow {
    pub prefixes: Vec<String>,
    pub heard: Arc<dyn Fn(&str) + Send + Sync>,
}

/// What to run for a group.
#[derive(Clone)]
pub struct GroupSpec {
    /// Used in messages.
    pub name: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// The name the child answers to on its control socket (`scaena --say NAME`).
    pub say_name: String,
    /// Pushed whole whenever their version moves, and to every new child.
    pub feeds: Vec<Arc<Feed>>,
    /// Said once, as they come.
    pub inbox: Arc<Inbox>,
    pub follow: Option<Follow>,
    /// The host it runs in (the host's say name), or `None`: a process.
    pub hosted: Option<String>,
    /// For a scene host: hears the scene the host named before it exited
    /// over a Wayland protocol error (`faults.rs`). Its standard error is
    /// read for that (and said again on ours).
    pub on_fault: Option<OnFault>,
    /// For a scene host, its role (`victi-host`): each start gets a name
    /// of its own (`victi-host.PID.N`, [`host_name`]), and the address it
    /// says it took is what the scenes in it use ([`host_now`]).
    pub host_role: Option<String>,
    /// Set for the child, over the supervisor's own (a shell look's
    /// processes: its compat environment and its bin/ on PATH).
    pub env: Vec<(OsString, OsString)>,
}

/// What hears the scene a host named as it left over a protocol error.
pub type OnFault = Arc<dyn Fn(&str) + Send + Sync>;

impl GroupSpec {
    /// What tells two specs apart for a restart: the program and its arguments.
    pub fn signature(&self) -> (OsString, Vec<OsString>) {
        let mut args = self.args.clone();
        if let Some(h) = &self.hosted {
            args.insert(0, format!("@{h}").into());
        }
        (self.program.clone(), args)
    }
}

/// A shared "time to stop", which sleepers can wait on.
#[derive(Default)]
pub struct Stop {
    flag: Mutex<bool>,
    changed: Condvar,
}

impl Stop {
    pub fn trigger(&self) {
        *self.flag.lock().unwrap() = true;
        self.changed.notify_all();
        BELL.ring();
    }

    pub fn is_set(&self) -> bool {
        *self.flag.lock().unwrap()
    }

    /// Sleeps for up to `d`; true as soon as the stop is set.
    pub fn wait(&self, d: Duration) -> bool {
        let guard = self.flag.lock().unwrap();
        let (guard, _) = self.changed.wait_timeout_while(guard, d, |set| !*set).unwrap();
        *guard
    }
}

/// How a group's thread ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Asked to stop; the child is gone.
    Stopped,
    /// Too many quick failures in a row.
    GaveUp,
}

/// Timings of a running group. The defaults are for real use; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub policy: Policy,
    /// How often the child is looked at when nothing says that it exited
    /// (no pidfd: an old kernel).
    pub tick: Duration,
    /// How long to wait between attempts to push a feed.
    pub push_retry: Duration,
    /// How long a child gets to leave after SIGTERM before it is killed.
    pub grace: Duration,
    /// How often a host is asked whether it still has its scenes, when
    /// nothing else says to: a host that started again is noticed at once
    /// (`STARTS`); this is for a scene the host gave up on, or one taken
    /// away from it on its socket (`victi-shell msg status` asks the hosts
    /// itself). One look per host for all its scenes ([`HostLook`]): each
    /// costs a connection and a thread in the host, and woke the shell
    /// once a minute per scene before.
    pub host_look: Duration,
    /// How long a new scene host gets to say where it listens and answer
    /// there; one that does not is stopped and started again under a new
    /// name, after [`Timing::ready_backoff`] (doubling up to
    /// [`Timing::ready_backoff_max`] while it goes on; never given up).
    pub host_ready: Duration,
    pub ready_backoff: Duration,
    pub ready_backoff_max: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            policy: Policy::default(),
            tick: Duration::from_millis(50),
            push_retry: Duration::from_millis(250),
            grace: Duration::from_secs(2),
            host_look: Duration::from_secs(60),
            host_ready: Duration::from_secs(20),
            ready_backoff: Duration::from_secs(1),
            ready_backoff_max: Duration::from_secs(30),
        }
    }
}

/// What `victi-shell msg status` says of a group: the pid of its running
/// child, 0 when none (for a hosted scene, the host's), the host's `list`
/// line of a hosted scene, the name it answers to now (a host's, or a
/// scene's when its own was taken), and a note (a host that did not answer).
#[derive(Default)]
pub struct Pid {
    pid: AtomicU32,
    /// How many times a process was started (a look's trial counts them).
    starts: AtomicU32,
    line: Mutex<String>,
    name: Mutex<String>,
    note: Mutex<String>,
}

impl Pid {
    pub fn get(&self) -> u32 {
        self.pid.load(Ordering::SeqCst)
    }

    /// How many times its process was started.
    pub fn starts(&self) -> u32 {
        self.starts.load(Ordering::SeqCst)
    }

    fn set(&self, pid: u32) {
        if pid != 0 {
            self.starts.fetch_add(1, Ordering::SeqCst);
        }
        self.pid.store(pid, Ordering::SeqCst);
    }

    /// What the host says of a hosted scene (`running gen 2 up 31.2s restarts 1 …`).
    pub fn line(&self) -> String {
        self.line.lock().unwrap().clone()
    }

    /// The name it answers to now; empty until it does.
    pub fn name(&self) -> String {
        self.name.lock().unwrap().clone()
    }

    fn set_name(&self, name: &str) {
        *self.name.lock().unwrap() = name.to_owned();
    }

    /// What is wrong with it, if anything (` · did not answer …`).
    pub fn note(&self) -> String {
        self.note.lock().unwrap().clone()
    }
}

/// Where a scene host answers: the name it took and its socket, its pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostNow {
    pub name: String,
    pub path: std::path::PathBuf,
    pub pid: u32,
}

/// The hosts that answer now, by role: set once a host has said where it
/// listens and answered there, taken away when it exits.
static HOSTS: Mutex<Vec<(String, HostNow)>> = Mutex::new(Vec::new());

/// Where the host of that role answers now, if it does.
pub fn host_now(role: &str) -> Option<HostNow> {
    HOSTS
        .lock()
        .unwrap()
        .iter()
        .find(|(r, _)| r == role)
        .map(|(_, h)| h.clone())
}

fn publish_host(role: &str, now: HostNow) {
    let mut hosts = HOSTS.lock().unwrap();
    hosts.retain(|(r, _)| r != role);
    hosts.push((role.to_owned(), now));
}

fn withdraw_host(role: &str, pid: u32) {
    HOSTS.lock().unwrap().retain(|(r, h)| !(r == role && h.pid == pid));
}

/// A new name for a host of that role: `ROLE.PID.N`, this supervisor's pid
/// and a count of its starts. No other process of the session has it (a
/// dead supervisor's hosts had their own pid in theirs), so a host never
/// meets a namesake that is still leaving (found in a soak run).
pub fn host_name(role: &str) -> String {
    static STARTS: AtomicU32 = AtomicU32::new(1);
    format!(
        "{role}.{}.{}",
        std::process::id(),
        STARTS.fetch_add(1, Ordering::SeqCst)
    )
}

/// The child dies with the supervisor: SIGTERM when the thread that started
/// it ends (a group's thread lives as long as its child; a killed
/// supervisor takes every thread with it). A scene host then lets its
/// scenes go at once rather than when it notices, and the successor finds
/// less still leaving (`rundir::take_over`).
fn die_with_parent(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: between fork and exec only async-signal-safe calls (prctl,
    // getppid), no allocation, no lock.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // The supervisor died between the fork and the prctl.
            if libc::getppid() != parent {
                return Err(std::io::Error::other("the supervisor is gone"));
            }
            Ok(())
        });
    }
}

/// Runs the group until it is stopped or given up.
pub fn run_group(spec: &GroupSpec, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>, pid: &Pid) -> Outcome {
    if let Some(host) = &spec.hosted {
        return run_hosted(spec, host, timing, stop, say, pid);
    }
    let mut backoff = Backoff::new(timing.policy);
    let mut not_ready = 0u32;
    loop {
        if stop.is_set() {
            return Outcome::Stopped;
        }
        let started = Instant::now();
        let mut command = Command::new(&spec.program);
        command.args(&spec.args);
        command.envs(spec.env.iter().map(|(k, v)| (k, v)));
        // A host's name for this start; a scene process answers to its own.
        let name = match &spec.host_role {
            Some(role) => {
                let n = host_name(role);
                command.args(["--answer-as", &n]);
                n
            }
            None => spec.say_name.clone(),
        };
        // Where a press on a scene's surface lands, said by scaena.
        if crate::log::debug_on() && std::env::var_os("PLEAMAR_DEBUG_ZONES").is_none() {
            command.env("PLEAMAR_DEBUG_ZONES", "1");
        }
        // Read: a host says there where it listens; the rest of it said
        // again at debug (scaena's word on each surface, frame and start).
        command.stdout(Stdio::piped());
        if spec.on_fault.is_some() {
            command.stderr(Stdio::piped());
        }
        die_with_parent(&mut command);
        let ran_for = match command.spawn() {
            Ok(mut child) => {
                let id = child.id();
                crate::rundir::OWN.started(id);
                if spec.host_role.is_some() {
                    crate::debug!("{}: started (pid {id}) as {name}", spec.name);
                } else {
                    eprintln!("victi-shell: {}: started (pid {id})", spec.name);
                }
                let out = Out::start(&mut child);
                let relay = spec.on_fault.is_some().then(|| Relay::start(&mut child));
                pid.set(id);
                // A host that came back: the scenes it lost look at once.
                STARTS.fetch_add(1, Ordering::SeqCst);
                BELL.ring();
                let ready = match &spec.host_role {
                    Some(role) => {
                        let ready = wait_ready(&mut child, &out, &name, timing, stop);
                        if let Ready::Up(now) = &ready {
                            crate::rundir::OWN.up(id);
                            not_ready = 0;
                            *pid.note.lock().unwrap() = String::new();
                            pid.set_name(&now.name);
                            crate::debug!("{}: answers as {} (pid {id})", spec.name, now.name);
                            publish_host(role, now.clone());
                            // The scenes waiting for it look now.
                            STARTS.fetch_add(1, Ordering::SeqCst);
                            BELL.ring();
                        }
                        ready
                    }
                    None => {
                        crate::rundir::OWN.up(id);
                        pid.set_name(&name);
                        Ready::Up(HostNow {
                            name: name.clone(),
                            path: std::path::PathBuf::new(),
                            pid: id,
                        })
                    }
                };
                let target = match &ready {
                    Ready::Up(now) => now.name.clone(),
                    _ => name.clone(),
                };
                let watched = match ready {
                    Ready::Up(_) => watch_child(&mut child, spec, &target, timing, stop, say),
                    Ready::Stopped => {
                        terminate(&mut child, timing.grace);
                        Watched::Stopped
                    }
                    Ready::Exited(status) => Watched::Exited(status),
                    Ready::Silent => {
                        not_ready += 1;
                        let note = format!(
                            " · did not answer within {} s {}, started again under a new name",
                            timing.host_ready.as_secs(),
                            times(not_ready)
                        );
                        eprintln!(
                            "victi-shell: {}: {name} did not answer within {} s: stopping it and starting another",
                            spec.name,
                            timing.host_ready.as_secs()
                        );
                        *pid.note.lock().unwrap() = note;
                        terminate(&mut child, timing.grace);
                        Watched::Silent
                    }
                };
                if let Some(role) = &spec.host_role {
                    withdraw_host(role, id);
                }
                pid.set(0);
                pid.set_name("");
                crate::rundir::OWN.gone(id);
                // Gone: its socket files go too (a scene that a signal
                // ended leaves them); also those of the name it takes when
                // another answers to its own (`NAME-PID`).
                crate::say::remove_dead_socket(&name);
                crate::say::remove_dead_socket(&format!("{name}-{id}"));
                if target != name {
                    crate::say::remove_dead_socket(&target);
                }
                match watched {
                    Watched::Stopped => return Outcome::Stopped,
                    Watched::Silent => {
                        // Never given up: without its host the shell has nothing.
                        let wait = timing
                            .ready_backoff
                            .saturating_mul(1 << (not_ready - 1).min(16))
                            .min(timing.ready_backoff_max);
                        eprintln!(
                            "victi-shell: {}: starting it again in {} ms",
                            spec.name,
                            wait.as_millis()
                        );
                        if stop.wait(wait) {
                            return Outcome::Stopped;
                        }
                        continue;
                    }
                    Watched::Exited(status) => {
                        eprintln!("victi-shell: {}: exited ({status})", spec.name);
                        // The host said whose error it was just before it left.
                        if let (Some(heard), Some(scene)) = (
                            &spec.on_fault,
                            relay.and_then(|r| r.culprit(Duration::from_millis(500))),
                        ) {
                            eprintln!(
                                "victi-shell: {}: it left over a protocol error of scene {scene}",
                                spec.name
                            );
                            heard(&scene);
                        }
                    }
                    Watched::Lost | Watched::GaveUp => {}
                }
                started.elapsed()
            }
            Err(e) => {
                eprintln!("victi-shell: {}: cannot start {:?}: {e}", spec.name, spec.program);
                Duration::ZERO
            }
        };
        match backoff.on_exit(ran_for) {
            Decision::Restart { after } => {
                // Said once the wait is over: a part that ends as the
                // session does (its hosts get the signal first) is not
                // announced as restarting just before the supervisor is
                // stopped.
                if stop.wait(after) {
                    return Outcome::Stopped;
                }
                match backoff.burst() {
                    Some(n) => eprintln!(
                        "victi-shell: {}: exited {n} times within {} s: restarting after {} ms",
                        spec.name,
                        timing.policy.burst_window.as_secs(),
                        after.as_millis()
                    ),
                    None => eprintln!("victi-shell: {}: restarting after {} ms", spec.name, after.as_millis()),
                }
            }
            Decision::GiveUp { failures } => {
                eprintln!(
                    "victi-shell: {}: giving up after {failures} quick failures in a row",
                    spec.name
                );
                return Outcome::GaveUp;
            }
        }
    }
}

/// A child's standard error, said again on ours line by line, and the
/// scene a host named as it left over a protocol error.
struct Relay {
    culprit: Arc<Mutex<Option<String>>>,
    /// Closed when the child's standard error is.
    done: std::sync::mpsc::Receiver<()>,
}

impl Relay {
    fn start(child: &mut Child) -> Relay {
        let culprit: Arc<Mutex<Option<String>>> = Arc::default();
        let (tx, done) = std::sync::mpsc::channel::<()>();
        if let Some(err) = child.stderr.take() {
            let c = culprit.clone();
            let spawned = std::thread::Builder::new().name("stderr".into()).spawn(move || {
                use std::io::BufRead;
                let _tx = tx;
                let mut lines = std::io::BufReader::new(err);
                let mut line = Vec::new();
                // Bytes, not text: a line that is not UTF-8 is said all the same.
                while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end_matches(['\n', '\r']);
                    if crate::log::debug_on() || !routine_warning(text) {
                        eprintln!("{text}");
                    }
                    if let Some(scene) = crate::faults::culprit(text) {
                        *c.lock().unwrap() = Some(scene.to_owned());
                    }
                    line.clear();
                }
            });
            if let Err(e) = spawned {
                eprintln!("victi-shell: no thread to read a host's errors: {e}");
            }
        }
        Relay { culprit, done }
    }

    /// The scene named, once the child's standard error has closed (or
    /// `wait` went by: something it started may hold it open).
    fn culprit(self, wait: Duration) -> Option<String> {
        let _ = self.done.recv_timeout(wait);
        self.culprit.lock().unwrap().take()
    }
}

/// What scaena says as a warning on its standard error that is routine for
/// the shell: a scene that is closed until it is asked for (the launcher,
/// the on-screen display, the session menu, the clipboard history, the
/// notifications) asks for no monitor yet (`screens` empty), and each of
/// its starts says it is "waiting for one to appear". Said at debug only.
fn routine_warning(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("warning: none of the monitors asked for (") else {
        return false;
    };
    let Some(list) = rest.split(") is plugged in").next() else {
        return false;
    };
    let list = list.trim_start_matches('[').trim_end_matches(']');
    !list.is_empty() && list.split(", ").all(|w| w == "Named([])")
}

/// A child's standard output: said again on ours only at debug, but for a
/// host's own word on its scenes (`host   · NAME: started`, `failed`,
/// `given up` …), which is kept at any level; and where a host says it
/// listens (`host   · listening on PATH`).
struct Out {
    listening: std::sync::mpsc::Receiver<std::path::PathBuf>,
}

/// What of a host's standard output is information (said at any level):
/// its own lines, but for the routine ones of a scene added or a file
/// compiled.
fn kept_at_info(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("host").map(str::trim_start) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('·').map(str::trim_start) else {
        return false;
    };
    !(rest.starts_with("listening on ")
        || rest.contains(" compiled in ")
        || rest.ends_with(": removed")
        || (rest.contains(": started (run ") && rest.ends_with(')')))
}

impl Out {
    fn start(child: &mut Child) -> Out {
        let (tx, listening) = std::sync::mpsc::channel();
        if let Some(out) = child.stdout.take() {
            let spawned = std::thread::Builder::new().name("stdout".into()).spawn(move || {
                use std::io::BufRead;
                let mut lines = std::io::BufReader::new(out);
                let mut line = Vec::new();
                while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end_matches(['\n', '\r']);
                    if let Some(path) = text
                        .strip_prefix("host")
                        .map(str::trim_start)
                        .and_then(|r| r.strip_prefix('·'))
                        .map(str::trim_start)
                        .and_then(|r| r.strip_prefix("listening on "))
                    {
                        let _ = tx.send(std::path::PathBuf::from(path.trim()));
                    }
                    if crate::log::debug_on() || kept_at_info(text) {
                        println!("{text}");
                    }
                    line.clear();
                }
            });
            if let Err(e) = spawned {
                eprintln!("victi-shell: no thread to read a child's output: {e}");
            }
        }
        Out { listening }
    }
}

/// How a new host started.
enum Ready {
    /// It answers there.
    Up(HostNow),
    Stopped,
    Exited(String),
    /// It did not say where it listens, or did not answer there, in time.
    Silent,
}

/// Waits for a new host to say where it listens and to answer `hello`
/// there as itself (its pid): only then do its scenes go to it.
fn wait_ready(child: &mut Child, out: &Out, name: &str, timing: &Timing, stop: &Stop) -> Ready {
    let end = Instant::now() + timing.host_ready;
    let mut path: Option<std::path::PathBuf> = None;
    loop {
        if stop.is_set() {
            return Ready::Stopped;
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ready::Exited(status.to_string()),
            Ok(None) => {}
            Err(e) => return Ready::Exited(format!("cannot be waited for: {e}")),
        }
        if Instant::now() >= end {
            return Ready::Silent;
        }
        if path.is_none() {
            match out.listening.recv_timeout(Duration::from_millis(50)) {
                Ok(p) => path = Some(p),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                // Its output closed: its exit is seen above soon.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        if let Some(p) = &path {
            let pid = child.id();
            let me = host_order(&p.display().to_string(), "hello")
                .is_ok_and(|hello| hello.contains(&format!(" pid {pid} ")) || hello.contains(&format!(" pid {pid}\n")));
            if me {
                let taken = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.to_owned());
                if taken != name {
                    eprintln!("victi-shell: the host {name} answers as {taken}: its name was taken");
                }
                return Ready::Up(HostNow {
                    name: taken,
                    path: p.clone(),
                    pid,
                });
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// "once", "2 times".
fn times(n: u32) -> String {
    if n == 1 { "once".into() } else { format!("{n} times") }
}

enum Watched {
    Stopped,
    Exited(String),
    /// A hosted scene the host no longer has (the host started again).
    Lost,
    /// A hosted scene the host gave up on.
    GaveUp,
    /// A host that did not answer in time.
    Silent,
}

/// Looks after a running child: pushes its feeds, says its inbox, follows
/// it once it answers (as `target`), notices when it exits, and ends it
/// when asked to stop.
fn watch_child(
    child: &mut Child,
    spec: &GroupSpec,
    target: &str,
    timing: &Timing,
    stop: &Stop,
    say: &Arc<dyn Say>,
) -> Watched {
    // Its exit rings the bell; without that, it is looked at every tick.
    let told = ring_on_exit(child.id());
    let result = tend(spec, target, timing, stop, say, &mut || match child.try_wait() {
        Ok(Some(status)) => (Some(Watched::Exited(status.to_string())), None),
        Ok(None) => (None, (!told).then(|| Instant::now() + timing.tick)),
        Err(e) => (Some(Watched::Exited(format!("cannot be waited for: {e}"))), None),
    });
    if matches!(result, Watched::Stopped) {
        terminate(child, timing.grace);
    }
    result
}

/// How many processes the groups have started: a hosted scene looks at its
/// host again when this moves (the host may have started anew, without it).
static STARTS: AtomicU64 = AtomicU64::new(0);

/// Rings the bell when the process `pid` (a child not yet waited for)
/// exits, from a thread that sleeps on its pidfd until then. False if
/// that cannot be (no pidfd_open: Linux before 5.3).
fn ring_on_exit(pid: u32) -> bool {
    // SAFETY: pidfd_open takes a pid and flags and returns a new descriptor.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
    if fd < 0 {
        return false;
    }
    // SAFETY: a fresh descriptor, owned from here.
    let fd = unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd as i32) };
    std::thread::Builder::new()
        .name("exit-bell".into())
        .spawn(move || {
            use std::os::fd::AsRawFd;
            let mut p = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // Readable once the process has exited.
            // SAFETY: one pollfd.
            while unsafe { libc::poll(&mut p, 1, -1) } < 0 {}
            BELL.ring();
        })
        .is_ok()
}

/// One order to a host (its role, whose address is the one its group
/// found, [`host_now`]; or a socket's path), one answer (every line it
/// answers). A role whose host does not answer yet is `NotFound`.
pub fn host_order(host: &str, line: &str) -> std::io::Result<String> {
    use std::io::{Read, Write};
    let path = if host.starts_with('/') {
        std::path::PathBuf::from(host)
    } else {
        host_now(host)
            .map(|h| h.path)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "it does not answer yet"))?
    };
    let mut s = crate::sockpath::connect(&path)?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(s, "{line}")?;
    s.shutdown(std::net::Shutdown::Write)?;
    let mut answer = String::new();
    s.read_to_string(&mut answer)?;
    Ok(answer.trim().to_owned())
}

/// A word of a host's order: quoted when it holds a space, a quote or a backslash.
pub fn host_word(w: &str) -> String {
    if !w.is_empty() && !w.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '\\') {
        return w.to_owned();
    }
    format!("\"{}\"", w.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The line of `name` in a host's `list` answer, if it has one.
pub fn list_line<'a>(list: &'a str, name: &str) -> Option<&'a str> {
    list.lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .map(|l| l[name.len()..].trim())
}

/// What one host said of its scenes, for every scene in it: a thread per
/// host asks it (`list`) once per [`Timing::host_look`] and rings the bell
/// when what a scene would act on changed (one went missing, was given up,
/// came back); the scenes sleep meanwhile. Before, each scene asked by
/// itself, waking the shell and the host once a minute per scene.
struct HostLook {
    /// The last answer and its number (0: none yet).
    list: Mutex<(u64, String)>,
    /// The scenes that look at it; the thread ends when none is left.
    users: AtomicUsize,
}

/// The looks, by host.
static LOOKS: Mutex<Vec<(String, Arc<HostLook>)>> = Mutex::new(Vec::new());

impl HostLook {
    /// The look at `host`, started if no scene looks at it yet; counted as
    /// one more user until [`HostLook::leave`].
    fn join(host: &str, every: Duration) -> Arc<HostLook> {
        let mut looks = LOOKS.lock().unwrap();
        if let Some((_, look)) = looks.iter().find(|(h, _)| h == host) {
            look.users.fetch_add(1, Ordering::SeqCst);
            return look.clone();
        }
        let look = Arc::new(HostLook {
            list: Mutex::new((0, String::new())),
            users: AtomicUsize::new(1),
        });
        looks.push((host.to_owned(), look.clone()));
        let (name, me) = (host.to_owned(), look.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("look-{host}"))
            .spawn(move || me.run(&name, every));
        if spawned.is_err() {
            eprintln!(
                "victi-shell: {host}: no thread to look at it: its scenes are seen again only when it starts again"
            );
        }
        look
    }

    fn leave(&self) {
        self.users.fetch_sub(1, Ordering::SeqCst);
    }

    fn run(self: Arc<Self>, host: &str, every: Duration) {
        loop {
            std::thread::sleep(every);
            {
                let mut looks = LOOKS.lock().unwrap();
                if self.users.load(Ordering::SeqCst) == 0 {
                    looks.retain(|(_, l)| !Arc::ptr_eq(l, &self));
                    return;
                }
            }
            // A host that does not answer is starting again: its start
            // rings the bell, and its scenes look by themselves then.
            let Ok(list) = host_order(host, "list") else {
                continue;
            };
            let mut last = self.list.lock().unwrap();
            let changed = states(&last.1) != states(&list);
            last.1 = list;
            if changed {
                last.0 += 1;
                drop(last);
                BELL.ring();
            }
        }
    }

    /// The last answer, if it is newer than `seen`.
    fn newer_than(&self, seen: u64) -> Option<(u64, String)> {
        let last = self.list.lock().unwrap();
        (last.0 > seen).then(|| last.clone())
    }

    fn number(&self) -> u64 {
        self.list.lock().unwrap().0
    }
}

/// What a scene acts on in a `list` answer: each scene's name and state
/// (`running`, `waiting`, `given-up`), not its uptime or run.
fn states(list: &str) -> Vec<(&str, &str)> {
    list.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?, w.next()?))
        })
        .collect()
}

/// A scene in a host: added, tended, added again when lost, removed when stopped.
fn run_hosted(spec: &GroupSpec, host: &str, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>, pid: &Pid) -> Outcome {
    let look = HostLook::join(host, timing.host_look);
    let outcome = run_hosted_in(spec, host, &look, timing, stop, say, pid);
    look.leave();
    outcome
}

fn run_hosted_in(
    spec: &GroupSpec,
    host: &str,
    look: &HostLook,
    timing: &Timing,
    stop: &Stop,
    say: &Arc<dyn Say>,
    pid: &Pid,
) -> Outcome {
    let mut backoff = Backoff::new(timing.policy);
    let args: Vec<String> = spec.args.iter().map(|a| host_word(&a.to_string_lossy())).collect();
    let add = format!("add {} {}", spec.say_name, args.join(" "));
    // Since when it waits for its host, and whether that was said.
    let mut waiting: Option<(Instant, bool)> = None;
    loop {
        if stop.is_set() {
            return Outcome::Stopped;
        }
        // The host it is added to: this very start of it.
        let host_then = host_now(host);
        // Until the host answers, as for a process that is not up yet: a
        // moment while it starts is routine; a long wait is said.
        let answer = match host_order(host, &add) {
            Ok(a) => a,
            Err(e) => {
                let (since, said) = waiting.get_or_insert_with(|| {
                    crate::debug!("{}: waiting for {host}: {e}", spec.name);
                    (Instant::now(), false)
                });
                if !*said && since.elapsed() > Duration::from_secs(30) {
                    *said = true;
                    eprintln!("victi-shell: {}: still waiting for {host} after 30 s: {e}", spec.name);
                }
                if stop.wait(timing.push_retry) {
                    return Outcome::Stopped;
                }
                continue;
            }
        };
        if waiting.take().is_some_and(|(_, said)| said) {
            eprintln!("victi-shell: {}: {host} answers again", spec.name);
        }
        if !answer.starts_with("ok") {
            // A wrong order (a missing file, a bad option): given up like a
            // program that cannot start.
            eprintln!("victi-shell: {}: {host} refused it: {answer}", spec.name);
            match backoff.on_exit(Duration::ZERO) {
                Decision::Restart { after } => {
                    if stop.wait(after) {
                        return Outcome::Stopped;
                    }
                    continue;
                }
                Decision::GiveUp { failures } => {
                    eprintln!("victi-shell: {}: giving up after {failures} refusals", spec.name);
                    return Outcome::GaveUp;
                }
            }
        }
        // The name its socket took: its own, unless another program has
        // that one (`… it answers as NAME-PID: NAME is taken …`); then the
        // feeds, the inbox and the follow go there, and its own is taken
        // back once it is free.
        let target = answers_as(&answer).unwrap_or(&spec.say_name).to_owned();
        if target == spec.say_name {
            crate::debug!("{}: {answer} in {host}", spec.name);
        } else {
            eprintln!(
                "victi-shell: {}: in {host} it answers as {target}: another program has {}",
                spec.name, spec.say_name
            );
        }
        pid.set_name(&target);
        match &host_then {
            Some(h) => pid.set(h.pid),
            None => {
                if let Ok(hello) = host_order(host, "hello")
                    && let Some(p) = hello.split(" pid ").nth(1).and_then(|r| r.split_whitespace().next())
                {
                    pid.set(p.parse().unwrap_or(0));
                }
            }
        }
        // What the host's look said last, when this scene was added.
        let mut seen = look.number();
        let mut starts = STARTS.load(Ordering::SeqCst);
        // A look of its own that is due: after a host started again, until it answers.
        let mut retry: Option<Instant> = None;
        let watched = tend(spec, &target, timing, stop, say, &mut || {
            let now = Instant::now();
            let started = STARTS.load(Ordering::SeqCst);
            // Another start of the host than the one it was added to: lost
            // with the one that went.
            let host_is = host_now(host);
            if let (Some(then), Some(is)) = (&host_then, &host_is)
                && then.pid != is.pid
            {
                return (Some(Watched::Lost), None);
            }
            let down = host_is.is_none() && !host.starts_with('/');
            let list = if started != starts || retry.is_some_and(|t| now >= t) || down {
                // A host may have started anew, without it: asked at once.
                starts = started;
                match host_order(host, "list") {
                    Ok(list) => {
                        retry = None;
                        list
                    }
                    // Not answering: starting again; asked again soon.
                    Err(_) => {
                        retry = Some(now + timing.push_retry);
                        return (None, retry);
                    }
                }
            } else {
                match look.newer_than(seen) {
                    Some((n, list)) => {
                        seen = n;
                        // Its own name back, once the program that had it is gone.
                        if target != spec.say_name && !crate::say::answers(&spec.say_name) {
                            eprintln!(
                                "victi-shell: {}: {} is free again: adding it under it",
                                spec.name, spec.say_name
                            );
                            let _ = host_order(host, &format!("remove {}", spec.say_name));
                            return (Some(Watched::Lost), None);
                        }
                        list
                    }
                    None => return (None, retry),
                }
            };
            match list_line(&list, &spec.say_name) {
                None => (Some(Watched::Lost), None),
                Some(l) => {
                    *pid.line.lock().unwrap() = l.to_owned();
                    (l.starts_with("given-up").then_some(Watched::GaveUp), retry)
                }
            }
        });
        match watched {
            Watched::Stopped => {
                let _ = host_order(host, &format!("remove {}", spec.say_name));
                crate::say::remove_dead_socket(&spec.say_name);
                pid.set(0);
                pid.set_name("");
                return Outcome::Stopped;
            }
            Watched::GaveUp => {
                eprintln!("victi-shell: {}: {host} gave it up", spec.name);
                return Outcome::GaveUp;
            }
            Watched::Lost | Watched::Exited(_) | Watched::Silent => {
                // The host started again: routine, its own start is said.
                crate::debug!("{}: {host} no longer has it: adding it again", spec.name);
                pid.set(0);
                pid.set_name("");
            }
        }
    }
}

/// The name a host's `add` answer says the scene's socket took instead of
/// its own (`ok added NAME (started; it answers as NAME-PID: NAME is taken
/// by another program)`).
pub fn answers_as(answer: &str) -> Option<&str> {
    let rest = answer.split("it answers as ").nth(1)?;
    let name = rest.split([':', ' ', ')']).next()?;
    (!name.is_empty()).then_some(name)
}

/// What `tend`'s check says: whether the scene has gone (how), and when to
/// ask again if nothing rings the bell before (`None`: only then).
type Check<'a> = dyn FnMut() -> (Option<Watched>, Option<Instant>) + 'a;

/// Pushes a scene's feeds, says its inbox, follows it once it answers, and
/// asks `check` whether it is still there whenever the bell rings or the
/// check's own time comes; returns when it is not, or when the group is
/// asked to stop. Between those it sleeps.
fn tend(
    spec: &GroupSpec,
    target: &str,
    timing: &Timing,
    stop: &Stop,
    say: &Arc<dyn Say>,
    check: &mut Check,
) -> Watched {
    let started = Instant::now();
    let mut pushed: Vec<Option<u64>> = vec![None; spec.feeds.len()];
    let mut last_attempt: Option<Instant> = None;
    let mut told_about_failure = false;
    let mut answered = false;
    // The follower's own thread lives as long as this child; its connection
    // is shut down to wake it when the child is done with.
    let alive = Arc::new(AtomicBool::new(true));
    let following: Arc<Mutex<Option<std::os::unix::net::UnixStream>>> = Arc::default();
    let mut follower: Option<std::thread::JoinHandle<()>> = None;
    let mut rung = BELL.heard();
    let result = loop {
        let (gone, look_again) = check();
        if let Some(w) = gone {
            break w;
        }

        let due = last_attempt.is_none_or(|t| t.elapsed() >= timing.push_retry);
        let snapshots: Vec<(u64, Vec<String>)> = spec.feeds.iter().map(|f| f.snapshot()).collect();
        let stale = snapshots
            .iter()
            .zip(&pushed)
            .any(|((v, _), p)| *v > 0 && *p != Some(*v));
        let waiting = !spec.inbox.is_empty();
        // A process that is not a scene (a shell look's own) has no name to
        // be told things by: nothing is said to it, and nothing knocks.
        if !target.is_empty() && due && (stale || waiting || !answered) {
            last_attempt = Some(Instant::now());
            // Every stale feed in one batch, in the order they are listed
            // (the theme first), then what waits in the inbox.
            let mut lines = Vec::new();
            for ((v, l), p) in snapshots.iter().zip(&pushed) {
                if *v > 0 && *p != Some(*v) {
                    lines.extend(l.iter().cloned());
                }
            }
            let orders = spec.inbox.take();
            lines.extend(orders.iter().cloned());
            // With nothing to say, a `hello` is how it is known the scene is up.
            if lines.is_empty() {
                lines.push("hello".into());
            }
            match say.say(target, &lines) {
                Ok(()) => {
                    if !orders.is_empty() {
                        crate::debug!("{}: said to it: {}", spec.name, orders.join(" | "));
                    }
                    answered = true;
                    for ((v, _), p) in snapshots.iter().zip(pushed.iter_mut()) {
                        if *v > 0 {
                            *p = Some(*v);
                        }
                    }
                }
                Err(e) => {
                    spec.inbox.put_back(orders);
                    // The scene may not be listening yet: try again soon. Say so
                    // only if it stays silent for long.
                    if started.elapsed() > Duration::from_secs(5) && !told_about_failure {
                        told_about_failure = true;
                        eprintln!("victi-shell: {}: cannot reach the scene: {e}", spec.name);
                    }
                }
            }
        }

        if answered
            && follower.is_none()
            && let Some(f) = &spec.follow
        {
            let (scene, f, alive, following) = (target.to_owned(), f.clone(), alive.clone(), following.clone());
            let name = spec.name.clone();
            follower = std::thread::Builder::new()
                .name(format!("follow-{name}"))
                .spawn(move || {
                    // A scene restarts its socket only with itself, so one
                    // connection is enough; a few tries cover a slow start.
                    for _ in 0..20 {
                        if !alive.load(Ordering::SeqCst) {
                            return;
                        }
                        // Kept where `tend` shuts it down when it is done,
                        // unless it is done already.
                        let keep = |stream: &std::os::unix::net::UnixStream| {
                            let mut slot = following.lock().unwrap();
                            *slot = stream.try_clone().ok();
                            alive.load(Ordering::SeqCst)
                        };
                        match crate::say::follow(&scene, &f.prefixes, &keep, &*f.heard) {
                            Ok(()) => return,
                            Err(_) => std::thread::sleep(Duration::from_millis(250)),
                        }
                    }
                    eprintln!("victi-shell: {name}: cannot follow the scene");
                })
                .ok();
        }

        // Asleep until the bell rings (a feed, an order, the stop, the
        // child's exit), a push to retry is due, or the check's own time.
        let unsaid = spec
            .feeds
            .iter()
            .zip(&pushed)
            .any(|(f, p)| f.version() > 0 && *p != Some(f.version()))
            || !spec.inbox.is_empty()
            || !answered;
        let retry = last_attempt.filter(|_| unsaid).map(|t| t + timing.push_retry);
        let wake = [retry, look_again].into_iter().flatten().min();
        if stop.is_set() {
            break Watched::Stopped;
        }
        rung = BELL.wait(rung, wake);
        if stop.is_set() {
            break Watched::Stopped;
        }
    };
    alive.store(false, Ordering::SeqCst);
    if let Some(stream) = following.lock().unwrap().take() {
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    if let Some(f) = follower {
        let _ = f.join();
    }
    result
}

/// SIGTERM, then SIGKILL if the child has not left after `grace`.
fn terminate(child: &mut Child, grace: Duration) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: kill(2) takes plain integers and has no memory effects.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Starts a group on its own thread.
/// `ended` is called when the thread is about to end (to wake whoever looks
/// at how groups ended).
pub fn spawn_group(
    spec: GroupSpec,
    timing: Timing,
    stop: Arc<Stop>,
    say: Arc<dyn Say>,
    pid: Arc<Pid>,
    ended: impl FnOnce() + Send + 'static,
) -> std::thread::JoinHandle<Outcome> {
    std::thread::Builder::new()
        .name(format!("group-{}", spec.name))
        .spawn(move || {
            let outcome = run_group(&spec, &timing, &stop, &say, &pid);
            ended();
            outcome
        })
        .expect("cannot start a thread")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::atomic::AtomicUsize;

    fn sh(name: &str, script: &str, feeds: Vec<Arc<Feed>>) -> GroupSpec {
        GroupSpec {
            name: name.to_owned(),
            program: "sh".into(),
            args: vec!["-c".into(), script.into()],
            say_name: format!("test-{name}"),
            feeds,
            inbox: Arc::new(Inbox::default()),
            follow: None,
            hosted: None,
            on_fault: None,
            host_role: None,
            env: Vec::new(),
        }
    }

    fn fast() -> Timing {
        Timing {
            policy: Policy {
                initial_backoff: Duration::from_millis(5),
                max_backoff: Duration::from_millis(20),
                stable_after: Duration::from_millis(400),
                max_quick_failures: 3,
                burst_exits: 100,
                burst_window: Duration::from_secs(60),
                burst_backoff: Duration::from_millis(50),
                burst_max: Duration::from_millis(200),
            },
            tick: Duration::from_millis(5),
            push_retry: Duration::from_millis(10),
            grace: Duration::from_millis(500),
            host_look: Duration::from_millis(50),
            host_ready: Duration::from_secs(5),
            ready_backoff: Duration::from_millis(20),
            ready_backoff_max: Duration::from_millis(100),
        }
    }

    /// Records what it was told (but not the `hello`s), and can fail the first few times.
    #[derive(Default)]
    struct Recorder {
        told: Mutex<Vec<(String, Vec<String>)>>,
        fail_first: AtomicUsize,
        attempts: AtomicUsize,
    }

    impl Say for Recorder {
        fn say(&self, scene: &str, lines: &[String]) -> io::Result<()> {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            if self.fail_first.load(Ordering::SeqCst) > 0 {
                self.fail_first.fetch_sub(1, Ordering::SeqCst);
                return Err(io::Error::other("not listening yet"));
            }
            if lines != ["hello"] {
                self.told.lock().unwrap().push((scene.to_owned(), lines.to_vec()));
            }
            Ok(())
        }
    }

    fn run(spec: &GroupSpec, timing: &Timing, say: Arc<dyn Say>) -> Outcome {
        run_group(spec, timing, &Stop::default(), &say, &Pid::default())
    }

    fn spawn(spec: GroupSpec, timing: Timing, stop: Arc<Stop>, say: Arc<dyn Say>) -> std::thread::JoinHandle<Outcome> {
        spawn_group(spec, timing, stop, say, Arc::new(Pid::default()), || {})
    }

    fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !ok() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_child_that_keeps_failing_is_given_up() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        let spec = sh("failing", &format!("echo run >> {}; exit 1", log.display()), vec![]);
        assert_eq!(run(&spec, &fast(), Arc::new(Recorder::default())), Outcome::GaveUp);
        // max_quick_failures is 3: it ran three times, and no more.
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 3);
    }

    #[test]
    fn a_program_that_cannot_start_is_given_up() {
        let mut spec = sh("missing", "", vec![]);
        spec.program = "/nonexistent/victi-test-program".into();
        spec.args = vec![];
        assert_eq!(run(&spec, &fast(), Arc::new(Recorder::default())), Outcome::GaveUp);
    }

    #[test]
    fn a_child_that_ran_long_enough_is_restarted_without_limit() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        // Each run lasts longer than stable_after, so none counts as a quick failure.
        let spec = sh(
            "steady",
            &format!("echo run >> {}; sleep 0.5; exit 1", log.display()),
            vec![],
        );
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, fast(), stop.clone(), Arc::new(Recorder::default()));
        wait_until("four runs", || {
            std::fs::read_to_string(&log).map_or(0, |s| s.lines().count()) >= 4
        });
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    /// Nothing to do, the group sleeps; a feed that changes and a child
    /// that exits wake it at once (a tick of ten seconds would not).
    #[test]
    fn an_idle_group_sleeps_and_a_feed_or_an_exit_wakes_it() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let feed = Arc::new(Feed::new(vec!["fact a 1".into()]));
        let spec = sh(
            "idle",
            &format!("echo $$ > {}; exec sleep 30", pid_file.display()),
            vec![feed.clone()],
        );
        let mut timing = fast();
        timing.tick = Duration::from_secs(10);
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, timing, stop.clone(), say.clone());
        wait_until("the feed said", || !say.told.lock().unwrap().is_empty());
        std::thread::sleep(Duration::from_millis(200));
        let said = say.attempts.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            say.attempts.load(Ordering::SeqCst),
            said,
            "it said something with nothing to say"
        );
        feed.set(vec!["fact a 2".into()]);
        let t = Instant::now();
        wait_until("the change said", || {
            say.told.lock().unwrap().iter().any(|(_, l)| l == &["fact a 2"])
        });
        assert!(t.elapsed() < Duration::from_secs(2));
        let first: i32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
        let t = Instant::now();
        // SAFETY: a signal to the group's own child.
        unsafe { libc::kill(first, libc::SIGKILL) };
        wait_until("a new child", || {
            std::fs::read_to_string(&pid_file)
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .is_some_and(|p| p != first)
        });
        assert!(t.elapsed() < Duration::from_secs(2), "the exit was seen late");
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn stopping_ends_the_child() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let spec = sh(
            "sleeper",
            &format!("echo $$ > {}; exec sleep 30", pid_file.display()),
            vec![],
        );
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, fast(), stop.clone(), Arc::new(Recorder::default()));
        wait_until("the child to start", || {
            std::fs::read_to_string(&pid_file).is_ok_and(|s| !s.trim().is_empty())
        });
        let pid: i32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
        let before = Instant::now();
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
        assert!(before.elapsed() < Duration::from_secs(5));
        // SAFETY: signal 0 only checks whether the process exists.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "the child is still running");
    }

    #[test]
    fn a_child_that_ignores_sigterm_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let ready = dir.path().join("ready");
        let spec = sh(
            "stubborn",
            &format!("trap '' TERM; touch {}; while :; do sleep 0.05; done", ready.display()),
            vec![],
        );
        let mut timing = fast();
        timing.grace = Duration::from_millis(200);
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, timing, stop.clone(), Arc::new(Recorder::default()));
        wait_until("the child to start", || ready.exists());
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn feeds_are_pushed_when_the_child_starts_and_when_they_change() {
        let theme = Arc::new(Feed::new(vec!["fact scheme dark".into()]));
        let state = Arc::new(Feed::default());
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let handle = spawn(
            sh("themed", "exec sleep 30", vec![theme.clone(), state.clone()]),
            fast(),
            stop.clone(),
            say.clone(),
        );

        wait_until("the first push", || say.told.lock().unwrap().len() == 1);
        assert_eq!(
            say.told.lock().unwrap()[0],
            ("test-themed".to_owned(), vec!["fact scheme dark".to_owned()])
        );

        // The same lines again change nothing; new ones are pushed, and only
        // the feed that changed.
        theme.set(vec!["fact scheme dark".into()]);
        state.set(vec!["fact wm.present true".into()]);
        wait_until("the second push", || say.told.lock().unwrap().len() == 2);
        assert_eq!(say.told.lock().unwrap()[1].1, vec!["fact wm.present true".to_owned()]);
        theme.set(vec!["fact scheme light".into()]);
        wait_until("the third push", || say.told.lock().unwrap().len() == 3);
        assert_eq!(say.told.lock().unwrap()[2].1, vec!["fact scheme light".to_owned()]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(say.told.lock().unwrap().len(), 3);

        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn the_inbox_is_said_once_after_the_feeds() {
        let theme = Arc::new(Feed::new(vec!["fact scheme dark".into()]));
        let spec = sh("orders", "exec sleep 30", vec![theme]);
        let inbox = spec.inbox.clone();
        inbox.push("emit toggle".into());
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, fast(), stop.clone(), say.clone());
        wait_until("the first push", || !say.told.lock().unwrap().is_empty());
        assert_eq!(say.told.lock().unwrap()[0].1, ["fact scheme dark", "emit toggle"]);
        inbox.push("emit close".into());
        wait_until("the order", || say.told.lock().unwrap().len() == 2);
        assert_eq!(say.told.lock().unwrap()[1].1, ["emit close"]);
        stop.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_push_that_fails_is_tried_again() {
        let theme = Arc::new(Feed::new(vec!["fact high_contrast true".into()]));
        let say = Arc::new(Recorder::default());
        say.fail_first.store(3, Ordering::SeqCst);
        let stop = Arc::new(Stop::default());
        let handle = spawn(
            sh("late", "exec sleep 30", vec![theme]),
            fast(),
            stop.clone(),
            say.clone(),
        );
        wait_until("a successful push", || !say.told.lock().unwrap().is_empty());
        assert_eq!(say.attempts.load(Ordering::SeqCst), 4);
        stop.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_restarted_child_is_told_the_feeds_again() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        // Lives long enough to be pushed to, then exits: it will be started again.
        let theme = Arc::new(Feed::new(vec!["fact scheme dark".into()]));
        let spec = sh(
            "again",
            &format!("echo run >> {}; sleep 0.3", log.display()),
            vec![theme],
        );
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let mut timing = fast();
        timing.policy.stable_after = Duration::from_millis(100);
        let handle = spawn(spec, timing, stop.clone(), say.clone());
        wait_until("two pushes", || say.told.lock().unwrap().len() >= 2);
        stop.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_hosts_words_and_lines_are_read() {
        assert_eq!(host_word("plain"), "plain");
        assert_eq!(host_word("/my scenes/bar.scn"), "\"/my scenes/bar.scn\"");
        assert_eq!(host_word("a\"b\\c"), "\"a\\\"b\\\\c\"");
        let list = "victi-bar-DP-1 running gen 2 up 31.2s restarts 1 scene /s/bar.scn\nvicti-osd given-up last-failure \"x\"\nok 2 scenes";
        assert_eq!(
            list_line(list, "victi-bar-DP-1"),
            Some("running gen 2 up 31.2s restarts 1 scene /s/bar.scn")
        );
        assert_eq!(list_line(list, "victi-osd"), Some("given-up last-failure \"x\""));
        assert_eq!(list_line(list, "victi-bar"), None);
    }

    /// A stand-in host on a socket: answers `add`, `list` (with what was
    /// added, until told to forget), `hello`, `remove`; records the orders.
    fn fake_host(dir: &std::path::Path, name: &str) -> (Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::os::unix::net::UnixListener::bind(dir.join(format!("{name}.sock"))).unwrap();
        let orders = Arc::new(Mutex::new(Vec::new()));
        let forget = Arc::new(AtomicBool::new(false));
        let (o, f) = (orders.clone(), forget.clone());
        std::thread::spawn(move || {
            let mut added: Vec<String> = Vec::new();
            for stream in listener.incoming().map_while(Result::ok) {
                let mut w = stream.try_clone().unwrap();
                let mut line = String::new();
                BufReader::new(stream).read_line(&mut line).unwrap();
                let line = line.trim().to_owned();
                if f.swap(false, Ordering::SeqCst) {
                    added.clear();
                }
                let answer = match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                    ["add", n, ..] => {
                        added.push((*n).to_owned());
                        format!("ok added {n} (started)")
                    }
                    ["remove", n] => {
                        added.retain(|a| a != n);
                        format!("ok removed {n}")
                    }
                    ["list"] => {
                        added
                            .iter()
                            .map(|a| format!("{a} running gen 1 up 1.0s restarts 0 scene x\n"))
                            .collect::<String>()
                            + "ok"
                    }
                    ["hello"] => "scaena 0.7 · host h · pid 4242 · 1 scenes".to_owned(),
                    _ => "? what".to_owned(),
                };
                o.lock().unwrap().push(line);
                let _ = writeln!(w, "{answer}");
            }
        });
        (orders, forget)
    }

    #[test]
    fn a_hosted_scene_is_added_added_again_when_lost_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (orders, forget) = fake_host(dir.path(), "test-host");
        let mut spec = sh("hosted", "", vec![]);
        // By its path: other tests point PLEAMAR_SOCKETS elsewhere meanwhile.
        spec.hosted = Some(dir.path().join("test-host.sock").display().to_string());
        spec.say_name = "test-hosted-scene".into();
        spec.args = vec!["--scene".into(), "/my scenes/a.scn".into()];
        let stop = Arc::new(Stop::default());
        let pid = Arc::new(Pid::default());
        let handle = spawn_group(
            spec,
            fast(),
            stop.clone(),
            Arc::new(Recorder::default()),
            pid.clone(),
            || {},
        );
        let adds = |o: &Arc<Mutex<Vec<String>>>| o.lock().unwrap().iter().filter(|l| l.starts_with("add ")).count();
        wait_until("the add", || adds(&orders) == 1);
        assert!(orders.lock().unwrap()[0].ends_with("--scene \"/my scenes/a.scn\""));
        wait_until("the host's pid and line", || {
            pid.get() == 4242 && pid.line().starts_with("running gen 1")
        });
        // The host starts again and no longer has it: added again.
        forget.store(true, Ordering::SeqCst);
        wait_until("a second add", || adds(&orders) == 2);
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
        assert!(orders.lock().unwrap().iter().any(|l| l == "remove test-hosted-scene"));
    }

    /// A stand-in for a `scaena host` that one of its scenes breaks: it
    /// says what scaena's host says before it leaves over a protocol
    /// error, after `run` seconds, and exits with 1. Each start is a line
    /// of `log` (its time in nanoseconds).
    fn breaking_host(
        name: &str,
        scene: &str,
        log: &std::path::Path,
        run: &str,
    ) -> (GroupSpec, Arc<Mutex<Vec<String>>>) {
        let script = format!(
            "date +%s%N >> {log}; echo 'host   · the compositor ended the connection over a protocol error of scene {scene} (wl_surface@208: error 2: attached buffer is not a multiple of the scale): every scene leaves with it, and the host exits with 1 for its keeper to start it again' >&2; sleep {run}; date +%s%N >> {log}.ends; exit 1",
            log = log.display()
        );
        let mut spec = sh(name, &script, vec![]);
        let heard: Arc<Mutex<Vec<String>>> = Arc::default();
        let h = heard.clone();
        spec.on_fault = Some(Arc::new(move |scene: &str| h.lock().unwrap().push(scene.to_owned())));
        (spec, heard)
    }

    fn starts(log: &std::path::Path) -> Vec<u128> {
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    }

    /// The host names the scene that broke the protocol as it leaves: the
    /// shell hears it after each such exit, and starts the host again.
    #[test]
    fn a_host_names_the_scene_that_broke_it_and_is_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        let (spec, heard) = breaking_host("host-breaks", "victi-bar-DP-1", &log, "0.45");
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, fast(), stop.clone(), Arc::new(Recorder::default()));
        wait_until("three protocol errors heard", || heard.lock().unwrap().len() >= 3);
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
        assert!(starts(&log).len() >= 3);
        assert!(
            heard.lock().unwrap().iter().all(|s| s == "victi-bar-DP-1"),
            "{:?}",
            heard.lock().unwrap()
        );
    }

    /// A host that leaves for another reason (or a scene's words that only
    /// look like the host's) names nobody.
    #[test]
    fn a_host_that_leaves_otherwise_names_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        let mut spec = sh(
            "host-quiet",
            &format!(
                "echo run >> {}; echo 'bar    · the compositor ended the connection over a protocol error of scene victi-osd (x)' >&2; exit 1",
                log.display()
            ),
            vec![],
        );
        let heard: Arc<Mutex<Vec<String>>> = Arc::default();
        let h = heard.clone();
        spec.on_fault = Some(Arc::new(move |scene: &str| h.lock().unwrap().push(scene.to_owned())));
        assert_eq!(run(&spec, &fast(), Arc::new(Recorder::default())), Outcome::GaveUp);
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 3);
        assert!(heard.lock().unwrap().is_empty());
    }

    /// A host that a scene breaks over and over runs long enough each time
    /// not to count as failing quickly, and would be restarted at once
    /// forever; more than `burst_exits` exits within `burst_window` and the
    /// restarts wait, longer and longer (it does not spin).
    #[test]
    fn a_host_that_keeps_breaking_is_slowed_down() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        let (spec, heard) = breaking_host("host-loop", "victi-osd", &log, "0.45");
        let mut timing = fast();
        timing.policy.burst_exits = 2;
        timing.policy.burst_window = Duration::from_secs(30);
        timing.policy.burst_backoff = Duration::from_millis(600);
        timing.policy.burst_max = Duration::from_millis(1200);
        let stop = Arc::new(Stop::default());
        let handle = spawn(spec, timing, stop.clone(), Arc::new(Recorder::default()));
        wait_until("five starts", || starts(&log).len() >= 5);
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
        let t = starts(&log);
        let ends = starts(&log.with_extension("ends"));
        // From a run's end (its last line) to the next start: the wait the
        // keeper chose, and what starting a shell took, never the run
        // itself, whose length a busy machine stretches.
        let wait = |i: usize| ((t[i + 1] - ends[i]) / 1_000_000) as u64;
        eprintln!(
            "start to start {:?} ms, end to start {:?} ms",
            (0..4).map(|i| (t[i + 1] - t[i]) / 1_000_000).collect::<Vec<_>>(),
            (0..4).map(wait).collect::<Vec<_>>()
        );
        // Restarted after 5 ms twice, then after 0.6 s, 1.2 s, 1.2 s: the
        // quick ones stay well under the first wait.
        assert!(wait(0) < 600 && wait(1) < 600, "{} {}", wait(0), wait(1));
        assert!(
            wait(2) >= 600,
            "the third exit in the window did not wait: {} ms",
            wait(2)
        );
        assert!(wait(3) >= 1200, "the wait did not grow: {} ms", wait(3));
        assert!(heard.lock().unwrap().len() >= 4);
    }

    /// A host that never says where it listens is stopped after
    /// `host_ready` and started again under a new name, with a growing
    /// wait, and the status says so; it is never given up.
    #[test]
    fn a_host_that_does_not_answer_is_started_again_under_a_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        let mut spec = sh(
            "silent-host",
            &format!("echo \"$0 $*\" >> {}; exec sleep 30", log.display()),
            vec![],
        );
        spec.args.push("x".into());
        spec.host_role = Some("test-silent".into());
        let mut timing = fast();
        timing.host_ready = Duration::from_millis(300);
        timing.policy.max_quick_failures = 1;
        let stop = Arc::new(Stop::default());
        let pid = Arc::new(Pid::default());
        let handle = spawn_group(
            spec,
            timing,
            stop.clone(),
            Arc::new(Recorder::default()),
            pid.clone(),
            || {},
        );
        let runs = || {
            std::fs::read_to_string(&log)
                .map(|s| s.lines().map(str::to_owned).collect::<Vec<_>>())
                .unwrap_or_default()
        };
        wait_until("four starts", || runs().len() >= 4);
        assert!(pid.note().contains("did not answer within"), "{}", pid.note());
        assert!(host_now("test-silent").is_none());
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
        let names: Vec<String> = runs()
            .iter()
            .map(|l| l.rsplit(' ').next().unwrap().to_owned())
            .collect();
        let me = std::process::id();
        assert!(
            names.iter().all(|n| n.starts_with(&format!("test-silent.{me}."))),
            "{names:?}"
        );
        let mut unique = names.clone();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "a name used twice: {names:?}");
    }

    #[test]
    fn a_closed_scenes_wait_for_a_monitor_is_routine() {
        assert!(routine_warning(
            "warning: none of the monitors asked for ([Named([])]) is plugged in; waiting for one to appear"
        ));
        assert!(routine_warning(
            "warning: none of the monitors asked for ([Named([]), Named([])]) is plugged in; waiting for one to appear"
        ));
        assert!(!routine_warning(
            "warning: none of the monitors asked for ([Named([\"DP-1\"])]) is plugged in; waiting for one to appear"
        ));
        assert!(!routine_warning("warning: something else"));
    }

    #[test]
    fn stop_wakes_a_sleeper_at_once() {
        let stop = Arc::new(Stop::default());
        let s = stop.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            s.trigger();
        });
        let begun = Instant::now();
        assert!(stop.wait(Duration::from_secs(10)));
        assert!(begun.elapsed() < Duration::from_secs(5));
        t.join().unwrap();
    }
}
