//! `victi-shell plugin-host ID DIR`: one shell plugin's process (victi-session's
//! docs/plugins.md, §5). It runs the plugin's Luau in a sandboxed VM with a
//! step budget, a deadline and a heap cap, gives it the `victi` table of
//! §4 and §6, and talks to the supervisor over its stdin and stdout, one
//! JSON object a line.
//!
//! The supervisor sends (each with `n`, a serial it waits on):
//! `start {options, data}`, `event {name, args}`, `search {q}`,
//! `answer {q, ok, value}`, `options {v}`. The host answers each with
//! `done {n, calls, ms, mem}` and says on its own: `indicator {v}`,
//! `popup {v}`, `widget {v}`, `search {on}`, `hits {n, v}`,
//! `ask {q, what, name, args}`, `log {text}`, `error {text}`, and
//! `failed {why}` before it exits with status 3.
//!
//! What a plugin asks for is checked against its manifest here, where it
//! happens; requests and programs run in threads of the host's own (Rust)
//! code, their answers coming back as calls. With no timer due and nothing
//! asked, the main thread sleeps in `recv` with no timeout: an idle plugin
//! wakes nothing.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mlua::{Function, Lua, LuaOptions, MultiValue, StdLib, Table, Value as LuaValue, VmState};
use serde_json::{Map, Number, Value, json};
use victi_config::look::Origin;
use victi_config::plugin::manifest::{Manifest, host_allowed};

use super::kit;
use super::picture;

/// A call: steps and time.
pub const CALL_STEPS: u64 = 2_000_000;
pub const CALL_TIME: Duration = Duration::from_millis(100);
/// The main file's top level: ten times a call's.
pub const LOAD_STEPS: u64 = 20_000_000;
pub const LOAD_TIME: Duration = Duration::from_secs(1);
/// The Luau heap.
pub const MEMORY: usize = 64 * 1024 * 1024;
/// Failed calls in a row before the plugin stops.
pub const MAX_FAILURES: u32 = 3;
/// Timers a plugin may hold.
pub const MAX_TIMERS: usize = 16;
/// Requests and programs at once.
pub const MAX_HTTP: usize = 4;
pub const MAX_RUN: usize = 2;
/// An answer's or a program's output, a request's body.
pub const MAX_ANSWER: usize = 1024 * 1024;
pub const MAX_BODY: usize = 64 * 1024;
/// The data folder and the store.
pub const MAX_DATA: u64 = 16 * 1024 * 1024;
pub const MAX_STORE: usize = 1024 * 1024;
/// Notifications: at most one a minute.
pub const NOTIFY_EVERY: Duration = Duration::from_secs(60);

// ── the budget (as metator's) ──────────────────────────────────

struct Budget {
    base: Instant,
    deadline: AtomicU64,
    steps: AtomicU64,
    late: AtomicBool,
    given_steps: AtomicU64,
    given_ms: AtomicU64,
}

impl Budget {
    fn new() -> Budget {
        Budget {
            base: Instant::now(),
            deadline: AtomicU64::new(u64::MAX),
            steps: AtomicU64::new(u64::MAX),
            late: AtomicBool::new(false),
            given_steps: AtomicU64::new(0),
            given_ms: AtomicU64::new(0),
        }
    }

    fn start(&self, time: Duration, steps: u64) {
        let d = self.base.elapsed().saturating_add(time).as_nanos();
        self.deadline
            .store(u64::try_from(d).unwrap_or(u64::MAX - 1), Ordering::Relaxed);
        self.steps.store(steps, Ordering::Relaxed);
        self.late.store(false, Ordering::Relaxed);
        self.given_steps.store(steps, Ordering::Relaxed);
        self.given_ms.store(time.as_millis() as u64, Ordering::Relaxed);
    }

    fn stop(&self) {
        self.deadline.store(u64::MAX, Ordering::Relaxed);
        self.steps.store(u64::MAX, Ordering::Relaxed);
    }

    fn check(&self) -> Result<(), String> {
        let late = || format!("cut off: ran longer than {} ms", self.given_ms.load(Ordering::Relaxed));
        if self.late.load(Ordering::Relaxed) {
            return Err(late());
        }
        let left = self.steps.load(Ordering::Relaxed);
        if left == 0 {
            return Err(format!(
                "cut off: more than {} steps (loop turns and calls) in one call",
                self.given_steps.load(Ordering::Relaxed)
            ));
        }
        self.steps.store(left - 1, Ordering::Relaxed);
        if left.is_multiple_of(32) {
            let d = self.deadline.load(Ordering::Relaxed);
            if d != u64::MAX && self.base.elapsed().as_nanos() > u128::from(d) {
                self.late.store(true, Ordering::Relaxed);
                return Err(late());
            }
        }
        Ok(())
    }
}

fn rt(m: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(m.into())
}

fn location(lua: &Lua) -> Option<String> {
    (0..8).find_map(|level| {
        lua.inspect_stack(level, |d| {
            let src = d.source().short_src.map(|s| s.into_owned())?;
            let line = d.current_line()?;
            (src != "[C]").then(|| format!("{src}:{line}"))
        })
        .flatten()
    })
}

/// An error, said in a line, with the file and line it came from.
pub fn describe(e: &mlua::Error) -> String {
    match e {
        mlua::Error::CallbackError { traceback, cause } => {
            let inner = describe(cause);
            let at = traceback
                .lines()
                .map(str::trim)
                .find(|l| l.contains(".luau:"))
                .and_then(|l| l.split_whitespace().next())
                .map(|l| l.trim_end_matches(':').to_owned());
            match at {
                Some(at) if !inner.starts_with(&at) => format!("{at}: {inner}"),
                _ => inner,
            }
        }
        mlua::Error::RuntimeError(m) => m.clone(),
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        mlua::Error::MemoryError(m) => format!("out of memory ({m})"),
        mlua::Error::WithContext { context, cause } => format!("{context}: {}", describe(cause)),
        other => other.to_string(),
    }
    .lines()
    .take(4)
    .collect::<Vec<_>>()
    .join(" / ")
}

// ── data between Luau and JSON ─────────────────────────────────

const MAX_DEPTH: usize = 24;
const MAX_NODES: usize = 100_000;

fn num(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 {
        Value::Number(Number::from(n as i64))
    } else {
        Number::from_f64(n).map_or(Value::Null, Value::Number)
    }
}

/// A Luau value as JSON (a table 1..n a list, else an object).
pub fn from_lua(v: &LuaValue) -> Result<Value, String> {
    let mut nodes = 0;
    conv(v, 0, &mut nodes)
}

fn conv(v: &LuaValue, depth: usize, nodes: &mut usize) -> Result<Value, String> {
    *nodes += 1;
    if *nodes > MAX_NODES {
        return Err(format!("more than {MAX_NODES} values"));
    }
    Ok(match v {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(i) => Value::Number(Number::from(*i)),
        LuaValue::Number(n) => num(*n),
        LuaValue::String(s) => Value::String(s.to_string_lossy()),
        LuaValue::Table(t) => {
            if depth >= MAX_DEPTH {
                return Err(format!("tables nested more than {MAX_DEPTH} deep"));
            }
            let len = t.raw_len();
            let mut entries = Vec::new();
            for pair in t.pairs::<LuaValue, LuaValue>() {
                let (k, v) = pair.map_err(|e| e.to_string())?;
                let key = match &k {
                    LuaValue::String(s) => Value::String(s.to_string_lossy()),
                    LuaValue::Integer(i) => Value::Number(Number::from(*i)),
                    LuaValue::Number(n) => num(*n),
                    other => return Err(format!("a {} cannot be a key of data", other.type_name())),
                };
                entries.push((key, conv(&v, depth + 1, nodes)?));
            }
            if len > 0 && entries.len() == len {
                let mut list = vec![Value::Null; len];
                let mut filled = 0;
                for (k, v) in &entries {
                    if let Some(i) = k.as_u64().filter(|&i| i >= 1 && i as usize <= len) {
                        list[i as usize - 1] = v.clone();
                        filled += 1;
                    }
                }
                if filled == len {
                    return Ok(Value::Array(list));
                }
            }
            let mut m = Map::new();
            for (k, v) in entries {
                let key = match k {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                m.insert(key, v);
            }
            Value::Object(m)
        }
        other => return Err(format!("a {} is not data", other.type_name())),
    })
}

/// JSON as a Luau value; `frozen` makes every table read-only.
pub fn to_lua(lua: &Lua, v: &Value, frozen: bool) -> mlua::Result<LuaValue> {
    Ok(match v {
        Value::Null => LuaValue::Nil,
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Number(n) => LuaValue::Number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => LuaValue::String(lua.create_string(s)?),
        Value::Array(a) => {
            let t = lua.create_table_with_capacity(a.len(), 0)?;
            for (i, x) in a.iter().enumerate() {
                t.raw_set(i + 1, to_lua(lua, x, frozen)?)?;
            }
            if frozen {
                t.set_readonly(true);
            }
            LuaValue::Table(t)
        }
        Value::Object(m) => {
            let t = lua.create_table_with_capacity(0, m.len())?;
            for (k, x) in m {
                t.raw_set(k.as_str(), to_lua(lua, x, frozen)?)?;
            }
            if frozen {
                t.set_readonly(true);
            }
            LuaValue::Table(t)
        }
    })
}

// ── what the VM holds ──────────────────────────────────────────

/// What crosses from the API functions to the loop: sent after the call.
#[derive(Default)]
struct Outbox {
    lines: Vec<Value>,
    indicator: Option<Value>,
    popup: Option<Value>,
    widget: Option<Value>,
}

struct Timer {
    due: Instant,
    every: Option<u64>,
    f: Function,
}

#[derive(Default)]
struct Registry {
    handlers: HashMap<String, Vec<Function>>,
    search: Option<Function>,
    /// The search being answered (its message's `n`) and whether it was:
    /// a provider's late answer to an earlier one is dropped.
    search_n: u64,
    search_answered: bool,
    search_replies: bool,
    timers: BTreeMap<u64, Timer>,
    next_timer: u64,
    /// Callbacks waiting for a request, a program or an answer.
    waiting: HashMap<u64, Function>,
    next_job: u64,
    http_running: usize,
    run_running: usize,
    modules: HashMap<String, LuaValue>,
    /// The canvas's pictures handed to the shell, by name (`pic:…`), in
    /// the order they came; and those of the plugin's own files, by file.
    pictures: Vec<String>,
    picture_files: HashMap<String, String>,
    /// The log lines of this minute, and those not logged.
    log_since: Option<Instant>,
    log_count: usize,
    log_dropped: usize,
    /// Inside the handler of the shortcut that starts the keyboard mode
    /// (`on("key", mode.action)`): `victi.keys.mode()` may be called, once.
    mode_may_start: bool,
}

/// The lines a plugin may log in a minute.
const LOG_BURST: usize = 60;

/// A picture decoded here is handed to the shell (once), and named; the
/// oldest is forgotten past [`picture::MAX_PICTURES`].
fn keep_picture(lua: &Lua, png: &[u8], name: &str) -> String {
    let pic = format!("pic:{name}");
    let mut r = reg(lua);
    if !r.pictures.contains(&pic) {
        emit(&json!({ "t": "picture", "id": name, "png": picture::hex(png) }));
        r.pictures.push(pic.clone());
        while r.pictures.len() > picture::MAX_PICTURES {
            let old = r.pictures.remove(0);
            r.picture_files.retain(|_, v| *v != old);
        }
    }
    pic
}

/// A canvas's pictures named as the shell knows them: a file of the
/// plugin's own read and decoded here (once), a `pic:` name checked.
fn resolve_pictures(lua: &Lua, blocks: &mut Value) -> mlua::Result<()> {
    let Some(list) = blocks.as_array_mut() else {
        return Ok(());
    };
    for b in list {
        if b["type"] == "card" {
            resolve_pictures(lua, &mut b["items"])?;
            continue;
        }
        if b["type"] != "canvas" {
            continue;
        }
        let Some(items) = b["items"].as_array_mut() else {
            continue;
        };
        for it in items {
            if it["kind"] != "image" {
                continue;
            }
            let src = it["src"].as_str().unwrap_or("").to_owned();
            let pic = if picture::is_name(&src) {
                if !reg(lua).pictures.contains(&src) {
                    return Err(rt(format!(
                        "canvas image: {src} is not a picture of this plugin's (victi.picture)"
                    )));
                }
                src
            } else if let Some(p) = reg(lua).picture_files.get(&src).cloned() {
                p
            } else {
                let dir = ctx(lua).dir.clone();
                let path = inside(&dir, &src)?;
                let bytes = std::fs::read(&path).map_err(|e| rt(format!("canvas image {src}: {e}")))?;
                let (png, name) = picture::decode(&bytes).map_err(|e| rt(format!("canvas image {src}: {e}")))?;
                let pic = keep_picture(lua, &png, &name);
                reg(lua).picture_files.insert(src, pic.clone());
                pic
            };
            it["pic"] = json!(pic.trim_start_matches("pic:"));
        }
    }
    Ok(())
}

/// What the host knows of its plugin, for the API's checks.
struct Context {
    id: String,
    name: String,
    dir: PathBuf,
    data: PathBuf,
    manifest: Manifest,
    /// The floor of a timer, in seconds.
    floor: u64,
    options: Value,
    store: Map<String, Value>,
    last_notify: Option<Instant>,
    jobs: mpsc::Sender<Msg>,
    /// Its arrangement of the shell (`victi.arrange`), all of it: sent whole
    /// each time it changes, so the supervisor's copy is always this.
    arrange: Vec<victi_config::arrange::Op>,
}

/// What wakes the main loop.
enum Msg {
    Line(String),
    Closed,
    Job { id: u64, result: Value },
}

/// Where the host writes: stdout, one line at a time.
fn emit(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn ctx(lua: &Lua) -> mlua::AppDataRefMut<'_, Context> {
    lua.app_data_mut::<Context>().expect("the context")
}

fn reg(lua: &Lua) -> mlua::AppDataRefMut<'_, Registry> {
    lua.app_data_mut::<Registry>().expect("the registry")
}

fn outbox(lua: &Lua) -> mlua::AppDataRefMut<'_, Outbox> {
    lua.app_data_mut::<Outbox>().expect("the outbox")
}

/// A relative name inside a folder: no `..`, no absolute path, no links.
fn inside(base: &Path, name: &str) -> mlua::Result<PathBuf> {
    if !victi_config::look::manifest::valid_inner_path(name) {
        return Err(rt(format!("\"{name}\": a name inside the plugin's folder")));
    }
    let p = base.join(name);
    // No link on the way.
    let mut cur = base.to_path_buf();
    for part in Path::new(name).components() {
        cur.push(part);
        if cur.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(rt(format!("\"{name}\": a link is not followed")));
        }
    }
    Ok(p)
}

fn dir_size(d: &Path) -> u64 {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                n += if m.is_dir() { dir_size(&e.path()) } else { m.len() };
            }
        }
    }
    n
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// When a timer of `secs` seconds set now runs: at a whole second of the
/// clock, so timers due in the same second wake the host once.
fn due_in(secs: u64) -> Instant {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let next = Duration::from_secs(now.as_secs() + secs.max(1));
    Instant::now() + next.saturating_sub(now)
}

/// `strftime` in the local time.
fn date(fmt: &str, t: f64) -> String {
    let fmt = std::ffi::CString::new(fmt.replace('\0', "")).unwrap_or_default();
    let secs = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: valid pointers to a time and a struct the call fills.
    unsafe { libc::localtime_r(&secs, &mut tm) };
    let mut buf = [0u8; 256];
    // SAFETY: the buffer's size is passed; the format is NUL-terminated.
    let n = unsafe { libc::strftime(buf.as_mut_ptr().cast(), buf.len(), fmt.as_ptr(), &tm) };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

// ── the requests, in the host's own code ───────────────────────

/// Whether an address is one of the internet's, not of this machine or
/// its network: loopback, private, link-local, shared (CGNAT), multicast,
/// documentation, benchmarking, reserved and unspecified addresses are not.
pub fn public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(a) => {
            let [o0, o1, o2, _] = a.octets();
            !(a.is_loopback()
                || a.is_private()
                || a.is_link_local()
                || a.is_multicast()
                || a.is_broadcast()
                || a.is_unspecified()
                || a.is_documentation()
                || o0 == 0
                || o0 >= 240
                || (o0 == 100 && (64..128).contains(&o1))
                || (o0 == 198 && (o1 == 18 || o1 == 19))
                || (o0 == 192 && o1 == 0 && o2 == 0))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return public_ip(IpAddr::V4(v4));
            }
            let s = a.segments();
            !(a.is_loopback()
                || a.is_unspecified()
                || a.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                || (s[0] == 0x0064 && s[1] == 0xff9b)
                || s[0] == 0)
        }
    }
}

/// The address a request to `host` goes to: an address by number only if
/// it is a public one; a name resolved here, every address it has public
/// (a name that leads into this machine or its network — DNS rebinding —
/// is refused), and the request then made to that address alone, so the
/// name is not asked again between the check and the connection.
pub fn vetted_address(host: &str) -> Result<std::net::IpAddr, String> {
    use std::net::ToSocketAddrs;
    if host.starts_with('[') {
        return Err("an address by number (IPv6): only names and public IPv4 addresses".into());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return if public_ip(ip) {
            Ok(ip)
        } else {
            Err(format!("{host} is not on the internet (this machine or its network)"))
        };
    }
    let addrs: Vec<std::net::IpAddr> = (host, 443)
        .to_socket_addrs()
        .map_err(|e| format!("{host}: {e}"))?
        .map(|a| a.ip())
        .collect();
    if addrs.is_empty() {
        return Err(format!("{host}: no address"));
    }
    if let Some(bad) = addrs.iter().find(|a| !public_ip(**a)) {
        return Err(format!("{host} leads to {bad}, which is not on the internet"));
    }
    Ok(addrs[0])
}

/// The host of an `https://` address, refused when it has user data or a
/// port other than 443.
pub fn https_host(url: &str) -> Result<String, String> {
    let rest = url.strip_prefix("https://").ok_or("only https:// addresses")?;
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    if auth.contains('@') {
        return Err("an address with a user name".into());
    }
    let host = match auth.rsplit_once(':') {
        Some((h, "443")) => h,
        Some(_) => return Err("an address with a port other than 443".into()),
        None => auth,
    };
    if host.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("not an address".into());
    }
    Ok(host.to_ascii_lowercase())
}

/// One request through `curl`, its redirects followed here (each checked
/// against `allowed`). The answer as a plugin sees it.
pub fn http(req: &Value, allowed: &[String], id: &str) -> Value {
    let fail = |e: String| json!({ "ok": false, "status": 0, "body": "", "error": e });
    let mut url = req["url"].as_str().unwrap_or("").to_owned();
    let method = req["method"].as_str().unwrap_or("GET").to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
        return fail(format!("no method {method}"));
    }
    let timeout = req["timeout"].as_f64().unwrap_or(10.0).clamp(1.0, 30.0);
    let body = req["body"].as_str().unwrap_or("").to_owned();
    if body.len() > MAX_BODY {
        return fail(format!("a body larger than {} KiB", MAX_BODY / 1024));
    }
    let mut headers = Vec::new();
    if let Some(h) = req["headers"].as_object() {
        for (k, v) in h {
            let v = v.as_str().unwrap_or("");
            let ok = !k.is_empty()
                && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && v.bytes().all(|b| (0x20..0x7f).contains(&b));
            if !ok || k.eq_ignore_ascii_case("host") || k.eq_ignore_ascii_case("cookie") {
                return fail(format!("the header {k} is not sent"));
            }
            headers.push(format!("{k}: {v}"));
        }
    }
    let started = Instant::now();
    for _hop in 0..4 {
        let host = match https_host(&url) {
            Ok(h) => h,
            Err(e) => return fail(e),
        };
        if !host_allowed(allowed, &host) {
            return fail(format!("{id} has no permission to reach {host}"));
        }
        let ip = match vetted_address(&host) {
            Ok(ip) => ip,
            Err(e) => return fail(e),
        };
        let left = timeout - started.elapsed().as_secs_f64();
        if left <= 0.0 {
            return fail("no answer in time".into());
        }
        let mut cmd = std::process::Command::new("curl");
        cmd.args(["-q", "--silent", "--show-error", "--proto", "=https", "--max-filesize"])
            .arg(MAX_ANSWER.to_string())
            .arg("--max-time")
            .arg(format!("{left:.1}"))
            .args(["--request", &method])
            .args(["--write-out", "\n%{http_code} %{redirect_url}"])
            // To the address checked, and no other.
            .arg("--resolve")
            .arg(match ip {
                std::net::IpAddr::V4(a) => format!("{host}:443:{a}"),
                std::net::IpAddr::V6(a) => format!("{host}:443:[{a}]"),
            })
            // Nothing from the session's curl settings, no proxy.
            .args(["--noproxy", "*"])
            .env_clear()
            .env("PATH", PINNED_PATH);
        for h in &headers {
            cmd.arg("--header").arg(h);
        }
        if !body.is_empty() {
            cmd.args(["--data-binary", "@-"]);
        }
        cmd.arg("--").arg(&url);
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return fail(format!("cannot make the request: {e}")),
        };
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(body.as_bytes());
        }
        let mut out = Vec::new();
        let mut too_big = false;
        if let Some(o) = child.stdout.take() {
            let _ = o.take(MAX_ANSWER as u64 + 4096).read_to_end(&mut out);
            too_big = out.len() > MAX_ANSWER + 2048;
        }
        if too_big {
            let _ = child.kill();
        }
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        let st = child.wait();
        if too_big {
            return fail(format!("an answer larger than {} MiB", MAX_ANSWER >> 20));
        }
        if !st.is_ok_and(|s| s.success()) {
            return fail(err.trim().lines().last().unwrap_or("the request failed").to_owned());
        }
        let at = out.iter().rposition(|&b| b == b'\n').unwrap_or(0);
        let tail = String::from_utf8_lossy(&out[at.min(out.len())..]).trim().to_owned();
        out.truncate(at);
        let (code, redirect) = tail.split_once(' ').unwrap_or((&tail, ""));
        let status: u32 = code.parse().unwrap_or(0);
        if (300..400).contains(&status) && !redirect.is_empty() {
            url = redirect.to_owned();
            continue;
        }
        // A picture asked for (`picture = true`): decoded here, on this
        // thread, and handed over as one; the bytes are not given back.
        if req["picture"] == true && (200..300).contains(&status) {
            return match picture::decode(&out) {
                Ok((png, name)) => json!({ "ok": true, "status": status, "body": "", "error": "",
                    "picture": format!("pic:{name}"), "png": picture::hex(&png) }),
                Err(e) => json!({ "ok": false, "status": status, "body": "", "error": e }),
            };
        }
        return json!({
            "ok": (200..300).contains(&status),
            "status": status,
            "body": String::from_utf8_lossy(&out),
            "error": if (200..300).contains(&status) { String::new() } else { format!("HTTP {status}") },
        });
    }
    fail("more than 3 redirects".into())
}

/// Where a granted program is looked for, and the only PATH a program or a
/// request is given: the system's folders.
pub const PINNED_PATH: &str = "/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin:/run/current-system/sw/bin";

/// A program by its name in the system's folders ([`PINNED_PATH`]), with
/// arguments, no shell, stdin empty, a minimal environment, 10 s, 1 MiB
/// of output.
pub fn run(argv: &[String]) -> Value {
    let fail = |e: String| json!({ "ok": false, "code": -1, "out": "", "err": e });
    let Some(prog) = argv.first() else {
        return fail("no program".into());
    };
    // Found only in the system's folders, whatever the session's PATH says
    // (a folder of the person's own, writable by any program, could hold
    // another program under the approved one's name).
    let found = std::env::split_paths(PINNED_PATH)
        .map(|d| d.join(prog))
        .find(|p| p.is_file());
    let Some(exe) = found else {
        return fail(format!("{prog} is not installed"));
    };
    let mut cmd = std::process::Command::new(exe);
    // A minimal environment: the pinned PATH and the language.
    cmd.env_clear().env("PATH", PINNED_PATH);
    for k in ["LANG", "LC_ALL"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    let mut child = match cmd
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return fail(format!("cannot run {prog}: {e}")),
    };
    let pid = child.id();
    let done = Arc::new(AtomicBool::new(false));
    let d2 = done.clone();
    // The time limit: a thread that sleeps while the program runs.
    std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if d2.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !d2.load(Ordering::Relaxed) {
            // SAFETY: a signal to the program this host started.
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
    });
    let mut out = Vec::new();
    if let Some(o) = child.stdout.take() {
        let _ = o.take(MAX_ANSWER as u64).read_to_end(&mut out);
    }
    let mut err = Vec::new();
    if let Some(e) = child.stderr.take() {
        let _ = e.take(64 * 1024).read_to_end(&mut err);
    }
    let st = child.wait();
    done.store(true, Ordering::Relaxed);
    let code = st.ok().and_then(|s| s.code()).unwrap_or(-1);
    json!({
        "ok": code == 0,
        "code": code,
        "out": String::from_utf8_lossy(&out),
        "err": String::from_utf8_lossy(&err),
    })
}

/// The machine's load, read by the host's own code (`read = ["load"]`):
/// CPU use since the last reading, memory, the root disk, temperatures.
pub fn load(prev: &Mutex<Option<(u64, u64)>>) -> Value {
    let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let cpu: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    let total: u64 = cpu.iter().sum();
    let idle = cpu.get(3).copied().unwrap_or(0) + cpu.get(4).copied().unwrap_or(0);
    let mut p = prev.lock().unwrap();
    let use_ = match *p {
        Some((t0, i0)) if total > t0 => 1.0 - (idle - i0.min(idle)) as f64 / (total - t0) as f64,
        _ => 0.0,
    };
    *p = Some((total, idle));
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let field = |k: &str| -> f64 {
        mem.lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(0.0)
            * 1024.0
    };
    let (mt, ma) = (field("MemTotal:"), field("MemAvailable:"));
    // SAFETY: a struct statvfs fills; a NUL-terminated path.
    let mut sv: libc::statvfs = unsafe { std::mem::zeroed() };
    let disk = if unsafe { libc::statvfs(c"/".as_ptr(), &mut sv) } == 0 {
        let total = sv.f_blocks as f64 * sv.f_frsize as f64;
        let free = sv.f_bavail as f64 * sv.f_frsize as f64;
        json!({ "total": total, "used": total - free })
    } else {
        json!({ "total": 0, "used": 0 })
    };
    let mut temps = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/sys/class/thermal") {
        for e in rd.flatten().take(16) {
            let p = e.path();
            if let Ok(t) = std::fs::read_to_string(p.join("temp"))
                && let Ok(t) = t.trim().parse::<f64>()
            {
                let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
                temps.push(json!({ "name": kind.trim(), "celsius": t / 1000.0 }));
            }
        }
    }
    let loadavg = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let la: Vec<f64> = loadavg
        .split_whitespace()
        .take(3)
        .filter_map(|x| x.parse().ok())
        .collect();
    json!({
        "cpu": (use_ * 1000.0).round() / 1000.0,
        "cores": cpu.len().max(1),
        "memory": { "total": mt, "used": mt - ma },
        "disk": disk,
        "temperatures": temps,
        "average": la,
    })
}

// ── the API ────────────────────────────────────────────────────

const PRELUDE: &str = r#"
local kit = {}
local function block(t)
    return function(f)
        local o = {}
        for k, v in f or {} do o[k] = v end
        o.type = t
        return o
    end
end
for _, t in { "heading", "text", "stat", "row", "toggle", "slider", "button", "list", "field", "progress", "icon", "separator", "canvas", "thumbnail" } do
    kit[t] = block(t)
end
function kit.card(items) return { type = "card", items = items } end
function kit.buttons(items) return { type = "buttons", items = items } end
return kit
"#;

fn install(lua: &Lua) -> mlua::Result<()> {
    let v = lua.create_table()?;
    let (id, version, name) = {
        let c = ctx(lua);
        (c.id.clone(), c.manifest.plugin.version.clone(), c.name.clone())
    };
    v.set("api", victi_config::plugin::API)?;
    v.set("id", id)?;
    v.set("name", name)?;
    v.set("version", version)?;
    let kit: Table = lua.load(PRELUDE).set_name("=kit").eval()?;
    kit.set_readonly(true);
    v.set("kit", kit)?;

    v.set(
        "log",
        lua.create_function(|lua, args: MultiValue| {
            let words: Vec<String> = args
                .iter()
                .map(|a| match a {
                    LuaValue::String(s) => s.to_string_lossy(),
                    other => from_lua(other)
                        .map(|v| v.to_string())
                        .unwrap_or_else(|_| format!("<{}>", other.type_name())),
                })
                .collect();
            let mut text = words.join(" ");
            text.truncate(text.floor_char_boundary(1000));
            // At most LOG_BURST lines a minute reach the session's log; the
            // rest are counted and said once.
            let mut r = reg(lua);
            let mut o = outbox(lua);
            let now = Instant::now();
            if r.log_since
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(60))
            {
                if r.log_dropped > 0 {
                    let n = r.log_dropped;
                    o.lines
                        .push(json!({ "t": "log", "text": format!("({n} more lines were not logged)") }));
                }
                r.log_since = Some(now);
                r.log_count = 0;
                r.log_dropped = 0;
            }
            if r.log_count < LOG_BURST {
                r.log_count += 1;
                o.lines.push(json!({ "t": "log", "text": text }));
            } else {
                r.log_dropped += 1;
            }
            Ok(())
        })?,
    )?;

    v.set(
        "on",
        lua.create_function(|lua, (event, f): (String, Function)| {
            const EVENTS: [&str; 12] = [
                "open", "close", "action", "press", "scroll", "menu", "result", "options", "system", "key", "mode",
                "mode-end",
            ];
            if !EVENTS.contains(&event.as_str()) {
                return Err(rt(format!("no event \"{event}\" ({})", EVENTS.join(", "))));
            }
            reg(lua).handlers.entry(event).or_default().push(f);
            Ok(())
        })?,
    )?;

    v.set(
        "indicator",
        lua.create_function(|lua, t: LuaValue| {
            let has = ctx(lua)
                .manifest
                .shell
                .as_ref()
                .is_some_and(|s| s.provides(victi_config::plugin::manifest::Provide::Indicator));
            if !has {
                return Err(rt("an indicator, but [shell] provides has no \"indicator\""));
            }
            let v = kit::indicator(&from_lua(&t).map_err(rt)?).map_err(rt)?;
            outbox(lua).indicator = Some(v.unwrap_or(Value::Null));
            Ok(())
        })?,
    )?;
    for (name, provide, max) in [
        ("popup", victi_config::plugin::manifest::Provide::Applet, kit::MAX_POPUP),
        (
            "widget",
            victi_config::plugin::manifest::Provide::Widget,
            kit::MAX_WIDGET,
        ),
    ] {
        v.set(
            name,
            lua.create_function(move |lua, t: LuaValue| {
                let has = ctx(lua).manifest.shell.as_ref().is_some_and(|s| s.provides(provide));
                if !has {
                    return Err(rt(format!(
                        "a {name}, but [shell] provides has no \"{}\"",
                        provide.name()
                    )));
                }
                let blocks = kit::blocks(&from_lua(&t).map_err(rt)?, max).map_err(rt)?;
                let thumbs = kit::thumbnails(&blocks);
                if thumbs > 0 {
                    if name == "widget" {
                        return Err(rt("thumbnails are shown in a popup only"));
                    }
                    if !ctx(lua).manifest.permissions.window_thumbnails {
                        return Err(rt(format!(
                            "{} has no permission to show window thumbnails (window_thumbnails)",
                            ctx(lua).id
                        )));
                    }
                    if thumbs > victi_config::plugin::manifest::MAX_THUMBNAILS {
                        return Err(rt(format!(
                            "at most {} thumbnails a popup",
                            victi_config::plugin::manifest::MAX_THUMBNAILS
                        )));
                    }
                }
                let mut b = Value::Array(blocks);
                resolve_pictures(lua, &mut b)?;
                let Value::Array(b) = b else { unreachable!() };
                let mut o = outbox(lua);
                if name == "popup" {
                    o.popup = Some(Value::Array(b));
                } else {
                    o.widget = Some(Value::Array(b));
                }
                Ok(())
            })?,
        )?;
    }
    v.set(
        "search",
        lua.create_function(|lua, f: Function| {
            let has = ctx(lua)
                .manifest
                .shell
                .as_ref()
                .is_some_and(|s| s.provides(victi_config::plugin::manifest::Provide::Search));
            if !has {
                return Err(rt("a search provider, but [shell] provides has no \"search\""));
            }
            // `function(query, reply)`: it answers through `reply`, now or
            // later; `function(query)`: it returns its results.
            let info = f.info();
            let mut r = reg(lua);
            r.search_replies = info.num_params >= 2;
            r.search = Some(f);
            drop(r);
            outbox(lua).lines.push(json!({ "t": "search", "on": true }));
            Ok(())
        })?,
    )?;

    // Timers.
    let timer = |every: bool| {
        move |lua: &Lua, (secs, f): (f64, Function)| -> mlua::Result<u64> {
            if !secs.is_finite() || secs < 0.0 {
                return Err(rt("a timer's seconds: a number"));
            }
            let floor = ctx(lua).floor;
            let s = (secs.ceil() as u64).max(floor).max(1);
            let mut r = reg(lua);
            if r.timers.len() >= MAX_TIMERS {
                return Err(rt(format!("more than {MAX_TIMERS} timers")));
            }
            r.next_timer += 1;
            let id = r.next_timer;
            r.timers.insert(
                id,
                Timer {
                    due: due_in(s),
                    every: every.then_some(s),
                    f,
                },
            );
            Ok(id)
        }
    };
    v.set("after", lua.create_function(timer(false))?)?;
    v.set("every", lua.create_function(timer(true))?)?;
    v.set(
        "cancel",
        lua.create_function(|lua, id: u64| {
            reg(lua).timers.remove(&id);
            Ok(())
        })?,
    )?;

    v.set("now", lua.create_function(|_, ()| Ok(now_secs()))?)?;
    v.set(
        "date",
        lua.create_function(|_, (fmt, t): (String, Option<f64>)| {
            if fmt.len() > 128 {
                return Err(rt("a date's format: at most 128 characters"));
            }
            Ok(date(&fmt, t.unwrap_or_else(now_secs)))
        })?,
    )?;

    // JSON.
    let j = lua.create_table()?;
    j.set(
        "encode",
        lua.create_function(|_, v: LuaValue| from_lua(&v).map(|v| v.to_string()).map_err(rt))?,
    )?;
    j.set(
        "decode",
        lua.create_function(|lua, s: String| {
            if s.len() > MAX_ANSWER * 2 {
                return Err(rt("JSON larger than 2 MiB"));
            }
            let v: Value = serde_json::from_str(&s).map_err(|e| rt(format!("not JSON: {e}")))?;
            to_lua(lua, &v, false)
        })?,
    )?;
    j.set_readonly(true);
    v.set("json", j)?;

    // The store.
    let store = lua.create_table()?;
    store.set(
        "get",
        lua.create_function(|lua, key: String| {
            let v = ctx(lua).store.get(&key).cloned().unwrap_or(Value::Null);
            to_lua(lua, &v, false)
        })?,
    )?;
    store.set(
        "set",
        lua.create_function(|lua, (key, val): (String, LuaValue)| {
            let v = from_lua(&val).map_err(rt)?;
            let mut c = ctx(lua);
            if key.is_empty() || key.len() > 128 {
                return Err(rt("a key: 1 to 128 characters"));
            }
            let old = c.store.clone();
            if v.is_null() {
                c.store.remove(&key);
            } else {
                c.store.insert(key, v);
            }
            let text = Value::Object(c.store.clone()).to_string();
            if text.len() > MAX_STORE {
                c.store = old;
                return Err(rt(format!("the store would be larger than {} MiB", MAX_STORE >> 20)));
            }
            let path = c.data.join("store.json");
            let tmp = c.data.join(".store.json.part");
            std::fs::write(&tmp, text)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .map_err(|e| rt(format!("the store: {e}")))
        })?,
    )?;
    store.set_readonly(true);
    v.set("store", store)?;

    // Files: the data folder, and the plugin's own read-only.
    let files = lua.create_table()?;
    files.set(
        "read",
        lua.create_function(|lua, name: String| {
            let p = inside(&ctx(lua).data, &name)?;
            match std::fs::read(&p) {
                Ok(b) if b.len() <= MAX_ANSWER * 16 => Ok(Some(lua.create_string(&b)?)),
                Ok(_) => Err(rt("a file larger than 16 MiB")),
                Err(_) => Ok(None),
            }
        })?,
    )?;
    files.set(
        "write",
        lua.create_function(|lua, (name, text): (String, mlua::LuaString)| {
            let data = ctx(lua).data.clone();
            let p = inside(&data, &name)?;
            let bytes = text.as_bytes();
            if dir_size(&data) + bytes.len() as u64 > MAX_DATA {
                return Err(rt(format!(
                    "the data folder would be larger than {} MiB",
                    MAX_DATA >> 20
                )));
            }
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| rt(e.to_string()))?;
            }
            std::fs::write(&p, &*bytes).map_err(|e| rt(format!("{name}: {e}")))
        })?,
    )?;
    files.set(
        "remove",
        lua.create_function(|lua, name: String| {
            let p = inside(&ctx(lua).data, &name)?;
            let _ = std::fs::remove_file(p);
            Ok(())
        })?,
    )?;
    files.set(
        "list",
        lua.create_function(|lua, ()| {
            let data = ctx(lua).data.clone();
            let mut names: Vec<String> = std::fs::read_dir(&data)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                        .filter_map(|e| e.file_name().into_string().ok())
                        .filter(|n| !n.starts_with('.') && n != "store.json")
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            to_lua(lua, &json!(names), false)
        })?,
    )?;
    files.set(
        "own",
        lua.create_function(|lua, name: String| {
            let p = inside(&ctx(lua).dir, &name)?;
            match std::fs::read(&p) {
                Ok(b) => Ok(Some(lua.create_string(&b)?)),
                Err(_) => Ok(None),
            }
        })?,
    )?;
    files.set_readonly(true);
    v.set("files", files)?;

    // Requests, programs, the system, the clipboard, notifications.
    let http_t = lua.create_table()?;
    http_t.set(
        "request",
        lua.create_function(|lua, (req, f): (LuaValue, Function)| {
            let req = from_lua(&req).map_err(rt)?;
            let req = match req {
                Value::String(u) => json!({ "url": u }),
                other => other,
            };
            let (allowed, id, tx) = {
                let c = ctx(lua);
                (c.manifest.permissions.network.clone(), c.id.clone(), c.jobs.clone())
            };
            let url = req["url"].as_str().unwrap_or("").to_owned();
            let host = https_host(&url).map_err(rt)?;
            if !host_allowed(&allowed, &host) {
                return Err(rt(format!("{id} has no permission to reach {host}")));
            }
            let job = {
                let mut r = reg(lua);
                if r.http_running >= MAX_HTTP {
                    return Err(rt(format!("more than {MAX_HTTP} requests at once")));
                }
                r.http_running += 1;
                r.next_job += 1;
                let job = r.next_job;
                r.waiting.insert(job, f);
                job
            };
            std::thread::spawn(move || {
                let result = http(&req, &allowed, &id);
                let _ = tx.send(Msg::Job {
                    id: job,
                    result: json!({ "http": result }),
                });
            });
            Ok(())
        })?,
    )?;
    http_t.set_readonly(true);
    v.set("http", http_t)?;

    v.set(
        "run",
        lua.create_function(|lua, (argv, f): (Vec<String>, Function)| {
            let (allowed, id, tx) = {
                let c = ctx(lua);
                (c.manifest.permissions.run.clone(), c.id.clone(), c.jobs.clone())
            };
            let prog = argv.first().cloned().unwrap_or_default();
            if !allowed.contains(&prog) {
                return Err(rt(format!("{id} has no permission to run \"{prog}\"")));
            }
            if argv.len() > 64 || argv.iter().any(|a| a.len() > 4096 || a.contains('\0')) {
                return Err(rt("at most 64 arguments of 4096 bytes"));
            }
            let job = {
                let mut r = reg(lua);
                if r.run_running >= MAX_RUN {
                    return Err(rt(format!("more than {MAX_RUN} programs at once")));
                }
                r.run_running += 1;
                r.next_job += 1;
                let job = r.next_job;
                r.waiting.insert(job, f);
                job
            };
            std::thread::spawn(move || {
                let result = run(&argv);
                let _ = tx.send(Msg::Job {
                    id: job,
                    result: json!({ "run": result }),
                });
            });
            Ok(())
        })?,
    )?;

    let system = lua.create_table()?;
    system.set(
        "get",
        lua.create_function(|lua, (what, f): (String, Function)| {
            let granted = ctx(lua).manifest.permissions.read.contains(&what);
            if !granted {
                let id = ctx(lua).id.clone();
                return Err(rt(format!("{id} has no permission to read \"{what}\"")));
            }
            if what == "load" {
                // Read here, by the host's own code; answered as a job so
                // the call order is the same as for the others.
                static PREV: Mutex<Option<(u64, u64)>> = Mutex::new(None);
                let tx = ctx(lua).jobs.clone();
                let job = {
                    let mut r = reg(lua);
                    r.next_job += 1;
                    let job = r.next_job;
                    r.waiting.insert(job, f);
                    job
                };
                let _ = tx.send(Msg::Job {
                    id: job,
                    result: json!({ "value": load(&PREV) }),
                });
                return Ok(());
            }
            ask(lua, "get", &what, Value::Null, Some(f))
        })?,
    )?;
    system.set(
        "set",
        // `f`, if given, is called with what the shell answered: `true`
        // once it is done, `{ error = … }` if it could not be.
        lua.create_function(|lua, (what, args, f): (String, LuaValue, Option<Function>)| {
            let granted = ctx(lua).manifest.permissions.control.contains(&what);
            if !granted {
                let id = ctx(lua).id.clone();
                return Err(rt(format!("{id} has no permission to control \"{what}\"")));
            }
            let args = from_lua(&args).map_err(rt)?;
            ask(lua, "set", &what, args, f)
        })?,
    )?;
    system.set(
        "watch",
        lua.create_function(|lua, (what, f): (String, Function)| {
            let granted = ctx(lua).manifest.permissions.read.contains(&what);
            if !granted {
                let id = ctx(lua).id.clone();
                return Err(rt(format!("{id} has no permission to read \"{what}\"")));
            }
            if what == "load" {
                return Err(rt(
                    "the load has no changes to watch: read it with victi.system.get on a timer",
                ));
            }
            reg(lua).handlers.entry(format!("system:{what}")).or_default().push(f);
            outbox(lua).lines.push(json!({ "t": "watch", "what": what }));
            Ok(())
        })?,
    )?;
    system.set_readonly(true);
    v.set("system", system)?;

    let clip = lua.create_table()?;
    clip.set(
        "history",
        lua.create_function(|lua, f: Function| {
            if !ctx(lua).manifest.permissions.clipboard_history {
                return Err(rt("no permission to read the clipboard history"));
            }
            ask(lua, "history", "", Value::Null, Some(f))
        })?,
    )?;
    clip.set(
        "restore",
        lua.create_function(|lua, id: u64| {
            if !ctx(lua).manifest.permissions.clipboard_history {
                return Err(rt("no permission to use the clipboard history"));
            }
            ask(lua, "restore", "", json!(id), None)
        })?,
    )?;
    clip.set(
        "copy",
        lua.create_function(|lua, text: String| {
            if !ctx(lua).manifest.permissions.clipboard_write {
                return Err(rt("no permission to copy to the clipboard"));
            }
            if text.len() > MAX_BODY {
                return Err(rt(format!("at most {} KiB of text", MAX_BODY / 1024)));
            }
            ask(lua, "copy", "", json!(text), None)
        })?,
    )?;
    clip.set_readonly(true);
    v.set("clipboard", clip)?;

    // `victi.keys`: the keyboard mode (grant `keyboard_mode`), started
    // only from the handler of its own shortcut's action, and left.
    let keys_t = lua.create_table()?;
    keys_t.set(
        "mode",
        lua.create_function(|lua, f: Option<Function>| {
            {
                let c = ctx(lua);
                if !c.manifest.permissions.keyboard_mode || c.manifest.keys.mode.is_none() {
                    return Err(rt("no permission to take the keyboard"));
                }
            }
            let mut r = reg(lua);
            if !std::mem::take(&mut r.mode_may_start) {
                return Err(rt(
                    "the keyboard mode starts only from the handler of its own shortcut (on(\"key\", …)), once a press",
                ));
            }
            drop(r);
            ask(lua, "mode", "enter", Value::Null, f)
        })?,
    )?;
    keys_t.set(
        "leave",
        lua.create_function(|lua, ()| {
            if !ctx(lua).manifest.permissions.keyboard_mode {
                return Err(rt("no permission to take the keyboard"));
            }
            ask(lua, "mode", "leave", Value::Null, None)
        })?,
    )?;
    keys_t.set_readonly(true);
    v.set("keys", keys_t)?;

    v.set(
        "notify",
        lua.create_function(|lua, t: LuaValue| {
            let t = from_lua(&t).map_err(rt)?;
            {
                let mut c = ctx(lua);
                if !c.manifest.permissions.notify {
                    return Err(rt("no permission to notify"));
                }
                if c.last_notify.is_some_and(|l| l.elapsed() < NOTIFY_EVERY) {
                    return Err(rt("at most one notification a minute"));
                }
                c.last_notify = Some(Instant::now());
            }
            let title: String = t["title"].as_str().unwrap_or("").chars().take(120).collect();
            let body: String = t["body"].as_str().unwrap_or("").chars().take(500).collect();
            ask(lua, "notify", "", json!({ "title": title, "body": body }), None)
        })?,
    )?;

    // `victi.arrange`: hide, move and add items of the look's places, with
    // the grant "arrange the shell" (victi-session's docs/plugins.md). The
    // whole of its changes goes to the supervisor each time; items VictiDE
    // protects are refused here and there.
    let arr = lua.create_table()?;
    fn arrange_send(lua: &Lua, op: Option<victi_config::arrange::Op>, f: Option<Function>) -> mlua::Result<()> {
        let all = {
            let mut c = ctx(lua);
            if !c.manifest.permissions.arrange {
                return Err(rt("no permission to arrange the shell"));
            }
            let mut all = c.arrange.clone();
            if let Some(op) = op {
                victi_config::arrange::check_ops(std::slice::from_ref(&op)).map_err(rt)?;
                // The newest change of an item is the one kept.
                all.retain(|o| o.item() != op.item());
                all.push(op);
                victi_config::arrange::check_ops(&all).map_err(rt)?;
            } else {
                all.clear();
            }
            c.arrange = all.clone();
            all
        };
        ask(
            lua,
            "arrange",
            "set",
            serde_json::to_value(&all).unwrap_or(Value::Null),
            f,
        )
    }
    arr.set(
        "place",
        lua.create_function(
            |lua, (item, place, how, f): (String, String, Option<LuaValue>, Option<Function>)| {
                let how = match how {
                    Some(h) => from_lua(&h).map_err(rt)?,
                    None => Value::Null,
                };
                let op = victi_config::arrange::Op::Place {
                    item,
                    place,
                    before: how["before"].as_str().map(str::to_owned),
                    at: how["at"].as_u64().map(|n| n as usize),
                };
                arrange_send(lua, Some(op), f)
            },
        )?,
    )?;
    arr.set(
        "hide",
        lua.create_function(|lua, (item, f): (String, Option<Function>)| {
            arrange_send(lua, Some(victi_config::arrange::Op::Hide { item }), f)
        })?,
    )?;
    arr.set(
        "reset",
        lua.create_function(|lua, f: Option<Function>| arrange_send(lua, None, f))?,
    )?;
    arr.set(
        "places",
        lua.create_function(|lua, f: Function| {
            if !ctx(lua).manifest.permissions.arrange {
                return Err(rt("no permission to arrange the shell"));
            }
            ask(lua, "arrange", "places", Value::Null, Some(f))
        })?,
    )?;
    arr.set_readonly(true);
    v.set("arrange", arr)?;

    // `require`: a module of the plugin's own folder.
    lua.globals().raw_set(
        "require",
        lua.create_function(|lua, name: String| {
            if let Some(v) = reg(lua).modules.get(&name) {
                return Ok(v.clone());
            }
            let ok = !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/'))
                && !name.starts_with('/');
            if !ok {
                return Err(rt(format!("require(\"{name}\"): a module of the plugin's own folder")));
            }
            let dir = ctx(lua).dir.clone();
            let p = inside(&dir, &format!("{name}.luau"))?;
            let src = std::fs::read_to_string(&p).map_err(|_| rt(format!("no module {name}.luau")))?;
            let v: LuaValue = lua.load(src).set_name(format!("@{name}.luau")).eval()?;
            reg(lua).modules.insert(name, v.clone());
            Ok(v)
        })?,
    )?;

    // `victi.options`, read-only and replaced when they change.
    let meta = lua.create_table()?;
    meta.set(
        "__index",
        lua.create_function(|lua, (_t, k): (LuaValue, String)| {
            if k == "options" {
                let o = ctx(lua).options.clone();
                return to_lua(lua, &o, true);
            }
            Ok(LuaValue::Nil)
        })?,
    )?;
    v.set_metatable(Some(meta))?;
    lua.globals().raw_set("victi", v)?;
    Ok(())
}

/// A provider's results checked: at most 8, each a result of the kit (a
/// result that is not is left out and said).
fn search_hits(v: &Value) -> (Vec<Value>, Vec<String>) {
    let mut errors = Vec::new();
    let hits = match v {
        Value::Array(a) => a
            .iter()
            .take(8)
            .filter_map(|r| kit::result(r).map_err(|e| errors.push(e)).ok())
            .collect(),
        Value::Null => Vec::new(),
        Value::Object(o) if o.is_empty() => Vec::new(),
        _ => {
            errors.push("search: return a list of results".into());
            Vec::new()
        }
    };
    (hits, errors)
}

/// `reply(results)` of the search tagged `n`: sent if it is still the one
/// asked and not yet answered; dropped otherwise.
fn answer_search(lua: &Lua, n: u64, v: &LuaValue) {
    {
        let mut r = reg(lua);
        if r.search_n != n || r.search_answered {
            return;
        }
        r.search_answered = true;
    }
    let (hits, errors) = match from_lua(v) {
        Ok(v) => search_hits(&v),
        Err(e) => (Vec::new(), vec![e]),
    };
    let mut o = outbox(lua);
    for e in errors {
        o.lines.push(json!({ "t": "error", "text": e }));
    }
    o.lines.push(json!({ "t": "hits", "n": n, "v": hits }));
}

/// A question for the supervisor: its answer comes back as a call of `f`.
fn ask(lua: &Lua, what: &str, name: &str, args: Value, f: Option<Function>) -> mlua::Result<()> {
    let q = {
        let mut r = reg(lua);
        if r.waiting.len() > 64 {
            return Err(rt("more than 64 questions waiting"));
        }
        r.next_job += 1;
        let q = r.next_job;
        if let Some(f) = f {
            r.waiting.insert(q, f);
        }
        q
    };
    outbox(lua)
        .lines
        .push(json!({ "t": "ask", "q": q, "what": what, "name": name, "args": args }));
    Ok(())
}

/// A sandboxed VM with the `victi` table.
fn vm(budget: &Arc<Budget>, c: Context) -> mlua::Result<Lua> {
    let libs = StdLib::COROUTINE
        | StdLib::TABLE
        | StdLib::STRING
        | StdLib::UTF8
        | StdLib::BIT
        | StdLib::MATH
        | StdLib::BUFFER
        | StdLib::VECTOR;
    let lua = Lua::new_with(libs, LuaOptions::default())?;
    lua.set_memory_limit(MEMORY)?;
    let g = lua.globals();
    for name in [
        "require",
        "loadstring",
        "load",
        "dofile",
        "loadfile",
        "getfenv",
        "setfenv",
        "os",
        "io",
        "debug",
        "package",
        "collectgarbage",
    ] {
        g.raw_set(name, LuaValue::Nil)?;
    }
    lua.set_app_data(c);
    lua.set_app_data(Registry::default());
    lua.set_app_data(Outbox::default());
    install(&lua)?;
    lua.sandbox(true)?;
    let b = budget.clone();
    lua.set_interrupt(move |lua| match b.check() {
        Ok(()) => Ok(VmState::Continue),
        Err(why) => Err(rt(match location(lua) {
            Some(at) => format!("{at}: {why}"),
            None => why,
        })),
    });
    Ok(lua)
}

/// The plugin's VM, its counts, and what it last showed.
struct Host {
    lua: Lua,
    budget: Arc<Budget>,
    failures: u32,
    calls: u64,
    time: Duration,
    shown: [Option<Value>; 3],
}

impl Host {
    /// Runs `f` with `args` within a budget: errors counted, what the call
    /// set sent after it. Its result, as JSON.
    fn call(&mut self, f: &Function, args: Vec<LuaValue>, steps: u64, time: Duration) -> Result<Value, String> {
        let t0 = Instant::now();
        self.budget.start(time, steps);
        let r = f.call::<LuaValue>(args.into_iter().collect::<MultiValue>());
        self.budget.stop();
        self.time += t0.elapsed();
        self.calls += 1;
        let r = match r {
            Ok(v) => from_lua(&v),
            Err(e) => {
                let _ = self.lua.gc_collect();
                Err(describe(&e))
            }
        };
        self.flush();
        match r {
            Ok(v) => {
                self.failures = 0;
                Ok(v)
            }
            Err(why) => {
                self.fail(&why);
                Err(why)
            }
        }
    }

    fn fail(&mut self, why: &str) {
        self.failures += 1;
        emit(&json!({ "t": "error", "text": why }));
        if self.failures >= MAX_FAILURES {
            emit(&json!({ "t": "failed", "why": format!("{MAX_FAILURES} failed calls in a row; the last: {why}") }));
            std::process::exit(3);
        }
    }

    /// Sends what the last call set: log lines, asks, and the indicator,
    /// popup and widget when they changed.
    fn flush(&mut self) {
        let o = std::mem::take(&mut *outbox(&self.lua));
        for l in o.lines {
            emit(&l);
        }
        for (i, (name, v)) in [("indicator", o.indicator), ("popup", o.popup), ("widget", o.widget)]
            .into_iter()
            .enumerate()
        {
            if let Some(v) = v
                && self.shown[i].as_ref() != Some(&v)
            {
                emit(&json!({ "t": name, "v": v }));
                self.shown[i] = Some(v);
            }
        }
    }

    fn handlers(&self, event: &str) -> Vec<Function> {
        reg(&self.lua).handlers.get(event).cloned().unwrap_or_default()
    }

    fn event(&mut self, name: &str, args: &[Value]) {
        let fs = self.handlers(name);
        // The press of the shortcut that starts its keyboard mode: only
        // its handler may start it, once.
        let starts_mode = name == "key"
            && ctx(&self.lua)
                .manifest
                .keys
                .mode
                .as_ref()
                .is_some_and(|m| args.first().and_then(Value::as_str) == Some(m.action.as_str()));
        reg(&self.lua).mode_may_start = starts_mode;
        for f in fs {
            let a: Vec<LuaValue> = args
                .iter()
                .map(|v| to_lua(&self.lua, v, true).unwrap_or(LuaValue::Nil))
                .collect();
            let _ = self.call(&f, a, CALL_STEPS, CALL_TIME);
        }
        reg(&self.lua).mode_may_start = false;
    }

    /// A query for the search provider, the message's `n` its tag. A
    /// provider of one parameter returns its results; one of two
    /// (`victi.search(function(query, reply) …)`) answers through `reply`,
    /// now or later (after reading a file, a question to the shell): only
    /// its answer to the newest query is sent, once; one to a query asked
    /// before is dropped, so a slow provider never answers the words typed
    /// after with what it found for the words before.
    fn search(&mut self, n: u64, q: &Value) {
        {
            let mut r = reg(&self.lua);
            r.search_n = n;
            r.search_answered = false;
        }
        let Some(f) = reg(&self.lua).search.clone() else {
            emit(&json!({ "t": "hits", "n": n, "v": [] }));
            return;
        };
        let replies = reg(&self.lua).search_replies;
        let q = to_lua(&self.lua, q, true).unwrap_or(LuaValue::Nil);
        let mut args = vec![q];
        if replies {
            let reply = self.lua.create_function(move |lua, v: LuaValue| {
                answer_search(lua, n, &v);
                Ok(())
            });
            match reply {
                Ok(f) => args.push(LuaValue::Function(f)),
                Err(_) => {
                    emit(&json!({ "t": "hits", "n": n, "v": [] }));
                    return;
                }
            }
        }
        match self.call(&f, args, CALL_STEPS, CALL_TIME) {
            // Answered through `reply`, inside the call or later.
            Ok(_) if replies => {}
            Ok(v) => {
                let (hits, errors) = search_hits(&v);
                for e in errors {
                    self.fail(&e);
                }
                emit(&json!({ "t": "hits", "n": n, "v": hits }));
            }
            Err(_) => {
                if replies {
                    reg(&self.lua).search_answered = true;
                }
                emit(&json!({ "t": "hits", "n": n, "v": [] }));
            }
        }
    }

    fn done(&self, n: u64) {
        emit(&json!({
            "t": "done", "n": n, "calls": self.calls,
            "ms": self.time.as_millis() as u64, "mem": self.lua.used_memory(),
        }));
    }

    /// The timers due now, run; when the next one is.
    fn timers(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let due: Vec<(u64, Function, Option<u64>)> = reg(&self.lua)
            .timers
            .iter()
            .filter(|(_, t)| t.due <= now + Duration::from_millis(5))
            .map(|(id, t)| (*id, t.f.clone(), t.every))
            .collect();
        for (id, f, every) in due {
            {
                let mut r = reg(&self.lua);
                match every {
                    Some(s) => {
                        if let Some(t) = r.timers.get_mut(&id) {
                            t.due = due_in(s);
                        }
                    }
                    None => {
                        r.timers.remove(&id);
                    }
                }
            }
            let _ = self.call(&f, Vec::new(), CALL_STEPS, CALL_TIME);
        }
        reg(&self.lua).timers.values().map(|t| t.due).min()
    }
}

/// Compiles every Luau file of `dir` (`--check`): its first error.
pub fn check(dir: &Path) -> Result<usize, String> {
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let mut n = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let mut rd: Vec<_> = std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten().collect();
        rd.sort_by_key(|e| e.path());
        for e in rd {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "luau") {
                let src = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
                let rel = p.strip_prefix(dir).unwrap_or(&p).display().to_string();
                lua.load(src)
                    .set_name(format!("@{rel}"))
                    .into_function()
                    .map_err(|e| describe(&e))?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// `victi-shell plugin-host …`: the process's whole life.
pub fn main(args: &[String]) -> i32 {
    if args.first().is_some_and(|a| a == "--check") {
        let Some(dir) = args.get(1) else {
            eprintln!("usage: victi-shell plugin-host --check DIR");
            return 2;
        };
        return match check(Path::new(dir)) {
            Ok(n) => {
                println!("ok: {n} Luau files compiled");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    let (Some(id), Some(dir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: victi-shell plugin-host ID DIR");
        return 2;
    };
    match serve(id, Path::new(dir)) {
        Ok(()) => 0,
        Err(e) => {
            emit(&json!({ "t": "failed", "why": e }));
            3
        }
    }
}

fn serve(id: &str, dir: &Path) -> Result<(), String> {
    let plugin = victi_config::plugin::Plugin::load(dir, Origin::User)?;
    if plugin.id() != id {
        return Err(format!("the folder holds {}, not {id}", plugin.id()));
    }
    let shell = plugin.manifest.shell.clone().ok_or("no [shell] part")?;
    let (tx, rx) = mpsc::channel::<Msg>();
    // stdin, read on a thread of its own: blocked in read while idle.
    let tx_in = tx.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(l) => {
                    if tx_in.send(Msg::Line(l)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = tx_in.send(Msg::Closed);
    });
    // The first message: `start`.
    let first = match rx.recv() {
        Ok(Msg::Line(l)) => serde_json::from_str::<Value>(&l).map_err(|e| e.to_string())?,
        _ => return Ok(()),
    };
    if first["t"] != "start" {
        return Err("the first message is not start".into());
    }
    let data = PathBuf::from(first["data"].as_str().ok_or("start: no data folder")?);
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    let store = std::fs::read_to_string(data.join("store.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let floor = (shell.timer.ceil() as u64).max(1);
    let c = Context {
        id: id.to_owned(),
        name: plugin.manifest.plugin.name.clone(),
        dir: dir.to_path_buf(),
        data,
        manifest: plugin.manifest.clone(),
        floor,
        options: first["options"].clone(),
        store,
        last_notify: None,
        arrange: Vec::new(),
        jobs: tx.clone(),
    };
    let budget = Arc::new(Budget::new());
    let lua = vm(&budget, c).map_err(|e| describe(&e))?;
    let mut host = Host {
        lua,
        budget,
        failures: 0,
        calls: 0,
        time: Duration::ZERO,
        shown: [None, None, None],
    };
    let main = inside(dir, &shell.main).map_err(|e| describe(&e))?;
    let src = std::fs::read_to_string(&main).map_err(|e| format!("{}: {e}", shell.main))?;
    let f = host
        .lua
        .load(src)
        .set_name(format!("@{}", shell.main))
        .into_function()
        .map_err(|e| describe(&e))?;
    if let Err(e) = host.call(&f, Vec::new(), LOAD_STEPS, LOAD_TIME) {
        // The top level failing is the plugin failing.
        return Err(format!("{}: {e}", shell.main));
    }
    host.done(first["n"].as_u64().unwrap_or(0));
    let mut next = reg(&host.lua).timers.values().map(|t| t.due).min();
    loop {
        let msg = match next {
            None => rx.recv().ok(),
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    next = host.timers();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => None,
            },
        };
        match msg {
            None | Some(Msg::Closed) => return Ok(()),
            Some(Msg::Job { id, result }) => {
                let f = {
                    let mut r = reg(&host.lua);
                    if result.get("http").is_some() {
                        r.http_running = r.http_running.saturating_sub(1);
                    }
                    if result.get("run").is_some() {
                        r.run_running = r.run_running.saturating_sub(1);
                    }
                    r.waiting.remove(&id)
                };
                if let Some(f) = f {
                    let mut v = result
                        .get("http")
                        .or(result.get("run"))
                        .or(result.get("value"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    // A picture fetched: handed to the shell, its name to the plugin.
                    if let (Some(png), Some(pic)) = (v.get("png").and_then(Value::as_str), v["picture"].as_str()) {
                        let bytes = super::unhex(png).unwrap_or_default();
                        keep_picture(&host.lua, &bytes, pic.trim_start_matches("pic:"));
                        if let Some(o) = v.as_object_mut() {
                            o.remove("png");
                        }
                    }
                    let a = to_lua(&host.lua, &v, false).unwrap_or(LuaValue::Nil);
                    let _ = host.call(&f, vec![a], CALL_STEPS, CALL_TIME);
                }
            }
            Some(Msg::Line(l)) => {
                let Ok(m) = serde_json::from_str::<Value>(&l) else {
                    continue;
                };
                let n = m["n"].as_u64().unwrap_or(0);
                match m["t"].as_str().unwrap_or("") {
                    "event" => {
                        let name = m["name"].as_str().unwrap_or("").to_owned();
                        let args = m["args"].as_array().cloned().unwrap_or_default();
                        if name == "system" {
                            let what = args.first().and_then(Value::as_str).unwrap_or("").to_owned();
                            let fs = host.handlers(&format!("system:{what}"));
                            for f in fs {
                                let a = to_lua(&host.lua, args.get(1).unwrap_or(&Value::Null), true)
                                    .unwrap_or(LuaValue::Nil);
                                let _ = host.call(&f, vec![a], CALL_STEPS, CALL_TIME);
                            }
                        } else {
                            host.event(&name, &args);
                        }
                    }
                    "options" => {
                        ctx(&host.lua).options = m["v"].clone();
                        host.event("options", &[]);
                    }
                    "search" => host.search(n, &m["q"]),
                    "answer" => {
                        let q = m["q"].as_u64().unwrap_or(0);
                        let f = reg(&host.lua).waiting.remove(&q);
                        if let Some(f) = f {
                            let v = if m["ok"] == true {
                                m["value"].clone()
                            } else {
                                json!({ "error": m["value"] })
                            };
                            let a = to_lua(&host.lua, &v, false).unwrap_or(LuaValue::Nil);
                            let _ = host.call(&f, vec![a], CALL_STEPS, CALL_TIME);
                        }
                    }
                    _ => {}
                }
                host.done(n);
            }
        }
        next = host.timers();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request goes only to the internet: an address of this machine or
    /// its network, by number or by a name that leads there, is refused.
    #[test]
    fn a_request_never_reaches_this_machine_or_its_network() {
        for bad in [
            "127.0.0.1",
            "10.1.2.3",
            "172.20.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "192.0.2.1",
            "[::1]",
            "[fe80::1]",
            "localhost",
        ] {
            assert!(vetted_address(bad).is_err(), "{bad}");
        }
        assert!(vetted_address("1.1.1.1").is_ok());
        for ip in [
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "ff02::1",
        ] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(public_ip("2606:4700::1111".parse().unwrap()));
        assert!(public_ip("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn an_address_says_its_host_only_when_it_is_plain_https() {
        assert_eq!(https_host("https://api.example.org/x?y").unwrap(), "api.example.org");
        assert_eq!(https_host("https://api.example.org:443/").unwrap(), "api.example.org");
        assert!(https_host("http://api.example.org/").is_err());
        assert!(https_host("https://u:p@api.example.org/").is_err());
        assert!(https_host("https://api.example.org:8443/").is_err());
        assert!(https_host("https://api.example.org/a b").is_err());
        assert!(https_host("HTTPS://api.example.org/").is_err());
    }
}
