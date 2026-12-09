//! Plugins of the shell (victi-session's docs/plugins.md): the enabled
//! shell plugins' host processes, the registry of what they show, the
//! scenes' feeds of it, and `victi-shell msg plugin …`.
//!
//! - **Nothing for a plugin that is off.** With `[plugins] enabled` empty,
//!   nothing here runs: no process, no thread, and the feeds stay empty.
//! - **One process a plugin** (`victi-shell plugin-host`, [`host`]), started
//!   by a thread of its own that holds it, its pipes and its watchdog: the
//!   thread sleeps in `recv` until something is sent or said, and waits on
//!   a clock only while the host owes an answer (3 s), so an idle plugin
//!   wakes nothing here either.
//! - **Crashes** are started again after 1, 2, 4, 8 and 16 s; the sixth
//!   in 10 minutes, or a host that says it failed, marks it failed.
//! - **The registry** keeps each plugin's indicator, popup, widget and
//!   search provider as data; the feeds hand it to the bars, the launcher
//!   and the desktop widgets as texts ([`Plugins::publish`]), drawn by the
//!   look's kit (`lib/kit.scn`).

pub mod host;
pub mod kit;
pub mod sni;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use victi_config::PluginsConfig;
use victi_config::plugin::manifest::{Manifest, Provide};
use victi_config::plugin::{self, Plugin, Readiness};

use crate::feed::Feed;

/// How long a host may take to answer a message.
pub const ANSWER: Duration = Duration::from_secs(3);
/// The waits before a crashed host starts again.
pub const BACKOFF: [u64; 5] = [1, 2, 4, 8, 16];
/// Crashes within [`CRASH_WINDOW`] that mark a plugin failed.
pub const MAX_CRASHES: usize = 6;
pub const CRASH_WINDOW: Duration = Duration::from_secs(600);
/// How long the launcher waits for the providers.
pub const SEARCH_WAIT: Duration = Duration::from_millis(300);

/// What the shell answers a host's question with (the system's state, the
/// clipboard history, a notification): `what`, `name`, `args`, checked
/// against the manifest again before it is asked.
pub type Asker = Arc<dyn Fn(&str, &Manifest, &str, &str, &Value) -> Result<Value, String> + Send + Sync>;

enum Cmd {
    /// A message for the host (its `n` added here).
    Send(Value),
    /// A query for its search provider; the hits go to the channel.
    Search(String, mpsc::Sender<Vec<Value>>),
    /// A line the host wrote, of the host's generation.
    Line(u64, String),
    /// The host's output ended.
    Eof(u64),
    Stop,
}

/// One enabled plugin.
struct Entry {
    plugin: Plugin,
    state: &'static str,
    why: String,
    tx: Option<mpsc::Sender<Cmd>>,
    pid: u32,
    restarts: u32,
    last_error: String,
    stats: Value,
    indicator: Value,
    popup: Value,
    widget: Value,
    search: bool,
    options: Value,
    watching: Vec<String>,
}

impl Entry {
    fn new(plugin: Plugin) -> Entry {
        Entry {
            plugin,
            state: "disabled",
            why: String::new(),
            tx: None,
            pid: 0,
            restarts: 0,
            last_error: String::new(),
            stats: json!({}),
            indicator: Value::Null,
            popup: json!([]),
            widget: json!([]),
            search: false,
            options: json!({}),
            watching: Vec::new(),
        }
    }

    fn clear_shown(&mut self) {
        self.indicator = Value::Null;
        self.popup = json!([]);
        self.widget = json!([]);
        self.search = false;
        self.watching.clear();
    }

    fn send(&self, v: Value) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Cmd::Send(v));
        }
    }
}

#[derive(Default)]
struct Inner {
    /// The enabled ids, in the order they were enabled.
    enabled: Vec<String>,
    options: BTreeMap<String, toml::Table>,
    entries: BTreeMap<String, Entry>,
    /// Something was published: from then on the feeds always say all.
    published: bool,
    hits_seq: u64,
    hits: Value,
}

pub struct Plugins {
    me: Weak<Plugins>,
    inner: Mutex<Inner>,
    /// The bars': `text plugins.bar`, `text plugins.popups`.
    pub bar: Arc<Feed>,
    /// The desktop widgets': `text plugins.widgets`.
    pub widgets: Arc<Feed>,
    /// The launcher's: `fact plugins.search`, `text plugins.hits`.
    pub launcher: Arc<Feed>,
    asker: Mutex<Option<Asker>>,
    /// Told the registry whenever it changes (`plugin watch`), and the
    /// status-notifier export.
    watchers: Mutex<Vec<std::os::unix::net::UnixStream>>,
    /// The program a host runs (this one; another in tests).
    exe: Mutex<PathBuf>,
    /// The plugins whose widget is seen on some desktop now.
    widgets_seen: Mutex<std::collections::BTreeSet<String>>,
    /// The indicators as status-notifier items, while a look whose bar is
    /// not VictiDE's is applied ([`sni`]).
    export: Mutex<Option<sni::Export>>,
}

/// The data folder of a plugin.
fn data_dir(id: &str) -> Option<PathBuf> {
    plugin::data_dir(id)
}

/// The environment a host gets: nothing but these.
const ENV_KEPT: [&str; 4] = ["HOME", "LANG", "PATH", "LC_ALL"];

impl Plugins {
    pub fn new() -> Arc<Plugins> {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("victi-shell"));
        Arc::new_cyclic(|me| Plugins {
            me: me.clone(),
            inner: Mutex::new(Inner::default()),
            bar: Arc::new(Feed::default()),
            widgets: Arc::new(Feed::default()),
            launcher: Arc::new(Feed::default()),
            asker: Mutex::new(None),
            watchers: Mutex::new(Vec::new()),
            exe: Mutex::new(exe),
            widgets_seen: Mutex::new(std::collections::BTreeSet::new()),
            export: Mutex::new(None),
        })
    }

    #[cfg(test)]
    fn set_exe(&self, exe: PathBuf) {
        *self.exe.lock().unwrap() = exe;
    }

    pub fn set_asker(&self, a: Asker) {
        *self.asker.lock().unwrap() = Some(a);
    }

    /// Whether the indicators go to the session's tray as status-notifier
    /// items: while a look that draws a bar of its own is applied (a
    /// `shell` look). Off drops every item.
    pub fn set_export(&self, on: bool) {
        {
            let mut x = self.export.lock().unwrap();
            if on == x.is_some() {
                return;
            }
            *x = on.then(|| sni::Export::new(self.me.clone()));
        }
        if on {
            self.publish();
        }
    }

    /// `[plugins]` of victi.toml, now: starts what was enabled, stops what
    /// was disabled, gives the running ones their options when they changed.
    pub fn configure(&self, cfg: &PluginsConfig) {
        let mut inner = self.inner.lock().unwrap();
        if inner.enabled == cfg.enabled && inner.options == cfg.options && !inner.enabled.is_empty() {
            return;
        }
        if cfg.enabled.is_empty() && inner.entries.is_empty() {
            inner.enabled.clear();
            inner.options = cfg.options.clone();
            return;
        }
        inner.enabled = cfg.enabled.clone();
        inner.options = cfg.options.clone();
        // Stopped: those no longer enabled.
        let gone: Vec<String> = inner
            .entries
            .keys()
            .filter(|k| !cfg.enabled.contains(k))
            .cloned()
            .collect();
        for id in gone {
            if let Some(e) = inner.entries.remove(&id)
                && let Some(tx) = e.tx
            {
                let _ = tx.send(Cmd::Stop);
            }
            eprintln!("victi-shell: plugin {id}: off");
        }
        let approvals = plugin::approvals();
        for id in cfg.enabled.clone() {
            let opts = self.option_values(&inner, &id);
            if let Some(e) = inner.entries.get_mut(&id) {
                if e.tx.is_some() && e.options != opts {
                    e.options = opts.clone();
                    e.send(json!({ "t": "options", "v": opts }));
                }
                continue;
            }
            let entry = self.prepare(&id, &approvals, opts);
            inner.entries.insert(id, entry);
        }
        drop(inner);
        self.publish();
    }

    fn option_values(&self, inner: &Inner, id: &str) -> Value {
        let Ok(p) = plugin::find(id) else { return json!({}) };
        let (vals, notes) = victi_config::options::values(&p.manifest.options, inner.options.get(id));
        for n in notes {
            eprintln!("victi-shell: plugin {id}: option {n}");
        }
        serde_json::to_value(vals).unwrap_or_else(|_| json!({}))
    }

    /// An enabled plugin: checked, and its host started when it may run.
    fn prepare(&self, id: &str, approvals: &victi_config::approvals::Approvals, options: Value) -> Entry {
        let p = match plugin::find(id) {
            Ok(p) => p,
            Err(e) => {
                let mut x = Entry::new(Plugin {
                    manifest: placeholder(id),
                    dir: PathBuf::new(),
                    origin: victi_config::look::Origin::User,
                });
                x.state = "failed";
                x.why = e;
                return x;
            }
        };
        let mut e = Entry::new(p);
        e.options = options;
        match plugin::readiness(&e.plugin, approvals) {
            Readiness::Runs { .. } => {}
            other => {
                e.state = match &other {
                    Readiness::NeedsApproval { .. } => "needs-approval",
                    Readiness::Unsupported(_) => "unsupported",
                    _ => "failed",
                };
                e.why = other.why();
                eprintln!("victi-shell: plugin {id}: {}: {}", e.state, e.why);
                return e;
            }
        }
        if e.plugin.manifest.shell.is_none() {
            // A metator part only: metator runs it.
            e.state = "running";
            e.why = "runs in metator".into();
            return e;
        }
        let (tx, rx) = mpsc::channel();
        e.tx = Some(tx.clone());
        e.state = "starting";
        let me = self.me.clone();
        let id2 = id.to_owned();
        let dir = e.plugin.dir.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("plugin {id}"))
            .spawn(move || manage(me, id2, dir, tx, rx));
        if let Err(err) = spawned {
            e.tx = None;
            e.state = "failed";
            e.why = format!("no thread: {err}");
        }
        eprintln!("victi-shell: plugin {id}: on");
        e
    }

    /// Stops every host (the shell stops).
    pub fn stop(&self) {
        let mut inner = self.inner.lock().unwrap();
        for e in inner.entries.values_mut() {
            if let Some(tx) = e.tx.take() {
                let _ = tx.send(Cmd::Stop);
            }
        }
    }

    /// How many hosts run.
    #[cfg(test)]
    pub fn running(&self) -> usize {
        self.inner
            .lock()
            .unwrap()
            .entries
            .values()
            .filter(|e| e.pid != 0)
            .count()
    }

    fn with<T>(&self, id: &str, f: impl FnOnce(&mut Entry) -> T) -> Option<T> {
        self.inner.lock().unwrap().entries.get_mut(id).map(f)
    }

    /// A host said something.
    fn heard(&self, id: &str, v: &Value) {
        let mut changed = false;
        let mut answer: Option<(u64, String, String, Value)> = None;
        self.with(id, |e| match v["t"].as_str().unwrap_or("") {
            "indicator" => {
                e.indicator = v["v"].clone();
                changed = true;
            }
            "popup" => {
                e.popup = v["v"].clone();
                changed = true;
            }
            "widget" => {
                e.widget = v["v"].clone();
                changed = true;
            }
            "search" => {
                e.search = v["on"] == true;
                changed = true;
            }
            "watch" => {
                if let Some(w) = v["what"].as_str()
                    && !e.watching.iter().any(|x| x == w)
                {
                    e.watching.push(w.to_owned());
                }
            }
            "done" => {
                e.stats = json!({ "calls": v["calls"], "ms": v["ms"], "memory": v["mem"] });
                if e.state == "starting" {
                    e.state = "running";
                    e.why.clear();
                    changed = true;
                    // Its widget is already on a desktop: it is told so.
                    if self.widgets_seen.lock().unwrap().contains(id) {
                        e.send(json!({ "t": "event", "name": "open", "args": ["widget"] }));
                    }
                }
            }
            "log" => eprintln!("victi-shell: plugin {id}: {}", v["text"].as_str().unwrap_or("")),
            "error" => {
                e.last_error = v["text"].as_str().unwrap_or("").to_owned();
                eprintln!("victi-shell: plugin {id}: {}", e.last_error);
            }
            "failed" => {
                e.last_error = v["why"].as_str().unwrap_or("").to_owned();
            }
            "ask" => {
                answer = Some((
                    v["q"].as_u64().unwrap_or(0),
                    v["what"].as_str().unwrap_or("").to_owned(),
                    v["name"].as_str().unwrap_or("").to_owned(),
                    v["args"].clone(),
                ));
            }
            _ => {}
        });
        if let Some((q, what, name, args)) = answer {
            let manifest = self.with(id, |e| e.plugin.manifest.clone());
            let asker = self.asker.lock().unwrap().clone();
            let r = match (manifest, asker) {
                (Some(m), Some(a)) => a(id, &m, &what, &name, &args),
                _ => Err("the shell cannot answer that now".into()),
            };
            let (ok, value) = match r {
                Ok(v) => (true, v),
                Err(e) => (false, Value::String(e)),
            };
            self.with(id, |e| {
                e.send(json!({ "t": "answer", "q": q, "ok": ok, "value": value }))
            });
        }
        if changed {
            self.publish();
        }
    }

    fn set_state(&self, id: &str, state: &'static str, why: &str, pid: u32) {
        self.with(id, |e| {
            e.state = state;
            e.why = why.to_owned();
            e.pid = pid;
            if state != "running" && state != "starting" {
                e.clear_shown();
            }
        });
        self.publish();
    }

    /// The registry, said to the scenes, to `plugin watch` and to the tray.
    pub fn publish(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.is_empty() && !inner.published {
            return;
        }
        inner.published = true;
        let mut bar = Vec::new();
        let mut popups = serde_json::Map::new();
        let mut widgets = serde_json::Map::new();
        let mut search = false;
        for id in &inner.enabled {
            let Some(e) = inner.entries.get(id) else { continue };
            let shell = e.plugin.manifest.shell.as_ref();
            let applet = shell.is_some_and(|s| s.provides(Provide::Applet));
            if !e.indicator.is_null() {
                let i = &e.indicator;
                bar.push(json!({
                    "key": id,
                    "name": e.plugin.manifest.plugin.name,
                    "glyph": kit::glyph(i["icon"].as_str().unwrap_or("")),
                    "text": i["text"], "tip": i["tooltip"], "state": i["state"],
                    "menu": i["menu"], "applet": applet,
                }));
            }
            if applet {
                popups.insert(id.clone(), drawn(&e.popup));
            }
            if shell.is_some_and(|s| s.provides(Provide::Widget)) {
                let mut w = drawn(&e.widget);
                w["name"] = json!(e.plugin.manifest.plugin.name);
                w["state"] = json!(e.state);
                widgets.insert(id.clone(), w);
            }
            search |= e.search;
        }
        self.bar.set(vec![
            format!("text plugins.bar {}", Value::Array(bar)),
            format!("text plugins.popups {}", Value::Object(popups)),
        ]);
        self.widgets
            .set(vec![format!("text plugins.widgets {}", Value::Object(widgets))]);
        self.launcher.set(vec![
            format!("fact plugins.search {search}"),
            format!("text plugins.hits {}", inner.hits),
        ]);
        let list = self.list_of(&inner);
        drop(inner);
        let mut w = self.watchers.lock().unwrap();
        let line = json!({ "plugins": list }).to_string();
        w.retain_mut(|s| writeln!(s, "{line}").is_ok());
        drop(w);
        if let Some(x) = self.export.lock().unwrap().as_mut() {
            x.update(&list);
        }
    }

    fn list_of(&self, inner: &Inner) -> Value {
        let (all, _) = plugin::list();
        let mut out = Vec::new();
        for p in all {
            let id = p.id().to_owned();
            let e = inner.entries.get(&id);
            let m = &p.manifest;
            let enabled = inner.enabled.contains(&id);
            out.push(json!({
                "id": id,
                "name": m.plugin.name,
                "version": m.plugin.version,
                "kind": m.plugin.kind.name(),
                "icon": m.plugin.icon,
                "glyph": kit::glyph(&m.plugin.icon),
                "description": m.plugin.description,
                "author": m.plugin.author,
                "origin": p.origin.name(),
                "enabled": enabled,
                "state": e.map_or("disabled", |e| e.state),
                "why": e.map(|e| e.why.clone()).unwrap_or_default(),
                "provides": m.shell.as_ref().map(|s| s.provides.iter().map(|p| p.name()).collect::<Vec<_>>()).unwrap_or_default(),
                "permissions": m.permissions.describe().into_iter().map(|(w, y)| json!({ "what": w, "why": y })).collect::<Vec<_>>(),
                "indicator": e.map(|e| e.indicator.clone()).unwrap_or(Value::Null),
            }));
        }
        Value::Array(out)
    }

    /// `msg plugin watch`: the connection is told the list at every change.
    pub fn listen(&self, mut s: std::os::unix::net::UnixStream) {
        let list = self.list_of(&self.inner.lock().unwrap());
        if writeln!(s, "ok watching").is_ok() && writeln!(s, "{}", json!({ "plugins": list })).is_ok() {
            self.watchers.lock().unwrap().push(s);
        }
    }

    /// The providers' results for `q`: those whose prefix it starts with
    /// first, then in the order they were enabled; at most 8 each, within
    /// [`SEARCH_WAIT`].
    pub fn search(&self, q: &str) -> Vec<Value> {
        let mut asked = Vec::new();
        {
            let inner = self.inner.lock().unwrap();
            let mut ids: Vec<&String> = inner
                .enabled
                .iter()
                .filter(|i| inner.entries.get(*i).is_some_and(|e| e.search && e.tx.is_some()))
                .collect();
            ids.sort_by_key(|i| {
                let p = inner.entries[*i]
                    .plugin
                    .manifest
                    .shell
                    .as_ref()
                    .map(|s| s.search.prefix.clone())
                    .unwrap_or_default();
                !(!p.is_empty() && q.starts_with(&p))
            });
            for id in ids {
                let (tx, rx) = mpsc::channel();
                if let Some(t) = &inner.entries[id].tx
                    && t.send(Cmd::Search(q.to_owned(), tx)).is_ok()
                {
                    asked.push((id.clone(), rx));
                }
            }
        }
        let until = Instant::now() + SEARCH_WAIT;
        let mut out = Vec::new();
        for (id, rx) in asked {
            let left = until.saturating_duration_since(Instant::now());
            if let Ok(hits) = rx.recv_timeout(left) {
                for mut h in hits.into_iter().take(8) {
                    h["key"] = json!(id);
                    h["glyph"] = json!(kit::glyph(h["icon"].as_str().unwrap_or("")));
                    out.push(h);
                }
            }
        }
        out
    }

    /// The launcher's words (`text plugins.q` "SEQ WORDS…"): answered on a
    /// thread, into `text plugins.hits`.
    pub fn query(&self, line: &str) {
        let (seq, q) = line.split_once(' ').unwrap_or((line, ""));
        let seq: u64 = seq.parse().unwrap_or(0);
        let q = q.trim().to_owned();
        let me = self.me.clone();
        let any = self.inner.lock().unwrap().entries.values().any(|e| e.search);
        if !any {
            return;
        }
        std::thread::spawn(move || {
            let Some(p) = me.upgrade() else { return };
            let hits = if q.is_empty() { Vec::new() } else { p.search(&q) };
            {
                let mut inner = p.inner.lock().unwrap();
                if seq < inner.hits_seq {
                    return;
                }
                inner.hits_seq = seq;
                inner.hits = json!({ "seq": seq, "q": q, "hits": hits });
            }
            p.publish();
        });
    }

    /// An event for a plugin (from a scene or `msg plugin`).
    pub fn event(&self, id: &str, name: &str, args: Vec<Value>) -> Result<(), String> {
        let r = self.with(id, |e| {
            if e.tx.is_none() || e.state != "running" {
                return Err(format!("{id} is not running ({})", e.state));
            }
            e.send(json!({ "t": "event", "name": name, "args": args }));
            Ok(())
        });
        r.unwrap_or_else(|| Err(format!("{id} is not enabled")))
    }

    /// What a scene pressed in a popup or a widget, as lib/kit.scn says it:
    /// `n` is a row's place × 8 and what of it (0 the row, 1 to 4 a row of
    /// buttons' first to fourth, 5 and 6 a slider's step down and up). The
    /// element's id and value are worked out here, from what the plugin
    /// last drew, so a scene never handles them.
    pub fn act(&self, id: &str, place: &str, n: u64) -> Result<(), String> {
        let blocks = self
            .with(id, |e| {
                if place == "widget" {
                    e.widget.clone()
                } else {
                    e.popup.clone()
                }
            })
            .ok_or_else(|| format!("{id} is not enabled"))?;
        let rows = kit::flatten(blocks.as_array().map_or(&[][..], Vec::as_slice));
        let (i, what) = ((n / 8) as usize, n % 8);
        let r = rows.get(i).ok_or_else(|| format!("{id}: no row {i}"))?;
        let s = |k: &str| r[k].as_str().unwrap_or("").to_owned();
        let num = |k: &str| r[k].as_f64().unwrap_or(0.0);
        let (element, value) = match (s("kind").as_str(), what) {
            ("button", 0) => (s("id"), Value::Null),
            ("toggle", 0) => (s("id"), json!(!r["on"].as_bool().unwrap_or(false))),
            ("item", 0) => (s("id"), r["item"].clone()),
            ("buttons", 1..=4) => (s(&format!("bi{}", what - 1)), Value::Null),
            ("slider", 5 | 6) => {
                let step = if num("step") > 0.0 {
                    num("step")
                } else {
                    (num("max") - num("min")) / 10.0
                };
                let v = num("num") + if what == 5 { -step } else { step };
                (s("id"), json!(v.clamp(num("min"), num("max"))))
            }
            _ => return Err(format!("{id}: nothing to press in row {i}")),
        };
        if element.is_empty() {
            return Err(format!("{id}: row {i} has no id"));
        }
        self.event(id, "action", vec![json!(element), value])
    }

    /// Which plugins' widgets are seen on some desktop now: each that comes
    /// or goes hears `open` or `close` with "widget". A plugin started
    /// later hears it as it starts (`prepare`).
    pub fn widgets_shown(&self, now: std::collections::BTreeSet<String>) {
        let before = std::mem::replace(&mut *self.widgets_seen.lock().unwrap(), now.clone());
        for id in now.difference(&before) {
            let _ = self.event(id, "open", vec![json!("widget")]);
        }
        for id in before.difference(&now) {
            let _ = self.event(id, "close", vec![json!("widget")]);
        }
    }

    /// The enabled plugins that draw a desktop widget: id and name, for the
    /// widgets' gallery.
    pub fn widget_kinds(&self) -> Vec<(String, String)> {
        let inner = self.inner.lock().unwrap();
        inner
            .enabled
            .iter()
            .filter_map(|id| inner.entries.get(id))
            .filter(|e| {
                e.plugin
                    .manifest
                    .shell
                    .as_ref()
                    .is_some_and(|s| s.provides(Provide::Widget))
            })
            .map(|e| (e.plugin.id().to_owned(), e.plugin.manifest.plugin.name.clone()))
            .collect()
    }

    /// A change of the system some plugins watch.
    pub fn system_changed(&self, what: &str, value: &Value) {
        let inner = self.inner.lock().unwrap();
        for e in inner.entries.values() {
            if e.watching.iter().any(|w| w == what) {
                e.send(json!({ "t": "event", "name": "system", "args": [what, value] }));
            }
        }
    }

    /// Whether any plugin watches `what` (the shell works it out only then).
    pub fn watched(&self, what: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.entries.values().any(|e| e.watching.iter().any(|w| w == what))
    }

    /// A request of a bar's (`shell.req` "SEQ plugin VERB KEY …").
    pub fn scene_request(&self, words: &[&str]) {
        let r = match words {
            ["press", key] => self.event(key, "press", vec![json!("left")]),
            ["press", key, b] => self.event(key, "press", vec![json!(b)]),
            ["scroll", key, d] => self.event(key, "scroll", vec![json!(d.parse::<f64>().unwrap_or(0.0).signum())]),
            ["choose", key, item] => self.event(key, "menu", vec![json!(item)]),
            ["open", key] => self.event(key, "open", vec![json!("popup")]),
            ["open", key, w] => self.event(key, "open", vec![json!(w)]),
            ["close", key] => self.event(key, "close", vec![json!("popup")]),
            ["close", key, w] => self.event(key, "close", vec![json!(w)]),
            ["action", key, element] => self.event(key, "action", vec![json!(element), Value::Null]),
            ["action", key, element, value @ ..] => {
                self.event(key, "action", vec![json!(element), action_value(&value.join(" "))])
            }
            ["result", key, id] => self.event(key, "result", vec![json!(id)]),
            ["act", key, place, n] => self.act(key, place, n.parse().unwrap_or(u64::MAX)),
            _ => Err(format!("cannot read plugin {}", words.join(" "))),
        };
        if let Err(e) = r {
            crate::debug!("plugin request: {e}");
        }
    }

    /// `victi-shell msg plugin …` (all but `watch`).
    pub fn order(&self, words: &[&str], config_dir: Option<&Path>) -> Result<String, String> {
        match words {
            ["list"] | [] => Ok(self.list_of(&self.inner.lock().unwrap()).to_string()),
            ["status", id] => {
                let inner = self.inner.lock().unwrap();
                let e = inner.entries.get(*id).ok_or_else(|| format!("{id} is not enabled"))?;
                Ok(json!({
                    "id": id, "state": e.state, "why": e.why, "pid": e.pid, "restarts": e.restarts,
                    "last_error": e.last_error, "stats": e.stats, "options": e.options,
                })
                .to_string())
            }
            ["enable", id] => {
                let p = plugin::find(id)?;
                match plugin::readiness(&p, &plugin::approvals()) {
                    Readiness::Runs { .. } => {}
                    Readiness::NeedsApproval { .. } => {
                        return Err(format!("{id} needs approval: Settings, or victi-plugin enable {id}"));
                    }
                    other => return Err(format!("{id} cannot run: {}", other.why())),
                }
                let dir = config_dir.ok_or("no settings folder")?;
                plugin::set_enabled(dir, id, true)?;
                Ok(String::new())
            }
            ["disable", id] => {
                let dir = config_dir.ok_or("no settings folder")?;
                plugin::set_enabled(dir, id, false)?;
                Ok(String::new())
            }
            ["restart", id] => {
                let mut inner = self.inner.lock().unwrap();
                if let Some(e) = inner.entries.remove(*id)
                    && let Some(tx) = e.tx
                {
                    let _ = tx.send(Cmd::Stop);
                }
                if !inner.enabled.iter().any(|x| x == id) {
                    return Err(format!("{id} is not enabled"));
                }
                let opts = self.option_values(&inner, id);
                let e = self.prepare(id, &plugin::approvals(), opts);
                inner.entries.insert((*id).to_owned(), e);
                drop(inner);
                self.publish();
                Ok(String::new())
            }
            ["search", q @ ..] => Ok(Value::Array(self.search(&q.join(" "))).to_string()),
            ["show", id] => {
                let inner = self.inner.lock().unwrap();
                let e = inner.entries.get(*id).ok_or_else(|| format!("{id} is not enabled"))?;
                Ok(json!({ "indicator": e.indicator, "popup": e.popup, "widget": e.widget, "search": e.search }).to_string())
            }
            ["press" | "scroll" | "choose" | "menu" | "open" | "close" | "action" | "result" | "act", ..] => {
                let mut w: Vec<&str> = words.to_vec();
                if w[0] == "menu" {
                    w[0] = "choose";
                }
                let id = w.get(1).ok_or("which plugin")?;
                if !self.inner.lock().unwrap().entries.contains_key(*id) {
                    return Err(format!("{id} is not enabled"));
                }
                self.scene_request(&w);
                Ok(String::new())
            }
            _ => Err("plugin: list, status ID, enable ID, disable ID, restart ID, search WORDS, show ID, press|scroll|menu|open|close|action|result ID …, watch".into()),
        }
    }
}

/// A value a scene sends with an action: a switch's, a slider's, a field's.
fn action_value(s: &str) -> Value {
    match s {
        "true" => json!(true),
        "false" => json!(false),
        _ => s
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map_or_else(|| json!(s), |f| json!(f)),
    }
}

/// A tree of blocks as a scene draws it (lib/kit.scn): its rows, placed,
/// and their height (`h`, in units of `ui`), and its canvas as segments
/// and marks.
pub fn drawn(blocks: &Value) -> Value {
    let b = blocks.as_array().cloned().unwrap_or_default();
    let (series, shapes) = kit::canvas_lines(&b);
    let (rows, h) = kit::scene_rows(&kit::flatten(&b));
    let (segs, marks) = kit::scene_canvas(&series, &shapes);
    json!({ "rows": rows, "h": h, "segs": segs, "marks": marks })
}

/// A manifest for a plugin that cannot be read: its id only.
fn placeholder(id: &str) -> Manifest {
    let text = |id: &str| {
        format!(
            "[plugin]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"0.0.0\"\nkind = \"layout\"\n\
             [requires]\napi = 1\n[metator]\nscripts = [\"none.luau\"]\n"
        )
    };
    Manifest::parse(&text(id)).unwrap_or_else(|_| Manifest::parse(&text("unknown")).expect("a manifest"))
}

// ── the thread that holds a host ───────────────────────────────

/// Starts a host: its limits set between fork and exec.
fn spawn(exe: &Path, id: &str, dir: &Path, data: &Path) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(exe);
    cmd.arg("plugin-host").arg(id).arg(dir);
    cmd.env_clear();
    for (k, v) in std::env::vars_os() {
        let ks = k.to_string_lossy();
        if ENV_KEPT.contains(&ks.as_ref()) || ks.starts_with("XDG_") {
            cmd.env(&k, &v);
        }
    }
    // Few malloc arenas: the address-space limit counts their reservations.
    cmd.env("MALLOC_ARENA_MAX", "2");
    cmd.current_dir(data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0);
            let lim = |r, v: u64| {
                let l = libc::rlimit {
                    rlim_cur: v,
                    rlim_max: v,
                };
                libc::setrlimit(r, &l);
            };
            lim(libc::RLIMIT_AS, 1 << 30);
            lim(libc::RLIMIT_CORE, 0);
            lim(libc::RLIMIT_NOFILE, 64);
            libc::setpriority(libc::PRIO_PROCESS, 0, 10);
            Ok(())
        });
    }
    cmd.spawn()
}

/// Writes a message to a host, numbered; its number, `None` when the
/// pipe is closed.
fn write(
    stdin: &mut std::process::ChildStdin,
    n: &mut u64,
    owed: &mut VecDeque<(u64, Instant)>,
    mut v: Value,
) -> Option<u64> {
    *n += 1;
    v["n"] = json!(*n);
    owed.push_back((*n, Instant::now()));
    writeln!(stdin, "{v}").and_then(|()| stdin.flush()).ok().map(|()| *n)
}

fn manage(me: Weak<Plugins>, id: String, dir: PathBuf, tx: mpsc::Sender<Cmd>, rx: mpsc::Receiver<Cmd>) {
    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let mut generation = 0u64;
    let Some(data) = data_dir(&id) else {
        if let Some(p) = me.upgrade() {
            p.set_state(&id, "failed", "no data folder ($HOME)", 0);
        }
        return;
    };
    loop {
        let Some(p) = me.upgrade() else { return };
        if let Err(e) = std::fs::create_dir_all(&data) {
            p.set_state(&id, "failed", &format!("{}: {e}", data.display()), 0);
            return;
        }
        let options = p.with(&id, |e| e.options.clone()).unwrap_or_else(|| json!({}));
        generation += 1;
        let exe = p.exe.lock().unwrap().clone();
        let mut child = match spawn(&exe, &id, &dir, &data) {
            Ok(c) => c,
            Err(e) => {
                p.set_state(&id, "failed", &format!("cannot start its host: {e}"), 0);
                return;
            }
        };
        let pid = child.id();
        p.set_state(&id, "starting", "", pid);
        drop(p);
        let mut stdin = child.stdin.take().expect("a pipe");
        let stdout = child.stdout.take().expect("a pipe");
        {
            let tx = tx.clone();
            let g = generation;
            let _ = std::thread::Builder::new()
                .name(format!("plugin {id} out"))
                .spawn(move || {
                    let mut r = BufReader::new(stdout);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        // A line at most 256 KiB: a host that writes more is cut.
                        match (&mut r).take(256 * 1024).read_line(&mut line) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                if tx.send(Cmd::Line(g, line.trim_end().to_owned())).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                    let _ = tx.send(Cmd::Eof(g));
                });
        }
        let mut n = 0u64;
        let mut owed: VecDeque<(u64, Instant)> = VecDeque::new();
        let mut searches: HashMap<u64, mpsc::Sender<Vec<Value>>> = HashMap::new();
        let mut failed_why: Option<String> = None;
        write(
            &mut stdin,
            &mut n,
            &mut owed,
            json!({ "t": "start", "options": options, "data": data }),
        );
        // What ended this host: stopped (true) or a crash (false, why).
        let stopped: Result<(), String> = loop {
            let deadline = owed.front().map(|(_, at)| *at + ANSWER);
            let msg = match deadline {
                None => rx.recv().ok(),
                Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                    Ok(m) => Some(m),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        break Err(format!("did not answer within {} s: stopped", ANSWER.as_secs()));
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                },
            };
            match msg {
                None | Some(Cmd::Stop) => break Ok(()),
                Some(Cmd::Send(v)) => {
                    if write(&mut stdin, &mut n, &mut owed, v).is_none() {
                        break Err("its input closed".into());
                    }
                }
                Some(Cmd::Search(q, reply)) => {
                    if let Some(k) = write(&mut stdin, &mut n, &mut owed, json!({ "t": "search", "q": q })) {
                        searches.insert(k, reply);
                    } else {
                        break Err("its input closed".into());
                    }
                }
                Some(Cmd::Line(g, l)) if g == generation => {
                    let Ok(v) = serde_json::from_str::<Value>(&l) else {
                        continue;
                    };
                    match v["t"].as_str() {
                        Some("done") => {
                            let k = v["n"].as_u64().unwrap_or(0);
                            owed.retain(|(x, _)| *x != k);
                            searches.remove(&k);
                        }
                        Some("hits") => {
                            if let Some(r) = searches.remove(&v["n"].as_u64().unwrap_or(0)) {
                                let _ = r.send(v["v"].as_array().cloned().unwrap_or_default());
                            }
                        }
                        Some("failed") => failed_why = v["why"].as_str().map(str::to_owned),
                        _ => {}
                    }
                    if let Some(p) = me.upgrade() {
                        p.heard(&id, &v);
                    }
                }
                Some(Cmd::Line(..)) => {}
                Some(Cmd::Eof(g)) if g == generation => {
                    break Err("its process ended".into());
                }
                Some(Cmd::Eof(_)) => {}
            }
        };
        // The host goes (whatever it was doing).
        let _ = child.kill();
        let status = child.wait();
        let Some(p) = me.upgrade() else { return };
        if stopped.is_ok() {
            p.set_state(&id, "disabled", "", 0);
            return;
        }
        let code = status.ok().and_then(|s| s.code());
        if code == Some(3) || failed_why.is_some() && code != Some(0) {
            let why = failed_why.unwrap_or_else(|| "it failed".into());
            eprintln!("victi-shell: plugin {id}: failed: {why}");
            p.set_state(&id, "failed", &why, 0);
            // Stays failed until enabled again or restarted: wait for that.
            loop {
                match rx.recv() {
                    Ok(Cmd::Stop) | Err(_) => return,
                    Ok(Cmd::Search(_, r)) => {
                        let _ = r.send(Vec::new());
                    }
                    Ok(_) => {}
                }
            }
        }
        let why = stopped.err().unwrap_or_default();
        let now = Instant::now();
        crashes.push_back(now);
        while crashes.front().is_some_and(|t| now.duration_since(*t) > CRASH_WINDOW) {
            crashes.pop_front();
        }
        p.with(&id, |e| {
            e.restarts += 1;
            e.last_error = why.clone();
        });
        if crashes.len() >= MAX_CRASHES {
            let why = format!("stopped {MAX_CRASHES} times in 10 minutes; the last time: {why}");
            eprintln!("victi-shell: plugin {id}: failed: {why}");
            p.set_state(&id, "failed", &why, 0);
            loop {
                match rx.recv() {
                    Ok(Cmd::Stop) | Err(_) => return,
                    Ok(Cmd::Search(_, r)) => {
                        let _ = r.send(Vec::new());
                    }
                    Ok(_) => {}
                }
            }
        }
        let wait = Duration::from_secs(BACKOFF[(crashes.len() - 1).min(BACKOFF.len() - 1)]);
        eprintln!("victi-shell: plugin {id}: {why}; started again in {} s", wait.as_secs());
        p.set_state(&id, "restarting", &why, 0);
        drop(p);
        let until = Instant::now() + wait;
        loop {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Cmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(Cmd::Search(_, r)) => {
                    let _ = r.send(Vec::new());
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests;
