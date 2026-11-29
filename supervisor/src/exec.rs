//! Starting programs for the launcher: an `Exec=` line of a desktop entry
//! read as the Desktop Entry Specification says, and run detached from the
//! shell (a session of its own, no input, no output), in the terminal from
//! `[launcher] terminal` when the entry runs in one.
//!
//! Ordinary entries are started by scaena itself (`apps.launch`); only the
//! ones with `Terminal=true` come here, since the terminal is a setting of
//! the shell's.

use std::process::{Command, Stdio};

/// Splits an `Exec=` value into words, with its quoting, and drops the
/// field codes (`%f`, `%U`, …), which are for file managers; `%%` is a `%`.
pub fn parse_exec(exec: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        None => return Err(format!("an unclosed quote in Exec: {exec}")),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(e @ ('"' | '`' | '$' | '\\')) => word.push(e),
                            Some(other) => {
                                word.push('\\');
                                word.push(other);
                            }
                            None => return Err(format!("Exec ends inside a quote: {exec}")),
                        },
                        Some(other) => word.push(other),
                    }
                }
            }
            '%' => match chars.next() {
                Some('%') => {
                    word.push('%');
                    in_word = true;
                }
                // A field code: nothing (with `%f` alone as a word, no word).
                Some(_) => {}
                None => return Err(format!("Exec ends with a lone %: {exec}")),
            },
            c if c.is_whitespace() => {
                if in_word || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                in_word = false;
            }
            c => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word || !word.is_empty() {
        words.push(word);
    }
    if words.is_empty() {
        return Err("Exec is empty".to_owned());
    }
    Ok(words)
}

/// The command line for an entry that runs in a terminal: the terminal's
/// program and arguments, then the entry's.
pub fn in_terminal(terminal: &[String], exec: &str) -> Result<Vec<String>, String> {
    let mut words = terminal.to_vec();
    words.extend(parse_exec(exec)?);
    Ok(words)
}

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
    fn field_codes_are_dropped() {
        assert_eq!(parse_exec("firefox %u").unwrap(), ["firefox"]);
        assert_eq!(parse_exec("/usr/bin/gimp-2.10 %U").unwrap(), ["/usr/bin/gimp-2.10"]);
        assert_eq!(parse_exec("app --name=%c %%done").unwrap(), ["app", "--name=", "%done"]);
    }

    #[test]
    fn quotes_group_words() {
        assert_eq!(
            parse_exec(r#"sh -c "echo \"hi there\" \$HOME""#).unwrap(),
            ["sh", "-c", r#"echo "hi there" $HOME"#]
        );
        assert_eq!(
            parse_exec(r#""/opt/My App/run" --x"#).unwrap(),
            ["/opt/My App/run", "--x"]
        );
        assert_eq!(parse_exec(r#"echo """#).unwrap(), ["echo", ""]);
        assert!(parse_exec(r#"echo "open"#).is_err());
        assert!(parse_exec("  ").is_err());
    }

    #[test]
    fn a_terminal_entry_runs_in_the_configured_terminal() {
        let t = vec!["foot".to_owned()];
        assert_eq!(in_terminal(&t, "htop -d 10").unwrap(), ["foot", "htop", "-d", "10"]);
        let t = vec!["alacritty".to_owned(), "-e".to_owned()];
        assert_eq!(in_terminal(&t, "btop").unwrap(), ["alacritty", "-e", "btop"]);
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
}
