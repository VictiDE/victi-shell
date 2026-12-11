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
    // `target/debug/deps/` or, with Cargo's newer build directory,
    // `target/debug/build/victi-shell/HASH/out/`: the first folder above the
    // test's that holds the program.
    let me = std::env::current_exe().ok()?;
    me.ancestors()
        .skip(1)
        .map(|a| a.join("victi-shell"))
        .find(|p| p.is_file() && *p != me)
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
         [shell]\nmain = \"main.luau\"\ntimer = 1\nprovides = [\"indicator\", \"applet\", \"search\"]\n"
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
        ..Default::default()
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

/// A plugin that watches the windows hears them as they are at once, also
/// when nothing changes after it starts (the shell tells only a change, and
/// another plugin may have heard the last one already).
#[test]
fn a_watch_of_the_windows_hears_them_at_once_without_a_change() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let d = e.t.path().join("data/victi/plugins").join("late");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("plugin.toml"),
        "[plugin]\nid = \"late\"\nname = \"Late\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
         [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\"]\n\
         [permissions]\nread = [\"windows\"]\n",
    )
    .unwrap();
    std::fs::write(
        d.join("main.luau"),
        "victi.indicator({ icon = 'note', text = 'none' })\n\
         victi.system.watch('windows', function(w) victi.indicator({ icon = 'note', text = 'windows ' .. #w }) end)\n",
    )
    .unwrap();
    plugin::approve(&plugin::find("late").unwrap()).unwrap();
    let p = Plugins::new();
    p.set_exe(exe);
    p.set_asker(std::sync::Arc::new(
        |_: &str, _: &Manifest, what: &str, name: &str, _: &Value| match (what, name) {
            ("get", "windows") => Ok(json!([{ "id": "w1" }, { "id": "w2" }])),
            _ => Err("not in this test".to_owned()),
        },
    ));
    p.configure(&cfg(&["late"]));
    wait_for("running", || state(&p, "late") == "running");
    wait_for("the windows heard", || {
        p.bar.snapshot().1.iter().any(|l| l.contains("\"text\":\"windows 2\""))
    });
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

/// The launcher's words are answered with the words they answer: a slow
/// provider (it answers after a second, as one that reads a file first)
/// adds its results to the newest words when they come, and what it found
/// for words typed before is never said.
#[test]
fn a_slow_provider_answers_the_newest_words_and_never_older_ones() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    install(
        &e,
        "slow",
        "victi.search(function(q, reply) victi.after(1, function() reply({ { id = q, title = 'for ' .. q } }) end) end)",
        true,
    );
    install(
        &e,
        "quick",
        "victi.search(function(q) return { { id = 'q', title = 'quick ' .. q } } end)",
        true,
    );
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["slow", "quick"]));
    wait_for("running", || {
        state(&p, "slow") == "running" && state(&p, "quick") == "running"
    });
    let hits = || -> Value {
        let lines = p.launcher.snapshot().1;
        let l = lines
            .iter()
            .find_map(|l| l.strip_prefix("text plugins.hits "))
            .unwrap_or("null");
        serde_json::from_str(l).unwrap()
    };
    // "c" is asked of the providers; "cl" is typed 400 ms later, after the
    // quick provider's answer to "c" was said but before the slow one's.
    p.query("1 c");
    wait_for("the quick answer to c", || hits()["q"] == "c");
    assert!(hits().to_string().contains("\"quick c\""), "{}", hits());
    p.query("2 cl");
    wait_for("the quick answer to cl", || hits()["q"] == "cl");
    assert_eq!(hits()["seq"], 2);
    // The slow provider's answer to "cl" is added when it comes; its answer
    // to "c" never is.
    wait_for("the slow answer to cl", || {
        hits()["hits"].as_array().unwrap().len() == 2
    });
    let h = hits();
    let titles: Vec<&str> = h["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["for cl", "quick cl"], "{h}");
    assert_eq!(h["hits"][0]["activate"], json!(["plugin", "result", "slow", "cl"]));
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(hits()["q"], "cl");
    assert!(!hits().to_string().contains("for c\""), "{}", hits());
    // Words typed within the pause of the next are not asked at all.
    p.query("3 cli");
    p.query("4 clip");
    wait_for("the answer to clip", || hits()["q"] == "clip");
    assert_eq!(hits()["seq"], 4);
    p.stop();
}

/// Enter in a popup's field sends its words to the plugin exactly as they
/// were written (spaces, other scripts), as `action(id, words)`; a row that
/// is not a field, or words that are not hex, send nothing.
#[test]
fn a_field_s_words_reach_the_plugin_as_written() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    install(
        &e,
        "note",
        "victi.popup({ victi.kit.text({ text = 'Note' }), victi.kit.field({ id = 'name', placeholder = 'Name' }) })\n\
         victi.indicator({ icon = 'note', text = '-' })\n\
         victi.on('action', function(id, v) victi.indicator({ icon = 'note', tooltip = id .. '=' .. tostring(v) .. '|' }) end)",
        true,
    );
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["note"]));
    wait_for("running", || state(&p, "note") == "running");
    let bar = || p.bar.snapshot().1.join("\n");
    let words = "  two  spaces · 日本 ";
    let hex: String = words.bytes().map(|b| format!("{b:02x}")).collect();
    // Row 0 is the text: nothing.
    p.scene_request(&["field", "note", "popup", "0", &hex]);
    p.scene_request(&["field", "note", "popup", "8", "zz"]);
    p.scene_request(&["field", "note", "popup", "8", &hex]);
    wait_for("the words", || bar().contains("name="));
    let b = bar();
    assert!(b.contains(&format!("name={words}|")), "{b}");
    p.stop();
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

/// Under a shell look the tray item's left press opens the popup where the
/// placer puts it, a second press closes it, one popup at a time, and the
/// plugin hears open and close; its plugin going closes it.
#[test]
fn a_tray_press_opens_one_popup_where_it_is_placed_and_a_second_closes_it() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let code = "victi.popup({ victi.kit.text({ text = 'Hi' }) })\n\
                victi.indicator({ icon = 'note', text = '-' })\n\
                victi.on('open', function(w) victi.indicator({ icon = 'note', text = 'open ' .. w }) end)\n\
                victi.on('close', function(w) victi.indicator({ icon = 'note', text = 'shut ' .. w }) end)";
    install(&e, "a", code, true);
    install(&e, "b", code, true);
    let p = Plugins::new();
    p.set_exe(exe);
    p.set_placer(std::sync::Arc::new(|x, y, _| {
        Some(super::popup::Placed {
            output: "DP-1".into(),
            x: x - 10.0,
            y: y + 8.0,
            w: 320.0,
            h: 200.0,
        })
    }));
    p.configure(&cfg(&["a", "b"]));
    wait_for("running", || state(&p, "a") == "running" && state(&p, "b") == "running");
    let feed = || p.popup_feed.snapshot().1.join("\n");
    p.activated("a", 900, 20);
    assert_eq!(p.popup_shown().map(|o| o.key), Some("a".to_owned()));
    let f = feed();
    assert!(
        f.contains("text pop.screen DP-1") && f.contains("fact pop.x 890") && f.contains("fact pop.y 28"),
        "{f}"
    );
    wait_for("open", || p.bar.snapshot().1.join("\n").contains("open popup"));
    // Another's press: the first closes, the second opens.
    p.activated("b", 100, 20);
    assert_eq!(p.popup_shown().map(|o| o.key), Some("b".to_owned()));
    wait_for("a closed", || {
        p.with("a", |e| e.indicator["text"] == "shut popup").unwrap_or(false)
    });
    // A second press of its item: closed.
    p.activated("b", 100, 20);
    assert!(p.popup_shown().is_none());
    assert!(
        feed().contains("text pop.screen \n") || feed().ends_with("text pop.screen "),
        "{}",
        feed()
    );
    // A request from the scene for another plugin than the one open: nothing.
    p.activated("a", 900, 20);
    p.popup_request("3 plugin act b popup 0");
    p.popup_request("4 close");
    assert!(p.popup_shown().is_none());
    // Its plugin disabled: the popup goes.
    p.activated("a", 900, 20);
    p.configure(&cfg(&["b"]));
    assert!(p.popup_shown().is_none());
    assert!(!feed().contains("pop.key a"), "{}", feed());
    p.stop();
}

/// A running plugin whose files change is stopped at once and waits to be
/// approved again; a file touched, its content the same, changes nothing.
#[test]
fn a_running_plugin_whose_files_change_stops_until_approved_again() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    install(&e, "w", "victi.indicator({ icon = 'note', text = 'v1' })", true);
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["w"]));
    wait_for("running", || state(&p, "w") == "running");
    let pid = p.with("w", |e| e.pid).unwrap();
    let main = e.t.path().join("data/victi/plugins/w/main.luau");
    // The same bytes written again: still running.
    std::fs::write(&main, "victi.indicator({ icon = 'note', text = 'v1' })").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(state(&p, "w"), "running");
    // Changed: stopped there and then.
    let t0 = Instant::now();
    std::fs::write(&main, "victi.indicator({ icon = 'note', text = 'v2' })").unwrap();
    wait_for("stopped", || state(&p, "w") == "needs-approval");
    assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
    assert_eq!(p.with("w", |e| e.why.clone()).unwrap(), "changed: approve again");
    wait_for("its host gone", || !alive(pid));
    assert!(!p.bar.snapshot().1.join("\n").contains("v1"));
    // Approved again and restarted: runs the new files.
    plugin::approve(&plugin::find("w").unwrap()).unwrap();
    p.order(&["restart", "w"], None).unwrap();
    wait_for("v2", || p.bar.snapshot().1.join("\n").contains("v2"));
    p.stop();
    // Nothing runs: the watcher's thread has ended.
    wait_for("no watcher", || p.files.lock().unwrap().want.is_empty());
}

/// `victi-plugin run DIR`: the folder's plugin runs, unapproved, while the
/// connection is open, starts again on every change, and is forgotten
/// when the connection closes.
#[test]
fn a_development_run_lasts_as_long_as_its_connection_and_restarts_on_change() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let d = e.t.path().join("work/dev-one");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("plugin.toml"),
        "[plugin]\nid = \"dev-one\"\nname = \"Dev\"\nversion = \"0.1.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
         [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\"]\n",
    )
    .unwrap();
    std::fs::write(d.join("main.luau"), "victi.indicator({ icon = 'note', text = 'one' })").unwrap();
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&[]));
    let (mine, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    p.dev(&d.to_string_lossy(), theirs);
    let mut r = std::io::BufReader::new(mine.try_clone().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut r, &mut line).unwrap();
    assert_eq!(line.trim(), "ok running dev-one");
    wait_for("one", || p.bar.snapshot().1.join("\n").contains("one"));
    // victi.toml changes: it stays.
    p.configure(&cfg(&[]));
    assert_eq!(state(&p, "dev-one"), "running");
    std::fs::write(d.join("main.luau"), "victi.indicator({ icon = 'note', text = 'two' })").unwrap();
    wait_for("two", || p.bar.snapshot().1.join("\n").contains("two"));
    // A broken change: it says why, and the next good one runs again.
    std::fs::write(d.join("plugin.toml"), "not toml [").unwrap();
    wait_for("failed", || state(&p, "dev-one") == "failed");
    // The command ends: forgotten.
    drop(r);
    drop(mine);
    wait_for("forgotten", || p.with("dev-one", |_| ()).is_none());
    // A relative folder, or one that is enabled already: refused.
    let (mine, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    p.dev("work/dev-one", theirs);
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(mine), &mut line).unwrap();
    assert!(line.starts_with("error") && line.contains("absolute"), "{line}");
    p.stop();
}

/// A canvas picture of the plugin's own folder is decoded by its host and
/// kept by the shell as a PNG it names by path; one that is not a picture
/// is an error of the call.
#[test]
fn a_canvas_picture_is_decoded_by_the_host_and_named_by_its_file() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let run = e.t.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    // SAFETY: the test holds ENV.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &run) };
    install(
        &e,
        "pic",
        "local ok, err = pcall(victi.popup, { victi.kit.canvas({ height = 40, items = { { kind = 'image', x = 0, y = 0, w = 1, h = 1, src = 'gone.png' } } }) })\n\
         victi.popup({ victi.kit.canvas({ height = 40, items = { { kind = 'image', x = 0, y = 0, w = 0.5, h = 1, src = 'moon.png' } } }) })\n\
         victi.indicator({ icon = 'note', text = ok and 'took' or 'refused' })",
        false,
    );
    let d = e.t.path().join("data/victi/plugins/pic");
    image::RgbaImage::from_pixel(600, 300, image::Rgba([200, 200, 255, 255]))
        .save(d.join("moon.png"))
        .unwrap();
    plugin::approve(&plugin::find("pic").unwrap()).unwrap();
    // A file named a picture that is not one is refused at approval.
    std::fs::write(d.join("bad.png"), b"not a picture at all").unwrap();
    assert!(plugin::approve(&plugin::find("pic").unwrap()).is_err());
    std::fs::remove_file(d.join("bad.png")).unwrap();
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["pic"]));
    wait_for("running", || state(&p, "pic") == "running");
    wait_for("the picture", || {
        p.bar.snapshot().1.join("\n").contains("plugin-pictures")
    });
    let bar = p.bar.snapshot().1.join("\n");
    assert!(bar.contains("refused"), "{bar}");
    let at = bar
        .find(run.join("victi/plugin-pictures").to_string_lossy().as_ref())
        .unwrap();
    let path: String = bar[at..].chars().take_while(|c| *c != '"').collect();
    let img = image::open(&path).unwrap();
    assert_eq!((img.width(), img.height()), (256, 128));
    p.configure(&cfg(&[]));
    wait_for("its pictures removed", || !std::path::Path::new(&path).exists());
    p.stop();
}

/// A picture of its own folder in a popup with other blocks, a widget the
/// same: the popup's marks name the kept file.
#[test]
fn a_picture_among_other_blocks_reaches_the_popup() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let run = e.t.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    // SAFETY: the test holds ENV.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &run) };
    install(
        &e,
        "kitpic",
        "local kit = victi.kit\n\
         local body = { kit.heading({ text = 'Kit' }), kit.toggle({ id = 't', label = 'Switch', on = false }),\n\
           kit.canvas({ height = 64, items = { { kind = 'image', x = 0, y = 0, w = 0.3, h = 1, src = 'icon.png' },\n\
             { kind = 'line', points = { 0.35, 1, 1, 0 }, tone = 'accent', width = 2 } } }) }\n\
         victi.popup(body)\n\
         victi.indicator({ icon = 'note', text = 'k' })",
        false,
    );
    let d = e.t.path().join("data/victi/plugins/kitpic");
    image::RgbaImage::from_pixel(48, 48, image::Rgba([158, 214, 189, 255]))
        .save(d.join("icon.png"))
        .unwrap();
    plugin::approve(&plugin::find("kitpic").unwrap()).unwrap();
    let p = Plugins::new();
    p.set_exe(exe);
    p.configure(&cfg(&["kitpic"]));
    wait_for("running", || state(&p, "kitpic") == "running");
    wait_for("the picture in the popup", || {
        p.popups_now()["kitpic"]["marks"]
            .as_array()
            .is_some_and(|m| m.iter().any(|m| m["k"] == 4))
    });
    p.stop();
}

/// Window thumbnails are live only while the granted plugin's popup is
/// open and it runs: none with the popup closed, while locked, once
/// stopped from the bar, once its host is gone (as a hung one is
/// stopped) or once it is turned off; the bar's item follows.
#[test]
fn thumbnails_are_live_only_while_the_popup_is_open_and_the_plugin_runs() {
    let Some(exe) = host_exe() else { return };
    let e = env();
    let d = e.t.path().join("data/victi/plugins").join("peek");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("plugin.toml"),
        "[plugin]\nid = \"peek\"\nname = \"Peek\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
         [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\", \"applet\"]\n\
         [permissions]\nread = [\"windows\"]\nwindow_thumbnails = true\n",
    )
    .unwrap();
    std::fs::write(
        d.join("main.luau"),
        "victi.indicator({ icon = 'note' })\nvicti.popup({ victi.kit.thumbnail({ window = 'w1' }) })\n",
    )
    .unwrap();
    plugin::approve(&plugin::find("peek").unwrap()).unwrap();
    let p = Plugins::new();
    p.set_exe(exe);
    p.set_placer(std::sync::Arc::new(|x, y, _| {
        Some(super::popup::Placed {
            output: "DP-1".into(),
            x,
            y,
            w: 320.0,
            h: 200.0,
        })
    }));
    p.configure(&cfg(&["peek"]));
    wait_for("running", || state(&p, "peek") == "running");
    p.thumbs_windows(vec![thumbs::Win {
        id: "w1".into(),
        app_id: "foot".into(),
        capture: "c1".into(),
        secret: false,
    }]);
    let live = || p.thumbs_status()["live"].as_u64().unwrap_or(0);
    let item = || p.sampling_feed.snapshot().1.join("\n");
    assert_eq!(live(), 0, "its popup closed");
    p.activated("peek", 100, 20);
    wait_for("live", || live() == 1);
    assert_eq!(p.sampling_now(), vec![("peek".to_owned(), "Peek".to_owned())]);
    assert!(
        item().contains("fact sampling.on true") && item().contains("text sampling.who Peek"),
        "{}",
        item()
    );
    // The bar's item, under the popup: told to the popup's scene, and a
    // press on it there opens the list in the popup's place.
    let feed = || p.popup_feed.snapshot().1.join("\n");
    assert!(feed().contains("fact pop.sw 0"), "{}", feed());
    p.sampling_at("DP-1", [900.0, 4.0, 90.0, 30.0, 0.0, 0.0]);
    assert!(
        feed().contains("fact pop.sx 900") && feed().contains("fact pop.sw 90"),
        "{}",
        feed()
    );
    p.popup_request("7 sampling");
    assert_eq!(p.popup_shown().map(|o| o.key), Some(sampling::KEY.to_owned()));
    assert!(feed().contains("fact pop.sw 0"), "not over the list: {}", feed());
    wait_for("not live with its popup closed", || live() == 0);
    p.popup_close();
    p.activated("peek", 100, 20);
    wait_for("live", || live() == 1);
    // The bar's list names it, with Stop; its Stop stops it for the session.
    assert_eq!(p.sampling_may(), vec![("peek".to_owned(), "Peek".to_owned())]);
    p.sampling_stop("peek");
    assert_eq!(live(), 0, "stopped");
    assert!(item().contains("fact sampling.on false"), "{}", item());
    assert!(p.sampling_may().is_empty(), "a stopped plugin is not listed");
    assert_eq!(p.sampling_stopped(), vec!["peek".to_owned()]);
    p.sampling_resume("peek");
    assert_eq!(live(), 1, "on again");
    p.set_locked(true);
    assert_eq!(live(), 0, "locked");
    p.set_locked(false);
    assert_eq!(live(), 1);
    // A secret window: a blank plate at once.
    p.thumbs_windows(vec![thumbs::Win {
        id: "w1".into(),
        app_id: "foot".into(),
        capture: "c1".into(),
        secret: true,
    }]);
    assert_eq!(live(), 0, "secret");
    p.thumbs_windows(vec![thumbs::Win {
        id: "w1".into(),
        app_id: "foot".into(),
        capture: "c1".into(),
        secret: false,
    }]);
    assert_eq!(live(), 1);
    // Its host gone, as a hung one is stopped: nothing live.
    let pid = p.with("peek", |e| e.pid).unwrap();
    // SAFETY: the host is this test's child.
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    wait_for("not live once its host is gone", || live() == 0);
    wait_for("running again", || state(&p, "peek") == "running");
    p.activated("peek", 100, 20);
    if p.popup_shown().is_none() {
        p.activated("peek", 100, 20);
    }
    wait_for("live again", || live() == 1);
    // Turned off: its popup closes, nothing live, no item.
    p.configure(&cfg(&[]));
    assert_eq!(live(), 0, "turned off");
    assert!(item().contains("fact sampling.on false"), "{}", item());
    p.stop();
}
