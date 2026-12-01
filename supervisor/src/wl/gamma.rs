//! The night light's own connection to the compositor: one
//! `zwlr_gamma_control_v1` per output, the ramps for the temperature of the
//! moment (`nightlight`), and a timer for the next moment anything changes.
//!
//! - A connection of its own, so the ramps go with it: when the supervisor
//!   exits or crashes the compositor drops its controls, and each output
//!   shows its own colours again (the protocol's rule; limen does so).
//! - While the light is off no control is held: the outputs are neutral
//!   and another program (`wlsunset`) may take them. Each output is asked
//!   once when it appears (a control made and let go at once) whether it
//!   takes ramps at all, for the bar's switch.
//! - An output that appears later gets a control and the ramp of the
//!   moment; one that goes away takes its control with it. A control the
//!   compositor `failed`s (another program has the output, a monitor
//!   unplugged, a new mode with another ramp size) is let go, and asked for
//!   again at the next change (a step of a fade, an order, an edit).
//! - It does not wake when nothing changes: the thread sleeps in `poll` on
//!   the connection, a pipe for orders and a `CLOCK_REALTIME` timer armed
//!   for the next edge of the schedule, or the next step of a fade. The
//!   timer is absolute and cancelled when the clock is set, so a suspend or
//!   a clock change is caught up with at once.

use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use victi_config::NightLightConfig;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols_wlr::gamma_control::v1::client::{zwlr_gamma_control_manager_v1, zwlr_gamma_control_v1};

use crate::nightlight::{self, ByHand, LocalClock, NEUTRAL, Now, SystemClock};

/// An order of `victi-shell msg night-light` or the bar's switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    On,
    Off,
    Toggle,
    Status,
}

/// One output as the night light knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputState {
    pub name: String,
    /// Its ramps' size, once the compositor said it.
    pub size: Option<u32>,
    /// It takes ramps (`Some(false)`: its control failed; `None`: not known yet).
    pub takes: Option<bool>,
    /// The temperature of the ramp set on it now, if one is.
    pub kelvin: Option<u32>,
}

/// What the night light is doing, for the bar and `msg night-light status`.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    /// The compositor offers gamma control.
    pub manager: bool,
    pub now: Option<Now>,
    pub outputs: Vec<OutputState>,
    pub schedule: String,
    /// When it next turns on or off by itself, `HH:MM` local.
    pub change_at: Option<String>,
}

impl Status {
    /// Some output takes ramps: the bar's switch is worth showing.
    pub fn usable(&self) -> bool {
        self.manager && self.outputs.iter().any(|o| o.takes == Some(true))
    }

    /// The answer of `msg night-light status`, a line each.
    pub fn text(&self) -> String {
        let Some(now) = &self.now else {
            return "night light: not running".into();
        };
        let mut lines = Vec::new();
        let state = if now.on { "on" } else { "off" };
        let how = if now.by_hand { "by hand" } else { self.schedule.as_str() };
        let until = self
            .change_at
            .as_ref()
            .map(|t| format!(", until {t}"))
            .unwrap_or_default();
        lines.push(format!("night light: {state} ({how}{until})"));
        if now.fading {
            lines.push(format!("temperature: now {} K, fading to {} K", now.kelvin, now.target));
        } else {
            lines.push(format!("temperature: now {} K", now.kelvin));
        }
        if !self.manager {
            lines.push("outputs: none (the compositor offers no wlr-gamma-control)".into());
        } else {
            let outs: Vec<String> = self
                .outputs
                .iter()
                .map(|o| {
                    let what = match (o.takes, o.kelvin, o.size) {
                        (Some(false), _, _) => "refused: it takes no ramps, or another program has them".to_owned(),
                        (_, Some(k), Some(n)) => format!("{k} K, {n} entries"),
                        (_, None, Some(n)) => format!("neutral, {n} entries"),
                        _ => "not known yet".to_owned(),
                    };
                    format!("{} ({what})", o.name)
                })
                .collect();
            lines.push(format!(
                "outputs: {}",
                if outs.is_empty() {
                    "none".into()
                } else {
                    outs.join(", ")
                }
            ));
        }
        lines.join("\n")
    }
}

enum Command {
    Config(Box<NightLightConfig>),
    Order(Order, Sender<Result<String, String>>),
}

/// The running night light.
pub struct NightLight {
    tx: Sender<Command>,
    wake: OwnedFd,
}

impl NightLight {
    /// `[night_light]` as it is now; an edit also ends what was set by hand.
    pub fn set_config(&self, config: NightLightConfig) {
        let _ = self.tx.send(Command::Config(Box::new(config)));
        self.poke();
    }

    /// Carries out an order and says the state after it.
    pub fn order(&self, order: Order) -> Result<String, String> {
        let (tx, rx) = channel();
        let _ = self.tx.send(Command::Order(order, tx));
        self.poke();
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "the night light did not answer".to_owned())?
    }

    fn poke(&self) {
        // SAFETY: one byte into the pipe this value owns.
        unsafe { libc::write(self.wake.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
    }
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 fills the array with two descriptors we then own.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just made, owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// Starts the night light on a thread and a connection of its own; `changed`
/// hears every new status. `None` without a display.
pub fn start(config: NightLightConfig, changed: Box<dyn Fn(&Status) + Send>) -> Option<NightLight> {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("victi-shell: no Wayland display for the night light: {e}");
            return None;
        }
    };
    let (wake_r, wake_w) = pipe().ok()?;
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("night-light".into())
        .spawn(move || {
            if let Err(e) = run(conn, config, rx, wake_r, changed) {
                eprintln!("victi-shell: the night light's Wayland connection ended: {e}");
            }
        })
        .ok()?;
    Some(NightLight { tx, wake: wake_w })
}

struct Out {
    global: u32,
    wl: wl_output::WlOutput,
    name: String,
    control: Option<zwlr_gamma_control_v1::ZwlrGammaControlV1>,
    size: Option<u32>,
    takes: Option<bool>,
    /// The temperature of the ramp sent with this control.
    sent: Option<u32>,
}

#[derive(Default)]
struct State {
    outputs: Vec<Out>,
    /// Something happened that the loop should act on (a size came, a
    /// control failed, an output came or went).
    changed: bool,
}

impl State {
    fn add(&mut self, registry: &wl_registry::WlRegistry, global: u32, version: u32, qh: &QueueHandle<State>) {
        let wl = registry.bind::<wl_output::WlOutput, _, _>(global, version.min(4), qh, global);
        self.outputs.push(Out {
            global,
            wl,
            name: String::new(),
            control: None,
            size: None,
            takes: None,
            sent: None,
        });
        self.changed = true;
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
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
            } if interface == "wl_output" => state.add(registry, name, version, qh),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = state.outputs.iter().position(|o| o.global == name) {
                    let o = state.outputs.remove(i);
                    if let Some(c) = o.control {
                        c.destroy();
                    }
                    if o.wl.version() >= 3 {
                        o.wl.release();
                    }
                    state.changed = true;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        global: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(o) = state.outputs.iter_mut().find(|o| o.global == *global)
        {
            o.name = name;
            state.changed = true;
        }
    }
}

impl Dispatch<zwlr_gamma_control_v1::ZwlrGammaControlV1, u32> for State {
    fn event(
        state: &mut Self,
        control: &zwlr_gamma_control_v1::ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        global: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = state.outputs.iter_mut().find(|o| o.global == *global) else {
            return;
        };
        // Events of a control already let go are for nobody.
        if o.control.as_ref() != Some(control) {
            return;
        }
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => {
                o.size = Some(size);
                o.takes = Some(size > 0);
            }
            zwlr_gamma_control_v1::Event::Failed => {
                control.destroy();
                o.control = None;
                o.sent = None;
                o.size = None;
                // The first answer says whether it takes ramps at all; a
                // later refusal (another program holds it now, a monitor
                // unplugged) does not take that back.
                if o.takes.is_none() {
                    o.takes = Some(false);
                }
                crate::debug!("night light: {} refused its gamma control", o.name);
            }
            _ => {}
        }
        state.changed = true;
    }
}

delegate_noop!(State: zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1);

/// A regular file of the three ramps, as `set_gamma` reads it.
fn ramp_file(size: u32, kelvin: u32) -> std::io::Result<std::fs::File> {
    // SAFETY: memfd_create returns a new descriptor (or -1).
    let fd = unsafe { libc::memfd_create(c"victi-night-light".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just made, ours alone.
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let bytes: Vec<u8> = nightlight::ramps(size as usize, kelvin)
        .into_iter()
        .flat_map(u16::to_ne_bytes)
        .collect();
    file.write_all(&bytes)?;
    Ok(file)
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A `CLOCK_REALTIME` timer that fires at an instant (or never).
struct Timer(OwnedFd);

impl Timer {
    fn new() -> std::io::Result<Timer> {
        // SAFETY: a new descriptor (or -1).
        let fd = unsafe { libc::timerfd_create(libc::CLOCK_REALTIME, libc::TFD_CLOEXEC | libc::TFD_NONBLOCK) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: just made.
        Ok(Timer(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// Armed for `at` (seconds since the epoch), or disarmed.
    fn set(&self, at: Option<f64>) {
        let value = match at {
            // Never zero: that disarms it. A moment already past fires at once.
            Some(t) => libc::timespec {
                tv_sec: t.max(1.0).floor() as libc::time_t,
                tv_nsec: ((t.max(1.0).fract()) * 1e9) as libc::c_long,
            },
            None => libc::timespec { tv_sec: 0, tv_nsec: 0 },
        };
        let spec = libc::itimerspec {
            it_interval: libc::timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: value,
        };
        // SAFETY: a timer we own and a spec on this stack frame.
        unsafe {
            libc::timerfd_settime(
                self.0.as_raw_fd(),
                libc::TFD_TIMER_ABSTIME | libc::TFD_TIMER_CANCEL_ON_SET,
                &spec,
                std::ptr::null_mut(),
            )
        };
    }

    /// Takes what it has to say: it fired, or the clock was set (ECANCELED).
    fn drain(&self) {
        let mut n = 0u64;
        // SAFETY: eight bytes into a local.
        unsafe { libc::read(self.0.as_raw_fd(), (&mut n as *mut u64).cast(), 8) };
    }
}

struct Light {
    config: NightLightConfig,
    by_hand: Option<ByHand>,
}

impl Light {
    fn now(&self, clock: &dyn LocalClock) -> Now {
        nightlight::at(&self.config, self.by_hand, clock, now_secs())
    }

    fn order(&mut self, order: Order, clock: &dyn LocalClock) {
        let on = match order {
            Order::On => true,
            Order::Off => false,
            Order::Toggle => !self.now(clock).on,
            Order::Status => return,
        };
        let now = now_secs().floor() as i64;
        self.by_hand = Some(ByHand {
            on,
            until: nightlight::by_hand_until(&self.config, clock, now, on),
        });
    }
}

fn schedule_words(c: &NightLightConfig) -> String {
    match (c.enabled, c.schedule) {
        (false, _) => "disabled in shell.toml".into(),
        (true, victi_config::NightLightSchedule::Manual) => "manual".into(),
        (true, victi_config::NightLightSchedule::Times) => format!("from {} to {}", c.from, c.to),
    }
}

fn run(
    conn: Connection,
    config: NightLightConfig,
    rx: Receiver<Command>,
    wake: OwnedFd,
    changed: Box<dyn Fn(&Status) + Send>,
) -> Result<(), String> {
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let manager: Option<zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    if manager.is_none() {
        eprintln!("victi-shell: the compositor offers no wlr-gamma-control: no night light");
    }
    let mut state = State::default();
    for g in globals.contents().clone_list() {
        if g.interface == "wl_output" {
            state.add(globals.registry(), g.name, g.version, &qh);
        }
    }
    let timer = Timer::new().map_err(|e| format!("timerfd: {e}"))?;
    let clock = SystemClock;
    let mut light = Light { config, by_hand: None };
    let mut last: Option<Status> = None;
    let mut replies: Vec<Sender<Result<String, String>>> = Vec::new();
    // Ask for controls that are missing: at the start, at each change of the
    // temperature, an order or an edit (not on every turn of the loop, so a
    // control the compositor keeps refusing is not asked for in a circle).
    let mut retry = true;
    let mut last_kelvin = None;
    loop {
        queue.dispatch_pending(&mut state).map_err(|e| e.to_string())?;
        loop {
            match rx.try_recv() {
                Ok(Command::Config(c)) => {
                    if *c != light.config {
                        light.config = *c;
                        light.by_hand = None;
                        retry = true;
                    }
                }
                Ok(Command::Order(order, reply)) => {
                    if manager.is_none() && order != Order::Status {
                        let _ = reply.send(Err("the compositor offers no gamma control (wlr-gamma-control)".into()));
                        continue;
                    }
                    light.order(order, &clock);
                    retry = true;
                    replies.push(reply);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        let now = light.now(&clock);
        let want = (now.kelvin < NEUTRAL).then_some(now.kelvin);
        if last_kelvin != Some(want) {
            last_kelvin = Some(want);
            retry = true;
        }
        if let Some(m) = &manager {
            for o in &mut state.outputs {
                match want {
                    Some(k) => {
                        if o.control.is_none() && (retry || o.takes.is_none()) {
                            o.control = Some(m.get_gamma_control(&o.wl, &qh, o.global));
                            // The size is the new control's to say: a ramp of
                            // another size would be a protocol error.
                            o.size = None;
                            o.sent = None;
                        }
                        if let (Some(c), Some(size)) = (&o.control, o.size)
                            && o.sent != Some(k)
                            && size > 0
                        {
                            match ramp_file(size, k) {
                                Ok(file) => {
                                    c.set_gamma(file.as_fd());
                                    o.sent = Some(k);
                                }
                                Err(e) => eprintln!("victi-shell: night light: a ramp for {}: {e}", o.name),
                            }
                        }
                    }
                    None => {
                        // Neutral: no control held. One never asked yet is
                        // asked once, to know whether it takes ramps.
                        if o.takes.is_none() && o.control.is_none() {
                            o.control = Some(m.get_gamma_control(&o.wl, &qh, o.global));
                            o.size = None;
                        } else if o.takes.is_some()
                            && let Some(c) = o.control.take()
                        {
                            c.destroy();
                            o.sent = None;
                        }
                    }
                }
            }
        }
        retry = false;
        state.changed = false;

        let s = Status {
            manager: manager.is_some(),
            now: Some(now.clone()),
            outputs: state
                .outputs
                .iter()
                .filter(|o| !o.name.is_empty())
                .map(|o| OutputState {
                    name: o.name.clone(),
                    size: o.size,
                    takes: o.takes,
                    kelvin: o.sent,
                })
                .collect(),
            schedule: schedule_words(&light.config),
            change_at: now.change_at.map(|t| clock.hh_mm(t)),
        };
        if last.as_ref() != Some(&s) {
            changed(&s);
            last = Some(s.clone());
        }
        // The answers go once what they asked for has been sent, and every
        // control asked for has answered (its size, and so its ramp, or its
        // refusal), so they say what the outputs show.
        conn.flush().map_err(|e| e.to_string())?;
        if !state.outputs.iter().any(|o| o.control.is_some() && o.size.is_none()) {
            for reply in replies.drain(..) {
                let _ = reply.send(Ok(s.text()));
            }
        }

        timer.set(now.next);
        if let Some(guard) = queue.prepare_read() {
            let mut fds = [
                libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: timer.0.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            // SAFETY: three pollfds on this stack frame; no timeout: the
            // timer, an order or the compositor wakes it.
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 3, -1) };
            if n > 0 && fds[0].revents != 0 {
                match guard.read() {
                    Ok(_) => {}
                    Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    }
                    Err(e) => return Err(e.to_string()),
                }
            } else {
                drop(guard);
            }
            if n > 0 && fds[1].revents != 0 {
                let mut sink = [0u8; 64];
                // SAFETY: reading into a local buffer from our own pipe.
                unsafe { libc::read(wake.as_raw_fd(), sink.as_mut_ptr().cast(), sink.len()) };
                if fds[1].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                    // The `NightLight` is gone: the shell is stopping.
                    return Ok(());
                }
            }
            if n > 0 && fds[2].revents != 0 {
                timer.drain();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(on: bool, kelvin: u32, fading: bool, by_hand: bool) -> Now {
        Now {
            kelvin,
            on,
            target: 4000,
            fading,
            next: None,
            change_at: None,
            by_hand,
        }
    }

    #[test]
    fn the_status_says_what_each_output_has() {
        let mut s = Status {
            manager: true,
            now: Some(now(true, 5230, true, false)),
            outputs: vec![
                OutputState {
                    name: "DP-1".into(),
                    size: Some(1024),
                    takes: Some(true),
                    kelvin: Some(5230),
                },
                OutputState {
                    name: "HDMI-A-1".into(),
                    size: None,
                    takes: Some(false),
                    kelvin: None,
                },
            ],
            schedule: "from 21:00 to 07:00".into(),
            change_at: Some("07:00".into()),
        };
        assert!(s.usable());
        assert_eq!(
            s.text(),
            "night light: on (from 21:00 to 07:00, until 07:00)\n\
             temperature: now 5230 K, fading to 4000 K\n\
             outputs: DP-1 (5230 K, 1024 entries), HDMI-A-1 (refused: it takes no ramps, or another program has them)"
        );
        s.now = Some(now(false, 6500, false, true));
        s.outputs.truncate(1);
        s.outputs[0].kelvin = None;
        s.change_at = None;
        assert_eq!(
            s.text(),
            "night light: off (by hand)\ntemperature: now 6500 K\noutputs: DP-1 (neutral, 1024 entries)"
        );
        s.outputs[0].takes = Some(false);
        assert!(!s.usable());
        s.manager = false;
        assert!(
            s.text()
                .ends_with("outputs: none (the compositor offers no wlr-gamma-control)")
        );
    }

    #[test]
    fn a_ramp_file_holds_exactly_three_ramps() {
        use std::io::{Read, Seek};
        let mut f = ramp_file(256, 4000).unwrap();
        f.rewind().unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), 3 * 256 * 2);
        let first_red_top = u16::from_ne_bytes([bytes[510], bytes[511]]);
        assert_eq!(first_red_top, 65535);
        assert!(f.metadata().unwrap().is_file());
    }
}
