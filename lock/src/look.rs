//! The lock in the look's colours (victi-session's docs/looks.md, §3): at
//! each lock, the look victi.toml names restyles a private copy of the
//! lock's scene (its `lock/` and `lib/`) through its style alone. The
//! look never replaces the lock; anything that goes wrong here leaves the
//! lock's own scene, so a broken look never stands between a person and
//! their unlock.

use std::path::{Path, PathBuf};

use victi_config::look;

/// The scene to lock with: the look's restyled copy of `base`
/// (`…/lock/lock.scn`), or `base` itself. Errors are said and give `base`.
pub fn scene_for(base: &Path, config_dir: Option<&Path>) -> PathBuf {
    match restyled(base, config_dir) {
        Ok(Some(p)) => p,
        Ok(None) => base.to_owned(),
        Err(e) => {
            eprintln!("victi-lock: the look's style is not used: {e}; the lock's own scene instead");
            base.to_owned()
        }
    }
}

fn restyled(base: &Path, config_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let id = config_dir
        .and_then(|d| victi_config::load_dir::<victi_config::SharedConfig>(d).ok())
        .map(|c| c.look.id)
        .unwrap_or_else(|| look::DEFAULT_ID.to_owned());
    let l = look::find(&id)?;
    if l.manifest.style.is_empty() {
        return Ok(None);
    }
    let root = base
        .parent()
        .and_then(Path::parent)
        .ok_or("the lock's scene is not in a folder of scenes")?;
    let runtime = crate::control::runtime_dir().ok_or("no runtime directory of the user's alone")?;
    let dest = runtime.join(format!("victi-lock-{}", std::process::id())).join("look");
    prepare(root, &dest, &l.manifest.style)?;
    Ok(Some(dest.join("lock/lock.scn")))
}

/// `root`'s `lock/` and `lib/` copied into `dest`, the style written in.
pub fn prepare(root: &Path, dest: &Path, style: &look::manifest::Style) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dest);
    for part in ["lock", "lib"] {
        copy_dir(&root.join(part), &dest.join(part)).map_err(|e| format!("{part}/: {e}"))?;
    }
    look::style::apply_to_tree(dest, style)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if name == "src" || name == "tests" || name == "target" || name == "pam.d" {
            continue;
        }
        if kind.is_dir() {
            copy_dir(&entry.path(), &to.join(&name))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_wears_the_looks_style_and_stays_the_lock() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let classic = look::Look::load(&repo.join("looks/victi-classic"), look::Origin::System).unwrap();
        let t = tempfile::tempdir().unwrap();
        prepare(repo, t.path(), &classic.manifest.style).unwrap();
        let tokens = std::fs::read_to_string(t.path().join("lib/tokens.scn")).unwrap();
        assert!(tokens.contains("let radius_island = 4"));
        let theme = std::fs::read_to_string(t.path().join("lib/theme.scn")).unwrap();
        assert!(theme.contains("let surface_0_dark = #181b20"));
        // The same lock: its scene, its facts, nothing of the look's own.
        assert_eq!(
            std::fs::read_to_string(t.path().join("lock/lock.scn")).unwrap(),
            std::fs::read_to_string(repo.join("lock/lock.scn")).unwrap()
        );
        let scene = pleamar::embed::Scene::load(
            &t.path().join("lock/lock.scn"),
            pleamar::embed::Options {
                reduced_motion: true,
                hot_reload: false,
            },
        );
        assert!(scene.is_ok(), "{:?}", scene.err().map(|e| e.to_string()));
    }

    #[test]
    fn a_look_that_cannot_be_read_leaves_the_locks_own_scene() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("victi.toml"), "[look]\nid = \"no-such-look\"\n").unwrap();
        let base = Path::new("/usr/share/victi/scenes/lock/lock.scn");
        assert_eq!(scene_for(base, Some(t.path())), base);
        std::fs::write(t.path().join("victi.toml"), "[look]\nid = \"victi\"\n").unwrap();
        assert_eq!(scene_for(base, Some(t.path())), base);
    }
}
