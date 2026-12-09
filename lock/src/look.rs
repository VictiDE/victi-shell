//! The lock in the look's colours (victi-session's docs/looks.md, §3): the
//! look victi.toml names restyles a private copy of the lock's scene (its
//! `lock/` and `lib/`) through its style alone, when the look is applied
//! (src/face.rs, `prepare`, with the look's face). The look never replaces
//! the lock; anything that goes wrong here leaves the lock's own scene, so
//! a broken look never stands between a person and their unlock.

use std::path::Path;

use victi_config::look;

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
            t.path().join("lock/lock.scn"),
            pleamar::embed::Options {
                reduced_motion: true,
                hot_reload: false,
            },
        );
        assert!(scene.is_ok(), "{:?}", scene.err().map(|e| e.to_string()));
    }

    /// The faces VictiDE ships pass the checks a look's face must pass, and
    /// compile beside the shell's library.
    #[test]
    fn victi_classics_faces_pass_and_load() {
        use victi_config::look::face as lf;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dir = repo.join("looks/victi-classic");
        let classic = look::Look::load(&dir, look::Origin::System).unwrap();
        use victi_config::look::manifest::FaceOf;
        for which in [FaceOf::Lock, FaceOf::Greeter] {
            let (rel, how) = classic.manifest.face_of(which).expect("victi-classic has both faces");
            let t = tempfile::tempdir().unwrap();
            let checked = lf::check_declared(&dir, rel, how).unwrap();
            let p = lf::prepare(&dir, &checked, repo, &classic.manifest.style, t.path()).unwrap();
            let scene = pleamar::embed::Scene::load(
                &p.scene,
                pleamar::embed::Options {
                    reduced_motion: true,
                    hot_reload: false,
                },
            );
            assert!(scene.is_ok(), "{rel}: {:?}", scene.err().map(|e| e.to_string()));
        }
    }

    /// The complete face of victi-session's docs/writing-a-look.md passes
    /// and compiles (skipped without that repository beside this one).
    #[test]
    fn the_face_writing_a_look_shows_passes_and_loads() {
        use victi_config::look::face as lf;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let doc = repo.join("../victi-session/docs/writing-a-look.md");
        let Ok(text) = std::fs::read_to_string(&doc) else {
            eprintln!("skipping: no {}", doc.display());
            return;
        };
        let after = text
            .split("### A complete face")
            .nth(1)
            .expect("the doc's complete face");
        let scene = after
            .split("```text\n")
            .nth(1)
            .and_then(|t| t.split("```").next())
            .unwrap();
        let t = tempfile::tempdir().unwrap();
        let look = t.path().join("dusk");
        std::fs::create_dir_all(look.join("face")).unwrap();
        std::fs::write(look.join("face/lock.scn"), scene).unwrap();
        let checked = lf::check(&look, "face/lock.scn").unwrap();
        let p = lf::prepare(&look, &checked, repo, &Default::default(), &t.path().join("copy")).unwrap();
        let loaded = pleamar::embed::Scene::load(
            &p.scene,
            pleamar::embed::Options {
                reduced_motion: true,
                hot_reload: false,
            },
        );
        assert!(loaded.is_ok(), "{:?}", loaded.err().map(|e| e.to_string()));
    }

    #[test]
    fn a_look_that_cannot_be_read_leaves_the_locks_own_scene() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("victi.toml"), "[look]\nid = \"no-such-look\"\n").unwrap();
        let base = Path::new("/usr/share/victi/scenes/lock/lock.scn");
        let p = crate::face::prepare(base, Some(t.path()));
        assert_eq!(p.scene, base);
        assert!(p.face.is_none());
    }
}
