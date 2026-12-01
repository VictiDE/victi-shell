//! The polkit dialog (`polkit/polkit.scn`): what the supervisor tells it and
//! hears from it, and the rules that keep it the only agent of the shell.
//!
//! The dialog is scaena's `polkit` service drawn by a scene: the scene is the
//! session's polkit authentication agent while it runs, polkit's own helper
//! checks the password, and the supervisor never sees one (it follows only
//! `agent.ready` and `agent.held`, never the field's text). What the
//! supervisor does:
//!
//! - runs it in the private host (`plan::host_of`) when `[polkit] agent` is
//!   on, and starts that host again when the dialog goes: scaena's agent is
//!   registered for the life of the process it registered from, so a host
//!   that kept running without the scene would keep polkit's requests and
//!   show nothing ([`hosts_to_restart`]);
//! - tells it whether the session is locked (`fact session.locked`, from
//!   victi-lock's `session locked` and `session unlocked`): while it is, the
//!   dialog shows nothing and a request waits for the unlock; a request held
//!   back that way makes the supervisor ask logind whether the session really
//!   is locked (victi-lock keeps `LockedHint`), so a lost `session unlocked`
//!   never keeps a request waiting for good;
//! - says in its log and in `msg status` whether the shell is the session's
//!   agent ([`Agent`]);
//! - never runs a component of `[components]` whose scene declares the
//!   `polkit` service ([`declares_polkit`]): two agents in one session fight
//!   over the slot, and the one that loses shows nothing.

use std::path::Path;

use crate::plan::Kind;

/// What the dialog is told of the lock.
pub fn lock_lines(locked: bool) -> Vec<String> {
    vec![format!("fact session.locked {locked}")]
}

/// The facts of the dialog the supervisor follows (`watch 0 PREFIX`). Never a
/// prefix of the field's text (`answer`, `reply`).
pub const FOLLOWED: [&str; 3] = ["agent.ready", "agent.held", "agent.shown"];

/// What the supervisor knows of the dialog.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Agent {
    /// Whether the scene is the session's agent; `None` until it says.
    pub ready: Option<bool>,
    /// A request waits because the session is locked.
    pub held: bool,
    /// The dialog is shown, with the keyboard: a selection made meanwhile is
    /// the field's (Ctrl+A, Ctrl+C in it: scaena's fields copy even a secret
    /// one), so the clipboard manager neither reads nor keeps it and puts
    /// back what was there before.
    pub shown: bool,
}

/// What a line the dialog said changes.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// Nothing worth saying.
    Nothing,
    /// A change for the log, said once.
    Say(String),
    /// A request is held back by a lock: ask logind whether it is real.
    CheckLock,
}

impl Agent {
    /// A line of the dialog's (`fact agent.ready true`, `fact agent.held false`).
    pub fn heard(&mut self, line: &str) -> Heard {
        let mut words = line.split_whitespace();
        let (Some("fact"), Some(name), Some(value)) = (words.next(), words.next(), words.next()) else {
            return Heard::Nothing;
        };
        let on = value == "true";
        match name {
            "agent.ready" => {
                let was = self.ready.replace(on);
                match (was, on) {
                    (Some(w), _) if w == on => Heard::Nothing,
                    (_, true) => Heard::Say("polkit: the shell is the session's authentication agent".into()),
                    // The scene's first word is false until scaena has
                    // registered: said only once it had been the agent.
                    (None, false) => Heard::Nothing,
                    (Some(_), false) => Heard::Say(
                        "polkit: the shell is no longer the session's authentication agent \
                         (polkit went away, or another agent took the session); it asks again by itself"
                            .into(),
                    ),
                }
            }
            "agent.shown" => {
                self.shown = on;
                Heard::Nothing
            }
            "agent.held" => {
                let was = std::mem::replace(&mut self.held, on);
                if on && !was { Heard::CheckLock } else { Heard::Nothing }
            }
            _ => Heard::Nothing,
        }
    }

    /// Its line of `msg status`. `enabled`: `[polkit] agent`.
    pub fn status(&self, enabled: bool, locked: bool) -> String {
        if !enabled {
            return "polkit agent: off ([polkit] agent = false)".into();
        }
        let standing = match self.ready {
            // Not "starting": tests/e2e waits for no group to say that.
            None => "not heard from yet",
            Some(true) => "the session's authentication agent",
            Some(false) => {
                "not the session's agent: another agent holds the session, or there is no polkit \
                 (the shell's asks again by itself; its host's log says which)"
            }
        };
        let lock = match (locked, self.held) {
            (_, true) => " · a request waits for the session to be unlocked",
            (true, false) => " · the session is locked: nothing is shown until it is unlocked",
            _ => "",
        };
        format!("polkit agent: {standing}{lock}")
    }
}

/// Whether a scene file declares the `polkit` service (as a service it uses,
/// or a permission for it). Read as text, the way it is written:
/// `service polkit`, `"polkit"` or `"polkit.…"` in its permissions. A scene of
/// the user's is code and could become an agent by other means; this only
/// keeps two agents of the shell's own making from fighting over the slot.
pub fn declares_polkit(scene: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(scene) else {
        return false;
    };
    declares_polkit_text(&text)
}

pub fn declares_polkit_text(text: &str) -> bool {
    text.lines().map(|l| l.split("//").next().unwrap_or("")).any(|l| {
        let words: Vec<&str> = l.split_whitespace().collect();
        words
            .windows(2)
            .any(|w| w[0] == "service" && w[1].trim_end_matches('{') == "polkit")
            || l.contains("\"polkit\"")
            || l.contains("\"polkit.")
    })
}

/// The hosts to start again because the dialog leaves them: scaena keeps a
/// process's polkit agent registered until the process ends, so a host whose
/// dialog was removed would answer polkit's requests with nothing on screen.
/// `leaving`: the kind and host of each group being stopped. Host keys
/// (`host:NAME`), each once.
pub fn hosts_to_restart<'a>(leaving: impl IntoIterator<Item = (&'a Kind, Option<&'a str>)>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (kind, host) in leaving {
        if let (Kind::Polkit, Some(h)) = (kind, host) {
            let key = format!("host:{h}");
            if !out.contains(&key) {
                out.push(key);
            }
        }
    }
    out
}

/// Whether logind says this session is locked (`LockedHint`, which
/// victi-lock sets once the compositor confirms a lock and clears at the
/// unlock). `None`: logind cannot be asked, or does not know the session.
pub fn logind_says_locked() -> Option<bool> {
    let conn = zbus::blocking::Connection::system().ok()?;
    let manager = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .ok()?;
    let path: zbus::zvariant::OwnedObjectPath = match std::env::var("XDG_SESSION_ID") {
        Ok(id) if !id.is_empty() => manager.call("GetSession", &(id,)).ok()?,
        _ => manager.call("GetSessionByPID", &(std::process::id(),)).ok()?,
    };
    zbus::blocking::Proxy::new(&conn, "org.freedesktop.login1", path, "org.freedesktop.login1.Session")
        .ok()?
        .get_property::<bool>("LockedHint")
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_is_told_the_lock() {
        assert_eq!(lock_lines(true), ["fact session.locked true"]);
        assert_eq!(lock_lines(false), ["fact session.locked false"]);
    }

    #[test]
    fn the_supervisor_never_follows_the_field() {
        for p in FOLLOWED {
            for field in ["answer", "reply", "auth.prompt"] {
                assert!(!field.starts_with(p), "{p} would follow {field}");
            }
        }
    }

    #[test]
    fn being_the_agent_or_not_is_said_once_per_change() {
        let mut a = Agent::default();
        // Not yet registered: nothing said.
        assert_eq!(a.heard("fact agent.ready false"), Heard::Nothing);
        assert!(matches!(a.heard("fact agent.ready true"), Heard::Say(s) if s.contains("is the session's")));
        assert_eq!(a.heard("fact agent.ready true"), Heard::Nothing);
        assert!(matches!(a.heard("fact agent.ready false"), Heard::Say(s) if s.contains("no longer")));
        assert_eq!(a.heard("fact agent.ready false"), Heard::Nothing);
        assert_eq!(a.heard("text agent.ready true"), Heard::Nothing);
        assert_eq!(a.heard("garbage"), Heard::Nothing);
    }

    #[test]
    fn the_clipboard_is_guarded_while_the_dialog_is_shown() {
        let mut a = Agent::default();
        assert_eq!(a.heard("fact agent.shown true"), Heard::Nothing);
        assert!(a.shown);
        a.heard("fact agent.shown false");
        assert!(!a.shown);
    }

    #[test]
    fn a_request_held_by_the_lock_has_logind_asked_once() {
        let mut a = Agent::default();
        assert_eq!(a.heard("fact agent.held true"), Heard::CheckLock);
        assert_eq!(a.heard("fact agent.held true"), Heard::Nothing);
        assert_eq!(a.heard("fact agent.held false"), Heard::Nothing);
        assert_eq!(a.heard("fact agent.held true"), Heard::CheckLock);
    }

    #[test]
    fn the_status_says_where_it_stands() {
        let mut a = Agent::default();
        assert_eq!(a.status(false, false), "polkit agent: off ([polkit] agent = false)");
        assert_eq!(a.status(true, false), "polkit agent: not heard from yet");
        a.heard("fact agent.ready true");
        assert_eq!(
            a.status(true, false),
            "polkit agent: the session's authentication agent"
        );
        assert!(a.status(true, true).ends_with("nothing is shown until it is unlocked"));
        a.heard("fact agent.held true");
        assert!(
            a.status(true, true)
                .ends_with("a request waits for the session to be unlocked")
        );
        a.heard("fact agent.ready false");
        assert!(a.status(true, false).contains("another agent holds the session"));
    }

    #[test]
    fn a_scene_that_declares_polkit_is_found() {
        assert!(declares_polkit_text(
            "permissions { services: \"polkit\", \"polkit.*\" }"
        ));
        assert!(declares_polkit_text(
            "  permissions { services: \"clock\", \"polkit.answer\" }"
        ));
        assert!(declares_polkit_text("    service polkit as auth {"));
        assert!(declares_polkit_text("service polkit{ ready: bool }"));
        assert!(!declares_polkit_text("permissions { services: \"clock\" }"));
        assert!(!declares_polkit_text("// service polkit as auth, in a comment"));
        assert!(!declares_polkit_text("text polkitish = \"\""));
        // The shell's own dialog does.
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(declares_polkit(&here.join("../polkit/polkit.scn")));
        assert!(!declares_polkit(&here.join("../launcher/launcher.scn")));
    }

    /// Only the dialog holds the permission, of every scene of the shell's
    /// (tests/check.sh says the same of the files it checks).
    #[test]
    fn only_the_dialog_declares_polkit() {
        fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name();
                if p.is_dir() && name != "target" && name != ".git" {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "scn" || x == "plm") {
                    out.push(p);
                }
            }
        }
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut scenes = Vec::new();
        walk(&repo, &mut scenes);
        assert!(scenes.len() > 20, "{} scenes found", scenes.len());
        let holders: Vec<String> = scenes
            .iter()
            .filter(|p| declares_polkit(p))
            .map(|p| p.strip_prefix(&repo).unwrap().display().to_string())
            .collect();
        assert_eq!(holders, ["polkit/polkit.scn"]);
    }

    #[test]
    fn a_host_the_dialog_leaves_is_started_again() {
        let p = Kind::Polkit;
        let s = Kind::SessionMenu;
        assert_eq!(
            hosts_to_restart([(&s, Some("victi-host-private")), (&p, Some("victi-host-private"))]),
            ["host:victi-host-private"]
        );
        // A process of its own ends with the dialog: nothing else to stop.
        assert!(hosts_to_restart([(&p, None)]).is_empty());
        assert!(hosts_to_restart([(&s, Some("victi-host-private"))]).is_empty());
    }
}
