//! inotify, the kernel's word that something changed in a folder: one
//! watch a folder (fanotify would need privileges). What it says is
//! gathered for a moment and applied together ([`Changes`]): a folder where
//! names came or went is read again and compared with the index; a file
//! written or touched has its time looked at again. The queue overflowing
//! means the kernel dropped some: everything is looked at again.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// What a folder's watch asks to hear.
const MASK: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR
    | libc::IN_DONT_FOLLOW
    | libc::IN_EXCL_UNLINK;

pub struct Inotify {
    fd: OwnedFd,
}

/// One thing inotify said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub wd: i32,
    pub mask: u32,
    pub name: Vec<u8>,
}

impl Inotify {
    pub fn new() -> std::io::Result<Inotify> {
        // SAFETY: a plain syscall; the descriptor is owned from here on.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fd` was just made and is ours alone.
        Ok(Inotify {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }

    pub fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// A second descriptor of the same inotify (to wait on with others).
    pub fn try_clone_fd(&self) -> std::io::Result<OwnedFd> {
        self.fd.try_clone()
    }

    /// Watches a folder (not one a symbolic link leads to).
    pub fn add(&self, path: &Path) -> std::io::Result<i32> {
        let c = CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
        // SAFETY: a valid descriptor and C string.
        let wd = unsafe { libc::inotify_add_watch(self.fd(), c.as_ptr(), MASK) };
        if wd < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(wd)
        }
    }

    pub fn remove(&self, wd: i32) {
        // SAFETY: a valid descriptor; a watch already gone is an error that changes nothing.
        unsafe { libc::inotify_rm_watch(self.fd(), wd) };
    }

    /// What it has said since the last read (nothing: nothing waiting).
    pub fn read(&self) -> Vec<Event> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            // SAFETY: reading into a buffer of that size.
            let n = unsafe { libc::read(self.fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                return out;
            }
            out.extend(parse(&buf[..n as usize]));
        }
    }
}

/// The events in what one read gave.
pub fn parse(mut b: &[u8]) -> Vec<Event> {
    let mut out = Vec::new();
    let head = std::mem::size_of::<libc::inotify_event>();
    while b.len() >= head {
        let wd = i32::from_ne_bytes(b[0..4].try_into().unwrap_or_default());
        let mask = u32::from_ne_bytes(b[4..8].try_into().unwrap_or_default());
        let len = u32::from_ne_bytes(b[12..16].try_into().unwrap_or_default()) as usize;
        let Some(raw) = b.get(head..head + len) else { break };
        let name = raw.split(|&c| c == 0).next().unwrap_or_default().to_vec();
        out.push(Event { wd, mask, name });
        b = &b[head + len..];
    }
    out
}

/// What a run of events comes to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Folders (their entries) to read again: names came or went.
    pub dirs: HashSet<u32>,
    /// Files whose time to look at again, by folder.
    pub touched: HashMap<u32, HashSet<Vec<u8>>>,
    /// Watches the kernel dropped (their folder went).
    pub dropped: Vec<i32>,
    /// The kernel's queue overflowed: look at everything again.
    pub overflow: bool,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.dirs.is_empty() && self.touched.is_empty() && self.dropped.is_empty() && !self.overflow
    }

    /// Adds what `events` say, `folder` giving each watch's folder.
    pub fn add(&mut self, events: &[Event], folder: impl Fn(i32) -> Option<u32>) {
        for e in events {
            if e.mask & libc::IN_Q_OVERFLOW != 0 {
                self.overflow = true;
                continue;
            }
            if e.mask & libc::IN_IGNORED != 0 {
                self.dropped.push(e.wd);
                continue;
            }
            let Some(dir) = folder(e.wd) else { continue };
            if e.mask & (libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO) != 0 {
                self.dirs.insert(dir);
            } else if e.mask & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                // Its folder above hears it too; a root has none, so it is
                // read again (and found gone).
                self.dirs.insert(dir);
            } else if e.mask & (libc::IN_CLOSE_WRITE | libc::IN_ATTRIB) != 0 {
                if e.name.is_empty() {
                    continue;
                }
                self.touched.entry(dir).or_default().insert(e.name.clone());
            }
        }
    }
}

/// The watches the index may make: half of what this user may have, at
/// most 100000 (each pins a folder in the kernel's memory, about 1 KiB
/// with it); folders past that are looked at again when the launcher
/// opens.
pub fn budget() -> usize {
    (max_user_watches() / 2).min(100_000)
}

/// How many watches this user may have (`fs.inotify.max_user_watches`).
pub fn max_user_watches() -> usize {
    std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(8192)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(wd: i32, mask: u32, name: &str) -> Vec<u8> {
        let mut v = Vec::new();
        let padded = if name.is_empty() {
            0
        } else {
            (name.len() + 1).div_ceil(16) * 16
        };
        v.extend(wd.to_ne_bytes());
        v.extend(mask.to_ne_bytes());
        v.extend(0u32.to_ne_bytes());
        v.extend((padded as u32).to_ne_bytes());
        let mut n = name.as_bytes().to_vec();
        n.resize(padded, 0);
        v.extend(n);
        v
    }

    #[test]
    fn events_are_read_and_gathered() {
        let mut b = raw(1, libc::IN_CREATE, "new.txt");
        b.extend(raw(1, libc::IN_CLOSE_WRITE, "old.txt"));
        b.extend(raw(2, libc::IN_MOVED_FROM | libc::IN_ISDIR, "sub"));
        b.extend(raw(3, libc::IN_IGNORED, ""));
        b.extend(raw(9, libc::IN_CREATE, "unknown-watch"));
        let ev = parse(&b);
        assert_eq!(ev.len(), 5);
        assert_eq!(ev[0].name, b"new.txt");
        let mut c = Changes::default();
        c.add(&ev, |wd| (wd < 5).then_some(wd as u32 * 10));
        assert_eq!(c.dirs, HashSet::from([10, 20]));
        assert_eq!(c.touched[&10], HashSet::from([b"old.txt".to_vec()]));
        assert_eq!(c.dropped, [3]);
        assert!(!c.overflow);
        c.add(&parse(&raw(-1, libc::IN_Q_OVERFLOW, "")), |_| None);
        assert!(c.overflow);
    }

    #[test]
    fn a_watch_hears_a_folder() {
        let t = tempfile::tempdir().unwrap();
        let ino = Inotify::new().unwrap();
        let wd = ino.add(t.path()).unwrap();
        assert!(ino.read().is_empty());
        std::fs::write(t.path().join("a"), "x").unwrap();
        let ev = ino.read();
        assert!(
            ev.iter()
                .any(|e| e.wd == wd && e.mask & libc::IN_CREATE != 0 && e.name == b"a")
        );
        assert!(ev.iter().any(|e| e.mask & libc::IN_CLOSE_WRITE != 0));
        assert!(ino.add(&t.path().join("a")).is_err(), "only folders");
    }
}
