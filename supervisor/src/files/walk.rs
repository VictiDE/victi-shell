//! Which folders are searched and what is left out of them, and the walk
//! that reads them into an [`Index`].
//!
//! The walk is a few threads at the lowest priority (nice 19, idle I/O
//! class) reading folders, and the thread that started it adding what they
//! found: a folder's contents always after the folder. It never follows a
//! symbolic link (one is kept as a name), never enters another file system
//! (a mount point is kept as a name, its contents left out; another
//! subvolume of the same mount is the same disk), never enters a folder
//! holding `.noindex` or a `CACHEDIR.TAG` (the folder itself is left out),
//! and stops at `max_files`. Each folder is watched (inotify) before it is
//! read, so nothing made while it is read is missed.
//!
//! With the index of the last session (read from disk at login), a folder
//! whose modification time has not changed is not read again: its names
//! are taken from that index, so a login costs one look at each folder,
//! not one at each file.

use std::collections::{HashMap, VecDeque};
use std::ffi::{CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::Duration;

use victi_config::FilesConfig;

use super::index::{self, DIR, Index, LINK, UNREAD};
use super::watch::Inotify;

/// A searched folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Root {
    pub path: PathBuf,
    /// How deep it is read: `Some(2)` reads it and the folders directly in
    /// it; `None` all the way down.
    pub depth: Option<u8>,
    /// Listed in `folders`: read even on a network or removable disk.
    pub explicit: bool,
}

/// The XDG user folders (`user-dirs.dirs`: Desktop, Documents, Downloads,
/// Music, Pictures, Videos), wherever they are, that exist; the English
/// names without the file. One that is the home folder itself (what
/// xdg-user-dirs writes for a folder turned off) is not one.
pub fn user_dirs(home: &Path, config_home: &Path) -> Vec<PathBuf> {
    const KEYS: [(&str, &str); 6] = [
        ("XDG_DESKTOP_DIR", "Desktop"),
        ("XDG_DOCUMENTS_DIR", "Documents"),
        ("XDG_DOWNLOAD_DIR", "Downloads"),
        ("XDG_MUSIC_DIR", "Music"),
        ("XDG_PICTURES_DIR", "Pictures"),
        ("XDG_VIDEOS_DIR", "Videos"),
    ];
    let text = std::fs::read_to_string(config_home.join("user-dirs.dirs")).unwrap_or_default();
    let mut said: HashMap<&str, PathBuf> = HashMap::new();
    for line in text.lines() {
        let Some((k, v)) = line.trim().split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('"');
        let p = if let Some(rest) = v.strip_prefix("$HOME") {
            home.join(rest.trim_start_matches('/'))
        } else if v.starts_with('/') {
            PathBuf::from(v)
        } else {
            continue;
        };
        if let Some((key, _)) = KEYS.iter().find(|(key, _)| *key == k.trim()) {
            said.insert(key, p);
        }
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for (key, name) in KEYS {
        let p = said.remove(key).unwrap_or_else(|| home.join(name));
        if p != home && p.is_dir() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// `~` and `~/x` made whole.
pub fn expand(p: &str, home: &Path) -> PathBuf {
    if p == "~" {
        home.to_path_buf()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(p)
    }
}

/// The searched folders of `[launcher.files]`: those listed (all the way
/// down), and with `user_folders` the user folders (all the way down) and
/// the home folder to `home_depth`. A folder inside another read all the
/// way down is not one of its own; the paths are made whole (a symbolic
/// link to a folder elsewhere is the person's choice of where it is).
pub fn roots(config: &FilesConfig, home: &Path, config_home: &Path) -> Vec<Root> {
    let mut out: Vec<Root> = Vec::new();
    let mut add = |path: PathBuf, depth: Option<u8>, explicit: bool| {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_dir() || out.iter().any(|r| r.path == path) {
            return;
        }
        out.push(Root { path, depth, explicit });
    };
    for f in &config.folders {
        add(expand(f, home), None, true);
    }
    if config.user_folders {
        for d in user_dirs(home, config_home) {
            add(d, None, false);
        }
        if config.home_depth > 0 {
            add(home.to_path_buf(), Some(config.home_depth as u8), false);
        }
    }
    // Inside another read all the way down: already covered.
    let whole: Vec<PathBuf> = out
        .iter()
        .filter(|r| r.depth.is_none())
        .map(|r| r.path.clone())
        .collect();
    out.retain(|r| !whole.iter().any(|w| r.path != *w && r.path.starts_with(w)));
    out
}

/// A name pattern: `*` any letters (not `/`), `**` any (with `/`), `?` one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Glob {
    Exact(Vec<u8>),
    Suffix(Vec<u8>),
    Prefix(Vec<u8>),
    Any(Vec<Tok>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Tok {
    Lit(u8),
    One,
    Star,
    Deep,
}

impl Glob {
    fn new(p: &[u8]) -> Glob {
        let mut toks = Vec::new();
        let mut i = 0;
        while i < p.len() {
            match p[i] {
                b'*' if p.get(i + 1) == Some(&b'*') => {
                    toks.push(Tok::Deep);
                    i += 2;
                    continue;
                }
                b'*' => toks.push(Tok::Star),
                b'?' => toks.push(Tok::One),
                c => toks.push(Tok::Lit(c)),
            }
            i += 1;
        }
        let lits = |t: &[Tok]| -> Option<Vec<u8>> {
            t.iter()
                .map(|t| match t {
                    Tok::Lit(c) => Some(*c),
                    _ => None,
                })
                .collect()
        };
        match toks.as_slice() {
            t if lits(t).is_some() => Glob::Exact(lits(t).unwrap_or_default()),
            [Tok::Star, rest @ ..] if lits(rest).is_some() => Glob::Suffix(lits(rest).unwrap_or_default()),
            [rest @ .., Tok::Star] if lits(rest).is_some() => Glob::Prefix(lits(rest).unwrap_or_default()),
            _ => Glob::Any(toks),
        }
    }

    fn matches(&self, s: &[u8]) -> bool {
        match self {
            Glob::Exact(l) => s == l.as_slice(),
            Glob::Suffix(l) => s.ends_with(l) && !s[..s.len() - l.len()].contains(&b'/'),
            Glob::Prefix(l) => s.starts_with(l) && !s[l.len()..].contains(&b'/'),
            Glob::Any(t) => wild(t, s),
        }
    }
}

/// A pattern against a whole string, by the table of which pattern prefix
/// matches which string prefix (no backtracking blow-up).
fn wild(p: &[Tok], s: &[u8]) -> bool {
    let mut row = vec![false; s.len() + 1];
    row[0] = true;
    for t in p {
        let mut next = vec![false; s.len() + 1];
        match t {
            Tok::Star | Tok::Deep => {
                let mut on = false;
                for j in 0..=s.len() {
                    if row[j] {
                        on = true;
                    }
                    next[j] = on;
                    if *t == Tok::Star && j < s.len() && s[j] == b'/' {
                        on = false;
                    }
                }
            }
            Tok::One => {
                for j in 0..s.len() {
                    next[j + 1] = row[j] && s[j] != b'/';
                }
            }
            Tok::Lit(c) => {
                for j in 0..s.len() {
                    next[j + 1] = row[j] && s[j] == *c;
                }
            }
        }
        row = next;
    }
    row[s.len()]
}

/// What is left out.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rules {
    pub hidden: bool,
    names: Vec<Glob>,
    paths: Vec<Glob>,
    pub max_files: usize,
    /// The searched folders, so a folder read to a depth does not read
    /// another one again.
    roots: Vec<PathBuf>,
}

impl Rules {
    pub fn new(config: &FilesConfig, home: &Path, roots: &[Root]) -> Rules {
        let mut names = Vec::new();
        let mut paths = Vec::new();
        for p in &config.exclude {
            if p.contains('/') {
                paths.push(Glob::new(expand(p, home).as_os_str().as_bytes()));
            } else {
                names.push(Glob::new(p.as_bytes()));
            }
        }
        Rules {
            hidden: config.hidden,
            names,
            paths,
            max_files: config.max_files as usize,
            roots: roots.iter().map(|r| r.path.clone()).collect(),
        }
    }

    /// Whether a name (in folder `dir`) is left out.
    pub fn skips(&self, dir: &Path, name: &[u8]) -> bool {
        if name.is_empty() || (!self.hidden && name[0] == b'.') {
            return true;
        }
        if self.names.iter().any(|g| g.matches(name)) {
            return true;
        }
        if !self.paths.is_empty() {
            let mut whole = dir.as_os_str().as_bytes().to_vec();
            if whole.last() != Some(&b'/') {
                whole.push(b'/');
            }
            whole.extend_from_slice(name);
            return self.paths.iter().any(|g| g.matches(&whole));
        }
        false
    }

    /// Whether a folder is a searched folder of its own.
    pub fn is_root(&self, path: &Path) -> bool {
        self.roots.iter().any(|r| r == path)
    }
}

/// What the folders and rules come to, so an index made with others is
/// not used (FNV-1a of their description).
pub fn fingerprint(roots: &[Root], rules: &Rules) -> u64 {
    let text = format!("v1 {roots:?} {rules:?}");
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// File systems on another machine: entered only when a searched folder is
/// on one and was listed by name.
const NETWORK: [&str; 15] = [
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "ncpfs",
    "9p",
    "afs",
    "ceph",
    "glusterfs",
    "davfs",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.gvfsd-fuse",
    "fuse.s3fs",
];

/// Whether a folder is on a network or removable disk (`/media`,
/// `/run/media`, `/mnt`), by the mount it is on (`/proc/self/mountinfo`).
pub fn far(path: &Path, mounts: &str) -> bool {
    if ["/media/", "/run/media/", "/mnt/"].iter().any(|p| path.starts_with(p)) {
        return true;
    }
    let mut best: Option<(usize, &str)> = None;
    for line in mounts.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let Some(dash) = f.iter().position(|w| *w == "-") else {
            continue;
        };
        let (Some(point), Some(fs)) = (f.get(4), f.get(dash + 1)) else {
            continue;
        };
        let point = point.replace("\\040", " ");
        if path.starts_with(&point) && best.is_none_or(|(n, _)| point.len() > n) {
            best = Some((point.len(), fs));
        }
    }
    best.is_some_and(|(_, fs)| NETWORK.contains(&fs))
}

/// Seconds since 1970 as the index keeps them.
fn secs(t: i64) -> u32 {
    t.clamp(0, i64::from(u32::MAX)) as u32
}

/// A folder's modification time and mount (statx, not following a link);
/// `None` if it is not a folder or cannot be looked at.
pub fn look(path: &Path) -> Option<(u32, u64)> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: a zeroed statx is a valid buffer for statx to fill.
    let mut st: libc::statx = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `st` a valid buffer.
    let r = unsafe {
        libc::statx(
            libc::AT_FDCWD,
            c.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
            libc::STATX_TYPE | libc::STATX_MTIME | libc::STATX_MNT_ID,
            &mut st,
        )
    };
    if r != 0 || u32::from(st.stx_mode) & libc::S_IFMT != libc::S_IFDIR {
        return None;
    }
    let mnt = if st.stx_mask & libc::STATX_MNT_ID != 0 {
        st.stx_mnt_id
    } else {
        0
    };
    Some((secs(st.stx_mtime.tv_sec), mnt))
}

/// This thread at the lowest priority: nice 19 and the idle I/O class, so
/// a walk takes only what nothing else wants.
pub fn polite() {
    // SAFETY: plain syscalls on this thread's own id.
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 19);
        // IOPRIO_WHO_PROCESS = 1, IOPRIO_CLASS_IDLE = 3 << 13.
        libc::syscall(libc::SYS_ioprio_set, 1, tid as libc::c_int, 3 << 13);
    }
}

/// A folder to read.
#[derive(Debug, Clone)]
pub struct Job {
    pub path: PathBuf,
    /// Its entry.
    pub id: u32,
    pub depth: u8,
    /// Folders at this depth are kept as names, not read.
    pub limit: Option<u8>,
    /// The mount it must be on (0: any; a root's).
    pub mnt: u64,
    /// Its entry in the index it may reuse.
    pub prev: Option<u32>,
}

impl Job {
    /// The job for each root of an index made with these roots.
    pub fn roots(ix: &Index, roots: &[Root], reuse: bool) -> Vec<Job> {
        ix.entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| e.flags & index::ROOT != 0)
            .map(|(i, e)| Job {
                path: ix.roots[e.root as usize].clone(),
                id: i as u32,
                depth: 0,
                limit: roots.get(e.root as usize).and_then(|r| r.depth),
                mnt: 0,
                prev: reuse.then_some(i as u32),
            })
            .collect()
    }
}

struct Child {
    name: Vec<u8>,
    flags: u8,
    mtime: u32,
    prev: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// Its contents are here.
    Fresh,
    /// Taken from the last index unchanged.
    Reused,
    /// Not read: gone, unreadable, another disk.
    Not,
    /// Asked to be left out (`.noindex`, `CACHEDIR.TAG`).
    Out,
}

struct Done {
    job: Job,
    mtime: u32,
    mnt: u64,
    read: Read,
    children: Vec<Child>,
    wd: Option<i32>,
}

/// One from a count, if there is one left.
fn take_one(n: &AtomicUsize) -> bool {
    let mut have = n.load(Ordering::Relaxed);
    while have > 0 {
        match n.compare_exchange_weak(have, have - 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(now) => have = now,
        }
    }
    false
}

/// What a walk added to.
pub trait Target {
    fn apply(&mut self, f: &mut dyn FnMut(&mut Index));
}

impl Target for Index {
    fn apply(&mut self, f: &mut dyn FnMut(&mut Index)) {
        f(self)
    }
}

impl Target for std::sync::RwLock<Index> {
    fn apply(&mut self, f: &mut dyn FnMut(&mut Index)) {
        f(&mut self.write().unwrap())
    }
}

impl Target for &std::sync::RwLock<Index> {
    fn apply(&mut self, f: &mut dyn FnMut(&mut Index)) {
        f(&mut self.write().unwrap())
    }
}

/// How a walk went.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Each watch made, and its folder's entry.
    pub watched: Vec<(i32, u32)>,
    /// Folders read without a watch (none was left).
    pub unwatched: usize,
    /// `max_files` reached.
    pub limited: bool,
    /// Asked to stop before the end.
    pub stopped: bool,
    /// Folders read, and folders taken unchanged from the last index.
    pub read: usize,
    pub reused: usize,
}

/// A walk's settings.
pub struct Walker<'a> {
    pub rules: &'a Rules,
    /// The index of the last session, and its folders' contents
    /// ([`Index::all_children`]).
    pub prev: Option<(&'a Index, Vec<u32>, Vec<u32>)>,
    pub inotify: Option<&'a Inotify>,
    /// Watches that may still be made.
    pub budget: &'a AtomicUsize,
    /// While true, the walk waits (on battery, a full-screen window).
    pub pause: &'a (dyn Fn() -> bool + Sync),
    pub stop: &'a AtomicBool,
    pub threads: usize,
}

impl Walker<'_> {
    fn reuse(&self, job: &Job, mtime: u32) -> Option<Vec<Child>> {
        let (prev, off, list) = self.prev.as_ref()?;
        let p = job.prev?;
        let e = prev.entries().get(p as usize)?;
        // Unchanged, and modified well before it was read.
        if e.mtime != mtime || e.flags & (UNREAD | DIR) != DIR || u64::from(mtime) + 1 >= prev.made {
            return None;
        }
        let kids = &list[off[p as usize] as usize..off[p as usize + 1] as usize];
        Some(
            kids.iter()
                .map(|&c| {
                    let ce = prev.entry(c);
                    Child {
                        name: prev.name(c).to_vec(),
                        flags: ce.flags & (DIR | LINK),
                        mtime: ce.mtime,
                        prev: Some(c),
                    }
                })
                .collect(),
        )
    }

    fn read(&self, job: &Job) -> Done {
        let mut done = Done {
            job: job.clone(),
            mtime: 0,
            mnt: job.mnt,
            read: Read::Not,
            children: Vec::new(),
            wd: None,
        };
        let Some((mtime, mnt)) = look(&job.path) else {
            return done;
        };
        done.mtime = mtime;
        done.mnt = mnt;
        if job.mnt != 0 && mnt != 0 && mnt != job.mnt {
            return done;
        }
        // Watched before it is read: nothing made meanwhile is missed.
        if let Some(ino) = self.inotify
            && take_one(self.budget)
        {
            match ino.add(&job.path) {
                Ok(wd) => done.wd = Some(wd),
                Err(_) => {
                    self.budget.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        if let Some(children) = self.reuse(job, mtime) {
            done.read = Read::Reused;
            done.children = children;
            return done;
        }
        let Ok(rd) = std::fs::read_dir(&job.path) else {
            return done;
        };
        let prev_kids: HashMap<&[u8], u32> = match (&self.prev, job.prev) {
            (Some((prev, off, list)), Some(p)) if (p as usize) + 1 < off.len() => list
                [off[p as usize] as usize..off[p as usize + 1] as usize]
                .iter()
                .map(|&c| (prev.name(c), c))
                .collect(),
            _ => HashMap::new(),
        };
        for de in rd.flatten() {
            let name = de.file_name();
            let name = name.as_bytes();
            if name == b".noindex" || name == b"CACHEDIR.TAG" {
                done.read = Read::Out;
                done.children.clear();
                return done;
            }
            if self.rules.skips(&job.path, name) {
                continue;
            }
            let Ok(ft) = de.file_type() else { continue };
            let flags = if ft.is_dir() {
                DIR
            } else if ft.is_symlink() {
                LINK
            } else if ft.is_file() {
                0
            } else {
                continue;
            };
            use std::os::unix::fs::MetadataExt;
            let mtime = de.metadata().map(|m| secs(m.mtime())).unwrap_or(0);
            done.children.push(Child {
                name: name.to_vec(),
                flags,
                mtime,
                prev: prev_kids.get(name).copied(),
            });
        }
        done.read = Read::Fresh;
        done
    }

    /// Reads these folders and everything under them into `target`.
    pub fn run(&self, target: &mut dyn Target, jobs: Vec<Job>) -> Outcome {
        let queue: Mutex<(VecDeque<Job>, bool)> = Mutex::new((jobs.iter().cloned().collect(), false));
        let ready = Condvar::new();
        let (tx, rx) = mpsc::channel::<Done>();
        let mut pending = jobs.len();
        let mut out = Outcome::default();
        let limited = AtomicBool::new(false);
        std::thread::scope(|s| {
            for k in 0..self.threads.max(1) {
                let tx = tx.clone();
                let (queue, ready, limited) = (&queue, &ready, &limited);
                std::thread::Builder::new()
                    .name(format!("files-walk-{k}"))
                    .spawn_scoped(s, move || {
                        polite();
                        loop {
                            let job = {
                                let mut q = queue.lock().unwrap();
                                loop {
                                    if q.1 {
                                        return;
                                    }
                                    if let Some(j) = q.0.pop_front() {
                                        break j;
                                    }
                                    q = ready.wait(q).unwrap();
                                }
                            };
                            while (self.pause)() && !self.stop.load(Ordering::Relaxed) {
                                std::thread::sleep(Duration::from_secs(5));
                            }
                            let done = if self.stop.load(Ordering::Relaxed) || limited.load(Ordering::Relaxed) {
                                Done {
                                    job,
                                    mtime: 0,
                                    mnt: 0,
                                    read: Read::Not,
                                    children: Vec::new(),
                                    wd: None,
                                }
                            } else {
                                self.read(&job)
                            };
                            if tx.send(done).is_err() {
                                return;
                            }
                        }
                    })
                    .expect("a walk thread");
            }
            drop(tx);
            while pending > 0 {
                let Ok(done) = rx.recv() else { break };
                pending -= 1;
                let mut more = Vec::new();
                let stop = self.stop.load(Ordering::Relaxed);
                target.apply(&mut |ix: &mut Index| {
                    let id = done.job.id;
                    if !ix.live(id) {
                        return;
                    }
                    ix.set_mtime(id, done.mtime);
                    match done.read {
                        Read::Out => {
                            ix.remove(&[id]);
                            return;
                        }
                        Read::Not => {
                            ix.set_flag(id, UNREAD, true);
                            return;
                        }
                        Read::Fresh => out.read += 1,
                        Read::Reused => out.reused += 1,
                    }
                    ix.set_flag(id, UNREAD, false);
                    for c in &done.children {
                        if ix.len() >= self.rules.max_files {
                            out.limited = true;
                            limited.store(true, Ordering::Relaxed);
                            ix.set_flag(id, UNREAD, true);
                            break;
                        }
                        let cid = ix.push(id, &c.name, c.flags, c.mtime);
                        if c.flags & DIR == 0 || stop {
                            continue;
                        }
                        let path = done.job.path.join(OsStr::from_bytes(&c.name));
                        let depth = done.job.depth + 1;
                        if done.job.limit.is_some_and(|l| depth >= l) || self.rules.is_root(&path) {
                            ix.set_flag(cid, UNREAD, true);
                            continue;
                        }
                        more.push(Job {
                            path,
                            id: cid,
                            depth,
                            limit: done.job.limit,
                            mnt: done.mnt,
                            prev: c.prev,
                        });
                    }
                });
                match done.wd {
                    Some(wd) => out.watched.push((wd, done.job.id)),
                    None if matches!(done.read, Read::Fresh | Read::Reused) => out.unwatched += 1,
                    None => {}
                }
                pending += more.len();
                if !more.is_empty() {
                    let mut q = queue.lock().unwrap();
                    q.0.extend(more);
                    ready.notify_all();
                }
            }
            queue.lock().unwrap().1 = true;
            ready.notify_all();
        });
        out.stopped = self.stop.load(Ordering::Relaxed);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        let g = |p: &str, s: &str| Glob::new(p.as_bytes()).matches(s.as_bytes());
        assert!(g("node_modules", "node_modules"));
        assert!(!g("node_modules", "node_modules2"));
        assert!(g("*.pyc", "a.pyc") && !g("*.pyc", "a.py") && !g("*.pyc", "d/a.pyc"));
        assert!(g("*~", "notes.txt~"));
        assert!(g("draft*", "draft-1") && !g("draft*", "a-draft"));
        assert!(g("a?c", "abc") && !g("a?c", "a/c") && !g("a?c", "abbc"));
        assert!(g("*cache*", "my-cache-dir"));
        assert!(g("/h/**/build", "/h/a/b/build") && g("/h/**/build", "/h//build"));
        assert!(g("/h/*/build", "/h/a/build") && !g("/h/*/build", "/h/a/b/build"));
        assert!(g("*a*a*a*a*a*b", &"a".repeat(200)) == false, "no blow-up");
    }

    fn rules(exclude: &[&str], hidden: bool) -> Rules {
        let c = FilesConfig {
            exclude: exclude.iter().map(|s| (*s).to_owned()).collect(),
            hidden,
            ..FilesConfig::default()
        };
        Rules::new(&c, Path::new("/home/u"), &[])
    }

    #[test]
    fn what_is_left_out() {
        let r = rules(&["node_modules", "*.pyc", "~/Work/secret/**"], false);
        let d = Path::new("/home/u/Work");
        assert!(r.skips(d, b".hidden"));
        assert!(r.skips(d, b"node_modules"));
        assert!(r.skips(d, b"x.pyc"));
        assert!(!r.skips(d, b"x.py"));
        assert!(r.skips(Path::new("/home/u/Work/secret"), b"plans.txt"));
        assert!(!r.skips(Path::new("/home/u/Work/open"), b"plans.txt"));
        assert!(!rules(&[], true).skips(d, b".hidden"), "hidden = true");
    }

    #[test]
    fn user_folders_and_roots() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let cfg = t.path().join("cfg");
        for d in ["Documents", "Bilder", "Downloads", "Music", "elsewhere"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("user-dirs.dirs"),
            "# comment\nXDG_DOCUMENTS_DIR=\"$HOME/Documents\"\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\n\
             XDG_DESKTOP_DIR=\"$HOME/\"\nXDG_TEMPLATES_DIR=\"$HOME/elsewhere\"\n",
        )
        .unwrap();
        let home = std::fs::canonicalize(&home).unwrap();
        let u = user_dirs(&home, &cfg);
        // Desktop is the home folder (turned off), Videos does not exist,
        // templates are not searched; Downloads and Music by their English names.
        assert_eq!(
            u,
            ["Documents", "Downloads", "Music", "Bilder"]
                .map(|d| home.join(d))
                .to_vec()
        );
        let c = FilesConfig::default();
        let r = roots(&c, &home, &cfg);
        assert_eq!(r.len(), 5);
        assert_eq!(
            r[4],
            Root {
                path: home.clone(),
                depth: Some(2),
                explicit: false
            }
        );
        let c = FilesConfig {
            folders: vec!["~".into(), "~/Documents".into(), "~/missing".into()],
            ..FilesConfig::default()
        };
        let r = roots(&c, &home, &cfg);
        assert_eq!(
            r,
            [Root {
                path: home.clone(),
                depth: None,
                explicit: true
            }],
            "a folder inside another is not one"
        );
        let c = FilesConfig {
            home_depth: 0,
            ..FilesConfig::default()
        };
        assert!(roots(&c, &home, &cfg).iter().all(|r| r.path != home), "home_depth 0");
        // More folders, before the user's own.
        let data = t.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let c = FilesConfig {
            folders: vec![data.display().to_string()],
            ..FilesConfig::default()
        };
        let r = roots(&c, &home, &cfg);
        assert_eq!(r.len(), 6);
        assert!(r[0].explicit && r[0].path.ends_with("data"));
        let c = FilesConfig {
            user_folders: false,
            ..FilesConfig::default()
        };
        assert!(roots(&c, &home, &cfg).is_empty(), "nothing to search");
    }

    #[test]
    fn far_folders() {
        let mounts = "22 1 0:21 / / rw - btrfs /dev/x rw\n\
                      40 22 0:50 / /home/u/share rw - nfs4 srv:/x rw\n\
                      41 22 0:51 / /home/u/my\\040disk rw - ext4 /dev/y rw\n";
        assert!(far(Path::new("/home/u/share/docs"), mounts));
        assert!(!far(Path::new("/home/u/Documents"), mounts));
        assert!(!far(Path::new("/home/u/my disk/x"), mounts));
        assert!(far(Path::new("/run/media/u/stick"), mounts));
    }
}
