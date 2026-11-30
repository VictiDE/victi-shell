//! Folders of this user's alone, for sockets and state.
//!
//! - `$XDG_RUNTIME_DIR` is used only if it is an absolute folder of this
//!   user's that nobody else may enter (mode 0700, as logind makes it).
//! - A folder of the supervisor's own is made there, 0700; one there already
//!   must be a folder (not a link) of this user's that nobody else may enter.
//! - Without a runtime directory to trust, a new folder is made in `/tmp`
//!   (`/tmp/NAME-UID-XXXXXX`, created as new, 0700, never through a link);
//!   sockets that others find by name are not made at all.
//!
//! A fallback to a fixed name in `/tmp` would let another local user make it
//! first: plant sockets, or links the program writes through. The lock
//! compiles this file in too (`lock/src/control.rs`).

use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// This process's user.
fn me() -> u32 {
    // SAFETY: geteuid cannot fail and touches nothing.
    unsafe { libc::geteuid() }
}

/// `$XDG_RUNTIME_DIR`, if it may be trusted; else why not.
pub fn runtime_dir() -> Result<PathBuf, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_owned())?;
    if !dir.is_absolute() {
        return Err(format!("XDG_RUNTIME_DIR ({}) is not an absolute path", dir.display()));
    }
    let m = std::fs::metadata(&dir).map_err(|e| format!("XDG_RUNTIME_DIR ({}): {e}", dir.display()))?;
    private(&m, me()).map_err(|why| format!("XDG_RUNTIME_DIR ({}) {why}", dir.display()))?;
    Ok(dir)
}

/// Whether a folder's metadata says it is `uid`'s alone; else why not.
fn private(m: &std::fs::Metadata, uid: u32) -> Result<(), String> {
    if m.file_type().is_symlink() || !m.is_dir() {
        return Err("is not a folder".into());
    }
    if m.uid() != uid {
        return Err("belongs to another user".into());
    }
    if m.mode() & 0o077 != 0 {
        return Err(format!("is open to others (mode {:o})", m.mode() & 0o777));
    }
    Ok(())
}

/// That `dir` is a folder (not a link) of this user's that nobody else may enter.
pub fn check_private(dir: &Path) -> io::Result<()> {
    let m = std::fs::symlink_metadata(dir)?;
    private(&m, me()).map_err(|why| io::Error::other(format!("{} {why}", dir.display())))
}

/// `dir`, made 0700 if it is not there; there already, it must be private.
fn private_dir_at(dir: &Path) -> io::Result<PathBuf> {
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    check_private(dir)?;
    Ok(dir.to_path_buf())
}

/// A new folder `PARENT/PREFIX-XXXXXX` (as `mkdtemp`): made as new, 0700, so
/// nothing that was there first (a folder or a link someone planted) is used.
pub fn new_private_dir(parent: &Path, prefix: &str) -> io::Result<PathBuf> {
    use std::hash::{BuildHasher, Hasher};
    for _ in 0..64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        let suffix: String = format!("{:016x}", h.finish()).chars().take(6).collect();
        let dir = parent.join(format!("{prefix}-{suffix}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                check_private(&dir)?;
                return Ok(dir);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(format!(
        "no new folder {prefix}-XXXXXX could be made in {}",
        parent.display()
    )))
}

/// A folder of this program's own: `$XDG_RUNTIME_DIR/NAME` (made 0700, or
/// checked to be private), else a new `/tmp/PREFIX-UID-XXXXXX`. The second
/// element says why the runtime directory was not used.
pub fn own_dir(name: &str, prefix: &str) -> io::Result<(PathBuf, Option<String>)> {
    match runtime_dir() {
        Ok(run) => Ok((private_dir_at(&run.join(name))?, None)),
        Err(why) => {
            let dir = new_private_dir(Path::new("/tmp"), &format!("{prefix}-{}", me()))?;
            Ok((dir, Some(why)))
        }
    }
}

// ── what a supervisor leaves behind ─────────────────────────────
//
// A supervisor that is killed (a crash, the OOM killer, SIGKILL) leaves its
// folder, and its scene hosts run on for a moment: they get SIGTERM as it
// dies (`group::die_with_parent`) and take a while to let every scene go.
// While they do, their sockets still answer to the hosts' and the scenes'
// names, and a new host of the same names had to take others (found in a soak
// run). So each supervisor writes down, in its own folder (`children`), its
// own pid and start, its session's display and every process it started
// (pid, start, program); its successor reads that, stops what is still
// there of it, and only then starts anything. A process is that child only
// if its pid, its start time and its program all match (a pid alone may
// have been given to another process since); nothing is ever found by its
// name, and another session's children are never touched.

/// The file of a supervisor's folder that names what it started.
pub const RECORD: &str = "children";

/// One process a supervisor started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildRec {
    pub pid: i32,
    /// `/proc/PID/stat`'s start time (clock ticks since boot).
    pub start: u64,
    /// `/proc/PID/exe` once it is up; `?` and what it was right after
    /// `spawn` until then (a script may not have reached its interpreter).
    pub exe: String,
}

/// What a supervisor's folder says of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// The supervisor itself (its pid and start).
    pub supervisor: Option<(i32, u64)>,
    /// Its session's display ([`crate::display::socket_display`]).
    pub display: String,
    pub children: Vec<ChildRec>,
}

impl Record {
    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some((pid, start)) = self.supervisor {
            out.push_str(&format!("supervisor {pid} {start}\n"));
        }
        out.push_str(&format!("display {}\n", self.display));
        for c in &self.children {
            out.push_str(&format!("child {} {} {}\n", c.pid, c.start, c.exe));
        }
        out
    }

    pub fn parse(text: &str) -> Record {
        let mut r = Record::default();
        for line in text.lines() {
            let mut w = line.splitn(4, ' ');
            match (w.next(), w.next(), w.next(), w.next()) {
                (Some("supervisor"), Some(p), Some(s), None) => {
                    if let (Ok(p), Ok(s)) = (p.parse(), s.parse()) {
                        r.supervisor = Some((p, s));
                    }
                }
                (Some("display"), Some(d), None, None) => r.display = d.to_owned(),
                (Some("child"), Some(p), Some(s), Some(exe)) => {
                    if let (Ok(pid), Ok(start)) = (p.parse(), s.parse()) {
                        r.children.push(ChildRec {
                            pid,
                            start,
                            exe: exe.to_owned(),
                        });
                    }
                }
                _ => {}
            }
        }
        r
    }
}

/// The start time of process `pid` (field 22 of `/proc/PID/stat`, clock
/// ticks since boot), and whether it has ended (a zombie: state `Z`).
fn proc_stat(pid: i32) -> Option<(u64, bool)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name (field 2) is in parentheses and may hold spaces: after the last ')'.
    let rest = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // `rest` starts at field 3 (the state); the start time is field 22.
    let state = fields.first()?;
    let start = fields.get(19)?.parse().ok()?;
    Some((start, *state == "Z" || *state == "X"))
}

/// The start time of process `pid`, if it runs.
pub fn proc_start(pid: i32) -> Option<u64> {
    proc_stat(pid).filter(|(_, ended)| !ended).map(|(s, _)| s)
}

fn proc_exe(pid: i32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

impl ChildRec {
    /// The record of a child that has just been started.
    pub fn of(pid: u32) -> Option<ChildRec> {
        let pid = i32::try_from(pid).ok()?;
        Some(ChildRec {
            pid,
            start: proc_start(pid)?,
            exe: proc_exe(pid)?,
        })
    }

    /// Whether the process of that pid and start has not ended yet (a
    /// zombie has; one leaving has not, though its program may already be
    /// gone from `/proc/PID/exe` while its descriptors, its sockets among
    /// them, are still open).
    fn still_there(&self) -> bool {
        proc_start(self.pid) == Some(self.start)
    }

    /// Whether this very process still runs: its pid, its start and its
    /// program (as it was, or the same file since replaced on disk; a
    /// child that was not up yet, by its pid and start alone, which no
    /// other process can share).
    pub fn runs(&self) -> bool {
        proc_start(self.pid) == Some(self.start)
            && (self.exe.starts_with('?')
                || proc_exe(self.pid).is_some_and(|e| e == self.exe || e == format!("{} (deleted)", self.exe)))
    }
}

/// A supervisor's record, written to its folder as it changes.
pub struct Ledger(std::sync::Mutex<Option<(PathBuf, Record)>>);

/// This supervisor's own.
pub static OWN: Ledger = Ledger::new();

impl Default for Ledger {
    fn default() -> Ledger {
        Ledger::new()
    }
}

impl Ledger {
    pub const fn new() -> Ledger {
        Ledger(std::sync::Mutex::new(None))
    }

    /// Starts the record in the folder `own`, for `display`.
    pub fn keep(&self, own: &Path, display: &str) {
        let me = std::process::id() as i32;
        let record = Record {
            supervisor: proc_start(me).map(|s| (me, s)),
            display: display.to_owned(),
            children: Vec::new(),
        };
        write_record(own, &record);
        *self.0.lock().unwrap() = Some((own.to_path_buf(), record));
    }

    /// A child was started (just after `spawn`).
    pub fn started(&self, pid: u32) {
        let Some(mut rec) = ChildRec::of(pid) else { return };
        rec.exe.insert(0, '?');
        if let Some((own, record)) = &mut *self.0.lock().unwrap() {
            record.children.retain(|c| c.pid != rec.pid);
            record.children.push(rec);
            write_record(own, record);
        }
    }

    /// A child's program read again once it is up: a script's interpreter
    /// (`#!/usr/bin/env python3`) is only known after its own exec, which
    /// may come after `spawn` returned.
    pub fn up(&self, pid: u32) {
        let Some(rec) = ChildRec::of(pid) else { return };
        if let Some((own, record)) = &mut *self.0.lock().unwrap()
            && let Some(c) = record.children.iter_mut().find(|c| c.pid == rec.pid)
            && *c != rec
        {
            *c = rec;
            write_record(own, record);
        }
    }

    /// A child has exited and been waited for.
    pub fn gone(&self, pid: u32) {
        if let Some((own, record)) = &mut *self.0.lock().unwrap() {
            let before = record.children.len();
            record.children.retain(|c| c.pid as u32 != pid);
            if record.children.len() != before {
                write_record(own, record);
            }
        }
    }
}

/// Written whole, then put in place: a successor never reads half of it.
fn write_record(own: &Path, record: &Record) {
    let tmp = own.join(format!(".{RECORD}.tmp"));
    if std::fs::write(&tmp, record.text()).is_ok() {
        let _ = std::fs::rename(&tmp, own.join(RECORD));
    }
}

/// What [`take_over`] did, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TakeOver {
    /// The folders removed.
    pub removed: Vec<PathBuf>,
    /// The processes stopped (pid, program), and whether a SIGKILL was needed.
    pub stopped: Vec<(i32, String, bool)>,
}

/// Looks at the folders `PREFIX-PID` in the runtime directory that a
/// supervisor that is gone left (its own folder goes only when it stops
/// cleanly): of this session's (`display`), stops every child that still
/// runs (SIGTERM, SIGKILL after `grace`) and waits until each has ended,
/// then removes the folder. Another session's folder (another display in
/// the same runtime directory) is removed only once none of its children
/// runs: they are its own successor's to stop. A folder whose supervisor
/// still runs is kept, whoever it is; so is anything that is not a folder
/// of this user's. A folder without a record (an older supervisor's) is
/// removed, as before.
pub fn take_over(prefix: &str, display: &str, grace: std::time::Duration) -> TakeOver {
    match runtime_dir() {
        Ok(run) => take_over_in(&run, prefix, display, grace),
        Err(_) => TakeOver::default(),
    }
}

fn take_over_in(dir: &Path, prefix: &str, display: &str, grace: std::time::Duration) -> TakeOver {
    let mut done = TakeOver::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return done;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix(prefix)?.strip_prefix('-'))
            .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| p.parse::<libc::pid_t>().ok())
        else {
            continue;
        };
        if pid <= 0 || pid as u32 == std::process::id() {
            continue;
        }
        let path = entry.path();
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| private(&m, me()).is_ok()) {
            continue;
        }
        let record = std::fs::read_to_string(path.join(RECORD))
            .ok()
            .map(|t| Record::parse(&t));
        // Its supervisor runs: the same pid, and (when it said) the same start.
        let supervisor_runs = alive(pid)
            && record
                .as_ref()
                .and_then(|r| r.supervisor)
                .is_none_or(|(_, start)| proc_start(pid) == Some(start));
        if supervisor_runs {
            continue;
        }
        if let Some(r) = &record {
            let running: Vec<&ChildRec> = r.children.iter().filter(|c| c.runs()).collect();
            if r.display != display {
                if !running.is_empty() {
                    continue;
                }
            } else {
                done.stopped.extend(stop_and_wait(&running, grace));
            }
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            done.removed.push(path);
        }
    }
    done
}

/// SIGTERM to each, SIGKILL to those still there after `grace`; returns
/// once every one has ended (or another `grace` after the SIGKILL).
fn stop_and_wait(children: &[&ChildRec], grace: std::time::Duration) -> Vec<(i32, String, bool)> {
    use std::time::Instant;
    // Each was found to be that very process (`runs`) before; from then on
    // its pid and start say it is still there until it has ended.
    let signal = |c: &ChildRec, sig| {
        // SAFETY: kill(2) on a pid whose start says it is that process.
        if c.still_there() {
            unsafe { libc::kill(c.pid, sig) };
        }
    };
    let wait = |until: Instant| {
        while children.iter().any(|c| c.still_there()) && Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    for c in children {
        signal(c, libc::SIGTERM);
    }
    wait(Instant::now() + grace);
    let mut out = Vec::new();
    for c in children {
        let stubborn = c.still_there();
        if stubborn {
            signal(c, libc::SIGKILL);
        }
        out.push((c.pid, c.exe.clone(), stubborn));
    }
    wait(Instant::now() + grace);
    out
}

/// Whether a process `pid` exists (any user's: one that may not be
/// signalled exists too).
fn alive(pid: libc::pid_t) -> bool {
    // SAFETY: kill with signal 0 only checks; it sends nothing.
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_a_folder_of_ones_own_closed_to_others_is_private() {
        let base = tempfile::tempdir().unwrap();
        let d = base.path().join("d");
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        check_private(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_private(&d).is_err());
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A link to a private folder is not that folder.
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&d, &link).unwrap();
        assert!(check_private(&link).is_err());
        // Another user's: refused by owner (checked on the metadata).
        let m = std::fs::symlink_metadata(&d).unwrap();
        assert!(private(&m, me().wrapping_add(1)).unwrap_err().contains("another user"));
    }

    #[test]
    fn a_planted_folder_or_link_is_not_taken() {
        let base = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        // A link where the own folder goes: refused, the target untouched.
        std::os::unix::fs::symlink(elsewhere.path(), base.path().join("planted")).unwrap();
        assert!(private_dir_at(&base.path().join("planted")).is_err());
        // An open folder there already: refused.
        let open = base.path().join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(private_dir_at(&open).is_err());
        // Made new: 0700.
        let made = private_dir_at(&base.path().join("mine")).unwrap();
        assert_eq!(std::fs::metadata(&made).unwrap().mode() & 0o777, 0o700);
    }

    #[test]
    fn only_the_folders_of_gone_processes_are_removed() {
        use std::os::unix::fs::DirBuilderExt;
        let base = tempfile::tempdir().unwrap();
        let mkdir = |name: &str| {
            let d = base.path().join(name);
            std::fs::DirBuilder::new().mode(0o700).create(&d).unwrap();
            std::fs::write(d.join("f"), "x").unwrap();
            d
        };
        // A process that has ended: its pid is free.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let gone = child.id();
        child.wait().unwrap();
        let dead = mkdir(&format!("victi-shell-{gone}"));
        let me = mkdir(&format!("victi-shell-{}", std::process::id()));
        // pid 1 is alive (and not ours to signal): kept.
        let init = mkdir("victi-shell-1");
        let other = mkdir(&format!("victi-other-{gone}"));
        let word = mkdir("victi-shell-x1");
        let link = base.path().join("victi-shell-999999999");
        std::os::unix::fs::symlink(&other, &link).unwrap();
        let done = take_over_in(
            base.path(),
            "victi-shell",
            "wayland-9",
            std::time::Duration::from_secs(1),
        );
        assert_eq!(done.removed, std::slice::from_ref(&dead));
        assert!(done.stopped.is_empty());
        assert!(!dead.exists());
        for kept in [&me, &init, &other, &word] {
            assert!(kept.join("f").exists(), "{} was removed", kept.display());
        }
        assert!(link.symlink_metadata().is_ok());
    }

    fn gone_pid() -> i32 {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id() as i32;
        child.wait().unwrap();
        pid
    }

    fn folder_with(base: &Path, record: &Record) -> PathBuf {
        use std::os::unix::fs::DirBuilderExt;
        let d = base.join(format!("victi-shell-{}", record.supervisor.unwrap().0));
        std::fs::DirBuilder::new().mode(0o700).create(&d).unwrap();
        std::fs::write(d.join(RECORD), record.text()).unwrap();
        d
    }

    #[test]
    fn a_record_is_read_back() {
        let r = Record {
            supervisor: Some((42, 7)),
            display: "wayland-1".into(),
            children: vec![ChildRec {
                pid: 43,
                start: 9,
                exe: "/usr/bin/my scaena".into(),
            }],
        };
        assert_eq!(Record::parse(&r.text()), r);
        assert_eq!(Record::parse("garbage\nchild x y z\n"), Record::default());
    }

    /// What a killed supervisor of this session left runs on (one that
    /// leaves at SIGTERM, one that does not): both are stopped, and only
    /// then is the folder removed. A process that has the pid of a child
    /// now but not its start, or another session's child, is not touched.
    #[test]
    fn a_dead_supervisors_children_are_stopped_but_nobody_elses() {
        let base = tempfile::tempdir().unwrap();
        let sleep = |script: &str| std::process::Command::new("sh").args(["-c", script]).spawn().unwrap();
        let mut polite = sleep("exec sleep 30");
        let mut stubborn = sleep("trap '' TERM; exec sleep 30");
        let mut stranger = sleep("exec sleep 30");
        let mut neighbour = sleep("exec sleep 30");
        // Until each has exec'd `sleep` (its exe then says so).
        for c in [&polite, &stubborn, &stranger, &neighbour] {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !proc_exe(c.id() as i32).is_some_and(|e| e.ends_with("sleep")) {
                assert!(std::time::Instant::now() < end);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let rec = |c: &std::process::Child| ChildRec::of(c.id()).unwrap();
        let mut not_it = rec(&stranger);
        not_it.start += 1;
        let ours = folder_with(
            base.path(),
            &Record {
                supervisor: Some((gone_pid(), 1)),
                display: "wayland-9".into(),
                children: vec![rec(&polite), rec(&stubborn), not_it],
            },
        );
        let theirs = folder_with(
            base.path(),
            &Record {
                supervisor: Some((gone_pid(), 1)),
                display: "wayland-8".into(),
                children: vec![rec(&neighbour)],
            },
        );
        // pid 1 runs, but not since that start: its folder is a dead one's.
        let reused = folder_with(
            base.path(),
            &Record {
                supervisor: Some((1, u64::MAX)),
                display: "wayland-9".into(),
                children: vec![],
            },
        );
        let started = std::time::Instant::now();
        let done = take_over_in(
            base.path(),
            "victi-shell",
            "wayland-9",
            std::time::Duration::from_millis(300),
        );
        let mut stopped: Vec<(i32, bool)> = done.stopped.iter().map(|(p, _, k)| (*p, *k)).collect();
        stopped.sort();
        let mut want = vec![(polite.id() as i32, false), (stubborn.id() as i32, true)];
        want.sort();
        assert_eq!(stopped, want);
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        // Both have ended (zombies of this test until waited for).
        assert!(proc_start(polite.id() as i32).is_none() && proc_start(stubborn.id() as i32).is_none());
        assert!(!ours.exists() && !reused.exists());
        // The other session's folder stays while its child runs, untouched.
        assert!(theirs.exists());
        assert!(proc_start(stranger.id() as i32).is_some() && proc_start(neighbour.id() as i32).is_some());
        neighbour.kill().unwrap();
        neighbour.wait().unwrap();
        let done = take_over_in(
            base.path(),
            "victi-shell",
            "wayland-9",
            std::time::Duration::from_millis(300),
        );
        assert_eq!(done.removed, [theirs]);
        assert!(done.stopped.is_empty());
        stranger.kill().unwrap();
        for c in [&mut polite, &mut stubborn, &mut stranger] {
            c.wait().unwrap();
        }
    }

    #[test]
    fn a_supervisors_own_record_follows_its_children() {
        let base = tempfile::tempdir().unwrap();
        let ledger = Ledger::new();
        ledger.keep(base.path(), "wayland-7");
        let mut c = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        ledger.started(c.id());
        let r = Record::parse(&std::fs::read_to_string(base.path().join(RECORD)).unwrap());
        assert_eq!(r.display, "wayland-7");
        assert_eq!(r.supervisor.map(|s| s.0), Some(std::process::id() as i32));
        assert_eq!(r.children.len(), 1);
        assert!(r.children[0].runs());
        assert!(r.children[0].exe.starts_with('?'));
        ledger.up(c.id());
        let r = Record::parse(&std::fs::read_to_string(base.path().join(RECORD)).unwrap());
        assert!(r.children[0].exe.ends_with("sleep") && r.children[0].runs());
        c.kill().unwrap();
        c.wait().unwrap();
        ledger.gone(c.id());
        let r = Record::parse(&std::fs::read_to_string(base.path().join(RECORD)).unwrap());
        assert!(r.children.is_empty());
    }

    #[test]
    fn new_folders_are_new_and_closed() {
        let base = tempfile::tempdir().unwrap();
        let a = new_private_dir(base.path(), "x-1").unwrap();
        let b = new_private_dir(base.path(), "x-1").unwrap();
        assert_ne!(a, b);
        for d in [&a, &b] {
            assert!(d.file_name().unwrap().to_str().unwrap().starts_with("x-1-"));
            assert_eq!(std::fs::metadata(d).unwrap().mode() & 0o777, 0o700);
        }
    }
}
