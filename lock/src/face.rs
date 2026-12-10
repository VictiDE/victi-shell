//! The look's face for the lock (victi-session's docs/looks.md, "Faces";
//! victi-config's `look::face`): a scene of the look's, layout and style
//! only, for everything around the lock's own zone.
//!
//! The lock's own scene (`lock.scn`) always runs, and the session is locked
//! and shown with it before any face starts. A face is drawn by a worker
//! process of its own (src/facework.rs, shut in by src/facebox.rs, shown by
//! src/facerelay.rs) on a subsurface per monitor, between the lock's
//! backdrop and its zone: the zone (the field, what happened, Caps Lock and
//! the layout) is the lock's, drawn last on its own opaque plate at the
//! place the look chose from a fixed few (`[lock] anchor`). The face is
//! told read-only facts and texts (victi-config's `LOCK_FACTS`,
//! `LOCK_TEXTS`), never a key, never the pointer, never the count of what is
//! typed, the failures or Caps Lock. Anything wrong with it takes it away and
//! leaves the lock's own face, which is underneath all along: so a face that
//! fails, hangs, is slow or eats memory never leaves the screen unlocked or
//! blank, and the keyboard is the lock's throughout.
//!
//! **Warm.** The daemon checks and loads the face when the look changes
//! (victi.toml's `[look] id`, the look's folder, watched with inotify:
//! [`Warm`]), not at lock time: the look's checks (src/faceshow.rs, in a
//! process of its own, with a time limit, so a face that makes the compiler panic
//! or loop takes nothing of the lock's with it), the copy into the lock's
//! own folder, the scene compiled. At a lock only what is cheap is done
//! again, on the scene's thread (the lock is asked of the compositor
//! first): the look's face folder must still be what was checked, or the
//! face is refused for that lock and checked again.

use std::{
    io::Read,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

use victi_config::look::{self, manifest::FaceOf};

pub use crate::faceshow::{Face, battery, check_main};

/// What a lock shows: the lock's scene (the look's restyled copy, or the
/// lock's own) and the look's face, if it has one that passed.
pub struct Prepared {
    /// The scene to lock with.
    pub scene: PathBuf,
    pub face: Option<Arc<Face>>,
    /// The look's id.
    pub look: String,
    /// The folder of this preparation's copies (removed with it).
    dir: Option<PathBuf>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

impl Prepared {
    /// The lock's own scene, no look.
    pub fn plain(base: &Path) -> Prepared {
        Prepared {
            scene: base.to_owned(),
            face: None,
            look: look::DEFAULT_ID.to_owned(),
            dir: None,
        }
    }
}
static PREPARED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Prepares what the look in `config_dir`'s victi.toml asks of the lock:
/// its style written into a copy of the lock's scene, and its face (unless
/// `[lock] follow_look` is off) checked, copied, compiled apart. Anything
/// that fails is said and left out: the lock's own scene and face are
/// always there.
pub fn prepare(base: &Path, config_dir: Option<&Path>) -> Prepared {
    let id = config_dir
        .and_then(|d| victi_config::load_dir::<victi_config::SharedConfig>(d).ok())
        .map(|c| c.look.id)
        .unwrap_or_else(|| look::DEFAULT_ID.to_owned());
    let follow = crate::lock_config(config_dir).follow_look;
    let mut out = Prepared::plain(base);
    out.look = id.clone();
    let l = match look::derived::find_effective(&id) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("victi-lock: the look's style is not used: {e}; the lock's own scene instead");
            return out;
        }
    };
    let wants_face = follow && l.manifest.lock.face.is_some();
    if !follow && l.manifest.lock.face.is_some() {
        eprintln!("victi-lock: the look {id} has a face; the lock does not follow the look ([lock] follow_look)");
    }
    if l.manifest.style.is_empty() && !wants_face {
        return out;
    }
    let Some(runtime) = crate::control::runtime_dir() else {
        eprintln!("victi-lock: no runtime directory of the user's alone: the look's style and face are not used");
        return out;
    };
    let n = PREPARED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = runtime
        .join(format!("victi-lock-{}", std::process::id()))
        .join(format!("look-{n}"));
    out.dir = Some(dir.clone());
    let Some(root) = base.parent().and_then(Path::parent) else {
        eprintln!("victi-lock: the lock's scene is not in a folder of scenes; the look is not used");
        return out;
    };
    if !l.manifest.style.is_empty() {
        match crate::look::prepare(root, &dir.join("style"), &l.manifest.style) {
            Ok(()) => out.scene = dir.join("style/lock/lock.scn"),
            Err(e) => eprintln!("victi-lock: the look's style is not used: {e}; the lock's own scene instead"),
        }
    }
    if let (true, Some(look_dir)) = (wants_face, &l.dir) {
        match crate::faceshow::load(&id, look_dir, &l.manifest, FaceOf::Lock, root, &dir.join("face")) {
            Ok(face) => {
                face.ready_said();
                out.face = Some(Arc::new(face));
            }
            Err(e) => {
                eprintln!("victi-lock: the face of the look {id} is not used: {e}; the lock's own face instead");
                println!("face refused");
            }
        }
    }
    out
}
// ── the daemon's warm face ───────────────────────────────────────────

/// The daemon's look and face, prepared ahead of the lock and again when
/// the look changes: victi.toml (its `[look] id`), the looks' folders and
/// the active look's own folder are watched (inotify), and a change
/// prepares everything again on a thread of its own, a moment later.
pub struct Warm {
    base: PathBuf,
    config_dir: Option<PathBuf>,
    current: Arc<Prepared>,
    inotify: Option<OwnedFd>,
    /// The folders watched, and their watches.
    watches: Vec<(PathBuf, i32)>,
    due: Option<Instant>,
    working: Option<(Receiver<Prepared>, UnixStream)>,
}

/// How long after a change the look is prepared again (an install writes
/// several files).
const SETTLE: Duration = Duration::from_millis(300);

impl Warm {
    /// Starts the first preparation at once.
    pub fn new(base: &Path, config_dir: Option<&Path>) -> Warm {
        // SAFETY: a plain system call; the descriptor is owned from here.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        let inotify = if fd >= 0 {
            // SAFETY: a fresh descriptor, owned from here.
            Some(unsafe { OwnedFd::from_raw_fd(fd) })
        } else {
            eprintln!(
                "victi-lock: cannot watch the look ({}); it is read at start only",
                std::io::Error::last_os_error()
            );
            None
        };
        let mut w = Warm {
            base: base.to_owned(),
            config_dir: config_dir.map(Path::to_owned),
            current: Arc::new(Prepared::plain(base)),
            inotify,
            watches: Vec::new(),
            due: Some(Instant::now()),
            working: None,
        };
        w.watch();
        w.poll();
        w
    }

    /// What the next lock shows.
    pub fn current(&self) -> Arc<Prepared> {
        self.current.clone()
    }

    /// Prepares again soon (a lock found the face changed).
    pub fn refresh(&mut self) {
        self.due = Some(Instant::now());
    }

    /// Descriptors that wake the loop.
    pub fn fds(&self) -> Vec<RawFd> {
        let mut out = Vec::new();
        if let Some(i) = &self.inotify {
            out.push(i.as_raw_fd());
        }
        if let Some((_, wake)) = &self.working {
            out.push(wake.as_raw_fd());
        }
        out
    }

    /// When the loop must look again, if it must.
    pub fn next_wake(&self) -> Option<Instant> {
        if self.working.is_some() { None } else { self.due }
    }

    /// Reads what changed, takes a preparation that is done, starts one that is due.
    pub fn poll(&mut self) {
        if self.drain_inotify() {
            self.due = Some(Instant::now() + SETTLE);
        }
        if let Some((rx, wake)) = &self.working {
            match rx.try_recv() {
                Ok(p) => {
                    let mut b = [0u8; 8];
                    let _ = (&*wake).read(&mut b);
                    self.working = None;
                    self.current = Arc::new(p);
                    self.watch();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("victi-lock: preparing the look failed; the lock's own scene and face");
                    self.working = None;
                }
            }
        }
        if self.working.is_none() && self.due.is_some_and(|d| Instant::now() >= d) {
            self.due = None;
            self.start();
        }
    }

    fn start(&mut self) {
        let (tx, rx) = channel();
        let Ok((wake, ring)) = UnixStream::pair() else {
            return;
        };
        let _ = wake.set_nonblocking(true);
        let (base, config) = (self.base.clone(), self.config_dir.clone());
        let spawned = std::thread::Builder::new().name("lock-look".into()).spawn(move || {
            let p = prepare(&base, config.as_deref());
            match &p.face {
                Some(_) => println!("face ready"),
                None => println!("face none"),
            }
            let _ = tx.send(p);
            use std::io::Write;
            let _ = (&ring).write_all(&[1]);
        });
        if spawned.is_ok() {
            self.working = Some((rx, wake));
        }
    }

    /// Whether anything watched changed (the events read and dropped; a
    /// watch taken away, `IN_IGNORED`, is not a change).
    fn drain_inotify(&mut self) -> bool {
        let Some(fd) = &self.inotify else {
            return false;
        };
        let mut any = false;
        let mut buf = [0u8; 4096];
        loop {
            // SAFETY: reading into our own buffer of that length.
            let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            let n = n as usize;
            let head = std::mem::size_of::<libc::inotify_event>();
            let mut at = 0;
            while at + head <= n {
                // SAFETY: the kernel wrote whole events; read unaligned from our buffer.
                let e: libc::inotify_event = unsafe { std::ptr::read_unaligned(buf[at..].as_ptr().cast()) };
                if e.mask & libc::IN_IGNORED == 0 {
                    any = true;
                }
                at += head + e.len as usize;
            }
        }
        any
    }

    /// Watches what decides the look: victi.toml's folder, the looks'
    /// folders, the active look's folder and its face's folder.
    fn watch(&mut self) {
        let Some(fd) = &self.inotify else {
            return;
        };
        let mut dirs: Vec<PathBuf> = Vec::new();
        dirs.extend(self.config_dir.clone());
        dirs.extend(look::user_dir());
        dirs.extend(look::system_dirs());
        if let Ok(l) = look::derived::find_effective(&self.current.look)
            && let Some(d) = &l.dir
        {
            dirs.push(d.clone());
            if let Some(rel) = &l.manifest.lock.face
                && let Some((folder, _)) = rel.rsplit_once('/')
            {
                dirs.push(d.join(folder));
            }
        }
        let mask = libc::IN_CLOSE_WRITE
            | libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF
            | libc::IN_ATTRIB;
        // Those no longer watched go; those watched already stay as they are.
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.watches)
            .into_iter()
            .partition(|(p, _)| dirs.contains(p));
        for (_, wd) in gone {
            // SAFETY: a watch of ours on our descriptor.
            unsafe { libc::inotify_rm_watch(fd.as_raw_fd(), wd) };
        }
        self.watches = keep;
        for d in dirs {
            if self.watches.iter().any(|(p, _)| *p == d) {
                continue;
            }
            let Ok(c) = std::ffi::CString::new(d.as_os_str().as_encoded_bytes()) else {
                continue;
            };
            // SAFETY: a valid C string and our descriptor.
            let wd = unsafe { libc::inotify_add_watch(fd.as_raw_fd(), c.as_ptr(), mask) };
            if wd >= 0 {
                self.watches.push((d, wd));
            }
        }
    }
}
