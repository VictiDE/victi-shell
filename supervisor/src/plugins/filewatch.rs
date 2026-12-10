//! Each running plugin's files, watched (inotify): when what is in its
//! folder is no longer what was approved (its hash changed), it is stopped
//! at once and marked "changed: approve again", whatever it was doing. A
//! plugin run with `victi-plugin run DIR` (`dev`) is started again instead.
//!
//! One thread, only while some plugin runs, asleep in poll until the
//! kernel says a file changed or the set of plugins changes: no plugin, no
//! thread; nothing written, no wake-up.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use victi_config::plugin::{self, Readiness};

use super::Plugins;
use super::system::{Bell, wait_on};
use crate::files::watch::Inotify;

/// How many folders of one plugin are watched (deeper or more: the folder
/// itself and the first ones).
const MAX_DIRS: usize = 64;
/// How deep below a plugin's folder.
const MAX_DEPTH: usize = 6;
/// What is written together is looked at together.
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct Watch {
    /// The plugins to watch: their folders, and whether each is run from a
    /// folder in development (started again on a change, not stopped).
    pub want: BTreeMap<String, (PathBuf, bool)>,
    bell: Option<Arc<Bell>>,
}

/// Every folder below `dir` (itself first), not following links.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![dir.to_owned()];
    let mut i = 0;
    let mut depth = vec![0usize];
    while i < out.len() && out.len() < MAX_DIRS {
        let d = out[i].clone();
        let level = depth[i];
        i += 1;
        if level >= MAX_DEPTH {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut subs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect();
        subs.sort();
        for s in subs {
            if out.len() >= MAX_DIRS {
                break;
            }
            out.push(s);
            depth.push(level + 1);
        }
    }
    out
}

impl Plugins {
    /// The plugins whose host runs now, watched; the thread started when
    /// the first is and ended after the last.
    pub(super) fn files_check(&self) {
        let want: BTreeMap<String, (PathBuf, bool)> = {
            let inner = self.inner.lock().unwrap();
            inner
                .entries
                .iter()
                .filter(|(_, e)| (e.tx.is_some() || e.dev) && !e.plugin.dir.as_os_str().is_empty())
                .map(|(id, e)| (id.clone(), (e.plugin.dir.clone(), e.dev)))
                .collect()
        };
        let mut w = self.files.lock().unwrap();
        if w.want == want {
            return;
        }
        w.want = want;
        if let Some(b) = &w.bell {
            b.ring();
            return;
        }
        if w.want.is_empty() {
            return;
        }
        let Some(bell) = Bell::new() else { return };
        w.bell = Some(bell.clone());
        drop(w);
        let me = self.me.clone();
        let spawned = std::thread::Builder::new()
            .name("plugins files".into())
            .spawn(move || watch_files(&me, &bell));
        if spawned.is_err() {
            self.files.lock().unwrap().bell = None;
        }
    }

    /// A plugin's files changed: still the approved ones (a file touched,
    /// written back the same), nothing; not, it stops now and waits to be
    /// approved again. One run from a folder in development starts again.
    fn files_changed(&self, id: &str) {
        let Some((dev, dir)) = self.with(id, |e| (e.dev, e.plugin.dir.clone())) else {
            return;
        };
        if dev {
            eprintln!("victi-shell: plugin {id}: its files changed: started again");
            let _ = self.dev_restart(id, &dir);
            return;
        }
        let still = match plugin::find(id) {
            Ok(p) if p.dir == dir => matches!(plugin::readiness(&p, &plugin::approvals()), Readiness::Runs { .. }),
            _ => false,
        };
        if still {
            return;
        }
        eprintln!("victi-shell: plugin {id}: its files changed: stopped until they are approved again");
        self.with(id, |e| {
            if let Some(tx) = e.tx.take() {
                let _ = tx.send(super::Cmd::Stop);
            }
            e.pid = 0;
            e.state = "needs-approval";
            e.why = "changed: approve again".into();
            e.clear_shown();
        });
        self.sources_check();
        self.files_check();
        self.publish();
    }
}

fn watch_files(me: &std::sync::Weak<Plugins>, bell: &Bell) {
    let Ok(ino) = Inotify::new() else {
        if let Some(p) = me.upgrade() {
            p.files.lock().unwrap().bell = None;
        }
        return;
    };
    // Which plugin each watch is of.
    let mut wds: HashMap<i32, String> = HashMap::new();
    let mut now: BTreeMap<String, (PathBuf, bool)> = BTreeMap::new();
    let Ok(fd) = ino.try_clone_fd() else { return };
    loop {
        // The set to watch, as it is now.
        let want = {
            let Some(p) = me.upgrade() else { return };
            let mut w = p.files.lock().unwrap();
            if w.want.is_empty() {
                w.bell = None;
                return;
            }
            w.want.clone()
        };
        if want != now {
            for wd in wds.keys() {
                ino.remove(*wd);
            }
            wds.clear();
            for (id, (dir, _)) in &want {
                for d in folders(dir) {
                    if let Ok(wd) = ino.add(&d) {
                        wds.insert(wd, id.clone());
                    }
                }
            }
            now = want;
        }
        let (said, _rang) = wait_on(Some(&fd), bell, None);
        if !said {
            continue;
        }
        // Gathered for a moment: an editor writes a file in steps.
        std::thread::sleep(SETTLE);
        let (mut changed, all, again) = sort_events(&ino.read(), &wds);
        if all {
            changed = now.keys().cloned().collect();
        }
        // A folder made or gone: watched again from scratch. Only then: the
        // watches taken off for it say so (`IN_IGNORED`), and were every
        // wake-up to watch again, those would wake the next, for good.
        if again {
            now.clear();
        }
        let Some(p) = me.upgrade() else { return };
        for id in changed {
            p.files_changed(&id);
        }
    }
}

/// What inotify said, sorted: the plugins whose files changed, whether the
/// kernel dropped some (every plugin then), and whether a folder came, went
/// or moved (the folders are then watched again). A watch taken off
/// (`IN_IGNORED`: by `remove`, or its folder gone) is no change.
fn sort_events(events: &[crate::files::watch::Event], wds: &HashMap<i32, String>) -> (Vec<String>, bool, bool) {
    let mut changed: Vec<String> = Vec::new();
    let (mut all, mut again) = (false, false);
    for ev in events {
        if ev.mask & libc::IN_Q_OVERFLOW != 0 {
            all = true;
            again = true;
        }
        if ev.mask & libc::IN_IGNORED != 0 {
            continue;
        }
        if ev.mask & (libc::IN_ISDIR | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
            again = true;
        }
        if let Some(id) = wds.get(&ev.wd)
            && !changed.contains(id)
        {
            changed.push(id.clone());
        }
    }
    (changed, all, again)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Watching a plugin's folders again (as after a folder came or went)
    /// says that the old watches went: that is no change of its files and
    /// asks for no watching again, so the thread goes back to sleep.
    #[test]
    fn watches_taken_off_are_no_change_and_wake_nothing_more() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("lib")).unwrap();
        let ino = Inotify::new().unwrap();
        let mut wds = HashMap::new();
        for d in folders(t.path()) {
            wds.insert(ino.add(&d).unwrap(), "p".to_owned());
        }
        for wd in wds.keys() {
            ino.remove(*wd);
        }
        wds.clear();
        for d in folders(t.path()) {
            wds.insert(ino.add(&d).unwrap(), "p".to_owned());
        }
        let events = ino.read();
        assert!(events.iter().any(|e| e.mask & libc::IN_IGNORED != 0), "{events:?}");
        assert_eq!(sort_events(&events, &wds), (vec![], false, false));
        // A file written is a change; a folder made is one and asks for the
        // folders to be watched again.
        std::fs::write(t.path().join("main.luau"), "return {}").unwrap();
        let (changed, all, again) = sort_events(&ino.read(), &wds);
        assert_eq!((changed, all, again), (vec!["p".to_owned()], false, false));
        std::fs::create_dir(t.path().join("more")).unwrap();
        let (changed, _, again) = sort_events(&ino.read(), &wds);
        assert_eq!((changed, again), (vec!["p".to_owned()], true));
    }

    #[test]
    fn a_plugin_s_folders_are_watched_down_to_a_limit() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("a/b/c/d/e/f/g/h")).unwrap();
        std::fs::create_dir_all(t.path().join("lib")).unwrap();
        let f = folders(t.path());
        assert_eq!(f[0], t.path());
        assert!(f.contains(&t.path().join("lib")));
        assert!(f.contains(&t.path().join("a/b/c/d/e/f")));
        assert!(!f.contains(&t.path().join("a/b/c/d/e/f/g")));
        for i in 0..100 {
            std::fs::create_dir_all(t.path().join(format!("many/{i:03}"))).unwrap();
        }
        assert_eq!(folders(t.path()).len(), MAX_DIRS);
    }
}
