//! A look's face on the lock (src/face.rs, src/faceshow.rs): shown under
//! the lock's own field, given no key, taken away when it fails or is slow,
//! refused when it does not pass or was changed, and never in the way of
//! the unlock. The looks are written into the test's own system folder of
//! looks (`VICTI_LOOKS_SYSTEM`); the face is the daemon's, prepared when the
//! look is applied.

use super::*;

/// The look's id in these tests.
const LOOK: &str = "test-face";

/// The face's own colours, which nothing of the lock's has.
fn is_magenta(p: [u8; 3]) -> bool {
    p[0] > 200 && p[1] < 60 && p[2] > 200
}
fn is_green(p: [u8; 3]) -> bool {
    p[0] < 60 && p[1] > 200 && p[2] < 60
}
fn is_blue(p: [u8; 3]) -> bool {
    p[0] < 60 && p[1] < 60 && p[2] > 200
}

/// A face that covers the monitor in magenta, asks for the field at 30 %
/// of the height, shows a green square if it were ever told what is typed
/// (`dots`: it is not in the contract, and the lock never tells it), and a
/// blue one while the password was wrong.
const MAGENTA: &str = r#"language 0.9
import "../lib/tokens.scn"
scene Face {
    surface { size: full, full }
    include "../lib/theme.scn"
    fact ow = 0
    fact oh = 0
    fact fx = 0
    fact fy = 0
    fact fw = 0
    fact fh = 0
    fact phase: entry | checking | failed | waiting | unlocked = entry
    fact dots = 0
    text message = ""
    text typed = ""
    let field_y = 0.3
    box { from: 0, 0; size: ow, oh; color: #ff00ff }
    box { from: 0, oh - 120; size: 120, 120; color: #00ff00; show: dots > 0 }
    box { from: 20, 20; size: 80, 80; color: #0000ff; show: phase == failed or phase == waiting }
}
"#;

/// The face's look: `look.toml` and the face's files, in the test's
/// system folder of looks. Returns the look's folder.
fn write_look(session: &Session, files: &[(&str, &str)]) -> PathBuf {
    let dir = session.dir.join("looks").join(LOOK);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("face")).unwrap();
    std::fs::write(
        dir.join("look.toml"),
        format!(
            "[look]\nid = \"{LOOK}\"\nname = \"Test face\"\nversion = \"1.0.0\"\nkind = \"style\"\n\n[face]\nlock = \"face/lock.scn\"\n"
        ),
    )
    .unwrap();
    for (name, text) in files {
        std::fs::write(dir.join("face").join(name), text).unwrap();
    }
    std::fs::write(
        session.dir.join("config/victi.toml"),
        format!("version = 1\n[look]\nid = \"{LOOK}\"\n"),
    )
    .unwrap();
    dir
}

/// The daemon, with the test's looks (and no other: no user's folder).
fn face_daemon(session: &Session, keep_warm: &str) -> Proc {
    let looks = session.dir.join("looks");
    let data = session.dir.join("data");
    std::fs::create_dir_all(&looks).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", PASSWORD),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
            ("VICTI_LOOKS_SYSTEM", looks.to_str().unwrap()),
            ("XDG_DATA_HOME", data.to_str().unwrap()),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", keep_warm],
    )
}

fn socket_of(session: &Session) -> PathBuf {
    let socket = session.dir.join("victi-lock-wayland.sock");
    wait_for("the daemon's socket", || socket.exists());
    socket
}

/// Locks through the daemon's socket and waits for the lock's own picture.
fn lock_once(session: &Session, daemon: &Proc, socket: &Path, n: usize) {
    assert_eq!(ask_daemon(socket), "locked", "{:?}", daemon.errors.lock().unwrap());
    wait_for("the lock's picture", || count(daemon, "shown") == n);
    session.wait("the lock surface drawn", |s| {
        s["lock"]["surfaces"][0]["size"][0] == SIZE.0
    });
}

fn unlock(session: &Session, daemon: &Proc, n: usize) {
    session.type_text(PASSWORD);
    session.key(KEY_ENTER);
    wait_for("the unlock", || count(daemon, "unlocked") == n);
    session.wait("the session back", |s| {
        s["lock"]["locked"] == false && s["settled"] == true
    });
}

fn stderr_has(p: &Proc, part: &str) -> bool {
    p.errors.lock().unwrap().iter().any(|l| l.contains(part))
}

/// Whether the program said `part` on stderr, waited for 5 s: its stdout
/// and its stderr are read by threads of their own, so a line said on
/// stderr just before one on stdout can arrive after it.
fn stderr_says(p: &Proc, part: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while !stderr_has(p, part) {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// The face is shown under the field: the monitor is the face's (magenta),
/// the field where the face asked (at 30 % of the height, not the lock's
/// 56 %), drawn by the lock above the face (a typed character's dot shows
/// there over the magenta); what is typed never reaches the face (its
/// green square for `dots` never shows); a wrong password reaches it as the
/// phase (its blue square), and the right one unlocks.
#[test]
fn a_face_is_shown_under_the_field_and_hears_no_key() {
    let Some(session) = Session::start("face") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face shown");
    let shown = session.picture_when("face-1-shown", |p| p.count(is_magenta) > 600_000);
    assert!(shown.count(is_magenta) > 600_000, "the face is not on screen");
    assert_eq!(shown.count(is_session_red), 0, "the session shows through");
    // The lock's own clock is not drawn over the face, nor its avatar.
    assert!(is_magenta(shown.pixel(640, 120)), "{:?}", shown.pixel(640, 120));
    // Where the lock's own field would be: the face.
    assert!(is_magenta(shown.pixel(640, 410)), "{:?}", shown.pixel(640, 410));

    // One character: its dot at the field's middle, where the face asked
    // for the field (0.3 × 720 = 216), drawn by the lock over the face.
    session.type_text("a");
    let typed = session.picture_when("face-2-typed", |p| !is_magenta(p.pixel(640, 216)));
    let dot = typed.pixel(640, 216);
    assert!(
        dot[1] > 150,
        "no dot of the lock's at the field the face asked for: {dot:?}"
    );
    assert_eq!(typed.count(is_green), 0, "what is typed reached the face");
    session.type_text("bcdefgh");
    let more = session.picture("face-3-more");
    assert_eq!(more.count(is_green), 0, "what is typed reached the face");
    session.key(KEY_ESC);

    // A wrong password: the face is told the phase (and the message).
    session.type_text("wrong");
    session.key(KEY_ENTER);
    wait_line(&daemon, "failed 1");
    let wrong = session.picture_when("face-4-wrong", |p| is_blue(p.pixel(60, 60)));
    assert!(is_blue(wrong.pixel(60, 60)), "the face did not hear the refusal");
    assert_eq!(wrong.count(is_green), 0);
    assert!(session.state()["lock"]["locked"] == true);

    unlock(&session, &daemon, 1);
    let after = session.picture("face-5-unlocked");
    assert!(after.count(is_session_red) > 100_000, "the window did not come back");
    assert!(
        !daemon.lines().iter().any(|l| l == "face fallback"),
        "{:?}",
        daemon.lines()
    );
    assert!(
        daemon
            .lines()
            .iter()
            .all(|l| !l.contains(PASSWORD) && !l.contains("wrong"))
    );
    assert!(!daemon.errors_have("panicked"), "{:?}", daemon.errors.lock().unwrap());
}

/// The lock's own face, with nothing of the look's: the lock's clock is
/// there (not the face's magenta), and the password unlocks.
fn assert_own_face(session: &Session, label: &str) {
    let p = session.picture_when(label, |p| {
        p.count(is_magenta) == 0 && p.count(|c| c != [0, 0, 0]) > 400_000
    });
    assert_eq!(p.count(is_magenta), 0, "the look's face is on screen");
    assert_eq!(p.count(is_session_red), 0, "the session shows through");
    assert!(
        p.count(|c| c != [0, 0, 0]) > (SIZE.0 * SIZE.1 / 2) as usize,
        "the lock's own face is not drawn"
    );
}

/// A face that makes the compiler panic, and one whose compiler never
/// returns (stand-ins, in the debug build only: `// victi-test: panic`,
/// `// victi-test: hang`), are refused when the look is applied, in a
/// process of their own: the daemon goes on, the lock shows its own face
/// and unlocks.
#[test]
fn a_face_that_panics_or_hangs_the_compiler_is_refused() {
    let Some(session) = Session::start("face-compiler") else {
        return;
    };
    let panics = MAGENTA.replace("scene Face {", "// victi-test: panic\nscene Face {");
    write_look(&session, &[("lock.scn", &panics)]);
    let mut daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face none");
    assert!(
        stderr_says(&daemon, "compiler panicked"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
    lock_once(&session, &daemon, &socket, 1);
    assert_own_face(&session, "compiler-1-panic");
    unlock(&session, &daemon, 1);

    // The look changed: prepared again (inotify), and refused again.
    let hangs = MAGENTA.replace("scene Face {", "// victi-test: hang\nscene Face {");
    let started = Instant::now();
    std::fs::write(session.dir.join("looks").join(LOOK).join("face/lock.scn"), hangs).unwrap();
    wait_for("the face prepared again", || count(&daemon, "face none") == 2);
    // And not again: nothing changed since.
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        count(&daemon, "face none"),
        2,
        "the look was prepared again for nothing"
    );
    assert!(
        stderr_says(&daemon, "did not compile within 3 s"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
    println!(
        "a compiler that hangs was given up after {} ms",
        started.elapsed().as_millis()
    );
    lock_once(&session, &daemon, &socket, 2);
    assert_own_face(&session, "compiler-2-hang");
    unlock(&session, &daemon, 2);
    assert!(daemon.exited().is_none());
}

/// A shader as slow as a face's can be (one `fn shade`, no loop, under
/// 64 KiB: hundreds of lines of sines per pixel, each frame, as it reads
/// the time).
fn slow_shader() -> String {
    let mut s = String::from("fn shade(s: Shader) -> vec4<f32> {\n    var v = s.uv.x + s.time;\n");
    while s.len() < 40_000 {
        s.push_str("    v = sin(v * 1.7 + s.uv.y) * cos(v * 1.3 + s.uv.x);\n");
    }
    s.push_str("    return vec4<f32>(1.0, 0.0, 1.0, 0.5 + 0.5 * v);\n}\n");
    s
}

/// A face too slow to draw is taken away while locked: at once the lock's
/// own face is there (its clock), the field back in its own place, and the
/// password unlocks; the daemon goes on.
#[test]
fn a_slow_face_is_taken_away_while_locked() {
    let Some(session) = Session::start("face-slow") else {
        return;
    };
    let slow = MAGENTA.replace(
        "    box { from: 0, 0; size: ow, oh; color: #ff00ff }\n",
        "    shader slow = file \"slow.wgsl\"\n    box { from: 0, 0; size: ow, oh; color: #ff00ff }\n    repeat i in 0..6 {\n        shader slow { at: 0, 0; size: ow, oh }\n    }\n",
    );
    let shader = slow_shader();
    write_look(&session, &[("lock.scn", &slow), ("slow.wgsl", &shader)]);
    let mut daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    let asked = Instant::now();
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face fallback");
    println!(
        "the slow face was taken away {} ms after the lock was asked",
        asked.elapsed().as_millis()
    );
    assert!(
        stderr_says(&daemon, "is taken away"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
    assert!(session.state()["lock"]["locked"] == true);
    // The face's surfaces are gone at once: what limen shows is the lock's.
    let own = session.picture_when("slow-1-own", |p| p.count(is_magenta) < 1000);
    assert!(own.count(is_magenta) < 1000, "the slow face is still on screen");
    assert_eq!(own.count(is_session_red), 0);
    // The field is back in its own place: a dot at the lock's own field.
    session.type_text("a");
    let typed = session.picture_when("slow-2-typed", |p| p.rgba != own.rgba);
    assert!(typed.rgba != own.rgba, "typing shows nothing");
    session.key(KEY_ESC);
    unlock(&session, &daemon, 1);
    assert!(daemon.exited().is_none());
    assert!(!daemon.errors_have("panicked"), "{:?}", daemon.errors.lock().unwrap());
}

/// The look deleted while the screen is locked: the lock goes on with the
/// copy it checked and unlocks; the next lock has the lock's own face.
#[test]
fn a_face_deleted_while_locked_leaves_the_lock_whole() {
    let Some(session) = Session::start("face-deleted") else {
        return;
    };
    let dir = write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face shown");
    std::fs::remove_dir_all(&dir).unwrap();
    wait_for("the look prepared again", || count(&daemon, "face none") == 1);
    session.quiet();
    let still = session.picture("deleted-1-still-locked");
    assert!(session.state()["lock"]["locked"] == true);
    assert_eq!(still.count(is_session_red), 0);
    unlock(&session, &daemon, 1);
    lock_once(&session, &daemon, &socket, 2);
    assert_own_face(&session, "deleted-2-next-lock");
    unlock(&session, &daemon, 2);
}

/// A face changed in place after it was checked, then a lock at once
/// (before the daemon has prepared it again): the lock finds it is not what
/// was checked, refuses it for this lock and shows its own face; the
/// change, which does not pass, is refused when it is prepared again.
#[test]
fn a_face_changed_after_it_was_checked_is_refused() {
    let Some(session) = Session::start("face-changed") else {
        return;
    };
    let dir = write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    let changed = MAGENTA.replace("    let field_y = 0.3\n", "    service clock as c { time: text }\n");
    std::fs::write(dir.join("face/lock.scn"), changed).unwrap();
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face refused");
    assert!(
        stderr_says(&daemon, "refused at this lock"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
    assert_own_face(&session, "changed-1-own");
    unlock(&session, &daemon, 1);
    wait_for("the change refused", || count(&daemon, "face none") >= 1);
    assert!(
        stderr_says(&daemon, "not a service"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
}

/// With a face, 30 locks one after another (each letting go of the card,
/// `--keep-warm 0`) leave as many objects in limen as the first did, and
/// one registry; the times are printed against the lock without a face
/// (lock/README.md, "Faces").
#[test]
fn thirty_locks_with_a_face_leave_no_objects_behind() {
    let Some(session) = Session::start("face-cycles") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "0");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    let cycles = lock_cycles(&session, &daemon, &socket, 30, Some("face shown"));
    say_cycles("face", &cycles);
    say_face_after_shown("face", &daemon);
    assert_objects_flat(&cycles);
    assert_eq!(count(&daemon, "face shown"), 30, "{:?}", daemon.lines());
    assert!(!daemon.lines().iter().any(|l| l == "face fallback"));
    // Memory after each unlock: the last ten locks against locks 1 to 10
    // (the first opens what stays). The lock without a face grows by about
    // 2 MB a lock on lavapipe (victi-shell's main as well, 5fd7777: 121 MB
    // after the first lock, 289 MB after the 81st; lock/README.md, "Faces");
    // the face may add no more than 1 MB a lock to that (measured: nothing
    // over 80 locks).
    let mean = |c: &[Cycle]| c.iter().map(|c| c.5).sum::<u64>() / c.len() as u64;
    let (early, late) = (mean(&cycles[1..11]), mean(&cycles[20..]));
    let locks_between = 19;
    assert!(
        late <= early + locks_between * 3 * 1024,
        "the daemon grew from {} MB to {} MB a lock",
        early / 1024,
        late / 1024
    );
    // Threads do not grow with the locks. The face's copies are stopped on
    // a thread of their own (`lock-face-reap`), which can still be at it
    // when a lock's numbers are read: in rounds of tests (load 20 to 30)
    // 8 to 10 after each unlock, over the 30 locks, without a trend. A
    // thread kept by each lock would pass the most of locks 1 to 10 by 2
    // within the 20 locks after them.
    let most = cycles[1..11].iter().map(|c| c.6).max().unwrap();
    assert!(
        cycles[20..].iter().all(|c| c.6 <= most + 2),
        "threads after the unlocks: {:?}",
        cycles.iter().map(|c| c.6).collect::<Vec<_>>()
    );
    // One copy of the look in the daemon's runtime folder, however many locks.
    let copies = std::fs::read_dir(session.dir.join(format!("victi-lock-{}", daemon.child.id())))
        .map(|d| d.count())
        .unwrap_or(0);
    assert!(copies <= 1, "{copies} copies of the look");
    assert!(!daemon.errors_have("panicked"), "{:?}", daemon.errors.lock().unwrap());
}

/// For each lock, how long after the lock's own picture (`shown`) the face
/// was on screen too (`face shown`).
fn say_face_after_shown(what: &str, daemon: &Proc) {
    let stamped = daemon.stamped.lock().unwrap();
    let at = |line: &str| -> Vec<Instant> { stamped.iter().filter(|(_, l)| l == line).map(|(t, _)| *t).collect() };
    for (i, (shown, face)) in at("shown").iter().zip(at("face shown")).enumerate() {
        println!(
            "{what} lock {i:2}: shown → face shown {:4} ms",
            face.saturating_duration_since(*shown).as_millis()
        );
    }
}

/// With a face, 6 locks one after another, the card kept between them
/// (`--keep-warm 60`): the times printed against the lock without a face
/// (lock/README.md, "Faces"), the objects flat, the face on every lock.
#[test]
fn locks_in_quick_succession_with_a_face_while_kept_warm() {
    let Some(session) = Session::start("face-warm") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    let cycles = lock_cycles(&session, &daemon, &socket, 6, Some("face shown"));
    say_cycles("face warm", &cycles);
    say_face_after_shown("face warm", &daemon);
    assert_objects_flat(&cycles);
    assert_eq!(count(&daemon, "face shown"), 6, "{:?}", daemon.lines());
    assert!(!daemon.lines().iter().any(|l| l == "face fallback"));
}

/// One registry after every lock, and the objects settled: the last third
/// of the locks all leave the same count, at most one over the most the
/// first five left. A lock that kept what it made would make each count
/// higher than the one before. Not the first's count exactly, as without a
/// face: the second `limen_material_shader_v1` (without a face always
/// there; most likely the glass of the lock's own clock, which a face
/// hides) is made only if a frame draws it before the face takes its
/// place, and once made is kept for good; in
/// rounds of tests (load 20 to 55) the second shader came at lock 1, 6, 19
/// or never, 20 objects before and 21 after.
fn assert_objects_flat(cycles: &[Cycle]) {
    let most = cycles.iter().take(5).map(|c| c.2).max().unwrap();
    let last = cycles.last().unwrap();
    let counts: Vec<u64> = cycles.iter().map(|c| c.2).collect();
    for (i, c) in cycles.iter().enumerate() {
        assert_eq!(c.3, 1, "lock {i}: {} registries", c.3);
    }
    let tail = &cycles[cycles.len() - cycles.len() / 3..];
    assert!(
        tail.iter().all(|c| c.2 == last.2) && last.2 <= most + 1,
        "the objects after each lock: {counts:?}; the last {} against the first {}",
        last.4,
        cycles[0].4
    );
}
