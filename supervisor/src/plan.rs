//! Which scene processes should run, from the settings and the outputs: one
//! bar per output that gets one, the notifications, the launcher, the
//! built-in components (a wallpaper per output, the on-screen display, the
//! session menu, the screenshot tool, the clipboard history), and the extra
//! components of `[components]`. Pure, so it is tested on its own.
//!
//! The built-in components run unless `[components]` says otherwise under
//! their own name: `osd = { enabled = false, scene = "osd/osd.scn" }` turns
//! the on-screen display off, and another `scene` runs a scene of one's own
//! in its place (fed and followed as the built-in one is).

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
    /// The desktop's picture on one output (or, with no window manager to
    /// name them, on the one the compositor chooses).
    Wallpaper(Option<String>),
    Osd,
    SessionMenu,
    Screenshot,
    Clipboard,
    Component(String),
}

/// The built-in components: their name in `[components]`, their scene, the
/// name they answer to.
pub const BUILTIN: [(&str, &str, &str); 5] = [
    ("wallpaper", "wallpaper/wallpaper.scn", "victi-wallpaper"),
    ("osd", "osd/osd.scn", "victi-osd"),
    ("session", "session/session.scn", "victi-session-menu"),
    ("screenshot", "screenshot/screenshot.scn", "victi-screenshot"),
    ("clipboard", "clipboard/clipboard.scn", "victi-clipboard"),
];

/// Whether a built-in component runs, and its scene: its default, or what
/// `[components]` says under its name.
pub fn builtin_scene(config: &ShellConfig, name: &str, scenes: &Path) -> Option<PathBuf> {
    let (_, default, _) = BUILTIN.iter().find(|(n, _, _)| *n == name)?;
    match config.components.get(name) {
        Some(c) if !c.enabled => None,
        Some(c) => Some(resolve(scenes, &c.scene)),
        None => Some(scenes.join(default)),
    }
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
}

impl Planned {
    /// scaena's arguments for it.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["--scene".into(), self.scene.clone().into()];
        if let Kind::Bar(Some(output)) | Kind::Wallpaper(Some(output)) = &self.kind {
            args.push("--screen".into());
            args.push(output.into());
        }
        args.extend(["--answer-as".into(), self.say_name.clone().into(), "--no-hud".into()]);
        // scaena's default makes the logic stall after every decision, to show
        // that the renderer does not wait for it; a shell wants none of that.
        args.extend(["--stall".into(), "0".into()]);
        args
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

/// What should run. `outputs` is `None` while no window manager has named
/// the outputs; `bar_scene` is the prepared copy of the bar (see scenefile.rs).
pub fn plan(config: &ShellConfig, outputs: Option<&[String]>, scenes: &Path, bar_scene: &Path) -> Vec<Planned> {
    let mut out = Vec::new();
    if config.bar.enabled {
        match outputs {
            Some(names) if !names.is_empty() => {
                for name in names.iter().filter(|n| config.bar.outputs.includes(n)) {
                    out.push(Planned {
                        key: format!("bar:{name}"),
                        kind: Kind::Bar(Some(name.clone())),
                        say_name: format!("victi-bar-{}", tidy(name)),
                        scene: bar_scene.to_path_buf(),
                    });
                }
            }
            _ => out.push(Planned {
                key: "bar".into(),
                kind: Kind::Bar(None),
                say_name: "victi-bar".into(),
                scene: bar_scene.to_path_buf(),
            }),
        }
    }
    if config.notifications.enabled {
        out.push(Planned {
            key: "notifications".into(),
            kind: Kind::Notifications,
            say_name: "victi-notifications".into(),
            scene: scenes.join("notifications/notifications.scn"),
        });
    }
    if config.launcher.enabled {
        out.push(Planned {
            key: "launcher".into(),
            kind: Kind::Launcher,
            say_name: "victi-launcher".into(),
            scene: scenes.join("launcher/launcher.scn"),
        });
    }
    if let Some(scene) = builtin_scene(config, "wallpaper", scenes) {
        match outputs {
            Some(names) if !names.is_empty() => {
                for name in names {
                    out.push(Planned {
                        key: format!("wallpaper:{name}"),
                        kind: Kind::Wallpaper(Some(name.clone())),
                        say_name: format!("victi-wallpaper-{}", tidy(name)),
                        scene: scene.clone(),
                    });
                }
            }
            _ => out.push(Planned {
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
    ] {
        if let Some(scene) = builtin_scene(config, name, scenes) {
            let say_name = BUILTIN
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, _, s)| *s)
                .unwrap_or(name);
            out.push(Planned {
                key: name.into(),
                kind,
                say_name: say_name.into(),
                scene,
            });
        }
    }
    for (name, component) in &config.components {
        if !component.enabled || BUILTIN.iter().any(|(n, _, _)| *n == name.as_str()) {
            continue;
        }
        let scene = resolve(scenes, &component.scene);
        out.push(Planned {
            key: format!("component:{name}"),
            kind: Kind::Component(name.as_str().to_owned()),
            say_name: format!("victi-{name}"),
            scene,
        });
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
                "wallpaper",
                "osd",
                "session",
                "screenshot",
                "clipboard"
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
        for name in ["wallpaper", "osd", "session", "screenshot", "clipboard"] {
            c.components.insert(
                name.parse().unwrap(),
                ComponentConfig {
                    enabled: false,
                    scene: format!("{name}/{name}.scn"),
                },
            );
        }
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        assert_eq!(keys(&p), ["notifications"]);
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
    }

    #[test]
    fn a_built_in_component_can_be_replaced_by_name() {
        let mut c = ShellConfig::default();
        c.components.insert(
            "osd".parse().unwrap(),
            ComponentConfig {
                enabled: true,
                scene: "/home/me/my-osd.scn".into(),
            },
        );
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        let osd: Vec<&Planned> = p.iter().filter(|p| p.kind == Kind::Osd).collect();
        assert_eq!(osd.len(), 1, "it runs once, as the built-in one");
        assert_eq!(osd[0].scene, Path::new("/home/me/my-osd.scn"));
        assert!(!p.iter().any(|p| p.key == "component:osd"));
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
    fn output_names_are_tidied_for_sockets() {
        assert_eq!(tidy("DP-1"), "DP-1");
        assert_eq!(tidy("wl_output 3/x"), "wl_output_3_x");
    }
}
