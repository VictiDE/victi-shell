//! Pending updates (Arch): `[updates]` of shell.toml. A count in the bar's
//! status island, a sheet listing them, "Update…" and "Later"; no updater.
//!
//! Updating a running system from a GUI is not safe (a library replaced
//! under a running shell, a kernel without its modules, a question pacman
//! asks that a button cannot answer), so the shell only counts: every
//! `interval` hours it runs `command` (pacman-contrib's `checkupdates`,
//! which syncs a private copy of the package databases: that is a request
//! to the mirrors, which is why `check` is off by default) and
//! `aur_command` if there is one, as the user, with the lowest priority.
//! "Update…" starts `action` (by default the default terminal with
//! `sudo pacman -Syu` in it, where the person reads what pacman says and
//! types their own password; `victi-shell hold` keeps it open once pacman
//! ends, on its exit status, until a key is pressed), and the count is
//! taken again once it ends.
//! The shell never runs anything as root: a `command` or an `action` whose
//! program is `sudo`, `doas`, `pkexec`, `su` or `run0` is refused (an
//! action opens a terminal, and sudo runs in there).
//!
//! It never looks while the connection is metered (NetworkManager's
//! `Metered`, yes or guessed yes) or while the machine runs on a battery
//! below 20 %; it tries again half an hour later. "Later" hides the count
//! until the list changes. A notification is sent only when the count
//! first becomes non-zero after the system was up to date (a look that
//! found none, by this shell or an earlier session's: the state file), not
//! on every look.
//!
//! What the bars are told ([`lines`]): `fact upd.count`, `fact upd.shown`,
//! `fact upd.more`, `text upd.list` (JSON, the first [`LISTED`]), `text
//! upd.note`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// The packages the bars are told of by name; the rest is a number.
pub const LISTED: usize = 8;
/// How long a look may take before it is given up.
pub const PATIENCE: Duration = Duration::from_secs(600);
/// How long a look held back (metered, low battery) or failed waits.
pub const RETRY: Duration = Duration::from_secs(1800);
/// The battery below which nothing is looked for, while discharging.
pub const LOW_BATTERY: f64 = 20.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "o")]
    pub old: String,
    #[serde(rename = "v")]
    pub new: String,
    #[serde(rename = "a")]
    pub aur: bool,
}

/// A line without the colours a helper may print.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI: ESC [ … final byte
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The updates a command printed: a line each, `name old -> new` as
/// checkupdates and the AUR helpers print them, or `name new`, or a bare
/// name. Lines that are not one (a helper's headings, `::` notes) are left
/// out.
pub fn parse(out: &str, aur: bool) -> Vec<Package> {
    let mut found = Vec::new();
    for line in out.lines() {
        let line = plain(line);
        let words: Vec<&str> = line.split_whitespace().collect();
        let package = match words.as_slice() {
            [] => continue,
            [first, ..] if first.starts_with("::") || first.starts_with("==>") || first.starts_with(':') => continue,
            [name, old, "->", new, ..] => (name, *old, *new),
            [name, new] => (name, "", *new),
            [name] => (name, "", ""),
            _ => continue,
        };
        let (name, old, new) = package;
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || "@._+-".contains(c)) {
            continue;
        }
        found.push(Package {
            name: (*name).to_owned(),
            old: old.to_owned(),
            new: new.to_owned(),
            aur,
        });
    }
    found
}

/// What a command's end says: the updates, or why there is no answer.
/// checkupdates exits 0 with updates, 2 without; an AUR helper's
/// `-Qua` exits 1 without any (paru, yay), so for `aur` a 1 with nothing
/// printed is none.
pub fn counted(code: Option<i32>, stdout: &str, stderr: &str, aur: bool) -> Result<Vec<Package>, String> {
    let why = || {
        let last = stderr.lines().rev().map(plain).find(|l| !l.trim().is_empty());
        match (last, code) {
            (Some(l), _) => l.trim().to_owned(),
            (None, Some(c)) => format!("it exited with {c}"),
            (None, None) => "it was stopped".to_owned(),
        }
    };
    match code {
        Some(0) => Ok(parse(stdout, aur)),
        Some(2) if !aur => Ok(Vec::new()),
        Some(1) if aur && parse(stdout, aur).is_empty() && stderr.trim().is_empty() => Ok(Vec::new()),
        _ => Err(why()),
    }
}

/// Programs that run what follows them as another user.
const ROOT_TOOLS: [&str; 5] = ["sudo", "doas", "pkexec", "su", "run0"];

/// Whether the shell would run something as root by running `words`.
pub fn as_root(words: &[String]) -> bool {
    words
        .first()
        .map(|w| w.rsplit('/').next().unwrap_or(w))
        .is_some_and(|p| ROOT_TOOLS.contains(&p))
}

/// Why a look is not made now: a metered connection, a battery below
/// 20 % that is discharging. `metered`: NetworkManager's word (None: no
/// NetworkManager); `battery`: the charge and whether it discharges.
pub fn held_back(metered: Option<bool>, battery: Option<(f64, bool)>) -> Option<&'static str> {
    if metered == Some(true) {
        return Some("the connection is metered");
    }
    if let Some((charge, discharging)) = battery
        && discharging
        && charge < LOW_BATTERY
    {
        return Some("the battery is below 20 %");
    }
    None
}

/// NetworkManager's `Metered` for the whole machine: yes (1) or guessed
/// yes (3) is metered. None without NetworkManager.
pub fn metered_now() -> Option<bool> {
    let conn = zbus::blocking::Connection::system().ok()?;
    let nm = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .ok()?;
    let m: u32 = nm.get_property("Metered").ok()?;
    Some(m == 1 || m == 3)
}

/// The battery as the kernel says it (`dir`: /sys/class/power_supply): the
/// lowest charge of the batteries, and whether the machine runs on them
/// (one discharging, and no mains supply online). None without a battery.
pub fn battery_now(dir: &Path) -> Option<(f64, bool)> {
    let read = |p: PathBuf| {
        std::fs::read_to_string(p)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default()
    };
    let mut lowest: Option<f64> = None;
    let mut discharging = false;
    let mut mains = false;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        match read(p.join("type")).as_str() {
            "Battery" => {
                // A peripheral's battery (a mouse) says scope Device.
                if read(p.join("scope")) == "Device" {
                    continue;
                }
                if let Ok(c) = read(p.join("capacity")).parse::<f64>() {
                    lowest = Some(lowest.map_or(c, |l: f64| l.min(c)));
                }
                discharging |= read(p.join("status")) == "Discharging";
            }
            "Mains" | "USB" => mains |= read(p.join("online")) == "1",
            _ => {}
        }
    }
    lowest.map(|c| (c, discharging && !mains))
}

/// Whether a notification is sent: the count first non-zero after the
/// system was up to date (`before`: the count of the last look that
/// worked, from this session or an earlier one).
pub fn tells(before: Option<usize>, now: usize) -> bool {
    before == Some(0) && now > 0
}

/// What tells two lists apart (for "Later": hidden until it changes).
pub fn signature(packages: &[Package]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in packages {
        (&p.name, &p.new).hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

/// What survives the session: `$XDG_STATE_HOME/victi-shell/updates.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The count of the last look that worked.
    pub count: Option<usize>,
    /// When it was (seconds since 1970).
    pub checked: Option<u64>,
    /// The list put off with "Later" ([`signature`]).
    pub later: Option<String>,
    /// The list of the last look, so the bar shows it at once after a login.
    pub packages: Vec<Package>,
}

impl Saved {
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
        Some(base.join("victi-shell/updates.json"))
    }

    pub fn load(path: &Path) -> Saved {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Written beside and renamed over, 0600 in a 0700 folder.
    pub fn store(&self, path: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        if let Some(dir) = path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(serde_json::to_string(self).unwrap_or_default().as_bytes())?;
        }
        std::fs::rename(&tmp, path)
    }

    /// How long until the next look is due (zero: now).
    pub fn due_in(&self, interval_hours: u32, now: SystemTime) -> Duration {
        let Some(at) = self.checked else { return Duration::ZERO };
        let now = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let next = at.saturating_add(u64::from(interval_hours) * 3600);
        Duration::from_secs(next.saturating_sub(now))
    }
}

/// What the bars show of it now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub packages: Vec<Package>,
    /// The count is hidden (off, put off with Later, or none).
    pub hidden: bool,
    /// A line under the count: when it was counted, or why not.
    pub note: String,
}

/// What the bars are told.
pub fn lines(v: &View) -> Vec<String> {
    let listed: Vec<&Package> = v.packages.iter().take(LISTED).collect();
    vec![
        format!("fact upd.count {}", v.packages.len()),
        format!("fact upd.more {}", v.packages.len().saturating_sub(LISTED)),
        format!(
            "text upd.list {}",
            serde_json::to_string(&listed).unwrap_or_else(|_| "[]".into())
        ),
        format!("text upd.note {}", crate::say::one_line(&v.note)),
        // Last: the bar shows the count once the rest has come.
        format!("fact upd.shown {}", !v.hidden && !v.packages.is_empty()),
    ]
}

/// The note under the count: when it was counted, local time.
pub fn checked_note(at: SystemTime) -> String {
    let secs = at.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // SAFETY: a `tm` of zeroes is a valid value of a plain C struct.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let t: libc::time_t = secs as libc::time_t;
    // SAFETY: localtime_r writes into `tm`, which lives here; `t` is a valid time_t.
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if !ok {
        return "Counted".to_owned();
    }
    format!("Counted at {:02}:{:02}", tm.tm_hour, tm.tm_min)
}

/// Runs a counting command as the user, at the lowest priority, with the C
/// locale (its lines are read), for at most [`PATIENCE`]: its exit code
/// (None: stopped or killed), what it printed and what it said.
pub fn run(words: &[String]) -> Result<(Option<i32>, String, String), String> {
    let (program, args) = words.split_first().ok_or("an empty command")?;
    let mut c = Command::new(program);
    c.args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setpriority is async-signal-safe and touches only the child.
        unsafe {
            c.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                Ok(())
            });
        }
    }
    let child = c.spawn().map_err(|e| format!("{program}: {e}"))?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("updates-wait".into())
        .spawn(move || {
            let _ = tx.send(child.wait_with_output());
        })
        .map_err(|e| e.to_string())?;
    match rx.recv_timeout(PATIENCE) {
        Ok(Ok(out)) => Ok((
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )),
        Ok(Err(e)) => Err(format!("{program}: {e}")),
        Err(_) => {
            // SAFETY: kill on the pid of our own child, which has not been
            // reaped (its waiter still waits on it).
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
            Err(format!(
                "{program} took longer than {} minutes",
                PATIENCE.as_secs() / 60
            ))
        }
    }
}

/// One look: `command`, then `aur_command` if there is one. The AUR's
/// failure leaves the system's count standing (said in the log).
pub fn look(config: &victi_config::UpdatesConfig) -> Result<Vec<Package>, String> {
    if as_root(&config.command) {
        return Err(format!(
            "[updates] command runs {} as root, which the shell never does",
            config.command[0]
        ));
    }
    let (code, out, err) = run(&config.command)?;
    let mut found = counted(code, &out, &err, false).map_err(|e| format!("{}: {e}", config.command[0]))?;
    if !config.aur_command.is_empty() {
        if as_root(&config.aur_command) {
            eprintln!("victi-shell: updates: [updates] aur_command would run as root; not run");
        } else {
            match run(&config.aur_command).and_then(|(c, o, e)| counted(c, &o, &e, true)) {
                Ok(aur) => found.extend(aur),
                Err(e) => eprintln!("victi-shell: updates: {}: {e}", config.aur_command[0]),
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, old: &str, new: &str) -> Package {
        Package {
            name: name.into(),
            old: old.into(),
            new: new.into(),
            aur: false,
        }
    }

    #[test]
    fn what_checkupdates_and_the_helpers_print_is_read() {
        let out = "linux 6.12.1.arch1-1 -> 6.12.2.arch1-1\nmesa 1:24.2.7-1 -> 1:24.3.0-1\n\n";
        assert_eq!(
            parse(out, false),
            [
                p("linux", "6.12.1.arch1-1", "6.12.2.arch1-1"),
                p("mesa", "1:24.2.7-1", "1:24.3.0-1")
            ]
        );
        // paru -Qua with colours, a heading and a note.
        let aur = ":: Looking for devel upgrades...\n\u{1b}[1mvisual-studio-code-bin\u{1b}[0m \u{1b}[31m1.95.0-1\u{1b}[0m -> \u{1b}[32m1.95.1-1\u{1b}[0m\n";
        let found = parse(aur, true);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].name.as_str(), found[0].new.as_str(), found[0].aur),
            ("visual-studio-code-bin", "1.95.1-1", true)
        );
        assert_eq!(
            parse("firefox 133.0-1\nbash\n", false),
            [p("firefox", "", "133.0-1"), p("bash", "", "")]
        );
        // Not a package's name: left out.
        assert!(parse("error: failed to synchronize all databases (unexpected error)\n", false).is_empty());
    }

    #[test]
    fn exit_codes_say_none_some_or_failed() {
        assert_eq!(counted(Some(2), "", "", false), Ok(vec![]));
        assert_eq!(counted(Some(0), "a 1 -> 2\n", "", false).unwrap().len(), 1);
        assert_eq!(
            counted(Some(1), "", "==> ERROR: Cannot fetch updates\n", false),
            Err("==> ERROR: Cannot fetch updates".into())
        );
        assert_eq!(counted(None, "", "", false), Err("it was stopped".into()));
        assert_eq!(counted(Some(7), "", "", false), Err("it exited with 7".into()));
        // An AUR helper with nothing to say exits 1.
        assert_eq!(counted(Some(1), "", "", true), Ok(vec![]));
        assert!(counted(Some(1), "", "error: no network", true).is_err());
    }

    #[test]
    fn nothing_runs_as_root() {
        let w = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(as_root(&w("sudo pacman -Syu")));
        assert!(as_root(&w("/usr/bin/pkexec pacman -Syu")));
        assert!(as_root(&w("run0 pacman -Syu")));
        assert!(!as_root(&w("checkupdates")));
        assert!(!as_root(&w("victi-shell terminal -- sudo pacman -Syu")));
        assert!(!as_root(&[]));
    }

    #[test]
    fn a_metered_connection_or_a_low_battery_holds_a_look_back() {
        assert_eq!(held_back(None, None), None);
        assert_eq!(held_back(Some(false), Some((90.0, true))), None);
        assert_eq!(held_back(Some(true), None), Some("the connection is metered"));
        assert_eq!(
            held_back(Some(false), Some((19.0, true))),
            Some("the battery is below 20 %")
        );
        // Charging, or on mains: no matter how low.
        assert_eq!(held_back(None, Some((5.0, false))), None);
        assert_eq!(held_back(None, Some((20.0, true))), None);
    }

    #[test]
    fn the_battery_is_read_as_the_kernel_says_it() {
        let dir = tempfile::tempdir().unwrap();
        let supply = |name: &str, files: &[(&str, &str)]| {
            let d = dir.path().join(name);
            std::fs::create_dir_all(&d).unwrap();
            for (f, v) in files {
                std::fs::write(d.join(f), format!("{v}\n")).unwrap();
            }
        };
        assert_eq!(battery_now(dir.path()), None);
        supply(
            "BAT0",
            &[("type", "Battery"), ("capacity", "17"), ("status", "Discharging")],
        );
        supply(
            "hidpp_battery_0",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("capacity", "3"),
                ("status", "Discharging"),
            ],
        );
        assert_eq!(
            battery_now(dir.path()),
            Some((17.0, true)),
            "a mouse's battery is not the machine's"
        );
        supply("AC", &[("type", "Mains"), ("online", "1")]);
        assert_eq!(battery_now(dir.path()), Some((17.0, false)));
        assert_eq!(battery_now(Path::new("/nonexistent/power_supply")), None);
    }

    #[test]
    fn a_notification_only_when_updates_come_after_none() {
        assert!(!tells(None, 5), "the first look ever: the count shows, nothing more");
        assert!(tells(Some(0), 1));
        assert!(!tells(Some(3), 5), "more of them: not again");
        assert!(!tells(Some(0), 0));
        assert!(!tells(Some(4), 0));
    }

    #[test]
    fn the_bars_are_told_the_count_and_the_first_eight() {
        let packages: Vec<Package> = (0..11).map(|i| p(&format!("pkg{i}"), "1", "2")).collect();
        let v = View {
            packages: packages.clone(),
            hidden: false,
            note: "Counted at 14:05".into(),
        };
        let l = lines(&v);
        assert_eq!(l[0], "fact upd.count 11");
        assert_eq!(l[1], "fact upd.more 3");
        let json: Vec<Package> = serde_json::from_str(l[2].strip_prefix("text upd.list ").unwrap()).unwrap();
        assert_eq!(json.len(), LISTED);
        assert!(
            l[2].contains("\"n\":\"pkg0\",\"o\":\"1\",\"v\":\"2\",\"a\":false"),
            "{}",
            l[2]
        );
        assert_eq!(l[3], "text upd.note Counted at 14:05");
        assert_eq!(l[4], "fact upd.shown true");
        let hidden = View {
            hidden: true,
            ..v.clone()
        };
        assert_eq!(lines(&hidden)[4], "fact upd.shown false");
        assert_eq!(lines(&View::default())[4], "fact upd.shown false");
        assert_eq!(signature(&packages), signature(&packages.clone()));
        assert_ne!(signature(&packages), signature(&packages[1..]));
    }

    #[test]
    fn the_state_is_kept_between_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victi-shell/updates.json");
        assert_eq!(Saved::load(&path), Saved::default());
        let s = Saved {
            count: Some(0),
            checked: Some(1_000_000),
            later: Some("abc".into()),
            packages: vec![p("a", "1", "2")],
        };
        s.store(&path).unwrap();
        assert_eq!(Saved::load(&path), s);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let at = UNIX_EPOCH + Duration::from_secs(1_000_000 + 3600);
        assert_eq!(s.due_in(6, at), Duration::from_secs(5 * 3600));
        assert_eq!(s.due_in(1, at), Duration::ZERO);
        assert_eq!(Saved::default().due_in(6, at), Duration::ZERO);
    }

    #[test]
    fn a_fake_check_command_is_run_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-check");
        std::fs::write(
            &script,
            "#!/bin/sh\n[ \"$LC_ALL\" = C ] || exit 9\necho 'linux 6.1-1 -> 6.2-1'\necho 'glibc 2.40-1 -> 2.40-2'\nexit 0\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let none = dir.path().join("none");
        std::fs::write(&none, "#!/bin/sh\nexit 2\n").unwrap();
        std::fs::set_permissions(&none, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut c = victi_config::UpdatesConfig {
            command: vec![script.display().to_string()],
            ..Default::default()
        };
        let found = look(&c).unwrap();
        assert_eq!(
            found.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["linux", "glibc"]
        );
        c.aur_command = vec![none.display().to_string()];
        assert_eq!(
            look(&c).unwrap().len(),
            2,
            "an AUR helper that fails leaves the count standing"
        );
        c.command = vec![none.display().to_string()];
        assert_eq!(look(&c).unwrap().len(), 0);
        c.command = vec!["sudo".into(), "checkupdates".into()];
        assert!(look(&c).unwrap_err().contains("as root"));
        c.command = vec![dir.path().join("missing").display().to_string()];
        assert!(look(&c).is_err());
    }
}
