//! `victi-shell plugin-host`, driven over its pipes as the supervisor drives
//! it (victi-session's docs/plugins.md, §5 and §6): the kit's checks, each
//! grant enforced, the budgets, the failures that stop it, timers, and an
//! idle host waking for nothing.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_victi-shell");

struct Host {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<Value>,
    n: u64,
    _dir: tempfile::TempDir,
}

fn plugin(dir: &Path, perms: &str, main: &str) {
    let m = format!(
        "[plugin]\nid = \"t\"\nname = \"Test\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
         [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\", \"applet\", \"widget\", \"search\"]\ntimer = 1\n\
         [permissions]\n{perms}\n"
    );
    std::fs::write(dir.join("plugin.toml"), m).unwrap();
    std::fs::write(dir.join("main.luau"), main).unwrap();
}

impl Host {
    fn start(perms: &str, main: &str) -> Host {
        Host::start_with(perms, main, &[])
    }

    fn start_with(perms: &str, main: &str, env: &[(&str, &str)]) -> Host {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("t");
        std::fs::create_dir(&dir).unwrap();
        plugin(&dir, perms, main);
        let data = t.path().join("data");
        let mut child = Command::new(EXE)
            .args(["plugin-host", "t"])
            .arg(&dir)
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let v: Value = serde_json::from_str(&l).unwrap_or(json!({ "t": "?", "line": l }));
                if tx.send(v).is_err() {
                    return;
                }
            }
        });
        let mut h = Host {
            child,
            stdin,
            lines: rx,
            n: 0,
            _dir: t,
        };
        h.send(json!({ "t": "start", "options": { "unit": "c" }, "data": data }));
        h
    }

    fn send(&mut self, mut v: Value) -> u64 {
        self.n += 1;
        v["n"] = json!(self.n);
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
        self.n
    }

    /// Lines until `done` of `n` (it included), or nothing more for 5 s.
    fn until_done(&self, n: u64) -> Vec<Value> {
        let mut out = Vec::new();
        while let Ok(v) = self.lines.recv_timeout(Duration::from_secs(5)) {
            let end = v["t"] == "done" && v["n"] == n || v["t"] == "failed";
            out.push(v);
            if end {
                break;
            }
        }
        out
    }

    fn of(lines: &[Value], t: &str) -> Vec<Value> {
        lines.iter().filter(|v| v["t"] == t).cloned().collect()
    }

    fn event(&mut self, name: &str, args: Value) -> Vec<Value> {
        let n = self.send(json!({ "t": "event", "name": name, "args": args }));
        self.until_done(n)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn it_shows_an_indicator_and_a_popup_and_hears_actions() {
    let mut h = Host::start(
        "",
        r#"
local kit = victi.kit
local n = 0
local function show()
    victi.indicator({ icon = "coffee", text = tostring(n), tooltip = "cups", menu = { { id = "zero", label = "Reset" } } })
    victi.popup({ kit.stat({ value = tostring(n), label = "cups", icon = "coffee", tone = "accent" }),
                  kit.buttons({ kit.button({ id = "add", label = "One more", style = "primary" }) }) })
end
victi.on("action", function(id) if id == "add" then n += 1 end show() end)
victi.on("menu", function(id) if id == "zero" then n = 0 end show() end)
assert(victi.options.unit == "c")
assert(victi.api == 1)
show()
"#,
    );
    let first = h.until_done(1);
    let ind = Host::of(&first, "indicator");
    assert_eq!(ind[0]["v"]["text"], "0", "{first:?}");
    assert_eq!(Host::of(&first, "popup")[0]["v"][0]["type"], "stat");
    let l = h.event("action", json!(["add", null]));
    assert_eq!(Host::of(&l, "indicator")[0]["v"]["text"], "1");
    // The same tree again is not sent again.
    let l = h.event("action", json!(["other", null]));
    assert!(Host::of(&l, "indicator").is_empty(), "{l:?}");
    let l = h.event("menu", json!(["zero"]));
    assert_eq!(Host::of(&l, "indicator")[0]["v"]["text"], "0");
}

#[test]
fn a_shortcut_is_heard_by_its_action_s_name() {
    let mut h = Host::start(
        "",
        r#"
victi.on("key", function(name, more) victi.indicator({ icon = "coffee", text = name .. ":" .. tostring(more) }) end)
"#,
    );
    h.until_done(1);
    let l = h.event("key", json!(["ping"]));
    assert_eq!(Host::of(&l, "indicator")[0]["v"]["text"], "ping:nil", "{l:?}");
}

#[test]
fn a_colour_or_a_font_in_a_tree_is_an_error_of_the_call() {
    let mut h = Host::start(
        "",
        r##"
victi.on("action", function(id)
    if id == "colour" then victi.popup({ victi.kit.text({ text = "x", color = "#ff0000" }) }) end
    if id == "font" then victi.popup({ victi.kit.text({ text = "x", font = "Inter" }) }) end
    if id == "icon" then victi.indicator({ icon = "sunny" }) end
end)
"##,
    );
    h.until_done(1);
    for (what, why) in [("colour", "colours, fonts and sizes"), ("font", "no field \"font\"")] {
        let l = h.event("action", json!([what]));
        let e = Host::of(&l, "error");
        assert!(e[0]["text"].as_str().unwrap().contains(why), "{l:?}");
    }
    // The third failure in a row stops it.
    let l = h.event("action", json!(["icon"]));
    let f = Host::of(&l, "failed");
    assert!(
        f[0]["why"].as_str().unwrap().contains("3 failed calls in a row"),
        "{l:?}"
    );
    assert_eq!(h.child.wait().unwrap().code(), Some(3));
}

#[test]
fn an_endless_loop_is_cut_and_a_good_call_resets_the_count() {
    let mut h = Host::start(
        "",
        r#"
victi.on("action", function(id)
    if id == "loop" then while true do end end
    if id == "pcall" then pcall(function() while true do end end) while true do end end
end)
"#,
    );
    h.until_done(1);
    let t0 = Instant::now();
    let l = h.event("action", json!(["loop"]));
    assert!(t0.elapsed() < Duration::from_secs(2));
    let e = Host::of(&l, "error");
    assert!(e[0]["text"].as_str().unwrap().contains("cut off"), "{l:?}");
    // pcall does not escape the budget.
    let l = h.event("action", json!(["pcall"]));
    assert!(Host::of(&l, "error")[0]["text"].as_str().unwrap().contains("cut off"));
    let l = h.event("action", json!(["fine"]));
    assert!(Host::of(&l, "error").is_empty());
    // Two more failures do not stop it: the good call reset the count.
    h.event("action", json!(["loop"]));
    let l = h.event("action", json!(["loop"]));
    assert!(Host::of(&l, "failed").is_empty(), "{l:?}");
}

#[test]
fn the_heap_is_capped() {
    let mut h = Host::start(
        "",
        r#"
victi.on("action", function()
    local t = {}
    for i = 1, 1e9 do t[i] = string.rep("x", 1024) .. i end
end)
"#,
    );
    h.until_done(1);
    let l = h.event("action", json!(["eat"]));
    let e = Host::of(&l, "error");
    let why = e[0]["text"].as_str().unwrap();
    assert!(why.contains("out of memory") || why.contains("cut off"), "{why}");
}

#[test]
fn each_grant_is_enforced_where_it_is_used() {
    let mut h = Host::start(
        "network = [\"api.example.org\"]\nrun = [\"true\"]\nread = [\"load\"]",
        r#"
local function try(f) local ok, e = pcall(f) return ok and "ok" or e end
victi.on("action", function(id)
    local r
    if id == "net" then r = try(function() victi.http.request("https://evil.example.com/x", function() end) end) end
    if id == "http" then r = try(function() victi.http.request("http://api.example.org/x", function() end) end) end
    if id == "port" then r = try(function() victi.http.request("https://api.example.org:8443/x", function() end) end) end
    if id == "run" then r = try(function() victi.run({ "sh", "-c", "id" }, function() end) end) end
    if id == "read" then r = try(function() victi.system.get("windows", function() end) end) end
    if id == "control" then r = try(function() victi.system.set("volume", { level = 1 }) end) end
    if id == "clip" then r = try(function() victi.clipboard.history(function() end) end) end
    if id == "copy" then r = try(function() victi.clipboard.copy("x") end) end
    if id == "notify" then r = try(function() victi.notify({ title = "x" }) end) end
    if id == "file" then r = try(function() victi.files.write("../escape.txt", "x") end) end
    if id == "io" then r = try(function() return io.open("/etc/passwd") end) end
    if id == "require" then r = try(function() return require("../../etc/x") end) end
    victi.log(id .. ": " .. tostring(r))
end)
"#,
    );
    h.until_done(1);
    let expect = [
        ("net", "no permission to reach evil.example.com"),
        ("http", "only https://"),
        ("port", "port other than 443"),
        ("run", "no permission to run \"sh\""),
        ("read", "no permission to read \"windows\""),
        ("control", "no permission to control \"volume\""),
        ("clip", "no permission to read the clipboard history"),
        ("copy", "no permission to copy"),
        ("notify", "no permission to notify"),
        ("file", "inside the plugin's folder"),
        ("io", "attempt to index nil"),
        ("require", "a module of the plugin's own folder"),
    ];
    for (id, why) in expect {
        let l = h.event("action", json!([id]));
        let log = Host::of(&l, "log");
        let text = log[0]["text"].as_str().unwrap_or("");
        assert!(text.contains(why), "{id}: {text}");
    }
}

#[test]
fn a_granted_program_and_the_load_answer_as_calls() {
    let mut h = Host::start(
        "run = [\"echo\"]\nread = [\"load\"]",
        r#"
victi.on("action", function(id)
    if id == "run" then victi.run({ "echo", "hello" }, function(r) victi.log("ran: " .. r.out) end) end
    if id == "load" then victi.system.get("load", function(v) victi.log("cores: " .. tostring(v.cores > 0)) end) end
end)
"#,
    );
    h.until_done(1);
    h.event("action", json!(["run"]));
    let v = h.lines.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(v["text"].as_str().unwrap().trim(), "ran: hello", "{v}");
    let l = h.event("action", json!(["load"]));
    let mut all = l;
    while let Ok(v) = h.lines.recv_timeout(Duration::from_millis(500)) {
        all.push(v);
    }
    assert!(
        Host::of(&all, "log").iter().any(|v| v["text"] == "cores: true"),
        "{all:?}"
    );
}

#[test]
fn a_read_grant_does_not_give_control_and_each_kind_is_asked_of_the_shell() {
    let mut h = Host::start(
        "read = [\"battery\", \"volume\", \"network\", \"media\", \"notifications\", \"load\"]",
        r#"
local function try(f) local ok, e = pcall(f) return ok and "ok" or tostring(e) end
victi.on("action", function(id)
    if id == "set" then
        for _, w in { "volume", "media", "notifications" } do
            victi.log(w .. ": " .. try(function() victi.system.set(w, {}) end))
        end
    elseif id == "watch-load" then
        victi.log("load: " .. try(function() victi.system.watch("load", function() end) end))
    else
        victi.system.get(id, function(v) victi.log(id .. " got " .. victi.json.encode(v)) end)
        victi.system.watch(id, function(v) victi.log(id .. " changed") end)
    end
end)
"#,
    );
    h.until_done(1);
    let l = h.event("action", json!(["set"]));
    let logs: Vec<String> = Host::of(&l, "log")
        .iter()
        .map(|v| v["text"].as_str().unwrap().to_owned())
        .collect();
    for w in ["volume", "media", "notifications"] {
        assert!(
            logs.iter()
                .any(|t| t.starts_with(w) && t.contains(&format!("no permission to control \"{w}\""))),
            "{logs:?}"
        );
    }
    let l = h.event("action", json!(["watch-load"]));
    assert!(
        Host::of(&l, "log")[0]["text"]
            .as_str()
            .unwrap()
            .contains("no changes to watch"),
        "{l:?}"
    );
    for what in ["battery", "volume", "network", "media", "notifications"] {
        let l = h.event("action", json!([what]));
        let ask = &Host::of(&l, "ask")[0];
        assert_eq!(
            (ask["what"].as_str(), ask["name"].as_str()),
            (Some("get"), Some(what)),
            "{l:?}"
        );
        assert_eq!(Host::of(&l, "watch")[0]["what"], what, "{l:?}");
        let n = h.send(json!({ "t": "answer", "q": ask["q"], "ok": true, "value": { "k": 1 } }));
        let l = h.until_done(n);
        assert_eq!(Host::of(&l, "log")[0]["text"], format!("{what} got {{\"k\":1}}"));
        let n = h.send(json!({ "t": "event", "name": "system", "args": [what, { "k": 2 }] }));
        let l = h.until_done(n);
        assert_eq!(Host::of(&l, "log")[0]["text"], format!("{what} changed"));
    }
}

#[test]
fn a_question_for_the_shell_is_answered_as_a_call() {
    let mut h = Host::start(
        "read = [\"workspaces\"]",
        r#"
victi.on("action", function()
    victi.system.get("workspaces", function(v) victi.log("got " .. tostring(#v)) end)
end)
"#,
    );
    h.until_done(1);
    let l = h.event("action", json!(["x"]));
    let ask = &Host::of(&l, "ask")[0];
    assert_eq!(ask["what"], "get");
    assert_eq!(ask["name"], "workspaces");
    let n = h.send(json!({ "t": "answer", "q": ask["q"], "ok": true, "value": [1, 2, 3] }));
    let l = h.until_done(n);
    assert_eq!(Host::of(&l, "log")[0]["text"], "got 3");
}

#[test]
fn search_answers_at_most_eight_checked_results() {
    let mut h = Host::start(
        "",
        r#"
victi.search(function(q)
    local out = {}
    for i = 1, 12 do table.insert(out, { id = "r" .. i, title = q .. i, icon = "calculator" }) end
    return out
end)
"#,
    );
    let l = h.until_done(1);
    assert_eq!(Host::of(&l, "search")[0]["on"], true);
    let n = h.send(json!({ "t": "search", "q": "x" }));
    let l = h.until_done(n);
    let hits = &Host::of(&l, "hits")[0];
    assert_eq!(hits["n"], n);
    assert_eq!(hits["v"].as_array().unwrap().len(), 8);
    assert_eq!(hits["v"][0]["title"], "x1");
}

/// A provider that answers later (it reads something first) answers the
/// query it was asked: its answer to words typed before is dropped, and
/// each query is answered once.
#[test]
fn a_slow_provider_s_late_answer_to_older_words_is_dropped() {
    let mut h = Host::start(
        "",
        r#"
local waiting = {}
victi.search(function(q, reply)
    waiting[q] = reply
end)
victi.on("action", function(q)
    waiting[q]({ { id = q, title = "for " .. q } })
end)
"#,
    );
    h.until_done(1);
    let a = h.send(json!({ "t": "search", "q": "c" }));
    let l = h.until_done(a);
    assert!(Host::of(&l, "hits").is_empty(), "{l:?}");
    let b = h.send(json!({ "t": "search", "q": "cl" }));
    let l = h.until_done(b);
    assert!(Host::of(&l, "hits").is_empty(), "{l:?}");
    // The answer to "c" comes after "cl" was asked: dropped.
    let l = h.event("action", json!(["c"]));
    assert!(Host::of(&l, "hits").is_empty(), "{l:?}");
    let l = h.event("action", json!(["cl"]));
    let hits = Host::of(&l, "hits");
    assert_eq!(hits.len(), 1, "{l:?}");
    assert_eq!(
        (hits[0]["n"].as_u64(), hits[0]["v"][0]["title"].as_str()),
        (Some(b), Some("for cl"))
    );
    // Answered once.
    let l = h.event("action", json!(["cl"]));
    assert!(Host::of(&l, "hits").is_empty(), "{l:?}");
}

#[test]
fn timers_run_at_whole_seconds_and_the_store_keeps() {
    let mut h = Host::start(
        "",
        r#"
local id = victi.every(1, function() victi.log("tick " .. tostring(victi.now() % 1 < 0.2)) end)
victi.on("action", function(a)
    if a == "stop" then victi.cancel(id) end
    if a == "set" then victi.store.set("k", { 1, 2 }) end
    if a == "get" then victi.log("k=" .. victi.json.encode(victi.store.get("k"))) end
end)
"#,
    );
    h.until_done(1);
    let mut ticks = 0;
    let until = Instant::now() + Duration::from_millis(2600);
    while let Ok(v) = h.lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if v["t"] == "log" {
            assert_eq!(v["text"], "tick true", "a tick off the second: {v}");
            ticks += 1;
        }
    }
    assert!((2..=3).contains(&ticks), "{ticks} ticks in 2.6 s");
    h.event("action", json!(["stop"]));
    h.event("action", json!(["set"]));
    let l = h.event("action", json!(["get"]));
    assert_eq!(Host::of(&l, "log").last().unwrap()["text"], "k=[1,2]");
}

/// The context switches of a process's threads.
fn switches(pid: u32) -> u64 {
    let mut n = 0;
    for t in std::fs::read_dir(format!("/proc/{pid}/task")).unwrap().flatten() {
        let s = std::fs::read_to_string(t.path().join("status")).unwrap_or_default();
        for l in s.lines() {
            if let Some(v) = l
                .strip_prefix("voluntary_ctxt_switches:")
                .or(l.strip_prefix("nonvoluntary_ctxt_switches:"))
            {
                n += v.trim().parse::<u64>().unwrap_or(0);
            }
        }
    }
    n
}

#[test]
fn an_idle_host_wakes_for_nothing() {
    if !Path::new("/proc/self/task").is_dir() {
        return;
    }
    let mut h = Host::start(
        "",
        r#"
victi.indicator({ icon = "coffee", text = "idle" })
victi.on("action", function() end)
"#,
    );
    h.until_done(1);
    std::thread::sleep(Duration::from_millis(300));
    let pid = h.child.id();
    let a = switches(pid);
    std::thread::sleep(Duration::from_secs(3));
    let b = switches(pid);
    assert_eq!(b - a, 0, "an idle host woke {} times in 3 s", b - a);
    // And it still answers.
    let l = h.event("action", json!(["x"]));
    assert!(l.iter().any(|v| v["t"] == "done"));
}

#[test]
fn check_compiles_every_luau_file() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.luau"), "local x = 1").unwrap();
    std::fs::create_dir(t.path().join("lib")).unwrap();
    std::fs::write(t.path().join("lib/b.luau"), "local function (").unwrap();
    let out = Command::new(EXE)
        .args(["plugin-host", "--check"])
        .arg(t.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("lib/b.luau"), "{err}");
    std::fs::write(t.path().join("lib/b.luau"), "return 1").unwrap();
    let out = Command::new(EXE)
        .args(["plugin-host", "--check"])
        .arg(t.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A granted program is looked for in the system's folders only, whatever
/// PATH the session has, and runs with a minimal environment.
#[test]
fn a_program_is_the_system_s_and_runs_with_a_minimal_environment() {
    let fake = tempfile::tempdir().unwrap();
    let f = fake.path().join("echo");
    std::fs::write(&f, "#!/bin/sh\necho FAKE\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", fake.path().display());
    let mut h = Host::start_with(
        "run = [\"echo\", \"printenv\"]",
        r#"
victi.on("action", function(id)
    if id == "echo" then victi.run({ "echo", "real" }, function(r) victi.log("echo: " .. r.out) end) end
    if id == "env" then victi.run({ "printenv" }, function(r) victi.log("env: " .. r.out) end) end
end)
"#,
        &[("PATH", path.as_str()), ("A_SECRET", "x")],
    );
    h.until_done(1);
    h.event("action", json!(["echo"]));
    let v = h.lines.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(v["text"].as_str().unwrap().trim(), "echo: real", "{v}");
    h.event("action", json!(["env"]));
    let v = h.lines.recv_timeout(Duration::from_secs(5)).unwrap();
    let env = v["text"].as_str().unwrap();
    assert!(
        !env.contains("A_SECRET") && !env.contains(&fake.path().display().to_string()),
        "{env}"
    );
    assert!(env.contains("PATH=/usr/local/bin:/usr/bin:/bin"), "{env}");
}

/// A plugin that logs without end fills no one's journal: 60 lines a
/// minute, the rest counted.
#[test]
fn a_flood_of_log_lines_is_cut() {
    let mut h = Host::start(
        "",
        r#"
victi.on("action", function()
    for i = 1, 5000 do victi.log("line " .. i) end
end)
"#,
    );
    h.until_done(1);
    let l = h.event("action", json!(["flood"]));
    let logs = Host::of(&l, "log");
    assert_eq!(logs.len(), 60, "{}", logs.len());
}
