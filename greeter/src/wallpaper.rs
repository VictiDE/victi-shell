//! The wallpaper the backdrop shows: the one the person last picked
//! published from their session (`published.rs`), else the login screen's
//! own backdrop. Each person's is read once, checked, and a picture of
//! their own is copied into the greeter's private directory, so the scene
//! reads a file nobody else can change.

use std::{collections::HashMap, path::PathBuf};

use crate::published::{self, Fit, Wall};

/// Where wallpapers come from.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// Where sessions publish (`published::ROOT`); `None`: no wallpapers.
    pub root: Option<PathBuf>,
    /// Where VictiDE's own wallpapers are, in order.
    pub builtin_dirs: Vec<PathBuf>,
    /// The greeter's private directory for copies; `None`: no person's own
    /// picture (`--no-faces`), only VictiDE's and colours.
    pub copies: Option<PathBuf>,
}

/// What the scene is told (`wall`, `wall.file`, `wall.r/g/b`, `wall.contain`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// `none`, `picture` or `color`.
    pub kind: &'static str,
    pub file: String,
    /// The colour, or what is round a contained picture.
    pub rgb: [u8; 3],
    pub contain: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            kind: "none",
            file: String::new(),
            rgb: [0, 0, 0],
            contain: false,
        }
    }
}

pub struct Walls {
    sources: Sources,
    seen: HashMap<u32, Shown>,
}

impl Walls {
    pub fn new(sources: Sources) -> Self {
        Walls {
            sources,
            seen: HashMap::new(),
        }
    }

    /// The wallpaper of uid `uid` (`None`: nobody's, the backdrop).
    pub fn of(&mut self, uid: Option<u32>) -> Shown {
        let Some(uid) = uid else {
            return Shown::default();
        };
        if let Some(s) = self.seen.get(&uid) {
            return s.clone();
        }
        let shown = self.load(uid);
        println!("wallpaper {}", shown.kind);
        self.seen.insert(uid, shown.clone());
        shown
    }

    fn load(&self, uid: u32) -> Shown {
        let Some(root) = &self.sources.root else {
            return Shown::default();
        };
        let found = match published::read(root, uid) {
            Ok(Some(f)) => f,
            Ok(None) => return Shown::default(),
            Err(e) => {
                // Never a name: the uid only.
                eprintln!("victi-greeter: the wallpaper of uid {uid} is not taken: {e}");
                return Shown::default();
            }
        };
        let fitted = |file: PathBuf, fit: Fit, rgb: [u8; 3]| Shown {
            kind: "picture",
            file: file.to_string_lossy().into_owned(),
            rgb,
            contain: fit == Fit::Contain,
        };
        match found.wall {
            Wall::Color(rgb) => Shown {
                kind: "color",
                rgb,
                ..Shown::default()
            },
            Wall::Builtin { name, fit, background } => {
                match published::builtin_file(&name, &self.sources.builtin_dirs) {
                    Some(file) => fitted(file, fit, background),
                    None => Shown::default(),
                }
            }
            Wall::Picture { fit, background } => {
                let (Some(dir), Some(bytes)) = (&self.sources.copies, found.picture) else {
                    return Shown::default();
                };
                let to = dir.join(format!("wall-{uid}.png"));
                match std::fs::write(&to, &bytes) {
                    Ok(()) => fitted(to, fit, background),
                    Err(e) => {
                        eprintln!("victi-greeter: no copy of a wallpaper ({e})");
                        Shown::default()
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid() -> u32 {
        // SAFETY: getuid cannot fail.
        unsafe { libc::getuid() }
    }

    #[test]
    fn a_persons_wallpaper_is_shown_from_a_private_copy() {
        let root = tempfile::tempdir().unwrap();
        let copies = tempfile::tempdir().unwrap();
        let png = {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, 4, 2);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&[200u8; 24]).unwrap();
            out
        };
        let me = uid();
        let wall = Wall::Picture {
            fit: Fit::Contain,
            background: [1, 2, 3],
        };
        published::publish(root.path(), me, &wall, Some(&png)).unwrap();
        let mut walls = Walls::new(Sources {
            root: Some(root.path().to_path_buf()),
            builtin_dirs: vec![],
            copies: Some(copies.path().to_path_buf()),
        });
        assert_eq!(walls.of(None), Shown::default());
        let s = walls.of(Some(me));
        assert_eq!((s.kind, s.rgb, s.contain), ("picture", [1, 2, 3], true));
        assert!(s.file.starts_with(&*copies.path().to_string_lossy()));
        assert_eq!(std::fs::read(&s.file).unwrap(), png);
        // Read once: taken back, it is still what was read.
        published::unpublish(root.path(), me).unwrap();
        assert_eq!(walls.of(Some(me)), s);
        // Nobody else published anything; without copies, no picture of a person's own.
        assert_eq!(walls.of(Some(me + 1)).kind, "none");
        published::publish(root.path(), me, &wall, Some(&png)).unwrap();
        let mut no_copies = Walls::new(Sources {
            root: Some(root.path().to_path_buf()),
            builtin_dirs: vec![],
            copies: None,
        });
        assert_eq!(no_copies.of(Some(me)).kind, "none");
        // A colour, and VictiDE's own by name.
        published::publish(root.path(), me, &Wall::Color([7, 8, 9]), None).unwrap();
        let mut walls = Walls::new(Sources {
            root: Some(root.path().to_path_buf()),
            builtin_dirs: vec![],
            copies: None,
        });
        assert_eq!((walls.of(Some(me)).kind, walls.of(Some(me)).rgb), ("color", [7, 8, 9]));
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wallpapers");
        published::publish(
            root.path(),
            me,
            &Wall::Builtin {
                name: "victi-tide".into(),
                fit: Fit::Cover,
                background: [0, 0, 0],
            },
            None,
        )
        .unwrap();
        let mut walls = Walls::new(Sources {
            root: Some(root.path().to_path_buf()),
            builtin_dirs: published::builtin_dirs(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("greeter.scn"),
            ),
            copies: None,
        });
        let s = walls.of(Some(me));
        assert_eq!(s.kind, "picture");
        assert_eq!(
            std::fs::canonicalize(&s.file).unwrap(),
            std::fs::canonicalize(shipped.join("victi-tide.png")).unwrap()
        );
    }
}
