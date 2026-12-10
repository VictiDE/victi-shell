//! Which look's face the login screen shows: the administrator's choice,
//! never a user's (victi-session's docs/looks.md, "Faces").
//!
//! A person's "apply" never reaches the login screen: their looks are in
//! their home, the login screen runs as greetd's `greeter` user and reads
//! only the system's looks (`/usr/share/victi/looks`, or
//! `$VICTI_LOOKS_SYSTEM`), and only when the administrator has chosen one:
//!
//! ```text
//! victi-look install FILE --system           # as root: into /usr/share/victi/looks
//! victi-greeter-session set-face ID          # as root: checks it, writes /etc/victi/greeter-face.toml
//! victi-greeter-session set-face none        # back to the login screen's own face
//! ```
//!
//! `set-face` checks the face as `victi-look verify` does and writes its
//! look's id and the hash of its files into `greeter-face.toml` (root's
//! folder, which nobody else can write). The login screen checks the face
//! again when it starts and shows it only if its files are still the ones
//! chosen; anything else gives its own face, said in the journal. Nothing
//! runs as root but this check and the write.
//!
//! Compiled into `victi-greeter` and `victi-greeter-session`.

use std::path::{Path, PathBuf};

use victi_config::look::{self, face as lf, manifest::FaceOf};

/// The choice's file, in the system's settings folder (`/etc/victi`).
pub const FILE: &str = "greeter-face.toml";

/// The administrator's choice: a system look's id and its face's hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub look: String,
    pub hash: String,
}

/// The choice in `config_dir`, if there is one.
pub fn read(config_dir: &Path) -> Result<Option<Choice>, String> {
    let path = config_dir.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        look: String,
        hash: String,
    }
    let f: File = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if !look::manifest::valid_id(&f.look) || f.hash.len() != 64 || !f.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}: not a look's id and a hash", path.display()));
    }
    Ok(Some(Choice {
        look: f.look,
        hash: f.hash,
    }))
}

/// A look of the system's, never a user's.
pub fn find_system(id: &str) -> Result<look::Look, String> {
    if !look::manifest::valid_id(id) {
        return Err(format!("\"{id}\" is not a look id"));
    }
    for dir in look::system_dirs() {
        let d = dir.join(id);
        if d.join("look.toml").is_file() {
            return look::Look::load(&d, look::Origin::System);
        }
    }
    Err(format!(
        "no look \"{id}\" among the system's ({}); install it with `victi-look install FILE --system`",
        look::system_dirs()
            .iter()
            .map(|d| d.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// Who must own a face the login screen shows: root (uid 0). A debug
/// build (the tests') may name another with `VICTI_TEST_LOOKS_OWNER`.
pub fn owner() -> u32 {
    #[cfg(debug_assertions)]
    if let Some(uid) = std::env::var("VICTI_TEST_LOOKS_OWNER")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return uid;
    }
    0
}

/// The login screen's face of a system look, checked: its folder, its
/// scene's path in the look, the check, and the look. The look's folder
/// and the face's files must be root's and writable by nobody else, with
/// no link (victi-config's `look::face::check_owned`): a face anyone else
/// could change is never shown before anyone has logged in.
pub fn checked(id: &str) -> Result<(PathBuf, String, lf::Checked, look::Look), String> {
    let l = find_system(id)?;
    let (rel, how) = l
        .manifest
        .face_of(FaceOf::Greeter)
        .ok_or_else(|| format!("the look \"{id}\" has no face for the login screen ([greeter] face)"))?;
    let rel = rel.to_owned();
    let dir = l.dir.clone().ok_or("VictiDE's own look has no face of its own")?;
    lf::check_owned(&dir, &rel, owner())?;
    let c = lf::check_declared(&dir, &rel, how)?;
    Ok((dir, rel, c, l))
}

/// `set-face ID`: checks the system look's face and writes the choice;
/// `set-face none`: removes it. Says what it did (`victi-greeter-session`'s;
/// not the login screen's).
#[cfg_attr(not(test), allow(dead_code))]
pub fn set(config_dir: &Path, id: &str) -> Result<String, String> {
    let path = config_dir.join(FILE);
    if id == "none" {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(format!(
                "the login screen shows its own face ({} removed)",
                path.display()
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("the login screen shows its own face".into()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        };
    }
    let (_, rel, c, l) = checked(id)?;
    let text = format!(
        "# The look whose face the login screen shows, and the hash of the face's\n# files when the administrator chose it (`victi-greeter-session set-face`).\nlook = \"{id}\"\nhash = \"{}\"\n",
        c.hash
    );
    let tmp = config_dir.join(format!(".{FILE}.{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644));
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })?;
    Ok(format!(
        "the login screen shows the face of {} ({rel}, {} files), from its next start",
        l.manifest.look.name,
        c.files.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const FACE: &str = "language 0.9\nscene F {\n    surface { size: full, full }\n    fact ow = 0\n    fact oh = 0\n    box { from: 0, 0; size: ow, oh; color: #102030 }\n}\n";

    #[test]
    #[cfg_attr(
        not(debug_assertions),
        ignore = "VICTI_TEST_LOOKS_OWNER is a debug build's: a release build wants root's files"
    )]
    fn only_a_system_look_that_passes_is_chosen() {
        let t = tempfile::tempdir().unwrap();
        let sys = t.path().join("sys");
        let etc = t.path().join("etc");
        std::fs::create_dir_all(&etc).unwrap();
        // SAFETY: this test alone reads these variables in this process.
        unsafe { std::env::set_var("VICTI_LOOKS_SYSTEM", &sys) };
        // The files are this test's user's, not root's: who must own them.
        // SAFETY: getuid cannot fail.
        let me = unsafe { libc::getuid() };
        unsafe { std::env::set_var("VICTI_TEST_LOOKS_OWNER", me.to_string()) };
        let manifest = "[look]\nid = \"night\"\nname = \"Night\"\nversion = \"1.0.0\"\nkind = \"style\"\n[greeter]\nface = \"face/greeter.scn\"\n";
        assert!(set(&etc, "night").unwrap_err().contains("no look"));
        write(&sys.join("night"), "look.toml", manifest);
        write(&sys.join("night"), "face/greeter.scn", FACE);
        let said = set(&etc, "night").unwrap();
        assert!(said.contains("Night"), "{said}");
        let c = read(&etc).unwrap().unwrap();
        assert_eq!(c.look, "night");
        assert_eq!(c.hash, checked("night").unwrap().2.hash);
        // A face others can write, or of another owner, is never the system's.
        use std::os::unix::fs::PermissionsExt;
        let face = sys.join("night/face/greeter.scn");
        std::fs::set_permissions(&face, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(checked("night").unwrap_err().contains("writable by others"));
        std::fs::set_permissions(&face, std::fs::Permissions::from_mode(0o644)).unwrap();
        if me != 0 {
            // SAFETY: as above.
            unsafe { std::env::set_var("VICTI_TEST_LOOKS_OWNER", "0") };
            assert!(checked("night").unwrap_err().contains("owned by uid"));
            unsafe { std::env::set_var("VICTI_TEST_LOOKS_OWNER", me.to_string()) };
        }
        // One that does not pass is not chosen, and the choice stays.
        write(
            &sys.join("night"),
            "face/greeter.scn",
            &FACE.replace("fact oh = 0", "service clock as c { }"),
        );
        assert!(set(&etc, "night").unwrap_err().contains("service"));
        assert_eq!(read(&etc).unwrap().unwrap(), c);
        set(&etc, "none").unwrap();
        assert_eq!(read(&etc).unwrap(), None);
        // A file that is not a choice is said, not taken.
        std::fs::write(etc.join(FILE), "look = \"../x\"\nhash = \"00\"\n").unwrap();
        assert!(read(&etc).is_err());
    }
}
