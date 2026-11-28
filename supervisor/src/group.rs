//! One group of scenes: a child process that is kept running, restarted with
//! a back-off when it exits, given up on after repeated quick failures, and
//! told the theme values whenever they change.

use std::ffi::OsString;
use std::io;
use std::process::{Child, Command};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::policy::{Backoff, Decision, Policy};

/// What to run for a group.
#[derive(Debug, Clone)]
pub struct GroupSpec {
    /// Used in messages.
    pub name: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// The name the child answers to on its control socket (`scaena --say NAME`).
    pub say_name: String,
}

/// Sends command lines to a running scene.
pub trait Say: Send + Sync {
    fn say(&self, scene: &str, lines: &[String]) -> io::Result<()>;
}

/// `scaena --say SCENE LINE...`: the lines go down one connection, in order.
pub struct ScaenaSay {
    pub scaena: OsString,
}

impl Say for ScaenaSay {
    fn say(&self, scene: &str, lines: &[String]) -> io::Result<()> {
        let out = Command::new(&self.scaena).arg("--say").arg(scene).args(lines).output()?;
        if out.status.success() {
            Ok(())
        } else {
            let why = String::from_utf8_lossy(&out.stderr);
            Err(io::Error::other(why.trim().to_owned()))
        }
    }
}

/// The theme as command lines, shared by every group. It has a version, so a
/// group can tell what it has already pushed.
#[derive(Default)]
pub struct Theme {
    state: Mutex<(u64, Vec<String>)>,
}

impl Theme {
    /// Replaces the lines. The version moves only when they changed.
    pub fn set(&self, lines: Vec<String>) {
        let mut s = self.state.lock().unwrap();
        if s.1 != lines {
            s.0 += 1;
            s.1 = lines;
        }
    }

    /// The version (0 until the first `set`) and the lines.
    pub fn snapshot(&self) -> (u64, Vec<String>) {
        self.state.lock().unwrap().clone()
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
    /// How long to wait between attempts to push the theme.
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

/// Runs the group until it is stopped or given up.
pub fn run_group(spec: &GroupSpec, timing: &Timing, stop: &Stop, theme: &Theme, say: &dyn Say) -> Outcome {
    let mut backoff = Backoff::new(timing.policy);
    loop {
        if stop.is_set() {
            return Outcome::Stopped;
        }
        let started = Instant::now();
        let ran_for = match Command::new(&spec.program).args(&spec.args).spawn() {
            Ok(mut child) => {
                eprintln!("victi-shell: {}: started (pid {})", spec.name, child.id());
                match watch_child(&mut child, spec, timing, stop, theme, say) {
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
                eprintln!("victi-shell: {}: giving up after {failures} quick failures in a row", spec.name);
                return Outcome::GaveUp;
            }
        }
    }
}

enum Watched {
    Stopped,
    Exited(String),
}

/// Looks after a running child: pushes the theme, notices when it exits, and
/// ends it when asked to stop.
fn watch_child(child: &mut Child, spec: &GroupSpec, timing: &Timing, stop: &Stop, theme: &Theme, say: &dyn Say) -> Watched {
    let started = Instant::now();
    let mut pushed: Option<u64> = None;
    let mut last_attempt: Option<Instant> = None;
    let mut told_about_failure = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Watched::Exited(status.to_string()),
            Ok(None) => {}
            Err(e) => return Watched::Exited(format!("cannot be waited for: {e}")),
        }

        let (version, lines) = theme.snapshot();
        let due = last_attempt.is_none_or(|t| t.elapsed() >= timing.push_retry);
        if version > 0 && pushed != Some(version) && due {
            last_attempt = Some(Instant::now());
            match say.say(&spec.say_name, &lines) {
                Ok(()) => pushed = Some(version),
                // The scene may not be listening yet: try again soon. Say so only
                // if it stays silent for long.
                Err(e) if started.elapsed() > Duration::from_secs(5) && !told_about_failure => {
                    told_about_failure = true;
                    eprintln!("victi-shell: {}: cannot reach the scene to set the theme: {e}", spec.name);
                }
                Err(_) => {}
            }
        }

        if stop.wait(timing.tick) {
            terminate(child, timing.grace);
            return Watched::Stopped;
        }
    }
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
pub fn spawn_group(spec: GroupSpec, timing: Timing, stop: Arc<Stop>, theme: Arc<Theme>, say: Arc<dyn Say>) -> std::thread::JoinHandle<Outcome> {
    std::thread::Builder::new()
        .name(format!("group-{}", spec.name))
        .spawn(move || run_group(&spec, &timing, &stop, &theme, say.as_ref()))
        .expect("cannot start a thread")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sh(name: &str, script: &str) -> GroupSpec {
        GroupSpec {
            name: name.to_owned(),
            program: "sh".into(),
            args: vec!["-c".into(), script.into()],
            say_name: format!("test-{name}"),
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

    /// Records what it was told, and can fail the first few times.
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
            self.told.lock().unwrap().push((scene.to_owned(), lines.to_vec()));
            Ok(())
        }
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
        let spec = sh("failing", &format!("echo run >> {}; exit 1", log.display()));
        let outcome = run_group(&spec, &fast(), &Stop::default(), &Theme::default(), &Recorder::default());
        assert_eq!(outcome, Outcome::GaveUp);
        // max_quick_failures is 3: it ran three times, and no more.
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 3);
    }

    #[test]
    fn a_program_that_cannot_start_is_given_up() {
        let spec = GroupSpec {
            name: "missing".into(),
            program: "/nonexistent/victi-test-program".into(),
            args: vec![],
            say_name: "missing".into(),
        };
        let outcome = run_group(&spec, &fast(), &Stop::default(), &Theme::default(), &Recorder::default());
        assert_eq!(outcome, Outcome::GaveUp);
    }

    #[test]
    fn a_child_that_ran_long_enough_is_restarted_without_limit() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        // Each run lasts longer than stable_after, so none counts as a quick failure.
        let spec = sh("steady", &format!("echo run >> {}; sleep 0.5; exit 1", log.display()));
        let stop = Arc::new(Stop::default());
        let handle = spawn_group(spec, fast(), stop.clone(), Arc::new(Theme::default()), Arc::new(Recorder::default()));
        wait_until("four runs", || std::fs::read_to_string(&log).map_or(0, |s| s.lines().count()) >= 4);
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn stopping_ends_the_child() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let spec = sh("sleeper", &format!("echo $$ > {}; exec sleep 30", pid_file.display()));
        let stop = Arc::new(Stop::default());
        let handle = spawn_group(spec, fast(), stop.clone(), Arc::new(Theme::default()), Arc::new(Recorder::default()));
        wait_until("the child to start", || std::fs::read_to_string(&pid_file).is_ok_and(|s| !s.trim().is_empty()));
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
        let spec = sh("stubborn", &format!("trap '' TERM; touch {}; while :; do sleep 0.05; done", ready.display()));
        let mut timing = fast();
        timing.grace = Duration::from_millis(200);
        let stop = Arc::new(Stop::default());
        let handle = spawn_group(spec, timing, stop.clone(), Arc::new(Theme::default()), Arc::new(Recorder::default()));
        wait_until("the child to start", || ready.exists());
        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn the_theme_is_pushed_when_the_child_starts_and_when_it_changes() {
        let theme = Arc::new(Theme::default());
        theme.set(vec!["fact scheme dark".into()]);
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let handle = spawn_group(sh("themed", "exec sleep 30"), fast(), stop.clone(), theme.clone(), say.clone());

        wait_until("the first push", || say.told.lock().unwrap().len() == 1);
        assert_eq!(say.told.lock().unwrap()[0], ("test-themed".to_owned(), vec!["fact scheme dark".to_owned()]));

        // The same lines again change nothing; new ones are pushed.
        theme.set(vec!["fact scheme dark".into()]);
        theme.set(vec!["fact scheme light".into()]);
        wait_until("the second push", || say.told.lock().unwrap().len() == 2);
        assert_eq!(say.told.lock().unwrap()[1].1, vec!["fact scheme light".to_owned()]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(say.told.lock().unwrap().len(), 2);

        stop.trigger();
        assert_eq!(handle.join().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn a_push_that_fails_is_tried_again() {
        let theme = Arc::new(Theme::default());
        theme.set(vec!["fact high_contrast true".into()]);
        let say = Arc::new(Recorder::default());
        say.fail_first.store(3, Ordering::SeqCst);
        let stop = Arc::new(Stop::default());
        let handle = spawn_group(sh("late", "exec sleep 30"), fast(), stop.clone(), theme, say.clone());
        wait_until("a successful push", || !say.told.lock().unwrap().is_empty());
        assert_eq!(say.attempts.load(Ordering::SeqCst), 4);
        stop.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_restarted_child_is_told_the_theme_again() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runs");
        // Lives long enough to be pushed to, then exits: it will be started again.
        let spec = sh("again", &format!("echo run >> {}; sleep 0.3", log.display()));
        let theme = Arc::new(Theme::default());
        theme.set(vec!["fact scheme dark".into()]);
        let say = Arc::new(Recorder::default());
        let stop = Arc::new(Stop::default());
        let mut timing = fast();
        timing.policy.stable_after = Duration::from_millis(100);
        let handle = spawn_group(spec, timing, stop.clone(), theme, say.clone());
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
