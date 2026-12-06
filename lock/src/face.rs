//! The look's face for the lock (victi-session's docs/looks.md, "Faces";
//! victi-config's `look::face`): a scene of the look's, layout and style
//! only, shown under the lock's own password field.
//!
//! The lock's own scene (`lock.scn`) always runs: its backdrop on the lock
//! surface and its field on the card's subsurface. A face is layered in
//! between, on a subsurface of its own per monitor, below the card: it
//! draws the clock, the date, the avatar, the messages, the battery, the
//! wallpaper's treatment, and it says where the field goes. It is given
//! read-only facts and texts (victi-config's `LOCK_FACTS`, `LOCK_TEXTS`),
//! never a key, never the pointer, never the count of what is typed; it
//! cannot draw over the field, which is above it. Anything wrong with it
//! takes it away and leaves the lock's own face, which was underneath all
//! along: so a face that fails, hangs or is slow never leaves the screen
//! unlocked or blank.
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

use victi_config::look;

pub use crate::faceshow::{Face, Leftover, Running, check_main};

/// The field's size at 11 pt, when a face does not ask for another.
pub const FIELD: (f64, f64) = (312.0, 40.0);
/// Where the field's centre is, as fractions of the monitor, when a face
/// does not say.
pub const FIELD_AT: (f64, f64) = (0.5, 0.62);
/// Room round the field on the card's subsurface (its focus ring, the shake).
pub const FIELD_MARGIN: i32 = 16;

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
/// its style written into a copy of the lock's scene, and its face checked,
/// copied, compiled. Anything that fails is said and left out: the lock's
/// own scene and face are always there.
pub fn prepare(base: &Path, config_dir: Option<&Path>) -> Prepared {
    let id = config_dir
        .and_then(|d| victi_config::load_dir::<victi_config::SharedConfig>(d).ok())
        .map(|c| c.look.id)
        .unwrap_or_else(|| look::DEFAULT_ID.to_owned());
    let mut out = Prepared::plain(base);
    out.look = id.clone();
    let l = match look::find(&id) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("victi-lock: the look's style is not used: {e}; the lock's own scene instead");
            return out;
        }
    };
    if l.manifest.style.is_empty() && l.manifest.face.lock.is_none() {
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
    if let (Some(rel), Some(look_dir)) = (&l.manifest.face.lock, &l.dir) {
        match crate::faceshow::load(&id, look_dir, rel, root, &l.manifest.style, &dir.join("face")) {
            Ok(face) => {
                face.request_said();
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
        if let Ok(l) = look::find(&self.current.look)
            && let Some(d) = &l.dir
        {
            dirs.push(d.clone());
            if let Some(rel) = &l.manifest.face.lock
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

/// The battery for the face (`battery.present`, `battery.level`,
/// `battery.charging`): the system's first battery that powers it (not a
/// mouse's), from /sys/class/power_supply.
pub fn battery() -> [(&'static str, String); 3] {
    battery_in(Path::new("/sys/class/power_supply"))
}

fn battery_in(root: &Path) -> [(&'static str, String); 3] {
    let read = |p: PathBuf| {
        std::fs::read_to_string(p)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default()
    };
    let mut found = None;
    if let Ok(dir) = std::fs::read_dir(root) {
        let mut names: Vec<PathBuf> = dir.flatten().map(|e| e.path()).collect();
        names.sort();
        for p in names {
            if read(p.join("type")) == "Battery" && read(p.join("scope")) != "Device" && read(p.join("present")) != "0"
            {
                let level: u32 = read(p.join("capacity")).parse().unwrap_or(0);
                let charging = matches!(read(p.join("status")).as_str(), "Charging" | "Full");
                found = Some((level.min(100), charging));
                break;
            }
        }
    }
    let (present, (level, charging)) = match found {
        Some(f) => (true, f),
        None => (false, (0, false)),
    };
    [
        ("battery.present", present.to_string()),
        ("battery.level", level.to_string()),
        ("battery.charging", charging.to_string()),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_is_the_systems_not_a_mouses() {
        let t = tempfile::tempdir().unwrap();
        let w = |p: &str, v: &str| {
            let p = t.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        assert_eq!(battery_in(t.path())[0].1, "false");
        w("AC/type", "Mains\n");
        w("hidpp_battery_0/type", "Battery\n");
        w("hidpp_battery_0/scope", "Device\n");
        w("hidpp_battery_0/capacity", "12\n");
        assert_eq!(battery_in(t.path())[0].1, "false");
        w("BAT0/type", "Battery\n");
        w("BAT0/capacity", "87\n");
        w("BAT0/status", "Charging\n");
        let b = battery_in(t.path());
        assert_eq!(b[0].1, "true");
        assert_eq!(b[1].1, "87");
        assert_eq!(b[2].1, "true");
    }
}
