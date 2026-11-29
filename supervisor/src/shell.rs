//! The running shell: the settings, what each kind of scene is fed, the
//! window manager's state, the groups that run, and the routes between them.
//!
//! Everything that changes (a settings file, metator's state, a scene's
//! request) updates a feed or an inbox here and wakes the main loop, which
//! makes the running groups match the plan (see plan.rs).

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use victi_config::{Appearance, ShellConfig};

use crate::exec;
use crate::facts;
use crate::feed::{Feed, Inbox};
use crate::group::{self, Follow, GroupSpec, Outcome, Pid, Stop, Timing};
use crate::metator::{self, State};
use crate::plan::{self, Kind, Planned};
use crate::say::{self, Say};
use crate::scenefile;

/// Where things are.
pub struct Paths {
    /// The shell's scenes (`bar/`, `lib/`, …).
    pub scenes: PathBuf,
    pub scaena: OsString,
    /// The supervisor's own directory: the prepared bar scene goes here.
    pub own: PathBuf,
}

struct Running {
    signature: (OsString, Vec<OsString>),
    stop: Arc<Stop>,
    handle: Option<JoinHandle<Outcome>>,
    inbox: Arc<Inbox>,
    pid: Arc<Pid>,
    kind: Kind,
    gave_up: bool,
}

/// What the window manager is known to say.
#[derive(Default)]
struct Wm {
    state: Option<State>,
    /// The outputs last named, kept while metator is away so the bars stay.
    outputs: Option<Vec<String>>,
    /// Each output's share for its bar.
    feeds: HashMap<String, Arc<Feed>>,
}

pub struct Shell {
    pub paths: Paths,
    pub stop: Arc<Stop>,
    say: Arc<dyn Say>,
    timing: Timing,
    settings: Mutex<(ShellConfig, Appearance)>,
    theme: Arc<Feed>,
    bar_settings: Arc<Feed>,
    notification_settings: Arc<Feed>,
    /// What the notifications scene says that the bars show (count, do not disturb).
    relay: Arc<Feed>,
    relay_values: Mutex<(String, String)>,
    /// For a bar with no window manager to talk about.
    no_wm: Arc<Feed>,
    /// The output with the focus (`text out.focused`), where the
    /// notifications and the launcher show themselves.
    focused_output: Arc<Feed>,
    wm: Mutex<Wm>,
    /// The prepared bar scene and the height it was prepared for.
    bar_scene: Mutex<Option<(u32, PathBuf)>>,
    groups: Mutex<HashMap<String, Running>>,
    inboxes: Mutex<HashMap<String, Arc<Inbox>>>,
    wake: (Mutex<u64>, Condvar),
    me: Weak<Shell>,
}

impl Shell {
    pub fn new(paths: Paths, stop: Arc<Stop>, say: Arc<dyn Say>, timing: Timing) -> Arc<Shell> {
        let config = ShellConfig::default();
        let appearance = Appearance::default();
        Arc::new_cyclic(|me| Shell {
            paths,
            stop,
            say,
            timing,
            theme: Arc::new(Feed::new(facts::theme_lines(&appearance))),
            bar_settings: Arc::new(Feed::default()),
            notification_settings: Arc::new(Feed::new(facts::notification_lines(&config.notifications))),
            relay: Arc::new(Feed::default()),
            relay_values: Mutex::new(("0".into(), "false".into())),
            no_wm: Arc::new(Feed::new(vec!["fact wm.present false".into()])),
            focused_output: Arc::new(Feed::default()),
            wm: Mutex::new(Wm::default()),
            bar_scene: Mutex::new(None),
            settings: Mutex::new((config, appearance)),
            groups: Mutex::new(HashMap::new()),
            inboxes: Mutex::new(HashMap::new()),
            wake: (Mutex::new(0), Condvar::new()),
            me: me.clone(),
        })
    }

    /// Asks the main loop to look again.
    pub fn wake(&self) {
        *self.wake.0.lock().unwrap() += 1;
        self.wake.1.notify_all();
    }

    /// Sleeps until woken or `d` has passed; true if stopping.
    pub fn sleep(&self, d: Duration) -> bool {
        let guard = self.wake.0.lock().unwrap();
        let seen = *guard;
        let _ = self
            .wake
            .1
            .wait_timeout_while(guard, d, |n| *n == seen && !self.stop.is_set())
            .unwrap();
        self.stop.is_set()
    }

    // ── settings ────────────────────────────────────────────────

    pub fn set_appearance(&self, appearance: Appearance) {
        self.theme.set(facts::theme_lines(&appearance));
        self.settings.lock().unwrap().1 = appearance;
        self.refresh_settings();
    }

    pub fn set_shell_config(&self, config: ShellConfig) {
        self.settings.lock().unwrap().0 = config;
        self.refresh_settings();
    }

    fn refresh_settings(&self) {
        let (config, appearance) = self.settings.lock().unwrap().clone();
        let height = facts::bar_height(config.bar.height, appearance.font_size);
        self.bar_settings
            .set(facts::bar_lines(&config.bar, height, config.notifications.enabled));
        self.notification_settings
            .set(facts::notification_lines(&config.notifications));
        self.wake();
    }

    /// The bar scene for the current height, prepared once per height.
    fn bar_scene(&self) -> Option<PathBuf> {
        let (config, appearance) = self.settings.lock().unwrap().clone();
        let height = facts::bar_height(config.bar.height, appearance.font_size);
        let mut prepared = self.bar_scene.lock().unwrap();
        if let Some((h, path)) = &*prepared
            && *h == height
        {
            return Some(path.clone());
        }
        let dir = self.paths.own.join(format!("scenes-{height}"));
        match scenefile::prepare_bar(&self.paths.scenes, &dir, height) {
            Ok(path) => {
                if let Some((_, old)) = prepared.take() {
                    // The old copy: `…/scenes-H/bar/bar.scn` → `…/scenes-H`.
                    if let Some(root) = old.parent().and_then(Path::parent) {
                        let _ = std::fs::remove_dir_all(root);
                    }
                }
                *prepared = Some((height, path.clone()));
                Some(path)
            }
            Err(e) => {
                eprintln!("victi-shell: bar: {e}");
                None
            }
        }
    }

    // ── the window manager ──────────────────────────────────────

    /// metator's state changed (`None`: metator is not there).
    pub fn set_wm(&self, state: Option<&State>) {
        let mut wm = self.wm.lock().unwrap();
        let mut outputs_changed = false;
        match state {
            Some(s) => {
                let names = s.output_names();
                if wm.outputs.as_ref() != Some(&names) && !names.is_empty() {
                    wm.outputs = Some(names.clone());
                    outputs_changed = true;
                }
                for name in &names {
                    let lines = vec![
                        "fact wm.present true".to_owned(),
                        format!("text wm.state {}", s.share(name)),
                    ];
                    wm.feeds
                        .entry(name.clone())
                        .or_insert_with(|| Arc::new(Feed::default()))
                        .set(lines);
                }
                wm.state = Some(s.clone());
                if let Some(name) = s
                    .focused_output()
                    .map(|o| o.name.clone())
                    .or_else(|| names.first().cloned())
                {
                    self.focused_output
                        .set(vec![format!("text out.focused {}", say::one_line(&name))]);
                }
            }
            None => {
                wm.state = None;
                for feed in wm.feeds.values() {
                    feed.set(vec!["fact wm.present false".into()]);
                }
            }
        }
        drop(wm);
        if outputs_changed {
            self.wake();
        }
    }

    /// Whether metator has said anything yet, or said it is not there.
    pub fn wm_known(&self) -> bool {
        self.wm.lock().unwrap().outputs.is_some()
    }

    fn wm_feed(&self, output: &str) -> Arc<Feed> {
        self.wm
            .lock()
            .unwrap()
            .feeds
            .entry(output.to_owned())
            .or_insert_with(|| Arc::new(Feed::new(vec!["fact wm.present false".into()])))
            .clone()
    }

    // ── what scenes ask ─────────────────────────────────────────

    /// A bar's request, "SEQ TARGET WORDS…" (bar/bar.luau).
    pub fn bar_request(&self, output: Option<&str>, request: &str) {
        let words: Vec<&str> = request.split_whitespace().collect();
        let [_seq, target, rest @ ..] = words.as_slice() else {
            return;
        };
        match (*target, rest) {
            ("wm", [action, args @ ..]) => {
                if !metator::BAR_ACTIONS.contains(action) {
                    eprintln!("victi-shell: a bar asked for '{action}', which bars may not ask for");
                    return;
                }
                let Some(path) = metator::socket_path() else { return };
                let mut sequence: Vec<Vec<String>> = Vec::new();
                if metator::acts_on_output(action)
                    && let Some(output) = output
                    && let Some(state) = &self.wm.lock().unwrap().state
                {
                    for step in state.focus_moves_to(output) {
                        sequence.push(vec![step.to_owned()]);
                    }
                }
                let mut action_words = vec![(*action).to_owned()];
                action_words.extend(args.iter().map(|a| (*a).to_owned()));
                sequence.push(action_words);
                for words in sequence {
                    if let Err(e) = metator::send_action(&path, &words) {
                        eprintln!("victi-shell: metator: action {}: {e}", words.join(" "));
                        return;
                    }
                }
            }
            ("notifications", ["centre"]) => {
                self.deliver(&crate::control::Target::Notifications, &["emit centre_toggle".into()]);
            }
            _ => eprintln!("victi-shell: a bar asked for something unknown: {request}"),
        }
    }

    /// The launcher's request, "SEQ term EXEC…": an entry that runs in a terminal.
    pub fn launcher_request(&self, request: &str) {
        let mut parts = request.splitn(3, ' ');
        let (_seq, what, exec) = (parts.next(), parts.next(), parts.next().unwrap_or(""));
        if what != Some("term") {
            eprintln!("victi-shell: the launcher asked for something unknown: {request}");
            return;
        }
        let terminal = self.settings.lock().unwrap().0.launcher.terminal.clone();
        match exec::in_terminal(&terminal, exec)
            .and_then(|w| exec::spawn_detached(&w).map_err(|e| format!("{}: {e}", w[0])))
        {
            Ok(pid) => eprintln!("victi-shell: launched {exec:?} in {} (pid {pid})", terminal.join(" ")),
            Err(e) => eprintln!("victi-shell: cannot launch {exec:?}: {e}"),
        }
    }

    /// What the notifications scene says that the bars show.
    pub fn notifications_said(&self, line: &str) {
        let mut v = self.relay_values.lock().unwrap();
        if let Some(n) = say::fact_value(line, "notif.count") {
            v.0 = n.to_owned();
        } else if let Some(d) = say::fact_value(line, "notif.dnd") {
            v.1 = d.to_owned();
        } else {
            return;
        }
        self.relay.set(vec![
            format!("fact notif.count {}", v.0),
            format!("fact notif.dnd {}", v.1),
        ]);
    }

    // ── orders ──────────────────────────────────────────────────

    /// Queues lines for every running group the target names; how many got them.
    pub fn deliver(&self, target: &crate::control::Target, lines: &[String]) -> usize {
        use crate::control::Target;
        let groups = self.groups.lock().unwrap();
        let focused = self
            .wm
            .lock()
            .unwrap()
            .state
            .as_ref()
            .and_then(|s| s.focused_output().map(|o| o.name.clone()));
        let bars: Vec<&Running> = groups.values().filter(|r| matches!(r.kind, Kind::Bar(_))).collect();
        let chosen: Vec<&Running> = match target {
            Target::Bars => bars,
            // The keyboard goes to one bar only (plan::keyboard_bar).
            Target::FocusedBar => {
                let named: Vec<(&str, Option<&str>)> = groups
                    .iter()
                    .filter_map(|(key, r)| match &r.kind {
                        Kind::Bar(o) => Some((key.as_str(), o.as_deref())),
                        _ => None,
                    })
                    .collect();
                plan::keyboard_bar(&named, focused.as_deref())
                    .and_then(|k| groups.get(k))
                    .into_iter()
                    .collect()
            }
            Target::Notifications => groups.values().filter(|r| r.kind == Kind::Notifications).collect(),
            Target::Launcher => groups.values().filter(|r| r.kind == Kind::Launcher).collect(),
            Target::Named(n) => groups
                .values()
                .filter(|r| r.kind == Kind::Component(n.clone()))
                .collect(),
        };
        for r in &chosen {
            for line in lines {
                r.inbox.push(say::one_line(line));
            }
        }
        chosen.len()
    }

    /// An order from `victi-shell msg`.
    pub fn answer(&self, words: &[&str]) -> Result<String, String> {
        match crate::control::parse(words)? {
            crate::control::Order::Status => {
                let groups = self.groups.lock().unwrap();
                let mut keys: Vec<&String> = groups.keys().collect();
                keys.sort();
                Ok(keys
                    .into_iter()
                    .map(|k| {
                        let r = &groups[k];
                        let state = if r.gave_up {
                            "given up".to_owned()
                        } else if r.pid.get() == 0 {
                            "starting".to_owned()
                        } else {
                            format!("pid {}", r.pid.get())
                        };
                        format!("{k}: {state}")
                    })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            crate::control::Order::Say(target, lines) => match self.deliver(&target, &lines) {
                0 => Err(format!("nothing runs for {target:?}")),
                _ => Ok(String::new()),
            },
        }
    }

    // ── the groups ──────────────────────────────────────────────

    fn feeds_for(&self, kind: &Kind) -> Vec<Arc<Feed>> {
        match kind {
            Kind::Bar(Some(output)) => vec![
                self.theme.clone(),
                self.bar_settings.clone(),
                self.relay.clone(),
                self.wm_feed(output),
            ],
            Kind::Bar(None) => vec![
                self.theme.clone(),
                self.bar_settings.clone(),
                self.relay.clone(),
                self.no_wm.clone(),
            ],
            Kind::Notifications => vec![
                self.theme.clone(),
                self.notification_settings.clone(),
                self.focused_output.clone(),
            ],
            Kind::Launcher => vec![self.theme.clone(), self.focused_output.clone()],
            Kind::Component(_) => vec![self.theme.clone()],
        }
    }

    fn follow_for(&self, kind: &Kind) -> Option<Follow> {
        let me = self.me.clone();
        match kind {
            Kind::Bar(output) => {
                let output = output.clone();
                Some(Follow {
                    prefixes: vec!["shell.req".into()],
                    heard: Arc::new(move |line| {
                        if let (Some(shell), Some(v)) = (me.upgrade(), say::text_value(line, "shell.req"))
                            && !v.is_empty()
                        {
                            shell.bar_request(output.as_deref(), &v);
                        }
                    }),
                })
            }
            Kind::Launcher => Some(Follow {
                prefixes: vec!["launch.req".into()],
                heard: Arc::new(move |line| {
                    if let (Some(shell), Some(v)) = (me.upgrade(), say::text_value(line, "launch.req"))
                        && !v.is_empty()
                    {
                        shell.launcher_request(&v);
                    }
                }),
            }),
            Kind::Notifications => Some(Follow {
                prefixes: vec!["notif.count".into(), "notif.dnd".into()],
                heard: Arc::new(move |line| {
                    if let Some(shell) = me.upgrade() {
                        shell.notifications_said(line);
                    }
                }),
            }),
            Kind::Component(_) => None,
        }
    }

    fn inbox_for(&self, key: &str) -> Arc<Inbox> {
        self.inboxes.lock().unwrap().entry(key.to_owned()).or_default().clone()
    }

    fn spec(&self, p: &Planned) -> GroupSpec {
        GroupSpec {
            name: p.key.clone(),
            program: self.paths.scaena.clone(),
            args: p.args(),
            say_name: p.say_name.clone(),
            feeds: self.feeds_for(&p.kind),
            inbox: self.inbox_for(&p.key),
            follow: self.follow_for(&p.kind),
        }
    }

    /// Makes what runs match the plan.
    pub fn reconcile(&self) {
        let config = self.settings.lock().unwrap().0.clone();
        let outputs = self.wm.lock().unwrap().outputs.clone();
        let bar_scene = if config.bar.enabled { self.bar_scene() } else { None };
        let bar_path = bar_scene.clone().unwrap_or_default();
        let mut planned = plan::plan(&config, outputs.as_deref(), &self.paths.scenes, &bar_path);
        if bar_scene.is_none() {
            planned.retain(|p| !matches!(p.kind, Kind::Bar(_)));
        }

        let mut groups = self.groups.lock().unwrap();
        // Note the groups that have given up.
        for (key, r) in groups.iter_mut() {
            if !r.gave_up && r.handle.as_ref().is_some_and(JoinHandle::is_finished) {
                if let Some(h) = r.handle.take() {
                    r.gave_up = h.join().unwrap_or(Outcome::GaveUp) == Outcome::GaveUp;
                }
                if r.gave_up {
                    eprintln!("victi-shell: {key}: not started again until its settings change");
                }
            }
        }
        // Stop what is not planned, or planned differently.
        let wanted: HashMap<&str, &Planned> = planned.iter().map(|p| (p.key.as_str(), p)).collect();
        let stale: Vec<String> = groups
            .iter()
            .filter(|(k, r)| {
                wanted
                    .get(k.as_str())
                    .is_none_or(|p| (self.paths.scaena.clone(), p.args()) != r.signature)
            })
            .map(|(k, _)| k.clone())
            .collect();
        for key in stale {
            if let Some(mut r) = groups.remove(&key) {
                r.stop.trigger();
                if let Some(h) = r.handle.take() {
                    let _ = h.join();
                }
                eprintln!("victi-shell: {key}: stopped");
            }
        }
        // Start what is missing.
        for p in &planned {
            if groups.contains_key(&p.key) {
                continue;
            }
            let spec = self.spec(p);
            let stop = Arc::new(Stop::default());
            let pid = Arc::new(Pid::default());
            let running = Running {
                signature: spec.signature(),
                stop: stop.clone(),
                inbox: spec.inbox.clone(),
                pid: pid.clone(),
                kind: p.kind.clone(),
                gave_up: false,
                handle: Some(group::spawn_group(spec, self.timing, stop, self.say.clone(), pid)),
            };
            groups.insert(p.key.clone(), running);
        }
    }

    /// Stops every group and waits for them.
    pub fn stop_all(&self) {
        let mut groups = self.groups.lock().unwrap();
        for r in groups.values() {
            r.stop.trigger();
        }
        for (_, mut r) in groups.drain() {
            if let Some(h) = r.handle.take() {
                let _ = h.join();
            }
        }
    }

    /// Without a window manager nothing names the outputs: the bar, which
    /// the compositor put on one, says which (`screen.name`), and that one
    /// is where the notifications and the launcher go.
    pub fn learn_output_from_bar(&self) {
        if self.wm.lock().unwrap().state.is_some() || self.focused_output.snapshot().0 > 0 {
            return;
        }
        let bar = self
            .groups
            .lock()
            .unwrap()
            .iter()
            .find(|(_, r)| r.kind == Kind::Bar(None) && r.pid.get() != 0)
            .map(|_| "victi-bar".to_owned());
        if let Some(bar) = bar
            && let Ok(name) = say::ask(&bar, "get screen.name")
        {
            let name = name.trim_matches('"').trim();
            if !name.is_empty() && !name.starts_with('?') {
                self.focused_output
                    .set(vec![format!("text out.focused {}", say::one_line(name))]);
            }
        }
    }

    /// Whether any group is still running or may start again.
    pub fn any_alive(&self) -> bool {
        self.groups.lock().unwrap().values().any(|r| !r.gave_up)
    }
}
