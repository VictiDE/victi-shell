//! How well a typed word matches a file's name, and how the other things
//! that make a file the one wanted (modified lately, opened from the
//! launcher before, near the top of its folder) lift it.
//!
//! The classes, best first: the whole name, the name without its extension,
//! the start of the name, the start of a word in it (after a space, `-`,
//! `_`, `.`, a bracket, between a lower case letter and a capital, or where
//! digits begin), anywhere in it, and its letters in order with gaps (only
//! for words of three letters or more, and not too many gaps).

/// What a word matched, and where (bytes of the lower-cased name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub score: u32,
    /// The matched letters, `start..end`; for letters with gaps, from the
    /// first to the last.
    pub start: usize,
    pub end: usize,
}

pub const EXACT: u32 = 1000;
pub const STEM: u32 = 950;
pub const PREFIX: u32 = 800;
pub const WORD_START: u32 = 600;
pub const INSIDE: u32 = 400;
pub const LETTERS: u32 = 200;
/// A word found in a folder above the file, not in its name.
pub const IN_FOLDER: u32 = 60;

fn is_separator(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'-' | b'_' | b'.' | b'(' | b')' | b'[' | b']' | b',' | b'+' | b'@' | b'#'
    )
}

/// Whether a match at `at` starts a word of `name` (`lower` its lower case,
/// the same length when `name` is ASCII).
fn word_start(name: &[u8], lower: &[u8], at: usize) -> bool {
    if at == 0 {
        return true;
    }
    let before = lower[at - 1];
    if is_separator(before) {
        return true;
    }
    if name.len() == lower.len() {
        let (b, c) = (name[at - 1], name[at]);
        // camelCase, and where digits begin or end.
        if b.is_ascii_lowercase() && c.is_ascii_uppercase() {
            return true;
        }
        if b.is_ascii_digit() != c.is_ascii_digit() && (b.is_ascii_alphanumeric() && c.is_ascii_alphanumeric()) {
            return true;
        }
    }
    false
}

fn find_from(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let last = hay.len().checked_sub(needle.len())?;
    let mut i = from;
    while i <= last {
        match hay[i..=last].iter().position(|&b| b == first) {
            None => return None,
            Some(k) => {
                let at = i + k;
                if &hay[at..at + needle.len()] == needle {
                    return Some(at);
                }
                i = at + 1;
            }
        }
    }
    None
}

/// How well `word` (lower case) matches a name: `name` as it is written,
/// `lower` its lower case. `None`: it does not.
pub fn match_word(word: &[u8], name: &[u8], lower: &[u8]) -> Option<Hit> {
    if word.is_empty() || lower.len() < word.len() {
        return None;
    }
    let n = lower.len();
    if lower == word {
        return Some(Hit {
            score: EXACT,
            start: 0,
            end: n,
        });
    }
    // The name without its extension (not a leading dot's).
    if let Some(dot) = lower.iter().rposition(|&b| b == b'.')
        && dot > 0
        && &lower[..dot] == word
    {
        return Some(Hit {
            score: STEM,
            start: 0,
            end: dot,
        });
    }
    if lower.starts_with(word) {
        // Of two names that start so, the shorter is likelier the one.
        let rest = (n - word.len()).min(40) as u32;
        return Some(Hit {
            score: PREFIX - rest,
            start: 0,
            end: word.len(),
        });
    }
    let mut first = None;
    let mut at = 0;
    while let Some(i) = find_from(lower, word, at) {
        if word_start(name, lower, i) {
            return Some(Hit {
                score: WORD_START - (i.min(40) as u32),
                start: i,
                end: i + word.len(),
            });
        }
        first.get_or_insert(i);
        at = i + 1;
    }
    if let Some(i) = first {
        return Some(Hit {
            score: INSIDE - (i.min(40) as u32),
            start: i,
            end: i + word.len(),
        });
    }
    letters(word, lower)
}

/// The letters of `word` in order in `lower`, with gaps: fewer and shorter
/// gaps are better; more gaps than twice the word's length is no match.
fn letters(word: &[u8], lower: &[u8]) -> Option<Hit> {
    if word.len() < 3 {
        return None;
    }
    let mut pos = 0;
    let mut gaps = 0usize;
    let mut start = None;
    let mut last = 0;
    for &c in word {
        let k = lower[pos..].iter().position(|&b| b == c)?;
        let found = pos + k;
        if start.is_some() {
            gaps += found - last - 1;
        } else {
            start = Some(found);
        }
        last = found;
        pos = found + 1;
    }
    if gaps > 2 * word.len() {
        return None;
    }
    Some(Hit {
        score: LETTERS.saturating_sub(gaps as u32 * 8).max(40),
        start: start.unwrap_or(0),
        end: last + 1,
    })
}

/// What being modified lately adds: a day, a week, a month, a year.
pub fn recency(mtime: u32, now: u32) -> u32 {
    if mtime == 0 || mtime > now.saturating_add(86_400) {
        return 0;
    }
    match now.saturating_sub(mtime) {
        a if a < 86_400 => 60,
        a if a < 7 * 86_400 => 40,
        a if a < 31 * 86_400 => 20,
        a if a < 366 * 86_400 => 5,
        _ => 0,
    }
}

/// What a folder level below where the search starts takes off.
pub fn depth_cost(depth: u8) -> u32 {
    u32::from(depth.saturating_sub(1)) * 12
}

/// What being opened from the launcher before adds: how often (a log, so a
/// file opened a hundred times does not hide everything else) and how
/// lately.
pub fn opened(times: u32, last: u64, now: u64) -> u32 {
    if times == 0 {
        return 0;
    }
    let often = (32 - times.leading_zeros()) * 40;
    let lately = match now.saturating_sub(last) {
        a if a < 3600 => 120,
        a if a < 86_400 => 80,
        a if a < 7 * 86_400 => 40,
        _ => 0,
    };
    often + lately
}

/// The typed words, lower case, split at spaces.
pub fn words(query: &str) -> Vec<Vec<u8>> {
    query
        .split_whitespace()
        .map(|w| w.to_lowercase().into_bytes())
        .collect()
}

/// Which bit of [`mask`] a byte sets: each letter its own, the digits one,
/// `.`, `-`, `_` and the space one each, anything else the last.
fn bit(b: u8) -> u32 {
    match b {
        b'a'..=b'z' => 1 << (b - b'a'),
        b'0'..=b'9' => 1 << 26,
        b'.' => 1 << 27,
        b'-' => 1 << 28,
        b'_' => 1 << 29,
        b' ' => 1 << 30,
        _ => 1 << 31,
    }
}

/// The bytes a lower-cased name holds, as a set: a word whose set is not
/// all in a name's cannot match it in any class, so most names are passed
/// over with one comparison.
pub fn mask(lower: &[u8]) -> u32 {
    lower.iter().fold(0, |m, &b| m | bit(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(word: &str, name: &str) -> Option<(u32, &'static str, String)> {
        let lower = name.to_lowercase();
        match_word(word.as_bytes(), name.as_bytes(), lower.as_bytes()).map(|h| {
            let class = match h.score {
                EXACT => "exact",
                STEM => "stem",
                s if s > WORD_START => "prefix",
                s if s > INSIDE => "word",
                s if s > LETTERS => "inside",
                _ => "letters",
            };
            (h.score, class, lower[h.start..h.end].to_owned())
        })
    }

    #[test]
    fn the_classes_of_a_match() {
        let table: &[(&str, &str, Option<(&str, &str)>)] = &[
            ("report.pdf", "report.pdf", Some(("exact", "report.pdf"))),
            ("report", "Report.pdf", Some(("stem", "report"))),
            ("rep", "Report-2024.pdf", Some(("prefix", "rep"))),
            ("2024", "Report-2024.pdf", Some(("word", "2024"))),
            ("final", "thesis_final.odt", Some(("word", "final"))),
            ("draft", "ThesisDraft.odt", Some(("word", "draft"))),
            ("2024", "report2024.pdf", Some(("word", "2024"))),
            ("port", "Report.pdf", Some(("inside", "port"))),
            ("tsis", "thesis.odt", Some(("letters", "thesis"))),
            ("rpt", "report.pdf", Some(("letters", "report"))),
            ("xyz", "report.pdf", None),
            // Two letters: never with gaps.
            ("rt", "report.pdf", Some(("inside", "rt"))),
            ("rp", "report.pdf", None),
            // Too many gaps.
            ("abc", "a-very-long-name-before-b-and-c", None),
            ("", "x", None),
        ];
        for (word, name, want) in table {
            let got = m(word, name);
            match (want, &got) {
                (None, None) => {}
                (Some((class, span)), Some((_, c, s))) => {
                    assert_eq!((c, s.as_str()), (class, *span), "{word} in {name}: {got:?}")
                }
                _ => panic!("{word} in {name}: wanted {want:?}, got {got:?}"),
            }
        }
    }

    #[test]
    fn better_matches_score_higher() {
        let s = |w: &str, n: &str| m(w, n).map_or(0, |x| x.0);
        assert!(s("notes", "notes") > s("notes", "notes.txt"));
        assert!(s("notes", "notes.txt") > s("notes", "notes-2023.txt"));
        assert!(s("notes", "notes-2023.txt") > s("notes", "old-notes.txt"));
        assert!(s("notes", "old-notes.txt") > s("notes", "footnotes.txt"));
        assert!(s("notes", "footnotes.txt") > s("ntes", "notes.txt"));
        assert!(
            s("rep", "report.pdf") > s("rep", "report-of-the-year.pdf"),
            "shorter first"
        );
    }

    #[test]
    fn non_ascii_names_are_matched_in_lower_case() {
        let name = "Отчёт за год.pdf";
        let lower = name.to_lowercase();
        let h = match_word("отчёт".as_bytes(), name.as_bytes(), lower.as_bytes()).unwrap();
        assert!(h.score > WORD_START);
        assert!(match_word("год".as_bytes(), name.as_bytes(), lower.as_bytes()).is_some());
    }

    #[test]
    fn the_lifts() {
        let now = 2_000_000_000;
        assert_eq!(recency(now - 60, now), 60);
        assert_eq!(recency(now - 3 * 86_400, now), 40);
        assert_eq!(recency(now - 10 * 86_400, now), 20);
        assert_eq!(recency(now - 100 * 86_400, now), 5);
        assert_eq!(recency(now - 900 * 86_400, now), 0);
        assert_eq!(recency(0, now), 0, "not known");
        assert_eq!(recency(now + 10 * 86_400, now), 0, "a clock that was wrong");
        assert_eq!(depth_cost(1), 0);
        assert_eq!(depth_cost(3), 24);
        let t = u64::from(now);
        assert_eq!(opened(0, t, t), 0);
        assert!(opened(1, t - 10, t) > opened(1, t - 100_000, t));
        assert!(opened(8, t - 10, t) > opened(1, t - 10, t));
        assert!(opened(1000, t, t) < 1000, "a log, not the count");
    }

    #[test]
    fn a_mask_holds_what_a_match_needs() {
        let name = mask(b"report-2024.pdf");
        for w in ["rep", "2024", "rpt", "pdf", "-"] {
            assert_eq!(mask(w.as_bytes()) & name, mask(w.as_bytes()), "{w}");
        }
        assert_ne!(mask(b"xyz") & name, mask(b"xyz"));
        assert_eq!(words("  Report  2024 "), [b"report".to_vec(), b"2024".to_vec()]);
    }
}
