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

use victi_config::{Appearance, SessionAction, ShellConfig};

use crate::clipboard::{self, History, Kind as ClipKind};
use crate::control::{Power, ShotMode, Target};
use crate::copies::Copies;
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
use crate::wl::gamma::{self, NightLight};
use crate::wl::selection::Keeper;
use crate::wl::watch::{Content, Keeps, Listener, Watch};

mod desk;
mod look;
mod plugin_asks;

/// Where things are.
pub struct Paths {
    /// The shell's scenes (`bar/`, `lib/`, …).
    pub scenes: PathBuf,
    pub scaena: OsString,
    /// The supervisor's own directory: the prepared bar scene goes here.
    pub own: PathBuf,
    /// Where shell.toml is (the dock writes `[dock] pinned` there).
    pub config_dir: Option<PathBuf>,
}

struct Running {
    signature: (OsString, Vec<OsString>),
    stop: Arc<Stop>,
    handle: Option<JoinHandle<Outcome>>,
    inbox: Arc<Inbox>,
    pid: Arc<Pid>,
    kind: Kind,
    /// The host it runs in, if it is hosted.
    host: Option<String>,
    /// The name it answers to (in its host's `list`).
    say_name: String,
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
    /// The order programs appeared in, for the docks.
    seen: crate::dock::Seen,
    /// The run of presses on a dock's item going round its windows.
    cycle: Option<crate::dock::Cycle>,
    /// Each output's share for its dock.
    dock_feeds: HashMap<String, Arc<Feed>>,
    /// Each output's windows for a look's panel with task buttons (one
    /// whose scene declares `text wm.windows`).
    task_feeds: HashMap<String, Arc<Feed>>,
    /// The size each output's dock says it has at rest (width, height).
    dock_boxes: HashMap<String, (f64, f64)>,
}

pub struct Shell {
    pub paths: Paths,
    pub stop: Arc<Stop>,
    say: Arc<dyn Say>,
    timing: Timing,
    settings: Mutex<(ShellConfig, Appearance)>,
    /// Held while the settings are read and pushed to the scenes' feeds
    /// (`refresh_settings`, `refresh_widgets`). shell.toml and victi.toml are watched on
    /// threads of their own: when both change at once, each refresh takes
    /// its copy of the settings and pushes it, and without this the one that
    /// took its copy first could push last, so the scenes kept the settings
    /// from before the other change (the dock told `dock.mag 1.4` after
    /// `magnification = 1.0`, in a copy made for 1.0) until the next one.
    refreshing: Mutex<()>,
    theme: Arc<Feed>,
    /// The accent of the colours a shell look takes from the wallpaper
    /// (`victi-shell palette`, as Iris makes them): VictiDE's own surfaces
    /// that stay with the look (dialogs, the lock) take it too.
    look_accent: Mutex<Option<victi_config::Color>>,
    /// The style the shell look applied gave itself (`msg look style set`):
    /// its accent wins over the one worked out from the wallpaper.
    look_style: Mutex<Option<crate::lookstyle::Style>>,
    /// The style told to the surfaces VictiDE draws for plugins under a
    /// shell look (`ls_*` of lib/theme.scn).
    look_style_feed: Arc<Feed>,
    /// The output the launcher was last opened on: what it starts opens
    /// there (`launch.req`), as what the dock starts opens on its output.
    launcher_at: Mutex<Option<String>>,
    /// Which look's wallpaper listener may still set it (a picture's colours
    /// worked out after the look went must not).
    accent_gen: std::sync::atomic::AtomicU64,
    bar_settings: Arc<Feed>,
    notification_settings: Arc<Feed>,
    /// Do not disturb for the notifications scene (`fact notif.dnd`): at
    /// start `[notifications] do_not_disturb`; then what the scene says it
    /// is (`msg notifications dnd`, the centre's switch), so a scene or a
    /// host that starts again keeps the state of the session; an edit of
    /// the key in shell.toml sets it again.
    dnd: Arc<Feed>,
    /// What the notifications scene says that the bars show (count, do not disturb).
    relay: Arc<Feed>,
    relay_values: Mutex<(String, String)>,
    /// The latest notifications, for a bar that lists them itself (`text
    /// notif.list`, a look's bell card).
    notif_list: Arc<Feed>,
    /// For a bar with no window manager to talk about.
    no_wm: Arc<Feed>,
    /// The primary output (`text out.primary`), where what shows by itself
    /// on one monitor only goes: the notification popups, the on-screen
    /// display.
    primary_output: Arc<Feed>,
    /// Whether a full-screen window covers the primary output now
    /// (`fact osd.covered`): metator hides the bar there, so the on-screen
    /// display shows as its own pill, not out of the bar.
    osd_covered: Arc<Feed>,
    /// The output the person is on (`text out.current`: the pointer's, else
    /// the focused one, else the primary one), where what they summon opens:
    /// the launcher, the session menu, the clipboard history, the
    /// notification centre. Said again just before each summoning order
    /// ([`Shell::summon`]).
    current_output: Arc<Feed>,
    /// The keyboard's layout for the bars (`fact kbd.many`, `text kbd.label`,
    /// `text kbd.name`).
    keyboard_feed: Arc<Feed>,
    wm: Mutex<Wm>,
    /// The prepared bar scene and the height it was prepared for.
    bar_scene: Mutex<Option<(u32, PathBuf)>>,
    /// The dock's settings (`[dock]`).
    dock_settings: Arc<Feed>,
    /// The applied look's own switches (`fact opt.NAME`: its `[options]`,
    /// as victi.toml's `[look.options.ID]` sets them).
    look_options: Arc<Feed>,
    /// For a dock with no window manager to talk about.
    no_wm_dock: Arc<Feed>,
    /// Whether each icon a dock asked about is there.
    icons: Mutex<HashMap<String, bool>>,
    /// The prepared dock scene and the sizes it was prepared for.
    dock_scene: Mutex<Option<((u32, u64), PathBuf)>>,
    groups: Mutex<HashMap<String, Running>>,
    inboxes: Mutex<HashMap<String, Arc<Inbox>>>,
    wake: (Mutex<u64>, Condvar),
    me: Weak<Shell>,
    /// The wallpaper of each output.
    walls: Arc<Wallpapers>,
    /// What the session menu is told: what logind allows, who inhibits.
    session_info: Arc<Feed>,
    /// What `[osd]` tells the on-screen display (how long it stays).
    osd_settings: Arc<Feed>,
    /// What `[player]` tells the player (lyrics allowed, the spectrum shown).
    player_settings: Arc<Feed>,
    /// The lyrics' worker, made the first time the player asks while
    /// `[player] lyrics` is on (never before: with it off nothing is fetched).
    lyrics: std::sync::OnceLock<Arc<crate::lyrics::Lyrics>>,
    /// The copy of the on-screen display's and the session menu's scenes with
    /// `[osd] step` and `[session] countdown` in their logic, and what it holds.
    tuned: Mutex<Option<(scenefile::Tuning, PathBuf)>>,
    /// The copies of scenes with the settings written in (the bar, the
    /// dock, the tuned overlays), kept while a scene reads them (`copies`).
    copies: Copies,
    /// A screenshot being picked.
    shots: Shots,
    /// The clipboard history, and what its picker is told.
    history: Mutex<History>,
    clip_feed: Arc<Feed>,
    /// What each program's selection was kept as, for putting it back when
    /// its owner goes away (`wl::selection`).
    clip_keeper: Mutex<Keeper>,
    /// The Wayland connection of the outputs and the clipboard.
    watch: Mutex<Option<Arc<Watch>>>,
    notifier: Mutex<Option<Arc<Notifier>>>,
    /// Scene hosts that left over a protocol error, and the scenes that made them.
    faults: crate::faults::Faults,
    /// What is still to be told of them (the summary, since when): the
    /// notification server may be a scene of the host that just went.
    fault_notes: Mutex<Vec<(String, std::time::Instant)>>,
    /// The keyboard as metator last said it, to tell the OSD what changed.
    keyboard: Mutex<Option<Keyboard>>,
    /// The night light's thread (`wl::gamma`), once there is a display.
    night: Mutex<Option<Arc<NightLight>>>,
    /// The settings interface (`msg settings …`), made when first asked.
    settings_iface: std::sync::OnceLock<Option<Arc<crate::settings::Settings>>>,
    /// The enabled shell plugins' hosts and what they show (plugins/mod.rs).
    pub plugins: Arc<crate::plugins::Plugins>,
    /// The applied look's places and items, arranged (crate::places).
    places: crate::places::Places,
    /// What the plugins that watch the window manager were last told.
    plugins_wm_seen: Mutex<HashMap<&'static str, serde_json::Value>>,
    /// The desktop widgets: the edit mode, the outputs, each one's feeds.
    desk: Mutex<desk::Desk>,
    /// The weather widget's figures (`wx.*`), and the thread that asks for them.
    weather_feed: Arc<Feed>,
    weather: crate::weather::Weather,
    /// What the bars show of it: `fact nl.ok`, `fact nl.on`, `text nl.tip`.
    night_feed: Arc<Feed>,
    /// Whether the session is locked, as victi-lock says it (`session
    /// locked`, `session unlocked`): `fact session.locked` for the polkit
    /// dialog, which shows nothing while it is.
    locked: Mutex<bool>,
    lock_feed: Arc<Feed>,
    /// What the polkit dialog says of itself (crate::polkit).
    polkit: Mutex<crate::polkit::Agent>,
    /// Components refused because their scene declares polkit, said once each.
    refused_agents: Mutex<Vec<String>>,
    /// The launcher's files (`[launcher.files]`, crate::files).
    files: crate::files::Files,
    /// The programs that hold a role of the network dialog's now (crate::netagent).
    others: Mutex<crate::netagent::Others>,
    /// What the network dialog says of itself.
    netagent: Mutex<crate::netagent::Agent>,
    /// The copy of the network dialog with only some of its roles, and which.
    netagent_scene: Mutex<Option<(crate::netagent::Roles, PathBuf)>>,
    /// The look (victi-session's docs/looks.md): applied, tried, turned back.
    look: Mutex<look::LookNow>,
    /// The pending updates (crate::updates): what the bars are told, and
    /// what the thread that counts them knows.
    updates_feed: Arc<Feed>,
    updates: Mutex<UpdatesNow>,
    /// Rung to make the updates' thread look again (a setting changed,
    /// `msg updates check`, the action ended).
    updates_bell: (Mutex<u64>, Condvar),
}

/// What the updates' thread knows.
#[derive(Default)]
struct UpdatesNow {
    view: crate::updates::View,
    saved: crate::updates::Saved,
    /// Look now, whatever the interval says.
    now: bool,
    /// The last look that worked.
    checked: Option<std::time::SystemTime>,
    /// Why the last look was not made, or failed.
    trouble: Option<String>,
}

/// What the bars show of the night light: whether its switch is shown
/// (some output takes gamma ramps), whether it is on, and what its tooltip
/// says. Nothing that changes during a fade, so a fade does not wake the bars.
pub fn night_lines(s: Option<&gamma::Status>) -> Vec<String> {
    let Some(s) = s else {
        return vec![
            "fact nl.ok false".into(),
            "fact nl.on false".into(),
            "text nl.tip Night light".into(),
        ];
    };
    let on = s.now.as_ref().is_some_and(|n| n.on);
    let mut tip = String::from(if on { "Night light on" } else { "Night light off" });
    if let Some(n) = &s.now
        && on
    {
        tip.push_str(&format!(", {} K", n.target));
    }
    if let Some(t) = &s.change_at {
        tip.push_str(&format!(", until {t}"));
    }
    vec![
        format!("fact nl.ok {}", s.usable()),
        format!("fact nl.on {on}"),
        format!("text nl.tip {}", say::one_line(&tip)),
    ]
}

/// The user's directory of a kind (`XDG_CACHE_HOME`, …), else `~/DEFAULT`;
/// none without a home (never one in a shared `/tmp`).
fn user_dir(var: &str, default: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(default))
        })
}

/// Whether the full-screen player is installed (`player/player.scn` beside
/// the other scenes): what a bar's now-playing element opens with its right
/// button, through the bar request "player toggle". Without it the element
/// asks for nothing.
fn player_installed(scenes: &Path) -> bool {
    scenes.join("player/player.scn").is_file()
}

/// What the on-screen display is told of a full-screen window over the
/// primary output.
fn osd_covered_lines(covered: bool) -> Vec<String> {
    vec![format!("fact osd.covered {covered}")]
}

/// What the bars are told of the keyboard: whether there is more than one
/// layout (the module shows only then), the active one's short label and
/// its name.
pub fn keyboard_lines(k: Option<&Keyboard>) -> Vec<String> {
    let caps = format!("fact kbd.caps {}", k.is_some_and(|k| k.caps_lock));
    match k {
        Some(k) if k.switches() => vec![
            "fact kbd.many true".to_owned(),
            format!("text kbd.label {}", say::one_line(&k.label())),
            format!("text kbd.name {}", say::one_line(&k.name)),
            caps,
        ],
        _ => vec!["fact kbd.many false".to_owned(), caps],
    }
}

/// What the on-screen display is told when the keyboard changes: the new
/// layout's name and `show_layout`, when the active layout is another one
/// than before. Nothing for metator's first word (not a change), nor when it
/// stops saying.
pub fn osd_layout_lines(before: Option<&Keyboard>, now: Option<&Keyboard>) -> Vec<String> {
    match (before, now) {
        (Some(b), Some(n)) if !n.name.is_empty() && (b.name != n.name || b.layout != n.layout) => vec![
            format!("text osd.layout {}", say::one_line(&n.name)),
            "emit show_layout".to_owned(),
        ],
        _ => Vec::new(),
    }
}

/// What the on-screen display is told when Caps Lock or Num Lock goes on or
/// off (what `msg osd caps|num on|off` tells it). Nothing for metator's
/// first word, which is the state at start or after metator started again,
/// not a change; nor when it stops saying. Caps Lock last, so it is the one
/// shown when both changed at once.
pub fn osd_lock_lines(before: Option<&Keyboard>, now: Option<&Keyboard>) -> Vec<String> {
    let (Some(b), Some(n)) = (before, now) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, was, is) in [("num", b.num_lock, n.num_lock), ("caps", b.caps_lock, n.caps_lock)] {
        if was != is {
            out.push(format!("fact osd.{key} {is}"));
            out.push(format!("emit show_{key}"));
        }
    }
    out
}

/// How long the private host keeps the card's device while it shows nothing
/// (scaena's `PLEAMAR_LET_GO_OF_CARD_AFTER`, seconds). Its scenes (the session
/// menu, the screenshot tool, the clipboard, polkit's and the network's
/// dialogs) are shown seldom; with a device open and nothing on it, a host
/// still holds the driver's context on the card (on NVIDIA tens of MiB, and
/// a thread that wakes four times a second). It opens one when a scene
/// shows: 50–110 ms more on the RTX 4060 for the first one after a minute
/// of nothing (scaena's victi/host.md, "A host that shows nothing").
pub const PRIVATE_HOST_CARD_FOR: &str = "60";

/// What a host is started with besides the shell's environment: the private
/// host lets go of its card while it shows nothing (`PRIVATE_HOST_CARD_FOR`),
/// unless the environment says otherwise.
pub fn host_env(role: &str) -> Vec<(OsString, OsString)> {
    if role == plan::PRIVATE_HOST && std::env::var_os("PLEAMAR_LET_GO_OF_CARD_AFTER").is_none() {
        vec![("PLEAMAR_LET_GO_OF_CARD_AFTER".into(), PRIVATE_HOST_CARD_FOR.into())]
    } else {
        Vec::new()
    }
}

/// The lock's line of `msg status`: when victi-lock powers the monitors off
/// (`[lock] monitors_off_after` as the supervisor last read shell.toml;
/// `victi-lock --monitors-off-after` would override it).
pub fn lock_status(c: &victi_config::LockConfig) -> String {
    match c.monitors_off_timeout() {
        Some(d) => format!(
            "lock: monitors off after {} without input ([lock] monitors_off_after = {})",
            span(d),
            c.monitors_off_after
        ),
        None => "lock: monitors never powered off when idle ([lock] monitors_off_after = 0)".to_owned(),
    }
}

/// A length of time as a person says it: `45 s`, `10 min`, `1 min 30 s`,
/// `2 h`, `1 h 5 min` (whole seconds).
fn span(d: Duration) -> String {
    let t = d.as_secs();
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let parts: Vec<String> = [(h, "h"), (m, "min"), (s, "s")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect();
    if parts.is_empty() {
        "0 s".to_owned()
    } else {
        parts.join(" ")
    }
}

/// What a scene of a look declares for each of the look's options, and
/// is told: `fact opt.KEY` for a toggle (`true`/`false`), a number or a
/// slider, and a choice (its value: the scene declares the choices as the
/// fact's words); `text opt.KEY` for a text and a list (the list as JSON).
fn look_option_lines(
    options: &victi_config::options::Schema,
    id: &str,
    shared: Option<&victi_config::SharedConfig>,
) -> Vec<String> {
    use victi_config::options::OptionKind;
    let given = shared.and_then(|s| s.look.options.get(id));
    let (values, _) = victi_config::options::values(options, given);
    options
        .iter()
        .filter_map(|(key, spec)| {
            let v = values.get(key)?;
            Some(match spec.kind {
                OptionKind::Toggle => format!("fact opt.{key} {}", v.as_bool().unwrap_or(false)),
                OptionKind::Number | OptionKind::Slider => {
                    let n = v.as_float().or_else(|| v.as_integer().map(|i| i as f64)).unwrap_or(0.0);
                    format!("fact opt.{key} {n}")
                }
                OptionKind::Choice => format!("fact opt.{key} {}", v.as_str().unwrap_or("")),
                OptionKind::Text => format!("text opt.{key} {}", say::one_line(v.as_str().unwrap_or(""))),
                OptionKind::List => format!(
                    "text opt.{key} {}",
                    serde_json::to_string(
                        &v.as_array()
                            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>())
                            .unwrap_or_default()
                    )
                    .unwrap_or_default()
                ),
            })
        })
        .collect()
}

/// Whether a bar may open Settings on that page: one Settings knows
/// (its id, title or another name of it, as `victi-settings --page` takes
/// them). Opening Settings is all a bar's link does.
fn bar_settings_page(page: &str) -> bool {
    victi_config::settings::catalog::Page::from_id(page).is_some()
}

/// What of a bar is traced at debug: its calendar, its tray menu, its
/// tooltip and its status sheets opening and closing (`fact cal_open true` …).
const BAR_TRACED: [&str; 4] = ["cal_open", "menu_open", "tip_open", "sheet"];

/// The settings window's program, found on the session's `PATH`.
const SETTINGS: &str = "victi-settings";

/// How long a summoning order waits for metator to say where the pointer
/// is before it takes what the subscription said.
const SUMMON_ASK: Duration = Duration::from_millis(300);

/// How Settings is started: `victi-settings [--page PAGE]`.
pub fn settings_command(page: Option<&str>) -> Vec<String> {
    let mut words = vec![SETTINGS.to_owned()];
    if let Some(p) = page {
        words.extend(["--page".to_owned(), p.to_owned()]);
    }
    words
}

/// Hears the Wayland watch for the shell.
struct Heard(Weak<Shell>);

impl Listener for Heard {
    fn outputs(&self, outputs: Vec<OutputInfo>) {
        if let Some(shell) = self.0.upgrade() {
            shell.widget_screens(outputs.clone());
            shell.walls.set_outputs(outputs);
        }
    }

    fn copied(&self, generation: u64, mime: String, bytes: Vec<u8>, _offered: Vec<String>) {
        if let Some(shell) = self.0.upgrade() {
            shell.keep_copied(generation, &mime, bytes);
        }
    }

    fn skipped(&self, generation: u64, _offered: Vec<String>) {
        if let Some(shell) = self.0.upgrade() {
            shell.clip_read(generation, None);
        }
    }

    fn keeps(&self) -> Keeps {
        match self.0.upgrade() {
            Some(shell) => {
                let c = shell.settings.lock().unwrap().0.clone().clipboard;
                Keeps {
                    text: c.enabled,
                    pictures: c.enabled && c.keep_pictures,
                }
            }
            None => Keeps {
                text: false,
                pictures: false,
            },
        }
    }

    fn emptied(&self, since: u64, of: u64) {
        let Some(shell) = self.0.upgrade() else { return };
        // The owner went away: what it had copied stays on the clipboard
        // (once its read is done, if it is not yet).
        let restore = shell.clip_keeper.lock().unwrap().emptied(since, of);
        if let Some((since, id)) = restore {
            shell.restore_entry(since, id);
        }
    }
}

impl Shell {
    pub fn new(paths: Paths, stop: Arc<Stop>, say: Arc<dyn Say>, timing: Timing) -> Arc<Shell> {
        let shots_dir = paths.own.join("screenshot");
        let thumbs_dir = paths.own.join("thumbnails");
        // Without a home, the scaled wallpapers go in the supervisor's own
        // folder, and the choice is not kept.
        let wall_cache = user_dir("XDG_CACHE_HOME", ".cache")
            .map(|d| d.join("victi-shell/wallpaper"))
            .unwrap_or_else(|| paths.own.join("wallpaper"));
        let wall_state = user_dir("XDG_STATE_HOME", ".local/state").map(|d| d.join("victi-shell/wallpaper.json"));
        // The wallpaper published for the lock (the session's own state) and
        // for the login screen (the system's directory, where one is installed).
        let mut login_roots: Vec<(PathBuf, bool)> = user_dir("XDG_STATE_HOME", ".local/state")
            .map(|d| (d.join("victi-shell/login-screen"), true))
            .into_iter()
            .collect();
        login_roots.push((
            std::env::var_os("VICTI_GREETER_PUBLIC")
                .filter(|v| !v.is_empty())
                .map_or_else(|| PathBuf::from(crate::published::ROOT), PathBuf::from),
            false,
        ));
        let exe = std::env::current_exe().ok();
        let wall_picture = crate::wallpaper::default_picture(&paths.scenes, exe.as_deref());
        let config = ShellConfig::default();
        let appearance = Appearance::default();
        let copies = Copies::new(paths.own.clone());
        let walls = Wallpapers::new(wall_cache, wall_state, wall_picture);
        let weather_feed = Arc::new(Feed::default());
        let weather_cache = user_dir("XDG_CACHE_HOME", ".cache").map(|d| d.join("victi-shell/weather.json"));
        walls.set_login_roots(login_roots);
        let shell = Arc::new_cyclic(|me| Shell {
            paths,
            stop,
            say,
            timing,
            theme: Arc::new(Feed::new(facts::theme_lines(&appearance))),
            look_accent: Mutex::new(None),
            look_style: Mutex::new(None),
            look_style_feed: Arc::new(Feed::new(
                facts::theme_lines(&appearance)
                    .into_iter()
                    .chain(crate::lookstyle::scene_lines(None))
                    .collect(),
            )),
            launcher_at: Mutex::new(None),
            accent_gen: std::sync::atomic::AtomicU64::new(0),
            bar_settings: Arc::new(Feed::default()),
            notification_settings: Arc::new(Feed::new(facts::notification_lines(&config.notifications))),
            dnd: Arc::new(Feed::new(facts::dnd_lines(config.notifications.do_not_disturb))),
            relay: Arc::new(Feed::default()),
            relay_values: Mutex::new(("0".into(), "false".into())),
            notif_list: Arc::new(Feed::new(vec!["text notif.list []".into()])),
            no_wm: Arc::new(Feed::new(vec!["fact wm.present false".into()])),
            primary_output: Arc::new(Feed::default()),
            osd_covered: Arc::new(Feed::new(osd_covered_lines(false))),
            current_output: Arc::new(Feed::default()),
            keyboard_feed: Arc::new(Feed::new(keyboard_lines(None))),
            wm: Mutex::new(Wm::default()),
            bar_scene: Mutex::new(None),
            dock_settings: Arc::new(Feed::new(facts::dock_lines(&config.dock))),
            look_options: Arc::new(Feed::default()),
            no_wm_dock: Arc::new(Feed::new(vec![
                "fact wm.present false".into(),
                "text dock.wm {\"programs\":[],\"mode\":\"tiling\"}".into(),
            ])),
            dock_scene: Mutex::new(None),
            icons: Mutex::new(HashMap::new()),
            settings: Mutex::new((config, appearance)),
            refreshing: Mutex::new(()),
            groups: Mutex::new(HashMap::new()),
            inboxes: Mutex::new(HashMap::new()),
            wake: (Mutex::new(0), Condvar::new()),
            me: me.clone(),
            walls,
            session_info: Arc::new(Feed::default()),
            osd_settings: Arc::new(Feed::new(facts::osd_lines(&victi_config::OsdConfig::default()))),
            player_settings: Arc::new(Feed::new(facts::player_lines(&victi_config::PlayerConfig::default()))),
            lyrics: std::sync::OnceLock::new(),
            tuned: Mutex::new(None),
            copies,
            shots: Shots::new(shots_dir),
            history: Mutex::new(History::new(clipboard::Limits::default())),
            clip_feed: Arc::new(Feed::new(vec!["fact clip.count 0".into(), "text clip.list []".into()])),
            clip_keeper: Mutex::new(Keeper::default()),
            watch: Mutex::new(None),
            notifier: Mutex::new(None),
            faults: crate::faults::Faults::default(),
            fault_notes: Mutex::new(Vec::new()),
            keyboard: Mutex::new(None),
            night: Mutex::new(None),
            settings_iface: std::sync::OnceLock::new(),
            plugins: crate::plugins::Plugins::new(),
            places: crate::places::Places::default(),
            plugins_wm_seen: Mutex::new(HashMap::new()),
            night_feed: Arc::new(Feed::new(night_lines(None))),
            locked: Mutex::new(false),
            lock_feed: Arc::new(Feed::new(crate::polkit::lock_lines(false))),
            polkit: Mutex::new(crate::polkit::Agent::default()),
            others: Mutex::new(crate::netagent::Others::default()),
            netagent: Mutex::new(crate::netagent::Agent::default()),
            netagent_scene: Mutex::new(None),
            look: Mutex::new(look::LookNow::default()),
            updates_feed: Arc::new(Feed::new(crate::updates::lines(&crate::updates::View::default()))),
            updates: Mutex::new(UpdatesNow::default()),
            updates_bell: (Mutex::new(0), Condvar::new()),
            refused_agents: Mutex::new(Vec::new()),
            desk: Mutex::new(desk::Desk::default()),
            weather_feed: weather_feed.clone(),
            weather: crate::weather::Weather::start(weather_feed, weather_cache),
            files: crate::files::Files::new(crate::files::Places::from_env()),
        });
        // A found file's path copied: the clipboard and its history.
        let me = Arc::downgrade(&shell);
        shell.files.set_copy(Box::new(move |path| {
            if let Some(shell) = me.upgrade() {
                shell.copy(ClipKind::Text, "text/plain;charset=utf-8", path);
            }
        }));
        // What a plugin's host asks the shell (its grants checked again).
        let me = Arc::downgrade(&shell);
        shell.plugins.set_asker(Arc::new(move |id, m, what, name, args| {
            let shell = me.upgrade().ok_or("the shell is stopping")?;
            shell.plugin_asks(id, m, what, name, args)
        }));
        // A plugin's arrangement or indicators changed: the places again.
        let me = Arc::downgrade(&shell);
        shell.plugins.on_arranged(Arc::new(move || {
            if let Some(shell) = me.upgrade() {
                let (layers, live) = shell.plugins.arrangement();
                shell.places.set_plugins(layers, live);
                shell.places.push();
            }
        }));
        // Where a plugin's popup goes under a shell look.
        let me = Arc::downgrade(&shell);
        shell.plugins.set_placer(Arc::new(move |x, y, body| {
            let shell = me.upgrade()?;
            shell.place_popup(x, y, body)
        }));
        // Window thumbnails are written in the shell's own runtime folder.
        shell.plugins.set_thumbs_dir(thumbs_dir);
        shell
    }

    /// Connects to the compositor for the outputs and the clipboard, and
    /// for the night light (a connection of its own).
    pub fn start_wayland(&self) {
        if let Some(w) = crate::wl::watch::start(Arc::new(Heard(self.me.clone()))) {
            *self.watch.lock().unwrap() = Some(Arc::new(w));
        }
        let config = self.settings.lock().unwrap().0.night_light.clone();
        let feed = self.night_feed.clone();
        let changed = Box::new(move |s: &gamma::Status| feed.set(night_lines(Some(s))));
        if let Some(n) = gamma::start(config, changed) {
            *self.night.lock().unwrap() = Some(Arc::new(n));
        }
    }

    /// `msg night-light …` and the bar's switch.
    fn night_order(&self, order: gamma::Order) -> Result<String, String> {
        let night = self.night.lock().unwrap().clone();
        match night {
            Some(n) => n.order(order),
            None => Err("the night light is not running (no Wayland display)".into()),
        }
    }

    /// Asks the main loop to look again.
    pub fn wake(&self) {
        *self.wake.0.lock().unwrap() += 1;
        self.wake.1.notify_all();
    }

    /// How often the main loop has been woken so far, for [`Shell::sleep`].
    pub fn wakes(&self) -> u64 {
        *self.wake.0.lock().unwrap()
    }

    /// Sleeps until woken after `seen` (what [`Shell::wakes`] said before
    /// the main loop looked) or `d` has passed; true if stopping.
    pub fn sleep(&self, seen: u64, d: Duration) -> bool {
        let guard = self.wake.0.lock().unwrap();
        let _ = self
            .wake
            .1
            .wait_timeout_while(guard, d, |n| *n == seen && !self.stop.is_set())
            .unwrap();
        self.stop.is_set()
    }

    // ── settings ────────────────────────────────────────────────

    pub fn set_appearance(&self, appearance: Appearance) {
        self.settings.lock().unwrap().1 = appearance;
        self.push_theme();
        self.refresh_settings();
    }

    /// The theme of VictiDE's own scenes: the person's appearance, with the
    /// accent of the shell look's colours while it takes them from the
    /// wallpaper.
    pub fn push_theme(&self) {
        let mut a = self.settings.lock().unwrap().1.clone();
        if let Some(c) = *self.look_accent.lock().unwrap() {
            a.accent = c;
        }
        self.theme.set(facts::theme_lines(&a));
        // What VictiDE draws for plugins (the desktop widgets, the popup
        // under a shell look): in the shell look's style, its scheme and
        // typeface among it, when it gave one.
        let style = self.look_style();
        if let Some(s) = &style {
            a.scheme = match s.scheme {
                crate::lookstyle::Scheme::Dark => victi_config::Scheme::Dark,
                crate::lookstyle::Scheme::Light => victi_config::Scheme::Light,
            };
            if let Some(f) = &s.font {
                a.font = f.family.clone();
            }
        }
        let mut lines = facts::theme_lines(&a);
        lines.extend(crate::lookstyle::scene_lines(style.as_ref()));
        self.look_style_feed.set(lines);
    }

    /// The shell look's accent (None: the person's own again), for the
    /// scenes and, through `$XDG_RUNTIME_DIR/victi/look-accent`, the lock.
    pub fn set_look_accent(&self, c: Option<victi_config::Color>) {
        {
            let mut now = self.look_accent.lock().unwrap();
            if *now == c {
                return;
            }
            *now = c;
        }
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .filter(|d| d.is_absolute())
        {
            let path = dir.join("victi").join("look-accent");
            match c {
                Some(c) => {
                    let _ = std::fs::create_dir_all(dir.join("victi"));
                    let _ = crate::looks::write_file(&path, &format!("#{:02x}{:02x}{:02x}\n", c.r, c.g, c.b));
                }
                None => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        self.push_theme();
    }

    /// The style the shell look applied gives (None: it is gone): kept,
    /// written to `$XDG_RUNTIME_DIR/victi/look-style.json` for VictiDE's
    /// other programs, and its accent given to VictiDE's own surfaces as
    /// [`Shell::set_look_accent`] does.
    pub fn set_look_style(&self, s: Option<crate::lookstyle::Style>) {
        let accent = s.as_ref().map(|s| s.colors.accent);
        {
            let mut now = self.look_style.lock().unwrap();
            if *now == s {
                return;
            }
            *now = s.clone();
        }
        if let Some(path) = crate::lookstyle::path() {
            match &s {
                Some(s) => {
                    let text = serde_json::to_string(s).unwrap_or_default() + "\n";
                    if let Err(e) = crate::looks::write_file(&path, &text) {
                        eprintln!("victi-shell: {}: {e}", path.display());
                    }
                }
                None => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        if accent.is_some() {
            self.set_look_accent(accent);
        }
        // The plugins' popup and widgets restyled at once, and the widgets
        // kept inside the look's room.
        self.push_theme();
        self.refresh_widgets();
    }

    /// The style the shell look applied gave, if any.
    pub fn look_style(&self) -> Option<crate::lookstyle::Style> {
        self.look_style.lock().unwrap().clone()
    }

    pub fn set_shell_config(&self, config: ShellConfig) {
        let before = std::mem::replace(&mut self.settings.lock().unwrap().0, config.clone());
        // What the file means differently from how it reads (a file of
        // version 1: victi-config's `ShellConfig::resolve`), once per change.
        if config.notices != before.notices {
            for n in &config.notices {
                eprintln!("victi-shell: shell.toml: note: {n}");
            }
        }
        self.walls.set_config(config.wallpaper.clone());
        self.clipboard_settings(&before.clipboard, &config.clipboard);
        self.files.set_config(&config.launcher.files, config.launcher.enabled);
        if before.notifications.do_not_disturb != config.notifications.do_not_disturb {
            self.set_dnd(config.notifications.do_not_disturb);
        }
        if before.night_light != config.night_light
            && let Some(n) = self.night.lock().unwrap().as_ref()
        {
            n.set_config(config.night_light.clone());
        }
        if before.updates != config.updates {
            self.ring_updates(false);
        }
        self.refresh_widgets();
        self.refresh_settings();
    }

    /// `[clipboard]` changed: the limits apply to what is kept, and a history
    /// that is turned off is forgotten.
    fn clipboard_settings(&self, before: &victi_config::ClipboardConfig, now: &victi_config::ClipboardConfig) {
        let limits = clipboard::Limits {
            entries: now.max_entries as usize,
            bytes: now.max_bytes as usize,
            clear_on_lock: now.clear_on_lock,
        };
        let gone = self.history.lock().unwrap().set_limits(limits);
        let dir = self.paths.own.join("clipboard");
        for id in &gone {
            let _ = std::fs::remove_file(dir.join(format!("{id}.png")));
        }
        if (before.enabled && !now.enabled) || (before.keep_pictures && !now.keep_pictures) {
            // What it no longer keeps goes: all of it, or the pictures.
            let ids: Vec<u64> = self
                .history
                .lock()
                .unwrap()
                .entries_where(|e| !now.enabled || matches!(e.kind, ClipKind::Picture(..)));
            // An entry no longer in the history is never put back.
            for id in ids {
                self.history.lock().unwrap().remove(id);
                let _ = std::fs::remove_file(dir.join(format!("{id}.png")));
            }
        }
        if !gone.is_empty() || before != now {
            self.clip_changed();
        }
    }

    fn refresh_settings(&self) {
        // The copy is taken and pushed under one lock, so the last refresh
        // pushes the newest settings (`refreshing`).
        let _one_at_a_time = self.refreshing.lock().unwrap();
        let (config, appearance) = self.settings.lock().unwrap().clone();
        let height = facts::bar_height(config.bar.height, appearance.font_size);
        let mut bar = facts::bar_lines(&config.bar, height, config.notifications.enabled);
        // The power button opens the session menu: shown while that runs.
        let session = plan::builtin_scene(&config, "session", &self.scenes()).is_some();
        bar.push(format!("fact session.button {session}"));
        // The now-playing element's right button opens the full-screen
        // player: only where it is installed (its scene beside the others)
        // and `[player] enabled`.
        bar.push(format!(
            "fact player.ok {}",
            config.player.enabled && player_installed(&self.scenes())
        ));
        self.bar_settings.set(bar);
        let mut osd = facts::osd_lines(&config.osd);
        osd.extend(facts::osd_bar_lines(&config.bar, height));
        self.osd_settings.set(osd);
        self.player_settings.set(facts::player_lines(&config.player));
        self.dock_settings.set(facts::dock_lines(&config.dock));
        self.notification_settings
            .set(facts::notification_lines(&config.notifications));
        self.push_places(&config.bar);
        self.wake();
    }

    /// The applied look's places, worked out again (its table, shell.toml's
    /// bar, victi.toml's arrangement) and told to the scenes.
    pub(crate) fn push_places(&self, bar: &victi_config::BarConfig) {
        let (id, name, table, look_default, person) = {
            let l = self.look.lock().unwrap();
            let Some(a) = l.applied.as_ref() else { return };
            let table = crate::places::table_for(&self.paths.scenes, &a.look, bar);
            (
                a.id().to_owned(),
                a.look.manifest.look.name.clone(),
                table,
                a.look.derived.as_ref().map(|d| d.arrangement.clone()),
                l.shared
                    .as_ref()
                    .map(|s| s.look.arrangement.clone())
                    .unwrap_or_default(),
            )
        };
        self.places.set_look(&id, &name, table, look_default);
        self.places.set_person(&person);
        let (layers, live) = self.plugins.arrangement();
        self.places.set_plugins(layers, live);
        self.places.push();
    }

    /// `msg arrange`: the places of the look applied, what each shows and
    /// who put it there.
    pub(crate) fn arrange_report(&self) -> String {
        self.places.report().to_string()
    }

    /// Runs the on-screen display and the session menu from a copy with
    /// `[osd] step` and `[session] countdown` in their logic when those are
    /// not the scenes' own values (see `scenefile::prepare_tuned`); a copy that
    /// cannot be made leaves the scenes as they are, with a word about it.
    fn use_tuned_scenes(&self, config: &ShellConfig, planned: &mut [Planned]) {
        let tuning = scenefile::Tuning {
            osd_step: config.osd.step,
            countdown: config.session.countdown,
            player_bands: config.player.bands,
            player_spectrum: config.player.spectrum,
        };
        let mut tuned = self.tuned.lock().unwrap();
        // An old copy goes once nothing reads it (`copies`), not here.
        if tuning == scenefile::Tuning::SCENES {
            *tuned = None;
            return;
        }
        let scenes = self.scenes();
        if tuned.as_ref().is_none_or(|(t, _)| *t != tuning) {
            // A path of its own for each tuning: the scene's path is part of
            // what tells a running scene from a changed one.
            let name = format!(
                "scenes-tuned-{}-{}-{}-{}",
                tuning.osd_step,
                tuning.countdown,
                tuning.player_bands,
                if tuning.player_spectrum { "s" } else { "q" }
            );
            match self
                .copies
                .make(&name, |dir| scenefile::prepare_tuned(&scenes, dir, tuning))
            {
                Ok(dir) => *tuned = Some((tuning, dir)),
                Err(e) => {
                    eprintln!(
                        "victi-shell: [osd] step, [session] countdown and [player] bands and spectrum not applied: {e}"
                    );
                    *tuned = None;
                    return;
                }
            }
        }
        if let Some((_, dir)) = &*tuned {
            for p in planned.iter_mut() {
                match p.kind {
                    Kind::Osd => p.scene = dir.join("osd/osd.scn"),
                    Kind::SessionMenu => p.scene = dir.join("session/session.scn"),
                    Kind::Player => p.scene = dir.join("player/player.scn"),
                    _ => {}
                }
            }
        }
    }

    /// The network dialog with the roles it takes now (crate::netagent):
    /// none (each turned off, or held by another program) and it does not
    /// run; both, the scene itself; one, a copy that asks only for its
    /// permissions. A copy that cannot be made leaves the dialog out, with a
    /// word about it (the scene itself would take a role it must not).
    fn use_netagent_scene(&self, config: &ShellConfig, planned: &mut Vec<Planned>) {
        let roles = crate::netagent::roles(config, &self.others.lock().unwrap());
        if !roles.any() {
            planned.retain(|p| p.kind != Kind::NetAgent);
            return;
        }
        let Some(name) = crate::netagent::copy_name(roles) else {
            return;
        };
        let scenes = self.scenes();
        let mut prepared = self.netagent_scene.lock().unwrap();
        if prepared.as_ref().is_none_or(|(r, _)| *r != roles) {
            match self
                .copies
                .make(name, |dir| crate::netagent::prepare(&scenes, dir, roles))
            {
                Ok(path) => *prepared = Some((roles, path)),
                Err(e) => {
                    eprintln!("victi-shell: the network dialog: {e}");
                    *prepared = None;
                    planned.retain(|p| p.kind != Kind::NetAgent);
                    return;
                }
            }
        }
        if let Some((_, path)) = &*prepared {
            for p in planned.iter_mut().filter(|p| p.kind == Kind::NetAgent) {
                p.scene = path.clone();
            }
        }
    }

    /// The programs that hold a role of the network dialog's changed (the
    /// session bus's names, crate::netagent::watch_others).
    pub fn set_others(&self, others: crate::netagent::Others) {
        let before = std::mem::replace(&mut *self.others.lock().unwrap(), others.clone());
        if before == others {
            return;
        }
        for bluetooth in [false, true] {
            let what = if bluetooth {
                "pairing questions"
            } else {
                "network passwords"
            };
            match (before.holder(bluetooth), others.holder(bluetooth)) {
                (None, Some(who)) => eprintln!("victi-shell: {who} runs: the shell leaves it the {what}"),
                (Some(who), None) => eprintln!("victi-shell: {who} has gone: the shell asks the {what} again"),
                _ => {}
            }
        }
        self.wake();
    }

    /// At start: who else holds the network dialog's roles, and from then on
    /// whenever that changes, on threads of their own.
    pub fn watch_agents(&self) {
        let Some(me) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            let weak = Arc::downgrade(&me);
            drop(me);
            let watched = crate::netagent::watch_others(move |o| {
                if let Some(shell) = weak.upgrade() {
                    shell.set_others(o);
                }
            });
            if let Err(e) = watched {
                eprintln!("victi-shell: the network dialog cannot tell whether nm-applet or blueman-applet runs: {e}");
            }
        });
    }

    /// The bar scene for the current island height, prepared once per
    /// height: its surface is the room the islands keep (`bar_reserve`).
    fn bar_scene(&self) -> Option<PathBuf> {
        let (config, appearance) = self.settings.lock().unwrap().clone();
        let height = facts::bar_height(config.bar.height, appearance.font_size);
        let (scenes, gap) = (self.scenes(), self.look_gap());
        let mut prepared = self.bar_scene.lock().unwrap();
        if let Some((h, path)) = &*prepared
            && *h == height
        {
            return Some(path.clone());
        }
        // The old copy goes once no bar reads it (`copies`), not here.
        match self.copies.make(&format!("scenes-{height}"), |dir| {
            scenefile::prepare_bar(&scenes, dir, facts::bar_reserve(height, gap))
        }) {
            Ok(path) => {
                *prepared = Some((height, path.clone()));
                Some(path)
            }
            Err(e) => {
                eprintln!("victi-shell: bar: {e}");
                None
            }
        }
    }

    /// The dock scene for the current icon size and magnification, prepared
    /// once for each.
    fn dock_scene(&self) -> Option<PathBuf> {
        let config = self.settings.lock().unwrap().0.dock.clone();
        let key = (config.icon_size, config.magnification.to_bits());
        let scenes = self.scenes();
        let mut prepared = self.dock_scene.lock().unwrap();
        if let Some((k, path)) = &*prepared
            && *k == key
        {
            return Some(path.clone());
        }
        // Written whole before any dock is told of it, and the old copy goes
        // only once no dock reads it (`copies`): removed here, before the
        // docks that ran from it were stopped, each of them reloaded a scene
        // whose files were gone, and a dock told of a copy a later change had
        // already removed was refused by its host.
        let name = format!(
            "scenes-dock-{}-{}",
            config.icon_size,
            (config.magnification * 100.0).round()
        );
        match self.copies.make(&name, |dir| {
            scenefile::prepare_dock(&scenes, dir, config.icon_size, config.magnification)
        }) {
            Ok(path) => {
                *prepared = Some((key, path.clone()));
                Some(path)
            }
            Err(e) => {
                eprintln!("victi-shell: dock: {e}");
                None
            }
        }
    }

    // ── the window manager ──────────────────────────────────────

    /// metator's state changed (`None`: metator is not there).
    pub fn set_wm(&self, state: Option<&State>) {
        self.set_wm_state(state);
        self.tell_plugins_wm();
        // Thumbnails follow the windows (gone, made secret, captured by
        // another identifier): none without metator.
        self.plugins.thumbs_windows(
            state
                .map(|s| s.windows.iter().map(crate::plugins::thumbs::Win::of).collect())
                .unwrap_or_default(),
        );
    }

    /// What plugins watch of the window manager's state, when it changed.
    fn tell_plugins_wm(&self) {
        for what in ["windows", "workspaces", "outputs", "layout"] {
            if self.plugins.watched(what)
                && let Ok(v) = self.plugin_read(what)
            {
                let mut seen = self.plugins_wm_seen.lock().unwrap();
                if seen.get(what) != Some(&v) {
                    seen.insert(what, v.clone());
                    drop(seen);
                    self.plugins.system_changed(what, &v);
                }
            }
        }
    }

    fn set_wm_state(&self, state: Option<&State>) {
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
                for name in &names {
                    let lines = vec![format!("text wm.windows {}", s.taskbar(name))];
                    wm.task_feeds
                        .entry(name.clone())
                        .or_insert_with(|| Arc::new(Feed::default()))
                        .set(lines);
                }
                wm.seen.observe(s);
                for name in &names {
                    let lines = Shell::dock_lines(s, name, &wm.seen, wm.dock_boxes.get(name).copied());
                    wm.dock_feeds
                        .entry(name.clone())
                        .or_insert_with(|| Arc::new(Feed::default()))
                        .set(lines);
                }
                wm.state = Some(s.clone());
                if let Some(o) = s.primary_output() {
                    self.primary_output
                        .set(vec![format!("text out.primary {}", say::one_line(&o.name))]);
                }
                let covered = s.primary_output().is_some_and(|o| {
                    s.windows
                        .iter()
                        .any(|w| w.output == o.name && crate::dock::covers_output(w, o))
                });
                self.osd_covered.set(osd_covered_lines(covered));
                // A full-screen window anywhere: the files' walk waits.
                self.files.set_fullscreen(s.outputs.iter().any(|o| {
                    s.windows
                        .iter()
                        .any(|w| w.output == o.name && crate::dock::covers_output(w, o))
                }));
                if let Some(o) = s.current_output() {
                    self.current_output
                        .set(vec![format!("text out.current {}", say::one_line(&o.name))]);
                }
            }
            None => {
                wm.state = None;
                for feed in wm.feeds.values() {
                    feed.set(vec!["fact wm.present false".into()]);
                }
                for feed in wm.task_feeds.values() {
                    feed.set(vec!["text wm.windows []".into()]);
                }
                self.osd_covered.set(osd_covered_lines(false));
                // Without metator a dock shows what is kept in it and the
                // launcher's button only.
                for feed in wm.dock_feeds.values() {
                    feed.set(self.no_wm_dock.snapshot().1);
                }
            }
        }
        drop(wm);
        // Not under the lock: telling the display looks at the state again.
        self.keyboard_changed(state.and_then(|s| s.keyboard.as_ref()));
        // A window full screen over an output, an output gone or come.
        self.refresh_widgets();
        if outputs_changed {
            self.wake();
        }
    }

    /// Whether metator has said anything yet, or said it is not there.
    pub fn wm_known(&self) -> bool {
        self.wm.lock().unwrap().outputs.is_some()
    }

    /// What one output's dock is told: its programs, whether a window covers
    /// it or one is full screen there, whether one of metator's overlays
    /// (the switcher, the overview, a window's menu) is open there.
    fn dock_lines(s: &State, output: &str, seen: &crate::dock::Seen, size: Option<(f64, f64)>) -> Vec<String> {
        let (w, h) = size.unwrap_or((0.0, 0.0));
        let (covered, full) = crate::dock::covered(s, output, w, h);
        vec![
            "fact wm.present true".to_owned(),
            format!("text dock.wm {}", crate::dock::share(s, output, seen)),
            format!("fact dock.covered {covered}"),
            format!("fact dock.fullscreen {full}"),
            format!("fact dock.overlay {}", s.overlay_on(output)),
        ]
    }

    fn dock_feed(&self, output: &str) -> Arc<Feed> {
        let no_wm = self.no_wm_dock.snapshot().1;
        self.wm
            .lock()
            .unwrap()
            .dock_feeds
            .entry(output.to_owned())
            .or_insert_with(|| Arc::new(Feed::new(no_wm)))
            .clone()
    }

    /// One output's windows for a look's taskbar (`text wm.windows`).
    fn task_feed(&self, output: &str) -> Arc<Feed> {
        self.wm
            .lock()
            .unwrap()
            .task_feeds
            .entry(output.to_owned())
            .or_insert_with(|| Arc::new(Feed::new(vec!["text wm.windows []".into()])))
            .clone()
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
                if !metator::window_action_ok(action, args) {
                    eprintln!("victi-shell: a bar asked for '{action}' without naming its window: {request}");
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
                    crate::debug!("metator: action {} sent", words.join(" "));
                }
            }
            // Pressed on one output's bar: the centre and the session menu
            // open on that output (opened any other way, where the pointer is).
            ("notifications", ["centre"]) => {
                let n = self.deliver(
                    &Target::Notifications,
                    &crate::control::here_lines(output, "centre_toggle"),
                );
                crate::debug!("the centre's toggle queued for {n} notifications scene(s)");
            }
            // A panel's own list of the notifications (a look's bell card).
            ("notifications", ["dnd"]) => {
                self.deliver(&Target::Notifications, &["emit dnd_toggle".to_owned()]);
            }
            ("notifications", ["clear"]) => {
                self.deliver(&Target::Notifications, &["emit clear_all".to_owned()]);
            }
            ("session", ["menu"]) => {
                let n = self.deliver(&Target::SessionMenu, &crate::control::here_lines(output, "toggle"));
                crate::debug!("the session menu's toggle queued for {n} scene(s)");
            }
            // A now-playing element of a bar: the player on that bar's output.
            ("player", ["toggle"]) => {
                let n = self.deliver(&Target::Player, &crate::control::here_lines(output, "toggle"));
                crate::debug!("the player's toggle queued for {n} scene(s)");
            }
            // A look's own bar (Planum): a plugin's indicator pressed at x:
            // its popup there (plugpop/), or the plugin's press.
            ("plugin", ["pop", key, x]) => self.plugin_pop(output, key, x),
            // An indicator's popup, at a point of this bar's output: the
            // point made global (plugins/popup.rs).
            ("plugin", ["popup", key, x, y]) => {
                let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) else {
                    return;
                };
                let origin = output.and_then(|name| {
                    let wm = self.wm.lock().unwrap();
                    let st = wm.state.as_ref()?;
                    st.outputs
                        .iter()
                        .find(|o| o.name == name)
                        .map(|o| (o.rect[0], o.rect[1]))
                });
                let (ox, oy) = origin.unwrap_or((0.0, 0.0));
                self.plugins
                    .activated(key, (ox + x).round() as i32, (oy + y).round() as i32);
            }
            // Where a bar's screen-sampling item is on its output
            // (plugins/popup.rs: a popup over it passes presses on it).
            ("plugin", ["sampling-at", x, y, w, h]) => {
                let n = [x, y, w, h].map(|v| v.parse::<f64>().unwrap_or(0.0));
                let Some(name) = output else {
                    return;
                };
                let origin = {
                    let wm = self.wm.lock().unwrap();
                    wm.state.as_ref().and_then(|st| {
                        st.outputs
                            .iter()
                            .find(|o| o.name == name)
                            .map(|o| (o.rect[0], o.rect[1]))
                    })
                };
                let (ox, oy) = origin.unwrap_or((0.0, 0.0));
                self.plugins.sampling_at(name, [n[0], n[1], n[2], n[3], ox, oy]);
            }
            // A plugin's indicator, popup or menu (plugins/mod.rs).
            ("plugin", rest) => self.plugins.scene_request(rest),
            ("night", ["toggle"]) => {
                if let Err(e) = self.night_order(gamma::Order::Toggle) {
                    eprintln!("victi-shell: the bar's night light switch: {e}");
                }
            }
            // A status sheet's link: Settings on its page.
            ("settings", [page]) if bar_settings_page(page) => {
                if let Err(e) = self.open_settings(Some(page)) {
                    eprintln!("victi-shell: the bar's settings link: {e}");
                }
            }
            ("settings", []) => {
                if let Err(e) = self.open_settings(None) {
                    eprintln!("victi-shell: the bar's settings link: {e}");
                }
            }
            // A panel's application menu: the session's actions, as `msg
            // session ACTION` takes them (the lock through victi-lock, the
            // others through the session menu, which asks first).
            ("session", [action]) if Power::parse(action).is_some() => {
                let (me, action) = (self.me.clone(), (*action).to_owned());
                // logind and the lock: never on the follower's thread.
                std::thread::spawn(move || {
                    if let Some(shell) = me.upgrade()
                        && let Err(e) = shell.answer(&["session", &action])
                    {
                        eprintln!("victi-shell: the bar's session button: {e}");
                    }
                });
            }
            // A taskbar's context menu: kept in [dock] pinned, or not.
            ("pin", [app]) | ("unpin", [app]) if !app.is_empty() && !app.starts_with('-') => {
                let change = if *target == "pin" {
                    crate::dock::Pin::Add((*app).to_owned(), None)
                } else {
                    crate::dock::Pin::Remove((*app).to_owned())
                };
                if let Err(e) = self.pin(change) {
                    eprintln!("victi-shell: the bar's {target} {app}: {e}");
                }
            }
            ("updates", [what @ ("run" | "later")]) => {
                let order = if *what == "run" {
                    crate::control::UpdatesOrder::Run
                } else {
                    crate::control::UpdatesOrder::Later
                };
                if let Err(e) = self.updates_order(order) {
                    eprintln!("victi-shell: the bar's updates sheet: {e}");
                }
            }
            _ => eprintln!("victi-shell: a bar asked for something unknown: {request}"),
        }
    }

    /// `[notifications] do_not_disturb` set or changed in shell.toml: the
    /// state from now on (a running scene is told at once, the way `msg
    /// notifications dnd` tells it, which also sends what waits to pop up
    /// to the centre); a scene that starts later is told by its feed.
    fn set_dnd(&self, on: bool) {
        self.dnd.set(facts::dnd_lines(on));
        self.deliver(&Target::Notifications, &[format!("emit dnd_set {}", u8::from(on))]);
    }

    /// What the notifications scene says that the bars show.
    pub fn notifications_said(&self, line: &str) {
        if let Some(list) = line.strip_prefix("text notif.list ") {
            self.notif_list
                .set(vec![format!("text notif.list {}", say::one_line(list))]);
            return;
        }
        let mut v = self.relay_values.lock().unwrap();
        if let Some(n) = say::fact_value(line, "notif.count") {
            v.0 = n.to_owned();
        } else if let Some(d) = say::fact_value(line, "notif.dnd") {
            v.1 = d.to_owned();
            // The session's state now: kept for a scene that starts again.
            self.dnd.set(facts::dnd_lines(d == "true"));
        } else {
            return;
        }
        self.relay.set(vec![
            format!("fact notif.count {}", v.0),
            format!("fact notif.dnd {}", v.1),
        ]);
        drop(v);
        if self.plugins.watched("notifications") {
            self.plugins
                .system_changed("notifications", &self.notifications_for_plugins());
        }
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
            Target::Dock(output) => groups
                .values()
                .filter(|r| r.kind == Kind::Dock(output.clone()))
                .collect(),
            Target::Docks => groups.values().filter(|r| matches!(r.kind, Kind::Dock(_))).collect(),
            // The keyboard goes to one dock only, as to one bar.
            Target::FocusedDock => {
                let named: Vec<(&str, Option<&str>)> = groups
                    .iter()
                    .filter_map(|(key, r)| match &r.kind {
                        Kind::Dock(o) => Some((key.as_str(), o.as_deref())),
                        _ => None,
                    })
                    .collect();
                plan::keyboard_bar(&named, focused.as_deref())
                    .and_then(|k| groups.get(k))
                    .into_iter()
                    .collect()
            }
            Target::Osd => groups.values().filter(|r| r.kind == Kind::Osd).collect(),
            Target::SessionMenu => groups.values().filter(|r| r.kind == Kind::SessionMenu).collect(),
            Target::Screenshot => groups.values().filter(|r| r.kind == Kind::Screenshot).collect(),
            Target::Clipboard => groups.values().filter(|r| r.kind == Kind::Clipboard).collect(),
            Target::Player => groups.values().filter(|r| r.kind == Kind::Player).collect(),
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

    /// The output the person is on now ([`State::current_output`]), asked of
    /// metator at once: the update that carried a key's press has been
    /// published before the program the key started can ask, while the
    /// subscription's line may not have been read yet. Without an answer,
    /// what the subscription said; without metator, nothing (the scene keeps
    /// what `out.current` says, the bar's monitor).
    fn current_output(&self) -> Option<String> {
        self.state_now()?.current_output().map(|o| o.name.clone())
    }

    /// metator's state asked at once (see [`Shell::current_output`]), else
    /// what the subscription said; without metator, none.
    fn state_now(&self) -> Option<metator::State> {
        let known = self.wm.lock().unwrap().state.clone()?;
        let fresh = metator::socket_path().and_then(|p| metator::ask_state(&p, SUMMON_ASK).ok());
        Some(fresh.unwrap_or(known))
    }

    /// Where the launcher is told to open (`text out.current` or
    /// `out.here`), kept for what it starts (`Shell::launch_here`).
    fn note_launcher_at(&self, target: &Target, lines: &[String]) {
        if *target != Target::Launcher {
            return;
        }
        let at = lines.iter().find_map(|l| {
            l.strip_prefix("text out.current ")
                .or_else(|| l.strip_prefix("text out.here "))
                .map(|o| o.trim().to_owned())
        });
        if at.is_some() {
            *self.launcher_at.lock().unwrap() = at;
        }
    }

    /// The launcher starts a program (`launch.req`): the output it was
    /// opened on takes the focus first, so the window opens there, not on
    /// the output the keyboard was on (seen in use, 2026-12-07: programs opened
    /// only on the second monitor).
    fn launch_here(&self, _req: &str) {
        let Some(o) = self.launcher_at.lock().unwrap().clone() else {
            return;
        };
        let focused = self
            .wm
            .lock()
            .unwrap()
            .state
            .as_ref()
            .and_then(|s| s.focused_output().map(|f| f.name.clone()));
        if focused.as_deref() != Some(o.as_str())
            && let Err(e) = self.wm_act(&["focus-output".into(), o])
        {
            eprintln!("victi-shell: launcher: {e}");
        }
    }

    /// The lines of a summoning order, after `text out.current NAME`, so the
    /// scene opens where the person is now (`Order::Summon`).
    fn summon(&self, lines: Vec<String>) -> Vec<String> {
        match self.current_output() {
            Some(name) => std::iter::once(format!("text out.current {}", say::one_line(&name)))
                .chain(lines)
                .collect(),
            None => lines,
        }
    }

    /// The settings interface, made (and its files watched) the first time
    /// it is asked for; none without a settings folder.
    fn settings(&self) -> Result<Arc<crate::settings::Settings>, String> {
        self.settings_iface
            .get_or_init(|| {
                let dir = self.paths.config_dir.clone()?;
                let s = crate::settings::Settings::new(&dir);
                s.watch(&dir);
                Some(s)
            })
            .clone()
            .ok_or_else(|| "no settings folder".to_owned())
    }

    /// `msg settings watch`: the connection is told every change.
    pub fn settings_listen(&self, mut stream: std::os::unix::net::UnixStream) {
        match self.settings() {
            Ok(s) => {
                s.set_look(
                    self.shell_look_name(),
                    self.shell_look_owns(),
                    self.applied_look_options(),
                    self.places.context(),
                );
                s.listen(stream);
            }
            Err(e) => {
                use std::io::Write;
                let _ = writeln!(stream, "error {e}");
            }
        }
    }

    /// The id, the name and the own options of the look applied, if it has
    /// any.
    fn applied_look_options(&self) -> Option<(String, String, victi_config::options::Schema)> {
        let l = self.look.lock().unwrap();
        let a = l.applied.as_ref()?;
        (!a.look.manifest.options.is_empty()).then(|| {
            (
                a.id().to_owned(),
                a.look.manifest.look.name.clone(),
                a.look.manifest.options.clone(),
            )
        })
    }

    /// The name of the shell look applied, if one is.
    fn shell_look_name(&self) -> Option<String> {
        let l = self.look.lock().unwrap();
        let a = l.applied.as_ref()?;
        (a.look.manifest.look.kind == victi_config::look::Kind::Shell).then(|| a.look.manifest.look.name.clone())
    }

    /// What the shell look applied has a control of its own for (its
    /// `[shell.owns]`): the settings interface says so on those rows.
    fn shell_look_owns(&self) -> std::collections::BTreeMap<String, String> {
        let l = self.look.lock().unwrap();
        l.applied
            .as_ref()
            .filter(|a| a.look.manifest.look.kind == victi_config::look::Kind::Shell)
            .and_then(|a| a.look.manifest.shell.as_ref())
            .map(|s| s.owns.clone())
            .unwrap_or_default()
    }

    /// A change of the settings asked by a shell look's own process is
    /// refused when its manifest does not say it changes them (`[shell]
    /// settings = true`, which `victi-look info` and the install dialog
    /// show): what a look does with VictiDE's settings is said before it is
    /// applied.
    fn settings_change_allowed(&self) -> Result<(), String> {
        let Some(token) = crate::control::caller_token() else {
            return Ok(());
        };
        let l = self.look.lock().unwrap();
        let Some(a) = l.applied.as_ref() else { return Ok(()) };
        let mine = a.shell.as_ref().is_some_and(|s| s.token == token);
        let says = a.look.manifest.shell.as_ref().is_some_and(|s| s.settings);
        if mine && !says {
            return Err(format!(
                "the look {} does not say it changes VictiDE's settings ([shell] settings in its look.toml)",
                a.look.manifest.look.name
            ));
        }
        Ok(())
    }

    /// `msg settings …` (all but `watch`, which the socket hands over).
    fn settings_order(&self, words: &[&str]) -> Result<String, String> {
        if matches!(
            words.first(),
            Some(&("set" | "take" | "reset" | "add" | "remove" | "move"))
        ) {
            self.settings_change_allowed()?;
        }
        match words {
            [] => self.open_settings(None).map(|()| String::new()),
            ["open"] => self.open_settings(None).map(|()| String::new()),
            ["open", page] => self.open_settings(Some(page)).map(|()| String::new()),
            ["set", "look", id] => {
                if self.look_trial_on() {
                    return Err("a look is being tried: wait until it is applied".into());
                }
                self.apply_look(id, look::From::Order)?;
                Ok(serde_json::to_string(&self.look_row()).unwrap_or_default())
            }
            ["reset", "look"] => self.settings_order(&["set", "look", "victi"]),
            ["get", "look"] => Ok(serde_json::to_string(&self.look_row()).unwrap_or_default()),
            _ => {
                let s = self.settings()?;
                s.set_look(
                    self.shell_look_name(),
                    self.shell_look_owns(),
                    self.applied_look_options(),
                    self.places.context(),
                );
                s.set_keys_dropped(self.plugins.keys_dropped());
                s.set_sampling_stopped(self.plugins.sampling_stopped().into_iter().collect());
                let out = s.answer(words)?;
                // A plugin's screen sampling turned on (or off) for the
                // session: nothing is written, the shell does it.
                if let ["set" | "reset", id, value @ ..] = words
                    && let Some(plugin) = id.strip_prefix("psample:")
                {
                    if words[0] == "reset" || matches!(value, ["on" | "true" | "yes" | "1"]) {
                        self.plugins.sampling_resume(plugin);
                    } else {
                        self.plugins.sampling_stop(plugin);
                    }
                }
                // A plugin's keys turned on: on for the session too, after
                // the panic combination.
                if let ["set" | "reset", id, value @ ..] = words
                    && let Some(plugin) = id.strip_prefix("pkeys:")
                    && (words[0] == "reset" || matches!(value, ["on" | "true" | "yes" | "1"]))
                {
                    self.plugins.keys_on(plugin);
                }
                // Appearance starts with the look.
                if let ["rows", page] = words
                    && victi_config::settings::catalog::Page::from_id(page)
                        == Some(victi_config::settings::catalog::Page::Appearance)
                    && let Ok(serde_json::Value::Array(mut rows)) = serde_json::from_str::<serde_json::Value>(&out)
                {
                    rows.insert(0, serde_json::to_value(self.look_row()).unwrap_or_default());
                    return Ok(serde_json::Value::Array(rows).to_string());
                }
                Ok(out)
            }
        }
    }

    /// The look's row of Appearance, its choices the looks there are.
    fn look_row(&self) -> victi_config::settings::iface::Row {
        let list = self
            .look_order(&crate::control::LookOrder::List)
            .ok()
            .and_then(|l| serde_json::from_str(&l).ok())
            .unwrap_or(serde_json::Value::Null);
        crate::settings::look_row(&list)
    }

    /// An order from `victi-shell msg`.
    pub fn answer(&self, words: &[&str]) -> Result<String, String> {
        if let Some(r) = self.look_answers(words) {
            return r;
        }
        if let ["plugin", rest @ ..] = words {
            if matches!(rest.first(), Some(&("enable" | "disable"))) {
                self.settings_change_allowed()?;
            }
            return self.plugins.order(rest, self.paths.config_dir.as_deref());
        }
        // The applied look's places (victi-config's arrange): `msg arrange`
        // says them; the person's changes go through `msg settings` rows
        // `arrange:PLACE`, `msg arrange reset` puts the look's back.
        match words {
            ["arrange"] | ["arrange", "status"] => return Ok(self.arrange_report()),
            ["arrange", "reset"] => return self.settings_order(&["reset", "arrange"]),
            ["arrange", ..] => {
                return Err(
                    "arrange: status, reset (changes: msg settings add|remove|move|reset arrange:PLACE)".into(),
                );
            }
            _ => {}
        }
        if let ["settings", sub, rest @ ..] = words
            && matches!(
                *sub,
                "pages" | "rows" | "get" | "set" | "take" | "reset" | "open" | "add" | "remove" | "move"
            )
        {
            let mut w = vec![*sub];
            w.extend_from_slice(rest);
            return self.settings_order(&w);
        }
        match crate::control::parse(words)? {
            crate::control::Order::Memory(trim) => Ok(self.memory(trim)),
            crate::control::Order::Look(o) => self.look_order(&o),
            crate::control::Order::Status => {
                type Seen = (String, bool, Arc<Pid>, Option<String>, String, bool);
                let seen: Vec<Seen> = {
                    let groups = self.groups.lock().unwrap();
                    let mut keys: Vec<&String> = groups.keys().collect();
                    keys.sort();
                    keys.into_iter()
                        .map(|k| {
                            let r = &groups[k];
                            (
                                k.clone(),
                                r.gave_up,
                                r.pid.clone(),
                                r.host.clone(),
                                r.say_name.clone(),
                                matches!(r.kind, Kind::Host(_)),
                            )
                        })
                        .collect()
                };
                // What each host says now (its groups ask only once a
                // minute), not under the groups' lock.
                let mut lists: HashMap<String, Option<String>> = HashMap::new();
                for (_, _, pid, host, _, _) in &seen {
                    if let Some(h) = host
                        && pid.get() != 0
                        && !lists.contains_key(h)
                    {
                        lists.insert(h.clone(), group::host_order(h, "list").ok());
                    }
                }
                // Each lock taken and let go here: the settings' guard
                // must not live through the whole expression below.
                let (lock_line, agent_on, config) = {
                    let settings = self.settings.lock().unwrap();
                    (
                        lock_status(&settings.0.lock),
                        settings.0.polkit.agent,
                        settings.0.clone(),
                    )
                };
                let locked = *self.locked.lock().unwrap();
                let polkit_line = self.polkit.lock().unwrap().status(agent_on, locked);
                let others = self.others.lock().unwrap().clone();
                let netagent_line = self.netagent.lock().unwrap().status(&config, &others, locked);
                Ok(seen
                    .into_iter()
                    .map(|(k, gave_up, pid, host, say_name, is_host)| {
                        let name = pid.name();
                        let state = if gave_up {
                            "given up".to_owned()
                        } else if pid.get() == 0 {
                            "starting".to_owned()
                        } else if let Some(host) = &host {
                            // A hosted scene: what its host says of it, and the host's pid.
                            let line = lists
                                .get(host)
                                .and_then(|l| group::list_line(l.as_deref()?, &say_name))
                                .map_or_else(|| pid.line(), str::to_owned);
                            let other = if !name.is_empty() && name != say_name {
                                format!(" · answers as {name}: another program has {say_name}")
                            } else {
                                String::new()
                            };
                            format!("{line} (in {host}, pid {}){other}", pid.get())
                        } else if is_host && name.is_empty() {
                            format!("pid {}, waiting for it to answer", pid.get())
                        } else if is_host {
                            format!("pid {} · answers as {name}", pid.get())
                        } else {
                            format!("pid {}", pid.get())
                        };
                        let faults = self.faults.status_words(&k, &say_name, is_host);
                        format!("{k}: {state}{}{faults}", pid.note())
                    })
                    .chain([lock_line, polkit_line, netagent_line])
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            crate::control::Order::Say(target, lines) => {
                self.note_launcher_at(&target, &lines);
                match self.deliver(&target, &lines) {
                    0 => Err(format!("nothing runs for {target:?}")),
                    _ => Ok(String::new()),
                }
            }
            crate::control::Order::Summon(target, lines) => {
                let lines = self.summon(lines);
                self.note_launcher_at(&target, &lines);
                match self.deliver(&target, &lines) {
                    0 => Err(format!("nothing runs for {target:?}")),
                    _ => Ok(String::new()),
                }
            }
            crate::control::Order::Wallpaper(order) => self.walls.order(&order),
            crate::control::Order::Screenshot(mode) => self.screenshot(mode),
            crate::control::Order::Session(action) if !self.session_offers(action) => Err(format!(
                "{} is not among the actions of [session] in shell.toml",
                action.word()
            )),
            crate::control::Order::Session(Power::Lock) => self.lock_now().map(|()| String::new()),
            crate::control::Order::Session(action) => {
                // What logind allows first: it is said before the order, in the same batch.
                self.refresh_session_info();
                match self.deliver(
                    &Target::SessionMenu,
                    &self.summon(vec![format!("emit ask {}", action.index())]),
                ) {
                    // A shell look that replaced the menu: its own power
                    // menu, where the person confirms it as that look asks
                    // (its `[shell.msg]` "session"), never nothing.
                    0 => self
                        .look_answers(&["session"])
                        .unwrap_or_else(|| Err("the session menu is not running".into())),
                    _ => Ok(String::new()),
                }
            }
            crate::control::Order::SessionNow(action) if !self.session_offers(action) => Err(format!(
                "{} is not among the actions of [session] in shell.toml",
                action.word()
            )),
            crate::control::Order::SessionNow(action) => self.session_now(action),
            crate::control::Order::SessionLocked => {
                self.session_locked();
                self.set_locked(true);
                Ok(String::new())
            }
            crate::control::Order::SessionUnlocked => {
                self.set_locked(false);
                Ok(String::new())
            }
            crate::control::Order::ClipboardClear => {
                self.clip_clear();
                Ok(String::new())
            }
            crate::control::Order::FilesStatus => Ok(self.files.status()),
            crate::control::Order::FilesRebuild => self.files.rebuild().map(|()| String::new()),
            crate::control::Order::Settings(page) => self.open_settings(page.as_deref()).map(|()| String::new()),
            crate::control::Order::Dock(order) => self.dock_order(order),
            crate::control::Order::NightLight(order) => self.night_order(order),
            crate::control::Order::Updates(order) => self.updates_order(order),
            crate::control::Order::Widgets(order) => self.widgets_order(order),
        }
    }

    // ── pending updates ─────────────────────────────────────────

    /// Rings the updates' thread: `now` looks at once (even with `check`
    /// off), else it reads the settings again.
    fn ring_updates(&self, now: bool) {
        if now {
            self.updates.lock().unwrap().now = true;
        }
        *self.updates_bell.0.lock().unwrap() += 1;
        self.updates_bell.1.notify_all();
    }

    /// Tells the bars what is known now.
    fn tell_updates(&self) {
        let lines = crate::updates::lines(&self.updates.lock().unwrap().view);
        self.updates_feed.set(lines);
        self.wake();
    }

    fn save_updates(&self) {
        let saved = self.updates.lock().unwrap().saved.clone();
        if let Some(path) = crate::updates::Saved::path()
            && let Err(e) = saved.store(&path)
        {
            eprintln!("victi-shell: updates: cannot keep {}: {e}", path.display());
        }
    }

    /// `msg updates …`, and the bar's "Update…" and "Later".
    fn updates_order(&self, order: crate::control::UpdatesOrder) -> Result<String, String> {
        use crate::control::UpdatesOrder as O;
        match order {
            O::Status => {
                let (enabled, interval) = {
                    let s = self.settings.lock().unwrap();
                    (s.0.updates.check, s.0.updates.interval)
                };
                let u = self.updates.lock().unwrap();
                let mut words = vec![if enabled {
                    format!("on, every {interval} h")
                } else {
                    "off ([updates] check = false)".to_owned()
                }];
                if let Some(n) = u.saved.count {
                    words.push(format!("{n} pending"));
                }
                if u.view.hidden && !u.view.packages.is_empty() {
                    words.push("put off until the list changes".into());
                }
                if !u.view.note.is_empty() {
                    words.push(u.view.note.clone());
                }
                if let Some(t) = &u.trouble {
                    words.push(t.clone());
                }
                Ok(format!("updates: {}", words.join(" · ")))
            }
            O::Check => {
                self.ring_updates(true);
                Ok("counting the updates".into())
            }
            O::Later => {
                {
                    let mut u = self.updates.lock().unwrap();
                    u.saved.later = Some(crate::updates::signature(&u.view.packages));
                    u.view.hidden = true;
                }
                self.save_updates();
                self.tell_updates();
                Ok(String::new())
            }
            O::Run => {
                let action = self.settings.lock().unwrap().0.updates.action.clone();
                if crate::updates::as_root(&action) {
                    return Err(format!(
                        "[updates] action starts {} as root, which the shell never does: name a terminal (victi-shell terminal -- victi-shell hold -- sudo pacman -Syu)",
                        action[0]
                    ));
                }
                let me = self.me.clone();
                // Once it ends (the terminal closed), the count is taken again.
                exec::spawn_watched(&action, move |_, _| {
                    if let Some(shell) = me.upgrade() {
                        shell.ring_updates(true);
                    }
                })
                .map_err(|e| format!("{}: {e}", action[0]))?;
                Ok(String::new())
            }
        }
    }

    /// The thread that counts the updates: once at start when the last
    /// look is older than `interval` (a minute after the start, not in the
    /// middle of a login), then every `interval` hours; at once when asked.
    /// Asleep in between: a wait on its bell until the next one is due.
    pub fn start_updates(&self) {
        // What was known when the session ended, shown at once.
        if let Some(path) = crate::updates::Saved::path() {
            let saved = crate::updates::Saved::load(&path);
            let mut u = self.updates.lock().unwrap();
            u.view.packages = saved.packages.clone();
            u.view.hidden = saved.later.as_deref() == Some(&crate::updates::signature(&saved.packages));
            u.saved = saved;
        }
        if !self.settings.lock().unwrap().0.updates.check {
            self.updates.lock().unwrap().view.hidden = true;
        }
        self.tell_updates();
        let Some(me) = self.me.upgrade() else { return };
        let started = std::time::Instant::now();
        let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
            let settle = Duration::from_secs(
                std::env::var("VICTI_UPDATES_SETTLE")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(60),
            );
            let mut retry_at: Option<std::time::Instant> = None;
            loop {
                if me.stop.is_set() {
                    return;
                }
                let config = me.settings.lock().unwrap().0.updates.clone();
                let asked = std::mem::take(&mut me.updates.lock().unwrap().now);
                let seen = *me.updates_bell.0.lock().unwrap();
                let wait = if asked {
                    Duration::ZERO
                } else if !config.check {
                    // Off: the count is not shown, and nothing runs.
                    let changed = {
                        let mut u = me.updates.lock().unwrap();
                        !std::mem::replace(&mut u.view.hidden, true)
                    };
                    if changed {
                        me.tell_updates();
                    }
                    Duration::MAX
                } else {
                    // On: what was counted shows, unless it was put off.
                    let changed = {
                        let mut u = me.updates.lock().unwrap();
                        let hidden = u.saved.later.as_deref() == Some(&crate::updates::signature(&u.view.packages));
                        std::mem::replace(&mut u.view.hidden, hidden) != hidden
                    };
                    if changed {
                        me.tell_updates();
                    }
                    let due = me
                        .updates
                        .lock()
                        .unwrap()
                        .saved
                        .due_in(config.interval, std::time::SystemTime::now());
                    let mut wait = due.max(settle.saturating_sub(started.elapsed()));
                    if let Some(at) = retry_at {
                        wait = wait.max(at.saturating_duration_since(std::time::Instant::now()));
                    }
                    wait
                };
                if !wait.is_zero() {
                    let bell = me.updates_bell.0.lock().unwrap();
                    let timeout = wait.min(Duration::from_secs(24 * 3600));
                    let _ = me.updates_bell.1.wait_timeout_while(bell, timeout, |n| *n == seen);
                    continue;
                }
                retry_at = None;
                // Never on a metered connection or a low battery.
                let battery = crate::updates::battery_now(Path::new("/sys/class/power_supply"));
                if let Some(why) = crate::updates::held_back(crate::updates::metered_now(), battery) {
                    crate::debug!("updates: not counted now: {why}");
                    let mut u = me.updates.lock().unwrap();
                    u.trouble = Some(format!("not counted: {why}"));
                    if u.view.note.is_empty() {
                        u.view.note = format!("Not counted: {why}");
                    }
                    drop(u);
                    me.tell_updates();
                    retry_at = Some(std::time::Instant::now() + crate::updates::RETRY);
                    continue;
                }
                let found = crate::updates::look(&config);
                let now = std::time::SystemTime::now();
                match found {
                    Ok(packages) => {
                        let tell = {
                            let mut u = me.updates.lock().unwrap();
                            let tell = crate::updates::tells(u.saved.count, packages.len());
                            let sig = crate::updates::signature(&packages);
                            u.view.hidden = !config.check || u.saved.later.as_deref() == Some(&sig);
                            if packages.is_empty() {
                                u.saved.later = None;
                            }
                            u.view.note = crate::updates::checked_note(now);
                            u.view.packages = packages.clone();
                            u.saved.count = Some(packages.len());
                            u.saved.checked = now.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs());
                            u.saved.packages = packages.clone();
                            u.checked = Some(now);
                            u.trouble = None;
                            tell
                        };
                        me.save_updates();
                        me.tell_updates();
                        if tell {
                            me.notify_updates(packages.len());
                        }
                    }
                    Err(e) => {
                        eprintln!("victi-shell: updates: not counted: {e}");
                        let mut u = me.updates.lock().unwrap();
                        u.trouble = Some(format!("not counted: {e}"));
                        u.view.note = "Not counted: see the session's log".into();
                        drop(u);
                        me.tell_updates();
                        retry_at = Some(std::time::Instant::now() + crate::updates::RETRY);
                    }
                }
            }
        });
    }

    /// Updates came after the system was up to date: said once.
    fn notify_updates(&self, n: usize) {
        let Some(notifier) = self.notifier() else { return };
        let me = self.me.clone();
        let words = if n == 1 {
            "1 update is ready".to_owned()
        } else {
            format!("{n} updates are ready")
        };
        let _ = notifier.send(
            "Updates",
            &words,
            "The bar's arrow lists them. Update… opens a terminal that installs them.",
            "system-software-update",
            None,
            &[("update", "Update…"), ("later", "Later")],
            Box::new(move |key| {
                let Some(shell) = me.upgrade() else { return };
                let order = match key {
                    "update" => crate::control::UpdatesOrder::Run,
                    "later" => crate::control::UpdatesOrder::Later,
                    _ => return,
                };
                if let Err(e) = shell.updates_order(order) {
                    eprintln!("victi-shell: updates: {e}");
                }
            }),
        );
    }

    // ── Settings ────────────────────────────────────────────────

    /// Starts `victi-settings` (on a page), loose from the shell; one that
    /// is open already shows the page instead (victi-settings hands over
    /// itself). Missing, or failing as it starts, it is said in the log and
    /// in a notification; the shell goes on.
    fn open_settings(&self, page: Option<&str>) -> Result<(), String> {
        let words = settings_command(page);
        let me = self.me.clone();
        let started = exec::spawn_watched(&words, move |status, took| {
            // Gone at once with an error: it did not open (a page it does
            // not know, no display, …); its own words are in the log above.
            if !status.success()
                && took < Duration::from_secs(5)
                && let Some(shell) = me.upgrade()
            {
                let why = format!("{SETTINGS} stopped at once ({status}); the shell's log says why");
                eprintln!("victi-shell: {why}");
                shell.notify_settings(&why);
            }
        });
        match started {
            Ok(_) => {
                eprintln!("victi-shell: started {}", words.join(" "));
                Ok(())
            }
            Err(e) => {
                let why = if e.kind() == std::io::ErrorKind::NotFound {
                    format!("{SETTINGS} is not installed (not found on PATH)")
                } else {
                    format!("cannot start {SETTINGS}: {e}")
                };
                eprintln!("victi-shell: {why}");
                self.notify_settings(&why);
                Err(why)
            }
        }
    }

    fn notify_settings(&self, why: &str) {
        if let Some(n) = self.notifier()
            && let Err(e) = n.send(
                "Settings",
                "Settings could not be opened",
                why,
                "dialog-error",
                None,
                &[],
                Box::new(|_| {}),
            )
        {
            eprintln!("victi-shell: {e}");
        }
    }

    // ── the on-screen display ───────────────────────────────────

    /// What metator says of the keyboard (`None`: nothing, or metator is not
    /// there): the bars' layout label and Caps Lock, and the on-screen
    /// display when the active layout, Caps Lock or Num Lock changed since it
    /// last said.
    fn keyboard_changed(&self, now: Option<&Keyboard>) {
        let mut seen = self.keyboard.lock().unwrap();
        if seen.as_ref() == now {
            return;
        }
        self.keyboard_feed.set(keyboard_lines(now));
        let mut lines = osd_layout_lines(seen.as_ref(), now);
        lines.extend(osd_lock_lines(seen.as_ref(), now));
        *seen = now.cloned();
        drop(seen);
        if !lines.is_empty() {
            self.deliver(&Target::Osd, &lines);
        }
    }

    // ── the session menu ────────────────────────────────────────

    fn lock_now(&self) -> Result<(), String> {
        self.session_locked();
        let command = self.settings.lock().unwrap().0.session.lock_command.clone();
        power::lock(&command)
    }

    /// Whether `[session] actions` lists the action.
    fn session_offers(&self, action: Power) -> bool {
        let what = match action {
            Power::Lock => SessionAction::Lock,
            Power::Logout => SessionAction::Logout,
            Power::Suspend => SessionAction::Suspend,
            Power::Hibernate => SessionAction::Hibernate,
            Power::Reboot => SessionAction::Reboot,
            Power::Poweroff => SessionAction::Poweroff,
        };
        self.settings.lock().unwrap().0.session.offers(what)
    }

    /// What the session menu is told: what logind allows and the settings
    /// offer, who inhibits.
    fn refresh_session_info(&self) {
        let (abilities, inhibitors) = power::query();
        let (abilities, can_logout) = power::offered(abilities, power::launcher_pid().is_some(), |a| {
            self.settings.lock().unwrap().0.session.offers(a)
        });
        self.session_info.set(power::lines(&abilities, &inhibitors, can_logout));
    }

    /// The session is locking: the clipboard history goes, unless told to stay.
    pub fn session_locked(&self) {
        if self.history.lock().unwrap().limits.clear_on_lock {
            self.clip_clear();
        }
    }

    /// Whether the session is locked, for the polkit dialog: only what
    /// victi-lock says (the compositor confirmed the lock, or the unlock),
    /// never a lock merely asked for.
    pub fn set_locked(&self, locked: bool) {
        let was = std::mem::replace(&mut *self.locked.lock().unwrap(), locked);
        if was != locked {
            crate::debug!("the session is {}", if locked { "locked" } else { "unlocked" });
        }
        self.lock_feed.set(crate::polkit::lock_lines(locked));
        // Nothing of the screen reaches a plugin while locked.
        self.plugins.set_locked(locked);
    }

    /// At start: logind's word on whether the session is locked (a shell
    /// started again while it is), on a thread of its own.
    pub fn learn_lock(&self) {
        let Some(me) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            if crate::polkit::logind_says_locked() == Some(true) {
                me.set_locked(true);
            }
        });
    }

    /// What the polkit dialog said of itself (`fact agent.ready`, `fact agent.held`).
    fn polkit_said(&self, line: &str) {
        let heard = self.polkit.lock().unwrap().heard(line);
        match heard {
            crate::polkit::Heard::Nothing => {}
            crate::polkit::Heard::Say(what) => eprintln!("victi-shell: {what}"),
            crate::polkit::Heard::CheckLock => {
                // A request waits behind the lock the shell believes in:
                // logind says whether it is real (victi-lock keeps
                // LockedHint), so a lost `session unlocked` never keeps it
                // waiting for good.
                let Some(me) = self.me.upgrade() else { return };
                std::thread::spawn(move || {
                    if crate::polkit::logind_says_locked() == Some(false) && *me.locked.lock().unwrap() {
                        eprintln!(
                            "victi-shell: polkit: logind says the session is not locked; the request waiting for the unlock is shown"
                        );
                        me.set_locked(false);
                    }
                });
            }
        }
    }

    /// `session ACTION now`: what a surface that asked already (a shell
    /// look's power menu, held to confirm) has the session do, as the
    /// menu's "do" does it, without a second question: log out through the
    /// launcher, the rest through logind (interactive: its polkit questions
    /// are VictiDE's dialog's). An inhibitor in the way is said in the log
    /// and left to logind's rules, as the menu's "anyway" leaves it. The
    /// answer waits for logind a few seconds: past them (a password being
    /// asked) it says the action was asked, and the outcome goes to the log.
    fn session_now(&self, action: Power) -> Result<String, String> {
        if action == Power::Lock {
            return self.lock_now().map(|()| String::new());
        }
        if matches!(
            action,
            Power::Suspend | Power::Hibernate | Power::Reboot | Power::Poweroff
        ) {
            let (_, inhibitors) = power::query();
            for i in inhibitors.iter().filter(|i| i.blocks(action)) {
                eprintln!(
                    "victi-shell: session: {} asked past an inhibitor: {} ({}); logind decides",
                    action.word(),
                    if i.who.is_empty() { "a program" } else { &i.who },
                    i.why
                );
            }
        }
        if matches!(action, Power::Suspend | Power::Hibernate) {
            self.session_locked();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let done = match action {
                Power::Logout => power::logout(),
                other => power::logind(other),
            };
            match &done {
                Ok(()) => eprintln!("victi-shell: session: {} asked for (now)", action.word()),
                Err(e) => eprintln!("victi-shell: session: {} (now): {e}", action.word()),
            }
            let _ = tx.send(done);
        });
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(done) => done.map(|()| String::new()),
            Err(_) => Ok(format!("{} asked; the system is still answering", action.word())),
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
            ["refresh"] => self.refresh_session_info(),
            // The menu's Settings tile: the menu closes once it started.
            ["settings"] => match self.open_settings(None) {
                Ok(()) => tell(vec!["emit done".into()]),
                Err(e) => tell(vec![
                    format!("text session.error {}", say::one_line(&e)),
                    "emit failed".into(),
                ]),
            },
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
                if !self.session_offers(action) {
                    tell(vec![
                        format!(
                            "text session.error {} is not among the actions of [session] in shell.toml",
                            action.word()
                        ),
                        "emit failed".into(),
                    ]);
                    return;
                }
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
        let (focus_window, geoms) = {
            let wm = self.wm.lock().unwrap();
            match &wm.state {
                Some(s) => (
                    s.focus.as_ref().map(|f| screenshot::Focused {
                        window: f.window.clone(),
                        app_id: f.app_id.clone(),
                        title: f.title.clone(),
                    }),
                    s.windows.clone(),
                ),
                None => (None, Vec::new()),
            }
        };
        // Where the person is (the pointer's output, as the launcher): the
        // whole of it at once, or the tool shown there first.
        let output = screenshot::shot_output(self.state_now().as_ref());
        if mode == ShotMode::Output {
            let img = Shots::output_now(output.as_deref())?;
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
        let lines = self.shots.begin(mode, output.as_deref(), focus_window, geoms)?;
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
        let config = self.settings.lock().unwrap().0.screenshot.clone();
        let dir = screenshot::folder(&config.folder)?;
        // SAFETY: time(2) with a null pointer only returns the time.
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        let path = screenshot::free_path(&dir, &screenshot::file_name(&config.file_name, now));
        crate::picture::write_whole(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
        if config.copy {
            self.copy(ClipKind::Picture(img.width, img.height), "image/png", png);
        }
        let shown = path.display().to_string();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !config.notify {
            return Ok(path);
        }
        if let Some(n) = self.notifier() {
            let me = self.me.clone();
            let p = shown.clone();
            let copied = if config.copy { " · copied to the clipboard" } else { "" };
            let sent = n.send(
                "Screenshot",
                "Screenshot saved",
                &format!("{name} · {} × {}{copied}", img.width, img.height),
                "applets-screenshooter",
                Some(&shown),
                &[("default", "Open"), ("open", "Open"), ("copy-path", "Copy path")],
                Box::new(move |key| {
                    let Some(shell) = me.upgrade() else { return };
                    match key {
                        "default" | "open" => {
                            // The image viewer chosen (mimeapps.list).
                            if let Err(e) = exec::spawn_detached(&exec::open_words(&p)) {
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
            let _ = n.send(
                "Screenshot",
                "Screenshot not taken",
                e,
                "dialog-error",
                None,
                &[],
                Box::new(|_| {}),
            );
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

    /// A selection somebody made (of generation `generation`), read by the watch.
    fn keep_copied(&self, generation: u64, mime: &str, bytes: Vec<u8>) {
        let kind = if mime.starts_with("image/") {
            match Image::decode(&bytes) {
                Ok(img) => ClipKind::Picture(img.width, img.height),
                Err(_) => return self.clip_read(generation, None),
            }
        } else {
            ClipKind::Text
        };
        let id = self.remember(kind, mime, bytes);
        self.clip_read(generation, id);
    }

    /// The selection of generation `generation` was read and kept as `id` (or not
    /// kept): if its owner has gone meanwhile, it goes back now.
    fn clip_read(&self, generation: u64, id: Option<u64>) {
        let restore = self.clip_keeper.lock().unwrap().read(generation, id);
        if let Some((since, id)) = restore {
            self.restore_entry(since, id);
        }
    }

    /// Entry `id` back on the clipboard, empty since `since`, if it still is.
    fn restore_entry(&self, since: u64, id: u64) {
        let entry = self.history.lock().unwrap().get(id).cloned();
        let (Some(e), Some(w)) = (entry, self.watch.lock().unwrap().clone()) else {
            return;
        };
        w.restore(
            since,
            Content {
                types: e.types(),
                bytes: e.bytes.clone(),
            },
        );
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
                    self.clip_changed();
                }
            }
            ["clear"] => self.clip_clear(),
            _ => eprintln!("victi-shell: the clipboard asked for something unknown: {request}"),
        }
    }

    // ── the player ──────────────────────────────────────────────

    /// The player's request, "SEQ lyrics JSON" (player/player.luau): the
    /// lyrics of what plays, fetched only while `[player] lyrics` is on; off,
    /// the player is told so and nothing goes out.
    pub fn player_request(&self, request: &str) {
        let mut words = request.splitn(3, ' ').skip(1);
        match (words.next(), words.next()) {
            (Some("lyrics"), Some(question)) => {
                let Some(track) = crate::lyrics::Track::from_json(question) else {
                    eprintln!("victi-shell: the player asked for lyrics without a title: {question}");
                    return;
                };
                if !self.settings.lock().unwrap().0.player.lyrics {
                    crate::debug!("player: lyrics asked for while [player] lyrics is off: not fetched");
                    let off = crate::lyrics::off_json(&track.key());
                    self.deliver(&Target::Player, &[format!("text lyrics.data {off}")]);
                    return;
                }
                let me = self.me.clone();
                let lyrics = self.lyrics.get_or_init(|| {
                    crate::lyrics::Lyrics::new(move |answer| {
                        if let Some(shell) = me.upgrade() {
                            // Turned off while it was being fetched: not shown.
                            if shell.settings.lock().unwrap().0.player.lyrics {
                                shell.deliver(&Target::Player, &[format!("text lyrics.data {answer}")]);
                            }
                        }
                    })
                });
                lyrics.ask(track);
            }
            _ => eprintln!("victi-shell: the player asked for something unknown: {request}"),
        }
    }

    // ── the dock ────────────────────────────────────────────────

    /// A fact a dock says of itself: its size at rest (`dock.box_w`,
    /// `dock.box_h`), against which windows are found to cover it.
    fn dock_said(&self, output: &str, line: &str) {
        let mut wm = self.wm.lock().unwrap();
        let mut size = wm.dock_boxes.get(output).copied().unwrap_or((0.0, 0.0));
        if let Some(v) = say::fact_value(line, "dock.box_w").and_then(|v| v.parse::<f64>().ok()) {
            size.0 = v;
        } else if let Some(v) = say::fact_value(line, "dock.box_h").and_then(|v| v.parse::<f64>().ok()) {
            size.1 = v;
        } else {
            return;
        }
        wm.dock_boxes.insert(output.to_owned(), size);
        if let Some(s) = wm.state.clone() {
            let lines = Shell::dock_lines(&s, output, &wm.seen, Some(size));
            if let Some(feed) = wm.dock_feeds.get(output) {
                feed.set(lines);
            }
        }
    }

    /// `memory [trim]`: the supervisor's own malloc counts, first (as ever);
    /// with `trim`, each host and metator are told `memory trim` too, and
    /// say what they hold after, a line each (`ROLE: …`, `metator: …`).
    /// limen takes `memory trim` only on its debug socket, which a session
    /// does not open: not asked.
    fn memory(&self, trim: bool) -> String {
        let mut out = crate::memory::counts(trim);
        if !trim {
            return out;
        }
        let roles: Vec<String> = {
            let groups = self.groups.lock().unwrap();
            let mut roles: Vec<String> = groups
                .values()
                .filter_map(|r| match &r.kind {
                    Kind::Host(role) if r.pid.get() != 0 => Some(role.clone()),
                    _ => None,
                })
                .collect();
            roles.sort();
            roles
        };
        for role in roles {
            let said = group::host_order(&role, "memory trim").unwrap_or_else(|e| format!("not asked: {e}"));
            out.push_str(&format!("\n{role}: {}", say::one_line(&said)));
        }
        if let Some(path) = metator::socket_path() {
            let said = match metator::request(&path, "memory trim") {
                Ok(v) => format!(
                    "the scenes hold {} bytes on the card",
                    v["gpu"]["ours_total"].as_u64().unwrap_or(0)
                ),
                Err(e) => format!("not asked: {e}"),
            };
            out.push_str(&format!("\nmetator: {said}"));
        }
        out
    }

    /// Sends metator `action WORDS…`.
    fn wm_act(&self, words: &[String]) -> Result<(), String> {
        let path = metator::socket_path().ok_or("no metator socket")?;
        metator::send_action(&path, words).map_err(|e| {
            if metator::unknown_action(&e) {
                format!(
                    "metator does not know `{}` (it needs a metator with focus-window, close-window and minimize-window ID)",
                    words.join(" ")
                )
            } else {
                format!("metator: action {}: {e}", words.join(" "))
            }
        })
    }

    fn wm_state(&self) -> Option<State> {
        self.wm.lock().unwrap().state.clone()
    }

    /// Tells one output's dock something.
    fn tell_dock(&self, output: Option<&str>, lines: &[String]) {
        self.deliver(&Target::Dock(output.map(str::to_owned)), lines);
    }

    /// A dock's request, "SEQ WORDS…" (dock/dock.luau).
    pub fn dock_request(&self, output: Option<&str>, request: &str) {
        let words: Vec<String> = request.split_whitespace().skip(1).map(str::to_owned).collect();
        let Some(me) = self.me.upgrade() else { return };
        let output = output.map(str::to_owned);
        // metator, files and the session bus: never on the follower's thread.
        std::thread::spawn(move || {
            if let Err(e) = me.dock_act(output.as_deref(), &words) {
                eprintln!("victi-shell: dock: {}: {e}", words.join(" "));
            }
        });
    }

    fn dock_act(&self, output: Option<&str>, words: &[String]) -> Result<(), String> {
        use crate::dock::{self, Pin};
        let w: Vec<&str> = words.iter().map(String::as_str).collect();
        let here = output.unwrap_or("");
        let opt = |s: &str| (s != "-" && !s.is_empty()).then(|| s.to_owned());
        match w.as_slice() {
            ["activate", apps] => {
                let state = self.wm_state().ok_or("no window manager")?;
                let apps = dock::app_ids(apps);
                let target = dock::window_to_focus(&state, here, &apps, &mut self.wm.lock().unwrap().cycle)
                    .ok_or("none of its windows is here")?;
                self.focus_window(&state, &target)
            }
            ["window", id] => {
                let state = self.wm_state().ok_or("no window manager")?;
                if !state.windows.iter().any(|x| x.window == *id) {
                    return Err(format!("no window {id}"));
                }
                self.focus_window(&state, id)
            }
            ["launch"] => match output {
                // A program started from this dock opens on this output.
                Some(o) => self.wm_act(&["focus-output".into(), o.to_owned()]),
                None => Ok(()),
            },
            ["launcher"] => {
                let lines = crate::control::here_lines(output, "open");
                self.note_launcher_at(&Target::Launcher, &lines);
                self.deliver(&Target::Launcher, &lines);
                Ok(())
            }
            ["pin", id] => self.pin(Pin::Add((*id).to_owned(), None)),
            ["pin", id, at] => self.pin(Pin::Add((*id).to_owned(), at.parse().ok())),
            ["unpin", id] => self.pin(Pin::Remove((*id).to_owned())),
            ["move", id, at] => self.pin(Pin::Move(
                (*id).to_owned(),
                at.parse().map_err(|_| "a place is a number")?,
            )),
            ["menu", apps, desktop] => {
                let state = self.wm_state();
                let apps = dock::app_ids(apps);
                let wins = state
                    .as_ref()
                    .map_or_else(|| "[]".to_owned(), |s| dock::menu_windows(s, here, &apps));
                let auto = match (opt(desktop), dock::Dirs::from_env()) {
                    (Some(d), Some(dirs)) => match dock::autostart(&dirs, &d) {
                        Some(true) => 1,
                        Some(false) => 0,
                        None => -1,
                    },
                    _ => -1,
                };
                self.tell_dock(
                    output,
                    &[
                        format!("text dock.menu_wins {}", say::one_line(&wins)),
                        format!("fact dock.auto {auto}"),
                        "emit menu_ready".into(),
                    ],
                );
                Ok(())
            }
            ["autostart", id, v @ ("on" | "off")] => {
                let dirs = dock::Dirs::from_env().ok_or("no home folder")?;
                let r = dock::set_autostart(&dirs, id, *v == "on");
                let auto = match dock::autostart(&dirs, id) {
                    Some(true) => 1,
                    Some(false) => 0,
                    None => -1,
                };
                self.tell_dock(output, &[format!("fact dock.auto {auto}")]);
                r
            }
            ["show", apps, name @ ..] => self.show_all(output, apps, &name.join(" ")),
            ["minimize", apps] => {
                let state = self.wm_state().ok_or("no window manager")?;
                for win in dock::windows_of(&state, here, &dock::app_ids(apps)) {
                    if !win.minimized {
                        self.wm_act(&["minimize-window".into(), win.window.clone()])?;
                    }
                }
                Ok(())
            }
            ["quit", apps, desktop] => self.quit_program(&dock::app_ids(apps), opt(desktop).as_deref()),
            ["icons", names @ ..] => {
                let missing = self.missing_icons(names);
                self.tell_dock(
                    output,
                    &[
                        format!("text dock.noicons {}", serde_json::Value::from(missing)),
                        "emit icons_checked".into(),
                    ],
                );
                Ok(())
            }
            _ => Err("not a request of the dock's".into()),
        }
    }

    /// Show All Windows: metator's overview of the program's windows on this
    /// output (every app id the dock's item stands for, `apps` split by
    /// commas), from every workspace, named after it. With one window
    /// metator focuses it instead; with none (they closed meanwhile)
    /// nothing happens.
    fn show_all(&self, output: Option<&str>, apps: &str, name: &str) -> Result<(), String> {
        let mut words: Vec<String> = vec!["overview".into()];
        for app in apps.split(',').filter(|a| !a.is_empty()) {
            words.extend(["--app".to_owned(), app.to_owned()]);
        }
        if words.len() == 1 {
            return Err("no program named".into());
        }
        if let Some(o) = output {
            words.extend(["--output".to_owned(), o.to_owned()]);
        }
        if !name.is_empty() {
            words.extend(["--name".to_owned(), name.to_owned()]);
        }
        let path = metator::socket_path().ok_or("no metator socket")?;
        let reply = metator::send_action_reply(&path, &words).map_err(|e| {
            if metator::unknown_action(&e) {
                format!("metator cannot show one program's windows (it needs `action overview --app`): {e}")
            } else {
                format!("metator: action {}: {e}", words.join(" "))
            }
        })?;
        // Said in the log, one line a use (the e2e checks read the count).
        match reply["overview"].as_str() {
            Some("open") => eprintln!(
                "victi-shell: dock: the overview of {apps}: {} windows",
                reply["windows"]
            ),
            Some("focused") => eprintln!("victi-shell: dock: {apps} has one window here: focused"),
            Some("none") => eprintln!("victi-shell: dock: {apps} has no windows here any more"),
            _ => return Err(format!("metator's reply is not an overview's: {reply}")),
        }
        Ok(())
    }

    /// Which of these icons are not there (remembered: the dock asks again
    /// whenever it learns new names; the answer is every missing one asked
    /// about so far).
    fn missing_icons(&self, names: &[&str]) -> Vec<String> {
        let dirs = crate::dock::data_dirs();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut known = self.icons.lock().unwrap();
        for n in names {
            if !known.contains_key(*n) {
                let found = crate::dock::icon_found(n, &dirs, home.as_deref());
                known.insert((*n).to_owned(), found);
            }
        }
        let mut out: Vec<String> = known.iter().filter(|(_, f)| !**f).map(|(n, _)| n.clone()).collect();
        out.sort();
        out
    }

    /// Focuses a window; a metator without `focus-window ID` gets its
    /// workspace shown on its output instead.
    fn focus_window(&self, state: &State, id: &str) -> Result<(), String> {
        match self.wm_act(&["focus-window".into(), id.to_owned()]) {
            Ok(()) => Ok(()),
            Err(e) => {
                let w = state.windows.iter().find(|w| w.window == id).ok_or(e.clone())?;
                let ws = state
                    .outputs
                    .iter()
                    .find(|o| o.name == w.output)
                    .and_then(|o| o.workspaces.iter().find(|k| Some(k.id) == w.workspace_id))
                    .map(|k| k.index)
                    .ok_or(e.clone())?;
                eprintln!("victi-shell: dock: {e}; showing its workspace instead");
                self.wm_act(&["focus-workspace".into(), ws.to_string(), w.output.clone()])
            }
        }
    }

    /// Changes `[dock] pinned` in shell.toml; the watcher brings it back as
    /// any edit of the file.
    fn pin(&self, change: crate::dock::Pin) -> Result<(), String> {
        let dir = self.paths.config_dir.clone().ok_or("no settings folder")?;
        let list = crate::dock::edit_pinned(&dir, &change)?;
        eprintln!("victi-shell: dock: [dock] pinned is now {list:?}");
        // Applied at once too, so a second change right after builds on it.
        let mut settings = self.settings.lock().unwrap();
        settings.0.dock.pinned = list;
        let lines = facts::dock_lines(&settings.0.dock);
        drop(settings);
        self.dock_settings.set(lines);
        Ok(())
    }

    /// Quits a program: finds which processes are the program (`quit`:
    /// its windows' clients, also an X11 window's, through the X server, and
    /// a Flatpak's sandbox; its tray items' owners; the rest of its session
    /// or its descendants), asks every window of it to close (every output
    /// and workspace), waits for them to go, and only then, if the program
    /// is still there (one that stays in the tray), ends it with SIGTERM:
    /// first its own processes, then, once they have ended or after a
    /// while, what is left of it. A window still open after the wait (a
    /// program asking to save first), or open again, stops it there:
    /// nothing (more) is signalled. Never SIGKILL. `apps`: the program's
    /// app ids (one dock item may stand for several, the first named in
    /// the log).
    fn quit_program(&self, apps: &[&str], desktop: Option<&str>) -> Result<(), String> {
        use crate::quit::{self, Plan};
        let app = *apps.first().ok_or("no program named")?;
        let state = self.wm_state().ok_or("no window manager")?;
        let windows: Vec<(String, Option<u32>)> = state
            .windows
            .iter()
            .filter(|w| apps.contains(&w.app_id.as_str()))
            .map(|w| (w.window.clone(), w.pid))
            .collect();
        if windows.is_empty() {
            return Err(format!("{} has no windows", apps.join(",")));
        }
        let procs = quit::ProcFs::default();
        let guard = quit::Guard::here();
        // Recorded before anything closes: the pids and when they started,
        // so a pid that comes round to another process is never signalled.
        let facts = self.quit_facts(&state, apps, desktop, &procs);
        let plan = Plan::make(&facts, &procs, &guard);
        for note in &plan.notes {
            eprintln!("victi-shell: dock: quit {app}: {note}");
        }
        if !facts.x11.is_empty() {
            let x: Vec<String> = facts
                .x11
                .iter()
                .map(|w| match w.pid {
                    Some(p) => format!("{:#x} pid {p} by {}", w.id, w.how),
                    None => format!("{:#x} no pid", w.id),
                })
                .collect();
            eprintln!("victi-shell: dock: quit {app}: its X11 windows: {}", x.join(", "));
        }
        for (id, _) in &windows {
            self.wm_act(&["close-window".into(), id.clone()])?;
        }
        // Up to five seconds for the windows to go.
        let ids: Vec<&str> = windows.iter().map(|(id, _)| id.as_str()).collect();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let left = loop {
            let left = self.wm_state().map_or(0, |s| {
                s.windows.iter().filter(|w| ids.contains(&w.window.as_str())).count()
            });
            if left == 0 || std::time::Instant::now() >= deadline || self.stop.is_set() {
                break left;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        if left > 0 {
            eprintln!(
                "victi-shell: dock: quit {app}: {left} window(s) still open (perhaps asking to save): its processes are left alone"
            );
            return Ok(());
        }
        let window_open = || {
            self.wm_state()
                .is_some_and(|s| s.windows.iter().any(|w| apps.contains(&w.app_id.as_str())))
        };
        let term = |p: &quit::Proc, signalled: &mut Vec<quit::Proc>| {
            if !quit::still_same(&procs, p) || signalled.contains(p) {
                return;
            }
            match quit::may_signal(&procs, p, &guard) {
                Ok(()) => {
                    // SAFETY: kill(2) with a pid checked above (same start
                    // time and owner, allowed) and SIGTERM.
                    let r = unsafe { libc::kill(p.pid as libc::pid_t, libc::SIGTERM) };
                    if r == 0 {
                        eprintln!("victi-shell: dock: quit {app}: SIGTERM to {} ({})", p.pid, p.comm);
                        signalled.push(p.clone());
                    }
                }
                Err(why) => eprintln!("victi-shell: dock: quit {app}: {why}"),
            }
        };
        let wait = |what: &[quit::Proc], secs: u64| {
            let deadline = std::time::Instant::now() + Duration::from_secs(secs);
            while what.iter().any(|p| quit::still_same(&procs, p))
                && std::time::Instant::now() < deadline
                && !self.stop.is_set()
            {
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        // Its own processes first, and time to end the rest themselves.
        let mut signalled: Vec<quit::Proc> = Vec::new();
        for p in &plan.first {
            term(p, &mut signalled);
        }
        wait(&signalled, 8);
        if window_open() {
            eprintln!("victi-shell: dock: quit {app}: a window of it is open again: the rest is left alone");
            return Ok(());
        }
        // Then what is left of it.
        let rest: Vec<quit::Proc> = plan
            .members(&procs, &guard)
            .into_iter()
            .filter(|p| !signalled.contains(p))
            .collect();
        for p in &rest {
            term(p, &mut signalled);
        }
        wait(&plan.members(&procs, &guard), 3);
        let still: Vec<String> = plan
            .members(&procs, &guard)
            .iter()
            .map(|p| format!("{} ({})", p.pid, p.comm))
            .collect();
        if !still.is_empty() {
            eprintln!(
                "victi-shell: dock: quit {app}: still running after SIGTERM (not killed): {}",
                still.join(", ")
            );
        }
        Ok(())
    }

    /// What `quit_program` needs to know of a program before its windows
    /// close: its windows' pids, its X11 windows' clients, its tray items,
    /// the other programs' clients, the Flatpak instances.
    fn quit_facts(
        &self,
        state: &State,
        apps: &[&str],
        desktop: Option<&str>,
        procs: &dyn crate::quit::Procs,
    ) -> crate::quit::Facts {
        use crate::quit::{self, Facts, Names};
        let app = apps.first().copied().unwrap_or("");
        let entry = desktop
            .zip(crate::dock::Dirs::from_env())
            .and_then(|(d, dirs)| crate::dock::desktop_file(&dirs, d))
            .and_then(|p| std::fs::read_to_string(p).ok());
        let mut names = Names::new(app, desktop, entry.as_deref());
        for other in apps.iter().skip(1) {
            names.add(other);
        }
        let (mine, others): (Vec<_>, Vec<_>) = state.windows.iter().partition(|w| apps.contains(&w.app_id.as_str()));
        let window_pids: Vec<Option<u32>> = mine.iter().map(|w| w.pid).collect();
        let titles: Vec<String> = mine.iter().map(|w| w.title.clone()).collect();
        let bridged = |pid: &Option<u32>| {
            pid.and_then(|p| procs.read(p))
                .is_some_and(|p| p.comm == "xwayland-satell" || p.comm == "Xwayland")
        };
        let mut other_pids: Vec<u32> = others
            .iter()
            .filter(|w| !bridged(&w.pid))
            .filter_map(|w| w.pid)
            .collect();
        // X11 windows: asked of the X server, only when there are some.
        let mut x11 = Vec::new();
        if state.windows.iter().any(|w| bridged(&w.pid)) {
            match crate::x11::Display::open() {
                Ok(d) => {
                    for w in crate::x11::windows(&d, &crate::x11::hostname()) {
                        if apps.iter().any(|a| w.is_of(a, names.wm_class.as_deref(), &titles)) {
                            x11.push(w);
                        } else if let Some(p) = w.pid {
                            other_pids.push(p);
                        }
                    }
                }
                Err(e) => eprintln!(
                    "victi-shell: dock: quit {app}: {e}: its X11 windows' clients are not known, they are only closed"
                ),
            }
        }
        for w in &x11 {
            names.add(&w.class);
            names.add(&w.instance);
        }
        let mut known: Vec<u32> = window_pids.iter().flatten().copied().collect();
        known.extend(x11.iter().filter_map(|w| w.pid));
        let items = quit::tray_items();
        let mut tray: Vec<u32> = Vec::new();
        for a in apps {
            for p in quit::tray_pids(&items, &known, a, desktop) {
                if !tray.contains(&p) {
                    tray.push(p);
                }
            }
        }
        let other_tray: Vec<u32> = items.iter().map(|i| i.pid).filter(|p| !tray.contains(p)).collect();
        let flatpak = std::env::var_os("XDG_RUNTIME_DIR")
            .map(|d| crate::flatpak::instances(std::path::Path::new(&d)))
            .unwrap_or_default();
        Facts {
            app: app.to_owned(),
            desktop: desktop.map(str::to_owned),
            names,
            window_pids,
            x11,
            tray,
            other_tray,
            others: other_pids,
            flatpak,
        }
    }

    /// `victi-shell msg dock …`.
    fn dock_order(&self, order: crate::control::DockOrder) -> Result<String, String> {
        use crate::control::DockOrder;
        match order {
            DockOrder::Pin(change) => self.pin(change).map(|()| String::new()),
            DockOrder::Autostart(id, None) => {
                let dirs = crate::dock::Dirs::from_env().ok_or("no home folder")?;
                Ok(match crate::dock::autostart(&dirs, &id) {
                    Some(true) => "on".into(),
                    Some(false) => "off".into(),
                    None => "none (no desktop entry)".into(),
                })
            }
            DockOrder::Autostart(id, Some(on)) => {
                let dirs = crate::dock::Dirs::from_env().ok_or("no home folder")?;
                crate::dock::set_autostart(&dirs, &id, on).map(|()| String::new())
            }
            DockOrder::Quit(app, desktop) => self
                .quit_program(&[app.as_str()], desktop.as_deref())
                .map(|()| String::new()),
        }
    }

    // ── the groups ──────────────────────────────────────────────

    fn feeds_for(&self, kind: &Kind, scene: &Path) -> Vec<Arc<Feed>> {
        match kind {
            Kind::Bar(Some(output)) => {
                let mut feeds = vec![
                    self.theme.clone(),
                    self.bar_settings.clone(),
                    self.relay.clone(),
                    self.wm_feed(output),
                    self.keyboard_feed.clone(),
                    self.night_feed.clone(),
                    self.updates_feed.clone(),
                    self.plugins.bar.clone(),
                    self.plugins.bar_open.clone(),
                ];
                // The screen-sampling item: a bar that draws it.
                if scenefile::declares(scene, "fact", "sampling.on") {
                    feeds.push(self.plugins.sampling_feed.clone());
                }
                // A look's panel with task buttons: its output's windows,
                // and [dock]'s settings for what is kept in it.
                if scenefile::declares(scene, "text", "wm.windows") {
                    feeds.push(self.task_feed(output));
                    feeds.push(self.dock_settings.clone());
                }
                if scenefile::declares(scene, "text", "notif.list") {
                    feeds.push(self.notif_list.clone());
                }
                if self.takes_look_options(scene) {
                    feeds.push(self.look_options.clone());
                }
                feeds.extend(self.places.feed_for("bar", scene));
                feeds
            }
            Kind::Bar(None) => {
                let mut feeds = vec![
                    self.theme.clone(),
                    self.bar_settings.clone(),
                    self.relay.clone(),
                    self.no_wm.clone(),
                    self.keyboard_feed.clone(),
                    self.night_feed.clone(),
                    self.updates_feed.clone(),
                    self.plugins.bar.clone(),
                    self.plugins.bar_open.clone(),
                ];
                // The screen-sampling item: a bar that draws it.
                if scenefile::declares(scene, "fact", "sampling.on") {
                    feeds.push(self.plugins.sampling_feed.clone());
                }
                if scenefile::declares(scene, "text", "notif.list") {
                    feeds.push(self.notif_list.clone());
                }
                if self.takes_look_options(scene) {
                    feeds.push(self.look_options.clone());
                }
                feeds.extend(self.places.feed_for("bar", scene));
                feeds
            }
            Kind::Notifications => vec![
                self.theme.clone(),
                self.notification_settings.clone(),
                self.dnd.clone(),
                self.primary_output.clone(),
                self.current_output.clone(),
            ],
            Kind::Launcher => vec![
                self.theme.clone(),
                self.current_output.clone(),
                self.files.feed(),
                self.plugins.launcher.clone(),
            ],
            Kind::Dock(Some(output)) => vec![self.theme.clone(), self.dock_settings.clone(), self.dock_feed(output)],
            Kind::Dock(None) => vec![self.theme.clone(), self.dock_settings.clone(), self.no_wm_dock.clone()],
            Kind::Wallpaper(output) => {
                let mut feeds = vec![self.theme.clone(), self.walls.feed(output.as_deref())];
                // A look's wallpaper that hands things to its output's
                // panel (Planum's desktop menu): which output it is on.
                if let Some(o) = output
                    && scenefile::declares(scene, "text", "wall.output")
                {
                    feeds.push(Arc::new(Feed::new(vec![format!(
                        "text wall.output {}",
                        crate::say::one_line(o)
                    )])));
                }
                feeds
            }
            Kind::Widgets(output) => self.widgets_feeds(output),
            Kind::Osd => vec![
                self.theme.clone(),
                self.primary_output.clone(),
                self.osd_settings.clone(),
                self.osd_covered.clone(),
            ],
            Kind::SessionMenu => {
                let mut feeds = vec![
                    self.theme.clone(),
                    self.current_output.clone(),
                    self.session_info.clone(),
                ];
                feeds.extend(self.places.feed_for("session", scene));
                feeds
            }
            Kind::Screenshot => vec![self.theme.clone()],
            Kind::Clipboard => vec![self.theme.clone(), self.current_output.clone(), self.clip_feed.clone()],
            Kind::Player => vec![
                self.theme.clone(),
                self.current_output.clone(),
                self.player_settings.clone(),
            ],
            Kind::Polkit => vec![
                self.theme.clone(),
                self.current_output.clone(),
                self.keyboard_feed.clone(),
                self.lock_feed.clone(),
            ],
            Kind::NetAgent => vec![self.theme.clone(), self.current_output.clone(), self.lock_feed.clone()],
            Kind::Component(_) => vec![self.theme.clone()],
            Kind::PluginPopup => vec![
                self.look_style_feed.clone(),
                self.plugins.popup_feed.clone(),
                self.plugins.mode_feed.clone(),
                self.plugins.thumbs_feed.clone(),
            ],
            Kind::Host(_) | Kind::Look(_) => Vec::new(),
        }
    }

    /// Whether a scene of the applied look is told its options: it declares
    /// each as `look_option_lines` tells it (`fact opt.KEY` or `text opt.KEY`;
    /// a value it does not declare would be complained about).
    fn takes_look_options(&self, scene: &Path) -> bool {
        use victi_config::options::OptionKind;
        let names: Vec<(String, &'static str)> = {
            let l = self.look.lock().unwrap();
            let Some(a) = l.applied.as_ref() else { return false };
            a.look
                .manifest
                .options
                .iter()
                .map(|(k, s)| {
                    let kind = if matches!(s.kind, OptionKind::Text | OptionKind::List) {
                        "text"
                    } else {
                        "fact"
                    };
                    (k.clone(), kind)
                })
                .collect()
        };
        !names.is_empty()
            && names
                .iter()
                .all(|(n, kind)| scenefile::declares(scene, kind, &format!("opt.{n}")))
    }

    fn follow_for(&self, kind: &Kind) -> Option<Follow> {
        let me = self.me.clone();
        match kind {
            Kind::Bar(output) => {
                let output = output.clone();
                let mut prefixes = vec!["shell.req".to_owned()];
                // At debug, the bar's popups opening and closing, beside its
                // requests: a click that does nothing can be told from one
                // whose popup closed at once (found in a soak run).
                if crate::log::debug_on() {
                    prefixes.extend(BAR_TRACED.iter().map(|p| (*p).to_owned()));
                }
                Some(Follow {
                    prefixes,
                    heard: Arc::new(move |line| {
                        let Some(shell) = me.upgrade() else { return };
                        match say::text_value(line, "shell.req") {
                            Some(v) if !v.is_empty() => {
                                crate::debug!("bar {}: asks \"{v}\"", output.as_deref().unwrap_or("-"));
                                shell.bar_request(output.as_deref(), &v);
                            }
                            Some(_) => {}
                            None => crate::debug!("bar {}: {line}", output.as_deref().unwrap_or("-")),
                        }
                    }),
                })
            }
            Kind::Notifications => {
                let mut prefixes = vec![
                    "notif.count".to_owned(),
                    "notif.dnd".to_owned(),
                    "notif.list".to_owned(),
                ];
                if crate::log::debug_on() {
                    prefixes.push("centre_open".into());
                }
                Some(Follow {
                    prefixes,
                    heard: Arc::new(move |line| {
                        if line.starts_with("fact centre_open") {
                            crate::debug!("notifications: {line}");
                        }
                        if let Some(shell) = me.upgrade() {
                            shell.notifications_said(line);
                        }
                    }),
                })
            }
            Kind::Dock(output) => {
                let output = output.clone();
                Some(Follow {
                    prefixes: vec!["dock.req".into(), "dock.box_w".into(), "dock.box_h".into()],
                    heard: Arc::new(move |line| {
                        let Some(shell) = me.upgrade() else { return };
                        if let Some(v) = say::text_value(line, "dock.req") {
                            if !v.is_empty() {
                                shell.dock_request(output.as_deref(), &v);
                            }
                        } else if let Some(o) = &output {
                            shell.dock_said(o, line);
                        }
                    }),
                })
            }
            Kind::Widgets(output) => Some(self.widgets_follow(output)),
            Kind::SessionMenu => Some(self.follow_text("session.req", Shell::session_request)),
            Kind::Screenshot => Some(self.follow_text("shot.req", Shell::shot_request)),
            Kind::Clipboard => Some(self.follow_text("clip.req", Shell::clip_request)),
            // Its files: the words typed (`files.q`) and what is done with a
            // row (`files.req`), two texts so a row opened as the field
            // empties on closing is not lost to the words' change.
            Kind::Launcher => Some(Follow {
                prefixes: vec![
                    "files.q".into(),
                    "files.req".into(),
                    "launch.req".into(),
                    "plugins.q".into(),
                    "plugins.req".into(),
                ],
                heard: Arc::new(move |line| {
                    let Some(shell) = me.upgrade() else { return };
                    // The plugins' search providers: the words, a result chosen.
                    if let Some(v) = say::text_value(line, "plugins.q") {
                        shell.plugins.query(&v);
                        return;
                    }
                    if let Some(v) = say::text_value(line, "plugins.req") {
                        let w: Vec<&str> = v.split_whitespace().skip(1).collect();
                        if !w.is_empty() {
                            shell.plugins.scene_request(&w);
                        }
                        return;
                    }
                    if let Some(v) = say::text_value(line, "launch.req") {
                        if !v.is_empty() {
                            shell.launch_here(&v);
                        }
                    } else if let Some(v) = say::text_value(line, "files.q") {
                        shell.files.query(&v);
                    } else if let Some(v) = say::text_value(line, "files.req")
                        && !v.is_empty()
                    {
                        let from = shell.launcher_at.lock().unwrap().clone();
                        shell.files.request(&v, from);
                    }
                }),
            }),
            Kind::Player => Some(self.follow_text("player.req", Shell::player_request)),
            // Whether it is the agent, and a request held by the lock: never
            // the field (crate::polkit::FOLLOWED).
            Kind::Polkit => Some(Follow {
                prefixes: crate::polkit::FOLLOWED.iter().map(|p| (*p).to_owned()).collect(),
                heard: Arc::new(move |line| {
                    if let Some(shell) = me.upgrade() {
                        shell.polkit_said(line);
                    }
                }),
            }),
            // Whether it is each service's agent: never a field
            // (crate::netagent::FOLLOWED).
            Kind::NetAgent => Some(Follow {
                prefixes: crate::netagent::FOLLOWED.iter().map(|p| (*p).to_owned()).collect(),
                heard: Arc::new(move |line| {
                    if let Some(shell) = me.upgrade()
                        && let Some(what) = shell.netagent.lock().unwrap().heard(line)
                    {
                        eprintln!("victi-shell: {what}");
                    }
                }),
            }),
            Kind::PluginPopup => Some(self.follow_text("pop.req", |s, v| s.plugins.popup_request(v))),
            Kind::Wallpaper(_) | Kind::Osd | Kind::Component(_) | Kind::Host(_) | Kind::Look(_) => None,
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

    /// The program a planned process runs: scaena, or a shell look's own.
    fn program_of(&self, p: &Planned) -> OsString {
        match &p.kind {
            Kind::Look(l) => l.program.clone(),
            _ => self.paths.scaena.clone(),
        }
    }

    fn spec(&self, p: &Planned) -> GroupSpec {
        GroupSpec {
            name: p.key.clone(),
            program: self.program_of(p),
            args: p.args(),
            env: match &p.kind {
                Kind::Look(l) => l.env.clone(),
                Kind::Host(role) => host_env(role),
                _ => Vec::new(),
            },
            say_name: p.say_name.clone(),
            feeds: self.feeds_for(&p.kind, &p.scene),
            inbox: self.inbox_for(&p.key),
            follow: self.follow_for(&p.kind),
            hosted: p.host.clone(),
            on_fault: matches!(p.kind, Kind::Host(_)).then(|| {
                let me = self.me.clone();
                let host = p.key.clone();
                Arc::new(move |scene: &str| {
                    if let Some(shell) = me.upgrade() {
                        shell.faults.heard(&host, scene);
                        // The main loop tells the person (not this thread:
                        // it may be the one a reconcile is waiting for).
                        shell.wake();
                    }
                }) as group::OnFault
            }),
            host_role: match &p.kind {
                Kind::Host(role) => Some(role.clone()),
                _ => None,
            },
        }
    }

    /// Tells the person of the parts that restarted after a protocol error
    /// since the last look: once per part in [`crate::faults::TELL_EVERY`].
    /// A note waits (a minute at most) for a notification server: the
    /// shell's own is a scene, maybe of the host that just went.
    fn tell_faults(&self) {
        let heard = self.faults.take();
        let parts: Vec<String> = {
            let groups = self.groups.lock().unwrap();
            heard
                .iter()
                .map(|(_, scene)| {
                    groups
                        .values()
                        .find(|r| r.say_name == *scene)
                        .map_or_else(|| scene.clone(), |r| crate::faults::part_name(&r.kind))
                })
                .collect()
        };
        let now = std::time::Instant::now();
        for part in parts {
            if self.faults.tell(&part, now) {
                let summary = crate::faults::summary(&part);
                eprintln!("victi-shell: {summary}");
                self.fault_notes.lock().unwrap().push((summary, now));
            }
        }
        let waiting = std::mem::take(&mut *self.fault_notes.lock().unwrap());
        if waiting.is_empty() {
            return;
        }
        let notifier = self.notifier().filter(|n| n.is_served());
        let mut again = Vec::new();
        for (summary, since) in waiting {
            let sent = notifier.as_ref().map(|n| {
                n.send(
                    "Shell",
                    &summary,
                    crate::faults::BODY,
                    "dialog-warning",
                    None,
                    &[],
                    Box::new(|_| {}),
                )
            });
            match sent {
                Some(Ok(_)) => {}
                Some(Err(e)) => eprintln!("victi-shell: {e}"),
                None if since.elapsed() < Duration::from_secs(60) => again.push((summary, since)),
                None => eprintln!("victi-shell: no notification server for a minute: not told \"{summary}\""),
            }
        }
        self.fault_notes.lock().unwrap().extend(again);
    }

    /// A note of a part's restart waits for a notification server: the main
    /// loop looks again soon.
    pub fn notes_waiting(&self) -> bool {
        !self.fault_notes.lock().unwrap().is_empty()
    }

    /// Makes what runs match the plan.
    pub fn reconcile(&self) {
        self.tell_faults();
        let config = self.settings.lock().unwrap().0.clone();
        let outputs = self.wm.lock().unwrap().outputs.clone();
        let bar_scene = if config.bar.enabled { self.bar_scene() } else { None };
        let bar_path = bar_scene.clone().unwrap_or_default();
        let dock_scene = if config.dock.enabled { self.dock_scene() } else { None };
        let dock_path = dock_scene.clone().unwrap_or_default();
        let mut planned = plan::plan_with_dock(&config, outputs.as_deref(), &self.scenes(), &bar_path, &dock_path);
        planned.extend(self.widget_plan());
        if bar_scene.is_none() {
            planned.retain(|p| !matches!(p.kind, Kind::Bar(_)));
        }
        if dock_scene.is_none() {
            planned.retain(|p| !matches!(p.kind, Kind::Dock(_)));
        }
        // A component that would be a second polkit agent is not run.
        planned.retain(|p| {
            if !matches!(p.kind, Kind::Component(_)) || !crate::polkit::declares_polkit(&p.scene) {
                return true;
            }
            let mut said = self.refused_agents.lock().unwrap();
            if !said.contains(&p.key) {
                said.push(p.key.clone());
                eprintln!(
                    "victi-shell: {}: not started: its scene declares the polkit service, and the shell's own dialog is the session's agent ([polkit] agent)",
                    p.key
                );
            }
            false
        });
        self.use_tuned_scenes(&config, &mut planned);
        self.use_netagent_scene(&config, &mut planned);
        self.use_look_shell(&mut planned, outputs.as_deref());
        // A plugin's popup and a keyboard mode's panel (plugpop/), under
        // every look, drawn in the look's tree with its style (Planum's
        // `popup_flat`): only while a plugin that has one is enabled, so the
        // bar holds none of it. VictiDE's bar opens it with `plugin popup
        // KEY X Y`, a look's own bar (Planum's panel) with `plugin pop KEY X`.
        if self.plugins.any_applet() {
            planned.push(Planned {
                key: "plugpop".into(),
                kind: Kind::PluginPopup,
                say_name: "victi-plugpop".into(),
                scene: self.scenes().join("plugpop/plugpop.scn"),
                host: None,
                terminal: None,
            });
        }
        self.copies.planned(planned.iter().map(|p| p.scene.as_path()));
        let hosting = plan::hosting(&config, std::env::var("VICTI_SHELL_HOST").ok().as_deref());
        let planned = plan::with_hosts(planned, hosting);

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
                    .is_none_or(|p| (self.program_of(p), p.signature_args()) != r.signature)
            })
            .map(|(k, _)| k.clone())
            .collect();
        // The host an agent's dialog leaves goes too (crate::polkit), after it.
        let mut stale = stale;
        let hosts = crate::polkit::hosts_to_restart(
            stale
                .iter()
                .filter_map(|k| groups.get(k))
                .map(|r| (&r.kind, r.host.as_deref())),
        );
        for h in hosts {
            if groups.contains_key(&h) && !stale.contains(&h) {
                eprintln!(
                    "victi-shell: {h}: started again: an agent's dialog left it (or changed its roles), and scaena's agents live as long as their process"
                );
                stale.push(h);
            }
        }
        for key in stale {
            if key == "netagent" {
                // The dialog that starts says anew what it is.
                self.netagent.lock().unwrap().forget();
            }
            if let Some(mut r) = groups.remove(&key) {
                r.stop.trigger();
                if let Some(h) = r.handle.take() {
                    let _ = h.join();
                }
                crate::debug!("{key}: stopped");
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
                host: p.host.clone(),
                say_name: p.say_name.clone(),
                gave_up: false,
                handle: Some(group::spawn_group(spec, self.timing, stop, self.say.clone(), pid, {
                    // A group that gave up is noted by the next reconcile.
                    let me = self.me.clone();
                    move || {
                        if let Some(shell) = me.upgrade() {
                            shell.wake();
                        }
                    }
                })),
            };
            groups.insert(p.key.clone(), running);
        }
        // The copies no scene runs from any more, and no plan has named for a
        // while: what was stopped above has let go of them.
        let running: Vec<&std::ffi::OsStr> = groups
            .values()
            .flat_map(|r| r.signature.1.iter().map(|a| a.as_os_str()))
            .collect();
        for gone in self.copies.sweep(running.iter().map(Path::new)) {
            crate::debug!("{} removed: no scene reads it", gone.display());
        }
        drop(groups);
        // What a shell look that is gone left running, once its own
        // processes were stopped above.
        if self.looks_to_sweep() {
            let me = self.me.clone();
            std::thread::spawn(move || {
                if let Some(shell) = me.upgrade() {
                    shell.sweep_looks(false);
                }
            });
        }
    }

    /// Stops every group and waits for them: the scenes (a hosted one is
    /// removed from its host), then the hosts.
    pub fn stop_all(&self) {
        // The files' index written, if it changed.
        self.files.stop();
        self.plugins.stop();
        let mut groups = self.groups.lock().unwrap();
        for hosts in [false, true] {
            let keys: Vec<String> = groups
                .iter()
                .filter(|(_, r)| matches!(r.kind, Kind::Host(_)) == hosts)
                .map(|(k, _)| k.clone())
                .collect();
            for k in &keys {
                groups[k].stop.trigger();
            }
            for k in keys {
                if let Some(mut r) = groups.remove(&k)
                    && let Some(h) = r.handle.take()
                {
                    let _ = h.join();
                }
            }
        }
        drop(groups);
        // A shell look's own keepers and satellites go with the shell.
        self.sweep_looks(true);
    }

    /// Without a window manager nothing names the outputs: the bar, which
    /// the compositor put on one, says which (`screen.name`), and that one
    /// is where the notifications, the launcher and the other overlays go.
    pub fn learn_output_from_bar(&self) {
        if !self.learning_output() {
            return;
        }
        // By the name it answers to now (its own, unless another program had it).
        let bar = self
            .groups
            .lock()
            .unwrap()
            .iter()
            .find(|(_, r)| r.kind == Kind::Bar(None) && r.pid.get() != 0)
            .map(|(_, r)| r.pid.name())
            .filter(|n| !n.is_empty());
        if let Some(bar) = bar
            && let Ok(name) = say::ask(&bar, "get screen.name")
        {
            let name = name.trim_matches('"').trim();
            if !name.is_empty() && !name.starts_with('?') {
                self.primary_output
                    .set(vec![format!("text out.primary {}", say::one_line(name))]);
                self.current_output
                    .set(vec![format!("text out.current {}", say::one_line(name))]);
            }
        }
    }

    /// Whether the output is still to be learnt from the bar (no window
    /// manager has named one).
    pub fn learning_output(&self) -> bool {
        self.wm.lock().unwrap().state.is_none() && self.primary_output.snapshot().0 == 0
    }

    /// Whether any group is still running or may start again.
    pub fn any_alive(&self) -> bool {
        self.groups.lock().unwrap().values().any(|r| !r.gave_up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A look's own options reach its scenes: victi.toml's value for this
    /// look when it fits the schema, else the look's default; each kind as
    /// its scene declares it.
    #[test]
    fn a_look_s_options_are_told_to_its_scenes() {
        let m = victi_config::look::manifest::Manifest::parse(
            "[look]\nid = \"victi-planum\"\nname = \"P\"\nversion = \"1.0.0\"\nkind = \"parts\"\n\
             [parts.bar]\nscene = \"bar/bar.scn\"\n\
             [options.pager]\nkind = \"toggle\"\nlabel = \"Pager\"\ndefault = true\n\
             [options.position]\nkind = \"choice\"\nlabel = \"Position\"\ndefault = \"bottom\"\n\
             choices = [{ value = \"bottom\", label = \"Bottom\" }, { value = \"top\", label = \"Top\" }]\n\
             [options.height]\nkind = \"number\"\nlabel = \"Height\"\nmin = 28\nmax = 64\ndefault = 44\n\
             [options.motto]\nkind = \"text\"\nlabel = \"Motto\"\ndefault = \"\"\n",
        )
        .unwrap();
        assert_eq!(
            look_option_lines(&m.options, "victi-planum", None),
            [
                "fact opt.height 44",
                "text opt.motto ",
                "fact opt.pager true",
                "fact opt.position bottom"
            ]
        );
        let shared: victi_config::SharedConfig = toml::from_str(
            "[look]\nid = \"victi-planum\"\n[look.options.victi-planum]\npager = false\nposition = \"top\"\nheight = 99\nmotto = \"a b\"\n",
        )
        .unwrap();
        assert_eq!(
            look_option_lines(&m.options, "victi-planum", Some(&shared)),
            [
                "fact opt.height 44",
                "text opt.motto a b",
                "fact opt.pager false",
                "fact opt.position top"
            ]
        );
        assert_eq!(
            look_option_lines(&m.options, "other", Some(&shared))[2],
            "fact opt.pager true"
        );
    }

    #[test]
    fn only_the_private_host_lets_go_of_its_card() {
        assert!(host_env(plan::HOST).is_empty());
        if std::env::var_os("PLEAMAR_LET_GO_OF_CARD_AFTER").is_none() {
            assert_eq!(
                host_env(plan::PRIVATE_HOST),
                vec![(
                    OsString::from("PLEAMAR_LET_GO_OF_CARD_AFTER"),
                    OsString::from(PRIVATE_HOST_CARD_FOR)
                )]
            );
        }
    }

    /// The bars' now-playing element opens the player only where it is
    /// installed: its scene beside the others.
    #[test]
    fn the_player_is_offered_only_where_it_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!player_installed(dir.path()));
        std::fs::create_dir_all(dir.path().join("player")).unwrap();
        assert!(!player_installed(dir.path()));
        std::fs::write(dir.path().join("player/player.scn"), "scene Player {}").unwrap();
        assert!(player_installed(dir.path()));
    }

    /// The main loop sleeps for a minute between looks: a wake-up that
    /// comes while it looks (an output removed during a reconcile) must end
    /// the next sleep at once, or the plan waits a minute.
    #[test]
    fn a_wake_while_the_main_loop_looks_is_not_missed() {
        let dir = tempfile::tempdir().unwrap();
        let shell = Shell::new(
            Paths {
                scenes: dir.path().into(),
                scaena: "true".into(),
                own: dir.path().into(),
                config_dir: None,
            },
            Arc::new(Stop::default()),
            Arc::new(crate::say::SocketSay),
            Timing::default(),
        );
        let seen = shell.wakes();
        shell.wake();
        let t = std::time::Instant::now();
        assert!(!shell.sleep(seen, Duration::from_secs(20)));
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    pub(super) fn bare_shell(dir: &Path) -> Arc<Shell> {
        Shell::new(
            Paths {
                scenes: dir.into(),
                scaena: "true".into(),
                own: dir.into(),
                config_dir: None,
            },
            Arc::new(Stop::default()),
            Arc::new(crate::say::SocketSay),
            Timing::default(),
        )
    }

    /// `[notifications] do_not_disturb` is the state at start; what the
    /// person switches while the session runs stays (a scene that starts
    /// again is told it) until the key itself is edited.
    #[test]
    fn do_not_disturb_starts_from_the_settings_and_follows_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let shell = bare_shell(dir.path());
        let dnd = || shell.dnd.snapshot().1;
        assert_eq!(dnd(), ["fact notif.dnd false"]);
        let mut config = ShellConfig::default();
        config.notifications.do_not_disturb = true;
        shell.set_shell_config(config.clone());
        assert_eq!(dnd(), ["fact notif.dnd true"]);
        // Switched off in the centre (or by `msg notifications dnd off`).
        shell.notifications_said("fact notif.dnd false");
        assert_eq!(dnd(), ["fact notif.dnd false"]);
        // Another key edited: the session's state stays.
        config.notifications.timeout_ms = 9000;
        shell.set_shell_config(config.clone());
        assert_eq!(dnd(), ["fact notif.dnd false"]);
        // The key edited: it applies.
        config.notifications.do_not_disturb = false;
        shell.set_shell_config(config.clone());
        config.notifications.do_not_disturb = true;
        shell.set_shell_config(config);
        assert_eq!(dnd(), ["fact notif.dnd true"]);
    }

    /// With `[player] lyrics` off (the default) a question of the player's
    /// is answered "off" and the lyrics' worker is never even made: nothing
    /// is fetched. The player is told the settings.
    #[test]
    fn the_player_asks_for_lyrics_and_nothing_goes_out_while_they_are_off() {
        let dir = tempfile::tempdir().unwrap();
        let shell = bare_shell(dir.path());
        assert_eq!(
            shell.player_settings.snapshot().1,
            ["fact player.lyrics false", "fact player.spectrum true"]
        );
        shell.player_request(r#"1 lyrics {"artist":"A","title":"T","album":"L","length":200}"#);
        shell.player_request("2 lyrics not json");
        shell.player_request("3 nonsense");
        assert!(shell.lyrics.get().is_none());
        let mut config = ShellConfig::default();
        config.player.lyrics = true;
        config.player.spectrum = false;
        shell.set_shell_config(config);
        assert_eq!(
            shell.player_settings.snapshot().1,
            ["fact player.lyrics true", "fact player.spectrum false"]
        );
    }

    fn kb(layouts: &[&str], layout: u32) -> Keyboard {
        Keyboard {
            layouts: layouts.iter().map(|s| (*s).to_owned()).collect(),
            layout,
            name: layouts.get(layout as usize).copied().unwrap_or("").to_owned(),
            ..Keyboard::default()
        }
    }

    #[test]
    fn the_bars_show_the_layout_only_when_there_is_another() {
        assert_eq!(keyboard_lines(None), ["fact kbd.many false", "fact kbd.caps false"]);
        assert_eq!(
            keyboard_lines(Some(&kb(&["English (US)"], 0))),
            ["fact kbd.many false", "fact kbd.caps false"]
        );
        assert_eq!(
            keyboard_lines(Some(&kb(&["English (US)", "Russian"], 1))),
            [
                "fact kbd.many true",
                "text kbd.label RU",
                "text kbd.name Russian",
                "fact kbd.caps false"
            ]
        );
    }

    #[test]
    fn the_bars_show_caps_lock_with_one_layout_or_more() {
        let caps = |k: Keyboard| Keyboard { caps_lock: true, ..k };
        assert_eq!(
            keyboard_lines(Some(&caps(kb(&["English (US)"], 0)))),
            ["fact kbd.many false", "fact kbd.caps true"]
        );
        assert_eq!(
            keyboard_lines(Some(&caps(kb(&["English (US)", "Russian"], 0))))
                .last()
                .unwrap(),
            "fact kbd.caps true"
        );
    }

    #[test]
    fn the_bars_show_the_night_light_only_where_an_output_takes_ramps() {
        use crate::nightlight::Now;
        use crate::wl::gamma::{OutputState, Status};
        assert_eq!(
            night_lines(None),
            ["fact nl.ok false", "fact nl.on false", "text nl.tip Night light"]
        );
        let now = Now {
            kelvin: 5200,
            on: true,
            target: 4000,
            fading: true,
            next: Some(1.0),
            change_at: Some(2),
            by_hand: false,
        };
        let mut s = Status {
            manager: true,
            now: Some(now.clone()),
            outputs: vec![OutputState {
                name: "DP-1".into(),
                size: Some(256),
                takes: Some(true),
                kelvin: Some(5200),
            }],
            schedule: "from 21:00 to 07:00".into(),
            change_at: Some("07:00".into()),
        };
        assert_eq!(
            night_lines(Some(&s)),
            [
                "fact nl.ok true",
                "fact nl.on true",
                "text nl.tip Night light on, 4000 K, until 07:00"
            ]
        );
        // A step of the fade does not change what the bars are told.
        let mut later = s.clone();
        later.now.as_mut().unwrap().kelvin = 5100;
        later.outputs[0].kelvin = Some(5100);
        assert_eq!(night_lines(Some(&later)), night_lines(Some(&s)));
        s.outputs[0].takes = Some(false);
        s.now = Some(Now { on: false, ..now });
        s.change_at = None;
        assert_eq!(
            night_lines(Some(&s)),
            ["fact nl.ok false", "fact nl.on false", "text nl.tip Night light off"]
        );
    }

    #[test]
    fn the_status_says_when_the_monitors_go_off() {
        let mut c = victi_config::LockConfig::default();
        assert_eq!(
            lock_status(&c),
            "lock: monitors off after 10 min without input ([lock] monitors_off_after = 600)"
        );
        c.monitors_off_after = 90;
        assert!(lock_status(&c).contains("after 1 min 30 s without"));
        assert_eq!(span(Duration::from_secs(7200)), "2 h");
        assert_eq!(span(Duration::from_secs(3900)), "1 h 5 min");
        assert_eq!(span(Duration::from_secs(45)), "45 s");
        c.monitors_off_after = 0;
        assert_eq!(
            lock_status(&c),
            "lock: monitors never powered off when idle ([lock] monitors_off_after = 0)"
        );
    }

    #[test]
    fn the_display_shows_a_lock_key_that_changed_and_nothing_else() {
        let off = kb(&["English (US)", "Russian"], 0);
        let caps = Keyboard {
            caps_lock: true,
            ..off.clone()
        };
        let num = Keyboard {
            num_lock: true,
            ..off.clone()
        };
        assert_eq!(
            osd_lock_lines(Some(&off), Some(&caps)),
            ["fact osd.caps true", "emit show_caps"]
        );
        assert_eq!(
            osd_lock_lines(Some(&caps), Some(&off)),
            ["fact osd.caps false", "emit show_caps"]
        );
        assert_eq!(
            osd_lock_lines(Some(&off), Some(&num)),
            ["fact osd.num true", "emit show_num"]
        );
        // Both at once: Caps Lock is the one left on the display.
        let both = Keyboard {
            num_lock: true,
            ..caps.clone()
        };
        assert_eq!(
            osd_lock_lines(Some(&off), Some(&both)),
            [
                "fact osd.num true",
                "emit show_num",
                "fact osd.caps true",
                "emit show_caps"
            ]
        );
        // What `msg osd caps on` says, so the display shows the same.
        assert_eq!(
            crate::control::parse(&["osd", "caps", "on"]),
            Ok(crate::control::Order::Say(
                Target::Osd,
                osd_lock_lines(Some(&off), Some(&caps))
            ))
        );
        // The state at start, after metator started again (it was gone:
        // `None`), the same again, a layout switch, metator going: nothing.
        assert!(osd_lock_lines(None, Some(&caps)).is_empty());
        assert!(osd_lock_lines(Some(&caps), Some(&caps)).is_empty());
        assert!(osd_lock_lines(Some(&off), Some(&kb(&["English (US)", "Russian"], 1))).is_empty());
        assert!(osd_lock_lines(Some(&caps), None).is_empty());
    }

    #[test]
    fn the_display_shows_a_new_layout_and_nothing_else() {
        let us = kb(&["English (US)", "Russian"], 0);
        let ru = kb(&["English (US)", "Russian"], 1);
        assert_eq!(
            osd_layout_lines(Some(&us), Some(&ru)),
            ["text osd.layout Russian", "emit show_layout"]
        );
        // metator's first word, and the same layout again: no change.
        assert!(osd_layout_lines(None, Some(&ru)).is_empty());
        assert!(osd_layout_lines(Some(&ru), Some(&ru)).is_empty());
        assert!(osd_layout_lines(Some(&ru), None).is_empty());
        // A second layout added to the keymap, the active one the same: nothing.
        assert!(osd_layout_lines(Some(&kb(&["English (US)"], 0)), Some(&us)).is_empty());
    }

    #[test]
    fn settings_is_started_on_a_page() {
        assert_eq!(settings_command(None), ["victi-settings"]);
        assert_eq!(
            settings_command(Some("keyboard")),
            ["victi-settings", "--page", "keyboard"]
        );
    }
}
