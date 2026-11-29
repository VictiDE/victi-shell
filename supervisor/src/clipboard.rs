//! The clipboard history: what was copied lately, text and pictures, newest
//! first, kept in this process's memory only (nothing is written to disk but
//! the small previews of pictures, in the supervisor's own runtime
//! directory, which goes when it does).
//!
//! What is not kept: a selection offered with a password manager's hint
//! (`x-kde-passwordManagerHint`, which KeePassXC, Bitwarden and KDE's
//! programs set on secrets; tools such as `wl-copy --sensitive` mark theirs
//! the same way, and it is what `wl-paste --watch` turns into
//! `CLIPBOARD_STATE=sensitive` for its command), text that is only blanks,
//! anything larger than [`MAX_ENTRY_BYTES`]. Bounded by a count and by the
//! bytes of all entries together; the same content copied again moves to
//! the top instead of being kept twice. Cleared when the session locks
//! (unless told otherwise).
//!
//! The picker (`clipboard/clipboard.scn`) is told the list as JSON
//! ([`History::json`]) and asks back by id: choose one (it becomes the
//! clipboard's selection again), remove one, clear all.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;

/// The largest single entry that is read and kept.
pub const MAX_ENTRY_BYTES: usize = 16 << 20;

/// Whether the types a selection is offered in say it is a secret.
pub fn is_secret(offered: &[String]) -> bool {
    offered.iter().any(|t| {
        let t = t.to_ascii_lowercase();
        t.contains("passwordmanagerhint") || t == "x-kde-cutselection-password" || t.contains("sensitive")
    })
}

/// How much is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub entries: usize,
    pub bytes: usize,
    pub clear_on_lock: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            entries: 50,
            bytes: 64 << 20,
            clear_on_lock: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// A picture of this many pixels.
    Picture(u32, u32),
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    /// The type it was read in.
    pub mime: String,
    pub bytes: Arc<Vec<u8>>,
    /// Seconds since 1970, when it was copied (last).
    pub when: u64,
    /// A picture's preview, once written.
    pub thumb: Option<PathBuf>,
}

impl Entry {
    /// The types it is offered in when chosen again.
    pub fn types(&self) -> Vec<String> {
        match self.kind {
            Kind::Text => [
                "text/plain;charset=utf-8",
                "text/plain",
                "UTF8_STRING",
                "STRING",
                "TEXT",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            Kind::Picture(..) => vec![self.mime.clone()],
        }
    }

    fn text(&self) -> Option<String> {
        matches!(self.kind, Kind::Text).then(|| String::from_utf8_lossy(&self.bytes).into_owned())
    }
}

/// The first lines of a text, for a row: at most `lines` lines and `chars`
/// characters, tabs as spaces, trailing blanks dropped.
pub fn preview(text: &str, lines: usize, chars: usize) -> String {
    let mut out = String::new();
    for (i, line) in text
        .trim_matches(|c: char| c == '\n' || c == '\r')
        .lines()
        .take(lines)
        .enumerate()
    {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line.replace('\t', "    ").trim_end());
    }
    if out.chars().count() > chars {
        out = out.chars().take(chars).collect::<String>().trim_end().to_owned();
        out.push('…');
    }
    out
}

/// What a row says under the preview: "3 lines · 120 characters", "1280 × 720 · PNG".
pub fn detail(e: &Entry) -> String {
    match &e.kind {
        Kind::Text => {
            let t = String::from_utf8_lossy(&e.bytes);
            let lines = t.trim_end_matches('\n').lines().count().max(1);
            let chars = t.chars().count();
            let c = if chars == 1 {
                "1 character".to_owned()
            } else {
                format!("{chars} characters")
            };
            if lines > 1 { format!("{lines} lines · {c}") } else { c }
        }
        Kind::Picture(w, h) => {
            let kind = e.mime.strip_prefix("image/").unwrap_or(&e.mime).to_ascii_uppercase();
            format!("{w} × {h} · {kind}")
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    next: u64,
    pub limits: Limits,
}

impl History {
    pub fn new(limits: Limits) -> History {
        History {
            entries: VecDeque::new(),
            next: 1,
            limits,
        }
    }

    /// New limits (`[clipboard]` changed): what is beyond them goes, oldest
    /// first; the ids that were let go.
    pub fn set_limits(&mut self, limits: Limits) -> Vec<u64> {
        self.limits = limits;
        self.trim()
    }

    #[cfg(test)]
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// The ids of the entries `keep_out` says yes to.
    pub fn entries_where(&self, keep_out: impl Fn(&Entry) -> bool) -> Vec<u64> {
        self.entries.iter().filter(|e| keep_out(e)).map(|e| e.id).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Keeps what was copied; returns its id, and the ids that were let go
    /// (their previews can be removed). `kind` says what it is (a picture's
    /// size, once decoded). Nothing is kept for blank text or what is too large.
    pub fn add(&mut self, kind: Kind, mime: &str, bytes: Vec<u8>, now: u64) -> Option<(u64, Vec<u64>)> {
        if bytes.is_empty() || bytes.len() > MAX_ENTRY_BYTES.min(self.limits.bytes) {
            return None;
        }
        if kind == Kind::Text && String::from_utf8_lossy(&bytes).trim().is_empty() {
            return None;
        }
        // The same again: to the top, with its id and preview.
        if let Some(i) = self.entries.iter().position(|e| e.kind == kind && *e.bytes == bytes) {
            let mut e = self.entries.remove(i).expect("found");
            e.when = now;
            let id = e.id;
            self.entries.push_front(e);
            return Some((id, Vec::new()));
        }
        let id = self.next;
        self.next += 1;
        self.entries.push_front(Entry {
            id,
            kind,
            mime: mime.to_owned(),
            bytes: Arc::new(bytes),
            when: now,
            thumb: None,
        });
        Some((id, self.trim()))
    }

    /// Drops the oldest beyond the limits; returns their ids.
    fn trim(&mut self) -> Vec<u64> {
        let mut gone = Vec::new();
        while self.entries.len() > self.limits.entries.max(1)
            || (self.entries.len() > 1 && self.entries.iter().map(|e| e.bytes.len()).sum::<usize>() > self.limits.bytes)
        {
            if let Some(e) = self.entries.pop_back() {
                gone.push(e.id);
            }
        }
        gone
    }

    pub fn set_thumb(&mut self, id: u64, path: PathBuf) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.thumb = Some(path);
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.id == id)?;
        self.entries.remove(i)
    }

    /// Forgets everything; returns the ids.
    pub fn clear(&mut self) -> Vec<u64> {
        self.entries.drain(..).map(|e| e.id).collect()
    }

    /// The list as the picker reads it: newest first, each with its id, its
    /// kind, a preview (the first lines of a text, a picture's file), what
    /// it is, and when (seconds since 1970).
    pub fn json(&self) -> String {
        let rows: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|e| {
                json!({
                    "id": e.id,
                    "kind": if e.kind == Kind::Text { "text" } else { "picture" },
                    "text": e.text().map(|t| preview(&t, 3, 240)).unwrap_or_default(),
                    "line": e.text().map(|t| preview(&t.split_whitespace().collect::<Vec<_>>().join(" "), 1, 200)).unwrap_or_default(),
                    "detail": detail(e),
                    "thumb": e.thumb.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                    "when": e.when,
                })
            })
            .collect();
        serde_json::Value::Array(rows).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    #[test]
    fn secrets_are_known_by_their_types() {
        let types = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(is_secret(&types(&["text/plain", "x-kde-passwordManagerHint"])));
        assert!(!is_secret(&types(&["text/plain", "UTF8_STRING"])));
    }

    #[test]
    fn newest_first_and_the_same_text_once() {
        let mut h = History::new(Limits::default());
        let a = h.add(Kind::Text, "text/plain", t("alpha"), 1).unwrap().0;
        h.add(Kind::Text, "text/plain", t("beta"), 2).unwrap();
        let again = h.add(Kind::Text, "text/plain", t("alpha"), 3).unwrap().0;
        assert_eq!(a, again, "copied again, it keeps its id");
        let order: Vec<String> = h
            .entries()
            .map(|e| String::from_utf8_lossy(&e.bytes).into_owned())
            .collect();
        assert_eq!(order, ["alpha", "beta"]);
        assert_eq!(h.get(a).unwrap().when, 3);
    }

    #[test]
    fn new_limits_let_go_of_the_oldest() {
        let mut h = History::new(Limits::default());
        let ids: Vec<u64> = ["a", "b", "c", "d"]
            .iter()
            .enumerate()
            .map(|(i, s)| h.add(Kind::Text, "text/plain", t(s), i as u64).unwrap().0)
            .collect();
        assert!(
            h.set_limits(Limits {
                entries: 10,
                ..Limits::default()
            })
            .is_empty()
        );
        let gone = h.set_limits(Limits {
            entries: 2,
            ..Limits::default()
        });
        assert_eq!(gone, [ids[0], ids[1]]);
        assert_eq!(h.len(), 2);
        // By bytes too: the newest is always kept.
        let gone = h.set_limits(Limits {
            entries: 50,
            bytes: 1,
            clear_on_lock: false,
        });
        assert_eq!(gone.len(), 1);
        assert_eq!(h.len(), 1);
        assert!(!h.limits.clear_on_lock);
    }

    #[test]
    fn blanks_and_what_is_too_large_are_not_kept() {
        let mut h = History::new(Limits::default());
        assert!(h.add(Kind::Text, "text/plain", t("  \n\t "), 1).is_none());
        assert!(h.add(Kind::Text, "text/plain", Vec::new(), 1).is_none());
        assert!(
            h.add(Kind::Picture(1, 1), "image/png", vec![0; MAX_ENTRY_BYTES + 1], 1)
                .is_none()
        );
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn the_oldest_go_beyond_the_count_and_the_bytes() {
        let mut h = History::new(Limits {
            entries: 3,
            bytes: 1000,
            clear_on_lock: true,
        });
        for i in 0..5 {
            h.add(Kind::Text, "text/plain", t(&format!("entry {i}")), i).unwrap();
        }
        assert_eq!(h.len(), 3);
        assert_eq!(String::from_utf8_lossy(&h.entries().last().unwrap().bytes), "entry 2");
        // A big one pushes out older ones until the total fits.
        let (_, gone) = h.add(Kind::Picture(10, 10), "image/png", vec![1; 995], 9).unwrap();
        assert_eq!(gone.len(), 3);
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn remove_and_clear() {
        let mut h = History::new(Limits::default());
        let a = h.add(Kind::Text, "text/plain", t("a"), 1).unwrap().0;
        let b = h.add(Kind::Text, "text/plain", t("b"), 1).unwrap().0;
        assert!(h.remove(a).is_some());
        assert!(h.remove(a).is_none());
        assert_eq!(h.clear(), vec![b]);
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn previews_and_details() {
        assert_eq!(preview("one\ntwo\nthree\nfour", 3, 100), "one\ntwo\nthree");
        assert_eq!(preview("\n\n\tindented  \n", 3, 100), "    indented");
        assert_eq!(preview("abcdefghij", 1, 4), "abcd…");
        let mut h = History::new(Limits::default());
        h.add(Kind::Text, "text/plain", t("a\nbb\n"), 1);
        h.add(Kind::Picture(1280, 720), "image/png", vec![1, 2, 3], 2);
        let list: serde_json::Value = serde_json::from_str(&h.json()).unwrap();
        assert_eq!(list[0]["kind"], "picture");
        assert_eq!(list[0]["detail"], "1280 × 720 · PNG");
        assert_eq!(list[1]["detail"], "2 lines · 5 characters");
        assert_eq!(list[1]["line"], "a bb");
    }

    #[test]
    fn text_is_offered_in_every_text_type() {
        let mut h = History::new(Limits::default());
        let id = h.add(Kind::Text, "UTF8_STRING", t("x"), 1).unwrap().0;
        let types = h.get(id).unwrap().types();
        assert!(types.contains(&"text/plain;charset=utf-8".to_owned()) && types.contains(&"UTF8_STRING".to_owned()));
    }
}
