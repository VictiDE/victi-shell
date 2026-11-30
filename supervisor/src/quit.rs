//! Quitting a program from the dock (`Shell::quit_program`): which processes
//! are the program, found before its windows are asked to close, and which
//! of them may be sent SIGTERM once every window has gone.
//!
//! What a window says of its client depends on the kind of program:
//!
//! - **Wayland**: metator's `windows[].pid`, limen's `SO_PEERCRED` of the
//!   client's socket (the kernel's word, not the client's).
//! - **X11** (through xwayland-satellite): every X11 window is the
//!   satellite's, so its pid is the satellite's. The real client is asked of
//!   the X server (`x11`): the X-Resource extension's client pid, else the
//!   window's `_NET_WM_PID`; either is used only if that process, or one of
//!   its ancestors, looks like the program (`Names::relates`).
//! - **Flatpak**: limen says no pid for a client of a security context, and
//!   the tray item's bus name is `xdg-dbus-proxy`'s. The instance is found by
//!   its app id in `$XDG_RUNTIME_DIR/.flatpak/*/info` (`flatpak`).
//!
//! "The program" is then more than those processes (browsers, Electron,
//! Steam): the shell's launcher starts programs with `setsid -f`, so one
//! started from the dock or the launcher has a session of its own with no
//! terminal, and everything in that session is the program's (`Scope::
//! Session`). One started otherwise (from a terminal, with the session) is the
//! process and its descendants in its session (`Scope::Tree`); a Flatpak
//! instance is everything under its sandbox's init (`Scope::Flatpak`). Kept
//! out in every case: the processes with windows of other programs, their
//! descendants, and their ancestors below the program's own processes (a
//! game started by Steam has windows of its own: quitting Steam does not
//! end it by our hand), the tray items' owners that are not the program's,
//! and everything `may_signal` refuses.
//!
//! The order: SIGTERM to the program's own processes first (`Plan::first`:
//! the windows' and tray items' clients, a Flatpak app's main process);
//! then, once those have ended or after a while, SIGTERM to whatever of the
//! program is still there (`Plan::members`). Never SIGKILL; never while a
//! window of the program is open.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use crate::flatpak::Instance;
use crate::x11::XWindow;

// ── processes ───────────────────────────────────────────────────────────

/// A process as it was when Quit was asked for: the start time and owner
/// that tell it from a later process given the same pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    /// Field 22 of `/proc/PID/stat`: when it started, in clock ticks since boot.
    pub start: u64,
    pub uid: u32,
    /// `/proc/PID/comm`.
    pub comm: String,
}

/// More of `/proc/PID/stat`: the parent, the session, the controlling
/// terminal (0: none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stat {
    pub ppid: u32,
    pub sid: u32,
    pub tty: u32,
}

/// What `/proc` (or a stand-in for it) says of processes.
pub trait Procs {
    fn read(&self, pid: u32) -> Option<Proc>;
    fn stat(&self, pid: u32) -> Option<Stat>;
    /// The parent of a pid.
    fn parent(&self, pid: u32) -> Option<u32> {
        self.stat(pid).map(|s| s.ppid)
    }
    /// Every pid there is.
    fn pids(&self) -> Vec<u32>;
    /// `/proc/PID/cmdline`, word by word.
    fn cmdline(&self, pid: u32) -> Vec<String>;
    /// Where `/proc/PID/exe` leads.
    fn exe(&self, pid: u32) -> Option<String>;
    /// The inode of `/proc/PID/ns/pid`: its pid namespace.
    fn pid_ns(&self, pid: u32) -> Option<u64>;
}

/// The real `/proc`.
pub struct ProcFs(pub PathBuf);

impl Default for ProcFs {
    fn default() -> Self {
        ProcFs(PathBuf::from("/proc"))
    }
}

/// The fields after the command's closing parenthesis of `/proc/PID/stat`
/// (the command may hold spaces and parentheses itself): state is the
/// first (field 3), so field N is at N - 3.
fn stat_fields(stat: &str) -> Option<Vec<&str>> {
    let rest = &stat[stat.rfind(')')? + 1..];
    Some(rest.split_whitespace().collect())
}

impl Procs for ProcFs {
    fn read(&self, pid: u32) -> Option<Proc> {
        use std::os::unix::fs::MetadataExt;
        let dir = self.0.join(pid.to_string());
        let stat = fs::read_to_string(dir.join("stat")).ok()?;
        let f = stat_fields(&stat)?;
        // A zombie has ended: it only waits for its parent to hear of it.
        if matches!(f.first(), Some(&"Z") | Some(&"X")) {
            return None;
        }
        let start = f.get(19)?.parse().ok()?;
        let uid = fs::metadata(&dir).ok()?.uid();
        let comm = fs::read_to_string(dir.join("comm")).ok()?.trim().to_owned();
        Some(Proc { pid, start, uid, comm })
    }

    fn stat(&self, pid: u32) -> Option<Stat> {
        let stat = fs::read_to_string(self.0.join(pid.to_string()).join("stat")).ok()?;
        let f = stat_fields(&stat)?;
        Some(Stat {
            ppid: f.get(1)?.parse().ok()?,
            sid: f.get(3)?.parse().ok()?,
            tty: f.get(4)?.parse::<i64>().ok()? as u32,
        })
    }

    fn pids(&self) -> Vec<u32> {
        fs::read_dir(&self.0)
            .map(|d| {
                d.flatten()
                    .filter_map(|e| e.file_name().to_str()?.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn cmdline(&self, pid: u32) -> Vec<String> {
        fs::read(self.0.join(pid.to_string()).join("cmdline"))
            .map(|b| {
                b.split(|c| *c == 0)
                    .filter(|w| !w.is_empty())
                    .map(|w| String::from_utf8_lossy(w).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn exe(&self, pid: u32) -> Option<String> {
        let link = fs::read_link(self.0.join(pid.to_string()).join("exe")).ok()?;
        // A program replaced on disk while it runs reads "PATH (deleted)".
        let s = link.to_string_lossy();
        Some(s.strip_suffix(" (deleted)").unwrap_or(&s).to_owned())
    }

    fn pid_ns(&self, pid: u32) -> Option<u64> {
        let link = fs::read_link(self.0.join(pid.to_string()).join("ns/pid")).ok()?;
        let s = link.to_string_lossy();
        s.strip_prefix("pid:[")?.strip_suffix(']')?.parse().ok()
    }
}

/// Whether the pid still belongs to the process recorded (it may have ended,
/// and the pid been given to another).
pub fn still_same(procs: &dyn Procs, p: &Proc) -> bool {
    procs
        .read(p.pid)
        .is_some_and(|now| now.start == p.start && now.uid == p.uid)
}

/// Every process at one moment, with its parent and session.
struct Table {
    rows: HashMap<u32, (Proc, Stat)>,
    children: HashMap<u32, Vec<u32>>,
}

impl Table {
    fn read(procs: &dyn Procs) -> Table {
        let mut rows = HashMap::new();
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for pid in procs.pids() {
            if let (Some(p), Some(s)) = (procs.read(pid), procs.stat(pid)) {
                children.entry(s.ppid).or_default().push(pid);
                rows.insert(pid, (p, s));
            }
        }
        for c in children.values_mut() {
            c.sort_unstable();
        }
        Table { rows, children }
    }

    fn proc(&self, pid: u32) -> Option<&Proc> {
        self.rows.get(&pid).map(|(p, _)| p)
    }

    fn stat(&self, pid: u32) -> Option<Stat> {
        self.rows.get(&pid).map(|(_, s)| *s)
    }

    /// Every descendant of a pid (not the pid itself).
    fn descendants(&self, pid: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut todo = vec![pid];
        let mut seen = HashSet::from([pid]);
        while let Some(at) = todo.pop() {
            for &c in self.children.get(&at).map_or(&[][..], |v| v.as_slice()) {
                if seen.insert(c) {
                    out.push(c);
                    todo.push(c);
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// A pid's ancestors, the parent first (at most 64; never pid 0).
    fn ancestors(&self, pid: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut at = pid;
        while out.len() < 64 {
            match self.stat(at) {
                Some(s) if s.ppid > 0 && !out.contains(&s.ppid) => {
                    out.push(s.ppid);
                    at = s.ppid;
                }
                _ => break,
            }
        }
        out
    }

    fn session(&self, sid: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .rows
            .iter()
            .filter(|(_, (_, s))| s.sid == sid)
            .map(|(pid, _)| *pid)
            .collect();
        out.sort_unstable();
        out
    }
}

// ── what is never signalled ─────────────────────────────────────────────

/// The bridge of X11 windows: every X11 window reports its pid (`comm` is
/// cut to 15 bytes).
const X11_BRIDGE: &[&str] = &["xwayland-satell", "Xwayland"];
/// What a sandbox puts between: bwrap (a Flatpak's init and its parent: they
/// end when the app does) and the bus proxy (whose bus name a Flatpak's tray
/// item has).
const SANDBOX: &[&str] = &["bwrap", "xdg-dbus-proxy"];
/// The session's own parts, should one ever be found inside a program's
/// session or tree.
const SESSION_PARTS: &[&str] = &[
    "limen",
    "metator",
    "victi-session",
    "victi-shell",
    "systemd",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-lau",
];

/// Who asks: the supervisor, its owner, and the session launcher.
#[derive(Debug, Clone, Copy)]
pub struct Guard {
    pub me: u32,
    pub uid: u32,
    /// `VICTI_SESSION_PID`.
    pub session: Option<u32>,
}

impl Guard {
    pub fn here() -> Guard {
        // SAFETY: getuid has no failure mode and touches nothing.
        let uid = unsafe { libc::getuid() };
        Guard {
            me: std::process::id(),
            uid,
            session: std::env::var("VICTI_SESSION_PID")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|p| *p > 1),
        }
    }
}

/// Why a process may not be sent SIGTERM, or `Ok`: never pid 1, another
/// user's, the session launcher, the supervisor, its ancestors (the session,
/// the compositor's parent) or its descendants (the scene hosts), the X11
/// bridge, a sandbox's own processes, or a part of the session.
pub fn may_signal(procs: &dyn Procs, p: &Proc, g: &Guard) -> Result<(), String> {
    if p.pid <= 1 {
        return Err(format!("pid {} is not a program's", p.pid));
    }
    if p.uid != g.uid {
        return Err(format!("pid {} is another user's", p.pid));
    }
    if g.session == Some(p.pid) {
        return Err(format!("pid {} is the session's launcher", p.pid));
    }
    if X11_BRIDGE.contains(&p.comm.as_str()) {
        return Err(format!(
            "pid {} is {}, the bridge of X11 windows, not the program itself",
            p.pid, p.comm
        ));
    }
    if SANDBOX.contains(&p.comm.as_str()) {
        return Err(format!(
            "pid {} is {}, a sandbox's own process, not the program itself",
            p.pid, p.comm
        ));
    }
    if SESSION_PARTS.contains(&p.comm.as_str()) {
        return Err(format!("pid {} is {}, a part of the session", p.pid, p.comm));
    }
    // The supervisor itself and its ancestors.
    let mut at = Some(g.me);
    let mut steps = 0;
    while let Some(a) = at {
        if a == p.pid {
            return Err(format!("pid {} is the shell's own or the session's", p.pid));
        }
        if a <= 1 || steps > 64 {
            break;
        }
        at = procs.parent(a);
        steps += 1;
    }
    // A descendant of the supervisor (a scene host).
    let mut at = Some(p.pid);
    let mut steps = 0;
    while let Some(a) = at {
        if a == g.me {
            return Err(format!("pid {} is one of the shell's own processes", p.pid));
        }
        if a <= 1 || steps > 64 {
            break;
        }
        at = procs.parent(a);
        steps += 1;
    }
    Ok(())
}

// ── what the program is called ──────────────────────────────────────────

/// Programs that run another one named after them, so their own name says
/// nothing of which program it is (`Exec=env X=1 python3 app.py`).
const LAUNCHERS: &[&str] = &[
    "env",
    "sh",
    "bash",
    "dash",
    "zsh",
    "fish",
    "python",
    "python3",
    "perl",
    "ruby",
    "node",
    "java",
    "mono",
    "wine",
    "gjs",
    "flatpak",
    "run",
    "nice",
    "ionice",
    "setsid",
    "systemd-run",
    "dbus-run-session",
    "gamemoderun",
    "prime-run",
    "sudo",
    "pkexec",
    "xdg-terminal-exec",
    "electron",
];

/// The names a program goes by: its app id, its desktop id, the programs
/// its desktop entry's `Exec=` and `TryExec=` run, `StartupWMClass=`, and its
/// X11 windows' `WM_CLASS`. Lower case.
#[derive(Debug, Default, Clone)]
pub struct Names {
    names: Vec<String>,
    /// `StartupWMClass=`, lower case.
    pub wm_class: Option<String>,
}

/// The last part of a path, lower case.
fn base(word: &str) -> String {
    word.rsplit('/').next().unwrap_or(word).to_lowercase()
}

impl Names {
    /// `entry`: the desktop entry's text, if it has one.
    pub fn new(app_id: &str, desktop_id: Option<&str>, entry: Option<&str>) -> Names {
        let mut n = Names::default();
        n.add(app_id);
        if let Some(d) = desktop_id {
            n.add(d);
        }
        let Some(text) = entry else { return n };
        let mut in_entry = false;
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with('[') {
                in_entry = l == "[Desktop Entry]";
                continue;
            }
            let Some((k, v)) = l.split_once('=').filter(|_| in_entry) else {
                continue;
            };
            match k.trim() {
                "Exec" => {
                    for w in v.split_whitespace() {
                        let w = w.trim_matches(|c| c == '"' || c == '\'');
                        if w.starts_with('%') || w.starts_with('-') || w.contains('=') || w.is_empty() {
                            continue;
                        }
                        let b = base(w);
                        if !LAUNCHERS.contains(&b.as_str()) {
                            n.add(&b);
                        }
                    }
                }
                "TryExec" => {
                    let b = base(v.trim());
                    if !LAUNCHERS.contains(&b.as_str()) {
                        n.add(&b);
                    }
                }
                "StartupWMClass" => {
                    let c = v.trim().to_lowercase();
                    if !c.is_empty() {
                        n.add(&c);
                        n.wm_class = Some(c);
                    }
                }
                _ => {}
            }
        }
        n
    }

    pub fn add(&mut self, name: &str) {
        let name = name.trim().to_lowercase();
        if name.len() >= 2 && !self.names.contains(&name) {
            self.names.push(name);
        }
    }

    /// Whether a word of a process (its `comm`, its program, a word of its
    /// command line) is one of the names: as it is, without its extension
    /// (`steam.sh`, `app.py`), or cut to 15 bytes as `comm` is.
    fn matches(&self, word: &str, comm: bool) -> bool {
        let w = base(word);
        if w.is_empty() {
            return false;
        }
        let stem = |s: &str| s.rsplit_once('.').map_or(s.to_owned(), |(a, _)| a.to_owned());
        let ws = stem(&w);
        self.names
            .iter()
            .any(|n| *n == w || *n == ws || stem(n) == w || (comm && w.len() == 15 && n.starts_with(&w)))
    }

    /// Whether a process looks like the program: its program, a word of its
    /// command line or its `comm` is one of the names, or that is so of an
    /// ancestor (`steamwebhelper` under `steam`), up to the session's own
    /// processes. A client-supplied pid (`_NET_WM_PID`) or one the X server
    /// tells is used only if it does.
    pub fn relates(&self, procs: &dyn Procs, pid: u32, g: &Guard) -> bool {
        let mut at = pid;
        for _ in 0..12 {
            let Some(p) = procs.read(at) else { return false };
            if at <= 1 || at == g.me || p.uid != g.uid || may_signal(procs, &p, g).is_err() {
                return false;
            }
            let words = procs.cmdline(at);
            let looks = self.matches(&p.comm, true)
                || procs.exe(at).is_some_and(|e| self.matches(&e, false))
                || words
                    .iter()
                    .take(4)
                    .filter(|w| !w.starts_with('-'))
                    .any(|w| self.matches(w, false));
            if looks {
                return true;
            }
            match procs.parent(at) {
                Some(up) if up > 1 => at = up,
                _ => return false,
            }
        }
        false
    }
}

// ── the tray ────────────────────────────────────────────────────────────

/// A tray item as the StatusNotifierWatcher lists it: the pid owning its
/// bus name and its `Id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub pid: u32,
    pub id: String,
}

/// The tray items that are the program's: by pid (one of its windows'),
/// else by the item's `Id` against its app id or desktop id.
pub fn tray_pids(items: &[TrayItem], window_pids: &[u32], app_id: &str, desktop_id: Option<&str>) -> Vec<u32> {
    let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
    let mut out: Vec<u32> = Vec::new();
    for it in items {
        let mine = window_pids.contains(&it.pid)
            || same(&it.id, app_id)
            || desktop_id.is_some_and(|d| same(&it.id, d) || same(&it.id, d.rsplit('.').next().unwrap_or(d)));
        if mine && it.pid > 0 && !out.contains(&it.pid) {
            out.push(it.pid);
        }
    }
    out
}

/// The tray's items on the session bus: `RegisteredStatusNotifierItems` of
/// `org.kde.StatusNotifierWatcher`, each item's bus name's pid and `Id`.
/// (The shell's tray is StatusNotifierItem only: there are no XEmbed icons
/// on Wayland, and xwayland-satellite offers X11 programs no tray.)
pub fn tray_items() -> Vec<TrayItem> {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        return Vec::new();
    };
    let watcher = zbus::blocking::Proxy::new(
        &conn,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    );
    let Ok(watcher) = watcher else { return Vec::new() };
    let names: Vec<String> = watcher
        .get_property("RegisteredStatusNotifierItems")
        .unwrap_or_default();
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(&conn) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in names {
        // "BUS_NAME/PATH" or a bus name alone (the path is then the usual one).
        let (service, path) = match entry.find('/') {
            Some(i) => (entry[..i].to_owned(), entry[i..].to_owned()),
            None => (entry.clone(), "/StatusNotifierItem".to_owned()),
        };
        let Ok(name) = zbus::names::BusName::try_from(service.as_str()) else {
            continue;
        };
        let Ok(pid) = bus.get_connection_unix_process_id(name) else {
            continue;
        };
        let id: String =
            zbus::blocking::Proxy::new(&conn, service.as_str(), path.as_str(), "org.kde.StatusNotifierItem")
                .ok()
                .and_then(|p| p.get_property("Id").ok())
                .unwrap_or_default();
        out.push(TrayItem { pid, id });
    }
    out
}

// ── the plan ────────────────────────────────────────────────────────────

/// What was found of the program before its windows were asked to close.
#[derive(Debug, Default)]
pub struct Facts {
    pub app: String,
    pub desktop: Option<String>,
    pub names: Names,
    /// Each of its windows' pids as limen says (none: a sandboxed client).
    pub window_pids: Vec<Option<u32>>,
    /// Its X11 windows (`x11::mine`), each with its client's pid if known.
    pub x11: Vec<XWindow>,
    /// The tray items' owners that are its (`tray_pids`), and those that are not.
    pub tray: Vec<u32>,
    pub other_tray: Vec<u32>,
    /// The clients of other programs' windows (Wayland and X11).
    pub others: Vec<u32>,
    /// Every Flatpak instance running.
    pub flatpak: Vec<Instance>,
}

/// Where the rest of the program is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// A session of its own with no terminal (the dock and the launcher
    /// start programs with `setsid -f`): every process in it.
    Session(u32),
    /// A process and its descendants in its session (a program started from
    /// a terminal, or with the session).
    Tree(Proc),
    /// A Flatpak instance: everything under its sandbox's init.
    Flatpak { init: Proc, app: String },
}

#[derive(Debug, Default)]
pub struct Plan {
    /// SIGTERM first: the program's own processes.
    pub first: Vec<Proc>,
    pub scopes: Vec<Scope>,
    /// Every process of the program found now (the ones that outlive their
    /// parent are found again by this).
    pub recorded: Vec<Proc>,
    /// Kept out: other programs' (with windows or tray items of their own),
    /// their descendants and ancestors inside the program.
    pub spared: Vec<Proc>,
    /// What was not done and why, for the log.
    pub notes: Vec<String>,
}

/// Whether a session is a program's own: not the supervisor's, with no
/// terminal, its leader (if it is there) the same user's, and none of the
/// supervisor's ancestors or the session's parts in it.
fn own_session(t: &Table, seed: u32, g: &Guard, mine: &HashSet<u32>) -> Option<u32> {
    let st = t.stat(seed)?;
    let my_sid = t.stat(g.me).map(|s| s.sid);
    if st.sid <= 1 || Some(st.sid) == my_sid || st.tty != 0 {
        return None;
    }
    if t.proc(st.sid).is_some_and(|l| l.uid != g.uid) {
        return None;
    }
    let members = t.session(st.sid);
    let foreign = members.iter().any(|pid| {
        mine.contains(pid)
            || g.session == Some(*pid)
            || t.proc(*pid).is_some_and(|p| {
                p.uid != g.uid || SESSION_PARTS.contains(&p.comm.as_str()) || X11_BRIDGE.contains(&p.comm.as_str())
            })
    });
    (!foreign).then_some(st.sid)
}

impl Plan {
    /// Works out the plan from what was found.
    pub fn make(f: &Facts, procs: &dyn Procs, g: &Guard) -> Plan {
        let t = Table::read(procs);
        let mut plan = Plan::default();
        let named =
            |s: &str| s.eq_ignore_ascii_case(&f.app) || f.desktop.as_deref().is_some_and(|d| s.eq_ignore_ascii_case(d));
        // The supervisor, its ancestors and descendants: never.
        let mut mine: HashSet<u32> = t.ancestors(g.me).into_iter().collect();
        mine.insert(g.me);
        mine.extend(t.descendants(g.me));

        // The program's own processes.
        let mut seeds: Vec<u32> = Vec::new();
        let push = |pid: u32, seeds: &mut Vec<u32>| {
            if !seeds.contains(&pid) {
                seeds.push(pid);
            }
        };
        for pid in f.window_pids.iter().flatten() {
            match t.proc(*pid) {
                Some(p) if X11_BRIDGE.contains(&p.comm.as_str()) => {}
                Some(_) => push(*pid, &mut seeds),
                None => {}
            }
        }
        for w in &f.x11 {
            match w.pid {
                None => plan.notes.push(format!(
                    "X11 window \"{}\": the X server tells no client pid (no X-Resource, no _NET_WM_PID): it was only closed",
                    w.title
                )),
                Some(pid) if f.names.relates(procs, pid, g) => push(pid, &mut seeds),
                Some(pid) => plan.notes.push(format!(
                    "X11 window \"{}\": pid {pid} ({}, by {}) does not look like {}: left alone",
                    w.title,
                    t.proc(pid).map_or("gone", |p| p.comm.as_str()),
                    w.how,
                    f.app
                )),
            }
        }
        for pid in &f.tray {
            push(*pid, &mut seeds);
        }
        // What may not be signalled is said, and not followed further.
        seeds.retain(|pid| match t.proc(*pid) {
            Some(p) => match may_signal(procs, p, g) {
                Ok(()) if !mine.contains(pid) => true,
                Ok(()) => false,
                Err(why) => {
                    plan.notes.push(why);
                    false
                }
            },
            None => false,
        });

        // Flatpak instances: one with a seed inside, or, when a window of the
        // program is a sandbox's, the instance of its app id.
        let sandboxed = f.window_pids.iter().any(Option::is_none);
        let mut in_sandbox: HashSet<u32> = HashSet::new();
        for inst in &f.flatpak {
            let tree = t.descendants(inst.init);
            let holds = seeds.iter().any(|s| tree.contains(s));
            if !holds && !(sandboxed && named(&inst.app)) {
                continue;
            }
            match inst.verify(procs, g.uid) {
                Ok(init) => {
                    for c in t.children.get(&inst.init).into_iter().flatten() {
                        if let Some(p) = t.proc(*c) {
                            plan.first.push(p.clone());
                        }
                    }
                    in_sandbox.extend(tree);
                    plan.scopes.push(Scope::Flatpak {
                        init,
                        app: inst.app.clone(),
                    });
                }
                Err(why) => plan
                    .notes
                    .push(format!("Flatpak instance {} ({}): {why}", inst.id, inst.app)),
            }
        }
        if sandboxed && !plan.scopes.iter().any(|s| matches!(s, Scope::Flatpak { .. })) {
            plan.notes.push(format!(
                "a window of {} is a sandbox's, and no Flatpak instance of it was found: it was only closed",
                f.app
            ));
        }

        // The others: a session of its own, else the process and its descendants.
        for pid in &seeds {
            let Some(p) = t.proc(*pid) else { continue };
            if !plan.first.contains(p) {
                plan.first.push(p.clone());
            }
            if in_sandbox.contains(pid) {
                continue;
            }
            let scope = match own_session(&t, *pid, g, &mine) {
                Some(sid) => Scope::Session(sid),
                None => Scope::Tree(p.clone()),
            };
            if !plan.scopes.contains(&scope) {
                plan.scopes.push(scope);
            }
        }

        // Other programs inside: kept out, with their descendants and their
        // ancestors below the program's own processes.
        let mut core: HashSet<u32> = HashSet::new();
        for p in &plan.first {
            core.insert(p.pid);
            core.extend(t.ancestors(p.pid));
        }
        let mut spared: Vec<u32> = Vec::new();
        for root in f.others.iter().chain(&f.other_tray) {
            match t.proc(*root) {
                Some(p) if !core.contains(root) && !X11_BRIDGE.contains(&p.comm.as_str()) => {}
                _ => continue,
            }
            spared.push(*root);
            spared.extend(t.descendants(*root));
            for up in t.ancestors(*root) {
                if core.contains(&up) {
                    break;
                }
                spared.push(up);
            }
        }
        spared.sort_unstable();
        spared.dedup();
        plan.spared = spared.iter().filter_map(|pid| t.proc(*pid).cloned()).collect();
        plan.recorded = plan.members_in(&t, procs, g, &mine);
        plan
    }

    /// Every process of the program there is now, but the spared and what
    /// `may_signal` refuses.
    pub fn members(&self, procs: &dyn Procs, g: &Guard) -> Vec<Proc> {
        let t = Table::read(procs);
        let mut mine: HashSet<u32> = t.ancestors(g.me).into_iter().collect();
        mine.insert(g.me);
        mine.extend(t.descendants(g.me));
        self.members_in(&t, procs, g, &mine)
    }

    fn members_in(&self, t: &Table, procs: &dyn Procs, g: &Guard, mine: &HashSet<u32>) -> Vec<Proc> {
        let same = |p: &Proc| {
            t.proc(p.pid)
                .is_some_and(|now| now.start == p.start && now.uid == p.uid)
        };
        let mut pids: Vec<u32> = Vec::new();
        for scope in &self.scopes {
            match scope {
                Scope::Session(sid) => pids.extend(t.session(*sid)),
                Scope::Tree(root) if same(root) => {
                    let sid = t.stat(root.pid).map(|s| s.sid);
                    pids.push(root.pid);
                    pids.extend(
                        t.descendants(root.pid)
                            .into_iter()
                            .filter(|d| t.stat(*d).map(|s| s.sid) == sid),
                    );
                }
                Scope::Tree(_) => {}
                Scope::Flatpak { init, .. } if same(init) => pids.extend(t.descendants(init.pid)),
                Scope::Flatpak { .. } => {}
            }
        }
        // Found before and still there, wherever it went (an orphan of a tree).
        for p in &self.recorded {
            if same(p) {
                pids.push(p.pid);
                pids.extend(t.descendants(p.pid));
            }
        }
        let mut spared: HashSet<u32> = HashSet::new();
        for p in self.spared.iter().filter(|p| same(p)) {
            spared.insert(p.pid);
            spared.extend(t.descendants(p.pid));
        }
        pids.sort_unstable();
        pids.dedup();
        pids.into_iter()
            .filter(|pid| !spared.contains(pid) && !mine.contains(pid))
            .filter_map(|pid| t.proc(pid).cloned())
            .filter(|p| p.uid == g.uid && may_signal(procs, p, g).is_ok())
            .collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A stand-in for `/proc`.
    #[derive(Default)]
    pub struct FakeProcs {
        pub procs: HashMap<u32, (Proc, Stat, Vec<String>, Option<String>)>,
        pub ns: HashMap<u32, u64>,
    }

    impl FakeProcs {
        /// A process in its parent's session (`setsid` gives it one of its own).
        pub fn add(&mut self, pid: u32, parent: u32, start: u64, uid: u32, comm: &str) {
            let sid = self.procs.get(&parent).map_or(pid, |(_, s, _, _)| s.sid);
            let tty = self.procs.get(&parent).map_or(0, |(_, s, _, _)| s.tty);
            self.put(pid, parent, sid, tty, start, uid, comm, &[comm]);
        }

        #[allow(clippy::too_many_arguments)]
        pub fn put(
            &mut self,
            pid: u32,
            ppid: u32,
            sid: u32,
            tty: u32,
            start: u64,
            uid: u32,
            comm: &str,
            cmdline: &[&str],
        ) {
            self.procs.insert(
                pid,
                (
                    Proc {
                        pid,
                        start,
                        uid,
                        comm: comm.into(),
                    },
                    Stat { ppid, sid, tty },
                    cmdline.iter().map(|w| (*w).to_owned()).collect(),
                    cmdline.first().map(|w| (*w).to_owned()),
                ),
            );
        }

        pub fn cmd(&mut self, pid: u32, exe: &str, cmdline: &[&str]) {
            let e = self.procs.get_mut(&pid).unwrap();
            e.2 = cmdline.iter().map(|w| (*w).to_owned()).collect();
            e.3 = Some(exe.to_owned());
        }

        pub fn end(&mut self, pid: u32) {
            self.procs.remove(&pid);
        }
    }

    impl Procs for FakeProcs {
        fn read(&self, pid: u32) -> Option<Proc> {
            self.procs.get(&pid).map(|e| e.0.clone())
        }
        fn stat(&self, pid: u32) -> Option<Stat> {
            self.procs.get(&pid).map(|e| e.1)
        }
        fn pids(&self) -> Vec<u32> {
            self.procs.keys().copied().collect()
        }
        fn cmdline(&self, pid: u32) -> Vec<String> {
            self.procs.get(&pid).map(|e| e.2.clone()).unwrap_or_default()
        }
        fn exe(&self, pid: u32) -> Option<String> {
            self.procs.get(&pid).and_then(|e| e.3.clone())
        }
        fn pid_ns(&self, pid: u32) -> Option<u64> {
            self.ns.get(&pid).copied()
        }
    }

    pub const ME: u32 = 200;
    pub const UID: u32 = 1000;

    pub fn guard() -> Guard {
        Guard {
            me: ME,
            uid: UID,
            session: Some(100),
        }
    }

    /// systemd, the session launcher (with a terminal: the session's
    /// tty), limen with the satellite, metator, the shell with a scene host.
    pub fn session() -> FakeProcs {
        let mut f = FakeProcs::default();
        f.put(1, 0, 1, 0, 1, 0, "systemd", &["/sbin/init"]);
        f.put(90, 1, 90, 0, 9, UID, "systemd", &["/usr/lib/systemd/systemd", "--user"]);
        f.put(100, 1, 100, 1025, 10, UID, "victi-session", &["victi-session"]);
        f.add(110, 100, 11, UID, "limen");
        f.add(111, 110, 12, UID, "xwayland-satell");
        f.add(112, 111, 13, UID, "Xwayland");
        f.add(120, 100, 14, UID, "metator");
        f.add(ME, 100, 20, UID, "victi-shell");
        f.add(210, ME, 21, UID, "scaena");
        f
    }

    #[test]
    fn only_the_programs_own_processes_may_be_ended() {
        let mut f = session();
        f.add(300, 100, 30, UID, "telegram");
        f.add(320, 1, 32, 1001, "firefox");
        f.add(330, 1, 33, UID, "bwrap");
        let g = guard();
        let ok = |pid| may_signal(&f, &f.read(pid).unwrap(), &g);
        assert!(ok(300).is_ok());
        assert!(ok(1).is_err(), "never pid 1");
        assert!(ok(100).unwrap_err().contains("launcher"), "never the session");
        assert!(ok(200).is_err(), "never the shell");
        assert!(ok(210).unwrap_err().contains("shell's own"), "never a scene host");
        assert!(
            ok(111).unwrap_err().contains("X11"),
            "the X11 bridge is not the program"
        );
        assert!(ok(112).unwrap_err().contains("X11"));
        assert!(ok(330).unwrap_err().contains("sandbox"), "nor a sandbox's own");
        assert!(ok(110).unwrap_err().contains("part of the session"));
        assert!(ok(320).unwrap_err().contains("another user"), "never another user's");
        // Without VICTI_SESSION_PID the launcher is still the shell's ancestor.
        let g = Guard { session: None, ..g };
        let p = f.read(100).unwrap();
        assert!(may_signal(&f, &p, &g).unwrap_err().contains("part of the session"));
        f.put(100, 1, 100, 0, 10, UID, "my-session", &["my-session"]);
        let p = f.read(100).unwrap();
        assert!(may_signal(&f, &p, &g).unwrap_err().contains("the session's"));
    }

    #[test]
    fn a_pid_given_to_another_process_is_not_the_one_recorded() {
        let mut f = FakeProcs::default();
        f.add(300, 1, 30, UID, "telegram");
        let recorded = f.read(300).unwrap();
        assert!(still_same(&f, &recorded));
        // It ended and the pid came round to another program.
        f.add(300, 1, 99, UID, "bash");
        assert!(!still_same(&f, &recorded));
        // Another user's now.
        f.add(300, 1, 30, 0, "telegram");
        assert!(!still_same(&f, &recorded));
        // Gone, nothing in /proc.
        f.procs.clear();
        assert!(!still_same(&f, &recorded));
    }

    #[test]
    fn proc_is_read_from_its_files() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path().join("4242");
        fs::create_dir_all(&d).unwrap();
        // A command with a space and a parenthesis in it; session 4240, tty 34817.
        fs::write(
            d.join("stat"),
            "4242 (my (odd) prog) S 77 4242 4240 34817 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 123456 1000 10\n",
        )
        .unwrap();
        fs::write(d.join("comm"), "my (odd) prog\n").unwrap();
        fs::write(d.join("cmdline"), b"/usr/bin/prog\0--flag\0a b\0").unwrap();
        let fs_ = ProcFs(root.path().into());
        let p = fs_.read(4242).unwrap();
        assert_eq!((p.pid, p.start, p.comm.as_str()), (4242, 123456, "my (odd) prog"));
        assert_eq!(fs_.parent(4242), Some(77));
        assert_eq!(
            fs_.stat(4242),
            Some(Stat {
                ppid: 77,
                sid: 4240,
                tty: 34817
            })
        );
        assert_eq!(fs_.cmdline(4242), ["/usr/bin/prog", "--flag", "a b"]);
        assert_eq!(fs_.pids(), [4242]);

        assert!(fs_.read(4243).is_none(), "missing /proc entry");
        // A zombie has ended.
        let z = root.path().join("4244");
        fs::create_dir_all(&z).unwrap();
        fs::write(
            z.join("stat"),
            "4244 (gone) Z 77 4244 4240 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 123457 0 0\n",
        )
        .unwrap();
        fs::write(z.join("comm"), "gone\n").unwrap();
        assert!(fs_.read(4244).is_none(), "a zombie");
        // The real one: this test's own process.
        let real = ProcFs::default();
        let me = real.read(std::process::id()).unwrap();
        assert!(still_same(&real, &me));
        assert!(real.pids().contains(&std::process::id()));
        assert!(real.exe(std::process::id()).is_some());
        assert!(real.pid_ns(std::process::id()).is_some());
        assert!(!real.cmdline(std::process::id()).is_empty());
    }

    #[test]
    fn tray_items_are_the_programs_by_pid_or_by_id() {
        let items = [
            TrayItem {
                pid: 300,
                id: "whatever".into(),
            },
            TrayItem {
                pid: 400,
                id: "Telegram".into(),
            },
            TrayItem {
                pid: 500,
                id: "steam".into(),
            },
            TrayItem {
                pid: 600,
                id: "nm-applet".into(),
            },
        ];
        assert_eq!(tray_pids(&items, &[300], "org.telegram.desktop", None), [300]);
        assert_eq!(tray_pids(&items, &[], "telegram", None), [400]);
        assert_eq!(tray_pids(&items, &[], "x", Some("com.valvesoftware.Steam")), [500]);
        assert!(tray_pids(&items, &[], "foot", Some("foot")).is_empty());
        assert!(tray_pids(&items, &[], "", None).is_empty());
    }

    #[test]
    fn names_come_from_the_app_id_and_the_desktop_entry() {
        let n = Names::new(
            "Steam",
            Some("steam"),
            Some(
                "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam %U\nTryExec=steam\nStartupWMClass=Steam\n\
                 [Desktop Action x]\nExec=other-program\n",
            ),
        );
        assert_eq!(n.names, ["steam"]);
        assert_eq!(n.wm_class.as_deref(), Some("steam"));
        let n = Names::new(
            "victi-dock-x11",
            Some("victi-dock-x11"),
            Some("[Desktop Entry]\nExec=env GDK_BACKEND=x11 /usr/bin/python3 /t/dock_app.py victi-dock-x11 --tray\n"),
        );
        assert_eq!(
            n.names,
            ["victi-dock-x11", "dock_app.py"],
            "the launchers and settings are not names"
        );
        assert!(n.matches("/t/dock_app.py", false));
        assert!(n.matches("dock_app", false), "without the extension either side");
        assert!(!n.matches("python3", false));
        let n = Names::new(
            "org.telegram.desktop",
            Some("org.telegram.desktop"),
            Some("[Desktop Entry]\nExec=Telegram -- %u\n"),
        );
        assert!(n.matches("/opt/telegram/Telegram", false));
        // comm is cut to 15 bytes.
        let n = Names::new("a-program-with-a-long-name", None, None);
        assert!(n.matches("a-program-with-", true));
        assert!(!n.matches("a-program-with-", false));
        // A script's stem.
        let n = Names::new("steam", None, None);
        assert!(n.matches("/home/u/.local/share/Steam/steam.sh", false));
        assert!(!n.matches("steamwebhelper", true));
    }

    /// Steam as it runs: a script in a session of its own (the dock's
    /// `setsid -f`), the client, its web helper drawing the X11 window, a game
    /// with windows of its own under the client.
    fn steam(f: &mut FakeProcs) {
        f.put(1000, 90, 1000, 0, 100, UID, "steam", &["/bin/sh", "/usr/bin/steam"]);
        f.cmd(1000, "/usr/bin/bash", &["/bin/sh", "/usr/bin/steam"]);
        f.add(1001, 1000, 101, UID, "steam.sh");
        f.cmd(
            1001,
            "/usr/bin/bash",
            &["/bin/bash", "/home/u/.local/share/Steam/steam.sh"],
        );
        f.add(1002, 1001, 102, UID, "steam");
        f.cmd(
            1002,
            "/home/u/.local/share/Steam/ubuntu12_32/steam",
            &["/home/u/.local/share/Steam/ubuntu12_32/steam"],
        );
        f.add(1003, 1002, 103, UID, "steamwebhelper");
        f.cmd(
            1003,
            "/home/u/.local/share/Steam/ubuntu12_64/steamwebhelper",
            &["./steamwebhelper", "-lang=en"],
        );
        f.add(1004, 1003, 104, UID, "steamwebhelper");
        f.cmd(
            1004,
            "/home/u/.local/share/Steam/ubuntu12_64/steamwebhelper",
            &["./steamwebhelper", "--type=gpu"],
        );
        // The game: reaper, pressure-vessel, the game itself.
        f.add(1010, 1002, 110, UID, "reaper");
        f.add(1011, 1010, 111, UID, "srt-bwrap");
        f.add(1012, 1011, 112, UID, "factorio");
    }

    fn steam_facts() -> Facts {
        let names = Names::new(
            "steam",
            Some("steam"),
            Some("[Desktop Entry]\nExec=/usr/bin/steam %U\nStartupWMClass=steam\n"),
        );
        Facts {
            app: "steam".into(),
            desktop: Some("steam".into()),
            names,
            window_pids: vec![Some(111)],
            x11: vec![XWindow {
                id: 0x400001,
                class: "steam".into(),
                instance: "steamwebhelper".into(),
                title: "Steam".into(),
                pid: Some(1003),
                how: crate::x11::How::XRes,
            }],
            tray: vec![1002],
            others: vec![1012, 111, 400],
            ..Facts::default()
        }
    }

    #[test]
    fn an_x11_program_started_from_the_dock_is_its_whole_session_but_another_programs_windows() {
        let mut f = session();
        steam(&mut f);
        f.add(400, 90, 40, UID, "foot");
        let plan = Plan::make(&steam_facts(), &f, &guard());
        let pids = |v: &[Proc]| v.iter().map(|p| p.pid).collect::<Vec<_>>();
        // The web helper (the X11 window's client) and the client (the tray's), first.
        assert_eq!(pids(&plan.first), [1003, 1002], "{plan:?}");
        assert_eq!(plan.scopes, [Scope::Session(1000)]);
        // Everything of Steam, but the game, its reaper and its sandbox.
        assert_eq!(pids(&plan.recorded), [1000, 1001, 1002, 1003, 1004]);
        assert_eq!(pids(&plan.spared), [400, 1010, 1011, 1012]);
        // The satellite is not signalled, nor said to be (it is the bridge).
        assert!(plan.notes.is_empty(), "{:?}", plan.notes);
        // The client ended; its orphans are found again.
        f.end(1002);
        f.end(1003);
        f.procs.get_mut(&1004).unwrap().1.ppid = 90;
        assert_eq!(pids(&plan.members(&f, &guard())), [1000, 1001, 1004]);
        // A pid that came round to another program is not the recorded one.
        f.put(1001, 90, 5000, 0, 999, UID, "bash", &["bash"]);
        assert_eq!(pids(&plan.members(&f, &guard())), [1000, 1004]);
    }

    #[test]
    fn an_x11_client_pid_is_used_only_if_it_looks_like_the_program() {
        let mut f = session();
        steam(&mut f);
        // A pid that lies: some other process of the user's.
        f.put(700, 90, 700, 0, 70, UID, "keepassxc", &["keepassxc"]);
        let mut facts = steam_facts();
        facts.tray.clear();
        facts.x11[0].pid = Some(700);
        facts.x11[0].how = crate::x11::How::NetWmPid;
        let plan = Plan::make(&facts, &f, &guard());
        assert!(plan.first.is_empty() && plan.scopes.is_empty(), "{plan:?}");
        assert!(plan.notes[0].contains("does not look like steam"), "{:?}", plan.notes);
        assert!(plan.notes[0].contains("_NET_WM_PID"), "{:?}", plan.notes);
        // The web helper does, by its ancestor.
        assert!(facts.names.relates(&f, 1004, &guard()));
        assert!(!facts.names.relates(&f, 700, &guard()));
        // The shell, the satellite, the session: never, whatever their names.
        let mut n = Names::default();
        n.add("victi-shell");
        n.add("xwayland-satellite");
        assert!(!n.relates(&f, ME, &guard()));
        assert!(!n.relates(&f, 111, &guard()));
        // No pid known: only closed, said so.
        facts.x11[0].pid = None;
        let plan = Plan::make(&facts, &f, &guard());
        assert!(
            plan.first.is_empty() && plan.notes[0].contains("only closed"),
            "{plan:?}"
        );
    }

    #[test]
    fn a_program_started_from_a_terminal_is_its_tree_not_the_terminals_session() {
        let mut f = session();
        f.put(400, 90, 400, 0, 40, UID, "foot", &["foot"]);
        f.put(401, 400, 401, 34816, 41, UID, "bash", &["bash"]);
        f.add(402, 401, 42, UID, "telegram");
        f.add(403, 402, 43, UID, "telegram-helper");
        f.add(404, 401, 44, UID, "vim");
        let facts = Facts {
            app: "org.telegram.desktop".into(),
            window_pids: vec![Some(402)],
            others: vec![400],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        assert_eq!(plan.scopes, [Scope::Tree(f.read(402).unwrap())]);
        let pids: Vec<u32> = plan.recorded.iter().map(|p| p.pid).collect();
        assert_eq!(pids, [402, 403], "not the shell, not vim, not the terminal");
    }

    #[test]
    fn a_program_in_the_shells_own_session_is_its_tree() {
        // Started with the session (no setsid): the session is the shell's.
        let mut f = session();
        f.add(500, 100, 50, UID, "nm-applet");
        f.add(501, 500, 51, UID, "helper");
        f.add(502, 100, 52, UID, "other");
        let facts = Facts {
            app: "nm-applet".into(),
            window_pids: vec![Some(500)],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        let pids: Vec<u32> = plan.recorded.iter().map(|p| p.pid).collect();
        assert_eq!(pids, [500, 501]);
        // A pid limen gives that is the shell's own, or the session's: nothing.
        let facts = Facts {
            app: "x".into(),
            window_pids: vec![Some(210), Some(100)],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        assert!(plan.first.is_empty() && plan.recorded.is_empty(), "{plan:?}");
    }

    #[test]
    fn a_session_with_the_session_parts_in_it_is_not_a_programs() {
        let mut f = session();
        // A session leader of its own that limen happens to be in.
        f.put(600, 90, 600, 0, 60, UID, "launcher", &["launcher"]);
        f.add(601, 600, 61, UID, "app");
        f.add(602, 600, 62, UID, "limen");
        let facts = Facts {
            app: "app".into(),
            window_pids: vec![Some(601)],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        assert_eq!(plan.scopes, [Scope::Tree(f.read(601).unwrap())]);
    }

    #[test]
    fn a_tray_item_of_another_program_in_the_session_is_spared() {
        let mut f = session();
        f.put(800, 90, 800, 0, 80, UID, "nautilus", &["nautilus"]);
        f.add(801, 800, 81, UID, "gedit");
        f.add(802, 800, 82, UID, "syncthing-tray");
        let facts = Facts {
            app: "org.gnome.Nautilus".into(),
            window_pids: vec![Some(800)],
            others: vec![801],
            other_tray: vec![802],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        let pids: Vec<u32> = plan.recorded.iter().map(|p| p.pid).collect();
        assert_eq!(pids, [800]);
    }
}
