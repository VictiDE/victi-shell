//! A look's face while it is shown: shared by the lock (`victi-lock`) and
//! the login screen (`victi-greeter`, which compiles this file in), so
//! both load, check and run a face the same way (victi-session's
//! docs/looks.md, "Faces"; victi-config's `look::face` for the rules).
//!
//! **Loading** ([`load`]): the face's folder is checked as `victi-look
//! verify` checks it, copied with the shell's `lib/` (restyled) into a
//! folder of the program's own, compiled by a process of its own first
//! (`PROGRAM --check-face SCENE`, at most [`CHECK_PATIENCE`], with limits on
//! its time and memory: a scene that makes the compiler panic or loop takes
//! that process down, not the program), then compiled here. What a face
//! asks for (`field_x` …) is read from its compiled `let`s.
//!
//! **Running** ([`Running`]): a copy of the scene per monitor, told only
//! the contract's facts and texts, given no key (`TextTo::Nothing`, and
//! the programs never pass one), no pointer (its surface's input region is
//! empty and no pointer event is passed), not exposed to assistive
//! technology. A [`Watchdog`] asks each copy for a value every
//! [`PROBE_EVERY`]: the render answers between frames, so frames slower
//! than [`SLOW_FRAME`] three times in a row, or no answer in 2 s, are
//! reported; so is a copy that stops. The program then takes the face away
//! ([`Running::take_down`], which waits for nothing) and shows its own.

use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    os::fd::{AsRawFd, RawFd},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use pleamar::embed::{Event, Events, Host, Instance, Options, Scene, Sheet, SheetId, TextTo, View};
use victi_config::look::{self, face as lf};
use wayland_client::protocol::wl_surface::WlSurface;

/// The program's name, for its log.
fn program() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "victi".into())
}

/// How long the face's scene may take to compile, in a process of its own.
pub const CHECK_PATIENCE: Duration = Duration::from_secs(3);
/// A face whose frames take longer than this, three times in a row, is
/// taken away.
pub const SLOW_FRAME: Duration = Duration::from_millis(500);
/// How many slow frames in a row take it away.
pub const SLOW_STRIKES: u32 = 3;
/// How often a running face is asked whether it answers.
pub const PROBE_EVERY: Duration = Duration::from_millis(400);
/// How long after it starts a face is first asked (its first frame
/// compiles its pipelines).
pub const FIRST_PROBE_AFTER: Duration = Duration::from_millis(1500);
/// A face that passed, compiled, its files in the program's own folder.
pub struct Face {
    pub compiled: Scene,
    /// Where it asks for the field.
    pub request: lf::Request,
    /// The look's id.
    pub id: String,
    look_dir: PathBuf,
    /// The face's scene, in the look.
    rel: String,
    copy: lf::Prepared,
}

impl Face {
    /// The face is still what was checked: the look's files and the lock's
    /// copy of them. A face edited in place since is refused (and checked
    /// again).
    pub fn still_as_checked(&self) -> Result<(), String> {
        let now = lf::check(&self.look_dir, &self.rel).map_err(|e| format!("it no longer passes: {e}"))?;
        if now.hash != self.copy.hash {
            return Err("it was changed since it was checked".into());
        }
        let copy = lf::hash(&self.copy.folder, &now.files)?;
        if copy != self.copy.hash {
            return Err("the program's copy of it was changed".into());
        }
        Ok(())
    }
}

impl Face {
    /// The hash of its files, as checked (the login screen compares it with
    /// the administrator's choice; the lock does not ask).
    #[allow(dead_code)]
    pub fn hash(&self) -> &str {
        &self.copy.hash
    }

    /// Says in the log where it asks for the program's part.
    pub fn request_said(&self) {
        let r = &self.request;
        // As the scene said it (0.3, not 0.30000001192092896): the lets are f32.
        let said = |v: Option<f64>| v.map_or("-".to_owned(), |v| format!("{}", v as f32));
        eprintln!(
            "{}: the face of the look {} is ready; it asks for its place at {} {} ({} × {})",
            program(),
            self.id,
            said(r.x),
            said(r.y),
            said(r.w),
            said(r.h)
        );
    }
}

/// Checks the face (`rel` in `look_dir`) as `victi-look verify` does, copies
/// it with the shell's `lib/` into `dest`, has it compiled by a process of
/// its own (`--check-face`, [`CHECK_PATIENCE`]), then compiles it here.
pub fn load(
    id: &str,
    look_dir: &Path,
    rel: &str,
    root: &Path,
    style: &look::manifest::Style,
    dest: &Path,
) -> Result<Face, String> {
    let checked = lf::check(look_dir, rel)?;
    let copy = lf::prepare(look_dir, &checked, root, style, dest)?;
    check_in_child(&copy.scene)?;
    let path = copy.scene.clone();
    let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Scene::load(
            &path,
            Options {
                reduced_motion: false,
                hot_reload: false,
            },
        )
    }));
    let compiled = match loaded {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return Err(format!("it does not compile: {e}")),
        Err(_) => return Err("its compiler panicked".into()),
    };
    let request = lf::Request::from_lets(lf::REQUEST_LETS.map(|n| compiled.let_value(n)));
    Ok(Face {
        compiled,
        request,
        id: id.to_owned(),
        look_dir: look_dir.to_owned(),
        rel: rel.to_owned(),
        copy,
    })
}

/// Compiles the face's scene in a process of its own (this program with
/// `--check-face`), at most [`CHECK_PATIENCE`], with a limit on its time
/// and memory: a scene that makes the compiler panic, loop or eat memory
/// takes that process down, not the program.
fn check_in_child(scene: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot run the check: {e}"))?;
    let mut command = Command::new(exe);
    command
        .arg("--check-face")
        .arg(scene)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // SAFETY: only setrlimit, which is async-signal-safe, between fork and exec.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            let cpu = libc::rlimit {
                rlim_cur: 10,
                rlim_max: 10,
            };
            libc::setrlimit(libc::RLIMIT_CPU, &cpu);
            let mem = libc::rlimit {
                rlim_cur: 4 << 30,
                rlim_max: 4 << 30,
            };
            libc::setrlimit(libc::RLIMIT_AS, &mem);
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|e| format!("cannot run the check: {e}"))?;
    let until = Instant::now() + CHECK_PATIENCE;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("it did not compile within {} s", CHECK_PATIENCE.as_secs()));
            }
            Err(e) => return Err(format!("the check: {e}")),
        }
    };
    let mut said = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.by_ref().take(16 * 1024).read_to_string(&mut said);
    }
    if status.success() {
        return Ok(());
    }
    let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    // The compiler's first error says where and what (its last line only
    // how many there were).
    let first = said
        .lines()
        .map(str::trim)
        .find(|l| l.contains("error"))
        .unwrap_or(last);
    match status.code() {
        Some(101) => Err(format!("its compiler panicked ({last})")),
        Some(_) => Err(format!("it does not compile: {first}")),
        None => Err(format!("its check was killed ({status})")),
    }
}

/// `PROGRAM --check-face SCENE`: compiles the scene and exits 0 if it
/// does (the program runs it before it loads a face, [`check_in_child`]).
pub fn check_main(scene: &Path) -> ExitCode {
    #[cfg(debug_assertions)]
    if let Ok(src) = std::fs::read_to_string(scene) {
        // Stand-ins for a compiler that panics or never returns, which no
        // known scene makes scaena's do: only in a debug build (the tests').
        if src.contains("// victi-test: panic") {
            panic!("the compiler panicked (a test's face)");
        }
        if src.contains("// victi-test: hang") {
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
    if scene.with_extension("luau").exists() {
        eprintln!("{}: a face has no logic", scene.display());
        return ExitCode::FAILURE;
    }
    match Scene::load(
        scene,
        Options {
            reduced_motion: false,
            hot_reload: false,
        },
    ) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

// ── a face while it runs ─────────────────────────────────────────────

/// Asks each running face, every [`PROBE_EVERY`], for a value: the render
/// answers between frames, so a face whose frames take longer than
/// [`SLOW_FRAME`] three times in a row, or that does not answer within 2 s,
/// is reported (and taken away by the program).
pub struct Watchdog {
    stop: Option<Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    instances: Arc<Mutex<Vec<Arc<Instance>>>>,
    verdict: Receiver<String>,
    wake: UnixStream,
}

impl Watchdog {
    pub fn start() -> Result<Watchdog, String> {
        let (stop_tx, stop_rx) = channel::<()>();
        let (tx, verdict) = channel();
        let (wake, ring) = UnixStream::pair().map_err(|e| e.to_string())?;
        let _ = wake.set_nonblocking(true);
        let instances: Arc<Mutex<Vec<Arc<Instance>>>> = Arc::default();
        let watched = instances.clone();
        let thread = std::thread::Builder::new()
            .name("lock-face-watch".into())
            .spawn(move || {
                let started = Instant::now();
                let mut strikes: Vec<u32> = Vec::new();
                let mut wait = FIRST_PROBE_AFTER;
                loop {
                    match stop_rx.recv_timeout(wait) {
                        Err(RecvTimeoutError::Timeout) => {}
                        _ => return,
                    }
                    wait = PROBE_EVERY;
                    let now: Vec<Arc<Instance>> = watched.lock().unwrap().clone();
                    strikes.resize(now.len(), 0);
                    for (k, inst) in now.iter().enumerate() {
                        let t = Instant::now();
                        let answer = inst.get("ow");
                        let took = t.elapsed();
                        let why = match answer {
                            Err(pleamar::embed::Error::Stopped(e)) => Some(format!("it stopped answering ({e})")),
                            _ if took > SLOW_FRAME => {
                                strikes[k] += 1;
                                (strikes[k] >= SLOW_STRIKES).then(|| {
                                    format!(
                                        "its frames took longer than {} ms {SLOW_STRIKES} times in a row ({} ms)",
                                        SLOW_FRAME.as_millis(),
                                        took.as_millis()
                                    )
                                })
                            }
                            _ => {
                                strikes[k] = 0;
                                None
                            }
                        };
                        if let Some(why) = why {
                            let _ = tx.send(format!(
                                "{why}, {:.1} s after it started",
                                started.elapsed().as_secs_f32()
                            ));
                            use std::io::Write;
                            let _ = (&ring).write_all(&[1]);
                            return;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Watchdog {
            stop: Some(stop_tx),
            thread: Some(thread),
            instances,
            verdict,
            wake,
        })
    }

    pub fn watch(&self, inst: Arc<Instance>) {
        self.instances.lock().unwrap().push(inst);
    }

    pub fn wake_fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }

    /// Why the face must go, once the watchdog says so.
    pub fn verdict(&self) -> Option<String> {
        let mut b = [0u8; 8];
        let _ = (&self.wake).read(&mut b);
        self.verdict.try_recv().ok()
    }

    /// Stops it and waits for it (it is between two looks, or asking a
    /// face that answers).
    pub fn stop(mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// Stops it without waiting (a face that may not answer for a while):
    /// its thread lets go of the faces when it is done.
    pub fn abandon(mut self) {
        self.stop.take();
        self.thread.take();
        self.instances.lock().unwrap().clear();
    }
}

// ── the face on the screen ───────────────────────────────────────────

/// One monitor's copy of the face.
struct Slot {
    instance: Arc<Instance>,
    /// What it was told, so only a change is sent.
    sent: HashMap<(bool, String), String>,
    sheet: Option<Sheet>,
}

/// The face while the lock or the login screen shows it: a copy of the
/// scene per monitor (each draws one monitor, from its top left corner),
/// on a subsurface of the monitor's surface, below the program's own parts. Each copy is told the contract's facts
/// and texts (those its scene declares) and nothing else; none is given a
/// key, the pointer, or assistive technology's ear (it is not exposed).
pub struct Running {
    pub face: Arc<Face>,
    events: Events,
    slots: Vec<Option<Slot>>,
    /// The values every copy is told, as they are now.
    values: BTreeMap<(bool, String), String>,
    watchdog: Option<Watchdog>,
}

/// What is left of a face taken away: the sheets its render lets go of in
/// its own time ([`Running::take_down`]), whose surfaces are destroyed only
/// then.
pub struct Leftover {
    events: Events,
    /// The sheets not let go of yet, by monitor slot.
    pub waiting: Vec<(usize, SheetId)>,
}

impl Leftover {
    pub fn events_fd(&self) -> RawFd {
        self.events.as_raw_fd()
    }

    /// The sheets let go of since last asked.
    pub fn let_go(&mut self) -> Vec<SheetId> {
        let mut out = Vec::new();
        for (_, e) in self.events.drain() {
            if let Event::Detached { sheet } = e {
                self.waiting.retain(|(_, s)| *s != sheet);
                out.push(sheet);
            }
        }
        out
    }
}

impl Running {
    /// For `slots` monitors at most (the program's own scene's).
    pub fn new(face: Arc<Face>, slots: usize) -> Result<Running, String> {
        Ok(Running {
            face,
            events: Events::new().map_err(|e| e.to_string())?,
            slots: (0..slots).map(|_| None).collect(),
            values: BTreeMap::new(),
            watchdog: Some(Watchdog::start()?),
        })
    }

    /// Tells every copy a value of the contract (if its scene declares it).
    pub fn set(&mut self, text: bool, name: &str, value: &str) {
        if !self.face.compiled.declares(name) {
            return;
        }
        let key = (text, name.to_owned());
        if self.values.get(&key).map(String::as_str) == Some(value) {
            return;
        }
        self.values.insert(key, value.to_owned());
        for slot in self.slots.iter_mut().flatten() {
            tell(slot, text, name, value);
        }
    }

    /// Tells monitor `k`'s copy a value of its own (its size, the field's place).
    pub fn set_on(&mut self, k: usize, name: &str, value: &str) {
        if !self.face.compiled.declares(name) {
            return;
        }
        if let Some(Some(slot)) = self.slots.get_mut(k) {
            tell(slot, false, name, value);
        }
    }

    /// Starts monitor `k`'s copy, if it has none, and tells it everything.
    pub fn ensure(&mut self, k: usize) -> Result<(), String> {
        if k >= self.slots.len() || self.slots[k].is_some() {
            return Ok(());
        }
        let instance = Arc::new(
            self.face
                .compiled
                .start_in_background(&self.events)
                .map_err(|e| e.to_string())?,
        );
        let mut slot = Slot {
            instance,
            sent: HashMap::new(),
            sheet: None,
        };
        for ((text, name), value) in &self.values {
            tell(&mut slot, *text, name, value);
        }
        if let Some(w) = &self.watchdog {
            w.watch(slot.instance.clone());
        }
        self.slots[k] = Some(slot);
        Ok(())
    }

    /// Shows monitor `k`'s copy on `surface`: no key reaches it, no pointer,
    /// no input region of its own.
    pub fn attach(
        &mut self,
        k: usize,
        host: &Host,
        surface: &WlSurface,
        size: (u32, u32),
        scale: f32,
    ) -> Result<(), String> {
        let Some(Some(slot)) = self.slots.get_mut(k) else {
            return Err("no copy of the face for that monitor".into());
        };
        let sheet = slot
            .instance
            .attach(
                host,
                surface,
                View {
                    origin: (0.0, 0.0),
                    size,
                    scale,
                    input_region: false,
                    ..View::default()
                },
            )
            .map_err(|e| e.to_string())?;
        sheet.set_text_to(TextTo::Nothing);
        slot.sheet = Some(sheet);
        Ok(())
    }

    pub fn has_sheet(&self, k: usize) -> bool {
        matches!(self.slots.get(k), Some(Some(Slot { sheet: Some(_), .. })))
    }

    /// A new size for monitor `k`'s copy.
    pub fn resize(&self, k: usize, size: (u32, u32), scale: f32) {
        if let Some(Some(Slot {
            instance,
            sheet: Some(sheet),
            ..
        })) = self.slots.get(k)
        {
            let _ = instance.change().size(sheet, size, scale).send();
        }
    }

    /// Every copy shown has handed the compositor a frame.
    pub fn presented(&self) -> bool {
        let mut any = false;
        for slot in self.slots.iter().flatten() {
            match &slot.sheet {
                Some(sheet) if sheet.presented().is_some() => any = true,
                Some(_) => return false,
                None => {}
            }
        }
        any
    }

    pub fn fds(&self) -> Vec<RawFd> {
        let mut out = vec![self.events.as_raw_fd()];
        if let Some(w) = &self.watchdog {
            out.push(w.wake_fd());
        }
        out
    }

    /// Why the face must go, if it must: it stopped, or it is too slow.
    pub fn trouble(&mut self) -> Option<String> {
        for (_, e) in self.events.drain() {
            match e {
                Event::Failed { error } => return Some(format!("it stopped ({error})")),
                Event::ConnectionLost { error } => return Some(format!("it lost the connection ({error})")),
                Event::OutOfMemory { .. } => return Some("the card has no memory for it".into()),
                _ => {}
            }
        }
        self.watchdog.as_ref().and_then(Watchdog::verdict)
    }

    /// Monitor `k` is gone: its copy stops (its surface may go once this returns).
    pub fn remove(&mut self, k: usize) -> bool {
        let Some(slot) = self.slots.get_mut(k).and_then(Option::take) else {
            return true;
        };
        let let_go = match slot.sheet {
            Some(sheet) => slot.instance.detach(sheet),
            None => true,
        };
        reap(vec![slot.instance]);
        let_go
    }

    /// The face is taken away (it failed, or is slow): nothing is waited
    /// for here. Its sheets are let go of in the render's time, its copies
    /// stopped on a thread of their own; the surfaces wait for
    /// [`Leftover::let_go`].
    pub fn take_down(mut self) -> Leftover {
        if let Some(w) = self.watchdog.take() {
            w.abandon();
        }
        let mut waiting = Vec::new();
        let mut instances = Vec::new();
        for (k, slot) in self.slots.drain(..).enumerate() {
            let Some(slot) = slot else { continue };
            if let Some(sheet) = slot.sheet {
                waiting.push((k, sheet.id()));
                slot.instance.detach_later(sheet);
            }
            instances.push(slot.instance);
        }
        reap(instances);
        Leftover {
            events: self.events,
            waiting,
        }
    }

    /// The lock is over: the sheets are let go of (each waited for, 2 s at
    /// most), then the copies stopped. Returns the sheets whose render did
    /// not let go in time: their surfaces must not be destroyed.
    pub fn close(mut self) -> Vec<usize> {
        if let Some(w) = self.watchdog.take() {
            w.stop();
        }
        let mut kept = Vec::new();
        let mut instances = Vec::new();
        for (k, slot) in self.slots.drain(..).enumerate() {
            let Some(slot) = slot else { continue };
            if let Some(sheet) = slot.sheet
                && !slot.instance.detach(sheet)
            {
                kept.push(k);
            }
            instances.push(slot.instance);
        }
        // Closed here when nothing else holds them (the face answered):
        // what scaena holds is let go of before the lock lets go of the card.
        let mut left = Vec::new();
        for i in instances {
            match Arc::try_unwrap(i) {
                Ok(i) => i.close(),
                Err(i) => left.push(i),
            }
        }
        reap(left);
        kept
    }
}

fn tell(slot: &mut Slot, text: bool, name: &str, value: &str) {
    let key = (text, name.to_owned());
    if slot.sent.get(&key).map(String::as_str) == Some(value) {
        return;
    }
    if text {
        slot.instance.text(name, value);
    } else {
        slot.instance.fact(name, value);
    }
    slot.sent.insert(key, value.to_owned());
}

/// Stops copies of a face on a thread of their own (each waits for its
/// render, 5 s at most): a face that does not answer never holds the lock.
fn reap(instances: Vec<Arc<Instance>>) {
    if instances.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("lock-face-reap".into())
        .spawn(move || drop(instances));
}
