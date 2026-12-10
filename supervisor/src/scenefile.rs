//! The bar's surface takes the room it keeps as a plain number (the scene
//! language has no names in `surface { reserve: … }`). So the supervisor
//! runs a copy of the bar with that room (the configured island height and a
//! gap either side, `facts::bar_reserve`) written into the `reserve:` line
//! bar/bar.scn marks `// @bar-height`, and into a `size: full, N` line so
//! marked, if the scene has one (a bar whose surface is only the strip; the
//! shell's own is the whole monitor and has none).
//!
//! The copy is `bar/` and `lib/` side by side in a directory of the
//! supervisor's own (under `$XDG_RUNTIME_DIR`), so the bar's imports
//! (`../lib/…`), its parts and its logic resolve as they do in the source.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The marker of the lines that carry the height.
pub const MARK: &str = "// @bar-height";

/// Writes the height into the marked lines of a scene's source: its
/// `reserve:` line, which it must have, and its `size:` line, if it marks one.
pub fn with_height(source: &str, height: u32) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let mut reserve = false;
    for line in source.split_inclusive('\n') {
        if !line.contains(MARK) {
            out.push_str(line);
            continue;
        }
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let body = line.trim_start();
        let rewritten = if body.starts_with("size:") {
            format!("size: full, {height}")
        } else if body.starts_with("reserve:") {
            reserve = true;
            format!("reserve: {height}")
        } else {
            return Err(format!(
                "a line marked {MARK} is neither `size:` nor `reserve:`: {}",
                body.trim_end()
            ));
        };
        out.push_str(&format!("{indent}{rewritten:<28}{MARK}\n"));
    }
    if reserve {
        Ok(out)
    } else {
        Err(format!("the bar scene must mark its `reserve:` line with {MARK}"))
    }
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() || kind.is_symlink() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Copies `scenes/bar` and `scenes/lib` into `dir` (replacing what was
/// there), writes the height into the copy of bar.scn and returns its path.
pub fn prepare_bar(scenes: &Path, dir: &Path, height: u32) -> Result<PathBuf, String> {
    let source = fs::read_to_string(scenes.join("bar/bar.scn"))
        .map_err(|e| format!("reading {}: {e}", scenes.join("bar/bar.scn").display()))?;
    let scene = with_height(&source, height)?;
    let _ = fs::remove_dir_all(dir);
    for part in ["bar", "lib"] {
        copy_dir(&scenes.join(part), &dir.join(part))
            .map_err(|e| format!("copying {part}/ to {}: {e}", dir.display()))?;
    }
    let path = dir.join("bar/bar.scn");
    fs::write(&path, scene).map_err(|e| format!("writing {}: {e}", path.display()))?;
    Ok(path)
}

/// The marks of the dock's lines that take plain numbers: the surface's
/// height, the room it keeps with `hide = "never"`, and the size its icons
/// are loaded at (the largest they are drawn at, magnified).
pub const DOCK_HEIGHT: &str = "// @dock-height";
pub const DOCK_RESERVE: &str = "// @dock-reserve";
pub const DOCK_ICON: &str = "// @dock-icon";

/// The dock's sizes for an icon size and a magnification, as dock/dock.scn
/// lays itself out: (surface height, reserved room, icon pixels). The strip
/// is the icon, a padding of 16 % of it above and below and the dots' row,
/// 8 px over the edge; above it the room a magnified icon rises into and 12
/// px for its focus ring.
pub fn dock_sizes(icon: u32, magnification: f64) -> (u32, u32, u32) {
    let s = f64::from(icon);
    let pad = (s * 0.16).round();
    let dot = (s * 0.08).round().max(3.0);
    let strip = s + 2.0 * pad + dot;
    let margin = 8.0;
    let lift = (s * (magnification.max(1.0) - 1.0)).ceil();
    let height = margin + strip + lift + 12.0;
    let icon_px = (s * magnification.max(1.0)).ceil();
    (height as u32, (margin + strip) as u32, icon_px as u32)
}

/// The dock's source with its sizes written into the marked lines.
pub fn with_dock_sizes(source: &str, icon: u32, magnification: f64) -> Result<String, String> {
    let (height, reserve, px) = dock_sizes(icon, magnification);
    let mut out = String::with_capacity(source.len());
    let mut seen = [false; 3];
    for line in source.split_inclusive('\n') {
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let body = line.trim_start();
        let rewritten = if line.contains(DOCK_HEIGHT) && body.starts_with("size:") {
            seen[0] = true;
            format!("{indent}{:<40}{DOCK_HEIGHT}\n", format!("size: full, {height}"))
        } else if line.contains(DOCK_RESERVE) && body.starts_with("reserve:") {
            seen[1] = true;
            let tail = body.split_once(" while ").map_or(String::new(), |(_, w)| {
                format!(" while {}", w.split("//").next().unwrap_or("").trim())
            });
            format!("{indent}{:<40}{DOCK_RESERVE}\n", format!("reserve: {reserve}{tail}"))
        } else if line.contains(DOCK_ICON) && body.contains("image ") {
            seen[2] = true;
            let (head, rest) = body.split_once("image ").expect("checked");
            let after = rest.find(['}', ';']).map_or("", |i| &rest[i..]);
            let after = after.split("//").next().unwrap_or("").trim_end();
            format!("{indent}{:<59} {DOCK_ICON}\n", format!("{head}image {px}, {px}{after}"))
        } else {
            out.push_str(line);
            continue;
        };
        out.push_str(&rewritten);
    }
    if seen != [true; 3] {
        return Err(format!(
            "the dock scene must mark its surface `size:` ({DOCK_HEIGHT}), `reserve:` ({DOCK_RESERVE}) and its icons' `image` ({DOCK_ICON})"
        ));
    }
    Ok(out)
}

/// Copies `scenes/dock` and `scenes/lib` into `dir` with the sizes written
/// into dock.scn, and returns its path.
pub fn prepare_dock(scenes: &Path, dir: &Path, icon: u32, magnification: f64) -> Result<PathBuf, String> {
    let from = scenes.join("dock/dock.scn");
    let source = fs::read_to_string(&from).map_err(|e| format!("reading {}: {e}", from.display()))?;
    let scene = with_dock_sizes(&source, icon, magnification)?;
    let _ = fs::remove_dir_all(dir);
    for part in ["dock", "lib"] {
        copy_dir(&scenes.join(part), &dir.join(part))
            .map_err(|e| format!("copying {part}/ to {}: {e}", dir.display()))?;
    }
    let path = dir.join("dock/dock.scn");
    fs::write(&path, scene).map_err(|e| format!("writing {}: {e}", path.display()))?;
    Ok(path)
}

/// Sets a numeric constant a scene's logic declares as `local NAME = VALUE`
/// (a comment after the value stays). The scene language has no way to hand
/// a number to a `local`, so the settings that are one (the on-screen
/// display's step, the session menu's countdown) go into a copy of the logic.
/// Exactly one such line must be there.
pub fn with_constant(source: &str, name: &str, value: &str) -> Result<String, String> {
    let head = format!("local {name} =");
    let mut out = String::with_capacity(source.len());
    let mut found = 0;
    for line in source.split_inclusive('\n') {
        let body = line.trim_start();
        if let Some(rest) = body.strip_prefix(&head) {
            found += 1;
            let indent = &line[..line.len() - body.len()];
            let rest = rest.trim_start();
            let after = rest.find(char::is_whitespace).map_or("", |i| &rest[i..]);
            out.push_str(&format!("{indent}{head} {value}{after}"));
            if !after.ends_with('\n') && line.ends_with('\n') {
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }
    match found {
        1 => Ok(out),
        0 => Err(format!("no line `{head} …` to set")),
        n => Err(format!("{n} lines `{head} …`, one expected")),
    }
}

/// The player's lines that take what the settings say: the model of the
/// spectrum's bands (its `max` is how many the service makes), and the two
/// lines that ask for the spectrum at all (its permission and its service).
pub const PLAYER_BANDS: &str = "// @player-bands";
pub const PLAYER_SPECTRUM: &str = "// @player-spectrum";

/// The player's source with `[player] bands` and `spectrum` written in: the
/// bands' model holds `bands`; with the spectrum off the service is not
/// declared and its permission not asked for, so the scene never listens.
pub fn with_player(source: &str, bands: u32, spectrum: bool) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let (mut model, mut permission, mut service) = (false, false, false);
    for line in source.split_inclusive('\n') {
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let body = line.trim_start();
        let end = if line.ends_with('\n') { "\n" } else { "" };
        // A comment that names the marks (the scene's header) is no line of them.
        if body.starts_with("//") {
            out.push_str(line);
        } else if line.contains(PLAYER_BANDS) {
            let rest = body
                .strip_prefix("model bars max ")
                .ok_or_else(|| format!("a line marked {PLAYER_BANDS} is not `model bars max N …`"))?;
            let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            model = true;
            out.push_str(&format!("{indent}model bars max {bands}{after}"));
            if !after.ends_with('\n') {
                out.push_str(end);
            }
        } else if line.contains(PLAYER_SPECTRUM) && body.starts_with("permissions") {
            permission = true;
            if spectrum {
                out.push_str(line);
            } else {
                let cut = line.replace(", \"audio.spectrum\"", "");
                if cut == line {
                    return Err(format!(
                        "the permissions marked {PLAYER_SPECTRUM} do not name \"audio.spectrum\""
                    ));
                }
                out.push_str(&cut);
            }
        } else if line.contains(PLAYER_SPECTRUM) && body.starts_with("service audio.spectrum") {
            service = true;
            if spectrum {
                out.push_str(line);
            } else {
                out.push_str(&format!("{indent}// [player] spectrum = false: not asked for. {body}"));
            }
        } else {
            out.push_str(line);
        }
    }
    match (model, permission, service) {
        (true, true, true) => Ok(out),
        _ => Err(format!(
            "the player scene must mark its bands' model with {PLAYER_BANDS}, and its spectrum's permission and service with {PLAYER_SPECTRUM}"
        )),
    }
}

/// What the settings put into the overlays: the on-screen display's step,
/// in per cent, the session menu's countdown, in seconds, and the player's
/// bands and whether it has the spectrum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tuning {
    pub osd_step: u32,
    pub countdown: u32,
    pub player_bands: u32,
    pub player_spectrum: bool,
}

impl Tuning {
    /// The values the scenes have of themselves.
    pub const SCENES: Tuning = Tuning {
        osd_step: 5,
        countdown: 10,
        player_bands: 24,
        player_spectrum: true,
    };
}

/// Copies `lib/`, `osd/`, `session/` and `player/` of `scenes` into `dir`
/// (replacing what was there) with the tuning written into them, and returns
/// `dir`: the scenes are at `dir/osd/osd.scn`, `dir/session/session.scn` and
/// `dir/player/player.scn`.
pub fn prepare_tuned(scenes: &Path, dir: &Path, tuning: Tuning) -> Result<PathBuf, String> {
    let _ = fs::remove_dir_all(dir);
    for part in ["lib", "osd", "session", "player"] {
        copy_dir(&scenes.join(part), &dir.join(part))
            .map_err(|e| format!("copying {part}/ to {}: {e}", dir.display()))?;
    }
    let step = format!("{}", f64::from(tuning.osd_step) / 100.0);
    for (file, name, value) in [
        ("osd/osd.luau", "STEP", step),
        ("session/session.luau", "COUNTDOWN", tuning.countdown.to_string()),
    ] {
        let path = dir.join(file);
        let source = fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        let tuned = with_constant(&source, name, &value).map_err(|e| format!("{file}: {e}"))?;
        fs::write(&path, tuned).map_err(|e| format!("writing {}: {e}", path.display()))?;
    }
    let path = dir.join("player/player.scn");
    let source = fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let tuned = with_player(&source, tuning.player_bands, tuning.player_spectrum)
        .map_err(|e| format!("player/player.scn: {e}"))?;
    fs::write(&path, tuned).map_err(|e| format!("writing {}: {e}", path.display()))?;
    Ok(dir.to_path_buf())
}

/// Whether a scene file declares a fact or a live text (`kind` is `fact`
/// or `text`) by that name, in its own file (not in what it includes): a
/// feed a look's part may ask for by declaring it, such as a panel's
/// `text wm.windows`. A scene that cannot be read declares nothing.
pub fn declares(scene: &Path, kind: &str, name: &str) -> bool {
    fs::read_to_string(scene).is_ok_and(|t| declares_text(&t, kind, name))
}

/// Whether a scene's text declares that name (as [`declares`]).
pub fn declares_in(text: &str, kind: &str, name: &str) -> bool {
    declares_text(text, kind, name)
}

fn declares_text(text: &str, kind: &str, name: &str) -> bool {
    text.lines().any(|line| {
        let line = line.split("//").next().unwrap_or("").trim_start();
        line.strip_prefix(kind)
            .and_then(|r| r.strip_prefix(' '))
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix(name))
            .is_some_and(|r| r.is_empty() || r.starts_with([' ', '=', ':', '\t']))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: &str = "scene Bar {\n    surface {\n        size: full, 40              // @bar-height\n        anchor: bar_edge\n        reserve: 40                 // @bar-height\n    }\n}\n";

    #[test]
    fn the_height_goes_into_both_lines() {
        let out = with_height(BAR, 52).unwrap();
        assert!(out.contains("        size: full, 52"));
        assert!(out.contains("        reserve: 52"));
        assert!(out.contains("anchor: bar_edge"));
        assert_eq!(out.matches(MARK).count(), 2);
        // Writing it again gives the same.
        assert_eq!(with_height(&out, 52).unwrap(), out);
    }

    #[test]
    fn a_scene_without_the_marks_is_refused() {
        assert!(with_height("scene Bar { surface { size: full, 40 } }", 40).is_err());
        // A `size:` line alone is not enough: the room is the `reserve:`.
        let size_only = "scene Bar {\n    surface {\n        size: full, 40  // @bar-height\n    }\n}\n";
        assert!(with_height(size_only, 40).is_err());
    }

    /// A bar whose surface is the whole monitor marks only its `reserve:`
    /// (the shell's own): the room goes there, and nothing else is touched.
    #[test]
    fn a_whole_monitor_bar_marks_only_its_reserve() {
        let bar = "scene Bar {\n    surface {\n        size: full, full\n        reserve: 46                 // @bar-height\n    }\n}\n";
        let out = with_height(bar, 52).unwrap();
        assert!(out.contains("        size: full, full\n"));
        assert!(out.contains("        reserve: 52"));
        assert_eq!(out.matches(MARK).count(), 1);
        // The shell's own bar is one.
        let real = include_str!("../../bar/bar.scn");
        let out = with_height(real, 60).unwrap();
        assert_eq!(out.matches(MARK).count(), 1, "the bar marks its reserve only");
        assert!(out.contains("reserve: 60"));
    }

    #[test]
    fn the_copy_keeps_the_layout_of_the_source() {
        let src = tempfile::tempdir().unwrap();
        fs::create_dir_all(src.path().join("bar/logic")).unwrap();
        fs::create_dir_all(src.path().join("lib")).unwrap();
        fs::write(src.path().join("bar/bar.scn"), BAR).unwrap();
        fs::write(src.path().join("bar/logic/clock.luau"), "-- clock").unwrap();
        fs::write(src.path().join("lib/tokens.scn"), "library Tokens {}").unwrap();
        let out = tempfile::tempdir().unwrap();
        let dir = out.path().join("scenes");
        let path = prepare_bar(src.path(), &dir, 60).unwrap();
        assert_eq!(path, dir.join("bar/bar.scn"));
        assert!(fs::read_to_string(&path).unwrap().contains("reserve: 60"));
        assert!(dir.join("bar/logic/clock.luau").is_file());
        assert!(dir.join("lib/tokens.scn").is_file());
        // Again, with another height: replaced, not added to.
        prepare_bar(src.path(), &dir, 44).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("reserve: 44"));
    }

    const DOCK: &str = "scene Dock {\n    surface {\n        size: full, 120                         // @dock-height\n        reserve: 80 while hide_never            // @dock-reserve\n    }\n    model items max 48 { name: text; icon: image 77, 77; kind: number }   // @dock-icon\n}\n";

    #[test]
    fn the_dock_sizes_go_into_its_lines() {
        assert_eq!(dock_sizes(48, 1.6), (8 + 48 + 16 + 4 + 29 + 12, 8 + 48 + 16 + 4, 77));
        assert_eq!(dock_sizes(48, 1.0).2, 48);
        // The defaults (44 px at 1.4): the numbers dock.scn carries itself.
        assert_eq!(dock_sizes(44, 1.4), (100, 70, 62));
        let out = with_dock_sizes(DOCK, 64, 2.0).unwrap();
        let (h, r, px) = dock_sizes(64, 2.0);
        assert!(out.contains(&format!("        size: full, {h} ")), "{out}");
        assert!(
            out.contains(&format!("        reserve: {r} while hide_never ")),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                "    model items max 48 {{ name: text; icon: image {px}, {px}; kind: number }} "
            )),
            "{out}"
        );
        assert_eq!(with_dock_sizes(&out, 64, 2.0).unwrap(), out, "written again, the same");
        assert!(with_dock_sizes("scene Dock { }", 48, 1.6).is_err());
        // The scene itself has the marks.
        let real = include_str!("../../dock/dock.scn");
        assert!(with_dock_sizes(real, 48, 1.6).is_ok());
    }

    #[test]
    fn a_constant_of_the_logic_is_set_and_keeps_its_comment() {
        let src = "-- a\nlocal STEP = 0.05\nlocal COUNTDOWN = 10 -- seconds before it goes ahead\nlocal seq = 0\n";
        assert_eq!(
            with_constant(src, "COUNTDOWN", "25").unwrap(),
            "-- a\nlocal STEP = 0.05\nlocal COUNTDOWN = 25 -- seconds before it goes ahead\nlocal seq = 0\n"
        );
        assert!(
            with_constant(src, "STEP", "0.1")
                .unwrap()
                .contains("local STEP = 0.1\n")
        );
        // At the end of a file with no newline, and indented.
        assert_eq!(with_constant("  local X = 1", "X", "2").unwrap(), "  local X = 2");
        assert!(with_constant(src, "MISSING", "1").is_err());
        assert!(with_constant("local X = 1\nlocal X = 2\n", "X", "3").is_err());
        // Writing it again gives the same.
        let once = with_constant(src, "COUNTDOWN", "25").unwrap();
        assert_eq!(with_constant(&once, "COUNTDOWN", "25").unwrap(), once);
    }

    #[test]
    fn the_tuned_scenes_are_copies_with_the_values_written() {
        let src = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("lib/tokens.scn", "library Tokens {}"),
            ("osd/osd.scn", "scene Osd {}"),
            ("osd/osd.luau", "local STEP = 0.05\nlocal x = STEP\n"),
            ("session/session.scn", "scene Session {}"),
            ("session/session.luau", "local COUNTDOWN = 10 -- s\n"),
            ("player/player.scn", PLAYER),
            ("player/player.luau", "-- logic"),
        ] {
            fs::create_dir_all(src.path().join(path).parent().unwrap()).unwrap();
            fs::write(src.path().join(path), text).unwrap();
        }
        let out = tempfile::tempdir().unwrap();
        let dir = out.path().join("tuned");
        let tuning = Tuning {
            osd_step: 10,
            countdown: 30,
            player_bands: 32,
            player_spectrum: true,
        };
        assert_eq!(prepare_tuned(src.path(), &dir, tuning).unwrap(), dir);
        assert!(
            fs::read_to_string(dir.join("player/player.scn"))
                .unwrap()
                .contains("model bars max 32 { level: number }")
        );
        assert!(dir.join("player/player.luau").is_file());
        assert_eq!(
            fs::read_to_string(dir.join("osd/osd.luau")).unwrap(),
            "local STEP = 0.1\nlocal x = STEP\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("session/session.luau")).unwrap(),
            "local COUNTDOWN = 30 -- s\n"
        );
        assert!(dir.join("lib/tokens.scn").is_file() && dir.join("osd/osd.scn").is_file());
        // The source is not touched.
        assert!(
            fs::read_to_string(src.path().join("osd/osd.luau"))
                .unwrap()
                .contains("0.05")
        );
        // A scene whose logic has lost its constant is an error, not a silent default.
        fs::write(src.path().join("osd/osd.luau"), "local x = 1\n").unwrap();
        assert!(
            prepare_tuned(src.path(), &dir, tuning)
                .unwrap_err()
                .contains("osd/osd.luau")
        );
    }

    const PLAYER: &str = "// The lines marked `// @player-bands` and `// @player-spectrum` …\nscene Player {\n    permissions { services: \"media\", \"audio.spectrum\" }   // @player-spectrum\n    model bars max 24 { level: number }   // @player-bands\n    service audio.spectrum as sp { bands: bars }   // @player-spectrum\n}\n";

    #[test]
    fn the_players_bands_and_spectrum_are_written_into_its_lines() {
        let out = with_player(PLAYER, 40, true).unwrap();
        assert!(out.contains("    model bars max 40 { level: number }   // @player-bands\n"));
        assert!(out.contains("services: \"media\", \"audio.spectrum\""));
        assert!(out.contains("\n    service audio.spectrum as sp"));
        // Off: the scene neither asks for the permission nor declares the service.
        let off = with_player(PLAYER, 24, false).unwrap();
        assert!(off.contains("permissions { services: \"media\" }"));
        assert!(!off.contains("\"audio.spectrum\""));
        assert!(off.contains("    // [player] spectrum = false: not asked for. service audio.spectrum"));
        assert!(
            !off.lines()
                .any(|l| l.trim_start().starts_with("service audio.spectrum"))
        );
        // Writing it again gives the same.
        assert_eq!(with_player(&out, 40, true).unwrap(), out);
        // A scene that lost a mark is refused.
        assert!(with_player("scene Player {}\n", 24, true).is_err());
        assert!(with_player(&PLAYER.replace("@player-bands", "x"), 24, true).is_err());
    }

    #[test]
    fn the_scenes_have_the_values_the_settings_default_to() {
        // If a scene's constant moves, this is where it is noticed: the
        // tuning writes the settings' value over it, and the settings'
        // defaults are documented as the scene's own.
        let osd = include_str!("../../osd/osd.luau");
        let session = include_str!("../../session/session.luau");
        assert_eq!(with_constant(osd, "STEP", "0.05").unwrap(), osd);
        assert_eq!(with_constant(session, "COUNTDOWN", "10").unwrap(), session);
        assert_eq!(Tuning::SCENES.osd_step, 5);
        assert_eq!(Tuning::SCENES.countdown, 10);
        // The player as it is written: 24 bands and the spectrum asked for.
        let player = include_str!("../../player/player.scn");
        assert_eq!(with_player(player, 24, true).unwrap(), player);
        assert!(player.contains("model bars max 24 {"));
        assert_eq!(
            (Tuning::SCENES.player_bands, Tuning::SCENES.player_spectrum),
            (24, true)
        );
    }

    #[test]
    fn a_declared_feed_is_found_in_the_scene_itself() {
        let scene =
            "scene P {\n    text wm.windows = \"[]\"\n    fact opt.pager = true\n    // text wm.hidden = \"\"\n}\n";
        assert!(declares_text(scene, "text", "wm.windows"));
        assert!(declares_text(scene, "fact", "opt.pager"));
        assert!(!declares_text(scene, "fact", "wm.windows"), "a text, not a fact");
        assert!(!declares_text(scene, "text", "wm.window"), "the whole name");
        assert!(!declares_text(scene, "text", "wm.hidden"), "not in a comment");
        assert!(!declares_text("text wm.windows_x = \"\"", "text", "wm.windows"));
        assert!(declares_text("text wm.windows", "text", "wm.windows"));
        assert!(!declares(Path::new("/nonexistent/scene.scn"), "text", "wm.windows"));
    }
}
