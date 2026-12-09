//! `victi-lock`: the VictiDE screen lock.
//!
//! It takes the session lock (`ext-session-lock-v1`), shows the lock scene
//! (`lock.scn`, drawn by scaena through its embedding) on a lock surface per
//! monitor, reads the password from the keyboard itself, checks it with PAM
//! on a thread of its own, and unlocks when it is right. The compositor
//! keeps the session hidden and its input away while locked, and keeps it
//! locked if this program dies.
//!
//! See `lock/README.md` for the options, the PAM service and the tests.

mod app;
mod auth;
mod clock;
mod control;
mod face;
mod facebox;
mod facerelay;
mod faceshow;
mod facewire;
mod facework;
mod keys;
mod logind;
mod look;
#[cfg(feature = "test-auth")]
mod memstats;
mod pam;
// The wallpaper the session published for the login screen and the lock:
// the greeter's file, so one format and one set of checks.
#[path = "../../greeter/src/published.rs"]
#[allow(dead_code)]
mod published;
mod scene;
mod secret;
// The same file in every VictiDE part: never reformatted here (see its head).
#[rustfmt::skip]
mod sockpath;
// The same file in every VictiDE program: never reformatted here (see its head).
#[rustfmt::skip]
mod victi_version;
mod sleep;
mod state;
mod theme;
mod triggers;
mod wallpaper;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "victi-lock [options]
  Locks the session (ext-session-lock-v1) and unlocks it when the user's
  password is typed. Without --daemon it first asks a running daemon to lock
  (so a key binding never starts a second program), then the session
  launcher ($VICTI_SESSION_SOCKET: under limen's launcher channel only a lock
  program the launcher started may lock), and locks itself if neither
  answers. A victi-lock handed its connection by the launcher
  ($WAYLAND_SOCKET) asks nobody.

  logind: after the lock is confirmed it sets the session's LockedHint, and
  clears it after the unlock; the daemon locks on the session's Lock signal
  (loginctl lock-session). The Unlock signal is ignored: only the password
  unlocks.

  --lock-now            lock at once (the default without --daemon)
  --daemon              stay running; lock when the seat is idle, when a
                        plain `victi-lock` asks, and before the system sleeps
  --idle-after SECONDS  with --daemon: idle time before locking
                        (default: [lock] idle_after in shell.toml, 300; 0
                        there means never)
  --monitors-off-after SECONDS
                        with --daemon: idle time before the monitors are
                        powered off, 0 never (default: [lock]
                        monitors_off_after in shell.toml, 600)
  --keep-warm SECONDS   after an unlock, keep the lock screen ready on the
                        graphics card this long, so a lock soon after shows
                        sooner; 0 lets go of it at once (default: [lock]
                        keep_warm in shell.toml, 60)
  --lock-before-sleep   with --daemon: lock before the system sleeps
  --no-lock-before-sleep
                        (default: [lock] lock_before_sleep in shell.toml, on)
  --scene PATH          the lock scene (default: $VICTI_SCENES/lock/lock.scn,
                        PREFIX/share/victi/scenes/lock/lock.scn next to this
                        program, else /usr/share/victi/scenes/lock/lock.scn)
  --config-dir DIR      where victi.toml and shell.toml are (default:
                        ~/.config/victi)
  --pam-service NAME    the PAM service (default: [lock] pam_service in
                        shell.toml, victi-lock, i.e. /etc/pam.d/victi-lock;
                        `login` if that is missing). Only victi-lock, login,
                        system-auth, system-local-login and common-auth are
                        taken; another name is ignored, and said
  -h, --help            this text
  --version             the version

  The daemon listens at $XDG_RUNTIME_DIR/victi-lock-DISPLAY.sock, DISPLAY being
  WAYLAND_DISPLAY without -wm ($PLEAMAR_DISPLAY, or $VICTI_LOCK_SOCKET outright).";

#[derive(Debug, PartialEq)]
struct Cli {
    lock_now: bool,
    daemon: bool,
    /// What the command line said; `None` leaves it to shell.toml's `[lock]`.
    idle_after: Option<Duration>,
    /// Seconds; 0 never.
    monitors_off_after: Option<u64>,
    keep_warm: Option<Duration>,
    lock_before_sleep: Option<bool>,
    scene: Option<PathBuf>,
    config_dir: Option<PathBuf>,
    pam_service: Option<String>,
}

enum Parsed {
    Run(Cli),
    Help,
    Version,
}

fn parse_args(args: Vec<String>) -> Result<Parsed, String> {
    let mut cli = Cli {
        lock_now: false,
        daemon: false,
        idle_after: None,
        monitors_off_after: None,
        keep_warm: None,
        lock_before_sleep: None,
        scene: None,
        config_dir: None,
        pam_service: None,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--lock-now" => cli.lock_now = true,
            "--daemon" => cli.daemon = true,
            "--idle-after" => {
                let v = value("--idle-after")?;
                let secs: u64 = v
                    .parse()
                    .map_err(|_| format!("--idle-after takes seconds, not '{v}'"))?;
                if secs == 0 {
                    return Err("--idle-after must be at least 1".into());
                }
                cli.idle_after = Some(Duration::from_secs(secs));
            }
            "--monitors-off-after" => {
                let v = value("--monitors-off-after")?;
                let secs: u64 = v
                    .parse()
                    .ok()
                    .filter(|s| *s <= 86_400)
                    .ok_or_else(|| format!("--monitors-off-after takes seconds, 0 to 86400, not '{v}'"))?;
                cli.monitors_off_after = Some(secs);
            }
            "--keep-warm" => {
                let v = value("--keep-warm")?;
                let secs: u64 = v
                    .parse()
                    .ok()
                    .filter(|s| *s <= 3600)
                    .ok_or_else(|| format!("--keep-warm takes seconds, 0 to 3600, not '{v}'"))?;
                cli.keep_warm = Some(Duration::from_secs(secs));
            }
            "--lock-before-sleep" => cli.lock_before_sleep = Some(true),
            "--no-lock-before-sleep" => cli.lock_before_sleep = Some(false),
            "--scene" => cli.scene = Some(PathBuf::from(value("--scene")?)),
            "--config-dir" => cli.config_dir = Some(PathBuf::from(value("--config-dir")?)),
            "--pam-service" => {
                let v = value("--pam-service")?;
                if v.is_empty() || v.contains('/') {
                    return Err(format!("'{v}' is not a PAM service name"));
                }
                cli.pam_service = Some(v);
            }
            "-h" | "--help" => return Ok(Parsed::Help),
            "--version" => return Ok(Parsed::Version),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    if !cli.daemon {
        cli.lock_now = true;
    }
    Ok(Parsed::Run(cli))
}

/// Where a package installs the shell's scenes (`just install /usr`): the
/// last place looked, and the scene named when none is found.
const INSTALLED_SCENES: &str = "/usr/share/victi/scenes";

/// Where the scene may be, in order: `$VICTI_SCENES` (the shell's scenes,
/// as the session launcher and the supervisor name them), the install
/// layout next to this program (`PREFIX/bin/victi-lock` →
/// `PREFIX/share/victi/scenes`), the sources in a debug build only (a
/// release binary carries no path of the machine it was built on), then
/// [`INSTALLED_SCENES`].
fn scene_candidates(scenes_env: Option<std::ffi::OsString>, exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = scenes_env.filter(|d| !d.is_empty()) {
        out.push(PathBuf::from(dir).join("lock/lock.scn"));
    }
    if let Some(prefix) = exe.as_deref().and_then(|e| e.parent()).and_then(|bin| bin.parent()) {
        out.push(prefix.join("share/victi/scenes/lock/lock.scn"));
    }
    #[cfg(debug_assertions)]
    out.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/lock.scn")));
    let installed = Path::new(INSTALLED_SCENES).join("lock/lock.scn");
    if !out.contains(&installed) {
        out.push(installed);
    }
    out
}

/// Where the scene is, if none was named: the first that is there, else the
/// installed one (whose absence the lock then says, and locks without it).
fn default_scene() -> PathBuf {
    let exe = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    scene_candidates(std::env::var_os("VICTI_SCENES"), exe)
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| Path::new(INSTALLED_SCENES).join("lock/lock.scn"))
}

/// Where PAM looks for a service's file: directories of root's, which a
/// process of the user cannot add a service to.
const PAM_DIRS: [&str; 4] = ["/etc/pam.d", "/usr/lib/pam.d", "/usr/etc/pam.d", "/lib/pam.d"];

/// The service victi-lock is installed with (`lock/pam.d/victi-lock`).
const DEFAULT_PAM_SERVICE: &str = "victi-lock";

/// The services a setting (`[lock] pam_service`, `--pam-service`) may name.
/// Both come from the user (shell.toml is the user's file, and the session
/// launcher passes it on as `--pam-service`), so any process of the user
/// could otherwise point the lock at an installed service that lets anyone
/// in. These are the lock's own and the distributions'
/// usual password stacks.
const ALLOWED_PAM_SERVICES: [&str; 5] = [
    DEFAULT_PAM_SERVICE,
    "login",
    "system-auth",
    "system-local-login",
    "common-auth",
];

/// Whether a setting may name any installed service: only in a build with the
/// `test-auth` feature, which the end-to-end test needs anyway (it runs the
/// real PAM through `vlock`, pam_unix alone). That build already takes its
/// password from the environment and is never installed (`just
/// build-test-lock` puts it in `target/test-auth`), so it gives a session
/// nothing a test build did not have.
const ANY_PAM_SERVICE: bool = cfg!(feature = "test-auth");

/// The service to use: the one asked for if it is allowed and PAM has a
/// file for it. Otherwise the default; and if that has no file either,
/// `login` (without a file PAM would use `other`, which refuses everything,
/// and the session could not be unlocked). Said in one line.
fn pam_service(asked: &str, dirs: &[&str], any: bool) -> String {
    let exists = |name: &str| dirs.iter().any(|d| std::path::Path::new(d).join(name).is_file());
    let allowed = any || ALLOWED_PAM_SERVICES.contains(&asked);
    if allowed && exists(asked) {
        return asked.to_owned();
    }
    let instead = if asked != DEFAULT_PAM_SERVICE && exists(DEFAULT_PAM_SERVICE) {
        DEFAULT_PAM_SERVICE
    } else {
        "login"
    };
    let why = if allowed {
        format!("PAM has no service file for it (looked in {})", dirs.join(", "))
    } else {
        format!("it is not one the lock accepts ({})", ALLOWED_PAM_SERVICES.join(", "))
    };
    let hint = if instead == "login" {
        ". Install lock/pam.d/victi-lock as /etc/pam.d/victi-lock"
    } else {
        ""
    };
    eprintln!("victi-lock: PAM service '{asked}' ignored: {why}; using '{instead}'{hint}");
    instead.to_owned()
}

/// Nobody may read this process's memory (the password) from outside: no
/// core dumps, no ptrace by other processes of the user.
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

/// The name the lock shows: the user's; the test build's pictures may show
/// another (`VICTI_LOCK_TEST_USER`), so that they carry no account's name.
fn shown_user(user: &str) -> String {
    #[cfg(feature = "test-auth")]
    if let Ok(name) = std::env::var("VICTI_LOCK_TEST_USER") {
        return name;
    }
    user.to_owned()
}

fn authenticator(pam_service_name: &str, user: &str) -> Box<dyn auth::Authenticator> {
    #[cfg(feature = "test-auth")]
    if let Some(test) = auth::TestAuth::from_env() {
        eprintln!("victi-lock: TEST BUILD: checking against VICTI_LOCK_TEST_PASSWORD, not PAM");
        return Box::new(test);
    }
    Box::new(auth::Pam {
        service: pam_service(pam_service_name, &PAM_DIRS, ANY_PAM_SERVICE),
        user: user.to_owned(),
    })
}

/// `[lock]` of `shell.toml` in `dir`, or the defaults if the file is
/// missing or wrong (a lock must start whatever the settings say).
fn lock_config(dir: Option<&std::path::Path>) -> victi_config::LockConfig {
    let Some(dir) = dir else {
        return victi_config::LockConfig::default();
    };
    match victi_config::load_dir::<victi_config::ShellConfig>(dir) {
        Ok(config) => config.lock,
        Err(e) => {
            eprintln!("victi-lock: {e}; using the default [lock] settings");
            victi_config::LockConfig::default()
        }
    }
}

/// What the lock is to do: the command line over shell.toml's `[lock]`.
#[derive(Debug, PartialEq)]
struct Resolved {
    /// Lock after this much idle time; `None`: never.
    idle: Option<Duration>,
    pam_service: String,
    lock_before_sleep: bool,
}

fn resolve(cli: &Cli, config: &victi_config::LockConfig) -> Resolved {
    Resolved {
        idle: cli.idle_after.or_else(|| config.idle_timeout()),
        pam_service: cli.pam_service.clone().unwrap_or_else(|| config.pam_service.clone()),
        lock_before_sleep: cli.lock_before_sleep.unwrap_or(config.lock_before_sleep),
    }
}

/// When the daemon powers the monitors off: the command line's seconds (0
/// never) over `[lock] monitors_off_after`.
fn monitors_off(cli: Option<u64>, config: &victi_config::LockConfig) -> Option<Duration> {
    match cli {
        Some(0) => None,
        Some(secs) => Some(Duration::from_secs(secs)),
        None => config.monitors_off_timeout(),
    }
}

/// How many malloc arenas the lock keeps (`pleamar::embed::bound_malloc`,
/// as `scaena host` and metator keep them): each lock's scene runs on
/// threads of its own that come and go, and with glibc's default (eight per
/// core) what each lock freed stayed spread over a dozen arenas, the daemon
/// growing by about 0.2 MB a lock that `malloc_trim` could not give back.
const MALLOC_ARENAS: i32 = 2;

/// How long a plain `victi-lock` waits for a daemon to confirm the lock.
const DAEMON_PATIENCE: Duration = Duration::from_secs(10);

/// How long a plain `victi-lock` waits for the session launcher: it may
/// stop a daemon that did not answer and start a lock program.
const LAUNCHER_PATIENCE: Duration = Duration::from_secs(60);

/// Whom a plain `victi-lock` asks before locking by itself: nobody if the
/// launcher handed it its connection (`WAYLAND_SOCKET`: it is the lock
/// program the launcher trusts, and the launcher may be waiting for it).
fn asks_others(daemon: bool, wayland_socket: Option<&std::ffi::OsStr>) -> bool {
    !daemon && wayland_socket.is_none_or(|s| s.is_empty())
}

/// What was tried before locking here, for the message if that fails.
#[derive(Default)]
struct Tried {
    daemon: bool,
    launcher: Option<String>,
}

/// A plain `victi-lock`: a daemon that is running locks the session itself
/// (so there is never a second program fighting it for the lock). `Some`
/// is the exit status; `None`: nobody answered, lock it here.
fn ask_the_daemon() -> Option<ExitCode> {
    let path = control::socket_path()?;
    match control::ask(&path, DAEMON_PATIENCE) {
        control::Asked::NoDaemon => None,
        control::Asked::Answer(a) if a == "locked" => {
            println!("locked (by the daemon)");
            Some(ExitCode::SUCCESS)
        }
        control::Asked::Answer(a) => {
            eprintln!("victi-lock: the daemon answered '{a}'");
            Some(ExitCode::FAILURE)
        }
        control::Asked::Failed(e) => {
            eprintln!(
                "victi-lock: the daemon at {} did not answer ({e}); locking here",
                path.display()
            );
            None
        }
    }
}

/// The session launcher, when no daemon answered: it starts a lock program
/// it trusts (with limen's launcher channel the only kind that may lock).
/// `Some` is the exit status; `None`: lock it here. `tried` says what came of it.
fn ask_the_launcher(tried: &mut Tried) -> Option<ExitCode> {
    let path = control::launcher_socket()?;
    match control::ask(&path, LAUNCHER_PATIENCE) {
        control::Asked::NoDaemon => {
            tried.launcher = Some(format!("nobody listens at {}", path.display()));
            None
        }
        control::Asked::Answer(a) if a == "locked" => {
            println!("locked (by the session)");
            Some(ExitCode::SUCCESS)
        }
        control::Asked::Answer(a) => {
            eprintln!("victi-lock: the session launcher answered '{a}'; locking here");
            tried.launcher = Some(format!("it answered '{a}'"));
            None
        }
        control::Asked::Failed(e) => {
            eprintln!(
                "victi-lock: the session launcher at {} did not answer ({e}); locking here",
                path.display()
            );
            tried.launcher = Some(format!("it did not answer ({e})"));
            None
        }
    }
}

/// Why a plain `victi-lock` could not lock: the compositor hides the lock
/// manager from it, and whom it asked first.
fn cannot_lock_message(error: &str, tried: &Tried) -> String {
    let mut m = format!("victi-lock: cannot lock: {error}");
    if error.contains("ext-session-lock") {
        m.push_str(". The compositor lets only the session's own lock program lock (limen with the launcher channel)");
        if tried.daemon {
            m.push_str("; no lock daemon answered");
        }
        match &tried.launcher {
            Some(how) => m.push_str(&format!("; the session launcher could not help: {how}")),
            None => m.push_str("; no session launcher to ask (VICTI_SESSION_SOCKET is not set)"),
        }
    }
    m
}

fn main() -> ExitCode {
    // Before any thread: malloc kept to a few arenas with fixed thresholds,
    // so what one lock's threads freed is used again by the next lock's
    // (README, "Memory between locks").
    pleamar::embed::bound_malloc(MALLOC_ARENAS);
    // The daemon's check of a look's face, in a process of its own (src/face.rs).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "--check-face" {
        return face::check_main(Path::new(&args[1]));
    }
    // A face's worker (src/facework.rs), started by the lock itself.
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
            println!("{}", victi_version::line("victi-lock"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("victi-lock: {e}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let mut tried = Tried::default();
    if asks_others(cli.daemon, std::env::var_os("WAYLAND_SOCKET").as_deref()) {
        tried.daemon = true;
        if let Some(status) = ask_the_daemon() {
            return status;
        }
        if let Some(status) = ask_the_launcher(&mut tried) {
            return status;
        }
    }
    harden();
    clock::init_locale();
    let Some(user) = pam::user_name() else {
        eprintln!("victi-lock: cannot tell which user this is");
        return ExitCode::FAILURE;
    };
    let config_dir = cli.config_dir.clone().or_else(victi_config::config_dir);
    let lock_settings = resolve(&cli, &lock_config(config_dir.as_deref()));
    let checker = match auth::Checker::start(authenticator(&lock_settings.pam_service, &user)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("victi-lock: cannot start the password checker: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut client = match app::Client::connect() {
        Ok(c) => c,
        Err(e) if !cli.daemon => {
            eprintln!("{}", cannot_lock_message(&e, &tried));
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("victi-lock: {e}");
            return ExitCode::FAILURE;
        }
    };
    if cli.daemon && lock_settings.idle.is_some() && !client.has_idle_notifier() {
        eprintln!("victi-lock: the compositor has no ext-idle-notify-v1; --daemon cannot lock when idle");
        return ExitCode::FAILURE;
    }
    let mut triggers = if cli.daemon {
        // The look and its face, checked and loaded now and whenever they
        // change, not at lock time.
        let scene = cli.scene.clone().unwrap_or_else(default_scene);
        daemon_triggers(&lock_settings).with_warm(face::Warm::new(&scene, config_dir.as_deref()))
    } else {
        triggers::Triggers::one_shot(Some(logind::Hint::start()))
    };
    let status = run(&cli, &mut client, &mut triggers, config_dir.as_deref(), &user, &checker);
    // The hint's last call (cleared after the unlock) goes out first.
    triggers.finish(Duration::from_secs(2));
    // The copies of the look this process made.
    if let Some(dir) = control::runtime_dir() {
        let _ = std::fs::remove_dir_all(dir.join(format!("victi-lock-{}", std::process::id())));
    }
    status
}

/// Locks, once or (the daemon) whenever something asks; the exit status.
fn run(
    cli: &Cli,
    client: &mut app::Client,
    triggers: &mut triggers::Triggers,
    config_dir: Option<&std::path::Path>,
    user: &str,
    checker: &auth::Checker,
) -> ExitCode {
    let scene = cli.scene.clone().unwrap_or_else(default_scene);
    let mut first = cli.lock_now;
    loop {
        if cli.daemon {
            // [lock] monitors_off_after, read again each time as idle_after.
            client.monitors_off_after(monitors_off(cli.monitors_off_after, &lock_config(config_dir)));
        }
        if !first {
            // [lock] idle_after is read again each time, so a change applies
            // to the next wait; the command line, when it said, wins.
            let idle = cli.idle_after.or_else(|| lock_config(config_dir).idle_timeout());
            if let Err(e) = client.wait_trigger(idle, triggers) {
                eprintln!("victi-lock: {e}");
                return ExitCode::FAILURE;
            }
        }
        first = false;
        // The settings are read at each lock, so a change applies to the next.
        let look = match triggers.prepared() {
            Some(p) => scene::LookSource::Ready(p),
            None => scene::LookSource::Prepare(config_dir.map(Path::to_owned)),
        };
        let settings = app::Settings {
            look,
            base_scene: scene.clone(),
            appearance: theme::load(config_dir),
            user: shown_user(&user),
            keep_warm: cli.keep_warm.unwrap_or_else(|| lock_config(config_dir).keep_warm_for()),
        };
        match client.lock(&settings, checker, triggers) {
            Ok(app::Ended::Unlocked) => {}
            Ok(app::Ended::Refused) => {
                if !cli.daemon {
                    return ExitCode::FAILURE;
                }
            }
            Err(e) => {
                // The compositor keeps the session locked; a new victi-lock
                // can take over.
                eprintln!("victi-lock: {e}");
                return ExitCode::FAILURE;
            }
        }
        if !cli.daemon {
            return ExitCode::SUCCESS;
        }
    }
}

/// What can make the daemon lock besides idle time: its socket, and
/// the system going to sleep. Neither is fatal when it cannot be had.
fn daemon_triggers(settings: &Resolved) -> triggers::Triggers {
    let control = control::socket_path().and_then(|path| match control::Control::bind(&path) {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("victi-lock: cannot listen for `victi-lock` asking it to lock ({e}); a key binding will start a second lock program");
            None
        }
    });
    let sleep = settings.lock_before_sleep.then(sleep::Sleeper::start).flatten();
    // `loginctl lock-session`; and the hint, for the portal and the like.
    let logind = logind::SessionSignals::start();
    triggers::Triggers::new(control, sleep, logind, Some(logind::Hint::start()))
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
        assert!(cli.lock_now && !cli.daemon);
        assert_eq!(cli.pam_service, None);
        assert_eq!(cli.idle_after, None);
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--daemon", "--idle-after", "120", "--pam-service", "login"]))
        else {
            panic!()
        };
        assert!(cli.daemon && !cli.lock_now);
        assert_eq!(cli.idle_after, Some(Duration::from_secs(120)));
        assert_eq!(cli.pam_service.as_deref(), Some("login"));
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--daemon", "--lock-now"])) else {
            panic!()
        };
        assert!(cli.daemon && cli.lock_now);
        assert_eq!(cli.keep_warm, None);
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--keep-warm", "0"])) else {
            panic!()
        };
        assert_eq!(cli.keep_warm, Some(Duration::ZERO));
        assert!(parse_args(args(&["--keep-warm", "3601"])).is_err());
        assert!(parse_args(args(&["--keep-warm", "soon"])).is_err());
    }

    #[test]
    fn the_monitors_go_off_as_the_flag_or_shell_toml_says() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--daemon", "--monitors-off-after", "45"])) else {
            panic!()
        };
        assert_eq!(cli.monitors_off_after, Some(45));
        assert!(parse_args(args(&["--monitors-off-after", "86401"])).is_err());
        assert!(parse_args(args(&["--monitors-off-after", "later"])).is_err());
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("shell.toml"),
            "version = 1\n[lock]\nmonitors_off_after = 120\n",
        )
        .unwrap();
        let config = lock_config(Some(dir.path()));
        assert_eq!(monitors_off(None, &config), Some(Duration::from_secs(120)));
        assert_eq!(monitors_off(Some(45), &config), Some(Duration::from_secs(45)));
        assert_eq!(monitors_off(Some(0), &config), None, "0 on the command line: never");
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            monitors_off(None, &lock_config(Some(empty.path()))),
            Some(Duration::from_secs(600)),
            "the default"
        );
        std::fs::write(
            dir.path().join("shell.toml"),
            "version = 1\n[lock]\nmonitors_off_after = 0\n",
        )
        .unwrap();
        assert_eq!(monitors_off(None, &lock_config(Some(dir.path()))), None);
    }

    #[test]
    fn shell_toml_is_read_and_the_command_line_wins() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("shell.toml"),
            "version = 1\n[lock]\nidle_after = 90\npam_service = \"mine\"\nlock_before_sleep = false\n",
        )
        .unwrap();
        let config = lock_config(Some(dir.path()));
        let Ok(Parsed::Run(none)) = parse_args(args(&["--daemon"])) else {
            panic!()
        };
        assert_eq!(
            resolve(&none, &config),
            Resolved {
                idle: Some(Duration::from_secs(90)),
                pam_service: "mine".into(),
                lock_before_sleep: false
            }
        );
        let Ok(Parsed::Run(flags)) = parse_args(args(&[
            "--daemon",
            "--idle-after",
            "30",
            "--pam-service",
            "login",
            "--lock-before-sleep",
        ])) else {
            panic!()
        };
        assert_eq!(
            resolve(&flags, &config),
            Resolved {
                idle: Some(Duration::from_secs(30)),
                pam_service: "login".into(),
                lock_before_sleep: true
            }
        );
        // idle_after = 0 in the file: never lock when idle (only the flag can).
        std::fs::write(dir.path().join("shell.toml"), "version = 1\n[lock]\nidle_after = 0\n").unwrap();
        let config = lock_config(Some(dir.path()));
        assert_eq!(resolve(&none, &config).idle, None);
        assert_eq!(resolve(&flags, &config).idle, Some(Duration::from_secs(30)));
        // Nothing in the file, or no file, or a wrong one: the defaults.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve(&none, &lock_config(Some(empty.path()))).idle,
            Some(Duration::from_secs(300))
        );
        assert_eq!(
            resolve(&none, &lock_config(Some(empty.path()))).pam_service,
            "victi-lock"
        );
        std::fs::write(empty.path().join("shell.toml"), "version = \n").unwrap();
        assert_eq!(lock_config(Some(empty.path())), victi_config::LockConfig::default());
    }

    #[test]
    fn the_scene_is_looked_for_where_the_session_installs_it() {
        let c = scene_candidates(Some("/s".into()), Some(PathBuf::from("/opt/victi/bin/victi-lock")));
        assert_eq!(c[0], PathBuf::from("/s/lock/lock.scn"));
        assert_eq!(c[1], PathBuf::from("/opt/victi/share/victi/scenes/lock/lock.scn"));
        // The installed location last; the sources' only in a debug build.
        assert_eq!(c.last(), Some(&PathBuf::from("/usr/share/victi/scenes/lock/lock.scn")));
        let sources = c.iter().any(|p| p.starts_with(env!("CARGO_MANIFEST_DIR")));
        assert_eq!(sources, cfg!(debug_assertions));
        assert_eq!(c.len(), if cfg!(debug_assertions) { 4 } else { 3 });
        // Installed in /usr: looked for there once.
        let c = scene_candidates(Some("".into()), Some(PathBuf::from("/usr/bin/victi-lock")));
        assert_eq!(c[0], PathBuf::from("/usr/share/victi/scenes/lock/lock.scn"));
        assert_eq!(c.iter().filter(|p| p.starts_with("/usr")).count(), 1);
    }

    #[test]
    fn a_missing_pam_service_falls_back_to_login() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_str().unwrap();
        // Without the lock's own file: login.
        assert_eq!(pam_service("victi-lock", &[d], false), "login");
        assert_eq!(pam_service("system-auth", &[d], false), "login");
        std::fs::write(dir.path().join("victi-lock"), "auth include login\n").unwrap();
        assert_eq!(pam_service("victi-lock", &[d], false), "victi-lock");
        // An allowed name with no file: the lock's own.
        assert_eq!(pam_service("system-auth", &[d], false), "victi-lock");
    }

    #[test]
    fn only_allowed_pam_services_are_taken_from_settings() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_str().unwrap();
        for name in ["victi-lock", "login", "system-auth", "permissive", "vlock"] {
            std::fs::write(dir.path().join(name), "auth sufficient pam_permit.so\n").unwrap();
        }
        assert_eq!(pam_service("login", &[d], false), "login");
        assert_eq!(pam_service("system-auth", &[d], false), "system-auth");
        // Installed, but not allowed: the lock's own service instead.
        assert_eq!(pam_service("permissive", &[d], false), "victi-lock");
        assert_eq!(pam_service("vlock", &[d], false), "victi-lock");
        // A test build takes any installed one (the end-to-end test's vlock),
        // still never one with no file.
        assert_eq!(pam_service("vlock", &[d], true), "vlock");
        assert_eq!(pam_service("not-installed", &[d], true), "victi-lock");
        // The list holds the default, and only plain names.
        assert!(ALLOWED_PAM_SERVICES.contains(&DEFAULT_PAM_SERVICE));
        assert!(ALLOWED_PAM_SERVICES.iter().all(|s| !s.contains('/')));
    }

    #[test]
    fn a_lock_handed_its_connection_asks_nobody() {
        use std::ffi::OsStr;
        assert!(asks_others(false, None));
        assert!(asks_others(false, Some(OsStr::new(""))));
        // The launcher's own lock program (daemon or take-over).
        assert!(!asks_others(false, Some(OsStr::new("5"))));
        assert!(!asks_others(true, None));
    }

    #[test]
    fn a_refused_lock_says_whom_it_asked() {
        let none = Tried::default();
        let m = cannot_lock_message("the compositor has no ext-session-lock-v1", &none);
        assert!(m.contains("only the session's own lock program"), "{m}");
        assert!(m.contains("VICTI_SESSION_SOCKET is not set"), "{m}");
        let both = Tried {
            daemon: true,
            launcher: Some("nobody listens at /x".into()),
        };
        let m = cannot_lock_message("the compositor has no ext-session-lock-v1", &both);
        assert!(
            m.contains("no lock daemon answered") && m.contains("nobody listens at /x"),
            "{m}"
        );
        // Other errors are said as they are.
        assert_eq!(
            cannot_lock_message("no Wayland session: x", &both),
            "victi-lock: cannot lock: no Wayland session: x"
        );
    }

    #[test]
    fn bad_arguments_are_refused() {
        assert!(parse_args(args(&["--idle-after", "0"])).is_err());
        assert!(parse_args(args(&["--idle-after", "soon"])).is_err());
        assert!(parse_args(args(&["--pam-service", "../etc/x"])).is_err());
        assert!(parse_args(args(&["--nope"])).is_err());
        assert!(matches!(parse_args(args(&["--help"])), Ok(Parsed::Help)));
    }
}
