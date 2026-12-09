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
//! nearest freedesktop symbolic icon): a tray tints a symbolic icon as it
//! tints its own. A plugin with an icon file of its own (`icon.png` in its
//! folder) is also shown by it, as a pixmap, for a tray that draws those
//! first: read and decoded here, in the shell, never by the plugin.
//!
//! The status follows the indicator's state: `idle` is Passive (a tray may
//! hide it), `attention` and `warning` NeedsAttention, the rest Active.
//! Its menu has the indicator's submenus and checkmarks.
//!
//! A tray that starts after the items were made, or starts again, finds
//! them: when the watcher's name gets an owner, every item registers again.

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
    /// The plugin's icon file, decoded (sizes, ARGB32 in network order).
    pixmap: Vec<(i32, i32, Vec<u8>)>,
    menu: Vec<MenuItem>,
}

#[derive(Debug, Clone, PartialEq)]
struct MenuItem {
    id: String,
    label: String,
    separator: bool,
    checked: i64,
    enabled: bool,
    /// A submenu's items.
    items: Vec<MenuItem>,
}

/// The largest icon file read (bytes) and side kept (pixels).
const ICON_BYTES: u64 = 256 * 1024;
const ICON_SIDE: u32 = 256;

/// A plugin's `icon.png`, as a tray's pixmaps: at 22, 32 and 48 pixels and
/// its own size (up to 256), each ARGB32 in network byte order. Nothing
/// when there is none, or it is not a PNG of a sane size; a link is not
/// followed out of the plugin's folder.
pub fn pixmaps(dir: &std::path::Path) -> Vec<(i32, i32, Vec<u8>)> {
    let path = dir.join("icon.png");
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return Vec::new();
    };
    if !meta.is_file() || meta.len() > ICON_BYTES {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes));
    r.set_format(image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    r.limits(limits);
    let Ok(img) = r.decode() else {
        return Vec::new();
    };
    let img = img.to_rgba8();
    let own = img.width().max(img.height()).min(ICON_SIDE);
    let mut sides: Vec<u32> = vec![22, 32, 48, own];
    sides.sort_unstable();
    sides.dedup();
    sides
        .into_iter()
        .map(|side| {
            let small = image::imageops::resize(&img, side, side, image::imageops::FilterType::Triangle);
            let mut argb = Vec::with_capacity((side * side * 4) as usize);
            for p in small.pixels() {
                let [r, g, b, a] = p.0;
                argb.extend([a, r, g, b]);
            }
            (side as i32, side as i32, argb)
        })
        .collect()
}

/// An item's status from its indicator's state.
fn status_of(state: &str) -> &'static str {
    match state {
        "idle" => "Passive",
        "attention" | "warning" => "NeedsAttention",
        _ => "Active",
    }
}

fn menu_of(v: &Value) -> Vec<MenuItem> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|m| MenuItem {
            id: m["id"].as_str().unwrap_or("").to_owned(),
            label: m["label"].as_str().unwrap_or("").to_owned(),
            separator: m["separator"] == true,
            checked: m["checked"].as_i64().unwrap_or(-1),
            enabled: m["enabled"] != false,
            items: menu_of(&m["items"]),
        })
        .collect()
}

/// The menu's entries in the order dbusmenu numbers them (1 on; 0 is the
/// root), each with its parent's number.
fn flat(items: &[MenuItem]) -> Vec<(i32, &MenuItem)> {
    fn walk<'a>(items: &'a [MenuItem], parent: i32, out: &mut Vec<(i32, &'a MenuItem)>) {
        for m in items {
            out.push((parent, m));
            let me = out.len() as i32;
            walk(&m.items, me, out);
        }
    }
    let mut out = Vec::new();
    walk(items, 0, &mut out);
    out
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
/// indicator. `pixmap` is its icon file's, decoded.
fn shown_of(p: &Value, pixmap: Vec<(i32, i32, Vec<u8>)>) -> Option<Shown> {
    let i = &p["indicator"];
    if p["enabled"] != true || p["state"] != "running" || !i.is_object() {
        return None;
    }
    let name = p["name"].as_str().unwrap_or("");
    let text = i["text"].as_str().unwrap_or("");
    let state = i["state"].as_str().unwrap_or("normal");
    let menu = menu_of(&i["menu"]);
    Some(Shown {
        title: if text.is_empty() {
            name.to_owned()
        } else {
            format!("{name} {text}")
        },
        icon: theme_icon(i["icon"].as_str().unwrap_or("")).to_owned(),
        tip: i["tooltip"].as_str().unwrap_or("").to_owned(),
        status: status_of(state).to_owned(),
        pixmap,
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
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        self.shown.pixmap.clone()
    }
    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        self.shown.icon.clone()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        (
            self.shown.icon.clone(),
            self.shown.pixmap.clone(),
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

    /// Its popup at the point, or the press for a plugin without one.
    fn activate(&self, x: i32, y: i32) {
        if let Some(p) = self.plugins.upgrade() {
            p.activated(&self.key, x, y);
        }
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
        let all = flat(&self.items);
        let Some((_, m)) = all.get(id as usize - 1) else {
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
        if !m.items.is_empty() {
            p.insert("children-display".into(), owned("submenu"));
        }
        p
    }

    /// The layout under `id`, `depth` levels of it (-1: all).
    fn layout(&self, id: i32, depth: i32) -> Layout {
        let all = flat(&self.items);
        let children = if depth == 0 {
            Vec::new()
        } else {
            all.iter()
                .enumerate()
                .filter(|(_, (parent, _))| *parent == id)
                .map(|(i, _)| {
                    let (cid, props, kids) = self.layout(i as i32 + 1, depth - 1);
                    owned((cid, props, kids))
                })
                .collect()
        };
        (id, self.props(id), children)
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(&self, parent_id: i32, recursion_depth: i32, _property_names: Vec<String>) -> (u32, Layout) {
        (self.revision, self.layout(parent_id, recursion_depth.max(-1)))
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
        let all = flat(&self.items);
        let Some((_, m)) = all.get(id as usize - 1) else {
            return;
        };
        if m.separator || !m.enabled || m.id.is_empty() || !m.items.is_empty() {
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
    /// Listens for the watcher's name getting an owner (closed with this).
    watch: Option<Connection>,
}

impl Drop for Export {
    fn drop(&mut self) {
        if let Some(c) = self.watch.take() {
            let _ = c.close();
        }
    }
}

impl Export {
    pub fn new(plugins: Weak<Plugins>) -> Export {
        Export {
            watch: watch_watcher(plugins.clone()),
            plugins,
            items: BTreeMap::new(),
            said: String::new(),
        }
    }

    /// Every item registered again (a watcher that has just started).
    pub fn register_again(&mut self) {
        let mut failed = None;
        for (key, (conn, _)) in &self.items {
            if let Err(e) = register(conn) {
                failed = Some(format!("{key}: {e}"));
            }
        }
        if let Some(e) = failed {
            self.say(e);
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
            let Some(id) = p["id"].as_str() else { continue };
            // Its icon file read once, when its item is made.
            let pixmap = match self.items.get(id) {
                Some((_, old)) => old.pixmap.clone(),
                None => self
                    .plugins
                    .upgrade()
                    .and_then(|p| p.with(id, |e| e.plugin.dir.clone()))
                    .map(|d| pixmaps(&d))
                    .unwrap_or_default(),
            };
            if let Some(s) = shown_of(p, pixmap) {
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
        // No watcher yet is no failure: it registers the item when it
        // comes (`watch_watcher`).
        let r = register(&conn);
        self.items.insert(key.to_owned(), (conn, shown));
        match r {
            Err(zbus::Error::MethodError(name, _, _))
                if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
            {
                Ok(())
            }
            r => r,
        }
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
        if old.icon != shown.icon || old.pixmap != shown.pixmap {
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

/// An item made known to the watcher by its connection's name.
fn register(conn: &Connection) -> zbus::Result<()> {
    let me = conn.unique_name().map(|n| n.to_string()).unwrap_or_default();
    conn.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(me.as_str(),),
    )?;
    Ok(())
}

/// A thread that registers every item again whenever the watcher's name
/// gets an owner (a tray that starts later, or again). It sleeps until the
/// bus says so, and ends when its connection is closed (the export's drop).
fn watch_watcher(plugins: Weak<Plugins>) -> Option<Connection> {
    let conn = Connection::session().ok()?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus")
        .ok()?
        .member("NameOwnerChanged")
        .ok()?
        .arg(0, "org.kde.StatusNotifierWatcher")
        .ok()?
        .build();
    let messages = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(8)).ok()?;
    std::thread::Builder::new()
        .name("plugins tray watcher".into())
        .spawn(move || {
            for m in messages {
                let Ok(m) = m else { return };
                let Ok((_, _, new)) = m.body().deserialize::<(String, String, String)>() else {
                    continue;
                };
                if new.is_empty() {
                    continue;
                }
                let Some(p) = plugins.upgrade() else { return };
                p.tray_watcher_came();
            }
        })
        .ok()?;
    Some(conn)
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
        let s = shown_of(&on, Vec::new()).unwrap();
        assert_eq!(s.title, "Weather 14°");
        assert_eq!(s.icon, "weather-few-clouds-symbolic");
        assert_eq!(s.status, "NeedsAttention");
        assert_eq!(s.menu.len(), 1);
        let mut off = on.clone();
        off["enabled"] = json!(false);
        assert!(shown_of(&off, Vec::new()).is_none());
        let mut hidden = on.clone();
        hidden["indicator"] = Value::Null;
        assert!(shown_of(&hidden, Vec::new()).is_none());
        let mut failed = on;
        failed["state"] = json!("failed");
        assert!(shown_of(&failed, Vec::new()).is_none());
        assert_eq!(theme_icon("nothing-known"), "application-x-addon-symbolic");
    }

    #[test]
    fn the_status_follows_the_indicator_s_state() {
        assert_eq!(status_of("idle"), "Passive");
        assert_eq!(status_of("normal"), "Active");
        assert_eq!(status_of("busy"), "Active");
        assert_eq!(status_of("active"), "Active");
        assert_eq!(status_of("attention"), "NeedsAttention");
        assert_eq!(status_of("warning"), "NeedsAttention");
    }

    /// dbusmenu numbers a submenu's items after it, each told its parent,
    /// and lays out as deep as asked; a submenu is opened, not chosen.
    #[test]
    fn a_submenu_and_its_checkmarks_are_laid_out_as_dbusmenu_says() {
        let v = json!([
            { "id": "a", "label": "Refresh", "checked": -1, "enabled": true, "separator": false },
            { "id": "", "label": "Units", "checked": -1, "enabled": true, "separator": false, "items": [
                { "id": "c", "label": "Celsius", "checked": 1, "enabled": true, "separator": false },
                { "id": "f", "label": "Fahrenheit", "checked": 0, "enabled": true, "separator": false },
            ] },
            { "id": "", "label": "", "checked": -1, "enabled": true, "separator": true },
        ]);
        let menu = Menu {
            key: "w".into(),
            items: menu_of(&v),
            revision: 1,
            plugins: Weak::new(),
        };
        let all = flat(&menu.items);
        assert_eq!(
            all.iter().map(|(p, m)| (*p, m.label.as_str())).collect::<Vec<_>>(),
            [(0, "Refresh"), (0, "Units"), (2, "Celsius"), (2, "Fahrenheit"), (0, "")]
        );
        let (_, _, top) = menu.layout(0, -1);
        assert_eq!(top.len(), 3);
        let (_, props, kids) = menu.layout(2, -1);
        assert_eq!(kids.len(), 2);
        assert_eq!(props.get("children-display"), Some(&owned("submenu")));
        let p = menu.props(3);
        assert_eq!(p.get("toggle-type"), Some(&owned("checkmark")));
        assert_eq!(p.get("toggle-state"), Some(&owned(1i32)));
        assert_eq!(menu.props(5).get("type"), Some(&owned("separator")));
        // One level asked: the root's children, none of theirs.
        let (_, _, top) = menu.layout(0, 1);
        let units: Layout = top[1].clone().try_into().unwrap();
        assert!(units.2.is_empty());
    }

    #[test]
    fn a_plugin_s_icon_file_is_a_tray_s_pixmaps_and_nothing_else_is() {
        let t = tempfile::tempdir().unwrap();
        assert!(pixmaps(t.path()).is_empty());
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([10, 20, 30, 255]));
        img.save(t.path().join("icon.png")).unwrap();
        let p = pixmaps(t.path());
        assert_eq!(
            p.iter().map(|(w, h, _)| (*w, *h)).collect::<Vec<_>>(),
            [(22, 22), (32, 32), (48, 48), (64, 64)]
        );
        // ARGB in network order.
        assert_eq!(&p[0].2[..4], &[255, 10, 20, 30]);
        assert_eq!(p[0].2.len(), 22 * 22 * 4);
        // Not a PNG: nothing.
        std::fs::write(t.path().join("icon.png"), b"GIF89a not a png").unwrap();
        assert!(pixmaps(t.path()).is_empty());
        // A link: not followed.
        let o = tempfile::tempdir().unwrap();
        img.save(o.path().join("x.png")).unwrap();
        std::fs::remove_file(t.path().join("icon.png")).unwrap();
        std::os::unix::fs::symlink(o.path().join("x.png"), t.path().join("icon.png")).unwrap();
        assert!(pixmaps(t.path()).is_empty());
    }
}
