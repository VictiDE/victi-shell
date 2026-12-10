//! The Wayland side: the connection, the session lock, a lock surface (and
//! a card subsurface) per monitor, the keyboard, idle notification, the
//! monitors' power, and the loop that ties them to the state machine, the
//! authenticator and the scene.
//!
//! **The monitors' power** (`[lock] monitors_off_after`, daemon only): a
//! second idle notification of its own, kept across locks. When the seat
//! has been idle that long the monitors are powered off
//! (`zwlr_output_power_v1.set_mode(off)` on every output; limen keeps them
//! in the layout), whether the screen is locked or not; when it is used
//! again they are powered on (limen has already woken them at the first
//! input; this covers a compositor that does not). Idle inhibitors hold the
//! notification off as they hold the lock's (a playing video keeps the
//! monitors on).
//!
//! Wayland handlers only record what happened; the loop acts on it, so the
//! order of things is in one place.

use std::{
    os::fd::{AsFd, AsRawFd, OwnedFd},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use pleamar::embed::{Host, KeyState, Release, Released};

use crate::{
    auth::Checker,
    clock, face,
    facerelay::{BufData, FrameData, Relay},
    scene::{FALLBACK_CARD, LockScene, LookSource, SLOTS, Starting},
    state::{Action, Key, Lock, Phase},
    triggers::{Screen as ScreenPhase, Triggers},
};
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
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::ext::{
    idle_notify::v1::client::{
        ext_idle_notification_v1::{self, ExtIdleNotificationV1},
        ext_idle_notifier_v1::ExtIdleNotifierV1,
    },
    session_lock::v1::client::{
        ext_session_lock_manager_v1::ExtSessionLockManagerV1,
        ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
        ext_session_lock_v1::{self, ExtSessionLockV1},
    },
};
use wayland_protocols_wlr::output_power_management::v1::client::{
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::{self, ZwlrOutputPowerV1},
};

/// The turns of the lock screen's loop since the program started: each is
/// one wake-up (the test build's `turns` order, src/control.rs).
pub static TURNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What the program was asked to do.
pub struct Settings {
    /// What to lock with: the look's restyled copy of the scene and its
    /// face, prepared when the look was applied (or to be prepared).
    pub look: LookSource,
    /// The lock's own scene: what a copy that does not load falls back to.
    pub base_scene: PathBuf,
    pub appearance: victi_config::Appearance,
    pub user: String,
    /// How long after an unlock what scaena opened on the card is kept for
    /// the next lock (`[lock] keep_warm`); zero lets go of it at once.
    pub keep_warm: Duration,
}

/// How a lock ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Unlocked,
    /// The compositor refused the lock or ended it.
    Refused,
}

// ── state the Wayland handlers write ─────────────────────────────────

/// One monitor.
struct Output {
    /// Its registry name: only to know which one a `global_remove` means
    /// (the compositor may give a later monitor the same name).
    name: u32,
    /// What it is known by here, for its whole life and never again
    /// ([`output_key`]): its lock surface, configures, removal.
    key: u32,
    /// When it was announced.
    since: Instant,
    wl: WlOutput,
    /// The current mode, in pixels.
    mode: Option<(i32, i32)>,
    scale: i32,
    /// The first `done` came: its properties are known.
    ready: bool,
    /// Its power control, when the compositor has
    /// `zwlr_output_power_manager_v1`.
    power: Option<ZwlrOutputPowerV1>,
}

/// What came in from the compositor since the loop last looked.
#[derive(Default)]
struct Inbox {
    locked: bool,
    finished: bool,
    /// (key of the output, serial, width, height)
    configures: Vec<(u32, u32, u32, u32)>,
    removed: Vec<u32>,
    /// (evdev code, pressed, what it means): translated as it comes, with
    /// the modifiers of that moment and the compose state of the keys before
    /// it (a Shift released later in the same batch must not undo it).
    keys: Vec<(u32, bool, Option<Key>)>,
    keyboard_changed: bool,
    /// The surface that has the keyboard changed (`wl_keyboard.enter`, `leave`).
    keyboard_moved: bool,
    idled: bool,
    synced: bool,
}

pub struct Wl {
    outputs: Vec<Output>,
    inbox: Inbox,
    /// scaena's side of the connection, for every lock: its keyboard
    /// (`Host::keys`) turns keys into text, composing dead keys and Compose,
    /// and says what the lock shows of it (Caps Lock, the layout). Shared
    /// with the thread a lock's scene starts on.
    host: Arc<Host>,
    /// The surface that has the keyboard.
    keyboard_on: Option<WlSurface>,
    /// Keys per second and delay, from `repeat_info`.
    repeat: (i32, i32),
    /// The compositor's output power manager, for every output's control.
    power_manager: Option<ZwlrOutputPowerManagerV1>,
    /// The monitors' idle timeout last asked for (`None` before the first
    /// ask), and its notification.
    monitors_after: Option<Option<Duration>>,
    monitors: Option<ExtIdleNotificationV1>,
    /// What the monitors' notification said last and is not acted on yet:
    /// `Some(true)` idle (power off), `Some(false)` resumed (power on).
    monitors_idle: Option<bool>,
    /// The monitors are powered off (a face that moves pauses).
    monitors_dark: bool,
}

/// The user data of the monitors' idle notification, apart from the lock's.
pub struct MonitorsIdle;

/// The globals bound at start.
pub struct Globals {
    compositor: WlCompositor,
    subcompositor: WlSubcompositor,
    shm: WlShm,
    manager: ExtSessionLockManagerV1,
    seat: WlSeat,
    idle: Option<ExtIdleNotifierV1>,
    power: Option<ZwlrOutputPowerManagerV1>,
    _keyboard: WlKeyboard,
}

pub struct Client {
    pub connection: Connection,
    queue: EventQueue<Wl>,
    qh: QueueHandle<Wl>,
    globals: Globals,
    wl: Wl,
    /// When what scaena holds on the card is let go of, if it is kept warm
    /// after an unlock ([`Settings::keep_warm`]).
    release_at: Option<Instant>,
}

impl Client {
    pub fn connect() -> Result<Self, String> {
        let connection = Connection::connect_to_env().map_err(|e| format!("no Wayland session: {e}"))?;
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
            host: Arc::new(host),
            keyboard_on: None,
            repeat: (25, 600),
            power_manager: globals.power.clone(),
            monitors_after: None,
            monitors: None,
            monitors_idle: None,
            monitors_dark: false,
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
            release_at: None,
        })
    }

    pub fn has_idle_notifier(&self) -> bool {
        self.globals.idle.is_some()
    }

    /// Daemon mode: power the monitors off once the seat has been idle for
    /// `after` (never, if `None`), on again when it is used. A notification
    /// of its own, made anew only when `after` changes.
    pub fn monitors_off_after(&mut self, after: Option<Duration>) {
        if self.wl.monitors_after == Some(after) {
            return;
        }
        self.wl.monitors_after = Some(after);
        // The setting in effect, said when the daemon starts and whenever it
        // changes ([lock] monitors_off_after, or --monitors-off-after).
        match after {
            Some(d) => eprintln!(
                "victi-lock: the monitors power off after {} s without input",
                d.as_secs()
            ),
            None => eprintln!("victi-lock: the monitors are never powered off when idle"),
        }
        if let Some(n) = self.wl.monitors.take() {
            n.destroy();
        }
        self.wl.monitors_idle = None;
        let Some(after) = after else {
            return;
        };
        let Some(notifier) = self.globals.idle.clone() else {
            eprintln!(
                "victi-lock: the compositor has no ext-idle-notify-v1; the monitors are not powered off when idle"
            );
            return;
        };
        if self.globals.power.is_none() {
            eprintln!(
                "victi-lock: the compositor has no wlr-output-power-management; the monitors are not powered off when idle"
            );
            return;
        }
        let ms = after.as_millis().min(u32::MAX as u128) as u32;
        let n = notifier.get_idle_notification(ms, &self.globals.seat, &self.qh, MonitorsIdle);
        self.wl.monitors = Some(n);
        let _ = self.connection.flush();
    }

    /// Powers the monitors off or on, as their idle notification said.
    fn apply_monitors(&mut self) {
        let Some(off) = self.wl.monitors_idle.take() else {
            return;
        };
        let mode = if off {
            zwlr_output_power_v1::Mode::Off
        } else {
            zwlr_output_power_v1::Mode::On
        };
        for output in &self.wl.outputs {
            if let Some(power) = &output.power {
                power.set_mode(mode);
            }
        }
        self.wl.monitors_dark = off;
        println!("monitors {}", if off { "off" } else { "on" });
        let _ = self.connection.flush();
    }

    /// Sends everything and reads one batch of events, waiting at most
    /// `timeout` (and for `extra`, a descriptor that wakes the loop).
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
        // Whichever loop reads it (waiting, or the lock screen up).
        self.apply_monitors();
        Ok(())
    }

    /// Everything sent so far has been handled by the compositor.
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

    /// Daemon mode: waits until the seat has been idle for `after` (never,
    /// if `None`), or something else asks for the lock (`triggers`).
    pub fn wait_trigger(&mut self, after: Option<Duration>, triggers: &mut Triggers) -> Result<(), String> {
        let notification = match after {
            Some(after) => {
                let notifier = self
                    .globals
                    .idle
                    .clone()
                    .ok_or("the compositor has no ext-idle-notify-v1")?;
                let ms = after.as_millis().min(u32::MAX as u128) as u32;
                Some(notifier.get_idle_notification(ms, &self.globals.seat, &self.qh, ()))
            }
            None => None,
        };
        self.wl.inbox.idled = false;
        loop {
            if triggers.poll(ScreenPhase::Open) {
                break;
            }
            if self.wl.inbox.idled {
                break;
            }
            if self.release_at.is_some_and(|t| Instant::now() >= t) {
                self.release_card();
            }
            let next = [self.release_at, triggers.next_wake()].into_iter().flatten().min();
            let timeout = next.map_or(Duration::from_secs(60), |t| {
                t.saturating_duration_since(Instant::now())
                    .clamp(Duration::from_millis(1), Duration::from_secs(60))
            });
            self.pump(timeout, &triggers.fds())?;
            self.wl.inbox.keys.clear();
        }
        if let Some(n) = notification {
            n.destroy();
        }
        Ok(())
    }

    /// Locks the session and runs the lock screen until it is unlocked.
    pub fn lock(&mut self, settings: &Settings, checker: &Checker, triggers: &mut Triggers) -> Result<Ended, String> {
        self.wl.inbox = Inbox::default();
        // The lock is asked for first: the compositor hides the session the
        // moment it has the request. The scene starts on a thread of its
        // own (the card's device is opened again there after a lock let go
        // of it, see `release_card`): this loop never waits for it, reads
        // `locked` as soon as it comes, and covers every monitor with a
        // plain surface at its first configure; the scene's frames replace
        // those when it is up.
        let lock = self.globals.manager.lock(&self.qh, ());
        let _ = self.connection.flush();
        println!("locking");
        let begun = Instant::now();
        // Not let go of while it is used again.
        self.release_at = None;
        let starting = LockScene::start(
            &self.wl.host,
            settings.look.clone(),
            &settings.base_scene,
            &settings.appearance,
        );
        // A subsurface for the look's face is made with each lock surface
        // when the look has one (it is checked again on the scene's thread).
        let face_expected = match &settings.look {
            LookSource::Ready(p) => p.face.is_some(),
            LookSource::Prepare(_) => true,
        };
        let mut screen = Screen {
            lock,
            surfaces: Vec::new(),
            scene: None,
            starting: Some(starting),
            user: settings.user.clone(),
            // SAFETY: getuid cannot fail.
            wall: crate::wallpaper::values(
                crate::wallpaper::own_root().as_deref(),
                unsafe { libc::getuid() },
                &settings.base_scene,
            ),
            state: Lock::new(),
            confirmed: false,
            held: None,
            next_clock: Instant::now(),
            font_size: settings.appearance.font_size,
            card_base: (f64::from(FALLBACK_CARD.0), f64::from(FALLBACK_CARD.1)),
            keyboard_unsaid: true,
            begun,
            shown: false,
            face_expected,
            pending_face: None,
            face: None,
            faces_due: false,
            face_live: false,
            face_shown: false,
            revealing: Vec::new(),
            face_values: Vec::new(),
            battery: face::battery(),
            theme: crate::theme::lines(&settings.appearance),
            reduced_motion: settings.appearance.reduced_motion,
        };
        let result = self.run(&mut screen, checker, triggers);
        triggers.ended(!matches!(result, Ok(Ended::Unlocked)));
        // The shell's polkit dialog shows again what waited while locked
        // (waited for below, so a `--lock-now` that exits next has said it).
        let told = if matches!(result, Ok(Ended::Unlocked)) {
            crate::control::tell_shell_unlocked()
        } else {
            None
        };
        screen.teardown();
        let _ = self.sync();
        if let Some(scene) = screen.scene.take() {
            scene.close();
        }
        // A scene still starting (the lock ended first) is closed once it is up.
        if let Some(scene) = screen.starting.take().and_then(Starting::wait) {
            scene.close();
        }
        if settings.keep_warm.is_zero() {
            self.release_card();
        } else {
            self.release_at = Some(Instant::now() + settings.keep_warm);
        }
        if let Some(t) = told {
            let _ = t.join();
        }
        result
    }

    /// Lets go of what the lock's scene held on the card between locks: a
    /// daemon is locked for minutes a day and waits the rest, and held about
    /// 128 MB and 30 threads meanwhile (the driver's, the device's, the
    /// glyphs'). The next lock's scene opens them again; the session is
    /// hidden by then (the lock is asked for before the scene starts), and
    /// what that costs the lock's first picture is measured in
    /// lock/README.md ("Memory between locks").
    fn release_card(&mut self) {
        self.release_at = None;
        match self.wl.host.release_idle(RELEASE) {
            Released::Done(_) => {}
            Released::Busy(n) => {
                eprintln!("victi-lock: {n} scene render(s) still running: the card is kept until the next lock ends")
            }
        }
    }

    fn run(&mut self, screen: &mut Screen, checker: &Checker, triggers: &mut Triggers) -> Result<Ended, String> {
        loop {
            TURNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // New monitors get a lock surface, and every monitor has one:
            // one whose properties have not all come gets it after a
            // moment anyway, and a surface the compositor has not
            // configured in a while is made anew (no output may stay
            // uncovered, nor all of them without a password field).
            for output in &self.wl.outputs {
                let due = output.ready || output.since.elapsed() >= UNREADY_GRACE;
                if due && !screen.surfaces.iter().any(|s| s.output == output.key) {
                    screen.add_surface(output, &self.globals, &self.qh);
                }
            }
            let unconfigured: Vec<u32> = screen
                .surfaces
                .iter()
                .filter(|s| s.size.is_none() && s.made.elapsed() >= CONFIGURE_GRACE)
                .map(|s| s.output)
                .collect();
            for key in unconfigured {
                eprintln!("victi-lock: a lock surface was not configured in {CONFIGURE_GRACE:?}; making it again");
                screen.remove_surface(key);
                if let Some(output) = self.wl.outputs.iter().find(|o| o.key == key) {
                    screen.add_surface(output, &self.globals, &self.qh);
                }
            }
            let inbox = std::mem::take(&mut self.wl.inbox);
            if inbox.finished {
                if screen.confirmed {
                    eprintln!("victi-lock: the compositor ended the lock");
                } else {
                    eprintln!("victi-lock: the compositor refused the lock (is the session locked already?)");
                }
                return Ok(Ended::Refused);
            }
            if inbox.locked && !screen.confirmed {
                screen.confirmed = true;
                println!("locked");
                triggers.locked();
                // The shell forgets what was copied (its clipboard history).
                let _ = crate::control::tell_shell_locked();
            }
            // A second order to lock, or the system going to sleep, while the
            // screen is up: answered `locked` at once, or when it is.
            triggers.poll(if screen.confirmed {
                ScreenPhase::Locked
            } else {
                ScreenPhase::Locking
            });
            // The monitor itself was let go of as it went (`global_remove`).
            for key in inbox.removed {
                screen.remove_surface(key);
            }
            for (name, serial, w, h) in inbox.configures {
                let output = self.wl.outputs.iter().find(|o| o.key == name);
                let scale = output.map_or(1, |o| o.scale.max(1));
                screen.configured(name, serial, (w, h), scale, &self.globals, &self.qh);
            }

            // The scene, once it has started: on every monitor that has its
            // lock surface configured, over the plain colour.
            if let Some(got) = screen.starting.as_mut().and_then(Starting::poll) {
                screen.starting = None;
                match got {
                    Ok(scene) => {
                        if scene.face_refused {
                            println!("face refused");
                            triggers.look_changed();
                        }
                        screen.scene_ready(scene);
                    }
                    // A lock that cannot draw its scene still locks and still
                    // takes the password, on plain surfaces.
                    Err(e) => eprintln!("victi-lock: the scene did not open ({e}); locking with plain surfaces"),
                }
            }

            if inbox.keyboard_moved || screen.keyboard_unsaid {
                screen.keyboard_moved(self.wl.keyboard_on.as_ref());
            }

            let now = Instant::now();
            let mut actions = Vec::new();
            for (code, pressed, key) in inbox.keys {
                if let Some(key) = key {
                    actions.push(screen.state.key(key.clone(), now));
                    if pressed && matches!(key, Key::Text(_) | Key::Backspace) {
                        let (rate, delay) = self.wl.repeat;
                        screen.held = (rate > 0).then(|| Held {
                            code,
                            key,
                            next: now + Duration::from_millis(delay.max(0) as u64),
                            interval: Duration::from_millis(1000 / rate.max(1) as u64),
                        });
                    }
                }
                if !pressed && screen.held.as_ref().is_some_and(|h| h.code == code) {
                    screen.held = None;
                }
                if pressed && screen.held.as_ref().is_some_and(|h| h.code != code) {
                    screen.held = None;
                }
            }
            if let Some(held) = &mut screen.held
                && now >= held.next
            {
                held.next = now + held.interval;
                let key = held.key.clone();
                actions.push(screen.state.key(key, now));
            }
            while let Some(verdict) = checker.verdict() {
                match &verdict {
                    crate::state::Verdict::Right => {}
                    crate::state::Verdict::Wrong => {}
                    crate::state::Verdict::Error(e) => eprintln!("victi-lock: cannot check: {e}"),
                }
                actions.push(screen.state.verdict(verdict, now));
                if screen.state.phase() != Phase::Unlocked {
                    println!("failed {}", screen.state.shown(now).failures);
                }
            }
            screen.state.tick(now);
            for action in actions {
                match action {
                    Action::Nothing | Action::Redraw => {}
                    Action::Check(secret) => {
                        println!("checking");
                        checker.check(secret);
                    }
                    Action::Unlock => {
                        if !screen.confirmed {
                            // Cannot happen (keys only come once locked),
                            // but an unlock before `locked` is an error.
                            continue;
                        }
                        screen.lock.unlock_and_destroy();
                        let _ = self.sync();
                        println!("unlocked");
                        return Ok(Ended::Unlocked);
                    }
                }
            }
            if now >= screen.next_clock {
                screen.next_clock = now + clock::until_next_minute();
                screen.battery = face::battery();
            }
            screen.deferred_acks();
            if let Some(scene) = &screen.scene {
                scene.drain_events();
            }
            screen.show(&self.wl, now);
            // Once every monitor shows the scene's frames (and not the plain
            // colour of the start), say so: the log and the tests follow it.
            // Only then does the look's face start: the session is locked
            // and shown with the lock's own face first.
            if !screen.shown && screen.presented() {
                screen.shown = true;
                // Its first frames are on every monitor, black still (the
                // entrance at its start): from now on it comes in
                // (`lock.scn`). Told before, a property starts where it is
                // to go, and nothing would move.
                if let Some(scene) = &mut screen.scene {
                    scene.fact("entered", "true");
                }
                println!("shown");
                screen.attach_faces(&self.globals, &self.qh);
            }
            if screen.faces_due {
                screen.attach_faces(&self.globals, &self.qh);
            }
            let hold = screen.battery_low() || screen.reduced_motion || self.wl.monitors_dark;
            if let Some(f) = &mut screen.face {
                f.pause(hold);
                f.poll();
            }
            if let Some(why) = screen.face.as_mut().and_then(Relay::trouble) {
                screen.face_down(&why);
            }
            // Every monitor's copy has drawn: the lock's zone goes where the
            // look put it, the lock's own clock and name make way, the face
            // shows.
            if !screen.face_live && screen.face.as_ref().is_some_and(Relay::ready) {
                screen.go_live();
            }
            screen.reveal_when_drawn();
            let _ = self.connection.flush();

            // Sleep until the next thing to do.
            let mut wake = screen.next_clock;
            if let Some(t) = screen.state.next_tick(now) {
                wake = wake.min(t);
            }
            if let Some(h) = &screen.held {
                wake = wake.min(h.next);
            }
            if let Some(t) = triggers.next_wake() {
                wake = wake.min(t);
            }
            if let Some(t) = screen.face.as_ref().and_then(Relay::next_wake) {
                wake = wake.min(t);
            }
            let timeout = wake
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1));
            let mut wake_fds = vec![checker.wake_fd()];
            wake_fds.extend(triggers.fds());
            if let Some(scene) = &screen.scene {
                wake_fds.push(scene.events_fd());
            }
            if let Some(f) = &screen.face {
                wake_fds.push(f.fd());
            }
            let starting_fd = screen.starting.as_ref().map(Starting::wake_fd);
            if let Some(Some(fd)) = starting_fd {
                wake_fds.push(fd);
            }
            // A resize waiting for its commit is looked at again soon.
            let timeout = if screen.surfaces.iter().any(|s| s.resizing.is_some()) || !screen.revealing.is_empty() {
                timeout.min(Duration::from_millis(10))
            } else {
                timeout
            };
            // So is the scene's first frame on every monitor, for `shown`
            // (and its start, if nothing wakes the loop when it is done).
            let waiting = screen.scene.is_some() || matches!(starting_fd, Some(None));
            let timeout = if !screen.shown && waiting && screen.begun.elapsed() < SHOWN_PATIENCE {
                timeout.min(Duration::from_millis(5))
            } else {
                timeout
            };
            // So is a monitor without a lock surface or one not configured.
            let timeout = match screen.next_cover_check(&self.wl.outputs) {
                Some(at) => timeout.min(
                    at.saturating_duration_since(Instant::now())
                        .max(Duration::from_millis(1)),
                ),
                None => timeout,
            };
            self.pump(timeout, &wake_fds)?;
        }
    }
}

fn bind(list: &GlobalList, qh: &QueueHandle<Wl>) -> Result<Globals, String> {
    let need = |what: &str| format!("the compositor has no {what}");
    let compositor: WlCompositor = list.bind(qh, 4..=6, ()).map_err(|_| need("wl_compositor"))?;
    let subcompositor: WlSubcompositor = list.bind(qh, 1..=1, ()).map_err(|_| need("wl_subcompositor"))?;
    let shm: WlShm = list.bind(qh, 1..=1, ()).map_err(|_| need("wl_shm"))?;
    let manager: ExtSessionLockManagerV1 = list.bind(qh, 1..=1, ()).map_err(|_| need("ext-session-lock-v1"))?;
    let seat: WlSeat = list.bind(qh, 1..=7, ()).map_err(|_| need("wl_seat"))?;
    let keyboard = seat.get_keyboard(qh, ());
    let idle: Option<ExtIdleNotifierV1> = list.bind(qh, 1..=1, ()).ok();
    // Only unsandboxed clients see it (limen); without it the monitors are
    // not powered off.
    let power: Option<ZwlrOutputPowerManagerV1> = list.bind(qh, 1..=1, ()).ok();
    Ok(Globals {
        compositor,
        subcompositor,
        shm,
        manager,
        seat,
        idle,
        power,
        _keyboard: keyboard,
    })
}

impl Wl {
    fn add_output(&mut self, registry: &WlRegistry, name: u32, version: u32, qh: &QueueHandle<Wl>) {
        let key = output_key();
        let wl: WlOutput = registry.bind(name, version.min(4), qh, key);
        let power = self.power_manager.as_ref().map(|m| m.get_output_power(&wl, qh, ()));
        self.outputs.push(Output {
            name,
            key,
            since: Instant::now(),
            wl,
            mode: None,
            scale: 1,
            ready: false,
            power,
        });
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
}

// ── the lock screen while it is up ───────────────────────────────────

/// A key held down, repeating.
struct Held {
    code: u32,
    key: Key,
    next: Instant,
    interval: Duration,
}

/// One monitor's lock surface and the card over it.
struct LockSurface {
    /// The monitor's key ([`Output::key`]).
    output: u32,
    /// When it was made: one the compositor does not configure is made again.
    made: Instant,
    slot: Option<usize>,
    surface: WlSurface,
    lock_surface: ExtSessionLockSurfaceV1,
    card: WlSurface,
    subsurface: WlSubsurface,
    /// The look's face, between the lock surface and the card; its
    /// subsurface is destroyed (which hides it at once) when it is taken away.
    face_surface: Option<WlSurface>,
    face_sub: Option<WlSubsurface>,
    size: Option<(u32, u32)>,
    /// The monitor's scale at the last configure.
    scale: f32,
    card_rect: (i32, i32, u32, u32),
    sheets: Option<(pleamar::embed::Sheet, pleamar::embed::Sheet)>,
    plain: Option<WlBuffer>,
    /// The commit at the size last asked for, until it is made.
    resizing: Option<pleamar::embed::Commit>,
    /// The scene could not be shown here: the plain colour stays.
    plain_only: bool,
    /// A configure of that same size, acked once it is.
    deferred_ack: Option<u32>,
}

struct Screen {
    lock: ExtSessionLockV1,
    surfaces: Vec<LockSurface>,
    scene: Option<LockScene>,
    /// The scene while it starts on its own thread.
    starting: Option<Starting>,
    /// The user's name, told to the scene.
    user: String,
    /// The wallpaper published for the lock, read at this lock.
    wall: Vec<crate::wallpaper::Value>,
    state: Lock,
    confirmed: bool,
    held: Option<Held>,
    next_clock: Instant,
    /// The user's font size: the card grows with it.
    font_size: f64,
    /// The card's size at the default font size (the scene's `card_w`, `card_h`).
    card_base: (f64, f64),
    /// The scene has not been told which of its sheets has the keyboard
    /// since that changed or a sheet was attached.
    keyboard_unsaid: bool,
    /// When the lock was asked for.
    begun: Instant,
    /// `shown` was said.
    shown: bool,
    /// The look has a face: each lock surface gets a subsurface for it.
    face_expected: bool,
    /// The look's face, checked, until the lock's own is shown and it starts.
    pending_face: Option<Arc<face::Face>>,
    /// The look's face, while it runs (its worker, src/facerelay.rs).
    face: Option<Relay<Wl>>,
    /// A monitor came once the lock was shown: its face is to be attached.
    faces_due: bool,
    /// It is shown: the lock's zone is where the look put it.
    face_live: bool,
    /// `face shown` was said.
    face_shown: bool,
    /// The zone's first frames on its plate (one a monitor): the face is
    /// shown once all are on screen, never next to the lock's own field.
    revealing: Vec<pleamar::embed::Commit>,
    /// What the face is told of the user and the wallpaper.
    face_values: Vec<crate::wallpaper::Value>,
    /// The battery, for the face, read each minute.
    battery: [(&'static str, String); 3],
    /// The theme's facts and texts, for the face.
    theme: Vec<crate::theme::Line>,
    /// Reduced motion: a moving face is still.
    reduced_motion: bool,
}

/// The user's own picture for the avatar: `~/.face`, else `~/.face.icon`
/// (where display managers look), a regular file of at most 8 MiB; `None`
/// otherwise, and the avatar shows the initials.
fn face_path() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    [".face", ".face.icon"].iter().find_map(|name| {
        let path = std::path::Path::new(&home).join(name);
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() > 0 && meta.len() <= 8 << 20)
            .then(|| path.to_str().map(str::to_owned))
            .flatten()
    })
}

/// A name's first letter, as a capital: the avatar's initials.
fn initials(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// Tells the scene where slot `k`'s monitor and card are.
fn tell_place(scene: &mut LockScene, k: usize, size: (u32, u32), card: (i32, i32, u32, u32)) {
    let (cx, cy, cw, ch) = card;
    scene.fact(&format!("ow.{k}"), &size.0.to_string());
    scene.fact(&format!("oh.{k}"), &size.1.to_string());
    scene.fact(&format!("cx.{k}"), &cx.to_string());
    scene.fact(&format!("cy.{k}"), &cy.to_string());
    scene.fact("cw", &cw.to_string());
    scene.fact("ch", &ch.to_string());
}

/// Where the lock's zone goes with a face: one of the fixed places the
/// look chose from (`[lock] anchor`), at its size (`[lock] size`) for the
/// font size (victi-config's `look::face::place`).
pub fn zone_rect(
    size: (u32, u32),
    font_size: f64,
    how: &victi_config::look::manifest::ScreenFace,
) -> (i32, i32, u32, u32) {
    use victi_config::look::face as lf;
    lf::place(how.anchor, size, lf::zone_size(how.size, font_size))
}

/// Where the card goes on a monitor of `size`, for the font size: centred
/// across, a little below the middle (the clock is above it). `base` is its
/// size at 11 pt, which the scene says (`card_w`, `card_h` in lock.scn).
pub fn card_rect(size: (u32, u32), font_size: f64, base: (f64, f64)) -> (i32, i32, u32, u32) {
    let f = (font_size / 11.0).clamp(0.75, 3.0);
    let (w, h) = (size.0 as f64, size.1 as f64);
    let cw = (base.0 * f).min(w - 32.0).max(1.0).round();
    let ch = (base.1 * f).min(h - 32.0).max(1.0).round();
    let x = ((w - cw) / 2.0).round();
    let y = (h * 0.56 - ch / 2.0).clamp(0.0, (h - ch).max(0.0)).round();
    (x as i32, y as i32, cw as u32, ch as u32)
}

impl Screen {
    fn add_surface(&mut self, output: &Output, g: &Globals, qh: &QueueHandle<Wl>) {
        let used: Vec<usize> = self.surfaces.iter().filter_map(|s| s.slot).collect();
        let slot = (0..SLOTS).find(|k| !used.contains(k));
        let surface = g.compositor.create_surface(qh, ());
        let lock_surface = self.lock.get_lock_surface(&surface, &output.wl, qh, output.key);
        // The face's subsurface first, so the card's is above it.
        let (face_surface, face_sub) = if self.face_expected && slot.is_some() {
            let f = g.compositor.create_surface(qh, ());
            let sub = g.subcompositor.get_subsurface(&f, &surface, qh, ());
            sub.set_desync();
            let region = g.compositor.create_region(qh, ());
            f.set_input_region(Some(&region));
            region.destroy();
            (Some(f), Some(sub))
        } else {
            (None, None)
        };
        let card = g.compositor.create_surface(qh, ());
        let subsurface = g.subcompositor.get_subsurface(&card, &surface, qh, ());
        subsurface.set_desync();
        // The card takes no input; the keyboard is the lock surface's.
        let region = g.compositor.create_region(qh, ());
        card.set_input_region(Some(&region));
        region.destroy();
        self.surfaces.push(LockSurface {
            output: output.key,
            made: Instant::now(),
            slot,
            surface,
            lock_surface,
            card,
            subsurface,
            face_surface,
            face_sub,
            size: None,
            scale: 1.0,
            card_rect: (0, 0, 1, 1),
            sheets: None,
            plain: None,
            resizing: None,
            plain_only: false,
            deferred_ack: None,
        });
    }

    /// When a monitor will need a lock surface it does not have yet (its
    /// properties late), or one will be made again (not configured).
    fn next_cover_check(&self, outputs: &[Output]) -> Option<Instant> {
        let uncovered = outputs
            .iter()
            .filter(|o| !self.surfaces.iter().any(|s| s.output == o.key))
            .map(|o| o.since + UNREADY_GRACE);
        let unconfigured = self
            .surfaces
            .iter()
            .filter(|s| s.size.is_none())
            .map(|s| s.made + CONFIGURE_GRACE);
        uncovered.chain(unconfigured).min()
    }

    fn remove_surface(&mut self, output: u32) {
        let Some(i) = self.surfaces.iter().position(|s| s.output == output) else {
            return;
        };
        let mut s = self.surfaces.remove(i);
        if let (Some(f), Some(k)) = (&mut self.face, s.slot) {
            f.remove(k);
        }
        if let (Some(scene), Some((backdrop, card))) = (&self.scene, s.sheets.take()) {
            scene.detach(card);
            scene.detach(backdrop);
        }
        if let (Some(scene), Some(k)) = (&mut self.scene, s.slot) {
            scene.fact(&format!("ow.{k}"), "0");
        }
        s.destroy();
    }

    /// A configure for a monitor's lock surface: ack it, cover it with the
    /// plain colour at a new size until the scene shows there, and attach
    /// the scene (or resize its sheets) at that size.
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
        let zone_how = self.live_how();
        let pending_how = self.pending_how();
        let Some(s) = self.surfaces.iter_mut().find(|s| s.output == output) else {
            return;
        };
        let size = (size.0.max(1), size.1.max(1));
        let scale = scale.max(1) as f32;
        if s.size == Some(size) {
            // The same size: acked now, unless a resize is still on its way
            // (then a frame of the old size may yet come, which this ack
            // would make wrong): after it.
            if s.resizing.as_ref().is_some_and(|c| c.poll().is_none()) {
                s.deferred_ack = Some(serial);
            } else {
                s.lock_surface.ack_configure(serial);
            }
            return;
        }
        s.card_rect = match &zone_how {
            Some(how) => zone_rect(size, font_size, how),
            None => card_rect(size, font_size, card_base),
        };
        let (cx, cy, cw, ch) = s.card_rect;
        s.size = Some(size);
        s.scale = scale;
        if let (Some(scene), Some(k)) = (&mut self.scene, s.slot) {
            tell_place(scene, k, size, s.card_rect);
        }
        if let (Some(f), Some(k), Some(how)) = (&mut self.face, s.slot, &pending_how)
            && f.has(k)
        {
            f.resize(k, size, scale as u32, zone_rect(size, font_size, how));
        }
        if let (Some(scene), Some((backdrop, card))) = (&self.scene, &s.sheets) {
            // A new size: the ack (and the card's place) go right before the
            // first commit at that size, so no frame of the old size follows
            // the ack.
            let (lock_surface, subsurface) = (s.lock_surface.clone(), s.subsurface.clone());
            let commit = scene.resize(backdrop, size, scale, move || {
                lock_surface.ack_configure(serial);
                subsurface.set_position(cx, cy);
            });
            let _ = scene.resize(card, (cw, ch), scale, || {});
            s.resizing = Some(commit);
            s.deferred_ack = None;
            return;
        }
        s.lock_surface.ack_configure(serial);
        s.subsurface.set_position(cx, cy);
        // A plain backdrop at once, before the scene's first frame (which
        // takes a while to come, and the scene may still be starting):
        // limen gives the keyboard to a lock surface only once it has a
        // buffer, and drops what is typed before that. With this, keys
        // typed right after locking reach us; the scene's frames replace
        // it. Without a scene (or not for this monitor) it stays.
        s.show_plain(g, qh, size);
        self.attach_scene(output);
    }

    /// The scene is up (it started on its own thread): told the user and
    /// where each monitor's card is, and shown on every monitor whose lock
    /// surface has its size.
    fn scene_ready(&mut self, mut scene: LockScene) {
        // What the scene and the look's face are told of the user and the
        // wallpaper: (a text, its name, its value).
        let mut values: Vec<(bool, &str, String)> = vec![
            (true, "user_name", self.user.clone()),
            (true, "user_initials", initials(&self.user)),
        ];
        match face_path() {
            Some(path) => {
                values.push((true, "user_face", path));
                values.push((false, "user_has_face", "true".into()));
            }
            None => values.push((false, "user_has_face", "false".into())),
        }
        values.extend(self.wall.iter().cloned());
        self.face_values = values.clone();
        for (text, name, value) in &values {
            if *text {
                scene.text(name, value);
            } else {
                scene.fact(name, value);
            }
        }
        if !scene.draws_glass() {
            eprintln!("victi-lock: the compositor has no limen_materials_v1: scaena draws the card's glass");
        }
        // The look's face starts once the lock's own is shown (`shown`).
        self.pending_face = scene.face.take();
        if self.pending_face.is_none() {
            self.face_expected = false;
        }
        self.card_base = scene.card_size();
        for s in &mut self.surfaces {
            let Some(size) = s.size else { continue };
            s.card_rect = card_rect(size, self.font_size, self.card_base);
            // Applied with the lock surface's next commit: the scene's first frame.
            s.subsurface.set_position(s.card_rect.0, s.card_rect.1);
            if let Some(k) = s.slot {
                tell_place(&mut scene, k, size, s.card_rect);
            }
        }
        self.scene = Some(scene);
        let keys: Vec<u32> = self.surfaces.iter().map(|s| s.output).collect();
        for key in keys {
            self.attach_scene(key);
        }
    }

    /// Shows the scene on a monitor's lock surface and its card, if the
    /// scene is up, the surface has its size and a slot of the scene, and
    /// it is not shown there yet (nor failed to be).
    fn attach_scene(&mut self, output: u32) {
        let Some(scene) = &self.scene else {
            return;
        };
        let Some(s) = self.surfaces.iter_mut().find(|s| s.output == output) else {
            return;
        };
        let (Some(size), Some(k), None, false) = (s.size, s.slot, &s.sheets, s.plain_only) else {
            return;
        };
        let (_, _, cw, ch) = s.card_rect;
        let backdrop = scene.attach_backdrop(k, &s.surface, size, s.scale);
        let card = scene.attach_card(k, &s.card, (cw, ch), s.scale);
        match (backdrop, card) {
            (Ok(b), Ok(c)) => {
                s.sheets = Some((b, c));
                self.keyboard_unsaid = true;
            }
            (b, c) => {
                eprintln!("victi-lock: the scene cannot show on a monitor; a plain surface instead");
                s.plain_only = true;
                if let Ok(b) = b {
                    scene.detach(b);
                }
                if let Ok(c) = c {
                    scene.detach(c);
                }
            }
        }
        // A monitor that comes once the lock's own picture is shown gets the
        // face at once (`attach_faces`, from the loop).
        if self.shown {
            self.faces_due = true;
        }
    }

    /// The look's face under the zone of every monitor that shows the
    /// lock's scene: its worker started only once the lock's own picture is
    /// shown (`shown`), so a face never holds up the lock, and told what
    /// the contract gives it.
    fn attach_faces(&mut self, g: &Globals, qh: &QueueHandle<Wl>) {
        self.faces_due = false;
        if self.face.is_none()
            && let Some(f) = self.pending_face.clone()
        {
            let folder = f.copy.folder.parent().unwrap_or(&f.copy.folder).to_owned();
            // The pictures it may read: the wallpaper, the user's own.
            let read = self
                .face_values
                .iter()
                .filter(|(text, name, v)| {
                    *text && victi_config::look::face::PICTURE_TEXTS.contains(name) && !v.is_empty()
                })
                .map(|(_, _, v)| std::path::PathBuf::from(v))
                .collect();
            let start = crate::facerelay::Start {
                folder: &folder,
                scene: &f.copy.scene,
                read,
                moving: f.how.motion == victi_config::look::manifest::FaceMotion::Continuous,
                still: self.reduced_motion,
                facts: victi_config::look::face::LOCK_FACTS,
                texts: victi_config::look::face::LOCK_TEXTS,
            };
            match Relay::spawn(&start, qh, &g.shm) {
                Ok(mut relay) => {
                    for line in &self.theme {
                        match line {
                            crate::theme::Line::Fact(n, v) => relay.set_theme(false, n, v),
                            crate::theme::Line::Text(n, v) => relay.set_theme(true, n, v),
                        }
                    }
                    for (text, name, value) in &self.face_values {
                        relay.set(*text, name, value);
                    }
                    for (name, value) in &self.battery {
                        relay.set(false, name, value);
                    }
                    // No player is read yet: nothing plays, no title (one
                    // would be told only with `[lock] media_title`).
                    relay.set(false, "media.playing", "false");
                    relay.set(true, "media.title", "");
                    // The time now, so its first frame has it.
                    relay.set(true, "clock_text", &clock::time());
                    relay.set(true, "date_text", &clock::date());
                    eprintln!(
                        "victi-lock: the face of the look {} starts (worker {})",
                        f.id,
                        relay.pid()
                    );
                    self.face = Some(relay);
                }
                Err(e) => {
                    self.pending_face = None;
                    eprintln!("victi-lock: the look's face cannot start ({e}); the lock's own face");
                    println!("face fallback");
                    self.drop_face_surfaces();
                    return;
                }
            }
        }
        let (Some(f), Some(how)) = (&mut self.face, self.pending_face.as_ref().map(|p| p.how.clone())) else {
            return;
        };
        for s in &self.surfaces {
            let (Some(size), Some(k), Some(_), Some(fs)) = (s.size, s.slot, &s.sheets, &s.face_surface) else {
                continue;
            };
            if f.has(k) {
                continue;
            }
            f.attach(k, fs, size, s.scale as u32, zone_rect(size, self.font_size, &how));
        }
    }

    /// The face's anchor and size, while a face is (or is to be) shown.
    fn pending_how(&self) -> Option<victi_config::look::manifest::ScreenFace> {
        self.pending_face.as_ref().map(|f| f.how.clone())
    }

    /// The face's anchor and size, once it is shown (the zone is there).
    fn live_how(&self) -> Option<victi_config::look::manifest::ScreenFace> {
        if self.face_live { self.pending_how() } else { None }
    }

    /// Every copy of the face has drawn: the zone goes to the look's place
    /// on its plate, the lock's own clock and name make way, and the face's
    /// frames are shown, all with the next frames.
    fn go_live(&mut self) {
        let Some(how) = self.pending_how() else { return };
        self.face_live = true;
        self.revealing.clear();
        if let Some(scene) = &mut self.scene {
            scene.fact("face_on", "true");
            for s in &mut self.surfaces {
                let Some(size) = s.size else { continue };
                s.card_rect = zone_rect(size, self.font_size, &how);
                let (cx, cy, cw, ch) = s.card_rect;
                if let Some(k) = s.slot {
                    tell_place(scene, k, size, s.card_rect);
                }
                s.subsurface.set_position(cx, cy);
                if let Some((_, card)) = &s.sheets {
                    self.revealing.push(scene.resize(card, (cw, ch), s.scale, || {}));
                }
            }
        }
        self.reveal_when_drawn();
    }

    /// Once the zone is on its plate on every monitor, the face shows.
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

    /// On battery (and not charging): a moving face pauses.
    fn battery_low(&self) -> bool {
        self.battery[0].1 == "true" && self.battery[2].1 != "true"
    }

    /// The face's surfaces are not needed any more (it is gone for this lock).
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

    /// Tells the scene which of its sheets has the keyboard (the lock surface
    /// limen gave it to), if any: for assistive technologies the lock's
    /// window is then the active one. Keys never go to the scene.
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
                .filter_map(|s| Some((&s.surface, &s.sheets.as_ref()?.0)))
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

    /// Every monitor shows the scene: both of its sheets have handed the
    /// compositor a frame (a monitor past the scene's four slots shows its
    /// plain surface).
    fn presented(&self) -> bool {
        self.scene.is_some()
            && !self.surfaces.is_empty()
            && self.surfaces.iter().all(|s| match &s.sheets {
                Some((backdrop, card)) => backdrop.presented().is_some() && card.presented().is_some(),
                None => s.slot.is_none() && s.size.is_some(),
            })
    }

    /// Acks that waited for a resize to be committed.
    fn deferred_acks(&mut self) {
        for s in &mut self.surfaces {
            if s.resizing.as_ref().is_some_and(|c| c.poll().is_some()) {
                s.resizing = None;
                if let Some(serial) = s.deferred_ack.take() {
                    s.lock_surface.ack_configure(serial);
                }
            }
        }
    }

    /// Sends what is shown now to the scene (only what changed is sent).
    fn show(&mut self, wl: &Wl, now: Instant) {
        let shown = self.state.shown(now);
        let (layout, layouts) = wl.layout();
        if let Some(f) = &mut self.face {
            // The face is told the time, the layout, the battery: never what
            // is typed, nor how much, nor what happened, nor Caps Lock.
            f.set(false, "layouts", if layouts { "true" } else { "false" });
            f.set(true, "layout_name", &layout);
            f.set(true, "clock_text", &clock::time());
            f.set(true, "date_text", &clock::date());
            for (name, value) in &self.battery {
                f.set(false, name, value);
            }
        }
        let Some(scene) = &mut self.scene else {
            return;
        };
        scene.fact("phase", shown.phase.name());
        scene.fact("dots", &shown.dots.to_string());
        scene.fact("caps", if wl.caps_lock() { "true" } else { "false" });
        scene.fact("layouts", if layouts { "true" } else { "false" });
        scene.text(
            "layout_said",
            &if layouts { format!(", {layout}") } else { String::new() },
        );
        scene.text("layout_name", &layout);
        scene.text("message", &shown.message);
        scene.text("clock_text", &clock::time());
        scene.text("date_text", &clock::date());
    }

    fn teardown(&mut self) {
        // The face first: its worker killed, its buffers let go of.
        if let Some(f) = self.face.take() {
            f.close();
        }
        for mut s in std::mem::take(&mut self.surfaces) {
            if let (Some(scene), Some((backdrop, card))) = (&self.scene, s.sheets.take()) {
                scene.detach(card);
                scene.detach(backdrop);
            }
            s.destroy();
        }
    }
}

impl Screen {
    /// The look's face is taken away: hidden at once (its subsurfaces
    /// destroyed: the compositor unmaps them then), its worker killed
    /// without waiting for it, the lock's own face back around the field
    /// (the clock, the date, the avatar, the card in its own place). The
    /// screen never shows less than the lock's own face, and the lock goes
    /// on as it was: the keyboard was never the face's.
    fn face_down(&mut self, why: &str) {
        let Some(relay) = self.face.take() else {
            return;
        };
        let id = self.pending_face.take().map(|f| f.id.clone()).unwrap_or_default();
        eprintln!("victi-lock: the face of the look {id} is taken away: {why}; the lock's own face");
        println!("face fallback");
        relay.close();
        self.drop_face_surfaces();
        self.revealing.clear();
        let was_live = std::mem::replace(&mut self.face_live, false);
        if !was_live {
            return;
        }
        if let Some(scene) = &mut self.scene {
            scene.fact("face_on", "false");
            for s in &mut self.surfaces {
                let Some(size) = s.size else { continue };
                s.card_rect = card_rect(size, self.font_size, self.card_base);
                let (cx, cy, cw, ch) = s.card_rect;
                if let Some(k) = s.slot {
                    tell_place(scene, k, size, s.card_rect);
                }
                // With the lock surface's next commit (the backdrop changes:
                // the clock comes back), the card's at its new size.
                s.subsurface.set_position(cx, cy);
                if let Some((_, card)) = &s.sheets {
                    let _ = scene.resize(card, (cw, ch), s.scale, || {});
                }
            }
        }
    }
}

impl LockSurface {
    /// A plain black buffer of `size` on the lock surface, at once. The one it
    /// replaces is destroyed: the compositor keeps a buffer's memory (a
    /// monitor's worth of pixels) for as long as the buffer lives.
    fn show_plain(&mut self, g: &Globals, qh: &QueueHandle<Wl>, size: (u32, u32)) {
        let buffer = plain_buffer(g, qh, size, PLAIN_ENTRY);
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, size.0 as i32, size.1 as i32);
        self.surface.commit();
        if let Some(old) = self.plain.replace(buffer) {
            old.destroy();
        }
    }

    /// Its Wayland objects, once the scene's sheets are detached.
    fn destroy(self) {
        if let Some(sub) = self.face_sub {
            sub.destroy();
        }
        if let Some(f) = self.face_surface {
            f.destroy();
        }
        self.subsurface.destroy();
        self.card.destroy();
        self.lock_surface.destroy();
        self.surface.destroy();
        if let Some(buffer) = self.plain {
            buffer.destroy();
        }
    }
}

/// How long a monitor waits for its properties (`wl_output.done`) before it
/// gets a lock surface anyway.
const UNREADY_GRACE: Duration = Duration::from_millis(500);
/// How long a lock surface waits for its first configure before it is made
/// again.
const CONFIGURE_GRACE: Duration = Duration::from_secs(2);
/// How long the loop looks often for the scene's first frames (`shown`).
const SHOWN_PATIENCE: Duration = Duration::from_secs(10);
/// What a lock lets go of once its scene is closed ([`Client::release_card`]).
const RELEASE: Release = Release::Everything;

/// A key for a monitor that no other monitor of this process ever has,
/// unlike its registry name, which the compositor may give again (limen
/// does, to the next monitor plugged in).
fn output_key() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The colour of a plain lock surface (no scene): black, as the compositor
/// shows the screen from the lock request on, so that the scene comes in
/// from the same black (`lock.scn`, the entrance).
const PLAIN_ENTRY: u32 = 0xff000000;

/// A solid shm buffer.
fn plain_buffer(g: &Globals, qh: &QueueHandle<Wl>, size: (u32, u32), argb: u32) -> WlBuffer {
    use std::io::Write;
    let (w, h) = (size.0 as i32, size.1 as i32);
    let stride = w * 4;
    let len = (stride * h) as usize;
    // SAFETY: memfd_create with a static name.
    let fd = unsafe { libc::memfd_create(c"victi-lock".as_ptr(), libc::MFD_CLOEXEC) };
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
            } if interface == "wl_output" => {
                state.add_output(registry, name, version, qh);
            }
            wl_registry::Event::GlobalRemove { name } => {
                // Let go of at once, whether the lock screen is up or not: a
                // later monitor may come with the same registry name, and
                // must not be taken for this one.
                if let Some(i) = state.outputs.iter().position(|o| o.name == name) {
                    let output = state.outputs.remove(i);
                    if let Some(power) = &output.power {
                        power.destroy();
                    }
                    if wayland_client::Proxy::version(&output.wl) >= 3 {
                        output.wl.release();
                    }
                    state.inbox.removed.push(output.key);
                }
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
        key: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.iter_mut().find(|o| o.key == *key) else {
            return;
        };
        match event {
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => {
                output.mode = Some((width, height));
            }
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Done => output.ready = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for Wl {
    fn event(
        state: &mut Self,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => state.inbox.locked = true,
            ext_session_lock_v1::Event::Finished => state.inbox.finished = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, u32> for Wl {
    fn event(
        state: &mut Self,
        _: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        output: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure { serial, width, height } = event {
            state.inbox.configures.push((*output, serial, width, height));
        }
    }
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
                // scaena's keyboard gets the keymap, and keeps it for every lock.
                if let Err(e) = state.host.keymap(fd, size) {
                    eprintln!("victi-lock: scaena cannot read the compositor's keymap: {e}");
                }
                state.inbox.keyboard_changed = true;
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
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(s),
                ..
            } => {
                let pressed = s == wl_keyboard::KeyState::Pressed;
                let meaning = if pressed { state.translate(key) } else { None };
                state.inbox.keys.push((key, pressed, meaning));
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                state.host.modifiers(mods_depressed, mods_latched, mods_locked, group);
                state.inbox.keyboard_changed = true;
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => state.repeat = (rate, delay),
            _ => {}
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for Wl {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_idle_notification_v1::Event::Idled = event {
            state.inbox.idled = true;
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, MonitorsIdle> for Wl {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &MonitorsIdle,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.monitors_idle = Some(true),
            ext_idle_notification_v1::Event::Resumed => state.monitors_idle = Some(false),
            _ => {}
        }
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
        event: wl_callback::Event,
        data: &FrameData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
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
wayland_client::delegate_noop!(Wl: ignore WlSeat);
wayland_client::delegate_noop!(Wl: ignore wayland_client::protocol::wl_region::WlRegion);
wayland_client::delegate_noop!(Wl: ExtSessionLockManagerV1);
wayland_client::delegate_noop!(Wl: ExtIdleNotifierV1);
wayland_client::delegate_noop!(Wl: ZwlrOutputPowerManagerV1);
// Its `mode` and `failed`: nothing to do (a failed control is inert).
wayland_client::delegate_noop!(Wl: ignore ZwlrOutputPowerV1);

#[cfg(test)]
mod tests {
    use super::card_rect;

    /// What lock.scn says (see scene.rs's test).
    const BASE: (f64, f64) = (360.0, 284.0);

    #[test]
    fn initials_are_the_first_letter_as_a_capital() {
        assert_eq!(super::initials("alice"), "A");
        assert_eq!(super::initials("élise"), "É");
        assert_eq!(super::initials(""), "");
    }

    #[test]
    fn the_card_is_centred_and_fits() {
        let (x, y, w, h) = card_rect((1280, 720), 11.0, BASE);
        assert_eq!((w, h), (360, 284));
        assert_eq!(x, (1280 - 360) / 2);
        assert!(y > 720 / 3 && y as u32 + h < 720);
        // A bigger font, a bigger card; a tiny monitor, a card that fits.
        assert_eq!(card_rect((1920, 1080), 22.0, BASE).2, 720);
        let (x, y, w, h) = card_rect((300, 200), 22.0, BASE);
        assert!(x >= 0 && y >= 0 && w <= 300 && h <= 200);
    }
}
