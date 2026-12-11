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

mod dev;
mod filewatch;
pub mod host;
pub mod keys;
pub mod kit;
pub mod mode;
pub mod picture;
pub mod place;
pub mod popup;
pub mod remaps;
pub mod sampling;
pub mod sni;
pub mod system;
pub mod thumbs;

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
/// How long a slow provider's answer is still added to the words it answers.
pub const SEARCH_LATE: Duration = Duration::from_secs(3);
/// How long the words stay unchanged before the providers are asked.
pub const SEARCH_PAUSE: Duration = Duration::from_millis(120);

/// What the shell answers a host's question with (the system's state, the
/// clipboard history, a notification): `what`, `name`, `args`, checked
/// against the manifest again before it is asked.
pub type Asker = Arc<dyn Fn(&str, &Manifest, &str, &str, &Value) -> Result<Value, String> + Send + Sync>;

/// Hex's bytes (`None` if it is not hex).
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Where a provider's answer to one query goes: the query's channel, with
/// the provider's place among those asked.
struct Asked(usize, mpsc::Sender<(usize, Vec<Value>)>);

impl Asked {
    fn answer(self, hits: Vec<Value>) {
        let _ = self.1.send((self.0, hits));
    }
}

/// What a plugin's manager thread is told.
enum Cmd {
    /// A message for the host (its `n` added here).
    Send(Value),
    /// A query for its search provider; the hits go to the channel.
    Search(String, Asked),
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
    /// Run from a folder by `victi-plugin run DIR` for as long as that
    /// runs ([`dev`]): not approved, started again when its files change.
    dev: bool,
    /// Its files are the ones approved (its manifest is the approved
    /// one): its key remaps may apply ([`remaps`]), even while its host
    /// does not run.
    approved: bool,
    /// That command's connection, told what happens to it.
    dev_say: Option<std::os::unix::net::UnixStream>,
    /// Its canvas's pictures kept in the runtime folder, oldest first.
    pictures: Pictures,
    /// Which start of it runs: the thread of an older one says nothing more.
    run: u64,
    /// Its arrangement of the shell (`victi.arrange`, the grant "arrange
    /// the shell"): kept while it runs, gone when it stops.
    arrange: Vec<victi_config::arrange::Op>,
}

/// A plugin's pictures kept in the runtime folder (its id, their names,
/// oldest first): removed with it.
#[derive(Default)]
struct Pictures(String, Vec<String>);

impl Drop for Pictures {
    fn drop(&mut self) {
        for name in &self.1 {
            if let Some(p) = picture::path(&self.0, name) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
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
            dev: false,
            approved: false,
            dev_say: None,
            run: 0,
            pictures: Pictures::default(),
            arrange: Vec::new(),
        }
    }

    fn clear_shown(&mut self) {
        self.arrange.clear();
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
    /// The person's keys for the plugins' shortcuts (`[plugins.keys]`).
    keys: victi_config::plugin::keys::Overrides,
    /// The plugins whose remaps and keyboard mode are off
    /// (`[plugins] keys_off`).
    keys_off: Vec<String>,
    entries: BTreeMap<String, Entry>,
    /// Something was published: from then on the feeds always say all.
    published: bool,
    hits_seq: u64,
    hits: Value,
    /// The newest words the launcher asked about.
    q_latest: u64,
}

pub struct Plugins {
    me: Weak<Plugins>,
    inner: Mutex<Inner>,
    /// The bars': `text plugins.bar`, `text plugins.popups`.
    pub bar: Arc<Feed>,
    /// The bars' too: `text plugins.open`, whose popup is open (its
    /// indicator is drawn lit).
    pub bar_open: Arc<Feed>,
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
    /// The battery, the volume, the network and what plays, read once for
    /// every plugin that watches them ([`system`]).
    pub(crate) sources: Mutex<system::Sources>,
    /// The popup's scene under a shell look (plugpop/plugpop.scn): what is
    /// open, where, and the popups' rows ([`popup`]).
    pub popup_feed: Arc<Feed>,
    placer: Mutex<Option<popup::Placer>>,
    popup_open: Mutex<Option<popup::Open>>,
    /// Where each output's bar shows the screen-sampling item (x, y, w, h
    /// on the output, then the output's origin), told by the bar.
    sampling_at: Mutex<std::collections::BTreeMap<String, [f64; 6]>>,
    /// The running plugins' folders, watched ([`filewatch`]).
    files: Mutex<filewatch::Watch>,
    /// Told after each publish: the plugins' arrangements and indicators
    /// may have changed (the shell works the places out again).
    arranged: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// The last `plugin-keys` request sent to metator ([`keys`]).
    keys_sent: Mutex<Option<String>>,
    /// The last `plugin-remaps` request sent to metator ([`remaps`]).
    remaps_sent: Mutex<Option<String>>,
    /// The plugins whose keys the panic combination turned off for the
    /// session ([`remaps`]).
    keys_dropped: Mutex<std::collections::BTreeSet<String>>,
    /// A plugin's keyboard mode ([`mode`]), and its panel's lines for the
    /// popup's scene.
    mode: Mutex<mode::ModeState>,
    pub mode_feed: Arc<Feed>,
    /// Window thumbnails in the popup open ([`thumbs`]), and their lines
    /// for the popup's scene (`text plugins.thumbs`).
    thumbs: Mutex<thumbs::Thumbs>,
    pub thumbs_feed: Arc<Feed>,
    /// The bars': `fact sampling.on`, `text sampling.who` ([`sampling`]).
    pub sampling_feed: Arc<Feed>,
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
            bar_open: Arc::new(Feed::default()),
            widgets: Arc::new(Feed::default()),
            launcher: Arc::new(Feed::default()),
            asker: Mutex::new(None),
            watchers: Mutex::new(Vec::new()),
            exe: Mutex::new(exe),
            widgets_seen: Mutex::new(std::collections::BTreeSet::new()),
            export: Mutex::new(None),
            sources: Mutex::new(system::Sources::default()),
            popup_feed: Arc::new(Feed::default()),
            placer: Mutex::new(None),
            popup_open: Mutex::new(None),
            sampling_at: Mutex::new(std::collections::BTreeMap::new()),
            files: Mutex::new(filewatch::Watch::default()),
            arranged: Mutex::new(None),
            keys_sent: Mutex::new(None),
            remaps_sent: Mutex::new(None),
            keys_dropped: Mutex::new(std::collections::BTreeSet::new()),
            mode: Mutex::new(mode::ModeState::default()),
            mode_feed: Arc::new(Feed::new(vec!["text km.screen ".to_owned()])),
            thumbs: Mutex::new(thumbs::Thumbs::default()),
            thumbs_feed: Arc::new(Feed::new(vec!["text plugins.thumbs {}".to_owned()])),
            sampling_feed: Arc::new(Feed::new(vec![
                "fact sampling.on false".to_owned(),
                "text sampling.who ".to_owned(),
                format!("text sampling.glyph {}", kit::glyph("eye")),
            ])),
        })
    }

    /// What to tell when the plugins' arrangements or indicators may have
    /// changed.
    pub fn on_arranged(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *self.arranged.lock().unwrap() = Some(f);
    }

    /// A plugin's whole arrangement, as it now asks (checked: its grant,
    /// nothing VictiDE protects).
    pub fn set_arrange(&self, id: &str, ops: Vec<victi_config::arrange::Op>) -> Result<(), String> {
        victi_config::arrange::check_ops(&ops)?;
        let changed = self
            .with(id, |e| {
                if !e.plugin.manifest.permissions.arrange {
                    return Err(format!("{id} has no permission to arrange the shell"));
                }
                if !matches!(e.state, "running" | "starting") {
                    return Err(format!("{id} is not running"));
                }
                let changed = e.arrange != ops;
                e.arrange = ops;
                Ok(changed)
            })
            .ok_or_else(|| format!("{id} is not enabled"))??;
        if changed {
            eprintln!("victi-shell: plugin {id}: arranges the shell");
            self.publish();
        }
        Ok(())
    }

    /// The running plugins' arrangements, in the order they were enabled,
    /// and the plugins that show an indicator now (id, name).
    pub fn arrangement(&self) -> (Vec<victi_config::arrange::Layer>, Vec<(String, String)>) {
        let inner = self.inner.lock().unwrap();
        let mut layers = Vec::new();
        let mut live = Vec::new();
        for id in &inner.enabled {
            let Some(e) = inner.entries.get(id) else { continue };
            if !e.arrange.is_empty()
                && e.plugin.manifest.permissions.arrange
                && matches!(e.state, "running" | "starting")
            {
                layers.push(victi_config::arrange::Layer {
                    plugin: id.clone(),
                    name: e.plugin.manifest.plugin.name.clone(),
                    ops: e.arrange.clone(),
                });
            }
            if !e.indicator.is_null() {
                live.push((id.clone(), e.plugin.manifest.plugin.name.clone()));
            }
        }
        (layers, live)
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
        } else {
            self.popup_close();
        }
    }

    /// The session's tray (its status-notifier watcher) has started, or
    /// started again: every item registers again.
    pub(crate) fn tray_watcher_came(&self) {
        if let Some(x) = self.export.lock().unwrap().as_mut() {
            x.register_again();
        }
    }

    /// `[plugins]` of victi.toml, now: starts what was enabled, stops what
    /// was disabled, gives the running ones their options when they changed.
    pub fn configure(&self, cfg: &PluginsConfig) {
        let mut inner = self.inner.lock().unwrap();
        if inner.keys != cfg.keys || inner.keys_off != cfg.keys_off {
            inner.keys = cfg.keys.clone();
            inner.keys_off = cfg.keys_off.clone();
            if inner.enabled == cfg.enabled && inner.options == cfg.options {
                drop(inner);
                self.send_shortcuts();
                return;
            }
        }
        if inner.enabled == cfg.enabled && inner.options == cfg.options && !inner.enabled.is_empty() {
            return;
        }
        if cfg.enabled.is_empty() && inner.entries.is_empty() {
            inner.enabled.clear();
            inner.options = cfg.options.clone();
            return;
        }
        // Those run from a folder in development stay while that runs.
        let dev: Vec<String> = inner
            .entries
            .iter()
            .filter(|(k, e)| e.dev && !cfg.enabled.contains(k))
            .map(|(k, _)| k.clone())
            .collect();
        inner.enabled = cfg.enabled.iter().cloned().chain(dev).collect();
        inner.options = cfg.options.clone();
        // Stopped: those no longer enabled.
        let enabled = inner.enabled.clone();
        let gone: Vec<String> = inner.entries.keys().filter(|k| !enabled.contains(k)).cloned().collect();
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
            if inner.entries.get(&id).is_some_and(|e| e.dev) {
                continue;
            }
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
        self.sources_check();
        self.files_check();
        self.publish();
        self.send_shortcuts();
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
            Readiness::Runs { .. } => e.approved = true,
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
        self.start(id, e)
    }

    /// An entry whose files may run: its host started.
    fn start(&self, id: &str, mut e: Entry) -> Entry {
        if e.plugin.manifest.shell.is_none() {
            // A metator part only: metator runs it.
            e.state = "running";
            e.why = "runs in metator".into();
            return e;
        }
        static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (tx, rx) = mpsc::channel();
        e.tx = Some(tx.clone());
        e.state = "starting";
        let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        e.run = run;
        let me = self.me.clone();
        let id2 = id.to_owned();
        let dir = e.plugin.dir.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("plugin {id}"))
            .spawn(move || manage(me, id2, dir, run, tx, rx));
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
            e.state = "disabled";
            e.pid = 0;
        }
        drop(inner);
        self.sources_check();
        self.files_check();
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
        let mut wants: Option<String> = None;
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
            // A canvas's picture, decoded by the host: checked by its
            // header, kept in the runtime folder (the oldest past the cap
            // removed).
            "picture" => {
                let name = v["id"].as_str().unwrap_or("");
                let png = v["png"].as_str().and_then(unhex).unwrap_or_default();
                if !picture::is_name(&format!("pic:{name}")) || !picture::plausible(&png) {
                    eprintln!("victi-shell: plugin {id}: a picture that is not one: dropped");
                } else if let Some(path) = picture::path(id, name)
                    && !e.pictures.1.iter().any(|p| p == name)
                {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    if std::fs::write(&path, &png).is_ok() {
                        e.pictures.0 = id.to_owned();
                        e.pictures.1.push(name.to_owned());
                        while e.pictures.1.len() > picture::MAX_PICTURES {
                            let old = e.pictures.1.remove(0);
                            if let Some(p) = picture::path(id, &old) {
                                let _ = std::fs::remove_file(p);
                            }
                        }
                        changed = true;
                    }
                }
            }
            "watch" => {
                if let Some(w) = v["what"].as_str()
                    && !e.watching.iter().any(|x| x == w)
                {
                    e.watching.push(w.to_owned());
                    wants = Some(w.to_owned());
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
            "log" | "error" => {
                let text = v["text"].as_str().unwrap_or("");
                eprintln!("victi-shell: plugin {id}: {text}");
                let t = v["t"].as_str().unwrap_or("");
                if t == "error" {
                    e.last_error = text.to_owned();
                }
                // A development run prints them where it was started.
                if let Some(s) = e.dev_say.as_mut()
                    && writeln!(s, "{t} {}", text.replace('\n', " ")).is_err()
                {
                    e.dev_say = None;
                }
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
        if let Some(w) = wants {
            // Its source started, and what it last said told at once. What
            // the shell knows itself (the window manager's state, the
            // notifications) is told as it is now: the shell tells a change
            // only, and a plugin that watches after another one did would
            // otherwise hear nothing until the next one.
            let last = if system::KINDS.contains(&w.as_str()) {
                self.source_wanted(&w);
                self.sources.lock().unwrap().last(&w)
            } else {
                let manifest = self.with(id, |e| e.plugin.manifest.clone());
                let asker = self.asker.lock().unwrap().clone();
                match (manifest, asker) {
                    (Some(m), Some(a)) => a(id, &m, "get", &w, &Value::Null).ok(),
                    _ => None,
                }
            };
            if let Some(v) = last {
                self.with(id, |e| {
                    e.send(json!({ "t": "event", "name": "system", "args": [w, v] }))
                });
            }
        }
        if let Some((q, what, name, args)) = answer {
            let manifest = self.with(id, |e| e.plugin.manifest.clone());
            let asker = self.asker.lock().unwrap().clone();
            let r = match (manifest, asker) {
                // The keyboard mode is the plugins' own business ([`mode`]).
                (Some(m), _) if what == "mode" => self.mode_ask(id, &m, &name),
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

    /// A host's state, said by the thread that runs it (`run`, its number):
    /// only while the entry is still that thread's. One stopped and replaced
    /// (started again, its files changed, a development run read again) is
    /// told by whoever stopped it, and its old thread says nothing more.
    fn set_state(&self, id: &str, run: u64, state: &'static str, why: &str, pid: u32) {
        let mine = self.with(id, |e| {
            let mine = e.run == run && e.tx.is_some();
            if !mine {
                return false;
            }
            e.state = state;
            e.why = why.to_owned();
            e.pid = pid;
            if state != "running" && state != "starting" {
                e.clear_shown();
            }
            true
        });
        if mine != Some(true) {
            return;
        }
        self.sources_check();
        self.files_check();
        self.dev_said(id, state, why);
        self.publish();
    }

    /// The registry, said to the scenes, to `plugin watch` and to the tray.
    pub fn publish(&self) {
        // A mode whose plugin no longer runs ends.
        self.mode_check();
        // Tables follow what is enabled and approved (only a change is sent).
        self.send_remaps();
        // The shell's list of the plugins that may see the screen, and its
        // tray item under a shell look (worked out before the registry is
        // locked: they read it).
        let sampling = (!self.sampling_may().is_empty()).then(|| drawn(sampling::KEY, &self.sampling_blocks()));
        let sampling_item = self.sampling_entry();
        self.sampling_feed.set(self.sampling_lines());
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
                popups.insert(id.clone(), drawn(id, &e.popup));
            }
            if shell.is_some_and(|s| s.provides(Provide::Widget)) {
                let mut w = drawn(id, &e.widget);
                w["name"] = json!(e.plugin.manifest.plugin.name);
                w["state"] = json!(e.state);
                widgets.insert(id.clone(), w);
            }
            search |= e.search;
        }
        if let Some(s) = sampling {
            popups.insert(sampling::KEY.to_owned(), s);
        }
        self.bar.set(vec![
            format!("text plugins.bar {}", Value::Array(bar)),
            format!("text plugins.popups {}", Value::Object(popups.clone())),
        ]);
        self.widgets
            .set(vec![format!("text plugins.widgets {}", Value::Object(widgets))]);
        self.launcher.set(vec![
            format!("fact plugins.search {search}"),
            format!("text plugins.hits {}", inner.hits),
        ]);
        let list = self.list_of(&inner);
        drop(inner);
        if self.export.lock().unwrap().is_some() || self.popup_open.lock().unwrap().is_some() {
            self.popup_follow(&popups);
        }
        let mut w = self.watchers.lock().unwrap();
        let line = json!({ "plugins": list }).to_string();
        w.retain_mut(|s| writeln!(s, "{line}").is_ok());
        drop(w);
        if let Some(x) = self.export.lock().unwrap().as_mut() {
            let mut list = list;
            if let (Some(item), Some(l)) = (sampling_item, list.as_array_mut()) {
                l.push(item);
            }
            x.update(&list);
        }
        let arranged = self.arranged.lock().unwrap().clone();
        if let Some(f) = arranged {
            f();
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

    /// Asks every provider about `q`, those whose prefix it starts with
    /// first, then in the order they were enabled: their ids, and the
    /// channel their answers come to (with their place).
    fn search_ask(&self, q: &str) -> (Vec<String>, mpsc::Receiver<(usize, Vec<Value>)>) {
        let (tx, rx) = mpsc::channel();
        let mut asked = Vec::new();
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
            if let Some(t) = &inner.entries[id].tx
                && t.send(Cmd::Search(q.to_owned(), Asked(asked.len(), tx.clone())))
                    .is_ok()
            {
                asked.push(id.clone());
            }
        }
        (asked, rx)
    }

    /// The answers so far, in the providers' order: at most 8 each, each
    /// with its plugin, its glyph and the order that chooses it.
    fn search_hits(asked: &[String], got: &[Option<Vec<Value>>]) -> Vec<Value> {
        let mut out = Vec::new();
        for (id, hits) in asked.iter().zip(got) {
            for h in hits.iter().flatten().take(8) {
                let mut h = h.clone();
                h["key"] = json!(id);
                h["plugin"] = json!(id);
                h["glyph"] = json!(kit::glyph(h["icon"].as_str().unwrap_or("")));
                // What chooses it: the words of `victi-shell msg`.
                h["activate"] = json!(["plugin", "result", id, h["id"]]);
                out.push(h);
            }
        }
        out
    }

    /// The providers' results for `q`, those that answered within
    /// [`SEARCH_WAIT`].
    pub fn search(&self, q: &str) -> Vec<Value> {
        let (asked, rx) = self.search_ask(q);
        let mut got: Vec<Option<Vec<Value>>> = vec![None; asked.len()];
        let until = Instant::now() + SEARCH_WAIT;
        while got.iter().any(Option::is_none) {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok((k, hits)) => got[k] = Some(hits),
                Err(_) => break,
            }
        }
        Self::search_hits(&asked, &got)
    }

    /// The launcher's words (`text plugins.q` "SEQ WORDS…"): answered on a
    /// thread, into `text plugins.hits` as `{seq, q, hits}`, tagged with the
    /// words they answer and their `seq`. Words followed within
    /// [`SEARCH_PAUSE`] by others are not asked at all. What the providers
    /// answered within [`SEARCH_WAIT`] is said together; a provider that
    /// answers later (up to [`SEARCH_LATE`]) adds its results then, while
    /// the words are still the newest. An answer to older words is dropped
    /// here, and by the launcher (it compares `q` with its words).
    pub fn query(&self, line: &str) {
        let (seq, q) = line.split_once(' ').unwrap_or((line, ""));
        let seq: u64 = seq.parse().unwrap_or(0);
        let q = q.trim().to_owned();
        {
            let mut inner = self.inner.lock().unwrap();
            if !inner.entries.values().any(|e| e.search) {
                return;
            }
            inner.q_latest = inner.q_latest.max(seq);
        }
        let me = self.me.clone();
        std::thread::spawn(move || {
            let newest = |p: &Plugins| p.inner.lock().unwrap().q_latest == seq;
            let say = |p: &Plugins, hits: Vec<Value>| {
                {
                    let mut inner = p.inner.lock().unwrap();
                    if seq < inner.hits_seq || seq < inner.q_latest {
                        return false;
                    }
                    inner.hits_seq = seq;
                    inner.hits = json!({ "seq": seq, "q": q, "hits": hits });
                }
                p.publish();
                true
            };
            std::thread::sleep(SEARCH_PAUSE);
            let Some(p) = me.upgrade() else { return };
            if !newest(&p) {
                return;
            }
            if q.is_empty() {
                say(&p, Vec::new());
                return;
            }
            let (asked, rx) = p.search_ask(&q);
            drop(p);
            let mut got: Vec<Option<Vec<Value>>> = vec![None; asked.len()];
            let t0 = Instant::now();
            let mut said = false;
            loop {
                let deadline = if said { SEARCH_LATE } else { SEARCH_WAIT };
                let left = deadline.saturating_sub(t0.elapsed());
                let answer = if got.iter().any(Option::is_none) {
                    rx.recv_timeout(left).ok()
                } else {
                    None
                };
                let Some(p) = me.upgrade() else { return };
                if !newest(&p) {
                    return;
                }
                let late = said && answer.is_some();
                if let Some((k, hits)) = answer {
                    got[k] = Some(hits);
                }
                let all = got.iter().all(Option::is_some);
                if (!said && (all || t0.elapsed() >= SEARCH_WAIT)) || late {
                    if !say(&p, Self::search_hits(&asked, &got)) {
                        return;
                    }
                    said = true;
                }
                if all || t0.elapsed() >= SEARCH_LATE {
                    return;
                }
            }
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
        if id == sampling::KEY && place == "popup" {
            return self.sampling_act(n);
        }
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
            ("item" | "thumbnail", 0) => (s("id"), r["item"].clone()),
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

    /// The words written in a field of a popup (`n` its row × 8), sent
    /// with Enter: the plugin hears `action(id, words)`. At most 256 bytes
    /// of UTF-8, as the kit's field holds.
    pub fn field(&self, id: &str, place: &str, n: u64, hex: &str) -> Result<(), String> {
        let words = unhex(hex).ok_or_else(|| format!("{id}: a field's words are not hex"))?;
        let words = String::from_utf8(words).map_err(|_| format!("{id}: a field's words are not UTF-8"))?;
        if words.len() > 256 {
            return Err(format!("{id}: a field holds at most 256 bytes"));
        }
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
        let r = rows
            .get((n / 8) as usize)
            .filter(|r| n.is_multiple_of(8) && r["kind"] == "field");
        let element = r.and_then(|r| r["id"].as_str()).filter(|s| !s.is_empty());
        let element = element.ok_or_else(|| format!("{id}: row {} is not a field", n / 8))?;
        self.event(id, "action", vec![json!(element), json!(words)])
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

    /// Whether an enabled plugin provides an applet or has a keyboard
    /// mode: the plugins' popup scene (plugpop/), which draws both, runs
    /// only then, under any look.
    pub fn any_applet(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.enabled.iter().filter_map(|id| inner.entries.get(id)).any(|e| {
            let m = &e.plugin.manifest;
            m.shell.as_ref().is_some_and(|s| s.provides(Provide::Applet))
                || (m.permissions.keyboard_mode && m.keys.mode.is_some())
        })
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
            // Enter in a field: its words, as hex (every byte as written).
            ["field", key, place, n] => self.field(key, place, n.parse().unwrap_or(u64::MAX), ""),
            ["field", key, place, n, hex] => self.field(key, place, n.parse().unwrap_or(u64::MAX), hex),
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
            ["restart", id] if self.with(id, |e| e.dev).unwrap_or(false) => {
                let dir = self.with(id, |e| e.plugin.dir.clone()).unwrap_or_default();
                self.dev_restart(id, &dir)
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
                self.sources_check();
                self.files_check();
                self.publish();
                Ok(String::new())
            }
            // `{q, hits: [{plugin, id, title, subtitle, icon, glyph, activate}]}`
            // (docs/plugins.md, §9): the words it answers, and for each
            // hit the order that chooses it.
            ["search", q @ ..] => {
                let q = q.join(" ");
                let hits = self.search(&q);
                Ok(json!({ "q": q, "hits": hits }).to_string())
            }
            // The enabled plugins' shortcuts, as they stand (Settings'
            // list); `keys reload` sends them to metator again.
            ["keys"] => Ok(self.shortcuts_json().to_string()),
            // Plugins' keys turned off by the panic combination for the
            // session; `keys-on ID` turns one's back on (Settings).
            ["keys-dropped"] => Ok(self.keys_dropped_json().to_string()),
            ["keys-on", id] => Ok(json!({ "on": self.keys_on(id) }).to_string()),
            // What metator is told of the remaps (tests).
            ["remaps"] => Ok(json!(self.remaps_request()).to_string()),
            // What the open popup's thumbnails show, and how many pictures
            // were made (tests, `victi-plugin`).
            ["thumbs"] => Ok(self.thumbs_status().to_string()),
            // The bar's "stop" for a plugin's window thumbnails,
            // for the session; `sampling-on ID` lets it again (Settings).
            ["sampling-stop", id] => {
                if !self.inner.lock().unwrap().entries.contains_key(*id) {
                    return Err(format!("{id} is not enabled"));
                }
                self.sampling_stop(id);
                Ok(String::new())
            }
            ["sampling-on", id] => {
                self.sampling_resume(id);
                Ok(String::new())
            }
            ["sampling-stopped"] => Ok(json!(self.sampling_stopped()).to_string()),
            ["keys", "reload"] => {
                self.metator_back();
                Ok(self.shortcuts_json().to_string())
            }
            // metator's `plugin-key` (tests send it by hand).
            ["key", id, action] => {
                self.shortcut_pressed(id, action)?;
                Ok(String::new())
            }
            // The keyboard mode on now: its plugin's id, or null.
            ["mode"] => Ok(json!(self.mode_on()).to_string()),
            ["show", id] => {
                let inner = self.inner.lock().unwrap();
                let e = inner.entries.get(*id).ok_or_else(|| format!("{id} is not enabled"))?;
                Ok(json!({ "indicator": e.indicator, "popup": e.popup, "widget": e.widget, "search": e.search }).to_string())
            }
            // Under a shell look, a left press is its tray item's: the
            // popup at the point given (global logical pixels; without one,
            // where the shell puts it).
            ["press", id, "left", rest @ ..] if self.export.lock().unwrap().is_some() => {
                if !self.inner.lock().unwrap().entries.contains_key(*id) {
                    return Err(format!("{id} is not enabled"));
                }
                let n = |i: usize| rest.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(-1);
                self.activated(id, n(0), n(1));
                Ok(String::new())
            }
            ["press" | "scroll" | "choose" | "menu" | "open" | "close" | "action" | "result" | "act" | "field", ..] => {
                let mut w: Vec<&str> = words.to_vec();
                if w[0] == "menu" {
                    w[0] = "choose";
                }
                let id = w.get(1).ok_or("which plugin")?;
                // The shell's list of who sees the screen is no plugin's.
                if *id != sampling::KEY && !self.inner.lock().unwrap().entries.contains_key(*id) {
                    return Err(format!("{id} is not enabled"));
                }
                self.scene_request(&w);
                Ok(String::new())
            }
            _ => Err("plugin: list, status ID, enable ID, disable ID, restart ID, search WORDS, show ID, mode, keys [reload], key ID ACTION, press|scroll|menu|open|close|action|result ID …, watch".into()),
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
pub fn drawn(id: &str, blocks: &Value) -> Value {
    let b = blocks.as_array().cloned().unwrap_or_default();
    let (series, shapes) = kit::canvas_lines(&b);
    let (rows, h) = kit::scene_rows(&kit::flatten(&b));
    let (segs, mut marks) = kit::scene_canvas(&series, &shapes);
    // A picture by the path of its file (one not kept, not drawn).
    marks.retain_mut(|m| {
        if m["k"] != 4 {
            return true;
        }
        let name = m["t"].as_str().unwrap_or("");
        if !picture::is_name(&format!("pic:{name}")) {
            return false;
        }
        match picture::path(id, name).filter(|p| p.is_file()) {
            Some(p) => {
                m["t"] = json!(p.to_string_lossy());
                true
            }
            None => false,
        }
    });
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

fn manage(me: Weak<Plugins>, id: String, dir: PathBuf, run: u64, tx: mpsc::Sender<Cmd>, rx: mpsc::Receiver<Cmd>) {
    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let mut generation = 0u64;
    let Some(data) = data_dir(&id) else {
        if let Some(p) = me.upgrade() {
            p.set_state(&id, run, "failed", "no data folder ($HOME)", 0);
        }
        return;
    };
    loop {
        let Some(p) = me.upgrade() else { return };
        if let Err(e) = std::fs::create_dir_all(&data) {
            p.set_state(&id, run, "failed", &format!("{}: {e}", data.display()), 0);
            return;
        }
        let options = p.with(&id, |e| e.options.clone()).unwrap_or_else(|| json!({}));
        generation += 1;
        let exe = p.exe.lock().unwrap().clone();
        let mut child = match spawn(&exe, &id, &dir, &data) {
            Ok(c) => c,
            Err(e) => {
                p.set_state(&id, run, "failed", &format!("cannot start its host: {e}"), 0);
                return;
            }
        };
        let pid = child.id();
        p.set_state(&id, run, "starting", "", pid);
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
        let mut searches: HashMap<u64, Asked> = HashMap::new();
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
                    // A query asked before and still unanswered is dropped:
                    // its answer, if it comes, answers nobody.
                    for (_, a) in searches.drain() {
                        a.answer(Vec::new());
                    }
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
                            // A search's hits may come after its call is
                            // done (a provider that answers through `reply`).
                            let k = v["n"].as_u64().unwrap_or(0);
                            owed.retain(|(x, _)| *x != k);
                        }
                        Some("hits") => {
                            if let Some(r) = searches.remove(&v["n"].as_u64().unwrap_or(0)) {
                                r.answer(v["v"].as_array().cloned().unwrap_or_default());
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
            // Whoever stopped it has said what it is now (or forgot it).
            return;
        }
        let code = status.ok().and_then(|s| s.code());
        if code == Some(3) || failed_why.is_some() && code != Some(0) {
            let why = failed_why.unwrap_or_else(|| "it failed".into());
            eprintln!("victi-shell: plugin {id}: failed: {why}");
            p.set_state(&id, run, "failed", &why, 0);
            // Stays failed until enabled again or restarted: wait for that.
            loop {
                match rx.recv() {
                    Ok(Cmd::Stop) | Err(_) => return,
                    Ok(Cmd::Search(_, r)) => r.answer(Vec::new()),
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
            if e.run != run || e.tx.is_none() {
                return;
            }
            e.restarts += 1;
            e.last_error = why.clone();
        });
        if crashes.len() >= MAX_CRASHES {
            let why = format!("stopped {MAX_CRASHES} times in 10 minutes; the last time: {why}");
            eprintln!("victi-shell: plugin {id}: failed: {why}");
            p.set_state(&id, run, "failed", &why, 0);
            loop {
                match rx.recv() {
                    Ok(Cmd::Stop) | Err(_) => return,
                    Ok(Cmd::Search(_, r)) => r.answer(Vec::new()),
                    Ok(_) => {}
                }
            }
        }
        let wait = Duration::from_secs(BACKOFF[(crashes.len() - 1).min(BACKOFF.len() - 1)]);
        eprintln!("victi-shell: plugin {id}: {why}; started again in {} s", wait.as_secs());
        p.set_state(&id, run, "restarting", &why, 0);
        drop(p);
        let until = Instant::now() + wait;
        loop {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Cmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(Cmd::Search(_, r)) => r.answer(Vec::new()),
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests;
