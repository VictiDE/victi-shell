//! A look's face on the login screen (src/face.rs, src/choice.rs; the lock's
//! faceshow.rs, facework.rs, facerelay.rs): shown around the card, which the
//! login screen draws above it, opaque, where the look put it, only when the
//! administrator chose a system look's face (`victi-greeter-session
//! set-face`), never a user's; not shown when its files are not the ones
//! chosen or are writable by others; dropped when its worker fails; never
//! told what is typed nor what happened; never in the way of the login.

use super::*;
use victi_config::look::{face as lf, manifest::Anchor};

/// The look's id in these tests.
const LOOK: &str = "test-face";

/// The face's own colours, which nothing of the login screen's has.
fn is_magenta(p: [u8; 3]) -> bool {
    p[0] > 200 && p[1] < 60 && p[2] > 200
}
fn is_green(p: [u8; 3]) -> bool {
    p[0] < 60 && p[1] > 200 && p[2] < 60
}
fn is_blue(p: [u8; 3]) -> bool {
    p[0] < 60 && p[1] < 60 && p[2] > 200
}

/// A face that covers the monitor in magenta, the card's place too, shows
/// a green square if it were ever told what is typed (`dots`, `typed`: not
/// in the contract, never told), and a blue one if it were told a login
/// was refused (`failed`: not told either).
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
    fact failed = false
    fact dots = 0
    text typed = ""
    box { from: 0, 0; size: ow, oh; color: #ff00ff }
    box { from: zone.x, zone.y; size: zone.w, zone.h; color: #ff00ff }
    box { from: 0, oh - 120; size: 120, 120; color: #00ff00; show: dots > 0 }
    box { from: 20, 20; size: 80, 80; color: #0000ff; show: failed }
}
"#;

/// Where the card is with a face at `anchor` on the test's monitor
/// (src/app.rs's `face_card_rect`: the card's own size, placed clear of
/// the bar), as (left, top, right, bottom).
fn card_at(anchor: Anchor) -> (u32, u32, u32, u32) {
    let (w, h) = (CARD.2 - CARD.0, CARD.3 - CARD.1);
    let (x, y, w, h) = lf::place(anchor, (1280, 720 - 76), (f64::from(w), f64::from(h)));
    (x as u32, y as u32, x as u32 + w, y as u32 + h)
}

/// Who must own the test's looks: the test's user (the login screen asks
/// for root's, but a debug build takes `VICTI_TEST_LOOKS_OWNER`).
fn me() -> String {
    // SAFETY: getuid cannot fail.
    unsafe { libc_getuid() }.to_string()
}

/// The test's system folder of looks.
fn system_looks(world: &World) -> PathBuf {
    world.dir.join("looks")
}

/// A look with `scene` as its login screen's face, in `looks`.
fn write_look(looks: &Path, files: &[(&str, &str)]) -> PathBuf {
    let dir = looks.join(LOOK);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("face")).unwrap();
    std::fs::write(
        dir.join("look.toml"),
        format!(
            "[look]\nid = \"{LOOK}\"\nname = \"Test face\"\nversion = \"1.0.0\"\nkind = \"style\"\n\n[greeter]\nface = \"face/greeter.scn\"\n"
        ),
    )
    .unwrap();
    for (name, text) in files {
        std::fs::write(dir.join("face").join(name), text).unwrap();
    }
    dir
}

/// `victi-greeter-session set-face ID --config-dir` of the world.
fn set_face(world: &World, id: &str) -> Result<String, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_victi-greeter-session"))
        .args(["set-face", id, "--config-dir"])
        .arg(world.dir.join("config"))
        .env("VICTI_LOOKS_SYSTEM", system_looks(world))
        .env("VICTI_TEST_LOOKS_OWNER", me())
        .env("XDG_DATA_HOME", world.dir.join("data"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() { Ok(said) } else { Err(said) }
}

/// The login screen with the world's looks (the system's, and a user's
/// folder of its own).
fn face_greeter(limen: &Limen, world: &World, extra: &[&str]) -> Proc {
    let looks = system_looks(world);
    let data = world.dir.join("data");
    std::fs::create_dir_all(&looks).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let me = me();
    limen.greeter_env(
        world,
        extra,
        &[
            ("VICTI_LOOKS_SYSTEM", looks.to_str().unwrap()),
            ("VICTI_TEST_LOOKS_OWNER", &me),
            ("XDG_DATA_HOME", data.to_str().unwrap()),
            // A sample machine's name in the pictures.
            ("VICTI_TEST_HOST_NAME", "workstation"),
        ],
    )
}

fn stderr_has(p: &Proc, part: &str) -> bool {
    p.errors().iter().any(|l| l.contains(part))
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

/// The face chosen by the administrator is shown around the card: the
/// monitor is the face's, the card where the look put it (`[greeter]
/// anchor`, the left third here), drawn by the login screen above it,
/// opaque, though the face painted its place too; nothing typed reaches the
/// face (its green square never shows), nor a refused login (its blue one),
/// and the right password starts the session.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "VICTI_TEST_LOOKS_OWNER is a debug build's: a release build wants root's files"
)]
fn a_chosen_face_is_shown_under_the_card_and_hears_nothing_typed() {
    let world = World::new("face");
    let Some(limen) = Limen::start(&world, "face", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let dir = write_look(&system_looks(&world), &[("greeter.scn", MAGENTA)]);
    let toml = std::fs::read_to_string(dir.join("look.toml")).unwrap();
    std::fs::write(dir.join("look.toml"), toml + "anchor = \"left-third\"\n").unwrap();
    let said = set_face(&world, LOOK).unwrap();
    assert!(said.contains("Test face"), "{said}");
    let mut greeter = face_greeter(&limen, &world, &["--linger", "4000"]);
    wait_line(&greeter, "shown");
    wait_line(&greeter, "face shown");
    d.up();
    let shown = d.picture_until("1-face", |p| p.count(is_magenta) > 300_000);
    assert!(
        shown.count(is_magenta) > 300_000,
        "the face is not on screen: {:?}",
        greeter.errors()
    );
    // The card where the look put it, opaque over the face; the face
    // where the card would be without it.
    let at = card_at(Anchor::LeftThird);
    assert!(shown.edges(at.0, at.1, at.2, at.3) > 1500, "no card in the left third");
    // Its corners are round (outside them, the face): the card less a
    // corner's radius from each corner.
    let corner = 24;
    let mut inside = 0;
    for y in (at.1 + 4)..(at.3 - 4) {
        for x in (at.0 + 4)..(at.2 - 4) {
            let near_x = x < at.0 + corner || x >= at.2 - corner;
            let near_y = y < at.1 + corner || y >= at.3 - corner;
            if near_x && near_y {
                continue;
            }
            if is_magenta(shown.pixel(x, y)) {
                inside += 1;
            }
        }
    }
    assert_eq!(inside, 0, "the face shows through the card");
    assert!(is_magenta(shown.pixel(640, 400)), "{:?}", shown.pixel(640, 400));

    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.type_text("wrong");
    let typed = d.picture("2-typed");
    assert_eq!(typed.count(is_green), 0, "what is typed reached the face");
    d.key(KEY_ENTER);
    wait_line(&greeter, "phase failed");
    std::thread::sleep(Duration::from_millis(300));
    let wrong = d.picture("3-wrong");
    assert!(!is_blue(wrong.pixel(60, 60)), "the face heard the refusal");
    assert_eq!(wrong.count(is_green), 0);

    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    world.start_line();
    wait_line(&greeter, "started");
    assert!(greeter.wait_exit().success());
    assert!(!greeter.has("face fallback"), "{:?}", greeter.lines());
    for line in greeter.lines().iter().chain(&greeter.errors()) {
        assert!(!line.contains("horse") && !line.contains("wrong"), "{line}");
    }
    // The face's copy went with it.
    let left: Vec<_> = std::fs::read_dir(&world.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("victi-greeter-face-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// No face unless the administrator chose one; never a user's look (a user
/// cannot choose, `set-face` finds only the system's); a chosen face whose
/// files changed since, or that others can write, is not shown (`face
/// refused`), and the login screen is its own.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "VICTI_TEST_LOOKS_OWNER is a debug build's: a release build wants root's files"
)]
fn a_face_not_chosen_of_a_user_or_changed_is_not_shown() {
    let world = World::new("face-not");
    let Some(limen) = Limen::start(&world, "face-not", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    // A user's look of that id: not the system's, not chosen.
    write_look(&world.dir.join("data/victi/looks"), &[("greeter.scn", MAGENTA)]);
    let e = set_face(&world, LOOK).unwrap_err();
    assert!(e.contains("no look"), "{e}");
    assert!(!world.dir.join("config/greeter-face.toml").exists());
    let greeter = face_greeter(&limen, &world, &[]);
    wait_line(&greeter, "shown");
    d.up();
    let own = d.picture("1-own");
    assert_eq!(own.count(is_magenta), 0);
    assert!(own.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500, "no card in its place");
    assert!(
        !greeter.lines().iter().any(|l| l.starts_with("face")),
        "{:?}",
        greeter.lines()
    );
    drop(greeter);

    // Chosen, then changed in place: refused, its own face.
    let dir = write_look(&system_looks(&world), &[("greeter.scn", MAGENTA)]);
    set_face(&world, LOOK).unwrap();
    std::fs::write(dir.join("face/greeter.scn"), MAGENTA.replace("#ff00ff", "#ff10ff")).unwrap();
    let greeter = face_greeter(&limen, &world, &[]);
    wait_line(&greeter, "shown");
    wait_line(&greeter, "face refused");
    assert!(
        stderr_says(&greeter, "not the ones the administrator chose"),
        "{:?}",
        greeter.errors()
    );
    d.up();
    let refused = d.picture("2-changed");
    assert_eq!(refused.count(is_magenta), 0);
    assert!(
        refused.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500,
        "no card in its place"
    );
    drop(greeter);

    // Chosen again, then made writable by others: refused.
    let dir = write_look(&system_looks(&world), &[("greeter.scn", MAGENTA)]);
    set_face(&world, LOOK).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir.join("face"), std::fs::Permissions::from_mode(0o777)).unwrap();
    let greeter = face_greeter(&limen, &world, &[]);
    wait_line(&greeter, "shown");
    wait_line(&greeter, "face refused");
    assert!(stderr_says(&greeter, "writable by others"), "{:?}", greeter.errors());
    d.up();
    let open = d.picture("3-writable");
    assert_eq!(open.count(is_magenta), 0);
    drop(greeter);
    std::fs::set_permissions(dir.join("face"), std::fs::Permissions::from_mode(0o755)).unwrap();

    // `set-face none`: the choice is gone.
    set_face(&world, "none").unwrap();
    assert!(!world.dir.join("config/greeter-face.toml").exists());
}

/// A face whose worker panics (a stand-in, in the debug build only) is
/// dropped at once: the login screen's own face, the card in its own place,
/// and the login works.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "VICTI_TEST_LOOKS_OWNER is a debug build's: a release build wants root's files"
)]
fn a_failing_face_is_dropped_from_the_login_screen() {
    let world = World::new("face-fail");
    let Some(limen) = Limen::start(&world, "face-fail", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let failing = MAGENTA.replace("scene Face {", "// victi-test: worker-panic\nscene Face {");
    write_look(&system_looks(&world), &[("greeter.scn", &failing)]);
    set_face(&world, LOOK).unwrap();
    let mut greeter = face_greeter(&limen, &world, &["--linger", "4000"]);
    wait_line(&greeter, "shown");
    wait_line(&greeter, "face fallback");
    assert!(stderr_says(&greeter, "is taken away"), "{:?}", greeter.errors());
    d.up();
    let own = d.picture_until("1-own", |p| p.count(is_magenta) < 1000);
    assert!(own.count(is_magenta) < 1000, "the failing face is still on screen");
    assert!(own.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500, "no card in its place");
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    world.start_line();
    wait_line(&greeter, "started");
    assert!(greeter.wait_exit().success());
}

/// A picture of a look's face on the login screen, over VictiDE's
/// wallpaper as the last person published it: the face of
/// `VICTI_GREETER_E2E_FACE` (a folder with `face/greeter.scn`, its
/// `[greeter]` lines in `VICTI_GREETER_E2E_FACE_LINES`, default none), else
/// Victi Classic's. `target/e2e/face-shot-1-face.png`.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "VICTI_TEST_LOOKS_OWNER is a debug build's: a release build wants root's files"
)]
fn a_picture_of_a_face() {
    let world = World::new("face-shot");
    let Some(limen) = Limen::start(&world, "face-shot", "1280x720") else {
        return;
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let (src, lines) = match std::env::var_os("VICTI_GREETER_E2E_FACE") {
        Some(d) => (
            PathBuf::from(d),
            std::env::var("VICTI_GREETER_E2E_FACE_LINES")
                .unwrap_or_default()
                .replace("\\n", "\n"),
        ),
        None => (repo.join("looks/victi-classic"), "anchor = \"left-third\"\n".to_owned()),
    };
    let mut files = Vec::new();
    for e in std::fs::read_dir(src.join("face")).unwrap().flatten() {
        files.push((
            e.file_name().to_string_lossy().into_owned(),
            std::fs::read_to_string(e.path()).unwrap(),
        ));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let dir = write_look(&system_looks(&world), &files);
    let toml = std::fs::read_to_string(dir.join("look.toml")).unwrap();
    std::fs::write(dir.join("look.toml"), toml + &lines).unwrap();
    set_face(&world, LOOK).unwrap();
    // The test's user, a sample name, logged in last and published
    // VictiDE's wallpaper for the login screen.
    let me = me();
    std::fs::write(
        world.dir.join("passwd"),
        format!("alex:x:{me}:{me}:Alex Doe:/nonexistent/alex:/bin/bash\n"),
    )
    .unwrap();
    std::fs::write(world.dir.join("login.defs"), "UID_MIN 0\nUID_MAX 4294967294\n").unwrap();
    std::fs::write(world.dir.join("state/state.toml"), "last_user = \"alex\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    let public = world.dir.join("public");
    std::fs::create_dir_all(public.join(&me)).unwrap();
    std::fs::set_permissions(&public, std::fs::Permissions::from_mode(0o1733)).unwrap();
    std::fs::set_permissions(public.join(&me), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        public.join(&me).join("wallpaper"),
        "version=1\nkind=builtin\nname=victi-tide\nfit=cover\nbackground=#000000\n",
    )
    .unwrap();
    let d = Debug::of(&limen);
    let greeter = face_greeter(&limen, &world, &[]);
    wait_line(&greeter, "face shown");
    d.up();
    // The wallpaper, a large picture, is decoded after the first frames
    // (slowly on a busy machine): its line, then a moment for its frame.
    let until = Instant::now() + Duration::from_secs(60);
    while !greeter.lines().iter().any(|l| l.starts_with("wallpaper ")) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(4));
    d.picture("1-face");
    println!("victi-greeter said: {:?}", greeter.lines());
    assert!(!greeter.has("face fallback"), "{:?}", greeter.errors());
}
