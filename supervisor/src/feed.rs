//! What the supervisor tells running scenes: feeds of lines that are pushed
//! again whenever they change, and inboxes of lines said once.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Rung whenever something a group of scenes waits for may have happened: a
/// feed changed, an order came, a group was asked to stop, a child exited, a
/// process started (a host that came back). The groups sleep on it instead
/// of looking every few milliseconds, so an idle shell does not wake.
pub struct Bell {
    rung: Mutex<u64>,
    changed: Condvar,
}

/// The one bell of the supervisor's groups.
pub static BELL: Bell = Bell::new();

impl Bell {
    pub const fn new() -> Bell {
        Bell {
            rung: Mutex::new(0),
            changed: Condvar::new(),
        }
    }

    pub fn ring(&self) {
        *self.rung.lock().unwrap() += 1;
        self.changed.notify_all();
    }

    /// How often it has rung: taken before looking at what it rings for,
    /// and given to [`Bell::wait`], nothing rung in between is missed.
    pub fn heard(&self) -> u64 {
        *self.rung.lock().unwrap()
    }

    /// Sleeps until it rings after `seen`, or until `deadline` (`None`: no
    /// limit); returns how often it has rung now.
    pub fn wait(&self, seen: u64, deadline: Option<Instant>) -> u64 {
        let guard = self.rung.lock().unwrap();
        let guard = match deadline {
            None => self.changed.wait_while(guard, |n| *n == seen).unwrap(),
            Some(d) => {
                let left = d.saturating_duration_since(Instant::now());
                self.changed.wait_timeout_while(guard, left, |n| *n == seen).unwrap().0
            }
        };
        *guard
    }
}

/// Lines (`fact NAME VALUE`, `text NAME VALUE`) that hold a scene's view of
/// something: the theme, the bar's settings, the window manager's state. A
/// group pushes all of them to its scene when the version moves, and again
/// whenever the scene is started anew.
#[derive(Default)]
pub struct Feed {
    state: Mutex<(u64, Vec<String>)>,
}

impl Feed {
    pub fn new(lines: Vec<String>) -> Feed {
        let feed = Feed::default();
        feed.set(lines);
        feed
    }

    /// Replaces the lines. The version moves only when they changed.
    pub fn set(&self, lines: Vec<String>) {
        let mut s = self.state.lock().unwrap();
        if s.1 != lines {
            s.0 += 1;
            s.1 = lines;
            drop(s);
            BELL.ring();
        }
    }

    /// The version: 0 until the first `set`, moved by every change.
    pub fn version(&self) -> u64 {
        self.state.lock().unwrap().0
    }

    /// The version (0 until the first `set`) and the lines.
    pub fn snapshot(&self) -> (u64, Vec<String>) {
        self.state.lock().unwrap().clone()
    }
}

/// Lines to say once (`emit toggle`), in order, to whichever process of the
/// group runs next. What waits too long is dropped: an order given while the
/// scene was down for a minute is not one to carry out later.
#[derive(Default)]
pub struct Inbox {
    queue: Mutex<VecDeque<(std::time::Instant, String)>>,
    changed: Condvar,
}

/// How long an order waits for a scene that is not up.
pub const INBOX_PATIENCE: Duration = Duration::from_secs(5);

impl Inbox {
    pub fn push(&self, line: String) {
        self.queue.lock().unwrap().push_back((std::time::Instant::now(), line));
        self.changed.notify_all();
        BELL.ring();
    }

    /// Everything waiting that is still fresh, oldest first.
    pub fn take(&self) -> Vec<String> {
        let mut q = self.queue.lock().unwrap();
        q.drain(..)
            .filter(|(at, _)| at.elapsed() <= INBOX_PATIENCE)
            .map(|(_, l)| l)
            .collect()
    }

    /// Puts lines back at the front, when they could not be said.
    pub fn put_back(&self, lines: Vec<String>) {
        let mut q = self.queue.lock().unwrap();
        for line in lines.into_iter().rev() {
            q.push_front((std::time::Instant::now(), line));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.lock().unwrap().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_moves_its_version_only_on_change() {
        let f = Feed::default();
        assert_eq!(f.snapshot().0, 0);
        f.set(vec!["fact a 1".into()]);
        f.set(vec!["fact a 1".into()]);
        assert_eq!(f.snapshot(), (1, vec!["fact a 1".to_owned()]));
        f.set(vec!["fact a 2".into()]);
        assert_eq!(f.snapshot().0, 2);
    }

    #[test]
    fn an_inbox_gives_its_lines_once_in_order() {
        let i = Inbox::default();
        i.push("emit a".into());
        i.push("emit b".into());
        assert_eq!(i.take(), ["emit a", "emit b"]);
        assert!(i.take().is_empty());
        i.put_back(vec!["emit c".into(), "emit d".into()]);
        i.push("emit e".into());
        assert_eq!(i.take(), ["emit c", "emit d", "emit e"]);
    }

    #[test]
    fn the_bell_wakes_a_sleeper_and_is_not_missed() {
        let bell = std::sync::Arc::new(Bell::new());
        let seen = bell.heard();
        // Rung before the wait: the wait returns at once.
        bell.ring();
        assert_eq!(bell.wait(seen, None), seen + 1);
        // Not rung: the deadline ends it.
        let t = Instant::now();
        assert_eq!(bell.wait(seen + 1, Some(t + Duration::from_millis(50))), seen + 1);
        assert!(t.elapsed() >= Duration::from_millis(50));
        // Rung from another thread while it sleeps.
        let other = bell.clone();
        let ringer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            other.ring();
        });
        let t = Instant::now();
        assert_eq!(bell.wait(seen + 1, None), seen + 2);
        assert!(t.elapsed() < Duration::from_secs(5));
        ringer.join().unwrap();
    }

    #[test]
    fn a_changed_feed_and_an_order_ring_the_bell() {
        let seen = BELL.heard();
        let f = Feed::default();
        f.set(vec!["fact x 1".into()]);
        assert!(BELL.heard() > seen);
        let seen = BELL.heard();
        Inbox::default().push("emit y".into());
        assert!(BELL.heard() > seen);
    }
}
