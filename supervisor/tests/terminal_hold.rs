//! The updates' "Update…" (`victi-shell terminal -- victi-shell hold --
//! COMMAND`) with fake terminals, one for each way a terminal takes the
//! command it runs (`X-TerminalArgExec`: `-e` when the entry does not say,
//! `--`, or nothing): each runs the command, which says how it ended and
//! stays open until a key is pressed, and ends with the command's status.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn write_exec(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A fake terminal: checks the word before the command (`arg`, or none),
/// runs the command with its keys from the fifo `keys`, everything it says
/// into `screen`, and says when it closes and with what status.
fn fake_terminal(bin: &Path, name: &str, arg: Option<&str>) -> PathBuf {
    let path = bin.join(name);
    let check = match arg {
        Some(a) => {
            format!("[ \"$1\" = \"{a}\" ] || {{ echo \"{name}: not {a} but $1\" >> \"$SCREEN\"; exit 99; }}\nshift\n")
        }
        None => String::new(),
    };
    write_exec(
        &path,
        &format!("#!/bin/sh\n{check}\"$@\" < \"$KEYS\" >> \"$SCREEN\" 2>&1\necho \"closed $?\" >> \"$SCREEN\"\n"),
    );
    path
}

#[test]
fn update_stays_open_on_its_exit_status_until_a_key_in_every_terminal() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let (bin, apps, config) = (root.join("bin"), root.join("data/applications"), root.join("config"));
    for d in [&bin, &apps, &config] {
        std::fs::create_dir_all(d).unwrap();
    }
    // `victi-shell` inside the terminal is this one.
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_victi-shell"), bin.join("victi-shell")).unwrap();
    // The update: says something, then fails with 3.
    write_exec(
        &bin.join("fake-update"),
        "#!/bin/sh\necho 'pacman: 2 packages'\nexit 3\n",
    );
    let terminals = [
        ("dash-e", None, Some("-e")),
        ("dash-dash", Some("--"), Some("--")),
        ("bare", Some(""), None),
    ];
    for (name, exec_arg, expect) in terminals {
        let exe = fake_terminal(&bin, &format!("term-{name}"), expect);
        let mut entry = format!(
            "[Desktop Entry]\nType=Application\nName=Term {name}\nExec={}\nCategories=System;TerminalEmulator;\n",
            exe.display()
        );
        if let Some(a) = exec_arg {
            entry.push_str(&format!("X-TerminalArgExec={a}\n"));
        }
        std::fs::write(apps.join(format!("term-{name}.desktop")), entry).unwrap();
    }
    for (name, _, _) in terminals {
        std::fs::write(config.join("xdg-terminals.list"), format!("term-{name}.desktop\n")).unwrap();
        let keys = root.join(format!("keys-{name}"));
        let screen = root.join(format!("screen-{name}"));
        let c = std::ffi::CString::new(keys.to_str().unwrap()).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let mut terminal = Command::new(env!("CARGO_BIN_EXE_victi-shell"))
            .args(["terminal", "--", "victi-shell", "hold", "--", "fake-update"])
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_DATA_DIRS", root.join("none"))
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_CONFIG_DIRS", root.join("none"))
            .env("XDG_CURRENT_DESKTOP", "victi")
            .env("KEYS", &keys)
            .env("SCREEN", &screen)
            .spawn()
            .unwrap();
        // The fifo's other end, once the terminal has opened its own.
        let mut key_end = None;
        wait_for(&format!("{name}: the terminal's keys"), || {
            use std::os::unix::fs::OpenOptionsExt;
            key_end = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&keys)
                .ok();
            key_end.is_some() || terminal.try_wait().unwrap().is_some()
        });
        let mut key_end =
            key_end.unwrap_or_else(|| panic!("{name}: {}", std::fs::read_to_string(&screen).unwrap_or_default()));
        let said = || std::fs::read_to_string(&screen).unwrap_or_default();
        wait_for(&format!("{name}: the status"), || said().contains("Press any key"));
        let s = said();
        assert!(s.contains("pacman: 2 packages"), "{name}: {s}");
        assert!(s.contains("fake-update ended with exit status 3."), "{name}: {s}");
        // Open, however long nobody presses a key.
        std::thread::sleep(Duration::from_millis(800));
        assert!(!said().contains("closed"), "{name}: closed without a key: {}", said());
        assert!(terminal.try_wait().unwrap().is_none(), "{name}: the terminal ended");
        key_end.write_all(b"q").unwrap();
        drop(key_end);
        let status = terminal.wait().unwrap();
        assert!(status.success(), "{name}: {status}");
        let s = said();
        assert!(s.trim_end().ends_with("closed 3"), "{name}: {s}");
    }
}
