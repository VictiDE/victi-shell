//! The copies of scenes the supervisor runs with its settings written in
//! (the bar at its height, the dock at its icon size and magnification, the
//! overlays tuned: `scenefile`), in its own folder under the runtime
//! directory, and when they go.
//!
//! A copy is read by the scenes started from it for as long as they run:
//! scaena watches a scene's files and reloads it when they change, and a
//! hosted scene is added to its host with the copy's path. A copy taken away
//! under a scene that still runs from it is a reload that cannot read its
//! file (`reload · the scene stays as it was: … cannot read …/scenes-dock-48-
//! 110/dock/dock.scn: No such file or directory`), once for each dock on each
//! output, for each step a setting went through; and a copy taken away
//! between a scene being planned and its host reading it is a scene its host
//! refuses. Both were seen in a session whose dock magnification was being
//! tried out: the old copy was removed as soon as the new one was prepared,
//! before the docks that ran from it had been stopped.
//!
//! So a copy is written whole in a folder of its own and put in place in one
//! step ([`Copies::make`]); it is never written over (a copy of the same
//! settings made again while the old one is still kept gets a name of its
//! own); and it goes only when no running scene reads it and no plan has
//! named it for [`KEEP`] ([`Copies::sweep`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a copy no plan names any more is kept: a scene being stopped may
/// still read it (a host lets go of a scene up to 3 s after it is told), and
/// one told to start from it a moment before may not have read it yet.
pub const KEEP: Duration = Duration::from_secs(60);

/// The copies made, each with when a plan last named it.
pub struct Copies {
    own: PathBuf,
    keep: Duration,
    kept: Mutex<Vec<(PathBuf, Instant)>>,
}

impl Copies {
    pub fn new(own: PathBuf) -> Copies {
        Copies::keeping(own, KEEP)
    }

    /// The same, kept that long (shorter in the tests).
    pub fn keeping(own: PathBuf, keep: Duration) -> Copies {
        Copies {
            own,
            keep,
            kept: Mutex::new(Vec::new()),
        }
    }

    /// A copy named `name` in the supervisor's folder (`name-2`, `name-3`…
    /// while a copy by that name is still kept), written by `fill` into a
    /// folder of its own first (`.name.part`), which returns the scene's
    /// path in it, and put in place whole. The scene's path in the copy.
    pub fn make(&self, name: &str, fill: impl FnOnce(&Path) -> Result<PathBuf, String>) -> Result<PathBuf, String> {
        let mut kept = self.kept.lock().unwrap();
        let root = (1..)
            .map(|k| {
                if k == 1 {
                    self.own.join(name)
                } else {
                    self.own.join(format!("{name}-{k}"))
                }
            })
            .find(|r| !r.exists() && !kept.iter().any(|(k, _)| k == r))
            .expect("a free name");
        let part = self.own.join(format!(
            ".{}.part",
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&part);
        let written = fill(&part).and_then(|scene| {
            scene
                .strip_prefix(&part)
                .map(Path::to_path_buf)
                .map_err(|_| format!("{} is not in the copy", scene.display()))
        });
        let inside = match written {
            Ok(inside) => inside,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&part);
                return Err(e);
            }
        };
        if let Err(e) = std::fs::rename(&part, &root) {
            let _ = std::fs::remove_dir_all(&part);
            return Err(format!("putting the copy in place at {}: {e}", root.display()));
        }
        kept.push((root.clone(), Instant::now()));
        Ok(if inside.as_os_str().is_empty() {
            root
        } else {
            root.join(inside)
        })
    }

    /// The plan names these scenes now: the copies they are in are wanted.
    pub fn planned<'a>(&self, scenes: impl IntoIterator<Item = &'a Path>) {
        let now = Instant::now();
        let scenes: Vec<&Path> = scenes.into_iter().collect();
        for (root, last) in self.kept.lock().unwrap().iter_mut() {
            if scenes.iter().any(|s| s.starts_with(&*root)) {
                *last = now;
            }
        }
    }

    /// Removes the copies no plan has named for [`KEEP`] and none of
    /// `running` reads (the arguments every running scene was started with:
    /// a path in a copy among them is a scene that reads it). Their names.
    pub fn sweep<'a>(&self, running: impl IntoIterator<Item = &'a Path>) -> Vec<PathBuf> {
        let running: Vec<&Path> = running.into_iter().collect();
        let mut gone = Vec::new();
        self.kept.lock().unwrap().retain(|(root, last)| {
            let read = running.iter().any(|a| a.starts_with(root));
            if read || last.elapsed() < self.keep {
                return true;
            }
            let _ = std::fs::remove_dir_all(root);
            gone.push(root.clone());
            false
        });
        gone
    }

    /// Every copy kept now.
    #[cfg(test)]
    pub fn roots(&self) -> Vec<PathBuf> {
        self.kept.lock().unwrap().iter().map(|(r, _)| r.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("victi-copies-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn scene(d: &Path, text: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(d.join("dock")).map_err(|e| e.to_string())?;
        let p = d.join("dock/dock.scn");
        std::fs::write(&p, text).map_err(|e| e.to_string())?;
        Ok(p)
    }

    /// A copy is in place whole, under its name; the old one stays while a
    /// scene runs from it or a plan named it within the keep, and goes after.
    #[test]
    fn a_copy_goes_only_once_nothing_reads_it_and_no_plan_has_named_it_for_a_while() {
        let own = dir("keep");
        let c = Copies::keeping(own.clone(), Duration::from_millis(200));
        let a = c.make("scenes-dock-48-110", |d| scene(d, "a")).unwrap();
        assert_eq!(a, own.join("scenes-dock-48-110/dock/dock.scn"));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "a");
        // The plan moves to another copy while the docks still run from the first.
        let b = c.make("scenes-dock-48-120", |d| scene(d, "b")).unwrap();
        c.planned([b.as_path()]);
        let running = [a.clone(), b.clone()];
        std::thread::sleep(Duration::from_millis(300));
        assert!(c.sweep(running.iter().map(PathBuf::as_path)).is_empty());
        assert!(a.exists(), "the copy a running scene reads was removed");
        // The old docks stopped: still kept within the keep after its last plan...
        let c2 = Copies::keeping(own.clone(), Duration::from_secs(60));
        let x = c2.make("scenes-x", |d| scene(d, "x")).unwrap();
        assert!(c2.sweep([]).is_empty() && x.exists());
        // ...and gone after it.
        let gone = c.sweep([b.as_path()]);
        assert_eq!(gone, vec![own.join("scenes-dock-48-110")]);
        assert!(!a.exists() && b.exists());
        let _ = std::fs::remove_dir_all(own);
    }

    /// The same settings again while their old copy is kept: a copy of its
    /// own, never the one a scene may read written over; a copy that cannot
    /// be written leaves nothing behind.
    #[test]
    fn a_copy_is_never_written_over_nor_left_half_written() {
        let own = dir("again");
        let c = Copies::keeping(own.clone(), Duration::from_secs(60));
        let first = c.make("scenes-dock-48-110", |d| scene(d, "first")).unwrap();
        let again = c.make("scenes-dock-48-110", |d| scene(d, "again")).unwrap();
        assert_ne!(first, again);
        assert_eq!(again, own.join("scenes-dock-48-110-2/dock/dock.scn"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(&again).unwrap(), "again");
        let failed = c.make("scenes-dock-48-130", |d| {
            scene(d, "half")?;
            Err("the source is gone".into())
        });
        assert!(failed.is_err());
        assert!(!own.join("scenes-dock-48-130").exists());
        let left: Vec<String> = std::fs::read_dir(&own)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(c.roots().len(), 2);
        let _ = std::fs::remove_dir_all(own);
    }
}
