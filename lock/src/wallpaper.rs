//! The wallpaper the lock shows: the one the session published for the
//! login screen and the lock (`greeter/src/published.rs`), read from the
//! session's own copy (`$XDG_STATE_HOME/victi-shell/login-screen/UID/`), so
//! the lock shows it also where no login screen is installed. Nothing there
//! (the shell's own gradient, or `[wallpaper] login_screen = false`): the
//! lock's own backdrop. Read at each lock, with the same checks the login
//! screen makes.

use std::path::{Path, PathBuf};

use crate::published::{self, Fit, Wall};

/// Where the session publishes for its own lock.
pub fn own_root() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(".local/state"))
        })
        .map(|d| d.join("victi-shell/login-screen"))
}

/// One value for the scene: (a text, not a fact; its name; its value).
pub type Value = (bool, &'static str, String);

/// What the scene is told (`wall.kind`, `wall.file`, `wall.r/g/b`,
/// `wall.contain`) for what is published under `root` for `uid`; the scene
/// at `scene` says where VictiDE's own wallpapers are.
pub fn values(root: Option<&Path>, uid: u32, scene: &Path) -> Vec<Value> {
    let found = match root.map(|r| published::read(r, uid)) {
        Some(Ok(Some(f))) => Some((f, root.unwrap().join(uid.to_string()).join(published::PICTURE))),
        Some(Err(e)) => {
            eprintln!("victi-lock: the published wallpaper is not taken: {e}");
            None
        }
        _ => None,
    };
    let (kind, file, rgb, contain) = match found {
        None => ("none", String::new(), [0, 0, 0], false),
        Some((f, picture)) => match f.wall {
            Wall::Color(rgb) => ("color", String::new(), rgb, false),
            Wall::Picture { fit, background } => (
                "picture",
                picture.to_string_lossy().into_owned(),
                background,
                fit == Fit::Contain,
            ),
            Wall::Builtin { name, fit, background } => {
                match published::builtin_file(&name, &published::builtin_dirs(scene)) {
                    Some(p) => (
                        "picture",
                        p.to_string_lossy().into_owned(),
                        background,
                        fit == Fit::Contain,
                    ),
                    None => ("none", String::new(), [0, 0, 0], false),
                }
            }
        },
    };
    let mut v = vec![
        (false, "wall.kind", kind.to_owned()),
        (true, "wall.file", file),
        (false, "wall.contain", contain.to_string()),
    ];
    for (name, c) in ["wall.r", "wall.g", "wall.b"].into_iter().zip(rgb) {
        v.push((false, name, format!("{:.4}", f64::from(c) / 255.0)));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_shows_what_the_session_published() {
        let root = tempfile::tempdir().unwrap();
        // SAFETY: getuid cannot fail.
        let uid = unsafe { libc::getuid() };
        let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("lock.scn");
        let get = |v: &[Value], name: &str| v.iter().find(|x| x.1 == name).unwrap().2.clone();
        let v = values(Some(root.path()), uid, &scene);
        assert_eq!(get(&v, "wall.kind"), "none");
        assert_eq!(get(&values(None, uid, &scene), "wall.kind"), "none");
        published::publish(
            root.path(),
            uid,
            &Wall::Builtin {
                name: "victi-light".into(),
                fit: Fit::Contain,
                background: [255, 0, 0],
            },
            None,
        )
        .unwrap();
        let v = values(Some(root.path()), uid, &scene);
        assert_eq!(get(&v, "wall.kind"), "picture");
        assert!(get(&v, "wall.file").ends_with("wallpapers/victi-light.png"));
        assert_eq!(
            (get(&v, "wall.contain").as_str(), get(&v, "wall.r").as_str()),
            ("true", "1.0000")
        );
        published::publish(root.path(), uid, &Wall::Color([0, 0, 255]), None).unwrap();
        let v = values(Some(root.path()), uid, &scene);
        assert_eq!(
            (get(&v, "wall.kind").as_str(), get(&v, "wall.b").as_str()),
            ("color", "1.0000")
        );
        // Not the user's own: nothing.
        let v = values(Some(root.path()), uid + 1, &scene);
        assert_eq!(get(&v, "wall.kind"), "none");
    }
}
