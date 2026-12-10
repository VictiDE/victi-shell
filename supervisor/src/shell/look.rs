//! The look in the running shell (victi-session's docs/looks.md, §3):
//! applied all or nothing, tried, turned back.

use std::time::Instant;

use victi_config::SharedConfig;
use victi_config::look::approvals::Approvals;
use victi_config::look::{self as vlook, Look};

use super::*;
use crate::looks::{self, Applied, PartState};

/// Where an apply comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// victi.toml said so (at start, or edited): nothing is written back.
    File,
    /// `msg look apply` (Settings): `[look] id` is written once it applies.
    Order,
    /// The trial turned the new look back.
    Rollback,
}

pub struct Trial {
    since: Instant,
    /// Each part's restarts when the trial began.
    baseline: HashMap<String, u32>,
}

pub struct LookNow {
    pub applied: Option<Applied>,
    /// What was in use before the last apply: what a trial that fails
    /// puts back.
    previous: Option<Applied>,
    /// What `look revert` goes back to: the look before the one in use was
    /// first applied (`looks::revert_after`); `None` until a look is
    /// applied over another in this session (the state file's then).
    revert_to: Option<String>,
    /// What `revert_to` was before the last apply that a trial may turn
    /// back, given back when it does.
    revert_saved: Option<Option<String>>,
    trial: Option<Trial>,
    state: &'static str,
    reason: String,
    pub(crate) shared: Option<SharedConfig>,
    generation: u32,
    /// The id victi.toml last named whose apply failed (not tried again
    /// until victi.toml names another).
    refused: Option<String>,
    /// Tokens of shell looks applied in this session whose processes may
    /// still be about (`looks::sweep` once their look is gone).
    tokens: Vec<String>,
    /// The last refusal's notice for the person (told once: `looks::State`
    /// `told`), its key and what it says.
    tell: Option<(String, String)>,
    /// The last refusal by the approval rule: what the look asks beyond
    /// the approval (in words), and the version approved.
    added: Vec<String>,
    allowed: Option<String>,
    /// The approval of the look in use was carried over from this version
    /// when it was applied (its files changed, asking no more).
    carried: Option<String>,
    /// A derived look refused for its base's sake (a component written for
    /// another version of its extension point, a base outside its range):
    /// the base, applied in its place (docs/looks.md, §11).
    fallback: Option<String>,
}

impl Default for LookNow {
    fn default() -> Self {
        LookNow {
            applied: None,
            previous: None,
            revert_to: None,
            revert_saved: None,
            trial: None,
            state: "applied",
            reason: String::new(),
            shared: None,
            generation: 0,
            refused: None,
            tokens: Vec::new(),
            tell: None,
            added: Vec::new(),
            allowed: None,
            carried: None,
            fallback: None,
        }
    }
}

impl Shell {
    /// The root of the scenes the shell runs now: the look's tree.
    pub fn scenes(&self) -> PathBuf {
        let l = self.look.lock().unwrap();
        l.applied
            .as_ref()
            .map_or_else(|| self.paths.scenes.clone(), |a| a.tree.clone())
    }

    /// The gap the bar keeps from the edge (the look's `island_gap`).
    pub fn look_gap(&self) -> u32 {
        self.look
            .lock()
            .unwrap()
            .applied
            .as_ref()
            .map_or(facts::BAR_GAP, |a| a.gap)
    }

    /// What a shell look runs instead of the shell's parts, if one is applied.
    pub(super) fn shell_run(&self) -> Option<(String, looks::ShellRun)> {
        let l = self.look.lock().unwrap();
        let a = l.applied.as_ref()?;
        a.shell.clone().map(|r| (a.look.manifest.look.name.clone(), r))
    }

    pub fn look_trial_on(&self) -> bool {
        self.look.lock().unwrap().trial.is_some()
    }

    /// The applied look's options as its scenes are told them.
    pub(crate) fn push_look_options(&self) {
        let lines = {
            let l = self.look.lock().unwrap();
            l.applied
                .as_ref()
                .map(|a| super::look_option_lines(&a.look.manifest.options, a.id(), l.shared.as_ref()))
                .unwrap_or_default()
        };
        self.look_options.set(lines);
    }

    /// victi.toml, now and whenever it changes.
    pub fn set_shared(&self, shared: SharedConfig) {
        // The plugins first: nothing runs for those that are off.
        let had = self.plugins.any_enabled();
        self.plugins.configure(&shared.plugins);
        // Under a shell look, the popup's scene runs while one is enabled.
        if had != self.plugins.any_enabled() && self.shell_run().is_some() {
            self.wake();
        }
        let id = shared.look.id.clone();
        let (current, refused) = {
            let mut l = self.look.lock().unwrap();
            l.shared = Some(shared);
            (l.applied.as_ref().map(|a| a.id().to_owned()), l.refused.clone())
        };
        let want_other = current.as_deref() != Some(id.as_str());
        if want_other && refused.as_deref() != Some(id.as_str()) {
            if let Err(e) = self.apply_look(&id, From::File) {
                eprintln!("victi-shell: look {id}: not applied: {e}");
                {
                    let mut l = self.look.lock().unwrap();
                    l.refused = Some(id.clone());
                    l.state = "refused";
                    l.reason = e.clone();
                }
                // A look the person approved whose files now ask for more
                // (or cannot be compared), or one that is gone: told once,
                // at the start of a session too, with a way to Settings.
                let tell = self.look.lock().unwrap().tell.take();
                if let Some((key, why)) = tell {
                    self.tell_once(&key, &why);
                } else if current.is_some() {
                    self.tell_look("Look not applied", &e);
                }
                // A derived look its base cannot carry: the base in its place.
                let fallback = self.look.lock().unwrap().fallback.take();
                if let Some(base) = fallback
                    && current.as_deref() != Some(base.as_str())
                {
                    if let Err(be) = self.apply_look(&base, From::File) {
                        eprintln!("victi-shell: look {id}: its base {base}: not applied either: {be}");
                    }
                    let mut l = self.look.lock().unwrap();
                    l.refused = Some(id.clone());
                    l.state = "refused";
                    l.reason = e.clone();
                }
                if self.look.lock().unwrap().applied.is_none() {
                    // Nothing applied yet (the session starts): VictiDE's own.
                    let (added, allowed) = {
                        let l = self.look.lock().unwrap();
                        (l.added.clone(), l.allowed.clone())
                    };
                    let _ = self.apply_look(vlook::DEFAULT_ID, From::File);
                    let mut l = self.look.lock().unwrap();
                    l.state = "refused";
                    l.reason = e;
                    l.added = added;
                    l.allowed = allowed;
                }
            }
        } else {
            if !want_other {
                // victi.toml names the look that stood in for a refused one
                // (a derived look's base, VictiDE's own): it is the person's
                // look now, applied.
                let mut l = self.look.lock().unwrap();
                if l.refused.take().is_some() && l.state == "refused" {
                    l.state = "applied";
                    l.reason.clear();
                }
            }
            self.push_palette();
            // The look's options may be its effects' numbers.
            self.apply_limen();
        }
        self.push_look_options();
        let bar = self.settings.lock().unwrap().0.bar.clone();
        self.push_places(&bar);
    }

    fn approvals() -> Approvals {
        vlook::approvals::default_path()
            .map(|p| Approvals::load(&p))
            .unwrap_or_default()
    }

    /// Records a carried-over approval (docs/looks.md, §4).
    fn carry_approval(look: &Look, hash: &str, c: &looks::Carry) {
        let Some(path) = vlook::approvals::default_path() else {
            return;
        };
        let m = &look.manifest.look;
        let mut a = Approvals::load(&path);
        a.carry(&m.id, &m.version, hash, c.lines.clone(), &c.from, &c.from_hash);
        match a.save(&path) {
            Ok(()) => eprintln!(
                "victi-shell: look {}: {} asks for no more than {}, which was approved: approval carried over",
                m.id, m.version, c.from
            ),
            Err(e) => eprintln!("victi-shell: look {}: the carried approval not recorded: {e}", m.id),
        }
    }

    /// Tells the person once (`looks::State` `told`, by `key`) why their
    /// look is not in use, with a button that opens Settings on the
    /// Appearance page, where the look's card says the same. At the start
    /// of a session the notifications server may not be up yet: it is
    /// waited for a little.
    fn tell_once(&self, key: &str, why: &str) {
        if let Some(p) = looks::State::path() {
            let mut s = looks::State::load(&p);
            if !s.first_telling(key) {
                return;
            }
            if let Err(e) = s.save(&p) {
                eprintln!("victi-shell: look state: {e}");
            }
        }
        eprintln!("victi-shell: look: telling the person: {why}");
        let me = self.me.clone();
        let why = why.to_owned();
        std::thread::spawn(move || {
            let Some(shell) = me.upgrade() else { return };
            let Some(n) = shell.notifier() else { return };
            drop(shell);
            let until = Instant::now() + Duration::from_secs(60);
            while !n.is_served() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(500));
            }
            let me2 = me.clone();
            let sent = n.send(
                "Appearance",
                "Your look is not in use",
                &why,
                "preferences-desktop-theme",
                None,
                &[("look", "Show in Settings")],
                Box::new(move |key| {
                    if key == "look"
                        && let Some(shell) = me2.upgrade()
                        && let Err(e) = shell.open_settings(Some("appearance"))
                    {
                        eprintln!("victi-shell: {e}");
                    }
                }),
            );
            if let Err(e) = sent {
                eprintln!("victi-shell: look: {e}");
            }
        });
    }

    /// Checks a look whole, prepares its tree and swaps it in.
    pub fn apply_look(&self, id: &str, from: From) -> Result<(), String> {
        {
            let mut l = self.look.lock().unwrap();
            l.tell = None;
            l.added.clear();
            l.allowed = None;
            l.fallback = None;
        }
        let look = match vlook::find(id) {
            Ok(l) => l,
            Err(e) => {
                // Named by victi.toml and not there (its package removed
                // it, or the person's copy went): told once.
                if from == From::File && id != vlook::DEFAULT_ID {
                    self.look.lock().unwrap().tell = Some(looks::gone_notice(id, &e));
                }
                return Err(e);
            }
        };
        let state_path = looks::State::path();
        let state = state_path.as_deref().map(looks::State::load).unwrap_or_default();
        // VictiDE's own look (nothing in it) needs no check: it is the
        // installed scenes as they are.
        let mut carried = None;
        let hash = if look.is_plain() {
            None
        } else {
            let level = look
                .manifest
                .requires
                .language
                .as_ref()
                .and_then(|_| looks::scaena_level(&self.paths.scaena));
            let gated = looks::gate(&look, level, &Self::approvals()).map_err(|r| {
                let mut l = self.look.lock().unwrap();
                l.added = r.added.clone();
                l.allowed = r.allowed.clone();
                if let Some(key) = r.tell {
                    l.tell = Some((key, r.why.clone()));
                }
                r.why
            })?;
            // Its files changed and ask for no more than the ones approved:
            // the approval is carried over, recorded in the person's own
            // approvals file (this is their session) with where it came from.
            if let (Some(c), Some(h)) = (&gated.carry, &gated.hash) {
                Self::carry_approval(&look, h, c);
                carried = Some(c.from.clone());
            }
            gated.hash
        };
        if from == From::File
            && let Some(h) = &hash
            && let Some(why) = state.failed_reason(id, &look.manifest.look.version, h)
        {
            return Err(format!(
                "it was turned back before ({why}); apply it again from Settings to try it"
            ));
        }
        // A derived look: its base's with its own values over them.
        let look = if look.manifest.look.kind == vlook::Kind::Derived {
            self.derived_in_effect(&look, hash.as_deref().unwrap_or(""))?
        } else {
            look
        };
        let applied = self.prepare_look(look, hash)?;
        let new_id = applied.id().to_owned();
        let name = applied.look.manifest.look.name.clone();
        {
            let mut l = self.look.lock().unwrap();
            let old = l.applied.take();
            let first = old.is_none();
            if from == From::Rollback {
                if let Some(saved) = l.revert_saved.take() {
                    l.revert_to = saved;
                }
            } else {
                l.previous = old.clone();
                let kept = l.revert_to.clone().or_else(|| state.previous.clone());
                l.revert_saved = Some(l.revert_to.clone());
                l.revert_to = looks::revert_after(kept.as_deref(), old.as_ref().map(|o| o.id()), &new_id);
            }
            l.applied = Some(applied);
            l.refused = None;
            l.reason.clear();
            l.carried = carried;
            l.state = if first || from == From::Rollback {
                "applied"
            } else {
                "trial"
            };
            l.trial = (!first && from != From::Rollback).then(|| Trial {
                since: Instant::now(),
                baseline: HashMap::new(),
            });
            if let Some(o) = old
                && o.tree != self.paths.scenes
                && from == From::Rollback
            {
                let _ = std::fs::remove_dir_all(&o.tree);
            }
        }
        // The prepared copies are made again from the new tree.
        *self.bar_scene.lock().unwrap() = None;
        *self.dock_scene.lock().unwrap() = None;
        *self.tuned.lock().unwrap() = None;
        *self.netagent_scene.lock().unwrap() = None;
        self.refresh_settings();
        self.push_palette();
        self.wallpaper_to_look(from != From::File);
        self.apply_limen();
        self.bindings_back(&new_id);
        // A look that draws a bar of its own: the plugins' indicators go to
        // its tray.
        let own_bar = self
            .look
            .lock()
            .unwrap()
            .applied
            .as_ref()
            .is_some_and(|a| a.shell.is_some());
        self.plugins.set_export(own_bar);
        if let Some(p) = state_path {
            let mut s = looks::State::load(&p);
            // What revert goes back to, for the next session too.
            s.previous = self.look.lock().unwrap().revert_to.clone();
            if from == From::Order {
                // Asked by hand: a failure remembered is forgotten.
                s.failed.retain(|f| f.id != new_id);
            }
            // Applied: what was told about it is said again if it happens again.
            s.applied(&new_id);
            let _ = s.save(&p);
        }
        if from == From::Order {
            self.write_look_id(&new_id)?;
        }
        self.push_look_options();
        eprintln!("victi-shell: look {new_id} ({name}) applied");
        self.wake();
        Ok(())
    }

    /// The look's tree, checked: every scene with scaena, its shaders with
    /// victi-look, its shell's environment.
    fn prepare_look(&self, look: Look, hash: Option<String>) -> Result<Applied, String> {
        let gap = looks::gap_of(&look.manifest);
        if look.is_plain() {
            return Ok(Applied {
                look,
                tree: self.paths.scenes.clone(),
                hash,
                gap,
                shell: None,
            });
        }
        let dir = look.dir.clone().ok_or("no folder")?;
        if looks::needs_shader_check(&look.manifest) {
            let prog = std::env::var_os("VICTI_LOOK").unwrap_or_else(|| "victi-look".into());
            looks::shader_check(&prog, &dir)?;
        }
        let generation = {
            let mut l = self.look.lock().unwrap();
            l.generation += 1;
            l.generation
        };
        let tree = self.paths.own.join(format!("look-{generation}"));
        looks::prepare_tree(&self.paths.scenes, &tree, &look)?;
        // A derived look's components, over their extension points' files.
        if let Some(d) = &look.derived {
            let bar = self.settings.lock().unwrap().0.bar.clone();
            let table = crate::places::table_for(&self.paths.scenes, &look, &bar).unwrap_or_default();
            if let Err(e) = looks::put_components(&tree, d, &table) {
                let _ = std::fs::remove_dir_all(&tree);
                return Err(e);
            }
        }
        if let Err(e) = looks::check_tree(&self.paths.scaena, &tree) {
            let _ = std::fs::remove_dir_all(&tree);
            if let Some(d) = look.derived.as_ref().filter(|d| !d.components.is_empty()) {
                let why = format!(
                    "{}'s own drawing of {} does not fit {} {} ({e}): {} is used in its place",
                    look.manifest.look.name,
                    d.components.keys().cloned().collect::<Vec<_>>().join(", "),
                    base_name(d.base().0),
                    d.base().1,
                    base_name(d.base().0)
                );
                let mut l = self.look.lock().unwrap();
                l.tell = Some((format!("derived {} check {}", look.id(), d.base().1), why.clone()));
                l.fallback = Some(d.base().0.to_owned());
                return Err(why);
            }
            return Err(e);
        }
        let shell = if look.manifest.look.kind == vlook::Kind::Shell {
            let out = std::process::Command::new(&self.paths.scaena)
                .arg("compat-env")
                .output()
                .map_err(|e| format!("scaena compat-env: {e}"))?;
            let env = looks::parse_compat_env(&String::from_utf8_lossy(&out.stdout));
            let sh = look.manifest.shell.as_ref().ok_or("no [shell]")?;
            for scene in std::iter::once(&sh.entry).chain(sh.satellites.iter()) {
                let out = std::process::Command::new(&self.paths.scaena)
                    .args(["--compat", "pleamar", "--check"])
                    .arg(dir.join(scene))
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    let _ = std::fs::remove_dir_all(&tree);
                    let why = String::from_utf8_lossy(&out.stderr);
                    return Err(format!("{scene}: {}", looks::check_error(&why)));
                }
            }
            let Some(root) = std::env::var_os("VICTI_LOOK_RUN")
                .map(PathBuf::from)
                .or_else(looks::run_root)
            else {
                let _ = std::fs::remove_dir_all(&tree);
                return Err("no folder for the look's run copy (XDG_STATE_HOME or HOME)".into());
            };
            let run = looks::run_copy(&dir, look.id(), hash.as_deref().unwrap_or(""), &root).inspect_err(|_| {
                let _ = std::fs::remove_dir_all(&tree);
            })?;
            // One copy of its entry per output from the start: it would
            // otherwise start itself again a few seconds after it came up.
            let outputs = self.wm.lock().unwrap().outputs.as_ref().map(Vec::len).unwrap_or(0);
            if sh.fit_screens > 0 && outputs > 0 {
                let n = (outputs as u32).min(sh.fit_screens);
                match looks::fit_screens(&run.join(&sh.entry), n) {
                    Ok(true) => eprintln!("victi-shell: look {}: its entry fitted to {n} outputs", look.id()),
                    Ok(false) => {}
                    Err(e) => eprintln!("victi-shell: look {}: {e}", look.id()),
                }
            }
            let token = looks::new_token(generation);
            self.look.lock().unwrap().tokens.push(token.clone());
            looks::shell_run(&run, &token, &look.manifest, &env)
        } else {
            None
        };
        Ok(Applied {
            look,
            tree,
            hash,
            gap,
            shell,
        })
    }

    /// A derived look in effect (docs/looks.md, §11): its bases found and
    /// each gated as itself (`own_hash`, the derived look's own files',
    /// gated already), its values over theirs in one folder, its components
    /// checked against its base's extension points. A refusal its base can
    /// stand in for names the base (`fallback`) with a notice told once.
    fn derived_in_effect(&self, own: &Look, own_hash: &str) -> Result<Look, String> {
        let refuse = |r: vlook::derived::Refused, key: String| -> String {
            let mut l = self.look.lock().unwrap();
            if r.base.is_some() {
                l.tell = Some((key, r.why.clone()));
            }
            l.fallback = r.base;
            r.why
        };
        let (merged, d) = vlook::derived::resolve(own, &vlook::find)
            .map_err(|r| refuse(r, format!("derived {} {own_hash} base", own.id())))?;
        let level = looks::scaena_level(&self.paths.scaena);
        for (id, _, _) in &d.chain[1..] {
            let base = vlook::find(id)?;
            if !base.is_plain() {
                looks::gate(&base, level, &Self::approvals()).map_err(|r| {
                    format!(
                        "{} is made on {}: {}",
                        own.manifest.look.name, base.manifest.look.name, r.why
                    )
                })?;
            }
        }
        let root = vlook::derived::compose_root().unwrap_or_else(|| self.paths.own.join("derived"));
        std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        let dir = vlook::derived::compose(own, &merged, &d, &root).map_err(|e| {
            refuse(
                vlook::derived::Refused {
                    why: format!("{}: {e}", own.manifest.look.name),
                    base: None,
                },
                String::new(),
            )
        })?;
        let look = Look {
            manifest: vlook::Manifest::parse(&merged)?,
            dir: Some(dir),
            origin: own.origin,
            derived: Some(Box::new(d)),
        };
        let d = look.derived.as_ref().expect("derived");
        let bar = self.settings.lock().unwrap().0.bar.clone();
        let table = crate::places::table_for(&self.paths.scenes, &look, &bar).unwrap_or_default();
        vlook::derived::check_components(&own.manifest.look.name, d, &table).map_err(|why| {
            refuse(
                vlook::derived::Refused {
                    why: format!("{why}; {} is used in its place", base_name(d.base().0)),
                    base: Some(d.base().0.to_owned()),
                },
                format!("derived {} {own_hash} points {}", own.id(), d.root().1),
            )
        })?;
        Ok(look)
    }

    /// `[look] id` of victi.toml, written with the rest of the file kept.
    fn write_look_id(&self, id: &str) -> Result<(), String> {
        let Some(dir) = &self.paths.config_dir else {
            return Ok(());
        };
        let path = dir.join("victi.toml");
        let text = std::fs::read_to_string(&path).ok();
        if let Some(t) = &text
            && victi_config::load_str::<SharedConfig>(&path, t).is_ok_and(|c| c.look.id == id)
        {
            return Ok(());
        }
        let new = looks::victi_toml_with_look(text.as_deref(), id)?;
        looks::write_file(&path, &new)
    }

    /// A shell look that draws the wallpaper itself (`[shell] wallpaper`)
    /// is told the picture chosen in VictiDE's Settings or with `msg
    /// wallpaper` whenever it changes, and, with `now`, the one chosen
    /// already (a look applied by hand; at the session's start it shows
    /// what it showed last, its own picker's choice included). Any other
    /// look: nothing. The command is tried for a while: the look's
    /// wallpaper program comes up with it.
    fn wallpaper_to_look(&self, now: bool) {
        // A look that went takes the style it gave with it; the one now
        // applied gives its own once it runs.
        self.set_look_style(None);
        let cmd = self.shell_run().map(|(_, r)| (r.wallpaper.clone(), r.env.clone()));
        let generation = self.accent_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let Some((cmd, env)) = cmd.filter(|(c, _)| !c.is_empty()) else {
            self.walls.set_listener(None);
            self.set_look_accent(None);
            return;
        };
        let told: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
        let skip_first = Arc::new(std::sync::atomic::AtomicBool::new(!now));
        let me = self.me.clone();
        let tell = move |picture: &std::path::Path| {
            // The look's colours from this picture, as it makes them
            // (Iris's dark glass scheme): the accent for VictiDE's own
            // surfaces that stay (the dialogs, the lock), every picture.
            {
                let (me, picture) = (me.clone(), picture.to_owned());
                let _ = std::thread::Builder::new().name("look-accent".into()).spawn(move || {
                    let o = crate::palette::Options { dark: 1, glass: true };
                    let accent = crate::palette::of_picture(&picture, o)
                        .ok()
                        .and_then(|v| v["accent"].as_str().and_then(|h| h.parse::<victi_config::Color>().ok()));
                    if let (Some(shell), Some(c)) = (me.upgrade(), accent)
                        && shell.accent_gen.load(std::sync::atomic::Ordering::SeqCst) == generation
                        // The look's own accent, when it gave its style, wins.
                        && shell.look_style().is_none()
                    {
                        shell.set_look_accent(Some(c));
                    }
                });
            }
            if skip_first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                *told.lock().unwrap() = Some(picture.to_owned());
                return;
            }
            if told.lock().unwrap().as_deref() == Some(picture) {
                return;
            }
            *told.lock().unwrap() = Some(picture.to_owned());
            let (cmd, env, picture) = (cmd.clone(), env.clone(), picture.to_owned());
            let _ = std::thread::Builder::new()
                .name("look-wallpaper".into())
                .spawn(move || {
                    let Some((prog, args)) = cmd.split_first() else { return };
                    for _ in 0..30 {
                        let ok = std::process::Command::new(prog)
                            .args(args)
                            .arg(&picture)
                            .envs(env.iter().map(|(k, v)| (k, v)))
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status()
                            .is_ok_and(|s| s.success());
                        if ok {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                    eprintln!(
                        "victi-shell: look: the wallpaper {} was not shown ({} did not take it)",
                        picture.display(),
                        prog.to_string_lossy()
                    );
                });
        };
        self.walls.set_listener(Some(Box::new(tell)));
    }

    /// metator's frame palette: the look's colours victi.toml does not set.
    fn push_palette(&self) {
        let (manifest, shared) = {
            let l = self.look.lock().unwrap();
            let Some(a) = &l.applied else { return };
            (a.look.manifest.clone(), l.shared.clone().unwrap_or_default())
        };
        let colors = vlook::palette_to_push(&manifest, &shared);
        let Some(path) = metator::socket_path() else { return };
        std::thread::spawn(move || {
            let mut line = String::from("set-palette reset");
            let _ = metator::request(&path, &line);
            if colors.is_empty() {
                return;
            }
            line = String::from("set-palette");
            for (n, c) in colors {
                line.push_str(&format!(" {n}={c}"));
            }
            if let Err(e) = metator::request(&path, &line) {
                crate::debug!("look: metator's palette: {e}");
            }
        });
    }

    /// The person's key bindings that the suggestions of the look that went
    /// took the place of, given back (the trial turned back, `look revert`,
    /// another look applied). One the person changed since stays theirs.
    fn bindings_back(&self, id: &str) {
        let (Some(dir), Some(ledger_path)) = (self.paths.config_dir.clone(), vlook::suggest::Ledger::path()) else {
            return;
        };
        let mut ledger = vlook::suggest::Ledger::load(&ledger_path);
        if ledger.replaced.iter().all(|r| r.look == id) {
            return;
        }
        let path = dir.join("metator.toml");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        match looks::bindings_back(&text, id, &mut ledger) {
            Ok(Some(new)) => {
                if let Err(e) = looks::write_file(&path, &new) {
                    eprintln!("victi-shell: look: metator.toml: {e}");
                    return;
                }
                eprintln!("victi-shell: look: the key bindings its suggestions replaced given back");
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("victi-shell: look: metator.toml not changed: {e}");
                return;
            }
        }
        let _ = ledger.save(&ledger_path);
    }

    /// limen's `[motion]` keys of the look, written into limen.toml where
    /// the person has none (and the old look's taken out).
    fn apply_limen(&self) {
        let (Some(dir), Some(state_path)) = (self.paths.config_dir.clone(), looks::State::path()) else {
            return;
        };
        let (mut want, plan, manifest) = {
            let l = self.look.lock().unwrap();
            let Some(a) = &l.applied else { return };
            let m = &a.look.manifest;
            let given = l.shared.as_ref().and_then(|s| s.look.options.get(&m.look.id));
            let plan = a
                .look
                .dir
                .as_deref()
                .and_then(|d| victi_config::fx::look_plan(m, d, given));
            let plan = looks::with_plugin_effects(plan, l.shared.as_ref().map(|s| &s.plugins));
            (looks::limen_keys(m, a.look.dir.as_deref()), plan, m.clone())
        };
        // Its effects: a plan file of their own, named in limen.toml.
        if let Some(plan) = plan {
            match looks::write_plan(&plan) {
                Ok(file) => want.extend(looks::effect_keys(&manifest, &file)),
                Err(e) => eprintln!("victi-shell: look: its effects not applied: {e}"),
            }
        }
        let mut state = looks::State::load(&state_path);
        if want.is_empty() && state.limen.is_empty() {
            return;
        }
        let path = dir.join("limen.toml");
        let text = std::fs::read_to_string(&path).ok();
        match looks::limen_text(text.as_deref(), &want, &state.limen) {
            Ok((Some(new), wrote)) => {
                if let Err(e) = looks::write_file(&path, &new) {
                    eprintln!("victi-shell: look: limen.toml: {e}");
                    return;
                }
                state.limen = wrote;
                let _ = state.save(&state_path);
            }
            Ok((None, wrote)) => {
                state.limen = wrote;
                let _ = state.save(&state_path);
            }
            Err(e) => eprintln!("victi-shell: look: limen.toml not changed: {e}"),
        }
    }

    fn tell_look(&self, summary: &str, body: &str) {
        let summary = summary.to_owned();
        let body = body.to_owned();
        if let Some(n) = self.notifier() {
            let _ = n.send(
                "Appearance",
                &summary,
                &body,
                "preferences-desktop-theme",
                None,
                &[],
                Box::new(|_| {}),
            );
        }
    }

    /// During a trial: each part of the new look, as its host or process says.
    pub fn watch_look(&self) {
        let (since, window) = {
            let l = self.look.lock().unwrap();
            let Some(t) = &l.trial else { return };
            (t.since, looks::trial_window())
        };
        let parts: Vec<(String, Option<String>, String, Arc<Pid>)> = {
            let groups = self.groups.lock().unwrap();
            groups
                .iter()
                // The programs it starts beside its scenes (a wallpaper
                // daemon, a clipboard watcher) do not decide whether the
                // look is in: it works without them.
                .filter(|(k, r)| {
                    !matches!(r.kind, Kind::Host(_) | Kind::Component(_)) && !k.starts_with("look:autostart")
                })
                .map(|(k, r)| (k.clone(), r.host.clone(), r.say_name.clone(), r.pid.clone()))
                .collect()
        };
        let mut lists: HashMap<String, String> = HashMap::new();
        let mut states = Vec::new();
        for (key, host, say_name, pid) in &parts {
            let state = match host {
                Some(h) => {
                    if !lists.contains_key(h) {
                        let list = group::host_order(h, "list").unwrap_or_default();
                        lists.insert(h.clone(), list);
                    }
                    looks::part_state(group::list_line(&lists[h], say_name))
                }
                None if pid.get() > 0 => PartState::Running {
                    restarts: pid.starts().saturating_sub(1),
                },
                None => PartState::Waiting,
            };
            let base = {
                let mut l = self.look.lock().unwrap();
                let Some(t) = l.trial.as_mut() else { return };
                let r = state.restarts().unwrap_or(0);
                *t.baseline.entry(key.clone()).or_insert(r)
            };
            let name = key.split(':').next().unwrap_or(key).to_owned();
            states.push((name, state, base));
        }
        let elapsed = since.elapsed();
        if let Some(why) = looks::verdict(&states, elapsed, window) {
            self.rollback(&why);
        } else if elapsed >= window * 3 {
            // Every part came up and none kept stopping: the look is in.
            let mut l = self.look.lock().unwrap();
            l.trial = None;
            l.state = "applied";
            if let Some(p) = &l.previous
                && p.tree != self.paths.scenes
                && l.applied.as_ref().is_none_or(|a| a.tree != p.tree)
            {
                // The previous tree is kept for a later revert only as its id.
                let _ = std::fs::remove_dir_all(&p.tree);
            }
        }
    }

    /// Puts the previous look back, says why, and remembers it.
    fn rollback(&self, why: &str) {
        let (failed, prev) = {
            let mut l = self.look.lock().unwrap();
            l.trial = None;
            (l.applied.clone(), l.previous.clone())
        };
        let Some(failed) = failed else { return };
        let name = failed.look.manifest.look.name.clone();
        eprintln!("victi-shell: look {}: turned back: {why}", failed.id());
        if let (Some(p), Some(h)) = (looks::State::path(), failed.hash.clone()) {
            let mut s = looks::State::load(&p);
            s.failed.retain(|f| f.id != failed.id());
            s.failed.push(looks::Failed {
                id: failed.id().to_owned(),
                version: failed.look.manifest.look.version.clone(),
                hash: h,
                reason: why.to_owned(),
            });
            let _ = s.save(&p);
        }
        let back = prev
            .as_ref()
            .map_or(vlook::DEFAULT_ID.to_owned(), |p| p.id().to_owned());
        if let Err(e) = self.apply_look(&back, From::Rollback) {
            eprintln!("victi-shell: look {back}: {e}; VictiDE's own instead");
            let _ = self.apply_look(vlook::DEFAULT_ID, From::Rollback);
        }
        if let Err(e) = self.write_look_id(&back) {
            eprintln!("victi-shell: victi.toml: {e}");
        }
        {
            let mut l = self.look.lock().unwrap();
            l.state = "turned-back";
            l.reason = format!("{name}: {why}");
            l.refused = Some(failed.id().to_owned());
        }
        if failed.tree != self.paths.scenes {
            let _ = std::fs::remove_dir_all(&failed.tree);
        }
        self.tell_look("Look turned back", &format!("The look {name} was turned back: {why}."));
    }

    /// `msg look …`.
    pub fn look_order(&self, order: &crate::control::LookOrder) -> Result<String, String> {
        use crate::control::LookOrder;
        match order {
            LookOrder::Status => Ok(self.look_status()),
            LookOrder::List => {
                let (looks, _) = vlook::list();
                let active = self.look.lock().unwrap().applied.as_ref().map(|a| a.id().to_owned());
                let level = looks::scaena_level(&self.paths.scaena);
                let v: Vec<serde_json::Value> = looks
                    .iter()
                    .map(|l| {
                        let m = &l.manifest.look;
                        serde_json::json!({
                            "id": m.id, "name": m.name, "version": m.version, "kind": m.kind.name(),
                            "author": m.author, "origin": l.origin.name(),
                            "folder": l.dir.as_ref().map(|d| d.display().to_string()),
                            "active": active.as_deref() == Some(m.id.as_str()),
                            "unmet": l.manifest.unmet(vlook::Version::victide(), level),
                        })
                    })
                    .collect();
                Ok(serde_json::Value::Array(v).to_string())
            }
            LookOrder::Apply(id) => {
                if self.look_trial_on() {
                    return Err("a look is being tried: wait until it is applied".into());
                }
                self.apply_look(id, From::Order).map(|()| "ok".to_owned())
            }
            LookOrder::Style(None) => Ok(serde_json::to_string(&self.look_style()).unwrap_or_else(|_| "null".into())),
            LookOrder::Style(Some(json)) => {
                let (id, dir) = {
                    let l = self.look.lock().unwrap();
                    let a = l.applied.as_ref().ok_or("no look is applied")?;
                    let run = a.shell.as_ref().ok_or("only a shell look gives its style")?;
                    // Its own processes only: they carry its token.
                    if crate::control::caller_token().as_deref() != Some(run.token.as_str()) {
                        return Err("only the look's own processes give its style".into());
                    }
                    let dir = run
                        .env
                        .iter()
                        .find(|(k, _)| k == "VICTI_LOOK_DIR")
                        .map(|(_, v)| std::path::PathBuf::from(v));
                    (a.id().to_owned(), dir)
                };
                let style = crate::lookstyle::parse(json, &id, dir.as_deref())?;
                self.set_look_style(Some(style));
                Ok("ok".into())
            }
            LookOrder::Revert => {
                if self.look_trial_on() {
                    return Err("a look is being tried: wait until it is applied".into());
                }
                let (current, kept) = {
                    let l = self.look.lock().unwrap();
                    (l.applied.as_ref().map(|a| a.id().to_owned()), l.revert_to.clone())
                };
                let kept = kept.or_else(|| looks::State::path().and_then(|p| looks::State::load(&p).previous));
                let target = looks::revert_target(current.as_deref(), kept.as_deref())
                    .ok_or("nothing to go back to: VictiDE's own look is in use")?;
                self.apply_look(&target, From::Order).map(|()| "ok".to_owned())
            }
        }
    }

    pub fn look_status(&self) -> String {
        let l = self.look.lock().unwrap();
        let a = l.applied.as_ref();
        serde_json::json!({
            "id": a.map(|a| a.id().to_owned()),
            "name": a.map(|a| a.look.manifest.look.name.clone()),
            "version": a.map(|a| a.look.manifest.look.version.clone()),
            "kind": a.map(|a| a.look.manifest.look.kind.name()),
            "state": l.state,
            // What revert goes back to.
            "previous": looks::revert_target(
                a.map(|a| a.id()),
                l.revert_to
                    .clone()
                    .or_else(|| looks::State::path().and_then(|p| looks::State::load(&p).previous))
                    .as_deref(),
            ),
            "reason": if l.reason.is_empty() { None } else { Some(l.reason.clone()) },
            // A look refused by the approval rule: what it asks beyond the
            // approval, and the version approved (docs/looks.md, §4).
            "added": if l.added.is_empty() { None } else { Some(l.added.clone()) },
            "allowed": l.allowed.clone(),
            // The look in use: its approval carried over from this version.
            "carried_from": l.carried.clone(),
            "tree": a.map(|a| a.tree.display().to_string()),
        })
        .to_string()
    }

    /// Ends what the shell looks that are gone left running (their keepers,
    /// their satellites started through `hyprctl dispatch exec`, programs
    /// of theirs started with `setsid`): every process that carries one of
    /// their tokens. `all`: the current look's too (the session ends).
    /// Called once their own processes were stopped.
    pub fn looks_to_sweep(&self) -> bool {
        let l = self.look.lock().unwrap();
        let current = l
            .applied
            .as_ref()
            .and_then(|a| a.shell.as_ref())
            .map(|s| s.token.as_str());
        l.tokens.iter().any(|t| Some(t.as_str()) != current)
    }

    pub fn sweep_looks(&self, all: bool) {
        let gone: Vec<String> = {
            let mut l = self.look.lock().unwrap();
            let current = (!all)
                .then(|| {
                    l.applied
                        .as_ref()
                        .and_then(|a| a.shell.as_ref())
                        .map(|s| s.token.clone())
                })
                .flatten();
            let (keep, gone): (Vec<String>, Vec<String>) =
                l.tokens.drain(..).partition(|t| Some(t) == current.as_ref());
            l.tokens = keep;
            gone
        };
        for token in gone {
            let n = looks::sweep(&token, Duration::from_secs(2));
            if n > 0 {
                eprintln!("victi-shell: look: {n} of its processes ended with it");
            }
        }
    }

    /// An order of `victi-shell msg` the applied shell look answers in
    /// place of a part it replaced (`[shell.msg]`): its command, started
    /// as the look's other programs are and let go. None: not the look's.
    pub(super) fn look_answers(&self, words: &[&str]) -> Option<Result<String, String>> {
        let (_, run) = self.shell_run()?;
        let cmd = run.answers(words)?.to_vec();
        let (prog, args) = cmd.split_first()?;
        let mut c = std::process::Command::new(prog);
        c.args(args)
            .envs(run.env.iter().map(|(k, v)| (k, v)))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        Some(match c.spawn() {
            Ok(mut child) => {
                // Reaped on a thread of its own: the order is answered at once.
                let _ = std::thread::Builder::new()
                    .name("look-msg".into())
                    .spawn(move || child.wait());
                Ok(String::new())
            }
            Err(e) => Err(format!("{}: {e}", prog.to_string_lossy())),
        })
    }

    /// A plugin's popup under a look whose bar is its own (a parts look
    /// that replaces `bar`, such as Planum): VictiDE's on-demand popup
    /// scene (plugpop/), opened at the indicator its bar says was pressed
    /// (`plugin pop KEY X`), drawn in the look's tree with its style
    /// (Planum's `popup_flat`). Only while a plugin is enabled; a shell
    /// look plans its own (`use_look_shell`).
    pub(super) fn use_plugin_popup(&self, planned: &mut Vec<Planned>) {
        if planned.iter().any(|p| p.kind == Kind::PluginPopup) || !self.plugins.any_enabled() {
            return;
        }
        let own_bar = self.look.lock().unwrap().applied.as_ref().is_some_and(|a| {
            a.look.manifest.look.kind == vlook::Kind::Parts && a.look.manifest.parts.contains_key("bar")
        });
        if own_bar {
            planned.push(Planned {
                key: "plugpop".into(),
                kind: Kind::PluginPopup,
                say_name: "victi-plugpop".into(),
                scene: self.scenes().join("plugpop/plugpop.scn"),
                host: None,
                terminal: None,
            });
        }
    }

    /// A shell look runs its own processes instead of the shell's
    /// replaceable parts (the lock and the dialogs always stay).
    pub(super) fn use_look_shell(&self, planned: &mut Vec<Planned>, outputs: Option<&[String]>) {
        let Some((name, run)) = self.shell_run() else { return };
        planned.retain(|p| {
            let part = match &p.kind {
                Kind::Bar(_) => "bar",
                Kind::Dock(_) => "dock",
                Kind::Launcher => "launcher",
                Kind::Notifications => "notifications",
                Kind::Osd => "osd",
                Kind::SessionMenu => "session",
                // Its plugins' widgets only, inside the look's room
                // (`widgets_room`).
                Kind::Widgets(_) => return true,
                Kind::Player => "player",
                Kind::Wallpaper(_) => "wallpaper",
                Kind::Clipboard => "clipboard",
                Kind::Screenshot => "screenshot",
                _ => return true,
            };
            looks::shell_keeps(&run, part)
        });
        let proc = |key: String, label: String, program: OsString, args: Vec<OsString>| Planned {
            key,
            kind: Kind::Look(plan::LookProc {
                name: label,
                program,
                args,
                env: run.env.clone(),
            }),
            // Not a scene of VictiDE's: no name it answers to.
            say_name: String::new(),
            scene: PathBuf::new(),
            host: None,
            terminal: None,
        };
        let (scaena, by_name): (OsString, bool) = match &run.pleamar {
            Some(p) => (p.clone().into_os_string(), true),
            None => (self.paths.scaena.clone(), false),
        };
        let compat = |scene: &std::path::Path, screen: Option<&str>| {
            let mut a: Vec<OsString> = Vec::new();
            if !by_name {
                a.extend(["--compat".into(), "pleamar".into()]);
            }
            a.extend(["--scene".into(), scene.into()]);
            if let Some(s) = screen {
                a.extend(["--screen".into(), s.into()]);
            }
            a.extend(["--no-hud".into(), "--stall".into(), "0".into()]);
            a
        };
        // A plugin's popup, drawn by VictiDE in the look's style: while a
        // plugin is enabled.
        if self.plugins.any_enabled() {
            planned.push(Planned {
                key: "plugpop".into(),
                kind: Kind::PluginPopup,
                say_name: "victi-plugpop".into(),
                scene: self.scenes().join("plugpop/plugpop.scn"),
                host: None,
                terminal: None,
            });
        }
        planned.push(proc(
            "look:hypr".into(),
            format!("{name}'s hyprctl"),
            "victi-hypr".into(),
            vec!["serve".into()],
        ));
        match (run.per_output, outputs) {
            (true, Some(outs)) if !outs.is_empty() => {
                for o in outs {
                    planned.push(proc(
                        format!("look:entry:{o}"),
                        name.clone(),
                        scaena.clone(),
                        compat(&run.entry, Some(o)),
                    ));
                }
            }
            _ => planned.push(proc(
                "look:entry".into(),
                name.clone(),
                scaena.clone(),
                compat(&run.entry, None),
            )),
        }
        for (i, s) in run.satellites.iter().enumerate() {
            planned.push(proc(
                format!("look:satellite:{i}"),
                name.clone(),
                scaena.clone(),
                compat(s, None),
            ));
        }
        for (i, cmd) in run.autostart.iter().enumerate() {
            if let Some((prog, args)) = cmd.split_first() {
                planned.push(proc(
                    format!("look:autostart:{i}"),
                    name.clone(),
                    prog.clone(),
                    args.to_vec(),
                ));
            }
        }
    }
}

/// A look's name as the person knows it, its id when it cannot be read.
fn base_name(id: &str) -> String {
    vlook::find(id).map_or_else(|_| id.to_owned(), |l| l.manifest.look.name.clone())
}
