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
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::feed::{Feed, Inbox};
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
}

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
    /// How often the child is looked at.
    pub tick: Duration,
    /// How long to wait between attempts to push a feed.
    pub push_retry: Duration,
    /// How long a child gets to leave after SIGTERM before it is killed.
    pub grace: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            policy: Policy::default(),
            tick: Duration::from_millis(50),
            push_retry: Duration::from_millis(250),
            grace: Duration::from_secs(2),
        }
    }
}

/// The pid of a group's running child, 0 when none (for `victi-shell msg
/// status`); for a hosted scene, the host's, and its `list` line.
#[derive(Default)]
pub struct Pid(AtomicU32, Mutex<String>);

impl Pid {
    pub fn get(&self) -> u32 {
        self.0.load(Ordering::SeqCst)
    }

    /// What the host says of a hosted scene (`running gen 2 up 31.2s restarts 1 …`).
    pub fn line(&self) -> String {
        self.1.lock().unwrap().clone()
    }
}

/// Runs the group until it is stopped or given up.
pub fn run_group(spec: &GroupSpec, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>, pid: &Pid) -> Outcome {
    if let Some(host) = &spec.hosted {
        return run_hosted(spec, host, timing, stop, say, pid);
    }
    let mut backoff = Backoff::new(timing.policy);
    loop {
        if stop.is_set() {
            return Outcome::Stopped;
        }
        let started = Instant::now();
        let ran_for = match Command::new(&spec.program).args(&spec.args).spawn() {
            Ok(mut child) => {
                eprintln!("victi-shell: {}: started (pid {})", spec.name, child.id());
                pid.0.store(child.id(), Ordering::SeqCst);
                let watched = watch_child(&mut child, spec, timing, stop, say);
                pid.0.store(0, Ordering::SeqCst);
                match watched {
                    Watched::Stopped => return Outcome::Stopped,
                    Watched::Exited(status) => eprintln!("victi-shell: {}: exited ({status})", spec.name),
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
                eprintln!("victi-shell: {}: restarting in {} ms", spec.name, after.as_millis());
                if stop.wait(after) {
                    return Outcome::Stopped;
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

enum Watched {
    Stopped,
    Exited(String),
    /// A hosted scene the host no longer has (the host started again).
    Lost,
    /// A hosted scene the host gave up on.
    GaveUp,
}

/// Looks after a running child: pushes its feeds, says its inbox, follows
/// it once it answers, notices when it exits, and ends it when asked to stop.
fn watch_child(child: &mut Child, spec: &GroupSpec, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>) -> Watched {
    let result = tend(spec, timing, stop, say, &mut || match child.try_wait() {
        Ok(Some(status)) => Some(Watched::Exited(status.to_string())),
        Ok(None) => None,
        Err(e) => Some(Watched::Exited(format!("cannot be waited for: {e}"))),
    });
    if matches!(result, Watched::Stopped) {
        terminate(child, timing.grace);
    }
    result
}

/// One order to a host (its say name, or a socket's path), one answer
/// (every line it answers).
pub fn host_order(host: &str, line: &str) -> std::io::Result<String> {
    use std::io::{Read, Write};
    let path = if host.starts_with('/') {
        std::path::PathBuf::from(host)
    } else {
        crate::say::socket_path(host)?
    };
    let mut s = std::os::unix::net::UnixStream::connect(path)?;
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

/// A scene in a host: added, tended, added again when lost, removed when stopped.
fn run_hosted(spec: &GroupSpec, host: &str, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>, pid: &Pid) -> Outcome {
    let mut backoff = Backoff::new(timing.policy);
    let args: Vec<String> = spec.args.iter().map(|a| host_word(&a.to_string_lossy())).collect();
    let add = format!("add {} {}", spec.say_name, args.join(" "));
    let mut told_waiting = false;
    loop {
        if stop.is_set() {
            return Outcome::Stopped;
        }
        // Until the host answers, as for a process that is not up yet.
        let answer = match host_order(host, &add) {
            Ok(a) => a,
            Err(e) => {
                if !told_waiting {
                    told_waiting = true;
                    eprintln!("victi-shell: {}: waiting for {host}: {e}", spec.name);
                }
                if stop.wait(timing.push_retry) {
                    return Outcome::Stopped;
                }
                continue;
            }
        };
        told_waiting = false;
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
        eprintln!("victi-shell: {}: {answer} in {host}", spec.name);
        if let Ok(hello) = host_order(host, "hello")
            && let Some(p) = hello.split(" pid ").nth(1).and_then(|r| r.split_whitespace().next())
        {
            pid.0.store(p.parse().unwrap_or(0), Ordering::SeqCst);
        }
        let mut last_look = Instant::now();
        let watched = tend(spec, timing, stop, say, &mut || {
            if last_look.elapsed() < Duration::from_secs(1) {
                return None;
            }
            last_look = Instant::now();
            // A host that does not answer is starting again: wait for it.
            let list = host_order(host, "list").ok()?;
            match list_line(&list, &spec.say_name) {
                None => Some(Watched::Lost),
                Some(l) => {
                    *pid.1.lock().unwrap() = l.to_owned();
                    l.starts_with("given-up").then_some(Watched::GaveUp)
                }
            }
        });
        match watched {
            Watched::Stopped => {
                let _ = host_order(host, &format!("remove {}", spec.say_name));
                pid.0.store(0, Ordering::SeqCst);
                return Outcome::Stopped;
            }
            Watched::GaveUp => {
                eprintln!("victi-shell: {}: {host} gave it up", spec.name);
                return Outcome::GaveUp;
            }
            Watched::Lost | Watched::Exited(_) => {
                eprintln!("victi-shell: {}: {host} no longer has it: adding it again", spec.name);
                pid.0.store(0, Ordering::SeqCst);
            }
        }
    }
}

/// Pushes a scene's feeds, says its inbox, follows it once it answers, and
/// asks `check` now and then whether it is still there; returns when it is
/// not, or when the group is asked to stop.
fn tend(
    spec: &GroupSpec,
    timing: &Timing,
    stop: &Stop,
    say: &Arc<dyn Say>,
    check: &mut dyn FnMut() -> Option<Watched>,
) -> Watched {
    let started = Instant::now();
    let mut pushed: Vec<Option<u64>> = vec![None; spec.feeds.len()];
    let mut last_attempt: Option<Instant> = None;
    let mut told_about_failure = false;
    let mut answered = false;
    // The follower's own thread lives as long as this child.
    let alive = Arc::new(AtomicBool::new(true));
    let mut follower: Option<std::thread::JoinHandle<()>> = None;
    let result = loop {
        if let Some(w) = check() {
            break w;
        }

        let due = last_attempt.is_none_or(|t| t.elapsed() >= timing.push_retry);
        let snapshots: Vec<(u64, Vec<String>)> = spec.feeds.iter().map(|f| f.snapshot()).collect();
        let stale = snapshots
            .iter()
            .zip(&pushed)
            .any(|((v, _), p)| *v > 0 && *p != Some(*v));
        let waiting = !spec.inbox.is_empty();
        if due && (stale || waiting || !answered) {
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
            match say.say(&spec.say_name, &lines) {
                Ok(()) => {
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
            let (scene, f, alive) = (spec.say_name.clone(), f.clone(), alive.clone());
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
                        let keep = || alive.load(Ordering::SeqCst);
                        match crate::say::follow(&scene, &f.prefixes, &keep, &*f.heard) {
                            Ok(()) => return,
                            Err(_) => std::thread::sleep(Duration::from_millis(250)),
                        }
                    }
                    eprintln!("victi-shell: {name}: cannot follow the scene");
                })
                .ok();
        }

        if stop.wait(timing.tick) {
            break Watched::Stopped;
        }
    };
    alive.store(false, Ordering::SeqCst);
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
pub fn spawn_group(
    spec: GroupSpec,
    timing: Timing,
    stop: Arc<Stop>,
    say: Arc<dyn Say>,
    pid: Arc<Pid>,
) -> std::thread::JoinHandle<Outcome> {
    std::thread::Builder::new()
        .name(format!("group-{}", spec.name))
        .spawn(move || run_group(&spec, &timing, &stop, &say, &pid))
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
        }
    }

    fn fast() -> Timing {
        Timing {
            policy: Policy {
                initial_backoff: Duration::from_millis(5),
                max_backoff: Duration::from_millis(20),
                stable_after: Duration::from_millis(400),
                max_quick_failures: 3,
            },
            tick: Duration::from_millis(5),
            push_retry: Duration::from_millis(10),
            grace: Duration::from_millis(500),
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
        spawn_group(spec, timing, stop, say, Arc::new(Pid::default()))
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
        let handle = spawn_group(spec, fast(), stop.clone(), Arc::new(Recorder::default()), pid.clone());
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
