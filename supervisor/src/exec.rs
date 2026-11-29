//! Starting programs loose from the shell (a session of its own, no input,
//! no output): what a screenshot's "Open" runs, and the lock.
//!
//! The launcher's entries, terminal ones too, are scaena's (`apps.launch`,
//! with the terminal given as `--terminal`), with an activation token.

use std::process::{Command, Stdio};

/// Starts a program loose from the shell: in a session of its own, with no
/// input or output, and reaped on a thread so it leaves no zombie.
pub fn spawn_detached(words: &[String]) -> std::io::Result<u32> {
    let (program, args) = words
        .split_first()
        .ok_or_else(|| std::io::Error::other("nothing to run"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe and touches nothing of ours.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
