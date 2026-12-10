//! A look's face on the lock (src/face.rs, src/faceshow.rs, and the
//! worker that draws it: src/facework.rs, src/facerelay.rs): shown around
//! the lock's own zone, which the lock draws last on its own opaque plate;
//! given no key; taken away at once when it fails, runs over a budget or is
//! slow; refused when it does not pass or was changed; and never in the way
//! of the unlock. The looks are written into the test's own system folder of
//! looks (`VICTI_LOOKS_SYSTEM`); the face is the daemon's, prepared when the
//! look is applied.

use super::*;
use victi_config::look::{
    face as lf,
    manifest::{Anchor, ZoneSize},
};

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

/// A face that covers the whole monitor in magenta, the lock's zone too (it
/// is told where the zone is and paints it all the same), and shows a green
/// square if it were ever told what is typed (`dots`, `typed`: not in the
/// contract, never told) and a blue one if it were told a password was
/// wrong (`phase`, `message`: not told either).
const MAGENTA: &str = r#"language 0.9
import "../lib/tokens.scn"
scene Face {
    surface { size: full, full }
    include "../lib/theme.scn"
    fact ow = 0
    fact oh = 0
    fact zone.x = 0
    fact zone.y = 0
    fact zone.w = 0
    fact zone.h = 0
    fact phase: entry | checking | failed | waiting | unlocked = entry
    fact dots = 0
    text message = ""
    text typed = ""
    box { from: 0, 0; size: ow, oh; color: #ff00ff }
    box { from: zone.x - 8, zone.y - 8; size: zone.w + 16, zone.h + 16; color: #ff00ff }
    box { from: 0, oh - 120; size: 120, 120; color: #00ff00; show: dots > 0 }
    box { from: 20, 20; size: 80, 80; color: #0000ff; show: phase == failed or phase == waiting }
}
"#;

/// The same face, moving all the time (a square that sweeps across the top,
/// as it reads `time`): declared `motion = "continuous"`.
fn moving() -> String {
    MAGENTA.replace(
        "    box { from: 0, oh - 120;",
        "    box { from: 200 + 300 * (0.5 + 0.5 * sin(time * 4)), 40; size: 60, 60; color: #ffffff }\n    box { from: 0, oh - 120;",
    )
}

/// The face's look: `look.toml` (`[lock] face`, and `extra` beside it) and
/// the face's files, in the test's system folder of looks. Returns the
/// look's folder.
fn write_look_with(session: &Session, extra: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = session.dir.join("looks").join(LOOK);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("face")).unwrap();
    std::fs::write(
        dir.join("look.toml"),
        format!(
            "[look]\nid = \"{LOOK}\"\nname = \"Test face\"\nversion = \"1.0.0\"\nkind = \"style\"\n\n[lock]\nface = \"face/lock.scn\"\n{extra}"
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

fn write_look(session: &Session, files: &[(&str, &str)]) -> PathBuf {
    write_look_with(session, "", files)
}

/// The face's scene changed in place (the daemon prepares it again).
fn rewrite_face(session: &Session, scene: &str) {
    std::fs::write(session.dir.join("looks").join(LOOK).join("face/lock.scn"), scene).unwrap();
}

/// The daemon, with the test's looks (and no other: no user's folder).
fn face_daemon(session: &Session, keep_warm: &str) -> Proc {
    // A worker's first frame on a busy machine (a debug build on lavapipe)
    // may take longer than the lock's 4 s: not what these tests are about.
    face_daemon_with(session, keep_warm, "30000")
}

/// `face_daemon`, the first frame's patience in milliseconds.
fn face_daemon_with(session: &Session, keep_warm: &str, patience_ms: &str) -> Proc {
    face_daemon_full(session, keep_warm, patience_ms, PASSWORD)
}

/// `face_daemon_with`, and the password the test build accepts.
fn face_daemon_full(session: &Session, keep_warm: &str, patience_ms: &str, password: &str) -> Proc {
    let looks = session.dir.join("looks");
    let data = session.dir.join("data");
    let state = session.dir.join("state");
    std::fs::create_dir_all(&looks).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    session.lock(
        &[
            ("VICTI_LOCK_TEST_PASSWORD", password),
            // A sample name in the pictures, not the account's.
            ("VICTI_LOCK_TEST_USER", "Alex Doe"),
            ("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/bus"),
            ("VICTI_LOOKS_SYSTEM", looks.to_str().unwrap()),
            ("XDG_DATA_HOME", data.to_str().unwrap()),
            ("XDG_STATE_HOME", state.to_str().unwrap()),
            ("VICTI_LOCK_TEST_FACE_PATIENCE_MS", patience_ms),
        ],
        &["--daemon", "--idle-after", "3600", "--keep-warm", keep_warm],
    )
}

/// The session's wallpaper published for its lock as the shell does it
/// (`XDG_STATE_HOME/victi-shell/login-screen/UID/wallpaper`): one of
/// VictiDE's own pictures.
fn publish_wallpaper(session: &Session, name: &str) {
    // The owner of the test's own folder: its user.
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata(&session.dir).unwrap().uid();
    let dir = session.dir.join(format!("state/victi-shell/login-screen/{uid}"));
    std::fs::create_dir_all(&dir).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750)).unwrap();
    std::fs::write(
        dir.join("wallpaper"),
        format!("version=1\nkind=builtin\nname={name}\nfit=cover\nbackground=#000000\n"),
    )
    .unwrap();
}

/// Pictures of a look's face, dark and light, over VictiDE's wallpaper:
/// the face of `VICTI_LOCK_E2E_FACE` (a folder with `face/lock.scn`, its
/// `[lock]` lines in `VICTI_LOCK_E2E_FACE_LOCK`, default none), else Victi
/// Classic's. `target/e2e/face-shots-{dark,light}.png`.
#[test]
fn pictures_of_a_face_dark_and_light() {
    let Some(session) = Session::start("face-shots") else {
        return;
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let (src, lines) = match std::env::var_os("VICTI_LOCK_E2E_FACE") {
        Some(d) => (
            PathBuf::from(d),
            std::env::var("VICTI_LOCK_E2E_FACE_LOCK")
                .unwrap_or_default()
                .replace("\\n", "\n"),
        ),
        None => (
            repo.join("looks/victi-classic"),
            "anchor = \"bottom-left\"\n".to_owned(),
        ),
    };
    let mut files = Vec::new();
    for e in std::fs::read_dir(src.join("face")).unwrap().flatten() {
        files.push((
            e.file_name().to_string_lossy().into_owned(),
            std::fs::read_to_string(e.path()).unwrap(),
        ));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    write_look_with(&session, &lines, &files);
    publish_wallpaper(&session, "victi-tide");
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    for (i, scheme) in ["dark", "light"].into_iter().enumerate() {
        let n = i + 1;
        if i > 0 {
            std::fs::write(
                session.dir.join("config/victi.toml"),
                format!("version = 1\n[look]\nid = \"{LOOK}\"\n[appearance]\nscheme = \"{scheme}\"\n"),
            )
            .unwrap();
            wait_for("the look prepared again", || count(&daemon, "face ready") == n);
        }
        lock_once(&session, &daemon, &socket, n);
        wait_for("the face shown", || count(&daemon, "face shown") == n);
        // The wallpaper, a large picture, is decoded by the face's worker
        // after its first frames (slowly in a debug build): shown when it is
        // (a still face's late frame, within 2 s).
        std::thread::sleep(Duration::from_secs(12));
        session.quiet();
        let p = session.picture(scheme);
        assert_eq!(p.count(is_session_red), 0);
        unlock(&session, &daemon, n);
    }
    // What the lock said (the face's worker's lines among them): for a
    // look's author trying their face.
    for line in daemon.errors.lock().unwrap().iter() {
        println!("victi-lock: {line}");
    }
    assert!(
        !daemon.lines().iter().any(|l| l == "face fallback"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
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

/// The screen once `ready` holds for it (or the time is up), without
/// waiting for it to rest: a moving face never lets it.
fn picture_until(session: &Session, label: &str, ready: impl Fn(&Picture) -> bool) -> Picture {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let picture = session.picture(label);
        if ready(&picture) || Instant::now() > deadline {
            return picture;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Where the lock's zone is on the test's monitor (11 pt, `medium`).
fn zone(anchor: Anchor) -> (i32, i32, u32, u32) {
    lf::place(anchor, SIZE, lf::zone_size(ZoneSize::Medium, 11.0))
}

/// The zone is the lock's: none of the face's magenta inside it (the face
/// painted it all), the face's magenta round it.
fn assert_zone_is_the_locks(p: &Picture, anchor: Anchor) {
    let (x, y, w, h) = zone(anchor);
    let (x, y) = (x as u32, y as u32);
    // The plate's corners are round (outside them, the face): the zone less
    // a corner's radius from each corner.
    let corner = 14;
    let mut inside = 0;
    for yy in (y + 2)..(y + h - 2) {
        for xx in (x + 2)..(x + w - 2) {
            let near_x = xx < x + corner || xx >= x + w - corner;
            let near_y = yy < y + corner || yy >= y + h - corner;
            if near_x && near_y {
                continue;
            }
            if is_magenta(p.pixel(xx, yy)) {
                inside += 1;
            }
        }
    }
    assert_eq!(inside, 0, "{anchor:?}: the face shows inside the lock's zone");
    for (px, py) in [
        (x.saturating_sub(12), y + h / 2),
        (x + w + 12, y + h / 2),
        (x + w / 2, y + h + 12),
    ] {
        if px < SIZE.0 && py < SIZE.1 {
            assert!(
                is_magenta(p.pixel(px, py)),
                "{anchor:?}: not the face at {px},{py}: {:?}",
                p.pixel(px, py)
            );
        }
    }
}

/// The middle of the lock's field in the zone (lock.scn: 34 to 74 of 132).
fn field_middle(anchor: Anchor) -> (u32, u32) {
    let (x, y, w, h) = zone(anchor);
    let k = f64::from(h) / 132.0;
    (x as u32 + w / 2, y as u32 + (54.0 * k).round() as u32)
}

/// The face is shown around the lock's zone: the session is locked with
/// the lock's own face first (`shown` before `face shown`); the monitor is
/// then the face's (magenta) but for the zone, which the face painted too
/// and which is the lock's all the same; what is typed shows in the lock's
/// field there and never reaches the face (its green square never shows);
/// a wrong password is not told to it either (its blue square never shows);
/// the right one, typed while the face moves, unlocks.
#[test]
fn a_face_is_shown_around_the_zone_and_hears_no_key() {
    let Some(session) = Session::start("face") else {
        return;
    };
    let scene = moving();
    write_look_with(&session, "motion = \"continuous\"\n", &[("lock.scn", &scene)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face shown");
    let lines = daemon.lines();
    let at = |l: &str| lines.iter().position(|x| x == l).unwrap();
    assert!(at("shown") < at("face shown"), "{lines:?}");
    let shown = picture_until(&session, "face-1-shown", |p| p.count(is_magenta) > 500_000);
    assert!(shown.count(is_magenta) > 500_000, "the face is not on screen");
    assert_eq!(shown.count(is_session_red), 0, "the session shows through");
    assert_zone_is_the_locks(&shown, Anchor::Center);

    // One character: its dot at the field's middle, in the lock's zone.
    let (fx, fy) = field_middle(Anchor::Center);
    let before = shown.pixel(fx, fy);
    session.type_text("a");
    let typed = picture_until(&session, "face-2-typed", |p| p.pixel(fx, fy) != before);
    assert_ne!(typed.pixel(fx, fy), before, "no dot of the lock's in its field");
    assert_eq!(typed.count(is_green), 0, "what is typed reached the face");
    session.type_text("bcdefgh");
    let more = session.picture("face-3-more");
    assert_eq!(more.count(is_green), 0, "what is typed reached the face");
    session.key(KEY_ESC);

    // A wrong password: the lock says so in its zone; the face hears nothing.
    session.type_text("wrong");
    session.key(KEY_ENTER);
    wait_line(&daemon, "failed 1");
    std::thread::sleep(Duration::from_millis(300));
    let wrong = session.picture("face-4-wrong");
    assert!(!is_blue(wrong.pixel(60, 60)), "the face heard the refusal");
    assert_eq!(wrong.count(is_green), 0);
    assert_zone_is_the_locks(&wrong, Anchor::Center);
    assert!(session.state()["lock"]["locked"] == true);

    // It moves: two pictures a moment apart differ (the white square).
    let a = session.picture("face-5-moving-a");
    std::thread::sleep(Duration::from_millis(300));
    let b = session.picture("face-6-moving-b");
    assert!(a.rgba != b.rgba, "the declared motion does not move");

    unlock(&session, &daemon, 1);
    let after = session.picture("face-7-unlocked");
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

/// The zone goes where the look put it (`[lock] anchor`): at each anchor
/// the face is round it and the zone is the lock's.
#[test]
fn a_face_at_each_anchor_leaves_the_zone_to_the_lock() {
    let Some(session) = Session::start("face-anchors") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    for (i, anchor) in Anchor::ALL.into_iter().enumerate() {
        let n = i + 1;
        if i > 0 {
            write_look_with(
                &session,
                &format!("anchor = \"{}\"\n", anchor.name()),
                &[("lock.scn", MAGENTA)],
            );
            wait_for("the look prepared again", || count(&daemon, "face ready") == n);
        }
        lock_once(&session, &daemon, &socket, n);
        wait_for("the face shown", || count(&daemon, "face shown") == n);
        let label = format!("anchor-{}", anchor.name());
        let p = session.picture_when(&label, |p| p.count(is_magenta) > 500_000);
        assert_zone_is_the_locks(&p, anchor);
        unlock(&session, &daemon, n);
    }
    assert!(!daemon.lines().iter().any(|l| l == "face fallback"));
}

/// The processes whose parent is `pid` (its threads' children).
fn children_of(pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
        for t in tasks.flatten() {
            if let Ok(c) = std::fs::read_to_string(t.path().join("children")) {
                out.extend(c.split_whitespace().filter_map(|x| x.parse::<u32>().ok()));
            }
        }
    }
    out
}

/// A process's context switches so far, voluntary and not, over all its
/// threads: each is a wake-up or a preemption.
fn switches(pid: u32) -> u64 {
    let mut n = 0;
    if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
        for t in tasks.flatten() {
            if let Ok(st) = std::fs::read_to_string(t.path().join("status")) {
                for l in st.lines() {
                    if l.starts_with("voluntary_ctxt_switches:") || l.starts_with("nonvoluntary_ctxt_switches:") {
                        n += l
                            .split_whitespace()
                            .nth(1)
                            .and_then(|v| v.parse::<u64>().ok())
                            .unwrap_or(0);
                    }
                }
            }
        }
    }
    n
}

/// How many times the program's main thread has gone to sleep and woken
/// (its voluntary context switches): its loop's wake-ups, without its other
/// threads' or the scheduler's preemptions on a busy machine.
fn loop_wakes(pid: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/status"))
        .ok()
        .and_then(|st| {
            st.lines()
                .find_map(|l| l.strip_prefix("voluntary_ctxt_switches:"))
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// Over `secs` seconds while locked: limen's frames a second, and the
/// lock's and its face worker's wake-ups a second.
fn at_rest(session: &Session, daemon: &Proc, secs: u64) -> (f64, f64, f64) {
    let lock = daemon.child.id();
    let worker = children_of(lock).into_iter().find(|c| {
        std::fs::read(format!("/proc/{c}/cmdline"))
            .map(|b| String::from_utf8_lossy(&b).contains("--face-worker"))
            .unwrap_or(false)
    });
    let f0 = session.state()["frames"].as_i64().unwrap_or(0);
    let (l0, w0) = (switches(lock), worker.map(switches).unwrap_or(0));
    std::thread::sleep(Duration::from_secs(secs));
    let f1 = session.state()["frames"].as_i64().unwrap_or(0);
    let (l1, w1) = (switches(lock), worker.map(switches).unwrap_or(0));
    let s = secs as f64;
    (
        (f1 - f0) as f64 / s,
        (l1 - l0) as f64 / s,
        (w1.saturating_sub(w0)) as f64 / s,
    )
}

/// What a face costs at rest, locked, measured over 20 s each: the lock's
/// own face; a still face (it draws when told something: the minute); a
/// face that moves (held to 30 frames a second). Printed, and bounded: a
/// still face draws no more than the lock's own, a moving one no more than
/// 30 frames a second.
#[test]
fn what_a_face_costs_at_rest() {
    let Some(session) = Session::start("face-rest") else {
        return;
    };
    let secs = 20;
    std::fs::create_dir_all(session.dir.join("config")).unwrap();
    std::fs::write(session.dir.join("config/victi.toml"), "version = 1\n").unwrap();
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face none");
    lock_once(&session, &daemon, &socket, 1);
    std::thread::sleep(Duration::from_secs(3));
    let own = at_rest(&session, &daemon, secs);
    unlock(&session, &daemon, 1);

    write_look(&session, &[("lock.scn", MAGENTA)]);
    wait_for("the face ready", || count(&daemon, "face ready") == 1);
    lock_once(&session, &daemon, &socket, 2);
    wait_for("the face shown", || count(&daemon, "face shown") == 1);
    std::thread::sleep(Duration::from_secs(3));
    let still = at_rest(&session, &daemon, secs);
    unlock(&session, &daemon, 2);

    write_look_with(&session, "motion = \"continuous\"\n", &[("lock.scn", &moving())]);
    wait_for("the face ready", || count(&daemon, "face ready") == 2);
    lock_once(&session, &daemon, &socket, 3);
    wait_for("the face shown", || count(&daemon, "face shown") == 2);
    std::thread::sleep(Duration::from_secs(3));
    let moving = at_rest(&session, &daemon, secs);
    unlock(&session, &daemon, 3);

    for (what, (fps, lock, worker)) in [
        ("the lock's own face", own),
        ("a still face", still),
        ("a moving face", moving),
    ] {
        println!(
            "at rest, {what}: {fps:.2} frames/s, the lock {lock:.1} wake-ups/s, its face worker {worker:.1} wake-ups/s"
        );
    }
    assert!(
        still.0 <= own.0 + 0.2,
        "a still face draws more than the lock's own: {still:?} against {own:?}"
    );
    assert!(moving.0 <= 31.0, "a moving face over 30 frames a second: {moving:?}");
    assert!(moving.0 >= 5.0, "a moving face does not move: {moving:?}");
    assert!(
        !daemon.lines().iter().any(|l| l == "face fallback"),
        "{:?}",
        daemon.lines()
    );
}

/// A long password typed as fast as limen's debug socket takes keys, while
/// a face moves at 30 frames a second: every character arrives, in order
/// (the password is right the first time), the unlock comes within a few
/// seconds of Enter, and the lock wakes about once per frame it shows, not
/// in a busy loop. The face may drop frames; typing never waits for them.
#[test]
fn a_long_password_typed_at_full_speed_while_a_face_moves() {
    let Some(session) = Session::start("face-typing") else {
        return;
    };
    // Test data, nobody's password: 160 keys of the three letter rows and
    // the space bar, no two neighbours alike.
    let rows = "qwertyuiopasdfghjklzxcvbnm ";
    let long: String = (0..160)
        .map(|i| rows.as_bytes()[(i * 7 + i / 27) % rows.len()] as char)
        .collect();
    write_look_with(&session, "motion = \"continuous\"\n", &[("lock.scn", &moving())]);
    let daemon = face_daemon_full(&session, "60", "30000", &long);
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    lock_once(&session, &daemon, &socket, 1);
    wait_line(&daemon, "face shown");
    std::thread::sleep(Duration::from_secs(2));

    // The face moving, nothing typed: the lock's wake-ups against limen's
    // frames (the face's 30 a second; the lock's own scene at rest).
    let pid = daemon.child.id();
    let w0 = loop_wakes(pid);
    let (fps, lock_switches, _) = at_rest(&session, &daemon, 5);
    let loop_rate = (loop_wakes(pid) - w0) as f64 / 5.0;
    println!(
        "a moving face: {fps:.1} frames/s; the lock's loop {loop_rate:.1} wake-ups/s, all its threads {lock_switches:.1} switches/s"
    );

    let typing = Instant::now();
    session.type_text(&long);
    session.key(KEY_ENTER);
    let entered = Instant::now();
    let bound = Duration::from_secs(15);
    while count(&daemon, "unlocked") == 0 && !daemon.has("failed 1") {
        assert!(
            entered.elapsed() < bound,
            "no unlock {bound:?} after Enter: {:?} (stderr: {:?})",
            daemon.lines(),
            daemon.errors.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    println!(
        "{} keys typed in {:?}, unlocked {:?} after Enter",
        long.len() + 1,
        entered - typing,
        entered.elapsed()
    );
    assert!(
        !daemon.has("failed 1"),
        "a key was lost or came out of order: the password was refused ({:?})",
        daemon.lines()
    );
    assert!(
        !daemon.lines().iter().any(|l| l == "face fallback"),
        "the face was dropped: {:?}",
        daemon.lines()
    );
    session.wait("the session back", |s| s["lock"]["locked"] == false);
    // A few wake-ups per frame shown (the worker's commit; the buffer it
    // replaces let go of and the frame's callback, which the compositor
    // sends apart), never a busy loop: with a time already past as its next
    // wake-up, the loop woke every millisecond while a frame was owed.
    assert!(fps >= 5.0, "the face does not move: {fps:.1} frames/s");
    assert!(
        loop_rate <= 4.5 * fps + 10.0,
        "the lock's loop wakes {loop_rate:.0} times a second for {fps:.0} frames a second"
    );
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

/// Four hostile faces, each in the worker that draws it (stand-ins, in the
/// debug build only): one that keeps the processor busy, one that takes
/// memory without end, one whose worker panics, one whose first frame
/// takes 5 s. Each is dropped when it runs over its budget: the lock shows
/// its own face, typing goes on working all along (what is typed shows
/// while the hostile face still runs or is still awaited), and the password
/// unlocks.
#[test]
fn a_hostile_face_is_dropped_and_typing_goes_on() {
    let Some(session) = Session::start("face-hostile") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    // The stand-in, what the lock says when it drops it, and whether to
    // type once the face has shown (or been dropped) or at once. The first
    // three draw their first frame, then go wrong: a first frame that a
    // busy machine makes late is not what they are about, so the daemon
    // waits for it as long as the other tests' (and a busy face is still
    // dropped for its time on the processor, not for a late first frame).
    let cases = [
        ("busy", "more than its time on the processor", true),
        ("alloc", "", true),
        ("worker-panic", "panic", true),
    ];
    let mut daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    for (i, (what, why, settle)) in cases.iter().enumerate() {
        hostile_face(&session, &daemon, &socket, i + 1, what, why, *settle);
    }
    assert!(daemon.exited().is_none(), "the lock itself stopped");
    daemon.kill();
    // The late first frame, with the lock's own patience: dropped after 4 s.
    let _ = std::fs::remove_file(&socket);
    let mut daemon = face_daemon_with(&session, "60", "4000");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    hostile_face(
        &session,
        &daemon,
        &socket,
        1,
        "first-frame-5s",
        "first frame did not come within 4 s",
        false,
    );
    assert!(daemon.exited().is_none(), "the lock itself stopped");
}

/// One case of `a_hostile_face_is_dropped_and_typing_goes_on`: the face
/// made the stand-in `what`, the `n`th lock of `daemon`.
fn hostile_face(session: &Session, daemon: &Proc, socket: &Path, n: usize, what: &str, why: &str, settle: bool) {
    let scene = MAGENTA.replace("scene Face {", &format!("// victi-test: {what}\nscene Face {{"));
    rewrite_face(session, &scene);
    wait_for("the face prepared again", || count(daemon, "face ready") == n + 1);
    let shown_before = count(daemon, "face shown");
    let asked = Instant::now();
    lock_once(session, daemon, socket, n);
    if settle {
        wait_for("the face shown or dropped", || {
            count(daemon, "face shown") > shown_before || count(daemon, "face fallback") == n
        });
    }
    // Typing shows, whatever the face is at.
    session.quiet();
    let before = session.picture(&format!("hostile-{what}-0"));
    session.type_text("a");
    let typed = session.picture_when(&format!("hostile-{what}-1-typed"), |p| p.rgba != before.rgba);
    assert!(typed.rgba != before.rgba, "{what}: typing shows nothing");
    session.key(KEY_ESC);
    wait_for("the face dropped", || count(daemon, "face fallback") == n);
    println!(
        "the {what} face was dropped {} ms after the lock was asked",
        asked.elapsed().as_millis()
    );
    assert!(
        stderr_says(daemon, "is taken away"),
        "{:?}",
        daemon.errors.lock().unwrap()
    );
    if !why.is_empty() {
        assert!(stderr_says(daemon, why), "{what}: {:?}", daemon.errors.lock().unwrap());
    }
    assert!(session.state()["lock"]["locked"] == true);
    assert_own_face(session, &format!("hostile-{what}-2-own"));
    unlock(session, daemon, n);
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
    rewrite_face(&session, &hangs);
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

/// Faces that try to pass for the lock's field, or to take input, are
/// refused when the look is applied (victi-config's `look::face`): a field
/// of their own, a row of dots, the words of a login, a zone for the
/// pointer, a key; the lock shows its own face and unlocks.
#[test]
fn a_face_that_imitates_the_field_or_takes_input_is_refused() {
    let Some(session) = Session::start("face-spoof") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face ready");
    let fake_field = "    box { from: 100, 100; size: 300, 40; color: #ffffff }\n    text \"\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\" { at: 120, 110 }\n";
    let cases = [
        ("    input pw { at: 100, 100 }\n", "text field"),
        (fake_field, "password field"),
        ("    text \"Enter your password\" { at: 100, 100 }\n", "password"),
        ("    zone box z { from: 0, 0; size: 99, 99 }\n", "a zone"),
        ("    on key Return { dots: 1 }\n", "keys go to the program"),
        ("    let gx = cursor.x\n", "pointer"),
    ];
    for (part, why) in cases {
        // Refused once more than before (counted from here: a change seen
        // twice is prepared twice), for this case's reason.
        let before = count(&daemon, "face none");
        let scene = MAGENTA.replace("    box { from: 0, 0;", &format!("{part}    box {{ from: 0, 0;"));
        rewrite_face(&session, &scene);
        let deadline = Instant::now() + TIMEOUT;
        while count(&daemon, "face none") <= before {
            assert!(
                Instant::now() < deadline,
                "{part}: the face was not refused: {:?} (stderr: {:?})",
                daemon.lines(),
                daemon.errors.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(stderr_says(&daemon, why), "{part}: {:?}", daemon.errors.lock().unwrap());
    }
    lock_once(&session, &daemon, &socket, 1);
    assert_own_face(&session, "spoof-1-own");
    unlock(&session, &daemon, 1);
}

/// "Lock screen follows the look" off (`[lock] follow_look = false`): the
/// look stays applied, its face is not prepared, the lock shows its own.
#[test]
fn a_face_is_not_shown_when_the_lock_does_not_follow_the_look() {
    let Some(session) = Session::start("face-follow") else {
        return;
    };
    write_look(&session, &[("lock.scn", MAGENTA)]);
    std::fs::write(session.dir.join("config/shell.toml"), "[lock]\nfollow_look = false\n").unwrap();
    let daemon = face_daemon(&session, "60");
    let socket = socket_of(&session);
    wait_line(&daemon, "face none");
    lock_once(&session, &daemon, &socket, 1);
    assert_own_face(&session, "follow-1-own");
    unlock(&session, &daemon, 1);
    assert_eq!(count(&daemon, "face shown"), 0);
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
    let changed = MAGENTA.replace("    text typed = \"\"\n", "    service clock as c { time: text }\n");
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
    // Memory after each unlock: no more growth with a face than without.
    assert_anon_flat("face", &cycles, GROWTH_BOUND);
    // Threads do not grow with the locks. Each worker is reaped on a thread
    // of its own (`face-reap`), which can still be at it when a lock's
    // numbers are read; a thread kept by each lock would pass the most of
    // locks 1 to 10 by 2 within the 20 locks after them.
    let most = cycles[1..11].iter().map(|c| c.threads).max().unwrap();
    assert!(
        cycles[20..].iter().all(|c| c.threads <= most + 2),
        "threads after the unlocks: {:?}",
        cycles.iter().map(|c| c.threads).collect::<Vec<_>>()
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
/// place, and once made is kept for good.
fn assert_objects_flat(cycles: &[Cycle]) {
    let most = cycles.iter().take(5).map(|c| c.objects).max().unwrap();
    let last = cycles.last().unwrap();
    let counts: Vec<u64> = cycles.iter().map(|c| c.objects).collect();
    for (i, c) in cycles.iter().enumerate() {
        assert_eq!(c.registries, 1, "lock {i}: {} registries", c.registries);
    }
    let tail = &cycles[cycles.len() - cycles.len() / 3..];
    assert!(
        tail.iter().all(|c| c.objects == last.objects) && last.objects <= most + 1,
        "the objects after each lock: {counts:?}; the last {} against the first {}",
        last.interfaces,
        cycles[0].interfaces
    );
}
