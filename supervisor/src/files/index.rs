//! The names of the files and folders in the searched folders, in memory:
//! 12 bytes an entry (its folder, when it was modified, what it is, how
//! long its name is), 4 bytes of letters it holds (to pass over most names
//! with one comparison) and the name's own bytes, kept one after another in
//! the entries' order (where a name starts is kept for every 32nd entry
//! only). Measured with a million files: see `tests::bench_one_million`.
//!
//! An entry's folder always comes before it (the walk adds a folder's
//! contents after the folder, and later additions go at the end), so
//! everything under a folder that goes is found in one pass forward.
//! Entries that go are marked and left until a quarter of them are gone,
//! then the list is made again without them ([`Index::compact`]).

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use super::rank;

/// No folder: a root's.
pub const NONE: u32 = u32::MAX;

/// A folder.
pub const DIR: u8 = 1;
/// A symbolic link (never followed).
pub const LINK: u8 = 2;
/// A name with letters outside ASCII, lower-cased letter by letter.
pub const WIDE: u8 = 4;
/// Gone.
pub const DEAD: u8 = 8;
/// One of the searched folders themselves.
pub const ROOT: u8 = 16;
/// A folder whose contents are not here: another disk, unreadable, deeper
/// than searched, or the limit reached.
pub const UNREAD: u8 = 32;

/// Entries a name's start is kept for.
const BLOCK: usize = 32;

/// One file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Entry {
    pub parent: u32,
    /// Seconds since 1970 (0: not known).
    pub mtime: u32,
    pub name_len: u8,
    pub flags: u8,
    /// 0 for a root, 1 for what is in it…
    pub depth: u8,
    /// Which root it is under.
    pub root: u8,
}

/// What the search found: an entry and its score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub id: u32,
    pub score: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub roots: Vec<PathBuf>,
    entries: Vec<Entry>,
    masks: Vec<u32>,
    names: Vec<u8>,
    /// Where the name of entry `k * BLOCK` starts.
    starts: Vec<u32>,
    dead: usize,
    /// What the folders and rules it was made with come to
    /// (`walk::fingerprint`): a saved index made with others is not used.
    pub fingerprint: u64,
    /// When the walk that made it began (seconds since 1970): a folder
    /// modified in the second before is read again at the next login, as it
    /// may have changed again after it was read in the same second.
    pub made: u64,
}

/// A name in lower case: ASCII by bytes into `buf`, anything else letter by
/// letter.
pub fn lower_into<'a>(name: &[u8], wide: bool, buf: &'a mut Vec<u8>) -> &'a [u8] {
    buf.clear();
    if wide {
        buf.extend_from_slice(String::from_utf8_lossy(name).to_lowercase().as_bytes());
    } else {
        buf.extend(name.iter().map(u8::to_ascii_lowercase));
    }
    buf
}

/// Whether `word` (lower case) is in `lower`.
fn contains(lower: &[u8], word: &[u8]) -> bool {
    word.is_empty() || lower.windows(word.len()).any(|w| w == word)
}

impl Index {
    pub fn new(roots: Vec<PathBuf>, fingerprint: u64) -> Index {
        let mut ix = Index {
            fingerprint,
            ..Index::default()
        };
        for (k, r) in roots.into_iter().enumerate() {
            ix.add(Entry {
                parent: NONE,
                mtime: 0,
                name_len: 0,
                flags: DIR | ROOT,
                depth: 0,
                root: k as u8,
            });
            ix.masks.push(0);
            ix.roots.push(r);
        }
        ix
    }

    /// An entry at the end, its name's start kept if it starts a block (the
    /// name goes in after).
    fn add(&mut self, e: Entry) {
        if self.entries.len().is_multiple_of(BLOCK) {
            self.starts.push(self.names.len() as u32);
        }
        self.entries.push(e);
    }

    /// Built from its parts as saved (`store`), checked: every folder before
    /// what is in it, the names as long as the entries say. `None` if not.
    pub fn from_parts(roots: Vec<PathBuf>, entries: Vec<Entry>, names: Vec<u8>, fingerprint: u64) -> Option<Index> {
        let mut ix = Index {
            roots,
            fingerprint,
            ..Index::default()
        };
        ix.entries.reserve_exact(entries.len());
        ix.masks.reserve_exact(entries.len());
        let mut at = 0usize;
        let mut buf = Vec::new();
        for (i, e) in entries.into_iter().enumerate() {
            if (e.root as usize) >= ix.roots.len() {
                return None;
            }
            let start = at;
            at = at.checked_add(e.name_len as usize)?;
            let name = names.get(start..at)?;
            if i.is_multiple_of(BLOCK) {
                ix.starts.push(start as u32);
            }
            if e.parent == NONE {
                if e.flags & ROOT == 0 || e.depth != 0 || e.name_len != 0 {
                    return None;
                }
                ix.entries.push(e);
                ix.masks.push(0);
                continue;
            }
            let p = *ix.entries.get(e.parent as usize)?;
            if e.parent as usize >= i
                || p.flags & DIR == 0
                || p.depth.checked_add(1)? != e.depth
                || p.root != e.root
                || name.is_empty()
                || name.contains(&b'/')
                || e.flags & (DEAD | ROOT) != 0
            {
                return None;
            }
            let wide = !name.is_ascii();
            let mut e = e;
            e.flags = if wide { e.flags | WIDE } else { e.flags & !WIDE };
            ix.entries.push(e);
            ix.masks.push(rank::mask(lower_into(name, wide, &mut buf)));
        }
        if at != names.len() {
            return None;
        }
        ix.names = names;
        Some(ix)
    }

    /// Adds a file or folder to folder `parent`; its id.
    pub fn push(&mut self, parent: u32, name: &[u8], flags: u8, mtime: u32) -> u32 {
        let p = self.entries[parent as usize];
        let name = &name[..name.len().min(255)];
        let wide = !name.is_ascii();
        let mut buf = Vec::new();
        let mask = rank::mask(lower_into(name, wide, &mut buf));
        self.add(Entry {
            parent,
            mtime,
            name_len: name.len() as u8,
            flags: (flags & (DIR | LINK | UNREAD)) | if wide { WIDE } else { 0 },
            depth: p.depth.saturating_add(1),
            root: p.root,
        });
        self.names.extend_from_slice(name);
        self.masks.push(mask);
        (self.entries.len() - 1) as u32
    }

    /// Gives back what the lists hold beyond their length.
    pub fn shrink(&mut self) {
        self.entries.shrink_to_fit();
        self.masks.shrink_to_fit();
        self.names.shrink_to_fit();
        self.starts.shrink_to_fit();
    }

    pub fn entry(&self, id: u32) -> &Entry {
        &self.entries[id as usize]
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn names(&self) -> &[u8] {
        &self.names
    }

    pub fn set_mtime(&mut self, id: u32, mtime: u32) {
        self.entries[id as usize].mtime = mtime;
    }

    pub fn set_flag(&mut self, id: u32, flag: u8, on: bool) {
        let f = &mut self.entries[id as usize].flags;
        *f = if on { *f | flag } else { *f & !flag };
    }

    /// Where entry `id`'s name starts in the names.
    fn name_at(&self, id: u32) -> usize {
        let b = id as usize / BLOCK;
        let from = b * BLOCK;
        self.starts[b] as usize
            + self.entries[from..id as usize]
                .iter()
                .map(|e| e.name_len as usize)
                .sum::<usize>()
    }

    pub fn name(&self, id: u32) -> &[u8] {
        let at = self.name_at(id);
        &self.names[at..at + self.entries[id as usize].name_len as usize]
    }

    pub fn live(&self, id: u32) -> bool {
        self.entries.get(id as usize).is_some_and(|e| e.flags & DEAD == 0)
    }

    /// Files and folders in it, the roots not counted.
    pub fn len(&self) -> usize {
        self.entries.len() - self.dead - self.roots.len()
    }

    /// Of them, the folders.
    pub fn dirs(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.flags & (DIR | DEAD | ROOT) == DIR)
            .count()
    }

    /// Entries kept, the gone ones too (what `compact` would take away).
    #[cfg(test)]
    pub fn slots(&self) -> usize {
        self.entries.len()
    }

    pub fn dead(&self) -> usize {
        self.dead
    }

    /// The bytes it holds in memory.
    pub fn memory(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<Entry>()
            + self.masks.capacity() * 4
            + self.names.capacity()
            + self.starts.capacity() * 4
            + self.roots.iter().map(|r| r.as_os_str().len()).sum::<usize>()
    }

    /// The whole path of an entry.
    pub fn path(&self, id: u32) -> PathBuf {
        let mut parts: Vec<&[u8]> = Vec::new();
        let mut at = id;
        while let Some(e) = self.entries.get(at as usize) {
            if e.parent == NONE {
                let mut p = self.roots[e.root as usize].clone();
                for part in parts.iter().rev() {
                    p.push(OsStr::from_bytes(part));
                }
                return p;
            }
            parts.push(self.name(at));
            at = e.parent;
        }
        PathBuf::new()
    }

    /// The entry of a whole path, if it is in the index: the root it is
    /// under, then each name down.
    #[cfg(test)]
    pub fn find(&self, path: &std::path::Path, children: &HashMap<u32, Vec<u32>>) -> Option<u32> {
        let (k, root) = self.roots.iter().enumerate().find(|(_, r)| path.starts_with(r))?;
        let mut at = self
            .entries
            .iter()
            .position(|e| e.flags & ROOT != 0 && e.root as usize == k)? as u32;
        for part in path.strip_prefix(root).ok()?.components() {
            let name = part.as_os_str().as_bytes();
            at = *children.get(&at)?.iter().find(|&&c| self.name(c) == name)?;
        }
        Some(at)
    }

    /// What is directly in each of these folders, in one pass.
    pub fn children_of(&self, dirs: &HashSet<u32>) -> HashMap<u32, Vec<u32>> {
        let mut out: HashMap<u32, Vec<u32>> = dirs.iter().map(|d| (*d, Vec::new())).collect();
        if dirs.is_empty() {
            return out;
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.flags & DEAD == 0
                && e.parent != NONE
                && let Some(v) = out.get_mut(&e.parent)
            {
                v.push(i as u32);
            }
        }
        out
    }

    /// Every folder's contents (for the walk that reuses an index read at
    /// login): offsets into one list, by entry.
    pub fn all_children(&self) -> (Vec<u32>, Vec<u32>) {
        let n = self.entries.len();
        let mut count = vec![0u32; n + 1];
        for e in &self.entries {
            if e.flags & DEAD == 0 && e.parent != NONE {
                count[e.parent as usize + 1] += 1;
            }
        }
        for i in 0..n {
            count[i + 1] += count[i];
        }
        let mut fill = count.clone();
        let mut list = vec![0u32; count[n] as usize];
        for (i, e) in self.entries.iter().enumerate() {
            if e.flags & DEAD == 0 && e.parent != NONE {
                let p = e.parent as usize;
                list[fill[p] as usize] = i as u32;
                fill[p] += 1;
            }
        }
        (count, list)
    }

    /// Takes these entries out, with everything under them; the folders
    /// that went (for their watches).
    pub fn remove(&mut self, ids: &[u32]) -> Vec<u32> {
        let mut from = usize::MAX;
        for &id in ids {
            let e = &mut self.entries[id as usize];
            if e.flags & (DEAD | ROOT) == 0 {
                e.flags |= DEAD;
                self.dead += 1;
                from = from.min(id as usize);
            }
        }
        let mut gone_dirs: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|&i| self.entries[i as usize].flags & (DIR | ROOT) == DIR)
            .collect();
        if from == usize::MAX {
            return gone_dirs;
        }
        for i in from + 1..self.entries.len() {
            let e = self.entries[i];
            if e.flags & DEAD == 0 && e.parent != NONE && self.entries[e.parent as usize].flags & DEAD != 0 {
                self.entries[i].flags |= DEAD;
                self.dead += 1;
                if e.flags & DIR != 0 {
                    gone_dirs.push(i as u32);
                }
            }
        }
        gone_dirs
    }

    /// Whether a quarter of it (and at least `min`) has gone.
    pub fn wants_compacting(&self, min: usize) -> bool {
        self.dead >= min && self.dead * 4 >= self.entries.len()
    }

    /// Made again without what has gone; the new id of each old one
    /// ([`NONE`] for those gone).
    pub fn compact(&mut self) -> Vec<u32> {
        let mut map = vec![NONE; self.entries.len()];
        let old_entries = std::mem::take(&mut self.entries);
        let old_masks = std::mem::take(&mut self.masks);
        let old_names = std::mem::take(&mut self.names);
        self.starts.clear();
        let live = old_entries.len() - self.dead;
        self.entries.reserve_exact(live);
        self.masks.reserve_exact(live);
        self.names.reserve(old_names.len());
        let mut at = 0usize;
        for (i, e) in old_entries.iter().enumerate() {
            let name = &old_names[at..at + e.name_len as usize];
            at += e.name_len as usize;
            if e.flags & DEAD != 0 {
                continue;
            }
            let mut n = *e;
            if e.parent != NONE {
                n.parent = map[e.parent as usize];
            }
            map[i] = self.entries.len() as u32;
            self.add(n);
            self.names.extend_from_slice(name);
            self.masks.push(old_masks[i]);
        }
        self.dead = 0;
        self.shrink();
        map
    }

    /// For each word and each folder, whether its name or a folder's above
    /// it (not its root's) holds the word: in one pass, a folder after the
    /// one it is in, a name lower-cased only when its letters could hold one.
    fn folders_holding(&self, words: &[Vec<u8>], wmasks: &[u32]) -> Vec<Vec<bool>> {
        let mut has = vec![vec![false; self.entries.len()]; words.len()];
        let mut buf = Vec::new();
        let mut at = 0usize;
        for (i, e) in self.entries.iter().enumerate() {
            let len = e.name_len as usize;
            if e.flags & (DIR | ROOT | DEAD) == DIR {
                let m = self.masks[i];
                let p = e.parent as usize;
                let need = (0..words.len()).any(|k| !has[k][p] && m & wmasks[k] == wmasks[k]);
                if need {
                    lower_into(&self.names[at..at + len], e.flags & WIDE != 0, &mut buf);
                }
                for k in 0..words.len() {
                    has[k][i] = has[k][p] || (need && m & wmasks[k] == wmasks[k] && contains(&buf, &words[k]));
                }
            }
            at += len;
        }
        has
    }

    /// The best `limit` entries for these words (lower case): each word in
    /// the name or in a folder above it, at least one in the name; scored by
    /// how well they match ([`rank`]), lifted by a recent modification,
    /// lowered by depth. Best first. Large indexes are looked through on
    /// `threads` threads at once.
    pub fn search(&self, words: &[Vec<u8>], now: u32, limit: usize, threads: usize) -> Vec<Found> {
        if words.is_empty() || limit == 0 || self.entries.is_empty() {
            return Vec::new();
        }
        let wmasks: Vec<u32> = words.iter().map(|w| rank::mask(w)).collect();
        // With more than one word, a word may be in a folder above.
        let held: Vec<Vec<bool>> = if words.len() > 1 {
            self.folders_holding(words, &wmasks)
        } else {
            Vec::new()
        };
        let n = self.entries.len();
        let threads = if n < 200_000 { 1 } else { threads.clamp(1, 8) };
        let per = n.div_ceil(threads).div_ceil(BLOCK) * BLOCK;
        let parts: Vec<Vec<(u32, u32)>> = if threads == 1 {
            vec![self.search_part(words, &wmasks, &held, now, limit, 0, n)]
        } else {
            std::thread::scope(|s| {
                let handles: Vec<_> = (0..threads)
                    .map(|t| {
                        let (from, to) = ((t * per).min(n), ((t + 1) * per).min(n));
                        let (wmasks, held) = (&wmasks, &held);
                        s.spawn(move || self.search_part(words, wmasks, held, now, limit, from, to))
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
            })
        };
        let mut out: Vec<Found> = parts
            .into_iter()
            .flatten()
            .map(|(score, id)| Found { id, score })
            .collect();
        out.sort_by(|a, b| b.score.cmp(&a.score).then(a.id.cmp(&b.id)));
        out.truncate(limit);
        out
    }

    /// The best of entries `from..to` (`from` at a block's start): (score, id).
    #[allow(clippy::too_many_arguments)]
    fn search_part(
        &self,
        words: &[Vec<u8>],
        wmasks: &[u32],
        held: &[Vec<bool>],
        now: u32,
        limit: usize,
        from: usize,
        to: usize,
    ) -> Vec<(u32, u32)> {
        use std::cmp::Reverse;
        let mut heap: BinaryHeap<Reverse<(u32, Reverse<u32>)>> = BinaryHeap::with_capacity(limit + 1);
        if from >= to {
            return Vec::new();
        }
        let mut buf = Vec::with_capacity(256);
        let mut at = self.starts[from / BLOCK] as usize;
        for i in from..to {
            let e = self.entries[i];
            let len = e.name_len as usize;
            let start = at;
            at += len;
            if e.flags & (DEAD | ROOT) != 0 {
                continue;
            }
            let m = self.masks[i];
            if !wmasks.iter().any(|w| m & w == *w) {
                continue;
            }
            let name = &self.names[start..start + len];
            let lower = lower_into(name, e.flags & WIDE != 0, &mut buf);
            let mut total = 0u32;
            let mut in_name = 0;
            let mut ok = true;
            for (k, (w, wm)) in words.iter().zip(wmasks).enumerate() {
                if m & wm == *wm
                    && let Some(h) = rank::match_word(w, name, lower)
                {
                    total += h.score;
                    in_name += 1;
                } else if held.get(k).is_some_and(|h| e.parent != NONE && h[e.parent as usize]) {
                    total += rank::IN_FOLDER;
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok || in_name == 0 {
                continue;
            }
            let score = (total + rank::recency(e.mtime, now)).saturating_sub(rank::depth_cost(e.depth));
            let key = (score, Reverse(i as u32));
            if heap.len() < limit {
                heap.push(Reverse(key));
            } else if heap.peek().is_some_and(|w| key > w.0) {
                heap.pop();
                heap.push(Reverse(key));
            }
        }
        heap.into_iter()
            .map(|Reverse((score, Reverse(id)))| (score, id))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// A small tree: /r/{Documents/{report.pdf, notes/{todo.txt}}, Music/song.flac}
    fn tree() -> (Index, HashMap<&'static str, u32>) {
        let mut ix = Index::new(vec![PathBuf::from("/r")], 7);
        let mut ids = HashMap::new();
        let docs = ix.push(0, b"Documents", DIR, 100);
        ids.insert("docs", docs);
        ids.insert("report", ix.push(docs, b"report.pdf", 0, 100));
        let notes = ix.push(docs, b"notes", DIR, 100);
        ids.insert("notes", notes);
        ids.insert("todo", ix.push(notes, b"todo.txt", 0, 100));
        let music = ix.push(0, b"Music", DIR, 100);
        ids.insert("music", music);
        ids.insert("song", ix.push(music, b"song.flac", 0, 100));
        (ix, ids)
    }

    #[test]
    fn paths_and_lookups() {
        let (ix, ids) = tree();
        assert_eq!(ix.len(), 6);
        assert_eq!(ix.dirs(), 3);
        assert_eq!(ix.path(ids["todo"]), PathBuf::from("/r/Documents/notes/todo.txt"));
        assert_eq!(ix.path(0), PathBuf::from("/r"));
        assert_eq!(ix.entry(ids["todo"]).depth, 3);
        let all: HashSet<u32> = (0..ix.slots() as u32)
            .filter(|i| ix.entry(*i).flags & DIR != 0)
            .collect();
        let ch = ix.children_of(&all);
        assert_eq!(
            ix.find(Path::new("/r/Documents/notes/todo.txt"), &ch),
            Some(ids["todo"])
        );
        assert_eq!(ix.find(Path::new("/r/Documents/none"), &ch), None);
        assert_eq!(ix.find(Path::new("/elsewhere"), &ch), None);
        let (off, list) = ix.all_children();
        let docs = ids["docs"] as usize;
        assert_eq!(
            &list[off[docs] as usize..off[docs + 1] as usize],
            [ids["report"], ids["notes"]]
        );
    }

    #[test]
    fn names_past_a_block_are_found() {
        let mut ix = Index::new(vec![PathBuf::from("/r")], 1);
        let ids: Vec<u32> = (0..100)
            .map(|i| ix.push(0, format!("file-{i}.txt").as_bytes(), 0, 1))
            .collect();
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(ix.name(*id), format!("file-{i}.txt").as_bytes());
        }
        ix.remove(&ids[..60]);
        let map = ix.compact();
        assert_eq!(ix.name(map[ids[77] as usize]), b"file-77.txt");
        assert_eq!(ix.slots(), 41);
    }

    #[test]
    fn a_folder_goes_with_what_is_in_it_and_compacting_keeps_the_rest() {
        let (mut ix, ids) = tree();
        let gone = ix.remove(&[ids["docs"]]);
        assert_eq!(gone, [ids["docs"], ids["notes"]]);
        assert_eq!(ix.len(), 2);
        assert!(!ix.live(ids["todo"]));
        assert!(ix.live(ids["song"]));
        assert!(ix.wants_compacting(1));
        let map = ix.compact();
        assert_eq!(map[ids["todo"] as usize], NONE);
        let song = map[ids["song"] as usize];
        assert_eq!(ix.path(song), PathBuf::from("/r/Music/song.flac"));
        assert_eq!(ix.slots(), 3);
        // A root does not go.
        ix.remove(&[0]);
        assert_eq!(ix.len(), 2);
    }

    #[test]
    fn the_search_ranks_and_limits() {
        let (mut ix, ids) = tree();
        let now = 1_000_000;
        let found = |ix: &Index, q: &str| -> Vec<String> {
            ix.search(&rank::words(q), now, 10, 1)
                .into_iter()
                .map(|f| String::from_utf8_lossy(ix.name(f.id)).into_owned())
                .collect()
        };
        assert_eq!(found(&ix, "report"), ["report.pdf"]);
        assert_eq!(found(&ix, "REPO"), ["report.pdf"]);
        // A word in a folder above, with one in the name.
        assert_eq!(found(&ix, "todo notes"), ["todo.txt"]);
        assert_eq!(found(&ix, "todo docum"), ["todo.txt"], "two folders up");
        assert!(found(&ix, "notes music").is_empty());
        // A recent file before an old one of the same match.
        let fresh = ix.push(ids["music"], b"report-b.pdf", 0, now - 10);
        let old = ix.push(ids["music"], b"report-a.pdf", 0, 1);
        let got = ix.search(&rank::words("report-"), now, 10, 1);
        assert_eq!(got[0].id, fresh);
        assert_eq!(got[1].id, old);
        assert_eq!(ix.search(&rank::words("report"), now, 1, 1).len(), 1, "the limit");
        // Shallower first.
        let deep = ix.push(ids["notes"], b"song.flac", 0, 100);
        let got = ix.search(&rank::words("song"), now, 10, 1);
        assert_eq!(got[0].id, ids["song"]);
        assert_eq!(got[1].id, deep);
        // Gone entries are not found.
        ix.remove(&[ids["music"]]);
        assert_eq!(found(&ix, "song"), ["song.flac"]);
        assert!(ix.search(&[], now, 10, 1).is_empty());
    }

    #[test]
    fn several_threads_find_what_one_does() {
        let mut ix = Index::new(vec![PathBuf::from("/r")], 1);
        let d = ix.push(0, b"photos 2024", DIR, 1);
        for i in 0..250_000u32 {
            let name = format!("{} {i}.jpg", ["beach", "report", "cat"][i as usize % 3]);
            ix.push(if i % 2 == 0 { d } else { 0 }, name.as_bytes(), 0, i);
        }
        for q in ["beach", "rep 2024", "cat 99"] {
            let one = ix.search(&rank::words(q), 300_000, 50, 1);
            let four = ix.search(&rank::words(q), 300_000, 50, 4);
            assert_eq!(one, four, "{q}");
            assert_eq!(one.len(), 50);
        }
    }

    #[test]
    fn parts_that_do_not_hold_together_are_refused() {
        let (ix, _) = tree();
        let parts = |ix: &Index| (ix.roots.clone(), ix.entries.clone(), ix.names.clone());
        let (r, e, n) = parts(&ix);
        assert_eq!(Index::from_parts(r.clone(), e.clone(), n.clone(), 7).unwrap(), ix);
        // A folder after what is in it.
        let mut bad = e.clone();
        bad[2].parent = 5;
        assert!(Index::from_parts(r.clone(), bad, n.clone(), 7).is_none());
        // Names longer or shorter than the entries say.
        let mut bad = e.clone();
        bad[3].name_len = 200;
        assert!(Index::from_parts(r.clone(), bad, n.clone(), 7).is_none());
        let mut longer = n.clone();
        longer.push(b'x');
        assert!(Index::from_parts(r.clone(), e.clone(), longer, 7).is_none());
        // A root that is not one, a wrong depth, a file as a folder.
        let mut bad = e.clone();
        bad[0].flags = DIR;
        assert!(Index::from_parts(r.clone(), bad, n.clone(), 7).is_none());
        let mut bad = e.clone();
        bad[2].depth = 9;
        assert!(Index::from_parts(r.clone(), bad, n.clone(), 7).is_none());
        let mut bad = e.clone();
        bad[3].parent = 2;
        assert!(Index::from_parts(r, bad, n, 7).is_none());
    }
}
