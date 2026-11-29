//! `victi-greeter-session`: what greetd runs as its greeter (`default_session`
//! `command`). It starts limen on DRM for the greeter's user with nothing
//! but the login screen: no window manager, no shell, the system's keyboard
//! layouts, every monitor; then `victi-greeter` as limen's only client; and
//! ends limen when the greeter is done.
//!
//! The order at the end matters for the picture: when victi-greeter says
//! `started` (greetd will start the session once the greeter has gone), the
//! wrapper stops limen first, so the login screen's last frame stays on the
//! monitors until the compositor lets go of them, and only then does the
//! greeter (which sees its compositor gone) and the wrapper itself exit.
//! greetd waits for that, five seconds at most before it starts nudging.
//!
//! Every child runs in a process group of its own and dies with the wrapper
//! (`PR_SET_PDEATHSIG`); the wrapper's private directory (limen's socket,
//! the `limen.toml` it may write) is removed when it ends.

mod keyboard;

use std::{
    io::{BufRead, BufReader},
    os::unix::{net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

const HELP: &str = "victi-greeter-session [options] [-- victi-greeter options]
  greetd's greeter command: starts limen (DRM, no window manager, no shell)
  with victi-greeter as its only client, and ends limen when the greeter is
  done. Everything after -- goes to victi-greeter.

  --limen PATH          the compositor (default: limen next to this program,
                        else on PATH)
  --greeter PATH        the greeter (default: victi-greeter next to this
                        program, else on PATH)
  --backend B           drm (default), headless or nested: limen's backend
                        (the other two are for trials and tests)
  --config-dir DIR      the system's settings (default: /etc/victi): limen
                        reads DIR/limen.toml if it is there, victi-greeter
                        DIR/victi.toml
  --keyboard-file FILE  where the keyboard layouts are when DIR has no
                        limen.toml (default: /etc/X11/xorg.conf.d/00-keyboard.conf,
                        systemd-localed's)
  --limen-arg ARG       one more argument for limen (repeat)
  -h, --help            this text";

#[derive(Debug, PartialEq)]
struct Cli {
    limen: Option<PathBuf>,
    greeter: Option<PathBuf>,
    backend: String,
    config_dir: PathBuf,
    keyboard_file: PathBuf,
    limen_args: Vec<String>,
    greeter_args: Vec<String>,
}

fn parse_args(args: Vec<String>) -> Result<Option<Cli>, String> {
    let mut cli = Cli {
        limen: None,
        greeter: None,
        backend: "drm".into(),
        config_dir: PathBuf::from("/etc/victi"),
        keyboard_file: PathBuf::from("/etc/X11/xorg.conf.d/00-keyboard.conf"),
        limen_args: Vec::new(),
        greeter_args: Vec::new(),
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--limen" => cli.limen = Some(PathBuf::from(value("--limen")?)),
            "--greeter" => cli.greeter = Some(PathBuf::from(value("--greeter")?)),
            "--backend" => {
                let b = value("--backend")?;
                if !["drm", "headless", "nested"].contains(&b.as_str()) {
                    return Err(format!("--backend is drm, headless or nested, not '{b}'"));
                }
                cli.backend = b;
            }
            "--config-dir" => cli.config_dir = PathBuf::from(value("--config-dir")?),
            "--keyboard-file" => cli.keyboard_file = PathBuf::from(value("--keyboard-file")?),
            "--limen-arg" => cli.limen_args.push(value("--limen-arg")?),
            "--" => {
                cli.greeter_args = it.collect();
                break;
            }
            "-h" | "--help" => return Ok(None),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Some(cli))
}

/// `name` next to this program, else on `PATH`.
fn program(asked: Option<&Path>, name: &str) -> PathBuf {
    if let Some(p) = asked {
        return p.to_owned();
    }
    let beside = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e))
        .and_then(|e| e.parent().map(|d| d.join(name)));
    match beside {
        Some(p) if p.is_file() => p,
        _ => PathBuf::from(name),
    }
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn catch_signals() {
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: a handler that only stores to an atomic.
        unsafe { libc::signal(sig, on_signal as *const () as libc::sighandler_t) };
    }
}

/// A child in a process group of its own that dies with us.
fn spawn(mut command: Command) -> std::io::Result<Child> {
    command.process_group(0);
    // SAFETY: prctl only, between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    command.spawn()
}

/// SIGTERM to the child's group, SIGKILL after `grace`; reaped.
fn stop(child: &mut Child, grace: Duration) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    let pgid = child.id() as libc::pid_t;
    // SAFETY: a signal to a process group we made.
    unsafe { libc::kill(-pgid, libc::SIGTERM) };
    let end = Instant::now() + grace;
    while Instant::now() < end {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: as above.
    unsafe { libc::kill(-pgid, libc::SIGKILL) };
    let _ = child.wait();
}

/// Lines of a child's standard output, said again on ours with a prefix,
/// and handed over.
fn lines_of(child: &mut Child, prefix: &'static str) -> Receiver<String> {
    let (tx, rx) = channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                println!("{prefix}{line}");
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    rx
}

/// A directory of our own: in the runtime directory, else in /tmp.
fn private_dir() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let template = base.join("victi-greeter-session.XXXXXX");
    let mut bytes = std::ffi::CString::new(template.as_os_str().as_encoded_bytes())
        .map_err(std::io::Error::other)?
        .into_bytes_with_nul();
    // SAFETY: a NUL-terminated template we own; mkdtemp makes it 0700.
    if unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) }.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    bytes.pop();
    Ok(PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
}

/// Waits until limen's socket takes a connection, or limen exits, or time runs out.
fn wait_for_socket(limen: &mut Child, socket: &Path, patience: Duration) -> Result<(), String> {
    let end = Instant::now() + patience;
    loop {
        if UnixStream::connect(socket).is_ok() {
            return Ok(());
        }
        if let Ok(Some(status)) = limen.try_wait() {
            return Err(format!("limen exited before it was up ({status})"));
        }
        if STOP.load(Ordering::SeqCst) {
            return Err("stopped while limen was starting".into());
        }
        if Instant::now() > end {
            return Err(format!("limen's socket {} did not come up", socket.display()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn run(cli: &Cli, dir: &Path) -> Result<ExitCode, String> {
    let limen_config = keyboard::limen_config(&cli.config_dir, &cli.keyboard_file, dir)
        .map_err(|e| format!("cannot write limen's settings in {}: {e}", dir.display()))?;
    let socket = dir.join("wayland");
    let mut limen = Command::new(program(cli.limen.as_deref(), "limen"));
    limen
        .args(["--backend", &cli.backend, "--socket"])
        .arg(&socket)
        .arg("--config-dir")
        .arg(&limen_config)
        .args(&cli.limen_args)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let mut limen = spawn(limen).map_err(|e| format!("cannot start limen: {e}"))?;
    let _limen_lines = lines_of(&mut limen, "limen: ");
    if let Err(e) = wait_for_socket(&mut limen, &socket, Duration::from_secs(30)) {
        stop(&mut limen, Duration::from_secs(2));
        return Err(e);
    }
    println!("compositor up");
    let mut greeter = Command::new(program(cli.greeter.as_deref(), "victi-greeter"));
    greeter
        .arg("--config-dir")
        .arg(&cli.config_dir)
        .args(&cli.greeter_args)
        .env("WAYLAND_DISPLAY", &socket)
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let mut greeter = match spawn(greeter) {
        Ok(g) => g,
        Err(e) => {
            stop(&mut limen, Duration::from_secs(2));
            return Err(format!("cannot start victi-greeter: {e}"));
        }
    };
    let said = lines_of(&mut greeter, "");
    let mut started = false;
    loop {
        while let Ok(line) = said.try_recv() {
            if line == "started" {
                started = true;
            }
        }
        if started {
            // greetd will start the session once we are gone: limen first,
            // so the last frame stays until the monitors are let go of.
            stop(&mut limen, Duration::from_secs(2));
            stop(&mut greeter, Duration::from_secs(2));
            println!("session next");
            return Ok(ExitCode::SUCCESS);
        }
        if STOP.load(Ordering::SeqCst) {
            stop(&mut greeter, Duration::from_secs(2));
            stop(&mut limen, Duration::from_secs(2));
            return Ok(ExitCode::SUCCESS);
        }
        if let Ok(Some(status)) = greeter.try_wait() {
            // A greeter that says `started` and exits at once: the line may
            // be on its way still.
            std::thread::sleep(Duration::from_millis(50));
            while let Ok(line) = said.try_recv() {
                started |= line == "started";
            }
            stop(&mut limen, Duration::from_secs(2));
            if started {
                println!("session next");
                return Ok(ExitCode::SUCCESS);
            }
            eprintln!("victi-greeter-session: victi-greeter exited ({status})");
            return Ok(ExitCode::from(status.code().unwrap_or(1).clamp(1, 255) as u8));
        }
        if let Ok(Some(status)) = limen.try_wait() {
            eprintln!("victi-greeter-session: limen exited ({status})");
            stop(&mut greeter, Duration::from_secs(2));
            return Ok(ExitCode::FAILURE);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1).collect()) {
        Ok(Some(cli)) => cli,
        Ok(None) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("victi-greeter-session: {e}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    catch_signals();
    let dir = match private_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("victi-greeter-session: no private directory: {e}");
            return ExitCode::FAILURE;
        }
    };
    let code = match run(&cli, &dir) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("victi-greeter-session: {e}");
            ExitCode::FAILURE
        }
    };
    let _ = std::fs::remove_dir_all(&dir);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments_are_read() {
        let cli = parse_args(args(&[])).unwrap().unwrap();
        assert_eq!(cli.backend, "drm");
        assert_eq!(cli.config_dir, PathBuf::from("/etc/victi"));
        let cli = parse_args(args(&[
            "--backend",
            "headless",
            "--limen-arg",
            "--size",
            "--limen-arg",
            "800x600",
            "--",
            "--state-dir",
            "/x",
            "--no-power",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(cli.backend, "headless");
        assert_eq!(cli.limen_args, ["--size", "800x600"]);
        assert_eq!(cli.greeter_args, ["--state-dir", "/x", "--no-power"]);
        assert!(parse_args(args(&["--backend", "x11"])).is_err());
        assert!(parse_args(args(&["--what"])).is_err());
        assert!(parse_args(args(&["--help"])).unwrap().is_none());
    }

    /// A child that ignores SIGTERM is killed after the grace, and its whole
    /// group goes with it.
    #[test]
    fn a_stubborn_child_is_killed_with_its_group() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("grandchild");
        let mut c = Command::new("sh");
        c.arg("-c").arg(format!(
            "trap '' TERM; sleep 30 & echo $! > {}; wait",
            pidfile.display()
        ));
        let mut child = spawn(c).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !std::fs::read_to_string(&pidfile).is_ok_and(|s| !s.trim().is_empty()) {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(10));
        }
        let grandchild: i32 = std::fs::read_to_string(&pidfile).unwrap().trim().parse().unwrap();
        let started = Instant::now();
        stop(&mut child, Duration::from_millis(300));
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_some());
        // SAFETY: a probe of a pid we started.
        let end = Instant::now() + Duration::from_secs(2);
        while unsafe { libc::kill(grandchild, 0) } == 0 {
            assert!(Instant::now() < end, "the grandchild lives on");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn programs_are_found_beside_or_on_path() {
        assert_eq!(program(Some(Path::new("/x/limen")), "limen"), PathBuf::from("/x/limen"));
        assert_eq!(
            program(None, "surely-not-beside-the-tests"),
            PathBuf::from("surely-not-beside-the-tests")
        );
    }
}
