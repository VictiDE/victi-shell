//! The look's tree, the checks before it applies, the trial's verdict,
//! limen.toml and victi.toml written as a look asks.

use super::*;
use victi_config::look::manifest::Kind as LookKind;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()
}

fn shipped(id: &str) -> Look {
    Look::load(&repo().join("looks").join(id), look::Origin::System).unwrap()
}

#[test]
fn the_shipped_looks_are_valid_styles() {
    for id in ["victi", "victi-classic"] {
        let l = shipped(id);
        assert_eq!(l.manifest.look.kind, LookKind::Style);
        let f = look::scan::check_dir(l.dir.as_ref().unwrap(), &l.manifest).unwrap();
        assert!(f.asks.is_empty(), "{id} asks for nothing");
        assert!(gate(&l, Some(look::Level(0, 9)), &Approvals::default()).is_ok(), "{id}");
    }
    assert!(
        shipped("victi").manifest.style.is_empty(),
        "the default look is VictiDE's scenes as they are"
    );
}

#[test]
fn classic_is_written_into_a_copy_of_the_scenes() {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("look-1");
    prepare_tree(&repo(), &tree, &shipped("victi-classic")).unwrap();
    let tokens = fs::read_to_string(tree.join("lib/tokens.scn")).unwrap();
    assert!(tokens.contains("    let bar_strip         = 1\n"), "the layout preset");
    assert!(
        tokens.contains("let radius_island = 4  "),
        "{}",
        tokens.lines().find(|l| l.contains("radius_island =")).unwrap()
    );
    assert!(tokens.contains("spring motion_fast = 1600, 80"));
    let glass = fs::read_to_string(tree.join("lib/glass.scn")).unwrap();
    assert!(glass.contains("let tint_island_on = 54%"));
    let theme = fs::read_to_string(tree.join("lib/theme.scn")).unwrap();
    assert!(theme.contains("let surface_0_dark = #181b20"));
    // Line numbers stay (a scaena message names the shell's own lines).
    let orig = fs::read_to_string(repo().join("lib/tokens.scn")).unwrap();
    assert_eq!(tokens.lines().count(), orig.lines().count());
    // The parts are all there, nothing of the checkout's Rust or tests.
    for p in [
        "bar/bar.scn",
        "lock/lock.scn",
        "polkit/polkit.scn",
        "wm/frame/frame.scn",
        "lib/fonts/Phosphor-Light.ttf",
    ] {
        assert!(tree.join(p).is_file(), "{p}");
    }
    assert!(tree.join("widgets/data").is_dir(), "a part's own folders come along");
    for p in ["supervisor", "tests", "lock/src", "looks", "target"] {
        assert!(!tree.join(p).exists(), "{p}");
    }
    assert!(scenes_in(&tree).iter().any(|s| s.ends_with("bar/bar.scn")));
    // With scaena at hand, every scene of the tree passes its check.
    if let Some(scaena) = std::env::var_os("SCAENA") {
        let n = check_tree(&scaena, &tree).unwrap();
        assert!(n > 10, "{n} scenes checked");
        assert!(scaena_level(&scaena).is_some());
    }
}

#[test]
fn a_parts_look_replaces_its_part_folder() {
    let t = tempfile::tempdir().unwrap();
    let ldir = t.path().join("aurora");
    fs::create_dir_all(ldir.join("parts/bar")).unwrap();
    fs::write(
        ldir.join("look.toml"),
        "[look]\nid = \"aurora\"\nname = \"Aurora\"\nversion = \"1.0.0\"\nkind = \"parts\"\n[parts.bar]\nscene = \"parts/bar/bar.scn\"\nservices = [\"clock\"]\n",
    )
    .unwrap();
    fs::write(
        ldir.join("parts/bar/bar.scn"),
        "scene Bar { permissions { services: \"clock\" } }\n",
    )
    .unwrap();
    let l = Look::load(&ldir, look::Origin::User).unwrap();
    let tree = t.path().join("tree");
    prepare_tree(&repo(), &tree, &l).unwrap();
    assert_eq!(
        fs::read_to_string(tree.join("bar/bar.scn")).unwrap(),
        "scene Bar { permissions { services: \"clock\" } }\n"
    );
    assert!(
        !tree.join("bar/modules").exists(),
        "the shell's bar folder is replaced whole"
    );
    assert!(tree.join("dock/dock.scn").is_file());
    // Not approved: refused before anything changes; approved: let through.
    let e = gate(&l, None, &Approvals::default()).unwrap_err();
    assert!(e.why.contains("not approved"), "{e:?}");
    assert_eq!(e.tell, None, "never approved: asked in Settings, not told");
    let f = look::scan::check_dir(&ldir, &l.manifest).unwrap();
    let mut a = Approvals::default();
    a.record("aurora", "1.0.0", &f.hash, f.asks.lines(), None);
    assert_eq!(
        gate(&l, None, &a).unwrap(),
        Gated {
            hash: Some(f.hash.clone()),
            carry: None
        }
    );
    // Edited in place after it was approved, asking no more: carried over.
    fs::write(
        ldir.join("parts/bar/bar.scn"),
        "scene Bar { permissions { services: \"clock\" } }\n// changed\n",
    )
    .unwrap();
    let g = gate(&l, None, &a).unwrap();
    assert_ne!(g.hash, Some(f.hash.clone()));
    assert_eq!(
        g.carry.as_ref().map(|c| (c.from.as_str(), c.from_hash.as_str())),
        Some(("1.0.0", f.hash.as_str()))
    );
}

/// A look that runs logic, approved by an older VictiDE, then VictiDE
/// updated (here: one that reads the look's commands otherwise, as
/// 0.3.0-rc.4 did) with the look's files untouched: still approved. A
/// change of its files asks again.
#[test]
fn an_update_of_victide_keeps_the_approval_of_an_unchanged_look() {
    let t = tempfile::tempdir().unwrap();
    let ldir = t.path().join("aurora");
    fs::create_dir_all(ldir.join("parts/bar")).unwrap();
    fs::write(
        ldir.join("look.toml"),
        "[look]\nid = \"aurora\"\nname = \"Aurora\"\nversion = \"1.0.0\"\nkind = \"parts\"\n[parts.bar]\nscene = \"parts/bar/bar.scn\"\nservices = [\"clock\"]\nrun = [\"foot\", \"sh\"]\n",
    )
    .unwrap();
    fs::write(
        ldir.join("parts/bar/bar.scn"),
        "scene Bar { permissions { services: \"clock\" } }\n",
    )
    .unwrap();
    fs::write(
        ldir.join("parts/bar/bar.luau"),
        "spawn('t=$(command -v foot); exec \"$t\"')\n",
    )
    .unwrap();
    let l = Look::load(&ldir, look::Origin::User).unwrap();
    let f = look::scan::check_dir(&ldir, &l.manifest).unwrap();
    // The approvals file as the older VictiDE wrote it: the same files'
    // hash, its own reading of what they ask (a command line's first word
    // taken for a program).
    let mut old_lines: std::collections::BTreeSet<String> = f.asks.lines();
    old_lines.retain(|x| x != "run sh");
    old_lines.insert("run t=$(command".into());
    assert_ne!(old_lines, f.asks.lines(), "the two readings differ");
    let state = t.path().join("state/look-approvals.toml");
    let mut older = Approvals::default();
    older.record("aurora", "1.0.0", &f.hash, old_lines, None);
    older.save(&state).unwrap();
    // The updated VictiDE reads that file at its first session.
    let a = Approvals::load(&state);
    assert_eq!(gate(&l, None, &a).unwrap().hash, Some(f.hash.clone()));
    // A file of the look changed: asked again, and said why.
    fs::write(
        ldir.join("parts/bar/bar.luau"),
        "spawn('t=$(command -v foot); exec \"$t\" -e top')\n",
    )
    .unwrap();
    let e = gate(&l, None, &a).unwrap_err();
    // (`sh` is a program the older reading did not have: more.)
    assert!(
        e.why.contains("asks for more than 1.0.0") && e.why.contains("runs sh"),
        "{e:?}"
    );
    assert!(e.tell.is_some());
}

/// A look this VictiDE cannot run as installed says that a newer package
/// of it is needed.
#[test]
fn a_look_made_for_an_older_victide_asks_for_its_newer_package() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("past");
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("look.toml"),
        "[look]\nid = \"past\"\nname = \"Past\"\nversion = \"1.0.0\"\nkind = \"style\"\n[requires]\nvictide = \"<0.1\"\n",
    )
    .unwrap();
    let l = Look::load(&d, look::Origin::User).unwrap();
    let e = gate(&l, None, &Approvals::default()).unwrap_err().why;
    assert!(
        e.starts_with("Past was made for VictiDE <0.1") && e.contains("needs a newer package"),
        "{e}"
    );
}

#[test]
fn a_look_needing_a_newer_victide_is_not_applied() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("future");
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("look.toml"),
        "[look]\nid = \"future\"\nname = \"Future\"\nversion = \"1.0.0\"\nkind = \"style\"\n[requires]\nvictide = \">=99.0\"\n",
    )
    .unwrap();
    let l = Look::load(&d, look::Origin::User).unwrap();
    assert!(
        gate(&l, None, &Approvals::default())
            .unwrap_err()
            .why
            .contains("needs VictiDE 99.0.0 or newer")
    );
}

#[test]
fn a_shell_look_keeps_the_lock_and_the_dialogs() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("vitreus");
    fs::create_dir_all(d.join("bin")).unwrap();
    let text = "[look]\nid = \"vitreus\"\nname = \"Vitreus\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[shell]\nentry = \"vitreus.plm\"\nsatellites = [\"lockscreen/lockscreen.plm\"]\nautostart = [[\"bin/vitreus-keep\", \"desk.plm\"], [\"sh\", \"-c\", \"true\"], [\"victi-no-such-program\", \"-d\"]]\nkeep = [\"notifications\"]\nrun = [\"sh\", \"victi-no-such-program\"]\n[shell.msg]\n\"launcher toggle\" = [\"pleamar\", \"--say\", \"vitreus\", \"emit launch_toggle\"]\n\"osd volume up\" = [\"bin/vol\", \"up\"]\n";
    fs::write(d.join("look.toml"), text).unwrap();
    let m = Manifest::parse(text).unwrap();
    let env = parse_compat_env(
        "PATH='/usr/lib/victi/compat/bin:/usr/bin'; export PATH\nHYPRLAND_INSTANCE_SIGNATURE='victi-compat-wayland-victi'; export HYPRLAND_INSTANCE_SIGNATURE\n",
    );
    let copy = t.path().join("run").join("vitreus");
    let run = shell_run(&copy, "77-3", &m, &env).unwrap();
    // Its scenes and its programs from the run copy.
    assert_eq!(run.entry, copy.join("vitreus.plm"));
    assert_eq!(run.satellites, vec![copy.join("lockscreen/lockscreen.plm")]);
    assert!(run.env.iter().any(|(k, v)| k == LOOK_DIR_VAR && *v == copy.as_os_str()));
    assert!(run.env.iter().any(|(k, v)| k == LOOK_TOKEN_VAR && v == "77-3"));
    let path = run
        .env
        .iter()
        .find(|(k, _)| k == "PATH")
        .unwrap()
        .1
        .to_string_lossy()
        .into_owned();
    assert!(path.starts_with(&format!("{}:", copy.join("bin").display())), "{path}");
    assert!(path.contains("/usr/lib/victi/compat/bin"));
    assert!(
        run.env
            .iter()
            .any(|(k, v)| k == "HYPRLAND_INSTANCE_SIGNATURE" && v == "victi-compat-wayland-victi")
    );
    assert_eq!(run.autostart[0][0], copy.join("bin/vitreus-keep").into_os_string());
    assert_eq!(run.autostart[1][0], OsString::from("sh"));
    // A program of the system's that is not installed is not started: the
    // look comes up without it.
    assert_eq!(run.autostart.len(), 2, "{:?}", run.autostart);
    for p in ["polkit", "netagent", "notifications"] {
        assert!(shell_keeps(&run, p), "{p}");
    }
    for p in ["bar", "dock", "launcher", "osd"] {
        assert!(!shell_keeps(&run, p), "{p}");
    }
    // VictiDE's orders for the parts it replaced: the look's commands.
    assert_eq!(
        run.answers(&["launcher", "toggle"]),
        Some(
            &[
                "pleamar".into(),
                "--say".into(),
                "vitreus".into(),
                "emit launch_toggle".into()
            ][..]
        )
    );
    assert_eq!(
        run.answers(&["osd", "volume", "up"]).unwrap()[0],
        copy.join("bin/vol").into_os_string()
    );
    assert_eq!(run.answers(&["launcher", "toggle", "DP-1"]), None);
    assert_eq!(run.answers(&["notifications", "centre"]), None);
    // The session's own PATH is not touched.
    assert!(!std::env::var("PATH").unwrap_or_default().contains("vitreus"));
}

#[test]
fn the_trial_turns_a_look_back_for_a_part_that_fails() {
    let w = Duration::from_secs(20);
    let up = |n: u32| PartState::Running { restarts: n };
    assert_eq!(
        part_state(Some("running gen 2 up 31.2s restarts 1 scene /s/bar.scn")),
        up(1)
    );
    assert_eq!(part_state(Some("given-up last-failure \"x\"")), PartState::GivenUp);
    assert_eq!(part_state(None), PartState::Waiting);
    let parts = |s: PartState| vec![("bar".to_owned(), s, 0)];
    assert_eq!(verdict(&parts(up(0)), Duration::from_secs(1), w), None);
    assert_eq!(verdict(&parts(PartState::Waiting), Duration::from_secs(5), w), None);
    assert_eq!(
        verdict(&parts(PartState::Waiting), Duration::from_secs(21), w).as_deref(),
        Some("the bar did not start within 20 seconds")
    );
    assert_eq!(
        verdict(&parts(PartState::GivenUp), Duration::from_secs(1), w).as_deref(),
        Some("the bar failed to start")
    );
    assert_eq!(
        verdict(&parts(up(3)), Duration::from_secs(30), w).as_deref(),
        Some("the bar kept stopping")
    );
    let pause = |n: u32| PartState::Restarting { restarts: n };
    assert_eq!(part_state(Some("waiting 400ms restarts 2 scene /s/bar.scn")), pause(2));
    // Stopped and waiting to start again: within the window it may come back…
    assert_eq!(verdict(&parts(pause(1)), Duration::from_secs(5), w), None);
    // …past it, a part that stopped since the look came kept stopping.
    assert_eq!(
        verdict(&parts(pause(1)), Duration::from_secs(21), w).as_deref(),
        Some("the bar kept stopping")
    );
    assert_eq!(
        verdict(&parts(pause(3)), Duration::from_secs(5), w).as_deref(),
        Some("the bar kept stopping")
    );
    // Restarts before the look was applied do not count.
    assert_eq!(
        verdict(&[("bar".to_owned(), up(5), 4)], Duration::from_secs(30), w),
        None
    );
}

#[test]
fn limen_toml_gets_the_looks_keys_only_where_the_person_set_none() {
    let m = Manifest::parse(
        "[look]\nid = \"a\"\nname = \"A\"\nversion = \"1.0.0\"\nkind = \"style\"\n[style.motion]\nspring_stiffness = 900.0\nopen = \"shaders/open.wgsl\"\n",
    )
    .unwrap();
    let want = limen_keys(&m, Some(Path::new("/looks/a")));
    assert!(want.contains_key("motion.shaders.open"));
    // No file: written, recorded.
    let (text, wrote) = limen_text(None, &want, &BTreeMap::new()).unwrap();
    let text = text.unwrap();
    assert!(text.contains("open = \"/looks/a/shaders/open.wgsl\""), "{text}");
    assert_eq!(wrote.len(), 2);
    // The person's own shader stays; the default stiffness is taken over.
    let own = "[motion]\nspring_stiffness = 800.0\n[motion.shaders]\nopen = \"mine.wgsl\"\n";
    let (text2, wrote2) = limen_text(Some(own), &want, &BTreeMap::new()).unwrap();
    let text2 = text2.unwrap();
    assert!(text2.contains("open = \"mine.wgsl\""));
    assert!(text2.contains("spring_stiffness = 900.0"));
    assert_eq!(wrote2.keys().collect::<Vec<_>>(), vec!["motion.spring_stiffness"]);
    // Changing to a look without motion takes the look's values out again…
    let (text3, wrote3) = limen_text(Some(&text), &BTreeMap::new(), &wrote).unwrap();
    let text3 = text3.unwrap();
    assert!(!text3.contains("/looks/a/"), "{text3}");
    assert!(wrote3.is_empty());
    // …but not one the person edited since.
    let edited = text.replace("900.0", "1200.0");
    let (text4, _) = limen_text(Some(&edited), &BTreeMap::new(), &wrote).unwrap();
    assert!(text4.unwrap().contains("spring_stiffness = 1200.0"));
}

#[test]
fn a_looks_workspace_transition_goes_to_limen_toml_unless_the_person_chose_one() {
    let m = Manifest::parse(
        "[look]\nid = \"a\"\nname = \"A\"\nversion = \"1.0.0\"\nkind = \"style\"\n[style.motion]\nworkspace = \"fade\"\n",
    )
    .unwrap();
    let want = limen_keys(&m, None);
    assert_eq!(want.len(), 1);
    let (text, wrote) = limen_text(None, &want, &BTreeMap::new()).unwrap();
    let text = text.unwrap();
    assert!(text.contains("workspace = \"fade\""), "{text}");
    assert_eq!(wrote.keys().collect::<Vec<_>>(), vec!["motion.workspace"]);
    // The default written by the person counts as unset; any other is theirs.
    let (taken, _) = limen_text(Some("[motion]\nworkspace = \"slide\"\n"), &want, &BTreeMap::new()).unwrap();
    assert!(taken.unwrap().contains("workspace = \"fade\""));
    let (kept, wrote) = limen_text(Some("[motion]\nworkspace = \"none\"\n"), &want, &BTreeMap::new()).unwrap();
    assert!(kept.is_none_or(|t| t.contains("workspace = \"none\"")));
    assert!(wrote.is_empty());
}

#[test]
fn victi_toml_names_the_look_with_the_rest_kept() {
    let text = "# mine\n[appearance]\naccent = \"#ff8800\" # orange\n";
    let out = victi_toml_with_look(Some(text), "victi-classic").unwrap();
    assert!(out.starts_with("# mine\n[appearance]\naccent = \"#ff8800\" # orange\n"));
    assert!(out.contains("[look]\nid = \"victi-classic\"\n"));
    let again = victi_toml_with_look(Some(&out), "victi").unwrap();
    assert!(again.contains("id = \"victi\"") && !again.contains("victi-classic"));
    assert!(victi_toml_with_look(Some(text), "Not An Id").is_err());
}

#[test]
fn the_state_remembers_a_look_that_was_turned_back() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("state/look-state.toml");
    let mut s = State {
        previous: Some("victi".into()),
        ..Default::default()
    };
    s.failed.push(Failed {
        id: "a".into(),
        version: "1.0.0".into(),
        hash: "h".into(),
        reason: "the bar failed to start".into(),
    });
    s.save(&p).unwrap();
    let back = State::load(&p);
    assert_eq!(back, s);
    assert_eq!(back.failed_reason("a", "1.0.0", "h"), Some("the bar failed to start"));
    assert_eq!(back.failed_reason("a", "1.0.1", "h"), None);
}

#[test]
fn the_gap_follows_the_look() {
    assert_eq!(gap_of(&shipped("victi-classic").manifest), 4);
    assert_eq!(gap_of(&shipped("victi").manifest), 8);
}

#[test]
fn a_shell_look_runs_from_a_copy_it_may_write_in() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("vitreus");
    fs::create_dir_all(d.join("bin")).unwrap();
    fs::create_dir_all(d.join("pages")).unwrap();
    fs::write(d.join("vitreus.plm"), "scene Vitreus {}\n").unwrap();
    fs::write(d.join("pages/a.plm"), "part A {}\n").unwrap();
    fs::write(d.join("bin/vitreus-keep"), "#!/bin/sh\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(d.join("bin/vitreus-keep"), fs::Permissions::from_mode(0o755)).unwrap();
    let root = t.path().join("run");
    let copy = run_copy(&d, "vitreus", "h1", &root).unwrap();
    assert_eq!(copy, root.join("vitreus"));
    assert_eq!(fs::read_to_string(copy.join("pages/a.plm")).unwrap(), "part A {}\n");
    assert_ne!(
        fs::metadata(copy.join("bin/vitreus-keep"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111,
        0
    );
    // What the shell writes into its own tree lasts while the look is the same…
    fs::write(copy.join("palette.plm"), "library Palette {}\n").unwrap();
    run_copy(&d, "vitreus", "h1", &root).unwrap();
    assert!(copy.join("palette.plm").exists());
    // …and the installed folder is never written.
    assert!(!d.join("palette.plm").exists());
    // A look whose content changed gets a fresh copy.
    run_copy(&d, "vitreus", "h2", &root).unwrap();
    assert!(!copy.join("palette.plm").exists());
}

#[test]
fn what_a_shell_look_left_running_is_found_by_its_token_and_ended() {
    let token = format!("test-{}-{}", std::process::id(), line!());
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .env(LOOK_TOKEN_VAR, &token)
        .spawn()
        .unwrap();
    let other = std::process::Command::new("sleep")
        .arg("30")
        .env(LOOK_TOKEN_VAR, "another")
        .spawn()
        .unwrap();
    let pid = child.id() as i32;
    let found = processes_of(&token);
    assert_eq!(found, vec![pid]);
    // (reaped here, so the sweep does not wait on a zombie)
    let t = std::thread::spawn(move || child.wait());
    assert_eq!(sweep(&token, Duration::from_secs(2)), 1);
    t.join().unwrap().unwrap();
    assert!(processes_of(&token).is_empty());
    let mut other = other;
    assert!(
        other.try_wait().unwrap().is_none(),
        "a process of another token is left alone"
    );
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_compat_entry_is_fitted_to_the_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("v.plm");
    let text = "scene V {\n    // screens: each max N, kept by its logic\n    surface { size: full, full; rate: 60; screens: each max 1; open: true }\n        surface { screens: each max 1 }\n}\n";
    std::fs::write(&scene, text).unwrap();
    assert!(fit_screens(&scene, 2).unwrap());
    let now = std::fs::read_to_string(&scene).unwrap();
    assert_eq!(
        now,
        text.replacen("screens: each max 1; open", "screens: each max 2; open", 1)
    );
    // Already so: nothing written.
    assert!(!fit_screens(&scene, 2).unwrap());
    // A scene without the line is left alone.
    std::fs::write(&scene, "scene V {\n    surface { size: full, 40 }\n}\n").unwrap();
    assert!(!fit_screens(&scene, 3).unwrap());
    assert!(fit_screens(&dir.path().join("none.plm"), 1).is_err());
}

/// A look's binding suggestion the person ticked gives their binding back
/// when the look goes; the person's comments and other bindings stay.
#[test]
fn the_bindings_a_look_took_come_back() {
    let text = "# mine\n[[bindings]]\nchord = \"Super+D\"\naction = \"spawn\"\ncommand = [\"victi-shell\", \"msg\", \"launcher\"]\n\n\
                [[bindings]]\nchord = \"Super+Space\"\naction = \"spawn\"\ncommand = [\"scaena\", \"--say\", \"vitreus\", \"emit launch_toggle\"]\n";
    let written: toml::Value =
        toml::from_str("chord = \"Super+Space\"\naction = \"spawn\"\ncommand = [\"scaena\", \"--say\", \"vitreus\", \"emit launch_toggle\"]\n").unwrap();
    let theirs: toml::Value = toml::from_str("chord = \"Super+Space\"\naction = \"toggle-mode\"\n").unwrap();
    let mut ledger = look::suggest::Ledger::default();
    ledger.record("vitreus", &written, Some(&theirs));
    assert_eq!(bindings_back(text, "vitreus", &mut ledger.clone()).unwrap(), None);
    let new = bindings_back(text, "victi", &mut ledger).unwrap().expect("changed");
    assert!(new.starts_with("# mine\n"), "{new}");
    let t: toml::Table = new.parse().unwrap();
    let list = t["bindings"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1], theirs);
    assert!(ledger.replaced.is_empty());
}

#[test]
fn a_refused_scene_says_its_error_not_a_note() {
    let stderr = "note   · vitreus.plm:97:21: scaena's services and their fields are scaena's own\n\
                  pages/settings_panel.plm:362:41: there is no event called 'victi_page'.\n \
                  362 |                 on press side_ky { emit victi_page(3) }\n                    ^\n\n1 error\n";
    assert_eq!(
        super::check_error(stderr),
        "pages/settings_panel.plm:362:41: there is no event called 'victi_page'."
    );
    assert_eq!(super::check_error("only a line\n"), "only a line");
    assert_eq!(super::check_error(""), "");
}

/// Revert means the look before the one in use was first applied: applying
/// a look over itself keeps it; with nothing kept, VictiDE's own.
#[test]
fn revert_goes_back_to_before_the_look_was_first_applied() {
    // victi, then vitreus, then vitreus again.
    let k = revert_after(None, None, "victi");
    assert_eq!(k, None);
    let k = revert_after(k.as_deref(), Some("victi"), "vitreus");
    assert_eq!(k.as_deref(), Some("victi"));
    let k = revert_after(k.as_deref(), Some("vitreus"), "vitreus");
    assert_eq!(
        k.as_deref(),
        Some("victi"),
        "a look over itself keeps what revert goes to"
    );
    assert_eq!(revert_target(Some("vitreus"), k.as_deref()).as_deref(), Some("victi"));
    // Classic over vitreus, then revert: vitreus; and back again.
    let k = revert_after(k.as_deref(), Some("vitreus"), "victi-classic");
    assert_eq!(
        revert_target(Some("victi-classic"), k.as_deref()).as_deref(),
        Some("vitreus")
    );
    // Nothing kept, or what is kept is the look in use (a state file of an
    // older release): VictiDE's own; already VictiDE's own: nothing.
    assert_eq!(revert_target(Some("vitreus"), None).as_deref(), Some("victi"));
    assert_eq!(
        revert_target(Some("vitreus"), Some("vitreus")).as_deref(),
        Some("victi")
    );
    assert_eq!(revert_target(Some("victi"), None), None);
    assert_eq!(revert_target(Some("victi"), Some("victi")), None);
    assert_eq!(revert_target(None, None).as_deref(), Some("victi"));
    // The first look of a session keeps what the last session remembered
    // (it is read from the state file then).
    assert_eq!(
        revert_after(Some("victi-classic"), None, "vitreus").as_deref(),
        Some("victi-classic")
    );
    assert_eq!(revert_after(Some("vitreus"), None, "vitreus"), None);
}

/// A system look as its package puts it: `version`, the programs it runs
/// and whether it changes VictiDE's settings.
fn system_look(root: &Path, version: &str, run: &[&str], settings: bool) -> Look {
    let d = root.join("usr/share/victi/looks/glass");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let run: Vec<String> = run.iter().map(|r| format!("\"{r}\"")).collect();
    fs::write(
        d.join("look.toml"),
        format!(
            "[look]\nid = \"glass\"\nname = \"Glass\"\nversion = \"{version}\"\nkind = \"shell\"\n[shell]\nentry = \"glass.plm\"\nrun = [{}]\nsettings = {settings}\n",
            run.join(", ")
        ),
    )
    .unwrap();
    fs::write(d.join("glass.plm"), format!("// {version}\n")).unwrap();
    Look::load(&d, look::Origin::System).unwrap()
}

/// The package replaces an approved system look: a build asking no more
/// is carried over (recorded by the person's session with where it came
/// from); one asking for an extra program, or newly for settings access, is
/// refused with a notice saying what was added; a downgrade is held to the
/// same rule.
#[test]
fn a_replaced_system_look_is_carried_or_refused_with_a_notice() {
    let t = tempfile::tempdir().unwrap();
    let v1 = system_look(t.path(), "1.0.0", &["hyprctl", "awww"], false);
    let f1 = look::scan::check_dir(v1.dir.as_ref().unwrap(), &v1.manifest).unwrap();
    let mut a = Approvals::default();
    a.record("glass", "1.0.0", &f1.hash, f1.asks.lines(), None);
    assert_eq!(gate(&v1, None, &a).unwrap().carry, None);

    // 1.1.0: other files, fewer programs: carried over, and recorded so.
    let v2 = system_look(t.path(), "1.1.0", &["hyprctl"], false);
    let g = gate(&v2, None, &a).unwrap();
    let c = g.carry.clone().expect("carried over");
    assert_eq!((c.from.as_str(), c.from_hash.as_str()), ("1.0.0", f1.hash.as_str()));
    let state = t.path().join("state/look-approvals.toml");
    a.carry(
        "glass",
        "1.1.0",
        g.hash.as_deref().unwrap(),
        c.lines,
        &c.from,
        &c.from_hash,
    );
    a.save(&state).unwrap();
    let a = Approvals::load(&state);
    assert_eq!(a.approval[0].carried_from.as_deref(), Some("1.0.0"));
    assert_eq!(a.approval[0].carried_hash.as_deref(), Some(f1.hash.as_str()));
    assert_eq!(gate(&v2, None, &a).unwrap().carry, None, "approved as it is now");

    // 1.2.0: an extra program: refused, told once, with what was added.
    let v3 = system_look(t.path(), "1.2.0", &["hyprctl", "jq"], false);
    let e = gate(&v3, None, &a).unwrap_err();
    assert_eq!(e.added, vec!["runs jq".to_owned()]);
    assert_eq!(e.allowed.as_deref(), Some("1.1.0"));
    let key = e.tell.clone().expect("told");
    assert!(
        e.why.contains("Glass 1.2.0 asks for more than 1.1.0") && e.why.contains("runs jq"),
        "{}",
        e.why
    );
    let mut s = State::default();
    assert!(s.first_telling(&key));
    assert!(!s.first_telling(&key), "told once");
    // Settings access newly asked: more too.
    let v4 = system_look(t.path(), "1.3.0", &["hyprctl"], true);
    let e = gate(&v4, None, &a).unwrap_err();
    assert_eq!(e.added, vec!["changes VictiDE's settings".to_owned()]);

    // A downgrade to 0.9.0 asking no more: carried; asking more: refused.
    let v0 = system_look(t.path(), "0.9.0", &["hyprctl"], false);
    assert_eq!(
        gate(&v0, None, &a).unwrap().carry.map(|c| c.from),
        Some("1.1.0".to_owned())
    );
    let v0 = system_look(t.path(), "0.9.0", &["hyprctl", "awww"], false);
    assert!(gate(&v0, None, &a).unwrap_err().tell.is_some());
}

/// An approval recorded by an older VictiDE (no `form`) cannot say whether
/// settings access was allowed: a new build asking for it is refused with a
/// notice, never carried.
#[test]
fn an_older_approval_is_not_carried_to_what_it_cannot_say() {
    let t = tempfile::tempdir().unwrap();
    let v1 = system_look(t.path(), "1.0.0", &["hyprctl"], true);
    let f1 = look::scan::check_dir(v1.dir.as_ref().unwrap(), &v1.manifest).unwrap();
    let mut lines = f1.asks.lines();
    lines.remove("settings");
    let state = t.path().join("look-approvals.toml");
    fs::write(
        &state,
        format!(
            "[[approval]]\nid = \"glass\"\nversion = \"1.0.0\"\nhash = \"{}\"\nasks = [{}]\nat = 1\n",
            f1.hash,
            lines.iter().map(|l| format!("\"{l}\"")).collect::<Vec<_>>().join(", ")
        ),
    )
    .unwrap();
    let a = Approvals::load(&state);
    assert!(gate(&v1, None, &a).is_ok(), "the same files stay approved");
    let v2 = system_look(t.path(), "1.1.0", &["hyprctl"], true);
    let e = gate(&v2, None, &a).unwrap_err();
    assert!(e.tell.is_some() && e.why.contains("older VictiDE"), "{}", e.why);
}

/// A look removed while it was in use (its package gone): at the next start
/// VictiDE's own shell, and the person told once; applied again, a later
/// removal is told again.
#[test]
fn a_look_that_is_gone_is_told_once() {
    let (key, words) = gone_notice("glass", "no look \"glass\" is installed");
    assert_eq!(key, "glass gone");
    assert!(words.contains("not installed any more") && words.contains("Settings, Appearance, Look"));
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("look-state.toml");
    let mut s = State::default();
    assert!(s.first_telling(&key));
    s.save(&p).unwrap();
    let mut s = State::load(&p);
    assert!(!s.first_telling(&key), "not at the next start again");
    s.applied("glass");
    assert!(s.first_telling(&key));
    // Another look's notices stay.
    s.told.push("glassy gone".into());
    s.applied("glass");
    assert_eq!(s.told, vec!["glassy gone".to_owned()]);
}

#[test]
fn a_looks_effects_go_to_limen_as_a_plan_of_their_own() {
    let m = Manifest::parse(
        "[look]\nid = \"a\"\nname = \"A\"\nversion = \"1.0.0\"\nkind = \"style\"\n[effects.close]\nshader = \"builtin:dissolve-close\"\n[effects.workspace]\nshader = \"builtin:glide\"\n",
    )
    .unwrap();
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("effects");
    let plan = victi_config::fx::look_plan(&m, Path::new("/looks/a"), None).unwrap();
    let file = write_plan_in(&root, &plan).unwrap();
    assert_eq!(
        victi_config::fx::Plan::parse(&std::fs::read_to_string(&file).unwrap()).unwrap(),
        plan
    );
    let want = effect_keys(&m, &file);
    assert_eq!(
        want["motion.workspace"].as_str(),
        Some("look"),
        "its switch drawn by its effect"
    );
    let (text, wrote) = limen_text(None, &want, &BTreeMap::new()).unwrap();
    let text = text.unwrap();
    assert!(
        text.contains(&format!("look_effects = \"{}\"", file.display())),
        "{text}"
    );
    assert_eq!(wrote.len(), 2);
    // Another plan (an option changed): a new file, the old one gone.
    let mut other = plan.clone();
    other.hooks.remove("close");
    let file2 = write_plan_in(&root, &other).unwrap();
    assert_ne!(file, file2);
    assert!(!file.exists() && file2.exists());
    // A look that says how it switches keeps its word.
    let said = Manifest::parse(
        "[look]\nid = \"a\"\nname = \"A\"\nversion = \"1.0.0\"\nkind = \"style\"\n[style.motion]\nworkspace = \"fade\"\n[effects.workspace]\nshader = \"builtin:glide\"\n",
    )
    .unwrap();
    assert!(!effect_keys(&said, &file2).contains_key("motion.workspace"));
    assert!(needs_shader_check(&m));
}

/// A derived look of Planum (docs/looks.md, §11), as the shell applies it:
/// its base's tree, its values over the base's, its clock put over the
/// extension point's file and the tree checked; then Planum updated with
/// the clock's point at another version: refused, saying so, with Planum
/// named to apply in its place.
#[test]
fn a_derived_look_is_applied_over_its_base_and_refused_when_the_base_moves_on() {
    let t = tempfile::tempdir().unwrap();
    let sys = t.path().join("looks");
    let planum = sys.join("victi-planum");
    crate::scenefile::copy_dir(&repo().join("looks/victi-planum"), &planum).unwrap();
    let mine = sys.join("planum-top");
    fs::create_dir_all(mine.join("components")).unwrap();
    fs::write(
        mine.join("look.toml"),
        "[look]\nid = \"planum-top\"\nname = \"Planum on top\"\nversion = \"1.0.0\"\nkind = \"derived\"\n\
         [base]\nid = \"victi-planum\"\nversion = \">=1.0.0, <2.0.0\"\n[base.options]\nposition = \"top\"\n\
         [style.tokens]\nradius_button = 2\n[arrangement]\nhidden = [\"peek\"]\n\
         [components.clock]\nversion = 1\nfile = \"components/clock.scn\"\n",
    )
    .unwrap();
    let clock = fs::read_to_string(planum.join("bar/ext/clock.scn")).unwrap().replace(
        "weight: weight_regular; family: font; color: ink; tabular: true",
        "weight: weight_strong; family: font; color: ink; tabular: true",
    );
    fs::write(mine.join("components/clock.scn"), &clock).unwrap();
    let own = Look::load(&mine, look::Origin::User).unwrap();
    // Its own files ask for its component alone: approved like any look's.
    let f = look::scan::check_dir(&mine, &own.manifest).unwrap();
    assert_eq!(
        f.asks.lines().into_iter().collect::<Vec<_>>(),
        vec!["component clock".to_owned()]
    );
    let find = |id: &str| Look::load(&sys.join(id), look::Origin::System);
    let (merged, d) = look::derived::resolve(&own, &find).unwrap();
    let run = t.path().join("run");
    let dir = look::derived::compose(&own, &merged, &d, &run).unwrap();
    let eff = Look {
        manifest: Manifest::parse(&merged).unwrap(),
        dir: Some(dir),
        origin: look::Origin::User,
        derived: Some(Box::new(d)),
    };
    assert_eq!(eff.manifest.look.id, "planum-top");
    assert_eq!(eff.manifest.options["position"].default.as_str(), Some("top"));
    let d = eff.derived.as_ref().unwrap();
    assert_eq!(d.arrangement.hidden, vec!["peek".to_owned()]);
    let table = crate::places::table_for(&repo(), &eff, &victi_config::BarConfig::default()).unwrap();
    look::derived::check_components("Planum on top", d, &table).unwrap();
    let tree = t.path().join("tree");
    prepare_tree(&repo(), &tree, &eff).unwrap();
    put_components(&tree, d, &table).unwrap();
    assert_eq!(
        fs::read_to_string(tree.join("bar/ext/clock.scn")).unwrap(),
        clock,
        "its clock in the tree"
    );
    assert!(tree.join("bar/parts/right.scn").is_file(), "Planum's own panel");
    let tokens = fs::read_to_string(tree.join("lib/tokens.scn")).unwrap();
    assert!(tokens.contains("let radius_button = 2"), "its token over Planum's");
    assert_eq!(
        fs::read_to_string(planum.join("bar/ext/clock.scn")).unwrap(),
        fs::read_to_string(repo().join("looks/victi-planum/bar/ext/clock.scn")).unwrap(),
        "the base is never written"
    );
    if let Some(scaena) = std::env::var_os("SCAENA") {
        check_tree(&scaena, &tree).unwrap();
    }

    // Planum moves on: its clock's point is version 2 now.
    let places = fs::read_to_string(planum.join("places.toml")).unwrap();
    let at = places.find("[[extension]]\nid = \"clock\"").unwrap();
    let bumped = format!(
        "{}{}",
        &places[..at],
        places[at..].replacen("version = 1", "version = 2", 1)
    );
    fs::write(planum.join("places.toml"), bumped).unwrap();
    let (merged, d) = look::derived::resolve(&own, &find).unwrap();
    let dir = look::derived::compose(&own, &merged, &d, &run).unwrap();
    let eff = Look {
        manifest: Manifest::parse(&merged).unwrap(),
        dir: Some(dir),
        origin: look::Origin::User,
        derived: Some(Box::new(d)),
    };
    let table = crate::places::table_for(&repo(), &eff, &victi_config::BarConfig::default()).unwrap();
    let e = look::derived::check_components("Planum on top", eff.derived.as_ref().unwrap(), &table).unwrap_err();
    assert!(
        e.contains("version 1") && e.contains("version 2") && e.contains("Planum 1.0.0"),
        "{e}"
    );
    assert_eq!(
        eff.derived.as_ref().unwrap().base().0,
        "victi-planum",
        "the base, applied in its place"
    );

    // Planum 2: outside its range, the base named to apply instead.
    let text =
        fs::read_to_string(planum.join("look.toml"))
            .unwrap()
            .replacen("version = \"1.0.0\"", "version = \"2.0.0\"", 1);
    fs::write(planum.join("look.toml"), text).unwrap();
    let r = look::derived::resolve(&own, &find).unwrap_err();
    assert_eq!(r.base.as_deref(), Some("victi-planum"));
    assert!(r.why.contains("2.0.0 is installed"), "{}", r.why);
}
