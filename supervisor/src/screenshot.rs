//! Screenshots: taken through the compositor (src/wl/capture.rs), picked in
//! `screenshot/screenshot.scn`, saved where `[screenshot]` of shell.toml says
//! (by default `~/Pictures/Screenshots/`).
//!
//! A region or a window is picked over a freeze frame: every output is
//! captured the moment the order comes, and the scene draws the frame of the
//! output it is on under its veil, so what is picked is what was there when
//! the key was pressed, and the region is cut from that very capture. A
//! window is captured alone (as its client drew it, without the window
//! manager's frame, `ext-foreign-toplevel-image-capture-source`) once it is
//! picked. The whole output is captured at once, with no overlay: the
//! output the person is on, where the launcher and the tool open
//! ([`shot_output`]: the pointer's, as metator says it).
//!
//! Which windows there are comes from the compositor's toplevel list (title,
//! app id, identifier). Where they are is the window manager's to say: with
//! metator's `windows` the scene picks the window under the pointer (or
//! with the arrows); without them, it offers the list.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;

use crate::control::ShotMode;
use crate::metator::WindowGeom;
use crate::picture::Image;
use crate::wl::OutputInfo;
use crate::wl::capture::{self, Snapshot};

/// A pick going on.
struct Pending {
    snap: Snapshot,
    shown: usize,
    mode: ShotMode,
    focus_window: Option<Focused>,
    geoms: Vec<WindowGeom>,
}

pub struct Shots {
    pending: Mutex<Option<Pending>>,
    /// Where the freeze frames go: the supervisor's own runtime directory.
    dir: PathBuf,
    seq: AtomicU64,
}

/// Where screenshots are saved: `[screenshot] folder` (a leading `~` is the
/// home directory, a relative one lies under it), and when that is empty
/// `$XDG_PICTURES_DIR/Screenshots`, the pictures folder of `user-dirs.dirs`,
/// else `~/Pictures/Screenshots`. Without a home, only a folder named
/// outright: never one in a shared `/tmp`, where others could read the
/// screen or have planted the folder.
pub fn folder(configured: &str) -> Result<PathBuf, String> {
    let var = |v: &str| std::env::var_os(v).filter(|p| !p.is_empty()).map(PathBuf::from);
    folder_from(configured, var("HOME"), var("XDG_PICTURES_DIR"), var("XDG_CONFIG_HOME"))
}

fn folder_from(
    configured: &str,
    home: Option<PathBuf>,
    pictures: Option<PathBuf>,
    config: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let configured = configured.trim();
    if configured.starts_with('/') {
        return Ok(PathBuf::from(configured));
    }
    let need_home = || {
        home.clone()
            .ok_or_else(|| "no HOME: nowhere to keep screenshots".to_owned())
    };
    if !configured.is_empty() {
        let home = need_home()?;
        return Ok(match configured.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None if configured == "~" => home,
            None => home.join(configured),
        });
    }
    if let Some(p) = pictures {
        return Ok(p.join("Screenshots"));
    }
    let home = need_home()?;
    let config = config.unwrap_or_else(|| home.join(".config"));
    if let Ok(dirs) = std::fs::read_to_string(config.join("user-dirs.dirs"))
        && let Some(p) = pictures_from_user_dirs(&dirs, &home)
    {
        return Ok(p.join("Screenshots"));
    }
    Ok(home.join("Pictures").join("Screenshots"))
}

/// `XDG_PICTURES_DIR="$HOME/Pictures"` of a `user-dirs.dirs`.
fn pictures_from_user_dirs(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text.lines().find(|l| l.trim_start().starts_with("XDG_PICTURES_DIR="))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    (path.is_absolute() && path != home).then_some(path)
}

/// The name `[screenshot] file_name` gives (a strftime string, in local
/// time): `Screenshot_2026-11-29_15-04-05.png` by default. What strftime
/// writes as a `/` (`%D` does) becomes `-`: it is a name, not a path.
pub fn file_name(pattern: &str, t: libc::time_t) -> String {
    const DEFAULT: &str = "Screenshot_%Y-%m-%d_%H-%M-%S.png";
    let format = |pattern: &str| -> Option<String> {
        let c = std::ffi::CString::new(pattern).ok()?;
        // SAFETY: localtime_r fills the struct we give it; strftime writes at
        // most `buf.len()` bytes and returns how many.
        let (n, buf) = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            let mut buf = [0u8; 512];
            let n = libc::strftime(buf.as_mut_ptr().cast(), buf.len(), c.as_ptr(), &tm);
            (n, buf)
        };
        let name = String::from_utf8_lossy(&buf[..n]).replace('/', "-");
        (!name.trim().is_empty() && name != "." && name != "..").then_some(name)
    };
    format(pattern)
        .or_else(|| format(DEFAULT))
        .unwrap_or_else(|| "Screenshot.png".to_owned())
}

/// A path in `dir` for `name` that is not taken: `name`, `name-2`, …
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}{ext}")))
        .find(|p| !p.exists())
        .expect("a free name")
}

/// The focused window as metator names it: its identifier, app id and title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Focused {
    pub window: String,
    pub app_id: String,
    pub title: String,
}

impl Focused {
    /// Whether a toplevel is this window. limen's toplevel list has
    /// identifiers of its own (not metator's `limen-window-N`), so the app id
    /// and the title count too.
    fn is(&self, w: &crate::wl::ToplevelInfo) -> bool {
        (!self.window.is_empty() && self.window == w.identifier)
            || (!self.app_id.is_empty() && self.app_id == w.app_id && self.title == w.title)
    }
}

/// The toplevel of the compositor's list that is metator's window `g`:
/// limen's list has identifiers of its own, so by app id and title, and
/// only when exactly one window has them.
fn toplevel_of<'a>(windows: &'a [crate::wl::ToplevelInfo], g: &WindowGeom) -> Option<&'a crate::wl::ToplevelInfo> {
    let mut same = windows
        .iter()
        .filter(|w| w.identifier == g.window || (w.app_id == g.app_id && w.title == g.title));
    let first = same.next()?;
    same.next().is_none().then_some(first)
}

/// Whether the window manager placed any window: then windows are picked
/// where they are; else from the compositor's list.
pub fn has_geometry(geoms: &[WindowGeom]) -> bool {
    geoms.iter().any(|g| g.rect.is_some())
}

/// The windows the scene offers, as JSON: the focused one first. With the
/// window manager's places, the windows shown on `output` at their place in
/// it (the window's own surface, inside its frame), the topmost last;
/// without, the compositor's list.
pub fn windows_json(
    windows: &[crate::wl::ToplevelInfo],
    geoms: &[WindowGeom],
    output: &OutputInfo,
    focused: Option<&Focused>,
) -> String {
    let mut rows: Vec<(bool, serde_json::Value)> = Vec::new();
    if has_geometry(geoms) {
        for g in geoms {
            let Some(r) = g.content.or(g.rect) else { continue };
            if !g.visible || (!g.output.is_empty() && g.output != output.name) {
                continue;
            }
            let is_focus = focused.is_some_and(|f| !f.window.is_empty() && f.window == g.window);
            rows.push((
                is_focus,
                json!({
                    "id": g.window,
                    "title": if g.title.is_empty() { &g.app_id } else { &g.title },
                    "app": g.app_id,
                    "x": r[0] - output.logical.0 as f64, "y": r[1] - output.logical.1 as f64, "w": r[2], "h": r[3],
                    "stack": g.stack,
                    "focused": is_focus,
                }),
            ));
        }
    } else {
        for w in windows {
            let is_focus = focused.is_some_and(|f| f.is(w));
            rows.push((
                is_focus,
                json!({
                    "id": w.identifier,
                    "title": if w.title.is_empty() { &w.app_id } else { &w.title },
                    "app": w.app_id,
                    "x": -1.0, "y": -1.0, "w": 0.0, "h": 0.0,
                    "stack": 0,
                    "focused": is_focus,
                }),
            ));
        }
    }
    // The focused one first, the rest as they were listed.
    rows.sort_by_key(|(f, _)| !*f);
    serde_json::Value::Array(rows.into_iter().map(|(_, v)| v).collect()).to_string()
}

/// The output a screenshot is taken on (the whole output at once) or
/// shown first on (a region or a window to pick): the one the person is on,
/// where the launcher opens ([`crate::metator::State::current_output`]: the
/// output the pointer is on; not known, the one with the focus, then the
/// primary one, then the first). Without metator, none: the first output.
pub fn shot_output(state: Option<&crate::metator::State>) -> Option<String> {
    state?.current_output().map(|o| o.name.clone())
}

impl Shots {
    pub fn new(dir: PathBuf) -> Shots {
        Shots {
            pending: Mutex::new(None),
            dir,
            seq: AtomicU64::new(0),
        }
    }

    /// The whole of `output` (or the first), now.
    pub fn output_now(output: Option<&str>) -> Result<Image, String> {
        let snap = capture::snapshot()?;
        let i = output
            .and_then(|f| snap.outputs.iter().position(|(o, _)| o.name == f))
            .unwrap_or(0);
        snap.outputs
            .into_iter()
            .nth(i)
            .map(|(_, img)| img)
            .ok_or_else(|| "no output".into())
    }

    /// Freezes every output and gets the scene's lines for the one the person is on.
    pub fn begin(
        &self,
        mode: ShotMode,
        output: Option<&str>,
        focus_window: Option<Focused>,
        geoms: Vec<WindowGeom>,
    ) -> Result<Vec<String>, String> {
        let snap = capture::snapshot()?;
        let shown = output
            .and_then(|f| snap.outputs.iter().position(|(o, _)| o.name == f))
            .unwrap_or(0);
        let mut p = Pending {
            snap,
            shown,
            mode,
            focus_window,
            geoms,
        };
        let lines = self.lines(&mut p)?;
        *self.pending.lock().unwrap() = Some(p);
        Ok(lines)
    }

    /// The next output's freeze frame.
    pub fn next_output(&self) -> Result<Vec<String>, String> {
        let mut guard = self.pending.lock().unwrap();
        let p = guard.as_mut().ok_or("no screenshot is being picked")?;
        p.shown = (p.shown + 1) % p.snap.outputs.len().max(1);
        self.lines(p)
    }

    pub fn set_mode(&self, mode: ShotMode) {
        if let Some(p) = self.pending.lock().unwrap().as_mut() {
            p.mode = mode;
        }
    }

    fn lines(&self, p: &mut Pending) -> Result<Vec<String>, String> {
        let (output, frame) = p.snap.outputs.get(p.shown).ok_or("no output")?;
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        // One file per output, written again for each screenshot: a new name
        // each time would take new room in the scene's atlas (scaena reads a
        // `?N` version as the same picture made again).
        let path = self.dir.join(format!("freeze-{}.png", crate::plan::tidy(&output.name)));
        frame.save_png(&path, true)?;
        let mode = match p.mode {
            ShotMode::Window => "window",
            _ => "region",
        };
        Ok(vec![
            format!("text shot.where {}", crate::say::one_line(&output.name)),
            format!(
                "text shot.frame {}?{n}",
                crate::say::one_line(&path.display().to_string())
            ),
            format!("fact shot.mode {mode}"),
            format!("fact shot.outputs {}", p.snap.outputs.len()),
            format!("fact shot.geometry {}", has_geometry(&p.geoms)),
            format!(
                "text shot.windows {}",
                windows_json(&p.snap.windows, &p.geoms, output, p.focus_window.as_ref())
            ),
            "emit begin".into(),
        ])
    }

    /// Ends the pick; what was picked, as a picture.
    pub fn pick(&self, request: &[&str]) -> Result<Image, String> {
        let p = self
            .pending
            .lock()
            .unwrap()
            .take()
            .ok_or("no screenshot is being picked")?;
        let (output, frame) = p.snap.outputs.into_iter().nth(p.shown).ok_or("no output")?;
        match request {
            ["region", x, y, w, h] => {
                let num = |s: &str| s.parse::<f64>().map_err(|_| format!("'{s}' is not a number"));
                let (x, y, w, h) = (num(x)?, num(y)?, num(w)?, num(h)?);
                Ok(cut(&frame, &output, x, y, w, h))
            }
            ["output"] => Ok(frame),
            ["window", id] => {
                // A window of the compositor's list: captured alone.
                if p.snap.windows.iter().any(|w| w.identifier == *id) {
                    return capture::window(id);
                }
                // One of the window manager's: alone if it can be told in the
                // compositor's list, else cut from the frozen screen.
                let g = p
                    .geoms
                    .iter()
                    .find(|g| g.window == *id)
                    .ok_or_else(|| format!("no window {id}"))?;
                if let Some(t) = toplevel_of(&p.snap.windows, g)
                    && let Ok(img) = capture::window(&t.identifier)
                {
                    return Ok(img);
                }
                let r = g.content.or(g.rect).ok_or("the window has no place")?;
                Ok(cut(
                    &frame,
                    &output,
                    r[0] - output.logical.0 as f64,
                    r[1] - output.logical.1 as f64,
                    r[2],
                    r[3],
                ))
            }
            other => Err(format!("cannot read the pick '{}'", other.join(" "))),
        }
    }

    pub fn cancel(&self) {
        self.pending.lock().unwrap().take();
    }
}

/// The region (x, y, w, h), in the output's logical pixels, of its frame.
pub fn cut(frame: &Image, output: &OutputInfo, x: f64, y: f64, w: f64, h: f64) -> Image {
    let k = frame.width as f64 / output.logical.2.max(1) as f64;
    let px = |v: f64| (v * k).round().max(0.0) as u32;
    let (x0, y0) = (px(x), px(y));
    let (x1, y1) = (px(x + w), px(y + h));
    frame.crop(x0, y0, x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wl::{ToplevelInfo, Transform};

    #[test]
    fn a_region_is_cut_at_the_outputs_scale() {
        // A 1.5 output: 1280 logical pixels wide, 1920 real ones.
        let frame = Image::filled(1920, 1080, [1, 2, 3]);
        let output = OutputInfo {
            name: "DP-1".into(),
            mode: (1920, 1080),
            transform: Transform::Normal,
            logical: (0, 0, 1280, 720),
            make: String::new(),
            model: String::new(),
        };
        let cut = cut(&frame, &output, 100.0, 50.0, 200.0, 100.0);
        assert_eq!((cut.width, cut.height), (300, 150));
    }

    #[test]
    fn screenshots_go_to_the_pictures_folder() {
        let home = Path::new("/home/me");
        assert_eq!(
            pictures_from_user_dirs("# x\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\n", home),
            Some(PathBuf::from("/home/me/Bilder"))
        );
        // A folder that is the home itself means "not set".
        assert_eq!(pictures_from_user_dirs("XDG_PICTURES_DIR=\"$HOME/\"\n", home), None);
        let name = file_name("Screenshot_%Y-%m-%d_%H-%M-%S.png", 0);
        assert!(name.starts_with("Screenshot_19") && name.ends_with(".png"), "{name}");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), b"x").unwrap();
        assert_eq!(free_path(dir.path(), "a.png"), dir.path().join("a-2.png"));
        assert_eq!(free_path(dir.path(), "b.png"), dir.path().join("b.png"));
        std::fs::write(dir.path().join("a-2.png"), b"x").unwrap();
        std::fs::write(dir.path().join("C.PNG"), b"x").unwrap();
        assert_eq!(free_path(dir.path(), "a.png"), dir.path().join("a-3.png"));
        assert_eq!(free_path(dir.path(), "C.PNG"), dir.path().join("C-2.PNG"));
    }

    #[test]
    fn the_file_name_follows_the_pattern() {
        // 2001-09-09 01:46:40 UTC; the local time may move the day or the hour.
        let t = 1_000_000_000;
        let name = file_name("shot-%Y.png", t);
        assert_eq!(name, "shot-2001.png");
        assert_eq!(file_name("100%%.png", t), "100%.png");
        assert!(
            file_name("%F_%T.png", t).starts_with("2001-09-"),
            "{}",
            file_name("%F_%T.png", t)
        );
        // A slash from a conversion is not a directory.
        assert!(!file_name("%D.png", t).contains('/'));
        // Nothing usable falls back to the default pattern.
        assert!(file_name("", t).starts_with("Screenshot_2001-09-"));
        assert!(file_name("a\0b.png", t).starts_with("Screenshot_2001-09-"));
    }

    #[test]
    fn the_configured_folder_is_the_homes_unless_absolute() {
        let home = Some(PathBuf::from("/home/me"));
        let f = |c: &str| folder_from(c, home.clone(), None, Some(PathBuf::from("/nonexistent")));
        assert_eq!(f("/srv/shots"), Ok(PathBuf::from("/srv/shots")));
        assert_eq!(f("~/Shots"), Ok(PathBuf::from("/home/me/Shots")));
        assert_eq!(f("~"), Ok(PathBuf::from("/home/me")));
        assert_eq!(f("Shots/here"), Ok(PathBuf::from("/home/me/Shots/here")));
        assert_eq!(f("  /srv/shots "), Ok(PathBuf::from("/srv/shots")));
        // Empty: the pictures folder of the user (not the configured one).
        assert_eq!(f(""), Ok(PathBuf::from("/home/me/Pictures/Screenshots")));
        assert_eq!(
            folder_from("", home.clone(), Some(PathBuf::from("/p")), None),
            Ok(PathBuf::from("/p/Screenshots"))
        );
    }

    #[test]
    fn without_a_home_screenshots_go_only_where_named_outright() {
        let none = |c: &str| folder_from(c, None, None, None);
        assert!(none("").unwrap_err().contains("no HOME"));
        assert!(none("~/Shots").is_err());
        assert!(none("Shots").is_err());
        assert_eq!(none("/srv/shots"), Ok(PathBuf::from("/srv/shots")));
        assert_eq!(
            folder_from("", None, Some(PathBuf::from("/p")), None),
            Ok(PathBuf::from("/p/Screenshots"))
        );
    }

    /// Shift+Print takes the output under the pointer, where the launcher
    /// opens, not the one with the focus (as it did before).
    #[test]
    fn the_whole_output_taken_is_the_one_under_the_pointer() {
        let mut s = crate::metator::State::default();
        assert!(s.apply(
            r#"{"event":"workspaces","outputs":[{"name":"DP-1","focused":true,"primary":true,"pointer":false,"rect":[0,0,1920,1080],"workspaces":[]},{"name":"HDMI-A-1","focused":false,"primary":false,"pointer":true,"rect":[1920,0,1280,1024],"workspaces":[]}]}"#
        ));
        assert_eq!(shot_output(Some(&s)).as_deref(), Some("HDMI-A-1"));
        // Where the pointer is not known: the focused output.
        s.outputs[1].pointer = false;
        assert_eq!(shot_output(Some(&s)).as_deref(), Some("DP-1"));
        assert_eq!(shot_output(None), None, "without metator: the first output");
    }

    #[test]
    fn the_windows_offered_put_the_focused_one_first() {
        let w = |id: &str, title: &str| ToplevelInfo {
            identifier: id.into(),
            title: title.into(),
            app_id: "app".into(),
        };
        let output = OutputInfo {
            name: "DP-1".into(),
            mode: (100, 100),
            transform: Transform::Normal,
            logical: (1000, 0, 100, 100),
            make: String::new(),
            model: String::new(),
        };
        let list = [w("a", "First"), w("b", "Second"), w("c", "")];
        let focus = Focused {
            window: "b".into(),
            ..Focused::default()
        };
        let j: serde_json::Value = serde_json::from_str(&windows_json(&list, &[], &output, Some(&focus))).unwrap();
        assert_eq!(j[0]["id"], "b");
        assert_eq!(j[0]["focused"], true);
        // Known by its app and title when the identifiers differ (limen's list has its own).
        let focus = Focused {
            window: "limen-window-9".into(),
            app_id: "app".into(),
            title: "First".into(),
        };
        let j: serde_json::Value = serde_json::from_str(&windows_json(&list, &[], &output, Some(&focus))).unwrap();
        assert_eq!(j[0]["id"], "a");
        assert_eq!(j[2]["title"], "app", "no title: its app");
        assert_eq!(j[1]["x"], -1.0, "no geometry");
        // With geometry: metator's windows, placed in the output, only the ones on it.
        let geoms = vec![
            WindowGeom {
                window: "limen-window-1".into(),
                app_id: "app".into(),
                title: "First".into(),
                output: "DP-1".into(),
                rect: Some([1008.0, 18.0, 54.0, 44.0]),
                content: Some([1010.0, 20.0, 50.0, 40.0]),
                ..WindowGeom::default()
            },
            WindowGeom {
                window: "limen-window-2".into(),
                output: "HDMI-A-1".into(),
                rect: Some([0.0, 0.0, 10.0, 10.0]),
                ..WindowGeom::default()
            },
        ];
        let focus = Focused {
            window: "limen-window-1".into(),
            ..Focused::default()
        };
        let j: serde_json::Value = serde_json::from_str(&windows_json(&list, &geoms, &output, Some(&focus))).unwrap();
        let ids: Vec<&str> = j
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["limen-window-1"]);
        assert_eq!((j[0]["x"].as_f64(), j[0]["y"].as_f64()), (Some(10.0), Some(20.0)));
        assert_eq!(j[0]["focused"], true);
        // Told in the compositor's list by its app and title, when only one has them.
        assert_eq!(toplevel_of(&list, &geoms[0]).map(|t| t.identifier.as_str()), Some("a"));
    }
}
