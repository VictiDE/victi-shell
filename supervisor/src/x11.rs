//! Whose X11 windows are: every X11 window reaches limen as a toplevel of
//! xwayland-satellite, so metator's pid for it is the satellite's. The X
//! server knows better: the X-Resource extension's `QueryClientIds` with
//! `LocalClientPID` gives the pid of the client that made the window (the
//! server's own `SO_PEERCRED` of that client's connection, so a program
//! cannot lie about it); a server without it leaves the window's
//! `_NET_WM_PID`, which the program writes itself, and is taken only when
//! `WM_CLIENT_MACHINE` is this machine. Either way `quit` uses a pid only if
//! the process looks like the program.
//!
//! The windows are the root window's children with a `WM_CLASS` or a title
//! (the satellite does not reparent). xwayland-satellite makes the Wayland
//! app id of an X11 window from its `WM_CLASS`, so a program's windows are
//! found by their class or instance name against the app id, and against the
//! desktop entry's `StartupWMClass`.

use std::fmt;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::res::{self, ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};

/// How a window's client pid was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The X-Resource extension: the server's word.
    XRes,
    /// The window's `_NET_WM_PID`: the program's.
    NetWmPid,
    Unknown,
}

impl fmt::Display for How {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            How::XRes => "X-Resource",
            How::NetWmPid => "_NET_WM_PID",
            How::Unknown => "nothing",
        })
    }
}

/// An X11 window and its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XWindow {
    pub id: u32,
    /// `WM_CLASS`: the class (the second string) and the instance (the first).
    pub class: String,
    pub instance: String,
    /// `_NET_WM_NAME`, else `WM_NAME`.
    pub title: String,
    pub pid: Option<u32>,
    pub how: How,
}

impl XWindow {
    /// Whether it is a window of the program with this app id (and
    /// `StartupWMClass`, lower case); one with no `WM_CLASS` by its title
    /// against the titles metator says the program's windows have.
    pub fn is_of(&self, app_id: &str, wm_class: Option<&str>, titles: &[String]) -> bool {
        let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
        if self.class.is_empty() && self.instance.is_empty() {
            return !self.title.is_empty() && titles.contains(&self.title);
        }
        same(&self.class, app_id)
            || same(&self.instance, app_id)
            || wm_class.is_some_and(|c| same(&self.class, c) || same(&self.instance, c))
    }
}

/// What an X server says of its windows (the real one, or a stand-in).
pub trait XServer {
    /// The top-level windows: (window, WM_CLASS instance, class, title).
    fn toplevels(&self) -> Vec<(Window, String, String, String)>;
    /// The pid of the client that made the window, by the X-Resource extension.
    fn xres_pid(&self, window: Window) -> Option<u32>;
    /// `_NET_WM_PID` and `WM_CLIENT_MACHINE`.
    fn net_wm_pid(&self, window: Window) -> Option<(u32, String)>;
}

/// The windows with their clients' pids: X-Resource first, `_NET_WM_PID`
/// when the server cannot tell and the window says it is of this machine.
pub fn windows(x: &dyn XServer, hostname: &str) -> Vec<XWindow> {
    x.toplevels()
        .into_iter()
        .map(|(id, instance, class, title)| {
            let (pid, how) = match x.xres_pid(id) {
                Some(pid) => (Some(pid), How::XRes),
                None => match x.net_wm_pid(id) {
                    Some((pid, machine)) if pid > 0 && (machine.is_empty() || machine == hostname) => {
                        (Some(pid), How::NetWmPid)
                    }
                    _ => (None, How::Unknown),
                },
            };
            XWindow {
                id,
                class,
                instance,
                title,
                pid,
                how,
            }
        })
        .collect()
}

/// This machine's name, as `WM_CLIENT_MACHINE` says it.
pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is writable for its length; gethostname writes at
    // most that and a terminating zero when it fits.
    let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if r != 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// The session's X display (`DISPLAY`, which victi-session sets to limen's).
pub struct Display {
    conn: x11rb::rust_connection::RustConnection,
    root: Window,
    xres: bool,
    atoms: [u32; 4],
}

impl Display {
    /// Connects to `DISPLAY`; `Err` without one.
    pub fn open() -> Result<Display, String> {
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            return Err("no DISPLAY".into());
        }
        let (conn, screen) = x11rb::connect(None).map_err(|e| format!("the X display: {e}"))?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .ok_or("the X display has no such screen")?
            .root;
        // X-Resource 1.2 has QueryClientIds.
        let xres = conn
            .extension_information(res::X11_EXTENSION_NAME)
            .ok()
            .flatten()
            .is_some()
            && conn
                .res_query_version(1, 2)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|v| (v.server_major, v.server_minor) >= (1, 2));
        let mut atoms = [0; 4];
        for (i, name) in ["_NET_WM_PID", "_NET_WM_NAME", "UTF8_STRING", "WM_CLIENT_MACHINE"]
            .iter()
            .enumerate()
        {
            atoms[i] = conn
                .intern_atom(false, name.as_bytes())
                .ok()
                .and_then(|c| c.reply().ok())
                .map_or(0, |r| r.atom);
        }
        Ok(Display {
            conn,
            root,
            xres,
            atoms,
        })
    }

    fn property(&self, window: Window, prop: u32, kind: u32) -> Option<Vec<u8>> {
        if prop == 0 {
            return None;
        }
        let r = self
            .conn
            .get_property(false, window, prop, kind, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        (r.format != 0).then_some(r.value)
    }

    fn text(&self, window: Window, prop: u32, kind: u32) -> String {
        self.property(window, prop, kind)
            .map(|v| String::from_utf8_lossy(&v).trim_end_matches('\0').to_owned())
            .unwrap_or_default()
    }
}

impl XServer for Display {
    fn toplevels(&self) -> Vec<(Window, String, String, String)> {
        let Some(tree) = self.conn.query_tree(self.root).ok().and_then(|c| c.reply().ok()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for w in tree.children {
            let class = self
                .property(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())
                .unwrap_or_default();
            let mut parts = class
                .split(|b| *b == 0)
                .map(|p| String::from_utf8_lossy(p).into_owned());
            let instance = parts.next().unwrap_or_default();
            let class = parts.next().unwrap_or_default();
            let mut title = self.text(w, self.atoms[1], self.atoms[2]);
            if title.is_empty() {
                title = self.text(w, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into());
            }
            if instance.is_empty() && class.is_empty() && title.is_empty() {
                continue;
            }
            out.push((w, instance, class, title));
        }
        out
    }

    fn xres_pid(&self, window: Window) -> Option<u32> {
        if !self.xres {
            return None;
        }
        let spec = ClientIdSpec {
            client: window,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let reply = self.conn.res_query_client_ids(&[spec]).ok()?.reply().ok()?;
        reply
            .ids
            .iter()
            .find(|v| u32::from(v.spec.mask) & u32::from(ClientIdMask::LOCAL_CLIENT_PID) != 0)
            .and_then(|v| v.value.first().copied())
            .filter(|p| *p > 0)
    }

    fn net_wm_pid(&self, window: Window) -> Option<(u32, String)> {
        let v = self.property(window, self.atoms[0], AtomEnum::CARDINAL.into())?;
        let pid = u32::from_ne_bytes(v.get(..4)?.try_into().ok()?);
        let machine = self.text(window, self.atoms[3], AtomEnum::ANY.into());
        Some((pid, machine))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeX {
        windows: Vec<(Window, String, String, String)>,
        xres: HashMap<Window, u32>,
        net: HashMap<Window, (u32, String)>,
    }

    impl XServer for FakeX {
        fn toplevels(&self) -> Vec<(Window, String, String, String)> {
            self.windows.clone()
        }
        fn xres_pid(&self, w: Window) -> Option<u32> {
            self.xres.get(&w).copied()
        }
        fn net_wm_pid(&self, w: Window) -> Option<(u32, String)> {
            self.net.get(&w).cloned()
        }
    }

    fn w(id: Window, instance: &str, class: &str, title: &str) -> (Window, String, String, String) {
        (id, instance.into(), class.into(), title.into())
    }

    #[test]
    fn the_server_is_believed_before_the_window() {
        let mut x = FakeX {
            windows: vec![
                w(1, "steamwebhelper", "steam", "Steam"),
                w(2, "xterm", "XTerm", "xterm"),
                w(3, "", "", "a window with no class"),
                w(4, "remote", "Remote", "from elsewhere"),
                w(5, "nothing", "Nothing", "no pid at all"),
            ],
            ..FakeX::default()
        };
        // The web helper says it is pid 1 (a lie); the server knows it is 4242.
        x.xres.insert(1, 4242);
        x.net.insert(1, (1, "here".into()));
        // No X-Resource for these: their own word, if of this machine.
        x.net.insert(2, (5000, "here".into()));
        x.net.insert(3, (5001, String::new()));
        x.net.insert(4, (5002, "elsewhere".into()));
        let got = windows(&x, "here");
        let pids: Vec<(Option<u32>, How)> = got.iter().map(|w| (w.pid, w.how)).collect();
        assert_eq!(
            pids,
            [
                (Some(4242), How::XRes),
                (Some(5000), How::NetWmPid),
                (Some(5001), How::NetWmPid),
                (None, How::Unknown),
                (None, How::Unknown),
            ]
        );
        assert_eq!(
            (got[0].class.as_str(), got[0].instance.as_str()),
            ("steam", "steamwebhelper")
        );
    }

    #[test]
    fn a_programs_x11_windows_are_found_by_their_class() {
        let x = |instance: &str, class: &str, title: &str| XWindow {
            id: 1,
            class: class.into(),
            instance: instance.into(),
            title: title.into(),
            pid: None,
            how: How::Unknown,
        };
        let titles = ["Some title".to_owned()];
        assert!(x("steamwebhelper", "steam", "Steam").is_of("steam", None, &titles));
        assert!(x("victi-dock-x11", "Victi-dock-x11", "t").is_of("Victi-dock-x11", None, &titles));
        assert!(x("victi-dock-x11", "Victi-dock-x11", "t").is_of("victi-dock-x11", None, &titles));
        assert!(x("telegram-desktop", "TelegramDesktop", "t").is_of(
            "org.telegram.desktop",
            Some("telegramdesktop"),
            &titles
        ));
        assert!(
            !x("xterm", "XTerm", "Some title").is_of("steam", None, &titles),
            "a title is not enough with a class"
        );
        assert!(
            x("", "", "Some title").is_of("whatever", None, &titles),
            "with no class, the title"
        );
        assert!(!x("", "", "Other").is_of("whatever", None, &titles));
        assert!(!x("", "", "").is_of("", None, &[String::new()]));
    }

    #[test]
    fn this_machine_has_a_name() {
        assert!(!hostname().is_empty());
    }

    /// Against a real X server, when the test is given one (`DISPLAY`; the
    /// e2e's limen with xwayland-satellite, say): a window of this test's own
    /// that says it is pid 1 is still found to be this process's.
    #[test]
    fn a_real_server_tells_the_real_client() {
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            eprintln!("skipped: no DISPLAY to test against");
            return;
        }
        use x11rb::protocol::xproto::{CreateWindowAux, PropMode, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let win = conn.generate_id().unwrap();
        conn.create_window(
            0,
            win,
            root,
            0,
            0,
            64,
            64,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"victi-xres-test\0VictiXresTest\0",
        )
        .unwrap();
        let pid_atom = conn.intern_atom(false, b"_NET_WM_PID").unwrap().reply().unwrap().atom;
        conn.change_property32(PropMode::REPLACE, win, pid_atom, AtomEnum::CARDINAL, &[1])
            .unwrap();
        conn.flush().unwrap();
        conn.sync().unwrap();
        let d = Display::open().unwrap();
        let found = windows(&d, &hostname());
        let mine = found
            .iter()
            .find(|w| w.id == win)
            .unwrap_or_else(|| panic!("the test's window among {found:?}"));
        assert_eq!(
            (mine.instance.as_str(), mine.class.as_str()),
            ("victi-xres-test", "VictiXresTest")
        );
        assert_eq!(mine.pid, Some(std::process::id()), "{mine:?}");
        assert_eq!(mine.how, How::XRes, "the server has X-Resource");
        eprintln!(
            "X-Resource found this process ({}) for window {win:#x}",
            std::process::id()
        );
    }
}
