//! `victi-shell hold [--] COMMAND...`: runs COMMAND, then says how it ended
//! (its exit status, or the signal that ended it) and waits for a key before
//! it ends itself, with COMMAND's status. Run in a terminal
//! (`victi-shell terminal -- victi-shell hold -- sudo pacman -Syu`, the
//! updates' "Update…"), it keeps the window open on what the command said,
//! whatever the terminal: it is the terminal's command, so no terminal's own
//! way of staying open is needed.

use std::io::{Read, Write};
use std::process::{Command, ExitCode};

/// What the person is told when the command has ended.
pub fn ended_line(program: &str, status: &std::io::Result<std::process::ExitStatus>) -> (String, u8) {
    use std::os::unix::process::ExitStatusExt;
    match status {
        Ok(s) => match (s.code(), s.signal()) {
            (Some(0), _) => (format!("{program} ended: exit status 0 (it went well)."), 0),
            (Some(c), _) => (format!("{program} ended with exit status {c}."), c.clamp(1, 255) as u8),
            (None, Some(sig)) => (
                format!("{program} was ended by signal {sig}."),
                (128 + sig).clamp(1, 255) as u8,
            ),
            (None, None) => (format!("{program} ended."), 1),
        },
        Err(e) => (format!("{program} could not be started: {e}."), 127),
    }
}

/// Runs `command`, says how it ended on `out`, waits for a byte of `keys`
/// (or their end); the command's status. With `own_terminal`, Ctrl+C and
/// Ctrl+\ reach the command alone while it runs.
pub fn hold_with(command: &[String], keys: &mut dyn Read, out: &mut dyn Write, own_terminal: bool) -> u8 {
    let Some(program) = command.first() else {
        let _ = writeln!(out, "victi-shell hold: no command");
        return 2;
    };
    let status = Command::new(program).args(&command[1..]).spawn().and_then(|mut child| {
        // Ctrl+C goes to the command, not to this: it says how the command
        // ended and still waits.
        if own_terminal {
            ignore_interrupts();
        }
        child.wait()
    });
    let (line, code) = ended_line(program, &status);
    let _ = writeln!(out, "\n{line}\nPress any key to close this window.");
    let _ = out.flush();
    let mut b = [0u8; 1];
    let _ = keys.read(&mut b);
    code
}

fn ignore_interrupts() {
    // SAFETY: setting the disposition of two signals to "ignore".
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGQUIT, libc::SIG_IGN);
    }
}

/// The terminal, if stdin is one, made to give each key at once without
/// showing it (and back as it was when dropped).
struct OneKey(Option<libc::termios>);

impl OneKey {
    fn new() -> Self {
        // SAFETY: plain termios calls on stdin with a zeroed struct to fill.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::isatty(0) != 1 || libc::tcgetattr(0, &mut t) != 0 {
                return Self(None);
            }
            let old = t;
            t.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
            t.c_cc[libc::VMIN] = 1;
            t.c_cc[libc::VTIME] = 0;
            libc::tcsetattr(0, libc::TCSANOW, &t);
            Self(Some(old))
        }
    }
}

impl Drop for OneKey {
    fn drop(&mut self) {
        if let Some(t) = &self.0 {
            // SAFETY: the settings read from stdin, put back.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, t) };
        }
    }
}

pub fn hold(command: &[String]) -> ExitCode {
    struct Keys;
    impl Read for Keys {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            // Any typed ahead while the command ran is dropped: the key
            // that closes is one pressed after it ended.
            // SAFETY: flushing stdin's input queue.
            unsafe { libc::tcflush(0, libc::TCIFLUSH) };
            let _raw = OneKey::new();
            std::io::stdin().read(buf)
        }
    }
    ExitCode::from(hold_with(command, &mut Keys, &mut std::io::stdout(), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn it_says_how_the_command_ended_and_waits_for_a_key() {
        let mut out = Vec::new();
        let mut keys: &[u8] = b"x";
        assert_eq!(
            hold_with(&words(&["sh", "-c", "exit 3"]), &mut keys, &mut out, false),
            3
        );
        let said = String::from_utf8(out).unwrap();
        assert!(said.contains("sh ended with exit status 3."), "{said}");
        assert!(said.contains("Press any key"), "{said}");
        assert!(keys.is_empty(), "the key was not read");

        let mut out = Vec::new();
        assert_eq!(hold_with(&words(&["true"]), &mut &b"\n"[..], &mut out, false), 0);
        assert!(String::from_utf8(out).unwrap().contains("exit status 0"));

        let mut out = Vec::new();
        assert_eq!(
            hold_with(&words(&["sh", "-c", "kill -TERM $$"]), &mut &b"k"[..], &mut out, false),
            143
        );
        assert!(String::from_utf8(out).unwrap().contains("ended by signal 15"));

        let mut out = Vec::new();
        assert_eq!(
            hold_with(&words(&["/nonexistent/updater"]), &mut &b"k"[..], &mut out, false),
            127
        );
        assert!(String::from_utf8(out).unwrap().contains("could not be started"));
    }
}
