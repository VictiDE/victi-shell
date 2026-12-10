//! The bridge to metator's socket (metator/docs/ipc.md): its state, kept
//! current through `subscribe`, cut into one share per output for the bars,
//! and its actions, sent on behalf of a bar.
//!
//! The socket is `$METATOR_SOCKET`, or `$XDG_RUNTIME_DIR/metator-D.sock`
//! where D is the shell's `WAYLAND_DISPLAY` (its file name, without a
//! trailing `-wm`). Without metator there, the client tries again every
//! second, and the bars are told `wm.present false`.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

/// Where metator listens, from the environment.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("METATOR_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let display = std::env::var_os("WAYLAND_DISPLAY")?;
    Some(runtime.join(socket_name(Path::new(&display))?))
}

/// `metator-D.sock` for the display D (a name or a path; `-wm` dropped).
pub fn socket_name(display: &Path) -> Option<String> {
    let name = display.file_name()?.to_str()?;
    let name = name.strip_suffix("-wm").unwrap_or(name);
    Some(format!("metator-{name}.sock"))
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Workspace {
    #[serde(deserialize_with = "field::index")]
    pub index: u32,
    #[serde(deserialize_with = "field::id")]
    pub id: u64,
    #[serde(deserialize_with = "field::active")]
    pub active: bool,
    #[serde(deserialize_with = "field::occupied")]
    pub occupied: bool,
    #[serde(deserialize_with = "field::urgent")]
    pub urgent: bool,
    #[serde(deserialize_with = "field::focused")]
    pub focused: bool,
    #[serde(deserialize_with = "field::windows")]
    pub windows: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Output {
    #[serde(deserialize_with = "field::name")]
    pub name: String,
    #[serde(deserialize_with = "field::focused")]
    pub focused: bool,
    /// The compositor's primary output (limen.toml `[[output]] primary`, else
    /// the one at the layout's origin). A metator from before it was said
    /// leaves it out: false everywhere.
    #[serde(deserialize_with = "field::primary")]
    pub primary: bool,
    /// The pointer is on it, as metator last heard from limen (with every
    /// update, a key binding's press among them). A metator from before it
    /// was said leaves it out: false everywhere.
    #[serde(deserialize_with = "field::pointer")]
    pub pointer: bool,
    #[serde(deserialize_with = "field::rect")]
    pub rect: [f64; 4],
    /// What is left beside the bar (and any other exclusive zone).
    #[serde(deserialize_with = "field::usable_area")]
    pub usable_area: Option<[f64; 4]>,
    #[serde(deserialize_with = "field::workspaces")]
    pub workspaces: Vec<Workspace>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Focus {
    #[serde(deserialize_with = "field::window")]
    pub window: String,
    #[serde(deserialize_with = "field::app_id")]
    pub app_id: String,
    #[serde(deserialize_with = "field::title")]
    pub title: String,
    #[serde(deserialize_with = "field::output")]
    pub output: String,
    #[serde(deserialize_with = "field::workspace")]
    pub workspace: u32,
}

/// A window as metator's `windows` lists it (metator/docs/ipc.md): where it
/// is, for the screenshot tool to pick it under the pointer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct WindowGeom {
    /// limen's identifier (`id` in the state, as `focus.window`).
    #[serde(alias = "id", deserialize_with = "field::window")]
    pub window: String,
    #[serde(deserialize_with = "field::app_id")]
    pub app_id: String,
    #[serde(deserialize_with = "field::title")]
    pub title: String,
    #[serde(deserialize_with = "field::output")]
    pub output: String,
    /// The box drawn on screen, frame included, in global logical pixels
    /// (`null` while it has no place).
    #[serde(deserialize_with = "field::rect")]
    pub rect: Option<[f64; 4]>,
    /// The window's own surface inside its frame.
    #[serde(deserialize_with = "field::content")]
    pub content: Option<[f64; 4]>,
    /// On screen now.
    #[serde(deserialize_with = "field::visible")]
    pub visible: bool,
    #[serde(deserialize_with = "field::floating")]
    pub floating: bool,
    #[serde(deserialize_with = "field::always_on_top")]
    pub always_on_top: bool,
    #[serde(deserialize_with = "field::minimized")]
    pub minimized: bool,
    #[serde(deserialize_with = "field::fullscreen")]
    pub fullscreen: bool,
    /// Maximized: a tiled one is drawn above the other tiles of its layout.
    #[serde(deserialize_with = "field::maximized")]
    pub maximized: bool,
    /// It asks for attention (xdg-activation from another client, an
    /// urgency hint): a taskbar marks it until it takes focus.
    #[serde(deserialize_with = "field::urgent")]
    pub urgent: bool,
    /// The `id` of its workspace.
    #[serde(deserialize_with = "field::workspace_id")]
    pub workspace_id: Option<u64>,
    /// Its client's process, as limen read it from the connection (`null`
    /// for a sandboxed client; an X11 window's is xwayland-satellite's).
    #[serde(deserialize_with = "field::pid")]
    pub pid: Option<u32>,
    /// When it last took focus, as metator's count of focus changes: larger
    /// is more recent, 0 never (a metator from before it was said: 0 for all).
    #[serde(deserialize_with = "field::focused_at")]
    pub focused_at: u64,
    /// Plugins must never see its content (a window rule's `secret`, or a
    /// password, polkit or secret prompt or a portal picker): a thumbnail of
    /// it is a blank plate. Never given to a plugin.
    #[serde(deserialize_with = "field::secret")]
    pub secret: bool,
    /// Its identifier in the compositor's capture protocols (`capture`,
    /// from limen's `capture_identifier`), which thumbnails capture it by.
    /// Never given to a plugin.
    #[serde(deserialize_with = "field::capture")]
    pub capture: String,
    /// Its place from the bottom of the stack, as metator stacks the
    /// windows (`stack`). Worked out, not said.
    #[serde(skip)]
    pub stack: u32,
}

impl Default for WindowGeom {
    fn default() -> Self {
        WindowGeom {
            window: String::new(),
            app_id: String::new(),
            title: String::new(),
            output: String::new(),
            rect: None,
            content: None,
            visible: true,
            floating: false,
            always_on_top: false,
            minimized: false,
            fullscreen: false,
            maximized: false,
            urgent: false,
            workspace_id: None,
            pid: None,
            focused_at: 0,
            secret: false,
            capture: String::new(),
            stack: 0,
        }
    }
}

/// Numbers the windows from the bottom of the stack (`WindowGeom::stack`,
/// from 0), as metator stacks them (metator's `Model::stacking`, its
/// docs/architecture.md, "Maximize and fullscreen") as far as its state
/// says:
///
/// - scrolling and tiling mode: the tiled windows in the layout's order, a
///   maximized one above the other tiles (a list layout draws it above
///   them), then the free ones (floating); stacking mode (`mode` is
///   `"stacking"`): every window is free;
/// - the free ones in the order they last took focus (`focused_at`: metator
///   raises a free window it focuses), those never focused below them;
/// - the ones kept on top above those;
/// - a fullscreen window its workspace's focus left: below every other one
///   (shown in its own place, it hides nothing);
/// - a fullscreen window that covers its output (its workspace's focus is
///   on it: of its workspace's windows it took focus last, and it is drawn
///   over its output): above every other one.
///
/// Not in the state, so not here: a dialog above its parent, and a free
/// window focused without being raised (focus following the mouse).
fn stack(windows: &mut [WindowGeom], outputs: &[Output], mode: &str) {
    let stacking = mode == "stacking";
    // Its workspace's focus: the window of it that took focus last. (A
    // fullscreen window cut to an output that has no bar is its output's
    // size in its own place too.)
    let workspace_focus = |w: &WindowGeom| {
        windows
            .iter()
            .filter(|x| x.workspace_id == w.workspace_id && x.output == w.output)
            .all(|x| x.focused_at <= w.focused_at)
    };
    let key = |i: usize, w: &WindowGeom| {
        let covers = w.fullscreen
            && workspace_focus(w)
            && outputs
                .iter()
                .find(|o| o.name == w.output)
                .is_some_and(|o| crate::dock::covers_output(w, o));
        let band = if covers {
            3
        } else if w.fullscreen {
            0
        } else if w.always_on_top {
            2
        } else {
            1
        };
        let free = stacking || w.floating;
        let layer = if free {
            2
        } else if w.maximized {
            1
        } else {
            0
        };
        (band, layer, if free { w.focused_at } else { 0 }, i)
    };
    let mut order: Vec<(u8, u8, u64, usize)> = windows.iter().enumerate().map(|(i, w)| key(i, w)).collect();
    order.sort_unstable();
    for (place, k) in order.iter().enumerate() {
        windows[k.3].stack = place as u32;
    }
}

/// The keyboard (`keyboard` in metator's state and its event): its layouts'
/// names as xkb says them, the active one's index from 0 and its name, and
/// whether Caps Lock and Num Lock are on (a metator from before they were
/// said leaves them out: off).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Keyboard {
    #[serde(deserialize_with = "field::layouts")]
    pub layouts: Vec<String>,
    /// The active layout's index in `layouts`.
    #[serde(deserialize_with = "field::layout")]
    pub layout: u32,
    /// The active layout's name (`English (US)`).
    #[serde(deserialize_with = "field::name")]
    pub name: String,
    #[serde(deserialize_with = "field::caps_lock")]
    pub caps_lock: bool,
    #[serde(deserialize_with = "field::num_lock")]
    pub num_lock: bool,
}

impl Keyboard {
    /// The active layout's short label (`EN`), told apart from another
    /// layout of the same language by its number (`EN2`).
    pub fn label(&self) -> String {
        let labels = short_labels(&self.layouts);
        labels
            .get(self.layout as usize)
            .cloned()
            .unwrap_or_else(|| short_label(&self.name))
    }

    /// Whether there is a layout to switch to.
    pub fn switches(&self) -> bool {
        self.layouts.len() > 1
    }
}

/// Languages as xkb names its layouts (the words before any bracket), and
/// the two letters people know them by (ISO 639-1, as xkeyboard-config's own
/// short descriptions mostly are).
const LANGUAGES: &[(&str, &str)] = &[
    ("Albanian", "SQ"),
    ("Arabic", "AR"),
    ("Armenian", "HY"),
    ("Azerbaijani", "AZ"),
    ("Belarusian", "BE"),
    ("Bengali", "BN"),
    ("Bosnian", "BS"),
    ("Bulgarian", "BG"),
    ("Catalan", "CA"),
    ("Chinese", "ZH"),
    ("Croatian", "HR"),
    ("Czech", "CS"),
    ("Danish", "DA"),
    ("Dutch", "NL"),
    ("English", "EN"),
    ("Esperanto", "EO"),
    ("Estonian", "ET"),
    ("Finnish", "FI"),
    ("French", "FR"),
    ("Georgian", "KA"),
    ("German", "DE"),
    ("Greek", "EL"),
    ("Hebrew", "HE"),
    ("Hindi", "HI"),
    ("Hungarian", "HU"),
    ("Icelandic", "IS"),
    ("Indonesian", "ID"),
    ("Irish", "GA"),
    ("Italian", "IT"),
    ("Japanese", "JA"),
    ("Kazakh", "KK"),
    ("Korean", "KO"),
    ("Kyrgyz", "KY"),
    ("Latvian", "LV"),
    ("Lithuanian", "LT"),
    ("Macedonian", "MK"),
    ("Mongolian", "MN"),
    ("Norwegian", "NO"),
    ("Persian", "FA"),
    ("Polish", "PL"),
    ("Portuguese", "PT"),
    ("Romanian", "RO"),
    ("Russian", "RU"),
    ("Serbian", "SR"),
    ("Slovak", "SK"),
    ("Slovenian", "SL"),
    ("Spanish", "ES"),
    ("Swedish", "SV"),
    ("Tajik", "TG"),
    ("Thai", "TH"),
    ("Turkish", "TR"),
    ("Ukrainian", "UK"),
    ("Uzbek", "UZ"),
    ("Vietnamese", "VI"),
];

/// A layout's short label from its xkb name: `English (US)` → `EN`,
/// `Russian` → `RU`; a language not in the table, its first two letters.
pub fn short_label(name: &str) -> String {
    let language = name.split(['(', ',']).next().unwrap_or("").trim();
    if let Some((_, code)) = LANGUAGES.iter().find(|(l, _)| l.eq_ignore_ascii_case(language)) {
        return (*code).to_owned();
    }
    let letters: String = language.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
    if letters.is_empty() {
        "?".to_owned()
    } else {
        letters.to_uppercase()
    }
}

/// Every layout's label, a second (third…) one of the same language numbered
/// (`English (US)`, `English (Dvorak)` → `EN`, `EN2`).
pub fn short_labels(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        let base = short_label(name);
        let before = out
            .iter()
            .filter(|l| **l == base || l.strip_prefix(base.as_str()).is_some_and(|n| n.parse::<u32>().is_ok()))
            .count();
        out.push(if before == 0 {
            base
        } else {
            format!("{base}{}", before + 1)
        });
    }
    out
}

/// One of metator's own overlays: whether it is open, and on which output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Overlay {
    #[serde(deserialize_with = "field::open")]
    pub open: bool,
    #[serde(deserialize_with = "field::output")]
    pub output: Option<String>,
}

/// Which of metator's overlays are open (`overlays` in the state and its
/// event): the switcher, the overview, a window frame's menu. A metator from
/// before it was said leaves it out: none open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Overlays {
    #[serde(deserialize_with = "field::switcher")]
    pub switcher: Overlay,
    #[serde(deserialize_with = "field::overview")]
    pub overview: Overlay,
    #[serde(deserialize_with = "field::menu")]
    pub menu: Overlay,
}

/// metator's state, as much of it as the shell reads. Every field is read on
/// its own ([`field`]): one that is missing, or that a newer metator says in
/// another form, is taken as unset (with a warning, once) and the rest of the
/// message still counts; fields the shell does not know are ignored.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct State {
    #[serde(deserialize_with = "field::mode")]
    pub mode: String,
    #[serde(deserialize_with = "field::layout")]
    pub layout: String,
    #[serde(deserialize_with = "field::outputs")]
    pub outputs: Vec<Output>,
    #[serde(deserialize_with = "field::focus")]
    pub focus: Option<Focus>,
    #[serde(deserialize_with = "field::windows")]
    pub windows: Vec<WindowGeom>,
    #[serde(deserialize_with = "field::keyboard")]
    pub keyboard: Option<Keyboard>,
    #[serde(deserialize_with = "field::overlays")]
    pub overlays: Overlays,
}

/// Reads one field of metator's state: its value if it has the form the
/// shell knows, else the field's default. A field said in another form is
/// warned about once per name (the next metator may say it so on every
/// event): a past release dropped the whole state over one field whose type
/// changed.
fn lenient<'de, D, T>(d: D, name: &'static str) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let v = Value::deserialize(d)?;
    match serde_json::from_value::<T>(v) {
        Ok(t) => Ok(t),
        Err(e) => {
            warn_once(name, &e);
            Ok(T::default())
        }
    }
}

/// The names of the fields warned about so far.
static WARNED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn warn_once(name: &'static str, e: &serde_json::Error) {
    let mut warned = WARNED.lock().unwrap_or_else(|p| p.into_inner());
    if !warned.contains(&name) {
        warned.push(name);
        eprintln!("victi-shell: metator's `{name}` is not in a form this shell reads ({e}); it is taken as unset");
    }
}

/// Whether a field of that name was warned about (tests).
#[cfg(test)]
fn warned(name: &str) -> bool {
    WARNED.lock().unwrap_or_else(|p| p.into_inner()).contains(&name)
}

/// One reader per field name, for `#[serde(deserialize_with = "field::NAME")]`,
/// so the warning can name the field.
mod field {
    macro_rules! lenient {
        ($($name:ident)*) => {$(
            pub fn $name<'de, D, T>(d: D) -> Result<T, D::Error>
            where
                D: serde::Deserializer<'de>,
                T: serde::de::DeserializeOwned + Default,
            {
                super::lenient(d, stringify!($name))
            }
        )*};
    }
    lenient!(
        active always_on_top app_id capture caps_lock content floating focus focused focused_at fullscreen id index
        keyboard layout layouts maximized menu minimized mode name num_lock occupied open output outputs overlays
        overview pid pointer primary rect secret switcher title urgent usable_area visible window windows workspace
        workspace_id workspaces
    );
}

impl State {
    /// Applies one event line of `subscribe`; false if it was not one.
    pub fn apply(&mut self, line: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        match v.get("event").and_then(Value::as_str) {
            Some("state") => match serde_json::from_value::<State>(v["state"].clone()) {
                Ok(s) => *self = s,
                Err(_) => return false,
            },
            Some("workspaces") => match serde_json::from_value::<Vec<Output>>(v["outputs"].clone()) {
                Ok(o) => self.outputs = o,
                Err(_) => return false,
            },
            Some("focus") => self.focus = serde_json::from_value::<Option<Focus>>(v["focus"].clone()).unwrap_or(None),
            Some("windows") => match serde_json::from_value::<Vec<WindowGeom>>(v["windows"].clone()) {
                Ok(w) => self.windows = w,
                Err(_) => return false,
            },
            Some("keyboard") => match serde_json::from_value::<Option<Keyboard>>(v["keyboard"].clone()) {
                Ok(k) => self.keyboard = k,
                Err(_) => return false,
            },
            Some("overlays") => match serde_json::from_value::<Overlays>(v["overlays"].clone()) {
                Ok(o) => self.overlays = o,
                Err(_) => return false,
            },
            Some("mode") => {
                if let Some(m) = v["mode"].as_str() {
                    self.mode = m.to_owned();
                }
                if let Some(l) = v["layout"].as_str() {
                    self.layout = l.to_owned();
                }
            }
            _ => return false,
        }
        // The outputs and the mode count too (a fullscreen window covers
        // its output's rectangle; in stacking mode every window is free).
        stack(&mut self.windows, &self.outputs, &self.mode);
        true
    }

    /// Whether one of metator's overlays (the switcher, the overview, a
    /// window's menu) is open on `output` (with one output or none named,
    /// wherever it is).
    pub fn overlay_on(&self, output: &str) -> bool {
        let o = &self.overlays;
        [&o.switcher, &o.overview, &o.menu]
            .iter()
            .any(|x| x.open && (self.outputs.len() <= 1 || x.output.as_deref().is_none_or(|n| n == output)))
    }

    /// The names of the outputs, in the order metator lists them.
    pub fn output_names(&self) -> Vec<String> {
        self.outputs.iter().map(|o| o.name.clone()).collect()
    }

    /// The output with the focus, if one says so.
    pub fn focused_output(&self) -> Option<&Output> {
        self.outputs.iter().find(|o| o.focused)
    }

    /// Where what is shown on one monitor only goes (the notifications, the
    /// on-screen display, the launcher, the session menu): the primary
    /// output; from a metator that does not say which, the focused one; else
    /// the first.
    pub fn primary_output(&self) -> Option<&Output> {
        self.outputs
            .iter()
            .find(|o| o.primary)
            .or_else(|| self.focused_output())
            .or_else(|| self.outputs.first())
    }

    /// Where what a person summons goes (the launcher, the session menu,
    /// the clipboard history, the notification centre from a key, the
    /// screenshot tool): the output the pointer is on; not known, the one
    /// with the focus; then the primary one; then the first.
    pub fn current_output(&self) -> Option<&Output> {
        self.outputs
            .iter()
            .find(|o| o.pointer)
            .or_else(|| self.focused_output())
            .or_else(|| self.outputs.iter().find(|o| o.primary))
            .or_else(|| self.outputs.first())
    }

    /// What one output's bar is told: its workspaces, the focused window if
    /// it is on this output, and the mode. Compact JSON on one line.
    pub fn share(&self, output: &str) -> String {
        let workspaces: Vec<Value> = self
            .outputs
            .iter()
            .find(|o| o.name == output)
            .map(|o| {
                o.workspaces
                    .iter()
                    .map(|w| json!({ "n": w.index, "active": w.active, "occupied": w.occupied, "urgent": w.urgent }))
                    .collect()
            })
            .unwrap_or_default();
        // With one output (or none named), the focus is always this bar's.
        let here = |f: &Focus| f.output == output || self.outputs.len() <= 1;
        let focus = match &self.focus {
            Some(f) if here(f) => json!({ "title": f.title, "app_id": f.app_id }),
            _ => Value::Null,
        };
        json!({ "workspaces": workspaces, "focus": focus, "mode": self.mode }).to_string()
    }

    /// What one output's taskbar is told (a look's panel that declares
    /// `text wm.windows`): the windows on this output, in metator's order,
    /// each with its id, app id, title, whether it has the focus, is
    /// minimized or asks for attention, the place of its workspace on the
    /// output (`ws`, 0 if unknown) and whether that workspace is shown,
    /// and where it is on its output (`box`: x, y, width, height as shares
    /// of the output, to the hundredth, for a pager's outlines; not for a
    /// minimized window or one without a place yet).
    /// With one output (or none named), every window. Compact JSON.
    pub fn taskbar(&self, output: &str) -> String {
        let focus = self.focus.as_ref().map(|f| f.window.as_str());
        let one = self.outputs.len() <= 1;
        let windows: Vec<Value> = self
            .windows
            .iter()
            .filter(|w| one || w.output == output)
            .map(|w| {
                let ws = self
                    .outputs
                    .iter()
                    .find(|o| o.name == w.output)
                    .and_then(|o| o.workspaces.iter().find(|x| Some(x.id) == w.workspace_id));
                let mut v = json!({
                    "id": w.window,
                    "app_id": w.app_id,
                    "title": w.title,
                    "focused": Some(w.window.as_str()) == focus,
                    "minimized": w.minimized,
                    "urgent": w.urgent,
                    "ws": ws.map_or(0, |x| x.index),
                    "shown": ws.is_none_or(|x| x.active),
                    "edge": self.at_edge(w),
                });
                if let Some(b) = self.share_of_output(w) {
                    v["box"] = json!(b);
                }
                v
            })
            .collect();
        Value::Array(windows).to_string()
    }

    /// Where a window is on its output, as shares of the output's size (to
    /// the hundredth), clamped to it: `None` minimized or without a place.
    fn share_of_output(&self, w: &WindowGeom) -> Option<[f64; 4]> {
        if w.minimized {
            return None;
        }
        let r = w.rect?;
        let o = self.outputs.iter().find(|o| o.name == w.output)?.rect;
        if o[2] <= 0.0 || o[3] <= 0.0 {
            return None;
        }
        let share = |v: f64| (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        let (x0, y0) = (share((r[0] - o[0]) / o[2]), share((r[1] - o[1]) / o[3]));
        let (x1, y1) = (share((r[0] + r[2] - o[0]) / o[2]), share((r[1] + r[3] - o[1]) / o[3]));
        (x1 > x0 && y1 > y0).then_some([
            x0,
            y0,
            ((x1 - x0) * 100.0).round() / 100.0,
            ((y1 - y0) * 100.0).round() / 100.0,
        ])
    }

    /// Which edge of its output's usable area a window on screen reaches
    /// (`"top"`, `"bottom"`, `"both"`), or `""`: a panel along that edge
    /// that floats off it can settle against it while the window is there.
    /// Maximized and fullscreen windows reach both. It changes only when a
    /// window reaches an edge or leaves it, not while it moves.
    fn at_edge(&self, w: &WindowGeom) -> &'static str {
        if !w.visible || w.minimized {
            return "";
        }
        if w.maximized || w.fullscreen {
            return "both";
        }
        let Some(r) = w.rect else { return "" };
        let Some(o) = self.outputs.iter().find(|o| o.name == w.output) else {
            return "";
        };
        let u = o.usable_area.unwrap_or(o.rect);
        let top = r[1] <= u[1] + 2.0;
        let bottom = r[1] + r[3] >= u[1] + u[3] - 2.0;
        match (top, bottom) {
            (true, true) => "both",
            (true, false) => "top",
            (false, true) => "bottom",
            (false, false) => "",
        }
    }

    /// The actions that give `output` the focus, from the one that has it:
    /// metator moves the focus one output left or right at a time, so this
    /// counts the outputs in between, by their left edges.
    pub fn focus_moves_to(&self, output: &str) -> Vec<&'static str> {
        let Some(from) = self.focused_output() else {
            return Vec::new();
        };
        let Some(to) = self.outputs.iter().find(|o| o.name == output) else {
            return Vec::new();
        };
        if from.name == to.name {
            return Vec::new();
        }
        let (a, b) = (from.rect[0], to.rect[0]);
        let between = self
            .outputs
            .iter()
            .filter(|o| o.rect[0] > a.min(b) && o.rect[0] < a.max(b))
            .count();
        let step = if b < a {
            "focus-output-left"
        } else {
            "focus-output-right"
        };
        vec![step; between + 1]
    }
}

/// Whether a reply of metator's says it does not know an action (an older
/// metator, without `focus-window ID` and the like).
pub fn unknown_action(e: &io::Error) -> bool {
    let s = e.to_string();
    s.contains("unknown action") || s.contains("takes no arguments")
}

/// The actions a bar may ask for. Anything else from a scene is refused: a
/// bar has no business spawning programs. A taskbar's (`focus-window`,
/// `minimize-window`, `close-window`, `move-window-to-workspace`) act on one
/// window named by its id, as the dock's and a Wayland taskbar's requests
/// do (`window_action_ok`): never on whatever has the focus.
pub const BAR_ACTIONS: [&str; 9] = [
    "focus-workspace",
    "switch-workspace-up",
    "switch-workspace-down",
    "toggle-mode",
    "switch-layout",
    "focus-window",
    "minimize-window",
    "close-window",
    "move-window-to-workspace",
];

/// Whether a bar's action, with its words, names its window where it acts on
/// one: `focus-window ID`, `minimize-window ID`, `close-window ID`,
/// `move-window-to-workspace WS --window ID`. The other actions pass.
pub fn window_action_ok(action: &str, args: &[&str]) -> bool {
    let id = |s: &str| !s.is_empty() && !s.starts_with('-');
    match action {
        "focus-window" | "minimize-window" | "close-window" => matches!(args, [w] if id(w)),
        "move-window-to-workspace" => matches!(args, [ws, "--window", w] if id(ws) && id(w)),
        _ => true,
    }
}

/// Whether an action is about the focused output's workspaces (and so needs
/// that output focused first).
pub fn acts_on_output(action: &str) -> bool {
    matches!(
        action,
        "focus-workspace" | "switch-workspace-up" | "switch-workspace-down"
    )
}

/// Sends `action WORDS…` and reads the reply.
pub fn send_action(path: &Path, words: &[String]) -> io::Result<()> {
    send_action_reply(path, words).map(|_| ())
}

/// Sends `action WORDS…` and returns metator's reply (`{"ok":true,…}`; one
/// that is not ok is the error).
pub fn send_action_reply(path: &Path, words: &[String]) -> io::Result<Value> {
    let mut stream = crate::sockpath::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let quoted: Vec<String> = words.iter().map(|w| quote(w)).collect();
    stream.write_all(format!("action {}\n", quoted.join(" ")).as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    let v: Value =
        serde_json::from_str(&reply).map_err(|e| io::Error::other(format!("metator's reply is not JSON: {e}")))?;
    if v["ok"] == true {
        Ok(v)
    } else {
        Err(io::Error::other(
            v["error"].as_str().unwrap_or("metator said no").to_owned(),
        ))
    }
}

/// Sends one request line (`set-palette …`) and returns metator's reply;
/// one that is not ok is the error.
pub fn request(path: &Path, line: &str) -> io::Result<Value> {
    let mut stream = crate::sockpath::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(format!("{line}\n").as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    let v: Value =
        serde_json::from_str(&reply).map_err(|e| io::Error::other(format!("metator's reply is not JSON: {e}")))?;
    if v["ok"] == true {
        Ok(v)
    } else {
        Err(io::Error::other(
            v["error"].as_str().unwrap_or("metator said no").to_owned(),
        ))
    }
}

/// A word as metator's request line takes it: quoted if it has a space or a quote.
fn quote(w: &str) -> String {
    if !w.is_empty() && !w.contains([' ', '"', '\\', '\t']) {
        return w.to_owned();
    }
    let mut q = String::from("\"");
    for c in w.chars() {
        if c == '"' || c == '\\' {
            q.push('\\');
        }
        q.push(c);
    }
    q.push('"');
    q
}

/// metator's state now (`state`), waiting at most `timeout` for it: what a
/// summoned overlay asks, so it does not depend on the subscription's line
/// having been read first.
pub fn ask_state(path: &Path, timeout: Duration) -> io::Result<State> {
    let mut stream = crate::sockpath::connect(path)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.write_all(b"state\n")?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    let v: Value =
        serde_json::from_str(&reply).map_err(|e| io::Error::other(format!("metator's reply is not JSON: {e}")))?;
    if v["ok"] != true {
        return Err(io::Error::other(
            v["error"].as_str().unwrap_or("metator said no").to_owned(),
        ));
    }
    let mut state: State = serde_json::from_value(v["state"].clone()).map_err(io::Error::other)?;
    stack(&mut state.windows, &state.outputs, &state.mode);
    Ok(state)
}

/// Keeps a connection to metator and calls `changed` with the state after
/// every event, and with `None` whenever metator is not there. Returns when
/// `keep_going` turns false, looked at whenever metator says something or
/// goes (the supervisor's exit ends a thread that waits on it).
pub fn run_client(
    keep_going: &dyn Fn() -> bool,
    wait: &dyn Fn(Duration) -> bool,
    changed: &dyn Fn(Option<&State>),
    plugin_event: &dyn Fn(&Value),
) {
    let mut told_absent = false;
    while keep_going() {
        let connected = socket_path().and_then(|p| crate::sockpath::connect(&p).ok());
        let Some(mut stream) = connected else {
            if !told_absent {
                changed(None);
                told_absent = true;
            }
            if wait(Duration::from_secs(1)) {
                return;
            }
            continue;
        };
        if stream.write_all(b"subscribe\n").is_err() {
            continue;
        }
        // No read timeout: the thread sleeps until metator says something
        // (or goes); the supervisor's exit ends it when it stops.
        let mut reader = BufReader::new(stream);
        let mut state = State::default();
        let mut line = String::new();
        let mut live = false;
        loop {
            if !keep_going() {
                return;
            }
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    // A plugin's shortcut or keyboard mode: its action's
                    // name only, or the mode's start and end.
                    if line.contains("\"plugin-")
                        && let Ok(v) = serde_json::from_str::<Value>(line.trim_end())
                        && matches!(
                            v["event"].as_str(),
                            Some(
                                "plugin-key"
                                    | "plugin-mode"
                                    | "plugin-mode-start"
                                    | "plugin-mode-end"
                                    | "plugin-keys-panic"
                            )
                        )
                    {
                        plugin_event(&v);
                        line.clear();
                        continue;
                    }
                    if state.apply(line.trim_end()) {
                        live = true;
                        told_absent = false;
                        changed(Some(&state));
                    }
                    line.clear();
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        if live || !told_absent {
            eprintln!("victi-shell: metator went away");
            changed(None);
            told_absent = true;
        }
        if wait(Duration::from_secs(1)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = r#"{"event":"state","state":{"version":1,"mode":"tiling","layout":"columns","outputs":[
        {"name":"DP-1","focused":true,"rect":[0,0,1920,1080],"usable_area":[0,40,1920,1040],"workspaces":[
            {"index":1,"id":0,"active":true,"occupied":true,"urgent":false,"focused":true,"windows":2},
            {"index":2,"id":3,"active":false,"occupied":false,"urgent":false,"focused":false,"windows":0}]},
        {"name":"HDMI-A-1","focused":false,"rect":[1920,0,1280,1024],"workspaces":[
            {"index":1,"id":1,"active":true,"occupied":false,"urgent":true,"focused":false,"windows":0}]}],
        "focus":{"window":"limen-window-7","app_id":"foot","title":"~","output":"DP-1","workspace":1,"floating":false}}}"#;

    fn state() -> State {
        let mut s = State::default();
        assert!(s.apply(&STATE.replace('\n', "")));
        s
    }

    #[test]
    fn the_socket_is_named_after_the_display() {
        assert_eq!(socket_name(Path::new("limen-0")).unwrap(), "metator-limen-0.sock");
        assert_eq!(socket_name(Path::new("limen-0-wm")).unwrap(), "metator-limen-0.sock");
        assert_eq!(
            socket_name(Path::new("/run/user/1000/limen-0")).unwrap(),
            "metator-limen-0.sock"
        );
    }

    /// The windows' ids from the bottom of the stack up.
    fn bottom_up(s: &State) -> Vec<&str> {
        let mut w: Vec<&WindowGeom> = s.windows.iter().collect();
        w.sort_by_key(|w| w.stack);
        w.iter().map(|w| w.window.as_str()).collect()
    }

    #[test]
    fn the_windows_are_stacked_as_metator_stacks_them() {
        let mut s = state();
        let windows = |list: &str| format!(r#"{{"event":"windows","windows":[{list}]}}"#);
        let win = |id: &str, extra: &str| {
            format!(r#"{{"id":"{id}","output":"DP-1","workspace_id":0,"rect":[8,48,900,1024],"visible":true{extra}}}"#)
        };
        // A fullscreen tiled window its workspace's focus is on covers the
        // output: above the floating one, which is above the tiles.
        assert!(
            s.apply(&windows(
                &[
                    win("a", r#","focused_at":1"#),
                    win("f", r#","fullscreen":true,"focused_at":5,"rect":[0,0,1920,1080]"#),
                    win("g", r#","floating":true,"focused_at":2"#),
                ]
                .join(",")
            ))
        );
        assert_eq!(bottom_up(&s), ["a", "g", "f"]);
        // Focus went to another window of its workspace: it stays fullscreen
        // in its own place, below every other window (metator 0.2.4).
        assert!(
            s.apply(&windows(
                &[
                    win("a", r#","focused_at":6"#),
                    win("f", r#","fullscreen":true,"focused_at":5,"rect":[0,40,1920,1040]"#),
                    win("g", r#","floating":true,"focused_at":2"#),
                ]
                .join(",")
            ))
        );
        assert_eq!(bottom_up(&s), ["f", "a", "g"]);
        // Cut to an output that has no room kept for a bar, its own place is
        // the output's size: still below, as focus left it.
        assert!(
            s.apply(&windows(
                &[
                    win("a", r#","focused_at":6"#),
                    win("f", r#","fullscreen":true,"focused_at":5,"rect":[0,0,1920,1080]"#),
                ]
                .join(",")
            ))
        );
        s.outputs[0].usable_area = Some([0.0, 0.0, 1920.0, 1080.0]);
        assert!(s.apply(r#"{"event":"mode","mode":"tiling","layout":"columns"}"#));
        assert_eq!(bottom_up(&s), ["f", "a"]);
        s.outputs[0].usable_area = Some([0.0, 40.0, 1920.0, 1040.0]);
        // Free windows in the order they took focus (metator raises the one
        // it focuses), those never focused below; kept on top above them; a
        // maximized tile above the other tiles.
        assert!(
            s.apply(&windows(
                &[
                    win("t1", r#","maximized":true"#),
                    win("t2", ""),
                    win("top", r#","floating":true,"always_on_top":true,"focused_at":1"#),
                    win("g1", r#","floating":true,"focused_at":9"#),
                    win("g2", r#","floating":true,"focused_at":4"#),
                    win("g3", r#","floating":true"#),
                ]
                .join(",")
            ))
        );
        assert_eq!(bottom_up(&s), ["t2", "t1", "g3", "g2", "g1", "top"]);
        // Scrolling mode tiles them the same way.
        assert!(s.apply(r#"{"event":"mode","mode":"scrolling","layout":"columns"}"#));
        assert_eq!(bottom_up(&s), ["t2", "t1", "g3", "g2", "g1", "top"]);
        // Stacking mode: every window is free, the one focused last on top;
        // a fullscreen one with the focus covers the output above them all.
        assert!(s.apply(r#"{"event":"mode","mode":"stacking","layout":"columns"}"#));
        assert!(
            s.apply(&windows(
                &[
                    win("a", r#","focused_at":7"#),
                    win("b", r#","focused_at":8"#),
                    win("c", r#","focused_at":3"#),
                ]
                .join(",")
            ))
        );
        assert_eq!(bottom_up(&s), ["c", "a", "b"]);
        assert!(
            s.apply(&windows(
                &[
                    win("a", r#","focused_at":7"#),
                    win("b", r#","focused_at":8"#),
                    win("c", r#","fullscreen":true,"focused_at":9,"rect":[0,0,1920,1080]"#),
                ]
                .join(",")
            ))
        );
        assert_eq!(bottom_up(&s), ["a", "b", "c"]);
    }

    #[test]
    fn windows_and_the_keyboard_are_read_when_metator_says_them() {
        let mut s = state();
        assert!(s.windows.is_empty() && s.keyboard.is_none(), "a state without them");
        assert!(s.apply(
            r#"{"event":"windows","windows":[{"id":"limen-window-7","output":"DP-1","rect":[8,48,948,1024],"content":[10,50,944,1020],"visible":true,"floating":true},{"id":"w2","rect":null}]}"#
        ));
        assert_eq!(s.windows[0].window, "limen-window-7");
        assert_eq!(s.windows[0].content, Some([10.0, 50.0, 944.0, 1020.0]));
        assert_eq!(s.windows[1].rect, None);
        assert!(s.windows[1].visible, "visible unless it says otherwise");
        assert!(
            s.windows[0].stack > s.windows[1].stack,
            "a free window is above a tiled one"
        );
        assert!(s.apply(
            r#"{"event":"keyboard","keyboard":{"layouts":["English (US)","Russian"],"layout":1,"name":"Russian"}}"#
        ));
        assert_eq!(
            s.keyboard,
            Some(Keyboard {
                layouts: vec!["English (US)".into(), "Russian".into()],
                layout: 1,
                name: "Russian".into(),
                ..Keyboard::default()
            })
        );
        let k = s.keyboard.clone().unwrap();
        assert_eq!(k.label(), "RU");
        assert!(k.switches());
        // Until limen has said the layouts, metator says null.
        assert!(s.apply(r#"{"event":"keyboard","keyboard":null}"#));
        assert!(s.keyboard.is_none());
    }

    #[test]
    fn layouts_get_short_labels() {
        assert_eq!(short_label("English (US)"), "EN");
        assert_eq!(short_label("English (US, intl., with dead keys)"), "EN");
        assert_eq!(short_label("Russian"), "RU");
        assert_eq!(short_label("Russian (phonetic)"), "RU");
        assert_eq!(short_label("German"), "DE");
        assert_eq!(short_label("Ukrainian"), "UK");
        assert_eq!(short_label("Portuguese (Brazil)"), "PT");
        // Not in the table: its first two letters.
        assert_eq!(short_label("Klingon"), "KL");
        assert_eq!(short_label(""), "?");
        let names: Vec<String> = ["English (US)", "Russian", "English (Dvorak)", "English (UK)"]
            .map(String::from)
            .to_vec();
        assert_eq!(short_labels(&names), ["EN", "RU", "EN2", "EN3"]);
        let k = Keyboard {
            layouts: names,
            layout: 2,
            name: "English (Dvorak)".into(),
            ..Keyboard::default()
        };
        assert_eq!(k.label(), "EN2");
        // An index past the list: the name's own label.
        let k = Keyboard {
            layouts: vec!["English (US)".into()],
            layout: 5,
            name: "German".into(),
            ..Keyboard::default()
        };
        assert_eq!(k.label(), "DE");
        assert!(!k.switches(), "one layout: nothing to switch to");
    }

    #[test]
    fn the_primary_output_is_where_one_monitor_things_go() {
        let mut s = state();
        // A metator that does not say which is primary: the focused one.
        assert_eq!(s.primary_output().unwrap().name, "DP-1");
        s.outputs[1].primary = true;
        assert_eq!(s.primary_output().unwrap().name, "HDMI-A-1");
        assert!(s.apply(
            r#"{"event":"workspaces","outputs":[{"name":"DP-1","focused":false,"primary":false,"rect":[0,0,1920,1080],"workspaces":[]},
                {"name":"HDMI-A-1","focused":true,"primary":true,"rect":[1920,0,1280,1024],"workspaces":[]}]}"#
                .replace('\n', "")
                .as_str()
        ));
        assert_eq!(s.primary_output().unwrap().name, "HDMI-A-1");
        s.outputs.iter_mut().for_each(|o| {
            o.primary = false;
            o.focused = false;
        });
        assert_eq!(s.primary_output().unwrap().name, "DP-1", "nobody says: the first");
        s.outputs.clear();
        assert!(s.primary_output().is_none());
    }

    #[test]
    fn what_is_summoned_goes_where_the_pointer_is() {
        let mut s = state();
        // Nobody says where the pointer is: the focused output.
        assert_eq!(s.current_output().unwrap().name, "DP-1");
        s.outputs[1].pointer = true;
        assert_eq!(
            s.current_output().unwrap().name,
            "HDMI-A-1",
            "the pointer's, not the focused one"
        );
        s.outputs[0].primary = true;
        assert_eq!(s.current_output().unwrap().name, "HDMI-A-1", "nor the primary one");
        assert_eq!(
            s.primary_output().unwrap().name,
            "DP-1",
            "popups stay on the primary output"
        );
        assert!(s.apply(
            r#"{"event":"workspaces","outputs":[{"name":"DP-1","focused":true,"primary":false,"pointer":true,"rect":[0,0,1920,1080],"workspaces":[]},
                {"name":"HDMI-A-1","focused":false,"primary":true,"pointer":false,"rect":[1920,0,1280,1024],"workspaces":[]}]}"#
                .replace('\n', "")
                .as_str()
        ));
        assert_eq!(s.current_output().unwrap().name, "DP-1");
        s.outputs.iter_mut().for_each(|o| {
            o.pointer = false;
            o.focused = false;
        });
        assert_eq!(s.current_output().unwrap().name, "HDMI-A-1", "neither: the primary one");
        s.outputs[1].primary = false;
        assert_eq!(
            s.current_output().unwrap().name,
            "DP-1",
            "nobody says anything: the first"
        );
        s.outputs.clear();
        assert!(s.current_output().is_none());
    }

    #[test]
    fn the_state_is_asked_for_and_read() {
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("metator.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut w = s.try_clone().unwrap();
            let mut line = String::new();
            BufReader::new(s).read_line(&mut line).unwrap();
            writeln!(
                w,
                r#"{{"ok":true,"state":{{"mode":"tiling","outputs":[{{"name":"DP-1","focused":true}},{{"name":"DP-2","pointer":true}}]}}}}"#
            )
            .unwrap();
            line
        });
        let s = ask_state(&path, Duration::from_secs(2)).unwrap();
        assert_eq!(server.join().unwrap(), "state\n");
        assert_eq!(s.current_output().unwrap().name, "DP-2");
        assert!(ask_state(&dir.path().join("nobody.sock"), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn overlays_and_the_last_focus_are_read() {
        let mut s = state();
        assert!(
            !s.overlay_on("DP-1") && !s.overlay_on("HDMI-A-1"),
            "none said: none open"
        );
        assert!(s.apply(
            r#"{"event":"overlays","overlays":{"switcher":{"open":true,"output":"DP-1"},"overview":{"open":false,"output":null,"apps":[],"name":null},"menu":{"open":false,"output":null,"window":null}}}"#
        ));
        assert!(s.overlay_on("DP-1"));
        assert!(!s.overlay_on("HDMI-A-1"), "another output's switcher");
        assert!(s.apply(
            r#"{"event":"overlays","overlays":{"switcher":{"open":false,"output":null},"overview":{"open":true,"output":"HDMI-A-1","apps":["foot"],"name":"Foot"},"menu":{"open":false,"output":null,"window":null}}}"#
        ));
        assert!(!s.overlay_on("DP-1") && s.overlay_on("HDMI-A-1"));
        assert!(s.apply(r#"{"event":"overlays","overlays":{"menu":{"open":true,"output":"DP-1","window":"w1"}}}"#));
        assert!(s.overlay_on("DP-1") && !s.overlay_on("HDMI-A-1"));
        assert!(s.apply(r#"{"event":"windows","windows":[{"id":"w1","focused_at":12},{"id":"w2"}]}"#));
        assert_eq!(s.windows.iter().map(|w| w.focused_at).collect::<Vec<_>>(), [12, 0]);
    }

    #[test]
    fn events_update_the_state() {
        let mut s = state();
        assert_eq!(s.output_names(), ["DP-1", "HDMI-A-1"]);
        assert_eq!(s.focus.as_ref().unwrap().title, "~");
        assert!(s.apply(r#"{"event":"focus","focus":null}"#));
        assert!(s.focus.is_none());
        assert!(s.apply(r#"{"event":"mode","mode":"stacking","layout":"columns"}"#));
        assert_eq!(s.mode, "stacking");
        assert!(s.apply(r#"{"event":"workspaces","outputs":[{"name":"DP-1","focused":true,"rect":[0,0,1920,1080],"workspaces":[]}]}"#));
        assert_eq!(s.output_names(), ["DP-1"]);
        // Not an event, or an unknown one: nothing changes.
        assert!(!s.apply(r#"{"ok":true}"#));
        assert!(!s.apply("garbage"));
        assert!(!s.apply(r#"{"event":"new-thing","x":1}"#));
    }

    #[test]
    fn each_bar_gets_its_own_share() {
        let s = state();
        let dp: Value = serde_json::from_str(&s.share("DP-1")).unwrap();
        assert_eq!(dp["workspaces"].as_array().unwrap().len(), 2);
        assert_eq!(
            dp["workspaces"][0],
            json!({ "n": 1, "active": true, "occupied": true, "urgent": false })
        );
        assert_eq!(dp["focus"]["app_id"], "foot");
        assert_eq!(dp["mode"], "tiling");
        let hdmi: Value = serde_json::from_str(&s.share("HDMI-A-1")).unwrap();
        assert_eq!(hdmi["workspaces"][0]["urgent"], true);
        assert!(hdmi["focus"].is_null(), "the focused window is on the other output");
        assert!(!s.share("DP-1").contains('\n'));
    }

    #[test]
    fn each_taskbar_gets_its_outputs_windows() {
        let mut s = state();
        s.windows = vec![
            WindowGeom {
                window: "limen-window-7".into(),
                app_id: "foot".into(),
                title: "~".into(),
                output: "DP-1".into(),
                workspace_id: Some(0),
                ..WindowGeom::default()
            },
            WindowGeom {
                window: "limen-window-8".into(),
                app_id: "firefox".into(),
                title: "News".into(),
                output: "DP-1".into(),
                workspace_id: Some(3),
                minimized: true,
                urgent: true,
                ..WindowGeom::default()
            },
            WindowGeom {
                window: "limen-window-9".into(),
                app_id: "mpv".into(),
                output: "HDMI-A-1".into(),
                workspace_id: Some(1),
                ..WindowGeom::default()
            },
        ];
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp.as_array().unwrap().len(), 2, "only this output's windows");
        assert_eq!(
            dp[0],
            json!({ "id": "limen-window-7", "app_id": "foot", "title": "~", "focused": true,
                    "minimized": false, "urgent": false, "ws": 1, "shown": true, "edge": "" })
        );
        assert_eq!(dp[1]["ws"], 2);
        assert_eq!(dp[1]["shown"], false, "its workspace is not shown");
        assert_eq!(dp[1]["minimized"], true);
        assert_eq!(dp[1]["urgent"], true);
        // The edges of the usable area a window on screen reaches.
        let usable = s.outputs[0].usable_area.unwrap_or(s.outputs[0].rect);
        s.windows[0].visible = true;
        s.windows[0].rect = Some([usable[0] + 100.0, usable[1] + 300.0, 400.0, usable[3] - 300.0]);
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp[0]["edge"], "bottom");
        s.windows[0].rect = Some([usable[0] + 100.0, usable[1] + 100.0, 400.0, 300.0]);
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp[0]["edge"], "", "a window in the middle reaches no edge");
        // Its place, as shares of the output (a pager's outline).
        let o = s.outputs[0].rect;
        s.windows[0].rect = Some([o[0] + o[2] / 4.0, o[1] + o[3] / 2.0, o[2] / 2.0, o[3]]);
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp[0]["box"], json!([0.25, 0.5, 0.5, 0.5]), "clamped to the output");
        assert!(dp[1].get("box").is_none(), "minimized: no place");
        s.windows[0].rect = Some([usable[0] + 100.0, usable[1] + 100.0, 400.0, 300.0]);
        s.windows[0].maximized = true;
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp[0]["edge"], "both");
        s.windows[0].minimized = true;
        let dp: Value = serde_json::from_str(&s.taskbar("DP-1")).unwrap();
        assert_eq!(dp[0]["edge"], "", "minimized: on no edge");
        let hdmi: Value = serde_json::from_str(&s.taskbar("HDMI-A-1")).unwrap();
        assert_eq!(hdmi[0]["app_id"], "mpv");
        assert_eq!(hdmi[0]["focused"], false);
        // One output: every window.
        s.outputs.truncate(1);
        assert_eq!(
            serde_json::from_str::<Value>(&s.taskbar("DP-1"))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn a_bars_window_actions_name_their_window() {
        assert!(window_action_ok("focus-window", &["limen-window-3"]));
        assert!(window_action_ok("close-window", &["limen-window-3"]));
        assert!(!window_action_ok("close-window", &[]), "never the focused window's");
        assert!(!window_action_ok("minimize-window", &["--all"]));
        assert!(window_action_ok(
            "move-window-to-workspace",
            &["2", "--window", "limen-window-3"]
        ));
        assert!(!window_action_ok("move-window-to-workspace", &["2"]));
        assert!(!window_action_ok(
            "move-window-to-workspace",
            &["2", "--window", "w", "--follow"]
        ));
        assert!(window_action_ok("focus-workspace", &["2"]));
    }

    #[test]
    fn the_focus_is_walked_to_another_output() {
        let mut s = state();
        assert!(s.focus_moves_to("DP-1").is_empty());
        assert_eq!(s.focus_moves_to("HDMI-A-1"), ["focus-output-right"]);
        s.outputs.push(Output {
            name: "DP-2".into(),
            rect: [3200.0, 0.0, 1920.0, 1080.0],
            ..Output::default()
        });
        assert_eq!(s.focus_moves_to("DP-2"), ["focus-output-right", "focus-output-right"]);
        s.outputs[0].focused = false;
        s.outputs[2].focused = true;
        assert_eq!(s.focus_moves_to("DP-1"), ["focus-output-left", "focus-output-left"]);
    }

    /// What metator 0.2.3 said when the shell subscribed (taken from the
    /// released metator, `us,ru`, no window): no `pointer`, no `overlays`,
    /// no `focused_at`, no Caps Lock.
    const STATE_0_2_3: &str = r#"{"event":"state","state":{"attention":[],"focus":null,"keyboard":{"layout":0,"layouts":["English (US)","Russian"],"name":"English (US)"},"layout":"columns","layouts":["columns","master-stack","monocle","grid","spiral","dwindle"],"mode":"tiling","outputs":[{"focused":true,"name":"HEADLESS-1","primary":true,"rect":[0,0,800,600],"usable_area":[0,0,800,600],"workspaces":[{"active":true,"focused":false,"id":0,"index":1,"layout":"columns","layout_state":{"count":0,"tabbed":false},"name":null,"occupied":false,"urgent":false,"window_ids":[],"windows":0}]}],"version":1,"windows":[]}}"#;

    /// What the metator of 0.2.4 says (metator/docs/ipc.md): the keyboard's
    /// lock keys, the switches, the overlays, the windows' `focused_at`, the
    /// pointer's output, and fields the shell does not read.
    const STATE_0_2_4: &str = r#"{"event":"state","state":{"version":1,"mode":"tiling","layout":"columns",
        "layouts":["columns","master-stack","monocle","grid","spiral","dwindle"],
        "outputs":[{"name":"DP-1","focused":true,"primary":true,"pointer":true,"rect":[0,0,1920,1080],"usable_area":[0,40,1920,1040],
            "workspaces":[{"index":1,"id":0,"active":true,"occupied":true,"urgent":false,"focused":true,"windows":1,
                "layout":"monocle","layout_state":{"index":1,"count":1,"tabbed":false},"name":"web","window_ids":["limen-window-7"]}]}],
        "focus":{"window":"limen-window-7","app_id":"foot","title":"~","output":"DP-1","workspace":1,"floating":false,"maximized":false,"fullscreen":false},
        "attention":[],
        "windows":[{"id":"limen-window-7","app_id":"foot","title":"~","output":"DP-1","workspace":1,"workspace_id":0,
            "rect":[8,48,948,1024],"content":[10,50,944,1020],"visible":true,"focused":true,"tiled":true,"floating":false,
            "maximized":false,"fullscreen":false,"minimized":false,"urgent":false,"always_on_top":false,"all_workspaces":false,
            "snapped":null,"tabbed":false,"scratchpad":false,"pid":4711,"focused_at":12}],
        "keyboard":{"layouts":["English (US)","Russian"],"layout":1,"name":"Russian","caps_lock":true,"num_lock":false},
        "switches":{"lid":null,"tablet_mode":false},
        "settling":{"limit":8,"windows":{}},
        "overlays":{"switcher":{"open":false,"output":null},"overview":{"open":true,"output":"DP-1","apps":[],"name":null},
            "menu":{"open":false,"output":null,"window":null}}}}"#;

    #[test]
    fn the_state_of_0_2_3_is_read() {
        let mut s = State::default();
        assert!(s.apply(STATE_0_2_3));
        assert_eq!(s.mode, "tiling");
        assert_eq!(s.output_names(), ["HEADLESS-1"]);
        assert_eq!(s.outputs[0].usable_area, Some([0.0, 0.0, 800.0, 600.0]));
        assert!(
            s.outputs[0].primary && !s.outputs[0].pointer,
            "no pointer said: on no output"
        );
        let k = s.keyboard.clone().unwrap();
        assert_eq!((k.label(), k.caps_lock, k.num_lock), ("EN".to_owned(), false, false));
        assert_eq!(s.overlays, Overlays::default());
        assert_eq!(s.current_output().unwrap().name, "HEADLESS-1");
        // Its keyboard event, and a window without `focused_at`.
        assert!(s.apply(
            r#"{"event":"keyboard","keyboard":{"layout":1,"layouts":["English (US)","Russian"],"name":"Russian"}}"#
        ));
        assert_eq!(s.keyboard.as_ref().unwrap().label(), "RU");
        assert!(s.apply(
            r#"{"event":"windows","windows":[{"id":"w1","app_id":"foot","rect":[0,0,10,10],"visible":true,"pid":7}]}"#
        ));
        assert_eq!((s.windows[0].focused_at, s.windows[0].pid), (0, Some(7)));
    }

    /// What the metator of 0.2.4 said, taken from it (limen and metator of
    /// the release, `us,ru`, a window, Caps Lock pressed in limen).
    const STATE_0_2_4_TAKEN: &str = r#"{"event":"state","state":{"attention":[],"focus":{"app_id":"foot","floating":false,"fullscreen":false,"maximized":false,"output":"HEADLESS-1","title":"stub foot","window":"limen-window-2","workspace":1},"keyboard":{"caps_lock":true,"layout":0,"layouts":["English (US)","Russian"],"name":"English (US)","num_lock":false},"layout":"columns","layouts":["columns","master-stack","monocle","grid","spiral","dwindle"],"mode":"tiling","outputs":[{"focused":true,"name":"HEADLESS-1","pointer":true,"primary":true,"rect":[0,0,800,600],"usable_area":[0,0,800,600],"workspaces":[{"active":true,"focused":true,"id":0,"index":1,"layout":"columns","layout_state":{"count":1,"index":1,"tabbed":false},"name":null,"occupied":true,"urgent":false,"window_ids":["limen-window-2"],"windows":1},{"active":false,"focused":false,"id":1,"index":2,"layout":"columns","layout_state":{"count":0,"tabbed":false},"name":null,"occupied":false,"urgent":false,"window_ids":[],"windows":0}]}],"overlays":{"menu":{"open":false,"output":null,"window":null},"overview":{"apps":[],"name":null,"open":false,"output":null},"switcher":{"open":false,"output":null}},"settling":{"limit":3,"windows":{}},"switches":{"lid":null,"tablet_mode":null},"version":1,"windows":[{"all_workspaces":false,"always_on_top":false,"app_id":"foot","content":[10,10,384,580],"floating":false,"focused":true,"focused_at":1,"fullscreen":false,"id":"limen-window-2","maximized":false,"minimized":false,"output":"HEADLESS-1","pid":1222309,"rect":[8,8,388,584],"scratchpad":false,"snapped":null,"tabbed":false,"tiled":true,"title":"stub foot","urgent":false,"visible":true,"workspace":1,"workspace_id":0}]}}"#;

    #[test]
    fn the_state_metator_0_2_4_said_is_read() {
        let mut s = State::default();
        assert!(s.apply(STATE_0_2_4_TAKEN));
        assert_eq!(s.output_names(), ["HEADLESS-1"]);
        assert!(s.outputs[0].pointer && s.outputs[0].primary);
        assert_eq!(s.outputs[0].workspaces.len(), 2);
        assert_eq!(s.focus.as_ref().unwrap().window, "limen-window-2");
        assert_eq!((s.windows[0].focused_at, s.windows[0].pid), (1, Some(1222309)));
        let k = s.keyboard.as_ref().unwrap();
        assert!(k.caps_lock && !k.num_lock && k.label() == "EN");
        assert!(!s.overlay_on("HEADLESS-1"));
    }

    #[test]
    fn the_state_of_0_2_4_is_read() {
        let mut s = State::default();
        assert!(s.apply(&STATE_0_2_4.replace('\n', "")));
        assert_eq!(s.output_names(), ["DP-1"]);
        assert!(s.outputs[0].pointer);
        assert_eq!(s.focus.as_ref().unwrap().app_id, "foot");
        assert_eq!(s.windows[0].focused_at, 12);
        let k = s.keyboard.clone().unwrap();
        assert_eq!((k.label(), k.caps_lock, k.num_lock), ("RU".to_owned(), true, false));
        assert!(s.overlay_on("DP-1"));
        // Its events: the keyboard with its locks, and the switches (which
        // the shell does not read: not an event for it).
        assert!(s.apply(
            r#"{"event":"keyboard","keyboard":{"layouts":["English (US)","Russian"],"layout":1,"name":"Russian","caps_lock":false,"num_lock":true}}"#
        ));
        let k = s.keyboard.clone().unwrap();
        assert!(!k.caps_lock && k.num_lock);
        assert!(!s.apply(r#"{"event":"switches","switches":{"lid":true,"tablet_mode":null}}"#));
        assert_eq!(s.keyboard, Some(k), "nothing else changed");
    }

    #[test]
    fn a_field_in_another_form_is_taken_as_unset_and_the_rest_kept() {
        // A newer metator saying fields in forms this shell does not know:
        // each of them is unset, everything else is read.
        let changed = STATE_0_2_4
            .replace('\n', "")
            .replace(r#""pointer":true"#, r#""pointer":"yes""#)
            .replace(r#""caps_lock":true"#, r#""caps_lock":{"on":true}"#)
            .replace(r#""focused_at":12"#, r#""focused_at":-3.5"#)
            .replace(r#""usable_area":[0,40,1920,1040]"#, r#""usable_area":{"x":0}"#)
            .replace(r#""overview":{"open":true"#, r#""overview":{"open":1"#);
        let mut s = State::default();
        assert!(s.apply(&changed), "the state is not dropped");
        assert_eq!(s.output_names(), ["DP-1"]);
        assert!(s.outputs[0].focused && !s.outputs[0].pointer);
        assert_eq!(s.outputs[0].usable_area, None);
        assert_eq!(s.outputs[0].rect, [0.0, 0.0, 1920.0, 1080.0]);
        assert_eq!(s.outputs[0].workspaces.len(), 1);
        assert_eq!(s.focus.as_ref().unwrap().title, "~");
        assert_eq!((s.windows[0].focused_at, s.windows[0].pid), (0, Some(4711)));
        let k = s.keyboard.as_ref().unwrap();
        assert_eq!((k.label(), k.caps_lock), ("RU".to_owned(), false));
        assert!(!s.overlays.overview.open && s.overlays.overview.output.as_deref() == Some("DP-1"));
        for name in ["pointer", "caps_lock", "focused_at", "usable_area", "open"] {
            assert!(warned(name), "{name} warned about");
        }
        assert!(!warned("rect"));
        // A whole part in another form: that part unset, the rest kept.
        let mut s = State::default();
        assert!(s.apply(
            r#"{"event":"state","state":{"mode":"tiling","keyboard":"English","outputs":[{"name":"DP-1","workspaces":7}],"overlays":[]}}"#
        ));
        assert_eq!((s.mode.as_str(), s.keyboard.is_none()), ("tiling", true));
        assert!(s.outputs[0].workspaces.is_empty());
        // Events too.
        assert!(s.apply(
            r#"{"event":"keyboard","keyboard":{"layouts":"us","layout":0,"name":"English (US)","caps_lock":true}}"#
        ));
        let k = s.keyboard.as_ref().unwrap();
        assert!(k.layouts.is_empty() && k.caps_lock && k.name == "English (US)");
    }

    #[test]
    fn words_are_quoted_for_metator() {
        assert_eq!(quote("focus-workspace"), "focus-workspace");
        assert_eq!(quote("two words"), "\"two words\"");
        assert_eq!(quote("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn an_action_is_sent_and_its_reply_read() {
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("metator.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut got = Vec::new();
            for reply in [r#"{"ok":true}"#, r#"{"ok":false,"error":"unknown action"}"#] {
                let (s, _) = listener.accept().unwrap();
                let mut w = s.try_clone().unwrap();
                let mut line = String::new();
                BufReader::new(s).read_line(&mut line).unwrap();
                got.push(line.trim_end().to_owned());
                writeln!(w, "{reply}").unwrap();
            }
            got
        });
        send_action(&path, &["focus-workspace".into(), "2".into()]).unwrap();
        let err = send_action(&path, &["nope".into()]).unwrap_err();
        assert!(err.to_string().contains("unknown action"));
        assert_eq!(server.join().unwrap(), ["action focus-workspace 2", "action nope"]);
    }
}
