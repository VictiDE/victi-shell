//! The dock (`dock/dock.scn`, one per output): what each dock is told of
//! metator's windows, whether windows cover it, which window a press on a
//! program goes to, `[dock] pinned` written into shell.toml, the programs
//! started with the session (`~/.config/autostart`), and quitting a program.
//!
//! A *program* is the windows of one app id on one output. The scene's logic
//! matches an app id to a desktop entry (it has scaena's `apps`); here only
//! app ids and window identifiers are known. Everything here is pure or
//! works on paths it is given, so it is tested on its own.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::metator::{State, WindowGeom};

// ── programs ────────────────────────────────────────────────────────────

/// What the shell remembers of the windows between metator's updates: the
/// order in which programs first appeared.
#[derive(Debug, Default, Clone)]
pub struct Seen {
    next: u64,
    first: HashMap<String, u64>,
}

impl Seen {
    /// Takes in a new state: a program seen for the first time goes last, one
    /// whose windows have all gone is forgotten (it comes back last).
    pub fn observe(&mut self, state: &State) {
        for w in &state.windows {
            if !self.first.contains_key(&w.app_id) {
                self.first.insert(w.app_id.clone(), self.next);
                self.next += 1;
            }
        }
        self.first
            .retain(|app, _| state.windows.iter().any(|w| &w.app_id == app));
    }

    fn order(&self, app_id: &str) -> u64 {
        self.first.get(app_id).copied().unwrap_or(u64::MAX)
    }
}

/// One program on one output: its app id and its windows there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub app_id: String,
    /// Its windows on this output, in metator's order.
    pub windows: Vec<String>,
    /// It has the focused window.
    pub focused: bool,
    /// How many of them are minimized.
    pub minimized: usize,
}

/// Whether a window is on `output` (with one output or none named, every
/// window is).
fn on_output(state: &State, w: &WindowGeom, output: &str) -> bool {
    w.output == output || state.outputs.len() <= 1
}

/// The programs with windows on `output`, in the order they first appeared.
pub fn programs(state: &State, output: &str, seen: &Seen) -> Vec<Program> {
    let focus = state.focus.as_ref().map(|f| f.window.as_str());
    let mut out: Vec<Program> = Vec::new();
    for w in state.windows.iter().filter(|w| on_output(state, w, output)) {
        let at = match out.iter().position(|p| p.app_id == w.app_id) {
            Some(i) => i,
            None => {
                out.push(Program {
                    app_id: w.app_id.clone(),
                    windows: Vec::new(),
                    focused: false,
                    minimized: 0,
                });
                out.len() - 1
            }
        };
        let p = &mut out[at];
        p.windows.push(w.window.clone());
        p.focused |= Some(w.window.as_str()) == focus;
        p.minimized += usize::from(w.minimized);
    }
    out.sort_by_key(|p| seen.order(&p.app_id));
    out
}

/// What one output's dock is told of its programs and the mode: one line of
/// JSON (the scene's `dock.wm`).
pub fn share(state: &State, output: &str, seen: &Seen) -> String {
    let programs: Vec<Value> = programs(state, output, seen)
        .iter()
        .map(|p| {
            json!({
                "app_id": p.app_id,
                "n": p.windows.len(),
                "focused": p.focused,
                "minimized": p.minimized,
            })
        })
        .collect();
    json!({ "programs": programs, "mode": state.mode }).to_string()
}

/// Whether a window on `output` overlaps the dock's rectangle at rest
/// (`box_w` × `box_h` at the bottom of the output's usable area, centred;
/// what the dock reports), and whether one there is full screen. A dock
/// that has not said its size yet is taken as a band 96 px high across the
/// output.
pub fn covered(state: &State, output: &str, box_w: f64, box_h: f64) -> (bool, bool) {
    let Some(o) = state.outputs.iter().find(|o| o.name == output) else {
        return (false, false);
    };
    let area = o.usable_area.unwrap_or(o.rect);
    let (w, h) = if box_w > 0.0 && box_h > 0.0 {
        (box_w.min(area[2]), box_h)
    } else {
        (area[2], 96.0)
    };
    let dock = [area[0] + (area[2] - w) / 2.0, area[1] + area[3] - h, w, h];
    let mut cover = false;
    let mut full = false;
    for win in state
        .windows
        .iter()
        .filter(|win| win.output == output && win.visible && !win.minimized)
    {
        full |= win.fullscreen;
        if let Some(r) = win.rect {
            cover |= overlaps(&r, &dock);
        }
    }
    (cover || full, full)
}

fn overlaps(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The windows of a program on an output, in metator's order.
pub fn windows_of<'a>(state: &'a State, output: &str, app_id: &str) -> Vec<&'a WindowGeom> {
    state
        .windows
        .iter()
        .filter(|w| w.app_id == app_id && on_output(state, w, output))
        .collect()
}

/// A run of presses on one program's item: its windows in the order they
/// were used when the run began, and the one the last press went to. Each
/// press goes on to the next, so the presses go round all of them (ordering
/// them afresh by their last focus each time would go back and forth between
/// the two used last).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    output: String,
    app_id: String,
    order: Vec<String>,
    at: usize,
}

/// A program's windows on an output, the one used most recently first
/// (`focused_at`, metator's count of focus changes; never focused: last, in
/// metator's order).
pub fn most_recent_first(state: &State, output: &str, app_id: &str) -> Vec<String> {
    let mut wins = windows_of(state, output, app_id);
    wins.sort_by_key(|w| std::cmp::Reverse(w.focused_at));
    wins.into_iter().map(|w| w.window.clone()).collect()
}

/// The window a press on a running program goes to. Not focused: the one
/// it used last. Focused: the next one in the order they were used last,
/// round the end, a run of presses going through each (`cycle` keeps the
/// run while the focus stays where its last press put it).
pub fn window_to_focus(state: &State, output: &str, app_id: &str, cycle: &mut Option<Cycle>) -> Option<String> {
    let recent = most_recent_first(state, output, app_id);
    if recent.is_empty() {
        return None;
    }
    let focus = state.focus.as_ref().map(|f| f.window.as_str());
    let going_on = cycle
        .as_ref()
        .filter(|c| c.output == output && c.app_id == app_id && c.order.get(c.at).map(String::as_str) == focus);
    let (order, at) = match going_on {
        Some(c) => {
            // Its windows as the run found them, those gone left out and
            // new ones after them.
            let mut order: Vec<String> = c.order.iter().filter(|w| recent.contains(w)).cloned().collect();
            order.extend(recent.iter().filter(|w| !c.order.contains(w)).cloned());
            let now = order.iter().position(|w| Some(w.as_str()) == focus).unwrap_or(0);
            let at = (now + 1) % order.len();
            (order, at)
        }
        None => {
            let focused = recent.iter().any(|w| Some(w.as_str()) == focus);
            let at = if focused { 1 % recent.len() } else { 0 };
            (recent, at)
        }
    };
    let target = order[at].clone();
    *cycle = Some(Cycle {
        output: output.to_owned(),
        app_id: app_id.to_owned(),
        order,
        at,
    });
    Some(target)
}

/// The window list of a program's menu: one line of JSON, `[{"id", "title"}]`.
pub fn menu_windows(state: &State, output: &str, app_id: &str) -> String {
    let list: Vec<Value> = windows_of(state, output, app_id)
        .iter()
        .map(|w| json!({ "id": w.window, "title": if w.title.is_empty() { &w.app_id } else { &w.title } }))
        .collect();
    Value::Array(list).to_string()
}

// ── [dock] pinned in shell.toml ─────────────────────────────────────────

/// A change of `[dock] pinned`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    /// Keep it, at that place (the end if none or past it).
    Add(String, Option<usize>),
    Remove(String),
    /// Move a pinned one to that place.
    Move(String, usize),
}

/// The new list.
pub fn pinned_after(list: &[String], change: &Pin) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = list.to_vec();
    match change {
        Pin::Add(id, at) => {
            if out.contains(id) {
                return Err(format!("{id} is already in the dock"));
            }
            let at = at.unwrap_or(out.len()).min(out.len());
            out.insert(at, id.clone());
        }
        Pin::Remove(id) => {
            let before = out.len();
            out.retain(|p| p != id);
            if out.len() == before {
                return Err(format!("{id} is not in the dock"));
            }
        }
        Pin::Move(id, to) => {
            let from = out
                .iter()
                .position(|p| p == id)
                .ok_or_else(|| format!("{id} is not in the dock"))?;
            let id = out.remove(from);
            out.insert((*to).min(out.len()), id);
        }
    }
    Ok(out)
}

/// shell.toml's text with `[dock] pinned` set to `list`: an edit of the
/// document, so the person's comments, the order of the keys and every other
/// table stay as they were (victi-settings edits the files the same way).
/// Without a file, the commented default file is the start, as victi-settings
/// does.
pub fn with_pinned(text: Option<&str>, list: &[String]) -> Result<String, String> {
    use toml_edit::{Array, DocumentMut, Item, Table, Value as EditValue};
    use victi_config::ConfigFile;
    let base = text.unwrap_or(victi_config::ShellConfig::DEFAULTS_TOML);
    let mut doc: DocumentMut = base.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let root = doc.as_table_mut();
    if root.get("dock").is_none() {
        root.insert("dock", Item::Table(Table::new()));
    }
    let dock = root
        .get_mut("dock")
        .and_then(Item::as_table_like_mut)
        .ok_or("[dock] in shell.toml is not a table")?;
    let mut arr = Array::new();
    for id in list {
        arr.push(id.as_str());
    }
    let mut new = EditValue::Array(arr);
    match dock.get_mut("pinned") {
        Some(Item::Value(old)) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        _ => {
            dock.insert("pinned", Item::Value(new));
        }
    }
    let out = doc.to_string();
    victi_config::load_str::<victi_config::ShellConfig>(Path::new("shell.toml"), &out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Writes `text` over `path` so a reader sees the old file or the new one:
/// a file beside it with the old one's mode, renamed over it (a symbolic
/// link is written through), as victi-settings writes.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let target = match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => fs::canonicalize(path)?,
        _ => path.to_owned(),
    };
    let dir = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mode = fs::metadata(&target)
        .map(|m| m.permissions().mode() & 0o7777)
        .unwrap_or(0o644);
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.{}.dock", std::process::id()));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.set_permissions(fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Applies a change of `[dock] pinned` to `dir/shell.toml` (the list as the
/// file says it now, so a change made meanwhile by hand or by Settings is
/// kept). The supervisor's watcher then reads the file like any edit.
pub fn edit_pinned(dir: &Path, change: &Pin) -> Result<Vec<String>, String> {
    let path = dir.join("shell.toml");
    let text = match fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let now = match &text {
        Some(t) => {
            victi_config::load_str::<victi_config::ShellConfig>(&path, t)
                .map_err(|e| format!("{e} (fix shell.toml first)"))?
                .dock
                .pinned
        }
        None => Vec::new(),
    };
    let list = pinned_after(&now, change)?;
    let out = with_pinned(text.as_deref(), &list)?;
    write_atomic(&path, &out).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(list)
}

// ── started with the session: ~/.config/autostart ───────────────────────

/// Where desktop entries and autostart entries are looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// `$XDG_CONFIG_HOME/autostart` (`~/.config/autostart`): the user's.
    pub user_autostart: PathBuf,
    /// `$XDG_CONFIG_DIRS/autostart` (`/etc/xdg/autostart`): the system's.
    pub system_autostart: Vec<PathBuf>,
    /// `$XDG_DATA_HOME/applications`, then `$XDG_DATA_DIRS/applications`.
    pub applications: Vec<PathBuf>,
}

impl Dirs {
    /// From the environment, as the XDG base directory spec says; `None`
    /// without a home or `$XDG_CONFIG_HOME`.
    pub fn from_env() -> Option<Dirs> {
        let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME");
        let config = var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| h.join(".config")))?;
        let data = var("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local/share")));
        let list = |n: &str, default: &str| -> Vec<PathBuf> {
            std::env::var(n)
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_owned())
                .split(':')
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
                .collect()
        };
        let mut applications: Vec<PathBuf> = data.into_iter().collect();
        applications.extend(list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
        Some(Dirs {
            user_autostart: config.join("autostart"),
            system_autostart: list("XDG_CONFIG_DIRS", "/etc/xdg")
                .into_iter()
                .map(|d| d.join("autostart"))
                .collect(),
            applications: applications.into_iter().map(|d| d.join("applications")).collect(),
        })
    }
}

/// A desktop id as a file name: letters, digits, `.`, `-`, `_` (no path).
fn plain_id(id: &str) -> Result<&str, String> {
    if !id.is_empty()
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        Ok(id)
    } else {
        Err(format!("\"{id}\" is not a desktop file id"))
    }
}

/// The program's desktop entry, if it has one (a `-` in the id may stand for
/// a folder, as the desktop entry spec says).
pub fn desktop_file(dirs: &Dirs, id: &str) -> Option<PathBuf> {
    let id = plain_id(id).ok()?;
    for d in &dirs.applications {
        let p = d.join(format!("{id}.desktop"));
        if p.is_file() {
            return Some(p);
        }
        let mut parts = id.splitn(2, '-');
        if let (Some(dir), Some(rest)) = (parts.next(), parts.next()) {
            let p = d.join(dir).join(format!("{rest}.desktop"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Whether an entry is switched off: `Hidden=true`, or GNOME's
/// `X-GNOME-Autostart-enabled=false`, in its `[Desktop Entry]` group.
fn switched_off(text: &str) -> bool {
    let mut in_entry = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let (k, v) = (k.trim(), v.trim());
            if (k == "Hidden" && v.eq_ignore_ascii_case("true"))
                || (k == "X-GNOME-Autostart-enabled" && v.eq_ignore_ascii_case("false"))
            {
                return true;
            }
        }
    }
    false
}

fn system_entry(dirs: &Dirs, id: &str) -> Option<PathBuf> {
    dirs.system_autostart
        .iter()
        .map(|d| d.join(format!("{id}.desktop")))
        .find(|p| p.is_file())
}

/// Whether the program starts with the session: the user's autostart entry
/// decides when there is one (it hides the system's of the same name),
/// else a system one. `None`: the program has no desktop entry (the menu's
/// row is dimmed).
pub fn autostart(dirs: &Dirs, id: &str) -> Option<bool> {
    let id = plain_id(id).ok()?;
    let user = dirs.user_autostart.join(format!("{id}.desktop"));
    if let Ok(text) = fs::read_to_string(&user) {
        return Some(!switched_off(&text));
    }
    if let Some(sys) = system_entry(dirs, id) {
        return Some(fs::read_to_string(sys).is_ok_and(|t| !switched_off(&t)));
    }
    desktop_file(dirs, id).map(|_| false)
}

/// The entry with `Hidden=…` and `X-GNOME-Autostart-enabled=…` taken out of
/// its `[Desktop Entry]` group, so the copy starts.
fn without_switches(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_entry = false;
    for line in text.split_inclusive('\n') {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
        } else if in_entry
            && let Some((k, _)) = l.split_once('=')
            && matches!(k.trim(), "Hidden" | "X-GNOME-Autostart-enabled")
        {
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Starts the program with the session, or not. On: a copy of its desktop
/// entry in the user's autostart folder (or, when a system autostart entry
/// of that name starts it, the user's entry that switched it off removed).
/// Off: the user's entry removed, and where a system entry would still
/// start it, a user entry with `Hidden=true` over it.
pub fn set_autostart(dirs: &Dirs, id: &str, on: bool) -> Result<(), String> {
    let id = plain_id(id)?;
    let user = dirs.user_autostart.join(format!("{id}.desktop"));
    let system = system_entry(dirs, id);
    let system_starts = system
        .as_ref()
        .is_some_and(|p| fs::read_to_string(p).is_ok_and(|t| !switched_off(&t)));
    let err = |e: io::Error| format!("{}: {e}", user.display());
    if on {
        if system_starts {
            return match fs::remove_file(&user) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(err(e)),
            };
        }
        let source = desktop_file(dirs, id)
            .or(system)
            .ok_or_else(|| format!("{id} has no desktop entry to start"))?;
        let text = fs::read_to_string(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        write_atomic(&user, &without_switches(&text)).map_err(err)
    } else if system_starts {
        let name = desktop_file(dirs, id)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Name=").map(str::to_owned)))
            .unwrap_or_else(|| id.to_owned());
        write_atomic(
            &user,
            &format!("[Desktop Entry]\nType=Application\nName={name}\nHidden=true\n"),
        )
        .map_err(err)
    } else {
        match fs::remove_file(&user) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(err(e)),
        }
    }
}

// ── icons ───────────────────────────────────────────────────────────────

/// Whether an icon a desktop entry names is there at all: a file (a path),
/// or `NAME.png`, `.svg` or `.xpm` in some theme's folders (`icons/THEME/*/`
/// and `icons/THEME/*/*/` of `~/.icons` and each data folder) or a
/// `pixmaps` folder. Not which size or theme scaena will take: only so the
/// dock draws its generic icon instead of nothing for one that is missing.
pub fn icon_found(name: &str, data_dirs: &[PathBuf], home: Option<&Path>) -> bool {
    if name.is_empty() {
        return false;
    }
    if name.starts_with('/') {
        return Path::new(name).is_file();
    }
    if name.contains(['/', '\\', '\0']) || name.starts_with('.') {
        return false;
    }
    let files = |dir: &Path| {
        ["png", "svg", "xpm"]
            .iter()
            .any(|e| dir.join(format!("{name}.{e}")).is_file())
    };
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        fs::read_dir(dir)
            .map(|r| {
                r.filter_map(Result::ok)
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut roots: Vec<PathBuf> = home.map(|h| h.join(".icons")).into_iter().collect();
    roots.extend(data_dirs.iter().map(|d| d.join("icons")));
    for root in &roots {
        for theme in subdirs(root) {
            for a in subdirs(&theme) {
                if files(&a) {
                    return true;
                }
                for b in subdirs(&a) {
                    if files(&b) {
                        return true;
                    }
                }
            }
        }
    }
    data_dirs.iter().any(|d| files(&d.join("pixmaps")))
}

/// The data folders: `$XDG_DATA_HOME` (`~/.local/share`), then `$XDG_DATA_DIRS`.
pub fn data_dirs() -> Vec<PathBuf> {
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut out: Vec<PathBuf> = var("XDG_DATA_HOME")
        .or_else(|| var("HOME").map(|h| h.join(".local/share")))
        .into_iter()
        .collect();
    out.extend(
        std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned())
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    out
}

/// Where Flatpak and Snap put their programs' desktop entries and icons:
/// the user's Flatpak installation, the system's, Snap's.
pub fn exports(home: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = home
        .map(|h| h.join(".local/share/flatpak/exports/share"))
        .into_iter()
        .collect();
    out.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    out.push(PathBuf::from("/var/lib/snapd/desktop"));
    out
}

/// `$XDG_DATA_DIRS` (`value`; unset or empty: the spec's default) with the
/// export folders that are there (`exists`) and that it does not name yet
/// added at its end, or `None` when nothing is missing. Flatpak's and Snap's
/// profile scripts add them for a login shell; a session started without
/// those would show a program kept in Settings (which reads these folders
/// whatever the variable says) as not installed in the dock, whose
/// application list (scaena's `apps`) and icons follow the variable.
pub fn data_dirs_with_exports(
    value: Option<&str>,
    home: Option<&Path>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<String> {
    let base = value.filter(|v| !v.is_empty()).unwrap_or("/usr/local/share:/usr/share");
    let named: Vec<PathBuf> = base.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect();
    let missing: Vec<String> = exports(home)
        .into_iter()
        .filter(|e| exists(e) && !named.iter().any(|d| d.components().eq(e.components())))
        .map(|e| e.display().to_string())
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(format!("{base}:{}", missing.join(":")))
}

// ── quitting a program ──────────────────────────────────────────────────

/// A process as it was when Quit was asked for: the start time and owner
/// that tell it from a later process given the same pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    /// Field 22 of `/proc/PID/stat`: when it started, in clock ticks since boot.
    pub start: u64,
    pub uid: u32,
    /// `/proc/PID/comm`.
    pub comm: String,
}

/// What `/proc` (or a stand-in for it) says of a pid.
pub trait Procs {
    fn read(&self, pid: u32) -> Option<Proc>;
    /// The parent of a pid.
    fn parent(&self, pid: u32) -> Option<u32>;
}

/// The real `/proc`.
pub struct ProcFs(pub PathBuf);

impl Default for ProcFs {
    fn default() -> Self {
        ProcFs(PathBuf::from("/proc"))
    }
}

/// The fields after the command's closing parenthesis of `/proc/PID/stat`
/// (the command may hold spaces and parentheses itself).
fn stat_fields(stat: &str) -> Option<Vec<&str>> {
    let rest = &stat[stat.rfind(')')? + 1..];
    Some(rest.split_whitespace().collect())
}

impl Procs for ProcFs {
    fn read(&self, pid: u32) -> Option<Proc> {
        use std::os::unix::fs::MetadataExt;
        let dir = self.0.join(pid.to_string());
        let stat = fs::read_to_string(dir.join("stat")).ok()?;
        // After ")": state is field 3, so start time (field 22) is at 19.
        let start = stat_fields(&stat)?.get(19)?.parse().ok()?;
        let uid = fs::metadata(&dir).ok()?.uid();
        let comm = fs::read_to_string(dir.join("comm")).ok()?.trim().to_owned();
        Some(Proc { pid, start, uid, comm })
    }

    fn parent(&self, pid: u32) -> Option<u32> {
        let stat = fs::read_to_string(self.0.join(pid.to_string()).join("stat")).ok()?;
        stat_fields(&stat)?.get(1)?.parse().ok()
    }
}

/// Programs whose pid is not the program's own: the bridge of X11 windows
/// (every X11 window reports xwayland-satellite's pid), and what a sandbox
/// puts between (`comm` is cut to 15 bytes).
const NOT_THE_PROGRAM: &[&str] = &["xwayland-satell", "Xwayland", "bwrap", "xdg-dbus-proxy"];

/// Why a process may not be sent SIGTERM, or `Ok`. `me` is the supervisor,
/// `uid` its owner; its ancestors (the session, the compositor's parent)
/// and its descendants (the scene hosts) are never signalled.
pub fn may_signal(procs: &dyn Procs, p: &Proc, me: u32, uid: u32) -> Result<(), String> {
    if p.pid <= 1 {
        return Err(format!("pid {} is not a program's", p.pid));
    }
    if p.uid != uid {
        return Err(format!("pid {} is another user's", p.pid));
    }
    if NOT_THE_PROGRAM.contains(&p.comm.as_str()) {
        return Err(format!(
            "pid {} is {}, not the program itself (an X11 window or a sandbox): only its windows were closed",
            p.pid, p.comm
        ));
    }
    // The supervisor itself and its ancestors.
    let mut at = Some(me);
    let mut steps = 0;
    while let Some(a) = at {
        if a == p.pid {
            return Err(format!("pid {} is the shell's own or the session's", p.pid));
        }
        if a <= 1 || steps > 64 {
            break;
        }
        at = procs.parent(a);
        steps += 1;
    }
    // A descendant of the supervisor (a scene host).
    let mut at = Some(p.pid);
    let mut steps = 0;
    while let Some(a) = at {
        if a == me {
            return Err(format!("pid {} is one of the shell's own processes", p.pid));
        }
        if a <= 1 || steps > 64 {
            break;
        }
        at = procs.parent(a);
        steps += 1;
    }
    Ok(())
}

/// Whether the pid still belongs to the process recorded (it may have ended,
/// and the pid been given to another).
pub fn still_same(procs: &dyn Procs, p: &Proc) -> bool {
    procs
        .read(p.pid)
        .is_some_and(|now| now.start == p.start && now.uid == p.uid)
}

/// A tray item as the StatusNotifierWatcher lists it: the pid owning its
/// bus name and its `Id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub pid: u32,
    pub id: String,
}

/// The tray items that are the program's: by pid (one of its windows'),
/// else by the item's `Id` against its app id or desktop id.
pub fn tray_pids(items: &[TrayItem], window_pids: &[u32], app_id: &str, desktop_id: Option<&str>) -> Vec<u32> {
    let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
    let mut out: Vec<u32> = Vec::new();
    for it in items {
        let mine = window_pids.contains(&it.pid)
            || same(&it.id, app_id)
            || desktop_id.is_some_and(|d| same(&it.id, d) || same(&it.id, d.rsplit('.').next().unwrap_or(d)));
        if mine && it.pid > 0 && !out.contains(&it.pid) {
            out.push(it.pid);
        }
    }
    out
}

/// The tray's items on the session bus: `RegisteredStatusNotifierItems` of
/// `org.kde.StatusNotifierWatcher`, each item's bus name's pid and `Id`.
pub fn tray_items() -> Vec<TrayItem> {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        return Vec::new();
    };
    let watcher = zbus::blocking::Proxy::new(
        &conn,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    );
    let Ok(watcher) = watcher else { return Vec::new() };
    let names: Vec<String> = watcher
        .get_property("RegisteredStatusNotifierItems")
        .unwrap_or_default();
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(&conn) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in names {
        // "BUS_NAME/PATH" or a bus name alone (the path is then the usual one).
        let (service, path) = match entry.find('/') {
            Some(i) => (entry[..i].to_owned(), entry[i..].to_owned()),
            None => (entry.clone(), "/StatusNotifierItem".to_owned()),
        };
        let Ok(name) = zbus::names::BusName::try_from(service.as_str()) else {
            continue;
        };
        let Ok(pid) = bus.get_connection_unix_process_id(name) else {
            continue;
        };
        let id: String =
            zbus::blocking::Proxy::new(&conn, service.as_str(), path.as_str(), "org.kde.StatusNotifierItem")
                .ok()
                .and_then(|p| p.get_property("Id").ok())
                .unwrap_or_default();
        out.push(TrayItem { pid, id });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metator::{Focus, Output, Workspace};

    fn win(id: &str, app: &str, output: &str, rect: [f64; 4]) -> WindowGeom {
        WindowGeom {
            window: id.into(),
            app_id: app.into(),
            title: format!("{app} {id}"),
            output: output.into(),
            rect: Some(rect),
            content: Some(rect),
            workspace_id: Some(1),
            ..WindowGeom::default()
        }
    }

    fn state() -> State {
        State {
            mode: "tiling".into(),
            outputs: vec![
                Output {
                    name: "DP-1".into(),
                    rect: [0.0, 0.0, 1920.0, 1080.0],
                    usable_area: Some([0.0, 40.0, 1920.0, 1040.0]),
                    workspaces: vec![
                        Workspace {
                            index: 1,
                            id: 1,
                            active: true,
                            ..Workspace::default()
                        },
                        Workspace {
                            index: 2,
                            id: 2,
                            ..Workspace::default()
                        },
                    ],
                    ..Output::default()
                },
                Output {
                    name: "HDMI-A-1".into(),
                    rect: [1920.0, 0.0, 1280.0, 1024.0],
                    ..Output::default()
                },
            ],
            windows: vec![
                win("w1", "foot", "DP-1", [8.0, 48.0, 900.0, 400.0]),
                win("w2", "firefox", "DP-1", [916.0, 48.0, 996.0, 1024.0]),
                win("w3", "foot", "DP-1", [8.0, 456.0, 900.0, 616.0]),
                win("w4", "foot", "HDMI-A-1", [1928.0, 8.0, 600.0, 400.0]),
                win("w5", "mpv", "HDMI-A-1", [2600.0, 8.0, 600.0, 400.0]),
            ],
            focus: Some(Focus {
                window: "w2".into(),
                app_id: "firefox".into(),
                output: "DP-1".into(),
                ..Focus::default()
            }),
            ..State::default()
        }
    }

    #[test]
    fn windows_are_grouped_into_programs_per_output() {
        let s = state();
        let mut seen = Seen::default();
        seen.observe(&s);
        let p = programs(&s, "DP-1", &seen);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].app_id, "foot");
        assert_eq!(p[0].windows, ["w1", "w3"]);
        assert!(!p[0].focused && p[1].focused);
        assert_eq!(p[1].app_id, "firefox");
        // The other output: foot is running there too, with one window; mpv only there.
        let q = programs(&s, "HDMI-A-1", &seen);
        assert_eq!(
            q.iter()
                .map(|p| (p.app_id.as_str(), p.windows.len()))
                .collect::<Vec<_>>(),
            [("foot", 1), ("mpv", 1)]
        );
        let shared: Value = serde_json::from_str(&share(&s, "DP-1", &seen)).unwrap();
        assert_eq!(
            shared["programs"][0],
            json!({"app_id": "foot", "n": 2, "focused": false, "minimized": 0})
        );
        assert_eq!(shared["mode"], "tiling");
    }

    #[test]
    fn programs_keep_the_order_they_first_appeared_in() {
        let mut s = state();
        let mut seen = Seen::default();
        seen.observe(&s);
        // A new window of firefox comes first in metator's list: the order stays.
        s.windows.insert(0, win("w9", "firefox", "DP-1", [0.0; 4]));
        seen.observe(&s);
        let p = programs(&s, "DP-1", &seen);
        assert_eq!(
            p.iter().map(|p| p.app_id.as_str()).collect::<Vec<_>>(),
            ["foot", "firefox"]
        );
        // foot goes away and comes back: it is last now.
        s.windows.retain(|w| w.app_id != "foot");
        seen.observe(&s);
        s.windows.push(win("w10", "foot", "DP-1", [0.0; 4]));
        seen.observe(&s);
        let p = programs(&s, "DP-1", &seen);
        assert_eq!(
            p.iter().map(|p| p.app_id.as_str()).collect::<Vec<_>>(),
            ["firefox", "foot"]
        );
    }

    /// Focuses a window as metator would: it gets the next focus count.
    fn focus(s: &mut State, id: &str) {
        let top = s.windows.iter().map(|w| w.focused_at).max().unwrap_or(0);
        let w = s.windows.iter_mut().find(|w| w.window == id).unwrap();
        w.focused_at = top + 1;
        s.focus = Some(Focus {
            window: id.into(),
            app_id: w.app_id.clone(),
            output: w.output.clone(),
            ..Focus::default()
        });
    }

    /// A press on a program's item, followed as metator would.
    fn press(s: &mut State, output: &str, app: &str, cycle: &mut Option<Cycle>) -> Option<String> {
        let target = window_to_focus(s, output, app, cycle)?;
        focus(s, &target);
        Some(target)
    }

    #[test]
    fn a_press_goes_to_the_last_used_window_then_round_them_all() {
        let mut s = state();
        s.windows.push(win("w6", "foot", "DP-1", [0.0; 4]));
        let mut cycle = None;
        // None of foot's windows ever focused: its first.
        assert_eq!(window_to_focus(&s, "DP-1", "foot", &mut cycle).as_deref(), Some("w1"));
        // Used in the order w1, w6, w3, then firefox: the press goes to w3,
        // the one used last.
        for id in ["w1", "w6", "w3", "w2"] {
            focus(&mut s, id);
        }
        assert_eq!(most_recent_first(&s, "DP-1", "foot"), ["w3", "w6", "w1"]);
        let mut cycle = None;
        assert_eq!(press(&mut s, "DP-1", "foot", &mut cycle).as_deref(), Some("w3"));
        // Then each press the next in the order they were used, round the
        // end: all three, not back and forth between the two used last.
        let run: Vec<_> = (0..4)
            .map(|_| press(&mut s, "DP-1", "foot", &mut cycle).unwrap())
            .collect();
        assert_eq!(run, ["w6", "w1", "w3", "w6"]);
        // Something else focused in between: the run starts again from the
        // window used last.
        focus(&mut s, "w2");
        assert_eq!(press(&mut s, "DP-1", "foot", &mut cycle).as_deref(), Some("w6"));
        assert_eq!(press(&mut s, "DP-1", "foot", &mut cycle).as_deref(), Some("w3"));
        // A window of the run gone: left out; a new one: after the rest.
        s.windows.retain(|w| w.window != "w1");
        s.windows.push(win("w7", "foot", "DP-1", [0.0; 4]));
        assert_eq!(press(&mut s, "DP-1", "foot", &mut cycle).as_deref(), Some("w7"));
        assert_eq!(press(&mut s, "DP-1", "foot", &mut cycle).as_deref(), Some("w6"));
        // Focused already with no run (focused some other way): the next.
        let mut fresh = None;
        assert_eq!(press(&mut s, "DP-1", "foot", &mut fresh).as_deref(), Some("w7"));
        // One window, focused: itself.
        focus(&mut s, "w2");
        let mut one = None;
        assert_eq!(press(&mut s, "DP-1", "firefox", &mut one).as_deref(), Some("w2"));
        // Its window on the other output is not this dock's.
        assert_eq!(
            window_to_focus(&s, "HDMI-A-1", "foot", &mut None).as_deref(),
            Some("w4")
        );
        assert_eq!(window_to_focus(&s, "DP-1", "mpv", &mut None), None);
        let menu: Value = serde_json::from_str(&menu_windows(&s, "DP-1", "foot")).unwrap();
        assert_eq!(
            menu,
            json!([{"id": "w3", "title": "foot w3"}, {"id": "w6", "title": "foot w6"}, {"id": "w7", "title": "foot w7"}])
        );
    }

    #[test]
    fn a_window_over_the_dock_covers_it() {
        let mut s = state();
        // The dock: 400 × 80 at the bottom middle of DP-1's usable area.
        assert_eq!(covered(&s, "DP-1", 400.0, 80.0), (true, false), "w3 reaches the bottom");
        s.windows[2].rect = Some([8.0, 456.0, 900.0, 400.0]);
        assert_eq!(covered(&s, "DP-1", 400.0, 80.0), (true, false), "firefox does");
        s.windows[1].rect = Some([1500.0, 48.0, 400.0, 1024.0]);
        assert_eq!(
            covered(&s, "DP-1", 400.0, 80.0),
            (false, false),
            "nothing in the middle"
        );
        // A minimized or hidden window covers nothing.
        s.windows[1].rect = Some([0.0, 0.0, 1920.0, 1080.0]);
        s.windows[1].minimized = true;
        assert_eq!(covered(&s, "DP-1", 400.0, 80.0), (false, false));
        s.windows[1].minimized = false;
        s.windows[1].visible = false;
        assert_eq!(covered(&s, "DP-1", 400.0, 80.0), (false, false));
        // Full screen hides it whatever it covers.
        s.windows[1].visible = true;
        s.windows[1].fullscreen = true;
        s.windows[1].rect = Some([0.0, 0.0, 10.0, 10.0]);
        assert_eq!(covered(&s, "DP-1", 400.0, 80.0), (true, true));
        // Another output's windows are not this dock's.
        assert_eq!(covered(&s, "HDMI-A-1", 400.0, 80.0), (false, false));
        assert_eq!(covered(&s, "DP-9", 400.0, 80.0), (false, false));
    }

    #[test]
    fn pinned_changes() {
        let l = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let list = l(&["foot", "firefox"]);
        assert_eq!(
            pinned_after(&list, &Pin::Add("mpv".into(), None)).unwrap(),
            l(&["foot", "firefox", "mpv"])
        );
        assert_eq!(
            pinned_after(&list, &Pin::Add("mpv".into(), Some(0))).unwrap(),
            l(&["mpv", "foot", "firefox"])
        );
        assert_eq!(
            pinned_after(&list, &Pin::Add("mpv".into(), Some(9))).unwrap(),
            l(&["foot", "firefox", "mpv"])
        );
        assert!(pinned_after(&list, &Pin::Add("foot".into(), None)).is_err());
        assert_eq!(
            pinned_after(&list, &Pin::Remove("foot".into())).unwrap(),
            l(&["firefox"])
        );
        assert!(pinned_after(&list, &Pin::Remove("mpv".into())).is_err());
        assert_eq!(
            pinned_after(&list, &Pin::Move("firefox".into(), 0)).unwrap(),
            l(&["firefox", "foot"])
        );
        assert_eq!(
            pinned_after(&list, &Pin::Move("foot".into(), 5)).unwrap(),
            l(&["firefox", "foot"])
        );
    }

    #[test]
    fn pinning_keeps_the_comments_and_the_rest_of_the_file() {
        let text = "# my shell\nversion = 1\n\n[bar]\nheight = 32 # tall enough\n\n[dock]\n# what I use\npinned = [\"foot\"] # keep\nicon_size = 40\n\n[launcher]\nterminal = [\"foot\"]\n";
        let out = with_pinned(Some(text), &["foot".into(), "firefox".into()]).unwrap();
        assert_eq!(
            out,
            "# my shell\nversion = 1\n\n[bar]\nheight = 32 # tall enough\n\n[dock]\n# what I use\npinned = [\"foot\", \"firefox\"] # keep\nicon_size = 40\n\n[launcher]\nterminal = [\"foot\"]\n"
        );
        // No [dock] yet: one is added, the rest is untouched.
        let out = with_pinned(Some("version = 1\n# hello\n[bar]\nheight = 32\n"), &["foot".into()]).unwrap();
        assert!(out.starts_with("version = 1\n# hello\n[bar]\nheight = 32\n"), "{out}");
        assert!(out.contains("[dock]\npinned = [\"foot\"]\n"), "{out}");
        // No file: the commented defaults with the list.
        let out = with_pinned(None, &["foot".into()]).unwrap();
        assert!(out.contains("pinned = [\"foot\"]"));
        assert!(
            out.contains("# The programs kept in the dock"),
            "the comments of the default file stay"
        );
        // An empty list.
        assert!(with_pinned(Some(text), &[]).unwrap().contains("pinned = [] # keep"));
        // What victi-config refuses is not written.
        assert!(with_pinned(Some("version = 1\n[dock]\nicon_size = 4\n"), &["foot".into()]).is_err());
    }

    #[test]
    fn pinning_edits_the_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shell.toml");
        assert_eq!(
            edit_pinned(dir.path(), &Pin::Add("foot".into(), None)).unwrap(),
            ["foot"]
        );
        assert!(fs::read_to_string(&path).unwrap().contains("pinned = [\"foot\"]"));
        fs::write(&path, "version = 1\n# mine\n[dock]\npinned = [\"foot\", \"mpv\"]\n").unwrap();
        assert_eq!(edit_pinned(dir.path(), &Pin::Remove("foot".into())).unwrap(), ["mpv"]);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "version = 1\n# mine\n[dock]\npinned = [\"mpv\"]\n"
        );
        // A broken file is not written over.
        fs::write(&path, "version = 1\n[dock]\nicon_size = 4\n").unwrap();
        assert!(edit_pinned(dir.path(), &Pin::Add("foot".into(), None)).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "version = 1\n[dock]\nicon_size = 4\n"
        );
    }

    fn dirs(root: &Path) -> Dirs {
        let d = Dirs {
            user_autostart: root.join("config/autostart"),
            system_autostart: vec![root.join("etc/xdg/autostart")],
            applications: vec![root.join("data/applications"), root.join("usr/applications")],
        };
        for p in [&d.applications[0], &d.applications[1], &d.system_autostart[0]] {
            fs::create_dir_all(p).unwrap();
        }
        d
    }

    #[test]
    fn open_at_login_writes_and_removes_the_users_entry() {
        let root = tempfile::tempdir().unwrap();
        let d = dirs(root.path());
        fs::write(
            d.applications[1].join("foot.desktop"),
            "[Desktop Entry]\nType=Application\nName=Foot\nExec=foot\nHidden=false\n[Desktop Action new]\nHidden=true\n",
        )
        .unwrap();
        assert_eq!(autostart(&d, "foot"), Some(false));
        set_autostart(&d, "foot", true).unwrap();
        let user = d.user_autostart.join("foot.desktop");
        let written = fs::read_to_string(&user).unwrap();
        assert!(written.contains("Exec=foot") && written.contains("Name=Foot"));
        assert!(!written.contains("Hidden=false"), "{written}");
        assert!(
            written.contains("[Desktop Action new]\nHidden=true"),
            "other groups are copied as they are"
        );
        assert_eq!(autostart(&d, "foot"), Some(true));
        set_autostart(&d, "foot", false).unwrap();
        assert!(!user.exists());
        assert_eq!(autostart(&d, "foot"), Some(false));
        // Off when it is off already: nothing to do.
        set_autostart(&d, "foot", false).unwrap();
    }

    #[test]
    fn a_system_autostart_entry_is_switched_off_by_a_hidden_one() {
        let root = tempfile::tempdir().unwrap();
        let d = dirs(root.path());
        fs::write(
            d.applications[0].join("nm-applet.desktop"),
            "[Desktop Entry]\nName=Network\nExec=nm-applet\n",
        )
        .unwrap();
        fs::write(
            d.system_autostart[0].join("nm-applet.desktop"),
            "[Desktop Entry]\nName=Network\nExec=nm-applet\n",
        )
        .unwrap();
        assert_eq!(autostart(&d, "nm-applet"), Some(true));
        set_autostart(&d, "nm-applet", false).unwrap();
        let user = fs::read_to_string(d.user_autostart.join("nm-applet.desktop")).unwrap();
        assert!(user.contains("Hidden=true") && user.contains("Name=Network"));
        assert_eq!(autostart(&d, "nm-applet"), Some(false));
        // On again: the user's entry goes and the system's starts it.
        set_autostart(&d, "nm-applet", true).unwrap();
        assert!(!d.user_autostart.join("nm-applet.desktop").exists());
        assert_eq!(autostart(&d, "nm-applet"), Some(true));
        // GNOME's way of switching one off counts too.
        fs::create_dir_all(&d.user_autostart).unwrap();
        fs::write(
            d.user_autostart.join("nm-applet.desktop"),
            "[Desktop Entry]\nExec=nm-applet\nX-GNOME-Autostart-enabled=false\n",
        )
        .unwrap();
        assert_eq!(autostart(&d, "nm-applet"), Some(false));
    }

    #[test]
    fn a_program_without_a_desktop_entry_has_no_autostart() {
        let root = tempfile::tempdir().unwrap();
        let d = dirs(root.path());
        assert_eq!(autostart(&d, "stub"), None);
        assert!(set_autostart(&d, "stub", true).is_err());
        assert!(!d.user_autostart.join("stub.desktop").exists());
        // Not a file name: refused, nothing outside the folder is touched.
        assert_eq!(autostart(&d, "../../etc/passwd"), None);
        assert!(set_autostart(&d, "../x", true).is_err());
        assert!(set_autostart(&d, "", false).is_err());
        // An id with a dash may live in a folder (desktop entry spec).
        fs::create_dir_all(d.applications[1].join("kde")).unwrap();
        fs::write(
            d.applications[1].join("kde/konsole.desktop"),
            "[Desktop Entry]\nExec=konsole\n",
        )
        .unwrap();
        assert!(desktop_file(&d, "kde-konsole").is_some());
        assert_eq!(autostart(&d, "kde-konsole"), Some(false));
    }

    /// A stand-in for `/proc`.
    #[derive(Default)]
    struct FakeProcs {
        procs: HashMap<u32, (Proc, u32)>,
    }

    impl FakeProcs {
        fn add(&mut self, pid: u32, parent: u32, start: u64, uid: u32, comm: &str) {
            self.procs.insert(
                pid,
                (
                    Proc {
                        pid,
                        start,
                        uid,
                        comm: comm.into(),
                    },
                    parent,
                ),
            );
        }
    }

    impl Procs for FakeProcs {
        fn read(&self, pid: u32) -> Option<Proc> {
            self.procs.get(&pid).map(|(p, _)| p.clone())
        }
        fn parent(&self, pid: u32) -> Option<u32> {
            self.procs.get(&pid).map(|(_, parent)| *parent)
        }
    }

    #[test]
    fn only_the_programs_own_processes_may_be_ended() {
        let mut f = FakeProcs::default();
        f.add(1, 0, 1, 0, "systemd");
        f.add(100, 1, 10, 1000, "victi-session");
        f.add(200, 100, 20, 1000, "victi-shell");
        f.add(210, 200, 21, 1000, "scaena");
        f.add(300, 100, 30, 1000, "telegram");
        f.add(310, 100, 31, 1000, "xwayland-satell");
        f.add(320, 1, 32, 1001, "firefox");
        let ok = |pid| may_signal(&f, &f.read(pid).unwrap(), 200, 1000);
        assert!(ok(300).is_ok());
        assert!(ok(1).is_err(), "never pid 1");
        assert!(ok(100).unwrap_err().contains("session"), "never the session");
        assert!(ok(200).is_err(), "never the shell");
        assert!(ok(210).unwrap_err().contains("shell's own"), "never a scene host");
        assert!(
            ok(310).unwrap_err().contains("X11"),
            "the X11 bridge is not the program"
        );
        assert!(ok(320).unwrap_err().contains("another user"), "never another user's");
    }

    #[test]
    fn a_pid_given_to_another_process_is_not_the_one_recorded() {
        let mut f = FakeProcs::default();
        f.add(300, 1, 30, 1000, "telegram");
        let recorded = f.read(300).unwrap();
        assert!(still_same(&f, &recorded));
        // It ended and the pid came round to another program.
        f.add(300, 1, 99, 1000, "bash");
        assert!(!still_same(&f, &recorded));
        // Another user's now.
        f.add(300, 1, 30, 0, "telegram");
        assert!(!still_same(&f, &recorded));
        // Gone, nothing in /proc.
        f.procs.clear();
        assert!(!still_same(&f, &recorded));
    }

    #[test]
    fn proc_is_read_from_its_files() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path().join("4242");
        fs::create_dir_all(&d).unwrap();
        // A command with a space and a parenthesis in it.
        fs::write(
            d.join("stat"),
            "4242 (my (odd) prog) S 77 4242 4242 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 123456 1000 10\n",
        )
        .unwrap();
        fs::write(d.join("comm"), "my (odd) prog\n").unwrap();
        let fs_ = ProcFs(root.path().into());
        let p = fs_.read(4242).unwrap();
        assert_eq!((p.pid, p.start, p.comm.as_str()), (4242, 123456, "my (odd) prog"));
        assert_eq!(fs_.parent(4242), Some(77));
        assert!(fs_.read(4243).is_none(), "missing /proc entry");
        // The real one: this test's own process.
        let me = ProcFs::default().read(std::process::id()).unwrap();
        assert!(still_same(&ProcFs::default(), &me));
    }

    #[test]
    fn an_icon_is_found_in_a_theme_or_as_a_file() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("share");
        fs::create_dir_all(data.join("icons/hicolor/48x48/apps")).unwrap();
        fs::write(data.join("icons/hicolor/48x48/apps/foot.png"), b"x").unwrap();
        fs::create_dir_all(data.join("icons/Papirus/apps/scalable")).unwrap();
        fs::write(data.join("icons/Papirus/apps/scalable/firefox.svg"), b"x").unwrap();
        fs::create_dir_all(data.join("pixmaps")).unwrap();
        fs::write(data.join("pixmaps/old.xpm"), b"x").unwrap();
        let dirs = [data.clone()];
        assert!(icon_found("foot", &dirs, None));
        assert!(icon_found("firefox", &dirs, None));
        assert!(icon_found("old", &dirs, None));
        assert!(!icon_found("missing", &dirs, None));
        assert!(!icon_found("", &dirs, None));
        assert!(!icon_found("../hicolor/48x48/apps/foot", &dirs, None));
        let file = root.path().join("my.png");
        fs::write(&file, b"x").unwrap();
        assert!(icon_found(file.to_str().unwrap(), &dirs, None));
        assert!(!icon_found("/nowhere/my.png", &dirs, None));
    }

    #[test]
    fn flatpak_and_snap_folders_are_added_to_the_data_folders() {
        let home = Path::new("/home/u");
        let all = |_: &Path| true;
        // Unset: the spec's default, then each export folder.
        assert_eq!(
            data_dirs_with_exports(None, Some(home), &all).as_deref(),
            Some(
                "/usr/local/share:/usr/share:/home/u/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share:/var/lib/snapd/desktop"
            )
        );
        // Named already (a trailing slash too): not again.
        assert_eq!(
            data_dirs_with_exports(
                Some("/var/lib/flatpak/exports/share/:/usr/share"),
                Some(home),
                &|p: &Path| p.starts_with("/var/lib/flatpak")
            ),
            None
        );
        // Only the folders that are there.
        assert_eq!(
            data_dirs_with_exports(Some("/usr/share"), Some(home), &|p: &Path| p.starts_with("/home")).as_deref(),
            Some("/usr/share:/home/u/.local/share/flatpak/exports/share")
        );
        assert_eq!(
            data_dirs_with_exports(Some("/usr/share"), None, &|_: &Path| false),
            None
        );
    }

    #[test]
    fn tray_items_are_the_programs_by_pid_or_by_id() {
        let items = [
            TrayItem {
                pid: 300,
                id: "whatever".into(),
            },
            TrayItem {
                pid: 400,
                id: "Telegram".into(),
            },
            TrayItem {
                pid: 500,
                id: "steam".into(),
            },
            TrayItem {
                pid: 600,
                id: "nm-applet".into(),
            },
        ];
        assert_eq!(tray_pids(&items, &[300], "org.telegram.desktop", None), [300]);
        assert_eq!(tray_pids(&items, &[], "telegram", None), [400]);
        assert_eq!(tray_pids(&items, &[], "x", Some("com.valvesoftware.Steam")), [500]);
        assert!(tray_pids(&items, &[], "foot", Some("foot")).is_empty());
        assert!(tray_pids(&items, &[], "", None).is_empty());
    }
}
