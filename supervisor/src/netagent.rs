//! The network and Bluetooth dialog (`netagent/netagent.scn`): which of its
//! two roles it takes, what the supervisor tells it and hears from it.
//!
//! The dialog is scaena's `netagent` service (NetworkManager's secret agent:
//! a Wi-Fi or VPN password) and its `bluetooth` service with `pairing`
//! (BlueZ's default pairing agent), drawn by one scene. What the supervisor
//! does, as for the polkit dialog (crate::polkit):
//!
//! - runs it in the private host (`plan::host_of`) while `[network] agent`
//!   or `[bluetooth] agent` is on, and starts that host again when the
//!   dialog leaves it or changes its roles: scaena keeps NetworkManager's
//!   agent registered for the life of the process that registered it
//!   (`polkit::hosts_to_restart`);
//! - gives it only the roles it takes: a copy of the scene whose
//!   permissions line (marked [`MARK_PERMISSIONS`]) asks for `netagent` only
//!   with the network role and for `bluetooth` only with the Bluetooth one
//!   (without the permission scaena does not register that agent), see
//!   [`with_roles`];
//! - stays passive in a role while another program holds it ([`HOLDERS`]:
//!   nm-applet, blueman-applet, GNOME Shell, each known by the name it owns
//!   on the session bus), and takes it back when that one goes
//!   ([`watch_others`]): NetworkManager asks the agent registered last first
//!   and BlueZ has one default agent, the last to ask, so two would fight;
//! - tells it the output the person is on (`text out.current`, where it
//!   opens) and whether the session is locked (`fact session.locked`: while
//!   it is, it shows nothing and empties its fields);
//! - follows what it says of itself (`agent.network`, `agent.bluetooth`),
//!   never a field: its log and its `msg status` line ([`Agent`]).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use victi_config::ShellConfig;

/// Which role another program holds, from the name it owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    Network,
    Bluetooth,
    Both,
}

/// The programs that hold a role of the dialog's while they run: the name
/// each owns on the session bus, what it is called, what it holds.
pub const HOLDERS: [(&str, &str, Holds); 3] = [
    ("org.freedesktop.network-manager-applet", "nm-applet", Holds::Network),
    ("org.blueman.Applet", "blueman-applet", Holds::Bluetooth),
    ("org.gnome.Shell", "GNOME Shell", Holds::Both),
];

/// The holders' names owned on the session bus now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Others(pub BTreeSet<String>);

impl Others {
    /// Who holds `role` (the first of [`HOLDERS`] that runs), if anyone.
    pub fn holder(&self, bluetooth: bool) -> Option<&'static str> {
        HOLDERS
            .iter()
            .filter(|(_, _, h)| *h == Holds::Both || (*h == Holds::Bluetooth) == bluetooth)
            .find(|(name, _, _)| self.0.contains(*name))
            .map(|(_, who, _)| *who)
    }
}

/// The roles the dialog takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Roles {
    pub network: bool,
    pub bluetooth: bool,
}

impl Roles {
    pub fn any(self) -> bool {
        self.network || self.bluetooth
    }
}

/// What the settings allow and no other program holds.
pub fn roles(config: &ShellConfig, others: &Others) -> Roles {
    Roles {
        network: config.network.agent && others.holder(false).is_none(),
        bluetooth: config.bluetooth.agent && others.holder(true).is_none(),
    }
}

/// The mark of netagent.scn's permissions line.
pub const MARK_PERMISSIONS: &str = "// @netagent-permissions";

/// The scene's source with the permissions of `roles` only: without
/// `netagent` scaena registers no secret agent, without `bluetooth.*` no
/// pairing is asked of it and it cannot be BlueZ's default agent. The rest
/// of the scene stays as it is (a service it may not hear stays as it was
/// born: nothing asked).
pub fn with_roles(source: &str, roles: Roles) -> Result<String, String> {
    let mut words: Vec<&str> = Vec::new();
    if roles.network {
        words.extend(["\"netagent\"", "\"netagent.*\""]);
    }
    if roles.bluetooth {
        words.extend(["\"bluetooth\"", "\"bluetooth.*\""]);
    }
    if words.is_empty() {
        return Err("the dialog takes no role".into());
    }
    let mut out = String::with_capacity(source.len());
    let mut found = 0;
    for line in source.split_inclusive('\n') {
        let body = line.trim_start();
        if line.contains(MARK_PERMISSIONS) && !body.starts_with("//") {
            if !body.starts_with("permissions") {
                return Err(format!(
                    "a line marked {MARK_PERMISSIONS} is not `permissions`: {}",
                    body.trim_end()
                ));
            }
            found += 1;
            let indent = &line[..line.len() - body.len()];
            out.push_str(&format!(
                "{indent}permissions {{ services: {} }} {MARK_PERMISSIONS}\n",
                words.join(", ")
            ));
        } else {
            out.push_str(line);
        }
    }
    match found {
        1 => Ok(out),
        0 => Err(format!(
            "netagent/netagent.scn must mark its permissions with {MARK_PERMISSIONS}"
        )),
        n => Err(format!("{n} lines marked {MARK_PERMISSIONS}, one expected")),
    }
}

/// A name for the copy of a set of roles (both: the scene itself, no copy).
pub fn copy_name(roles: Roles) -> Option<&'static str> {
    match (roles.network, roles.bluetooth) {
        (true, true) | (false, false) => None,
        (true, false) => Some("scenes-netagent-network"),
        (false, true) => Some("scenes-netagent-bluetooth"),
    }
}

/// Copies `netagent/` and `lib/` of `scenes` into `dir` (replacing what was
/// there) with `roles` written into the scene, and returns the scene's path.
pub fn prepare(scenes: &Path, dir: &Path, roles: Roles) -> Result<PathBuf, String> {
    let path = scenes.join("netagent/netagent.scn");
    let source = fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let scene = with_roles(&source, roles)?;
    let _ = fs::remove_dir_all(dir);
    for part in ["netagent", "lib"] {
        crate::scenefile::copy_dir(&scenes.join(part), &dir.join(part))
            .map_err(|e| format!("copying {part}/ to {}: {e}", dir.display()))?;
    }
    let out = dir.join("netagent/netagent.scn");
    fs::write(&out, scene).map_err(|e| format!("writing {}: {e}", out.display()))?;
    Ok(out)
}

/// The facts of the dialog the supervisor follows (`watch 0 PREFIX`): never
/// a prefix of a field's (`secret`, `identity`, `code`).
pub const FOLLOWED: [&str; 2] = ["agent.network", "agent.bluetooth"];

/// What the supervisor knows of the dialog: whether NetworkManager took it
/// as an agent, whether BlueZ made it the default agent; `None` until said.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Agent {
    pub network: Option<bool>,
    pub bluetooth: Option<bool>,
}

impl Agent {
    /// A line of the dialog's (`fact agent.network true`): what to say in
    /// the log, once per change.
    pub fn heard(&mut self, line: &str) -> Option<String> {
        let mut words = line.split_whitespace();
        let (Some("fact"), Some(name), Some(value)) = (words.next(), words.next(), words.next()) else {
            return None;
        };
        let on = value == "true";
        let (slot, what) = match name {
            "agent.network" => (&mut self.network, "NetworkManager's secret agent"),
            "agent.bluetooth" => (&mut self.bluetooth, "BlueZ's default pairing agent"),
            _ => return None,
        };
        match (slot.replace(on), on) {
            (Some(w), _) if w == on => None,
            (_, true) => Some(format!("network dialog: the shell is {what}")),
            // Its first word is false until scaena has registered.
            (None, false) => None,
            (Some(_), false) => Some(format!(
                "network dialog: the shell is no longer {what} (the service went away; it registers again when it is back)"
            )),
        }
    }

    /// Forgets what the dialog said (it leaves, or starts again).
    pub fn forget(&mut self) {
        *self = Agent::default();
    }

    /// Its line of `msg status`.
    pub fn status(&self, config: &ShellConfig, others: &Others, locked: bool) -> String {
        let role = |enabled: bool, key: &str, bluetooth: bool, heard: Option<bool>, yes: &str, no: &str| {
            if !enabled {
                return format!("off ({key} = false)");
            }
            if let Some(who) = others.holder(bluetooth) {
                return format!("passive: {who} holds it");
            }
            match heard {
                None => "not heard from yet".to_owned(),
                Some(true) => yes.to_owned(),
                Some(false) => no.to_owned(),
            }
        };
        let network = role(
            config.network.agent,
            "[network] agent",
            false,
            self.network,
            "NetworkManager's secret agent",
            "not registered (no NetworkManager on the bus?)",
        );
        let bluetooth = role(
            config.bluetooth.agent,
            "[bluetooth] agent",
            true,
            self.bluetooth,
            "BlueZ's default pairing agent",
            "not registered (no bluetoothd on the bus?)",
        );
        let lock = if locked && roles(config, others).any() {
            " · the session is locked: nothing is shown until it is unlocked"
        } else {
            ""
        };
        format!("network agent: {network} · bluetooth agent: {bluetooth}{lock}")
    }
}

/// Follows the holders' names on the session bus: `changed` is called with
/// the names owned once at the start, and again whenever one comes or goes.
/// A thread per name, each asleep in its read until its name changes hands
/// (a match rule on that name alone: the bus wakes it for nothing else).
pub fn watch_others(changed: impl Fn(Others) + Send + Sync + 'static) -> Result<(), String> {
    let conn = zbus::blocking::Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let changed = Arc::new(changed);
    let owned = Arc::new(Mutex::new(Others::default()));
    let mut iterators = Vec::new();
    // Subscribed before asking who owns each, so a change in between is not lost.
    for (name, _, _) in HOLDERS {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")
            .and_then(|b| b.interface("org.freedesktop.DBus"))
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.arg(0, name))
            .map_err(|e| e.to_string())?
            .build();
        let it = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(8)).map_err(|e| e.to_string())?;
        iterators.push((name, it));
    }
    {
        let mut o = owned.lock().unwrap();
        for (name, _, _) in HOLDERS {
            let has: bool = conn
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    "NameHasOwner",
                    &(name,),
                )
                .ok()
                .and_then(|m| m.body().deserialize().ok())
                .unwrap_or(false);
            if has {
                o.0.insert(name.to_owned());
            }
        }
        changed(o.clone());
    }
    for (name, it) in iterators {
        let owned = owned.clone();
        let changed = changed.clone();
        std::thread::Builder::new()
            .name("netagent-others".into())
            .spawn(move || {
                for msg in it {
                    let Ok(msg) = msg else { continue };
                    let Ok((n, _old, new)) = msg.body().deserialize::<(String, String, String)>() else {
                        continue;
                    };
                    if n != name {
                        continue;
                    }
                    let now = {
                        let mut o = owned.lock().unwrap();
                        if new.is_empty() {
                            o.0.remove(name);
                        } else {
                            o.0.insert(name.to_owned());
                        }
                        o.clone()
                    };
                    changed(now);
                }
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn others(names: &[&str]) -> Others {
        Others(names.iter().map(|n| (*n).to_owned()).collect())
    }

    #[test]
    fn a_role_held_by_another_program_is_left_to_it() {
        let c = ShellConfig::default();
        let both = Roles {
            network: true,
            bluetooth: true,
        };
        assert_eq!(roles(&c, &Others::default()), both);
        let nm = others(&["org.freedesktop.network-manager-applet"]);
        assert_eq!(
            roles(&c, &nm),
            Roles {
                network: false,
                bluetooth: true
            }
        );
        assert_eq!(nm.holder(false), Some("nm-applet"));
        assert_eq!(nm.holder(true), None);
        let blueman = others(&["org.blueman.Applet"]);
        assert_eq!(
            roles(&c, &blueman),
            Roles {
                network: true,
                bluetooth: false
            }
        );
        let gnome = others(&["org.gnome.Shell"]);
        assert_eq!(roles(&c, &gnome), Roles::default());
        assert!(!roles(&c, &gnome).any());
        // Turned off in the settings: off whoever runs.
        let mut c = ShellConfig::default();
        c.network.agent = false;
        assert_eq!(roles(&c, &blueman), Roles::default());
        assert_eq!(
            roles(&c, &Others::default()),
            Roles {
                network: false,
                bluetooth: true
            }
        );
    }

    const SCENE: &str = "scene NetAgent {\n    permissions { services: \"netagent\", \"netagent.*\", \"bluetooth\", \"bluetooth.*\" } // @netagent-permissions\n    service netagent as ask { ready: bool }\n}\n";

    #[test]
    fn the_copy_asks_only_for_its_roles() {
        let both = with_roles(
            SCENE,
            Roles {
                network: true,
                bluetooth: true,
            },
        )
        .unwrap();
        assert_eq!(both, SCENE);
        let net = with_roles(
            SCENE,
            Roles {
                network: true,
                bluetooth: false,
            },
        )
        .unwrap();
        assert!(
            net.contains("permissions { services: \"netagent\", \"netagent.*\" } // @netagent-permissions\n"),
            "{net}"
        );
        assert!(!net.contains("bluetooth"));
        assert!(net.contains("service netagent as ask"));
        let bt = with_roles(
            SCENE,
            Roles {
                network: false,
                bluetooth: true,
            },
        )
        .unwrap();
        assert!(
            bt.contains("permissions { services: \"bluetooth\", \"bluetooth.*\" }"),
            "{bt}"
        );
        assert!(!bt.contains("\"netagent"));
        assert!(with_roles(SCENE, Roles::default()).is_err());
        assert!(
            with_roles(
                "scene X { permissions { services: \"netagent\" } }",
                Roles {
                    network: true,
                    bluetooth: true
                }
            )
            .is_err()
        );
        assert_eq!(
            copy_name(Roles {
                network: true,
                bluetooth: true
            }),
            None
        );
        assert_eq!(
            copy_name(Roles {
                network: true,
                bluetooth: false
            }),
            Some("scenes-netagent-network")
        );
    }

    /// The shell's own scene carries the mark, and both copies of it are
    /// scenes scaena accepts (checked by tests/check.sh's scaena when it is
    /// on the PATH: `SCAENA`).
    #[test]
    fn the_scene_is_marked_and_its_copies_are_made() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let source = fs::read_to_string(here.join("netagent/netagent.scn")).unwrap();
        assert_eq!(source.matches(MARK_PERMISSIONS).count(), 1);
        let dir = tempfile::tempdir().unwrap();
        for roles in [
            Roles {
                network: true,
                bluetooth: false,
            },
            Roles {
                network: false,
                bluetooth: true,
            },
        ] {
            let out = prepare(&here, &dir.path().join(copy_name(roles).unwrap()), roles).unwrap();
            assert!(out.ends_with("netagent/netagent.scn"));
            assert!(out.parent().unwrap().join("netagent.luau").exists());
            assert!(out.parent().unwrap().parent().unwrap().join("lib/theme.scn").exists());
            if let Some(scaena) = std::env::var_os("SCAENA") {
                let r = std::process::Command::new(scaena)
                    .arg("--check")
                    .arg(&out)
                    .output()
                    .unwrap();
                assert!(r.status.success(), "{roles:?}: {}", String::from_utf8_lossy(&r.stderr));
            }
        }
    }

    #[test]
    fn the_supervisor_never_follows_a_field() {
        for p in FOLLOWED {
            for field in ["secret", "identity", "code"] {
                assert!(!field.starts_with(p), "{p} would follow {field}");
            }
        }
    }

    #[test]
    fn being_an_agent_is_said_once_per_change() {
        let mut a = Agent::default();
        assert_eq!(a.heard("fact agent.network false"), None);
        assert!(a.heard("fact agent.network true").unwrap().contains("secret agent"));
        assert_eq!(a.heard("fact agent.network true"), None);
        assert!(a.heard("fact agent.network false").unwrap().contains("no longer"));
        assert!(a.heard("fact agent.bluetooth true").unwrap().contains("BlueZ"));
        assert_eq!(a.heard("fact secret true"), None);
        assert_eq!(a.heard("garbage"), None);
        a.forget();
        assert_eq!(a, Agent::default());
    }

    #[test]
    fn the_status_says_where_each_role_stands() {
        let mut c = ShellConfig::default();
        let mut a = Agent::default();
        let none = Others::default();
        assert_eq!(
            a.status(&c, &none, false),
            "network agent: not heard from yet · bluetooth agent: not heard from yet"
        );
        a.heard("fact agent.network true");
        a.heard("fact agent.bluetooth false");
        assert_eq!(
            a.status(&c, &none, false),
            "network agent: NetworkManager's secret agent · bluetooth agent: not registered (no bluetoothd on the bus?)"
        );
        assert!(
            a.status(&c, &none, true)
                .ends_with("nothing is shown until it is unlocked")
        );
        let nm = others(&["org.freedesktop.network-manager-applet"]);
        assert!(
            a.status(&c, &nm, false)
                .starts_with("network agent: passive: nm-applet holds it")
        );
        c.bluetooth.agent = false;
        assert!(
            a.status(&c, &none, false)
                .ends_with("bluetooth agent: off ([bluetooth] agent = false)")
        );
        c.network.agent = false;
        assert_eq!(
            a.status(&c, &none, true),
            "network agent: off ([network] agent = false) · bluetooth agent: off ([bluetooth] agent = false)"
        );
    }
}
