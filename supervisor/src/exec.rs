//! Starting programs loose from the shell (a session of its own, no input,
//! no output): what a screenshot's "Open" runs, the lock, Settings. A file
//! is opened in its type's default application, as `mimeapps.list` says
//! (`open_words`).
//!
//! The launcher's entries, terminal ones too, are scaena's (`apps.launch`,
//! with the terminal given as `--terminal`), with an activation token.

use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Starts a program loose from the shell: in a session of its own, with no
/// input or output, and reaped on a thread so it leaves no zombie.
pub fn spawn_detached(words: &[String]) -> std::io::Result<u32> {
    spawn(words, false, None, None, |_, _| {})
}

/// Starts a program loose from the shell like [`spawn_detached`], with an
/// xdg-activation token (`XDG_ACTIVATION_TOKEN`, and the older
/// `DESKTOP_STARTUP_ID`) so its window may take the focus; never one of the
/// shell's own environment, which is stale. `from`: the output it was
/// started from (the launcher's), where metator opens its windows
/// (`VICTI_LAUNCH_OUTPUT`, metator's `launch.rs`).
pub fn spawn_activated(words: &[String], token: Option<&str>, from: Option<&str>) -> std::io::Result<u32> {
    spawn(words, false, Some(token.unwrap_or("")), from, |_, _| {})
}

/// Starts a program loose from the shell like [`spawn_detached`], but with
/// its error output in the shell's log, and tells `exited` how it ended and
/// after how long (on the thread that reaps it).
pub fn spawn_watched(
    words: &[String],
    exited: impl FnOnce(ExitStatus, Duration) + Send + 'static,
) -> std::io::Result<u32> {
    spawn(words, true, None, None, exited)
}

/// Where a program started now from `output` opens its windows, for
/// metator: the output's name and the time, in milliseconds since the Unix
/// epoch (its windows go there if they come within a minute).
pub fn launch_vars(output: &str) -> [(&'static str, String); 2] {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    [
        ("VICTI_LAUNCH_OUTPUT", output.to_owned()),
        ("VICTI_LAUNCH_TIME", ms.to_string()),
    ]
}

fn spawn(
    words: &[String],
    log: bool,
    token: Option<&str>,
    from: Option<&str>,
    exited: impl FnOnce(ExitStatus, Duration) + Send + 'static,
) -> std::io::Result<u32> {
    let (program, args) = words
        .split_first()
        .ok_or_else(|| std::io::Error::other("nothing to run"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(if log { Stdio::inherit() } else { Stdio::null() });
    if let Some(t) = token {
        command
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID");
        if !t.is_empty() {
            command.env("XDG_ACTIVATION_TOKEN", t).env("DESKTOP_STARTUP_ID", t);
        }
    }
    // Where it was started from: said for this start, never the shell's own
    // (whatever started the shell said it long ago).
    command
        .env_remove("VICTI_LAUNCH_OUTPUT")
        .env_remove("VICTI_LAUNCH_TIME");
    if let Some(o) = from {
        command.envs(launch_vars(o));
    }
    // SAFETY: setsid is async-signal-safe and touches nothing of ours.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let started = Instant::now();
    let mut child = command.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            exited(status, started.elapsed());
        }
    });
    Ok(pid)
}

/// What opens a file: its type's default application, found as every
/// program following the freedesktop standards finds it (`mimeapps.list`,
/// read now, so a default chosen in Settings counts at once; victi-config's
/// `xdg`); `xdg-open` for a type the shell does not know, or one without a
/// default.
pub fn open_words(path: &str) -> Vec<String> {
    use victi_config::xdg::{self, Applications, Dirs, Locale};
    if let Some(t) = xdg::exec::guess_type(std::path::Path::new(path)) {
        let dirs = Dirs::from_env();
        let apps = Applications::load(&dirs, &Locale::from_env());
        if let Some(words) = xdg::open_command(&dirs, &apps, &[t], path) {
            return words;
        }
    }
    vec!["xdg-open".to_owned(), path.to_owned()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_no_known_type_is_left_to_xdg_open() {
        assert_eq!(open_words("/tmp/x.unknown-kind"), ["xdg-open", "/tmp/x.unknown-kind"]);
    }

    #[test]
    fn a_detached_program_runs_in_a_session_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("sid");
        let script = format!("ps -o sid= -p $$ > {}", out.display());
        let pid = spawn_detached(&["sh".into(), "-c".into(), script]).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !std::fs::read_to_string(&out).is_ok_and(|s| !s.trim().is_empty()) {
            assert!(std::time::Instant::now() < end, "the program did not run");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let sid: u32 = std::fs::read_to_string(&out).unwrap().trim().parse().unwrap();
        assert_eq!(sid, pid, "it leads a session of its own");
    }

    #[test]
    fn an_activated_program_gets_the_token_and_no_stale_one() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("env");
        let script = format!("echo \"$XDG_ACTIVATION_TOKEN $DESKTOP_STARTUP_ID\" > {}", out.display());
        let read = || {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                if let Ok(s) = std::fs::read_to_string(&out)
                    && s.ends_with('\n')
                {
                    let _ = std::fs::remove_file(&out);
                    return s;
                }
                assert!(std::time::Instant::now() < end, "the program did not run");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        spawn_activated(&["sh".into(), "-c".into(), script.clone()], Some("tok-123"), None).unwrap();
        assert_eq!(read(), "tok-123 tok-123\n");
        spawn_activated(&["sh".into(), "-c".into(), script], None, None).unwrap();
        assert_eq!(read(), " \n", "none of the shell's own");
    }

    #[test]
    fn a_watched_program_says_how_it_ended() {
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_watched(&["sh".into(), "-c".into(), "exit 3".into()], move |status, took| {
            let _ = tx.send((status.code(), took));
        })
        .unwrap();
        let (code, took) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(code, Some(3));
        assert!(took < Duration::from_secs(5));
        let missing = spawn_watched(&["victi-no-such-program-here".into()], |_, _| {});
        assert_eq!(missing.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn an_activated_program_is_told_the_output_it_was_started_from() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("env");
        let script = format!(
            "echo \"${{VICTI_LAUNCH_OUTPUT:-none}} ${{VICTI_LAUNCH_TIME:-none}}\" > {}",
            out.display()
        );
        let read = || {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                if let Ok(s) = std::fs::read_to_string(&out)
                    && s.ends_with('\n')
                {
                    let _ = std::fs::remove_file(&out);
                    return s;
                }
                assert!(std::time::Instant::now() < end, "the program did not run");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        let before = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        spawn_activated(&["sh".into(), "-c".into(), script.clone()], None, Some("DP-2")).unwrap();
        let got = read();
        let (output, time) = got.trim().split_once(' ').unwrap();
        assert_eq!(output, "DP-2");
        let ms: u128 = time.parse().unwrap();
        assert!(ms >= before && ms - before < 10_000, "{ms} after {before}");
        spawn_activated(&["sh".into(), "-c".into(), script], None, None).unwrap();
        assert_eq!(read(), "none none\n", "none of the shell's own");
    }
}
