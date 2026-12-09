//! Scene hosts that exit over a Wayland protocol error.
//!
//! A protocol error ends the whole connection, so a `scaena host` leaves
//! with every scene in it; before it does, it names the scene whose object
//! broke the protocol (scaena's victi/host.md: `host   · the compositor
//! ended the connection over a protocol error of scene NAME (wl_surface@208:
//! error 2: …): …`, then status 1). The host's group reads the host's
//! standard error (and says every line again on the shell's own), and when
//! the host exits after such a line the shell hears the scene's name: it
//! counts it (`victi-shell msg status`), and tells the person, once in a
//! while, that the part restarted. The group's back-off (`policy.rs`) keeps a
//! host that keeps breaking from restarting in a loop.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::plan::Kind;

/// What scaena's host says before it exits over a protocol error, up to the
/// scene's name.
const MARK: &str = "the compositor ended the connection over a protocol error of scene ";

/// How long after telling of a part's error the person is not told of
/// that part again (it is still counted).
pub const TELL_EVERY: Duration = Duration::from_secs(3600);

/// The scene a host's line names as the one that broke the protocol, if
/// it is that line: the host's own (`host   · …`), not something a scene
/// printed.
pub fn culprit(line: &str) -> Option<&str> {
    let rest = line
        .strip_prefix("host")?
        .trim_start()
        .strip_prefix('·')?
        .trim_start()
        .strip_prefix(MARK)?;
    let name = rest.split([' ', '(']).next()?;
    let plain =
        !name.is_empty() && name.len() <= 128 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    plain.then_some(name)
}

/// What a part is called for a person, from its kind.
pub fn part_name(kind: &Kind) -> String {
    match kind {
        Kind::Look(p) => p.name.clone(),
        Kind::Bar(_) => "bar".into(),
        Kind::Notifications => "notifications".into(),
        Kind::Launcher => "launcher".into(),
        Kind::Dock(_) => "dock".into(),
        Kind::Wallpaper(_) => "wallpaper".into(),
        Kind::Widgets(_) => "desktop widgets".into(),
        Kind::Osd => "on-screen display".into(),
        Kind::SessionMenu => "session menu".into(),
        Kind::Screenshot => "screenshot".into(),
        Kind::Clipboard => "clipboard history".into(),
        Kind::Player => "player".into(),
        Kind::Polkit => "password dialog".into(),
        Kind::NetAgent => "network password dialog".into(),
        Kind::PluginPopup => "plugins' popup".into(),
        Kind::Component(name) => name.clone(),
        Kind::Host(name) => name.clone(),
    }
}

/// What the person is told.
pub fn summary(part: &str) -> String {
    format!("The {part} part restarted after an error")
}

pub const BODY: &str = "It broke the connection to the compositor, and the shell started it again. `victi-shell msg status` says how often.";

#[derive(Default)]
struct Inner {
    /// Protocol errors by the scene that made them (its say name).
    by_scene: BTreeMap<String, u32>,
    /// Restarts after a protocol error, by host (its group's key).
    by_host: BTreeMap<String, u32>,
    /// Heard, not yet looked at by the shell's loop: (host, scene).
    unread: Vec<(String, String)>,
    /// When the person was last told of each part.
    told: HashMap<String, Instant>,
}

/// The protocol errors the shell has heard of, counted.
#[derive(Default)]
pub struct Faults {
    inner: Mutex<Inner>,
}

impl Faults {
    /// Host `host` exited over a protocol error of scene `scene`.
    pub fn heard(&self, host: &str, scene: &str) {
        let mut i = self.inner.lock().unwrap();
        *i.by_scene.entry(scene.to_owned()).or_default() += 1;
        *i.by_host.entry(host.to_owned()).or_default() += 1;
        i.unread.push((host.to_owned(), scene.to_owned()));
    }

    /// What was heard since the last look.
    pub fn take(&self) -> Vec<(String, String)> {
        std::mem::take(&mut self.inner.lock().unwrap().unread)
    }

    /// How many protocol errors scene `scene` made.
    pub fn of_scene(&self, scene: &str) -> u32 {
        self.inner.lock().unwrap().by_scene.get(scene).copied().unwrap_or(0)
    }

    /// How many times host `host` restarted after a protocol error.
    pub fn of_host(&self, host: &str) -> u32 {
        self.inner.lock().unwrap().by_host.get(host).copied().unwrap_or(0)
    }

    /// Whether the person is to be told of `part` now: not if they were
    /// within [`TELL_EVERY`]. Telling is noted.
    pub fn tell(&self, part: &str, now: Instant) -> bool {
        let mut i = self.inner.lock().unwrap();
        if i.told
            .get(part)
            .is_some_and(|t| now.saturating_duration_since(*t) < TELL_EVERY)
        {
            return false;
        }
        i.told.insert(part.to_owned(), now);
        true
    }

    /// What `victi-shell msg status` adds to a group's line: for a host,
    /// its restarts after a protocol error; for a scene, its errors.
    pub fn status_words(&self, key: &str, say_name: &str, host: bool) -> String {
        let n = if host {
            self.of_host(key)
        } else {
            self.of_scene(say_name)
        };
        match (n, host) {
            (0, _) => String::new(),
            (1, true) => " · restarted once after a protocol error".into(),
            (n, true) => format!(" · restarted {n} times after a protocol error"),
            (1, false) => " · broke the Wayland protocol once".into(),
            (n, false) => format!(" · broke the Wayland protocol {n} times"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hosts_line_names_the_scene() {
        let line = "host   · the compositor ended the connection over a protocol error of scene victi-bar-DP-1 (wl_surface@208: error 2: buffer size): every scene leaves with it, and the host exits with 1 for its keeper to start it again";
        assert_eq!(culprit(line), Some("victi-bar-DP-1"));
        assert_eq!(
            culprit("host · the compositor ended the connection over a protocol error of scene right"),
            Some("right")
        );
        // An error of no scene's object, a scene's own words, nothing.
        assert_eq!(
            culprit("host   · the compositor ended the connection over a protocol error of an object of no scene (x)"),
            None
        );
        assert_eq!(
            culprit("bar    · print: the compositor ended the connection over a protocol error of scene victi-osd ("),
            None
        );
        assert_eq!(culprit("host   · victi-bar: exited"), None);
        assert_eq!(
            culprit("host   · the compositor ended the connection over a protocol error of scene a/b (x)"),
            None
        );
    }

    #[test]
    fn errors_are_counted_by_scene_and_host() {
        let f = Faults::default();
        assert_eq!(f.status_words("host:victi-host", "victi-host", true), "");
        f.heard("host:victi-host", "victi-bar-DP-1");
        f.heard("host:victi-host", "victi-bar-DP-1");
        f.heard("host:victi-host", "victi-osd");
        assert_eq!(f.of_scene("victi-bar-DP-1"), 2);
        assert_eq!(f.of_host("host:victi-host"), 3);
        assert_eq!(
            f.status_words("host:victi-host", "victi-host", true),
            " · restarted 3 times after a protocol error"
        );
        assert_eq!(
            f.status_words("bar:DP-1", "victi-bar-DP-1", false),
            " · broke the Wayland protocol 2 times"
        );
        assert_eq!(
            f.status_words("osd", "victi-osd", false),
            " · broke the Wayland protocol once"
        );
        assert_eq!(f.take().len(), 3);
        assert!(f.take().is_empty());
    }

    /// Once per part and hour: a part that keeps breaking is not a stream
    /// of notifications.
    #[test]
    fn the_person_is_told_once_in_a_while() {
        let f = Faults::default();
        let t0 = Instant::now();
        assert!(f.tell("bar", t0));
        assert!(!f.tell("bar", t0 + Duration::from_secs(5)));
        assert!(f.tell("launcher", t0 + Duration::from_secs(5)));
        assert!(!f.tell("bar", t0 + TELL_EVERY - Duration::from_secs(1)));
        assert!(f.tell("bar", t0 + TELL_EVERY));
        assert_eq!(summary("bar"), "The bar part restarted after an error");
        assert_eq!(part_name(&Kind::Bar(Some("DP-1".into()))), "bar");
        assert_eq!(part_name(&Kind::Component("weather".into())), "weather");
    }
}
