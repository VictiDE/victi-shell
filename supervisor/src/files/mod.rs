//! Finding files by name from the launcher (`[launcher.files]`).
//!
//! No indexer of the system's is used: `plocate`'s list is made once a day
//! by root and asked through a program, which on the machine this was
//! measured on took a second for three letters; GNOME's localsearch runs in
//! GNOME only; `fd` reads the disk every time. The shell keeps its own list
//! of names ([`index`]) of the person's folders ([`walk`]), in memory and on
//! disk ([`store`]), follows changes with inotify ([`watch`]), and answers
//! the launcher's words in milliseconds ([`rank`]). `plocate` can be asked
//! too, for the rest of the home folder (`locate = true`, off by default).
//!
//! One thread (`files`) holds it: at login it reads the saved index (the
//! launcher can search at once), then looks at every folder again,
//! reading only those that changed while the session was away, then waits
//! for the kernel's word, and does nothing else: no timer runs while
//! nothing changes. Changes are gathered for 200 ms and applied together;
//! the index is written back a minute after the last change, and when the
//! shell stops. The walk runs at the lowest priority, and waits while the
//! battery is below 20 % and discharging, or while a window is full
//! screen. Turned off, there is no thread, no index and no file.
//!
//! The launcher asks through `text files.q` ("SEQ WORDS…") and `text
//! files.req` ("SEQ open GEN N", "SEQ reveal GEN N", "SEQ copy GEN N",
//! "SEQ shown") and is told
//! `text files.hits` (JSON: the words it answers, a generation, the rows)
//! and `fact files.on`. A row's path never goes to the scene: it names a
//! row of a generation, and the supervisor opens what it said.

pub mod index;
pub mod open;
pub mod rank;
pub mod store;
pub mod walk;
pub mod watch;

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant};

use serde::Serialize;
use victi_config::FilesConfig;

use crate::feed::Feed;
use index::{DIR, Index, LINK};
use walk::{Job, Root, Rules, Walker};
use watch::{Changes, Inotify};

/// Rows the launcher is given.
pub const ROWS: usize = 8;
/// Candidates looked at again with what was opened before.
const CANDIDATES: usize = 200;
/// How long the first row stays first once shown.
const HOLD: Duration = Duration::from_millis(150);
/// Changes are gathered this long before they are applied.
const GATHER: Duration = Duration::from_millis(200);
/// The index is written this long after the last change.
const SAVE_AFTER: Duration = Duration::from_secs(60);
/// Folders without a watch are looked at again when the launcher opens, at
/// most this often.
const UNWATCHED_EVERY: Duration = Duration::from_secs(600);
/// Threads reading folders in a walk.
const WALK_THREADS: usize = 3;
/// Threads looking through a large index for a query.
const SEARCH_THREADS: usize = 3;
/// Files remembered as opened from the launcher.
const OPENED_MAX: usize = 400;

/// Where the files are.
#[derive(Debug, Clone)]
pub struct Places {
    pub home: Option<PathBuf>,
    pub config_home: PathBuf,
    /// `$XDG_CACHE_HOME/victi-shell`: `files.idx`, `files.status`.
    pub cache: Option<PathBuf>,
    /// `$XDG_STATE_HOME/victi-shell`: `files-opened.json`.
    pub state: Option<PathBuf>,
}

impl Places {
    pub fn from_env() -> Places {
        let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME");
        let under = |n: &str, d: &str| var(n).or_else(|| home.as_ref().map(|h| h.join(d)));
        Places {
            config_home: under("XDG_CONFIG_HOME", ".config").unwrap_or_default(),
            cache: under("XDG_CACHE_HOME", ".cache").map(|d| d.join("victi-shell")),
            state: under("XDG_STATE_HOME", ".local/state").map(|d| d.join("victi-shell")),
            home,
        }
    }

    fn index_file(&self) -> Option<PathBuf> {
        self.cache.as_ref().map(|d| d.join("files.idx"))
    }

    fn status_file(&self) -> Option<PathBuf> {
        self.cache.as_ref().map(|d| d.join("files.status"))
    }
}

/// How the index is, for `msg files status` and Settings (`files.status`).
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Status {
    /// `off`, `reading` (the saved index), `walking`, `ready`.
    pub state: String,
    pub files: usize,
    pub folders: usize,
    pub watched: usize,
    pub unwatched: usize,
    /// `max_files` reached.
    pub limited: bool,
    /// When it last changed (seconds since 1970).
    pub updated: u64,
    /// Bytes of `files.idx`.
    pub size: u64,
    /// Bytes it holds in memory.
    pub memory: usize,
    /// The last whole walk: milliseconds, folders read, folders unchanged.
    pub walk_ms: u64,
    pub walk_read: usize,
    pub walk_reused: usize,
    pub roots: Vec<String>,
}

/// A row for the launcher.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub dir: bool,
    pub mtime: u32,
    /// The words it was found for (lower case), for the highlight.
    pub words: Vec<Vec<u8>>,
    /// What Tab puts in the field (path completion).
    pub complete: Option<String>,
}

/// What was shown last: the words, when, its rows; and the last few lists
/// by generation, which the launcher's orders name.
#[derive(Default)]
struct Shown {
    seq: u64,
    query: String,
    at: Option<Instant>,
    rows: Vec<Row>,
    round: u64,
    lists: VecDeque<(u64, Vec<PathBuf>)>,
}

/// Files opened from the launcher: how often, and when last.
#[derive(Default, Serialize, serde::Deserialize)]
struct Opened(HashMap<String, (u32, u64)>);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

type CopyFn = Box<dyn Fn(Vec<u8>) + Send + Sync>;

struct Inner {
    places: Places,
    on: AtomicBool,
    config: Mutex<FilesConfig>,
    index: RwLock<Index>,
    status: Mutex<Status>,
    feed: Arc<Feed>,
    shown: Mutex<Shown>,
    opened: Mutex<Option<Opened>>,
    fullscreen: AtomicBool,
    copy: Mutex<Option<CopyFn>>,
    queries: AtomicU64,
}

enum Cmd {
    Rebuild,
    Shown,
}

struct Runner {
    tx: mpsc::Sender<Cmd>,
    wake: Arc<OwnedFd>,
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<()>,
    config: FilesConfig,
}

impl Runner {
    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
        ring(&self.wake);
    }
}

fn ring(fd: &OwnedFd) {
    let one = 1u64.to_ne_bytes();
    // SAFETY: writing 8 bytes to an eventfd.
    unsafe { libc::write(fd.as_raw_fd(), one.as_ptr().cast(), 8) };
}

/// The files of the launcher.
pub struct Files {
    inner: Arc<Inner>,
    runner: Mutex<Option<Runner>>,
}

fn hits_line(q: &str, round: u64, rows: &[serde_json::Value]) -> String {
    let v = serde_json::json!({ "q": q, "gen": round, "hits": rows });
    format!("text files.hits {v}")
}

impl Files {
    pub fn new(places: Places) -> Files {
        Files {
            inner: Arc::new(Inner {
                places,
                on: AtomicBool::new(false),
                config: Mutex::new(FilesConfig::default()),
                index: RwLock::new(Index::default()),
                status: Mutex::new(Status {
                    state: "off".into(),
                    ..Status::default()
                }),
                feed: Arc::new(Feed::new(vec!["fact files.on false".into(), hits_line("", 0, &[])])),
                shown: Mutex::new(Shown::default()),
                opened: Mutex::new(None),
                fullscreen: AtomicBool::new(false),
                copy: Mutex::new(None),
                queries: AtomicU64::new(0),
            }),
            runner: Mutex::new(None),
        }
    }

    /// What the launcher is told.
    pub fn feed(&self) -> Arc<Feed> {
        self.inner.feed.clone()
    }

    /// What copies a path (the shell's clipboard).
    pub fn set_copy(&self, f: CopyFn) {
        *self.inner.copy.lock().unwrap() = Some(f);
    }

    /// Whether a window is full screen somewhere (the walk waits).
    pub fn set_fullscreen(&self, on: bool) {
        self.inner.fullscreen.store(on, Ordering::Relaxed);
    }

    /// `[launcher.files]` (and whether the launcher runs at all). Turned
    /// off: the thread stops, the index is forgotten and its files removed.
    pub fn set_config(&self, config: &FilesConfig, launcher: bool) {
        let on = launcher && config.enabled;
        let mut runner = self.runner.lock().unwrap();
        if runner.as_ref().is_some_and(|r| on && r.config == *config) {
            return;
        }
        if let Some(r) = runner.take() {
            stop(r);
        }
        *self.inner.config.lock().unwrap() = config.clone();
        self.inner.on.store(on, Ordering::Relaxed);
        self.inner
            .feed
            .set(vec![format!("fact files.on {on}"), hits_line("", 0, &[])]);
        if !on {
            *self.inner.index.write().unwrap() = Index::default();
            for f in [self.inner.places.index_file(), self.inner.places.status_file()]
                .into_iter()
                .flatten()
            {
                let _ = std::fs::remove_file(f);
            }
            *self.inner.status.lock().unwrap() = Status {
                state: "off".into(),
                ..Status::default()
            };
            return;
        }
        *runner = start(self.inner.clone(), config.clone());
    }

    /// Stops the thread (the index written if it changed).
    pub fn stop(&self) {
        if let Some(r) = self.runner.lock().unwrap().take() {
            stop(r);
        }
    }

    /// `msg files status`: one line of JSON.
    pub fn status(&self) -> String {
        let mut s = self.inner.status.lock().unwrap().clone();
        if self.inner.on.load(Ordering::Relaxed) {
            s.memory = self.inner.index.read().unwrap().memory();
        }
        serde_json::to_string(&s).unwrap_or_default()
    }

    /// `msg files rebuild`.
    pub fn rebuild(&self) -> Result<(), String> {
        match self.runner.lock().unwrap().as_ref() {
            Some(r) => {
                r.send(Cmd::Rebuild);
                Ok(())
            }
            None => Err("finding files is off ([launcher.files] enabled = false)".into()),
        }
    }

    /// The launcher's words (`text files.q`, "SEQ WORDS…").
    pub fn query(&self, line: &str) {
        if line.is_empty() {
            return;
        }
        let (seq, words) = line.split_once(' ').unwrap_or((line, ""));
        query(&self.inner, seq.parse().unwrap_or(0), words);
    }

    /// The launcher's request (`text files.req`).
    ///
    /// `from`: the output the launcher was opened on, where what it opens
    /// shows its windows.
    pub fn request(&self, line: &str, from: Option<String>) {
        let mut it = line.splitn(3, ' ');
        // The first word only makes two equal requests two changes.
        let (Some(_), Some(what)) = (it.next(), it.next()) else {
            return;
        };
        let rest = it.next().unwrap_or("");
        match what {
            "shown" => {
                if let Some(r) = self.runner.lock().unwrap().as_ref() {
                    r.send(Cmd::Shown);
                }
            }
            "open" | "reveal" | "copy" => {
                // ROUND N [TOKEN]: the token the launcher asked the
                // compositor for (`apps.token`), so what opens takes the focus.
                let mut w = rest.split(' ');
                let (Some(Ok(round)), Some(Ok(i))) =
                    (w.next().map(str::parse::<u64>), w.next().map(str::parse::<usize>))
                else {
                    return;
                };
                let token = w
                    .next()
                    .filter(|t| !t.is_empty() && t.len() < 512 && t.bytes().all(|b| b.is_ascii_graphic()))
                    .map(str::to_owned);
                act(&self.inner, what, round, i, token, from);
            }
            _ => eprintln!("victi-shell: the launcher asked the files for something unknown: {what}"),
        }
    }
}

fn stop(r: Runner) {
    r.stop.store(true, Ordering::Relaxed);
    ring(&r.wake);
    let _ = r.handle.join();
}

fn start(inner: Arc<Inner>, config: FilesConfig) -> Option<Runner> {
    // SAFETY: a plain syscall; the descriptor is owned from here on.
    let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    if fd < 0 {
        eprintln!("victi-shell: files: no eventfd: {}", std::io::Error::last_os_error());
        return None;
    }
    // SAFETY: just made, ours alone.
    let wake = Arc::new(unsafe { OwnedFd::from_raw_fd(fd) });
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let handle = {
        let (wake, stop, config) = (wake.clone(), stop.clone(), config.clone());
        std::thread::Builder::new()
            .name("files".into())
            .spawn(move || Keeper::new(inner, config, wake, stop).run(rx))
            .ok()?
    };
    Some(Runner {
        tx,
        wake,
        stop,
        handle,
        config,
    })
}

// ── the thread ──────────────────────────────────────────────────────

struct Keeper {
    inner: Arc<Inner>,
    config: FilesConfig,
    roots: Vec<Root>,
    rules: Rules,
    fingerprint: u64,
    wake: Arc<OwnedFd>,
    stop: Arc<AtomicBool>,
    ino: Option<Inotify>,
    budget: Arc<AtomicUsize>,
    /// Each watch's folder.
    wds: HashMap<i32, u32>,
    unwatched: usize,
    changes: Changes,
    gather_until: Option<Instant>,
    save_at: Option<Instant>,
    unwatched_seen: Option<Instant>,
}

impl Keeper {
    fn new(inner: Arc<Inner>, config: FilesConfig, wake: Arc<OwnedFd>, stop: Arc<AtomicBool>) -> Keeper {
        let (roots, rules, fingerprint) = Keeper::plan(&inner, &config);
        Keeper {
            inner,
            config,
            roots,
            rules,
            fingerprint,
            wake,
            stop,
            ino: None,
            budget: Arc::new(AtomicUsize::new(watch::budget())),
            wds: HashMap::new(),
            unwatched: 0,
            changes: Changes::default(),
            gather_until: None,
            save_at: None,
            unwatched_seen: None,
        }
    }

    /// The searched folders as they are now (a user folder made since is
    /// one), what is left out, and what they come to.
    fn plan(inner: &Inner, config: &FilesConfig) -> (Vec<Root>, Rules, u64) {
        let home = inner.places.home.clone().unwrap_or_else(|| PathBuf::from("/"));
        let roots = walk::roots(config, &home, &inner.places.config_home);
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        // A network or removable disk only when listed by name.
        let roots: Vec<Root> = roots
            .into_iter()
            .filter(|r| r.explicit || !walk::far(&r.path, &mounts))
            .collect();
        let rules = Rules::new(config, &home, &roots);
        let fingerprint = walk::fingerprint(&roots, &rules);
        (roots, rules, fingerprint)
    }

    fn status(&self, f: impl FnOnce(&mut Status)) {
        let s = {
            let mut s = self.inner.status.lock().unwrap();
            f(&mut s);
            s.clone()
        };
        if let Some(p) = self.inner.places.status_file()
            && let Ok(text) = serde_json::to_string(&s)
        {
            let _ = store::write_private(&p, text.as_bytes());
        }
    }

    fn pause(inner: &Inner) -> bool {
        inner.fullscreen.load(Ordering::Relaxed) || on_low_battery()
    }

    /// A whole walk into a new index, reusing what the current one knows
    /// of folders that did not change (`reuse`), with new watches.
    fn walk_all(&mut self, reuse: bool) -> bool {
        let started = Instant::now();
        self.status(|s| s.state = "walking".into());
        let ino = match Inotify::new() {
            Ok(i) => Some(i),
            Err(e) => {
                eprintln!("victi-shell: files: no inotify ({e}); changes are seen when the launcher opens");
                None
            }
        };
        self.budget = Arc::new(AtomicUsize::new(watch::budget()));
        let mut fresh = Index::new(self.roots.iter().map(|r| r.path.clone()).collect(), self.fingerprint);
        fresh.made = now_secs();
        let outcome = {
            let current = self.inner.index.read().unwrap();
            let reuse = reuse && current.fingerprint == self.fingerprint && !current.roots.is_empty();
            let prev = reuse.then(|| {
                let (off, list) = current.all_children();
                (&*current, off, list)
            });
            let inner = self.inner.clone();
            let pause = move || Keeper::pause(&inner);
            let walker = Walker {
                rules: &self.rules,
                prev,
                inotify: ino.as_ref(),
                budget: &self.budget,
                pause: &pause,
                stop: &self.stop,
                threads: WALK_THREADS,
            };
            let jobs = Job::roots(&fresh, &self.roots, reuse);
            walker.run(&mut fresh, jobs)
        };
        if outcome.stopped {
            return false;
        }
        fresh.shrink();
        *self.inner.index.write().unwrap() = fresh;
        self.ino = ino;
        self.wds = outcome.watched.into_iter().collect();
        self.unwatched = outcome.unwatched;
        self.changes = Changes::default();
        let (files, folders) = {
            let ix = self.inner.index.read().unwrap();
            (ix.len(), ix.dirs())
        };
        let took = started.elapsed().as_millis() as u64;
        crate::debug!(
            "files: {files} names in {took} ms ({} folders read, {} unchanged, {} not watched)",
            outcome.read,
            outcome.reused,
            self.unwatched
        );
        self.status(|s| {
            s.files = files;
            s.folders = folders;
            s.watched = self.wds.len();
            s.unwatched = self.unwatched;
            s.limited = outcome.limited;
            s.walk_ms = took;
            s.walk_read = outcome.read;
            s.walk_reused = outcome.reused;
            s.updated = now_secs();
            s.roots = self.roots.iter().map(|r| r.path.display().to_string()).collect();
        });
        self.save();
        refresh(&self.inner);
        true
    }

    fn save(&mut self) {
        self.save_at = None;
        let Some(path) = self.inner.places.index_file() else {
            return;
        };
        {
            let mut ix = self.inner.index.write().unwrap();
            if ix.dead() > 0 {
                let map = ix.compact();
                self.wds.retain(|_, id| {
                    *id = map[*id as usize];
                    *id != index::NONE
                });
            }
        }
        let bytes = store::encode(&self.inner.index.read().unwrap(), now_secs());
        let size = match store::write_private(&path, &bytes) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("victi-shell: files: cannot write {}: {e}", path.display());
                0
            }
        };
        self.status(|s| {
            s.size = size;
            s.state = "ready".into();
        });
    }

    fn run(mut self, rx: mpsc::Receiver<Cmd>) {
        walk::polite();
        // What the last session knew, at once; then a look at every folder.
        if let Some(p) = self.inner.places.index_file() {
            self.status(|s| s.state = "reading".into());
            match store::load(&p, self.fingerprint) {
                Ok((ix, saved)) => {
                    let n = ix.len();
                    *self.inner.index.write().unwrap() = ix;
                    self.status(|s| {
                        s.files = n;
                        s.updated = saved;
                    });
                }
                Err(store::Bad::Broken(why)) => {
                    eprintln!(
                        "victi-shell: files: {} could not be used ({why}); made again",
                        p.display()
                    )
                }
                Err(_) => {}
            }
        }
        if !self.walk_all(true) {
            return;
        }
        loop {
            let now = Instant::now();
            let deadline = [self.gather_until, self.save_at].into_iter().flatten().min();
            let timeout = deadline.map_or(-1, |d| d.saturating_duration_since(now).as_millis().min(60_000) as i32);
            let mut fds = vec![libc::pollfd {
                fd: self.wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            }];
            if let Some(ino) = &self.ino {
                fds.push(libc::pollfd {
                    fd: ino.fd(),
                    events: libc::POLLIN,
                    revents: 0,
                });
            }
            // SAFETY: polling descriptors this thread owns.
            unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
            let mut drained = [0u8; 8];
            // SAFETY: reading an eventfd's counter.
            unsafe { libc::read(self.wake.as_raw_fd(), drained.as_mut_ptr().cast(), 8) };
            if self.stop.load(Ordering::Relaxed) {
                if self.save_at.is_some() {
                    self.save();
                }
                return;
            }
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Rebuild => {
                        // The folders looked for again; the old index
                        // answers until the new one is made.
                        (self.roots, self.rules, self.fingerprint) = Keeper::plan(&self.inner, &self.config);
                        if !self.walk_all(false) {
                            return;
                        }
                    }
                    Cmd::Shown => {
                        let due = self.unwatched_seen.is_none_or(|t| t.elapsed() >= UNWATCHED_EVERY);
                        if (self.unwatched > 0 || self.ino.is_none()) && due {
                            self.unwatched_seen = Some(Instant::now());
                            if !self.walk_all(true) {
                                return;
                            }
                        }
                    }
                }
            }
            if let Some(ino) = &self.ino {
                let events = ino.read();
                if !events.is_empty() {
                    let wds = &self.wds;
                    self.changes.add(&events, |wd| wds.get(&wd).copied());
                    if !self.changes.is_empty() && self.gather_until.is_none() {
                        self.gather_until = Some(Instant::now() + GATHER);
                    }
                }
            }
            let now = Instant::now();
            if self.gather_until.is_some_and(|t| t <= now) {
                self.gather_until = None;
                let changes = std::mem::take(&mut self.changes);
                if !self.handle(changes) {
                    return;
                }
            }
            if self.save_at.is_some_and(|t| t <= now) {
                self.save();
            }
        }
    }

    /// A run of changes: applied, or with the kernel's queue overflowed,
    /// every folder looked at again. False: asked to stop meanwhile.
    fn handle(&mut self, changes: Changes) -> bool {
        if changes.overflow {
            return self.walk_all(true);
        }
        self.apply(changes);
        true
    }

    /// What changed, applied: folders read again and compared, files'
    /// times looked at, new folders walked and watched.
    fn apply(&mut self, c: Changes) {
        let ino = self.ino.as_ref();
        for wd in &c.dropped {
            self.wds.remove(wd);
        }
        let mut jobs = Vec::new();
        {
            let mut ix = self.inner.index.write().unwrap();
            let dirs: HashSet<u32> = c.dirs.iter().copied().filter(|d| ix.live(*d)).collect();
            let mut look: HashSet<u32> = dirs.clone();
            look.extend(c.touched.keys().copied().filter(|d| ix.live(*d)));
            let children = ix.children_of(&look);
            let mut removed = Vec::new();
            let mut added: Vec<(u32, Vec<u8>, u8, u32)> = Vec::new();
            for &d in &dirs {
                let path = ix.path(d);
                let Ok(rd) = std::fs::read_dir(&path) else {
                    // Gone: its folder above hears of it; a root keeps
                    // its place, empty.
                    if ix.entry(d).flags & index::ROOT != 0 {
                        removed.extend(children.get(&d).into_iter().flatten().copied());
                    }
                    continue;
                };
                let mut now: HashMap<Vec<u8>, (u8, u32)> = HashMap::new();
                let mut out = false;
                for de in rd.flatten() {
                    let name = de.file_name().as_bytes().to_vec();
                    if name == b".noindex" || name == b"CACHEDIR.TAG" {
                        out = true;
                        break;
                    }
                    if self.rules.skips(&path, &name) {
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
                    let mtime = de
                        .metadata()
                        .map(|m| m.mtime().clamp(0, i64::from(u32::MAX)) as u32)
                        .unwrap_or(0);
                    now.insert(name, (flags, mtime));
                }
                if out {
                    removed.push(d);
                    continue;
                }
                if let Some((mtime, _)) = walk::look(&path) {
                    ix.set_mtime(d, mtime);
                }
                for &k in children.get(&d).into_iter().flatten() {
                    let name = ix.name(k).to_vec();
                    match now.remove(&name) {
                        Some((flags, mtime)) if flags == ix.entry(k).flags & (DIR | LINK) => ix.set_mtime(k, mtime),
                        Some(other) => {
                            removed.push(k);
                            now.insert(name, other);
                        }
                        None => removed.push(k),
                    }
                }
                for (name, (flags, mtime)) in now {
                    added.push((d, name, flags, mtime));
                }
            }
            ix.remove(&removed);
            for (d, name, flags, mtime) in added {
                if ix.len() >= self.rules.max_files {
                    break;
                }
                let id = ix.push(d, &name, flags, mtime);
                if flags & DIR != 0 {
                    let path = ix.path(id);
                    let e = *ix.entry(id);
                    let limit = self.roots.get(e.root as usize).and_then(|r| r.depth);
                    if limit.is_some_and(|l| e.depth >= l) || self.rules.is_root(&path) {
                        ix.set_flag(id, index::UNREAD, true);
                    } else {
                        let mnt = walk::look(path.parent().unwrap_or(Path::new("/"))).map_or(0, |l| l.1);
                        jobs.push(Job {
                            path,
                            id,
                            depth: e.depth,
                            limit,
                            mnt,
                            prev: None,
                        });
                    }
                }
            }
            for (d, names) in &c.touched {
                for &k in children.get(d).into_iter().flatten() {
                    if ix.live(k) && names.contains(ix.name(k)) {
                        use std::os::unix::fs::MetadataExt;
                        if let Ok(m) = std::fs::symlink_metadata(ix.path(k)) {
                            ix.set_mtime(k, m.mtime().clamp(0, i64::from(u32::MAX)) as u32);
                        }
                    }
                }
            }
            // The watches of folders that went.
            self.wds.retain(|wd, id| {
                let keep = ix.live(*id);
                if !keep && let Some(i) = ino {
                    i.remove(*wd);
                }
                keep
            });
        }
        if !jobs.is_empty() {
            let inner = self.inner.clone();
            let pause = move || Keeper::pause(&inner);
            let walker = Walker {
                rules: &self.rules,
                prev: None,
                inotify: ino,
                budget: &self.budget,
                pause: &pause,
                stop: &self.stop,
                threads: 1,
            };
            let mut target: &RwLock<Index> = &self.inner.index;
            let o = walker.run(&mut target, jobs);
            self.wds.extend(o.watched);
            self.unwatched += o.unwatched;
        }
        {
            let mut ix = self.inner.index.write().unwrap();
            if ix.wants_compacting(10_000) {
                let map = ix.compact();
                self.wds.retain(|_, id| {
                    *id = map[*id as usize];
                    *id != index::NONE
                });
            }
        }
        let (files, folders) = {
            let ix = self.inner.index.read().unwrap();
            (ix.len(), ix.dirs())
        };
        let watched = self.wds.len();
        let unwatched = self.unwatched;
        {
            let mut s = self.inner.status.lock().unwrap();
            s.files = files;
            s.folders = folders;
            s.watched = watched;
            s.unwatched = unwatched;
            s.updated = now_secs();
        }
        self.save_at.get_or_insert_with(|| Instant::now() + SAVE_AFTER);
        refresh(&self.inner);
    }
}

/// Whether the machine runs on a battery below 20 % (and not charging).
fn on_low_battery() -> bool {
    let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    rd.flatten().any(|d| {
        let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap_or_default();
        read("type").trim() == "Battery"
            && read("status").trim() == "Discharging"
            && read("capacity").trim().parse::<u32>().is_ok_and(|c| c < 20)
    })
}

// ── the launcher's words ────────────────────────────────────────────

/// The words of a query that end in a path (`/…`, `~`, `~/…`).
fn is_path(q: &str) -> bool {
    q.starts_with('/') || q == "~" || q.starts_with("~/")
}

/// What a path being typed completes to: the folder's entries that start
/// with what follows its last `/` (hidden ones only after a dot), folders
/// first. Read from the disk, any folder the person may read.
pub fn complete(q: &str, home: Option<&Path>) -> Vec<Row> {
    let whole = match (q.strip_prefix('~'), home) {
        (Some(rest), Some(h)) => format!("{}{rest}", h.display()),
        (Some(_), None) => return Vec::new(),
        _ => q.to_owned(),
    };
    let (dir, prefix, typed_dir) = match whole.rfind('/') {
        Some(i) => (
            PathBuf::from(if i == 0 { "/" } else { &whole[..i] }),
            whole[i + 1..].to_lowercase(),
            q[..q.rfind('/').map_or(q.len(), |j| j + 1)].to_owned(),
        ),
        None => (PathBuf::from(&whole), String::new(), format!("{q}/")),
    };
    let typed_dir = if typed_dir.ends_with('/') {
        typed_dir
    } else {
        format!("{typed_dir}/")
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut rows: Vec<(bool, String, Row)> = Vec::new();
    for de in rd.flatten().take(5000) {
        let name = de.file_name();
        let lossy = name.to_string_lossy().into_owned();
        let low = lossy.to_lowercase();
        if !low.starts_with(&prefix) || (lossy.starts_with('.') && !prefix.starts_with('.')) {
            continue;
        }
        let path = dir.join(&name);
        let is_dir = std::fs::metadata(&path).is_ok_and(|m| m.is_dir());
        let mtime = std::fs::symlink_metadata(&path).map_or(0, |m| {
            use std::os::unix::fs::MetadataExt;
            m.mtime().clamp(0, i64::from(u32::MAX)) as u32
        });
        let complete = format!("{typed_dir}{lossy}{}", if is_dir { "/" } else { "" });
        rows.push((
            !is_dir,
            low,
            Row {
                path,
                dir: is_dir,
                mtime,
                words: if prefix.is_empty() {
                    Vec::new()
                } else {
                    vec![prefix.clone().into_bytes()]
                },
                complete: Some(complete),
            },
        ));
    }
    rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    rows.into_iter().take(ROWS).map(|r| r.2).collect()
}

/// The first row shown stays first while it is still found, once it has
/// been seen for [`HOLD`]: what someone is about to press does not move.
pub fn hold_first(before: &[Row], shown_for: Option<Duration>, mut rows: Vec<Row>) -> Vec<Row> {
    let Some(first) = before.first() else { return rows };
    if shown_for.is_none_or(|d| d < HOLD) {
        return rows;
    }
    if let Some(i) = rows.iter().position(|r| r.path == first.path)
        && i > 0
    {
        let r = rows.remove(i);
        rows.insert(0, r);
    }
    rows
}

fn query(inner: &Arc<Inner>, seq: u64, text: &str) {
    inner.queries.store(seq, Ordering::Relaxed);
    let q = text.trim_start();
    let home = inner.places.home.clone();
    let rows = if q.chars().count() < 2 || !inner.on.load(Ordering::Relaxed) {
        Vec::new()
    } else if is_path(q) {
        complete(q, home.as_deref())
    } else {
        search(inner, q)
    };
    push(inner, seq, text, rows, false);
    let locate = inner.config.lock().unwrap().locate;
    if locate && inner.on.load(Ordering::Relaxed) && q.chars().count() >= 3 && !is_path(q) {
        let (inner, text) = (inner.clone(), text.to_owned());
        let _ = std::thread::Builder::new()
            .name("files-locate".into())
            .spawn(move || locate_more(&inner, seq, &text));
    }
}

/// The best rows of the index for these words.
fn search(inner: &Inner, q: &str) -> Vec<Row> {
    let words = rank::words(q);
    let now = now_secs();
    let found: Vec<(PathBuf, bool, u32, u32)> = {
        let ix = inner.index.read().unwrap();
        ix.search(&words, now as u32, CANDIDATES, SEARCH_THREADS)
            .into_iter()
            .map(|f| {
                let e = ix.entry(f.id);
                (ix.path(f.id), e.flags & DIR != 0, e.mtime, f.score)
            })
            .collect()
    };
    let mut opened = inner.opened.lock().unwrap();
    let opened = opened.get_or_insert_with(|| load_opened(&inner.places));
    let mut scored: Vec<(u32, PathBuf, bool, u32)> = found
        .into_iter()
        .map(|(p, dir, mtime, score)| {
            let lift = opened
                .0
                .get(&p.to_string_lossy().into_owned())
                .map_or(0, |(n, t)| rank::opened(*n, *t, now));
            (score + lift, p, dir, mtime)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut rows = Vec::new();
    for (_, path, dir, _) in scored {
        // Looked at now: gone since is not shown, and the time is today's.
        let Ok(m) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        use std::os::unix::fs::MetadataExt;
        rows.push(Row {
            path,
            dir,
            mtime: m.mtime().clamp(0, i64::from(u32::MAX)) as u32,
            words: words.clone(),
            complete: None,
        });
        if rows.len() == ROWS {
            break;
        }
    }
    rows
}

/// `plocate` asked for the rest of the home folder, after the index's
/// rows; added below them if the words are still the ones typed.
fn locate_more(inner: &Arc<Inner>, seq: u64, text: &str) {
    let Some(home) = inner.places.home.clone() else { return };
    let words = rank::words(text);
    let Some(longest) = words.iter().max_by_key(|w| w.len()) else {
        return;
    };
    let Ok(child) = std::process::Command::new("plocate")
        .args(["-i", "-l", "400", "--"])
        .arg(OsStr::from_bytes(longest))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return;
    };
    let out = wait_output(child, Duration::from_secs(3));
    if inner.queries.load(Ordering::Relaxed) != seq {
        return;
    }
    let roots: Vec<PathBuf> = inner.index.read().unwrap().roots.clone();
    let config = inner.config.lock().unwrap().clone();
    let rules = Rules::new(&config, &home, &[]);
    let mut more = Vec::new();
    for line in out.split(|&b| b == b'\n') {
        let path = PathBuf::from(OsStr::from_bytes(line));
        let Ok(rel) = path.strip_prefix(&home) else { continue };
        if line.is_empty() || roots.iter().any(|r| path.starts_with(r)) {
            continue;
        }
        let mut dir = home.clone();
        let mut skip = false;
        for c in rel.iter() {
            if rules.skips(&dir, c.as_bytes()) {
                skip = true;
                break;
            }
            dir.push(c);
        }
        let name = path.file_name().map(|n| n.as_bytes().to_vec()).unwrap_or_default();
        let lower = String::from_utf8_lossy(&name).to_lowercase();
        if skip
            || !words
                .iter()
                .all(|w| rank::match_word(w, &name, lower.as_bytes()).is_some())
        {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        use std::os::unix::fs::MetadataExt;
        more.push(Row {
            dir: m.is_dir(),
            mtime: m.mtime().clamp(0, i64::from(u32::MAX)) as u32,
            path,
            words: words.clone(),
            complete: None,
        });
        if more.len() == ROWS {
            break;
        }
    }
    if more.is_empty() {
        return;
    }
    let rows = {
        let s = inner.shown.lock().unwrap();
        if s.seq != seq {
            return;
        }
        let mut rows = s.rows.clone();
        for r in more {
            if rows.len() < ROWS && !rows.iter().any(|x| x.path == r.path) {
                rows.push(r);
            }
        }
        rows
    };
    push(inner, seq, text, rows, true);
}

/// A child's output, killed after `limit`.
fn wait_output(mut child: std::process::Child, limit: Duration) -> Vec<u8> {
    use std::io::Read;
    let mut out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.take(4 << 20).read_to_end(&mut b);
        }
        b
    });
    let end = Instant::now() + limit;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    reader.join().unwrap_or_default()
}

/// After the index changed: the words shown are looked for again.
fn refresh(inner: &Arc<Inner>) {
    let (seq, q) = {
        let s = inner.shown.lock().unwrap();
        (s.seq, s.query.clone())
    };
    let t = q.trim_start();
    if t.chars().count() < 2 || is_path(t) {
        return;
    }
    let rows = search(inner, t);
    push(inner, seq, &q, rows, true);
}

/// Tells the launcher these rows for these words. `again`: the same words
/// as the last time (a refresh), so the first row shown holds its place.
fn push(inner: &Inner, seq: u64, q: &str, rows: Vec<Row>, again: bool) {
    let home = inner.places.home.clone();
    let mut s = inner.shown.lock().unwrap();
    if seq < s.seq {
        return;
    }
    let rows = if again && s.query == q {
        hold_first(&s.rows, s.at.map(|t| t.elapsed()), rows)
    } else {
        rows
    };
    if again && s.query == q && s.rows == rows {
        return;
    }
    s.round += 1;
    let round = s.round;
    let json: Vec<serde_json::Value> = rows.iter().map(|r| row_json(r, home.as_deref())).collect();
    s.lists
        .push_back((round, rows.iter().map(|r| r.path.clone()).collect()));
    while s.lists.len() > 16 {
        s.lists.pop_front();
    }
    if s.query != q || s.rows.first().map(|r| &r.path) != rows.first().map(|r| &r.path) {
        s.at = Some(Instant::now());
    }
    s.seq = seq;
    s.query = q.to_owned();
    s.rows = rows;
    let on = inner.on.load(Ordering::Relaxed);
    inner
        .feed
        .set(vec![format!("fact files.on {on}"), hits_line(q, round, &json)]);
}

/// A row as the launcher draws it: the name in three parts (before the
/// match, the match, after), the folder it is in, its time, its glyph and
/// what is read out.
fn row_json(r: &Row, home: Option<&Path>) -> serde_json::Value {
    let raw = r.path.file_name().map(|n| n.as_bytes()).unwrap_or(b"/");
    let name = open::shown(raw);
    let (pre, mid, post) = highlight(&name, &r.words);
    let folder = r
        .path
        .parent()
        .map(|p| open::folder_shown(p, home, 44))
        .unwrap_or_default();
    let kind = open::Kind::of(raw, r.dir);
    serde_json::json!({
        "name": name,
        "pre": pre,
        "mid": mid,
        "post": post,
        "where": folder,
        "t": r.mtime,
        "g": kind.glyph().to_string(),
        "dir": r.dir,
        "say": format!("{name}, {} in {folder}", kind.word()),
        "complete": r.complete.clone().unwrap_or_default(),
    })
}

/// The name cut round the best match of the words (none: all in `post`);
/// a long start shortened to its end.
pub fn highlight(name: &str, words: &[Vec<u8>]) -> (String, String, String) {
    let lower = name.to_lowercase();
    let best = (lower.len() == name.len())
        .then(|| {
            words
                .iter()
                .filter_map(|w| rank::match_word(w, name.as_bytes(), lower.as_bytes()))
                .filter(|h| h.score > rank::LETTERS || h.end - h.start <= 64)
                .max_by_key(|h| h.score)
        })
        .flatten()
        .filter(|h| name.is_char_boundary(h.start) && name.is_char_boundary(h.end) && h.end > h.start);
    let Some(h) = best else {
        return (String::new(), String::new(), name.to_owned());
    };
    let mut pre = name[..h.start].to_owned();
    if pre.chars().count() > 24 {
        let tail: String = pre
            .chars()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        pre = format!("…{tail}");
    }
    (pre, name[h.start..h.end].to_owned(), name[h.end..].to_owned())
}

/// The launcher's order on row `i` of generation `round`, given on `from`.
fn act(inner: &Arc<Inner>, what: &str, round: u64, i: usize, token: Option<String>, from: Option<String>) {
    let path = {
        let s = inner.shown.lock().unwrap();
        s.lists
            .iter()
            .find(|(g, _)| *g == round)
            .and_then(|(_, l)| l.get(i).cloned())
    };
    let Some(path) = path else {
        eprintln!("victi-shell: files: the launcher named row {i} of list {round}, which is not there");
        return;
    };
    match what {
        "copy" => {
            if let Some(f) = inner.copy.lock().unwrap().as_ref() {
                f(path.as_os_str().as_bytes().to_vec());
            }
        }
        "reveal" => {
            std::thread::spawn(move || {
                if let Err(e) = open::reveal(&path, token.as_deref(), from.as_deref()) {
                    eprintln!("victi-shell: files: cannot show {}: {e}", path.display());
                }
            });
        }
        _ => {
            remember_opened(inner, &path);
            std::thread::spawn(move || {
                let r = match open::how(&path, &open::opener) {
                    open::How::Run(words) => crate::exec::spawn_activated(&words, token.as_deref(), from.as_deref())
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                    open::How::Reveal => open::reveal(&path, token.as_deref(), from.as_deref()),
                };
                if let Err(e) = r {
                    eprintln!("victi-shell: files: cannot open {}: {e}", path.display());
                }
            });
        }
    }
}

fn load_opened(places: &Places) -> Opened {
    places
        .state
        .as_ref()
        .and_then(|d| std::fs::read(d.join("files-opened.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn remember_opened(inner: &Inner, path: &Path) {
    let mut guard = inner.opened.lock().unwrap();
    let opened = guard.get_or_insert_with(|| load_opened(&inner.places));
    let e = opened.0.entry(path.to_string_lossy().into_owned()).or_insert((0, 0));
    e.0 = e.0.saturating_add(1);
    e.1 = now_secs();
    if opened.0.len() > OPENED_MAX {
        let mut by_age: Vec<(u64, String)> = opened.0.iter().map(|(k, v)| (v.1, k.clone())).collect();
        by_age.sort();
        for (_, k) in by_age.into_iter().take(opened.0.len() - OPENED_MAX) {
            opened.0.remove(&k);
        }
    }
    if let Some(d) = &inner.places.state
        && let Ok(text) = serde_json::to_vec(&*opened)
    {
        let _ = store::write_private(&d.join("files-opened.json"), &text);
    }
}

#[cfg(test)]
mod tests;
