//! Folders of this user's alone, for sockets and state.
//!
//! - `$XDG_RUNTIME_DIR` is used only if it is an absolute folder of this
//!   user's that nobody else may enter (mode 0700, as logind makes it).
//! - A folder of the supervisor's own is made there, 0700; one there already
//!   must be a folder (not a link) of this user's that nobody else may enter.
//! - Without a runtime directory to trust, a new folder is made in `/tmp`
//!   (`/tmp/NAME-UID-XXXXXX`, created as new, 0700, never through a link);
//!   sockets that others find by name are not made at all.
//!
//! A fallback to a fixed name in `/tmp` would let another local user make it
//! first: plant sockets, or links the program writes through. The lock
//! compiles this file in too (`lock/src/control.rs`).

use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// This process's user.
fn me() -> u32 {
    // SAFETY: geteuid cannot fail and touches nothing.
    unsafe { libc::geteuid() }
}

/// `$XDG_RUNTIME_DIR`, if it may be trusted; else why not.
pub fn runtime_dir() -> Result<PathBuf, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_owned())?;
    if !dir.is_absolute() {
        return Err(format!("XDG_RUNTIME_DIR ({}) is not an absolute path", dir.display()));
    }
    let m = std::fs::metadata(&dir).map_err(|e| format!("XDG_RUNTIME_DIR ({}): {e}", dir.display()))?;
    private(&m, me()).map_err(|why| format!("XDG_RUNTIME_DIR ({}) {why}", dir.display()))?;
    Ok(dir)
}

/// Whether a folder's metadata says it is `uid`'s alone; else why not.
fn private(m: &std::fs::Metadata, uid: u32) -> Result<(), String> {
    if m.file_type().is_symlink() || !m.is_dir() {
        return Err("is not a folder".into());
    }
    if m.uid() != uid {
        return Err("belongs to another user".into());
    }
    if m.mode() & 0o077 != 0 {
        return Err(format!("is open to others (mode {:o})", m.mode() & 0o777));
    }
    Ok(())
}

/// That `dir` is a folder (not a link) of this user's that nobody else may enter.
pub fn check_private(dir: &Path) -> io::Result<()> {
    let m = std::fs::symlink_metadata(dir)?;
    private(&m, me()).map_err(|why| io::Error::other(format!("{} {why}", dir.display())))
}

/// `dir`, made 0700 if it is not there; there already, it must be private.
fn private_dir_at(dir: &Path) -> io::Result<PathBuf> {
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    check_private(dir)?;
    Ok(dir.to_path_buf())
}

/// A new folder `PARENT/PREFIX-XXXXXX` (as `mkdtemp`): made as new, 0700, so
/// nothing that was there first (a folder or a link someone planted) is used.
pub fn new_private_dir(parent: &Path, prefix: &str) -> io::Result<PathBuf> {
    use std::hash::{BuildHasher, Hasher};
    for _ in 0..64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        let suffix: String = format!("{:016x}", h.finish()).chars().take(6).collect();
        let dir = parent.join(format!("{prefix}-{suffix}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                check_private(&dir)?;
                return Ok(dir);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(format!(
        "no new folder {prefix}-XXXXXX could be made in {}",
        parent.display()
    )))
}

/// A folder of this program's own: `$XDG_RUNTIME_DIR/NAME` (made 0700, or
/// checked to be private), else a new `/tmp/PREFIX-UID-XXXXXX`. The second
/// element says why the runtime directory was not used.
pub fn own_dir(name: &str, prefix: &str) -> io::Result<(PathBuf, Option<String>)> {
    match runtime_dir() {
        Ok(run) => Ok((private_dir_at(&run.join(name))?, None)),
        Err(why) => {
            let dir = new_private_dir(Path::new("/tmp"), &format!("{prefix}-{}", me()))?;
            Ok((dir, Some(why)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_a_folder_of_ones_own_closed_to_others_is_private() {
        let base = tempfile::tempdir().unwrap();
        let d = base.path().join("d");
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        check_private(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_private(&d).is_err());
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A link to a private folder is not that folder.
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&d, &link).unwrap();
        assert!(check_private(&link).is_err());
        // Another user's: refused by owner (checked on the metadata).
        let m = std::fs::symlink_metadata(&d).unwrap();
        assert!(private(&m, me().wrapping_add(1)).unwrap_err().contains("another user"));
    }

    #[test]
    fn a_planted_folder_or_link_is_not_taken() {
        let base = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        // A link where the own folder goes: refused, the target untouched.
        std::os::unix::fs::symlink(elsewhere.path(), base.path().join("planted")).unwrap();
        assert!(private_dir_at(&base.path().join("planted")).is_err());
        // An open folder there already: refused.
        let open = base.path().join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(private_dir_at(&open).is_err());
        // Made new: 0700.
        let made = private_dir_at(&base.path().join("mine")).unwrap();
        assert_eq!(std::fs::metadata(&made).unwrap().mode() & 0o777, 0o700);
    }

    #[test]
    fn new_folders_are_new_and_closed() {
        let base = tempfile::tempdir().unwrap();
        let a = new_private_dir(base.path(), "x-1").unwrap();
        let b = new_private_dir(base.path(), "x-1").unwrap();
        assert_ne!(a, b);
        for d in [&a, &b] {
            assert!(d.file_name().unwrap().to_str().unwrap().starts_with("x-1-"));
            assert_eq!(std::fs::metadata(d).unwrap().mode() & 0o777, 0o700);
        }
    }
}
