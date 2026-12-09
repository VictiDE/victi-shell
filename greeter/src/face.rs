//! The look's face for the login screen: the face of the system look the
//! administrator chose (src/choice.rs), layered between the login screen's
//! backdrop and its card, as the lock layers its own (lock/src/face.rs; the
//! lock's faceshow.rs, facework.rs, facebox.rs, facerelay.rs and
//! facewire.rs are compiled in here).
//!
//! The login screen's own scene always runs: its backdrop, its card (the
//! people, the question, the field, the buttons), its bar and menus. A face
//! draws the clock, the date, the host's name, the wallpaper's treatment,
//! in a worker process of its own (the lock's box: no network, no program,
//! no file but its own and the system's), run as the greeter's user as the
//! login screen is. The card goes where the look chose (`[greeter] anchor`),
//! drawn opaque above the face. The face is told read-only facts and texts
//! (victi-config's `GREETER_FACTS`, `GREETER_TEXTS`), never a key, never
//! the pointer, never who is picked, never an answer typed. It is checked
//! and loaded on a thread of its own as the login screen starts (only a
//! system look's, only root's and writable by nobody else, a check in a
//! process of its own, 3 s at most): the login screen's own face shows
//! meanwhile, and stays if the face does not pass, is not the one chosen,
//! fails or is slow.

use std::{
    io::Read,
    os::fd::{AsRawFd, RawFd},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
};

pub use crate::faceshow::Face;

/// The face being checked and loaded.
pub struct Loading {
    rx: Receiver<Result<Option<Face>, String>>,
    wake: Option<UnixStream>,
}

/// Starts checking and loading the chosen face (if one is chosen in
/// `config_dir`) for the login screen's scene at `scene`, its copy in `dest`.
pub fn start(config_dir: &Path, scene: &Path, dest: PathBuf) -> Loading {
    let (tx, rx) = channel();
    let (wake, ring) = match UnixStream::pair() {
        Ok((a, b)) => {
            let _ = a.set_nonblocking(true);
            (Some(a), Some(b))
        }
        Err(_) => (None, None),
    };
    let (config_dir, scene) = (config_dir.to_owned(), scene.to_owned());
    let spawned = std::thread::Builder::new().name("greeter-face".into()).spawn(move || {
        let _ = tx.send(load(&config_dir, &scene, &dest));
        if let Some(ring) = ring {
            use std::io::Write;
            let _ = (&ring).write_all(&[1]);
        }
    });
    if let Err(e) = spawned {
        let (tx, rx2) = channel();
        let _ = tx.send(Err(format!("no thread to load it on: {e}")));
        return Loading { rx: rx2, wake: None };
    }
    Loading { rx, wake }
}

/// Whether the administrator chose a face (the login screen then makes a
/// surface for it on every monitor).
pub fn chosen(config_dir: &Path) -> bool {
    config_dir.join(crate::choice::FILE).exists()
}

fn load(config_dir: &Path, scene: &Path, dest: &Path) -> Result<Option<Face>, String> {
    let Some(choice) = crate::choice::read(config_dir)? else {
        return Ok(None);
    };
    let (dir, rel, c, l) = crate::choice::checked(&choice.look)?;
    if c.hash != choice.hash {
        return Err(
            "its files are not the ones the administrator chose (`victi-greeter-session set-face` chooses them again)"
                .into(),
        );
    }
    let root = scene
        .parent()
        .and_then(Path::parent)
        .ok_or("the login screen's scene is not in a folder of scenes")?;
    let _ = rel;
    let face = crate::faceshow::load(
        &choice.look,
        &dir,
        &l.manifest,
        victi_config::look::manifest::FaceOf::Greeter,
        root,
        dest,
    )?;
    if face.hash() != choice.hash {
        return Err("its files changed while it was loaded".into());
    }
    face.still_as_checked()?;
    // Owned as it must be still, now its copy is made.
    crate::choice::checked(&choice.look)?;
    face.ready_said();
    Ok(Some(face))
}

impl Loading {
    pub fn wake_fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// The face (or none chosen, or why it is not shown), once loaded.
    pub fn poll(&mut self) -> Option<Result<Option<Face>, String>> {
        let got = match self.rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("its thread ended".into()),
        };
        if let Some(w) = &self.wake {
            let _ = (&*w).read(&mut [0u8; 8]);
        }
        Some(got)
    }
}

/// Where the face's copy goes: the login screen's private runtime folder
/// (limen's, in kiosk mode), else its state folder.
pub fn copy_dir(state_dir: &Path) -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(|| state_dir.join("cache"));
    base.join(format!("victi-greeter-face-{}", std::process::id()))
}

/// What the face is told of what the login screen shows, from the scene's
/// own values: the contract's names only (victi-config's `GREETER_FACTS`,
/// `GREETER_TEXTS`). Nothing typed, nor its count, nor who is picked, nor
/// what happened.
pub fn values(scene_values: &[crate::scene::Value]) -> Vec<(bool, String, String)> {
    use crate::scene::Value;
    let mut out = Vec::new();
    for v in scene_values {
        let (text, name, value) = match v {
            Value::Fact(n, v) => (false, n.as_str(), v.as_str()),
            Value::Text(n, v) => (true, n.as_str(), v.as_str()),
        };
        match name {
            "layouts" | "layout_name" | "clock_text" | "date_text" | "host_name" | "wall.kind" | "wall.file"
            | "wall.r" | "wall.g" | "wall.b" | "wall.contain" => out.push((text, name.into(), value.into())),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use victi_config::look::face as lf;

    /// The face is told the contract's names and nothing else: never what
    /// is typed, its count, or the question's answer.
    #[test]
    fn the_face_hears_the_contract_and_nothing_typed() {
        let (g, _) = crate::state::Greeter::new(
            vec![crate::users::named("alice")],
            vec![],
            crate::sessions::Wrappers::default(),
            crate::memory::Memory::default(),
        );
        let shown = g.shown(std::time::Instant::now());
        let around = crate::scene::Around::default();
        let all = crate::scene::values(&shown, &around);
        let told = values(&all);
        assert!(!told.is_empty());
        for (text, name, _) in &told {
            let (facts, texts) = lf::contract(lf::Target::Greeter);
            if *text {
                assert!(texts.contains(&name.as_str()), "{name} is not a text of the contract");
            } else {
                assert!(facts.contains(&name.as_str()), "{name} is not a fact of the contract");
            }
            assert!(
                ![
                    "dots",
                    "typed",
                    "prompt",
                    "secret",
                    "user_name",
                    "busy",
                    "failed",
                    "caps",
                    "phase",
                    "message"
                ]
                .contains(&name.as_str())
            );
        }
    }
}
