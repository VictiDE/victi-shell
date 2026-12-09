//! The plugins' indicators as StatusNotifierItems, for a look whose bar is
//! not VictiDE's (a `shell` look such as Vitreus, which runs a shell of its
//! own): each indicator is an item on the session bus, its menu a
//! `com.canonical.dbusmenu`, so the look's tray shows it with no patch to
//! the look and none to the plugin (victi-session's docs/plugins.md, §10).
//!
//! Only while such a look is applied and a plugin shows an indicator: with
//! VictiDE's own bar nothing here runs, and with no plugin nothing at all.
//! Each item has a connection of its own (its unique name is what it is
//! registered by, the way most programs register theirs); it goes when the
//! indicator does, and the watcher forgets it with its name.
//!
//! The icon is a name of the icon theme (the kit's icon mapped to the
//! nearest freedesktop symbolic icon), not a picture of the glyph: a tray
//! tints a symbolic icon as it tints its own.

use std::collections::{BTreeMap, HashMap};
use std::sync::Weak;

use serde_json::Value;
use zbus::blocking::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value as ZValue};

use super::Plugins;

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";

/// What an item shows.
#[derive(Debug, Clone, PartialEq, Default)]
struct Shown {
    title: String,
    icon: String,
    tip: String,
    status: String,
    menu: Vec<MenuItem>,
}

#[derive(Debug, Clone, PartialEq)]
struct MenuItem {
    id: String,
    label: String,
    separator: bool,
    checked: i64,
    enabled: bool,
}

/// The kit's icon as the icon theme's nearest symbolic one.
pub fn theme_icon(kit: &str) -> &'static str {
    match kit {
        "sun" => "weather-clear-symbolic",
        "cloud-sun" => "weather-few-clouds-symbolic",
        "cloud-moon" => "weather-few-clouds-night-symbolic",
        "cloud" => "weather-overcast-symbolic",
        "cloud-rain" | "umbrella" => "weather-showers-symbolic",
        "cloud-snow" | "snowflake" => "weather-snow-symbolic",
        "cloud-lightning" | "lightning" => "weather-storm-symbolic",
        "cloud-fog" => "weather-fog-symbolic",
        "cpu" | "gauge" | "memory" | "chart-line" | "chart-bar" => "utilities-system-monitor-symbolic",
        "clipboard-text" | "copy" => "edit-paste-symbolic",
        "calculator" => "accessories-calculator-symbolic",
        "monitor" => "video-display-symbolic",
        "bell" => "preferences-system-notifications-symbolic",
        "warning" => "dialog-warning-symbolic",
        "info" => "dialog-information-symbolic",
        "music-note" | "play" | "pause" => "audio-x-generic-symbolic",
        "wifi-high" => "network-wireless-symbolic",
        "battery-full" => "battery-full-symbolic",
        "speaker-high" => "audio-volume-high-symbolic",
        "microphone" => "audio-input-microphone-symbolic",
        "keyboard" => "input-keyboard-symbolic",
        "clock" | "timer" => "preferences-system-time-symbolic",
        "calendar" => "x-office-calendar-symbolic",
        "gear" => "emblem-system-symbolic",
        "globe" => "web-browser-symbolic",
        "terminal" => "utilities-terminal-symbolic",
        "folder" => "folder-symbolic",
        "file" | "note" => "text-x-generic-symbolic",
        "lock" => "changes-prevent-symbolic",
        "moon" => "weather-clear-night-symbolic",
        "power" => "system-shutdown-symbolic",
        _ => "application-x-addon-symbolic",
    }
}

/// One entry of `Plugins::list_of` as what its item shows; none without an
/// indicator.
fn shown_of(p: &Value) -> Option<Shown> {
    let i = &p["indicator"];
    if p["enabled"] != true || p["state"] != "running" || !i.is_object() {
        return None;
    }
    let name = p["name"].as_str().unwrap_or("");
    let text = i["text"].as_str().unwrap_or("");
    let state = i["state"].as_str().unwrap_or("normal");
    let menu = i["menu"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| MenuItem {
            id: m["id"].as_str().unwrap_or("").to_owned(),
            label: m["label"].as_str().unwrap_or("").to_owned(),
            separator: m["separator"] == true,
            checked: m["checked"].as_i64().unwrap_or(-1),
            enabled: m["enabled"] != false,
        })
        .collect();
    Some(Shown {
        title: if text.is_empty() {
            name.to_owned()
        } else {
            format!("{name} {text}")
        },
        icon: theme_icon(i["icon"].as_str().unwrap_or("")).to_owned(),
        tip: i["tooltip"].as_str().unwrap_or("").to_owned(),
        status: if matches!(state, "attention" | "warning") {
            "NeedsAttention"
        } else {
            "Active"
        }
        .to_owned(),
        menu,
    })
}

// ── the item ──────────────────────────────────────────────────

struct Item {
    key: String,
    shown: Shown,
    plugins: Weak<Plugins>,
}

impl Item {
    fn ask(&self, words: &[&str]) {
        if let Some(p) = self.plugins.upgrade() {
            p.scene_request(words);
        }
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> String {
        "ApplicationStatus".into()
    }
    #[zbus(property)]
    fn id(&self) -> String {
        format!("victi-plugin-{}", self.key)
    }
    #[zbus(property)]
    fn title(&self) -> String {
        self.shown.title.clone()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        self.shown.status.clone()
    }
    #[zbus(property)]
    fn icon_name(&self) -> String {
        self.shown.icon.clone()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        (
            self.shown.icon.clone(),
            Vec::new(),
            self.shown.title.clone(),
            self.shown.tip.clone(),
        )
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).expect("a path")
    }

    fn activate(&self, _x: i32, _y: i32) {
        let key = self.key.clone();
        self.ask(&["press", &key, "left"]);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {
        let key = self.key.clone();
        self.ask(&["press", &key, "middle"]);
    }
    fn scroll(&self, delta: i32, _orientation: String) {
        let key = self.key.clone();
        let d = if delta > 0 { "1" } else { "-1" };
        self.ask(&["scroll", &key, d]);
    }
    fn context_menu(&self, _x: i32, _y: i32) {}

    #[zbus(signal)]
    async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn new_status(emitter: &SignalEmitter<'_>, status: String) -> zbus::Result<()>;
}

// ── its menu ──────────────────────────────────────────────────

struct Menu {
    key: String,
    items: Vec<MenuItem>,
    revision: u32,
    plugins: Weak<Plugins>,
}

fn owned<'a>(v: impl Into<ZValue<'a>>) -> OwnedValue {
    OwnedValue::try_from(v.into()).expect("a value without file descriptors")
}

type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
/// A tooltip: icon name, pixmaps (width, height, ARGB bytes), title, text.
type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);

impl Menu {
    fn props(&self, id: i32) -> HashMap<String, OwnedValue> {
        let mut p = HashMap::new();
        if id == 0 {
            p.insert("children-display".into(), owned("submenu"));
            return p;
        }
        let Some(m) = self.items.get(id as usize - 1) else {
            return p;
        };
        if m.separator {
            p.insert("type".into(), owned("separator"));
            return p;
        }
        p.insert("label".into(), owned(m.label.replace('_', "__")));
        p.insert("enabled".into(), owned(m.enabled));
        if m.checked >= 0 {
            p.insert("toggle-type".into(), owned("checkmark"));
            p.insert("toggle-state".into(), owned(m.checked as i32));
        }
        p
    }

    fn layout(&self, id: i32) -> Layout {
        let children = if id == 0 {
            (1..=self.items.len() as i32)
                .map(|i| owned((i, self.props(i), Vec::<OwnedValue>::new())))
                .collect()
        } else {
            Vec::new()
        };
        (id, self.props(id), children)
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(&self, parent_id: i32, _recursion_depth: i32, _property_names: Vec<String>) -> (u32, Layout) {
        (self.revision, self.layout(parent_id))
    }
    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        ids.into_iter().map(|i| (i, self.props(i))).collect()
    }
    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id != "clicked" || id < 1 {
            return;
        }
        let Some(m) = self.items.get(id as usize - 1) else {
            return;
        };
        if m.separator || !m.enabled || m.id.is_empty() {
            return;
        }
        if let Some(p) = self.plugins.upgrade() {
            p.scene_request(&["choose", &self.key, &m.id]);
        }
    }
    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, e, d, t) in events {
            self.event(id, e, d, t);
        }
        Vec::new()
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }
    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }

    #[zbus(signal)]
    async fn layout_updated(emitter: &SignalEmitter<'_>, revision: u32, parent: i32) -> zbus::Result<()>;
}

// ── the export ────────────────────────────────────────────────

/// The items exported now, by plugin.
pub struct Export {
    plugins: Weak<Plugins>,
    items: BTreeMap<String, (Connection, Shown)>,
    /// The last failure said (said once).
    said: String,
}

impl Export {
    pub fn new(plugins: Weak<Plugins>) -> Export {
        Export {
            plugins,
            items: BTreeMap::new(),
            said: String::new(),
        }
    }

    fn say(&mut self, e: String) {
        if e != self.said {
            eprintln!("victi-shell: plugins' tray items: {e}");
            self.said = e;
        }
    }

    /// The registry as it is now (`Plugins::list_of`): items made, changed
    /// or dropped to match.
    pub fn update(&mut self, list: &Value) {
        let mut want: BTreeMap<String, Shown> = BTreeMap::new();
        for p in list.as_array().into_iter().flatten() {
            if let (Some(id), Some(s)) = (p["id"].as_str(), shown_of(p)) {
                want.insert(id.to_owned(), s);
            }
        }
        self.items.retain(|k, _| want.contains_key(k));
        for (key, shown) in want {
            let r = match self.items.get(&key) {
                Some((_, old)) if *old == shown => Ok(()),
                Some(_) => self.change(&key, shown),
                None => self.add(&key, shown),
            };
            if let Err(e) = r {
                self.say(format!("{key}: {e}"));
            }
        }
    }

    fn add(&mut self, key: &str, shown: Shown) -> zbus::Result<()> {
        let item = Item {
            key: key.to_owned(),
            shown: shown.clone(),
            plugins: self.plugins.clone(),
        };
        let menu = Menu {
            key: key.to_owned(),
            items: shown.menu.clone(),
            revision: 1,
            plugins: self.plugins.clone(),
        };
        let conn = zbus::blocking::connection::Builder::session()?
            .serve_at(ITEM_PATH, item)?
            .serve_at(MENU_PATH, menu)?
            .build()?;
        let me = conn.unique_name().map(|n| n.to_string()).unwrap_or_default();
        conn.call_method(
            Some("org.kde.StatusNotifierWatcher"),
            "/StatusNotifierWatcher",
            Some("org.kde.StatusNotifierWatcher"),
            "RegisterStatusNotifierItem",
            &(me.as_str(),),
        )?;
        self.items.insert(key.to_owned(), (conn, shown));
        Ok(())
    }

    fn change(&mut self, key: &str, shown: Shown) -> zbus::Result<()> {
        let Some((conn, old)) = self.items.get_mut(key) else {
            return Ok(());
        };
        let item = conn.object_server().interface::<_, Item>(ITEM_PATH)?;
        item.get_mut().shown = shown.clone();
        let e = item.signal_emitter();
        if old.title != shown.title {
            zbus::block_on(Item::new_title(e))?;
        }
        if old.icon != shown.icon {
            zbus::block_on(Item::new_icon(e))?;
        }
        if old.tip != shown.tip || old.title != shown.title {
            zbus::block_on(Item::new_tool_tip(e))?;
        }
        if old.status != shown.status {
            zbus::block_on(Item::new_status(e, shown.status.clone()))?;
        }
        if old.menu != shown.menu {
            let menu = conn.object_server().interface::<_, Menu>(MENU_PATH)?;
            let revision = {
                let mut m = menu.get_mut();
                m.items = shown.menu.clone();
                m.revision += 1;
                m.revision
            };
            zbus::block_on(Menu::layout_updated(menu.signal_emitter(), revision, 0))?;
        }
        *old = shown;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_running_enabled_plugins_with_an_indicator_are_items() {
        let on = json!({ "id": "w", "name": "Weather", "enabled": true, "state": "running",
            "indicator": { "icon": "cloud-sun", "text": "14°", "tooltip": "Clear", "state": "attention",
                "menu": [ { "id": "r", "label": "Refresh", "checked": -1, "enabled": true, "separator": false } ] } });
        let s = shown_of(&on).unwrap();
        assert_eq!(s.title, "Weather 14°");
        assert_eq!(s.icon, "weather-few-clouds-symbolic");
        assert_eq!(s.status, "NeedsAttention");
        assert_eq!(s.menu.len(), 1);
        let mut off = on.clone();
        off["enabled"] = json!(false);
        assert!(shown_of(&off).is_none());
        let mut hidden = on.clone();
        hidden["indicator"] = Value::Null;
        assert!(shown_of(&hidden).is_none());
        let mut failed = on;
        failed["state"] = json!("failed");
        assert!(shown_of(&failed).is_none());
        assert_eq!(theme_icon("nothing-known"), "application-x-addon-symbolic");
    }
}
