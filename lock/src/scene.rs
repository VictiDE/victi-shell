//! The lock scene (`lock.scn`), shown with scaena's embedding
//! (`pleamar::embed`) on surfaces victi-lock made and gave their roles.
//!
//! One scene for every monitor: monitor slot k shows the plane at
//! (k · [`STRIDE`], 0) on its lock surface (the backdrop) and at
//! (k · [`STRIDE`] + [`CARD`], 0) on the card's subsurface. Facts and texts
//! are sent only when they change.
//!
//! The scene is told to assistive technologies (AT-SPI) as the dialog "Lock
//! screen", with `dots` kept secret ([`ACCESSIBLE_SECRETS`]; lock/README.md,
//! "Accessibility").

use std::{collections::HashMap, sync::Arc};

use pleamar::embed::{Accessible, AccessibleRole, Commit, Events, Host, Instance, Options, Scene, Sheet, TextTo, View};
use victi_config::Appearance;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::theme::{self, Line};

/// How far apart the monitors' pieces are on the scene's plane.
pub const STRIDE: f32 = 16384.0;
/// Where a monitor's card is, from its backdrop.
pub const CARD: f32 = 12288.0;
/// How many monitors the scene draws (`repeat k in 0..4` in lock.scn).
pub const SLOTS: usize = 4;

/// The card's size at the default font size when a scene does not say it
/// (`let card_w` / `let card_h`): only for a scene that is not this one's
/// own, and for the plain surfaces drawn when no scene opens.
pub const FALLBACK_CARD: (f32, f32) = (360.0, 284.0);

/// The lock's window for assistive technologies.
pub const ACCESSIBLE_NAME: &str = "Lock screen";

/// What the scene is told that assistive technologies must never hear, nor
/// anything drawn or worked out from it: how many characters are typed.
pub const ACCESSIBLE_SECRETS: [&str; 1] = ["dots"];

/// The password field's zone: where the keyboard is, for assistive
/// technologies (`Instance::set_focus`).
pub const PASSWORD_ZONE: &str = "password_field";

pub struct LockScene {
    // The instance goes before the host: its render lets go of the surfaces
    // first.
    instance: Instance,
    events: Events,
    host: Arc<Host>,
    sent: HashMap<String, String>,
    /// The card's size at the default font size, as the scene says.
    card: (f32, f32),
    /// The look's face, if it has one and it is still what was checked
    /// (looked at on the scene's thread, as the lock starts).
    pub face: Option<Arc<crate::face::Face>>,
    /// The look's face was refused at this lock (changed since it was checked).
    pub face_refused: bool,
    /// What this lock shows, kept until it ends (its copies with it).
    prepared: Option<Arc<crate::face::Prepared>>,
}

/// What a lock is to show: what the daemon prepared when the look was
/// applied, or (a lock without a daemon) what is to be prepared on the
/// scene's thread, after the lock is asked for.
#[derive(Clone)]
pub enum LookSource {
    Ready(Arc<crate::face::Prepared>),
    Prepare(Option<std::path::PathBuf>),
}

impl LockScene {
    /// Loads and starts the scene: the card's device and the scene's
    /// renderer are made here (after `Host::release_idle`, the graphics
    /// instance and the device are opened again: 0.1 to 0.4 s), so the lock
    /// calls it on a thread of its own ([`LockScene::start`]).
    pub fn open(host: &Arc<Host>, path: &std::path::Path, appearance: &Appearance) -> Result<Self, String> {
        let host = host.clone();
        let events = Events::new().map_err(|e| e.to_string())?;
        let scene = Scene::load(
            path,
            Options {
                reduced_motion: appearance.reduced_motion,
                hot_reload: false,
            },
        )
        .map_err(|e| e.to_string())?;
        // The card's size is the scene's (`let card_w`, `let card_h`), read
        // here so Rust does not write it again.
        let card = (
            scene.let_value("card_w").unwrap_or(FALLBACK_CARD.0),
            scene.let_value("card_h").unwrap_or(FALLBACK_CARD.1),
        );
        let instance = scene.start(&events).map_err(|e| e.to_string())?;
        // The keys are the program's and go to the password field: a screen
        // reader hears that field focused while a lock surface has the
        // keyboard.
        instance.set_focus(Some(PASSWORD_ZONE));
        // Before anything is drawn: `dots` is never told, from the first frame.
        instance.expose(Accessible {
            name: ACCESSIBLE_NAME.into(),
            role: AccessibleRole::Dialog,
            lazy: false,
            secret: ACCESSIBLE_SECRETS.iter().map(|s| (*s).to_owned()).collect(),
        });
        let mut this = Self {
            instance,
            events,
            host,
            sent: HashMap::new(),
            card,
            face: None,
            face_refused: false,
            prepared: None,
        };
        for line in theme::lines(appearance) {
            match line {
                Line::Fact(name, value) => this.fact(&name, &value),
                Line::Text(name, value) => this.text(&name, &value),
            }
        }
        Ok(this)
    }

    /// [`LockScene::open`] on a thread of its own: the lock's loop goes on
    /// meanwhile (it reads `locked`, covers the monitors with plain
    /// surfaces, takes keys) and picks the scene up when it is ready.
    /// `fallback`: the lock's own scene, opened if the look's restyled copy
    /// does not load. The look's face is looked at there too: still what
    /// was checked, or refused for this lock.
    pub fn start(host: &Arc<Host>, look: LookSource, fallback: &std::path::Path, appearance: &Appearance) -> Starting {
        let (tx, rx) = std::sync::mpsc::channel();
        let pair = std::os::unix::net::UnixStream::pair();
        let (host, fallback, appearance) = (host.clone(), fallback.to_owned(), appearance.clone());
        let (wake, ring) = match pair {
            Ok((a, b)) => {
                let _ = a.set_nonblocking(true);
                (Some(a), Some(b))
            }
            Err(e) => {
                eprintln!("victi-lock: no wake-up pipe for the scene's start ({e}); it is looked for every 5 ms");
                (None, None)
            }
        };
        let thread = std::thread::Builder::new().name("lock-scene".into()).spawn(move || {
            let prepared = match look {
                LookSource::Ready(p) => p,
                LookSource::Prepare(config_dir) => Arc::new(crate::face::prepare(&fallback, config_dir.as_deref())),
            };
            let path = prepared.scene.clone();
            let opened = LockScene::open(&host, &path, &appearance).or_else(|e| {
                if path == fallback {
                    return Err(e);
                }
                eprintln!("victi-lock: the look's copy of the scene did not load ({e}); the lock's own");
                LockScene::open(&host, &fallback, &appearance)
            });
            let opened = opened.map(|mut scene| {
                if let Some(face) = &prepared.face {
                    match face.still_as_checked() {
                        Ok(()) => scene.face = Some(face.clone()),
                        Err(e) => {
                            eprintln!(
                                "victi-lock: the face of the look {} is refused at this lock: {e}; the lock's own face",
                                face.id
                            );
                            scene.face_refused = true;
                        }
                    }
                }
                scene.prepared = Some(prepared);
                scene
            });
            let _ = tx.send(opened);
            if let Some(mut ring) = ring {
                use std::io::Write;
                let _ = ring.write_all(&[1]);
            }
        });
        match thread {
            Ok(thread) => Starting {
                rx,
                wake,
                thread: Some(thread),
            },
            Err(e) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = tx.send(Err(format!("no thread to start it on: {e}")));
                Starting {
                    rx,
                    wake: None,
                    thread: None,
                }
            }
        }
    }

    /// The card's size at the default font size, from the scene.
    pub fn card_size(&self) -> (f64, f64) {
        (f64::from(self.card.0), f64::from(self.card.1))
    }

    /// Whether limen draws the card's glass (`limen_materials_v1`).
    pub fn draws_glass(&self) -> bool {
        self.host.draws_glass()
    }

    pub fn fact(&mut self, name: &str, value: &str) {
        let key = format!("fact {name}");
        if self.sent.get(&key).map(String::as_str) != Some(value) {
            self.instance.fact(name, value);
            self.sent.insert(key, value.to_owned());
        }
    }

    pub fn text(&mut self, name: &str, value: &str) {
        let key = format!("text {name}");
        if self.sent.get(&key).map(String::as_str) != Some(value) {
            self.instance.text(name, value);
            self.sent.insert(key, value.to_owned());
        }
    }

    /// The descriptor that is readable while the scene has something to say.
    pub fn events_fd(&self) -> i32 {
        use std::os::fd::AsRawFd;
        self.events.as_raw_fd()
    }

    /// Says in the log what the scene had to say (it stopping, mostly).
    pub fn drain_events(&self) {
        for (_, event) in self.events.drain() {
            match event {
                pleamar::embed::Event::Failed { error } => {
                    eprintln!("victi-lock: the scene stopped: {error}")
                }
                pleamar::embed::Event::ConnectionLost { error } => {
                    eprintln!("victi-lock: the scene lost the connection: {error}")
                }
                _ => {}
            }
        }
    }

    fn view(origin: (f32, f32), size: (u32, u32), scale: f32) -> View {
        View {
            origin,
            size,
            scale,
            // The keyboard is victi-lock's; the card takes no pointer.
            input_region: false,
            ..View::default()
        }
    }

    /// Shows slot `k`'s backdrop on its lock surface.
    pub fn attach_backdrop(
        &self,
        k: usize,
        surface: &WlSurface,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Sheet, String> {
        self.attach(surface, Self::view((k as f32 * STRIDE, 0.0), size, scale))
    }

    /// Shows slot `k`'s card on its subsurface.
    pub fn attach_card(&self, k: usize, surface: &WlSurface, size: (u32, u32), scale: f32) -> Result<Sheet, String> {
        self.attach(surface, Self::view((k as f32 * STRIDE + CARD, 0.0), size, scale))
    }

    /// A sheet whose scene hears no key at all (`TextTo::Nothing`): victi-lock
    /// makes its keys with `Keys::translate` and hands none to a sheet, and
    /// were one ever handed, not even Enter, Escape or a BackSpace's rhythm
    /// would reach the scene.
    fn attach(&self, surface: &WlSurface, view: View) -> Result<Sheet, String> {
        let sheet = self
            .instance
            .attach(&self.host, surface, view)
            .map_err(|e| e.to_string())?;
        sheet.set_text_to(TextTo::Nothing);
        Ok(sheet)
    }

    /// A new size for a sheet; `before` runs on the render's thread right
    /// before the first commit at that size (the lock surface's
    /// `ack_configure` goes there, so no frame of the old size follows it).
    pub fn resize(
        &self,
        sheet: &Sheet,
        size: (u32, u32),
        scale: f32,
        before: impl FnOnce() + Send + 'static,
    ) -> Commit {
        self.instance
            .change()
            .size(sheet, size, scale)
            .before_commit(before)
            .send()
    }

    /// Whether that sheet (a lock surface's backdrop) has the keyboard: for
    /// assistive technologies the lock's window is then the active one. It
    /// gives the scene no key.
    pub fn keyboard_focus(&self, sheet: &Sheet, has: bool) {
        self.instance.keyboard_focus(sheet, has);
    }

    /// Returns once the render has let go of the surface.
    pub fn detach(&self, sheet: Sheet) {
        self.instance.detach(sheet);
    }

    pub fn close(self) {
        let LockScene { instance, prepared, .. } = self;
        instance.close();
        drop(prepared);
    }
}

/// A scene being started on its own thread ([`LockScene::start`]).
pub struct Starting {
    rx: std::sync::mpsc::Receiver<Result<LockScene, String>>,
    /// Readable once the scene (or why it did not start) is there.
    wake: Option<std::os::unix::net::UnixStream>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Starting {
    /// The descriptor that wakes the loop when the start is done.
    pub fn wake_fd(&self) -> Option<i32> {
        use std::os::fd::AsRawFd;
        self.wake.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// The scene, or why it did not start, once that is known.
    pub fn poll(&mut self) -> Option<Result<LockScene, String>> {
        let got = match self.rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("its thread ended".into()),
        };
        self.done();
        Some(got)
    }

    /// Waits for the start to be done (at the end of a lock that ended
    /// before its scene came: it is closed then, before scaena lets go of
    /// the card).
    pub fn wait(mut self) -> Option<LockScene> {
        let got = self.rx.recv().ok().and_then(Result::ok);
        self.done();
        got
    }

    fn done(&mut self) {
        if let Some(mut w) = self.wake.take() {
            use std::io::Read;
            let _ = w.read(&mut [0u8; 8]);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_says_how_big_its_card_is() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lock.scn");
        let scene = Scene::load(
            &path,
            Options {
                reduced_motion: false,
                hot_reload: false,
            },
        )
        .expect("lock.scn loads");
        assert_eq!(scene.let_value("card_w"), Some(360.0));
        assert_eq!(scene.let_value("card_h"), Some(284.0));
        assert_eq!(scene.let_value("no_such_let"), None);
    }

    /// What is kept from assistive technologies is the scene's (a name it
    /// does not have would keep nothing), and it is the count of what is typed.
    #[test]
    fn the_count_of_what_is_typed_is_kept_from_assistive_technologies() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lock.scn");
        let scene = Scene::load(
            &path,
            Options {
                reduced_motion: false,
                hot_reload: false,
            },
        )
        .expect("lock.scn loads");
        assert!(ACCESSIBLE_SECRETS.contains(&"dots"));
        for name in ACCESSIBLE_SECRETS {
            assert!(scene.declares(name), "lock.scn has no {name}");
        }
    }

    /// The password is not in the scene, and the scene says nothing of it to
    /// assistive technology or an agent but the field's name.
    #[test]
    fn the_scene_has_nothing_of_the_password_to_expose() {
        let source =
            std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lock.scn")).unwrap();
        let code: Vec<&str> = source.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        for word in ["input ", "secret", "value:", "checked:", "selected:"] {
            assert!(!code.iter().any(|l| l.contains(word)), "lock.scn must not use {word:?}");
        }
        // The one zone is the field's name, and it is not for an agent's hand;
        // it is where the program says the focus is.
        let zones: Vec<&&str> = code.iter().filter(|l| l.trim_start().starts_with("zone ")).collect();
        assert_eq!(zones.len(), 1, "{zones:?}");
        assert!(zones[0].contains(&format!("zone box {PASSWORD_ZONE} ")), "{zones:?}");
        assert!(
            zones[0].contains("label: \"Password{layout_said}\"") && zones[0].contains("agent: no"),
            "{zones:?}"
        );
    }
}
