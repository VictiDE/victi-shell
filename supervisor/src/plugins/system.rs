//! The system's state behind plugins' `read` and `control` grants that the
//! window manager does not give (victi-session's docs/plugins.md, §6): the
//! battery, the sound volume, the network connection and what plays.
//!
//! **One source, fanned out.** Each is read by the supervisor, once, for
//! every plugin host that watches it: a host never connects to the sound
//! server or a bus itself (it has no socket but its pipe). A source starts
//! when the first plugin watches it (`victi.system.watch`), tells every
//! watcher each change ([`Plugins::system_changed`]), and ends when none
//! watches any more. A `get` while a source runs is answered from it; with
//! none running, the value is read once, and nothing stays open.
//!
//! **Driven by what happens, not by a clock.** The battery by the kernel's
//! power-supply events (and, while a battery is there and watched, a look
//! every 60 s: a charge's percent changes with no event of its own); the
//! volume by the sound server's subscription; the network by
//! NetworkManager's property changes (the kernel's routing messages
//! without it); what plays by the players' property changes and their
//! names coming and going on the session bus. No plugin watching: no
//! thread, no connection.

use std::collections::{BTreeMap, HashMap};
use std::io::BufReader;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Plugins;

/// What the supervisor reads itself for plugins.
pub const KINDS: [&str; 4] = ["battery", "volume", "network", "media"];

/// The running sources and what each last said.
#[derive(Default)]
pub struct Sources {
    running: BTreeMap<&'static str, Stop>,
    last: HashMap<&'static str, Value>,
    /// Tests: what a read answers instead of the system, and the changes
    /// asked for.
    #[cfg(test)]
    pub fake: HashMap<String, Value>,
    #[cfg(test)]
    pub controlled: Vec<(String, Value)>,
}

/// How a running source is told to end: a bell its thread waits on beside
/// its socket, or the socket itself shut.
#[derive(Clone)]
enum Stop {
    Bell(Arc<Bell>),
    Socket(Arc<Mutex<Option<UnixStream>>>),
    /// Ends at its next message (a bus's signal).
    Lazy,
}

/// An eventfd to wake a thread waiting in `poll`.
pub struct Bell(OwnedFd);

impl Bell {
    pub(super) fn new() -> Option<Arc<Bell>> {
        // SAFETY: a plain syscall; the fd is ours.
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Arc::new(Bell(unsafe { OwnedFd::from_raw_fd(fd) })))
    }

    pub(super) fn ring(&self) {
        let one: u64 = 1;
        // SAFETY: eight bytes to our eventfd.
        unsafe { libc::write(self.0.as_raw_fd(), (&one as *const u64).cast(), 8) };
    }

    fn drain(&self) {
        let mut n = 0u64;
        // SAFETY: eight bytes from our eventfd (not blocking).
        unsafe { libc::read(self.0.as_raw_fd(), (&mut n as *mut u64).cast(), 8) };
    }
}

impl Sources {
    /// What source `what` last said, while it runs.
    pub fn last(&self, what: &str) -> Option<Value> {
        self.last.get(what).cloned()
    }
}

fn kind(what: &str) -> Option<&'static str> {
    KINDS.iter().copied().find(|k| *k == what)
}

impl Plugins {
    /// Some plugin watches `what` now: its source started if it is not.
    pub(super) fn source_wanted(&self, what: &str) {
        let Some(what) = kind(what) else { return };
        let mut s = self.sources.lock().unwrap();
        if s.running.contains_key(what) {
            return;
        }
        let me = self.me.clone();
        let stop = match what {
            "battery" => Bell::new().map(Stop::Bell),
            "volume" => Some(Stop::Socket(Arc::new(Mutex::new(None)))),
            "network" => Bell::new().map(Stop::Bell),
            _ => Some(Stop::Lazy),
        };
        let Some(stop) = stop else { return };
        s.running.insert(what, stop.clone());
        drop(s);
        let spawned = std::thread::Builder::new()
            .name(format!("plugins {what}"))
            .spawn(move || {
                match (what, &stop) {
                    ("battery", Stop::Bell(b)) => battery_source(&me, b),
                    ("volume", Stop::Socket(s)) => volume_source(&me, s),
                    ("network", Stop::Bell(b)) => network_source(&me, b),
                    _ => media_source(&me),
                }
                if let Some(p) = me.upgrade() {
                    let mut s = p.sources.lock().unwrap();
                    s.running.remove(what);
                    s.last.remove(what);
                }
            });
        if spawned.is_err() {
            self.sources.lock().unwrap().running.remove(what);
        }
    }

    /// The sources no plugin watches any more are told to end.
    pub(super) fn sources_check(&self) {
        let running: Vec<(&'static str, Stop)> = {
            let s = self.sources.lock().unwrap();
            s.running.iter().map(|(k, v)| (*k, v.clone())).collect()
        };
        for (what, stop) in running {
            if self.watched(what) {
                continue;
            }
            match stop {
                Stop::Bell(b) => b.ring(),
                Stop::Socket(s) => {
                    if let Some(sock) = s.lock().unwrap().as_ref() {
                        let _ = sock.shutdown(std::net::Shutdown::Both);
                    }
                }
                Stop::Lazy => {}
            }
        }
    }

    /// A source's new value: kept, and told to its watchers when it changed.
    fn source_said(&self, what: &'static str, v: Value) {
        {
            let mut s = self.sources.lock().unwrap();
            if s.last.get(what) == Some(&v) {
                return;
            }
            s.last.insert(what, v.clone());
        }
        self.system_changed(what, &v);
    }

    /// `victi.system.get` of one of [`KINDS`]: the running source's last
    /// word, or the value read once now.
    pub fn system_read(&self, what: &str) -> Result<Value, String> {
        let what = kind(what).ok_or_else(|| format!("\"{what}\" is not read here"))?;
        #[cfg(test)]
        if let Some(v) = self.sources.lock().unwrap().fake.get(what) {
            return Ok(v.clone());
        }
        if let Some(v) = self.sources.lock().unwrap().last.get(what) {
            return Ok(v.clone());
        }
        match what {
            "battery" => Ok(battery_now(&power_supply_dir())),
            "volume" => pulse::now(),
            "network" => network_now(),
            _ => media_now(),
        }
    }

    /// `victi.system.set` of the volume or what plays.
    pub fn system_control(&self, what: &str, args: &Value) -> Result<(), String> {
        #[cfg(test)]
        {
            let mut s = self.sources.lock().unwrap();
            if s.fake.contains_key(what) {
                s.controlled.push((what.to_owned(), args.clone()));
                return Ok(());
            }
        }
        match what {
            "volume" => pulse::set(args),
            "media" => media_set(args),
            other => Err(format!("\"{other}\" is not controlled here")),
        }
    }
}

/// Waits until `fd` (if any) can be read or the bell rings, for at most
/// `wait`: (the socket, the bell).
pub(super) fn wait_on(fd: Option<&OwnedFd>, bell: &Bell, wait: Option<Duration>) -> (bool, bool) {
    let mut p = vec![libc::pollfd {
        fd: bell.0.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }];
    if let Some(fd) = fd {
        p.push(libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
    }
    let ms = wait.map_or(-1, |w| w.as_millis().min(i32::MAX as u128) as libc::c_int);
    // SAFETY: valid pollfds and their count.
    let r = unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) };
    let rang = r > 0 && p[0].revents & libc::POLLIN != 0;
    if rang {
        bell.drain();
    }
    (r > 0 && p.len() > 1 && p[1].revents & libc::POLLIN != 0, rang)
}

/// Everything waiting on a netlink socket read; whether any of it mattered.
fn drain(fd: &OwnedFd, seen: impl Fn(&[u8]) -> bool) -> bool {
    let mut buf = [0u8; 8192];
    let mut any = false;
    loop {
        // SAFETY: the buffer is ours and its length is what is passed.
        let n = unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
        if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOBUFS) {
            any = true;
            continue;
        }
        if n <= 0 {
            return any;
        }
        any |= seen(&buf[..n as usize]);
    }
}

fn netlink(protocol: libc::c_int, groups: u32) -> Option<OwnedFd> {
    // SAFETY: plain syscalls on an fd we own; the address zeroed, then filled.
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, protocol);
        if fd < 0 {
            return None;
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        addr.nl_groups = groups;
        let size = std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t;
        (libc::bind(fd.as_raw_fd(), (&addr as *const libc::sockaddr_nl).cast(), size) == 0).then_some(fd)
    }
}

fn watched(me: &Weak<Plugins>, what: &str) -> Option<Arc<Plugins>> {
    me.upgrade().filter(|p| p.watched(what))
}

// ── the battery ───────────────────────────────────────────────

/// `/sys/class/power_supply`, or the folder `VICTI_TEST_POWER_SUPPLY` names
/// (the end-to-end test's own batteries).
pub fn power_supply_dir() -> PathBuf {
    std::env::var_os("VICTI_TEST_POWER_SUPPLY")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/sys/class/power_supply"))
}

/// `{present, percent, charging, full}`, as the bar reads it: the machine's
/// own battery (not a mouse's), its charge in percent.
pub fn battery_now(dir: &Path) -> Value {
    let read = |p: PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned());
    let mut cells: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|f| f.path()).collect())
        .unwrap_or_default();
    cells.sort();
    let battery = |p: &Path| {
        read(p.join("type")).as_deref() == Some("Battery")
            && (p.join("capacity").exists() || p.join("energy_now").exists() || p.join("charge_now").exists())
    };
    let system = |p: &Path| read(p.join("scope")).as_deref() != Some("Device");
    let present = |p: &Path| read(p.join("present")).as_deref() != Some("0");
    let Some(cell) = cells
        .iter()
        .find(|p| battery(p) && system(p) && present(p))
        .or_else(|| cells.iter().find(|p| battery(p) && system(p)))
    else {
        return json!({ "present": false, "percent": 0, "charging": false, "full": false });
    };
    let ratio = |now: &str, full: &str| -> Option<f64> {
        let n: f64 = read(cell.join(now))?.parse().ok()?;
        let f: f64 = read(cell.join(full))?.parse().ok()?;
        (f > 0.0).then(|| n / f * 100.0)
    };
    let percent = read(cell.join("capacity"))
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| ratio("energy_now", "energy_full"))
        .or_else(|| ratio("charge_now", "charge_full"))
        .unwrap_or(0.0)
        .clamp(0.0, 100.0)
        .round() as i64;
    let status = read(cell.join("status")).unwrap_or_default();
    json!({
        "present": true,
        "percent": percent,
        "charging": status == "Charging",
        "full": status == "Full",
    })
}

fn battery_source(me: &Weak<Plugins>, bell: &Bell) {
    const SETTLE: [u64; 4] = [700, 1500, 3000, 5000];
    let events = netlink(15 /* NETLINK_KOBJECT_UEVENT */, 1);
    let dir = power_supply_dir();
    let mut rereads: Vec<Instant> = Vec::new();
    let mut next_look = Instant::now();
    loop {
        let Some(p) = watched(me, "battery") else { return };
        let now = Instant::now();
        let v = if now >= next_look || rereads.iter().any(|t| *t <= now) {
            rereads.retain(|t| *t > now);
            next_look = now + Duration::from_secs(60);
            Some(battery_now(&dir))
        } else {
            None
        };
        let present = match v {
            Some(v) => {
                let present = v["present"] == true;
                p.source_said("battery", v);
                present
            }
            None => p
                .sources
                .lock()
                .unwrap()
                .last
                .get("battery")
                .is_some_and(|v| v["present"] == true),
        };
        drop(p);
        // A machine with no battery waits for an event only.
        let wake = rereads
            .iter()
            .copied()
            .chain(present.then_some(next_look))
            .chain(events.is_none().then(|| Instant::now() + Duration::from_secs(60)))
            .min();
        let wait = wake.map(|w| w.saturating_duration_since(Instant::now()));
        let (event, _) = wait_on(events.as_ref(), bell, wait);
        if event
            && let Some(fd) = &events
            && drain(fd, |m| m.split(|b| *b == 0).any(|f| f == b"SUBSYSTEM=power_supply"))
        {
            let at = Instant::now();
            rereads = std::iter::once(at)
                .chain(SETTLE.iter().map(|ms| at + Duration::from_millis(*ms)))
                .collect();
        }
    }
}

// ── the volume ────────────────────────────────────────────────

mod pulse {
    //! The sound server spoken to directly (PulseAudio's protocol, which
    //! PipeWire speaks too), as scaena's `audio` service does: one
    //! connection hears its events, short ones ask and change.

    use super::*;
    use pulseaudio::protocol::{self, ChannelVolume, Command, SetDeviceMuteParams, SetDeviceVolumeParams, Volume};

    type R<T> = Result<T, String>;

    pub struct Pulse {
        pub sock: BufReader<UnixStream>,
        pub version: u16,
        seq: u32,
    }

    /// The sound server's socket, as PulseAudio's clients find it: the
    /// `unix:` of `PULSE_SERVER`, `native` in `PULSE_RUNTIME_PATH`, then
    /// `pulse/native` in `XDG_RUNTIME_DIR`; the first that is there. (The
    /// crate's own lookup puts `pulse/native` under `PULSE_RUNTIME_PATH`,
    /// which already is the `pulse` folder, and gives up at the first one
    /// missing.)
    pub fn socket_path() -> Option<std::path::PathBuf> {
        socket_path_in(|k| std::env::var_os(k))
    }

    pub fn socket_path_in(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
        use std::path::PathBuf;
        let server =
            var("PULSE_SERVER").and_then(|s| s.to_str().and_then(|s| s.strip_prefix("unix:")).map(PathBuf::from));
        let runtime = var("PULSE_RUNTIME_PATH").map(|d| PathBuf::from(d).join("native"));
        let xdg = var("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("pulse/native"));
        [server, runtime, xdg]
            .into_iter()
            .flatten()
            .find(|p| p.is_absolute() && std::fs::metadata(p).is_ok())
    }

    /// The length of the native protocol's cookie.
    const COOKIE: usize = 256;

    impl Pulse {
        pub fn connect(name: &str) -> R<Pulse> {
            let path = socket_path().ok_or("no sound server")?;
            let stream = UnixStream::connect(path).map_err(|e| format!("the sound server: {e}"))?;
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut sock = BufReader::new(stream);
            // A server that checks it takes 256 bytes; one that does not
            // (PipeWire's) still wants that many: zeros where there is none.
            let cookie = pulseaudio::cookie_path_from_env()
                .and_then(|p| std::fs::read(p).ok())
                .filter(|c| c.len() == COOKIE)
                .unwrap_or_else(|| vec![0; COOKIE]);
            let auth = protocol::AuthParams {
                version: protocol::MAX_VERSION,
                supports_shm: false,
                supports_memfd: false,
                cookie,
            };
            protocol::write_command_message(sock.get_mut(), 0, &Command::Auth(auth), protocol::MAX_VERSION)
                .map_err(|e| e.to_string())?;
            let (_, reply) = protocol::read_reply_message::<protocol::AuthReply>(&mut sock, protocol::MAX_VERSION)
                .map_err(|e| e.to_string())?;
            let mut p = Pulse {
                sock,
                version: protocol::MAX_VERSION.min(reply.version),
                seq: 1,
            };
            let mut props = protocol::Props::new();
            props.set(
                protocol::Prop::ApplicationName,
                std::ffi::CString::new(name).unwrap_or_default(),
            );
            p.ask::<protocol::SetClientNameReply>(Command::SetClientName(props))?;
            Ok(p)
        }

        fn send(&mut self, c: &Command) -> R<()> {
            self.seq += 1;
            protocol::write_command_message(self.sock.get_mut(), self.seq, c, self.version).map_err(|e| e.to_string())
        }

        fn ask<T: protocol::CommandReply>(&mut self, c: Command) -> R<T> {
            self.send(&c)?;
            protocol::read_reply_message::<T>(&mut self.sock, self.version)
                .map(|(_, t)| t)
                .map_err(|e| e.to_string())
        }

        pub fn ack(&mut self, c: Command) -> R<()> {
            self.send(&c)?;
            protocol::read_ack_message(&mut self.sock)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }

        /// The default output: its index, channels, level (1 = 100 %) and mute.
        fn output(&mut self) -> R<Option<(u32, usize, f64, bool)>> {
            let server = self.ask::<protocol::ServerInfo>(Command::GetServerInfo)?;
            let sinks = self.ask::<protocol::SinkInfoList>(Command::GetSinkInfoList)?;
            let sink = sinks
                .iter()
                .find(|s| Some(&s.name) == server.default_sink_name.as_ref())
                .or(sinks.first());
            Ok(sink.map(|s| (s.index, s.cvolume.channels().len(), level(&s.cvolume), s.muted)))
        }

        pub fn value(&mut self) -> R<Value> {
            Ok(match self.output()? {
                Some((_, _, v, muted)) => {
                    json!({ "present": true, "volume": (v * 100.0).round() / 100.0, "muted": muted })
                }
                None => json!({ "present": false, "volume": 0, "muted": true }),
            })
        }
    }

    fn level(v: &ChannelVolume) -> f64 {
        v.channels().iter().map(|c| c.as_u32()).max().unwrap_or(0) as f64 / Volume::NORM.as_u32() as f64
    }

    pub fn now() -> R<Value> {
        Pulse::connect("victi-shell plugins")?.value()
    }

    /// `{volume = 0..1.5}`, `{step = ±0.05}`, `{muted = true|false}`.
    pub fn set(args: &Value) -> R<()> {
        let mut p = Pulse::connect("victi-shell plugins")?;
        let (index, channels, now, _) = p.output()?.ok_or("there is no sound output")?;
        let target = match (args["volume"].as_f64(), args["step"].as_f64(), args["muted"].as_bool()) {
            (Some(v), None, None) => Some(v),
            (None, Some(s), None) => Some(now + s),
            (None, None, Some(m)) => {
                return p.ack(Command::SetSinkMute(SetDeviceMuteParams {
                    device_index: Some(index),
                    device_name: None,
                    mute: m,
                }));
            }
            _ => None,
        };
        let v = target
            .filter(|v| v.is_finite())
            .ok_or("volume: { volume = 0 to 1.5 }, { step = ±0.05 } or { muted = true | false }")?;
        let raw = Volume::from_u32_clamped((v.clamp(0.0, 1.5) * Volume::NORM.as_u32() as f64).round() as u32);
        let mut cv = ChannelVolume::empty();
        for _ in 0..channels.max(1) {
            cv.push(raw);
        }
        p.ack(Command::SetSinkVolume(SetDeviceVolumeParams {
            device_index: Some(index),
            device_name: None,
            volume: cv,
        }))
    }

    pub fn subscribe(p: &mut Pulse) -> R<()> {
        p.ack(Command::Subscribe(
            protocol::SubscriptionMask::SINK | protocol::SubscriptionMask::SERVER,
        ))
    }

    pub fn next_event(p: &mut Pulse) -> R<()> {
        protocol::read_command_message(&mut p.sock, p.version)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn volume_source(me: &Weak<Plugins>, sock: &Mutex<Option<UnixStream>>) {
    let mut wait = Duration::from_secs(2);
    loop {
        if watched(me, "volume").is_none() {
            return;
        }
        let run = || -> Result<(), String> {
            let mut asker = pulse::Pulse::connect("victi-shell plugins")?;
            let mut events = pulse::Pulse::connect("victi-shell plugins events")?;
            pulse::subscribe(&mut events)?;
            events.sock.get_ref().set_read_timeout(None).ok();
            *sock.lock().unwrap() = events.sock.get_ref().try_clone().ok();
            loop {
                let Some(p) = watched(me, "volume") else { return Ok(()) };
                p.source_said("volume", asker.value()?);
                drop(p);
                pulse::next_event(&mut events)?;
                // A slider dragged is a stream of events: told once.
                events.sock.get_ref().set_nonblocking(true).ok();
                while pulse::next_event(&mut events).is_ok() {}
                events.sock.get_ref().set_nonblocking(false).ok();
            }
        };
        let started = Instant::now();
        let r = run();
        *sock.lock().unwrap() = None;
        if r.is_ok() || watched(me, "volume").is_none() {
            return;
        }
        if let (Err(e), Some(p)) = (r, me.upgrade()) {
            p.source_said(
                "volume",
                json!({ "present": false, "volume": 0, "muted": true, "error": e }),
            );
        }
        if started.elapsed() > Duration::from_secs(60) {
            wait = Duration::from_secs(2);
        }
        // The sound server went away (or is not up yet): asked again, more
        // slowly each time, while a plugin watches.
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

// ── the network ───────────────────────────────────────────────

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";

fn proxy<'a>(
    c: &zbus::blocking::Connection,
    dest: &'a str,
    path: &'a str,
    iface: &'a str,
) -> Result<zbus::blocking::Proxy<'a>, String> {
    zbus::blocking::proxy::Builder::new(c)
        .destination(dest)
        .and_then(|b| b.path(path))
        .and_then(|b| b.interface(iface))
        .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No))
        .and_then(|b| b.build())
        .map_err(|e| e.to_string())
}

/// `{online, connecting, kind, name, connectivity}` from NetworkManager.
fn nm_value(c: &zbus::blocking::Connection) -> Result<Value, String> {
    let nm = proxy(c, NM, NM_PATH, NM)?;
    let state: u32 = nm.get_property("State").map_err(|e| e.to_string())?;
    let connectivity: u32 = nm.get_property("Connectivity").unwrap_or(0);
    let primary: zbus::zvariant::OwnedObjectPath = nm
        .get_property("PrimaryConnection")
        .unwrap_or_else(|_| zbus::zvariant::OwnedObjectPath::try_from("/").expect("a path"));
    let (mut kind, mut name) = (String::new(), String::new());
    if primary.as_str() != "/"
        && let Ok(a) = proxy(
            c,
            NM,
            primary.as_str(),
            "org.freedesktop.NetworkManager.Connection.Active",
        )
    {
        name = a.get_property::<String>("Id").unwrap_or_default();
        let t = a.get_property::<String>("Type").unwrap_or_default();
        kind = match t.as_str() {
            "802-11-wireless" => "wifi",
            "802-3-ethernet" => "ethernet",
            "vpn" | "wireguard" => "vpn",
            "gsm" | "cdma" => "mobile",
            "bluetooth" => "bluetooth",
            "" => "",
            _ => "other",
        }
        .to_owned();
    }
    Ok(json!({
        "online": state >= 70,
        "connecting": (40..70).contains(&state),
        "kind": kind,
        "name": name,
        "connectivity": match connectivity { 4 => "full", 3 => "limited", 2 => "portal", 1 => "none", _ => "unknown" },
    }))
}

/// Without NetworkManager: whether the kernel has a default route, and by
/// which interface.
fn kernel_value() -> Value {
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let way = routes
        .lines()
        .skip(1)
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .find(|f| f.len() > 2 && f[1] == "00000000")
        .map(|f| f[0].to_owned());
    let kind = way.as_deref().map_or("", |w| {
        if Path::new(&format!("/sys/class/net/{w}/wireless")).exists() {
            "wifi"
        } else {
            "ethernet"
        }
    });
    json!({
        "online": way.is_some(),
        "connecting": false,
        "kind": kind,
        "name": way.unwrap_or_default(),
        "connectivity": "unknown",
    })
}

fn nm_running(c: &zbus::blocking::Connection) -> bool {
    zbus::blocking::fdo::DBusProxy::new(c)
        .ok()
        .and_then(|b| b.name_has_owner(NM.try_into().expect("a name")).ok())
        .unwrap_or(false)
}

fn network_now() -> Result<Value, String> {
    match zbus::blocking::Connection::system() {
        Ok(c) if nm_running(&c) => nm_value(&c),
        _ => Ok(kernel_value()),
    }
}

fn network_source(me: &Weak<Plugins>, bell: &Bell) {
    if let Ok(c) = zbus::blocking::Connection::system()
        && nm_running(&c)
    {
        nm_source(me, &c, bell);
        // Its bell's waiter wakes, finds no one listening, and ends.
        bell.ring();
        return;
    }
    // The kernel's routing messages: a link, an address, a route.
    let events = netlink(libc::NETLINK_ROUTE, 0x1 | 0x10 | 0x40 | 0x100 | 0x400);
    loop {
        let Some(p) = watched(me, "network") else { return };
        p.source_said("network", kernel_value());
        drop(p);
        let (event, _) = wait_on(
            events.as_ref(),
            bell,
            events.is_none().then_some(Duration::from_secs(60)),
        );
        if event && let Some(fd) = &events {
            drain(fd, |_| true);
        }
    }
}

fn nm_source(me: &Weak<Plugins>, c: &zbus::blocking::Connection, bell: &Bell) {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NM)
        .and_then(|b| b.interface("org.freedesktop.DBus.Properties"))
        .and_then(|b| b.member("PropertiesChanged"))
        .map(|b| b.build());
    let Ok(rule) = rule else { return };
    let Ok(messages) = zbus::blocking::MessageIterator::for_match_rule(rule, c, Some(64)) else {
        return;
    };
    // One channel for both: a signal (false) and the bell (true: perhaps no
    // plugin watches any more).
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let signals = tx.clone();
    std::thread::spawn(move || {
        for _ in messages {
            if signals.send(false).is_err() {
                return;
            }
        }
    });
    if let Ok(fd) = bell.0.try_clone() {
        let bell = Bell(fd);
        std::thread::spawn(move || {
            loop {
                wait_on(None, &bell, None);
                if tx.send(true).is_err() {
                    return;
                }
            }
        });
    }
    loop {
        let Some(p) = watched(me, "network") else { return };
        match nm_value(c) {
            Ok(v) => p.source_said("network", v),
            Err(_) => p.source_said("network", kernel_value()),
        }
        drop(p);
        loop {
            match rx.recv() {
                Ok(false) => break,
                Ok(true) => {
                    if watched(me, "network").is_none() {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
        std::thread::sleep(Duration::from_millis(40));
        while rx.try_recv().is_ok() {}
    }
}

// ── what plays ────────────────────────────────────────────────

const MPRIS: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

fn players(c: &zbus::blocking::Connection) -> Vec<String> {
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(c) else {
        return Vec::new();
    };
    let mut names: Vec<String> = bus
        .list_names()
        .unwrap_or_default()
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| n.starts_with(MPRIS) && n[MPRIS.len()..] != *"playerctld")
        .collect();
    names.sort();
    names
}

fn text(v: &zbus::zvariant::OwnedValue) -> String {
    if let Ok(s) = <&str>::try_from(v) {
        return s.to_owned();
    }
    <Vec<String>>::try_from(v.clone())
        .map(|l| l.join(", "))
        .unwrap_or_default()
}

/// The player to tell of and command: the first playing, else the first
/// paused, else the first. `{present, playing, status, title, artist,
/// album, player}`; nothing of the cover, the position or the files.
fn media_choice(c: &zbus::blocking::Connection) -> Option<(String, String)> {
    let mut best: Option<(u8, String, String)> = None;
    for n in players(c) {
        let Ok(p) = proxy(c, &n, MPRIS_PATH, PLAYER) else {
            continue;
        };
        let status = p.get_property::<String>("PlaybackStatus").unwrap_or_default();
        drop(p);
        let rank = match status.as_str() {
            "Playing" => 0,
            "Paused" => 1,
            _ => 2,
        };
        if best.as_ref().is_none_or(|b| rank < b.0) {
            best = Some((rank, n, status));
        }
    }
    best.map(|(_, n, s)| (n, s))
}

fn media_value(c: &zbus::blocking::Connection) -> Value {
    let Some((name, status)) = media_choice(c) else {
        return json!({ "present": false, "playing": false, "status": "stopped", "title": "", "artist": "", "album": "", "player": "" });
    };
    let meta: HashMap<String, zbus::zvariant::OwnedValue> = proxy(c, &name, MPRIS_PATH, PLAYER)
        .ok()
        .and_then(|p| p.get_property("Metadata").ok())
        .unwrap_or_default();
    let identity = proxy(c, &name, MPRIS_PATH, "org.mpris.MediaPlayer2")
        .ok()
        .and_then(|p| p.get_property::<String>("Identity").ok())
        .unwrap_or_else(|| name[MPRIS.len()..].to_owned());
    let field = |k: &str| meta.get(k).map(text).unwrap_or_default();
    json!({
        "present": true,
        "playing": status == "Playing",
        "status": status.to_lowercase(),
        "title": field("xesam:title"),
        "artist": field("xesam:artist"),
        "album": field("xesam:album"),
        "player": identity,
    })
}

fn media_now() -> Result<Value, String> {
    let c = zbus::blocking::Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    Ok(media_value(&c))
}

/// `{action = "play" | "pause" | "play-pause" | "next" | "previous" | "stop"}`.
fn media_set(args: &Value) -> Result<(), String> {
    let method = match args["action"].as_str().unwrap_or("") {
        "play" => "Play",
        "pause" => "Pause",
        "play-pause" | "toggle" => "PlayPause",
        "next" => "Next",
        "previous" => "Previous",
        "stop" => "Stop",
        _ => {
            return Err(
                "media: { action = \"play\" | \"pause\" | \"play-pause\" | \"next\" | \"previous\" | \"stop\" }".into(),
            );
        }
    };
    let c = zbus::blocking::Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let (name, _) = media_choice(&c).ok_or("nothing plays")?;
    proxy(&c, &name, MPRIS_PATH, PLAYER)?
        .call_method(method, &())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn media_source(me: &Weak<Plugins>) {
    let Ok(c) = zbus::blocking::Connection::session() else {
        return;
    };
    let rules = [
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus.Properties")
            .and_then(|b| b.member("PropertiesChanged"))
            .and_then(|b| b.path(MPRIS_PATH))
            .map(|b| b.build()),
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus")
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.arg0ns("org.mpris.MediaPlayer2"))
            .map(|b| b.build()),
    ];
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    for rule in rules.into_iter().flatten() {
        let (c, tx) = (c.clone(), tx.clone());
        std::thread::spawn(move || {
            let Ok(messages) = zbus::blocking::MessageIterator::for_match_rule(rule, &c, Some(16)) else {
                return;
            };
            for _ in messages {
                if tx.send(()).is_err() {
                    return;
                }
            }
        });
    }
    drop(tx);
    loop {
        let Some(p) = watched(me, "media") else { return };
        p.source_said("media", media_value(&c));
        drop(p);
        if rx.recv().is_err() {
            return;
        }
        // A song change is several signals: told once.
        std::thread::sleep(Duration::from_millis(40));
        while rx.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(dir: &Path, name: &str, files: &[(&str, &str)]) {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        for (k, v) in files {
            std::fs::write(d.join(k), v).unwrap();
        }
    }

    #[test]
    fn the_machine_s_battery_not_a_mouse_s() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(battery_now(t.path())["present"], false);
        cell(
            t.path(),
            "hidpp_battery_0",
            &[("type", "Battery"), ("scope", "Device"), ("capacity", "5")],
        );
        cell(t.path(), "AC", &[("type", "Mains"), ("online", "1")]);
        assert_eq!(battery_now(t.path())["present"], false);
        cell(
            t.path(),
            "BAT0",
            &[
                ("type", "Battery"),
                ("energy_now", "30"),
                ("energy_full", "40"),
                ("status", "Charging"),
            ],
        );
        let v = battery_now(t.path());
        assert_eq!(v["present"], true);
        assert_eq!(v["percent"], 75);
        assert_eq!(v["charging"], true);
        cell(t.path(), "BAT0", &[("capacity", "100"), ("status", "Full")]);
        let v = battery_now(t.path());
        assert_eq!(
            (v["percent"].as_f64(), &v["charging"], &v["full"]),
            (Some(100.0), &json!(false), &json!(true))
        );
    }

    #[test]
    fn without_network_manager_the_kernel_says_whether_there_is_a_way_out() {
        let v = kernel_value();
        assert!(v["online"].is_boolean() && v["kind"].is_string());
    }
}

#[cfg(test)]
mod sound_server_tests {
    use super::pulse::socket_path_in;
    use std::ffi::OsString;

    /// `PULSE_RUNTIME_PATH` is the `pulse` folder itself; one that is not
    /// there leaves the next place to look.
    #[test]
    fn the_sound_server_is_found_where_its_clients_look() {
        let t = tempfile::tempdir().unwrap();
        let pulse = t.path().join("pulse");
        std::fs::create_dir_all(&pulse).unwrap();
        std::fs::write(pulse.join("native"), b"").unwrap();
        let var = |pairs: Vec<(&'static str, OsString)>| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        let p = pulse.clone().into_os_string();
        let rt = t.path().as_os_str().to_owned();
        assert_eq!(
            socket_path_in(var(vec![("PULSE_RUNTIME_PATH", p.clone())])),
            Some(pulse.join("native"))
        );
        assert_eq!(
            socket_path_in(var(vec![("XDG_RUNTIME_DIR", rt.clone())])),
            Some(pulse.join("native"))
        );
        let gone = OsString::from("unix:/nowhere/native");
        assert_eq!(
            socket_path_in(var(vec![("PULSE_SERVER", gone), ("XDG_RUNTIME_DIR", rt)])),
            Some(pulse.join("native"))
        );
        assert_eq!(
            socket_path_in(var(vec![("PULSE_RUNTIME_PATH", OsString::from("relative"))])),
            None
        );
        assert_eq!(socket_path_in(var(vec![])), None);
    }
}
