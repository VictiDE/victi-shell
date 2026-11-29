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
mod pam;
mod scene;
mod secret;
mod state;
mod theme;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "victi-lock [options]
  Locks the session (ext-session-lock-v1) and unlocks it when the user's
  password is typed.

  --lock-now            lock at once (the default without --daemon)
  --daemon              stay running; lock whenever the seat is idle
  --idle-after SECONDS  with --daemon: idle time before locking (default 300)
  --scene PATH          the lock scene (default: $VICTI_SCENES/lock/lock.scn,
                        PREFIX/share/victi/scenes/lock/lock.scn next to this
                        program, /usr/share/victi/scenes/lock/lock.scn, or
                        the one next to the sources)
  --config-dir DIR      where victi.toml is (default: ~/.config/victi)
  --pam-service NAME    the PAM service (default: victi-lock, i.e.
                        /etc/pam.d/victi-lock; `login` if that is missing)
  -h, --help            this text
  --version             the version";

#[derive(Debug, PartialEq)]
struct Cli {
    lock_now: bool,
    daemon: bool,
    idle_after: Duration,
    scene: Option<PathBuf>,
    config_dir: Option<PathBuf>,
    pam_service: String,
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
        idle_after: Duration::from_secs(300),
        scene: None,
        config_dir: None,
        pam_service: "victi-lock".to_owned(),
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--lock-now" => cli.lock_now = true,
            "--daemon" => cli.daemon = true,
            "--idle-after" => {
                let v = value("--idle-after")?;
                let secs: u64 = v.parse().map_err(|_| format!("--idle-after takes seconds, not '{v}'"))?;
                if secs == 0 {
                    return Err("--idle-after must be at least 1".into());
                }
                cli.idle_after = Duration::from_secs(secs);
            }
            "--scene" => cli.scene = Some(PathBuf::from(value("--scene")?)),
            "--config-dir" => cli.config_dir = Some(PathBuf::from(value("--config-dir")?)),
            "--pam-service" => {
                let v = value("--pam-service")?;
                if v.is_empty() || v.contains('/') {
                    return Err(format!("'{v}' is not a PAM service name"));
                }
                cli.pam_service = v;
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
    let exe = std::env::current_exe().ok().map(|e| std::fs::canonicalize(&e).unwrap_or(e));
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
        let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
}

fn authenticator(cli: &Cli, user: &str) -> Box<dyn auth::Authenticator> {
    #[cfg(feature = "test-auth")]
    if let Some(test) = auth::TestAuth::from_env() {
        eprintln!("victi-lock: TEST BUILD: checking against VICTI_LOCK_TEST_PASSWORD, not PAM");
        return Box::new(test);
    }
    Box::new(auth::Pam {
        service: pam_service(&cli.pam_service, &PAM_DIRS),
        user: user.to_owned(),
    })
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
    harden();
    clock::init_locale();
    let Some(user) = pam::user_name() else {
        eprintln!("victi-lock: cannot tell which user this is");
        return ExitCode::FAILURE;
    };
    let config_dir = cli.config_dir.clone().or_else(victi_config::config_dir);
    let checker = match auth::Checker::start(authenticator(&cli, &user)) {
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
    if cli.daemon && !client.has_idle_notifier() {
        eprintln!("victi-lock: the compositor has no ext-idle-notify-v1; --daemon cannot work");
        return ExitCode::FAILURE;
    }
    let scene = cli.scene.clone().unwrap_or_else(default_scene);
    let mut first = cli.lock_now;
    loop {
        if !first && let Err(e) = client.wait_idle(cli.idle_after) {
            eprintln!("victi-lock: {e}");
            return ExitCode::FAILURE;
        }
        first = false;
        // The settings are read at each lock, so a change applies to the next.
        let settings = app::Settings {
            scene: scene.clone(),
            appearance: theme::load(config_dir.as_deref()),
            user: user.clone(),
        };
        match client.lock(&settings, &checker) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments_are_read() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&[])) else { panic!() };
        assert!(cli.lock_now && !cli.daemon);
        assert_eq!(cli.pam_service, "victi-lock");
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--daemon", "--idle-after", "120", "--pam-service", "login"])) else {
            panic!()
        };
        assert!(cli.daemon && !cli.lock_now);
        assert_eq!(cli.idle_after, Duration::from_secs(120));
        assert_eq!(cli.pam_service, "login");
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--daemon", "--lock-now"])) else { panic!() };
        assert!(cli.daemon && cli.lock_now);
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
