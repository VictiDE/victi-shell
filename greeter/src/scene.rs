//! The login screen's scene (`greeter.scn`), shown with scaena's embedding
//! (`pleamar::embed`) on surfaces victi-greeter made and gave their roles.
//!
//! One scene for every monitor: monitor slot k shows the plane at
//! (k · [`STRIDE`], 0) on its layer surface (the backdrop), at
//! (k · [`STRIDE`] + [`CARD`], 0) on the card's subsurface, and at
//! (k · [`STRIDE`] + [`CHROME`], 0) on the subsurface above both (the clock,
//! the bar and its menus, on the form's monitor). Facts and texts are sent
//! only when they change.
//!
//! The scene is told to assistive technologies (AT-SPI) as the window
//! "Login", with `dots` kept secret ([`ACCESSIBLE_SECRETS`]).

use std::{collections::HashMap, rc::Rc};

use pleamar::embed::{
    Accessible, AccessibleRole, Commit, Event, Events, Host, Instance, Options, Scene, Sheet, TextTo, View,
};
use victi_config::Appearance;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::{
    state::{Focus, Shown, Ui},
    theme::{self, Line},
};

/// How far apart the monitors' pieces are on the scene's plane.
pub const STRIDE: f32 = 32768.0;
/// Where a monitor's chrome is, from its backdrop (a monitor is at most
/// 8192 logical pixels wide: what the card paints).
pub const CHROME: f32 = 8192.0;
/// Where a monitor's card is, from its backdrop.
pub const CARD: f32 = 16384.0;
/// How many monitors the scene draws (`repeat k in 0..4` in greeter.scn).
pub const SLOTS: usize = 4;
/// The card's size at the default font size when the scene does not say it.
pub const FALLBACK_CARD: (f32, f32) = (400.0, 360.0);
/// How many sessions the scene's menu lists.
pub const SESSION_ROWS: usize = 8;

/// The login screen's window for assistive technologies.
pub const ACCESSIBLE_NAME: &str = "Login";

/// What the scene is told that assistive technologies must never hear, nor
/// anything drawn or worked out from it: how many characters a hidden
/// answer has.
pub const ACCESSIBLE_SECRETS: [&str; 1] = ["dots"];

pub struct GreeterScene {
    // The instance goes before the host: its render lets go of the surfaces first.
    instance: Instance,
    events: Events,
    host: Rc<Host>,
    sent: HashMap<String, String>,
    /// Where the scene was last told the greeter's focus is.
    focus_sent: Option<Option<String>>,
    card: (f32, f32),
}

/// One value for the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Fact(String, String),
    Text(String, String),
}

fn fact(name: impl Into<String>, value: impl ToString) -> Value {
    Value::Fact(name.into(), value.to_string())
}

fn text(name: impl Into<String>, value: impl Into<String>) -> Value {
    Value::Text(name.into(), value.into())
}

/// What else the scene shows besides the state machine's: the keyboard,
/// the clock, the host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Around {
    pub caps: bool,
    pub layouts: bool,
    pub layout_name: String,
    pub clock: String,
    pub date: String,
    pub host: String,
    pub large_text: bool,
    /// The wallpaper of the person last picked.
    pub wall: crate::wallpaper::Shown,
}

/// The facts and texts for what is shown. Never anything typed into a
/// secret field: for that only the count of its characters.
pub fn values(s: &Shown, around: &Around) -> Vec<Value> {
    let mut v = vec![
        fact("view", s.view),
        fact("phase", s.phase),
        fact("rows", s.rows.len()),
        fact("row_sel", s.row_sel),
        fact("more_above", s.more_above),
        fact("more_below", s.more_below),
    ];
    for i in 0..crate::state::ROWS {
        let r = s.rows.get(i);
        v.push(text(format!("r.{i}.name"), r.map_or("", |r| &r.name)));
        v.push(text(format!("r.{i}.login"), r.map_or("", |r| &r.login)));
        v.push(text(format!("r.{i}.initials"), r.map_or("", |r| &r.initials)));
        v.push(text(format!("r.{i}.face"), r.map_or("", |r| &r.face)));
        v.push(fact(format!("r.{i}.has_face"), r.is_some_and(|r| !r.face.is_empty())));
        v.push(fact(format!("r.{i}.hue"), r.map_or(0, |r| r.hue)));
        v.push(fact(format!("r.{i}.other"), r.is_some_and(|r| r.other)));
    }
    v.extend([
        text("who.name", s.who.name.clone()),
        text("who.login", s.who.login.clone()),
        text("who.initials", s.who.initials.clone()),
        text("who.face", s.who.face.clone()),
        fact("who.has_face", !s.who.face.is_empty()),
        fact("who.hue", s.who.hue),
        fact("who.same", s.who.name == s.who.login),
        fact("field", s.field),
        fact("secret", s.secret),
        fact("dots", s.dots),
        text("prompt", s.prompt.clone()),
        text("typed", if s.secret { String::new() } else { s.typed.clone() }),
        fact("notes", s.notes.len()),
    ]);
    for i in 0..crate::state::NOTES {
        let n = s.notes.get(i);
        v.push(text(format!("n.{i}"), n.map_or("", |n| &n.1)));
        v.push(fact(format!("n.{i}.error"), n.is_some_and(|n| n.0)));
    }
    v.extend([
        text("message", s.message.clone()),
        fact("tone", s.tone),
        text("hint", s.hint.clone()),
        fact("focus", s.focus.name()),
        fact("menu", s.menu),
        fact("menu_sel", s.menu_sel),
        fact("confirm", s.confirm.name()),
        fact("sessions", s.sessions.len().min(SESSION_ROWS)),
        fact("session", s.session),
        text("session_name", s.session_name.clone()),
        fact("can_suspend", s.can[0]),
        fact("can_reboot", s.can[1]),
        fact("can_poweroff", s.can[2]),
    ]);
    for i in 0..SESSION_ROWS {
        let e = s.sessions.get(i);
        v.push(text(format!("s.{i}.name"), e.map_or("", |e| &e.0)));
        v.push(fact(format!("s.{i}.x11"), e.is_some_and(|e| e.1 == "x11")));
    }
    v.extend([
        fact("caps", around.caps),
        fact("layouts", around.layouts),
        text("layout_name", around.layout_name.clone()),
        text("clock_text", around.clock.clone()),
        text("date_text", around.date.clone()),
        text("host_name", around.host.clone()),
        fact("large_text", around.large_text),
        fact("wall.kind", around.wall.kind),
        text("wall.file", around.wall.file.clone()),
        fact("wall.contain", around.wall.contain),
    ]);
    for (c, value) in ["r", "g", "b"].iter().zip(around.wall.rgb) {
        v.push(fact(format!("wall.{c}"), format!("{:.4}", f64::from(value) / 255.0)));
    }
    v
}

/// The zone the greeter's own focus is on, for assistive technologies: the
/// greeter moves its focus itself (the keys never reach the scene) and draws
/// its ring, so the scene's runtime cannot know it. An open menu's chosen row
/// or button, else the selected person in the list, the answer's field, or
/// the bar's button; `None` where nothing has it (a login whose question has
/// not come).
pub fn focused_zone(s: &Shown) -> Option<String> {
    match s.menu {
        "sessions" => return Some(format!("ms.{}", s.menu_sel)),
        "access" => return Some(format!("ma.{}", s.menu_sel)),
        "confirm" => return Some(format!("cb.{}", s.menu_sel)),
        _ => {}
    }
    Some(match s.focus {
        Focus::Main if s.view == "list" => format!("row.{}", s.row_sel),
        Focus::Main if s.field => "field_zone".into(),
        Focus::Main => return None,
        Focus::Session => "b0".into(),
        Focus::Layout => "b1".into(),
        Focus::Access => "b2".into(),
        Focus::Suspend => "bp.0".into(),
        Focus::Reboot => "bp.1".into(),
        Focus::PowerOff => "bp.2".into(),
    })
}

/// What a press in the scene means.
pub fn ui_event(name: &str, value: Option<f32>, first_row: usize) -> Option<Ui> {
    let n = value.map(|v| v.round().max(0.0) as usize);
    Some(match (name, n) {
        ("pick", Some(i)) => Ui::Row(first_row + i),
        ("field_press", _) => Ui::Field,
        ("back", _) => Ui::Back,
        ("bar", Some(b)) => Ui::Bar(match b {
            0 => Focus::Session,
            1 => Focus::Layout,
            2 => Focus::Access,
            3 => Focus::Suspend,
            4 => Focus::Reboot,
            _ => Focus::PowerOff,
        }),
        ("menu_row", Some(i)) => Ui::MenuRow(i),
        ("confirm_press", Some(b)) => Ui::Confirm(b == 1),
        ("dismiss", _) => Ui::Dismiss,
        _ => return None,
    })
}

impl GreeterScene {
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
        let card = (
            scene.let_value("card_w").unwrap_or(FALLBACK_CARD.0),
            scene.let_value("card_h").unwrap_or(FALLBACK_CARD.1),
        );
        let instance = scene.start(&events).map_err(|e| e.to_string())?;
        // Before anything is drawn: `dots` is never told, from the first frame.
        instance.expose(Accessible {
            name: ACCESSIBLE_NAME.into(),
            role: AccessibleRole::Window,
            lazy: false,
            secret: ACCESSIBLE_SECRETS.iter().map(|s| (*s).to_owned()).collect(),
        });
        let mut this = Self {
            instance,
            events,
            host,
            sent: HashMap::new(),
            focus_sent: None,
            card,
        };
        this.theme(appearance);
        Ok(this)
    }

    /// The theme facts for `appearance`.
    pub fn theme(&mut self, appearance: &Appearance) {
        for line in theme::lines(appearance) {
            match line {
                Line::Fact(name, value) => self.fact(&name, &value),
                Line::Text(name, value) => self.text(&name, &value),
            }
        }
    }

    /// The card's size at the default font size, from the scene.
    pub fn card_size(&self) -> (f64, f64) {
        (f64::from(self.card.0), f64::from(self.card.1))
    }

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

    /// Where the greeter's focus is ([`focused_zone`]), told when it moves:
    /// a screen reader hears it while a backdrop has the keyboard.
    pub fn set_focus(&mut self, zone: Option<String>) {
        if self.focus_sent.as_ref() != Some(&zone) {
            self.instance.set_focus(zone.as_deref());
            self.focus_sent = Some(zone);
        }
    }

    pub fn send(&mut self, values: Vec<Value>) {
        for v in values {
            match v {
                Value::Fact(n, val) => self.fact(&n, &val),
                Value::Text(n, val) => self.text(&n, &val),
            }
        }
    }

    pub fn events_fd(&self) -> i32 {
        use std::os::fd::AsRawFd;
        self.events.as_raw_fd()
    }

    /// The scene's events: presses (the rest is said in the log).
    pub fn drain_events(&self) -> Vec<(Event, Option<pleamar::embed::SheetId>)> {
        let mut out = Vec::new();
        for (_, event) in self.events.drain() {
            match &event {
                Event::Failed { error } => eprintln!("victi-greeter: the scene stopped: {error}"),
                Event::ConnectionLost { error } => eprintln!("victi-greeter: the scene lost the connection: {error}"),
                Event::Emitted { sheet, .. } => {
                    let sheet = *sheet;
                    out.push((event, sheet));
                    continue;
                }
                Event::Cursor { sheet, .. } => {
                    let sheet = Some(*sheet);
                    out.push((event, sheet));
                    continue;
                }
                _ => {}
            }
        }
        out
    }

    fn view(origin: (f32, f32), size: (u32, u32), scale: f32, input_region: bool) -> View {
        View {
            origin,
            size,
            scale,
            input_region,
            ..View::default()
        }
    }

    /// The whole backdrop takes the pointer (its input region is left
    /// whole, not cut to the scene's zones), so the pointer is seen on every
    /// monitor and the form can follow it there.
    pub fn attach_backdrop(
        &self,
        k: usize,
        surface: &WlSurface,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Sheet, String> {
        self.attach(surface, Self::view((k as f32 * STRIDE, 0.0), size, scale, false))
    }

    /// The chrome (clock, bar, menus) takes the pointer where its zones are,
    /// over the card and the backdrop.
    pub fn attach_chrome(&self, k: usize, surface: &WlSurface, size: (u32, u32), scale: f32) -> Result<Sheet, String> {
        self.attach(
            surface,
            Self::view((k as f32 * STRIDE + CHROME, 0.0), size, scale, true),
        )
    }

    /// The card takes the pointer where its zones are; elsewhere (and on a
    /// monitor without the form, all of it) the backdrop below does.
    pub fn attach_card(&self, k: usize, surface: &WlSurface, size: (u32, u32), scale: f32) -> Result<Sheet, String> {
        self.attach(surface, Self::view((k as f32 * STRIDE + CARD, 0.0), size, scale, true))
    }

    /// A sheet whose scene hears no key at all (`TextTo::Nothing`): the
    /// greeter makes its keys with `Keys::translate` and hands none to a
    /// sheet, and were one ever handed, not even Enter, Escape or a
    /// BackSpace's rhythm would reach the scene.
    fn attach(&self, surface: &WlSurface, view: View) -> Result<Sheet, String> {
        let sheet = self
            .instance
            .attach(&self.host, surface, view)
            .map_err(|e| e.to_string())?;
        sheet.set_text_to(TextTo::Nothing);
        Ok(sheet)
    }

    /// A new size for a sheet; `before` runs on the render's thread right
    /// before the first commit at that size.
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

    pub fn instance(&self) -> &Instance {
        &self.instance
    }

    /// Whether that sheet (a monitor's backdrop) has the keyboard: for
    /// assistive technologies the login screen's window is then the active
    /// one. It gives the scene no key.
    pub fn keyboard_focus(&self, sheet: &Sheet, has: bool) {
        self.instance.keyboard_focus(sheet, has);
    }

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
    use crate::{
        memory::Memory,
        sessions::{Kind, Session, Wrappers},
        state::{Greeter, Key},
        users::User,
    };
    use std::time::Instant;

    fn scene_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("greeter.scn")
    }

    #[test]
    fn the_scene_says_how_big_its_card_is() {
        let scene = Scene::load(scene_path(), Options::default()).expect("greeter.scn loads");
        assert_eq!(scene.let_value("card_w"), Some(FALLBACK_CARD.0));
        assert_eq!(scene.let_value("card_h"), Some(FALLBACK_CARD.1));
    }

    /// Every fact and text victi-greeter sends is one the scene declares.
    #[test]
    fn every_value_sent_is_declared() {
        let scene = Scene::load(scene_path(), Options::default()).expect("greeter.scn loads");
        let users = vec![User {
            login: "a".into(),
            name: "A".into(),
            initials: "A".into(),
            face: None,
            hue: 0,
            uid: None,
        }];
        let sessions = vec![Session {
            id: "victi".into(),
            name: "VictiDE".into(),
            kind: Kind::Wayland,
            exec: vec!["victi-session".into()],
            desktop_names: vec![],
            path: "/x".into(),
        }];
        let (g, _) = Greeter::new(users, sessions, Wrappers::default(), Memory::default());
        for v in values(&g.shown(Instant::now()), &Around::default()) {
            let (Value::Fact(n, _) | Value::Text(n, _)) = &v;
            assert!(scene.declares(n), "greeter.scn does not declare {n}");
        }
        for line in theme::lines(&Appearance::default()) {
            let (Line::Fact(n, _) | Line::Text(n, _)) = &line;
            assert!(scene.declares(n), "greeter.scn does not declare {n}");
        }
        for k in 0..SLOTS {
            for n in ["ow", "oh", "cx", "cy"] {
                assert!(scene.declares(&format!("{n}.{k}")));
            }
        }
        for n in ["cw", "ch", "form"] {
            assert!(scene.declares(n));
        }
    }

    /// Nothing typed into a secret field reaches the scene: only a count.
    #[test]
    fn a_secret_is_only_a_count() {
        let users = vec![User {
            login: "a".into(),
            name: "A".into(),
            initials: "A".into(),
            face: None,
            hue: 0,
            uid: None,
        }];
        let (mut g, _) = Greeter::new(users, vec![], Wrappers::default(), Memory::default());
        let now = Instant::now();
        g.heard(
            crate::link::Heard::Reply(crate::ipc::Response::AuthMessage {
                auth_message_type: crate::ipc::AuthKind::Secret,
                auth_message: "Password:".into(),
            }),
            now,
        );
        for c in "hunter2".chars() {
            g.key(Key::Text(c.to_string()), now);
        }
        let all = format!("{:?}", values(&g.shown(now), &Around::default()));
        assert!(!all.contains("hunter2") && !all.contains("hunter"), "{all}");
        assert!(all.contains("Fact(\"dots\", \"7\")"));
    }

    /// What is kept from assistive technologies is the scene's (a name it
    /// does not have would keep nothing): the count a secret is sent as.
    #[test]
    fn the_count_of_a_secret_is_kept_from_assistive_technologies() {
        let scene = Scene::load(scene_path(), Options::default()).expect("greeter.scn loads");
        assert!(ACCESSIBLE_SECRETS.contains(&"dots"));
        for name in ACCESSIBLE_SECRETS {
            assert!(scene.declares(name), "greeter.scn has no {name}");
        }
    }

    /// The scene has no input, no `value:` of a field, and its field is a
    /// named region an agent cannot use.
    #[test]
    fn the_scene_has_nothing_of_a_secret_to_expose() {
        let source = std::fs::read_to_string(scene_path()).unwrap();
        let code: Vec<&str> = source.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        for word in ["input ", "secret: true", "value:"] {
            assert!(
                !code.iter().any(|l| l.contains(word)),
                "greeter.scn must not use {word:?}"
            );
        }
        let field: Vec<&&str> = code.iter().filter(|l| l.contains("zone box field_zone")).collect();
        assert_eq!(field.len(), 1);
        assert!(field[0].contains("agent: no"), "{field:?}");
    }

    /// The click-catcher behind the menus covers the whole monitor: it is
    /// not described to assistive technologies at all (else it is a button
    /// holding the clock and everything over it).
    #[test]
    fn the_press_outside_a_menu_is_not_told() {
        let source = std::fs::read_to_string(scene_path()).unwrap();
        let outside: Vec<&str> = source.lines().filter(|l| l.contains("zone box outside")).collect();
        assert_eq!(outside.len(), 1, "{outside:?}");
        assert!(outside[0].contains("agent: hidden"), "{outside:?}");
    }

    /// The greeter's focus is told as the zone its ring is on, and moves
    /// with the keys: the list's selected person, then the bar's buttons;
    /// every zone named is one of the scene's.
    #[test]
    fn the_focus_is_told_as_the_zone_its_ring_is_on() {
        let person = |login: &str| User {
            login: login.into(),
            name: login.to_uppercase(),
            initials: login.to_uppercase(),
            face: None,
            hue: 0,
            uid: None,
        };
        let sessions = vec![Session {
            id: "victi".into(),
            name: "VictiDE".into(),
            kind: Kind::Wayland,
            exec: vec!["victi-session".into()],
            desktop_names: vec![],
            path: "/x".into(),
        }];
        let (mut g, _) = Greeter::new(
            vec![person("a"), person("b")],
            sessions,
            Wrappers::default(),
            Memory::default(),
        );
        let now = Instant::now();
        let mut seen = Vec::new();
        seen.push(focused_zone(&g.shown(now)));
        g.key(Key::Down, now);
        seen.push(focused_zone(&g.shown(now)));
        for _ in 0..2 {
            g.key(Key::Tab, now);
            seen.push(focused_zone(&g.shown(now)));
        }
        let want = ["row.0", "row.1", "b0", "b2"].map(|z| Some(z.to_owned()));
        assert_eq!(seen, want);
        let source = std::fs::read_to_string(scene_path()).unwrap();
        for zone in ["row.0", "b0", "b1", "b2", "bp.0", "ms.0", "ma.0", "cb.0", "field_zone"] {
            let declared = match zone.split_once('.') {
                Some((base, _)) => format!("zone box {base}.$"),
                None => format!("zone box {zone} "),
            };
            assert!(source.contains(&declared), "greeter.scn has no zone {zone}");
        }
    }

    #[test]
    fn presses_are_read() {
        assert_eq!(ui_event("pick", Some(2.0), 3), Some(Ui::Row(5)));
        assert_eq!(ui_event("bar", Some(5.0), 0), Some(Ui::Bar(Focus::PowerOff)));
        assert_eq!(ui_event("confirm_press", Some(1.0), 0), Some(Ui::Confirm(true)));
        assert_eq!(ui_event("confirm_press", Some(0.0), 0), Some(Ui::Confirm(false)));
        assert_eq!(ui_event("dismiss", None, 0), Some(Ui::Dismiss));
        assert_eq!(ui_event("nonsense", None, 0), None);
        assert_eq!(ui_event("pick", None, 0), None);
    }
}
