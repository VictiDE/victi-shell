//! `victi-greeter`: the VictiDE login screen, a greeter for greetd.
//!
//! It talks to greetd over `$GREETD_SOCK` (greetd-ipc(7)), shows
//! `greeter.scn` with scaena (`pleamar::embed`) on an overlay layer surface
//! per monitor, reads the keyboard itself, and once PAM is satisfied tells
//! greetd which session to start, then exits. It runs as greetd's greeter
//! user, inside `victi-greeter-session`, which runs limen for it alone.
//!
//! See `greeter/README.md` for the options, the installation and the tests.

mod app;
mod choice;
mod face;
// A look's face while it is shown: the lock's, so both run one the same way.
#[path = "../../lock/src/facebox.rs"]
mod facebox;
#[path = "../../lock/src/facerelay.rs"]
mod facerelay;
#[path = "../../lock/src/faceshow.rs"]
mod faceshow;
#[path = "../../lock/src/facewire.rs"]
mod facewire;
#[path = "../../lock/src/facework.rs"]
mod facework;
// The lock's clock and password buffer, compiled in so there is one of each.
#[path = "../../lock/src/clock.rs"]
mod clock;
mod ipc;
mod keys;
mod lastlogin;
mod link;
mod memory;
mod power;
// Shared with the supervisor (which publishes) and the lock: this side reads.
#[allow(dead_code)]
mod published;
mod scene;
#[path = "../../lock/src/secret.rs"]
mod secret;
mod sessions;
mod state;
mod theme;
mod users;
// The same file in every VictiDE program: never reformatted here (see its head).
#[rustfmt::skip]
mod victi_version;
mod wallpaper;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "victi-greeter [options]
  The VictiDE login screen: a greetd greeter. Needs $GREETD_SOCK (greetd sets
  it) and a Wayland compositor to show on (victi-greeter-session runs limen
  for it). Prints one line per step, never anything typed.

  --scene PATH          the scene (default: $VICTI_SCENES/greeter/greeter.scn,
                        PREFIX/share/victi/scenes/greeter/greeter.scn next to
                        this program, else
                        /usr/share/victi/scenes/greeter/greeter.scn)
  --config-dir DIR      where the system's victi.toml is (default: /etc/victi)
  --state-dir DIR       what it remembers: the last user, each user's session,
                        accessibility (default: /var/lib/victi-greeter)
  --wtmp FILE           with nothing remembered yet, the last login at this
                        machine's screen there is picked (default:
                        /var/log/wtmp; \"\" for none)
  --sessions-dir DIR    look for Wayland sessions here (repeat; default:
                        wayland-sessions of $XDG_DATA_DIRS, else of
                        /usr/local/share and /usr/share)
  --xsessions-dir DIR   look for X sessions here (repeat; default: xsessions
                        of the same)
  --x11-wrapper WORDS   runs an X session, its command after it (default:
                        \"startx /usr/bin/env\"; \"\" lists no X sessions)
  --session-wrapper WORDS
                        put before every Wayland session's command (default: none)
  --login-shell         run the session's command through the user's login
                        shell ($SHELL --login), as SDDM does, so what their
                        shell's profile sets is in the session
  --passwd FILE         read the accounts from this passwd-format file instead
                        of the system's database (for tests)
  --login-defs FILE     UID_MIN and UID_MAX (default: /etc/login.defs)
  --accounts-dir DIR    AccountsService's directory (default: /var/lib/AccountsService)
  --no-faces            show initials, no pictures (nor a person's own wallpaper)
  --published-dir DIR   where sessions publish their wallpaper for the login
                        screen (default: /var/lib/victi-greeter-public)
  --no-wallpapers       the login screen's own backdrop, never a person's wallpaper
  --no-power            no suspend, restart and power off buttons
  --plain-backdrop      a flat colour for a backdrop instead of its shader,
  --no-glass            and an opaque card instead of glass: to tell which a
                        graphics driver's fault comes from (README)
  --linger MS           after greetd said yes, keep the last frame this long
                        while the compositor goes away (default: 3000)
  -h, --help            this text
  --version             the version";

#[derive(Debug, PartialEq)]
struct Cli {
    scene: Option<PathBuf>,
    config_dir: PathBuf,
    state_dir: PathBuf,
    wtmp: Option<PathBuf>,
    sessions_dirs: Vec<PathBuf>,
    xsessions_dirs: Vec<PathBuf>,
    x11_wrapper: Vec<String>,
    session_wrapper: Vec<String>,
    login_shell: bool,
    passwd: Option<PathBuf>,
    login_defs: PathBuf,
    accounts_dir: PathBuf,
    faces: bool,
    published_dir: PathBuf,
    wallpapers: bool,
    power: bool,
    linger: Duration,
    plain_backdrop: bool,
    no_glass: bool,
}

enum Parsed {
    Run(Box<Cli>),
    Help,
    Version,
}

fn words(v: &str) -> Vec<String> {
    v.split_whitespace().map(str::to_owned).collect()
}

fn parse_args(args: Vec<String>) -> Result<Parsed, String> {
    let mut cli = Cli {
        scene: None,
        config_dir: PathBuf::from("/etc/victi"),
        state_dir: PathBuf::from("/var/lib/victi-greeter"),
        wtmp: Some(PathBuf::from("/var/log/wtmp")),
        sessions_dirs: Vec::new(),
        xsessions_dirs: Vec::new(),
        x11_wrapper: sessions::Wrappers::default().x11,
        session_wrapper: Vec::new(),
        login_shell: false,
        passwd: None,
        login_defs: PathBuf::from("/etc/login.defs"),
        accounts_dir: PathBuf::from("/var/lib/AccountsService"),
        faces: true,
        published_dir: PathBuf::from(published::ROOT),
        wallpapers: true,
        power: true,
        linger: Duration::from_millis(3000),
        plain_backdrop: false,
        no_glass: false,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--scene" => cli.scene = Some(PathBuf::from(value("--scene")?)),
            "--config-dir" => cli.config_dir = PathBuf::from(value("--config-dir")?),
            "--state-dir" => cli.state_dir = PathBuf::from(value("--state-dir")?),
            "--wtmp" => cli.wtmp = Some(PathBuf::from(value("--wtmp")?)).filter(|p| !p.as_os_str().is_empty()),
            "--sessions-dir" => cli.sessions_dirs.push(PathBuf::from(value("--sessions-dir")?)),
            "--xsessions-dir" => cli.xsessions_dirs.push(PathBuf::from(value("--xsessions-dir")?)),
            "--x11-wrapper" => cli.x11_wrapper = words(&value("--x11-wrapper")?),
            "--session-wrapper" => cli.session_wrapper = words(&value("--session-wrapper")?),
            "--login-shell" => cli.login_shell = true,
            "--passwd" => cli.passwd = Some(PathBuf::from(value("--passwd")?)),
            "--login-defs" => cli.login_defs = PathBuf::from(value("--login-defs")?),
            "--accounts-dir" => cli.accounts_dir = PathBuf::from(value("--accounts-dir")?),
            "--no-faces" => cli.faces = false,
            "--published-dir" => cli.published_dir = PathBuf::from(value("--published-dir")?),
            "--no-wallpapers" => cli.wallpapers = false,
            "--no-power" => cli.power = false,
            "--plain-backdrop" => cli.plain_backdrop = true,
            "--no-glass" => cli.no_glass = true,
            "--linger" => {
                let v = value("--linger")?;
                let ms: u64 = v
                    .parse()
                    .map_err(|_| format!("--linger takes milliseconds, not '{v}'"))?;
                cli.linger = Duration::from_millis(ms);
            }
            "-h" | "--help" => return Ok(Parsed::Help),
            "--version" => return Ok(Parsed::Version),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Parsed::Run(Box::new(cli)))
}

/// Where a package installs the shell's scenes (`just install /usr`): the
/// last place looked, and the scene named when none is found.
const INSTALLED_SCENES: &str = "/usr/share/victi/scenes";

/// Where the scene may be, in order: `$VICTI_SCENES`, the install layout
/// next to this program (`PREFIX/bin/victi-greeter` →
/// `PREFIX/share/victi/scenes`), the sources in a debug build only (a release
/// binary carries no path of the machine it was built on), then
/// [`INSTALLED_SCENES`].
fn scene_candidates(scenes_env: Option<std::ffi::OsString>, exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = scenes_env.filter(|d| !d.is_empty()) {
        out.push(PathBuf::from(dir).join("greeter/greeter.scn"));
    }
    if let Some(prefix) = exe.as_deref().and_then(|e| e.parent()).and_then(|bin| bin.parent()) {
        out.push(prefix.join("share/victi/scenes/greeter/greeter.scn"));
    }
    #[cfg(debug_assertions)]
    out.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/greeter.scn")));
    let installed = std::path::Path::new(INSTALLED_SCENES).join("greeter/greeter.scn");
    if !out.contains(&installed) {
        out.push(installed);
    }
    out
}

/// Where the scene is, if none was named: the first that is there, else the
/// installed one.
fn default_scene() -> PathBuf {
    let exe = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    scene_candidates(std::env::var_os("VICTI_SCENES"), exe)
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| std::path::Path::new(INSTALLED_SCENES).join("greeter/greeter.scn"))
}

/// Nobody may read this process's memory (what is typed) from outside: no
/// core dumps, no ptrace by other processes of the greeter's user.
fn harden() {
    // SAFETY: plain system calls with valid arguments.
    unsafe {
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
}

fn host_name() -> String {
    // A debug build (the tests') may show another name, so that its
    // pictures carry no machine's.
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("VICTI_TEST_HOST_NAME") {
        return name;
    }
    let mut buf = [0u8; 256];
    // SAFETY: gethostname into our buffer, NUL-terminated within it.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) } != 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// A directory of the greeter's own for the pictures it shows, removed when
/// it goes.
struct Faces(Option<PathBuf>);

impl Faces {
    fn make() -> Self {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let template = base.join("victi-greeter-faces.XXXXXX");
        let Ok(c) = std::ffi::CString::new(template.as_os_str().as_encoded_bytes()) else {
            return Faces(None);
        };
        let mut bytes = c.into_bytes_with_nul();
        // SAFETY: a NUL-terminated template we own; mkdtemp makes it 0700.
        let made = unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) };
        if made.is_null() {
            eprintln!(
                "victi-greeter: no directory for pictures in {}; initials only",
                base.display()
            );
            return Faces(None);
        }
        bytes.pop();
        Faces(Some(PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())))
    }

    fn remove(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Drop for Faces {
    fn drop(&mut self) {
        self.remove();
    }
}

fn main() -> ExitCode {
    // The check of the chosen face, in a process of its own (src/faceshow.rs).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "--check-face" {
        return faceshow::check_main(std::path::Path::new(&args[1]));
    }
    // The chosen face's worker (lock/src/facework.rs), started by the login
    // screen itself, as the greeter user, in the same box as the lock's.
    if args.first().is_some_and(|a| a == "--face-worker") {
        return facework::main(&args[1..]);
    }
    let cli = match parse_args(args) {
        Ok(Parsed::Run(cli)) => cli,
        Ok(Parsed::Help) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Version) => {
            println!("{}", victi_version::line("victi-greeter"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("victi-greeter: {e}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    harden();
    clock::init_locale();
    let Some(sock) = std::env::var_os("GREETD_SOCK").filter(|s| !s.is_empty()) else {
        eprintln!("victi-greeter: GREETD_SOCK is not set: run me as greetd's greeter (greeter/README.md)");
        return ExitCode::FAILURE;
    };
    let link = match link::Link::connect(std::path::Path::new(&sock)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!(
                "victi-greeter: cannot reach greetd at {}: {e}",
                PathBuf::from(&sock).display()
            );
            return ExitCode::FAILURE;
        }
    };
    let mut faces = if cli.faces { Faces::make() } else { Faces(None) };
    let users = users::list(&users::Sources {
        passwd: cli.passwd.clone(),
        login_defs: cli.login_defs.clone(),
        accounts: cli.accounts_dir.clone(),
        faces_to: faces.0.clone(),
    });
    let wrappers = sessions::Wrappers {
        wayland: cli.session_wrapper.clone(),
        x11: cli.x11_wrapper.clone(),
        login_shell: cli.login_shell,
    };
    let mut dirs: Vec<(PathBuf, sessions::Kind)> = Vec::new();
    if cli.sessions_dirs.is_empty() && cli.xsessions_dirs.is_empty() {
        dirs = sessions::dirs(std::env::var("XDG_DATA_DIRS").ok().as_deref());
    } else {
        dirs.extend(cli.sessions_dirs.iter().map(|d| (d.clone(), sessions::Kind::Wayland)));
        dirs.extend(cli.xsessions_dirs.iter().map(|d| (d.clone(), sessions::Kind::X11)));
    }
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    let search = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    let found = sessions::list(&dirs, &sessions::locale_names(lang.as_deref()), &search, &wrappers);
    println!("users {} sessions {}", users.len(), found.len());
    if found.is_empty() {
        eprintln!("victi-greeter: no session to start was found (looked in wayland-sessions and xsessions)");
    }
    let mut memory = memory::Memory::load(&cli.state_dir);
    if memory.last_user.is_none()
        && let Some(wtmp) = &cli.wtmp
    {
        // Nothing remembered yet (the first start after another display
        // manager): the person who logged in last at this screen.
        let listed: Vec<&str> = users.iter().map(|u| u.login.as_str()).collect();
        memory.last_user = lastlogin::from_file(wtmp, &listed);
        if memory.last_user.is_some() {
            println!("last login from {}", wtmp.display());
        }
    }
    let (mut greeter, first) = state::Greeter::new(users, found, wrappers, memory);
    let logind = if cli.power {
        match power::Logind::start() {
            Ok(l) => Some(l),
            Err(e) => {
                eprintln!("victi-greeter: no power buttons ({e})");
                None
            }
        }
    } else {
        None
    };
    let mut client = match app::Client::connect() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("victi-greeter: {e}");
            return ExitCode::FAILURE;
        }
    };
    let scene = cli.scene.clone().unwrap_or_else(default_scene);
    let walls = wallpaper::Sources {
        root: cli.wallpapers.then(|| cli.published_dir.clone()),
        builtin_dirs: published::builtin_dirs(&scene),
        copies: faces.0.clone(),
    };
    let settings = app::Settings {
        walls,
        scene,
        base: theme::load(&cli.config_dir),
        host: host_name(),
        state_dir: cli.state_dir.clone(),
        linger: cli.linger,
        plain_backdrop: cli.plain_backdrop,
        no_glass: cli.no_glass,
        config_dir: cli.config_dir.clone(),
    };
    let result = client.run(&settings, &mut greeter, first, &link, logind.as_ref());
    faces.remove();
    let _ = std::fs::remove_dir_all(face::copy_dir(&cli.state_dir));
    match result {
        Ok(app::Ended::Started) => {
            // Out at once, without tearing anything down: the last frame
            // stays until the compositor is gone.
            println!("done");
            std::process::exit(0);
        }
        Ok(app::Ended::Lost) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("victi-greeter: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments_are_read() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&[])) else {
            panic!()
        };
        assert_eq!(cli.config_dir, PathBuf::from("/etc/victi"));
        assert_eq!(cli.state_dir, PathBuf::from("/var/lib/victi-greeter"));
        assert_eq!(cli.wtmp, Some(PathBuf::from("/var/log/wtmp")));
        assert_eq!(cli.x11_wrapper, ["startx", "/usr/bin/env"]);
        assert!(cli.faces && cli.power && cli.wallpapers);
        assert_eq!(cli.published_dir, PathBuf::from("/var/lib/victi-greeter-public"));
        let Ok(Parsed::Run(cli)) = parse_args(args(&[
            "--sessions-dir",
            "/a",
            "--sessions-dir",
            "/b",
            "--x11-wrapper",
            "",
            "--session-wrapper",
            "/usr/bin/env FOO=1",
            "--login-shell",
            "--no-faces",
            "--no-power",
            "--no-wallpapers",
            "--plain-backdrop",
            "--no-glass",
            "--published-dir",
            "/p",
            "--linger",
            "100",
            "--wtmp",
            "",
        ])) else {
            panic!()
        };
        assert_eq!(cli.sessions_dirs, [PathBuf::from("/a"), PathBuf::from("/b")]);
        assert!(cli.x11_wrapper.is_empty());
        assert_eq!(cli.session_wrapper, ["/usr/bin/env", "FOO=1"]);
        assert!(cli.login_shell);
        assert!(!cli.faces && !cli.power && !cli.wallpapers);
        assert!(cli.plain_backdrop && cli.no_glass);
        assert_eq!(cli.published_dir, PathBuf::from("/p"));
        assert_eq!(cli.linger, Duration::from_millis(100));
        assert_eq!(cli.wtmp, None);
        assert!(parse_args(args(&["--linger", "soon"])).is_err());
        assert!(parse_args(args(&["--nope"])).is_err());
        assert!(parse_args(args(&["--scene"])).is_err());
        assert!(matches!(parse_args(args(&["-h"])), Ok(Parsed::Help)));
    }

    #[test]
    fn the_scene_is_looked_for_where_the_session_installs_it() {
        let c = scene_candidates(Some("/s".into()), Some(PathBuf::from("/opt/victi/bin/victi-greeter")));
        assert_eq!(c[0], PathBuf::from("/s/greeter/greeter.scn"));
        assert_eq!(c[1], PathBuf::from("/opt/victi/share/victi/scenes/greeter/greeter.scn"));
        // The installed location last; the sources' only in a debug build.
        assert_eq!(
            c.last(),
            Some(&PathBuf::from("/usr/share/victi/scenes/greeter/greeter.scn"))
        );
        let sources: Vec<_> = c.iter().filter(|p| p.starts_with(env!("CARGO_MANIFEST_DIR"))).collect();
        assert_eq!(!sources.is_empty(), cfg!(debug_assertions));
        assert!(
            sources
                .iter()
                .all(|p| p.ends_with("greeter/greeter.scn") && p.is_file())
        );
        assert_eq!(c.len(), if cfg!(debug_assertions) { 4 } else { 3 });
        // Installed in /usr: looked for there once.
        let c = scene_candidates(None, Some(PathBuf::from("/usr/bin/victi-greeter")));
        assert_eq!(c[0], PathBuf::from("/usr/share/victi/scenes/greeter/greeter.scn"));
        assert_eq!(c.iter().filter(|p| p.starts_with("/usr")).count(), 1);
    }

    #[test]
    fn the_faces_directory_is_private_and_goes() {
        let mut f = Faces::make();
        let dir = f.0.clone().expect("a directory");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::write(dir.join("x.png"), b"x").unwrap();
        f.remove();
        assert!(!dir.exists());
    }
}
