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

use std::{collections::HashMap, rc::Rc};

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
pub const FALLBACK_CARD: (f32, f32) = (360.0, 232.0);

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
    host: Rc<Host>,
    sent: HashMap<String, String>,
    /// The card's size at the default font size, as the scene says.
    card: (f32, f32),
}

impl LockScene {
    pub fn open(host: &Rc<Host>, path: &std::path::Path, appearance: &Appearance) -> Result<Self, String> {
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
        };
        for line in theme::lines(appearance) {
            match line {
                Line::Fact(name, value) => this.fact(&name, &value),
                Line::Text(name, value) => this.text(&name, &value),
            }
        }
        Ok(this)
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
        self.instance.close();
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
        assert_eq!(scene.let_value("card_h"), Some(232.0));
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
