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

use crate::clipboard::{self, History, Kind as ClipKind};
use crate::control::{Power, ShotMode, Target};
use crate::exec;
use crate::facts;
use crate::feed::{Feed, Inbox};
use crate::group::{self, Follow, GroupSpec, Outcome, Pid, Stop, Timing};
use crate::metator::{self, Keyboard, State};
use crate::notify::Notifier;
use crate::picture::Image;
use crate::plan::{self, Kind, Planned};
use crate::power;
use crate::say::{self, Say};
use crate::scenefile;
use crate::screenshot::{self, Shots};
use crate::wallpaper::Wallpapers;
use crate::wl::OutputInfo;
use crate::wl::watch::{Content, Listener, Watch};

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
    /// The wallpaper of each output.
    walls: Arc<Wallpapers>,
    /// What the session menu is told: what logind allows, who inhibits.
    session_info: Arc<Feed>,
    /// A screenshot being picked.
    shots: Shots,
    /// The clipboard history, and what its picker is told.
    history: Mutex<History>,
    clip_feed: Arc<Feed>,
    /// The entry the clipboard holds now, if it is one of the history's:
    /// offered again when the clipboard is emptied (its owner went away).
    clip_current: Mutex<Option<u64>>,
    /// The Wayland connection of the outputs and the clipboard.
    watch: Mutex<Option<Arc<Watch>>>,
    notifier: Mutex<Option<Arc<Notifier>>>,
    /// The keyboard as metator last said it, to tell the OSD what changed.
    keyboard: Mutex<Option<Keyboard>>,
}

/// The user's directory of a kind (`XDG_CACHE_HOME`, …), else `~/DEFAULT`.
fn user_dir(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(default)))
        .unwrap_or_else(|| std::env::temp_dir().join(default))
}

/// Hears the Wayland watch for the shell.
struct Heard(Weak<Shell>);

impl Listener for Heard {
    fn outputs(&self, outputs: Vec<OutputInfo>) {
        if let Some(shell) = self.0.upgrade() {
            shell.walls.set_outputs(outputs);
        }
    }

    fn copied(&self, mime: String, bytes: Vec<u8>, _offered: Vec<String>) {
        if let Some(shell) = self.0.upgrade() {
            shell.keep_copied(&mime, bytes);
        }
    }

    fn skipped(&self, _offered: Vec<String>) {
        if let Some(shell) = self.0.upgrade() {
            *shell.clip_current.lock().unwrap() = None;
        }
    }

    fn emptied(&self) {
        let Some(shell) = self.0.upgrade() else { return };
        // The owner went away: what it had copied stays on the clipboard.
        let id = *shell.clip_current.lock().unwrap();
        if let Some(id) = id {
            shell.offer_entry(id);
        }
    }
}

impl Shell {
    pub fn new(paths: Paths, stop: Arc<Stop>, say: Arc<dyn Say>, timing: Timing) -> Arc<Shell> {
        let shots_dir = paths.own.join("screenshot");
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
            walls: Wallpapers::new(
                user_dir("XDG_CACHE_HOME", ".cache").join("victi-shell/wallpaper"),
                Some(user_dir("XDG_STATE_HOME", ".local/state").join("victi-shell/wallpaper.json")),
            ),
            session_info: Arc::new(Feed::default()),
            shots: Shots::new(shots_dir),
            history: Mutex::new(History::new(clipboard::Limits::default())),
            clip_feed: Arc::new(Feed::new(vec!["fact clip.count 0".into(), "text clip.list []".into()])),
            clip_current: Mutex::new(None),
            watch: Mutex::new(None),
            notifier: Mutex::new(None),
            keyboard: Mutex::new(None),
        })
    }

    /// Connects to the compositor for the outputs and the clipboard.
    pub fn start_wayland(&self) {
        let keep = plan::builtin_scene(&self.settings.lock().unwrap().0, "clipboard", &self.paths.scenes).is_some();
        if let Some(w) = crate::wl::watch::start(Arc::new(Heard(self.me.clone())), keep) {
            *self.watch.lock().unwrap() = Some(Arc::new(w));
        }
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
        let mut bar = facts::bar_lines(&config.bar, height, config.notifications.enabled);
        // The power button opens the session menu: shown while that runs.
        let session = plan::builtin_scene(&config, "session", &self.paths.scenes).is_some();
        bar.push(format!("fact session.button {session}"));
        self.bar_settings.set(bar);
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
                self.keyboard_changed(s.keyboard.as_ref());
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
            ("session", ["menu"]) => {
                self.deliver(&Target::SessionMenu, &["emit toggle".into()]);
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
            Target::Osd => groups.values().filter(|r| r.kind == Kind::Osd).collect(),
            Target::SessionMenu => groups.values().filter(|r| r.kind == Kind::SessionMenu).collect(),
            Target::Screenshot => groups.values().filter(|r| r.kind == Kind::Screenshot).collect(),
            Target::Clipboard => groups.values().filter(|r| r.kind == Kind::Clipboard).collect(),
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
            crate::control::Order::Wallpaper(order) => self.walls.order(&order),
            crate::control::Order::Screenshot(mode) => self.screenshot(mode),
            crate::control::Order::Session(Power::Lock) => self.lock_now().map(|()| String::new()),
            crate::control::Order::Session(action) => {
                // What logind allows first: it is said before the order, in the same batch.
                let (abilities, inhibitors) = power::query();
                self.session_info
                    .set(power::lines(&abilities, &inhibitors, power::launcher_pid().is_some()));
                match self.deliver(&Target::SessionMenu, &[format!("emit ask {}", action.index())]) {
                    0 => Err("the session menu is not running".into()),
                    _ => Ok(String::new()),
                }
            }
            crate::control::Order::SessionLocked => {
                self.session_locked();
                Ok(String::new())
            }
            crate::control::Order::ClipboardClear => {
                self.clip_clear();
                Ok(String::new())
            }
        }
    }

    // ── the on-screen display ───────────────────────────────────

    /// What metator says of the keyboard, when it changed since it last said.
    fn keyboard_changed(&self, now: Option<&Keyboard>) {
        let mut seen = self.keyboard.lock().unwrap();
        let (Some(old), Some(new)) = (seen.as_ref(), now) else {
            *seen = now.cloned();
            return;
        };
        let mut lines = Vec::new();
        if old.layout != new.layout && !new.layout.is_empty() {
            lines.push(format!("text osd.layout {}", say::one_line(&new.layout)));
            lines.push("emit show_layout".to_owned());
        }
        if old.caps_lock != new.caps_lock {
            lines.push(format!("fact osd.caps {}", new.caps_lock));
            lines.push("emit show_caps".to_owned());
        }
        if old.num_lock != new.num_lock {
            lines.push(format!("fact osd.num {}", new.num_lock));
            lines.push("emit show_num".to_owned());
        }
        *seen = now.cloned();
        drop(seen);
        if !lines.is_empty() {
            self.deliver(&Target::Osd, &lines);
        }
    }

    // ── the session menu ────────────────────────────────────────

    fn lock_now(&self) -> Result<(), String> {
        self.session_locked();
        power::lock("victi-lock")
    }

    /// The session is locking: the clipboard history goes, unless told to stay.
    pub fn session_locked(&self) {
        if self.history.lock().unwrap().limits.clear_on_lock {
            self.clip_clear();
        }
    }

    /// The session menu's request, "SEQ WORDS…" (session/session.luau).
    pub fn session_request(&self, request: &str) {
        let words: Vec<String> = request.split_whitespace().skip(1).map(str::to_owned).collect();
        let Some(me) = self.me.upgrade() else { return };
        // logind may take a moment (or ask for a password): never on the follower's thread.
        std::thread::spawn(move || me.session_act(&words));
    }

    fn session_act(&self, words: &[String]) {
        let w: Vec<&str> = words.iter().map(String::as_str).collect();
        let tell = |lines: Vec<String>| {
            self.deliver(&Target::SessionMenu, &lines);
        };
        match w.as_slice() {
            ["refresh"] => {
                let (abilities, inhibitors) = power::query();
                self.session_info
                    .set(power::lines(&abilities, &inhibitors, power::launcher_pid().is_some()));
            }
            ["check", action] => {
                let Some(action) = Power::parse(action) else { return };
                let (_, inhibitors) = power::query();
                tell(vec![
                    format!("text session.blockers {}", power::blockers_json(&inhibitors, action)),
                    format!("emit checked {}", action.index()),
                ]);
            }
            ["do", action, rest @ ..] => {
                let Some(action) = Power::parse(action) else { return };
                let force = rest == ["force"];
                if !force
                    && matches!(
                        action,
                        Power::Suspend | Power::Hibernate | Power::Reboot | Power::Poweroff
                    )
                {
                    let (_, inhibitors) = power::query();
                    if inhibitors.iter().any(|i| i.blocks(action)) {
                        tell(vec![
                            format!("text session.blockers {}", power::blockers_json(&inhibitors, action)),
                            format!("emit checked {}", action.index()),
                        ]);
                        return;
                    }
                }
                let done = match action {
                    Power::Lock => self.lock_now(),
                    Power::Logout => power::logout(),
                    other => {
                        if matches!(other, Power::Suspend | Power::Hibernate) {
                            self.session_locked();
                        }
                        power::logind(other)
                    }
                };
                match done {
                    Ok(()) => {
                        eprintln!("victi-shell: session: {} asked for", action.word());
                        tell(vec!["emit done".into()]);
                    }
                    Err(e) => {
                        eprintln!("victi-shell: session: {}: {e}", action.word());
                        tell(vec![
                            format!("text session.error {}", say::one_line(&e)),
                            "emit failed".into(),
                        ]);
                    }
                }
            }
            _ => eprintln!(
                "victi-shell: the session menu asked for something unknown: {}",
                words.join(" ")
            ),
        }
    }

    // ── screenshots ─────────────────────────────────────────────

    fn screenshot(&self, mode: ShotMode) -> Result<String, String> {
        let (focused_output, focus_window, geoms) = {
            let wm = self.wm.lock().unwrap();
            match &wm.state {
                Some(s) => (
                    s.focused_output().map(|o| o.name.clone()),
                    s.focus.as_ref().map(|f| screenshot::Focused {
                        window: f.window.clone(),
                        app_id: f.app_id.clone(),
                        title: f.title.clone(),
                    }),
                    s.windows.clone(),
                ),
                None => (None, None, Vec::new()),
            }
        };
        if mode == ShotMode::Output {
            let img = Shots::output_now(focused_output.as_deref())?;
            return self.shot_taken(img).map(|p| p.display().to_string());
        }
        if !self
            .groups
            .lock()
            .unwrap()
            .values()
            .any(|r| r.kind == Kind::Screenshot && !r.gave_up)
        {
            return Err("the screenshot tool is not running".into());
        }
        let lines = self.shots.begin(mode, focused_output.as_deref(), focus_window, geoms)?;
        self.deliver(&Target::Screenshot, &lines);
        Ok(String::new())
    }

    /// The screenshot scene's request, "SEQ WORDS…" (screenshot/screenshot.luau).
    pub fn shot_request(&self, request: &str) {
        let words: Vec<String> = request.split_whitespace().skip(1).map(str::to_owned).collect();
        let Some(me) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            let w: Vec<&str> = words.iter().map(String::as_str).collect();
            match w.as_slice() {
                ["cancel"] => me.shots.cancel(),
                ["next"] => match me.shots.next_output() {
                    Ok(lines) => {
                        me.deliver(&Target::Screenshot, &lines);
                    }
                    Err(e) => eprintln!("victi-shell: screenshot: {e}"),
                },
                ["mode", m] => me.shots.set_mode(if *m == "window" {
                    ShotMode::Window
                } else {
                    ShotMode::Region
                }),
                pick => match me.shots.pick(pick).and_then(|img| me.shot_taken(img)) {
                    Ok(path) => eprintln!("victi-shell: screenshot saved to {}", path.display()),
                    Err(e) => {
                        eprintln!("victi-shell: screenshot: {e}");
                        me.notify_failure(&e);
                    }
                },
            }
        });
    }

    /// Saves a screenshot, copies it, and says so with "Open" and "Copy path".
    fn shot_taken(&self, img: Image) -> Result<PathBuf, String> {
        let png = img.encode_png(false)?;
        let dir = screenshot::folder();
        // SAFETY: time(2) with a null pointer only returns the time.
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        let path = screenshot::free_path(&dir, &screenshot::file_name(now));
        crate::picture::write_whole(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
        self.copy(ClipKind::Picture(img.width, img.height), "image/png", png);
        let shown = path.display().to_string();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(n) = self.notifier() {
            let me = self.me.clone();
            let p = shown.clone();
            let sent = n.send(
                "Screenshot saved",
                &format!("{name} · {} × {} · copied to the clipboard", img.width, img.height),
                "applets-screenshooter",
                Some(&shown),
                &[("default", "Open"), ("open", "Open"), ("copy-path", "Copy path")],
                Box::new(move |key| {
                    let Some(shell) = me.upgrade() else { return };
                    match key {
                        "default" | "open" => {
                            if let Err(e) = exec::spawn_detached(&["xdg-open".to_owned(), p.clone()]) {
                                eprintln!("victi-shell: cannot open {p}: {e}");
                            }
                        }
                        "copy-path" => shell.copy(ClipKind::Text, "text/plain;charset=utf-8", p.clone().into_bytes()),
                        _ => {}
                    }
                }),
            );
            if let Err(e) = sent {
                eprintln!("victi-shell: {e}");
            }
        }
        Ok(path)
    }

    fn notify_failure(&self, e: &str) {
        if let Some(n) = self.notifier() {
            let _ = n.send("Screenshot not taken", e, "dialog-error", None, &[], Box::new(|_| {}));
        }
    }

    fn notifier(&self) -> Option<Arc<Notifier>> {
        let mut n = self.notifier.lock().unwrap();
        if n.is_none() {
            match Notifier::connect() {
                Ok(c) => *n = Some(Arc::new(c)),
                Err(e) => eprintln!("victi-shell: {e}"),
            }
        }
        n.clone()
    }

    // ── the clipboard ───────────────────────────────────────────

    /// Puts something on the clipboard and in its history.
    fn copy(&self, kind: ClipKind, mime: &str, bytes: Vec<u8>) {
        let id = self.remember(kind, mime, bytes);
        if let Some(id) = id {
            self.offer_entry(id);
        }
    }

    /// A selection somebody made, read by the watch.
    fn keep_copied(&self, mime: &str, bytes: Vec<u8>) {
        let kind = if mime.starts_with("image/") {
            match Image::decode(&bytes) {
                Ok(img) => ClipKind::Picture(img.width, img.height),
                Err(_) => {
                    *self.clip_current.lock().unwrap() = None;
                    return;
                }
            }
        } else {
            ClipKind::Text
        };
        let id = self.remember(kind, mime, bytes);
        *self.clip_current.lock().unwrap() = id;
    }

    /// Into the history (with a preview for a picture); its id.
    fn remember(&self, kind: ClipKind, mime: &str, bytes: Vec<u8>) -> Option<u64> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let picture = matches!(kind, ClipKind::Picture(..))
            .then(|| Image::decode(&bytes).ok())
            .flatten();
        let (id, gone) = self.history.lock().unwrap().add(kind, mime, bytes, now)?;
        let dir = self.paths.own.join("clipboard");
        for g in gone {
            let _ = std::fs::remove_file(dir.join(format!("{g}.png")));
        }
        if let Some(img) = picture {
            let thumb = dir.join(format!("{id}.png"));
            if !thumb.exists() && img.thumbnail(480, 240).save_png(&thumb, true).is_ok() {
                self.history.lock().unwrap().set_thumb(id, thumb);
            }
        }
        self.clip_changed();
        Some(id)
    }

    fn offer_entry(&self, id: u64) {
        let entry = self.history.lock().unwrap().get(id).cloned();
        let (Some(e), Some(w)) = (entry, self.watch.lock().unwrap().clone()) else {
            return;
        };
        *self.clip_current.lock().unwrap() = Some(id);
        w.offer(Content {
            types: e.types(),
            bytes: e.bytes.clone(),
        });
    }

    fn clip_changed(&self) {
        let h = self.history.lock().unwrap();
        self.clip_feed.set(vec![
            format!("fact clip.count {}", h.len()),
            format!("text clip.list {}", h.json()),
        ]);
    }

    fn clip_clear(&self) {
        let ids = self.history.lock().unwrap().clear();
        let dir = self.paths.own.join("clipboard");
        for id in ids {
            let _ = std::fs::remove_file(dir.join(format!("{id}.png")));
        }
        *self.clip_current.lock().unwrap() = None;
        self.clip_changed();
    }

    /// The clipboard picker's request, "SEQ WORDS…" (clipboard/clipboard.luau).
    pub fn clip_request(&self, request: &str) {
        let words: Vec<&str> = request.split_whitespace().skip(1).collect();
        match words.as_slice() {
            ["pick", id] => {
                if let Ok(id) = id.parse::<u64>() {
                    // Chosen again, it is the newest.
                    let entry = self.history.lock().unwrap().get(id).cloned();
                    if let Some(e) = entry {
                        let id = self.remember(e.kind.clone(), &e.mime, (*e.bytes).clone()).unwrap_or(id);
                        self.offer_entry(id);
                    }
                }
            }
            ["remove", id] => {
                if let Ok(id) = id.parse::<u64>() {
                    self.history.lock().unwrap().remove(id);
                    let _ = std::fs::remove_file(self.paths.own.join("clipboard").join(format!("{id}.png")));
                    let mut current = self.clip_current.lock().unwrap();
                    if *current == Some(id) {
                        *current = None;
                    }
                    drop(current);
                    self.clip_changed();
                }
            }
            ["clear"] => self.clip_clear(),
            _ => eprintln!("victi-shell: the clipboard asked for something unknown: {request}"),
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
            Kind::Wallpaper(output) => vec![self.theme.clone(), self.walls.feed(output.as_deref())],
            Kind::Osd => vec![self.theme.clone(), self.focused_output.clone()],
            Kind::SessionMenu => vec![
                self.theme.clone(),
                self.focused_output.clone(),
                self.session_info.clone(),
            ],
            Kind::Screenshot => vec![self.theme.clone()],
            Kind::Clipboard => vec![self.theme.clone(), self.focused_output.clone(), self.clip_feed.clone()],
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
            Kind::SessionMenu => Some(self.follow_text("session.req", Shell::session_request)),
            Kind::Screenshot => Some(self.follow_text("shot.req", Shell::shot_request)),
            Kind::Clipboard => Some(self.follow_text("clip.req", Shell::clip_request)),
            Kind::Wallpaper(_) | Kind::Osd | Kind::Component(_) => None,
        }
    }

    /// Follows one text of a scene and hands each new value to `then`.
    fn follow_text(&self, name: &'static str, then: fn(&Shell, &str)) -> Follow {
        let me = self.me.clone();
        Follow {
            prefixes: vec![name.into()],
            heard: Arc::new(move |line| {
                if let (Some(shell), Some(v)) = (me.upgrade(), say::text_value(line, name))
                    && !v.is_empty()
                {
                    then(&shell, &v);
                }
            }),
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
