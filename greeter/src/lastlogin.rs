//! Who logged in last at this machine's own screen, by the system's login
//! records (`/var/log/wtmp`, world-readable), for when the greeter has
//! nothing of its own to go by: its first start after another display
//! manager (SDDM, which writes wtmp), or after its state was lost. Then the
//! person who used the machine last is picked at once, as they would be after
//! a login through the greeter itself.
//!
//! Only logins at the machine count: a record of a user process whose line
//! is a VT (`tty7`) or an X display (`:0`) and that came from no remote host.
//! SSH logins (`pts/3`, a host name) are not the person at the screen. Only
//! the end of the file is read (the newest [`TAIL_RECORDS`] records), and
//! only accounts the greeter lists are taken.

use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// glibc's `struct utmp` on Linux (64-bit and 32-bit alike: `ut_tv` is two
/// 32-bit fields there): 384 bytes.
pub const RECORD: usize = 384;
/// `USER_PROCESS`.
const USER_PROCESS: i16 = 7;
const LINE: std::ops::Range<usize> = 8..40;
const USER: std::ops::Range<usize> = 44..76;
const HOST: std::ops::Range<usize> = 76..332;
/// How many records at the end of the file are looked at: a few months of a
/// desktop's logins, 768 KiB.
pub const TAIL_RECORDS: u64 = 2048;

fn field(record: &[u8], range: std::ops::Range<usize>) -> &[u8] {
    let f = &record[range];
    let end = f.iter().position(|b| *b == 0).unwrap_or(f.len());
    &f[..end]
}

/// The login of a record if it is a login at the machine's own screen.
pub fn local_login(record: &[u8]) -> Option<String> {
    if record.len() < RECORD {
        return None;
    }
    let kind = i16::from_ne_bytes([record[0], record[1]]);
    if kind != USER_PROCESS {
        return None;
    }
    let line = field(record, LINE);
    let host = field(record, HOST);
    let at_screen = line.starts_with(b"tty") || line.starts_with(b":");
    // An X display's record may name the display as its host (":0").
    let from_here = host.is_empty() || host.starts_with(b":");
    if !at_screen || !from_here {
        return None;
    }
    let user = std::str::from_utf8(field(record, USER)).ok()?;
    (!user.is_empty()).then(|| user.to_owned())
}

/// The newest login at the screen in `bytes` (whole records) of one of `listed`.
pub fn newest(bytes: &[u8], listed: &[&str]) -> Option<String> {
    bytes
        .as_chunks::<RECORD>()
        .0
        .iter()
        .rev()
        .filter_map(|r| local_login(r))
        .find(|login| listed.contains(&login.as_str()))
}

/// The newest login at the screen of one of `listed`, from the wtmp file at
/// `path` (its last [`TAIL_RECORDS`] records).
pub fn from_file(path: &Path, listed: &[&str]) -> Option<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let whole = meta.len() - meta.len() % RECORD as u64;
    let take = whole.min(TAIL_RECORDS * RECORD as u64);
    file.seek(SeekFrom::Start(whole - take)).ok()?;
    let mut bytes = Vec::with_capacity(take as usize);
    file.take(take).read_to_end(&mut bytes).ok()?;
    newest(&bytes, listed)
}

#[cfg(test)]
pub fn record(kind: i16, line: &str, user: &str, host: &str) -> Vec<u8> {
    let mut r = vec![0u8; RECORD];
    r[0..2].copy_from_slice(&kind.to_ne_bytes());
    r[LINE.start..LINE.start + line.len()].copy_from_slice(line.as_bytes());
    r[USER.start..USER.start + user.len()].copy_from_slice(user.as_bytes());
    r[HOST.start..HOST.start + host.len()].copy_from_slice(host.as_bytes());
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_login_at_the_screen_of_a_listed_account() {
        let mut bytes = Vec::new();
        bytes.extend(record(USER_PROCESS, "tty2", "alice", ""));
        bytes.extend(record(USER_PROCESS, "tty7", "bob", ""));
        // After it: remote logins, a logout, someone not listed.
        bytes.extend(record(USER_PROCESS, "pts/3", "carol", "192.168.1.5"));
        bytes.extend(record(USER_PROCESS, "tty3", "carol", "example.org"));
        bytes.extend(record(8, "tty7", "", ""));
        bytes.extend(record(USER_PROCESS, "tty5", "root", ""));
        bytes.extend(record(2, "~", "reboot", "7.3.6"));
        let listed = ["alice", "bob", "carol"];
        assert_eq!(newest(&bytes, &listed).as_deref(), Some("bob"));
        assert_eq!(newest(&bytes, &["alice"]).as_deref(), Some("alice"));
        assert_eq!(newest(&bytes, &["carol"]), None);
        // An X display, its host the display.
        bytes.extend(record(USER_PROCESS, ":0", "carol", ":0"));
        assert_eq!(newest(&bytes, &listed).as_deref(), Some("carol"));
    }

    #[test]
    fn only_the_end_of_the_file_is_read_and_a_torn_record_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wtmp");
        let mut bytes = record(USER_PROCESS, "tty1", "alice", "");
        for _ in 0..TAIL_RECORDS {
            bytes.extend(record(USER_PROCESS, "pts/0", "bob", "10.0.0.1"));
        }
        bytes.extend(record(USER_PROCESS, "tty7", "bob", ""));
        // Half a record being written.
        bytes.extend(&record(USER_PROCESS, "tty1", "alice", "")[..100]);
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(from_file(&path, &["alice", "bob"]).as_deref(), Some("bob"));
        assert_eq!(from_file(&path, &["alice"]), None, "alice's login is too far back");
        assert_eq!(from_file(&dir.path().join("none"), &["bob"]), None);
        assert_eq!(from_file(Path::new("/dev/zero"), &["bob"]), None);
    }
}
