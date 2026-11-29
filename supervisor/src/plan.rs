//! Which scene processes should run, from the settings and the outputs: one
//! bar per output that gets one, the notifications, the launcher, and the
//! extra components of `[components]`. Pure, so it is tested on its own.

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
    Component(String),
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
        if let Kind::Bar(Some(output)) = &self.kind {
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
    for (name, component) in &config.components {
        if !component.enabled {
            continue;
        }
        let path = Path::new(&component.scene);
        let scene = if path.is_absolute() {
            path.to_path_buf()
        } else {
            scenes.join(path)
        };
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
        assert_eq!(keys(&p), ["bar", "notifications", "launcher"]);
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
        assert_eq!(keys(&p), ["bar:eDP-1", "notifications", "launcher"]);
    }

    #[test]
    fn what_is_disabled_does_not_run() {
        let mut c = ShellConfig::default();
        c.bar.enabled = false;
        c.launcher.enabled = false;
        let p = plan(&c, None, Path::new("/s"), Path::new("/b.scn"));
        assert_eq!(keys(&p), ["notifications"]);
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
