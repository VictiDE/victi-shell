//! What a person's session publishes for the login screen and the lock:
//! their wallpaper, so the login screen (which runs as greetd's `greeter`
//! user and cannot read anyone's home) shows the same picture as their
//! desktop. One file is shared by the three programs (`#[path]`): the shell's
//! supervisor writes ([`publish`], [`unpublish`]), victi-greeter and the lock
//! read ([`read`]).
//!
//! **Where.** `ROOT/UID/` ([`ROOT`]: `/var/lib/victi-greeter-public`, made by
//! tmpfiles as `3733 root greeter`: anyone may make an entry there, nobody may
//! list it or touch another's entry (sticky), and what is made there belongs
//! to the group `greeter` (setgid)). The session makes its own directory,
//! named after its uid, `0750` (its owner and the greeter only), and writes in
//! it a [`MANIFEST`] (what the wallpaper is) and, for a picture of the
//! person's own, a copy of it made smaller ([`PICTURE`], a PNG that fits
//! [`PUBLISH_BOX`]), never the original. A wallpaper VictiDE ships is
//! published by its name ([`BUILTIN`]) and the reader takes the system's own
//! file; a colour is a colour. The session writes the same into its own state
//! directory too, which is what the lock reads, so the lock shows it also
//! where no login screen is installed. With `[wallpaper] login_screen = false`
//! in shell.toml both are removed.
//!
//! **Trust.** No privileged helper: the session writes as its user, the
//! greeter reads as its own, and what it reads is treated as another
//! person's file ([`read`]): the user's directory is opened without
//! following a link (`O_NOFOLLOW | O_DIRECTORY`) and must be a directory
//! owned by that uid that nobody else may write to; each file is opened
//! inside it without following a link and without blocking (`O_NOFOLLOW |
//! O_NONBLOCK`), and must, by `fstat` of what was opened, be a regular file
//! owned by that uid, with one link (no hard link to someone else's file),
//! writable by nobody else, and small ([`MOST_MANIFEST`], [`MOST_PICTURE`]);
//! the picture must be a PNG of 8 bits a channel, RGB or RGBA, at most
//! [`MOST_SIDE`] a side by its header, before anything decodes it. The
//! greeter then copies the bytes it checked into its private directory and
//! hands only that copy to the scene, whose decoder has its own limits
//! (scaena's `decode.rs`). A user who made another's directory first (its
//! name is a uid anyone can guess) gets nothing shown for that person, and
//! that person's session says so: a nuisance, never another's picture or
//! file.

use std::{
    ffi::CString,
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
    path::Path,
};

/// Where sessions publish for the login screen.
pub const ROOT: &str = "/var/lib/victi-greeter-public";
/// What the wallpaper is: `key=value` lines ([`Wall::to_text`]).
pub const MANIFEST: &str = "wallpaper";
/// The person's own picture, made smaller.
pub const PICTURE: &str = "wallpaper.png";
/// The biggest manifest read.
pub const MOST_MANIFEST: u64 = 4096;
/// The biggest picture read: a 2560 × 1600 photograph as a PNG is some 8 MB.
pub const MOST_PICTURE: u64 = 24 << 20;
/// The longest side of a picture taken.
pub const MOST_SIDE: u32 = 4096;
/// What a published picture is made to fit in, keeping its shape.
pub const PUBLISH_BOX: (u32, u32) = (2560, 1600);
/// The wallpapers VictiDE ships (`share/victi/wallpapers/NAME.png`).
pub const BUILTIN: [&str; 3] = ["victi-tide", "victi-blinds", "victi-light"];

/// How a picture fills the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The whole screen, cut at the sides.
    Cover,
    /// The whole picture, `background` round it.
    Contain,
}

/// What is published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wall {
    /// One of [`BUILTIN`], by name.
    Builtin {
        name: String,
        fit: Fit,
        background: [u8; 3],
    },
    /// The person's own picture: [`PICTURE`] beside the manifest.
    Picture {
        fit: Fit,
        background: [u8; 3],
    },
    Color([u8; 3]),
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

impl Wall {
    /// The manifest's text.
    pub fn to_text(&self) -> String {
        let fit = |f: &Fit| match f {
            Fit::Cover => "cover",
            Fit::Contain => "contain",
        };
        let mut s = String::from("# The wallpaper, for the login screen and the lock (victi-shell)\nversion=1\n");
        match self {
            Wall::Builtin {
                name,
                fit: f,
                background,
            } => {
                s += &format!(
                    "kind=builtin\nname={name}\nfit={}\nbackground={}\n",
                    fit(f),
                    hex(*background)
                );
            }
            Wall::Picture { fit: f, background } => {
                s += &format!("kind=picture\nfit={}\nbackground={}\n", fit(f), hex(*background));
            }
            Wall::Color(c) => s += &format!("kind=color\ncolor={}\n", hex(*c)),
        }
        s
    }

    /// A manifest read back; anything it does not know is refused.
    pub fn parse(text: &str) -> Result<Wall, String> {
        let mut kv = std::collections::BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line.split_once('=').ok_or("a line that is not key=value")?;
            if kv.insert(k.trim(), v.trim()).is_some() {
                return Err(format!("{} twice", k.trim()));
            }
        }
        if kv.get("version") != Some(&"1") {
            return Err("not version 1".into());
        }
        let colour = |k: &str| kv.get(k).and_then(|v| parse_hex(v)).ok_or(format!("no {k}"));
        let fit = || match kv.get("fit").copied() {
            Some("cover") | None => Ok(Fit::Cover),
            Some("contain") => Ok(Fit::Contain),
            Some(other) => Err(format!("fit {other}")),
        };
        let allowed: &[&str] = match kv.get("kind").copied() {
            Some("builtin") => &["version", "kind", "name", "fit", "background"],
            Some("picture") => &["version", "kind", "fit", "background"],
            Some("color") => &["version", "kind", "color"],
            _ => return Err("no known kind".into()),
        };
        if let Some(k) = kv.keys().find(|k| !allowed.contains(k)) {
            return Err(format!("unknown key {k}"));
        }
        Ok(match kv["kind"] {
            "builtin" => {
                let name = kv.get("name").copied().unwrap_or_default();
                if !BUILTIN.contains(&name) {
                    return Err(format!("no wallpaper of VictiDE's named '{name}'"));
                }
                Wall::Builtin {
                    name: name.to_owned(),
                    fit: fit()?,
                    background: colour("background")?,
                }
            }
            "picture" => Wall::Picture {
                fit: fit()?,
                background: colour("background")?,
            },
            _ => Wall::Color(colour("color")?),
        })
    }
}

/// What [`read`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub wall: Wall,
    /// The checked bytes of [`PICTURE`], for [`Wall::Picture`].
    pub picture: Option<Vec<u8>>,
}

fn c_name(name: &str) -> Result<CString, String> {
    CString::new(name).map_err(|_| "a name with a NUL".to_owned())
}

/// `openat(dir, name, flags)`, or the errno.
fn open_at(dir: Option<&OwnedFd>, name: &str, flags: libc::c_int, mode: libc::mode_t) -> Result<OwnedFd, i32> {
    let c = c_name(name).map_err(|_| libc::EINVAL)?;
    let at = dir.map_or(libc::AT_FDCWD, |d| d.as_raw_fd());
    // SAFETY: a NUL-terminated name and a directory descriptor we hold.
    let fd = unsafe { libc::openat(at, c.as_ptr(), flags | libc::O_CLOEXEC, libc::c_uint::from(mode)) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO));
    }
    // SAFETY: a descriptor just opened, ours alone.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn errno_text(e: i32) -> String {
    match e {
        libc::ELOOP => "it is a symbolic link".into(),
        // O_DIRECTORY | O_NOFOLLOW on a symbolic link says ENOTDIR on Linux.
        libc::ENOTDIR => "it is a symbolic link or not a directory".into(),
        _ => std::io::Error::from_raw_os_error(e).to_string(),
    }
}

/// The user's directory under `root`, checked; `None` where there is none.
fn user_dir(root: &Path, uid: u32) -> Result<Option<OwnedFd>, String> {
    let root = root.to_str().ok_or("a root that is not UTF-8")?;
    let root = match open_at(None, root, libc::O_RDONLY | libc::O_DIRECTORY, 0) {
        Ok(fd) => fd,
        Err(libc::ENOENT) => return Ok(None),
        Err(e) => return Err(format!("{root}: {}", errno_text(e))),
    };
    let dir = match open_at(
        Some(&root),
        &uid.to_string(),
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    ) {
        Ok(fd) => fd,
        Err(libc::ENOENT) => return Ok(None),
        Err(e) => return Err(format!("the directory of uid {uid}: {}", errno_text(e))),
    };
    let meta = File::from(dir.try_clone().map_err(|e| e.to_string())?)
        .metadata()
        .map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err(format!("the directory of uid {uid} is not a directory"));
    }
    if meta.uid() != uid {
        return Err(format!(
            "the directory of uid {uid} belongs to uid {}: not theirs",
            meta.uid()
        ));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(format!("the directory of uid {uid} may be written by others"));
    }
    Ok(Some(dir))
}

/// A file in a user's directory, checked as [`read`] says; `None` where there is none.
fn checked_file(dir: &OwnedFd, name: &str, uid: u32, most: u64) -> Result<Option<Vec<u8>>, String> {
    let fd = match open_at(
        Some(dir),
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY,
        0,
    ) {
        Ok(fd) => fd,
        Err(libc::ENOENT) => return Ok(None),
        Err(e) => return Err(format!("{name}: {}", errno_text(e))),
    };
    let file = File::from(fd);
    let meta = file.metadata().map_err(|e| format!("{name}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    if meta.uid() != uid {
        return Err(format!("{name} belongs to uid {}, not {uid}", meta.uid()));
    }
    if meta.nlink() != 1 {
        return Err(format!("{name} has {} links", meta.nlink()));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(format!("{name} may be written by others"));
    }
    if meta.len() > most {
        return Err(format!("{name} is {} bytes, more than {most}", meta.len()));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    if bytes.len() as u64 > most {
        return Err(format!("{name} grew past {most} bytes"));
    }
    Ok(Some(bytes))
}

/// The size of a PNG by its header, if it is one this takes: 8 bits a
/// channel, RGB or RGBA, at most [`MOST_SIDE`] a side.
pub fn png_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 33 || !bytes.starts_with(SIGNATURE) || &bytes[12..16] != b"IHDR" {
        return Err("not a PNG".into());
    }
    let be = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (w, h) = (be(16), be(20));
    let (depth, colour) = (bytes[24], bytes[25]);
    if w == 0 || h == 0 || w > MOST_SIDE || h > MOST_SIDE {
        return Err(format!("a PNG of {w} × {h}: at most {MOST_SIDE} a side"));
    }
    if depth != 8 || !(colour == 2 || colour == 6) {
        return Err(format!(
            "a PNG of depth {depth}, colour type {colour}: only 8-bit RGB or RGBA"
        ));
    }
    Ok((w, h))
}

/// What uid `uid` published under `root`: `Ok(None)` where nothing is, an
/// error (to log, and show nothing) where something is that may not be taken.
pub fn read(root: &Path, uid: u32) -> Result<Option<Found>, String> {
    let Some(dir) = user_dir(root, uid)? else {
        return Ok(None);
    };
    let Some(text) = checked_file(&dir, MANIFEST, uid, MOST_MANIFEST)? else {
        return Ok(None);
    };
    let text = String::from_utf8(text).map_err(|_| format!("{MANIFEST} is not text"))?;
    let wall = Wall::parse(&text).map_err(|e| format!("{MANIFEST}: {e}"))?;
    let picture = match wall {
        Wall::Picture { .. } => {
            let bytes = checked_file(&dir, PICTURE, uid, MOST_PICTURE)?.ok_or(format!("no {PICTURE}"))?;
            png_size(&bytes).map_err(|e| format!("{PICTURE}: {e}"))?;
            Some(bytes)
        }
        _ => None,
    };
    Ok(Some(Found { wall, picture }))
}

/// Where VictiDE's own wallpaper `name` is, among `dirs`.
pub fn builtin_file(name: &str, dirs: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    if !BUILTIN.contains(&name) {
        return None;
    }
    dirs.iter().map(|d| d.join(format!("{name}.png"))).find(|p| p.is_file())
}

/// Where VictiDE's own wallpapers are for a scene at `scene`
/// (`PREFIX/share/victi/scenes/greeter/greeter.scn` →
/// `PREFIX/share/victi/wallpapers`; a checkout's `greeter/greeter.scn` →
/// `wallpapers/` of the checkout), then the system's.
pub fn builtin_dirs(scene: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Some(scenes) = scene.parent().and_then(|p| p.parent()) {
        if let Some(share) = scenes.parent() {
            out.push(share.join("wallpapers"));
        }
        out.push(scenes.join("wallpapers"));
    }
    let system = std::path::PathBuf::from("/usr/share/victi/wallpapers");
    if !out.contains(&system) {
        out.push(system);
    }
    out
}

// ── the session's side ─────────────────────────────────────────────

/// What became of a publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Published {
    /// Written, readable by the login screen's group only (`0750`/`0640`).
    Private,
    /// Written, readable by everyone: `root` is not setgid to a group (a
    /// test, a hand-made directory), so the greeter could not read it
    /// otherwise.
    Open,
    /// `root` is not there: no login screen to publish for.
    NoRoot,
}

/// The session's own directory under `root` (made if missing), checked as
/// the greeter will check it; and whether its group is `root`'s (setgid).
fn own_dir(root: &Path, uid: u32) -> Result<Option<(OwnedFd, bool)>, String> {
    let root_s = root.to_str().ok_or("a root that is not UTF-8")?;
    let rootfd = match open_at(None, root_s, libc::O_RDONLY | libc::O_DIRECTORY, 0) {
        Ok(fd) => fd,
        Err(libc::ENOENT) => return Ok(None),
        Err(e) => return Err(format!("{root_s}: {}", errno_text(e))),
    };
    let root_meta = File::from(rootfd.try_clone().map_err(|e| e.to_string())?)
        .metadata()
        .map_err(|e| e.to_string())?;
    let name = c_name(&uid.to_string())?;
    // SAFETY: a NUL-terminated name and a directory descriptor we hold.
    let made = unsafe { libc::mkdirat(rootfd.as_raw_fd(), name.as_ptr(), 0o700) };
    if made != 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EEXIST) {
            return Err(format!("{root_s}/{uid}: {e}"));
        }
    }
    let dir = open_at(
        Some(&rootfd),
        &uid.to_string(),
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )
    .map_err(|e| format!("{root_s}/{uid}: {}", errno_text(e)))?;
    let meta = File::from(dir.try_clone().map_err(|e| e.to_string())?)
        .metadata()
        .map_err(|e| e.to_string())?;
    if meta.uid() != uid {
        return Err(format!(
            "{root_s}/{uid} was made by uid {}, not by this user: ask the administrator to remove it",
            meta.uid()
        ));
    }
    let private = root_meta.mode() & libc::S_ISGID != 0 && meta.gid() == root_meta.gid();
    // The setgid bit a directory inherits stays; the rest is ours.
    let mode = (meta.mode() & libc::S_ISGID) | if private { 0o750 } else { 0o755 };
    // SAFETY: fchmod of a descriptor we hold.
    if unsafe { libc::fchmod(dir.as_raw_fd(), mode as libc::mode_t) } != 0 {
        return Err(format!("{root_s}/{uid}: {}", std::io::Error::last_os_error()));
    }
    Ok(Some((dir, private)))
}

/// Writes `bytes` as `name` in `dir`: whole into a new file beside it, then
/// renamed over (the reader sees the old one or the new one).
fn write_in(dir: &OwnedFd, name: &str, bytes: &[u8], mode: u32) -> Result<(), String> {
    let tmp = format!(".{name}.{}", std::process::id());
    let _ = unlink_in(dir, &tmp);
    let fd = open_at(
        Some(dir),
        &tmp,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
        mode as libc::mode_t,
    )
    .map_err(|e| format!("{tmp}: {}", errno_text(e)))?;
    // SAFETY: fchmod of a descriptor we hold (the umask took bits away).
    unsafe { libc::fchmod(fd.as_raw_fd(), mode as libc::mode_t) };
    let mut f = File::from(fd);
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = written {
        let _ = unlink_in(dir, &tmp);
        return Err(format!("{name}: {e}"));
    }
    let (from, to) = (c_name(&tmp)?, c_name(name)?);
    // SAFETY: two NUL-terminated names in a directory descriptor we hold.
    if unsafe { libc::renameat(dir.as_raw_fd(), from.as_ptr(), dir.as_raw_fd(), to.as_ptr()) } != 0 {
        let e = std::io::Error::last_os_error();
        let _ = unlink_in(dir, &tmp);
        return Err(format!("{name}: {e}"));
    }
    Ok(())
}

fn unlink_in(dir: &OwnedFd, name: &str) -> std::io::Result<()> {
    let c = c_name(name).map_err(std::io::Error::other)?;
    // SAFETY: a NUL-terminated name in a directory descriptor we hold.
    if unsafe { libc::unlinkat(dir.as_raw_fd(), c.as_ptr(), 0) } != 0 {
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(e);
        }
    }
    Ok(())
}

/// Publishes `wall` (with `png`, the made-smaller picture, for
/// [`Wall::Picture`]) as uid `uid` under `root`.
pub fn publish(root: &Path, uid: u32, wall: &Wall, png: Option<&[u8]>) -> Result<Published, String> {
    let Some((dir, private)) = own_dir(root, uid)? else {
        return Ok(Published::NoRoot);
    };
    let mode = if private { 0o640 } else { 0o644 };
    match (wall, png) {
        (Wall::Picture { .. }, Some(png)) => {
            png_size(png)?;
            write_in(&dir, PICTURE, png, mode)?;
        }
        (Wall::Picture { .. }, None) => return Err("a picture to publish without its copy".into()),
        _ => unlink_in(&dir, PICTURE).map_err(|e| format!("{PICTURE}: {e}"))?,
    }
    write_in(&dir, MANIFEST, wall.to_text().as_bytes(), mode)?;
    Ok(if private { Published::Private } else { Published::Open })
}

/// Takes back what uid `uid` published under `root` (its files and its
/// directory). Nothing there is fine.
pub fn unpublish(root: &Path, uid: u32) -> Result<(), String> {
    let Some(dir) = user_dir(root, uid).ok().flatten() else {
        return Ok(());
    };
    unlink_in(&dir, MANIFEST).map_err(|e| format!("{MANIFEST}: {e}"))?;
    unlink_in(&dir, PICTURE).map_err(|e| format!("{PICTURE}: {e}"))?;
    drop(dir);
    let root_s = root.to_str().ok_or("a root that is not UTF-8")?;
    if let Ok(rootfd) = open_at(None, root_s, libc::O_RDONLY | libc::O_DIRECTORY, 0) {
        let c = c_name(&uid.to_string())?;
        // SAFETY: a NUL-terminated name in a directory descriptor we hold.
        unsafe { libc::unlinkat(rootfd.as_raw_fd(), c.as_ptr(), libc::AT_REMOVEDIR) };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn uid() -> u32 {
        // SAFETY: getuid cannot fail.
        unsafe { libc::getuid() }
    }

    /// A PNG of `w` × `h`, 8-bit RGBA, by hand (no encoder needed here).
    pub fn tiny_png(w: u32, h: u32, depth: u8, colour: u8) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend(13u32.to_be_bytes());
        b.extend(b"IHDR");
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([depth, colour, 0, 0, 0]);
        b.extend([0u8; 4]);
        b
    }

    fn root() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o1733)).unwrap();
        d
    }

    #[test]
    fn a_manifest_goes_round_and_nothing_else_is_taken() {
        for wall in [
            Wall::Builtin {
                name: "victi-tide".into(),
                fit: Fit::Cover,
                background: [0, 0, 0],
            },
            Wall::Picture {
                fit: Fit::Contain,
                background: [0x12, 0x34, 0x56],
            },
            Wall::Color([0x1e, 0x21, 0x27]),
        ] {
            assert_eq!(Wall::parse(&wall.to_text()), Ok(wall));
        }
        for bad in [
            "",
            "version=2\nkind=color\ncolor=#000000\n",
            "version=1\nkind=color\ncolor=red\n",
            "version=1\nkind=builtin\nname=../../etc/shadow\nfit=cover\nbackground=#000000\n",
            "version=1\nkind=picture\nfit=cover\nbackground=#000000\npath=/home/x.png\n",
            "version=1\nkind=color\ncolor=#000000\ncolor=#ffffff\n",
            "version=1\nkind=sound\n",
            "version=1\nkind=picture\nfit=tile\nbackground=#000000\n",
        ] {
            assert!(Wall::parse(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn published_by_the_session_read_by_the_greeter() {
        let r = root();
        let me = uid();
        assert_eq!(read(r.path(), me), Ok(None));
        assert_eq!(read(&r.path().join("missing"), me), Ok(None));
        let png = tiny_png(1920, 1080, 8, 6);
        let wall = Wall::Picture {
            fit: Fit::Cover,
            background: [1, 2, 3],
        };
        // The tempdir is not setgid to a group: open modes.
        assert_eq!(publish(r.path(), me, &wall, Some(&png)), Ok(Published::Open));
        let found = read(r.path(), me).unwrap().unwrap();
        assert_eq!(found.wall, wall);
        assert_eq!(found.picture.as_deref(), Some(png.as_slice()));
        let dir = r.path().join(me.to_string());
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(
            std::fs::metadata(dir.join(PICTURE)).unwrap().permissions().mode() & 0o777,
            0o644
        );
        // A colour next: the picture goes.
        publish(r.path(), me, &Wall::Color([9, 9, 9]), None).unwrap();
        assert!(!dir.join(PICTURE).exists());
        assert_eq!(read(r.path(), me).unwrap().unwrap().wall, Wall::Color([9, 9, 9]));
        // Nothing left beside them.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        unpublish(r.path(), me).unwrap();
        assert!(!dir.exists());
        assert_eq!(read(r.path(), me), Ok(None));
        assert_eq!(
            publish(&r.path().join("none"), me, &wall, Some(&png)),
            Ok(Published::NoRoot)
        );
    }

    /// What the greeter refuses: another's directory, links, files that are
    /// too big, not pictures, or pictures too large.
    #[test]
    fn the_greeter_takes_only_the_users_own_small_regular_files() {
        let me = uid();
        let png = tiny_png(64, 64, 8, 2);
        let wall = Wall::Picture {
            fit: Fit::Cover,
            background: [0, 0, 0],
        };
        let setup = || {
            let r = root();
            publish(r.path(), me, &wall, Some(&png)).unwrap();
            let dir = r.path().join(me.to_string());
            (r, dir)
        };
        // The directory is published for another uid: not theirs.
        let (r, dir) = setup();
        let other = me + 1;
        std::fs::rename(&dir, r.path().join(other.to_string())).unwrap();
        let e = read(r.path(), other).unwrap_err();
        assert!(e.contains("not theirs"), "{e}");
        // The directory a symbolic link to one elsewhere.
        let (r, dir) = setup();
        let elsewhere = r.path().join("elsewhere");
        std::fs::rename(&dir, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("symbolic link"));
        // The directory writable by others.
        let (r, dir) = setup();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("written by others"));
        // The picture a symbolic link (to a file that would pass).
        let (r, dir) = setup();
        let real = r.path().join("real.png");
        std::fs::write(&real, &png).unwrap();
        std::fs::remove_file(dir.join(PICTURE)).unwrap();
        std::os::unix::fs::symlink(&real, dir.join(PICTURE)).unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("symbolic link"));
        // A hard link.
        let (r, dir) = setup();
        std::fs::hard_link(dir.join(PICTURE), r.path().join("another-name")).unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("2 links"));
        // Too big (by its size, before reading).
        let (r, dir) = setup();
        let mut big = png.clone();
        big.resize((MOST_PICTURE + 1) as usize, 0);
        std::fs::write(dir.join(PICTURE), &big).unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("more than"));
        // Not a picture; a picture too large; 16 bits a channel.
        for (bytes, says) in [
            (b"GIF89a, or anything else".to_vec(), "not a PNG"),
            (tiny_png(8000, 100, 8, 6), "at most"),
            (tiny_png(100, 100, 16, 6), "only 8-bit"),
        ] {
            let (r, dir) = setup();
            std::fs::write(dir.join(PICTURE), &bytes).unwrap();
            let e = read(r.path(), me).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
        // A FIFO for the manifest: not opened for long, not taken.
        let (r, dir) = setup();
        std::fs::remove_file(dir.join(MANIFEST)).unwrap();
        let c = CString::new(dir.join(MANIFEST).to_str().unwrap()).unwrap();
        // SAFETY: a path we own.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
        assert!(read(r.path(), me).unwrap_err().contains("not a regular file"));
        // A manifest that is not one.
        let (r, dir) = setup();
        std::fs::write(dir.join(MANIFEST), "version=1\nkind=picture\npath=/etc/shadow\n").unwrap();
        assert!(read(r.path(), me).unwrap_err().contains("unknown key path"));
        // The session refuses a directory someone else made for it (here: a
        // symbolic link put in its place).
        let r = root();
        std::os::unix::fs::symlink("/tmp", r.path().join(me.to_string())).unwrap();
        assert!(
            publish(r.path(), me, &wall, Some(&png))
                .unwrap_err()
                .contains("symbolic link")
        );
    }

    #[test]
    fn the_shipped_wallpapers_are_looked_for_beside_the_scenes() {
        use std::path::PathBuf;
        let d = builtin_dirs(Path::new("/opt/v/share/victi/scenes/greeter/greeter.scn"));
        assert_eq!(d[0], PathBuf::from("/opt/v/share/victi/wallpapers"));
        assert_eq!(d.last(), Some(&PathBuf::from("/usr/share/victi/wallpapers")));
        let d = builtin_dirs(Path::new("/usr/share/victi/scenes/greeter/greeter.scn"));
        assert_eq!(
            d.iter()
                .filter(|p| p.as_path() == Path::new("/usr/share/victi/wallpapers"))
                .count(),
            1
        );
    }

    #[test]
    fn builtin_wallpapers_are_found_by_name_only() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("victi-tide.png"), b"x").unwrap();
        let dirs = vec![d.path().join("none"), d.path().to_path_buf()];
        assert_eq!(builtin_file("victi-tide", &dirs), Some(d.path().join("victi-tide.png")));
        assert_eq!(builtin_file("victi-light", &dirs), None);
        assert_eq!(builtin_file("../victi-tide", &dirs), None);
    }
}
