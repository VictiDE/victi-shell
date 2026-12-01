//! The people who can log in: the regular accounts of the accounts database
//! (NSS, so `/etc/passwd` and whatever else the machine has, or a file
//! given for tests), each with a picture when one can be read.
//!
//! A regular account has a uid from `UID_MIN` to `UID_MAX` of
//! `/etc/login.defs` (1000 to 60000 when it says nothing) and a shell one
//! can log in with (not `nologin` or `false`); AccountsService's own file
//! for it, when the greeter may read it, can hide it (`SystemAccount=true`)
//! and name its picture (`Icon=`).
//!
//! The picture is AccountsService's (`/var/lib/AccountsService/icons/NAME`),
//! else `~/.face`, whichever can be read first. The greeter never hands such
//! a path to the scene: it opens the file itself (not following it into a
//! FIFO or a device), checks that it is a PNG or a JPEG of at most
//! [`MAX_FACE`] bytes, and copies it into a directory of its own, so what
//! the scene reads is a regular file nobody else can change.

use std::{
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// The biggest picture taken.
pub const MAX_FACE: u64 = 4 * 1024 * 1024;
/// The most accounts listed.
pub const MAX_USERS: usize = 64;

/// One line of the accounts database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passwd {
    pub name: String,
    pub uid: u32,
    pub gecos: String,
    pub home: PathBuf,
    pub shell: String,
}

/// Someone to log in as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub login: String,
    /// The full name, or the login.
    pub name: String,
    /// One or two letters for when there is no picture.
    pub initials: String,
    /// The picture, copied where the scene may read it.
    pub face: Option<PathBuf>,
    /// A colour for the initials' plate, 0 to 7, the same for a login every time.
    pub hue: u8,
    /// The account's uid, when it is listed (not for a name typed in): what
    /// it published for the login screen is under it (`published.rs`).
    pub uid: Option<u32>,
}

/// Where the accounts come from.
#[derive(Debug, Clone)]
pub struct Sources {
    /// A passwd-format file; `None`: the system's database (NSS).
    pub passwd: Option<PathBuf>,
    pub login_defs: PathBuf,
    /// AccountsService's directory (`users/`, `icons/`).
    pub accounts: PathBuf,
    /// Where pictures are copied to; `None`: no pictures.
    pub faces_to: Option<PathBuf>,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            passwd: None,
            login_defs: PathBuf::from("/etc/login.defs"),
            accounts: PathBuf::from("/var/lib/AccountsService"),
            faces_to: None,
        }
    }
}

/// Lines of passwd format: `name:x:uid:gid:gecos:home:shell`.
pub fn parse_passwd(text: &str) -> Vec<Passwd> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 7 {
                return None;
            }
            Some(Passwd {
                name: f[0].to_owned(),
                uid: f[2].parse().ok()?,
                gecos: f[4].to_owned(),
                home: PathBuf::from(f[5]),
                shell: f[6].to_owned(),
            })
        })
        .collect()
}

/// Every account NSS lists (`getpwent`), at most a few thousand.
fn system_passwd() -> Vec<Passwd> {
    let mut out = Vec::new();
    let text = |p: *const libc::c_char| {
        if p.is_null() {
            String::new()
        } else {
            // SAFETY: a NUL-terminated string from getpwent's record.
            unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }
    };
    // SAFETY: getpwent's records are read before the next call; this runs
    // once, on the main thread, before any other thread uses the database.
    unsafe {
        libc::setpwent();
        while out.len() < 4096 {
            let pw = libc::getpwent();
            if pw.is_null() {
                break;
            }
            let pw = &*pw;
            out.push(Passwd {
                name: text(pw.pw_name),
                uid: pw.pw_uid,
                gecos: text(pw.pw_gecos),
                home: PathBuf::from(text(pw.pw_dir)),
                shell: text(pw.pw_shell),
            });
        }
        libc::endpwent();
    }
    out
}

/// `UID_MIN` and `UID_MAX` of a login.defs.
pub fn uid_range(text: &str) -> (u32, u32) {
    let mut range = (1000, 60000);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match (words.next(), words.next().and_then(|v| v.parse().ok())) {
            (Some("UID_MIN"), Some(v)) => range.0 = v,
            (Some("UID_MAX"), Some(v)) => range.1 = v,
            _ => {}
        }
    }
    range
}

/// Whether a shell lets its user log in.
pub fn can_log_in(shell: &str) -> bool {
    let base = shell.rsplit('/').next().unwrap_or(shell);
    !matches!(base, "nologin" | "false")
}

/// AccountsService's keys for one user, when its file can be read.
fn accounts_file(dir: &Path, login: &str) -> (bool, Option<PathBuf>) {
    let Ok(text) = std::fs::read_to_string(dir.join("users").join(login)) else {
        return (false, None);
    };
    let mut system = false;
    let mut icon = None;
    for line in text.lines() {
        match line.split_once('=') {
            Some(("SystemAccount", v)) => system = v.trim() == "true",
            Some(("Icon", v)) if !v.trim().is_empty() => icon = Some(PathBuf::from(v.trim())),
            _ => {}
        }
    }
    (system, icon)
}

/// The full name of a GECOS field (its first part).
pub fn full_name(gecos: &str, login: &str) -> String {
    let name = gecos.split(',').next().unwrap_or("").trim();
    if name.is_empty() {
        login.to_owned()
    } else {
        name.to_owned()
    }
}

/// One or two letters: the first of the first and the last word.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = |w: &str| w.chars().next().map(|c| c.to_uppercase().collect::<String>());
    match words.as_slice() {
        [] => "?".to_owned(),
        [one] => first(one).unwrap_or_default(),
        [a, .., b] => format!("{}{}", first(a).unwrap_or_default(), first(b).unwrap_or_default()),
    }
}

/// A colour from 0 to 7 for a login (FNV-1a).
pub fn hue(login: &str) -> u8 {
    let mut h: u32 = 0x811c9dc5;
    for b in login.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x01000193);
    }
    (h % 8) as u8
}

/// What kind of picture the bytes are, by their first bytes.
fn picture_kind(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else {
        None
    }
}

/// Copies the picture at `from` into `dir` as `NAME.EXT`, if it is a
/// regular file, small enough, and a PNG or a JPEG. Never blocks on a FIFO
/// or reads a device: the file is opened non-blocking and checked by its
/// open descriptor.
pub fn copy_face(from: &Path, dir: &Path, name: &str) -> Option<PathBuf> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(from)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FACE {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_FACE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FACE {
        return None;
    }
    let kind = picture_kind(&bytes)?;
    let to = dir.join(format!("{name}.{kind}"));
    std::fs::write(&to, &bytes).ok()?;
    Some(to)
}

/// The accounts to show, sorted by name.
pub fn list(sources: &Sources) -> Vec<User> {
    let entries = match &sources.passwd {
        Some(path) => parse_passwd(&std::fs::read_to_string(path).unwrap_or_default()),
        None => system_passwd(),
    };
    let range = uid_range(&std::fs::read_to_string(&sources.login_defs).unwrap_or_default());
    from_entries(entries, range, sources)
}

/// [`list`] from entries already read.
pub fn from_entries(entries: Vec<Passwd>, range: (u32, u32), sources: &Sources) -> Vec<User> {
    let mut seen = std::collections::HashSet::new();
    let mut users = Vec::new();
    for (k, p) in entries.into_iter().enumerate() {
        if p.uid < range.0 || p.uid > range.1 || !can_log_in(&p.shell) || p.name.is_empty() {
            continue;
        }
        if !seen.insert(p.name.clone()) {
            continue;
        }
        let (system, icon) = accounts_file(&sources.accounts, &p.name);
        if system {
            continue;
        }
        let name = full_name(&p.gecos, &p.name);
        let face = sources.faces_to.as_deref().and_then(|dir| {
            let candidates = [
                icon,
                Some(sources.accounts.join("icons").join(&p.name)),
                Some(p.home.join(".face")),
            ];
            candidates
                .into_iter()
                .flatten()
                .find_map(|from| copy_face(&from, dir, &format!("face-{k}")))
        });
        users.push(User {
            initials: initials(&name),
            hue: hue(&p.name),
            uid: Some(p.uid),
            login: p.name,
            name,
            face,
        });
        if users.len() == MAX_USERS {
            break;
        }
    }
    users.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.login.cmp(&b.login))
    });
    users
}

/// A user typed in by name ("Other user"), or remembered from before.
pub fn named(login: &str) -> User {
    User {
        login: login.to_owned(),
        name: login.to_owned(),
        initials: initials(login),
        face: None,
        hue: hue(login),
        uid: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "\
root:x:0:0::/root:/usr/bin/bash
bin:x:1:1::/:/usr/bin/nologin
greeter:x:964:964:greetd greeter:/var/lib/greeter:/usr/bin/nologin
alice:x:1000:1000:Alice Liddell,,,:/home/alice:/usr/bin/fish
bob:x:1001:1001::/home/bob:/bin/bash
carol:x:1002:1002:Carol van der Berg:/home/carol:/bin/zsh
svc:x:1003:1003:A service:/srv:/usr/bin/false
hidden:x:1004:1004:Hidden One:/home/hidden:/bin/bash
nobody:x:65534:65534:Nobody:/:/usr/bin/nologin
broken line
dave:x:notanumber:1:::/bin/sh
alice:x:1000:1000:Alice again:/home/alice:/bin/sh
";

    fn png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[255u8; 16]).unwrap();
        }
        out
    }

    #[test]
    fn regular_accounts_are_listed_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let accounts = dir.path().join("accounts");
        std::fs::create_dir_all(accounts.join("users")).unwrap();
        std::fs::create_dir_all(accounts.join("icons")).unwrap();
        std::fs::write(accounts.join("users/hidden"), "[User]\nSystemAccount=true\n").unwrap();
        std::fs::write(accounts.join("icons/carol"), png()).unwrap();
        // A picture that is not one, and one too big.
        std::fs::write(accounts.join("icons/bob"), b"GIF89a....").unwrap();
        let faces = dir.path().join("faces");
        std::fs::create_dir(&faces).unwrap();
        let sources = Sources {
            passwd: None,
            login_defs: dir.path().join("none"),
            accounts: accounts.clone(),
            faces_to: Some(faces.clone()),
        };
        let users = from_entries(parse_passwd(PASSWD), (1000, 60000), &sources);
        let logins: Vec<&str> = users.iter().map(|u| u.login.as_str()).collect();
        assert_eq!(logins, ["alice", "bob", "carol"]);
        assert_eq!(users[0].name, "Alice Liddell");
        assert_eq!(users[0].initials, "AL");
        assert_eq!(users[1].name, "bob");
        assert_eq!(users[1].initials, "B");
        assert_eq!(users[2].initials, "CB");
        assert!(users[0].face.is_none() && users[1].face.is_none());
        let face = users[2].face.as_ref().expect("carol's picture");
        assert!(face.starts_with(&faces) && face.extension().unwrap() == "png");
        assert_eq!(std::fs::read(face).unwrap(), png());
        assert_eq!(users[0].hue, hue("alice"));
        assert_eq!(users[0].uid, Some(1000));
        assert_eq!(named("eve").uid, None);
    }

    #[test]
    fn login_defs_says_the_range() {
        assert_eq!(uid_range(""), (1000, 60000));
        assert_eq!(
            uid_range("# x\nUID_MIN\t\t\t 500\nUID_MAX 1500\nGID_MIN 7\n"),
            (500, 1500)
        );
        let users = from_entries(parse_passwd(PASSWD), (1001, 1001), &Sources::default());
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].login, "bob");
    }

    #[test]
    fn a_picture_is_taken_only_from_a_small_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("to");
        std::fs::create_dir(&to).unwrap();
        // A FIFO does not block and is not taken.
        let fifo = dir.path().join("fifo");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a path we own.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert_eq!(copy_face(&fifo, &to, "a"), None);
        assert_eq!(copy_face(Path::new("/dev/zero"), &to, "a"), None);
        assert_eq!(copy_face(&dir.path().join("missing"), &to, "a"), None);
        let big = dir.path().join("big.png");
        let mut bytes = png();
        bytes.resize((MAX_FACE + 10) as usize, 0);
        std::fs::write(&big, bytes).unwrap();
        assert_eq!(copy_face(&big, &to, "a"), None);
        let jpg = dir.path().join("face");
        std::fs::write(&jpg, [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]).unwrap();
        assert_eq!(copy_face(&jpg, &to, "b"), Some(to.join("b.jpg")));
    }

    #[test]
    fn names_and_initials() {
        assert_eq!(full_name("", "zed"), "zed");
        assert_eq!(full_name(" Ünal Öz ,room 4", "u"), "Ünal Öz");
        assert_eq!(initials("ünal öz"), "ÜÖ");
        assert_eq!(initials(""), "?");
        assert!(can_log_in("/bin/sh") && can_log_in(""));
        assert!(!can_log_in("/usr/sbin/nologin") && !can_log_in("/bin/false"));
        assert!(hue("anyone") < 8);
        assert_eq!(named("eve").initials, "E");
    }
}
