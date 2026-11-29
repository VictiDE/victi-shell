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
mod logind;
mod pam;
mod scene;
mod secret;
mod sleep;
mod state;
mod theme;
mod triggers;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "victi-lock [options]
  Locks the session (ext-session-lock-v1) and unlocks it when the user's
  password is typed. Without --daemon it first asks a running daemon to lock
  (so a key binding never starts a second program), and locks itself if
  none answers.

  --lock-now            lock at once (the default without --daemon)
  --daemon              stay running; lock when the seat is idle, when a
                        plain `victi-lock` asks, and before the system sleeps
  --idle-after SECONDS  with --daemon: idle time before locking
                        (default: [lock] idle_after in shell.toml, 300; 0
                        there means never)
  --lock-before-sleep   with --daemon: lock before the system sleeps
  --no-lock-before-sleep
                        (default: [lock] lock_before_sleep in shell.toml, on)
  --scene PATH          the lock scene (default: $VICTI_SCENES/lock/lock.scn,
                        PREFIX/share/victi/scenes/lock/lock.scn next to this
                        program, /usr/share/victi/scenes/lock/lock.scn, or
                        the one next to the sources)
  --config-dir DIR      where victi.toml and shell.toml are (default:
                        ~/.config/victi)
  --pam-service NAME    the PAM service (default: [lock] pam_service in
                        shell.toml, victi-lock, i.e. /etc/pam.d/victi-lock;
                        `login` if that is missing)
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

/// Where the scene may be, in order: `$VICTI_SCENES` (the shell's scenes,
/// as the session launcher and the supervisor name them), the install
/// layout next to this program (`PREFIX/bin/victi-lock` →
/// `PREFIX/share/victi/scenes`), the system one, the sources.
fn scene_candidates(scenes_env: Option<std::ffi::OsString>, exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = scenes_env.filter(|d| !d.is_empty()) {
        out.push(PathBuf::from(dir).join("lock/lock.scn"));
    }
    if let Some(prefix) = exe.as_deref().and_then(|e| e.parent()).and_then(|bin| bin.parent()) {
        out.push(prefix.join("share/victi/scenes/lock/lock.scn"));
    }
    out.push(PathBuf::from("/usr/share/victi/scenes/lock/lock.scn"));
    out.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/lock.scn")));
    out
}

/// Where the scene is, if none was named.
fn default_scene() -> PathBuf {
    let exe = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    scene_candidates(std::env::var_os("VICTI_SCENES"), exe)
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("lock.scn"))
}

/// Where PAM looks for a service's file.
const PAM_DIRS: [&str; 4] = ["/etc/pam.d", "/usr/lib/pam.d", "/usr/etc/pam.d", "/lib/pam.d"];

/// The service to use: the one asked for if PAM has a file for it. Without
/// one PAM would use `other`, which refuses everything, and the session
/// could not be unlocked; `login` is then the next best thing, and it is said.
fn pam_service(asked: &str, dirs: &[&str]) -> String {
    let exists = |name: &str| dirs.iter().any(|d| std::path::Path::new(d).join(name).is_file());
    if exists(asked) {
        return asked.to_owned();
    }
    eprintln!(
        "victi-lock: PAM has no service file for '{asked}' (looked in {}); using 'login' instead. Install lock/pam.d/victi-lock as /etc/pam.d/victi-lock",
        dirs.join(", ")
    );
    "login".to_owned()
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

fn authenticator(pam_service_name: &str, user: &str) -> Box<dyn auth::Authenticator> {
    #[cfg(feature = "test-auth")]
    if let Some(test) = auth::TestAuth::from_env() {
        eprintln!("victi-lock: TEST BUILD: checking against VICTI_LOCK_TEST_PASSWORD, not PAM");
        return Box::new(test);
    }
    Box::new(auth::Pam {
        service: pam_service(pam_service_name, &PAM_DIRS),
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

/// How long a plain `victi-lock` waits for a daemon to confirm the lock.
const DAEMON_PATIENCE: Duration = Duration::from_secs(10);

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

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1).collect()) {
        Ok(Parsed::Run(cli)) => cli,
        Ok(Parsed::Help) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Version) => {
            println!("victi-lock {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("victi-lock: {e}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    if !cli.daemon
        && let Some(status) = ask_the_daemon()
    {
        return status;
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
        daemon_triggers(&lock_settings)
    } else {
        triggers::Triggers::one_shot(Some(logind::Hint::start()))
    };
    let status = run(&cli, &mut client, &mut triggers, config_dir.as_deref(), &user, &checker);
    // The hint's last call (cleared after the unlock) goes out first.
    triggers.finish(Duration::from_secs(2));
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
        let settings = app::Settings {
            scene: scene.clone(),
            appearance: theme::load(config_dir),
            user: user.to_owned(),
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
        assert_eq!(c[2], PathBuf::from("/usr/share/victi/scenes/lock/lock.scn"));
        let c = scene_candidates(Some("".into()), None);
        assert_eq!(c[0], PathBuf::from("/usr/share/victi/scenes/lock/lock.scn"));
    }

    #[test]
    fn a_missing_pam_service_falls_back_to_login() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("victi-lock"), "auth include login\n").unwrap();
        let d = dir.path().to_str().unwrap();
        assert_eq!(pam_service("victi-lock", &[d]), "victi-lock");
        assert_eq!(pam_service("nothing-here", &[d]), "login");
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
