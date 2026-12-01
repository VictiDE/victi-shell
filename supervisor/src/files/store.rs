//! The index on disk (`$XDG_CACHE_HOME/victi-shell/files.idx`), so a login
//! starts from what the last session knew: a header, the searched folders,
//! the entries and the names, with a checksum. Written whole to a file of
//! the user's alone (0600, in a folder of theirs) and renamed into place;
//! anything wrong with what is read (short, another version, the checksum,
//! entries that do not hold together) is not used: the file is removed and
//! the index made again.

use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::index::{Entry, Index};

const MAGIC: &[u8; 8] = b"VICTIFX1";
const VERSION: u32 = 1;
/// Bytes of an entry on disk.
const ENTRY: usize = 12;
const HEAD: usize = 8 + 4 + 4 + 8 + 8 + 8 + 4 * 4 + 8;

/// A checksum of the body: 64-bit words mixed in (FNV's multiplier and a
/// rotation), quick enough for tens of megabytes.
fn checksum(b: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ b.len() as u64;
    let mut chunks = b.chunks_exact(8);
    for c in &mut chunks {
        let w = u64::from_le_bytes(c.try_into().unwrap_or_default());
        h = (h ^ w).wrapping_mul(0x100_0000_01b3).rotate_left(29);
    }
    for &x in chunks.remainder() {
        h = (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// The bytes of an index (its gone entries left out: compact it first).
pub fn encode(ix: &Index, saved: u64) -> Vec<u8> {
    let mut roots = Vec::new();
    for r in &ix.roots {
        let b = r.as_os_str().as_bytes();
        roots.extend((b.len() as u32).to_le_bytes());
        roots.extend(b);
    }
    let entries = ix.entries();
    let mut body = Vec::with_capacity(roots.len() + entries.len() * ENTRY + ix.names().len());
    body.extend(&roots);
    for e in entries {
        body.extend(e.parent.to_le_bytes());
        body.extend(e.mtime.to_le_bytes());
        body.extend([e.name_len, e.flags, e.depth, e.root]);
    }
    body.extend(ix.names());
    let mut out = Vec::with_capacity(HEAD + body.len());
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(ix.fingerprint.to_le_bytes());
    out.extend(saved.to_le_bytes());
    out.extend(ix.made.to_le_bytes());
    out.extend((ix.roots.len() as u32).to_le_bytes());
    out.extend((roots.len() as u32).to_le_bytes());
    out.extend((entries.len() as u32).to_le_bytes());
    out.extend((ix.names().len() as u32).to_le_bytes());
    let sum = sealed(&out, &body);
    out.extend(sum.to_le_bytes());
    out.extend(body);
    out
}

/// The checksum of the header (all but the checksum itself) and the body.
fn sealed(head: &[u8], body: &[u8]) -> u64 {
    checksum(&head[..HEAD - 8]) ^ checksum(body).rotate_left(17)
}

/// Why a file was not used.
#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    Missing,
    /// Made with other folders or rules.
    Other,
    Broken(&'static str),
}

/// An index from its bytes, and when it was saved.
pub fn decode(b: &[u8], fingerprint: u64) -> Result<(Index, u64), Bad> {
    if b.len() < HEAD || &b[..8] != MAGIC {
        return Err(Bad::Broken("not an index"));
    }
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap_or_default());
    let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap_or_default());
    if u32_at(8) != VERSION {
        return Err(Bad::Broken("another version"));
    }
    if u64_at(16) != fingerprint {
        return Err(Bad::Other);
    }
    let saved = u64_at(24);
    let made = u64_at(32);
    let (n_roots, roots_len, n_entries, names_len) = (
        u32_at(40) as usize,
        u32_at(44) as usize,
        u32_at(48) as usize,
        u32_at(52) as usize,
    );
    let body = &b[HEAD..];
    let want = roots_len
        .checked_add(n_entries.checked_mul(ENTRY).ok_or(Bad::Broken("too big"))?)
        .and_then(|n| n.checked_add(names_len))
        .ok_or(Bad::Broken("too big"))?;
    if body.len() != want {
        return Err(Bad::Broken("cut short"));
    }
    if sealed(&b[..HEAD], body) != u64_at(56) {
        return Err(Bad::Broken("checksum"));
    }
    let mut roots = Vec::with_capacity(n_roots);
    let mut at = 0;
    for _ in 0..n_roots {
        let len = body
            .get(at..at + 4)
            .map(|x| u32::from_le_bytes(x.try_into().unwrap_or_default()) as usize)
            .ok_or(Bad::Broken("roots"))?;
        let p = body.get(at + 4..at + 4 + len).ok_or(Bad::Broken("roots"))?;
        roots.push(PathBuf::from(std::ffi::OsStr::from_bytes(p)));
        at += 4 + len;
    }
    if at != roots_len {
        return Err(Bad::Broken("roots"));
    }
    let mut entries = Vec::with_capacity(n_entries);
    for c in body[roots_len..roots_len + n_entries * ENTRY].chunks_exact(ENTRY) {
        let w = |i: usize| u32::from_le_bytes(c[i..i + 4].try_into().unwrap_or_default());
        entries.push(Entry {
            parent: w(0),
            mtime: w(4),
            name_len: c[8],
            flags: c[9],
            depth: c[10],
            root: c[11],
        });
    }
    let names = body[roots_len + n_entries * ENTRY..].to_vec();
    let mut ix = Index::from_parts(roots, entries, names, fingerprint).ok_or(Bad::Broken("entries"))?;
    ix.made = made;
    Ok((ix, saved))
}

/// Reads the index at `path`; a file that cannot be used is removed.
pub fn load(path: &Path, fingerprint: u64) -> Result<(Index, u64), Bad> {
    let b = std::fs::read(path).map_err(|_| Bad::Missing)?;
    let r = decode(&b, fingerprint);
    if r.is_err() {
        let _ = std::fs::remove_file(path);
    }
    r
}

/// Writes a file of the user's alone: its folder made 0700 if new, the
/// file 0600, written beside and renamed into place. Its size.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<u64> {
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let r = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map(|()| bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::index::DIR;
    use std::os::unix::fs::PermissionsExt;

    fn sample() -> Index {
        let mut ix = Index::new(vec![PathBuf::from("/h/Documents"), PathBuf::from("/h")], 42);
        ix.made = 99;
        let a = ix.push(0, b"a", DIR, 5);
        ix.push(a, "Отчёт.pdf".as_bytes(), 0, 6);
        ix.push(1, b"notes.txt", 0, 7);
        ix
    }

    #[test]
    fn an_index_comes_back_as_it_went() {
        let ix = sample();
        let b = encode(&ix, 1234);
        let (back, saved) = decode(&b, 42).unwrap();
        assert_eq!(back, ix);
        assert_eq!(saved, 1234);
        assert_eq!(decode(&b, 43).unwrap_err(), Bad::Other, "other folders or rules");
    }

    #[test]
    fn a_large_index_comes_back_too() {
        let mut ix = sample();
        for i in 0..1000 {
            let d = ix.push(1, format!("folder {i}").as_bytes(), DIR, i);
            ix.push(d, format!("file {i}.txt").as_bytes(), 0, i);
        }
        let (back, _) = decode(&encode(&ix, 1), 42).unwrap();
        assert_eq!(back, ix);
        for id in [0u32, 31, 32, 33, 1000, 2002] {
            assert_eq!(back.name(id), ix.name(id));
            assert_eq!(back.path(id), ix.path(id));
        }
    }

    #[test]
    fn a_damaged_file_is_never_used() {
        let b = encode(&sample(), 1);
        // Every byte flipped in turn, and every length cut: never a panic,
        // never an index that is not the one written.
        for i in 0..b.len() {
            let mut d = b.clone();
            d[i] ^= 0x5a;
            if let Ok((ix, _)) = decode(&d, 42) {
                panic!("byte {i} flipped and still read: {ix:?}");
            }
        }
        for n in 0..b.len() {
            assert!(decode(&b[..n], 42).is_err(), "cut at {n}");
        }
        let mut longer = b.clone();
        longer.push(0);
        assert!(decode(&longer, 42).is_err());
        assert!(decode(b"garbage", 42).is_err());
    }

    #[test]
    fn the_file_is_the_users_alone_and_a_bad_one_goes() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("cache/victi-shell/files.idx");
        write_private(&path, &encode(&sample(), 1)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert!(load(&path, 42).is_ok());
        std::fs::write(&path, b"VICTIFX1 but broken").unwrap();
        assert!(matches!(load(&path, 42), Err(Bad::Broken(_))));
        assert!(!path.exists(), "a broken file is removed");
        assert_eq!(load(&path, 42).unwrap_err(), Bad::Missing);
    }
}
