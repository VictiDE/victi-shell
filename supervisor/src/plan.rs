//! Which scene processes should run, from the settings and the outputs: one
//! bar per output that gets one, the notifications, the launcher, the
//! built-in features (a wallpaper per output, the on-screen display, the
//! session menu, the screenshot tool, the clipboard history, the player, the polkit
//! dialog, the network and Bluetooth dialog), and the extra components of
//! `[components]`. Pure, so it is
//! tested on its own.
//!
//! The built-in features run unless their own table of shell.toml says
//! `enabled = false` (`[osd]`, `[wallpaper]`, `[session]`, `[screenshot]`,
//! `[clipboard]`, `[player]`; the polkit dialog: `[polkit] agent = false`; the network
//! and Bluetooth dialog: `[network] agent` and `[bluetooth] agent`, both
//! false).
//! `[components]` is for extra scenes only.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use victi_config::ShellConfig;

/// What a group is, which says what it is fed and how it is talked to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A bar on one output, or (with no window manager to name the outputs)
    /// one bar where the compositor puts it.
    Bar(Option<String>),
    Notifications,
    Launcher,
    /// The dock on one output (or, with no window manager to name the
    /// outputs, one where the compositor puts it).
    Dock(Option<String>),
    /// The desktop's picture on one output (or, with no window manager to
    /// name them, on the one the compositor chooses).
    Wallpaper(Option<String>),
    /// The desktop widgets of one output (`widgets/`): only where there are
    /// some, or while the edit mode is on.
    Widgets(String),
    Osd,
    SessionMenu,
    Screenshot,
    Clipboard,
    /// The full-screen player.
    Player,
    /// The polkit dialog: the session's authentication agent (polkit/).
    Polkit,
    /// The network and Bluetooth dialog: NetworkManager's secret agent and
    /// BlueZ's default pairing agent (netagent/).
    NetAgent,
    Component(String),
    /// A plugin's popup under a shell look (plugpop/): only while a shell
    /// look is applied and a plugin is enabled.
    PluginPopup,
    /// A `scaena host` that runs scenes (its role: `victi-host`; each start
    /// of it answers to a name of its own, `group::host_name`).
    Host(String),
    /// A process of a shell look (its entry scene, a satellite, an
    /// autostart program, victi-hypr): never in a host.
    Look(LookProc),
}

/// What a shell look's process runs, as it is (docs/looks.md, `[shell]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LookProc {
    /// The part's name, as the person reads it.
    pub name: String,
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

/// The built-in features: their name (the shell.toml table), their scene, the
/// name they answer to.
pub const BUILTIN: [(&str, &str, &str); 8] = [
    ("wallpaper", "wallpaper/wallpaper.scn", "victi-wallpaper"),
    ("osd", "osd/osd.scn", "victi-osd"),
    ("session", "session/session.scn", "victi-session-menu"),
    ("screenshot", "screenshot/screenshot.scn", "victi-screenshot"),
    ("clipboard", "clipboard/clipboard.scn", "victi-clipboard"),
    ("player", "player/player.scn", "victi-player"),
    ("polkit", "polkit/polkit.scn", "victi-polkit"),
    ("netagent", "netagent/netagent.scn", "victi-netagent"),
];

/// Whether a built-in feature runs (its table says `enabled`), and its scene.
pub fn builtin_scene(config: &ShellConfig, name: &str, scenes: &Path) -> Option<PathBuf> {
    let (_, scene, _) = BUILTIN.iter().find(|(n, _, _)| *n == name)?;
    let enabled = match name {
        "wallpaper" => config.wallpaper.enabled,
        "osd" => config.osd.enabled,
        "session" => config.session.enabled,
        "screenshot" => config.screenshot.enabled,
        "clipboard" => config.clipboard.enabled,
        "player" => config.player.enabled,
        "polkit" => config.polkit.agent,
        "netagent" => config.network.agent || config.bluetooth.agent,
        _ => return None,
    };
    enabled.then(|| scenes.join(scene))
}

fn resolve(scenes: &Path, scene: &str) -> PathBuf {
    let path = Path::new(scene);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        scenes.join(path)
    }
}

/// One process to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Stable across restarts and settings changes: `bar:DP-1`, `launcher`.
    pub key: String,
    pub kind: Kind,
    /// The name it answers to: `victi-bar-DP-1`, `victi-launcher`.
    pub say_name: String,
    pub scene: PathBuf,
    /// The `scaena host` it runs in (its say name), or `None`: a process of its own.
    pub host: Option<String>,
    /// For the launcher: `[launcher] terminal`, its words as a shell writes them.
    pub terminal: Option<String>,
}

impl Planned {
    /// scaena's arguments for it: a process's, or what `add` gives a host
    /// for it (the same options); a host's own, but for its name, which
    /// each start of it gets anew (`group::host_name`).
    pub fn args(&self) -> Vec<OsString> {
        if let Kind::Host(_) = &self.kind {
            return vec!["host".into()];
        }
        if let Kind::Look(p) = &self.kind {
            return p.args.clone();
        }
        let mut args: Vec<OsString> = vec!["--scene".into(), self.scene.clone().into()];
        if let Kind::Bar(Some(output))
        | Kind::Wallpaper(Some(output))
        | Kind::Dock(Some(output))
        | Kind::Widgets(output) = &self.kind
        {
            args.push("--screen".into());
            args.push(output.into());
        }
        args.extend(["--answer-as".into(), self.say_name.clone().into(), "--no-hud".into()]);
        // scaena's default makes the logic stall after every decision, to show
        // that the renderer does not wait for it; a shell wants none of that.
        args.extend(["--stall".into(), "0".into()]);
        if let Some(t) = &self.terminal {
            args.extend(["--terminal".into(), t.into()]);
        }
        args
    }
}

impl Planned {
    /// What tells two plans of it apart: its arguments, and the host it runs
    /// in (the same as [`crate::group::GroupSpec::signature`]).
    pub fn signature_args(&self) -> Vec<OsString> {
        let mut args = self.args();
        if let Some(h) = &self.host {
            args.insert(0, format!("@{h}").into());
        }
        args
    }
}

/// Words as a shell writes them: in single quotes where they need it.
pub fn shell_words(words: &[String]) -> String {
    words
        .iter()
        .map(|w| {
            if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c)) {
                w.clone()
            } else {
                format!("'{}'", w.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What opens the default terminal for an entry that runs in one, before
/// the entry's own command (found on the session's `PATH`, as metator's
/// Super+Return finds it).
pub const DEFAULT_TERMINAL: [&str; 3] = ["victi-shell", "terminal", "--"];

/// The host of the scenes that act on the session or show what is
/// sensitive (the session menu, the screenshot tool with its frozen screen,
/// the clipboard's contents, the polkit dialog, the network and Bluetooth
/// dialog and the passwords typed into them), and take nothing from other
/// programs.
pub const PRIVATE_HOST: &str = "victi-host-private";
/// The host of everything else: the bars, the notifications, the launcher,
/// the wallpapers, the on-screen display, the player (it shows what other
/// programs say, their covers among it), the components of `[components]`.
pub const HOST: &str = "victi-host";

/// How the scenes run: in hosts (`scaena host`, the default), or a process each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hosting {
    Hosts,
    Processes,
}

/// What `[shell] host` says, unless `$VICTI_SHELL_HOST` (`off` or `on`)
/// overrides it (for a test, or a session that is being debugged).
pub fn hosting(config: &ShellConfig, env: Option<&str>) -> Hosting {
    match env.map(str::trim) {
        Some("off" | "0" | "false" | "processes") => return Hosting::Processes,
        Some("on" | "1" | "true" | "hosts") => return Hosting::Hosts,
        _ => {}
    }
    if config.shell.host {
        Hosting::Hosts
    } else {
        Hosting::Processes
    }
}

/// Which host a scene goes in.
pub fn host_of(kind: &Kind) -> &'static str {
    match kind {
        Kind::SessionMenu | Kind::Screenshot | Kind::Clipboard | Kind::Polkit | Kind::NetAgent => PRIVATE_HOST,
        _ => HOST,
    }
}

/// The plan with its hosts: each scene told the host it runs in, and the
/// hosts that are needed first (they are groups of their own, kept running
/// like any process).
pub fn with_hosts(planned: Vec<Planned>, hosting: Hosting) -> Vec<Planned> {
    if hosting == Hosting::Processes {
        return planned;
    }
    let mut hosts: Vec<&'static str> = Vec::new();
    let mut scenes = Vec::new();
    for mut p in planned {
        if matches!(p.kind, Kind::Look(_)) {
            scenes.push(p);
            continue;
        }
        let h = host_of(&p.kind);
        if !hosts.contains(&h) {
            hosts.push(h);
        }
        p.host = Some(h.to_owned());
        scenes.push(p);
    }
    let mut out: Vec<Planned> = hosts
        .into_iter()
        .map(|h| Planned {
            key: format!("host:{h}"),
            kind: Kind::Host(h.to_owned()),
            say_name: h.to_owned(),
            scene: PathBuf::new(),
            host: None,
            terminal: None,
        })
        .collect();
    out.extend(scenes);
    out
}

/// One output's desktop widgets, from `scene` (a prepared copy with the
/// parts its widgets need, `widgets::prepare`).
pub fn widgets(output: &str, scene: PathBuf) -> Planned {
    Planned {
        key: format!("widgets:{output}"),
        kind: Kind::Widgets(output.to_owned()),
        say_name: format!("victi-widgets-{}", tidy(output)),
        scene,
        host: None,
        terminal: None,
    }
}

/// An output name as part of a socket name: letters, digits, `-`, `_` and `.`.
pub fn tidy(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Which bar gets the keyboard (`msg bar focus`): exactly one. The bar of the
/// output that has the focus; if that output has no bar (a `[bar] outputs`
/// list that leaves it out) or metator names none, the first bar by key, so a
/// press never puts the keyboard on several monitors' bars at once. `bars` are
/// (key, output) of the running bars.
pub fn keyboard_bar<'a>(bars: &[(&'a str, Option<&str>)], focused: Option<&str>) -> Option<&'a str> {
    let on_focused = focused.and_then(|f| bars.iter().find(|(_, o)| *o == Some(f)));
    on_focused
        .or_else(|| bars.iter().min_by_key(|(k, _)| *k))
        .map(|(k, _)| *k)
}

/// What should run, with the dock's scene where it is in the scenes'
/// directory (the supervisor runs a prepared copy of it, see scenefile.rs,
/// through [`plan_with_dock`]).
#[cfg(test)]
pub fn plan(config: &ShellConfig, outputs: Option<&[String]>, scenes: &Path, bar_scene: &Path) -> Vec<Planned> {
    plan_with_dock(config, outputs, scenes, bar_scene, &scenes.join("dock/dock.scn"))
}

/// What should run. `outputs` is `None` while no window manager has named
/// the outputs; `bar_scene` and `dock_scene` are the prepared copies of the
/// bar and the dock (see scenefile.rs).
pub fn plan_with_dock(
    config: &ShellConfig,
    outputs: Option<&[String]>,
    scenes: &Path,
    bar_scene: &Path,
    dock_scene: &Path,
) -> Vec<Planned> {
    let mut out = Vec::new();
    if config.bar.enabled {
        match outputs {
            Some(names) if !names.is_empty() => {
                for name in names.iter().filter(|n| config.bar.outputs.includes(n)) {
                    out.push(Planned {
                        host: None,
                        terminal: None,
                        key: format!("bar:{name}"),
                        kind: Kind::Bar(Some(name.clone())),
                        say_name: format!("victi-bar-{}", tidy(name)),
                        scene: bar_scene.to_path_buf(),
                    });
                }
            }
            _ => out.push(Planned {
                host: None,
                terminal: None,
                key: "bar".into(),
                kind: Kind::Bar(None),
                say_name: "victi-bar".into(),
                scene: bar_scene.to_path_buf(),
            }),
        }
    }
    if config.notifications.enabled {
        out.push(Planned {
            host: None,
            terminal: None,
            key: "notifications".into(),
            kind: Kind::Notifications,
            say_name: "victi-notifications".into(),
            scene: scenes.join("notifications/notifications.scn"),
        });
    }
    if config.launcher.enabled {
        out.push(Planned {
            host: None,
            terminal: None,
            key: "launcher".into(),
            kind: Kind::Launcher,
            say_name: "victi-launcher".into(),
            scene: scenes.join("launcher/launcher.scn"),
        });
    }
    if config.dock.enabled {
        match outputs {
            Some(names) if !names.is_empty() => {
                for name in names.iter().filter(|n| config.dock.outputs.includes(n)) {
                    out.push(Planned {
                        host: None,
                        terminal: None,
                        key: format!("dock:{name}"),
                        kind: Kind::Dock(Some(name.clone())),
                        say_name: format!("victi-dock-{}", tidy(name)),
                        scene: dock_scene.to_path_buf(),
                    });
                }
            }
            _ => out.push(Planned {
                host: None,
                terminal: None,
                key: "dock".into(),
                kind: Kind::Dock(None),
                say_name: "victi-dock".into(),
                scene: dock_scene.to_path_buf(),
            }),
        }
    }
    if let Some(scene) = builtin_scene(config, "wallpaper", scenes) {
        match outputs {
            Some(names) if !names.is_empty() => {
                for name in names {
                    out.push(Planned {
                        host: None,
                        terminal: None,
                        key: format!("wallpaper:{name}"),
                        kind: Kind::Wallpaper(Some(name.clone())),
                        say_name: format!("victi-wallpaper-{}", tidy(name)),
                        scene: scene.clone(),
                    });
                }
            }
            _ => out.push(Planned {
                host: None,
                terminal: None,
                key: "wallpaper".into(),
                kind: Kind::Wallpaper(None),
                say_name: "victi-wallpaper".into(),
                scene,
            }),
        }
    }
    for (name, kind) in [
        ("osd", Kind::Osd),
        ("session", Kind::SessionMenu),
        ("screenshot", Kind::Screenshot),
        ("clipboard", Kind::Clipboard),
        ("player", Kind::Player),
        ("polkit", Kind::Polkit),
        ("netagent", Kind::NetAgent),
    ] {
        if let Some(scene) = builtin_scene(config, name, scenes) {
            let say_name = BUILTIN
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, _, s)| *s)
                .unwrap_or(name);
            out.push(Planned {
                host: None,
                terminal: None,
                key: name.into(),
                kind,
                say_name: say_name.into(),
                scene,
            });
        }
    }
    for (name, component) in &config.components {
        if !component.enabled {
            continue;
        }
        let scene = resolve(scenes, &component.scene);
        out.push(Planned {
            host: None,
            terminal: None,
            key: format!("component:{name}"),
            kind: Kind::Component(name.as_str().to_owned()),
            say_name: format!("victi-{name}"),
            scene,
        });
    }
    // The launcher and the docks start desktop entries; one that runs in a
    // terminal opens in `[launcher] terminal`, or, without one, in the
    // default terminal (xdg-terminals.list), which `victi-shell terminal`
    // finds when the entry is started (so a terminal chosen in Settings is
    // used at once).
    let terminal = if config.launcher.terminal.is_empty() {
        DEFAULT_TERMINAL.iter().map(|w| (*w).to_owned()).collect()
    } else {
        config.launcher.terminal.clone()
    };
    for l in out
        .iter_mut()
        .filter(|p| p.kind == Kind::Launcher || matches!(p.kind, Kind::Dock(_)))
    {
        l.terminal = Some(shell_words(&terminal));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use victi_config::{BarOutputs, ComponentConfig};

    fn keys(p: &[Planned]) -> Vec<&str> {
        p.iter().map(|p| p.key.as_str()).collect()
    }

    #[test]
    fn by_default_a_bar_notifications_and_the_launcher() {
        let p = plan(
            &ShellConfig::default(),
            None,
            Path::new("/s"),
            Path::new("/run/bar/bar.scn"),
        );
        assert_eq!(
            keys(&p),
            [
                "bar",
                "notifications",
                "launcher",
                "dock",
                "wallpaper",
                "osd",
                "session",
                "screenshot",
                "clipboard",
                "player",
                "polkit",
                "netagent"
            ]
        );
        assert_eq!(p[0].say_name, "victi-bar");
        assert_eq!(p[1].scene, Path::new("/s/notifications/notifications.scn"));
        let args = p[0].args();
        assert_eq!(args[..2], ["--scene", "/run/bar/bar.scn"]);
        assert!(!args.iter().any(|a| a == "--screen"));
        assert!(args.windows(2).any(|w| w[0] == "--stall" && w[1] == "0"));
    }

    #[test]
    fn one_bar_per_output_that_gets_one() {
        let mut c = ShellConfig::default();
        let outputs = ["DP-1".to_owned(), "HDMI-A-1".to_owned(), "eDP-1".to_owned()];
        let p = plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn"));
        assert_eq!(keys(&p)[..3], ["bar:DP-1", "bar:HDMI-A-1", "bar:eDP-1"]);
        assert_eq!(p[1].say_name, "victi-bar-HDMI-A-1");
        assert!(p[1].args().windows(2).any(|w| w[0] == "--screen" && w[1] == "HDMI-A-1"));
        c.bar.outputs = BarOutputs::Named(vec!["eDP-1".into()]);
        let p = plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn"));
        assert_eq!(keys(&p)[..3], ["bar:eDP-1", "notifications", "launcher"]);
    }

    #[test]
    fn what_is_disabled_does_not_run() {
        let mut c = ShellConfig::default();
        c.bar.enabled = false;
        c.launcher.enabled = false;
        c.wallpaper.enabled = false;
        c.osd.enabled = false;
        c.session.enabled = false;
        c.screenshot.enabled = false;
        c.clipboard.enabled = false;
        c.dock.enabled = false;
        c.player.enabled = false;
        c.polkit.agent = false;
        c.network.agent = false;
        c.bluetooth.agent = false;
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        assert_eq!(keys(&p), ["notifications"]);
    }

    #[test]
    fn each_built_in_feature_is_turned_off_by_its_own_table() {
        let all = [
            "wallpaper",
            "osd",
            "session",
            "screenshot",
            "clipboard",
            "player",
            "polkit",
            "netagent",
        ];
        for off in all {
            let mut c = ShellConfig::default();
            match off {
                "wallpaper" => c.wallpaper.enabled = false,
                "osd" => c.osd.enabled = false,
                "session" => c.session.enabled = false,
                "screenshot" => c.screenshot.enabled = false,
                "polkit" => c.polkit.agent = false,
                "netagent" => {
                    c.network.agent = false;
                    c.bluetooth.agent = false;
                }
                "player" => c.player.enabled = false,
                _ => c.clipboard.enabled = false,
            }
            let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
            for name in all {
                assert_eq!(p.iter().any(|p| p.key == name), name != off, "{name} with {off} off");
            }
            assert_eq!(builtin_scene(&c, off, Path::new("/s")), None);
        }
        assert_eq!(builtin_scene(&ShellConfig::default(), "nothing", Path::new("/s")), None);
    }

    #[test]
    fn a_wallpaper_per_output_and_one_scene_each_for_the_rest() {
        let c = ShellConfig::default();
        let outputs = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        let p = plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn"));
        let wall = p.iter().find(|p| p.key == "wallpaper:HDMI-A-1").unwrap();
        assert_eq!(wall.say_name, "victi-wallpaper-HDMI-A-1");
        assert_eq!(wall.scene, Path::new("/s/wallpaper/wallpaper.scn"));
        assert!(wall.args().windows(2).any(|w| w[0] == "--screen" && w[1] == "HDMI-A-1"));
        let session = p.iter().find(|p| p.key == "session").unwrap();
        assert_eq!(
            (session.kind.clone(), session.say_name.as_str()),
            (Kind::SessionMenu, "victi-session-menu")
        );
        assert!(
            p.iter()
                .any(|p| p.key == "screenshot" && p.scene == Path::new("/s/screenshot/screenshot.scn"))
        );
        let player = p.iter().find(|p| p.key == "player").unwrap();
        assert_eq!(
            (player.kind.clone(), player.say_name.as_str(), player.scene.as_path()),
            (Kind::Player, "victi-player", Path::new("/s/player/player.scn"))
        );
        // One player, not one per output: it opens where it is summoned.
        assert!(!player.args().iter().any(|a| a == "--screen"));
    }

    #[test]
    fn a_dock_per_output_that_gets_one() {
        let mut c = ShellConfig::default();
        let outputs = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        let p = plan_with_dock(
            &c,
            Some(&outputs),
            Path::new("/s"),
            Path::new("/b.scn"),
            Path::new("/run/d.scn"),
        );
        let docks: Vec<&Planned> = p.iter().filter(|p| matches!(p.kind, Kind::Dock(_))).collect();
        assert_eq!(
            docks.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(),
            ["dock:DP-1", "dock:HDMI-A-1"]
        );
        assert_eq!(docks[1].say_name, "victi-dock-HDMI-A-1");
        assert_eq!(docks[1].scene, Path::new("/run/d.scn"));
        assert!(
            docks[1]
                .args()
                .windows(2)
                .any(|w| w[0] == "--screen" && w[1] == "HDMI-A-1")
        );
        assert_eq!(host_of(&docks[0].kind), HOST);
        c.dock.outputs = BarOutputs::Named(vec!["HDMI-A-1".into()]);
        let p = plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn"));
        let docks: Vec<&str> = p
            .iter()
            .filter(|p| matches!(p.kind, Kind::Dock(_)))
            .map(|p| p.key.as_str())
            .collect();
        assert_eq!(docks, ["dock:HDMI-A-1"]);
        assert_eq!(
            p.iter().find(|p| p.key == "dock:HDMI-A-1").unwrap().scene,
            Path::new("/s/dock/dock.scn")
        );
        // No window manager: one, where the compositor puts it.
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        assert!(p.iter().any(|p| p.key == "dock" && p.kind == Kind::Dock(None)));
        c.dock.enabled = false;
        let p = plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn"));
        assert!(!p.iter().any(|p| matches!(p.kind, Kind::Dock(_))));
    }

    #[test]
    fn components_run_by_name() {
        let mut c = ShellConfig::default();
        c.components.insert(
            "widgets".parse().unwrap(),
            ComponentConfig {
                enabled: true,
                scene: "widgets/w.scn".into(),
            },
        );
        c.components.insert(
            "off".parse().unwrap(),
            ComponentConfig {
                enabled: false,
                scene: "/x.scn".into(),
            },
        );
        c.components.insert(
            "abs".parse().unwrap(),
            ComponentConfig {
                enabled: true,
                scene: "/opt/a.scn".into(),
            },
        );
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        let abs = p.iter().find(|p| p.key == "component:abs").unwrap();
        assert_eq!(abs.scene, Path::new("/opt/a.scn"));
        assert_eq!(abs.say_name, "victi-abs");
        let w = p.iter().find(|p| p.key == "component:widgets").unwrap();
        assert_eq!(w.scene, Path::new("/s/widgets/w.scn"));
        assert!(!p.iter().any(|p| p.key == "component:off"));
    }

    #[test]
    fn the_keyboard_goes_to_one_bar() {
        let bars = [
            ("bar:HDMI-A-1", Some("HDMI-A-1")),
            ("bar:DP-1", Some("DP-1")),
            ("bar:eDP-1", Some("eDP-1")),
        ];
        assert_eq!(keyboard_bar(&bars, Some("eDP-1")), Some("bar:eDP-1"));
        assert_eq!(keyboard_bar(&bars, Some("DP-1")), Some("bar:DP-1"));
        // The focused output has no bar, or nobody says which has the focus:
        // still one, the same one every time.
        assert_eq!(keyboard_bar(&bars, Some("DP-9")), Some("bar:DP-1"));
        assert_eq!(keyboard_bar(&bars, None), Some("bar:DP-1"));
        // The bar that is not tied to an output (no window manager).
        assert_eq!(keyboard_bar(&[("bar", None)], Some("DP-1")), Some("bar"));
        assert_eq!(keyboard_bar(&[], Some("DP-1")), None);
    }

    #[test]
    fn scenes_go_into_two_hosts() {
        let c = ShellConfig::default();
        let outputs = ["DP-1".to_owned()];
        let p = with_hosts(
            plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn")),
            Hosting::Hosts,
        );
        assert_eq!(keys(&p)[..2], ["host:victi-host", "host:victi-host-private"]);
        assert_eq!(p[0].args(), ["host"]);
        assert_eq!(p[0].say_name, "victi-host");
        let host = |key: &str| p.iter().find(|p| p.key == key).unwrap().host.clone();
        assert_eq!(host("bar:DP-1").as_deref(), Some(HOST));
        assert_eq!(host("wallpaper:DP-1").as_deref(), Some(HOST));
        assert_eq!(host("osd").as_deref(), Some(HOST));
        assert_eq!(host("session").as_deref(), Some(PRIVATE_HOST));
        assert_eq!(host("screenshot").as_deref(), Some(PRIVATE_HOST));
        assert_eq!(host("clipboard").as_deref(), Some(PRIVATE_HOST));
        assert_eq!(host("player").as_deref(), Some(HOST));
        // The polkit dialog holds what is typed into it: with the session
        // menu, never beside a scene that takes input from other programs.
        assert_eq!(host("polkit").as_deref(), Some(PRIVATE_HOST));
        let dialog = p.iter().find(|p| p.key == "polkit").unwrap();
        assert_eq!(
            (dialog.say_name.as_str(), dialog.scene.as_path()),
            ("victi-polkit", Path::new("/s/polkit/polkit.scn"))
        );
        // A scene's signature names its host, so moving it is a change.
        let bar = p.iter().find(|p| p.key == "bar:DP-1").unwrap();
        assert_eq!(bar.signature_args()[0], "@victi-host");
        assert_eq!(bar.signature_args()[1..], bar.args()[..]);
        // The way back: a process each, no hosts.
        let p = with_hosts(
            plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn")),
            Hosting::Processes,
        );
        assert!(p.iter().all(|p| p.host.is_none() && !matches!(p.kind, Kind::Host(_))));
    }

    #[test]
    fn hosting_follows_the_setting_and_the_environment_overrides_it() {
        let mut c = ShellConfig::default();
        assert_eq!(hosting(&c, None), Hosting::Hosts);
        assert_eq!(hosting(&c, Some("")), Hosting::Hosts);
        assert_eq!(hosting(&c, Some("off")), Hosting::Processes);
        c.shell.host = false;
        assert_eq!(hosting(&c, None), Hosting::Processes);
        assert_eq!(hosting(&c, Some("garbage")), Hosting::Processes);
        assert_eq!(hosting(&c, Some("on")), Hosting::Hosts);
        c.shell.host = true;
        for off in ["off", "0", "false", "processes"] {
            assert_eq!(hosting(&c, Some(off)), Hosting::Processes, "{off}");
        }
        for on in ["on", "1", "true", "hosts", " on "] {
            assert_eq!(hosting(&c, Some(on)), Hosting::Hosts, "{on}");
        }
    }

    #[test]
    fn the_launcher_is_given_the_terminal() {
        let mut c = ShellConfig::default();
        c.launcher.terminal = vec!["my term".into(), "-e".into()];
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        let args = p.iter().find(|p| p.kind == Kind::Launcher).unwrap().args();
        assert!(
            args.windows(2).any(|w| w[0] == "--terminal" && w[1] == "'my term' -e"),
            "{args:?}"
        );
        assert_eq!(shell_words(&["it's".into()]), "'it'\\''s'");
        // Not set: the default terminal, found when the entry is started.
        let p = plan(&ShellConfig::default(), None, Path::new("/s"), Path::new("/b.scn"));
        for planned in p
            .iter()
            .filter(|p| p.kind == Kind::Launcher || matches!(p.kind, Kind::Dock(_)))
        {
            assert_eq!(
                planned.terminal.as_deref(),
                Some("victi-shell terminal --"),
                "{planned:?}"
            );
        }
    }

    #[test]
    fn the_network_dialog_runs_while_either_agent_is_on() {
        for (network, bluetooth, runs) in [
            (true, true, true),
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let mut c = ShellConfig::default();
            c.network.agent = network;
            c.bluetooth.agent = bluetooth;
            let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
            assert_eq!(
                p.iter().any(|p| p.kind == Kind::NetAgent),
                runs,
                "{network} {bluetooth}"
            );
        }
        let p = with_hosts(
            plan(&ShellConfig::default(), None, Path::new("/s"), Path::new("/b.scn")),
            Hosting::Hosts,
        );
        let dialog = p.iter().find(|p| p.key == "netagent").unwrap();
        // It holds passwords as they are typed: in the private host.
        assert_eq!(dialog.host.as_deref(), Some(PRIVATE_HOST));
        assert_eq!(
            (dialog.say_name.as_str(), dialog.scene.as_path()),
            ("victi-netagent", Path::new("/s/netagent/netagent.scn"))
        );
    }

    /// scaena draws a frame-time graph under a scene started without
    /// `--no-hud`; no part of the shell shows it.
    #[test]
    fn no_scene_shows_the_frame_graph() {
        let outputs = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        let mut c = ShellConfig::default();
        c.components.insert(
            "mine".parse().unwrap(),
            victi_config::ComponentConfig {
                enabled: true,
                scene: "mine.scn".into(),
            },
        );
        let p = with_hosts(
            plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn")),
            Hosting::Hosts,
        );
        for planned in p.iter().filter(|p| !matches!(p.kind, Kind::Host(_))) {
            assert!(planned.args().iter().any(|a| a == "--no-hud"), "{planned:?}");
        }
        for planned in plan(&c, Some(&outputs), Path::new("/s"), Path::new("/b.scn")) {
            assert!(planned.args().iter().any(|a| a == "--no-hud"), "{planned:?}");
        }
    }

    #[test]
    fn output_names_are_tidied_for_sockets() {
        assert_eq!(tidy("DP-1"), "DP-1");
        assert_eq!(tidy("wl_output 3/x"), "wl_output_3_x");
    }
}
