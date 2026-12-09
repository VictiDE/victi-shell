//! A face on the screen, from the program's side (the lock's, the login
//! screen's: this file is compiled into both). The face runs in a worker
//! process of its own (src/facework.rs, shut in by src/facebox.rs); this
//! starts it, tells it the contract's values, and shows what it draws on
//! the face's surface of each monitor, below the program's own zone.
//!
//! **Nothing of the worker is trusted.** Each packet is read strictly
//! (src/facewire.rs); shared memory is taken only sealed against shrinking
//! (`F_SEAL_SHRINK`, so the compositor never reads past its end) and only as
//! large as it says; a buffer only inside its memory, in ARGB8888 or
//! XRGB8888, at most [`MAX_BUFFERS`] of them; a frame only as large as its
//! monitor and in whole pixels at its scale. So nothing the worker sends can
//! become a protocol error on the program's connection. Anything else ends
//! the face ([`Relay::trouble`]).
//!
//! **Budgets.** The worker starts with limits it cannot raise: memory
//! ([`DATA_LIMIT`], `RLIMIT_DATA`; and its resident size is looked at with
//! each answer, [`RSS_LIMIT`]), time on the processor (`RLIMIT_CPU`: a few
//! seconds to start, [`CPU_START`], and more for each change it is told,
//! [`CPU_PER_CHANGE`], or for each second it moves, [`CPU_PER_MOVING_SECOND`]:
//! a face that keeps the processor busy is ended by the kernel, with no
//! timer here), its first frame within [`FIRST_FRAME`], and every change
//! drawn within [`ANSWER`] (`Down::Ping`, answered by each copy's render
//! between its frames). Its niceness is 10 and the out-of-memory killer
//! takes it first.
//!
//! **Pacing.** The program is the face's clock: a frame callback is passed
//! to the worker only within [`WINDOW`] of a change it was told (the minute,
//! the battery, a monitor's size), or, for a face that declares
//! `motion = "continuous"`, at most [`FPS`] a second and not while paused
//! (on battery, monitors off, reduced motion). A commit outside that is held
//! and shown with the next change. So a still face at rest costs one frame
//! a minute, as the program's own face does.

use std::{
    collections::{BTreeMap, HashMap},
    os::fd::{AsFd, AsRawFd, OwnedFd, RawFd},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use wayland_client::{
    Dispatch, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer, wl_callback::WlCallback, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};

use crate::facewire::{self, Attach, Down, Got, Up};

/// The first frame of every monitor's copy must come within this.
pub const FIRST_FRAME: Duration = Duration::from_secs(4);

/// [`FIRST_FRAME`], or in the test build (feature `test-auth`, never
/// installed) `VICTI_LOCK_TEST_FACE_PATIENCE_MS`: the end-to-end tests run
/// many sessions on a machine that is often busy, where a debug build's
/// worker can take longer over its first frame; the test of a face that
/// is late keeps the real patience.
fn first_frame() -> Duration {
    #[cfg(feature = "test-auth")]
    if let Some(ms) = std::env::var("VICTI_LOCK_TEST_FACE_PATIENCE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Duration::from_millis(ms);
    }
    FIRST_FRAME
}
/// What the face is told must be drawn within this.
pub const ANSWER: Duration = Duration::from_millis(2500);
/// How long after a change a still face may draw.
pub const WINDOW: Duration = Duration::from_millis(1500);
/// Outside those windows a still face shows at most one frame in this long
/// (a picture it finished loading, letters laid out late): never more than
/// a frame every two seconds of undeclared motion.
pub const STILL_GAP: Duration = Duration::from_secs(2);
/// The most frames a second of a face that moves.
pub const FPS: u32 = 30;
/// The worker's memory (`RLIMIT_DATA`).
pub const DATA_LIMIT: u64 = 1536 << 20;
/// The worker's resident size, looked at with each answer.
pub const RSS_LIMIT: u64 = 768 << 20;
/// Seconds on the processor the worker has to start and draw its first frames.
pub const CPU_START: f64 = 8.0;
/// More for each change it is told.
pub const CPU_PER_CHANGE: f64 = 1.0;
/// More for each second a moving face moves.
pub const CPU_PER_MOVING_SECOND: f64 = 1.0;
/// The most shared memory pools and buffers the worker may have.
pub const MAX_POOLS: usize = 64;
pub const MAX_BUFFERS: usize = 64;
/// The largest shared memory pool.
pub const MAX_POOL: u64 = 512 << 20;
/// The most packets a second before the worker is ended for saying too much.
pub const MAX_RATE: u32 = 4000;

/// What the program's compositor says about the face's buffers and frames.
#[derive(Clone, Default)]
pub struct Notes(Arc<Mutex<Vec<Note>>>);

enum Note {
    Released(u32),
    Frame(u8, u32),
}

/// A face buffer's user data on the program's connection.
pub struct BufData {
    id: u32,
    notes: Notes,
}

impl BufData {
    /// `wl_buffer.release`.
    pub fn released(&self) {
        self.notes.0.lock().unwrap().push(Note::Released(self.id));
    }
}

/// A face's frame callback's user data on the program's connection.
pub struct FrameData {
    slot: u8,
    notes: Notes,
}

impl FrameData {
    /// `wl_callback.done`.
    pub fn done(&self, time: u32) {
        self.notes.0.lock().unwrap().push(Note::Frame(self.slot, time));
    }
}

/// A commit of the worker's, not shown yet.
struct Held {
    attach: Attach,
    scale: u32,
    frame: bool,
    damage: Vec<[i32; 4]>,
}

struct Slot {
    surface: WlSurface,
    size: (u32, u32),
    scale: u32,
    held: Option<Held>,
    /// A frame callback that came while the face may not draw: passed on
    /// when it may.
    owed: Option<u32>,
    last_frame: Option<Instant>,
    /// It has sent a frame with a buffer.
    drawn: bool,
}

struct Pool {
    wl: WlShmPool,
    size: u64,
    file: u64,
}

struct Buf {
    wl: WlBuffer,
    w: u32,
    h: u32,
}

/// How the face is to be started.
pub struct Start<'a> {
    /// The face's own copy and its scene in it.
    pub folder: &'a std::path::Path,
    pub scene: &'a std::path::Path,
    /// Single files it may read: the wallpaper, the user's picture.
    pub read: Vec<std::path::PathBuf>,
    /// It declared continuous motion.
    pub moving: bool,
    /// Reduced motion.
    pub still: bool,
    /// The contract: the names it may be told (facts, texts).
    pub facts: &'static [&'static str],
    pub texts: &'static [&'static str],
}

/// The face, while it is shown: its worker, and what it draws on each
/// monitor's face surface.
pub struct Relay<D> {
    child: Option<Child>,
    pid: i32,
    sock: OwnedFd,
    qh: QueueHandle<D>,
    shm: WlShm,
    notes: Notes,
    pools: HashMap<u32, Pool>,
    buffers: HashMap<u32, Buf>,
    slots: HashMap<u8, Slot>,
    values: BTreeMap<(bool, String), String>,
    on_values: HashMap<(u8, String), String>,
    facts: &'static [&'static str],
    texts: &'static [&'static str],
    started: Instant,
    /// How long its first frame may take ([`FIRST_FRAME`]).
    patience: Duration,
    window_until: Option<Instant>,
    moving: bool,
    paused: bool,
    revealed: bool,
    dirty: bool,
    /// When a still face last showed a frame outside a window.
    last_still: Option<Instant>,
    ping: Option<(u32, Instant)>,
    pings: u32,
    cpu: f64,
    moving_counted: Instant,
    rate: (Instant, u32),
    broken: Option<String>,
    /// What the worker said when it failed, if it said.
    said: Option<String>,
    /// How many frames were passed to it (for the idle numbers).
    pub frames: u64,
}

impl<D> Relay<D>
where
    D: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, BufData> + Dispatch<WlCallback, FrameData> + 'static,
{
    /// Starts the worker (this program, `--face-worker`).
    pub fn spawn(start: &Start, qh: &QueueHandle<D>, shm: &WlShm) -> Result<Relay<D>, String> {
        let (ours, theirs) = facewire::pair().map_err(|e| format!("no socket pair: {e}"))?;
        let exe = std::env::current_exe().map_err(|e| format!("cannot find the program: {e}"))?;
        let args = crate::facework::Args {
            folder: start.folder.to_owned(),
            scene: start.scene.to_owned(),
            still: start.still,
            read: start.read.clone(),
        };
        let mut command = Command::new(exe);
        command
            .args(args.to_args())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .env("MESA_SHADER_CACHE_DISABLE", "true")
            .env("LP_NUM_THREADS", "2");
        for keep in ["VK_ICD_FILENAMES", "VK_DRIVER_FILES", "PLEAMAR_GPU", "RUST_BACKTRACE"] {
            if let Some(v) = std::env::var_os(keep) {
                command.env(keep, v);
            }
        }
        let fd = theirs.as_raw_fd();
        let cpu = CPU_START;
        // SAFETY: only async-signal-safe system calls between fork and exec.
        unsafe {
            use std::os::unix::process::CommandExt;
            command.pre_exec(move || {
                if fd == crate::facework::WIRE_FD {
                    libc::fcntl(fd, libc::F_SETFD, 0);
                } else if libc::dup2(fd, crate::facework::WIRE_FD) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                libc::syscall(libc::SYS_close_range, 4u32, u32::MAX, 0u32);
                let limit = |r, cur: u64, max: u64| {
                    let l = libc::rlimit {
                        rlim_cur: cur as libc::rlim_t,
                        rlim_max: max as libc::rlim_t,
                    };
                    libc::setrlimit(r, &l);
                };
                limit(libc::RLIMIT_DATA, DATA_LIMIT, DATA_LIMIT);
                // The hard limit stays far: the program moves the soft one,
                // which only a privileged process could move past the hard.
                limit(libc::RLIMIT_CPU, cpu.ceil() as u64, 7 * 24 * 3600);
                limit(libc::RLIMIT_CORE, 0, 0);
                // Its frames are memory files it grows (`ftruncate`): a file
                // as large as a pool may be, no larger. Landlock leaves it
                // nothing else to write.
                limit(libc::RLIMIT_FSIZE, MAX_POOL, MAX_POOL);
                libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                let adj = libc::open(c"/proc/self/oom_score_adj".as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
                if adj >= 0 {
                    libc::write(adj, b"1000".as_ptr().cast(), 4);
                    libc::close(adj);
                }
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
        let child = command.spawn().map_err(|e| format!("cannot start its worker: {e}"))?;
        drop(theirs);
        let now = Instant::now();
        Ok(Relay {
            pid: child.id() as i32,
            child: Some(child),
            sock: ours,
            qh: qh.clone(),
            shm: shm.clone(),
            notes: Notes::default(),
            pools: HashMap::new(),
            buffers: HashMap::new(),
            slots: HashMap::new(),
            values: BTreeMap::new(),
            on_values: HashMap::new(),
            facts: start.facts,
            texts: start.texts,
            started: now,
            patience: first_frame(),
            window_until: Some(now + first_frame()),
            moving: start.moving,
            paused: false,
            revealed: false,
            dirty: false,
            last_still: None,
            ping: None,
            pings: 0,
            cpu,
            moving_counted: now,
            rate: (now, 0),
            broken: None,
            said: None,
            frames: 0,
        })
    }

    /// The worker's process id.
    pub fn pid(&self) -> i32 {
        self.pid
    }

    fn send(&mut self, d: &Down) {
        if self.broken.is_some() {
            return;
        }
        if let Err(e) = facewire::send(self.sock.as_raw_fd(), &d.encode(), None, false) {
            self.broken = Some(match e.kind() {
                std::io::ErrorKind::WouldBlock => "it does not read what it is told".into(),
                _ => format!("it cannot be told anything ({e})"),
            });
        }
    }

    /// Tells every copy a value of the contract (anything else is not sent).
    pub fn set(&mut self, text: bool, name: &str, value: &str) {
        let allowed = if text { self.texts } else { self.facts };
        if allowed.contains(&name) {
            self.tell(text, name, value);
        }
    }

    /// Tells every copy one of the theme's values (lib/theme.scn: the
    /// scheme, the accent, the colour roles, the font, high contrast).
    pub fn set_theme(&mut self, text: bool, name: &str, value: &str) {
        self.tell(text, name, value);
    }

    /// Tells monitor `k`'s copy a value of the contract of its own (the
    /// login screen's `form`; the lock has none).
    #[allow(dead_code)]
    pub fn set_on(&mut self, k: usize, text: bool, name: &str, value: &str) {
        let allowed = if text { self.texts } else { self.facts };
        if !allowed.contains(&name) {
            return;
        }
        let key = (k as u8, name.to_owned());
        if self.on_values.get(&key).map(String::as_str) == Some(value) {
            return;
        }
        self.on_values.insert(key, value.to_owned());
        self.send(&Down::ValueOn {
            slot: k as u8,
            text,
            name: name.to_owned(),
            value: value.to_owned(),
        });
        self.dirty = true;
    }

    fn tell(&mut self, text: bool, name: &str, value: &str) {
        let key = (text, name.to_owned());
        if self.values.get(&key).map(String::as_str) == Some(value) {
            return;
        }
        self.values.insert(key, value.to_owned());
        self.send(&Down::Value {
            text,
            name: name.to_owned(),
            value: value.to_owned(),
        });
        self.dirty = true;
    }

    /// Monitor `k`'s copy: drawn on `surface` (logical size, whole scale),
    /// told its monitor's size and where the program's zone is.
    pub fn attach(&mut self, k: usize, surface: &WlSurface, size: (u32, u32), scale: u32, zone: (i32, i32, u32, u32)) {
        let slot = k as u8;
        self.slots.insert(
            slot,
            Slot {
                surface: surface.clone(),
                size,
                scale: scale.clamp(1, 4),
                held: None,
                owed: None,
                last_frame: None,
                drawn: false,
            },
        );
        self.resize(k, size, scale, zone);
    }

    pub fn has(&self, k: usize) -> bool {
        self.slots.contains_key(&(k as u8))
    }

    /// A new size for monitor `k`, or a new zone.
    pub fn resize(&mut self, k: usize, size: (u32, u32), scale: u32, zone: (i32, i32, u32, u32)) {
        let slot = k as u8;
        let scale = scale.clamp(1, 4);
        if let Some(s) = self.slots.get_mut(&slot) {
            s.size = size;
            s.scale = scale;
        }
        let on = |name: &str, value: String| Down::ValueOn {
            slot,
            text: false,
            name: name.into(),
            value,
        };
        for d in [
            on("ow", size.0.to_string()),
            on("oh", size.1.to_string()),
            on("zone.x", zone.0.to_string()),
            on("zone.y", zone.1.to_string()),
            on("zone.w", zone.2.to_string()),
            on("zone.h", zone.3.to_string()),
            Down::Size {
                slot,
                w: size.0,
                h: size.1,
                scale,
            },
        ] {
            self.send(&d);
        }
        self.dirty = true;
    }

    /// Monitor `k` is gone (its surface may go once this returns).
    pub fn remove(&mut self, k: usize) {
        if self.slots.remove(&(k as u8)).is_some() {
            self.send(&Down::Remove { slot: k as u8 });
        }
    }

    /// A moving face pauses (on battery, monitors off, reduced motion).
    pub fn pause(&mut self, paused: bool) {
        if self.paused != paused {
            self.count_moving(Instant::now());
            self.paused = paused;
            if !paused {
                self.dirty = true;
            }
        }
    }

    /// Every monitor's copy has drawn its first frame (held until revealed).
    pub fn ready(&self) -> bool {
        !self.slots.is_empty() && self.slots.values().all(|s| s.drawn)
    }

    /// The program shows the face now: the frames held are shown.
    pub fn reveal(&mut self) {
        self.revealed = true;
        self.window_until = Some(Instant::now() + WINDOW);
        // What it was told before it was shown is drawn and answered for
        // like any change (its first frames may not have had all of it).
        self.dirty = true;
        self.flush_held();
    }

    /// The descriptors that wake the program's loop.
    pub fn fd(&self) -> RawFd {
        self.sock.as_raw_fd()
    }

    /// When the program must look again (a deadline, a frame to pass on).
    ///
    /// Only times still to come for the window and the still face's gap:
    /// once [`WINDOW`] or [`STILL_GAP`] has passed with a frame owed or held,
    /// nothing is due until the next change, and a time in the past here
    /// made the program's loop wake every millisecond.
    pub fn next_wake(&self) -> Option<Instant> {
        let now = Instant::now();
        let mut at: Vec<Instant> = Vec::new();
        if !self.ready() {
            at.push(self.started + self.patience);
        }
        if let Some((_, d)) = self.ping {
            at.push(d);
        }
        if self.may_draw(now) {
            let gap = Duration::from_secs(1) / FPS;
            for s in self.slots.values() {
                if s.owed.is_some() {
                    at.push(s.last_frame.map_or(now, |t| t + gap));
                }
            }
        }
        if let Some(w) = self.window_until
            && w > now
            && self.slots.values().any(|s| s.held.is_some() || s.owed.is_some())
        {
            at.push(w);
        }
        if self.revealed
            && !self.moving
            && let Some(t) = self.last_still
            && t + STILL_GAP > now
            && self.slots.values().any(|s| s.held.is_some() || s.owed.is_some())
        {
            at.push(t + STILL_GAP);
        }
        at.into_iter().min()
    }

    /// Whether a frame may be shown now: a moving face's, or a still face's
    /// within [`WINDOW`] of a change or while it has not yet answered that it
    /// drew one (under load a frame can take longer than the window; the
    /// answer is due within [`ANSWER`] all the same); else one every
    /// [`STILL_GAP`].
    fn may_draw(&self, now: Instant) -> bool {
        self.in_window(now) || self.trickle(now)
    }

    fn in_window(&self, now: Instant) -> bool {
        (self.moving && !self.paused && self.revealed)
            || self.window_until.is_some_and(|w| now < w)
            || (self.revealed && self.ping.is_some())
    }

    fn trickle(&self, now: Instant) -> bool {
        self.revealed && !self.moving && self.last_still.is_none_or(|t| now >= t + STILL_GAP)
    }

    /// A frame shown now: outside a window, it is the one of this
    /// [`STILL_GAP`].
    fn used(&mut self, now: Instant) {
        if !self.in_window(now) {
            self.last_still = Some(now);
        }
    }

    /// Reads what the worker and the compositor said, shows what may be
    /// shown, passes on what may be passed on. Call it on every turn of the
    /// program's loop.
    pub fn poll(&mut self) {
        let now = Instant::now();
        if self.dirty {
            self.dirty = false;
            self.changed(now);
        }
        self.read_worker(now);
        let notes = std::mem::take(&mut *self.notes.0.lock().unwrap());
        for n in notes {
            match n {
                Note::Released(b) => self.send(&Down::Release { buffer: b }),
                Note::Frame(slot, time) => {
                    if let Some(s) = self.slots.get_mut(&slot) {
                        s.owed = Some(time);
                    }
                }
            }
        }
        if self.moving && !self.paused {
            self.count_moving(now);
        }
        self.pass_frames(now);
        if self.revealed && self.may_draw(now) && self.slots.values().any(|s| s.held.is_some()) {
            self.used(now);
            self.flush_held();
        }
    }

    /// A change the face was told: it may draw for a while, has a little
    /// more time on the processor, and must answer.
    fn changed(&mut self, now: Instant) {
        let until = now + WINDOW;
        self.window_until = Some(self.window_until.map_or(until, |w| w.max(until)));
        self.allow_cpu(CPU_PER_CHANGE);
        if self.ping.is_none() && self.ready() {
            self.pings += 1;
            let n = self.pings;
            self.ping = Some((n, now + ANSWER));
            self.send(&Down::Ping { n });
        }
        self.flush_held();
    }

    fn count_moving(&mut self, now: Instant) {
        let secs = now.saturating_duration_since(self.moving_counted).as_secs_f64();
        self.moving_counted = now;
        if self.moving && !self.paused && self.revealed && secs > 0.0 {
            self.allow_cpu(secs * CPU_PER_MOVING_SECOND);
        }
    }

    fn allow_cpu(&mut self, more: f64) {
        let before = self.cpu.ceil() as u64;
        self.cpu += more;
        let soft = self.cpu.ceil() as u64;
        if soft != before {
            let l = libc::rlimit {
                rlim_cur: soft as libc::rlim_t,
                rlim_max: 7 * 24 * 3600,
            };
            // SAFETY: our child's limit; the hard one is not moved.
            unsafe { libc::prlimit(self.pid, libc::RLIMIT_CPU, &l, std::ptr::null_mut()) };
        }
    }

    fn pass_frames(&mut self, now: Instant) {
        if !self.may_draw(now) {
            return;
        }
        let gap = Duration::from_secs(1) / FPS;
        let mut out = Vec::new();
        for (slot, s) in &mut self.slots {
            if let Some(time) = s.owed
                && s.last_frame.is_none_or(|t| now >= t + gap)
            {
                s.owed = None;
                s.last_frame = Some(now);
                out.push(Down::Frame { slot: *slot, time });
            }
        }
        // Letting it draw is not showing what it draws: a frame shown outside
        // a window is what counts (`used`), so a face that draws all the
        // time draws one frame every STILL_GAP.
        for d in out {
            self.frames += 1;
            self.send(&d);
        }
    }

    fn flush_held(&mut self) {
        if !self.revealed {
            return;
        }
        let held: Vec<(u8, Held)> = self
            .slots
            .iter_mut()
            .filter_map(|(k, s)| s.held.take().map(|h| (*k, h)))
            .collect();
        for (k, h) in held {
            self.show(k, h);
        }
    }

    fn read_worker(&mut self, now: Instant) {
        for _ in 0..512 {
            if self.broken.is_some() {
                return;
            }
            match facewire::recv(self.sock.as_raw_fd()) {
                Ok(Got::Nothing) => return,
                Ok(Got::Closed) => {
                    self.broken = Some(self.ended());
                    return;
                }
                Err(e) => {
                    self.broken = Some(format!("it broke the rules: {e}"));
                    return;
                }
                Ok(Got::Packet(p, fd)) => {
                    if now.duration_since(self.rate.0) >= Duration::from_secs(1) {
                        self.rate = (now, 0);
                    }
                    self.rate.1 += 1;
                    if self.rate.1 > MAX_RATE {
                        self.broken = Some("it says too much".into());
                        return;
                    }
                    match Up::decode(&p, fd) {
                        Ok(up) => {
                            if let Err(e) = self.take(up, now) {
                                self.broken = Some(format!("it broke the rules: {e}"));
                            }
                        }
                        Err(e) => self.broken = Some(format!("it broke the rules: {e}")),
                    }
                }
            }
        }
    }

    fn take(&mut self, up: Up, now: Instant) -> Result<(), String> {
        match up {
            Up::Pool { pool, size, fd } => {
                if self.pools.len() >= MAX_POOLS || self.pools.contains_key(&pool) {
                    return Err("too many pools".into());
                }
                let file = sealed_size(&fd)?;
                let size = u64::from(size);
                if size == 0 || size > file || size > MAX_POOL {
                    return Err(format!("a pool of {size} bytes in memory of {file}"));
                }
                let wl = self.shm.create_pool(fd.as_fd(), size as i32, &self.qh, ());
                self.pools.insert(pool, Pool { wl, size, file });
            }
            Up::PoolResize { pool, size } => {
                let p = self.pools.get_mut(&pool).ok_or("no such pool")?;
                let size = u64::from(size);
                if size < p.size || size > p.file {
                    return Err("a pool resized past its memory".into());
                }
                if size > p.size {
                    p.wl.resize(size as i32);
                    p.size = size;
                }
            }
            Up::PoolGone { pool } => {
                let p = self.pools.remove(&pool).ok_or("no such pool")?;
                p.wl.destroy();
            }
            Up::Buffer {
                buffer,
                pool,
                offset,
                w,
                h,
                stride,
                format,
            } => {
                if self.buffers.len() >= MAX_BUFFERS || self.buffers.contains_key(&buffer) {
                    return Err("too many buffers".into());
                }
                let p = self.pools.get(&pool).ok_or("no such pool")?;
                let fits = (1..=facewire::MAX_SIDE).contains(&w)
                    && (1..=facewire::MAX_SIDE).contains(&h)
                    && u64::from(stride) >= u64::from(w) * 4
                    && u64::from(stride) <= u64::from(facewire::MAX_SIDE) * 4
                    && u64::from(offset) + u64::from(stride) * u64::from(h) <= p.size
                    && facewire::FORMATS.contains(&format);
                if !fits {
                    return Err(format!("a buffer {w} × {h} that does not fit its memory"));
                }
                let format = if format == 0 {
                    wl_shm::Format::Argb8888
                } else {
                    wl_shm::Format::Xrgb8888
                };
                let wl = p.wl.create_buffer(
                    offset as i32,
                    w as i32,
                    h as i32,
                    stride as i32,
                    format,
                    &self.qh,
                    BufData {
                        id: buffer,
                        notes: self.notes.clone(),
                    },
                );
                self.buffers.insert(buffer, Buf { wl, w, h });
            }
            Up::BufferGone { buffer } => {
                let b = self.buffers.remove(&buffer).ok_or("no such buffer")?;
                b.wl.destroy();
            }
            Up::Commit {
                slot,
                attach,
                scale,
                frame,
                damage,
            } => {
                let Some(s) = self.slots.get(&slot) else {
                    // A monitor taken away meanwhile.
                    return Ok(());
                };
                if !(1..=4).contains(&scale) {
                    return Err("a scale out of range".into());
                }
                if let Attach::Buffer(b) = attach {
                    let buf = self.buffers.get(&b).ok_or("a frame in no buffer")?;
                    let whole = buf.w % scale == 0 && buf.h % scale == 0;
                    let inside = buf.w / scale <= s.size.0 && buf.h / scale <= s.size.1;
                    if !whole || !inside {
                        // A frame of the size before a resize: not shown, given back.
                        self.send(&Down::Release { buffer: b });
                        return Ok(());
                    }
                }
                let show_now = self.revealed && self.may_draw(now);
                let s = self.slots.get_mut(&slot).unwrap();
                if matches!(attach, Attach::Buffer(_)) {
                    s.drawn = true;
                }
                let new = Held {
                    attach,
                    scale,
                    frame,
                    damage,
                };
                let mut given_back = None;
                let merged = match s.held.take() {
                    Some(old) => {
                        if let (Attach::Buffer(a), Attach::Buffer(b)) = (old.attach, new.attach)
                            && a != b
                        {
                            given_back = Some(a);
                        }
                        Held {
                            attach: if new.attach == Attach::Keep {
                                old.attach
                            } else {
                                new.attach
                            },
                            scale: new.scale,
                            frame: old.frame || new.frame,
                            damage: vec![[0, 0, i32::MAX, i32::MAX]],
                        }
                    }
                    None => new,
                };
                if show_now {
                    self.used(now);
                    self.show(slot, merged);
                } else {
                    s.held = Some(merged);
                }
                // An earlier frame held and replaced, never shown: given back.
                if let Some(b) = given_back {
                    self.send(&Down::Release { buffer: b });
                }
            }
            Up::Pong { n } => {
                if self.ping.is_some_and(|(m, _)| m == n) {
                    self.ping = None;
                    // It answers between frames, perhaps before the one
                    // that draws the change: that one may come for as long
                    // again.
                    let until = Instant::now() + WINDOW;
                    self.window_until = Some(self.window_until.map_or(until, |w| w.max(until)));
                }
                if let Some(rss) = resident(self.pid)
                    && rss > RSS_LIMIT
                {
                    return Err(format!("it holds {} MB (at most {})", rss >> 20, RSS_LIMIT >> 20));
                }
            }
            Up::Failed { why } => {
                self.said = Some(why.clone());
                self.broken = Some(format!("it failed: {why}"));
            }
        }
        Ok(())
    }

    fn show(&mut self, slot: u8, h: Held) {
        let Some(s) = self.slots.get(&slot) else { return };
        let surface = &s.surface;
        match h.attach {
            Attach::Keep => {}
            Attach::None => surface.attach(None, 0, 0),
            Attach::Buffer(b) => {
                let Some(buf) = self.buffers.get(&b) else { return };
                surface.set_buffer_scale(h.scale as i32);
                surface.attach(Some(&buf.wl), 0, 0);
                if h.damage.is_empty() {
                    surface.damage_buffer(0, 0, buf.w as i32, buf.h as i32);
                }
                for [x, y, w, hh] in &h.damage {
                    let x0 = (*x).clamp(0, buf.w as i32);
                    let y0 = (*y).clamp(0, buf.h as i32);
                    let x1 = x.saturating_add(*w).clamp(0, buf.w as i32);
                    let y1 = y.saturating_add(*hh).clamp(0, buf.h as i32);
                    if x1 > x0 && y1 > y0 {
                        surface.damage_buffer(x0, y0, x1 - x0, y1 - y0);
                    }
                }
            }
        }
        if h.frame {
            surface.frame(
                &self.qh,
                FrameData {
                    slot,
                    notes: self.notes.clone(),
                },
            );
        }
        surface.commit();
    }

    /// Why the face must go, if it must: it stopped or failed, broke the
    /// rules, ran over a budget, or did not answer in time.
    pub fn trouble(&mut self) -> Option<String> {
        if let Some(b) = self.broken.take() {
            return Some(b);
        }
        if let Some(c) = &mut self.child
            && let Ok(Some(_)) = c.try_wait()
        {
            return Some(self.ended());
        }
        let now = Instant::now();
        if !self.ready() && now >= self.started + self.patience {
            return Some(format!(
                "its first frame did not come within {} s",
                self.patience.as_secs()
            ));
        }
        if let Some((_, d)) = self.ping
            && now >= d
        {
            return Some(format!(
                "it did not draw what it was told within {} ms",
                ANSWER.as_millis()
            ));
        }
        None
    }

    /// Why the worker ended, as well as can be told.
    fn ended(&mut self) -> String {
        if let Some(s) = &self.said {
            return format!("it failed: {s}");
        }
        let status = self.child.as_mut().and_then(|c| {
            // It is gone or going: a moment for its status.
            for _ in 0..20 {
                if let Ok(Some(s)) = c.try_wait() {
                    return Some(s);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            None
        });
        use std::os::unix::process::ExitStatusExt;
        match status.and_then(|s| s.signal().map(Err).or(s.code().map(Ok))) {
            Some(Err(libc::SIGXCPU)) => "it used more than its time on the processor".into(),
            Some(Err(libc::SIGKILL)) => "it was killed (out of memory, or over a limit)".into(),
            Some(Err(libc::SIGABRT)) => "it aborted (out of its memory, most likely)".into(),
            Some(Err(libc::SIGSYS)) => "it made a system call it may not".into(),
            Some(Err(sig)) => format!("it crashed (signal {sig})"),
            Some(Ok(101)) => "it panicked".into(),
            Some(Ok(code)) => format!("it stopped (exit {code})"),
            None => "it stopped".into(),
        }
    }

    /// The face is over (taken away, or the lock is): the worker is killed
    /// at once, without waiting for it, and what it had on the program's
    /// connection let go of. The surfaces are the caller's to destroy.
    pub fn close(mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            // Reaped on a thread of its own: a worker in the driver may take a moment.
            let _ = std::thread::Builder::new().name("face-reap".into()).spawn(move || {
                let _ = c.wait();
            });
        }
        for (_, b) in self.buffers.drain() {
            b.wl.destroy();
        }
        for (_, p) in self.pools.drain() {
            p.wl.destroy();
        }
    }
}

/// The size of a memory file sealed against shrinking; an error for anything else.
fn sealed_size(fd: &OwnedFd) -> Result<u64, String> {
    // SAFETY: plain fcntl/fstat on our own descriptor.
    unsafe {
        let seals = libc::fcntl(fd.as_raw_fd(), libc::F_GET_SEALS);
        if seals < 0 || seals & libc::F_SEAL_SHRINK == 0 {
            return Err("shared memory that is not sealed against shrinking".into());
        }
        let mut st: libc::stat = std::mem::zeroed();
        if libc::fstat(fd.as_raw_fd(), &mut st) != 0 {
            return Err("shared memory that cannot be measured".into());
        }
        Ok(st.st_size as u64)
    }
}

/// A process's resident memory, in bytes.
fn resident(pid: i32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages: u64 = s.split_whitespace().nth(1)?.parse().ok()?;
    // SAFETY: sysconf cannot fail for this.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    Some(pages * page)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memory the compositor could see shrink under it is refused; sealed
    /// memory is measured.
    #[test]
    fn only_sealed_memory_is_taken() {
        // SAFETY: plain system calls on descriptors made here.
        unsafe {
            let fd = libc::memfd_create(c"t".as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING);
            assert!(fd >= 0);
            let fd = <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd);
            libc::ftruncate(fd.as_raw_fd(), 8192);
            assert!(sealed_size(&fd).unwrap_err().contains("sealed"));
            libc::fcntl(fd.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_SHRINK);
            assert_eq!(sealed_size(&fd).unwrap(), 8192);
            let file = <OwnedFd as From<std::fs::File>>::from(std::fs::File::open("/proc/self/stat").unwrap());
            assert!(sealed_size(&file).is_err());
        }
        assert!(resident(std::process::id() as i32).unwrap() > 0);
    }
}
