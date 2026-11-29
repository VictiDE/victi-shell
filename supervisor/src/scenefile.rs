//! The bar's surface takes its height as a plain number (the scene language
//! has no names in `surface { size: …; reserve: … }`). So the supervisor
//! runs a copy of the bar with the configured height written into the two
//! lines bar/bar.scn marks `// @bar-height`.
//!
//! The copy is `bar/` and `lib/` side by side in a directory of the
//! supervisor's own (under `$XDG_RUNTIME_DIR`), so the bar's imports
//! (`../lib/…`), its parts and its logic resolve as they do in the source.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The marker of the lines that carry the height.
pub const MARK: &str = "// @bar-height";

/// Writes the height into the marked lines of a scene's source.
pub fn with_height(source: &str, height: u32) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let (mut size, mut reserve) = (false, false);
    for line in source.split_inclusive('\n') {
        if !line.contains(MARK) {
            out.push_str(line);
            continue;
        }
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let body = line.trim_start();
        let rewritten = if body.starts_with("size:") {
            size = true;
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
    match (size, reserve) {
        (true, true) => Ok(out),
        _ => Err(format!(
            "the bar scene must mark its `size:` and `reserve:` lines with {MARK}"
        )),
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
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
}
