//! The Wayland side: the connection, a full-screen layer surface on the
//! overlay layer of every monitor (with a card subsurface over its middle
//! and a chrome subsurface, as big as the monitor, over both),
//! the keyboard and the pointer, and the loop that ties them to the state
//! machine, greetd, logind and the scene.
//!
//! limen runs nothing but this client while the greeter is up (the wrapper
//! starts it with no window manager and no shell), so overlay layer surfaces
//! anchored to every edge with an exclusive zone of -1 cover each monitor,
//! and keyboard interactivity `exclusive` gives the keyboard to the greeter
//! whatever the pointer does (limen gives the keyboard to the topmost such
//! surface, with or without a window manager).
//!
//! Wayland handlers only record what happened; the loop acts on it, so the
//! order of things is in one place.

use std::{
    os::fd::{AsFd, AsRawFd, OwnedFd},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use pleamar::embed::{Host, KeyState};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
    backend::WaylandError,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_keyboard::{self, WlKeyboard},
        wl_output::{self, WlOutput},
        wl_pointer::{self, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{self, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
};

use crate::{
    clock, face,
    facerelay::{BufData, FrameData, Relay},
    link::Link,
    memory::Memory,
    power::{Logind, Told},
    scene::{Around, FALLBACK_CARD, GreeterScene, SLOTS},
    state::{Action, Greeter, Key},
    theme,
};

/// What the program was asked to do.
pub struct Settings {
    pub scene: PathBuf,
    /// Where the people's wallpapers come from.
    pub walls: crate::wallpaper::Sources,
    /// The system's appearance (`victi.toml`), before the login screen's changes.
    pub base: victi_config::Appearance,
    pub host: String,
    pub state_dir: PathBuf,
    /// How long to keep the last frame after greetd said yes, waiting for
    /// the compositor to go away.
    pub linger: Duration,
    /// No backdrop shader, no glass (`--plain-backdrop`, `--no-glass`).
    pub plain_backdrop: bool,
    pub no_glass: bool,
    /// The system's settings (`/etc/victi`): the face the administrator chose.
    pub config_dir: PathBuf,
}

/// How the greeter ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// greetd will start the session.
    Started,
    /// The connection to greetd broke.
    Lost,
}

// ── state the Wayland handlers write ─────────────────────────────────

struct Output {
    name: u32,
    wl: WlOutput,
    scale: i32,
    ready: bool,
}

#[derive(Clone)]
enum Pointer {
    Enter { surface: WlSurface, x: f64, y: f64 },
    Leave { surface: WlSurface },
    Motion { x: f64, y: f64 },
    Button { code: u32, pressed: bool },
    Wheel { notches: f32 },
}

#[derive(Default)]
struct Inbox {
    /// (output's registry name, serial, width, height)
    configures: Vec<(u32, u32, u32, u32)>,
    closed: Vec<u32>,
    removed: Vec<u32>,
    /// (evdev code, pressed, what it means): translated as it comes, with
    /// the modifiers of that moment (a Shift released later in the same
    /// batch must not undo Shift+Tab).
    keys: Vec<(u32, bool, Option<Key>)>,
    /// The surface that has the keyboard changed (`wl_keyboard.enter`, `leave`).
    keyboard_moved: bool,
    pointer: Vec<Pointer>,
    synced: bool,
}

pub struct Wl {
    outputs: Vec<Output>,
    inbox: Inbox,
    /// scaena's side of the connection: its keyboard (`Host::keys`) turns
    /// keys into text, composing dead keys and Compose, and says what the
    /// greeter shows and chooses of it (Caps Lock, the layouts and their
    /// names).
    host: Rc<Host>,
    /// The last modifiers the compositor sent (depressed, latched, locked, group).
    mods: (u32, u32, u32, u32),
    /// A layout chosen on the login screen, over the compositor's group.
    layout_override: Option<u32>,
    repeat: (i32, i32),
    pointer_serial: u32,
    /// The surface that has the keyboard.
    keyboard_on: Option<WlSurface>,
}

pub struct Globals {
    compositor: WlCompositor,
    subcompositor: WlSubcompositor,
    shm: WlShm,
    layers: ZwlrLayerShellV1,
    _keyboard: WlKeyboard,
    _pointer: Option<WlPointer>,
    cursor: Option<WpCursorShapeDeviceV1>,
}

pub struct Client {
    pub connection: Connection,
    queue: EventQueue<Wl>,
    qh: QueueHandle<Wl>,
    globals: Globals,
    wl: Wl,
}

impl Client {
    pub fn connect() -> Result<Self, String> {
        let connection = Connection::connect_to_env().map_err(|e| format!("no Wayland compositor: {e}"))?;
        let (list, mut queue) =
            registry_queue_init::<Wl>(&connection).map_err(|e| format!("reading the compositor's globals: {e}"))?;
        let qh = queue.handle();
        let globals = bind(&list, &qh)?;
        // scaena binds what it needs through our registry: a second one would
        // stay in the compositor for as long as the connection lives.
        let host = Host::with_globals(&connection, &list).map_err(|e| format!("scaena on the connection: {e}"))?;
        let mut wl = Wl {
            outputs: Vec::new(),
            inbox: Inbox::default(),
            host: Rc::new(host),
            mods: (0, 0, 0, 0),
            layout_override: None,
            repeat: (25, 600),
            pointer_serial: 0,
            keyboard_on: None,
        };
        for g in list.contents().clone_list() {
            if g.interface == "wl_output" {
                wl.add_output(list.registry(), g.name, g.version, &qh);
            }
        }
        queue
            .roundtrip(&mut wl)
            .map_err(|e| format!("talking to the compositor: {e}"))?;
        Ok(Self {
            connection,
            queue,
            qh,
            globals,
            wl,
        })
    }

    fn pump(&mut self, timeout: Duration, extra: &[i32]) -> Result<(), String> {
        self.queue
            .dispatch_pending(&mut self.wl)
            .map_err(|e| format!("the compositor: {e}"))?;
        let _ = self.connection.flush();
        if let Some(guard) = self.queue.prepare_read() {
            let fd = guard.connection_fd().as_raw_fd();
            let mut fds = vec![libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            }];
            for e in extra {
                fds.push(libc::pollfd {
                    fd: *e,
                    events: libc::POLLIN,
                    revents: 0,
                });
            }
            let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
            // SAFETY: an array of pollfds of the given length.
            let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ms) };
            if n > 0 && fds[0].revents != 0 {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(format!("the compositor: {e}")),
                }
            } else {
                drop(guard);
            }
        }
        self.queue
            .dispatch_pending(&mut self.wl)
            .map_err(|e| format!("the compositor: {e}"))?;
        Ok(())
    }

    fn sync(&mut self) -> Result<(), String> {
        self.wl.inbox.synced = false;
        self.connection.display().sync(&self.qh, ());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.wl.inbox.synced {
            if Instant::now() > deadline {
                return Err("the compositor does not answer".into());
            }
            self.pump(Duration::from_millis(50), &[])?;
        }
        Ok(())
    }

    /// Runs the login screen until greetd will start a session (or is gone).
    pub fn run(
        &mut self,
        settings: &Settings,
        greeter: &mut Greeter,
        first: Vec<Action>,
        link: &Link,
        logind: Option<&Logind>,
    ) -> Result<Ended, String> {
        let appearance = theme::apply(&settings.base, &greeter.access());
        let scene = match GreeterScene::open(&self.wl.host, &settings.scene, &appearance) {
            Ok(mut s) => {
                s.fact("plain_backdrop", if settings.plain_backdrop { "true" } else { "false" });
                s.fact("no_glass", if settings.no_glass { "true" } else { "false" });
                if settings.plain_backdrop || settings.no_glass {
                    println!(
                        "trial: {}{}",
                        if settings.plain_backdrop { "plain backdrop " } else { "" },
                        if settings.no_glass { "no glass" } else { "" }
                    );
                }
                Some(s)
            }
            Err(e) => {
                // A login screen that cannot draw its scene still takes the
                // keys, on plain surfaces: someone who knows their way can
                // still log in.
                eprintln!("victi-greeter: the scene did not open ({e}); plain surfaces instead");
                None
            }
        };
        if let Some(s) = &scene
            && !s.draws_glass()
        {
            eprintln!("victi-greeter: the compositor has no limen_materials_v1: scaena draws the card's glass");
        }
        let card_base = scene.as_ref().map_or(
            (f64::from(FALLBACK_CARD.0), f64::from(FALLBACK_CARD.1)),
            GreeterScene::card_size,
        );
        // The face the administrator chose, checked and loaded meanwhile.
        let face_expected = scene.is_some() && face::chosen(&settings.config_dir);
        let face_loading = face_expected.then(|| {
            face::start(
                &settings.config_dir,
                &settings.scene,
                face::copy_dir(&settings.state_dir),
            )
        });
        let mut screen = Screen {
            surfaces: Vec::new(),
            scene,
            held: None,
            next_clock: Instant::now(),
            font_size: appearance.font_size,
            card_base,
            form: None,
            pointer_on: None,
            appearance,
            keyboard_unsaid: true,
            walls: crate::wallpaper::Walls::new(settings.walls.clone()),
            face_expected,
            face_loading,
            pending_face: None,
            face: None,
            face_live: false,
            face_shown: false,
            revealing: Vec::new(),
            wall_dirs: [settings.walls.copies.clone()]
                .into_iter()
                .flatten()
                .chain(settings.walls.builtin_dirs.iter().cloned())
                .collect(),
            battery: crate::faceshow::battery(),
        };
        let result = self.lead(&mut screen, settings, greeter, first, link, logind);
        if !matches!(result, Ok(Ended::Started)) {
            screen.teardown();
            let _ = self.sync();
        }
        // After a start the surfaces stay as they are: the last frame stays
        // on screen until the compositor goes (the wrapper ends it).
        if let Some(scene) = screen.scene.take() {
            if matches!(result, Ok(Ended::Started)) {
                // Keep the sheets' buffers: leak nothing, show the last frame.
                std::mem::forget(std::mem::take(&mut screen.surfaces));
                std::mem::forget(screen.face.take());
                std::mem::forget(scene);
            } else {
                scene.close();
            }
        }
        result
    }

    fn act(
        &mut self,
        actions: Vec<Action>,
        screen: &mut Screen,
        settings: &Settings,
        greeter: &mut Greeter,
        link: &Link,
        logind: Option<&Logind>,
    ) -> bool {
        let mut started = false;
        for action in actions {
            match action {
                Action::Send(order) => {
                    println!("{}", order_line(&order));
                    link.send(order);
                }
                Action::Started => started = true,
                Action::NextLayout => self.wl.next_layout(),
                Action::Power(p) => {
                    println!("power {}", p.name());
                    match logind {
                        Some(l) => l.ask(p),
                        None => eprintln!("victi-greeter: no logind to {}", p.name()),
                    }
                }
                Action::Access(row) => {
                    let current = theme::resolved(&settings.base, &greeter.access());
                    greeter.toggle_access(row, current);
                    println!("access {row}");
                    let appearance = theme::apply(&settings.base, &greeter.access());
                    screen.restyle(appearance);
                }
                Action::Save => save(&greeter.memory, settings),
            }
        }
        started
    }

    fn lead(
        &mut self,
        screen: &mut Screen,
        settings: &Settings,
        greeter: &mut Greeter,
        first: Vec<Action>,
        link: &Link,
        logind: Option<&Logind>,
    ) -> Result<Ended, String> {
        let mut started_at: Option<Instant> = None;
        let mut lost_at: Option<Instant> = None;
        let mut pending = first;
        let mut shown = false;
        let mut said: (&str, &str, &str) = ("", "", "");
        println!("ready");
        loop {
            let now = Instant::now();
            let mut actions = std::mem::take(&mut pending);
            for output in self.wl.outputs.iter().filter(|o| o.ready) {
                if !screen.surfaces.iter().any(|s| s.output == output.name) {
                    screen.add_surface(output, &self.globals, &self.qh);
                }
            }
            let inbox = std::mem::take(&mut self.wl.inbox);
            for name in inbox.closed.iter().chain(&inbox.removed) {
                screen.remove_surface(*name);
            }
            for name in inbox.removed {
                self.wl.outputs.retain(|o| {
                    if o.name == name {
                        o.wl.release();
                    }
                    o.name != name
                });
            }
            for (name, serial, w, h) in inbox.configures {
                let scale = self
                    .wl
                    .outputs
                    .iter()
                    .find(|o| o.name == name)
                    .map_or(1, |o| o.scale.max(1));
                screen.configured(name, serial, (w, h), scale, &self.globals, &self.qh);
            }

            if inbox.keyboard_moved || screen.keyboard_unsaid {
                screen.keyboard_moved(self.wl.keyboard_on.as_ref());
            }

            if started_at.is_none() {
                for (code, pressed, key) in inbox.keys {
                    if let Some(key) = key {
                        actions.extend(greeter.key(key.clone(), now));
                        let repeats = !matches!(key, Key::Enter | Key::Escape | Key::Tab | Key::BackTab);
                        let (rate, delay) = self.wl.repeat;
                        screen.held = (pressed && repeats && rate > 0).then(|| Held {
                            code,
                            key,
                            next: now + Duration::from_millis(delay.max(0) as u64),
                            interval: Duration::from_millis(1000 / rate.max(1) as u64),
                        });
                    } else if !pressed && screen.held.as_ref().is_some_and(|h| h.code == code) {
                        screen.held = None;
                    }
                }
                if let Some(held) = &mut screen.held
                    && now >= held.next
                {
                    held.next = now + held.interval;
                    let key = held.key.clone();
                    actions.extend(greeter.key(key, now));
                }
                for p in inbox.pointer {
                    screen.pointer(p, &self.wl, &self.globals);
                }
                // The face, once loaded; taken away if it fails or is slow.
                if let Some(got) = screen.face_loading.as_mut().and_then(face::Loading::poll) {
                    screen.face_loading = None;
                    match got {
                        Ok(Some(f)) => screen.face_ready(f),
                        Ok(None) => {}
                        Err(e) => {
                            eprintln!("victi-greeter: the chosen face is not shown: {e}; the login screen's own");
                            println!("face refused");
                            screen.drop_face_surfaces();
                        }
                    }
                }
                if shown && screen.face.is_none() && screen.pending_face.is_some() {
                    screen.start_face(&self.globals, &self.qh);
                }
                if let Some(f) = &mut screen.face {
                    f.pause(screen.appearance.reduced_motion);
                    f.poll();
                }
                if let Some(why) = screen.face.as_mut().and_then(Relay::trouble) {
                    screen.face_down(&why);
                }
                if !screen.face_live && screen.face.as_ref().is_some_and(Relay::ready) {
                    screen.go_live();
                }
                screen.reveal_when_drawn();
                if let Some(scene) = &screen.scene {
                    let first_row = greeter.shown(now).first;
                    for (event, sheet) in scene.drain_events() {
                        match event {
                            pleamar::embed::Event::Emitted { name, value, .. } => {
                                if let Some(ui) = crate::scene::ui_event(&name, value, first_row) {
                                    actions.extend(greeter.ui(ui, now));
                                }
                            }
                            pleamar::embed::Event::Cursor { cursor, .. }
                                if sheet.is_some() && screen.pointer_on.is_some() =>
                            {
                                self.wl.set_cursor(&self.globals, cursor.shape());
                            }
                            _ => {}
                        }
                    }
                }
                while let Some(heard) = link.heard() {
                    if let crate::link::Heard::Broken(e) = &heard {
                        eprintln!("victi-greeter: lost greetd: {e}");
                        lost_at.get_or_insert(now);
                    }
                    actions.extend(greeter.heard(heard, now));
                }
                if let Some(l) = logind {
                    while let Some(told) = l.told() {
                        match told {
                            Told::Can(can) => greeter.set_power(can),
                            Told::Done(p, Ok(())) => println!("power {} done", p.name()),
                            Told::Done(p, Err(e)) => eprintln!("victi-greeter: logind would not {}: {e}", p.name()),
                        }
                    }
                }
                greeter.set_layouts(self.wl.layout().1);
                greeter.tick(now);
                if self.act(actions, screen, settings, greeter, link, logind) {
                    println!("started");
                    started_at = Some(now);
                }
            } else if let Some(scene) = &screen.scene {
                let _ = scene.drain_events();
            }
            if now >= screen.next_clock {
                screen.next_clock = now + clock::until_next_minute();
                screen.battery = crate::faceshow::battery();
            }
            screen.deferred_acks();
            screen.show(greeter, &self.wl, settings, now);
            // A line for each step (what the screen shows, never what is
            // typed): the log, and the tests, follow them.
            let s = greeter.shown(now);
            let steps = (s.phase, s.focus.name(), s.menu);
            if steps.0 != said.0 {
                println!("phase {}", steps.0);
            }
            if steps.1 != said.1 {
                println!("focus {}", steps.1);
            }
            if steps.2 != said.2 {
                println!("menu {}", steps.2);
            }
            said = steps;
            // Once every monitor shows the scene's frames (and not the plain
            // colour of the start), say so: tests and the log wait for it.
            if !shown && screen.presented() {
                shown = true;
                println!("shown");
            }
            if let Some(f) = &mut screen.face {
                f.poll();
            }
            let _ = self.connection.flush();

            if let Some(t) = started_at
                && now.duration_since(t) >= settings.linger
            {
                return Ok(Ended::Started);
            }
            if let Some(t) = lost_at
                && now.duration_since(t) >= Duration::from_secs(5)
            {
                return Ok(Ended::Lost);
            }

            let mut wake = screen.next_clock;
            if let Some(t) = greeter.next_tick(now) {
                wake = wake.min(t);
            }
            if let Some(h) = &screen.held {
                wake = wake.min(h.next);
            }
            if let Some(t) = started_at {
                wake = wake.min(t + settings.linger);
            }
            if let Some(t) = lost_at {
                wake = wake.min(t + Duration::from_secs(5));
            }
            if let Some(t) = screen.face.as_ref().and_then(Relay::next_wake) {
                wake = wake.min(t);
            }
            let mut timeout = wake
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1));
            if screen.surfaces.iter().any(|s| s.resizing.is_some()) || !screen.revealing.is_empty() {
                timeout = timeout.min(Duration::from_millis(10));
            }
            if !shown {
                timeout = timeout.min(Duration::from_millis(30));
            }
            let mut wake_fds = vec![link.wake_fd()];
            if let Some(l) = logind {
                wake_fds.push(l.wake_fd());
            }
            if let Some(scene) = &screen.scene {
                wake_fds.push(scene.events_fd());
            }
            if let Some(fd) = screen.face_loading.as_ref().and_then(face::Loading::wake_fd) {
                wake_fds.push(fd);
            }
            if screen.face_loading.as_ref().is_some_and(|l| l.wake_fd().is_none()) {
                timeout = timeout.min(Duration::from_millis(50));
            }
            if let Some(f) = &screen.face {
                wake_fds.push(f.fd());
            }
            match self.pump(timeout, &wake_fds) {
                Ok(()) => {}
                // The wrapper ends the compositor once greetd said yes: the
                // last frame stayed on screen until then.
                Err(_) if started_at.is_some() => return Ok(Ended::Started),
                Err(e) => return Err(e),
            }
        }
    }
}

/// The line said for an order: what it is, never what it carries.
fn order_line(order: &crate::link::Order) -> String {
    use crate::link::Order;
    match order {
        Order::Create(_) => "create_session".into(),
        Order::Answer(Some(_)) => "answer".into(),
        Order::Answer(None) => "acknowledge".into(),
        Order::Start { .. } => "start_session".into(),
        Order::Cancel => "cancel_session".into(),
    }
}

fn save(memory: &Memory, settings: &Settings) {
    if let Err(e) = memory.save(&settings.state_dir) {
        eprintln!(
            "victi-greeter: cannot remember the last user and session in {} ({e})",
            settings.state_dir.display()
        );
    }
}

fn bind(list: &GlobalList, qh: &QueueHandle<Wl>) -> Result<Globals, String> {
    let need = |what: &str| format!("the compositor has no {what}");
    let compositor: WlCompositor = list.bind(qh, 4..=6, ()).map_err(|_| need("wl_compositor"))?;
    let subcompositor: WlSubcompositor = list.bind(qh, 1..=1, ()).map_err(|_| need("wl_subcompositor"))?;
    let shm: WlShm = list.bind(qh, 1..=1, ()).map_err(|_| need("wl_shm"))?;
    let layers: ZwlrLayerShellV1 = list.bind(qh, 1..=4, ()).map_err(|_| need("zwlr_layer_shell_v1"))?;
    let seat: WlSeat = list.bind(qh, 1..=7, ()).map_err(|_| need("wl_seat"))?;
    let keyboard = seat.get_keyboard(qh, ());
    let pointer = Some(seat.get_pointer(qh, ()));
    let cursor = list
        .bind::<WpCursorShapeManagerV1, _, _>(qh, 1..=1, ())
        .ok()
        .zip(pointer.as_ref())
        .map(|(m, p)| m.get_pointer(p, qh, ()));
    Ok(Globals {
        compositor,
        subcompositor,
        shm,
        layers,
        _keyboard: keyboard,
        _pointer: pointer,
        cursor,
    })
}

impl Wl {
    fn add_output(&mut self, registry: &WlRegistry, name: u32, version: u32, qh: &QueueHandle<Wl>) {
        let wl: WlOutput = registry.bind(name, version.min(4), qh, name);
        self.outputs.push(Output {
            name,
            wl,
            scale: 1,
            ready: false,
        });
    }

    fn apply_mods(&mut self) {
        let (d, l, k, g) = self.mods;
        let group = self.layout_override.unwrap_or(g);
        self.host.modifiers(d, l, k, group);
    }

    /// The next layout of the keymap, on the login screen only.
    fn next_layout(&mut self) {
        let (n, now) = self
            .host
            .keys()
            .layouts()
            .map_or((1, 0), |(names, now)| (names.len().max(1), now));
        self.layout_override = Some(((now + 1) % n) as u32);
        self.apply_mods();
        println!("layout {}", self.layout().0);
    }

    /// A key press as the state machine's key: scaena's keyboard makes its
    /// keysym and its text (composed), and no key reaches the scene.
    fn translate(&self, code: u32) -> Option<Key> {
        self.host
            .keys()
            .translate(code, KeyState::Pressed)
            .and_then(crate::keys::meaning)
    }

    fn caps_lock(&self) -> bool {
        self.host.keys().caps_lock()
    }

    /// The layout in use and whether there is more than one.
    fn layout(&self) -> (String, bool) {
        let keys = self.host.keys();
        let many = keys.layouts().is_some_and(|(names, _)| names.len() > 1);
        (keys.layout_name().unwrap_or_default(), many)
    }

    fn set_cursor(&self, g: &Globals, shape: u32) {
        if let Some(device) = &g.cursor
            && let Ok(shape) = wp_cursor_shape_device_v1::Shape::try_from(shape)
        {
            device.set_shape(self.pointer_serial, shape);
        }
    }
}

// ── the screen while it is up ─────────────────────────────────────────

struct Held {
    code: u32,
    key: Key,
    next: Instant,
    interval: Duration,
}

/// Which of a monitor's three surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Backdrop,
    Card,
    Chrome,
}

/// The scene on a monitor's three surfaces.
struct Sheets {
    backdrop: pleamar::embed::Sheet,
    card: pleamar::embed::Sheet,
    chrome: pleamar::embed::Sheet,
}

impl Sheets {
    fn get(&self, part: Part) -> &pleamar::embed::Sheet {
        match part {
            Part::Backdrop => &self.backdrop,
            Part::Card => &self.card,
            Part::Chrome => &self.chrome,
        }
    }

    fn presented(&self) -> bool {
        [&self.backdrop, &self.card, &self.chrome]
            .iter()
            .all(|s| s.presented().is_some())
    }

    fn detach(self, scene: &GreeterScene) {
        scene.detach(self.chrome);
        scene.detach(self.card);
        scene.detach(self.backdrop);
    }
}

/// One monitor: its layer surface (the backdrop), the card over its middle
/// and the chrome over both, as big as the monitor.
struct Surface {
    output: u32,
    slot: Option<usize>,
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    card: WlSurface,
    card_sub: WlSubsurface,
    chrome: WlSurface,
    chrome_sub: WlSubsurface,
    /// The chosen face, between the backdrop and the card; its subsurface
    /// is destroyed (which hides it at once) when it is taken away.
    face_surface: Option<WlSurface>,
    face_sub: Option<WlSubsurface>,
    size: Option<(u32, u32)>,
    scale: f32,
    card_rect: (i32, i32, u32, u32),
    sheets: Option<Sheets>,
    plain: Option<WlBuffer>,
    resizing: Option<pleamar::embed::Commit>,
    deferred_ack: Option<u32>,
}

impl Surface {
    fn destroy(self, scene: Option<&GreeterScene>) {
        if let (Some(scene), Some(sheets)) = (scene, self.sheets) {
            sheets.detach(scene);
        }
        if let Some(sub) = self.face_sub {
            sub.destroy();
        }
        if let Some(f) = self.face_surface {
            f.destroy();
        }
        self.chrome_sub.destroy();
        self.chrome.destroy();
        self.card_sub.destroy();
        self.card.destroy();
        self.layer.destroy();
        self.surface.destroy();
    }
}

struct Screen {
    surfaces: Vec<Surface>,
    scene: Option<GreeterScene>,
    held: Option<Held>,
    next_clock: Instant,
    font_size: f64,
    card_base: (f64, f64),
    /// The slot that shows the form; `None` until a monitor is there.
    form: Option<usize>,
    /// Where the pointer is: an output and which of its surfaces.
    pointer_on: Option<(u32, Part)>,
    appearance: victi_config::Appearance,
    /// The scene has not been told which of its sheets has the keyboard
    /// since that changed or a sheet was attached.
    keyboard_unsaid: bool,
    /// The people's wallpapers, each read once.
    walls: crate::wallpaper::Walls,
    /// A face is chosen: each monitor gets a subsurface for it.
    face_expected: bool,
    /// The chosen face while it is checked and loaded.
    face_loading: Option<face::Loading>,
    /// The face, loaded, until the login screen's own is shown and it starts.
    pending_face: Option<std::sync::Arc<face::Face>>,
    /// The face, while it runs (its worker: lock/src/facerelay.rs).
    face: Option<Relay<Wl>>,
    /// It is shown: the card is where the look put it.
    face_live: bool,
    face_shown: bool,
    /// The card's first frames where the look put it (one a monitor): the
    /// face is shown once all are on screen, never under the card's glass.
    revealing: Vec<pleamar::embed::Commit>,
    /// Where the wallpapers the face may read are (the greeter's copies,
    /// VictiDE's own).
    wall_dirs: Vec<std::path::PathBuf>,
    /// The battery, for the face, read each minute.
    battery: [(&'static str, String); 3],
}

/// Where the card goes on a monitor of `size`, for the font size: centred
/// across, a little below the middle (the clock is above it), clear of the
/// bar at the bottom. `base` is its size at 11 pt, which the scene says
/// (`card_w`, `card_h` in greeter.scn).
/// Where the card goes with a face: its own size, at the place the look
/// chose (`[greeter] anchor`, victi-config's `look::face::place`), clear of
/// the bar.
pub fn face_card_rect(
    size: (u32, u32),
    font_size: f64,
    base: (f64, f64),
    how: &victi_config::look::manifest::ScreenFace,
) -> (i32, i32, u32, u32) {
    let (_, _, cw, ch) = card_rect(size, font_size, base);
    let f = (font_size / 11.0).clamp(0.75, 3.0);
    let bar = ((40.0 + 24.0 + 12.0) * f) as u32;
    let area = (size.0, size.1.saturating_sub(bar).max(1));
    let (x, y, _, _) = victi_config::look::face::place(how.anchor, area, (f64::from(cw), f64::from(ch)));
    (x, y, cw, ch)
}

pub fn card_rect(size: (u32, u32), font_size: f64, base: (f64, f64)) -> (i32, i32, u32, u32) {
    let f = (font_size / 11.0).clamp(0.75, 3.0);
    let (w, h) = (size.0 as f64, size.1 as f64);
    // The bar's row: 40 at 11 pt, 24 from the bottom, 12 more above it.
    let bar = (40.0 + 24.0 + 12.0) * f;
    let cw = (base.0 * f).min(w - 32.0).max(1.0).round();
    let ch = (base.1 * f).min(h - bar - 16.0).max(1.0).round();
    let x = ((w - cw) / 2.0).round();
    let y = (h * 0.56 - ch / 2.0).min(h - bar - ch).max(0.0).round();
    (x as i32, y as i32, cw as u32, ch as u32)
}

impl Screen {
    fn add_surface(&mut self, output: &Output, g: &Globals, qh: &QueueHandle<Wl>) {
        let used: Vec<usize> = self.surfaces.iter().filter_map(|s| s.slot).collect();
        let slot = (0..SLOTS).find(|k| !used.contains(k));
        let surface = g.compositor.create_surface(qh, ());
        let layer = g.layers.get_layer_surface(
            &surface,
            Some(&output.wl),
            zwlr_layer_shell_v1::Layer::Overlay,
            "victi-greeter".into(),
            qh,
            output.name,
        );
        use zwlr_layer_surface_v1::Anchor;
        layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
        layer.set_exclusive_zone(-1);
        layer.set_size(0, 0);
        layer.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive);
        // A new subsurface goes on top of its siblings: the face (when one
        // is chosen, taking no input), the card over it, then the chrome.
        let (face_surface, face_sub) = if self.face_expected && slot.is_some() {
            let f = g.compositor.create_surface(qh, ());
            let sub = g.subcompositor.get_subsurface(&f, &surface, qh, ());
            sub.set_desync();
            sub.set_position(0, 0);
            let region = g.compositor.create_region(qh, ());
            f.set_input_region(Some(&region));
            region.destroy();
            (Some(f), Some(sub))
        } else {
            (None, None)
        };
        let card = g.compositor.create_surface(qh, ());
        let card_sub = g.subcompositor.get_subsurface(&card, &surface, qh, ());
        card_sub.set_desync();
        let chrome = g.compositor.create_surface(qh, ());
        let chrome_sub = g.subcompositor.get_subsurface(&chrome, &surface, qh, ());
        chrome_sub.set_desync();
        chrome_sub.set_position(0, 0);
        surface.commit();
        if self.form.is_none() {
            self.form = slot;
        }
        self.surfaces.push(Surface {
            output: output.name,
            slot,
            surface,
            layer,
            card,
            card_sub,
            chrome,
            chrome_sub,
            face_surface,
            face_sub,
            size: None,
            scale: output.scale.max(1) as f32,
            card_rect: (0, 0, 1, 1),
            sheets: None,
            plain: None,
            resizing: None,
            deferred_ack: None,
        });
    }

    /// Tells the scene which of its sheets has the keyboard (the layer
    /// surface limen gave it to), if any: for assistive technologies the
    /// login screen's window is then the active one. Keys never go to the
    /// scene.
    fn keyboard_moved(&mut self, on: Option<&WlSurface>) {
        self.keyboard_unsaid = false;
        let Some(scene) = &self.scene else {
            return;
        };
        // The scene's keyboard focus is one for all its sheets: told once,
        // on the sheet that has it, or that none has.
        let backdrops = || {
            self.surfaces
                .iter()
                .filter_map(|s| Some((&s.surface, &s.sheets.as_ref()?.backdrop)))
        };
        match backdrops().find(|(surface, _)| on == Some(*surface)) {
            Some((_, backdrop)) => scene.keyboard_focus(backdrop, true),
            None => {
                if let Some((_, backdrop)) = backdrops().next() {
                    scene.keyboard_focus(backdrop, false);
                }
            }
        }
    }

    fn remove_surface(&mut self, output: u32) {
        let Some(i) = self.surfaces.iter().position(|s| s.output == output) else {
            return;
        };
        let s = self.surfaces.remove(i);
        let slot = s.slot;
        if let (Some(f), Some(k)) = (&mut self.face, slot) {
            f.remove(k);
        }
        s.destroy(self.scene.as_ref());
        if let (Some(scene), Some(k)) = (&mut self.scene, slot) {
            scene.fact(&format!("ow.{k}"), "0");
        }
        if self.pointer_on.is_some_and(|(o, _)| o == output) {
            self.pointer_on = None;
        }
        if self.form == slot {
            self.form = self.surfaces.iter().filter_map(|s| s.slot).min();
        }
    }

    fn configured(
        &mut self,
        output: u32,
        serial: u32,
        size: (u32, u32),
        scale: i32,
        g: &Globals,
        qh: &QueueHandle<Wl>,
    ) {
        let (font_size, card_base) = (self.font_size, self.card_base);
        let how = self.live_how();
        let Some(s) = self.surfaces.iter_mut().find(|s| s.output == output) else {
            return;
        };
        let size = (size.0.max(1), size.1.max(1));
        let scale = scale.max(1) as f32;
        if s.size == Some(size) && s.scale == scale {
            if s.resizing.as_ref().is_some_and(|c| c.poll().is_none()) {
                s.deferred_ack = Some(serial);
            } else {
                s.layer.ack_configure(serial);
            }
            return;
        }
        s.card_rect = match &how {
            Some(h) => face_card_rect(size, font_size, card_base, h),
            None => card_rect(size, font_size, card_base),
        };
        let (cx, cy, cw, ch) = s.card_rect;
        let first = s.size.is_none();
        s.size = Some(size);
        s.scale = scale;
        if let (Some(scene), Some(k)) = (&mut self.scene, s.slot) {
            scene.fact(&format!("ow.{k}"), &size.0.to_string());
            scene.fact(&format!("oh.{k}"), &size.1.to_string());
            scene.fact(&format!("cx.{k}"), &cx.to_string());
            scene.fact(&format!("cy.{k}"), &cy.to_string());
            scene.fact("cw", &cw.to_string());
            scene.fact("ch", &ch.to_string());
        }
        if let (Some(scene), Some(sheets)) = (&self.scene, &s.sheets) {
            let (layer, card_sub) = (s.layer.clone(), s.card_sub.clone());
            let commit = scene.resize(&sheets.backdrop, size, scale, move || {
                layer.ack_configure(serial);
                card_sub.set_position(cx, cy);
            });
            let _ = scene.resize(&sheets.card, (cw, ch), scale, || {});
            let _ = scene.resize(&sheets.chrome, size, scale, || {});
            if let (Some(f), Some(k)) = (&mut self.face, s.slot)
                && f.has(k)
            {
                f.resize(k, size, scale as u32, s.card_rect);
            }
            s.resizing = Some(commit);
            s.deferred_ack = None;
            return;
        }
        s.layer.ack_configure(serial);
        s.card_sub.set_position(cx, cy);
        // A plain backdrop at once, before the scene's first frame: limen
        // gives the keyboard to a layer surface once it has a buffer, so
        // keys typed right away are not lost, and the screen is never left
        // with nothing on it.
        let buffer = plain_buffer(g, qh, size, PLAIN);
        s.surface.attach(Some(&buffer), 0, 0);
        s.surface.damage_buffer(0, 0, size.0 as i32, size.1 as i32);
        s.surface.commit();
        s.plain = Some(buffer);
        if first && let (Some(scene), Some(k)) = (&self.scene, s.slot) {
            let backdrop = scene.attach_backdrop(k, &s.surface, size, scale);
            let card = scene.attach_card(k, &s.card, (cw, ch), scale);
            let chrome = scene.attach_chrome(k, &s.chrome, size, scale);
            match (backdrop, card, chrome) {
                (Ok(backdrop), Ok(card), Ok(chrome)) => {
                    s.sheets = Some(Sheets { backdrop, card, chrome });
                    self.keyboard_unsaid = true;
                    self.attach_face(output);
                }
                (b, c, h) => {
                    eprintln!("victi-greeter: the scene cannot show on a monitor; a plain surface instead");
                    for sheet in [b, c, h].into_iter().flatten() {
                        scene.detach(sheet);
                    }
                }
            }
        }
    }

    /// Every monitor with the scene has had a frame of it.
    fn presented(&self) -> bool {
        !self.surfaces.is_empty()
            && self.scene.is_some()
            && self.surfaces.iter().all(|s| match &s.sheets {
                Some(sheets) => sheets.presented(),
                None => s.slot.is_none() && s.size.is_some(),
            })
    }

    fn deferred_acks(&mut self) {
        for s in &mut self.surfaces {
            if s.resizing.as_ref().is_some_and(|c| c.poll().is_some()) {
                s.resizing = None;
                if let Some(serial) = s.deferred_ack.take() {
                    s.layer.ack_configure(serial);
                }
            }
        }
    }

    /// A new appearance (the accessibility menu): the theme, and the card's
    /// size for the font.
    fn restyle(&mut self, appearance: victi_config::Appearance) {
        self.font_size = appearance.font_size;
        if let Some(scene) = &mut self.scene {
            scene.theme(&appearance);
        }
        if let Some(f) = &mut self.face {
            tell_theme(f, &appearance);
        }
        // Wherever the card is now, the face is told.
        self.appearance = appearance;
        self.place_cards();
    }

    /// Each monitor's card where it goes now (the font, the face's request).
    /// Puts every monitor's card where it goes; what comes back is each
    /// card's first commit there.
    fn place_cards(&mut self) -> Vec<pleamar::embed::Commit> {
        let mut commits = Vec::new();
        let how = self.live_how();
        for s in &mut self.surfaces {
            let Some(size) = s.size else { continue };
            s.card_rect = match &how {
                Some(h) => face_card_rect(size, self.font_size, self.card_base, h),
                None => card_rect(size, self.font_size, self.card_base),
            };
            let (cx, cy, cw, ch) = s.card_rect;
            if let (Some(scene), Some(k)) = (&mut self.scene, s.slot) {
                scene.fact(&format!("cx.{k}"), &cx.to_string());
                scene.fact(&format!("cy.{k}"), &cy.to_string());
                scene.fact("cw", &cw.to_string());
                scene.fact("ch", &ch.to_string());
            }
            if let (Some(f), Some(k)) = (&mut self.face, s.slot)
                && f.has(k)
            {
                f.resize(k, size, s.scale as u32, s.card_rect);
            }
            if let (Some(scene), Some(sheets)) = (&self.scene, &s.sheets) {
                let card_sub = s.card_sub.clone();
                commits.push(scene.resize(&sheets.card, (cw, ch), s.scale, move || card_sub.set_position(cx, cy)));
                s.card_sub.set_position(cx, cy);
            }
        }
        commits
    }

    /// Which monitor's surface this is, which of its surfaces, and its slot.
    fn place_of(&self, surface: &WlSurface) -> Option<(u32, Part, Option<usize>)> {
        self.surfaces.iter().find_map(|s| {
            let part = if &s.surface == surface {
                Part::Backdrop
            } else if &s.card == surface {
                Part::Card
            } else if &s.chrome == surface {
                Part::Chrome
            } else {
                return None;
            };
            Some((s.output, part, s.slot))
        })
    }

    fn sheet_at(&self, place: Option<(u32, Part)>) -> Option<&pleamar::embed::Sheet> {
        let (output, part) = place?;
        let s = self.surfaces.iter().find(|s| s.output == output)?;
        Some(s.sheets.as_ref()?.get(part))
    }

    fn pointer(&mut self, p: Pointer, wl: &Wl, g: &Globals) {
        let Some(scene) = &self.scene else { return };
        let instance = scene.instance();
        match p {
            Pointer::Enter { surface, x, y, .. } => {
                let Some((output, part, slot)) = self.place_of(&surface) else {
                    eprintln!("victi-greeter: the pointer entered a surface that is not ours");
                    return;
                };
                if let Some(sheet) = self.sheet_at(Some((output, part))) {
                    instance.pointer_enter(sheet, x, y);
                }
                self.pointer_on = Some((output, part));
                // The form follows the pointer to its monitor.
                if slot.is_some() && slot != self.form {
                    self.form = slot;
                    println!("form {}", slot.unwrap_or(0));
                }
                wl.set_cursor(g, 1);
            }
            Pointer::Leave { surface } => {
                if let Some((output, part, _)) = self.place_of(&surface)
                    && let Some(sheet) = self.sheet_at(Some((output, part)))
                {
                    instance.pointer_leave(sheet);
                }
                self.pointer_on = None;
            }
            Pointer::Motion { x, y } => {
                if let Some(sheet) = self.sheet_at(self.pointer_on) {
                    instance.pointer_motion(sheet, x, y);
                }
            }
            Pointer::Button { code, pressed } => {
                if let Some(sheet) = self.sheet_at(self.pointer_on) {
                    instance.button(sheet, code, pressed);
                }
            }
            Pointer::Wheel { notches } => {
                if let Some(sheet) = self.sheet_at(self.pointer_on) {
                    instance.wheel(sheet, notches);
                }
            }
        }
    }

    fn show(&mut self, greeter: &Greeter, wl: &Wl, settings: &Settings, now: Instant) {
        let (layout_name, layouts) = wl.layout();
        let around = Around {
            caps: wl.caps_lock(),
            layouts,
            layout_name,
            clock: clock::time(),
            date: clock::date(),
            host: settings.host.clone(),
            large_text: theme::resolved(&settings.base, &greeter.access()).large_text == Some(true),
            wall: crate::wallpaper::Shown::default(),
        };
        let form = self.form.unwrap_or(0);
        let Some(scene) = &mut self.scene else { return };
        scene.fact("form", &form.to_string());
        let shown = greeter.shown(now);
        let around = Around {
            wall: self.walls.of(shown.wall_uid),
            ..around
        };
        scene.set_focus(crate::scene::focused_zone(&shown));
        let values = crate::scene::values(&shown, &around);
        if let Some(f) = &mut self.face {
            for (text, name, value) in face::values(&values) {
                f.set(text, &name, &value);
            }
            for (name, value) in &self.battery {
                f.set(false, name, value);
            }
            for s in &self.surfaces {
                let (Some(k), Some(_)) = (s.slot, s.size) else {
                    continue;
                };
                f.set_on(k, false, "form", if k == form { "true" } else { "false" });
            }
        }
        scene.send(values);
    }

    fn teardown(&mut self) {
        if let Some(f) = self.face.take() {
            f.close();
        }
        for s in std::mem::take(&mut self.surfaces) {
            s.destroy(self.scene.as_ref());
        }
    }

    /// The chosen face is loaded: it starts once the login screen's own
    /// face is shown (`shown`).
    fn face_ready(&mut self, f: face::Face) {
        self.pending_face = Some(std::sync::Arc::new(f));
    }

    /// The face's anchor, once it is shown.
    fn live_how(&self) -> Option<victi_config::look::manifest::ScreenFace> {
        if self.face_live {
            self.pending_face.as_ref().map(|f| f.how.clone())
        } else {
            None
        }
    }

    /// Starts the face's worker, as the greeter's user, in the lock's box,
    /// and shows it on every monitor that shows the scene.
    fn start_face(&mut self, g: &Globals, qh: &QueueHandle<Wl>) {
        let Some(f) = self.pending_face.clone() else { return };
        let folder = f.copy.folder.parent().unwrap_or(&f.copy.folder).to_owned();
        let start = crate::facerelay::Start {
            folder: &folder,
            scene: &f.copy.scene,
            read: self.wall_dirs.clone(),
            moving: f.how.motion == victi_config::look::manifest::FaceMotion::Continuous,
            still: self.appearance.reduced_motion,
            facts: victi_config::look::face::GREETER_FACTS,
            texts: victi_config::look::face::GREETER_TEXTS,
        };
        match Relay::spawn(&start, qh, &g.shm) {
            Ok(mut relay) => {
                tell_theme(&mut relay, &self.appearance);
                // The time now, so its first frame has it.
                relay.set(true, "clock_text", &clock::time());
                relay.set(true, "date_text", &clock::date());
                eprintln!(
                    "victi-greeter: the face of the look {} starts (worker {})",
                    f.id,
                    relay.pid()
                );
                self.face = Some(relay);
                let outputs: Vec<u32> = self.surfaces.iter().map(|s| s.output).collect();
                for o in outputs {
                    self.attach_face(o);
                }
            }
            Err(e) => {
                eprintln!("victi-greeter: the chosen face cannot start ({e}); the login screen's own");
                println!("face fallback");
                self.pending_face = None;
                self.drop_face_surfaces();
            }
        }
    }

    /// Shows the face on a monitor that shows the scene.
    fn attach_face(&mut self, output: u32) {
        let font_size = self.font_size;
        let card_base = self.card_base;
        let how = self.pending_face.as_ref().map(|f| f.how.clone());
        let Some(f) = &mut self.face else { return };
        let Some(s) = self.surfaces.iter().find(|s| s.output == output) else {
            return;
        };
        let (Some(k), Some(size), Some(fs), Some(_), Some(how)) = (s.slot, s.size, &s.face_surface, &s.sheets, how)
        else {
            return;
        };
        if f.has(k) {
            return;
        }
        // Where the card will be once the face shows.
        let zone = face_card_rect(size, font_size, card_base, &how);
        f.attach(k, fs, size, s.scale as u32, zone);
    }

    /// Every copy of the face has drawn: the scene leaves the clock and
    /// the date to it, the card goes to the look's place on its plate, the
    /// face shows.
    fn go_live(&mut self) {
        self.face_live = true;
        if let Some(scene) = &mut self.scene {
            scene.fact("face_on", "true");
        }
        self.revealing = self.place_cards();
        self.reveal_when_drawn();
    }

    /// Once the card is solid and in its place on every monitor, the face
    /// shows.
    fn reveal_when_drawn(&mut self) {
        if !self.face_live || (self.face_shown && self.revealing.is_empty()) {
            return;
        }
        if !self.revealing.iter().all(|c| c.poll().is_some()) {
            return;
        }
        self.revealing.clear();
        if let Some(f) = &mut self.face {
            f.reveal();
        }
        if !self.face_shown {
            self.face_shown = true;
            println!("face shown");
        }
    }

    fn drop_face_surfaces(&mut self) {
        self.face_expected = false;
        for s in &mut self.surfaces {
            if let Some(sub) = s.face_sub.take() {
                sub.destroy();
            }
            if let Some(f) = s.face_surface.take() {
                f.destroy();
            }
        }
    }

    /// The face is taken away: hidden at once (its subsurfaces destroyed),
    /// its worker killed without waiting, the login screen's own clock and
    /// date back, the card in its own place.
    fn face_down(&mut self, why: &str) {
        let Some(relay) = self.face.take() else { return };
        let id = self.pending_face.take().map(|f| f.id.clone()).unwrap_or_default();
        eprintln!("victi-greeter: the face of the look {id} is taken away: {why}; the login screen's own");
        println!("face fallback");
        relay.close();
        self.drop_face_surfaces();
        self.revealing.clear();
        self.face_live = false;
        if let Some(scene) = &mut self.scene {
            scene.fact("face_on", "false");
        }
        self.place_cards();
    }
}

/// The theme's facts and texts, for the face.
fn tell_theme(f: &mut Relay<Wl>, appearance: &victi_config::Appearance) {
    for line in theme::lines(appearance) {
        match line {
            theme::Line::Fact(n, v) => f.set_theme(false, &n, &v),
            theme::Line::Text(n, v) => f.set_theme(true, &n, &v),
        }
    }
}

/// The colour of a plain surface (before the scene's first frame, or with
/// no scene): the backdrop's darkest.
const PLAIN: u32 = 0xff080a0d;

fn plain_buffer(g: &Globals, qh: &QueueHandle<Wl>, size: (u32, u32), argb: u32) -> WlBuffer {
    use std::io::Write;
    let (w, h) = (size.0 as i32, size.1 as i32);
    let stride = w * 4;
    let len = (stride * h) as usize;
    // SAFETY: memfd_create with a static name.
    let fd = unsafe { libc::memfd_create(c"victi-greeter".as_ptr(), libc::MFD_CLOEXEC) };
    // SAFETY: a fresh descriptor, owned from here.
    let fd = unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    let mut file = std::fs::File::from(fd);
    let row: Vec<u8> = std::iter::repeat_n(argb.to_le_bytes(), w as usize).flatten().collect();
    for _ in 0..h {
        let _ = file.write_all(&row);
    }
    let pool = g.shm.create_pool(file.as_fd(), len as i32, qh, ());
    let buffer = pool.create_buffer(0, w, h, stride, wl_shm::Format::Xrgb8888, qh, ());
    pool.destroy();
    buffer
}

// ── Wayland handlers ──────────────────────────────────────────────────

impl Dispatch<WlRegistry, GlobalListContents> for Wl {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => state.add_output(registry, name, version, qh),
            wl_registry::Event::GlobalRemove { name } if state.outputs.iter().any(|o| o.name == name) => {
                state.inbox.removed.push(name)
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, u32> for Wl {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.iter_mut().find(|o| o.name == *name) else {
            return;
        };
        match event {
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Done => output.ready = true,
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for Wl {
    fn event(
        state: &mut Self,
        _: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        output: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                state.inbox.configures.push((*output, serial, width, height))
            }
            zwlr_layer_surface_v1::Event::Closed => state.inbox.closed.push(*output),
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Wl {
    fn event(_: &mut Self, _: &WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlKeyboard, ()> for Wl {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                // scaena's keyboard gets the keymap; a layout chosen here
                // was one of the keymap before.
                match state.host.keymap(fd, size) {
                    Ok(()) => {
                        state.layout_override = None;
                        state.apply_mods();
                    }
                    Err(e) => eprintln!("victi-greeter: scaena cannot read the compositor's keymap: {e}"),
                }
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(s),
                ..
            } => {
                let pressed = s == wl_keyboard::KeyState::Pressed;
                let meaning = if pressed { state.translate(key) } else { None };
                state.inbox.keys.push((key, pressed, meaning));
            }
            wl_keyboard::Event::Enter { surface, .. } => {
                state.keyboard_on = Some(surface);
                state.inbox.keyboard_moved = true;
            }
            wl_keyboard::Event::Leave { .. } => {
                // The modifiers held are let go until the compositor says them
                // again (scaena's `Keys`, which turns keys into text): a Shift
                // held as the keyboard left is not held after it comes back.
                state.host.keyboard_left();
                state.keyboard_on = None;
                state.inbox.keyboard_moved = true;
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                // The compositor switching layouts itself wins over a choice here.
                if group != state.mods.3 {
                    state.layout_override = None;
                }
                state.mods = (mods_depressed, mods_latched, mods_locked, group);
                state.apply_mods();
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => state.repeat = (rate, delay),
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for Wl {
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let p = match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.pointer_serial = serial;
                Pointer::Enter {
                    surface,
                    x: surface_x,
                    y: surface_y,
                }
            }
            wl_pointer::Event::Leave { surface, .. } => Pointer::Leave { surface },
            wl_pointer::Event::Motion {
                surface_x, surface_y, ..
            } => Pointer::Motion {
                x: surface_x,
                y: surface_y,
            },
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(s),
                ..
            } => Pointer::Button {
                code: button,
                pressed: s == wl_pointer::ButtonState::Pressed,
            },
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value120,
            } => Pointer::Wheel {
                notches: -(value120 as f32) / 120.0,
            },
            _ => return,
        };
        state.inbox.pointer.push(p);
    }
}

impl Dispatch<WlCallback, ()> for Wl {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.inbox.synced = true;
        }
    }
}

impl Dispatch<WlBuffer, BufData> for Wl {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        event: wayland_client::protocol::wl_buffer::Event,
        data: &BufData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_buffer::Event::Release = event {
            data.released();
        }
    }
}

impl Dispatch<WlCallback, FrameData> for Wl {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        event: wayland_client::protocol::wl_callback::Event,
        data: &FrameData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_callback::Event::Done { callback_data } = event {
            data.done(callback_data);
        }
    }
}

wayland_client::delegate_noop!(Wl: ignore WlCompositor);
wayland_client::delegate_noop!(Wl: ignore WlSurface);
wayland_client::delegate_noop!(Wl: ignore WlSubcompositor);
wayland_client::delegate_noop!(Wl: ignore WlSubsurface);
wayland_client::delegate_noop!(Wl: ignore WlShm);
wayland_client::delegate_noop!(Wl: ignore WlShmPool);
wayland_client::delegate_noop!(Wl: ignore WlBuffer);
wayland_client::delegate_noop!(Wl: ignore wayland_client::protocol::wl_region::WlRegion);
wayland_client::delegate_noop!(Wl: ZwlrLayerShellV1);
wayland_client::delegate_noop!(Wl: WpCursorShapeManagerV1);
wayland_client::delegate_noop!(Wl: ignore WpCursorShapeDeviceV1);

#[cfg(test)]
mod tests {
    use super::card_rect;

    const BASE: (f64, f64) = (400.0, 360.0);

    #[test]
    fn the_card_is_centred_and_fits() {
        let (x, y, w, h) = card_rect((1280, 720), 11.0, BASE);
        assert_eq!((w, h), (400, 360));
        assert_eq!(x, (1280 - 400) / 2);
        assert!(y > 720 / 4 && y as u32 + h < 720 - 76);
        assert_eq!(card_rect((1920, 1080), 16.5, BASE).2, 600);
        // A large font on a small monitor: the card stays clear of the bar.
        let (_, y, _, h) = card_rect((1280, 720), 16.0, BASE);
        assert!(y as f64 + h as f64 <= 720.0 - 76.0 * 16.0 / 11.0 + 0.5, "{y} {h}");
        let (x, y, w, h) = card_rect((300, 200), 22.0, BASE);
        assert!(x >= 0 && y >= 0 && w <= 300 && h <= 200);
    }

    /// Where a look puts the card: on the monitor, clear of the bar, at
    /// each anchor; on any monitor, however small, no panic.
    #[test]
    fn a_face_moves_the_card_but_not_off_the_monitor_or_over_the_bar() {
        use super::face_card_rect;
        use victi_config::look::manifest::{Anchor, ScreenFace};
        for anchor in Anchor::ALL {
            let how = ScreenFace {
                anchor,
                ..ScreenFace::default()
            };
            let (x, y, w, h) = face_card_rect((1280, 720), 11.0, BASE, &how);
            assert!(
                x >= 0 && x as u32 + w <= 1280 && y >= 0 && y as f64 + h as f64 <= 720.0 - 76.0,
                "{anchor:?}: {x} {y} {w} {h}"
            );
            for m in [(1, 1), (40, 30), (300, 200)] {
                let (x, y, _, _) = face_card_rect(m, 22.0, BASE, &how);
                assert!(x >= 0 && y >= 0, "{m:?}");
            }
        }
    }
}
