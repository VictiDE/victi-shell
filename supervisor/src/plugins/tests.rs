//! The manager: nothing for a plugin that is off, a host per enabled one,
//! the registry fed to the scenes, approvals, a hung host stopped, a crash
//! started again, search across providers.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;

static ENV: Mutex<()> = Mutex::new(());

/// The shell's own binary, beside the test's (built for the integration
/// tests); `None` where it is not.
fn host_exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let p = me.parent()?.parent()?.join("victi-shell");
    p.is_file().then_some(p)
}

struct Env {
    _g: std::sync::MutexGuard<'static, ()>,
    t: tempfile::TempDir,
}

fn env() -> Env {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    // SAFETY: tests that touch the environment hold ENV.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", t.path().join("data"));
        std::env::set_var("XDG_STATE_HOME", t.path().join("state"));
        std::env::set_var("VICTI_PLUGINS_SYSTEM", t.path().join("none"));
    }
    Env { _g: g, t }
}

fn install(e: &Env, id: &str, main: &str, approve: bool) {
    let d = e.t.path().join("data/victi/plugins").join(id);
    std::fs::create_dir_all(&d).unwrap();
    let m = format!(
        "[plugin]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
         [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\", \"applet\", \"search\"]\n"
    );
    std::fs::write(d.join("plugin.toml"), m).unwrap();
    std::fs::write(d.join("main.luau"), main).unwrap();
    if approve {
        plugin::approve(&plugin::find(id).unwrap()).unwrap();
    }
}

fn cfg(ids: &[&str]) -> PluginsConfig {
    PluginsConfig {
        enabled: ids.iter().map(|s| (*s).to_owned()).collect(),
        options: Default::default(),
    }
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < until, "waited 10 s for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn state(p: &Plugins, id: &str) -> String {
    p.with(id, |e| e.state.to_owned()).unwrap_or_default()
}

fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && !std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .unwrap_or_default()
            .contains(") Z ")
}

#[test]
fn with_nothing_enabled_nothing_runs_and_the_feeds_stay_empty() {
    let _e = env();
    let p = Plugins::new();
    p.configure(&cfg(&[]));
    assert_eq!(p.running(), 0);
    assert_eq!(p.bar.snapshot(), (0, Vec::new()));
    assert_eq!(p.widgets.snapshot(), (0, Vec::new()));
    assert_eq!(p.launcher.snapshot(), (0, Vec::new()));
}

#[test]
fn an_unapproved_plugin_is_not_started() {
    let e = env();
    install(&e, "tea", "victi.indicator({ icon = 'coffee' })", false);
    let p = Plugins::new();
    p.configure(&cfg(&["tea"]));
    assert_eq!(state(&p, "tea"), "needs-approval");
    assert_eq!(p.running(), 0);
}

#[test]
fn an_enabled_plugin_runs_shows_its_indicator_and_stops_when_disabled() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    install(
        &e,
        "tea",
        "victi.indicator({ icon = 'coffee', text = '2' }) victi.search(function(q) return { { id = 'a', title = q } } end)",
        true,
    );
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["tea"]));
    wait_for("running", || state(&p, "tea") == "running");
    wait_for("the indicator", || {
        p.bar.snapshot().1.iter().any(|l| l.contains("\"text\":\"2\""))
    });
    let pid = p.with("tea", |e| e.pid).unwrap();
    assert!(alive(pid));
    // Search.
    let hits = p.search("hello");
    assert_eq!(hits[0]["title"], "hello");
    assert_eq!(hits[0]["key"], "tea");
    p.configure(&cfg(&[]));
    wait_for("its process gone", || !alive(pid));
    assert!(p.bar.snapshot().1.iter().any(|l| l == "text plugins.bar []"));
}

#[test]
fn a_host_that_does_not_answer_is_stopped_and_started_again() {
    let e = env();
    install(&e, "tea", "", true);
    // A "host" that never answers.
    let fake = e.t.path().join("fake-host");
    std::fs::write(&fake, "#!/bin/sh\nexec sleep 600\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let p = Plugins::new();
    p.set_exe(fake);
    p.configure(&cfg(&["tea"]));
    wait_for("starting", || state(&p, "tea") == "starting");
    let pid = p.with("tea", |e| e.pid).unwrap();
    let t0 = Instant::now();
    wait_for("restarting", || state(&p, "tea") == "restarting");
    assert!(t0.elapsed() >= Duration::from_millis(2500), "{:?}", t0.elapsed());
    assert!(!alive(pid), "the hung host was not stopped");
    let why = p.with("tea", |e| e.why.clone()).unwrap();
    assert!(why.contains("did not answer within 3 s"), "{why}");
    // After its back-off (1 s) it starts again.
    wait_for("starting again", || state(&p, "tea") == "starting");
    assert_eq!(p.with("tea", |e| e.restarts).unwrap(), 1);
    p.stop();
}

#[test]
fn a_plugin_whose_top_level_fails_is_failed_not_restarted() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    install(&e, "tea", "error('broken on purpose')", true);
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["tea"]));
    wait_for("failed", || state(&p, "tea") == "failed");
    let why = p.with("tea", |e| e.why.clone()).unwrap();
    assert!(why.contains("broken on purpose"), "{why}");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(state(&p, "tea"), "failed");
    let list: Value = serde_json::from_str(&p.order(&["list"], None).unwrap()).unwrap();
    assert_eq!(list[0]["state"], "failed");
}

#[test]
fn values_a_scene_sends_are_typed() {
    assert_eq!(action_value("true"), json!(true));
    assert_eq!(action_value("0.5"), json!(0.5));
    assert_eq!(action_value("hello world"), json!("hello world"));
}
