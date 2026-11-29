//! One group of scenes: a child process that is kept running, restarted with
//! a back-off when it exits, given up on after repeated quick failures, told
//! its feeds whenever they change and its inbox as it fills, and followed
//! for what it asks of the shell.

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
}

impl GroupSpec {
    /// What tells two specs apart for a restart: the program and its arguments.
    pub fn signature(&self) -> (OsString, Vec<OsString>) {
        (self.program.clone(), self.args.clone())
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

/// The pid of a group's running child, 0 when none (for `victi-shell msg status`).
#[derive(Default)]
pub struct Pid(AtomicU32);

impl Pid {
    pub fn get(&self) -> u32 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Runs the group until it is stopped or given up.
pub fn run_group(spec: &GroupSpec, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>, pid: &Pid) -> Outcome {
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
}

/// Looks after a running child: pushes its feeds, says its inbox, follows
/// it once it answers, notices when it exits, and ends it when asked to stop.
fn watch_child(child: &mut Child, spec: &GroupSpec, timing: &Timing, stop: &Stop, say: &Arc<dyn Say>) -> Watched {
    let started = Instant::now();
    let mut pushed: Vec<Option<u64>> = vec![None; spec.feeds.len()];
    let mut last_attempt: Option<Instant> = None;
    let mut told_about_failure = false;
    let mut answered = false;
    // The follower's own thread lives as long as this child.
    let alive = Arc::new(AtomicBool::new(true));
    let mut follower: Option<std::thread::JoinHandle<()>> = None;
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Watched::Exited(status.to_string()),
            Ok(None) => {}
            Err(e) => break Watched::Exited(format!("cannot be waited for: {e}")),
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
            terminate(child, timing.grace);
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
