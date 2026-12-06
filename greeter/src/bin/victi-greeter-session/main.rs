//! `victi-greeter-session`: what greetd runs as its greeter (`default_session`
//! `command`). It starts limen on DRM for the greeter's user with nothing
//! but the login screen: no window manager, no shell, the system's keyboard
//! layouts, every monitor; and `victi-greeter` as limen's only client.
//!
//! **Kiosk mode** (a limen whose `--features` say `kiosk`): the wrapper runs
//! `limen --backend drm --socket PRIVATE/wayland --kiosk -- victi-greeter
//! ARGS` and waits for limen. limen starts the greeter once its sockets
//! exist, exits with the greeter's status when it exits, and keeps the last
//! frame (the login screen) on the monitors at exit for the session's limen
//! to take over (limen's docs/drm.md, "Hand-over between compositors"). A
//! greeter that crashes ends limen with 128 + the signal; the wrapper exits
//! with that, greetd 0.10 exits as well, and systemd starts greetd again
//! (`Restart=always` in greetd.service).
//!
//! **Apart** (an older limen, or `--no-kiosk`): the wrapper starts limen on
//! a socket of its own, waits for it, starts the greeter, and stops limen
//! itself. The order at the end matters for the picture: when victi-greeter
//! says `started` (greetd will start the session once the greeter has gone),
//! the wrapper stops limen first, so the login screen's last frame stays on
//! the monitors until the compositor lets go of them, and only then does the
//! greeter (which sees its compositor gone) and the wrapper itself exit.
//! greetd waits for that, five seconds at most before it starts nudging.
//!
//! Either way limen's sockets (the clients' and the window manager's, which
//! limen names after it) are in the wrapper's private directory (0700),
//! never in the runtime directory other processes of the greeter's user
//! share, limen gets no session bus, and nothing of the compositor is in
//! the session greetd starts: greetd builds its environment from PAM and the
//! few variables the greeter names (`sessions.rs`).
//!
//! Every child runs in a process group of its own and dies with the wrapper
//! (`PR_SET_PDEATHSIG`); the wrapper's private directory (limen's sockets,
//! the `limen.toml` it may write) is removed when it ends.

// Which look's face the login screen shows: the administrator's choice
// (only `set` is used here; the rest is the login screen's).
#[allow(dead_code)]
#[path = "../../choice.rs"]
mod choice;
mod keyboard;
// The same file in every VictiDE program: never reformatted here (see its head).
#[rustfmt::skip]
#[path = "../../victi_version.rs"]
mod victi_version;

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
  with victi-greeter as its only client (limen's kiosk mode where it has
  one), and ends when the greeter is done. Everything after -- goes to
  victi-greeter.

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
                        systemd-localed's, which a limen with kiosk mode reads
                        itself)
  --limen-arg ARG       one more argument for limen (repeat)
  --no-kiosk            start limen and the greeter apart even when limen has
                        kiosk mode (for trials)
  --keep-session-bus    leave DBUS_SESSION_BUS_ADDRESS to limen and the greeter
                        (a screen reader in the greeter's session needs it)
  --version             VictiDE's version and the revision this was built from
  -h, --help            this text

victi-greeter-session set-face ID|none [--config-dir DIR]
  As root: the login screen shows the face of the system look ID (one in
  /usr/share/victi/looks, `victi-look install FILE --system`) from its next
  start, once it passes the checks `victi-look verify` makes; `none` gives it
  its own face again. Writes DIR/greeter-face.toml (default /etc/victi) with
  the look's id and the hash of the face's files: a face changed after that
  is not shown until it is chosen again.";

#[derive(Debug, PartialEq)]
struct Cli {
    limen: Option<PathBuf>,
    greeter: Option<PathBuf>,
    backend: String,
    config_dir: PathBuf,
    /// `None`: systemd-localed's (read by limen itself in kiosk mode).
    keyboard_file: Option<PathBuf>,
    limen_args: Vec<String>,
    greeter_args: Vec<String>,
    no_kiosk: bool,
    keep_session_bus: bool,
}

/// systemd-localed's keyboard file.
const LOCALED_KEYBOARD: &str = "/etc/X11/xorg.conf.d/00-keyboard.conf";

fn parse_args(args: Vec<String>) -> Result<Option<Cli>, String> {
    let mut cli = Cli {
        limen: None,
        greeter: None,
        backend: "drm".into(),
        config_dir: PathBuf::from("/etc/victi"),
        keyboard_file: None,
        limen_args: Vec::new(),
        greeter_args: Vec::new(),
        no_kiosk: false,
        keep_session_bus: false,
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
            "--keyboard-file" => cli.keyboard_file = Some(PathBuf::from(value("--keyboard-file")?)),
            "--limen-arg" => cli.limen_args.push(value("--limen-arg")?),
            "--no-kiosk" => cli.no_kiosk = true,
            "--keep-session-bus" => cli.keep_session_bus = true,
            "--" => {
                cli.greeter_args = it.collect();
                break;
            }
            "-h" | "--help" => return Ok(None),
            "--version" => {
                println!("{}", victi_version::line("victi-greeter-session"));
                std::process::exit(0);
            }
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

/// What no child of the wrapper inherits: another compositor's connection,
/// an X display, limen's window-manager socket, and (unless kept) the
/// greeter user's session bus, so nothing the login screen runs can start a
/// service there with its environment.
fn clean_env(command: &mut Command, keep_session_bus: bool) {
    for var in [
        "WAYLAND_DISPLAY",
        "WAYLAND_SOCKET",
        "DISPLAY",
        "LIMEN_WM_DISPLAY",
        "LIMEN_SOCKET",
    ] {
        command.env_remove(var);
    }
    if !keep_session_bus {
        command.env_remove("DBUS_SESSION_BUS_ADDRESS");
    }
}

/// Whether this limen has kiosk mode (`limen --features` names `kiosk`);
/// a limen that does not answer within 5 s has not.
fn has_kiosk(limen: &Path) -> bool {
    let mut probe = Command::new(limen);
    probe
        .arg("--features")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    clean_env(&mut probe, false);
    let Ok(mut child) = spawn(probe) else {
        return false;
    };
    let said = lines_of_quietly(&mut child);
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            // The reader has every line once the pipe is closed.
            let mut kiosk = false;
            while let Ok(line) = said.recv_timeout(Duration::from_secs(1)) {
                kiosk |= line.trim() == "kiosk";
            }
            return status.success() && kiosk;
        }
        if Instant::now() > end {
            stop(&mut child, Duration::from_millis(200));
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Lines of a child's standard output, handed over and not said again.
fn lines_of_quietly(child: &mut Child) -> Receiver<String> {
    let (tx, rx) = channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    rx
}

/// limen's arguments in kiosk mode, the greeter's after `--kiosk --`.
fn kiosk_args(cli: &Cli, greeter: &Path, limen_config: &Path, socket: &Path) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = vec!["--backend".into(), cli.backend.clone().into(), "--socket".into()];
    args.push(socket.into());
    args.extend(["--config-dir".into(), limen_config.into()]);
    args.extend(cli.limen_args.iter().map(Into::into));
    args.extend(["--kiosk".into(), "--".into(), greeter.into(), "--config-dir".into()]);
    args.push(cli.config_dir.clone().into());
    // limen exits when the greeter does, keeping its last frame: no need to
    // linger after greetd said yes (a `--linger` given after -- wins).
    args.extend(["--linger".into(), "0".into()]);
    args.extend(cli.greeter_args.iter().map(Into::into));
    args
}

/// Kiosk mode: limen runs the greeter as its only client and exits with
/// its status (see the module's documentation).
fn run_kiosk(cli: &Cli, limen_path: &Path, dir: &Path) -> Result<ExitCode, String> {
    let limen_config = keyboard::limen_config(&cli.config_dir, cli.keyboard_file.as_deref(), dir)
        .map_err(|e| format!("cannot write limen's settings in {}: {e}", dir.display()))?;
    let socket = dir.join("wayland");
    let greeter = program(cli.greeter.as_deref(), "victi-greeter");
    let mut limen = Command::new(limen_path);
    limen
        .args(kiosk_args(cli, &greeter, &limen_config, &socket))
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    clean_env(&mut limen, cli.keep_session_bus);
    let mut limen = spawn(limen).map_err(|e| format!("cannot start limen: {e}"))?;
    println!("kiosk: limen runs victi-greeter");
    // limen's lines and the greeter's (it shares limen's standard output),
    // said again on ours: greetd's journal.
    let said = lines_of(&mut limen, "");
    let mut unlinked = false;
    loop {
        while let Ok(line) = said.try_recv() {
            if line == "ready" && !unlinked {
                unlinked = true;
                close_the_door(&socket);
            }
        }
        if STOP.load(Ordering::SeqCst) {
            // limen passes it on to the greeter and waits for it (10 s at
            // most, then kills it).
            stop(&mut limen, Duration::from_secs(12));
            return Ok(ExitCode::SUCCESS);
        }
        match limen.try_wait() {
            Ok(Some(status)) if status.success() => {
                println!("session next");
                return Ok(ExitCode::SUCCESS);
            }
            Ok(Some(status)) => {
                // The greeter's status (128 + a signal that ended it), or
                // limen's own failure. greetd 0.10 then exits too ("greeter
                // exited without creating a session") and its service
                // manager starts it again (greetd.service: Restart=always).
                eprintln!("victi-greeter-session: limen exited ({status}): the login screen ended without a login");
                return Ok(exit_code(status));
            }
            Ok(None) => {}
            Err(e) => return Err(format!("cannot wait for limen: {e}")),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Once the greeter is connected (it says `ready`), limen's socket files
/// go: limen keeps the connection, and no other program, not even one of
/// the greeter's user, can make one (limen never makes another for the
/// greeter; it removes nothing it still needs).
fn close_the_door(socket: &Path) {
    let wm = PathBuf::from(format!("{}-wm", socket.display()));
    for path in [socket, wm.as_path()] {
        if let Err(e) = std::fs::remove_file(path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("victi-greeter-session: cannot remove {}: {e}", path.display());
        }
    }
    println!("sockets closed: the greeter is limen's only client");
}

/// A child's failure as ours: its code (1 to 255), or 128 + the signal.
fn exit_code(status: std::process::ExitStatus) -> ExitCode {
    use std::os::unix::process::ExitStatusExt;
    let code = status.code().or_else(|| status.signal().map(|s| 128 + s)).unwrap_or(1);
    ExitCode::from(code.clamp(1, 255) as u8)
}

fn run(cli: &Cli, dir: &Path) -> Result<ExitCode, String> {
    let limen = program(cli.limen.as_deref(), "limen");
    if !cli.no_kiosk && has_kiosk(&limen) {
        return run_kiosk(cli, &limen, dir);
    }
    if !cli.no_kiosk {
        println!("limen has no kiosk mode: starting it and the greeter apart");
    }
    run_apart(cli, &limen, dir)
}

/// limen and the greeter apart: limen on a socket of ours, the greeter once
/// it takes connections, limen stopped first at the end (see the module's
/// documentation).
fn run_apart(cli: &Cli, limen_path: &Path, dir: &Path) -> Result<ExitCode, String> {
    let localed = cli
        .keyboard_file
        .clone()
        .unwrap_or_else(|| PathBuf::from(LOCALED_KEYBOARD));
    let limen_config = keyboard::limen_config(&cli.config_dir, Some(&localed), dir)
        .map_err(|e| format!("cannot write limen's settings in {}: {e}", dir.display()))?;
    let socket = dir.join("wayland");
    let mut limen = Command::new(limen_path);
    limen
        .args(["--backend", &cli.backend, "--socket"])
        .arg(&socket)
        .arg("--config-dir")
        .arg(&limen_config)
        .args(&cli.limen_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    clean_env(&mut limen, cli.keep_session_bus);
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
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    clean_env(&mut greeter, cli.keep_session_bus);
    greeter.env("WAYLAND_DISPLAY", &socket);
    let mut greeter = match spawn(greeter) {
        Ok(g) => g,
        Err(e) => {
            stop(&mut limen, Duration::from_secs(2));
            return Err(format!("cannot start victi-greeter: {e}"));
        }
    };
    let said = lines_of(&mut greeter, "");
    let mut started = false;
    let mut unlinked = false;
    loop {
        while let Ok(line) = said.try_recv() {
            if line == "started" {
                started = true;
            }
            if line == "ready" && !unlinked {
                unlinked = true;
                close_the_door(&socket);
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
            return Ok(exit_code(status));
        }
        if let Ok(Some(status)) = limen.try_wait() {
            eprintln!("victi-greeter-session: limen exited ({status})");
            stop(&mut greeter, Duration::from_secs(2));
            return Ok(ExitCode::FAILURE);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `set-face ID|none [--config-dir DIR]`.
fn set_face(args: &[String]) -> ExitCode {
    let mut config_dir = PathBuf::from("/etc/victi");
    let mut id = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--config-dir" => match it.next() {
                Some(d) => config_dir = PathBuf::from(d),
                None => {
                    eprintln!("victi-greeter-session: --config-dir needs a value");
                    return ExitCode::from(2);
                }
            },
            other if id.is_none() && !other.starts_with('-') => id = Some(other.to_owned()),
            other => {
                eprintln!("victi-greeter-session: set-face: unknown argument '{other}'");
                return ExitCode::from(2);
            }
        }
    }
    let Some(id) = id else {
        eprintln!("victi-greeter-session: set-face needs a look's id, or none");
        return ExitCode::from(2);
    };
    match choice::set(&config_dir, &id) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("victi-greeter-session: set-face {id}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("set-face") {
        return set_face(&args[1..]);
    }
    let cli = match parse_args(args) {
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
        assert_eq!(cli.keyboard_file, None);
        assert!(!cli.no_kiosk && !cli.keep_session_bus);
        let cli = parse_args(args(&["--no-kiosk", "--keep-session-bus", "--keyboard-file", "/k"]))
            .unwrap()
            .unwrap();
        assert!(cli.no_kiosk && cli.keep_session_bus);
        assert_eq!(cli.keyboard_file, Some(PathBuf::from("/k")));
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

    /// limen's command line in kiosk mode: its sockets in the private
    /// directory, the greeter after `--kiosk --` with the system's settings,
    /// no lingering unless asked for, the greeter's own options last.
    #[test]
    fn kiosk_mode_runs_the_greeter_as_limens_only_client() {
        let cli = parse_args(args(&[
            "--backend",
            "headless",
            "--limen-arg",
            "--size",
            "--limen-arg",
            "800x600",
            "--",
            "--no-power",
            "--linger",
            "100",
        ]))
        .unwrap()
        .unwrap();
        let got: Vec<String> = kiosk_args(
            &cli,
            Path::new("/usr/bin/victi-greeter"),
            Path::new("/etc/victi"),
            Path::new("/run/user/964/victi-greeter-session.abc/wayland"),
        )
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
        assert_eq!(
            got,
            [
                "--backend",
                "headless",
                "--socket",
                "/run/user/964/victi-greeter-session.abc/wayland",
                "--config-dir",
                "/etc/victi",
                "--size",
                "800x600",
                "--kiosk",
                "--",
                "/usr/bin/victi-greeter",
                "--config-dir",
                "/etc/victi",
                "--linger",
                "0",
                "--no-power",
                "--linger",
                "100",
            ]
        );
    }

    fn fake_limen(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Kiosk mode only where `limen --features` says so; a limen that
    /// fails, says nothing of it, or hangs, is started the old way.
    #[test]
    fn kiosk_mode_is_found_by_limens_features() {
        let dir = tempfile::tempdir().unwrap();
        let with = fake_limen(dir.path(), "with", "printf 'state-file\\nkiosk\\nxwayland\\n'");
        let without = fake_limen(dir.path(), "without", "printf 'state-file\\nxwayland\\n'");
        let failing = fake_limen(dir.path(), "failing", "echo kiosk; exit 2");
        let hanging = fake_limen(dir.path(), "hanging", "exec sleep 30");
        assert!(has_kiosk(&with));
        assert!(!has_kiosk(&without));
        assert!(!has_kiosk(&failing));
        let begun = Instant::now();
        assert!(!has_kiosk(&hanging));
        assert!(begun.elapsed() < Duration::from_secs(8));
        assert!(!has_kiosk(Path::new("/nonexistent/limen")));
    }

    /// What the wrapper's children never inherit: another compositor, an X
    /// display, limen's own variables, and (unless kept) the session bus.
    #[test]
    fn children_get_a_clean_environment() {
        let run = |keep: bool| {
            let mut c = Command::new("env");
            c.env("WAYLAND_DISPLAY", "wayland-1")
                .env("WAYLAND_SOCKET", "5")
                .env("DISPLAY", ":0")
                .env("LIMEN_WM_DISPLAY", "wayland-1-wm")
                .env("LIMEN_SOCKET", "wayland-9")
                .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/964/bus")
                .env("GREETD_SOCK", "/run/greetd.sock");
            clean_env(&mut c, keep);
            String::from_utf8(c.output().unwrap().stdout).unwrap()
        };
        let env = run(false);
        // limen's own variables are the two it gives its clients; others
        // named LIMEN_ are the caller's settings (LIMEN_TEST_GPU of a test
        // run, LIMEN_BIN of scaena's tests), not this test's to judge.
        for var in [
            "WAYLAND_DISPLAY=",
            "WAYLAND_SOCKET=",
            "DISPLAY=",
            "LIMEN_WM_DISPLAY=",
            "LIMEN_SOCKET=",
            "DBUS_SESSION_BUS_ADDRESS=",
        ] {
            assert!(!env.lines().any(|l| l.starts_with(var)), "{var} inherited: {env}");
        }
        // greetd's socket is the greeter's way to greetd: kept.
        assert!(env.lines().any(|l| l == "GREETD_SOCK=/run/greetd.sock"));
        assert!(run(true).lines().any(|l| l.starts_with("DBUS_SESSION_BUS_ADDRESS=")));
    }

    #[test]
    fn a_failure_is_passed_on_as_a_shell_says_it() {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(exit_code(std::process::ExitStatus::from_raw(3 << 8)), ExitCode::from(3));
        // SIGSEGV (11): 139, as limen reports a greeter that crashed.
        assert_eq!(exit_code(std::process::ExitStatus::from_raw(11)), ExitCode::from(139));
        assert_eq!(
            exit_code(std::process::ExitStatus::from_raw(139 << 8)),
            ExitCode::from(139)
        );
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
