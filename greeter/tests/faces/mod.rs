//! A look's face on the login screen (src/face.rs, src/choice.rs; the lock's
//! src/faceshow.rs): shown under the card only when the administrator chose
//! a system look's face (`victi-greeter-session set-face`), never a user's;
//! not shown when its files are not the ones chosen; taken away when it is
//! slow; never told what is typed; never in the way of the login.

use super::*;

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

/// A face that covers the monitor in magenta, asks for the card's middle at
/// 30 % of the height, shows a green square if it were ever told what is
/// typed (`dots`, `typed`: not in the contract, and never told), and a blue
/// one while a login was refused.
const MAGENTA: &str = r#"language 0.9
import "../lib/tokens.scn"
scene Face {
    surface { size: full, full }
    include "../lib/theme.scn"
    fact ow = 0
    fact oh = 0
    fact failed = false
    fact dots = 0
    text typed = ""
    let field_y = 0.3
    box { from: 0, 0; size: ow, oh; color: #ff00ff }
    box { from: 0, oh - 120; size: 120, 120; color: #00ff00; show: dots > 0 }
    box { from: 20, 20; size: 80, 80; color: #0000ff; show: failed }
}
"#;

/// Where the card is when the face asks for it at 30 %: its middle at
/// 216, 400 × 360 (the card of `CARD`, moved up).
const RAISED: (u32, u32, u32, u32) = (440, 36, 840, 396);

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
            "[look]\nid = \"{LOOK}\"\nname = \"Test face\"\nversion = \"1.0.0\"\nkind = \"style\"\n\n[face]\ngreeter = \"face/greeter.scn\"\n"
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
    limen.greeter_env(
        world,
        extra,
        &[
            ("VICTI_LOOKS_SYSTEM", looks.to_str().unwrap()),
            ("XDG_DATA_HOME", data.to_str().unwrap()),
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

/// The face chosen by the administrator is shown under the card: the
/// monitor is the face's, the card where the face asked (30 %, not the
/// middle), drawn by the login screen above it; nothing typed reaches the
/// face (its green square never shows), a refused login does (its blue
/// one), and the right password starts the session.
#[test]
fn a_chosen_face_is_shown_under_the_card_and_hears_nothing_typed() {
    let world = World::new("face");
    let Some(limen) = Limen::start(&world, "face", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    write_look(&system_looks(&world), &[("greeter.scn", MAGENTA)]);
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
    // The card where the face asked for it, the face where it was.
    assert!(
        shown.edges(RAISED.0, RAISED.1, RAISED.2, RAISED.3) > 1500,
        "no card at 30 %"
    );
    assert!(is_magenta(shown.pixel(640, 540)), "{:?}", shown.pixel(640, 540));
    // The login screen's own clock is not drawn over the face.
    assert!(is_magenta(shown.pixel(640, 450)), "{:?}", shown.pixel(640, 450));

    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.type_text("wrong");
    let typed = d.picture("2-typed");
    assert_eq!(typed.count(is_green), 0, "what is typed reached the face");
    d.key(KEY_ENTER);
    wait_line(&greeter, "phase failed");
    let wrong = d.picture_until("3-wrong", |p| is_blue(p.pixel(60, 60)));
    assert!(is_blue(wrong.pixel(60, 60)), "the face did not hear the refusal");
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
/// files changed since is not shown (`face refused`), and the login screen
/// is its own.
#[test]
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

    // `set-face none`: the choice is gone.
    set_face(&world, "none").unwrap();
    assert!(!world.dir.join("config/greeter-face.toml").exists());
}

/// A shader as slow as a face's can be (one `fn shade`, no loop, under
/// 64 KiB, reading the time).
fn slow_shader() -> String {
    let mut s = String::from("fn shade(s: Shader) -> vec4<f32> {\n    var v = s.uv.x + s.time;\n");
    while s.len() < 40_000 {
        s.push_str("    v = sin(v * 1.7 + s.uv.y) * cos(v * 1.3 + s.uv.x);\n");
    }
    s.push_str("    return vec4<f32>(1.0, 0.0, 1.0, 0.5 + 0.5 * v);\n}\n");
    s
}

/// A face too slow to draw is taken away: at once the login screen's own
/// face, the card in its own place, and the login works.
#[test]
fn a_slow_face_is_taken_away_from_the_login_screen() {
    let world = World::new("face-slow");
    let Some(limen) = Limen::start(&world, "face-slow", "1280x720") else {
        return;
    };
    let d = Debug::of(&limen);
    let slow = MAGENTA.replace(
        "    box { from: 0, 0; size: ow, oh; color: #ff00ff }\n",
        "    shader slow = file \"slow.wgsl\"\n    box { from: 0, 0; size: ow, oh; color: #ff00ff }\n    repeat i in 0..6 {\n        shader slow { at: 0, 0; size: ow, oh }\n    }\n",
    );
    write_look(
        &system_looks(&world),
        &[("greeter.scn", &slow), ("slow.wgsl", &slow_shader())],
    );
    set_face(&world, LOOK).unwrap();
    let mut greeter = face_greeter(&limen, &world, &["--linger", "4000"]);
    wait_line(&greeter, "shown");
    // Taken away once shown (`face fallback`); or, on a machine so loaded
    // (load 50) that its shader does not even compile within the check's
    // 3 s, refused at the start (`face refused`): either way never on
    // screen for long, and the login screen's own face.
    let deadline = Instant::now() + Duration::from_secs(90);
    while !greeter.has("face fallback") && !greeter.has("face refused") {
        assert!(Instant::now() < deadline, "the slow face stays: {:?}", greeter.lines());
        std::thread::sleep(Duration::from_millis(20));
    }
    if greeter.has("face fallback") {
        assert!(stderr_says(&greeter, "is taken away"), "{:?}", greeter.errors());
    } else {
        assert!(
            stderr_says(&greeter, "did not compile within 3 s"),
            "{:?}",
            greeter.errors()
        );
    }
    d.up();
    let own = d.picture_until("1-own", |p| p.count(is_magenta) < 1000);
    assert!(own.count(is_magenta) < 1000, "the slow face is still on screen");
    assert!(own.edges(CARD.0, CARD.1, CARD.2, CARD.3) > 1500, "no card in its place");
    d.key(KEY_ENTER);
    world.wait_greetd("create alice");
    wait_line(&greeter, "phase prompt");
    d.type_text(PASSWORD);
    d.key(KEY_ENTER);
    world.start_line();
    wait_line(&greeter, "started");
    assert!(greeter.wait_exit().success());
    assert!(!stderr_has(&greeter, "panicked"), "{:?}", greeter.errors());
}
