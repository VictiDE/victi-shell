//! Lyrics for the player, from lrclib.net (no account), and only while
//! `[player] lyrics` of shell.toml is on, which it is not by default.
//!
//! The player asks (`player.req`, "SEQ lyrics JSON") for what plays while it
//! is shown; the supervisor, not the scene, goes out to the network, so a
//! scene has no way to: with the setting off it is answered "off" and
//! nothing is fetched. What is sent is the artist, the title, the album and
//! the length of the song ([`Track`]), and nothing else: no account, no
//! address of this machine but the one any request has, a plain user agent.
//!
//! Each answer is kept in `$XDG_CACHE_HOME/victi-shell/lyrics/` (named by a
//! hash of the track): timed lyrics for good, plain text or nothing for two
//! weeks (lrclib grows), then asked again. A fetch is `curl` (as scaena
//! fetches covers; no curl, no lyrics) with a 5 s connection timeout and 8 s
//! in all per question, at most three questions a song, one song at a time:
//! a newer song waits for the current one and the older is dropped.
//!
//! `VICTI_SHELL_LYRICS_URL` replaces `https://lrclib.net/api` (for the tests,
//! which serve their own).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Where lrclib's API is.
pub const BASE: &str = "https://lrclib.net/api";
/// How far an answer's length may be from the song's and its timed lines
/// still be sung along (the earlier design's).
const MAX_DRIFT: f64 = 8.0;
/// How long plain text or nothing is kept before it is asked again.
const RECHECK: Duration = Duration::from_secs(14 * 24 * 3600);
/// The most of an answer read.
const MOST_BYTES: u64 = 2 << 20;
/// The most lines the player holds (`model lyr max …` in player/player.scn).
pub const MAX_LINES: usize = 120;

/// What is sent: the artist, the title, the album and the length, in whole
/// seconds (0: not known).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub length: u32,
}

impl Track {
    /// The player's question, `{"artist","title","album","length"}`; any
    /// other field is ignored. None without a title.
    pub fn from_json(text: &str) -> Option<Track> {
        let v: Value = serde_json::from_str(text).ok()?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let title = s("title");
        if title.is_empty() {
            return None;
        }
        let length = v.get("length").and_then(Value::as_f64).unwrap_or(0.0);
        Some(Track {
            artist: s("artist"),
            title,
            album: s("album"),
            length: if length.is_finite() && length > 0.0 {
                length.round().min(f64::from(u32::MAX)) as u32
            } else {
                0
            },
        })
    }

    /// What tells this song's answer from another's, as the player writes it
    /// (`core.track_key` in player/logic/core.luau).
    pub fn key(&self) -> String {
        format!("{}\n{}\n{}\n{}", self.artist, self.title, self.album, self.length)
    }
}

/// What there is for a song.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Timed lines: seconds into the song, and the words ("" for a pause).
    Synced(Vec<(f64, String)>),
    /// Untimed lines.
    Plain(Vec<String>),
    Missing,
}

/// `text lyrics.data`: the answer as the player reads it.
pub fn answer_json(key: &str, answer: &Answer) -> String {
    let v = match answer {
        Answer::Synced(lines) => json!({
            "key": key,
            "state": "synced",
            "lines": lines.iter().take(MAX_LINES).map(|(t, w)| json!({ "t": t, "text": w })).collect::<Vec<_>>(),
        }),
        Answer::Plain(lines) => json!({
            "key": key,
            "state": "plain",
            "lines": lines.iter().take(MAX_LINES).map(|w| json!({ "t": -1, "text": w })).collect::<Vec<_>>(),
        }),
        Answer::Missing => json!({ "key": key, "state": "missing" }),
    };
    v.to_string()
}

/// `text lyrics.data` while `[player] lyrics` is off.
pub fn off_json(key: &str) -> String {
    json!({ "key": key, "state": "off" }).to_string()
}

/// LRC text (`[mm:ss.xx] words`) as timed lines, in order. Tags such as
/// `[ar: …]` go; a line with several stamps is there once for each; word
/// timing (`<00:18.89>`) goes, the words stay.
pub fn parse_lrc(text: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim_start();
        let mut stamps = Vec::new();
        while let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else { break };
            match stamp(&after[..end]) {
                Some(t) => stamps.push(t),
                None => break,
            }
            rest = &after[end + 1..];
        }
        if stamps.is_empty() {
            continue;
        }
        let words = strip_word_marks(rest).split_whitespace().collect::<Vec<_>>().join(" ");
        for t in stamps {
            out.push(((t * 1000.0).round() / 1000.0, words.clone()));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss:xx` as seconds.
fn stamp(s: &str) -> Option<f64> {
    let (m, rest) = s.split_once(':')?;
    let (sec, frac) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    let digits = |x: &str, most: usize| !x.is_empty() && x.len() <= most && x.bytes().all(|b| b.is_ascii_digit());
    if !digits(m, 3) || !digits(sec, 2) || frac.is_some_and(|f| !digits(f, 3)) {
        return None;
    }
    let f = frac.map_or(0.0, |f| format!("0.{f}").parse::<f64>().unwrap_or(0.0));
    Some(m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()? + f)
}

fn strip_word_marks(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('>') {
            Some(end) if stamp(&after[..end]).is_some() => rest = &after[end + 1..],
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A text as a query parameter (RFC 3986's unreserved characters as they are).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn ask(base: &str, path: &str, pairs: &[(&str, &str)]) -> String {
    let q: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect();
    format!("{}/{path}?{}", base.trim_end_matches('/'), q.join("&"))
}

/// What to ask lrclib, best first: the exact signature (artist, title,
/// album, length), the same without the album (players disagree on it),
/// then a search by title and artist. Never anything but those four.
pub fn questions(track: &Track, base: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !track.artist.is_empty() {
        if track.length > 0 {
            let len = track.length.to_string();
            if !track.album.is_empty() {
                out.push(ask(
                    base,
                    "get",
                    &[
                        ("artist_name", &track.artist),
                        ("track_name", &track.title),
                        ("album_name", &track.album),
                        ("duration", &len),
                    ],
                ));
            }
            out.push(ask(
                base,
                "get",
                &[
                    ("artist_name", &track.artist),
                    ("track_name", &track.title),
                    ("duration", &len),
                ],
            ));
        }
        out.push(ask(
            base,
            "search",
            &[("track_name", &track.title), ("artist_name", &track.artist)],
        ));
    } else {
        out.push(ask(base, "search", &[("track_name", &track.title)]));
    }
    out
}

fn plain_words(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A search answers other songs too: the title has to be this one's (the
/// same words, or one inside the other: "Song" and "Song (Remastered)").
fn same_song(record: &Value, track: &Track) -> bool {
    let Some(name) = record.get("trackName").and_then(Value::as_str) else {
        return true;
    };
    let (a, b) = (plain_words(name), plain_words(&track.title));
    !a.is_empty()
        && !b.is_empty()
        && (a == b || format!(" {b} ").contains(&format!(" {a} ")) || format!(" {a} ").contains(&format!(" {b} ")))
}

/// The best of lrclib's records (from `get`, one; from `search`, a list)
/// for the track: timed lines of a cut close enough in length first; timed
/// lines of another cut would run ahead of the singer, so those count as
/// plain text.
pub fn best(records: &[Value], track: &Track) -> Answer {
    let len = f64::from(track.length);
    let mut found: Option<(f64, Answer)> = None;
    for r in records {
        if !same_song(r, track) {
            continue;
        }
        let synced = r.get("syncedLyrics").and_then(Value::as_str).unwrap_or("");
        let plain = r.get("plainLyrics").and_then(Value::as_str).unwrap_or("");
        let dur = r.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
        let off = if len > 0.0 && dur > 0.0 { (dur - len).abs() } else { 0.0 };
        let timed = if off <= MAX_DRIFT {
            parse_lrc(synced)
        } else {
            Vec::new()
        };
        let (score, answer) = if !timed.is_empty() {
            (1000.0 - off, Answer::Synced(timed))
        } else {
            let text = if !plain.trim().is_empty() {
                plain.to_owned()
            } else {
                parse_lrc(synced)
                    .into_iter()
                    .map(|(_, w)| w)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            if text.trim().is_empty() {
                continue;
            }
            (-off, Answer::Plain(text.lines().map(|l| l.trim().to_owned()).collect()))
        };
        if found.as_ref().is_none_or(|(s, _)| score > *s) {
            found = Some((score, answer));
        }
    }
    found.map_or(Answer::Missing, |(_, a)| a)
}

/// lrclib's answer to one question as records: an object, or a list of them.
pub fn records(body: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Array(a)) => a.into_iter().filter(Value::is_object).collect(),
        Ok(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

// ── the cache ──────────────────────────────────────────────────────

/// FNV-1a, 64 bits: a file name for a track that does not change between
/// releases of Rust.
fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn cache_file(dir: &Path, track: &Track) -> PathBuf {
    dir.join(format!("{:016x}.json", hash(&track.key())))
}

/// The cache's folder: `$XDG_CACHE_HOME/victi-shell/lyrics`, else
/// `~/.cache/victi-shell/lyrics`; none without either.
pub fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".cache"))
        })?;
    Some(base.join("victi-shell").join("lyrics"))
}

fn now_secs(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the cache keeps for an answer, with when.
pub fn cache_record(answer: &Answer, now: SystemTime) -> String {
    let at = now_secs(now);
    match answer {
        Answer::Synced(lines) => {
            json!({ "synced": lines.iter().map(|(t, w)| json!([t, w])).collect::<Vec<_>>(), "at": at }).to_string()
        }
        Answer::Plain(lines) => json!({ "plain": lines, "at": at }).to_string(),
        Answer::Missing => json!({ "missing": true, "at": at }).to_string(),
    }
}

/// An answer the cache keeps, if it may still be used: timed lines always,
/// plain text or nothing for two weeks.
pub fn from_cache(text: &str, now: SystemTime) -> Option<Answer> {
    let v: Value = serde_json::from_str(text).ok()?;
    if let Some(lines) = v.get("synced").and_then(Value::as_array) {
        let lines: Vec<(f64, String)> = lines
            .iter()
            .filter_map(|l| Some((l.get(0)?.as_f64()?, l.get(1)?.as_str()?.to_owned())))
            .collect();
        return (!lines.is_empty()).then_some(Answer::Synced(lines));
    }
    let at = v.get("at").and_then(Value::as_u64)?;
    if now_secs(now).saturating_sub(at) > RECHECK.as_secs() {
        return None;
    }
    if let Some(lines) = v.get("plain").and_then(Value::as_array) {
        return Some(Answer::Plain(
            lines.iter().filter_map(|l| l.as_str().map(str::to_owned)).collect(),
        ));
    }
    v.get("missing").map(|_| Answer::Missing)
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    let part = path.with_extension(format!("part{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&part)?;
    f.write_all(text.as_bytes())?;
    drop(f);
    std::fs::rename(&part, path)
}

// ── the network ────────────────────────────────────────────────────

/// One question, through curl: (HTTP status, body). 0 when it did not get
/// an answer at all (no network, a timeout, no curl).
fn fetch(url: &str) -> (u16, String) {
    let https_only = url.starts_with("https://");
    let out = std::process::Command::new("curl")
        // First of all: no ~/.curlrc.
        .arg("-q")
        .args(["--silent", "--location", "--max-redirs", "3"])
        .args(["--proto", if https_only { "=https" } else { "=http,https" }])
        .args(["--proto-redir", if https_only { "=https" } else { "=http,https" }])
        .args(["--connect-timeout", "5", "--max-time", "8"])
        .args(["--max-filesize", &MOST_BYTES.to_string()])
        .args(["--user-agent", "victi-shell (VictiDE's player)"])
        .args(["--write-out", "\n%{http_code}"])
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let Ok(out) = out else { return (0, String::new()) };
    let text = String::from_utf8_lossy(&out.stdout);
    match text.rsplit_once('\n') {
        Some((body, code)) => (code.trim().parse().unwrap_or(0), body.to_owned()),
        None => (0, String::new()),
    }
}

/// The answer for a track: from the cache, else asked of lrclib and kept.
/// `fetch` is the network (curl; a stand-in in the tests).
pub fn look_up(
    track: &Track,
    base: &str,
    dir: Option<&Path>,
    now: SystemTime,
    fetch: &dyn Fn(&str) -> (u16, String),
) -> Answer {
    let file = dir.map(|d| cache_file(d, track));
    if let Some(a) = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| from_cache(&t, now))
    {
        return a;
    }
    let mut all = Vec::new();
    // lrclib did not answer one of them (a timeout, a 5xx): no answer about
    // the song, so nothing is kept and it is asked again next time.
    let mut flaky = false;
    for q in questions(track, base) {
        let (code, body) = fetch(&q);
        match code {
            200 => all.extend(records(&body)),
            404 => {}
            _ => flaky = true,
        }
        if let Answer::Synced(_) = best(&all, track) {
            break;
        }
    }
    let answer = best(&all, track);
    if let Some(f) = &file
        && (!flaky || matches!(answer, Answer::Synced(_)))
        && let Err(e) = write_private(f, &cache_record(&answer, now))
    {
        eprintln!("victi-shell: lyrics: could not keep them in {}: {e}", f.display());
    }
    answer
}

/// The lyrics' worker: one song at a time, the newest asked for next.
pub struct Lyrics {
    state: Mutex<(Option<Track>, bool)>,
    answer: Box<dyn Fn(String) + Send + Sync>,
}

impl Lyrics {
    /// `answer` gets each `text lyrics.data` value for the player.
    pub fn new(answer: impl Fn(String) + Send + Sync + 'static) -> Arc<Lyrics> {
        Arc::new(Lyrics {
            state: Mutex::new((None, false)),
            answer: Box::new(answer),
        })
    }

    /// Asks for a track's lyrics. Only called while `[player] lyrics` is on.
    pub fn ask(self: &Arc<Self>, track: Track) {
        let mut st = self.state.lock().unwrap();
        st.0 = Some(track);
        if st.1 {
            return;
        }
        st.1 = true;
        drop(st);
        let me = self.clone();
        let started = std::thread::Builder::new().name("lyrics".into()).spawn(move || {
            let base = std::env::var("VICTI_SHELL_LYRICS_URL")
                .ok()
                .filter(|b| !b.trim().is_empty())
                .unwrap_or_else(|| BASE.to_owned());
            let dir = cache_dir();
            loop {
                let Some(track) = me.state.lock().unwrap().0.take() else {
                    me.state.lock().unwrap().1 = false;
                    return;
                };
                let answer = look_up(&track, &base, dir.as_deref(), SystemTime::now(), &fetch);
                crate::debug!(
                    "lyrics: {:?} — {:?}: {}",
                    track.artist,
                    track.title,
                    match &answer {
                        Answer::Synced(l) => format!("{} timed lines", l.len()),
                        Answer::Plain(l) => format!("{} plain lines", l.len()),
                        Answer::Missing => "none".to_owned(),
                    }
                );
                // A newer song is waiting: this answer is of no use.
                if me.state.lock().unwrap().0.is_none() {
                    (me.answer)(answer_json(&track.key(), &answer));
                }
            }
        });
        if started.is_err() {
            self.state.lock().unwrap().1 = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn track() -> Track {
        Track {
            artist: "Ada & The Machines".into(),
            title: "Night Bus".into(),
            album: "Late".into(),
            length: 200,
        }
    }

    #[test]
    fn lrc_is_read_as_timed_lines_in_order() {
        let lines = parse_lrc(
            "[ar: Someone]\n[ti: A song]\n[00:12.50]First line\n[00:05.00][01:05.00]  Twice  sung \n\
             [00:20.4]<00:20.40>Word <00:21.00>by <00:21.50>word\n[00:30.00]\nno stamp here\n[1:02:03]odd\n[02:00:15]Colons",
        );
        assert_eq!(
            lines,
            vec![
                (5.0, "Twice sung".to_owned()),
                (12.5, "First line".to_owned()),
                (20.4, "Word by word".to_owned()),
                (30.0, String::new()),
                (62.03, "odd".to_owned()),
                (65.0, "Twice sung".to_owned()),
                (120.15, "Colons".to_owned()),
            ]
        );
        assert!(parse_lrc("").is_empty());
        assert!(parse_lrc("just words\n[xx:yy]no").is_empty());
        // A `<` that is no word mark stays.
        assert_eq!(parse_lrc("[00:01.00]a <3 b")[0].1, "a <3 b");
    }

    #[test]
    fn only_the_artist_title_album_and_length_are_asked() {
        let qs = questions(&track(), "https://lrclib.net/api/");
        assert_eq!(
            qs,
            [
                "https://lrclib.net/api/get?artist_name=Ada%20%26%20The%20Machines&track_name=Night%20Bus&album_name=Late&duration=200",
                "https://lrclib.net/api/get?artist_name=Ada%20%26%20The%20Machines&track_name=Night%20Bus&duration=200",
                "https://lrclib.net/api/search?track_name=Night%20Bus&artist_name=Ada%20%26%20The%20Machines",
            ]
        );
        let allowed = ["artist_name", "track_name", "album_name", "duration"];
        for q in &qs {
            let (_, query) = q.split_once('?').unwrap();
            for pair in query.split('&') {
                assert!(allowed.contains(&pair.split('=').next().unwrap()), "{q}");
            }
        }
        // No length: no exact signature; no artist: a search by title.
        let mut t = track();
        t.length = 0;
        assert_eq!(questions(&t, BASE).len(), 1);
        t.artist.clear();
        assert_eq!(questions(&t, BASE), [format!("{BASE}/search?track_name=Night%20Bus")]);
        assert_eq!(encode("Сон ü/?"), "%D0%A1%D0%BE%D0%BD%20%C3%BC%2F%3F");
    }

    #[test]
    fn the_players_question_gives_the_four_fields_only() {
        let t = Track::from_json(
            r#"{"artist":" Ada ","title":"Night Bus","album":"Late","length":199.6,"player":"x","art":"/home/me/a.png"}"#,
        )
        .unwrap();
        assert_eq!(
            t,
            Track {
                artist: "Ada".into(),
                title: "Night Bus".into(),
                album: "Late".into(),
                length: 200
            }
        );
        assert_eq!(t.key(), "Ada\nNight Bus\nLate\n200");
        assert_eq!(Track::from_json(r#"{"artist":"a","title":"  "}"#), None);
        assert_eq!(Track::from_json("not json"), None);
        assert_eq!(Track::from_json(r#"{"title":"t","length":-3}"#).unwrap().length, 0);
    }

    #[test]
    fn the_best_answer_is_timed_lines_of_the_same_cut() {
        let t = track();
        let rec = |name: &str, dur: f64, synced: &str, plain: &str| json!({ "trackName": name, "duration": dur, "syncedLyrics": synced, "plainLyrics": plain });
        // Timed lines of another cut (30 s longer) are plain text; the right cut wins.
        let records = vec![
            rec("Night Bus (Extended)", 230.0, "[00:01.00]long", "long"),
            rec("Night Bus", 201.0, "[00:02.00]right", "right"),
            rec("Day Train", 200.0, "[00:01.00]other song", ""),
        ];
        assert_eq!(best(&records, &t), Answer::Synced(vec![(2.0, "right".into())]));
        assert_eq!(best(&records[..1], &t), Answer::Plain(vec!["long".into()]));
        assert_eq!(best(&records[2..], &t), Answer::Missing);
        assert_eq!(best(&[], &t), Answer::Missing);
        // Plain only.
        assert_eq!(
            best(&[rec("night bus", 0.0, "", "a\n b ")], &t),
            Answer::Plain(vec!["a".into(), "b".into()])
        );
        assert_eq!(records("[{\"a\":1},2]").len(), 1);
        assert_eq!(records("{\"code\":404}").len(), 1);
        assert!(records("<html>").is_empty());
    }

    #[test]
    fn what_the_player_is_told() {
        let v: Value = serde_json::from_str(&answer_json("k", &Answer::Synced(vec![(1.5, "a".into())]))).unwrap();
        assert_eq!(
            v,
            json!({ "key": "k", "state": "synced", "lines": [{ "t": 1.5, "text": "a" }] })
        );
        let v: Value = serde_json::from_str(&answer_json("k", &Answer::Plain(vec!["a".into()]))).unwrap();
        assert_eq!(v["state"], "plain");
        assert_eq!(v["lines"][0]["t"], -1);
        let v: Value = serde_json::from_str(&off_json("k")).unwrap();
        assert_eq!(v, json!({ "key": "k", "state": "off" }));
        let many = Answer::Plain((0..500).map(|i| i.to_string()).collect());
        let v: Value = serde_json::from_str(&answer_json("k", &many)).unwrap();
        assert_eq!(v["lines"].as_array().unwrap().len(), MAX_LINES);
    }

    #[test]
    fn the_cache_keeps_timed_lines_and_asks_again_after_two_weeks() {
        let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let later = now + Duration::from_secs(15 * 24 * 3600);
        let synced = Answer::Synced(vec![(1.0, "a".into())]);
        assert_eq!(from_cache(&cache_record(&synced, now), later), Some(synced));
        for a in [Answer::Plain(vec!["a".into()]), Answer::Missing] {
            let kept = cache_record(&a, now);
            assert_eq!(from_cache(&kept, now + Duration::from_secs(3600)), Some(a));
            assert_eq!(from_cache(&kept, later), None);
        }
        assert_eq!(from_cache("garbage", now), None);
    }

    #[test]
    fn a_song_is_asked_once_and_then_read_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let asked = RefCell::new(Vec::new());
        let net = |url: &str| {
            asked.borrow_mut().push(url.to_owned());
            if url.contains("album_name") {
                (404, "{}".to_owned())
            } else {
                (200, r#"{"trackName":"Night Bus","duration":200,"syncedLyrics":"[00:03.00]hello","plainLyrics":"hello"}"#.to_owned())
            }
        };
        let a = look_up(&track(), "http://127.0.0.1:1", Some(dir.path()), now, &net);
        assert_eq!(a, Answer::Synced(vec![(3.0, "hello".into())]));
        // The exact signature, then without the album, which answered: no search.
        assert_eq!(asked.borrow().len(), 2);
        let again = look_up(&track(), "http://127.0.0.1:1", Some(dir.path()), now, &net);
        assert_eq!(again, a);
        assert_eq!(asked.borrow().len(), 2, "read from the cache");
        let file = cache_file(dir.path(), &track());
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_network_that_does_not_answer_is_not_kept_as_no_lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let down = |_: &str| (0, String::new());
        assert_eq!(look_up(&track(), BASE, Some(dir.path()), now, &down), Answer::Missing);
        assert!(!cache_file(dir.path(), &track()).exists());
        // lrclib saying there is nothing is kept.
        let none = |_: &str| (404, "{}".to_owned());
        assert_eq!(look_up(&track(), BASE, Some(dir.path()), now, &none), Answer::Missing);
        assert!(cache_file(dir.path(), &track()).exists());
    }
}
