//! Looks (victi-session's docs/looks.md, §3): the look victi.toml names,
//! checked whole before anything changes, its tree of scenes prepared, and
//! the trial after it is applied that turns it back if a part does not
//! come up.
//!
//! What is pure is here (the tree, the checks, the verdict of a trial, the
//! limen keys, the state file); `shell.rs` holds the running state.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use victi_config::look::approvals::{Approvals, Standing};
use victi_config::look::manifest::Manifest;
use victi_config::look::{self, Look, Version};

/// How long every part of a new look has to come up.
pub fn trial_window() -> Duration {
    std::env::var("VICTI_LOOK_TRIAL")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| *s > 0.0)
        .map(Duration::from_secs_f64)
        .unwrap_or(Duration::from_secs(20))
}

/// Exits during a trial (three times its window: a minute by default)
/// that make a part "failing".
pub const TRIAL_RESTARTS: u32 = 3;

/// The folders of the shell's scenes a look's tree holds (the rest of a
/// checkout — Rust sources, tests, pictures — is not copied).
const NOT_SCENES_TOP: [&str; 6] = ["supervisor", "tests", "docs", "looks", "wallpapers", "examples"];
/// …and at any depth: build output, Rust sources, PAM's files.
const NOT_SCENES: [&str; 3] = ["target", "src", "pam.d"];

/// The file the shell runs for each part a look may replace.
pub fn part_scene(name: &str) -> Option<&'static str> {
    Some(match name {
        "bar" => "bar/bar.scn",
        "dock" => "dock/dock.scn",
        "launcher" => "launcher/launcher.scn",
        "notifications" => "notifications/notifications.scn",
        "osd" => "osd/osd.scn",
        "session" => "session/session.scn",
        "widgets" => "widgets/widgets.scn",
        "player" => "player/player.scn",
        "wallpaper" => "wallpaper/wallpaper.scn",
        "clipboard" => "clipboard/clipboard.scn",
        "screenshot" => "screenshot/screenshot.scn",
        _ => return None,
    })
}

/// A look applied, or being tried.
#[derive(Debug, Clone)]
pub struct Applied {
    pub look: Look,
    /// The root of the scenes the shell runs: the installed ones for a
    /// plain look, else a prepared copy.
    pub tree: PathBuf,
    /// Its content hash (`None` for the built-in default).
    pub hash: Option<String>,
    /// The gap the bar's islands keep from the edge (its room is the
    /// islands and a gap either side).
    pub gap: u32,
    /// For a shell look: what to run instead of the shell's parts.
    pub shell: Option<ShellRun>,
}

impl Applied {
    pub fn id(&self) -> &str {
        self.look.id()
    }
}

/// What a shell look runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellRun {
    pub entry: PathBuf,
    pub per_output: bool,
    pub satellites: Vec<PathBuf>,
    pub autostart: Vec<Vec<OsString>>,
    /// The environment of its processes: `scaena compat-env`'s, with the
    /// look's `bin/` first on PATH.
    pub env: Vec<(OsString, OsString)>,
    /// VictiDE parts that stay.
    pub keep: Vec<String>,
    /// `VICTI_LOOK_TOKEN` of its processes ([`sweep`]).
    pub token: String,
    /// The compat folder's `pleamar` (a link to scaena), found on the compat
    /// PATH (never in the look's `bin/`): its scenes run by that name, as
    /// the shell's own keepers and restarts look for them
    /// (`pgrep -f "pleamar --scene FILE"`). None: `scaena --compat pleamar`.
    pub pleamar: Option<PathBuf>,
    /// `[shell.msg]`: an order's words, and the command that answers it.
    pub msg: Vec<(String, Vec<OsString>)>,
    /// `[shell] wallpaper`: the command that shows a picture (its path
    /// added); empty: none.
    pub wallpaper: Vec<OsString>,
}

impl ShellRun {
    /// The command that answers `victi-shell msg WORDS` in the look's
    /// place, if it says one (the words as written, spaces folded).
    pub fn answers(&self, words: &[&str]) -> Option<&[OsString]> {
        let said = words.join(" ");
        self.msg.iter().find(|(k, _)| *k == said).map(|(_, c)| c.as_slice())
    }
}

/// The never-replaceable parts and those a shell look keeps run; the rest
/// of the shell's do not.
pub fn shell_keeps(run: &ShellRun, part: &str) -> bool {
    matches!(part, "polkit" | "netagent") || run.keep.iter().any(|k| k == part)
}

/// What [`gate`] let through: the look's content hash (none for VictiDE's
/// own), and an approval to carry over when its files changed but ask for
/// no more than the approved ones (docs/looks.md, §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gated {
    pub hash: Option<String>,
    pub carry: Option<Carry>,
}

/// An approval carried over to the look as it is now: recorded by the
/// person's own session, in their own approvals file, with the version
/// and hash it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carry {
    pub from: String,
    pub from_hash: String,
    pub lines: std::collections::BTreeSet<String>,
}

/// Why [`gate`] refused a look. `tell`: the person is told once on screen
/// (keyed by this): a look they approved whose files now ask for more, or
/// cannot be compared with what they approved. `added` is what it asks
/// beyond that approval (in words), `allowed` the version they approved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refused {
    pub why: String,
    pub tell: Option<String>,
    pub added: Vec<String>,
    pub allowed: Option<String>,
}

impl From<String> for Refused {
    fn from(why: String) -> Refused {
        Refused {
            why,
            ..Refused::default()
        }
    }
}

/// Everything checked before a look may be applied: its requirements, its
/// kind's rules, its approval (the rule of [`Approvals::standing`], as the
/// tool and Settings apply it). `scaena_level` is the running scaena's.
pub fn gate(l: &Look, scaena_level: Option<look::Level>, approvals: &Approvals) -> Result<Gated, Refused> {
    let m = &l.manifest;
    if let Some(why) = m.unmet(Version::victide(), scaena_level) {
        return Err(format!("{} {why}", m.look.name).into());
    }
    let Some(dir) = &l.dir else {
        return Ok(Gated {
            hash: None,
            carry: None,
        });
    };
    // A look this VictiDE's checks refuse as it is installed (made for an
    // older one): said so, with what helps. Its approval is kept: it is
    // of the look's files, which did not change.
    let found = look::scan::check_dir(dir, m).map_err(|e| {
        format!(
            "{} {} as installed does not pass this VictiDE's checks ({e}): it needs a newer {} package",
            m.look.name, m.look.version, m.look.name
        )
    })?;
    let mut carry = None;
    if m.needs_approval() {
        let lines = found.asks.lines();
        let standing = approvals.standing(m.look.id.as_str(), &m.look.version, &found.hash, &lines);
        match &standing {
            Standing::Approved => {}
            Standing::CarriedOver { from, from_hash } => {
                carry = Some(Carry {
                    from: from.clone(),
                    from_hash: from_hash.clone(),
                    lines,
                });
            }
            Standing::Ask { .. } => {
                return Err(format!(
                    "{} runs logic and is not approved: allow what it asks in Settings, Appearance, Look (or victi-look approve {})",
                    m.look.name, m.look.id
                )
                .into());
            }
            Standing::More { from, added, .. } => {
                return Err(Refused {
                    why: look::approvals::refusal(&m.look.name, &m.look.version, &standing).unwrap_or_default(),
                    tell: Some(format!("{} {}", m.look.id, found.hash)),
                    added: added.iter().map(|l| look::scan::describe_line(l)).collect(),
                    allowed: Some(from.clone()),
                });
            }
            Standing::Unknown { from, .. } => {
                return Err(Refused {
                    why: look::approvals::refusal(&m.look.name, &m.look.version, &standing).unwrap_or_default(),
                    tell: Some(format!("{} {}", m.look.id, found.hash)),
                    added: Vec::new(),
                    allowed: Some(from.clone()),
                });
            }
        }
    }
    Ok(Gated {
        hash: Some(found.hash),
        carry,
    })
}

/// Whether a look needs `victi-look check` (its shaders, checked with naga).
pub fn needs_shader_check(m: &Manifest) -> bool {
    !m.style.motion.shaders().is_empty() || !m.style.material_files.is_empty() || !m.effects.is_empty()
}

/// The limen.toml keys of a look's effects, its plan written to `plan`:
/// the plan's path, and a switch of workspace drawn by the look's effect
/// when it has one for it and does not say otherwise (`[style.motion]
/// workspace`).
pub fn effect_keys(m: &Manifest, plan: &Path) -> BTreeMap<String, toml_edit::Value> {
    let mut out = BTreeMap::new();
    out.insert(
        "motion.look_effects".to_owned(),
        plan.to_string_lossy().into_owned().into(),
    );
    if m.effects.contains_key("workspace") && m.style.motion.workspace.is_none() {
        out.insert("motion.workspace".to_owned(), "look".into());
    }
    out
}

/// A look's plan with the effects of the enabled plugins that have the
/// `window_effects` permission and approved files (for hooks the look
/// leaves).
pub fn with_plugin_effects(
    plan: Option<victi_config::fx::Plan>,
    cfg: Option<&victi_config::PluginsConfig>,
) -> Option<victi_config::fx::Plan> {
    use victi_config::plugin::{self, Readiness};
    let Some(cfg) = cfg.filter(|c| !c.enabled.is_empty()) else {
        return plan;
    };
    let approvals = plugin::approvals();
    let found: Vec<_> = cfg
        .enabled
        .iter()
        .filter_map(|id| plugin::find(id).ok())
        .filter(|p| p.manifest.permissions.window_effects && !p.manifest.effects.is_empty())
        .filter(|p| matches!(plugin::readiness(p, &approvals), Readiness::Runs { .. }))
        .collect();
    let values: Vec<_> = found
        .iter()
        .map(|p| victi_config::options::values(&p.manifest.options, cfg.options.get(p.id())).0)
        .collect();
    let given: Vec<_> = found
        .iter()
        .zip(values)
        .map(|(p, v)| (p.id().to_owned(), &p.manifest.effects, p.dir.as_path(), v))
        .collect();
    victi_config::fx::with_plugins(plan, &given)
}

/// The folder of the effects' plans: `$XDG_STATE_HOME/victi/effects`.
pub fn plans_root() -> Option<PathBuf> {
    look::approvals::state_dir().map(|d| d.join("effects"))
}

/// Writes a look's effects' plan where limen reads it (its file named by
/// its content, so a changed plan is a new file), and takes out the older
/// ones. Returns its path.
pub fn write_plan(plan: &victi_config::fx::Plan) -> Result<PathBuf, String> {
    write_plan_in(&plans_root().ok_or("no state folder")?, plan)
}

/// [`write_plan`] into `root`.
pub fn write_plan_in(root: &Path, plan: &victi_config::fx::Plan) -> Result<PathBuf, String> {
    let path = root.join(plan.file_name());
    if !path.exists() {
        write_file(&path, &plan.to_text())?;
    }
    if let Ok(entries) = fs::read_dir(root) {
        for e in entries.flatten() {
            let p = e.path();
            if p != path && p.extension().is_some_and(|x| x == "toml") {
                let _ = fs::remove_file(p);
            }
        }
    }
    Ok(path)
}

/// `victi-look check DIR`: the shaders as limen would check them.
pub fn shader_check(victi_look: &OsString, dir: &Path) -> Result<(), String> {
    let out = std::process::Command::new(victi_look)
        .args(["check", "--json"])
        .arg(dir)
        .output()
        .map_err(|e| format!("cannot run victi-look to check the look's shaders: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let e = String::from_utf8_lossy(&out.stderr);
        Err(e.trim().trim_start_matches("victi-look: ").to_owned())
    }
}

/// Copies what holds scenes of `from` to `to`.
fn copy_scenes(from: &Path, to: &Path, depth: usize) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let kind = entry.file_type()?;
        let target = to.join(&name);
        if kind.is_dir() {
            let skip =
                NOT_SCENES.iter().any(|n| name == *n) || (depth == 0 && NOT_SCENES_TOP.iter().any(|n| name == *n));
            if skip || name.to_string_lossy().starts_with('.') {
                continue;
            }
            copy_scenes(&entry.path(), &target, depth + 1)?;
        } else if (kind.is_file() || kind.is_symlink()) && depth > 0 {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Prepares the look's tree at `dest` from the shell's scenes at `base`:
/// a copy, the style written into `lib/`, the icon font, the parts.
pub fn prepare_tree(base: &Path, dest: &Path, l: &Look) -> Result<(), String> {
    let _ = fs::remove_dir_all(dest);
    copy_scenes(base, dest, 0).map_err(|e| format!("copying the scenes: {e}"))?;
    let m = &l.manifest;
    look::style::apply_to_tree(dest, &m.style)?;
    let Some(dir) = &l.dir else { return Ok(()) };
    if let Some(font) = &m.style.fonts.icons {
        fs::copy(dir.join(font), dest.join("lib/fonts/Phosphor-Light.ttf")).map_err(|e| format!("{font}: {e}"))?;
    }
    for (name, part) in &m.parts {
        let want = part_scene(name).ok_or_else(|| format!("parts.{name}: not a part"))?;
        let folder = Path::new(want).parent().expect("a folder");
        let src_dir = Path::new(&part.scene)
            .parent()
            .map(|p| dir.join(p))
            .unwrap_or_else(|| dir.clone());
        let to = dest.join(folder);
        let _ = fs::remove_dir_all(&to);
        crate::scenefile::copy_dir(&src_dir, &to).map_err(|e| format!("parts.{name}: {e}"))?;
        let file = Path::new(&part.scene).file_name().expect("a file");
        if file != Path::new(want).file_name().expect("a file") {
            return Err(format!(
                "parts.{name}: its scene must be named {}",
                Path::new(want).file_name().unwrap().to_string_lossy()
            ));
        }
    }
    Ok(())
}

/// A derived look's components put into its tree (docs/looks.md, §11):
/// each over its extension point's file (`table`, the places in effect),
/// which must be there. The versions are checked before
/// (`look::derived::check_components`); the tree's check follows.
pub fn put_components(
    tree: &Path,
    d: &look::derived::Derived,
    table: &victi_config::arrange::Table,
) -> Result<(), String> {
    for (point, (_, src)) in &d.components {
        let x = table
            .extension(point)
            .ok_or_else(|| format!("{} has no extension point \"{point}\"", d.root().0))?;
        let to = tree.join(&x.file);
        if !to.is_file() {
            return Err(format!("extension point {point}: {} is not in the look's tree", x.file));
        }
        fs::copy(src, &to).map_err(|e| format!("components.{point}: {e}"))?;
    }
    Ok(())
}

/// Every scene file of a tree (a `.scn` or `.plm` with a `scene NAME` at
/// its top level), in path order.
pub fn scenes_in(tree: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![tree.to_owned()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "scn" || x == "plm")
                && fs::read_to_string(&p).is_ok_and(|t| t.lines().any(|l| l.starts_with("scene ")))
            {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// `scaena --check` of every scene of the tree; the first failure, named.
pub fn check_tree(scaena: &OsString, tree: &Path) -> Result<usize, String> {
    let scenes = scenes_in(tree);
    for s in &scenes {
        let out = std::process::Command::new(scaena)
            .arg("--check")
            .arg(s)
            .output()
            .map_err(|e| format!("cannot run scaena to check the look: {e}"))?;
        if !out.status.success() {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stderr),
                String::from_utf8_lossy(&out.stdout)
            );
            let first = text
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_owned();
            let rel = s.strip_prefix(tree).unwrap_or(s);
            return Err(format!("{}: {first}", rel.display()));
        }
    }
    Ok(scenes.len())
}

/// The running scaena's language level.
pub fn scaena_level(scaena: &OsString) -> Option<look::Level> {
    let out = std::process::Command::new(scaena).arg("--version").output().ok()?;
    look::Level::from_version_line(&String::from_utf8_lossy(&out.stdout))
}

/// What `scaena --check` said was wrong: its first error, not the notes
/// before it (a look with an undeclared event was refused with a note on
/// scaena's own services as the reason); the first
/// line when nothing looks like an error.
pub fn check_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines
        .iter()
        .find(|l| {
            let t = l.trim_start();
            !t.starts_with("note")
                && !t.starts_with('|')
                && !t.starts_with('^')
                && !t.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .or(lines.first())
        .map(|l| l.trim().to_owned())
        .unwrap_or_default()
}

/// `scaena compat-env`'s lines (`NAME='value'; export NAME`) as pairs.
pub fn parse_compat_env(text: &str) -> Vec<(OsString, OsString)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            continue;
        }
        let value = rest.split("; export").next().unwrap_or(rest).trim();
        let value = value
            .strip_prefix('\'')
            .and_then(|v| v.strip_suffix('\''))
            .unwrap_or(value);
        out.push((name.into(), value.replace("'\\''", "'").into()));
    }
    out
}

/// The variable naming the folder a shell look runs from (its run copy).
pub const LOOK_DIR_VAR: &str = "VICTI_LOOK_DIR";
/// The variable every process of a shell look carries, its value the
/// apply's own: what is found with it once the look is gone is stopped.
pub const LOOK_TOKEN_VAR: &str = "VICTI_LOOK_TOKEN";
/// The file of a run copy that says which content it was copied from.
const RUN_MARK: &str = ".victi-look-hash";

/// Where a shell look runs from: a copy of its folder the shell may write
/// in (`$XDG_STATE_HOME/victi/look-run/ID/`). A shell written for
/// upstream pleamar edits its own tree as it runs (Vitreus rewrites its
/// `palette.plm`, `wm-palette.plm` and the `screens:` line of its scene),
/// and the installed folder must stay as it was approved: its content hash
/// is what the approval is for. The copy is kept while the look's content
/// is the same (so those edits last from one session to the next) and
/// made again when it changes.
pub fn run_copy(dir: &Path, id: &str, hash: &str, root: &Path) -> Result<PathBuf, String> {
    let to = root.join(id);
    let mark = to.join(RUN_MARK);
    if fs::read_to_string(&mark).is_ok_and(|h| h.trim() == hash) {
        return Ok(to);
    }
    let _ = fs::remove_dir_all(&to);
    copy_tree(dir, &to).map_err(|e| format!("the look's run copy {}: {e}", to.display()))?;
    fs::write(&mark, format!("{hash}\n")).map_err(|e| format!("{}: {e}", mark.display()))?;
    Ok(to)
}

/// The run copies' folder: `$XDG_STATE_HOME/victi/look-run`.
pub fn run_root() -> Option<PathBuf> {
    look::approvals::state_dir().map(|d| d.join("look-run"))
}

/// Copies a look's folder: folders and regular files (their mode kept);
/// a look holds nothing else.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// A token for one apply of a shell look.
pub fn new_token(generation: u32) -> String {
    format!("{}-{generation}", std::process::id())
}

/// The processes of this user (not this one) whose environment says
/// `VICTI_LOOK_TOKEN=token`: what a shell look started, however it was
/// started (through `hyprctl dispatch exec`, `setsid`, its keepers).
pub fn processes_of(token: &str) -> Vec<i32> {
    let want = format!("{LOOK_TOKEN_VAR}={token}");
    let me = std::process::id() as i32;
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else { return out };
    for e in rd.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        if pid == me {
            continue;
        }
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(e.path()).map(|m| m.uid()).ok() != Some(uid) {
            continue;
        }
        let Ok(env) = fs::read(e.path().join("environ")) else {
            continue;
        };
        if env.split(|b| *b == 0).any(|v| v == want.as_bytes()) {
            out.push(pid);
        }
    }
    out.sort_unstable();
    out
}

/// Ends what a shell look left running: TERM, then KILL for what is still
/// there after `grace`. Returns how many there were.
pub fn sweep(token: &str, grace: Duration) -> usize {
    let found = processes_of(token);
    for pid in &found {
        // SAFETY: kill with a pid read from /proc and a valid signal.
        unsafe { libc::kill(*pid, libc::SIGTERM) };
    }
    let until = std::time::Instant::now() + grace;
    while std::time::Instant::now() < until && !processes_of(token).is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    for pid in processes_of(token) {
        // SAFETY: as above.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    found.len()
}

/// What a shell look runs, from its manifest and `scaena compat-env`: its
/// scenes and its `bin/` from `run` (its run copy, [`run_copy`], made from
/// the approved folder just before: the shell's programs find their scenes
/// beside them, as they expect), every process tagged with `token`.
pub fn shell_run(run: &Path, token: &str, m: &Manifest, compat_env: &[(OsString, OsString)]) -> Option<ShellRun> {
    let sh = m.shell.as_ref()?;
    let bin = run.join("bin");
    let mut env: Vec<(OsString, OsString)> = compat_env.to_vec();
    env.retain(|(k, _)| k != LOOK_DIR_VAR && k != LOOK_TOKEN_VAR);
    env.push((LOOK_DIR_VAR.into(), run.as_os_str().to_owned()));
    env.push((LOOK_TOKEN_VAR.into(), token.into()));
    let path = env
        .iter()
        .find(|(k, _)| k == "PATH")
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin".into()));
    let pleamar = std::env::split_paths(&path)
        .map(|d| d.join("pleamar"))
        .find(|p| p.is_absolute() && p.is_file());
    let mut new_path = bin.clone().into_os_string();
    new_path.push(":");
    new_path.push(&path);
    env.retain(|(k, _)| k != "PATH");
    env.push(("PATH".into(), new_path.clone()));
    let command = |cmd: &Vec<String>| -> Vec<OsString> {
        cmd.iter()
            .enumerate()
            .map(|(i, w)| {
                if i == 0 && w.starts_with("bin/") {
                    run.join(w).into_os_string()
                } else {
                    w.into()
                }
            })
            .collect()
    };
    // A program of the system's it starts with itself that is not
    // installed here is left out (said once): the look comes up without it
    // (`[shell.optional]` says what stops working; `victi-look info` lists
    // them). Its own (`bin/...`) are part of it and always kept.
    let dirs: Vec<PathBuf> = std::env::split_paths(&new_path).collect();
    let autostart = sh
        .autostart
        .iter()
        .map(command)
        .filter(|cmd: &Vec<OsString>| {
            let Some(prog) = cmd.first() else { return false };
            let own = prog.to_string_lossy().contains('/');
            let found = own || look::program_found(&prog.to_string_lossy(), &dirs);
            if !found {
                let name = prog.to_string_lossy();
                let what = sh
                    .optional
                    .get(name.as_ref())
                    .map_or(String::new(), |w| format!(": {w}"));
                eprintln!(
                    "victi-shell: look {}: {name} is not installed: not started{what}",
                    m.look.id
                );
            }
            found
        })
        .collect();
    let msg = sh
        .msg
        .iter()
        .map(|(k, c)| (k.split_whitespace().collect::<Vec<_>>().join(" "), command(c)))
        .collect();
    Some(ShellRun {
        entry: run.join(&sh.entry),
        per_output: sh.per_output,
        satellites: sh.satellites.iter().map(|s| run.join(s)).collect(),
        autostart,
        env,
        keep: sh.keep.clone(),
        token: token.to_owned(),
        pleamar,
        msg,
        wallpaper: if sh.wallpaper.is_empty() {
            Vec::new()
        } else {
            command(&sh.wallpaper)
        },
    })
}

/// Sets `screens: each max N` on the top surface of a scene written for
/// upstream pleamar (the first line that starts with `    surface {` and
/// says `screens: each max`) to `n` copies (`[shell] fit_screens`). Returns
/// whether the file changed; a scene without such a line is left alone.
pub fn fit_screens(scene: &Path, n: u32) -> Result<bool, String> {
    let text = fs::read_to_string(scene).map_err(|e| format!("{}: {e}", scene.display()))?;
    let mut out = String::with_capacity(text.len());
    let mut done = false;
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        if !done
            && line.starts_with("    surface {")
            && let Some(at) = line.find("screens: each max ")
        {
            done = true;
            let start = at + "screens: each max ".len();
            let digits = line[start..].bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && line[start..start + digits] != n.to_string() {
                out.push_str(&line[..start]);
                out.push_str(&n.to_string());
                out.push_str(&line[start + digits..]);
                changed = true;
                continue;
            }
        }
        out.push_str(line);
    }
    if changed {
        write_file(scene, &out)?;
    }
    Ok(changed)
}

/// The bar's gap from the edge a look sets (`island_gap`), or the shell's 8.
pub fn gap_of(m: &Manifest) -> u32 {
    m.style
        .tokens
        .get("island_gap")
        .and_then(|v| v.as_integer().or_else(|| v.as_float().map(|f| f.round() as i64)))
        .and_then(|g| u32::try_from(g).ok())
        .filter(|g| *g <= 64)
        .unwrap_or(8)
}

// ── the trial ───────────────────────────────────────────────────────

/// What a part of the new look is doing, as its host or process says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartState {
    Running {
        restarts: u32,
    },
    /// Stopped, to be started again after a pause (`waiting 400ms restarts 2 …`).
    Restarting {
        restarts: u32,
    },
    Waiting,
    GivenUp,
}

impl PartState {
    /// How often its host or the supervisor has started it again so far.
    pub fn restarts(&self) -> Option<u32> {
        match self {
            PartState::Running { restarts } | PartState::Restarting { restarts } => Some(*restarts),
            _ => None,
        }
    }
}

/// Reads a host's `list` line of a scene (`running gen 2 up 1.0s restarts 1 …`).
pub fn part_state(line: Option<&str>) -> PartState {
    let Some(line) = line else { return PartState::Waiting };
    let mut words = line.split_whitespace();
    match words.next() {
        Some(state @ ("running" | "waiting")) => {
            let w: Vec<&str> = line.split_whitespace().collect();
            let restarts = w
                .iter()
                .position(|x| *x == "restarts")
                .and_then(|i| w.get(i + 1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            if state == "running" {
                PartState::Running { restarts }
            } else {
                PartState::Restarting { restarts }
            }
        }
        Some("given-up") => PartState::GivenUp,
        _ => PartState::Waiting,
    }
}

/// The trial's verdict on the parts after `elapsed`: `Some(why)` turns the
/// look back. `restarts` are counted since the look was applied.
pub fn verdict(parts: &[(String, PartState, u32)], elapsed: Duration, window: Duration) -> Option<String> {
    for (part, state, since) in parts {
        match state {
            PartState::GivenUp => return Some(format!("the {part} failed to start")),
            PartState::Running { restarts } | PartState::Restarting { restarts }
                if restarts.saturating_sub(*since) >= TRIAL_RESTARTS =>
            {
                return Some(format!("the {part} kept stopping"));
            }
            // Stopped since the look came and not back once the window is over.
            PartState::Restarting { restarts } if elapsed >= window && *restarts > *since => {
                return Some(format!("the {part} kept stopping"));
            }
            PartState::Restarting { .. } | PartState::Waiting if elapsed >= window => {
                return Some(format!("the {part} did not start within {} seconds", window.as_secs()));
            }
            _ => {}
        }
    }
    None
}

// ── what revert goes back to ───────────────────────────────────────

/// The look `revert` goes back to once `new` is applied over `old`, `kept`
/// being what it went back to before: the look before `new` was first
/// applied. Applying a look over itself (again, or a newer version) keeps
/// it, so that revert never means the look in use.
pub fn revert_after(kept: Option<&str>, old: Option<&str>, new: &str) -> Option<String> {
    match old {
        Some(o) if o != new => Some(o.to_owned()),
        _ => kept.filter(|k| *k != new).map(str::to_owned),
    }
}

/// What `look revert` applies with `current` in use and `kept` remembered:
/// the look kept, or VictiDE's own when none is (or the one kept is the
/// one in use); `None` when that is the look in use already.
pub fn revert_target(current: Option<&str>, kept: Option<&str>) -> Option<String> {
    let target = kept.filter(|k| Some(*k) != current).unwrap_or(look::DEFAULT_ID);
    (Some(target) != current).then(|| target.to_owned())
}

// ── the state kept between sessions ─────────────────────────────────

/// `$XDG_STATE_HOME/victi/look-state.toml`: the previous look, looks that
/// were turned back, and the limen.toml values a look wrote.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct State {
    pub previous: Option<String>,
    pub failed: Vec<Failed>,
    /// Key path in limen.toml → the value the look wrote there (as TOML).
    pub limen: BTreeMap<String, String>,
    /// What the person was told on screen once, so that it is not told at
    /// every start: `ID HASH` for a look whose files ask for more than they
    /// approved, `ID gone` for a look that is no longer installed.
    pub told: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Failed {
    pub id: String,
    pub version: String,
    pub hash: String,
    pub reason: String,
}

/// What the person is told when victi.toml names a look that is not
/// installed (any more): its key in [`State::told`] and the words.
pub fn gone_notice(id: &str, why: &str) -> (String, String) {
    (
        format!("{id} gone"),
        format!(
            "The look \"{id}\" is not installed any more ({why}). VictiDE's own shell is in use; choose a look in Settings, Appearance, Look"
        ),
    )
}

impl State {
    /// Whether `key` is told now: not when it was told before. Recorded.
    pub fn first_telling(&mut self, key: &str) -> bool {
        if self.told.iter().any(|k| k == key) {
            return false;
        }
        self.told.push(key.to_owned());
        true
    }

    /// A look applied: what was told about it is told again if it happens again.
    pub fn applied(&mut self, id: &str) {
        let mine = format!("{id} ");
        self.told.retain(|k| !k.starts_with(&mine));
    }

    pub fn path() -> Option<PathBuf> {
        look::approvals::state_dir().map(|d| d.join("look-state.toml"))
    }

    pub fn load(path: &Path) -> State {
        fs::read_to_string(path)
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        use std::os::unix::fs::DirBuilderExt;
        let dir = path.parent().ok_or("no folder")?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| e.to_string())?;
        let tmp = dir.join(format!(".look-state.{}", std::process::id()));
        fs::write(&tmp, toml::to_string(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Whether this very look (id, version, hash) was turned back.
    pub fn failed_reason(&self, id: &str, version: &str, hash: &str) -> Option<&str> {
        self.failed
            .iter()
            .find(|f| f.id == id && f.version == version && f.hash == hash)
            .map(|f| f.reason.as_str())
    }
}

// ── limen's [motion] ────────────────────────────────────────────────

/// The limen.toml keys a look sets, as TOML values (shader paths absolute,
/// inside the look's folder).
pub fn limen_keys(m: &Manifest, dir: Option<&Path>) -> BTreeMap<String, toml_edit::Value> {
    let mut out = BTreeMap::new();
    let mo = &m.style.motion;
    if let Some(k) = mo.spring_stiffness {
        out.insert("motion.spring_stiffness".into(), k.into());
    }
    if let Some(d) = mo.damping_ratio {
        out.insert("motion.damping_ratio".into(), d.into());
    }
    if let Some(w) = mo.workspace {
        out.insert("motion.workspace".into(), w.name().into());
    }
    if let Some(dir) = dir {
        for (kind, p) in mo.shaders() {
            out.insert(
                format!("motion.shaders.{kind}"),
                dir.join(p).to_string_lossy().into_owned().into(),
            );
        }
    }
    if let Some(d) = mo.open_duration {
        out.insert("motion.shaders.open_duration".into(), i64::from(d).into());
    }
    if let Some(d) = mo.close_duration {
        out.insert("motion.shaders.close_duration".into(), i64::from(d).into());
    }
    out
}

fn get_path<'a>(doc: &'a toml_edit::DocumentMut, key: &str) -> Option<&'a toml_edit::Item> {
    let mut item = doc.as_item();
    for p in key.split('.') {
        item = item.get(p)?;
    }
    Some(item)
}

/// The schema's own value of a limen key (a value equal to it counts as
/// not set by the person).
fn limen_default(key: &str) -> Option<String> {
    let d = victi_config::LimenConfig::default();
    Some(match key {
        "motion.spring_stiffness" => toml_edit::Value::from(d.motion.spring_stiffness).to_string(),
        "motion.damping_ratio" => toml_edit::Value::from(d.motion.damping_ratio).to_string(),
        "motion.workspace" => toml_edit::Value::from(d.motion.workspace.name()).to_string(),
        "motion.shaders.open_duration" => toml_edit::Value::from(i64::from(d.motion.shaders.open_duration)).to_string(),
        "motion.shaders.close_duration" => {
            toml_edit::Value::from(i64::from(d.motion.shaders.close_duration)).to_string()
        }
        _ => return None,
    })
}

fn norm(v: &str) -> String {
    v.trim().to_owned()
}

/// limen.toml's text with the look's keys: a key the look wrote before and
/// that still holds that value is the look's (taken out, or replaced); a
/// key the person set (any other value; a number other than the schema's)
/// is theirs and stays. Returns the new text (or `None`: nothing to
/// change) and the keys now written by the look.
pub fn limen_text(
    text: Option<&str>,
    want: &BTreeMap<String, toml_edit::Value>,
    wrote: &BTreeMap<String, String>,
) -> Result<(Option<String>, BTreeMap<String, String>), String> {
    let base = text.unwrap_or("");
    let mut doc: toml_edit::DocumentMut = base.parse().map_err(|e| format!("limen.toml: {e}"))?;
    let mut changed = false;
    let mut now = BTreeMap::new();
    // Take out what the look wrote and the person left as it was.
    for (key, value) in wrote {
        if get_path(&doc, key)
            .and_then(|i| i.as_value())
            .map(|v| norm(&v.to_string()))
            == Some(norm(value))
        {
            remove_path(&mut doc, key);
            changed = true;
        }
    }
    for (key, value) in want {
        let current = get_path(&doc, key)
            .and_then(|i| i.as_value())
            .map(|v| norm(&v.to_string()));
        let persons = match &current {
            None => false,
            Some(c) => limen_default(key).as_deref().map(norm) != Some(c.clone()),
        };
        if persons {
            continue;
        }
        set_path(&mut doc, key, value.clone())?;
        now.insert(key.clone(), norm(&value.to_string()));
        changed = true;
    }
    if !changed {
        return Ok((None, now));
    }
    let new = doc.to_string();
    victi_config::load_str::<victi_config::LimenConfig>(Path::new("limen.toml"), &new).map_err(|e| e.to_string())?;
    Ok((Some(new), now))
}

fn remove_path(doc: &mut toml_edit::DocumentMut, key: &str) {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, head) = parts.split_last().expect("a key");
    let mut t = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    for p in head {
        let Some(next) = t.get_mut(p).and_then(|i| i.as_table_like_mut()) else {
            return;
        };
        t = next;
    }
    t.remove(last);
}

fn set_path(doc: &mut toml_edit::DocumentMut, key: &str, value: toml_edit::Value) -> Result<(), String> {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, head) = parts.split_last().expect("a key");
    let mut t = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    for p in head {
        if t.get(p).is_none() {
            let mut nt = toml_edit::Table::new();
            nt.set_implicit(true);
            t.insert(p, toml_edit::Item::Table(nt));
        }
        t = t
            .get_mut(p)
            .and_then(|i| i.as_table_like_mut())
            .ok_or_else(|| format!("limen.toml: {p} is not a table"))?;
    }
    t.insert(last, toml_edit::Item::Value(value));
    Ok(())
}

/// metator.toml's text with the person's key bindings given back that the
/// suggestions of looks other than `look` took the place of (victi-config
/// `suggest::Ledger`); `None` when nothing changes. The ledger keeps only
/// the records of `look`.
pub fn bindings_back(text: &str, look: &str, ledger: &mut look::suggest::Ledger) -> Result<Option<String>, String> {
    let parsed: toml::Table = text.parse().map_err(|e| format!("metator.toml: {e}"))?;
    let list: Vec<toml::Value> = parsed
        .get("bindings")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let todo = ledger.restore(look, &list);
    if todo.is_empty() {
        return Ok(None);
    }
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("metator.toml: {e}"))?;
    let table_of = |v: &toml::Value| -> Result<toml_edit::Table, String> {
        let t = toml::to_string(v).map_err(|e| e.to_string())?;
        let d: toml_edit::DocumentMut = t.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
        Ok(d.as_table().clone())
    };
    // From the last index down, so the others stay where they are.
    for (i, was) in todo {
        match doc.get_mut("bindings") {
            Some(toml_edit::Item::ArrayOfTables(a)) => match was {
                Some(w) => {
                    if let Some(t) = a.get_mut(i) {
                        *t = table_of(&w)?;
                    }
                }
                None => {
                    a.remove(i);
                }
            },
            Some(toml_edit::Item::Value(toml_edit::Value::Array(a))) => match was {
                Some(w) => {
                    let inline = table_of(&w)?.into_inline_table();
                    a.replace(i, toml_edit::Value::InlineTable(inline));
                }
                None => {
                    a.remove(i);
                }
            },
            _ => return Err("metator.toml: bindings is not a list".into()),
        }
    }
    let new = doc.to_string();
    victi_config::load_str::<victi_config::MetatorConfig>(Path::new("metator.toml"), &new)
        .map_err(|e| e.to_string())?;
    Ok(Some(new))
}

/// victi.toml's text with `[look] id` set (comments and the rest kept).
pub fn victi_toml_with_look(text: Option<&str>, id: &str) -> Result<String, String> {
    let fresh = victi_config::new_file_text::<victi_config::SharedConfig>();
    let base = text.unwrap_or(&fresh);
    let mut doc: toml_edit::DocumentMut = base.parse().map_err(|e| format!("victi.toml: {e}"))?;
    set_path(&mut doc, "look.id", id.into())?;
    let new = doc.to_string();
    victi_config::load_str::<victi_config::SharedConfig>(Path::new("victi.toml"), &new).map_err(|e| e.to_string())?;
    Ok(new)
}

/// Writes `text` over `path`, beside and renamed (a link is written through).
pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let dir = path.parent().ok_or("no folder")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.look-{}", std::process::id()));
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    if let Ok(m) = fs::metadata(&path) {
        let _ = fs::set_permissions(&tmp, m.permissions());
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
