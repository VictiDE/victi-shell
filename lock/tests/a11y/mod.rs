//! An assistive technology's side of the end-to-end tests of victi-lock
//! and victi-greeter (the greeter's includes this file): a private session
//! bus with AT-SPI on it, and `atspi.py` reading what a program tells it.
//! Tests that use it are skipped where `dbus-daemon`, `at-spi-bus-launcher`
//! or python3 with GObject's Atspi are missing.

#![allow(dead_code)]

use std::{
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// What a test says when it cannot run here.
pub const SKIPPED: &str = "skipped: no dbus-daemon, at-spi-bus-launcher or python3 with Atspi here";

/// A private session bus with AT-SPI's bus launcher on it and assistive
/// technologies turned on: never the user's buses (as scaena's
/// tests/embed_limen.rs makes them).
pub struct Buses {
    pub address: String,
    groups: Vec<Child>,
}

impl Buses {
    pub fn start(runtime: &Path) -> Option<Buses> {
        let atspi = Command::new("python3")
            .args(["-I", "-c", "import gi; gi.require_version('Atspi', '2.0')"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|st| st.success());
        let launcher = ["/usr/lib/at-spi-bus-launcher", "/usr/libexec/at-spi-bus-launcher"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file())
            .filter(|_| atspi)?;
        let quiet = |c: &mut Command| {
            c.env("XDG_RUNTIME_DIR", runtime)
                .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("DISPLAY");
            c.process_group(0);
        };
        let socket = runtime.join("session-bus");
        let mut c = Command::new("dbus-daemon");
        c.args(["--session", "--nofork", "--print-address=1"])
            .arg(format!("--address=unix:path={}", socket.display()))
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        quiet(&mut c);
        let mut daemon = c.spawn().ok()?;
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut line)
            .ok()?;
        let address = line.trim().to_owned();
        let mut buses = Buses {
            address: address.clone(),
            groups: vec![daemon],
        };
        let mut c = Command::new(launcher);
        c.arg("--launch-immediately")
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        quiet(&mut c);
        buses.groups.push(c.spawn().ok()?);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !buses
            .gdbus(&[
                "--dest",
                "org.freedesktop.DBus",
                "--object-path",
                "/org/freedesktop/DBus",
                "--method",
                "org.freedesktop.DBus.NameHasOwner",
                "org.a11y.Bus",
            ])
            .contains("true")
        {
            if Instant::now() > deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        buses.gdbus(&[
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
            "--method",
            "org.freedesktop.DBus.Properties.Set",
            "org.a11y.Status",
            "IsEnabled",
            "<true>",
        ]);
        Some(buses)
    }

    fn gdbus(&self, args: &[&str]) -> String {
        Command::new("gdbus")
            .args(["call", "--address", &self.address])
            .args(args)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    }

    /// `atspi.py` with these arguments, on these buses: JSON lines.
    pub fn lines(&self, runtime: &Path, args: &[&str]) -> Vec<serde_json::Value> {
        let out = Command::new("python3")
            .args(["-I", "-c", include_str!("atspi.py")])
            .args(args)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("XDG_RUNTIME_DIR", runtime)
            .env_remove("AT_SPI_BUS_ADDRESS")
            // No GVFS daemons started on the private bus for the client.
            .env("GIO_USE_VFS", "local")
            .env("GVFS_DISABLE_FUSE", "1")
            .stderr(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// The windows of an application on the bus.
    pub fn windows(&self, runtime: &Path, app: &str) -> Vec<String> {
        self.lines(runtime, &[app, "windows"])
            .iter()
            .filter_map(|w| w["name"].as_str().map(str::to_owned))
            .collect()
    }

    /// The nodes of a window, read until `ready` holds (or 15 s went by).
    pub fn tree_until(
        &self,
        runtime: &Path,
        window: &str,
        ready: impl Fn(&[serde_json::Value]) -> bool,
    ) -> Vec<serde_json::Value> {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let nodes = self.lines(runtime, &[window, "tree"]);
            if ready(&nodes) || Instant::now() > deadline {
                return nodes;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

impl Drop for Buses {
    /// Each started in a process group of its own: the group goes, with
    /// whatever the buses started (the accessibility bus, its registry).
    fn drop(&mut self) {
        for c in self.groups.iter_mut().rev() {
            // SAFETY: a signal to a process group of ours.
            unsafe { kill(-(c.id() as i32), 15) };
            let _ = c.wait();
        }
    }
}

/// A private runtime directory for the buses, apart from the session's.
pub fn bus_dir(name: &str) -> PathBuf {
    let d = PathBuf::from(format!("/tmp/victi-a11y-buses-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
    d
}

/// Removes the buses' directory once whatever they started has let go of it.
pub fn remove_bus_dir(d: &Path) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while std::fs::remove_dir_all(d).is_err() && d.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What a tree says, but the nodes with a digit in them (the clock, the
/// date): what must not change while a password is typed.
pub fn told(nodes: &[serde_json::Value]) -> Vec<String> {
    nodes
        .iter()
        .filter(|n| {
            let words = format!("{}{}", n["name"], n["text"]);
            !words.chars().any(|c| c.is_ascii_digit())
        })
        .map(|n| n.to_string())
        .collect()
}
