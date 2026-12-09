//! The files of the launcher on fixture trees made here (never a real home).

use super::*;
use std::fs;
use std::os::unix::fs::symlink;

fn config(folders: &[&Path]) -> FilesConfig {
    FilesConfig {
        user_folders: false,
        folders: folders.iter().map(|p| p.display().to_string()).collect(),
        ..FilesConfig::default()
    }
}

fn touch(p: &Path) {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(p, b"x").unwrap();
}

/// A walk of `roots` with `config`'s rules, no watches.
fn walk_of(roots: Vec<Root>, config: &FilesConfig) -> (Index, walk::Outcome) {
    let rules = Rules::new(config, Path::new("/nonexistent-home"), &roots);
    let mut ix = Index::new(roots.iter().map(|r| r.path.clone()).collect(), 1);
    let budget = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let no = || false;
    let w = Walker {
        rules: &rules,
        prev: None,
        inotify: None,
        budget: &budget,
        pause: &no,
        stop: &stop,
        threads: 3,
    };
    let jobs = Job::roots(&ix, &roots, false);
    let o = w.run(&mut ix, jobs);
    (ix, o)
}

fn names(ix: &Index) -> Vec<String> {
    let mut v: Vec<String> = (0..ix.slots() as u32)
        .filter(|&i| ix.live(i) && ix.entry(i).flags & index::ROOT == 0)
        .map(|i| {
            let p = ix.path(i);
            let r = &ix.roots[ix.entry(i).root as usize];
            p.strip_prefix(r).unwrap().display().to_string()
        })
        .collect();
    v.sort();
    v
}

/// Every folder under `p` (and it) modified a while ago, as an old tree is.
fn age(p: &Path) {
    fn set(p: &Path) {
        let c = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
        let t = libc::timespec {
            tv_sec: now_secs() as libc::time_t - 1000,
            tv_nsec: 0,
        };
        // SAFETY: a valid path and two timespecs.
        unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), [t, t].as_ptr(), libc::AT_SYMLINK_NOFOLLOW) };
    }
    for e in fs::read_dir(p).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            age(&e.path());
        }
    }
    set(p);
}

fn whole(p: &Path) -> Root {
    Root {
        path: fs::canonicalize(p).unwrap(),
        depth: None,
        explicit: true,
    }
}

#[test]
fn the_walk_leaves_out_what_it_should() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("r");
    for f in [
        "Documents/report.pdf",
        "Documents/.hidden/secret.txt",
        "Documents/.dotfile",
        "Documents/node_modules/pkg/index.js",
        "Documents/code/main.py",
        "Documents/code/main.pyc",
        "Documents/code/target/debug/app",
        "Documents/private/.noindex",
        "Documents/private/diary.txt",
        "Documents/cache-dir/CACHEDIR.TAG",
        "Documents/cache-dir/blob",
        "Music/song.flac",
    ] {
        touch(&r.join(f));
    }
    let outside = t.path().join("outside");
    touch(&outside.join("elsewhere.txt"));
    symlink(&outside, r.join("Documents/link-to-outside")).unwrap();
    symlink(r.join("Music/song.flac"), r.join("Documents/song-link")).unwrap();
    let c = FilesConfig::default();
    let (ix, o) = walk_of(vec![whole(&r)], &c);
    assert_eq!(
        names(&ix),
        [
            "Documents",
            "Documents/code",
            "Documents/code/main.py",
            "Documents/link-to-outside",
            "Documents/report.pdf",
            "Documents/song-link",
            "Music",
            "Music/song.flac",
        ]
    );
    let link = (0..ix.slots() as u32)
        .find(|&i| ix.name(i) == b"link-to-outside")
        .unwrap();
    assert_eq!(
        ix.entry(link).flags & (index::LINK | DIR),
        index::LINK,
        "a link is a name, never entered"
    );
    assert!(!o.limited && !o.stopped);
    // Hidden too, when asked.
    let c = FilesConfig {
        hidden: true,
        ..FilesConfig::default()
    };
    let (ix, _) = walk_of(vec![whole(&r)], &c);
    assert!(names(&ix).contains(&"Documents/.hidden/secret.txt".to_owned()));
    assert!(!names(&ix).iter().any(|n| n.contains("diary")), ".noindex still holds");
}

#[test]
fn the_walk_stops_at_its_depth_and_at_the_limit() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("home");
    for f in ["a.txt", "Work/b.txt", "Work/deep/c.txt", "Work/deep/deeper/d.txt"] {
        touch(&r.join(f));
    }
    let mut root = whole(&r);
    root.depth = Some(2);
    let (ix, _) = walk_of(vec![root], &FilesConfig::default());
    assert_eq!(names(&ix), ["Work", "Work/b.txt", "Work/deep", "a.txt"]);
    let deep = (0..ix.slots() as u32).find(|&i| ix.name(i) == b"deep").unwrap();
    assert!(ix.entry(deep).flags & index::UNREAD != 0, "kept as a name, not read");
    // A folder read to a depth does not read another searched folder again.
    let mut home = whole(&r);
    home.depth = Some(3);
    let work = whole(&r.join("Work"));
    let (ix, _) = walk_of(vec![work, home], &FilesConfig::default());
    let n = names(&ix);
    assert_eq!(n.iter().filter(|x| x.ends_with("b.txt")).count(), 1, "{n:?}");
    // The limit.
    let c = FilesConfig {
        max_files: 3,
        ..FilesConfig::default()
    };
    let (ix, o) = walk_of(vec![whole(&r)], &c);
    assert!(o.limited);
    assert_eq!(ix.len(), 3);
}

#[test]
fn the_walk_does_not_enter_another_file_system() {
    // /proc is a mount of its own on every Linux: a walk of / two levels
    // down keeps it as a name and does not read it. Everything that could
    // be a person's is left out.
    let c = FilesConfig {
        exclude: [
            "/home", "/root", "/srv", "/var", "/tmp", "/run", "/mnt", "/media", "/boot", "/opt", "/data",
        ]
        .map(String::from)
        .to_vec(),
        ..FilesConfig::default()
    };
    let root = Root {
        path: PathBuf::from("/"),
        depth: Some(2),
        explicit: true,
    };
    let (ix, _) = walk_of(vec![root], &c);
    let find = |n: &[u8]| (0..ix.slots() as u32).find(|&i| ix.entry(i).depth == 1 && ix.name(i) == n);
    let proc_ = find(b"proc").expect("/proc listed");
    assert!(
        ix.entry(proc_).flags & index::UNREAD != 0,
        "another file system is not entered"
    );
    assert!(!(0..ix.slots() as u32).any(|i| ix.entry(i).parent == proc_));
    let etc = find(b"etc").expect("/etc listed");
    assert!(
        (0..ix.slots() as u32).any(|i| ix.entry(i).parent == etc),
        "the same one is"
    );
    assert!(find(b"home").is_none());
}

#[test]
fn a_login_reads_only_the_folders_that_changed() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("r");
    for i in 0..20 {
        touch(&r.join(format!("d{i}/f{i}.txt")));
    }
    age(&r);
    let roots = vec![whole(&r)];
    let c = FilesConfig::default();
    let (mut first, o) = walk_of(roots.clone(), &c);
    first.made = now_secs();
    assert_eq!((o.read, o.reused), (21, 0));
    // Saved and read back, as at a login.
    let back = store::decode(&store::encode(&first, 1), 1).unwrap().0;
    touch(&r.join("d3/new.txt"));
    fs::remove_file(r.join("d4/f4.txt")).unwrap();
    let rules = Rules::new(&c, Path::new("/x"), &roots);
    let mut ix = Index::new(roots.iter().map(|r| r.path.clone()).collect(), 1);
    let (off, list) = back.all_children();
    let (budget, stop, no) = (AtomicUsize::new(0), AtomicBool::new(false), || false);
    let w = Walker {
        rules: &rules,
        prev: Some((&back, off, list)),
        inotify: None,
        budget: &budget,
        pause: &no,
        stop: &stop,
        threads: 2,
    };
    let jobs = Job::roots(&ix, &roots, true);
    let o = w.run(&mut ix, jobs);
    assert_eq!((o.read, o.reused), (2, 19), "only d3 and d4 read again");
    let n = names(&ix);
    assert!(n.contains(&"d3/new.txt".to_owned()));
    assert!(!n.contains(&"d4/f4.txt".to_owned()));
    assert_eq!(n.len(), 40 + 1 - 1);
}

// ── the whole service ───────────────────────────────────────────────

struct Fixture {
    _t: tempfile::TempDir,
    home: PathBuf,
    files: Files,
}

impl Fixture {
    fn new(cfg: impl FnOnce(&Path) -> FilesConfig) -> Fixture {
        let t = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(t.path()).unwrap().join("home");
        fs::create_dir_all(&home).unwrap();
        let places = Places {
            home: Some(home.clone()),
            config_home: home.join(".config"),
            cache: Some(home.join(".cache/victi-shell")),
            state: Some(home.join(".local/state/victi-shell")),
        };
        let files = Files::new(places);
        let config = cfg(&home);
        let fx = Fixture { _t: t, home, files };
        fx.files.set_config(&config, true);
        fx
    }

    fn status(&self) -> serde_json::Value {
        serde_json::from_str(&self.files.status()).unwrap()
    }

    fn ready(&self) {
        self.until(|| self.status()["state"] == "ready", "the index to be ready");
    }

    fn until(&self, ok: impl Fn() -> bool, what: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !ok() {
            assert!(
                Instant::now() < end,
                "timed out waiting for {what}: {}",
                self.files.status()
            );
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// The rows' names for these words.
    fn find(&self, q: &str) -> Vec<String> {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        self.files
            .query(&format!("{} {q}", SEQ.fetch_add(1, Ordering::Relaxed)));
        self.hits()
    }

    fn hits(&self) -> Vec<String> {
        let v = self.hits_json();
        v["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["name"].as_str().unwrap().to_owned())
            .collect()
    }

    fn hits_json(&self) -> serde_json::Value {
        let (_, lines) = self.files.feed().snapshot();
        let line = lines.iter().find(|l| l.starts_with("text files.hits ")).unwrap();
        serde_json::from_str(&line["text files.hits ".len()..]).unwrap()
    }

    /// Waits until `q` finds what `ok` wants.
    fn finds(&self, q: &str, ok: impl Fn(&[String]) -> bool, what: &str) {
        self.until(|| ok(&self.find(q)), what);
    }
}

#[test]
fn typing_finds_files_and_changes_are_followed() {
    let fx = Fixture::new(|home| {
        for f in [
            "Documents/Quarterly Report.pdf",
            "Documents/notes/todo.txt",
            "Music/song.flac",
        ] {
            touch(&home.join(f));
        }
        config(&[&home.join("Documents"), &home.join("Music")])
    });
    fx.ready();
    assert_eq!(fx.find("report"), ["Quarterly Report.pdf"]);
    let h = fx.hits_json();
    let row = &h["hits"][0];
    assert_eq!(
        (row["pre"].as_str(), row["mid"].as_str(), row["post"].as_str()),
        (Some("Quarterly "), Some("Report"), Some(".pdf"))
    );
    assert_eq!(row["where"], "~/Documents");
    assert_eq!(row["g"], "\u{e702}");
    assert!(fx.find("r").is_empty(), "one letter: nothing");
    assert_eq!(fx.find("todo notes"), ["todo.txt"]);
    // Created, renamed, removed, a folder moved in and out.
    let docs = fx.home.join("Documents");
    touch(&docs.join("brand-new.odt"));
    fx.finds("brand", |h| h == ["brand-new.odt"], "a new file");
    fs::rename(docs.join("brand-new.odt"), docs.join("renamed.odt")).unwrap();
    fx.finds("renamed", |h| h == ["renamed.odt"], "the new name");
    assert!(fx.find("brand").is_empty(), "the old name is gone");
    fs::remove_file(docs.join("renamed.odt")).unwrap();
    fx.finds("renamed", |h| h.is_empty(), "a removed file gone");
    let outside = fx.home.join("elsewhere");
    touch(&outside.join("inner/moved-in.txt"));
    fs::rename(&outside, docs.join("arrived")).unwrap();
    fx.finds("moved-in", |h| h == ["moved-in.txt"], "a folder moved in, read");
    // …and watched: a file made in it later is seen.
    touch(&docs.join("arrived/inner/later.txt"));
    fx.finds("later", |h| h == ["later.txt"], "a file in a folder that was moved in");
    fs::rename(docs.join("arrived"), fx.home.join("gone-away")).unwrap();
    fx.finds(
        "moved-in",
        |h| h.is_empty(),
        "a folder moved out, gone with its contents",
    );
    // A file written has its time looked at again (not a new entry).
    let st = fx.status();
    assert!(st["watched"].as_u64().unwrap() >= 3, "{st}");
    // The index is written a minute after the last change, and when it stops.
    fx.files.stop();
    let idx = fx.home.join(".cache/victi-shell/files.idx");
    assert!(idx.exists());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(&idx).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_saved_index_answers_at_once_and_a_bad_one_is_made_again() {
    let t = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(t.path()).unwrap();
    touch(&home.join("Docs/kept.txt"));
    age(&home.join("Docs"));
    let places = Places {
        home: Some(home.clone()),
        config_home: home.join(".config"),
        cache: Some(home.join("cache")),
        state: Some(home.join("state")),
    };
    let c = config(&[&home.join("Docs")]);
    let f = Files::new(places.clone());
    f.set_config(&c, true);
    let fx = Fixture {
        _t: t,
        home: home.clone(),
        files: f,
    };
    fx.ready();
    fx.files.stop();
    let saved = fs::read(home.join("cache/files.idx")).unwrap();
    // Read back at the next start: the walk after it reuses every folder.
    let f = Files::new(places.clone());
    f.set_config(&c, true);
    let fx = Fixture {
        _t: tempfile::tempdir().unwrap(),
        home: home.clone(),
        files: f,
    };
    fx.ready();
    assert_eq!(fx.status()["walk_read"], 0, "{}", fx.files.status());
    assert_eq!(fx.find("kept"), ["kept.txt"]);
    fx.files.stop();
    // Broken: never a crash, made again from the disk.
    let mut bad = saved.clone();
    let n = bad.len();
    bad[n - 3] ^= 0xff;
    fs::write(home.join("cache/files.idx"), &bad).unwrap();
    let f = Files::new(places);
    f.set_config(&c, true);
    let fx = Fixture {
        _t: tempfile::tempdir().unwrap(),
        home: home.clone(),
        files: f,
    };
    fx.ready();
    assert!(fx.status()["walk_read"].as_u64().unwrap() >= 1);
    assert_eq!(fx.find("kept"), ["kept.txt"]);
}

#[test]
fn turned_off_there_is_no_index_no_file_and_no_thread() {
    let fx = Fixture::new(|home| {
        touch(&home.join("Documents/a.txt"));
        config(&[&home.join("Documents")])
    });
    fx.ready();
    let idx = fx.home.join(".cache/victi-shell/files.idx");
    assert!(idx.exists());
    let off = FilesConfig {
        enabled: false,
        ..config(&[&fx.home.join("Documents")])
    };
    fx.files.set_config(&off, true);
    assert!(!idx.exists(), "the index file goes");
    assert!(fx.files.runner.lock().unwrap().is_none(), "no thread");
    assert!(fx.find("a.txt").is_empty());
    assert_eq!(fx.status()["state"], "off");
    assert!(fx.files.rebuild().is_err());
    // The launcher turned off turns it off too.
    fx.files.set_config(&config(&[&fx.home.join("Documents")]), false);
    assert!(fx.files.runner.lock().unwrap().is_none());
}

#[test]
fn an_overflow_looks_at_everything_again() {
    let t = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(t.path()).unwrap();
    touch(&home.join("D/one.txt"));
    let places = Places {
        home: Some(home.clone()),
        config_home: home.join(".config"),
        cache: None,
        state: None,
    };
    let inner = Arc::new(Inner {
        places,
        on: AtomicBool::new(true),
        config: Mutex::new(FilesConfig::default()),
        index: RwLock::new(Index::default()),
        status: Mutex::new(Status::default()),
        feed: Arc::new(Feed::default()),
        shown: Mutex::new(Shown::default()),
        opened: Mutex::new(None),
        fullscreen: AtomicBool::new(false),
        copy: Mutex::new(None),
        queries: AtomicU64::new(0),
    });
    // SAFETY: a plain syscall; owned from here on.
    let wake = Arc::new(unsafe { OwnedFd::from_raw_fd(libc::eventfd(0, libc::EFD_CLOEXEC)) });
    let mut k = Keeper::new(
        inner.clone(),
        config(&[&home.join("D")]),
        wake,
        Arc::new(AtomicBool::new(false)),
    );
    assert!(k.walk_all(true));
    // Changes the watches cannot tell (they were dropped): only an
    // overflow's look at everything finds them.
    for wd in k.wds.keys() {
        k.ino.as_ref().unwrap().remove(*wd);
    }
    touch(&home.join("D/two.txt"));
    let count = |k: &Keeper| k.inner.index.read().unwrap().len();
    assert_eq!(count(&k), 1);
    assert!(k.handle(Changes {
        overflow: true,
        ..Changes::default()
    }));
    assert_eq!(count(&k), 2);
    // A plain change: the folder read again.
    touch(&home.join("D/three.txt"));
    let root = 0;
    assert!(k.handle(Changes {
        dirs: HashSet::from([root]),
        ..Changes::default()
    }));
    assert_eq!(count(&k), 3);
}

#[test]
fn the_watches_are_limited() {
    let t = tempfile::tempdir().unwrap();
    let r = fs::canonicalize(t.path()).unwrap().join("r");
    for i in 0..6 {
        touch(&r.join(format!("d{i}/x")));
    }
    let roots = vec![whole(&r)];
    let c = FilesConfig::default();
    let rules = Rules::new(&c, Path::new("/x"), &roots);
    let mut ix = Index::new(vec![r.clone()], 1);
    let ino = Inotify::new().unwrap();
    let (budget, stop, no) = (AtomicUsize::new(4), AtomicBool::new(false), || false);
    let w = Walker {
        rules: &rules,
        prev: None,
        inotify: Some(&ino),
        budget: &budget,
        pause: &no,
        stop: &stop,
        threads: 1,
    };
    let jobs = Job::roots(&ix, &roots, false);
    let o = w.run(&mut ix, jobs);
    assert_eq!((o.watched.len(), o.unwatched), (4, 3), "7 folders, 4 watches");
    assert_eq!(budget.load(Ordering::Relaxed), 0);
}

#[test]
fn paths_complete_from_the_disk() {
    let t = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(t.path()).unwrap();
    for f in ["Documents/x", "Downloads/y", "dotless.txt", ".hidden/z"] {
        touch(&home.join(f));
    }
    let names = |q: &str| -> Vec<String> {
        complete(q, Some(&home))
            .into_iter()
            .map(|r| r.complete.unwrap())
            .collect()
    };
    assert_eq!(
        names("~/do"),
        ["~/Documents/", "~/Downloads/", "~/dotless.txt"],
        "folders first"
    );
    assert_eq!(names("~/Doc"), ["~/Documents/"]);
    assert_eq!(names("~/."), ["~/.hidden/"], "hidden only after a dot");
    assert_eq!(names("~/Documents/"), ["~/Documents/x"]);
    let abs = format!("{}/Down", home.display());
    assert_eq!(names(&abs), [format!("{}/Downloads/", home.display())]);
    assert!(names("~/nothing/").is_empty());
}

#[test]
fn the_first_row_holds_once_seen() {
    let row = |p: &str| Row {
        path: PathBuf::from(p),
        dir: false,
        mtime: 0,
        words: Vec::new(),
        complete: None,
    };
    let before = vec![row("/a"), row("/b")];
    let now = vec![row("/c"), row("/a"), row("/b")];
    let got = hold_first(&before, Some(Duration::from_millis(200)), now.clone());
    assert_eq!(
        got.iter().map(|r| r.path.to_str().unwrap()).collect::<Vec<_>>(),
        ["/a", "/c", "/b"]
    );
    assert_eq!(
        hold_first(&before, Some(Duration::from_millis(50)), now.clone()),
        now,
        "not seen long enough"
    );
    let gone = vec![row("/c")];
    assert_eq!(hold_first(&before, Some(Duration::from_secs(1)), gone.clone()), gone);
}

#[test]
fn the_highlight_is_round_the_best_match() {
    let w = rank::words;
    assert_eq!(
        highlight("Quarterly Report.pdf", &w("report")),
        ("Quarterly ".into(), "Report".into(), ".pdf".into())
    );
    assert_eq!(
        highlight("notes.txt", &w("zzz")),
        (String::new(), String::new(), "notes.txt".into())
    );
    let (pre, mid, _) = highlight("a-very-long-beginning-of-a-name-before-the-word-match.txt", &w("match"));
    assert!(pre.starts_with('…') && pre.chars().count() == 21, "{pre}");
    assert_eq!(mid, "match");
    assert_eq!(highlight("Отчёт.pdf", &w("отч")).1, "Отч");
}

#[test]
fn nothing_is_opened_but_what_was_shown() {
    let fx = Fixture::new(|home| {
        touch(&home.join("Documents/copy-me.txt"));
        config(&[&home.join("Documents")])
    });
    fx.ready();
    let copied = Arc::new(Mutex::new(Vec::new()));
    let c2 = copied.clone();
    fx.files.set_copy(Box::new(move |b| c2.lock().unwrap().push(b)));
    assert_eq!(fx.find("copy-me"), ["copy-me.txt"]);
    let round = fx.hits_json()["gen"].as_u64().unwrap();
    fx.files.request(&format!("100 copy {round} 0"), None);
    fx.files.request(&format!("101 copy {round} 5"), None);
    fx.files.request("102 copy 99999 0", None);
    let got = copied.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "only a row that was shown");
    assert!(got[0].ends_with(b"/Documents/copy-me.txt"));
}

// ── the benchmark ───────────────────────────────────────────────────

/// The resident memory of this process, in bytes.
fn rss() -> usize {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<usize>().ok())
        })
        .unwrap_or(0)
        * 1024
}

/// A tree of `n` files under `root`, made once (`.done` marks it).
fn fixture_tree(root: &Path, n: usize) {
    if root.join(".done").exists() {
        return;
    }
    let words = [
        "report",
        "invoice",
        "notes",
        "photo",
        "draft",
        "final",
        "budget",
        "meeting",
        "summary",
        "project",
        "letter",
        "scan",
        "holiday",
        "recipe",
        "thesis",
        "chapter",
        "backup",
        "music",
        "track",
        "video",
        "lecture",
        "slides",
        "plan",
        "contract",
        "résumé",
        "Отчёт",
        "data",
        "export",
        "config",
        "readme",
    ];
    let exts = [
        "pdf", "txt", "jpg", "png", "odt", "docx", "flac", "mp3", "mkv", "md", "csv", "zip", "rs", "py",
    ];
    let mut made = 0usize;
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut d = 0usize;
    while made < n {
        // Folders 3 to 6 deep, about 25 files each.
        let r = next();
        let depth = 3 + (r % 4) as usize;
        let mut dir = root.to_path_buf();
        for k in 0..depth {
            dir.push(format!(
                "{}-{}",
                words[(r >> (k * 5)) as usize % words.len()],
                (d >> (k * 3)) % 8
            ));
        }
        dir.push(format!("set{d}"));
        fs::create_dir_all(&dir).unwrap();
        for _ in 0..25 {
            let r = next();
            let name = format!(
                "{} {}-{} {}.{}",
                words[r as usize % words.len()],
                words[(r >> 8) as usize % words.len()],
                2000 + (r >> 16) % 26,
                (r >> 24) % 1000,
                exts[(r >> 40) as usize % exts.len()]
            );
            if fs::File::create(dir.join(name)).is_ok() {
                made += 1;
            }
        }
        d += 1;
    }
    fs::write(root.join(".done"), b"").unwrap();
}

/// `cargo test --release -- --ignored bench_one_million --nocapture`, with
/// `VICTI_FILES_BENCH` a folder for the tree (kept between runs; remove it
/// after) and `VICTI_FILES_BENCH_N` the number of files (1000000).
#[test]
#[ignore]
fn bench_one_million() {
    let Some(base) = std::env::var_os("VICTI_FILES_BENCH").map(PathBuf::from) else {
        panic!("set VICTI_FILES_BENCH to a folder for the fixture tree");
    };
    let n: usize = std::env::var("VICTI_FILES_BENCH_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_000_000);
    let tree = base.join("tree");
    let t0 = Instant::now();
    fixture_tree(&tree, n);
    println!(
        "BENCH fixture: {n} files in {:.1} s (made, or found made)",
        t0.elapsed().as_secs_f64()
    );
    let c = FilesConfig {
        user_folders: false,
        folders: vec![tree.display().to_string()],
        max_files: 10_000_000,
        ..FilesConfig::default()
    };
    let roots = vec![whole(&tree)];
    let rules = Rules::new(&c, Path::new("/x"), &roots);
    let threads: usize = std::env::var("VICTI_FILES_BENCH_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(WALK_THREADS);
    let rss0 = rss();
    let ino = Inotify::new().unwrap();
    let budget = AtomicUsize::new(watch::budget());
    let (stop, no) = (AtomicBool::new(false), || false);
    let mut ix = Index::new(vec![roots[0].path.clone()], 1);
    ix.made = now_secs();
    let t = Instant::now();
    let w = Walker {
        rules: &rules,
        prev: None,
        inotify: Some(&ino),
        budget: &budget,
        pause: &no,
        stop: &stop,
        threads,
    };
    let jobs = Job::roots(&ix, &roots, false);
    let o = w.run(&mut ix, jobs);
    ix.shrink();
    let walk = t.elapsed();
    let rss1 = rss();
    let len = ix.len();
    println!(
        "BENCH walk: {len} entries ({} folders) in {:.2} s with {threads} threads, {} watches ({} without)",
        ix.dirs(),
        walk.as_secs_f64(),
        o.watched.len(),
        o.unwatched
    );
    println!(
        "BENCH memory: index {} bytes = {:.1} bytes an entry; the process grew {:.1} MB ({:.1} bytes an entry)",
        ix.memory(),
        ix.memory() as f64 / len as f64,
        (rss1.saturating_sub(rss0)) as f64 / 1e6,
        rss1.saturating_sub(rss0) as f64 / len as f64
    );
    let now = now_secs() as u32;
    for q in [
        "rep",
        "pho",
        "fin",
        "xyz",
        "Отч",
        "report 2024",
        "inv sum",
        "tsis",
        "mp3",
    ] {
        let words = rank::words(q);
        let mut times = Vec::new();
        let mut found = 0;
        for _ in 0..7 {
            let t = Instant::now();
            found = ix.search(&words, now, CANDIDATES, SEARCH_THREADS).len();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "BENCH query {q:12}: median {:.1} ms, worst {:.1} ms ({found} kept)",
            times[3], times[6]
        );
    }
    // One thread, for a machine that has few.
    let t = Instant::now();
    ix.search(&rank::words("rep"), now, CANDIDATES, 1);
    println!(
        "BENCH query rep on one thread: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    // The whole way a query goes: the search, the rows looked at on disk, the JSON.
    let places = Places {
        home: Some(base.clone()),
        config_home: base.join("no-config"),
        cache: None,
        state: None,
    };
    let files = Files::new(places);
    files.inner.on.store(true, Ordering::Relaxed);
    *files.inner.index.write().unwrap() = ix.clone();
    for (k, q) in ["rep", "photo 2024", "thesis chapter"].iter().enumerate() {
        let t = Instant::now();
        files.query(&format!("{} {q}", k + 1));
        println!(
            "BENCH request {q:14}: {:.1} ms, {} rows",
            t.elapsed().as_secs_f64() * 1000.0,
            files.inner.shown.lock().unwrap().rows.len()
        );
    }
    drop(files);
    let t = Instant::now();
    let bytes = store::encode(&ix, 1);
    let enc = t.elapsed();
    let path = base.join("files.idx");
    store::write_private(&path, &bytes).unwrap();
    let t = Instant::now();
    let (back, _) = store::load(&path, 1).unwrap();
    let load = t.elapsed();
    println!(
        "BENCH store: {} bytes on disk ({:.1} an entry), encoded in {:.0} ms, read and checked in {:.0} ms",
        bytes.len(),
        bytes.len() as f64 / len as f64,
        enc.as_secs_f64() * 1000.0,
        load.as_secs_f64() * 1000.0
    );
    drop(ino);
    // A login: the saved index reused, every folder looked at.
    let (off, list) = back.all_children();
    let mut again = Index::new(vec![roots[0].path.clone()], 1);
    let ino = Inotify::new().unwrap();
    let budget = AtomicUsize::new(watch::budget());
    let w = Walker {
        rules: &rules,
        prev: Some((&back, off, list)),
        inotify: Some(&ino),
        budget: &budget,
        pause: &no,
        stop: &stop,
        threads,
    };
    let t = Instant::now();
    let jobs = Job::roots(&again, &roots, true);
    let o = w.run(&mut again, jobs);
    println!(
        "BENCH login walk: {:.2} s, {} folders read, {} unchanged",
        t.elapsed().as_secs_f64(),
        o.read,
        o.reused
    );
    let _ = fs::remove_file(&path);
}
