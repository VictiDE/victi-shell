//! The sessions one can log in to: the desktop entries display managers
//! read, `wayland-sessions/*.desktop` and `xsessions/*.desktop` in each
//! data directory (`$XDG_DATA_DIRS`, else `/usr/local/share` and
//! `/usr/share`), and what greetd is told to run for one.
//!
//! An entry is listed when it is an application (`Type=Application`, or
//! `XSession` as some X entries say), is not `Hidden` or `NoDisplay`, has an
//! `Exec`, and its `TryExec` (if any) is a program that is there. The first
//! data directory that has an entry of a name wins. VictiDE (`victi.desktop`)
//! comes first; then the rest by name.
//!
//! greetd runs the command through `/bin/sh -c "exec CMD"`, with its words
//! joined by spaces, after `/etc/profile` and `~/.profile` (greetd's
//! `source_profile`). So each word is quoted for the shell here. A Wayland
//! session runs its `Exec` as it is; an X session runs inside the X wrapper
//! (`startx /usr/bin/env` by default, as other greetd greeters do), and is
//! only listed when the wrapper's program is there. Every session gets the
//! variables a display manager gives it, which greetd hands to PAM before
//! the session opens (so logind records them): `XDG_SESSION_TYPE`,
//! `XDG_CURRENT_DESKTOP` (the entry's `DesktopNames`, `:`-separated, else
//! its name), `XDG_SESSION_DESKTOP` and `DESKTOP_SESSION` (the entry's name).
//!
//! With `--login-shell` the command runs through the user's login shell
//! (`$SHELL`, which greetd sets from the account), as SDDM's
//! `wayland-session` script does: bash and zsh with `--login`, fish with
//! `--login` too, anything else as it is. So what a user's shell profile
//! sets (`~/.bash_profile`, fish's `config.fish`: `PATH` and the rest) is in
//! the session, as it is under SDDM; greetd itself reads only `/etc/profile`
//! and `~/.profile`, with `/bin/sh`.

use std::path::{Path, PathBuf};

// The reading of `Exec=` lines.
#[path = "exec.rs"]
mod exec;

/// The id of VictiDE's own entry (`data/victi.desktop` of victi-session).
pub const VICTI: &str = "victi";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Wayland,
    X11,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Wayland => "wayland",
            Kind::X11 => "x11",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The file's name without `.desktop`.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// `Exec`, as words.
    pub exec: Vec<String>,
    pub desktop_names: Vec<String>,
    pub path: PathBuf,
}

/// How sessions are started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrappers {
    /// Put before a Wayland session's command (none by default).
    pub wayland: Vec<String>,
    /// Put before an X session's command.
    pub x11: Vec<String>,
    /// Run the session's command (after the wrapper) through the user's
    /// login shell ([`LOGIN_SHELL`]).
    pub login_shell: bool,
}

/// `/bin/sh -c LOGIN_SHELL greeter-login-shell CMD...` runs CMD in the user's
/// login shell: what SDDM's `wayland-session` does, without sourcing
/// `/etc/profile` and `~/.profile` again (greetd did).
pub const LOGIN_SHELL: &str = r#"case "${SHELL##*/}" in bash|zsh) exec "$SHELL" --login -c 'exec "$@"' - "$@" ;; fish) exec "$SHELL" --login -c 'exec $argv' "$@" ;; *) exec "$@" ;; esac"#;

impl Default for Wrappers {
    fn default() -> Self {
        Self {
            wayland: Vec::new(),
            x11: vec!["startx".to_owned(), "/usr/bin/env".to_owned()],
            login_shell: false,
        }
    }
}

/// The directories to look in: `wayland-sessions` and `xsessions` of each
/// data directory, in order.
pub fn dirs(xdg_data_dirs: Option<&str>) -> Vec<(PathBuf, Kind)> {
    let data: Vec<PathBuf> = match xdg_data_dirs.filter(|d| !d.trim().is_empty()) {
        Some(d) => d.split(':').filter(|p| p.starts_with('/')).map(PathBuf::from).collect(),
        None => vec![PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")],
    };
    let mut out = Vec::new();
    for kind in [Kind::Wayland, Kind::X11] {
        for d in &data {
            out.push((
                d.join(match kind {
                    Kind::Wayland => "wayland-sessions",
                    Kind::X11 => "xsessions",
                }),
                kind,
            ));
        }
    }
    out
}

/// The general escapes of a desktop entry's string values.
fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The locale's names for a localised key, most precise first: `de_AT`,
/// `de`, from `LC_ALL`, `LC_MESSAGES` or `LANG`.
pub fn locale_names(lang: Option<&str>) -> Vec<String> {
    let Some(lang) = lang.filter(|l| !l.is_empty() && *l != "C" && *l != "POSIX") else {
        return Vec::new();
    };
    let base = lang.split(['.', '@']).next().unwrap_or(lang);
    let mut out = vec![base.to_owned()];
    if let Some((ll, _)) = base.split_once('_') {
        out.push(ll.to_owned());
    }
    out
}

/// Whether `program` can be run: an absolute path that is an executable
/// file, or a name found so in `path`.
pub fn found(program: &str, path: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let runnable = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if program.contains('/') {
        return program.starts_with('/') && runnable(Path::new(program));
    }
    path.split(':')
        .filter(|d| !d.is_empty())
        .any(|d| runnable(&Path::new(d).join(program)))
}

/// Reads one entry. `None` with the reason when it is not to be listed.
pub fn parse(text: &str, id: &str, kind: Kind, path: &Path, langs: &[String], search: &str) -> Result<Session, String> {
    let mut in_entry = false;
    let mut keys: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            keys.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let get = |k: &str| keys.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    let yes = |k: &str| get(k).is_some_and(|v| v == "true");
    match get("Type") {
        None | Some("Application") | Some("XSession") => {}
        Some(other) => return Err(format!("Type={other}")),
    }
    if yes("Hidden") || yes("NoDisplay") {
        return Err("hidden".into());
    }
    if let Some(try_exec) = get("TryExec").map(unescape)
        && !found(&try_exec, search)
    {
        return Err(format!("TryExec {try_exec} is not there"));
    }
    let exec = get("Exec").ok_or("no Exec")?;
    let exec = exec::parse_exec(&unescape(exec))?;
    let name = langs
        .iter()
        .find_map(|l| get(&format!("Name[{l}]")))
        .or_else(|| get("Name"))
        .map(unescape)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| id.to_owned());
    let desktop_names = get("DesktopNames")
        .map(|v| {
            unescape(v)
                .split(';')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Ok(Session {
        id: id.to_owned(),
        name,
        kind,
        exec,
        desktop_names,
        path: path.to_owned(),
    })
}

/// Every session in `dirs`, VictiDE first, then by name; an X session only
/// if the X wrapper's program is there.
pub fn list(dirs: &[(PathBuf, Kind)], langs: &[String], search: &str, wrappers: &Wrappers) -> Vec<Session> {
    let x_ok = wrappers.x11.first().is_some_and(|p| found(p, search));
    let mut out: Vec<Session> = Vec::new();
    for (dir, kind) in dirs {
        if *kind == Kind::X11 && !x_ok {
            continue;
        }
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
            .collect();
        files.sort();
        for path in files {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if out.iter().any(|s| s.id == id && s.kind == *kind) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            match parse(&text, &id, *kind, &path, langs, search) {
                Ok(s) => out.push(s),
                Err(why) => eprintln!("victi-greeter: not listing {}: {why}", path.display()),
            }
        }
    }
    // The same name as Wayland and as X: say which is which.
    let names: Vec<(String, Kind)> = out.iter().map(|s| (s.name.clone(), s.kind)).collect();
    for s in &mut out {
        if s.kind == Kind::X11 && names.iter().any(|(n, k)| *n == s.name && *k == Kind::Wayland) {
            s.name = format!("{} (X11)", s.name);
        }
    }
    out.sort_by(|a, b| {
        (a.id != VICTI, a.kind, a.name.to_lowercase()).cmp(&(b.id != VICTI, b.kind, b.name.to_lowercase()))
    });
    out
}

/// A word as the shell reads it back: itself if it is plain, else in single
/// quotes.
pub fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// What greetd's `start_session` is given for `s`: the command (each word
/// quoted, since greetd joins them for `sh -c`) and the environment.
pub fn command(s: &Session, wrappers: &Wrappers) -> (Vec<String>, Vec<String>) {
    let wrapper = match s.kind {
        Kind::Wayland => &wrappers.wayland,
        Kind::X11 => &wrappers.x11,
    };
    let login: &[&str] = if wrappers.login_shell {
        &["/bin/sh", "-c", LOGIN_SHELL, "greeter-login-shell"]
    } else {
        &[]
    };
    let cmd = wrapper
        .iter()
        .map(String::as_str)
        .chain(login.iter().copied())
        .chain(s.exec.iter().map(String::as_str))
        .map(quote)
        .collect();
    let desktops = if s.desktop_names.is_empty() {
        s.id.clone()
    } else {
        s.desktop_names.join(":")
    };
    let env = vec![
        format!("XDG_SESSION_TYPE={}", s.kind.name()),
        format!("XDG_CURRENT_DESKTOP={desktops}"),
        format!("XDG_SESSION_DESKTOP={}", s.id),
        format!("DESKTOP_SESSION={}", s.id),
    ];
    (cmd, env)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VICTI_ENTRY: &str = "[Desktop Entry]\nName=VictiDE\nComment=The VictiDE Wayland desktop\nExec=victi-session\nTryExec=victi-session\nType=Application\nDesktopNames=victi;X-victi;\n";

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }

    fn bin(dir: &Path, name: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn victi_sessions_entry_is_read() {
        let dir = tempfile::tempdir().unwrap();
        bin(dir.path(), "victi-session");
        let search = dir.path().to_str().unwrap();
        let s = parse(
            VICTI_ENTRY,
            "victi",
            Kind::Wayland,
            Path::new("/x/victi.desktop"),
            &[],
            search,
        )
        .unwrap();
        assert_eq!(s.name, "VictiDE");
        assert_eq!(s.exec, ["victi-session"]);
        assert_eq!(s.desktop_names, ["victi", "X-victi"]);
        let (cmd, env) = command(&s, &Wrappers::default());
        assert_eq!(cmd, ["victi-session"]);
        assert_eq!(
            env,
            [
                "XDG_SESSION_TYPE=wayland",
                "XDG_CURRENT_DESKTOP=victi:X-victi",
                "XDG_SESSION_DESKTOP=victi",
                "DESKTOP_SESSION=victi"
            ]
        );
        // Without the program it is not listed.
        assert!(parse(VICTI_ENTRY, "victi", Kind::Wayland, Path::new("/x"), &[], "/nowhere").is_err());
        // The repository's own entry, if this checkout sits beside victi-session.
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../victi-session/data/victi.desktop");
        if let Ok(text) = std::fs::read_to_string(&real) {
            assert_eq!(
                text, VICTI_ENTRY,
                "victi-session's data/victi.desktop changed: check this test"
            );
        }
    }

    #[test]
    fn what_is_not_listed() {
        let p = Path::new("/x");
        let ok = "[Desktop Entry]\nName=A\nExec=a\n";
        assert!(parse(ok, "a", Kind::Wayland, p, &[], "").is_ok());
        assert!(
            parse(
                "[Desktop Entry]\nName=A\nExec=a\nHidden=true\n",
                "a",
                Kind::Wayland,
                p,
                &[],
                ""
            )
            .is_err()
        );
        assert!(
            parse(
                "[Desktop Entry]\nName=A\nExec=a\nNoDisplay=true\n",
                "a",
                Kind::Wayland,
                p,
                &[],
                ""
            )
            .is_err()
        );
        assert!(
            parse(
                "[Desktop Entry]\nName=A\nType=Link\nExec=a\n",
                "a",
                Kind::Wayland,
                p,
                &[],
                ""
            )
            .is_err()
        );
        assert!(parse("[Desktop Entry]\nName=A\n", "a", Kind::Wayland, p, &[], "").is_err());
        assert!(parse("[Desktop Entry]\nName=A\nExec=\"open\n", "a", Kind::Wayland, p, &[], "").is_err());
        // Keys of another group do not count.
        assert!(
            parse(
                "[Other]\nExec=a\n[Desktop Entry]\nName=A\n",
                "a",
                Kind::Wayland,
                p,
                &[],
                ""
            )
            .is_err()
        );
        assert!(
            parse(
                "[Desktop Entry]\nExec=a\n[Desktop Action x]\nNoDisplay=true\n",
                "a",
                Kind::X11,
                p,
                &[],
                ""
            )
            .is_ok()
        );
        assert!(parse("[Desktop Entry]\nType=XSession\nExec=a\n", "a", Kind::X11, p, &[], "").is_ok());
    }

    #[test]
    fn names_follow_the_locale_and_exec_its_quoting() {
        let text = "[Desktop Entry]\nName=Plasma (Wayland)\nName[de]=Plasma (Wayland) DE\nName[de_AT]=Plasma AT\nExec=/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland\nDesktopNames=KDE\n";
        let p = Path::new("/x");
        let langs = locale_names(Some("de_AT.UTF-8"));
        assert_eq!(langs, ["de_AT", "de"]);
        assert_eq!(
            parse(text, "plasma", Kind::Wayland, p, &langs, "").unwrap().name,
            "Plasma AT"
        );
        let langs = locale_names(Some("de_CH.UTF-8@euro"));
        assert_eq!(
            parse(text, "plasma", Kind::Wayland, p, &langs, "").unwrap().name,
            "Plasma (Wayland) DE"
        );
        assert!(locale_names(Some("C")).is_empty() && locale_names(None).is_empty());
        let s = parse(text, "plasma", Kind::Wayland, p, &[], "").unwrap();
        assert_eq!(s.exec.len(), 2);
        let (_, env) = command(&s, &Wrappers::default());
        assert!(env.contains(&"XDG_CURRENT_DESKTOP=KDE".to_owned()));
        let quoted = "[Desktop Entry]\nExec=sh -c \"echo \\\\\"a b\\\\\" $X\" %U\nName=Q\\sR\n";
        let s = parse(quoted, "q", Kind::Wayland, p, &[], "").unwrap();
        assert_eq!(s.name, "Q R");
        assert_eq!(s.exec, ["sh", "-c", "echo \"a b\" $X"]);
        let (cmd, _) = command(&s, &Wrappers::default());
        assert_eq!(cmd, ["sh", "-c", "'echo \"a b\" $X'"]);
    }

    #[test]
    fn the_shell_reads_back_every_word() {
        for word in [
            "plain",
            "/usr/bin/x",
            "a b",
            "it's",
            "$HOME",
            "`x`",
            "",
            "a\"b",
            "semi;colon",
            "ünï",
        ] {
            let out = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf %s {}", quote(word)))
                .output()
                .unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), word);
        }
    }

    /// The command greetd would run (`sh -c "exec WORDS"`, words joined by
    /// spaces) with `SHELL` and `HOME` set: what the session printed.
    fn run_as_greetd(cmd: &[String], shell: &str, home: &Path) -> String {
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("exec {}", cmd.join(" ")))
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("SHELL", shell)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home)
            .output()
            .unwrap();
        assert!(out.status.success(), "{shell}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// `--login-shell`: the session's words reach it whole through the
    /// user's login shell (sh, bash, zsh, fish: those that are here), after
    /// the session wrapper, and the shell's login profile is read.
    #[test]
    fn the_login_shell_runs_the_session() {
        let home = tempfile::tempdir().unwrap();
        let s = Session {
            id: "t".into(),
            name: "T".into(),
            kind: Kind::Wayland,
            exec: vec![
                "printf".into(),
                "[%s]".into(),
                "a b".into(),
                "it's".into(),
                "$HOME".into(),
            ],
            desktop_names: vec![],
            path: PathBuf::from("/x/t.desktop"),
        };
        let wrappers = Wrappers {
            wayland: vec!["/usr/bin/env".into(), "GREETER_TEST=1".into()],
            login_shell: true,
            ..Wrappers::default()
        };
        let (cmd, _) = command(&s, &wrappers);
        assert_eq!(cmd[..4], ["/usr/bin/env", "GREETER_TEST=1", "/bin/sh", "-c"]);
        assert_eq!(cmd[5], "greeter-login-shell");
        let want = "[a b][it's][$HOME]";
        assert_eq!(run_as_greetd(&cmd, "/bin/sh", home.path()), want);
        assert_eq!(run_as_greetd(&cmd, "/usr/bin/nologin", home.path()), want);
        // A login shell reads its profile: bash's ~/.bash_profile says so.
        std::fs::write(home.path().join(".bash_profile"), "printf 'profile '\n").unwrap();
        std::fs::write(home.path().join(".zprofile"), "printf 'profile '\n").unwrap();
        std::fs::create_dir_all(home.path().join("fish")).unwrap();
        std::fs::write(
            home.path().join("fish/config.fish"),
            "status is-login; and printf 'profile '\n",
        )
        .unwrap();
        for shell in ["/bin/bash", "/usr/bin/zsh", "/usr/bin/fish"] {
            if !Path::new(shell).exists() {
                eprintln!("{shell} is not here: not tried");
                continue;
            }
            let got = run_as_greetd(&cmd, shell, home.path());
            // A system-wide profile may print something of its own first.
            assert!(got.ends_with(&format!("profile {want}")), "{shell}: {got:?}");
        }
        // Without the option: the wrapper, then the command.
        let (plain, _) = command(
            &s,
            &Wrappers {
                login_shell: false,
                ..wrappers
            },
        );
        assert_eq!(plain[..3], ["/usr/bin/env", "GREETER_TEST=1", "printf"]);
    }

    #[test]
    fn sessions_are_found_and_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let path = dir.path().join("bin");
        bin(&path, "victi-session");
        bin(&path, "startx");
        write(&a.join("wayland-sessions"), "victi.desktop", VICTI_ENTRY);
        write(
            &a.join("wayland-sessions"),
            "sway.desktop",
            "[Desktop Entry]\nName=Sway\nExec=sway\n",
        );
        write(
            &b.join("wayland-sessions"),
            "sway.desktop",
            "[Desktop Entry]\nName=Sway from b\nExec=sway\n",
        );
        write(
            &b.join("wayland-sessions"),
            "aaa.desktop",
            "[Desktop Entry]\nName=Alpha\nExec=alpha\n",
        );
        write(&b.join("wayland-sessions"), "notes.txt", "not an entry");
        write(
            &b.join("xsessions"),
            "sway.desktop",
            "[Desktop Entry]\nName=Sway\nExec=sway-x\n",
        );
        write(
            &b.join("xsessions"),
            "i3.desktop",
            "[Desktop Entry]\nName=i3\nExec=i3\nType=XSession\n",
        );
        let data = format!("{}:{}:relative", a.display(), b.display());
        let d = dirs(Some(&data));
        assert_eq!(d.len(), 4);
        let search = path.to_str().unwrap();
        let s = list(&d, &[], search, &Wrappers::default());
        let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["VictiDE", "Alpha", "Sway", "i3", "Sway (X11)"]);
        let i3 = &s[3];
        let (cmd, env) = command(i3, &Wrappers::default());
        assert_eq!(cmd, ["startx", "/usr/bin/env", "i3"]);
        assert_eq!(env[0], "XDG_SESSION_TYPE=x11");
        // Without startx, no X sessions.
        let none = list(&d, &[], "/nowhere", &Wrappers::default());
        assert!(none.iter().all(|s| s.kind == Kind::Wayland));
        assert!(dirs(None)[0].0.ends_with("wayland-sessions"));
    }
}
