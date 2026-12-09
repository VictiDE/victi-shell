//! A face's worker: `PROGRAM --face-worker FOLDER SCENE [--still] [--read
//! FILE]...`, started by the lock or the login screen for each screen it
//! shows (src/facerelay.rs) with its end of a `SOCK_SEQPACKET` pair as
//! descriptor 3. Shared by `victi-lock` and `victi-greeter`.
//!
//! It shuts itself in first (src/facebox.rs), then reads the face's scene
//! and draws a copy of it per monitor with scaena, as any program embeds a
//! scene, but on a compositor of its own: a small Wayland server on a
//! socket pair inside the worker, which offers `wl_compositor` and `wl_shm`
//! and nothing else (no seat: no keyboard, no pointer; no output; no
//! data device). scaena paints into shared memory there (no linux-dmabuf is
//! offered), and what the server receives — the shared memory's descriptor,
//! the buffers in it, each commit with its damage — is passed to the
//! program, which checks it and shows it on the face's surface of its own
//! connection (src/facerelay.rs). The program is the worker's clock: frame
//! callbacks and buffer releases come back from it (`Down::Frame`,
//! `Down::Release`), and only when it lets the face draw.
//!
//! So the worker has no connection to the session's compositor, nothing
//! of the keyboard ever reaches it, and anything that goes wrong in it
//! (the scene, scaena, the driver) ends this process, not the program.

use std::{
    collections::HashMap,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use pleamar::embed::{Event, Events, Host, Instance, Options, Scene, Sheet, TextTo, View};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    backend::{ClientData, ClientId, DisconnectReason, ObjectId},
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::WlCallback,
        wl_compositor::{self, WlCompositor},
        wl_region::{self, WlRegion},
        wl_shm::{self, WlShm},
        wl_shm_pool::{self, WlShmPool},
        wl_surface::{self, WlSurface},
    },
};

use crate::facewire::{Attach, Down, Got, Up};

/// The worker's end of the pair, as the program hands it over.
pub const WIRE_FD: RawFd = 3;

/// What the worker is told on its command line.
pub struct Args {
    pub folder: PathBuf,
    pub scene: PathBuf,
    pub still: bool,
    pub read: Vec<PathBuf>,
}

impl Args {
    pub fn parse(args: &[String]) -> Result<Args, String> {
        let mut it = args.iter();
        let folder = it.next().ok_or("no folder")?.into();
        let scene = it.next().ok_or("no scene")?.into();
        let mut out = Args {
            folder,
            scene,
            still: false,
            read: Vec::new(),
        };
        while let Some(a) = it.next() {
            match a.as_str() {
                "--still" => out.still = true,
                "--read" => out.read.push(it.next().ok_or("--read needs a file")?.into()),
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(out)
    }

    /// The command line for these.
    pub fn to_args(&self) -> Vec<std::ffi::OsString> {
        let mut v: Vec<std::ffi::OsString> = vec![
            "--face-worker".into(),
            self.folder.clone().into(),
            self.scene.clone().into(),
        ];
        if self.still {
            v.push("--still".into());
        }
        for f in &self.read {
            v.push("--read".into());
            v.push(f.clone().into());
        }
        v
    }
}

fn say(wire: RawFd, up: &Up) {
    let (bytes, fd) = up.encode();
    let _ = crate::facewire::send(wire, &bytes, fd, true);
}

fn fail(wire: RawFd, why: String) -> ExitCode {
    eprintln!("face worker: {why}");
    say(wire, &Up::Failed { why });
    ExitCode::FAILURE
}

/// The worker's `main`.
pub fn main(args: &[String]) -> ExitCode {
    // SAFETY: plain prctl/getppid calls.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        if libc::getppid() == 1 {
            return ExitCode::FAILURE;
        }
        // Descriptor 3 must be the pair's end the program gave.
        if libc::fcntl(WIRE_FD, libc::F_GETFD) < 0 {
            eprintln!("face worker: no descriptor 3; only the lock or the login screen starts this");
            return ExitCode::from(2);
        }
    }
    let wire = WIRE_FD;
    let args = match Args::parse(args) {
        Ok(a) => a,
        Err(e) => return fail(wire, e),
    };
    // What needs a socket is made before the box forbids it.
    let (server_end, client_end) = match UnixStream::pair() {
        Ok(p) => p,
        Err(e) => return fail(wire, format!("no socket pair: {e}")),
    };
    let mut fds = [0; 2];
    // SAFETY: a plain system call writing two descriptors.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return fail(wire, "no pipe".into());
    }
    // SAFETY: two fresh descriptors, owned from here.
    let (wake_r, wake_w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    let files: Vec<&Path> = args.read.iter().map(PathBuf::as_path).collect();
    if let Err(e) = crate::facebox::enter(&crate::facebox::Allowed {
        face_dir: &args.folder,
        files,
    }) {
        return fail(wire, format!("cannot shut itself in: {e}"));
    }
    let test = stand_in(&args.scene);
    let compiled = match Scene::load(
        &args.scene,
        Options {
            reduced_motion: args.still,
            hot_reload: false,
        },
    ) {
        Ok(s) => s,
        Err(e) => return fail(wire, format!("the scene does not load: {e}")),
    };
    let slots: Arc<Mutex<HashMap<u32, u8>>> = Arc::default();
    let (to_server, from_main) = channel();
    {
        let slots = slots.clone();
        let spawned = std::thread::Builder::new()
            .name("face-server".into())
            .spawn(move || serve(server_end, wire, slots, from_main, wake_r));
        if let Err(e) = spawned {
            return fail(wire, format!("no thread for its compositor: {e}"));
        }
    }
    let mut worker = match Worker::new(client_end, compiled, slots, to_server, wake_w) {
        Ok(w) => w,
        Err(e) => return fail(wire, e),
    };
    worker.test = test;
    worker.run(wire)
}

/// What a test's face asks of the worker, in a debug build only (the tests'
/// own): stand-ins for a face that keeps the processor busy, that takes
/// memory without end, that makes the worker panic, or whose first frame
/// takes five seconds. No scene can do these to scaena that we know of;
/// the program must survive them all the same.
#[derive(Default, Clone, Copy, PartialEq)]
enum Test {
    #[default]
    None,
    Busy,
    Alloc,
    Panic,
    SlowFirst,
}

fn stand_in(scene: &Path) -> Test {
    if !cfg!(debug_assertions) {
        return Test::None;
    }
    let src = std::fs::read_to_string(scene).unwrap_or_default();
    let t = if src.contains("// victi-test: busy") {
        Test::Busy
    } else if src.contains("// victi-test: alloc") {
        Test::Alloc
    } else if src.contains("// victi-test: worker-panic") {
        Test::Panic
    } else if src.contains("// victi-test: first-frame-5s") {
        Test::SlowFirst
    } else {
        Test::None
    };
    match t {
        Test::Busy => {
            let _ = std::thread::Builder::new().name("face-busy".into()).spawn(|| {
                let mut x = 0u64;
                loop {
                    x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
                }
            });
        }
        Test::Alloc => {
            let _ = std::thread::Builder::new().name("face-alloc".into()).spawn(|| {
                let mut kept: Vec<Vec<u8>> = Vec::new();
                loop {
                    kept.push(vec![1u8; 16 << 20]);
                    std::thread::sleep(Duration::from_millis(20));
                }
            });
        }
        _ => {}
    }
    t
}

// ── the worker's side: scaena on the small compositor ────────────────

struct Me;

impl
    wayland_client::Dispatch<
        wayland_client::protocol::wl_registry::WlRegistry,
        wayland_client::globals::GlobalListContents,
    > for Me
{
    fn event(
        _: &mut Me,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &wayland_client::Connection,
        _: &wayland_client::QueueHandle<Me>,
    ) {
    }
}
wayland_client::delegate_noop!(Me: ignore wayland_client::protocol::wl_compositor::WlCompositor);
wayland_client::delegate_noop!(Me: ignore wayland_client::protocol::wl_surface::WlSurface);

/// One monitor's copy of the face.
struct Copy {
    instance: Arc<Instance>,
    surface: wayland_client::protocol::wl_surface::WlSurface,
    sheet: Option<Sheet>,
}

struct Worker {
    conn: wayland_client::Connection,
    queue: wayland_client::EventQueue<Me>,
    compositor: wayland_client::protocol::wl_compositor::WlCompositor,
    host: Host,
    compiled: Scene,
    events: Events,
    copies: HashMap<u8, Copy>,
    /// What every copy is told, as it is now.
    values: HashMap<(bool, String), String>,
    /// What one monitor's copy is told (its size, where the zone is on it),
    /// kept until that copy starts and told it then.
    values_on: HashMap<u8, HashMap<(bool, String), String>>,
    slots: Arc<Mutex<HashMap<u32, u8>>>,
    to_server: Sender<Down>,
    wake: OwnedFd,
    pinger: Sender<(u32, Vec<Arc<Instance>>)>,
    pings: Option<Receiver<(u32, Vec<Arc<Instance>>)>>,
    test: Test,
}

impl Worker {
    fn new(
        client_end: UnixStream,
        compiled: Scene,
        slots: Arc<Mutex<HashMap<u32, u8>>>,
        to_server: Sender<Down>,
        wake: OwnedFd,
    ) -> Result<Worker, String> {
        let conn = wayland_client::Connection::from_socket(client_end).map_err(|e| format!("no connection: {e}"))?;
        let (globals, queue) =
            wayland_client::globals::registry_queue_init::<Me>(&conn).map_err(|e| format!("no globals: {e}"))?;
        let compositor = globals
            .bind(&queue.handle(), 4..=4, ())
            .map_err(|e| format!("no compositor: {e}"))?;
        let host = Host::new(&conn).map_err(|e| format!("scaena: {e}"))?;
        let events = Events::new().map_err(|e| e.to_string())?;
        let (pinger, pings) = channel();
        Ok(Worker {
            conn,
            queue,
            compositor,
            host,
            compiled,
            events,
            copies: HashMap::new(),
            values: HashMap::new(),
            values_on: HashMap::new(),
            slots,
            to_server,
            wake,
            pinger,
            pings: Some(pings),
            test: Test::None,
        })
    }

    fn run(mut self, wire: RawFd) -> ExitCode {
        // Asked whether it answers: each copy's render, between its frames.
        if let Some(pings) = self.pings.take() {
            let _ = std::thread::Builder::new().name("face-ping".into()).spawn(move || {
                for (n, copies) in pings {
                    for c in &copies {
                        if let Err(e) = c.get("ow") {
                            say(
                                wire,
                                &Up::Failed {
                                    why: format!("it does not answer: {e}"),
                                },
                            );
                            return;
                        }
                    }
                    say(wire, &Up::Pong { n });
                }
            });
        }
        if self.test == Test::Panic {
            panic!("a test's face: the worker panics");
        }
        loop {
            let mut fds = [
                libc::pollfd {
                    fd: wire,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.events.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            // Asleep until the program says something or the scene has
            // news (a still face wakes for nothing else).
            // SAFETY: our array of two pollfds.
            unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
            for (_, e) in self.events.drain() {
                match e {
                    Event::Failed { error } => return fail(wire, format!("it stopped: {error}")),
                    Event::ConnectionLost { error } => return fail(wire, format!("it lost its compositor: {error}")),
                    Event::OutOfMemory { .. } => return fail(wire, "the card has no memory for it".into()),
                    _ => {}
                }
            }
            loop {
                match crate::facewire::recv(wire) {
                    Ok(Got::Packet(p, None)) => match Down::decode(&p) {
                        Ok(d) => {
                            if let Err(e) = self.handle(d) {
                                return fail(wire, e);
                            }
                        }
                        Err(e) => return fail(wire, format!("the program said something wrong: {e}")),
                    },
                    Ok(Got::Packet(_, Some(_))) => return fail(wire, "a descriptor it did not expect".into()),
                    Ok(Got::Nothing) => break,
                    // The program is done with it.
                    Ok(Got::Closed) | Err(_) => return ExitCode::SUCCESS,
                }
            }
            let _ = self.queue.dispatch_pending(&mut Me);
            let _ = self.conn.flush();
        }
    }

    fn handle(&mut self, d: Down) -> Result<(), String> {
        match d {
            Down::Value { text, name, value } => {
                if !self.compiled.declares(&name) {
                    return Ok(());
                }
                for c in self.copies.values() {
                    tell(&c.instance, text, &name, &value);
                }
                self.values.insert((text, name), value);
            }
            Down::ValueOn {
                slot,
                text,
                name,
                value,
            } => {
                if !self.compiled.declares(&name) {
                    return Ok(());
                }
                if let Some(c) = self.copies.get(&slot) {
                    tell(&c.instance, text, &name, &value);
                }
                let on = self.values_on.entry(slot).or_default();
                if on.len() < 64 || on.contains_key(&(text, name.clone())) {
                    on.insert((text, name), value);
                }
            }
            Down::Size { slot, w, h, scale } => self.size(slot, (w.max(1), h.max(1)), scale)?,
            Down::Frame { .. } | Down::Release { .. } => {
                let _ = self.to_server.send(d);
                // SAFETY: one byte into our pipe.
                unsafe { libc::write(self.wake.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
            }
            Down::Ping { n } => {
                let copies = self.copies.values().map(|c| c.instance.clone()).collect();
                let _ = self.pinger.send((n, copies));
            }
            Down::Remove { slot } => {
                self.values_on.remove(&slot);
                if let Some(c) = self.copies.remove(&slot) {
                    if let Some(sheet) = c.sheet {
                        c.instance.detach(sheet);
                    }
                    self.slots.lock().unwrap().retain(|_, s| *s != slot);
                    c.surface.destroy();
                }
            }
        }
        Ok(())
    }

    /// Monitor `slot`'s copy at that size: started (and told everything)
    /// the first time, resized after.
    fn size(&mut self, slot: u8, size: (u32, u32), scale: u32) -> Result<(), String> {
        if let Some(c) = self.copies.get(&slot) {
            if let Some(sheet) = &c.sheet {
                let _ = c.instance.resize(sheet, size, scale as f32);
            }
            return Ok(());
        }
        if self.test == Test::SlowFirst && self.copies.is_empty() {
            std::thread::sleep(Duration::from_secs(5));
        }
        let instance = Arc::new(
            self.compiled
                .start(&self.events)
                .map_err(|e| format!("it does not start: {e}"))?,
        );
        for ((text, name), value) in &self.values {
            tell(&instance, *text, name, value);
        }
        for ((text, name), value) in self.values_on.get(&slot).into_iter().flatten() {
            tell(&instance, *text, name, value);
        }
        let surface = self.compositor.create_surface(&self.queue.handle(), ());
        self.slots
            .lock()
            .unwrap()
            .insert(wayland_client::Proxy::id(&surface).protocol_id(), slot);
        let sheet = instance
            .attach(
                &self.host,
                &surface,
                View {
                    origin: (0.0, 0.0),
                    size,
                    scale: scale as f32,
                    input_region: false,
                    ..View::default()
                },
            )
            .map_err(|e| format!("it cannot be shown: {e}"))?;
        sheet.set_text_to(TextTo::Nothing);
        self.copies.insert(
            slot,
            Copy {
                instance,
                surface,
                sheet: Some(sheet),
            },
        );
        Ok(())
    }
}

fn tell(i: &Instance, text: bool, name: &str, value: &str) {
    if text {
        i.text(name, value);
    } else {
        i.fact(name, value);
    }
}

// ── the small compositor ─────────────────────────────────────────────

/// What a surface has been asked since its last commit.
#[derive(Default)]
struct Pending {
    attach: Option<Option<u32>>,
    scale: u32,
    damage: Vec<[i32; 4]>,
    callbacks: Vec<WlCallback>,
}

struct Server {
    wire: RawFd,
    slots: Arc<Mutex<HashMap<u32, u8>>>,
    surfaces: HashMap<ObjectId, Pending>,
    /// Frame callbacks waiting for the program, by monitor.
    waiting: HashMap<u8, Vec<WlCallback>>,
    buffers: HashMap<u32, WlBuffer>,
    next: u32,
}

impl Server {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn say(&self, up: &Up) {
        say(self.wire, up);
    }
}

struct Peer;
impl ClientData for Peer {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

fn serve(
    stream: UnixStream,
    wire: RawFd,
    slots: Arc<Mutex<HashMap<u32, u8>>>,
    from_main: Receiver<Down>,
    wake: OwnedFd,
) {
    let mut display: Display<Server> = match Display::new() {
        Ok(d) => d,
        Err(e) => {
            say(
                wire,
                &Up::Failed {
                    why: format!("no compositor of its own: {e}"),
                },
            );
            return;
        }
    };
    let dh = display.handle();
    dh.create_global::<Server, WlCompositor, ()>(4, ());
    dh.create_global::<Server, WlShm, ()>(1, ());
    if let Err(e) = display.handle().insert_client(stream, Arc::new(Peer)) {
        say(
            wire,
            &Up::Failed {
                why: format!("its compositor has no client: {e}"),
            },
        );
        return;
    }
    let mut state = Server {
        wire,
        slots,
        surfaces: HashMap::new(),
        waiting: HashMap::new(),
        buffers: HashMap::new(),
        next: 0,
    };
    loop {
        let poll_fd: RawFd = display.backend().poll_fd().as_raw_fd();
        let mut fds = [
            libc::pollfd {
                fd: poll_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: our array of two pollfds.
        unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        let mut b = [0u8; 64];
        // SAFETY: reading into our buffer from our pipe.
        while unsafe { libc::read(wake.as_raw_fd(), b.as_mut_ptr().cast(), b.len()) } > 0 {}
        if display.dispatch_clients(&mut state).is_err() {
            say(
                wire,
                &Up::Failed {
                    why: "its compositor lost scaena".into(),
                },
            );
            return;
        }
        for d in from_main.try_iter() {
            match d {
                Down::Frame { slot, time } => {
                    for cb in state.waiting.remove(&slot).unwrap_or_default() {
                        cb.done(time);
                    }
                }
                Down::Release { buffer } => {
                    if let Some(b) = state.buffers.get(&buffer) {
                        b.release();
                    }
                }
                _ => {}
            }
        }
        let _ = display.flush_clients();
    }
}

impl GlobalDispatch<WlCompositor, ()> for Server {
    fn bind(_: &mut Server, _: &DisplayHandle, _: &Client, r: New<WlCompositor>, _: &(), d: &mut DataInit<'_, Server>) {
        d.init(r, ());
    }
}

impl Dispatch<WlCompositor, ()> for Server {
    fn request(
        state: &mut Server,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        d: &mut DataInit<'_, Server>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                let s = d.init(id, ());
                state.surfaces.insert(
                    s.id(),
                    Pending {
                        scale: 1,
                        ..Pending::default()
                    },
                );
            }
            wl_compositor::Request::CreateRegion { id } => {
                d.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegion, ()> for Server {
    fn request(
        _: &mut Server,
        _: &Client,
        _: &WlRegion,
        _: wl_region::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Server>,
    ) {
    }
}

impl Dispatch<WlCallback, ()> for Server {
    fn request(
        _: &mut Server,
        _: &Client,
        _: &WlCallback,
        _: wayland_server::protocol::wl_callback::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Server>,
    ) {
    }
}

impl Dispatch<WlSurface, ()> for Server {
    fn request(
        state: &mut Server,
        _: &Client,
        surface: &WlSurface,
        request: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        d: &mut DataInit<'_, Server>,
    ) {
        let id = surface.id();
        match request {
            wl_surface::Request::Attach { buffer, .. } => {
                let b = buffer.and_then(|b| b.data::<u32>().copied());
                if let Some(p) = state.surfaces.get_mut(&id) {
                    p.attach = Some(b);
                }
            }
            wl_surface::Request::DamageBuffer { x, y, width, height } => {
                if let Some(p) = state.surfaces.get_mut(&id) {
                    p.damage.push([x, y, width, height]);
                }
            }
            wl_surface::Request::Damage { .. } => {
                // Surface coordinates: the whole buffer is damaged.
                if let Some(p) = state.surfaces.get_mut(&id) {
                    p.damage.push([0, 0, i32::MAX, i32::MAX]);
                }
            }
            wl_surface::Request::Frame { callback } => {
                let cb = d.init(callback, ());
                if let Some(p) = state.surfaces.get_mut(&id) {
                    p.callbacks.push(cb);
                }
            }
            wl_surface::Request::SetBufferScale { scale } => {
                if let Some(p) = state.surfaces.get_mut(&id) {
                    p.scale = scale.clamp(1, 4) as u32;
                }
            }
            wl_surface::Request::Commit => {
                let slot = state.slots.lock().unwrap().get(&id.protocol_id()).copied();
                let Some(p) = state.surfaces.get_mut(&id) else { return };
                let attach = match p.attach.take() {
                    None => Attach::Keep,
                    Some(None) => Attach::None,
                    Some(Some(b)) => Attach::Buffer(b),
                };
                let damage = std::mem::take(&mut p.damage);
                let callbacks = std::mem::take(&mut p.callbacks);
                let scale = p.scale;
                let Some(slot) = slot else {
                    // Not one of the copies' surfaces: nothing is shown of it.
                    for cb in callbacks {
                        cb.done(0);
                    }
                    return;
                };
                let frame = !callbacks.is_empty();
                state.waiting.entry(slot).or_default().extend(callbacks);
                state.say(&Up::Commit {
                    slot,
                    attach,
                    scale,
                    frame,
                    damage,
                });
            }
            wl_surface::Request::Destroy => {
                state.surfaces.remove(&id);
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<WlShm, ()> for Server {
    fn bind(_: &mut Server, _: &DisplayHandle, _: &Client, r: New<WlShm>, _: &(), d: &mut DataInit<'_, Server>) {
        let shm = d.init(r, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for Server {
    fn request(
        state: &mut Server,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        _: &(),
        _: &DisplayHandle,
        d: &mut DataInit<'_, Server>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            let pool = state.id();
            d.init(id, pool);
            state.say(&Up::Pool {
                pool,
                size: size.max(0) as u32,
                fd,
            });
        }
    }
}

impl Dispatch<WlShmPool, u32> for Server {
    fn request(
        state: &mut Server,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &u32,
        _: &DisplayHandle,
        d: &mut DataInit<'_, Server>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let buffer = state.id();
                let b = d.init(id, buffer);
                state.buffers.insert(buffer, b);
                let format = match format.into_result() {
                    Ok(f) => u32::from(f),
                    Err(_) => u32::MAX,
                };
                state.say(&Up::Buffer {
                    buffer,
                    pool: *pool,
                    offset: offset.max(0) as u32,
                    w: width.max(0) as u32,
                    h: height.max(0) as u32,
                    stride: stride.max(0) as u32,
                    format,
                });
            }
            wl_shm_pool::Request::Resize { size } => state.say(&Up::PoolResize {
                pool: *pool,
                size: size.max(0) as u32,
            }),
            wl_shm_pool::Request::Destroy => state.say(&Up::PoolGone { pool: *pool }),
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, u32> for Server {
    fn request(
        state: &mut Server,
        _: &Client,
        _: &WlBuffer,
        request: wl_buffer::Request,
        buffer: &u32,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Server>,
    ) {
        if let wl_buffer::Request::Destroy = request {
            state.buffers.remove(buffer);
            state.say(&Up::BufferGone { buffer: *buffer });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_command_line_goes_and_comes_back() {
        let a = Args {
            folder: "/run/x/face".into(),
            scene: "/run/x/face/lock.scn".into(),
            still: true,
            read: vec!["/usr/share/w.png".into(), "/home/u/.face".into()],
        };
        let v: Vec<String> = a
            .to_args()
            .into_iter()
            .skip(1)
            .map(|s| s.into_string().unwrap())
            .collect();
        let b = Args::parse(&v).unwrap();
        assert_eq!(
            (b.folder, b.scene, b.still, b.read),
            (a.folder, a.scene, a.still, a.read)
        );
        assert!(Args::parse(&["f".into(), "s".into(), "--net".into()]).is_err());
    }
}
