//! The desktop widgets (`widgets/`, `[widgets]` of shell.toml): what each
//! type is (its sizes, its options, what its part needs), the layout's
//! maths (the grid, the edges of the widgets beside it, a widget kept on its
//! output, a free place for a new one), which output an item's `output`
//! names, the scene each output runs (a prepared copy with only the parts
//! and permissions its widgets need), `[[widgets.item]]` edited in
//! shell.toml as the dock edits `[dock] pinned` (comments kept), and what
//! each output's widgets are told.
//!
//! Pure but for the file it writes, so it is tested on its own.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use victi_config::{WidgetItem, WidgetOption, WidgetSize, WidgetsConfig};

// ── the catalogue ──────────────────────────────────────────────────────

/// What the part of a type needs of the scene: the shared declarations of
/// a service (`widgets/data/NAME.scn`, which carries the `service` and its
/// models) and the permission words that service takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Data {
    /// `clock`, told when the minute changes.
    Clock,
    /// `clock.seconds`: only while a widget there shows the seconds.
    Seconds,
    Media,
    Audio,
    /// `audio.spectrum`: its own permission, streamed while shown.
    Spectrum,
    Battery,
    Network,
    Bluetooth,
    Apps,
    /// The machine's figures (scaena's `system`).
    System,
    Disks,
    /// `system.processes`: its own permission.
    Processes,
    /// The scene's own folder (a note's text).
    Files,
}

impl Data {
    /// Its file under `widgets/data/`, or none (a permission only).
    pub fn part(self) -> Option<&'static str> {
        Some(match self {
            Data::Clock => "clock",
            Data::Seconds => "seconds",
            Data::Media => "media",
            Data::Audio => "audio",
            Data::Spectrum => "spectrum",
            Data::Battery => "battery",
            Data::Network => "network",
            Data::Bluetooth => "bluetooth",
            Data::System => "system",
            Data::Disks => "disks",
            Data::Processes => "processes",
            Data::Files | Data::Apps => return None,
        })
    }

    /// The words of `permissions { services: … }` it takes.
    pub fn permissions(self) -> &'static [&'static str] {
        match self {
            Data::Clock | Data::Seconds => &["clock"],
            Data::Media => &["media", "media.*"],
            Data::Audio => &["audio", "audio.*"],
            Data::Spectrum => &["audio.spectrum"],
            Data::Battery => &["battery"],
            Data::Network => &["network"],
            Data::Bluetooth => &["bluetooth"],
            Data::Apps => &["apps", "apps.launch"],
            Data::System | Data::Disks => &["system"],
            Data::Processes => &["system.processes"],
            Data::Files => &["files", "files.write"],
        }
    }
}

/// The default of an option, and so its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptDefault {
    Bool(bool),
    Int(i64, i64, i64),
    List(&'static [&'static str]),
}

/// One type of widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Type {
    pub name: &'static str,
    /// What it is called in the gallery and in Settings.
    pub title: &'static str,
    pub sizes: &'static [WidgetSize],
    pub default_size: WidgetSize,
    pub data: &'static [Data],
    /// Its options and their defaults.
    pub options: &'static [(&'static str, OptDefault)],
    /// It asks the internet for something (only once allowed in shell.toml).
    pub internet: bool,
}

use WidgetSize::{L, M, S, Xl};

/// Every type this version shows, in the gallery's order. Sizes as
/// the earlier design's: cells of 72 px, 16 between two (`WidgetSize::cells`).
pub const TYPES: &[Type] = &[
    Type {
        name: "clock",
        title: "Clock",
        sizes: &[S, M, L],
        default_size: M,
        data: &[Data::Clock],
        options: &[("seconds", OptDefault::Bool(false)), ("date", OptDefault::Bool(true))],
        internet: false,
    },
    Type {
        name: "analog",
        title: "Analog clock",
        sizes: &[S, L],
        default_size: S,
        data: &[Data::Clock],
        options: &[("seconds", OptDefault::Bool(false))],
        internet: false,
    },
    Type {
        name: "calendar",
        title: "Calendar",
        sizes: &[S, L],
        default_size: L,
        data: &[Data::Clock],
        options: &[("monday", OptDefault::Bool(true))],
        internet: false,
    },
    Type {
        name: "moon",
        title: "Moon",
        sizes: &[S],
        default_size: S,
        data: &[Data::Clock],
        options: &[],
        internet: false,
    },
    Type {
        name: "media",
        title: "Now playing",
        sizes: &[M, L],
        default_size: M,
        data: &[Data::Media],
        options: &[],
        internet: false,
    },
    Type {
        name: "visualizer",
        title: "Visualizer",
        sizes: &[M, L, Xl],
        default_size: M,
        data: &[Data::Spectrum, Data::Media],
        options: &[("mirror", OptDefault::Bool(false))],
        internet: false,
    },
    Type {
        name: "volume",
        title: "Volume",
        sizes: &[S],
        default_size: S,
        data: &[Data::Audio],
        options: &[],
        internet: false,
    },
    Type {
        name: "battery",
        title: "Battery",
        sizes: &[S, M],
        default_size: S,
        data: &[Data::Battery],
        options: &[],
        internet: false,
    },
    Type {
        name: "network",
        title: "Network",
        sizes: &[S, M],
        default_size: S,
        data: &[Data::Network],
        options: &[],
        internet: false,
    },
    Type {
        name: "devices",
        title: "Device batteries",
        sizes: &[M, L],
        default_size: M,
        data: &[Data::Bluetooth],
        options: &[],
        internet: false,
    },
    Type {
        name: "notifications",
        title: "Notifications",
        sizes: &[S],
        default_size: S,
        data: &[],
        options: &[],
        internet: false,
    },
    Type {
        name: "workspaces",
        title: "Workspaces",
        sizes: &[M, L],
        default_size: M,
        data: &[],
        options: &[],
        internet: false,
    },
    Type {
        name: "keyboard",
        title: "Keyboard layout",
        sizes: &[S],
        default_size: S,
        data: &[],
        options: &[],
        internet: false,
    },
    Type {
        name: "nightlight",
        title: "Night light",
        sizes: &[S],
        default_size: S,
        data: &[],
        options: &[],
        internet: false,
    },
    Type {
        name: "note",
        title: "Note",
        sizes: &[S, M, L],
        default_size: M,
        data: &[Data::Files],
        options: &[],
        internet: false,
    },
    Type {
        name: "shortcuts",
        title: "Shortcuts",
        sizes: &[S, M],
        default_size: M,
        data: &[Data::Apps],
        options: &[("apps", OptDefault::List(&[]))],
        internet: false,
    },
    Type {
        name: "system",
        title: "System",
        sizes: &[S, M, L],
        default_size: M,
        data: &[Data::System],
        options: &[],
        internet: false,
    },
    Type {
        name: "monitor",
        title: "Monitor",
        sizes: &[M, L, Xl],
        default_size: L,
        data: &[Data::System],
        options: &[],
        internet: false,
    },
    Type {
        name: "netspeed",
        title: "Network speed",
        sizes: &[S, M],
        default_size: M,
        data: &[Data::System],
        options: &[],
        internet: false,
    },
    Type {
        name: "disks",
        title: "Disks",
        sizes: &[M, L],
        default_size: M,
        data: &[Data::Disks],
        options: &[],
        internet: false,
    },
    Type {
        name: "processes",
        title: "Top processes",
        sizes: &[M, L],
        default_size: M,
        data: &[Data::Processes],
        options: &[("count", OptDefault::Int(5, 3, 8))],
        internet: false,
    },
    Type {
        name: "weather",
        title: "Weather",
        sizes: &[S, M],
        default_size: M,
        data: &[],
        options: &[],
        internet: true,
    },
];

/// A plugin's widget (`plugin:ID` in shell.toml): drawn from what the
/// plugin says, with the kit (lib/kit.scn), in widgets/types/plugin.scn.
/// Not in [`TYPES`]: the gallery lists the enabled plugins' widgets beside
/// them.
pub const PLUGIN: Type = Type {
    name: "plugin",
    title: "Plugin",
    sizes: &[S, M, L],
    default_size: M,
    data: &[],
    options: &[],
    internet: false,
};

pub fn type_of(name: &str) -> Option<&'static Type> {
    if let Some(id) = name.strip_prefix("plugin:") {
        return (!id.is_empty()).then_some(&PLUGIN);
    }
    TYPES.iter().find(|t| t.name == name)
}

/// A widget's options as its part reads them: each of its type's, of its
/// kind, the default where the file says nothing or something of another
/// kind (an older version's, a hand edit), a number kept in its range.
pub fn options_of(t: &Type, given: &BTreeMap<String, WidgetOption>) -> BTreeMap<&'static str, Value> {
    let mut out = BTreeMap::new();
    for (key, d) in t.options {
        let v = match (d, given.get(*key)) {
            (OptDefault::Bool(_), Some(WidgetOption::Bool(b))) => json!(b),
            (OptDefault::Bool(b), _) => json!(b),
            (OptDefault::Int(_, lo, hi), Some(WidgetOption::Int(n))) => json!((*n).clamp(*lo, *hi)),
            (OptDefault::Int(n, _, _), _) => json!(n),
            (OptDefault::List(_), Some(WidgetOption::List(l))) => json!(l),
            (OptDefault::List(l), _) => json!(l),
        };
        out.insert(*key, v);
    }
    out
}

/// An option as `msg widgets set ID KEY VALUE` writes it, read as the kind
/// its type takes.
pub fn parse_option(t: &Type, key: &str, value: &str) -> Result<WidgetOption, String> {
    let (_, d) = t.options.iter().find(|(k, _)| *k == key).ok_or_else(|| {
        let keys: Vec<&str> = t.options.iter().map(|(k, _)| *k).collect();
        if keys.is_empty() {
            format!("a {} widget has no options", t.name)
        } else {
            format!("a {} widget's options are {}", t.name, keys.join(", "))
        }
    })?;
    match d {
        OptDefault::Bool(_) => match value {
            "true" | "on" | "yes" => Ok(WidgetOption::Bool(true)),
            "false" | "off" | "no" => Ok(WidgetOption::Bool(false)),
            _ => Err(format!("{key} is on or off")),
        },
        OptDefault::Int(_, lo, hi) => match value.parse::<i64>() {
            Ok(n) if (*lo..=*hi).contains(&n) => Ok(WidgetOption::Int(n)),
            _ => Err(format!("{key} is a number from {lo} to {hi}")),
        },
        OptDefault::List(_) => Ok(WidgetOption::List(
            value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        )),
    }
}

// ── the layout's maths ────────────────────────────────────────────────

/// A cell of the desktop grid and the gap between two, logical pixels.
pub const CELL: i64 = 72;
pub const GAP: i64 = 16;
/// How near an edge must come to another widget's to take it.
pub const ALIGN: i64 = 12;
/// What a new widget keeps from the edges of the usable area.
pub const MARGIN: i64 = 32;

/// A size's width and height in logical pixels.
pub fn size_px(size: WidgetSize) -> (i64, i64) {
    let (c, r) = size.cells();
    let px = |n: u32| i64::from(n) * CELL + (i64::from(n) - 1) * GAP;
    (px(c), px(r))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Rect {
    pub fn of(item: &WidgetItem) -> Rect {
        let (w, h) = size_px(item.size);
        Rect {
            x: item.x,
            y: item.y,
            w,
            h,
        }
    }

    fn overlaps(&self, o: &Rect, gap: i64) -> bool {
        self.x < o.x + o.w + gap
            && self.x + self.w + gap > o.x
            && self.y < o.y + o.h + gap
            && self.y + self.h + gap > o.y
    }
}

/// `v` on a grid of `step` (1: as it is).
pub fn snap(v: i64, step: i64) -> i64 {
    if step <= 1 {
        v
    } else {
        (v as f64 / step as f64).round() as i64 * step
    }
}

/// Kept on an output of `bounds` (width, height): on the grid, inside it;
/// one larger than the output sits at its corner.
pub fn place(r: Rect, bounds: (i64, i64), step: i64) -> Rect {
    let x = snap(r.x, step).clamp(0, (bounds.0 - r.w).max(0));
    let y = snap(r.y, step).clamp(0, (bounds.1 - r.h).max(0));
    Rect { x, y, ..r }
}

/// A moved widget lined up with its neighbours: an edge within [`ALIGN`]
/// of another widget's edge takes it, or sits [`GAP`] beside it, so a
/// layout falls into straight columns and even gaps without the hand
/// having to. Either the left or the right edge may be the one that lines
/// up (the nearer), and the top or the bottom.
pub fn align(r: Rect, others: &[Rect]) -> Rect {
    let nearest = |value: i64, targets: &[i64]| -> Option<i64> {
        targets
            .iter()
            .copied()
            .filter(|t| (t - value).abs() <= ALIGN)
            .min_by_key(|t| ((t - value).abs(), *t))
    };
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for o in others {
        xs.extend([o.x, o.x + o.w, o.x + o.w + GAP, o.x - GAP]);
        ys.extend([o.y, o.y + o.h, o.y + o.h + GAP, o.y - GAP]);
    }
    let mut out = r;
    let pick = |a: Option<i64>, b: Option<i64>, start: i64, len: i64| match (a, b) {
        (Some(a), Some(b)) if (a - start).abs() <= (b - start - len).abs() => Some(a),
        (Some(_), Some(b)) => Some(b - len),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b - len),
        (None, None) => None,
    };
    if let Some(x) = pick(nearest(r.x, &xs), nearest(r.x + r.w, &xs), r.x, r.w) {
        out.x = x;
    }
    if let Some(y) = pick(nearest(r.y, &ys), nearest(r.y + r.h, &ys), r.y, r.h) {
        out.y = y;
    }
    out
}

/// Where a widget let go at `r` lands: on the grid, lined up with the
/// others, kept on its output.
pub fn landing(r: Rect, others: &[Rect], bounds: (i64, i64), step: i64) -> Rect {
    let on_grid = place(r, bounds, step);
    let lined = align(on_grid, others);
    // Lined up, it may have left the output: kept on it (not on the grid
    // again, which would undo the lining up).
    place(lined, bounds, 1)
}

/// The first place a widget of `size` fits, rows from the top left of the
/// usable area (`usable`: x, y, width, height on the output), keeping
/// [`MARGIN`] from its edges and [`GAP`] from the others; else touching the
/// others and the edges; else, the desktop full, a step down and right of
/// the top left corner for each widget there already, so none hides
/// another one whole.
pub fn free_spot(size: (i64, i64), others: &[Rect], usable: Rect, step: i64) -> (i64, i64) {
    let step = step.max(8);
    for (margin, gap) in [(MARGIN, GAP - 1), (0, 0)] {
        let mut y = usable.y + margin;
        while y + size.1 <= usable.y + usable.h - margin {
            let mut x = usable.x + margin;
            while x + size.0 <= usable.x + usable.w - margin {
                let r = Rect {
                    x,
                    y,
                    w: size.0,
                    h: size.1,
                };
                if !others.iter().any(|o| r.overlaps(o, gap)) {
                    return (x, y);
                }
                x += step;
            }
            y += step;
        }
    }
    let k = others.len() as i64 % 8;
    (usable.x + MARGIN + 3 * step * k, usable.y + MARGIN + 3 * step * k)
}

// ── which output an item names ────────────────────────────────────────

/// An output as the shell knows it: its connector and what the compositor
/// says it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Screen {
    pub name: String,
    pub make: String,
    pub model: String,
}

impl Screen {
    /// Its make and model, or nothing where the compositor does not say.
    fn kind(&self) -> String {
        let make = self.make.trim();
        let model = self.model.trim();
        if make.is_empty() || make.eq_ignore_ascii_case("unknown") || model.is_empty() {
            return String::new();
        }
        format!("{make} {model}")
    }
}

/// The name an item on `screen` is saved with: its make and model, which
/// follow the monitor to another connector; with two of one kind plugged
/// in, or a monitor that does not say, the connector too (or alone).
pub fn identity(screen: &Screen, all: &[Screen]) -> String {
    let kind = screen.kind();
    if kind.is_empty() {
        return screen.name.clone();
    }
    if all.iter().any(|o| o.name != screen.name && o.kind() == kind) {
        return format!("{kind} {}", screen.name);
    }
    kind
}

/// Whether an item saved as `saved` is on `screen` now: its identity, its
/// connector, or its make and model alone (saved while it was the only one
/// of its kind) on the first of that kind by connector.
pub fn is_on(saved: &str, screen: &Screen, all: &[Screen]) -> bool {
    if saved == screen.name || saved == identity(screen, all) {
        return true;
    }
    let kind = screen.kind();
    if kind.is_empty() || saved != kind {
        return false;
    }
    let first = all.iter().filter(|o| o.kind() == kind).map(|o| o.name.as_str()).min();
    first == Some(screen.name.as_str())
}

/// The items on `screen`, in the file's order.
pub fn items_on<'a>(items: &'a [WidgetItem], screen: &Screen, all: &[Screen]) -> Vec<&'a WidgetItem> {
    items.iter().filter(|i| is_on(&i.output, screen, all)).collect()
}

// ── what an output's scene is told ────────────────────────────────────

/// One output's widgets as its scene reads them (`text wid.layout`): each
/// with its place kept on the output (whatever the file says), its size in
/// pixels, and its options. `bounds` is the output's logical size.
#[cfg(test)]
pub fn layout_json(items: &[&WidgetItem], bounds: (i64, i64)) -> String {
    layout_json_in(items, bounds, [0; 4])
}

/// The items a look that draws a shell of its own leaves to VictiDE: the
/// plugins' widgets only (its own desktop is its business).
pub fn plugin_items(items: Vec<&WidgetItem>) -> Vec<&WidgetItem> {
    items.into_iter().filter(|i| i.kind.starts_with("plugin:")).collect()
}

/// As [`layout_json`], each widget kept inside the room a look's bar
/// leaves (`room`: top, right, bottom, left, in pixels), wherever the file
/// says it is.
pub fn layout_json_in(items: &[&WidgetItem], bounds: (i64, i64), room: [i64; 4]) -> String {
    let [top, right, bottom, left] = room.map(|v| v.clamp(0, 512));
    let list: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(slot, item)| {
            let t = type_of(&item.kind);
            let size = match t {
                Some(t) if t.sizes.contains(&item.size) => item.size,
                Some(t) => t.default_size,
                None => WidgetSize::S,
            };
            let (w, h) = size_px(size);
            let r = place(
                Rect {
                    x: item.x - left,
                    y: item.y - top,
                    w,
                    h,
                },
                ((bounds.0 - left - right).max(w), (bounds.1 - top - bottom).max(h)),
                1,
            );
            let r = Rect {
                x: r.x + left,
                y: r.y + top,
                ..r
            };
            let mut v = json!({
                "id": item.id,
                "type": t.map_or("missing", |t| t.name),
                "kind": item.kind,
                "plugin": item.kind.strip_prefix("plugin:").unwrap_or(""),
                "title": t.map_or(item.kind.as_str(), |t| t.title),
                "slot": slot,
                "x": r.x, "y": r.y, "w": w, "h": h,
                "size": size.name(),
                "sizes": t.map_or(vec!["s"], |t| t.sizes.iter().map(|s| s.name()).collect::<Vec<_>>()),
            });
            if let Some(t) = t {
                for (k, o) in options_of(t, &item.options) {
                    v[k] = o;
                }
            }
            v
        })
        .collect();
    Value::Array(list).to_string()
}

/// What the types on an output need: the data parts and the permissions,
/// each once. The seconds only where a clock there shows them.
pub fn needs(items: &[&WidgetItem]) -> (BTreeSet<&'static str>, BTreeSet<Data>, BTreeSet<&'static str>) {
    let mut types = BTreeSet::new();
    let mut data = BTreeSet::new();
    for item in items {
        let Some(t) = type_of(&item.kind) else {
            continue;
        };
        types.insert(t.name);
        data.extend(t.data.iter().copied());
        if matches!(t.name, "clock" | "analog") && options_of(t, &item.options).get("seconds") == Some(&json!(true)) {
            data.insert(Data::Seconds);
        }
    }
    let perms = data.iter().flat_map(|d| d.permissions().iter().copied()).collect();
    (types, data, perms)
}

// ── the prepared scene ────────────────────────────────────────────────

/// The marks of widgets/widgets.scn: the permissions line, and one line per
/// part (`// @widget NAME` for a type's, `// @data NAME` for a service's).
pub const MARK_PERMISSIONS: &str = "// @widgets-permissions";
pub const MARK_WIDGET: &str = "// @widget ";
pub const MARK_DATA: &str = "// @data ";

/// The scene's source with only the parts `types` and `data` need, and
/// only their permissions. Lines of parts not needed are left as comments,
/// so line numbers in the scene's errors stay the source's.
pub fn with_parts(
    source: &str,
    types: &BTreeSet<&str>,
    data: &BTreeSet<Data>,
    perms: &BTreeSet<&str>,
) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let mut permissions = false;
    let data_names: BTreeSet<&str> = data.iter().filter_map(|d| d.part()).collect();
    for line in source.split_inclusive('\n') {
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let body = line.trim_start();
        if line.contains(MARK_PERMISSIONS) && !body.starts_with("//") {
            if !body.starts_with("permissions") {
                return Err(format!(
                    "a line marked {MARK_PERMISSIONS} is not `permissions`: {}",
                    body.trim_end()
                ));
            }
            permissions = true;
            let words: Vec<String> = perms.iter().map(|p| format!("\"{p}\"")).collect();
            let decl = if words.is_empty() {
                // A scene with logic must ask for something; a part that
                // needs nothing still reads its own folder for nothing.
                "permissions { services: \"files\" }".to_owned()
            } else {
                format!("permissions {{ services: {} }}", words.join(", "))
            };
            out.push_str(&format!("{indent}{decl} {MARK_PERMISSIONS}\n"));
            continue;
        }
        let keep = match (line.split_once(MARK_WIDGET), line.split_once(MARK_DATA)) {
            (Some((_, name)), _) => types.contains(name.trim()),
            (_, Some((_, name))) => data_names.contains(name.trim()),
            _ => true,
        };
        if keep || body.starts_with("//") {
            out.push_str(line);
        } else {
            out.push_str(&format!("{indent}// (not here) {body}"));
            if !line.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    if !permissions {
        return Err(format!(
            "widgets/widgets.scn must mark its permissions with {MARK_PERMISSIONS}"
        ));
    }
    Ok(out)
}

/// A name for the copy of a set of parts: the same set, the same copy.
pub fn copy_name(types: &BTreeSet<&str>, data: &BTreeSet<Data>) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    types.hash(&mut h);
    data.hash(&mut h);
    format!("scenes-widgets-{:016x}", h.finish())
}

/// Copies `scenes/widgets` and `scenes/lib` into `dir`, writes the parts
/// into the copy of widgets.scn and returns its path.
pub fn prepare(scenes: &Path, dir: &Path, items: &[&WidgetItem]) -> Result<PathBuf, String> {
    let (types, data, perms) = needs(items);
    let path = scenes.join("widgets/widgets.scn");
    let source = fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let scene = with_parts(&source, &types, &data, &perms)?;
    let _ = fs::remove_dir_all(dir);
    for part in ["widgets", "lib"] {
        crate::scenefile::copy_dir(&scenes.join(part), &dir.join(part))
            .map_err(|e| format!("copying {part}/ to {}: {e}", dir.display()))?;
    }
    let out = dir.join("widgets/widgets.scn");
    fs::write(&out, scene).map_err(|e| format!("writing {}: {e}", out.display()))?;
    Ok(out)
}

// ── [[widgets.item]] in shell.toml ────────────────────────────────────

/// A change to the widgets of shell.toml.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Add(WidgetItem),
    Remove(String),
    /// Its new place (already worked out: landed, kept on its output).
    Move(String, i64, i64),
    /// Its new size, and its place kept on the output at that size.
    Size(String, WidgetSize, i64, i64),
    Set(String, String, WidgetOption),
    /// `[widgets] enabled`.
    Enabled(bool),
}

fn edit_value(v: &WidgetOption) -> toml_edit::Value {
    match v {
        WidgetOption::Bool(b) => (*b).into(),
        WidgetOption::Int(n) => (*n).into(),
        WidgetOption::Text(t) => t.as_str().into(),
        WidgetOption::List(l) => {
            let mut a = toml_edit::Array::new();
            for s in l {
                a.push(s.as_str());
            }
            toml_edit::Value::Array(a)
        }
    }
}

/// Sets `key` of a table, keeping what is written around its value.
fn set_key(t: &mut dyn toml_edit::TableLike, key: &str, v: toml_edit::Value) {
    match t.get_mut(key) {
        Some(toml_edit::Item::Value(old)) => {
            let mut v = v;
            *v.decor_mut() = old.decor().clone();
            *old = v;
        }
        _ => {
            t.insert(key, toml_edit::Item::Value(v));
        }
    }
}

/// shell.toml's text (`None`: no file yet, a short header with `version`
/// is the start) with `edit` made, checked by victi-config before it is
/// returned. Every other table, and the comments, stay as they were.
pub fn with_edit(text: Option<&str>, edit: &Edit) -> Result<String, String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};
    let fresh = victi_config::new_file_text::<victi_config::ShellConfig>();
    let base = text.unwrap_or(&fresh);
    let mut doc: DocumentMut = base.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let root = doc.as_table_mut();
    if root.get("widgets").is_none() {
        let mut t = Table::new();
        t.set_implicit(true);
        root.insert("widgets", Item::Table(t));
    }
    let widgets = root
        .get_mut("widgets")
        .and_then(Item::as_table_mut)
        .ok_or("[widgets] in shell.toml is not a table")?;
    if let Edit::Enabled(on) = edit {
        set_key(widgets, "enabled", (*on).into());
    } else {
        if widgets.get("item").is_none() {
            widgets.insert("item", Item::ArrayOfTables(ArrayOfTables::new()));
        }
        let list = widgets
            .get_mut("item")
            .and_then(Item::as_array_of_tables_mut)
            .ok_or("widgets.item in shell.toml is not a list of [[widgets.item]] tables")?;
        let find = |list: &ArrayOfTables, id: &str| {
            list.iter()
                .position(|t| t.get("id").and_then(Item::as_str) == Some(id))
                .ok_or_else(|| format!("there is no widget \"{id}\""))
        };
        match edit {
            Edit::Add(item) => {
                let mut t = Table::new();
                t.insert("id", Item::Value(item.id.as_str().into()));
                t.insert("type", Item::Value(item.kind.as_str().into()));
                t.insert("output", Item::Value(item.output.as_str().into()));
                t.insert("x", Item::Value(item.x.into()));
                t.insert("y", Item::Value(item.y.into()));
                t.insert("size", Item::Value(item.size.name().into()));
                if !item.options.is_empty() {
                    let mut o = toml_edit::InlineTable::new();
                    for (k, v) in &item.options {
                        o.insert(k, edit_value(v));
                    }
                    t.insert("options", Item::Value(toml_edit::Value::InlineTable(o)));
                }
                list.push(t);
            }
            Edit::Remove(id) => {
                let at = find(list, id)?;
                list.remove(at);
            }
            Edit::Move(id, x, y) => {
                let at = find(list, id)?;
                let t = list.get_mut(at).expect("found");
                set_key(t, "x", (*x).into());
                set_key(t, "y", (*y).into());
            }
            Edit::Size(id, size, x, y) => {
                let at = find(list, id)?;
                let t = list.get_mut(at).expect("found");
                set_key(t, "size", size.name().into());
                set_key(t, "x", (*x).into());
                set_key(t, "y", (*y).into());
            }
            Edit::Set(id, key, value) => {
                let at = find(list, id)?;
                let t = list.get_mut(at).expect("found");
                match t.get_mut("options") {
                    Some(Item::Value(toml_edit::Value::InlineTable(o))) => {
                        set_key(o, key, edit_value(value));
                        o.fmt();
                    }
                    Some(Item::Table(o)) => set_key(o, key, edit_value(value)),
                    Some(_) => return Err(format!("the options of widget \"{id}\" are not a table")),
                    None => {
                        let mut o = toml_edit::InlineTable::new();
                        o.insert(key, edit_value(value));
                        t.insert("options", Item::Value(toml_edit::Value::InlineTable(o)));
                    }
                }
            }
            Edit::Enabled(_) => unreachable!(),
        }
    }
    let out = doc.to_string();
    victi_config::load_str::<victi_config::ShellConfig>(Path::new("shell.toml"), &out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Makes `edit` in `dir/shell.toml` and writes it whole (beside it, renamed
/// over it); the watcher brings the change back like any edit. A file that
/// does not load is left alone: it says so.
pub fn edit_file(dir: &Path, edit: &Edit) -> Result<WidgetsConfig, String> {
    let path = dir.join("shell.toml");
    let text = match fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if let Some(t) = &text {
        victi_config::load_str::<victi_config::ShellConfig>(&path, t)
            .map_err(|e| format!("{e} (fix shell.toml first)"))?;
    }
    let out = with_edit(text.as_deref(), edit)?;
    crate::dock::write_atomic(&path, &out).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    victi_config::load_str::<victi_config::ShellConfig>(&path, &out)
        .map(|c| c.widgets)
        .map_err(|e| e.to_string())
}

/// A new item's id: its type and the first number free.
pub fn new_id(items: &[WidgetItem], kind: &str) -> String {
    (1..)
        .map(|n| format!("{kind}-{n}"))
        .find(|id| !items.iter().any(|i| &i.id == id))
        .expect("a free number")
}

/// A new item of `t` on `screen`, at the first free place of the usable
/// area. `usable` is relative to the output's corner.
pub fn new_item(
    items: &[WidgetItem],
    t: &Type,
    screen: &Screen,
    all: &[Screen],
    usable: Rect,
    step: i64,
) -> WidgetItem {
    let others: Vec<Rect> = items_on(items, screen, all).into_iter().map(Rect::of).collect();
    let (x, y) = free_spot(size_px(t.default_size), &others, usable, step);
    WidgetItem {
        id: new_id(items, t.name),
        kind: t.name.to_owned(),
        output: identity(screen, all),
        x,
        y,
        size: t.default_size,
        options: BTreeMap::new(),
    }
}

/// The next size a type comes in after `now` (round the end).
pub fn next_size(t: &Type, now: WidgetSize) -> WidgetSize {
    let at = t.sizes.iter().position(|s| *s == now);
    match at {
        Some(i) => t.sizes[(i + 1) % t.sizes.len()],
        None => t.default_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: &str, output: &str, x: i64, y: i64, size: WidgetSize) -> WidgetItem {
        WidgetItem {
            id: id.into(),
            kind: kind.into(),
            output: output.into(),
            x,
            y,
            size,
            options: BTreeMap::new(),
        }
    }

    fn screen(name: &str, make: &str, model: &str) -> Screen {
        Screen {
            name: name.into(),
            make: make.into(),
            model: model.into(),
        }
    }

    #[test]
    fn every_type_has_its_default_size_among_its_sizes_and_a_part() {
        let scenes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets");
        let mut names = BTreeSet::new();
        for t in TYPES {
            assert!(t.sizes.contains(&t.default_size), "{}", t.name);
            assert!(names.insert(t.name), "{} twice", t.name);
            assert!(
                scenes.join(format!("types/{}.scn", t.name)).is_file(),
                "widgets/types/{}.scn",
                t.name
            );
            for d in t.data {
                if let Some(p) = d.part() {
                    assert!(scenes.join(format!("data/{p}.scn")).is_file(), "widgets/data/{p}.scn");
                }
            }
        }
        assert!(scenes.join("data/seconds.scn").is_file());
        assert!(scenes.join("types/missing.scn").is_file());
        // Only the weather asks the internet.
        let online: Vec<&str> = TYPES.iter().filter(|t| t.internet).map(|t| t.name).collect();
        assert_eq!(online, ["weather"]);
    }

    #[test]
    fn sizes_are_cells_of_160_with_16_between() {
        assert_eq!(size_px(S), (160, 160));
        assert_eq!(size_px(M), (336, 160));
        assert_eq!(size_px(L), (336, 336));
        assert_eq!(size_px(Xl), (512, 336));
    }

    #[test]
    fn a_drop_snaps_to_the_grid_and_stays_on_the_output() {
        let r = Rect {
            x: 103,
            y: 45,
            w: 160,
            h: 160,
        };
        assert_eq!(
            place(r, (1280, 720), 8),
            Rect {
                x: 104,
                y: 48,
                w: 160,
                h: 160
            }
        );
        assert_eq!(place(r, (1280, 720), 1), r);
        // Past the right and bottom edges: kept on.
        let far = Rect { x: 1250, y: 700, ..r };
        assert_eq!(
            place(far, (1280, 720), 8),
            Rect {
                x: 1120,
                y: 560,
                w: 160,
                h: 160
            }
        );
        // Off the top left: at the corner.
        assert_eq!(
            place(Rect { x: -50, y: -3, ..r }, (1280, 720), 8),
            Rect {
                x: 0,
                y: 0,
                w: 160,
                h: 160
            }
        );
        // Larger than the output: at its corner.
        assert_eq!(
            place(
                Rect {
                    x: 40,
                    y: 40,
                    w: 512,
                    h: 336
                },
                (400, 300),
                8
            )
            .x,
            0
        );
        assert_eq!(snap(-5, 8), -8);
        assert_eq!(snap(4, 8), 8);
    }

    #[test]
    fn a_drop_lines_up_with_the_widget_beside_it() {
        let a = Rect {
            x: 32,
            y: 80,
            w: 160,
            h: 160,
        };
        // Let go 7 px lower than a's top and 10 px past a's right edge plus
        // the gap: takes a's top, sits a gap beside it.
        let r = Rect {
            x: 32 + 160 + 16 + 10,
            y: 87,
            w: 336,
            h: 160,
        };
        assert_eq!(
            align(r, &[a]),
            Rect {
                x: 208,
                y: 80,
                w: 336,
                h: 160
            }
        );
        // Below a, its left edge near a's: lines up under it, a gap below.
        let r = Rect {
            x: 40,
            y: 80 + 160 + 20,
            w: 160,
            h: 160,
        };
        assert_eq!(
            align(r, &[a]),
            Rect {
                x: 32,
                y: 256,
                w: 160,
                h: 160
            }
        );
        // Its right edge near a's right edge: the right edges line up.
        let r = Rect {
            x: 32 + 160 - 336 + 5,
            y: 400,
            w: 336,
            h: 160,
        };
        assert_eq!(align(r, &[a]).x + 336, 32 + 160);
        // Far from everything: left where it is.
        let r = Rect {
            x: 600,
            y: 400,
            w: 160,
            h: 160,
        };
        assert_eq!(align(r, &[a]), r);
        // The whole landing: grid, then the neighbour, then kept on the output.
        let r = Rect {
            x: 211,
            y: 83,
            w: 160,
            h: 160,
        };
        assert_eq!(
            landing(r, &[a], (1280, 720), 8),
            Rect {
                x: 208,
                y: 80,
                w: 160,
                h: 160
            }
        );
    }

    #[test]
    fn a_new_widget_goes_to_the_first_free_place_below_the_bar() {
        let usable = Rect {
            x: 0,
            y: 46,
            w: 1280,
            h: 674,
        };
        let (w, h) = size_px(M);
        assert_eq!(free_spot((w, h), &[], usable, 8), (32, 78));
        let first = Rect { x: 32, y: 78, w, h };
        let (x, y) = free_spot((w, h), &[first], usable, 8);
        assert_eq!(y, 78);
        assert!(x >= 32 + w + GAP, "beside the first, a gap away: {x}");
        // No room with the margins: against the edges and the others.
        let snug = Rect {
            x: 0,
            y: 0,
            w: 340,
            h: 170,
        };
        assert_eq!(free_spot((w, h), &[], snug, 8), (0, 0));
        // No room anywhere: a step down and right for each one there.
        let tiny = Rect {
            x: 0,
            y: 0,
            w: 300,
            h: 200,
        };
        assert_eq!(free_spot((w, h), &[], tiny, 8), (32, 32));
        let one = [Rect {
            x: 0,
            y: 0,
            w: 300,
            h: 200,
        }];
        assert_eq!(free_spot((w, h), &one, tiny, 8), (56, 56));
    }

    #[test]
    fn an_output_is_its_make_and_model_and_the_connector_only_when_needed() {
        let dell1 = screen("DP-1", "Dell Inc.", "DELL U2720Q");
        let lg = screen("HDMI-A-1", "LG", "27GL850");
        let unknown = screen("HEADLESS-1", "Unknown", "x");
        let all = [dell1.clone(), lg.clone(), unknown.clone()];
        assert_eq!(identity(&dell1, &all), "Dell Inc. DELL U2720Q");
        assert_eq!(identity(&unknown, &all), "HEADLESS-1");
        // Saved by identity: found again on another connector (replugged).
        let moved = screen("DP-3", "Dell Inc.", "DELL U2720Q");
        assert!(is_on("Dell Inc. DELL U2720Q", &moved, &[moved.clone(), lg.clone()]));
        assert!(!is_on("Dell Inc. DELL U2720Q", &lg, &[moved.clone(), lg.clone()]));
        // A connector written by hand works too.
        assert!(is_on("HDMI-A-1", &lg, &all));
        // Two of one kind: each its own, by connector.
        let dell2 = screen("DP-2", "Dell Inc.", "DELL U2720Q");
        let two = [dell1.clone(), dell2.clone()];
        assert_eq!(identity(&dell1, &two), "Dell Inc. DELL U2720Q DP-1");
        assert_eq!(identity(&dell2, &two), "Dell Inc. DELL U2720Q DP-2");
        assert!(is_on("Dell Inc. DELL U2720Q DP-2", &dell2, &two));
        assert!(!is_on("Dell Inc. DELL U2720Q DP-2", &dell1, &two));
        // Saved while it was alone: the first of its kind keeps it, not both.
        assert!(is_on("Dell Inc. DELL U2720Q", &dell1, &two));
        assert!(!is_on("Dell Inc. DELL U2720Q", &dell2, &two));
    }

    #[test]
    fn each_output_has_its_own_items() {
        let a = screen("HEADLESS-1", "VictiDE", "Left");
        let b = screen("HEADLESS-2", "VictiDE", "Right");
        let all = [a.clone(), b.clone()];
        let items = vec![
            item("clock-1", "clock", "VictiDE Left", 32, 80, M),
            item("clock-2", "clock", "VictiDE Right", 32, 80, S),
            item("cal", "calendar", "HEADLESS-2", 400, 80, L),
            item("gone", "clock", "Some Other Monitor", 0, 0, S),
        ];
        let ids = |s: &Screen| {
            items_on(&items, s, &all)
                .iter()
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&a), ["clock-1"]);
        assert_eq!(ids(&b), ["clock-2", "cal"]);
    }

    #[test]
    fn the_layout_keeps_places_on_the_output_and_fills_in_options() {
        let mut c = item("c", "clock", "DP-1", 5000, 40, Xl);
        c.options.insert("seconds".into(), WidgetOption::Bool(true));
        c.options.insert("date".into(), WidgetOption::Text("yes".into()));
        let mut p = item("p", "processes", "DP-1", 0, 0, M);
        p.options.insert("count".into(), WidgetOption::Int(40));
        let u = item("u", "steam", "DP-1", 10, 10, L);
        let v: Value = serde_json::from_str(&layout_json(&[&c, &p, &u], (1280, 720))).unwrap();
        // A clock has no extra large size: its default, medium.
        assert_eq!(v[0]["size"], "m");
        assert_eq!((v[0]["w"].as_i64(), v[0]["h"].as_i64()), (Some(336), Some(160)));
        assert_eq!(v[0]["x"], 1280 - 336);
        assert_eq!(v[0]["seconds"], true);
        // A word where a switch belongs: the default.
        assert_eq!(v[0]["date"], true);
        assert_eq!(v[1]["count"], 8);
        assert_eq!(v[1]["slot"], 1);
        // A type this version does not know: a plate that says so, kept.
        assert_eq!(v[2]["type"], "missing");
        assert_eq!(v[2]["kind"], "steam");
        assert_eq!(v[2]["w"], 160);
    }

    /// Under a look that draws a shell of its own, only the plugins'
    /// widgets are VictiDE's, and each stays inside the room its bar
    /// leaves, wherever the file put it.
    #[test]
    fn under_a_shell_look_a_plugin_s_widget_stays_inside_the_room() {
        let c = item("c", "clock", "DP-1", 0, 0, M);
        let p = item("p", "plugin:sysmon", "DP-1", 0, 0, M);
        let q = item("q", "plugin:notes", "DP-1", 5000, 5000, M);
        let all = [&c, &p, &q];
        let kept = plugin_items(all.to_vec());
        assert_eq!(kept.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["p", "q"]);
        let v: Value = serde_json::from_str(&layout_json_in(&kept, (1920, 1080), [56, 0, 72, 64])).unwrap();
        assert_eq!((v[0]["x"].as_i64(), v[0]["y"].as_i64()), (Some(64), Some(56)));
        let (x, y, w, h) = (
            v[1]["x"].as_i64().unwrap(),
            v[1]["y"].as_i64().unwrap(),
            v[1]["w"].as_i64().unwrap(),
            v[1]["h"].as_i64().unwrap(),
        );
        assert_eq!((x + w, y + h), (1920, 1080 - 72));
        // Without a room, the same as ever.
        assert_eq!(
            layout_json_in(&all, (1280, 720), [0; 4]),
            layout_json(&all, (1280, 720))
        );
    }

    #[test]
    fn an_output_runs_only_what_its_widgets_need() {
        let mut c = item("c", "clock", "DP-1", 0, 0, M);
        let s = item("s", "processes", "DP-1", 0, 0, M);
        let v = item("v", "visualizer", "DP-1", 0, 0, M);
        let (types, data, perms) = needs(&[&c]);
        assert_eq!(types.into_iter().collect::<Vec<_>>(), ["clock"]);
        assert_eq!(data.into_iter().collect::<Vec<_>>(), [Data::Clock]);
        assert_eq!(perms.into_iter().collect::<Vec<_>>(), ["clock"]);
        // The seconds only where a clock shows them.
        c.options.insert("seconds".into(), WidgetOption::Bool(true));
        let (_, data, _) = needs(&[&c]);
        assert!(data.contains(&Data::Seconds));
        let (_, _, perms) = needs(&[&s, &v]);
        assert!(perms.contains("system.processes") && perms.contains("audio.spectrum"));
        assert!(!perms.contains("system") && !perms.contains("audio"));
    }

    #[test]
    fn the_prepared_scene_keeps_only_those_parts() {
        let source = "scene W {\n    permissions { services: \"clock\", \"system\" } // @widgets-permissions\n    include \"data/clock.scn\" // @data clock\n    include \"data/system.scn\" // @data system\n    include \"types/clock.scn\" // @widget clock\n    include \"types/system.scn\" // @widget system\n}\n";
        let c = item("c", "clock", "DP-1", 0, 0, M);
        let (types, data, perms) = needs(&[&c]);
        let out = with_parts(source, &types, &data, &perms).unwrap();
        assert!(
            out.contains("permissions { services: \"clock\" } // @widgets-permissions"),
            "{out}"
        );
        assert!(out.contains("    include \"types/clock.scn\" // @widget clock\n"));
        assert!(out.contains("    // (not here) include \"types/system.scn\""));
        assert!(out.contains("    // (not here) include \"data/system.scn\""));
        assert_eq!(out.lines().count(), source.lines().count());
        // Nothing at all: still a permission, so the logic may run.
        let out = with_parts(source, &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new()).unwrap();
        assert!(out.contains("permissions { services: \"files\" }"));
        assert!(with_parts("scene W {}\n", &types, &data, &perms).is_err());
        // The real scene has every mark.
        let real = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/widgets.scn")).unwrap();
        for t in TYPES {
            assert!(
                real.contains(&format!("{MARK_WIDGET}{}\n", t.name)),
                "the scene includes {}",
                t.name
            );
        }
        assert!(with_parts(&real, &types, &data, &perms).is_ok());
    }

    /// Each type alone, as the supervisor prepares an output that has only
    /// it (and nothing at all: the edit mode on an empty desktop), is a
    /// scene scaena accepts: no part leans on another's declarations.
    /// Needs a scaena: `VICTI_SCAENA_CHECK=…/scaena cargo test`.
    #[test]
    fn each_type_alone_is_a_scene_scaena_accepts() {
        let Some(scaena) = std::env::var_os("VICTI_SCAENA_CHECK") else {
            eprintln!("skipped: VICTI_SCAENA_CHECK names no scaena");
            return;
        };
        let scenes = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut sets: Vec<Vec<WidgetItem>> = vec![Vec::new()];
        for t in TYPES {
            let mut i = item("w-1", t.name, "DP-1", 0, 0, t.default_size);
            if t.options.iter().any(|(k, _)| *k == "seconds") {
                i.options.insert("seconds".into(), WidgetOption::Bool(true));
            }
            sets.push(vec![i]);
        }
        sets.push(vec![item("u", "from-the-future", "DP-1", 0, 0, S)]);
        for set in sets {
            let refs: Vec<&WidgetItem> = set.iter().collect();
            let dir = tempfile::tempdir().unwrap();
            let path = prepare(&scenes, dir.path(), &refs).unwrap();
            let out = std::process::Command::new(&scaena)
                .arg("--check")
                .arg(&path)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
            let kinds: Vec<&str> = set.iter().map(|i| i.kind.as_str()).collect();
            assert!(out.status.success(), "{kinds:?}: {said}");
        }
    }

    #[test]
    fn edits_keep_the_files_comments_and_other_tables() {
        let text = "# mine\n[dock]\npinned = [\"foot\"] # kept\n\n[widgets]\n# my grid\ngrid = 16\n";
        let a = item("clock-1", "clock", "DP-1", 32, 80, M);
        let out = with_edit(Some(text), &Edit::Add(a.clone())).unwrap();
        assert!(out.starts_with("# mine\n[dock]\npinned = [\"foot\"] # kept\n"), "{out}");
        assert!(out.contains("# my grid\ngrid = 16\n"));
        assert!(out.contains("[[widgets.item]]\nid = \"clock-1\"\ntype = \"clock\"\noutput = \"DP-1\"\nx = 32\ny = 80\nsize = \"m\"\n"), "{out}");
        // A comment written over an item stays through a move.
        let out = out.replace(
            "[[widgets.item]]\nid = \"clock-1\"",
            "[[widgets.item]]\n# my clock\nid = \"clock-1\"",
        );
        let moved = with_edit(Some(&out), &Edit::Move("clock-1".into(), 200, 96)).unwrap();
        assert!(moved.contains("# my clock\nid = \"clock-1\""), "{moved}");
        assert!(moved.contains("x = 200\ny = 96\n"));
        let set = with_edit(
            Some(&moved),
            &Edit::Set("clock-1".into(), "seconds".into(), WidgetOption::Bool(true)),
        )
        .unwrap();
        assert!(set.contains("options = { seconds = true }"), "{set}");
        let set = with_edit(
            Some(&set),
            &Edit::Set("clock-1".into(), "date".into(), WidgetOption::Bool(false)),
        )
        .unwrap();
        assert!(set.contains("options = { seconds = true, date = false }"), "{set}");
        let sized = with_edit(Some(&set), &Edit::Size("clock-1".into(), L, 0, 46)).unwrap();
        assert!(sized.contains("size = \"l\""));
        let c: victi_config::ShellConfig = victi_config::load_str(Path::new("shell.toml"), &sized).unwrap();
        assert_eq!(
            (c.widgets.items[0].x, c.widgets.items[0].y, c.widgets.items[0].size),
            (0, 46, L)
        );
        assert_eq!(c.dock.pinned, ["foot"]);
        let gone = with_edit(Some(&sized), &Edit::Remove("clock-1".into())).unwrap();
        let c: victi_config::ShellConfig = victi_config::load_str(Path::new("shell.toml"), &gone).unwrap();
        assert!(c.widgets.items.is_empty());
        assert!(gone.contains("# my grid"));
        assert!(
            with_edit(Some(&gone), &Edit::Remove("clock-1".into()))
                .unwrap_err()
                .contains("no widget")
        );
        // Off and on, the items kept.
        let off = with_edit(Some(&sized), &Edit::Enabled(false)).unwrap();
        let c: victi_config::ShellConfig = victi_config::load_str(Path::new("shell.toml"), &off).unwrap();
        assert!(!c.widgets.enabled && c.widgets.items.len() == 1);
    }

    #[test]
    fn a_first_widget_without_a_file_writes_only_the_widget() {
        let a = item("note-1", "note", "HDMI-A-1", 32, 80, S);
        let out = with_edit(None, &Edit::Add(a)).unwrap();
        assert!(!out.contains("[widgets.weather]"), "{out}");
        assert!(out.contains("\nversion = 2\n"), "{out}");
        assert!(out.contains("[[widgets.item]]"), "{out}");
        let c: victi_config::ShellConfig = victi_config::load_str(Path::new("shell.toml"), &out).unwrap();
        assert_eq!(c.widgets.items.len(), 1);
        assert_eq!(c.widgets.items[0].kind, "note");
    }

    #[test]
    fn an_unknown_type_is_kept_through_every_edit() {
        let text = "[[widgets.item]]\nid = \"g\"\ntype = \"steam\"\noutput = \"DP-1\"\nx = 0\ny = 0\noptions = { count = 4 }\n";
        let a = item("clock-1", "clock", "DP-1", 400, 80, M);
        let out = with_edit(Some(text), &Edit::Add(a)).unwrap();
        let out = with_edit(Some(&out), &Edit::Move("clock-1".into(), 8, 8)).unwrap();
        let c: victi_config::ShellConfig = victi_config::load_str(Path::new("shell.toml"), &out).unwrap();
        assert_eq!(c.widgets.items[0].kind, "steam");
        assert_eq!(c.widgets.items[0].options["count"], WidgetOption::Int(4));
    }

    #[test]
    fn the_file_is_written_whole_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("shell.toml"), "[widgets]\ngrid = 4\n").unwrap();
        let a = item("clock-1", "clock", "DP-1", 32, 80, M);
        let w = edit_file(dir.path(), &Edit::Add(a)).unwrap();
        assert_eq!(w.items.len(), 1);
        assert_eq!(w.grid, 4);
        // A broken file is left as it is.
        std::fs::write(dir.path().join("shell.toml"), "[widgets\n").unwrap();
        assert!(edit_file(dir.path(), &Edit::Remove("clock-1".into())).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("shell.toml")).unwrap(),
            "[widgets\n"
        );
    }

    #[test]
    fn ids_sizes_and_options_of_new_and_changed_widgets() {
        let items = vec![
            item("clock-1", "clock", "DP-1", 0, 0, M),
            item("clock-3", "clock", "DP-1", 0, 0, M),
        ];
        assert_eq!(new_id(&items, "clock"), "clock-2");
        assert_eq!(new_id(&items, "note"), "note-1");
        let clock = type_of("clock").unwrap();
        assert_eq!(next_size(clock, S), M);
        assert_eq!(next_size(clock, L), S);
        assert_eq!(next_size(clock, Xl), M);
        assert_eq!(parse_option(clock, "seconds", "on"), Ok(WidgetOption::Bool(true)));
        assert!(
            parse_option(clock, "colour", "red")
                .unwrap_err()
                .contains("seconds, date")
        );
        let p = type_of("processes").unwrap();
        assert_eq!(parse_option(p, "count", "6"), Ok(WidgetOption::Int(6)));
        assert!(parse_option(p, "count", "60").is_err());
        let s = type_of("shortcuts").unwrap();
        assert_eq!(
            parse_option(s, "apps", "foot, firefox,"),
            Ok(WidgetOption::List(vec!["foot".into(), "firefox".into()]))
        );
        let screen_a = screen("DP-1", "", "");
        let usable = Rect {
            x: 0,
            y: 46,
            w: 1280,
            h: 674,
        };
        let n = new_item(&items, clock, &screen_a, std::slice::from_ref(&screen_a), usable, 8);
        assert_eq!((n.id.as_str(), n.output.as_str(), n.size), ("clock-2", "DP-1", M));
        assert!(n.y >= 46 + MARGIN);
    }
}
