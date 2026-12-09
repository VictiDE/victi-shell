//! victi-greeter end to end, under a headless limen and a fake greetd
//! (tests/fake_greetd): the list, a wrong password and the right one
//! (`start_session` with the session's command and environment, the greeter
//! exiting 0), a conversation of several messages, another user typed in,
//! the session menu (Wayland and X), the keyboard layouts, the accessibility
//! menu, the power buttons against a fake logind, two monitors, the user
//! remembered; and the whole of `victi-greeter-session` (limen started and
//! ended by it). Everything is done from the keyboard through limen's debug
//! socket, and pictures of each state go to `target/e2e/`.
//!
//!     VICTI_LIMEN=.../limen cargo test --test e2e
//!
//! Without `VICTI_LIMEN` the tests say so and pass. Software Vulkan works
//! (`VK_ICD_FILENAMES=.../lvp_icd.json`).

mod fake_greetd;
#[path = "skip/mod.rs"]
mod skip;

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use fake_greetd::{CODE, COMPOSED, FakeGreetd, PASSWORD};

#[path = "../../lock/tests/a11y/mod.rs"]
mod a11y;
mod faces;

const TIMEOUT: Duration = Duration::from_secs(90);

struct Proc {
    child: Child,
    lines: Arc<Mutex<Vec<String>>>,
    errors: Arc<Mutex<Vec<String>>>,
}

impl Proc {
    fn spawn(mut command: Command) -> Self {
        command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        Self::start(command)
    }

    fn start(mut command: Command) -> Self {
        let mut child = command.spawn().expect("spawning");
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        for (stream, sink) in [
            (Box::new(out) as Box<dyn std::io::Read + Send>, lines.clone()),
            (Box::new(err), errors.clone()),
        ] {
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    sink.lock().unwrap().push(line);
                }
            });
        }
        Self { child, lines, errors }
    }

    fn has(&self, line: &str) -> bool {
        self.lines.lock().unwrap().iter().any(|l| l == line)
    }

    fn count(&self, line: &str) -> usize {
        self.lines.lock().unwrap().iter().filter(|l| *l == line).count()
    }

    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    fn errors(&self) -> Vec<String> {
        self.errors.lock().unwrap().clone()
    }

    fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    fn wait_exit(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(s) = self.exited() {
                return s;
            }
            assert!(
                Instant::now() < deadline,
                "it did not exit: {:?} {:?}",
                self.lines(),
                self.errors()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if self.exited().is_none() {
            // SAFETY: a signal to our own child.
            unsafe { libc_kill(self.child.id() as i32, 15) };
            let deadline = Instant::now() + Duration::from_secs(3);
            while self.exited().is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

fn limen_bin() -> Option<PathBuf> {
    std::env::var_os("VICTI_LIMEN").map(PathBuf::from)
}

/// A 96 × 96 PNG: a warm orange face, so the list can be told to show it.
fn face_png() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, 96, 96);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let mut px = Vec::new();
        for y in 0..96u32 {
            for x in 0..96u32 {
                px.extend_from_slice(&[240, 140 + (x / 8) as u8, 20 + (y / 8) as u8, 255]);
            }
        }
        w.write_image_data(&px).unwrap();
    }
    out
}

fn is_face(p: [u8; 3]) -> bool {
    p[0] > 200 && (120..190).contains(&p[1]) && p[2] < 60
}

/// The dark scheme's danger colour (#ff6b64), loosely.
fn is_danger(p: [u8; 3]) -> bool {
    p[0] > 200 && (70..150).contains(&p[1]) && (60..140).contains(&p[2])
}

fn write_exec(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A test machine: its accounts, sessions, settings and state, in a
/// private directory.
struct World {
    dir: PathBuf,
    greetd: FakeGreetd,
}

impl World {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(format!("/tmp/victi-greeter-e2e-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in [
            "config",
            "state",
            "accounts/icons",
            "accounts/users",
            "bin",
            "wayland-sessions",
            "xsessions",
        ] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(
            dir.join("passwd"),
            "root:x:0:0::/root:/bin/bash\n\
             greeter:x:964:964:greeter:/var/lib/greeter:/usr/bin/nologin\n\
             alice:x:1000:1000:Alice Liddell:/nonexistent/alice:/bin/bash\n\
             bob:x:1001:1001:Bob Builder:/nonexistent/bob:/bin/bash\n\
             carol:x:1002:1002:Carol:/nonexistent/carol:/bin/zsh\n",
        )
        .unwrap();
        std::fs::write(dir.join("login.defs"), "UID_MIN 1000\nUID_MAX 60000\n").unwrap();
        std::fs::write(dir.join("accounts/icons/alice"), face_png()).unwrap();
        write_exec(&dir.join("bin/victi-session"), "#!/bin/sh\nexit 0\n");
        write_exec(&dir.join("bin/startx"), "#!/bin/sh\nexit 0\n");
        std::fs::write(
            dir.join("wayland-sessions/victi.desktop"),
            "[Desktop Entry]\nName=VictiDE\nComment=The VictiDE Wayland desktop\nExec=victi-session\nTryExec=victi-session\nType=Application\nDesktopNames=victi\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("wayland-sessions/plasma.desktop"),
            "[Desktop Entry]\nName=Plasma (Wayland)\nExec=/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland\nDesktopNames=KDE\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("xsessions/i3.desktop"),
            "[Desktop Entry]\nName=i3\nExec=i3\nType=XSession\n",
        )
        .unwrap();
        let greetd = FakeGreetd::start(&dir.join("greetd.sock"));
        Self { dir, greetd }
    }

    fn appearance(&self, toml: &str) {
        std::fs::write(self.dir.join("config/victi.toml"), toml).unwrap();
    }

    /// victi-greeter's arguments for this world.
    fn greeter_args(&self) -> Vec<String> {
        let d = |p: &str| self.dir.join(p).to_string_lossy().into_owned();
        vec![
            "--scene".into(),
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("greeter.scn")
                .to_string_lossy()
                .into_owned(),
            "--config-dir".into(),
            d("config"),
            "--state-dir".into(),
            d("state"),
            "--passwd".into(),
            d("passwd"),
            "--login-defs".into(),
            d("login.defs"),
            "--accounts-dir".into(),
            d("accounts"),
            "--sessions-dir".into(),
            d("wayland-sessions"),
            "--xsessions-dir".into(),
            d("xsessions"),
            "--x11-wrapper".into(),
            format!("{} /usr/bin/env", d("bin/startx")),
            "--linger".into(),
            "300".into(),
            // No machine's login records, and the world's own published wallpapers.
            "--wtmp".into(),
            d("wtmp"),
            "--published-dir".into(),
            d("public"),
        ]
    }

    fn env(&self, command: &mut Command) {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        command
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("GREETD_SOCK", &self.greetd.path)
            .env("PATH", path)
            .env("LANG", "C.UTF-8")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("VICTI_SCENES");
    }

    fn wait_greetd(&self, line: &str) {
        let deadline = Instant::now() + TIMEOUT;
        while !self.greetd.log.lines().iter().any(|l| l == line) {
            assert!(
                Instant::now() < deadline,
                "greetd never heard {line:?}: {:?}",
                self.greetd.log.lines()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_greetd_count(&self, line: &str, n: usize) {
        let deadline = Instant::now() + TIMEOUT;
        while self.greetd.log.count(line) < n {
            assert!(
                Instant::now() < deadline,
                "greetd heard {line:?} fewer than {n} times: {:?}",
                self.greetd.log.lines()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn start_line(&self) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(s) = self.greetd.log.has_start() {
                return s;
            }
            assert!(
                Instant::now() < deadline,
                "no start_session: {:?}",
                self.greetd.log.lines()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Headless limen with its debug socket, in the world's directory.
struct Limen {
    debug: PathBuf,
    socket: PathBuf,
    name: String,
    _proc: Proc,
}

impl Limen {
    fn start(world: &World, name: &str, outputs: &str) -> Option<Self> {
        Self::start_with_keyboard(world, name, outputs, None)
    }

    /// With this keyboard (`[input.keyboard]` of a `limen.toml` of the
    /// world's); without, no configuration at all.
    fn start_with_keyboard(world: &World, name: &str, outputs: &str, keyboard: Option<&str>) -> Option<Self> {
        let Some(bin) = limen_bin() else {
            crate::skip::skipped(format_args!("skipped: set VICTI_LIMEN to limen's binary"));
            return None;
        };
        let socket = world.dir.join("wayland");
        let debug = world.dir.join("debug");
        let mut limen = Command::new(bin);
        limen.args(["--backend", "headless"]);
        match keyboard {
            Some(keyboard) => {
                let config = world.dir.join("limen-config");
                std::fs::create_dir_all(&config).unwrap();
                std::fs::write(
                    config.join("limen.toml"),
                    format!("version = 1\n\n[input.keyboard]\n{keyboard}\n"),
                )
                .unwrap();
                limen.arg("--config-dir").arg(&config);
            }
            None => {
                limen.arg("--no-config");
            }
        }
        limen
            .args(["--outputs", outputs, "--socket"])
            .arg(&socket)
            .arg("--debug-socket")
            .arg(&debug)
            .env("XDG_RUNTIME_DIR", &world.dir)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        let proc = Proc::spawn(limen);
        let deadline = Instant::now() + TIMEOUT;
        while !proc.lines().iter().any(|l| l.starts_with("WAYLAND_DISPLAY=")) {
            assert!(Instant::now() < deadline, "limen did not start: {:?}", proc.errors());
            std::thread::sleep(Duration::from_millis(20));
        }
        Some(Self {
            debug,
            socket,
            name: name.to_owned(),
            _proc: proc,
        })
    }

    fn greeter(&self, world: &World, extra: &[&str]) -> Proc {
        self.greeter_env(world, extra, &[])
    }

    fn greeter_env(&self, world: &World, extra: &[&str], env: &[(&str, &str)]) -> Proc {
        let mut command = Command::new(env!("CARGO_BIN_EXE_victi-greeter"));
        command.args(world.greeter_args()).args(extra);
        world.env(&mut command);
        command.env("WAYLAND_DISPLAY", &self.socket);
        for (k, v) in env {
            command.env(k, v);
        }
        Proc::spawn(command)
    }
}

/// limen's debug socket.
struct Debug<'a> {
    path: &'a Path,
    name: &'a str,
}

impl Debug<'_> {
    fn of(l: &Limen) -> Debug<'_> {
        Debug {
            path: &l.debug,
            name: &l.name,
        }
    }

    fn request(&self, line: &str) -> serde_json::Value {
        let mut stream = UnixStream::connect(self.path).expect("the debug socket");
        writeln!(stream, "{line}").unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        let value: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
        assert_eq!(value["ok"], true, "{line}: {reply}");
        value
    }

    fn state(&self) -> serde_json::Value {
        self.request("state")
    }

    fn wait(&self, what: &str, mut done: impl FnMut(&serde_json::Value) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let state = self.state();
            if done(&state) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {state}");
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Waits until nothing changes on screen for a while.
    fn quiet(&self) {
        let mut frames = -1;
        let mut since = Instant::now();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let state = self.state();
            let now = state["frames"].as_i64().unwrap_or(0);
            if now != frames || state["settled"] != true {
                frames = now;
                since = Instant::now();
            } else if since.elapsed() > Duration::from_millis(700) {
                return;
            }
            assert!(Instant::now() < deadline, "the screen never came to rest");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn key(&self, code: u32) {
        self.request(&format!("key {code} press"));
        self.request(&format!("key {code} release"));
    }

    fn chord(&self, held: u32, code: u32) {
        self.request(&format!("key {held} press"));
        self.key(code);
        self.request(&format!("key {held} release"));
    }

    fn type_text(&self, text: &str) {
        for c in text.chars() {
            self.key(keycode(c));
        }
    }

    /// The greeter's layer surfaces have been drawn.
    fn up(&self) {
        self.wait("the greeter's surfaces", |s| {
            s["layers"]
                .as_array()
                .is_some_and(|l| !l.is_empty() && l.iter().all(|l| l["mapped"] == true))
        });
        self.quiet();
    }

    /// The last frame of an output (the primary one if `output` is None),
    /// saved as `target/e2e/<name>-<label>.png`.
    fn picture_of(&self, label: &str, output: Option<&str>) -> Picture {
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/e2e");
        std::fs::create_dir_all(&out).unwrap();
        let path = out.join(format!("{}-{label}.png", self.name));
        match output {
            Some(o) => self.request(&format!("screenshot {} {o}", path.display())),
            None => self.request(&format!("screenshot {}", path.display())),
        };
        Picture::read(&path)
    }

    fn picture(&self, label: &str) -> Picture {
        self.quiet();
        self.picture_of(label, None)
    }

    /// [`Debug::picture`] until `shows` holds, or `TIMEOUT` (the last picture
    /// then). A picture the scene loads (a wallpaper) is decoded on a thread
    /// of the scene's own and comes in after its first frames: on a busy
    /// machine later than the screen's 700 ms of rest that `quiet` waits for.
    fn picture_until(&self, label: &str, shows: impl Fn(&Picture) -> bool) -> Picture {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let p = self.picture(label);
            if shows(&p) || Instant::now() > deadline {
                return p;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Picture {
    fn read(path: &Path) -> Self {
        let decoder = png::Decoder::new(BufReader::new(std::fs::File::open(path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        buf.truncate(info.buffer_size());
        Self {
            width: info.width,
            height: info.height,
            rgba: buf,
        }
    }

    fn count(&self, f: impl Fn([u8; 3]) -> bool) -> usize {
        self.rgba.chunks(4).filter(|p| f([p[0], p[1], p[2]])).count()
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    /// Pixels in a box that differ sharply from the one to their left: text,
    /// edges, rings (a smooth backdrop has none).
    fn edges(&self, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
        let mut n = 0;
        for y in y0..y1.min(self.height) {
            for x in x0.max(1)..x1.min(self.width) {
                let (a, b) = (self.pixel(x, y), self.pixel(x - 1, y));
                if a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(b))).sum::<u32>() > 60 {
                    n += 1;
                }
            }
        }
        n
    }

    /// Pixels in a box that differ from `back` by more than a little.
    fn busy(&self, x0: u32, y0: u32, x1: u32, y1: u32, back: [u8; 3]) -> usize {
        let mut n = 0;
        for y in y0..y1.min(self.height) {
            for x in x0..x1.min(self.width) {
                let p = self.pixel(x, y);
                if p.iter().zip(back).any(|(a, b)| a.abs_diff(b) > 24) {
                    n += 1;
                }
            }
        }
        n
    }
}

/// Linux key codes of the US layout.
fn keycode(c: char) -> u32 {
    const ROWS: [(&str, u32); 4] = [
        ("1234567890", 2),
        ("qwertyuiop", 16),
        ("asdfghjkl", 30),
        ("zxcvbnm", 44),
    ];
    if c == ' ' {
        return 57;
    }
    for (row, first) in ROWS {
        if let Some(i) = row.find(c) {
            return first + i as u32;
        }
    }
    panic!("no key for {c:?}");
}

const KEY_ENTER: u32 = 28;
const KEY_ESC: u32 = 1;
const KEY_TAB: u32 = 15;
const KEY_UP: u32 = 103;
const KEY_DOWN: u32 = 108;
const KEY_LEFT: u32 = 105;
const KEY_END: u32 = 107;
const KEY_HOME: u32 = 102;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_CAPSLOCK: u32 = 58;
/// The key right of L on a US keyboard: `'`, a dead acute in US international.
const KEY_APOSTROPHE: u32 = 40;

/// limen's keyboard for the composed-text tests: US international (dead
/// keys), then Russian, Caps Lock going from one to the other.
const US_INTL_AND_RU: &str = "layout = \"us,ru\"\nvariant = \"intl,\"\noptions = \"grp:caps_toggle\"";

/// Types [`COMPOSED`] on [`US_INTL_AND_RU`] (from the US layout, ending on
/// the Russian one): c a f, a dead acute and e, space, Caps Lock, q w.
fn type_composed(d: &Debug) {
    d.type_text("caf");
    d.key(KEY_APOSTROPHE);
    d.type_text("e ");
    d.key(KEY_CAPSLOCK);
    d.type_text("qw");
}

fn wait_line(p: &Proc, line: &str) {
    let deadline = Instant::now() + TIMEOUT;
    while !p.has(line) {
        assert!(
            Instant::now() < deadline,
            "victi-greeter never said {line:?}: {:?} (stderr: {:?})",
            p.lines(),
            p.errors()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_count(p: &Proc, line: &str, n: usize) {
    let deadline = Instant::now() + TIMEOUT;
    while p.count(line) < n {
        assert!(
            Instant::now() < deadline,
            "victi-greeter said {line:?} fewer than {n} times: {:?} (stderr: {:?})",
            p.lines(),
            p.errors()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The card's middle on a 1280 × 720 monitor at 11 pt (app.rs card_rect).
const CARD: (u32, u32, u32, u32) = (440, 223, 840, 583);

/// The list, a wrong password (the error shown, greetd's conversation
/// cancelled and begun again), the right one: start_session with VictiDE's
/// command and the session's environment, the greeter exiting 0, and the
/// user and session remembered. Then, started again, the greeter begins
/// with that user at once.
#[test]
fn wrong_then_right_password_starts_victide() {
    let world = World::new("password");
    let Some(limen) = Limen::start(&world, "password", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let mut greeter = limen.greeter(&world, &["--linger", "4000"]);
    wait_line(&greeter, "shown");
    d.up();
    let list = d.picture("1-list");
    assert!(
        list.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500,
        "no card: {:?} {:?}",
        greeter.lines(),
        greeter.errors()
    );
    assert!(list.count(is_face) > 400, "alice's picture is not in the list");
    assert!(
        greeter.lines().iter().any(|l| l == "users 3 sessions 3"),
        "{:?}",
        greeter.lines()
    );
    // Which card painted it (scaena says so on its first frame).
    for l in greeter.lines().iter().filter(|l| l.contains("(Vulkan)")) {
        eprintln!("the greeter paints with: {l}");
    }
    assert!(
        world.greetd.log.lines().is_empty(),
        "nothing goes to greetd before a pick"
    );

    // Alice is first (by name); Enter picks her.
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.picture("2-prompt");
    d.type_text("wrong");
    d.key(KEY_ENTER);
    world.wait_greetd("auth_error");
    world.wait_greetd("cancel");
    world.wait_greetd_count("create alice", 2);
    wait_line(&greeter, "phase failed");
    let wrong = d.picture("3-wrong");
    assert!(wrong.count(is_danger) > 150, "the error is not shown");
    assert!(world.greetd.log.has_start().is_none());

    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    let start = world.start_line();
    wait_line(&greeter, "started");
    // The last frame stays while the compositor goes away.
    d.picture("4-starting");
    assert_eq!(
        start,
        "start victi-session | XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=victi XDG_SESSION_DESKTOP=victi DESKTOP_SESSION=victi"
    );
    wait_line(&greeter, "started");
    let status = greeter.wait_exit();
    assert!(status.success(), "victi-greeter exited with {status}");
    // Nothing typed ever reached the output.
    for line in greeter.lines().iter().chain(&greeter.errors()) {
        assert!(
            !line.contains("correct") && !line.contains("horse") && !line.contains("wrong"),
            "{line}"
        );
    }
    let state = std::fs::read_to_string(world.dir.join("state/state.toml")).unwrap();
    assert!(state.contains("last_user = \"alice\""), "{state}");
    assert!(state.contains("alice = \"victi\""), "{state}");

    // Again: alice is picked at once.
    let mut again = limen.greeter(&world, &[]);
    world.wait_greetd_count("create alice", 3);
    wait_line(&again, "shown");
    d.up();
    d.picture("5-remembered");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    wait_line(&again, "started");
    assert!(again.wait_exit().success());
}

/// The usual way, after the first login: the next start is at once in the
/// prompt of who logged in last, with the session they chose last (Plasma
/// here, chosen once); Escape, or the card's "Other users" button pressed
/// with the pointer, goes back to the list with them selected, and Enter
/// there picks them again.
#[test]
fn the_next_start_is_the_last_login_with_its_session() {
    let world = World::new("again");
    let Some(limen) = Limen::start(&world, "again", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let plasma = "start /usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland | XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=plasma DESKTOP_SESSION=plasma";
    let starts = || -> Vec<String> {
        world
            .greetd
            .log
            .lines()
            .into_iter()
            .filter(|l| l.starts_with("start "))
            .collect()
    };
    let wait_starts = |n: usize| {
        let deadline = Instant::now() + TIMEOUT;
        while starts().len() < n {
            assert!(Instant::now() < deadline, "{:?}", world.greetd.log.lines());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // The first time: carol from the list, Plasma from the bar.
    let mut first = limen.greeter(&world, &[]);
    wait_line(&first, "shown");
    d.up();
    d.key(KEY_DOWN);
    d.key(KEY_DOWN);
    d.key(KEY_ENTER);
    world.wait_greetd("create carol");
    wait_line(&first, "phase prompt");
    d.key(KEY_TAB);
    d.key(KEY_ENTER);
    wait_line(&first, "menu sessions");
    d.key(KEY_DOWN);
    d.key(KEY_ENTER);
    d.key(KEY_ESC);
    wait_line(&first, "focus main");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    wait_starts(1);
    assert_eq!(starts()[0], plasma);
    assert!(first.wait_exit().success());

    // Started again: carol's question at once, Plasma chosen; not a key pressed.
    let mut second = limen.greeter(&world, &[]);
    world.wait_greetd_count("create carol", 2);
    wait_line(&second, "phase prompt");
    d.up();
    let prompt = d.picture("1-straight-to-the-prompt");
    assert!(prompt.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500);
    assert_eq!(second.count("create_session"), 1, "{:?}", second.lines());
    assert!(
        !second.lines().iter().any(|l| l == "phase list"),
        "{:?}",
        second.lines()
    );
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    wait_starts(2);
    assert_eq!(starts()[1], plasma, "the last session was not chosen");
    assert!(second.wait_exit().success());

    // Again, and out to the list: Escape there, then in with Enter (carol
    // is selected); out once more with the pointer on the back button.
    let mut third = limen.greeter(&world, &[]);
    world.wait_greetd_count("create carol", 3);
    wait_line(&third, "phase prompt");
    d.up();
    let cancels = world.greetd.log.count("cancel");
    d.key(KEY_ESC);
    world.wait_greetd_count("cancel", cancels + 1);
    wait_line(&third, "phase list");
    d.picture("2-escape-to-the-list");
    d.key(KEY_ENTER);
    world.wait_greetd_count("create carol", 4);
    wait_count(&third, "phase prompt", 2);
    d.up();
    d.picture("3-the-back-button");
    d.request("pointer 462 247");
    d.request("pointer 463 248");
    d.request("button 272 press");
    d.request("button 272 release");
    world.wait_greetd_count("cancel", cancels + 2);
    wait_count(&third, "phase list", 2);
    d.picture("4-pressed-back-to-the-list");
    d.key(KEY_ENTER);
    world.wait_greetd_count("create carol", 5);
    wait_count(&third, "phase prompt", 3);
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    wait_starts(3);
    assert_eq!(starts()[2], plasma);
    assert!(third.wait_exit().success());
}

/// The first start with nothing remembered (after another display manager):
/// the last login at this machine's screen in the login records (SDDM's
/// on tty7) is picked; remote and later logins of others are not.
#[test]
fn with_nothing_remembered_the_last_login_at_the_screen_is_picked() {
    let world = World::new("wtmp");
    let Some(limen) = Limen::start(&world, "wtmp", "1280x720") else {
        return;
    };
    let record = |kind: i16, line: &str, user: &str, host: &str| {
        let mut r = vec![0u8; 384];
        r[0..2].copy_from_slice(&kind.to_ne_bytes());
        r[8..8 + line.len()].copy_from_slice(line.as_bytes());
        r[44..44 + user.len()].copy_from_slice(user.as_bytes());
        r[76..76 + host.len()].copy_from_slice(host.as_bytes());
        r
    };
    let mut wtmp = Vec::new();
    wtmp.extend(record(7, "tty2", "alice", ""));
    wtmp.extend(record(7, "tty7", "bob", ""));
    wtmp.extend(record(7, "pts/1", "carol", "10.0.0.2"));
    wtmp.extend(record(8, "tty7", "", ""));
    std::fs::write(world.dir.join("wtmp"), wtmp).unwrap();
    let greeter = limen.greeter(&world, &[]);
    world.wait_greetd("create bob");
    wait_line(&greeter, "shown");
    assert!(
        greeter.lines().iter().any(|l| l.starts_with("last login from ")),
        "{:?}",
        greeter.lines()
    );
    assert!(
        !world
            .greetd
            .log
            .lines()
            .iter()
            .any(|l| l == "create carol" || l == "create alice")
    );
    let d = Debug::of(&limen);
    d.up();
    d.picture("1-bob-from-wtmp");
}

/// A warm orange, darkened by the veil over a wallpaper.
fn is_orange_wall(p: [u8; 3]) -> bool {
    p[0] > 120 && (40..120).contains(&p[1]) && p[2] < 40
}

/// The backdrop is the wallpaper the person's session published: erin's
/// picture at the start (she logged in last), the login screen's own
/// backdrop for alice, whose directory is not hers (made by someone else:
/// refused, said, never shown), and erin's again when she is picked.
#[test]
fn the_backdrop_is_the_wallpaper_the_person_published() {
    let world = World::new("wall");
    let Some(limen) = Limen::start(&world, "wall", "1280x720") else {
        return;
    };
    // SAFETY: getuid cannot fail.
    let me = unsafe { libc_getuid() };
    let other = if me == 4242 { 4243 } else { 4242 };
    std::fs::write(
        world.dir.join("passwd"),
        format!("erin:x:{me}:{me}:Erin:/nonexistent/erin:/bin/bash\nalice:x:{other}:{other}:Alice:/nonexistent/alice:/bin/bash\n"),
    )
    .unwrap();
    std::fs::write(world.dir.join("login.defs"), "UID_MIN 0\nUID_MAX 4294967294\n").unwrap();
    std::fs::write(world.dir.join("state/state.toml"), "last_user = \"erin\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    let public = world.dir.join("public");
    std::fs::create_dir(&public).unwrap();
    std::fs::set_permissions(&public, std::fs::Permissions::from_mode(0o1733)).unwrap();
    for (uid, rgb) in [(me, [255u8, 128, 0]), (other, [0, 255, 0])] {
        let dir = public.join(uid.to_string());
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, 64, 36);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&rgb.repeat(64 * 36))
                .unwrap();
        }
        std::fs::write(dir.join("wallpaper.png"), png).unwrap();
        std::fs::write(
            dir.join("wallpaper"),
            "version=1\nkind=picture\nfit=cover\nbackground=#000000\n",
        )
        .unwrap();
    }
    let d = Debug::of(&limen);
    let greeter = limen.greeter(&world, &[]);
    world.wait_greetd("create erin");
    wait_line(&greeter, "wallpaper picture");
    wait_line(&greeter, "shown");
    d.up();
    let erin = d.picture_until("1-erins-wallpaper", |p| is_orange_wall(p.pixel(60, 360)));
    assert!(
        is_orange_wall(erin.pixel(60, 360)),
        "{:?}: the greeter said {:?} (stderr: {:?})",
        erin.pixel(60, 360),
        greeter.lines(),
        greeter.errors()
    );
    assert!(erin.count(is_orange_wall) > 200_000, "{}", erin.count(is_orange_wall));
    // To the list, and alice: her directory is not hers.
    d.key(KEY_ESC);
    wait_line(&greeter, "phase list");
    d.key(KEY_HOME);
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "wallpaper none");
    let alice = d.picture("2-alice-none-of-hers");
    assert!(!is_orange_wall(alice.pixel(60, 360)), "{:?}", alice.pixel(60, 360));
    assert!(
        alice.count(|p| p[1] > 150 && p[0] < 100) < 100,
        "another's picture was shown"
    );
    let errors = greeter.errors();
    assert!(
        errors
            .iter()
            .any(|l| l.contains(&format!("uid {other} is not taken")) && l.contains("not theirs")),
        "{errors:?}"
    );
    assert!(
        !errors
            .iter()
            .chain(&greeter.lines())
            .any(|l| l.contains("alice") || l.contains("erin")),
        "a name in the output"
    );
    // erin again.
    d.key(KEY_ESC);
    wait_count(&greeter, "phase list", 2);
    d.key(KEY_END);
    d.key(KEY_UP);
    d.key(KEY_ENTER);
    world.wait_greetd_count("create erin", 2);
    d.up();
    let again = d.picture_until("3-erin-again", |p| is_orange_wall(p.pixel(60, 360)));
    assert!(is_orange_wall(again.pixel(60, 360)), "{:?}", again.pixel(60, 360));
}

/// bob's PAM says two things before it asks, then asks twice: both
/// messages are shown and acknowledged with no answer, the code is typed
/// in the open, and the login goes through.
#[test]
fn a_conversation_of_several_messages() {
    let world = World::new("multi");
    let Some(limen) = Limen::start(&world, "multi", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let mut greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    d.key(KEY_DOWN);
    d.picture("1-bob-chosen");
    d.key(KEY_ENTER);
    world.wait_greetd("create bob");
    world.wait_greetd_count("ack", 2);
    wait_line(&greeter, "phase prompt");
    d.picture("2-notes");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    world.wait_greetd("secret");
    wait_count(&greeter, "phase prompt", 2);
    d.picture("3-code-asked");
    d.type_text("4242");
    d.picture("4-code-typed");
    d.type_text("42");
    d.key(KEY_ENTER);
    world.wait_greetd(&format!("visible {CODE}"));
    assert_eq!(
        world.greetd.log.count("ack with text"),
        0,
        "an info message was answered"
    );
    let start = world.start_line();
    assert!(start.starts_with("start victi-session |"), "{start}");
    assert!(greeter.wait_exit().success());
}

/// "Other user…": a name typed in (dave, whom PAM does not know: wrong),
/// then Escape back to the list.
#[test]
fn another_user_typed_in() {
    let world = World::new("other");
    let Some(limen) = Limen::start(&world, "other", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    d.key(KEY_END);
    d.key(KEY_ENTER);
    d.picture("1-other");
    d.type_text("dave");
    d.picture("2-name-typed");
    d.key(KEY_ENTER);
    world.wait_greetd("create dave");
    wait_line(&greeter, "phase prompt");
    d.type_text("whatever");
    d.key(KEY_ENTER);
    world.wait_greetd("auth_error");
    world.wait_greetd_count("create dave", 2);
    wait_line(&greeter, "phase failed");
    let wrong = d.picture("3-dave-wrong");
    assert!(wrong.count(is_danger) > 150);
    d.key(KEY_ESC);
    world.wait_greetd_count("cancel", 2);
    d.picture("4-back-to-list");
    assert!(world.greetd.log.has_start().is_none());
}

/// The session menu from the keyboard: Plasma, then an X session through
/// the X wrapper.
#[test]
fn choosing_a_session() {
    let world = World::new("sessions");
    let Some(limen) = Limen::start(&world, "sessions", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let mut greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.key(KEY_TAB);
    d.picture("1-session-focused");
    d.key(KEY_ENTER);
    d.picture("2-session-menu");
    d.key(KEY_DOWN);
    d.key(KEY_ENTER);
    d.key(KEY_ESC);
    d.picture("3-plasma-chosen");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    let start = world.start_line();
    assert_eq!(
        start,
        "start /usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland | XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=plasma DESKTOP_SESSION=plasma"
    );
    assert!(greeter.wait_exit().success());
    let state = std::fs::read_to_string(world.dir.join("state/state.toml")).unwrap();
    assert!(state.contains("alice = \"plasma\""), "{state}");

    // Next time alice gets Plasma; this time an X session.
    let mut again = limen.greeter(&world, &[]);
    world.wait_greetd_count("create alice", 2);
    wait_line(&again, "shown");
    wait_line(&again, "phase prompt");
    d.up();
    d.chord(KEY_LEFTSHIFT, KEY_TAB);
    d.chord(KEY_LEFTSHIFT, KEY_TAB);
    // Shift+Tab from the field goes to the bar's last button (accessibility,
    // without power buttons), then the session.
    d.key(KEY_ENTER);
    wait_line(&again, "menu sessions");
    d.key(KEY_DOWN);
    d.key(KEY_ENTER);
    d.key(KEY_UP);
    wait_line(&again, "focus main");
    d.picture("4-x-chosen");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    let deadline = Instant::now() + TIMEOUT;
    let start = loop {
        let starts: Vec<String> = world
            .greetd
            .log
            .lines()
            .into_iter()
            .filter(|l| l.starts_with("start "))
            .collect();
        if starts.len() == 2 {
            break starts[1].clone();
        }
        assert!(Instant::now() < deadline, "{:?}", world.greetd.log.lines());
        std::thread::sleep(Duration::from_millis(20));
    };
    let startx = world.dir.join("bin/startx");
    assert_eq!(
        start,
        format!(
            "start {} /usr/bin/env i3 | XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=i3 XDG_SESSION_DESKTOP=i3 DESKTOP_SESSION=i3",
            startx.display()
        )
    );
    assert!(again.wait_exit().success());
}

/// The accessibility menu from the keyboard: high contrast on (the
/// backdrop black, at once), large text, remembered for the next start;
/// Caps Lock said.
#[test]
fn accessibility_from_the_keyboard_and_remembered() {
    let world = World::new("access");
    let Some(limen) = Limen::start(&world, "access", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let mut greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    let before = d.picture("0-dark");
    assert_ne!(before.pixel(4, 4), [0, 0, 0]);
    d.key(KEY_TAB);
    d.key(KEY_TAB);
    d.key(KEY_ENTER);
    d.picture("1-access-menu");
    d.key(KEY_ENTER);
    let hc = d.picture("2-high-contrast");
    assert_eq!(hc.pixel(4, 4), [0, 0, 0], "the high-contrast backdrop is not black");
    d.key(KEY_DOWN);
    d.key(KEY_ENTER);
    wait_line(&greeter, "access 1");
    d.key(KEY_ESC);
    d.key(KEY_ESC);
    d.picture("3-large-text");
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.key(KEY_CAPSLOCK);
    d.picture("4-caps-lock");
    d.key(KEY_CAPSLOCK);
    let _ = greeter.child.kill();
    greeter.wait_exit();
    let state = std::fs::read_to_string(world.dir.join("state/state.toml")).unwrap();
    assert!(
        state.contains("high_contrast = true") && state.contains("large_text = true"),
        "{state}"
    );
    // Remembered: the next start is in high contrast with a bigger card.
    let again = limen.greeter(&world, &[]);
    wait_line(&again, "shown");
    d.up();
    let next = d.picture("5-remembered");
    assert_eq!(next.pixel(4, 4), [0, 0, 0]);
    // The card at 17 pt is 400 * 17 / 11 = 618 wide: its edge is there.
    let x = (1280 - 618) / 2;
    assert!(
        next.busy(x - 2, 300, x + 3, 400, [0, 0, 0]) > 50,
        "no card edge where a 17 pt card has one"
    );
}

fn dbus_tools() -> bool {
    let ok = |c: &mut Command| {
        c.stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    ok(Command::new("dbus-daemon").arg("--version")) && ok(Command::new("python3").args(["-c", "import dbus, gi"]))
}

/// Suspend, restart and power off, against a fake logind on a private bus:
/// the buttons logind allows, a confirmation first, the call with
/// `interactive` false.
#[test]
fn power_off_asks_first() {
    if !dbus_tools() {
        crate::skip::skipped(format_args!("skipped: needs dbus-daemon and python3 with dbus and gi"));
        return;
    }
    let world = World::new("power");
    let Some(limen) = Limen::start(&world, "power", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let address = format!("unix:path={}/system-bus", world.dir.display());
    let mut bus = Command::new("dbus-daemon");
    bus.args(["--session", "--nofork", "--nopidfile", &format!("--address={address}")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let _bus = Proc::start(bus);
    let deadline = Instant::now() + TIMEOUT;
    while !world.dir.join("system-bus").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut logind = Command::new("python3");
    logind
        .args([
            "-I",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fake_logind.py")
                .to_str()
                .unwrap(),
            &address,
        ])
        .env("FAKE_CAN_SUSPEND", "challenge")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let logind = Proc::start(logind);
    wait_line(&logind, "ready");
    let mut command = Command::new(env!("CARGO_BIN_EXE_victi-greeter"));
    command.args(world.greeter_args());
    world.env(&mut command);
    command
        .env("WAYLAND_DISPLAY", &limen.socket)
        .env("DBUS_SYSTEM_BUS_ADDRESS", &address);
    let greeter = Proc::spawn(command);
    wait_line(&greeter, "shown");
    d.up();
    // Restart and power off (suspend needs a password: no button).
    d.chord(KEY_LEFTSHIFT, KEY_TAB);
    wait_line(&greeter, "focus poweroff");
    d.picture("1-power-buttons");
    d.key(KEY_ENTER);
    d.picture("2-power-off-confirm");
    d.key(KEY_ESC);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!logind.has("poweroff False"), "it did not ask first");
    d.key(KEY_LEFT);
    d.key(KEY_ENTER);
    d.picture("3-restart-confirm");
    d.key(KEY_ENTER);
    wait_line(&logind, "reboot False");
    wait_line(&greeter, "power reboot done");
    assert!(!logind.has("suspend False"));
}

/// Two monitors: the backdrop on both, the form on the first; the pointer
/// on the second takes the form there.
#[test]
fn two_monitors_and_the_form_follows_the_pointer() {
    let world = World::new("outputs");
    let Some(limen) = Limen::start(&world, "outputs", "1280x720,1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.wait("two layer surfaces", |s| {
        s["layers"]
            .as_array()
            .is_some_and(|l| l.len() == 2 && l.iter().all(|l| l["mapped"] == true))
    });
    d.quiet();
    let names: Vec<String> = d.state()["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let one = d.picture_of("1-first", Some(&names[0]));
    let two = d.picture_of("1-second", Some(&names[1]));
    let card = |p: &Picture| p.edges(CARD.0, CARD.1, CARD.2, CARD.3);
    assert!(card(&one) > 1500, "no card on the first monitor: {}", card(&one));
    assert!(card(&two) < 50, "a card on the second monitor too: {}", card(&two));
    assert_ne!(two.pixel(640, 100), [0, 0, 0], "no backdrop on the second monitor");
    d.request("pointer 1920 360");
    d.request("pointer 1925 365");
    wait_line(&greeter, "form 1");
    d.quiet();
    let one = d.picture_of("2-first", Some(&names[0]));
    let two = d.picture_of("2-second", Some(&names[1]));
    assert!(card(&two) > 1500, "the form did not follow the pointer: {}", card(&two));
    assert!(card(&one) < 50, "{}", card(&one));
}

/// The processes `pid` started (its main thread's children).
fn children(pid: u32) -> Vec<u32> {
    std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// The first process under `pid` (it too, or any of its descendants) whose
/// name is `name`.
fn descendant(pid: u32, name: &str) -> Option<u32> {
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    if comm.trim() == name {
        return Some(pid);
    }
    children(pid).into_iter().find_map(|c| descendant(c, name))
}

/// The greeter, through a script that writes down the environment it is
/// started with (its own `/proc/PID/environ` cannot be read: it is not
/// dumpable).
fn greeter_writing_its_environment(world: &World) -> PathBuf {
    let script = world.dir.join("bin/greeter-with-env");
    write_exec(
        &script,
        &format!(
            "#!/bin/sh\nenv > {}\nexec {} \"$@\"\n",
            world.dir.join("greeter-env").display(),
            env!("CARGO_BIN_EXE_victi-greeter")
        ),
    );
    script
}

/// What the greeter was started with (see [`greeter_writing_its_environment`]).
fn greeter_environment(world: &World) -> Vec<String> {
    std::fs::read_to_string(world.dir.join("greeter-env"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The wrapper with the world's greeter, limen headless with a debug socket
/// at `debug` (in the world's runtime directory), on localed's `kbd`.
fn wrapper_command(world: &World, limen: &Path, kbd: &Path, debug: &Path, extra: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_victi-greeter-session"));
    command
        .arg("--limen")
        .arg(limen)
        .arg("--greeter")
        .arg(greeter_writing_its_environment(world))
        .args(["--backend", "headless", "--keyboard-file"])
        .arg(kbd)
        .arg("--config-dir")
        .arg(world.dir.join("config"))
        .args(extra)
        .args([
            "--limen-arg",
            "--size",
            "--limen-arg",
            "1280x720",
            "--limen-arg",
            "--debug-socket",
            "--limen-arg",
        ])
        .arg(debug)
        .arg("--")
        .args(world.greeter_args());
    world.env(&mut command);
    // What greetd's environment may hold that the login screen must not
    // pass on: another compositor, and the greeter user's session bus.
    command
        .env("WAYLAND_DISPLAY", "wayland-of-someone-else")
        .env("DISPLAY", ":7")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/greeter-session-bus");
    command
}

/// localed's keyboard file of the world: us and de.
fn localed_us_de(world: &World) -> PathBuf {
    let kbd = world.dir.join("00-keyboard.conf");
    std::fs::write(
        &kbd,
        "Section \"InputClass\"\n  Identifier \"system-keyboard\"\n  Option \"XkbLayout\" \"us,de\"\nEndSection\n",
    )
    .unwrap();
    kbd
}

/// The wrapper's private directory in the world's runtime directory.
fn private_dirs(world: &World) -> Vec<PathBuf> {
    std::fs::read_dir(&world.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("victi-greeter-session."))
        .map(|e| e.path())
        .collect()
}

/// What victi-greeter, or the wrapper, left in the runtime directory.
fn left_behind(world: &World) -> Vec<String> {
    std::fs::read_dir(&world.dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("victi-greeter"))
        .collect()
}

/// While the login screen is up: limen's sockets were only ever in the
/// wrapper's private directory (0700), and are gone from it since the
/// greeter connected; nothing else is connected to limen; the greeter's
/// environment names that private socket and no session bus, no X display,
/// no window-manager socket.
fn only_the_greeter_can_connect(world: &World, d: &Debug, wrapper: &Proc) {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    let private = private_dirs(world);
    assert_eq!(private.len(), 1, "{private:?}");
    let private = &private[0];
    let mode = std::fs::metadata(private).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "the private directory is {mode:o}");
    wait_line(wrapper, "sockets closed: the greeter is limen's only client");
    // No socket of limen's anywhere a process could find it: not in the
    // shared runtime directory (only the test's greetd and debug sockets
    // are there), not in the private one.
    let sockets_in = |dir: &Path| -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_socket()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    };
    let mut shared = sockets_in(&world.dir);
    shared.sort();
    assert_eq!(
        shared,
        ["greetd.sock", "wrapper-debug"],
        "sockets in the runtime directory"
    );
    assert!(sockets_in(private).is_empty(), "limen's sockets are still there");
    assert!(UnixStream::connect(private.join("wayland")).is_err());
    assert!(UnixStream::connect(private.join("wayland-wm")).is_err());
    let greeter = descendant(wrapper.child.id(), "victi-greeter").expect("the greeter's process");
    let clients = d.state()["clients"].clone();
    let clients = clients.as_array().expect("limen's clients");
    assert_eq!(clients.len(), 1, "limen has other clients: {clients:?}");
    assert_eq!(clients[0]["pid"], greeter, "{clients:?}");
    let env = greeter_environment(world);
    let var = |name: &str| {
        env.iter()
            .find_map(|v| v.strip_prefix(&format!("{name}=")).map(str::to_owned))
    };
    assert_eq!(
        var("WAYLAND_DISPLAY").map(PathBuf::from),
        Some(private.join("wayland")),
        "{env:?}"
    );
    for gone in [
        "DBUS_SESSION_BUS_ADDRESS",
        "DISPLAY",
        "WAYLAND_SOCKET",
        "LIMEN_WM_DISPLAY",
    ] {
        assert_eq!(var(gone), None, "the greeter has {gone}: {env:?}");
    }
    assert_eq!(var("GREETD_SOCK").map(PathBuf::from), Some(world.greetd.path.clone()));
}

/// What greetd is asked to start the session with: the session's own
/// variables, and nothing of the login screen's compositor.
fn the_session_environment_is_clean(start: &str) {
    let env: Vec<&str> = start
        .split(" | ")
        .nth(1)
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let names: Vec<&str> = env.iter().filter_map(|v| v.split('=').next()).collect();
    assert_eq!(
        names,
        [
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_DESKTOP",
            "DESKTOP_SESSION"
        ],
        "{start}"
    );
    for leak in [
        "WAYLAND",
        "LIMEN",
        "DISPLAY=",
        "XDG_RUNTIME_DIR",
        "DBUS",
        "GREETD",
        "victi-greeter-session",
    ] {
        assert!(!start.contains(leak), "{leak} reaches the session: {start}");
    }
}

/// The whole wrapper: victi-greeter-session starts limen (headless here),
/// the system's keyboard layouts (localed's file: us and de), the greeter;
/// the layout switched on the login screen types a German name; after the
/// right password the greeter and limen are gone and the wrapper exits 0,
/// leaving nothing; and only the greeter could connect to limen.
fn the_wrapper_runs_the_login_screen(kiosk: bool) {
    let name = if kiosk { "kiosk" } else { "apart" };
    let world = World::new(&format!("wrapper-{name}"));
    let Some(limen_path) = limen_bin() else {
        crate::skip::skipped(format_args!("skipped: set VICTI_LIMEN to limen's binary"));
        return;
    };
    let kbd = localed_us_de(&world);
    let debug = world.dir.join("wrapper-debug");
    let extra: &[&str] = if kiosk { &[] } else { &["--no-kiosk"] };
    let mut wrapper = Proc::spawn(wrapper_command(&world, &limen_path, &kbd, &debug, extra));
    wait_line(
        &wrapper,
        if kiosk {
            "kiosk: limen runs victi-greeter"
        } else {
            "compositor up"
        },
    );
    wait_line(&wrapper, "shown");
    let d = Debug {
        path: &debug,
        name: if kiosk { "wrapper-kiosk" } else { "wrapper-apart" },
    };
    d.up();
    only_the_greeter_can_connect(&world, &d, &wrapper);
    d.picture("1-up");
    // Other user, with the German layout: the key labelled Y types a z.
    d.key(KEY_END);
    d.key(KEY_ENTER);
    d.type_text("a-rather-long-name-that-does-not-fit".replace('-', "").as_str());
    d.picture("2-long-name");
    d.key(KEY_ESC);
    d.key(KEY_ENTER);
    d.key(KEY_TAB);
    d.key(KEY_TAB);
    wait_line(&wrapper, "focus layout");
    d.picture("3-layout-focused");
    d.key(KEY_ENTER);
    wait_line(&wrapper, "layout German");
    d.key(KEY_ESC);
    d.type_text("yed");
    d.key(KEY_ENTER);
    world.wait_greetd("create zed");
    wait_line(&wrapper, "phase prompt");
    // Back, and alice with the right password.
    d.key(KEY_ESC);
    world.wait_greetd("cancel");
    // The layout back to US (the bar's last two buttons: accessibility,
    // then the layout), and up the list to alice.
    d.chord(KEY_LEFTSHIFT, KEY_TAB);
    d.chord(KEY_LEFTSHIFT, KEY_TAB);
    d.key(KEY_ENTER);
    wait_line(&wrapper, "layout English (US)");
    d.key(KEY_UP);
    d.key(KEY_UP);
    d.key(KEY_UP);
    d.key(KEY_UP);
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_count(&wrapper, "phase prompt", 2);
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    let start = world.start_line();
    the_session_environment_is_clean(&start);
    wait_line(&wrapper, "started");
    let status = wrapper.wait_exit();
    assert!(
        status.success(),
        "the wrapper exited with {status}: {:?}",
        wrapper.errors()
    );
    assert!(wrapper.has("session next"), "{:?}", wrapper.lines());
    assert!(UnixStream::connect(&debug).is_err(), "limen is still there");
    assert!(left_behind(&world).is_empty(), "left behind: {:?}", left_behind(&world));
    assert_eq!(wrapper.count("started"), 1);
}

#[test]
fn the_wrapper_runs_the_greeter_in_limens_kiosk_mode() {
    the_wrapper_runs_the_login_screen(true);
}

#[test]
fn the_wrapper_runs_limen_and_the_greeter_apart_without_kiosk_mode() {
    the_wrapper_runs_the_login_screen(false);
}

/// A greeter that crashes (SIGABRT, as a panic in a build that aborts) in
/// kiosk mode: limen exits with 134 at once (128 + the signal, the
/// greeter's status), and so does the wrapper,
/// leaving no process and no directory behind; greetd then starts the
/// wrapper again, and the login screen is there again.
#[test]
fn a_greeter_that_crashes_ends_the_login_screen_for_greetd_to_start_it_again() {
    let world = World::new("crash");
    let Some(limen_path) = limen_bin() else {
        crate::skip::skipped(format_args!("skipped: set VICTI_LIMEN to limen's binary"));
        return;
    };
    let kbd = localed_us_de(&world);
    let debug = world.dir.join("wrapper-debug");
    let mut wrapper = Proc::spawn(wrapper_command(&world, &limen_path, &kbd, &debug, &[]));
    wait_line(&wrapper, "kiosk: limen runs victi-greeter");
    wait_line(&wrapper, "shown");
    let limen = descendant(wrapper.child.id(), "limen").expect("limen's process");
    let greeter = descendant(limen, "victi-greeter").expect("the greeter's process");
    let crashed = Instant::now();
    // SIGABRT: a Rust program takes SIGSEGV sent by kill(2) for a stack
    // overflow check and goes on.
    // SAFETY: a signal to a process this test started (through the wrapper).
    unsafe { libc_kill(greeter as i32, 6) };
    let status = wrapper.wait_exit();
    assert_eq!(status.code(), Some(134), "{:?} {:?}", wrapper.lines(), wrapper.errors());
    assert!(
        crashed.elapsed() < Duration::from_secs(5),
        "the end took {:?}",
        crashed.elapsed()
    );
    assert!(
        wrapper.errors().iter().any(|l| l.contains("limen exited")),
        "{:?}",
        wrapper.errors()
    );
    assert!(!Path::new(&format!("/proc/{limen}")).exists(), "limen lives on");
    assert!(!Path::new(&format!("/proc/{greeter}")).exists(), "the greeter lives on");
    assert!(UnixStream::connect(&debug).is_err(), "limen is still there");
    assert!(left_behind(&world).is_empty(), "left behind: {:?}", left_behind(&world));
    assert!(!world.greetd.log.lines().iter().any(|l| l.starts_with("start ")));
    // As greetd does: the greeter again, and it works.
    let _ = std::fs::remove_file(&debug);
    let again = Proc::spawn(wrapper_command(&world, &limen_path, &kbd, &debug, &[]));
    wait_line(&again, "shown");
    let d = Debug {
        path: &debug,
        name: "wrapper-again",
    };
    d.up();
    only_the_greeter_can_connect(&world, &d, &again);
}

/// The login screen in each scheme, for people to look at
/// (`target/e2e/schemes-*.png`): dark, light, high contrast, and a large
/// font; the list, a prompt with a message from PAM, a wrong password, the
/// session menu.
#[test]
fn the_screen_in_each_scheme() {
    let world = World::new("schemes");
    let Some(limen) = Limen::start(&world, "schemes", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let cases = [
        ("dark", "version = 1\n[appearance]\nscheme = \"dark\"\n"),
        ("light", "version = 1\n[appearance]\nscheme = \"light\"\n"),
        (
            "contrast",
            "version = 1\n[appearance]\nscheme = \"dark\"\nhigh_contrast = true\n",
        ),
        (
            "contrast-light",
            "version = 1\n[appearance]\nscheme = \"light\"\nhigh_contrast = true\n",
        ),
        (
            "large",
            "version = 1\n[appearance]\nscheme = \"dark\"\nfont_size = 16\n",
        ),
    ];
    for (name, toml) in cases {
        world.appearance(toml);
        let _ = std::fs::remove_file(world.dir.join("state/state.toml"));
        let greeter = limen.greeter(&world, &[]);
        wait_line(&greeter, "shown");
        d.up();
        let list = d.picture(&format!("{name}-1-list"));
        let corner = list.pixel(8, 8);
        match name {
            "light" => assert!(corner.iter().all(|c| *c > 150), "the light backdrop is {corner:?}"),
            "contrast" => assert_eq!(corner, [0, 0, 0]),
            "contrast-light" => assert_eq!(corner, [255, 255, 255]),
            _ => assert!(corner.iter().all(|c| *c < 60), "the dark backdrop is {corner:?}"),
        }
        d.key(KEY_DOWN);
        d.key(KEY_ENTER);
        wait_line(&greeter, "phase prompt");
        d.picture(&format!("{name}-2-prompt"));
        d.type_text("nope");
        d.key(KEY_ENTER);
        wait_count(&greeter, "phase prompt", 2);
        d.type_text("1");
        d.key(KEY_ENTER);
        wait_line(&greeter, "phase failed");
        d.picture(&format!("{name}-3-wrong"));
        d.key(KEY_TAB);
        d.key(KEY_ENTER);
        wait_line(&greeter, "menu sessions");
        d.picture(&format!("{name}-4-sessions"));
        d.key(KEY_ESC);
        d.key(KEY_TAB);
        d.key(KEY_ENTER);
        wait_line(&greeter, "menu access");
        d.picture(&format!("{name}-5-access"));
        d.key(KEY_ESC);
        drop(greeter);
        d.wait("the greeter gone", |s| {
            s["layers"].as_array().is_some_and(|l| l.is_empty())
        });
    }
}

/// Composed text reaches a password: "Other user" dora, whose password
/// (`COMPOSED`) is typed on limen's US international layout with a dead
/// acute and an e, then, after Caps Lock (the layout switch), the Russian
/// layout's letters. The same keys without composing would be wrong.
#[test]
fn a_dead_key_and_a_non_latin_layout_type_into_the_password() {
    let world = World::new("composed");
    let Some(limen) = Limen::start_with_keyboard(&world, "composed", "1280x720", Some(US_INTL_AND_RU)) else {
        return;
    };
    let d = Debug::of(&limen);
    let mut greeter = limen.greeter(&world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    d.key(KEY_END);
    d.key(KEY_ENTER);
    d.type_text("dora");
    d.key(KEY_ENTER);
    world.wait_greetd("create dora");
    wait_line(&greeter, "phase prompt");
    // The letters without the dead key: wrong.
    d.type_text("cafe ");
    d.key(KEY_CAPSLOCK);
    d.type_text("qw");
    d.key(KEY_CAPSLOCK);
    d.key(KEY_ENTER);
    world.wait_greetd("auth_error");
    world.wait_greetd_count("create dora", 2);
    wait_line(&greeter, "phase failed");
    // Composed: right.
    type_composed(&d);
    d.picture("1-composed");
    d.key(KEY_ENTER);
    let start = world.start_line();
    assert!(start.starts_with("start victi-session |"), "{start}");
    wait_line(&greeter, "started");
    assert!(greeter.wait_exit().success());
    assert!(
        greeter
            .lines()
            .iter()
            .chain(greeter.errors().iter())
            .all(|l| !l.contains(COMPOSED) && !l.contains("caf") && !l.contains('й'))
    );
}

/// The full-screen zone that closes a menu when pressed outside it
/// (`outside` in greeter.scn) is not on the bus: no button holds the clock,
/// none spans the monitor, none is inactive (it was all three).
fn no_click_catcher(nodes: &[serde_json::Value]) {
    let words = |n: &serde_json::Value| format!("{} {} {}", n["name"], n["description"], n["text"]);
    let is_clock = |w: &str| {
        let b = w.as_bytes();
        (0..b.len().saturating_sub(4)).any(|i| {
            b[i].is_ascii_digit()
                && b[i + 1].is_ascii_digit()
                && b[i + 2] == b':'
                && b[i + 3].is_ascii_digit()
                && b[i + 4].is_ascii_digit()
        })
    };
    assert!(
        nodes.iter().any(|n| is_clock(&words(n))),
        "the clock is not told: {nodes:?}"
    );
    // AT-SPI names the role "button" (older versions "push button").
    for n in nodes
        .iter()
        .filter(|n| n["role"] == "button" || n["role"] == "push button")
    {
        assert!(!is_clock(&words(n)), "a button holds the clock: {n}");
        let width = n["window"][2].as_i64().unwrap_or(0);
        assert!(width < 1280, "a button spans the monitor: {n}");
        assert!(
            n["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "enabled")),
            "an inactive button is told: {n}"
        );
    }
    assert!(!nodes.iter().any(|n| n["name"] == "outside"), "{nodes:?}");
}

/// The login screen is read by a screen reader: one window of the
/// greeter's, "Login", with the people to pick, the bar's buttons named, the
/// prompt naming the password field, the layout in use and what went wrong,
/// and the focus where the greeter's ring is (the selected person, a button
/// of the bar after Tab, the password field);
/// never a hidden answer, not even how much is typed (the tree is the same
/// before and after typing). Skipped without AT-SPI's tools.
#[test]
fn the_login_screen_is_read_over_at_spi_and_tells_no_password() {
    let dir = a11y::bus_dir("greeter");
    let Some(buses) = a11y::Buses::start(&dir) else {
        a11y::remove_bus_dir(&dir);
        crate::skip::skipped(format_args!("{}", a11y::SKIPPED));
        return;
    };
    let world = World::new("atspi");
    let Some(limen) = Limen::start_with_keyboard(&world, "atspi", "1280x720", Some(US_INTL_AND_RU)) else {
        drop(buses);
        a11y::remove_bus_dir(&dir);
        return;
    };
    let d = Debug::of(&limen);
    let address = buses.address.clone();
    let mut greeter = limen.greeter_env(&world, &[], &[("DBUS_SESSION_BUS_ADDRESS", &address)]);
    wait_line(&greeter, "shown");
    d.up();

    let deadline = Instant::now() + TIMEOUT;
    let mut windows = buses.windows(&dir, "victi-greeter");
    while windows.is_empty() {
        assert!(
            Instant::now() < deadline,
            "the greeter is not on the bus: {:?}",
            greeter.errors()
        );
        std::thread::sleep(Duration::from_millis(200));
        windows = buses.windows(&dir, "victi-greeter");
    }
    assert_eq!(windows, ["Login"], "the greeter's windows on the bus");
    let has = |nodes: &[serde_json::Value], what: &str| serde_json::to_string(nodes).unwrap().contains(what);
    // The one node with the focus, by name.
    let focus = |nodes: &[serde_json::Value]| -> Vec<String> {
        nodes
            .iter()
            .filter(|n| n["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "focused")))
            .filter_map(|n| n["name"].as_str().map(str::to_owned))
            .collect()
    };
    let list = buses.tree_until(&dir, "Login", |n| {
        has(n, "Alice Liddell") && has(n, "Accessibility") && focus(n) == ["Alice Liddell"]
    });
    for n in &list {
        println!(
            "{}{} «{}» {}",
            "  ".repeat(n["depth"].as_u64().unwrap_or(0) as usize),
            n["role"].as_str().unwrap_or(""),
            n["name"].as_str().unwrap_or(""),
            n
        );
    }
    assert_eq!(list[0]["role"], "frame", "{list:?}");
    for what in [
        "Alice Liddell",
        "Bob Builder",
        "Accessibility",
        "Session: VictiDE",
        "Keyboard layout: English (US",
    ] {
        assert!(has(&list, what), "{what:?} is not told: {list:?}");
    }
    assert_eq!(
        focus(&list),
        ["Alice Liddell"],
        "the selected person is not the focus: {list:?}"
    );
    no_click_catcher(&list);
    // The focus follows the greeter's ring: Tab to the bar's first button,
    // Escape back to the list.
    d.key(KEY_TAB);
    wait_line(&greeter, "focus session");
    let bar = buses.tree_until(&dir, "Login", |n| focus(n) == ["Session: VictiDE"]);
    assert_eq!(
        focus(&bar),
        ["Session: VictiDE"],
        "the focus did not move to the bar: {bar:?}"
    );
    // A menu open: the click-catcher behind it is active now, and still
    // not told; the menu's rows are.
    d.key(KEY_ENTER);
    wait_line(&greeter, "menu sessions");
    let menu = buses.tree_until(&dir, "Login", |n| has(n, "Plasma (Wayland)"));
    assert!(has(&menu, "Plasma (Wayland)"), "the menu is not told: {menu:?}");
    no_click_catcher(&menu);
    d.key(KEY_ESC);
    wait_count(&greeter, "menu none", 2);
    d.key(KEY_ESC);
    wait_line(&greeter, "focus main");
    let back = buses.tree_until(&dir, "Login", |n| focus(n) == ["Alice Liddell"]);
    assert_eq!(focus(&back), ["Alice Liddell"], "the focus did not come back: {back:?}");

    // Alice, her password field named by PAM's prompt.
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.quiet();
    let before = buses.tree_until(&dir, "Login", |n| focus(n) == ["Password"]);
    assert!(
        before.iter().any(|n| n["name"] == "Password"),
        "the field is not named: {before:?}"
    );
    assert_eq!(focus(&before), ["Password"], "the field is not the focus: {before:?}");
    // Typed: nothing of it is told, not even that something is.
    d.type_text("hunter");
    d.quiet();
    std::thread::sleep(Duration::from_millis(1500));
    let after = buses.tree_until(&dir, "Login", |n| n.iter().any(|n| n["name"] == "Password"));
    assert!(!has(&after, "hunter"), "what was typed is told: {after:?}");
    assert_eq!(a11y::told(&before), a11y::told(&after), "typing changed what is told");
    d.key(KEY_ENTER);
    world.wait_greetd("auth_error");
    wait_line(&greeter, "phase failed");
    let wrong = buses.tree_until(&dir, "Login", |n| has(n, "Wrong password"));
    assert!(has(&wrong, "Wrong password"), "the failure is not told: {wrong:?}");
    assert!(!has(&wrong, "hunter"), "{wrong:?}");
    assert_eq!(buses.windows(&dir, "victi-greeter"), ["Login"]);

    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    world.start_line();
    wait_line(&greeter, "started");
    assert!(greeter.wait_exit().success());
    drop(limen);
    drop(buses);
    a11y::remove_bus_dir(&dir);
}
