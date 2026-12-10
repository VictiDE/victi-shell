//! Plugins' window thumbnails (victi-session's docs/plugins.md, "Window
//! thumbnails", grant `window_thumbnails`).
//!
//! A plugin puts `kit.thumbnail{window = ID}` in its popup: an opaque
//! handle, the id of a window as its `windows` read gives it. The pixels
//! never reach its process: the shell captures the window (`crate::wl::thumbs`,
//! by the window's capture identifier, which metator says and which no
//! plugin is told), makes it small, writes it into its own runtime folder
//! and tells the popup's scene the file (`text plugins.thumbs`), which
//! draws it in the row's place. The plugin can place a thumbnail and hear
//! it pressed; it cannot read it back, name its file, draw it on its canvas
//! or send it anywhere.
//!
//! Everything is decided here, on the serving side, at every change
//! ([`plan`]):
//!
//! - only the popup open now, of a plugin that runs, has the grant in its
//!   approved manifest and was not stopped by the person (the bar's
//!   indicator, "stop"), shows live thumbnails; nothing is captured for a
//!   closed popup, a widget, a plugin turned off, hung or failed;
//! - never while the session is locked: every thumbnail is a blank plate;
//! - never a window metator says is secret (a window rule's `secret`, the
//!   password, polkit and secret prompts, the portal's pickers), checked
//!   again here against victi-config's list: a blank plate with the app's
//!   icon. The lock and the shell's own dialogs are not windows at all;
//! - at most [`victi_config::plugin::manifest::MAX_THUMBNAILS`] a popup,
//!   320 pixels on the longest side, four a second a window
//!   (`crate::wl::thumbs`).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use serde_json::{Value, json};
use victi_config::plugin::manifest::MAX_THUMBNAILS;

use super::{Plugins, kit};
use crate::picture::Image;

/// What the shell knows of a window for thumbnails (metator's state; none
/// of it is told to a plugin but `id`, which its `windows` read gives).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Win {
    pub id: String,
    pub app_id: String,
    /// Its capture identifier; empty until metator says it.
    pub capture: String,
    pub secret: bool,
}

impl Win {
    pub fn of(g: &crate::metator::WindowGeom) -> Win {
        Win {
            id: g.window.clone(),
            app_id: g.app_id.clone(),
            capture: g.capture.clone(),
            secret: g.secret,
        }
    }
}

/// What one thumbnail of the open popup shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// The window, live, captured by its capture identifier.
    Live { capture: String, app_id: String },
    /// A blank plate with the app's icon.
    Blank { app_id: String },
    /// No such window: an empty plate.
    Gone,
}

/// What each thumbnail of a popup shows (`ids`, the windows its rows name,
/// in order): `may` is whether the plugin may show live ones now (it runs,
/// has the grant, was not stopped).
pub fn plan(ids: &[String], may: bool, locked: bool, windows: &[Win]) -> Vec<Shown> {
    ids.iter()
        .take(MAX_THUMBNAILS)
        .map(|id| match windows.iter().find(|w| w.id == *id) {
            None => Shown::Gone,
            Some(w)
                if !may
                    || locked
                    || w.secret
                    || w.capture.is_empty()
                    || victi_config::plugin::keys::protected_app(&w.app_id) =>
            {
                Shown::Blank {
                    app_id: w.app_id.clone(),
                }
            }
            Some(w) => Shown::Live {
                capture: w.capture.clone(),
                app_id: w.app_id.clone(),
            },
        })
        .collect()
}

/// The windows a popup's rows name, in order.
pub fn windows_of(blocks: &Value) -> Vec<String> {
    kit::flatten(blocks.as_array().map_or(&[][..], Vec::as_slice))
        .iter()
        .filter(|r| r["kind"] == "thumbnail")
        .filter_map(|r| r["item"].as_str().map(str::to_owned))
        .collect()
}

#[derive(Default)]
pub struct Thumbs {
    windows: Vec<Win>,
    locked: bool,
    /// Plugins the person stopped for the session (the bar's indicator).
    pub(super) stopped: BTreeSet<String>,
    dir: Option<PathBuf>,
    worker: Option<crate::wl::thumbs::Worker>,
    /// The capture identifiers being captured, and whose popup.
    live: Vec<String>,
    key: String,
    shown: Vec<Shown>,
    /// The picture each slot's file holds now: whose (capture identifier)
    /// and its version. One file a slot (`thumb-N.png`), written whole
    /// again and again and told with `?version`, so the scene loads it
    /// into the same place each time.
    files: [Option<(String, u64)>; MAX_THUMBNAILS],
    /// The newest picture of each window shown live (PNG), to put in its
    /// slot again when the rows move: a window that does not change sends
    /// no new one.
    last: HashMap<String, Vec<u8>>,
    seq: u64,
    /// Pictures written since the start (for `msg plugin thumbs` and tests).
    written: u64,
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        for slot in 0..MAX_THUMBNAILS {
            self.clear(slot);
        }
    }
}

impl Thumbs {
    fn file(&self, slot: usize) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(format!("thumb-{slot}.png")))
    }

    fn clear(&mut self, slot: usize) {
        if self.files[slot].take().is_some()
            && let Some(f) = self.file(slot)
        {
            let _ = std::fs::remove_file(f);
        }
    }

    /// Each window shown live whose picture no slot holds gets its newest
    /// one written into the first slot that shows it.
    fn place(&mut self) {
        for slot in 0..self.shown.len().min(MAX_THUMBNAILS) {
            let Shown::Live { capture, .. } = &self.shown[slot] else {
                continue;
            };
            if self.files.iter().flatten().any(|(c, _)| c == capture) {
                continue;
            }
            let (Some(png), Some(path)) = (self.last.get(capture), self.file(slot)) else {
                continue;
            };
            if crate::picture::write_whole(&path, png).is_ok() {
                self.seq += 1;
                self.files[slot] = Some((capture.clone(), self.seq));
                self.written += 1;
            }
        }
    }

    /// No picture of the window is kept any more (it is no longer shown
    /// live: secret now, gone, stopped, locked).
    fn forget(&mut self, capture: &str) {
        self.last.remove(capture);
        for slot in 0..MAX_THUMBNAILS {
            if self.files[slot].as_ref().is_some_and(|(c, _)| c == capture) {
                self.clear(slot);
            }
        }
    }
}

impl Plugins {
    /// Where thumbnails are written: a folder of the supervisor's own
    /// runtime folder (private to the person).
    pub fn set_thumbs_dir(&self, dir: PathBuf) {
        // The person's alone, as the folder it is in: made 0700, or made so.
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let made = std::fs::DirBuilder::new().mode(0o700).create(&dir);
        if made.is_err() {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        self.thumbs.lock().unwrap().dir = Some(dir);
    }

    /// metator's windows changed.
    pub fn thumbs_windows(&self, windows: Vec<Win>) {
        {
            let mut t = self.thumbs.lock().unwrap();
            if t.windows == windows {
                return;
            }
            t.windows = windows;
        }
        self.thumbs_check();
    }

    /// The session locked or unlocked (victi-lock's word): while locked,
    /// nothing is captured.
    pub fn set_locked(&self, locked: bool) {
        self.thumbs.lock().unwrap().locked = locked;
        self.thumbs_check();
    }

    /// Whether `id` may show live thumbnails now: it runs, its approved
    /// manifest grants them, and the person did not stop it.
    fn thumbs_may(&self, id: &str) -> bool {
        let stopped = self.thumbs.lock().unwrap().stopped.contains(id);
        !stopped
            && self
                .with(id, |e| {
                    // A plugin run from its folder (`victi-plugin run`) is not
                    // approved: it shows blank plates, as remaps it has none.
                    e.state == "running" && e.approved && e.plugin.manifest.permissions.window_thumbnails
                })
                .unwrap_or(false)
    }

    /// Works out what the open popup's thumbnails show, starts or stops
    /// the captures that takes, and tells the popup's scene.
    pub(super) fn thumbs_check(&self) {
        let open = self.popup_open.lock().unwrap().as_ref().map(|o| o.key.clone());
        let (key, ids, may) = match &open {
            Some(k) => {
                let ids = self.with(k, |e| windows_of(&e.popup)).unwrap_or_default();
                (k.clone(), ids, self.thumbs_may(k))
            }
            None => (String::new(), Vec::new(), false),
        };
        let mut t = self.thumbs.lock().unwrap();
        let was_live = (!t.live.is_empty()).then(|| t.key.clone());
        let shown = plan(&ids, may, t.locked, &t.windows);
        let live: Vec<String> = shown
            .iter()
            .filter_map(|s| match s {
                Shown::Live { capture, .. } => Some(capture.clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        // A slot whose file holds a window it no longer shows live is
        // emptied (a window made secret leaves no picture behind).
        for slot in 0..MAX_THUMBNAILS {
            let keep = match (&t.files[slot], shown.get(slot)) {
                (Some((c, _)), Some(Shown::Live { capture, .. })) => c == capture,
                (None, _) => true,
                _ => false,
            };
            if !keep {
                t.clear(slot);
            }
        }
        if live != t.live {
            for old in t.live.clone() {
                if !live.contains(&old) {
                    t.forget(&old);
                }
            }
            t.live = live.clone();
            if live.is_empty() {
                // No thread, no connection while nothing is wanted.
                t.worker = None;
            } else {
                if t.worker.is_none() {
                    let me = self.me.clone();
                    t.worker = crate::wl::thumbs::start(Box::new(move |capture, img| {
                        if let Some(p) = me.upgrade() {
                            p.thumb_frame(capture, img);
                        }
                    }));
                }
                if let Some(w) = &t.worker {
                    w.set(live);
                }
            }
        }
        t.key = key;
        t.shown = shown;
        t.place();
        let lines = thumbs_lines(&t);
        let now_live = (!t.live.is_empty()).then(|| t.key.clone());
        drop(t);
        self.thumbs_feed.set(lines);
        // The bar's item comes or goes with live thumbnails.
        if was_live != now_live {
            self.sampling_changed();
        }
    }

    /// A picture of a window came from the capture thread: kept only while
    /// that window is still shown live, written into the file of the first
    /// slot that shows it, and told to the scene.
    fn thumb_frame(&self, capture: &str, img: Image) {
        let side = victi_config::plugin::manifest::THUMBNAIL_SIDE;
        if img.width > side || img.height > side {
            return;
        }
        let Ok(png) = img.encode_png(true) else { return };
        let mut t = self.thumbs.lock().unwrap();
        if !t.live.iter().any(|c| c == capture) {
            return;
        }
        t.last.insert(capture.to_owned(), png);
        // Written again: every slot that holds it now holds the new one.
        for f in t.files.iter_mut() {
            if f.as_ref().is_some_and(|(c, _)| c == capture) {
                *f = None;
            }
        }
        t.place();
        let lines = thumbs_lines(&t);
        drop(t);
        self.thumbs_feed.set(lines);
    }

    /// The person's "stop" for a plugin's thumbnails and colour sampling,
    /// for the session (Settings shows it until turned on again).
    pub fn sampling_stop(&self, id: &str) {
        self.thumbs.lock().unwrap().stopped.insert(id.to_owned());
        self.thumbs_check();
        self.publish();
    }

    /// Turned on again (Settings' switch).
    pub fn sampling_resume(&self, id: &str) {
        self.thumbs.lock().unwrap().stopped.remove(id);
        self.thumbs_check();
        self.publish();
    }

    /// The plugins stopped for the session.
    pub fn sampling_stopped(&self) -> Vec<String> {
        self.thumbs.lock().unwrap().stopped.iter().cloned().collect()
    }

    /// The plugins that hold live thumbnails now (for the indicator).
    pub fn thumbs_live(&self) -> Option<String> {
        let t = self.thumbs.lock().unwrap();
        (!t.live.is_empty()).then(|| t.key.clone())
    }

    /// For `msg plugin thumbs`: what is shown and how many pictures were
    /// written.
    pub fn thumbs_status(&self) -> Value {
        let t = self.thumbs.lock().unwrap();
        json!({
            "key": t.key,
            "live": t.live.len(),
            "written": t.written,
            "worker": t.worker.is_some(),
            "locked": t.locked,
            "stopped": t.stopped.iter().collect::<Vec<_>>(),
            "shown": t.shown.iter().map(|s| match s {
                Shown::Live { app_id, .. } => json!({ "live": true, "app": app_id }),
                Shown::Blank { app_id } => json!({ "live": false, "app": app_id }),
                Shown::Gone => json!({ "live": false, "app": "" }),
            }).collect::<Vec<_>>(),
        })
    }
}

/// The popup's scene's lines: whose popup, and for each thumbnail the file
/// of its newest picture (`""` until one came, and for a blank plate) and
/// the app whose icon a blank plate shows.
fn thumbs_lines(t: &Thumbs) -> Vec<String> {
    let rows: Vec<Value> = t
        .shown
        .iter()
        .map(|s| match s {
            Shown::Live { capture, app_id } => {
                let p = (0..MAX_THUMBNAILS)
                    .find_map(|slot| match &t.files[slot] {
                        Some((c, v)) if c == capture => t.file(slot).map(|f| format!("{}?{v}", f.to_string_lossy())),
                        _ => None,
                    })
                    .unwrap_or_default();
                json!({ "p": p, "app": app_id, "live": true })
            }
            Shown::Blank { app_id } => json!({ "p": "", "app": app_id, "live": false }),
            Shown::Gone => json!({ "p": "", "app": "", "live": false }),
        })
        .collect();
    vec![format!("text plugins.thumbs {}", json!({ "key": t.key, "t": rows }))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: &str, app: &str, capture: &str, secret: bool) -> Win {
        Win {
            id: id.into(),
            app_id: app.into(),
            capture: capture.into(),
            secret,
        }
    }

    /// Live only for a plugin that may, while unlocked, of a window that is
    /// neither secret nor a protected prompt and that has a capture
    /// identifier; otherwise a blank plate with its app's icon; nothing for
    /// a window that is not there.
    #[test]
    fn what_a_thumbnail_shows_is_decided_here() {
        let windows = vec![
            win("w1", "foot", "c1", false),
            win("w2", "org.keepassxc.KeePassXC", "c2", true),
            win("w3", "gcr-prompter", "c3", false),
            win("w4", "firefox", "", false),
            win("w5", "polkit-gnome-authentication-agent-1", "c5", false),
        ];
        let ids: Vec<String> = ["w1", "w2", "w3", "w4", "w5", "nope"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let p = plan(&ids, true, false, &windows);
        assert_eq!(
            p[0],
            Shown::Live {
                capture: "c1".into(),
                app_id: "foot".into()
            }
        );
        for (i, app) in [
            (1, "org.keepassxc.KeePassXC"),
            (2, "gcr-prompter"),
            (3, "firefox"),
            (4, "polkit-gnome-authentication-agent-1"),
        ] {
            assert_eq!(p[i], Shown::Blank { app_id: app.into() }, "{app}");
        }
        assert_eq!(p[5], Shown::Gone);
        // Locked, or a plugin that may not: nothing live at all.
        for (may, locked) in [(true, true), (false, false)] {
            assert!(
                plan(&ids, may, locked, &windows)
                    .iter()
                    .all(|s| !matches!(s, Shown::Live { .. }))
            );
        }
        // At most eight.
        let many: Vec<String> = (0..20).map(|_| "w1".to_string()).collect();
        assert_eq!(plan(&many, true, false, &windows).len(), MAX_THUMBNAILS);
    }

    #[test]
    fn the_windows_a_popup_names() {
        let tree = json!([
            { "type": "text", "text": "Windows" },
            { "type": "thumbnail", "window": "w1", "label": "", "id": "" },
            { "type": "card", "items": [ { "type": "thumbnail", "window": "w2", "label": "", "id": "" } ] },
        ]);
        assert_eq!(windows_of(&tree), vec!["w1".to_string(), "w2".to_string()]);
    }
}
