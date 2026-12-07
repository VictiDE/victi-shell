//! The wallpaper: what each output's wallpaper scene shows, and the
//! pictures it shows, made here at each output's own pixels.
//!
//! A choice is the picture VictiDE ships (`victi-tide.png`, the default:
//! see [`default_picture`] for where it is found), the shell's own (a soft
//! gradient in the accent's family, drawn by the scene,
//! `wallpaper/wallpaper.scn`), a plain colour, or a picture with a fit
//! (cover, contain, center, tile). One choice for every output, or one per
//! output; with `span`, one picture across all of them. Where the shipped
//! picture is not there (a checkout without it, a stripped install), the
//! default is the shell's own gradient, and the log says so once.
//!
//! A picture is never handed to a scene as it is: it is decoded once here,
//! fitted (cut, scaled, letterboxed, tiled) to the output's size in pixels
//! as it is seen (its mode, turned by its transform), and written to the
//! cache (`$XDG_CACHE_HOME/victi-shell/wallpaper/`). The scene draws that
//! copy over its whole surface, so it is shown pixel for pixel at any scale,
//! fractional too, on a turned output too, and the scene holds a picture the
//! size of its output, not of the file. The work runs on a thread of its
//! own; until it is done the scene keeps what it shows, and then cross-fades.
//! The decoded file is let go as soon as every output has its copy, and the
//! copies stay in the cache (named after the file's path, size and time and
//! the output's size), so the next login shows them without decoding the
//! file again. What is in the cache for a picture no output shows any more
//! goes, but not before a minute has passed since a scene was told it
//! ([`KEEP_TOLD`]): a scene told one picture and then another at once may
//! still be loading the first, and scaena remembers a picture it could not
//! load (a file gone) for as long as the scene runs, so the same copy made
//! again later would never be shown there.
//!
//! The base is `[wallpaper]` of `shell.toml` (read through victi-config, and
//! live: a change applies at once). A choice made at run time (`victi-shell
//! msg wallpaper …`) goes over it and is kept in
//! `$XDG_STATE_HOME/victi-shell/wallpaper.json`, with the `[wallpaper]` it
//! was made over: it holds until `shell.toml`'s `[wallpaper]` changes (the
//! file was edited: what it says is wanted now) or `msg wallpaper reset`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use victi_config::{WallpaperConfig, WallpaperFit, WallpaperMode, WallpaperOutput};

use crate::control::Wallpaper as Order;
use crate::feed::Feed;
use crate::picture::{Fit, Image, Rect, fit_to, parse_hex};
use crate::published;
use crate::wl::OutputInfo;

/// The picture VictiDE ships as its wallpaper, by its file name.
pub const DEFAULT_PICTURE: &str = "victi-tide.png";

/// Where the shipped pictures are, in order: beside the scenes
/// (`PREFIX/share/victi/scenes` → `PREFIX/share/victi/wallpapers`), in them
/// (a victi-shell checkout as the scenes: `victi-shell/wallpapers`), beside
/// this program (`PREFIX/bin/victi-shell` → `PREFIX/share/victi/wallpapers`),
/// the system's.
pub fn picture_dirs(scenes: &Path, exe: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(share) = scenes.parent() {
        out.push(share.join("wallpapers"));
    }
    out.push(scenes.join("wallpapers"));
    if let Some(prefix) = exe.and_then(|e| e.parent()).and_then(|bin| bin.parent()) {
        out.push(prefix.join("share/victi/wallpapers"));
    }
    out.push(PathBuf::from("/usr/share/victi/wallpapers"));
    out
}

/// The shipped default picture, if it is in one of those places.
pub fn default_picture(scenes: &Path, exe: Option<&Path>) -> Option<PathBuf> {
    picture_dirs(scenes, exe)
        .into_iter()
        .map(|d| d.join(DEFAULT_PICTURE))
        .find(|p| p.is_file())
}

/// What one output shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Choice {
    /// The picture VictiDE ships ([`DEFAULT_PICTURE`]), with a fit; the
    /// shell's own where it is not there.
    Default {
        #[serde(default)]
        fit: String,
        #[serde(default)]
        background: String,
    },
    /// The shell's own.
    Generated,
    Color {
        color: String,
    },
    Picture {
        path: String,
        #[serde(default)]
        fit: String,
        /// Where the picture does not reach (contain, center); empty: the
        /// picture's own mean colour.
        #[serde(default)]
        background: String,
    },
}

impl Default for Choice {
    fn default() -> Choice {
        Choice::Default {
            fit: Fit::default().name().to_owned(),
            background: String::new(),
        }
    }
}

/// Every choice, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    pub all: Choice,
    pub outputs: BTreeMap<String, Choice>,
    pub span: bool,
}

/// `~` and `~/…` as the home directory.
fn expand_home(path: &str) -> String {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty());
    match (path.strip_prefix("~/"), path, home) {
        (Some(rest), _, Some(h)) => Path::new(&h).join(rest).display().to_string(),
        (None, "~", Some(h)) => Path::new(&h).display().to_string(),
        _ => path.to_owned(),
    }
}

impl Choice {
    /// What one output's `shell.toml` choice says.
    pub fn from_config(o: &WallpaperOutput) -> Choice {
        let fit = match o.fit {
            WallpaperFit::Cover => Fit::Cover,
            WallpaperFit::Contain => Fit::Contain,
            WallpaperFit::Center => Fit::Center,
            WallpaperFit::Tile => Fit::Tile,
        }
        .name()
        .to_owned();
        let background = o.background.map(|c| c.to_string()).unwrap_or_default();
        match o.mode {
            WallpaperMode::Default => Choice::Default { fit, background },
            WallpaperMode::Generated => Choice::Generated,
            WallpaperMode::Color => Choice::Color {
                color: o.color.to_string(),
            },
            WallpaperMode::Picture => Choice::Picture {
                path: expand_home(&o.path),
                fit,
                background,
            },
        }
    }

    /// What it shows: the shipped picture as a picture of that file, or the
    /// shell's own without one.
    fn resolved(&self, picture: Option<&Path>) -> Choice {
        match (self, picture) {
            (Choice::Default { fit, background }, Some(p)) => Choice::Picture {
                path: p.display().to_string(),
                fit: fit.clone(),
                background: background.clone(),
            },
            (Choice::Default { .. }, None) => Choice::Generated,
            (c, _) => c.clone(),
        }
    }
}

/// A `[wallpaper]` as far as what it shows goes (not whether it runs).
fn shown(c: &WallpaperConfig) -> WallpaperConfig {
    WallpaperConfig {
        enabled: true,
        ..c.clone()
    }
}

impl Saved {
    /// What `[wallpaper]` of shell.toml says.
    pub fn from_config(c: &WallpaperConfig) -> Saved {
        Saved {
            all: Choice::from_config(&c.choice()),
            outputs: c
                .outputs
                .iter()
                .map(|(name, o)| (name.clone(), Choice::from_config(o)))
                .collect(),
            span: c.span,
        }
    }

    pub fn for_output(&self, name: &str) -> &Choice {
        self.outputs.get(name).unwrap_or(&self.all)
    }

    /// The same, with the shipped picture as the file it is (see
    /// [`Choice::resolved`]).
    fn resolved(&self, picture: Option<&Path>) -> Saved {
        Saved {
            all: self.all.resolved(picture),
            outputs: self
                .outputs
                .iter()
                .map(|(o, c)| (o.clone(), c.resolved(picture)))
                .collect(),
            span: self.span,
        }
    }

    /// Whether any output is to show the shipped picture.
    fn wants_default(&self) -> bool {
        std::iter::once(&self.all)
            .chain(self.outputs.values())
            .any(|c| matches!(c, Choice::Default { .. }))
    }

    /// Applies an order; the message for the one who gave it.
    pub fn apply(&mut self, order: &Order) -> Result<String, String> {
        let set = |s: &mut Saved, output: &Option<String>, c: Choice| match output {
            Some(o) => {
                s.outputs.insert(o.clone(), c);
            }
            None => {
                s.all = c;
                s.outputs.clear();
            }
        };
        match order {
            Order::Picture { path, fit, output } => {
                let p = Path::new(path);
                if !p.is_absolute() {
                    return Err(format!("'{path}' is not a full path"));
                }
                let (w, h) = image::ImageReader::open(p)
                    .and_then(|r| r.with_guessed_format())
                    .map_err(|e| format!("{path}: {e}"))?
                    .into_dimensions()
                    .map_err(|e| format!("{path}: not a picture this shell reads ({e})"))?;
                set(
                    self,
                    output,
                    Choice::Picture {
                        path: path.clone(),
                        fit: fit.clone().unwrap_or_default(),
                        background: String::new(),
                    },
                );
                Ok(format!("{path} ({w} × {h})"))
            }
            Order::Color { hex, output } => {
                set(self, output, Choice::Color { color: hex.clone() });
                Ok(String::new())
            }
            Order::Default { output } => {
                set(self, output, Choice::default());
                Ok(String::new())
            }
            Order::Generated { output } => {
                set(self, output, Choice::Generated);
                Ok(String::new())
            }
            Order::Span(on) => {
                self.span = *on;
                Ok(String::new())
            }
            Order::Show | Order::Reset => Ok(self.describe(None)),
        }
    }

    /// In words; `picture` is where the shipped picture is (`None`: not there).
    pub fn describe(&self, picture: Option<&Path>) -> String {
        let one = |c: &Choice| match c {
            Choice::Default { fit, .. } => match picture {
                Some(p) => format!(
                    "VictiDE's own picture, {} ({})",
                    p.display(),
                    Fit::parse(fit).unwrap_or_default().name()
                ),
                None => format!("VictiDE's own picture, which is not installed ({DEFAULT_PICTURE}): the shell's own"),
            },
            Choice::Generated => "the shell's own".to_owned(),
            Choice::Color { color } => color.clone(),
            Choice::Picture { path, fit, .. } => {
                format!("{path} ({})", Fit::parse(fit).unwrap_or_default().name())
            }
        };
        let mut lines = vec![format!(
            "all outputs: {}{}",
            one(&self.all),
            if self.span { ", spanning" } else { "" }
        )];
        for (o, c) in &self.outputs {
            lines.push(format!("{o}: {}", one(c)));
        }
        lines.join("\n")
    }
}

/// The lines for a colour: `fact wall.r 0.1176` and so on.
fn colour_lines(rgb: [u8; 3]) -> Vec<String> {
    ["r", "g", "b"]
        .iter()
        .zip(rgb)
        .map(|(c, v)| format!("fact wall.{c} {:.4}", f64::from(v) / 255.0))
        .collect()
}

/// The last line of everything a scene is told: once the scene hears it,
/// every line before it has arrived (facts reach the scene's logic through
/// its render thread, texts straight away, so a fact said last is heard
/// last), and the logic looks at them all at once.
const TOLD: &str = "fact wall.told true";

/// What a scene is told for a choice that needs no picture made.
pub fn plain_lines(choice: &Choice) -> Option<Vec<String>> {
    match choice {
        Choice::Generated => Some(vec!["fact wall.kind generated".into(), TOLD.into()]),
        Choice::Color { color } => {
            let mut l = vec!["fact wall.kind color".into()];
            l.extend(colour_lines(parse_hex(color).unwrap_or([0x1e, 0x21, 0x27])));
            l.push(TOLD.into());
            Some(l)
        }
        Choice::Picture { .. } | Choice::Default { .. } => None,
    }
}

/// One picture to make: for which output, from what, at what size.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub output: String,
    pub path: PathBuf,
    pub fit: Fit,
    pub background: Option<[u8; 3]>,
    pub px: (u32, u32),
    /// With a spanning picture: this output's rectangle and the whole's.
    pub place: Option<(Rect, Rect)>,
}

impl Job {
    /// What the file is: its path, size and time.
    fn source_key(&self) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.path.hash(&mut h);
        if let Ok(m) = std::fs::metadata(&self.path) {
            m.len().hash(&mut h);
            m.modified().ok().hash(&mut h);
        }
        format!("{:016x}", h.finish())
    }

    /// The cache file's name: everything that makes the picture, the file's
    /// part first (what the cache is cleaned by).
    pub fn cache_name(&self) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.fit.name().hash(&mut h);
        self.background.hash(&mut h);
        self.px.hash(&mut h);
        if let Some((a, b)) = self.place {
            for v in [a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h] {
                v.to_bits().hash(&mut h);
            }
        }
        format!(
            "{}-{:016x}-{}x{}.png",
            self.source_key(),
            h.finish(),
            self.px.0,
            self.px.1
        )
    }
}

/// The pictures to make for these outputs.
pub fn jobs(saved: &Saved, outputs: &[OutputInfo]) -> Vec<Job> {
    let rects: Vec<Rect> = outputs
        .iter()
        .map(|o| {
            Rect::new(
                o.logical.0 as f64,
                o.logical.1 as f64,
                o.logical.2 as f64,
                o.logical.3 as f64,
            )
        })
        .collect();
    let whole = Rect::union(&rects);
    outputs
        .iter()
        .zip(&rects)
        .filter_map(|(o, r)| match saved.for_output(&o.name) {
            Choice::Picture { path, fit, background } => Some(Job {
                output: o.name.clone(),
                path: PathBuf::from(path),
                fit: Fit::parse(fit).unwrap_or_default(),
                background: parse_hex(background),
                px: o.upright_pixels(),
                // Spanning applies to the outputs that show the common picture.
                place: (saved.span && !saved.outputs.contains_key(&o.name)).then(|| (*r, whole.expect("outputs"))),
            }),
            _ => None,
        })
        .collect()
}

/// The mean colour of a picture, a little darker: what is round a contained one.
fn mean_colour(img: &Image) -> [u8; 3] {
    let t = img.scaled_part(0.0, 0.0, f64::from(img.width), f64::from(img.height), 1, 1);
    [t.rgba[0], t.rgba[1], t.rgba[2]].map(|c| (f64::from(c) * 0.8) as u8)
}

/// Makes the picture of a job (or finds it made), and returns its path.
pub fn make(job: &Job, source: &Image, cache: &Path) -> Result<PathBuf, String> {
    let path = cache.join(job.cache_name());
    if path.is_file() {
        return Ok(path);
    }
    // A covered output (or a spanning picture) has nothing round it.
    let bg = match (job.background, job.fit, job.place) {
        (Some(c), _, _) => c,
        (None, Fit::Cover, _) | (None, _, Some(_)) => [0, 0, 0],
        (None, _, None) => mean_colour(source),
    };
    let out = fit_to(source, job.px, job.fit, bg, job.place);
    out.save_png(&path, false)?;
    Ok(path)
}

/// How long the copies of a picture stay in the cache after a scene was
/// last told one of them, once no output shows it.
pub const KEEP_TOLD: Duration = Duration::from_secs(60);

/// The wallpapers of the running shell.
pub struct Wallpapers {
    inner: Mutex<Inner>,
    cache: PathBuf,
    state_file: Option<PathBuf>,
    /// The shipped picture, where it was found at the start.
    picture: Option<PathBuf>,
    /// Whether the log has said the shipped picture is missing.
    told_missing: AtomicBool,
    feeds: Mutex<HashMap<String, Arc<Feed>>>,
    work: Sender<u64>,
    /// [`KEEP_TOLD`] in milliseconds (shorter in the tests).
    keep_told_ms: AtomicU64,
    /// Where the wallpaper is published for the login screen and the lock
    /// (`published.rs`): each root, and whether to make it when missing.
    login_roots: Mutex<Vec<(PathBuf, bool)>>,
    /// Told the picture every output shows whenever it may have changed
    /// (a shell look that draws the wallpaper itself shows the person's
    /// choice with it: [`Wallpapers::set_listener`]).
    listener: Mutex<Option<Listener>>,
}

/// What a shell look runs to show a picture ([`Wallpapers::set_listener`]).
pub type Listener = Box<dyn Fn(&Path) + Send>;

struct Inner {
    /// `[wallpaper]` of shell.toml.
    base: WallpaperConfig,
    /// What was chosen at run time over `base`, and the `base` it was made over.
    chosen: Option<Chosen>,
    outputs: Vec<OutputInfo>,
    generation: u64,
    /// `[wallpaper]`'s `enabled` and `login_screen`: the login screen and
    /// the lock show it too.
    login: bool,
}

/// A run-time choice, as it is kept in the state file: the choices, flat, and
/// the `[wallpaper]` they were made over (a file of an earlier version has
/// none, and takes the one it meets first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Chosen {
    #[serde(flatten)]
    saved: Saved,
    #[serde(default)]
    base: Option<WallpaperConfig>,
}

impl Inner {
    /// What the outputs show: the run-time choice, else shell.toml's.
    fn effective(&self) -> Saved {
        self.chosen
            .as_ref()
            .map_or_else(|| Saved::from_config(&self.base), |c| c.saved.clone())
    }
}

/// The key of the scene with no output named (no window manager).
const NO_OUTPUT: &str = "";

impl Wallpapers {
    /// `picture`: the shipped default picture ([`default_picture`]), `None`
    /// where it is not installed.
    pub fn new(cache: PathBuf, state_file: Option<PathBuf>, picture: Option<PathBuf>) -> Arc<Wallpapers> {
        let chosen: Option<Chosen> = state_file
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok());
        let (tx, rx) = channel();
        let w = Arc::new(Wallpapers {
            inner: Mutex::new(Inner {
                base: WallpaperConfig::default(),
                chosen,
                outputs: Vec::new(),
                generation: 0,
                login: true,
            }),
            cache,
            state_file,
            picture,
            told_missing: AtomicBool::new(false),
            feeds: Mutex::new(HashMap::new()),
            work: tx,
            keep_told_ms: AtomicU64::new(KEEP_TOLD.as_millis() as u64),
            login_roots: Mutex::new(Vec::new()),
            listener: Mutex::new(None),
        });
        let weak = Arc::downgrade(&w);
        std::thread::Builder::new()
            .name("wallpaper".into())
            .spawn(move || worker(weak, rx))
            .expect("a thread");
        w.refresh();
        w
    }

    /// The picture the outputs show, when it is one picture (a choice for
    /// every output, or the first output's): a colour or the shell's own
    /// gradient is none.
    pub fn picture_now(&self) -> Option<PathBuf> {
        let i = self.inner.lock().unwrap();
        let saved = self.shown(&i);
        let choice = i.outputs.first().map_or(&saved.all, |o| saved.for_output(&o.name));
        match choice {
            Choice::Picture { path, .. } => Some(PathBuf::from(path)),
            _ => None,
        }
    }

    /// From now on `listener` is told the picture ([`Self::picture_now`])
    /// at once and after every change of the choice; `None` stops it.
    pub fn set_listener(&self, listener: Option<Listener>) {
        let now = self.picture_now();
        let mut l = self.listener.lock().unwrap();
        *l = listener;
        if let (Some(f), Some(p)) = (l.as_ref(), now) {
            f(&p);
        }
    }

    /// The feed of the wallpaper scene on `output` (`None`: the one with no output named).
    pub fn feed(&self, output: Option<&str>) -> Arc<Feed> {
        let key = output.unwrap_or(NO_OUTPUT).to_owned();
        let feed = self
            .feeds
            .lock()
            .unwrap()
            .entry(key)
            .or_insert_with(|| Arc::new(Feed::default()))
            .clone();
        self.refresh();
        feed
    }

    /// Where to publish the wallpaper for the login screen and the lock:
    /// roots under which `UID/` is written (`published::publish`), each with
    /// whether to make it when it is missing (the session's own; the login
    /// screen's is the system's, made by tmpfiles, and missing where no login
    /// screen is installed).
    pub fn set_login_roots(&self, roots: Vec<(PathBuf, bool)>) {
        *self.login_roots.lock().unwrap() = roots;
        self.refresh();
    }

    pub fn set_outputs(&self, outputs: Vec<OutputInfo>) {
        {
            let mut i = self.inner.lock().unwrap();
            if i.outputs == outputs {
                return;
            }
            i.outputs = outputs;
        }
        self.refresh();
    }

    /// `[wallpaper]` of shell.toml, as it is now. A run-time choice made over
    /// another one is let go: the file was edited, and what it says wins.
    pub fn set_config(&self, config: WallpaperConfig) {
        {
            let mut i = self.inner.lock().unwrap();
            let login = config.enabled && config.login_screen;
            let login_changed = i.login != login;
            i.login = login;
            let config = shown(&config);
            let mut forgot = false;
            if let Some(c) = &mut i.chosen {
                match &c.base {
                    Some(over) if *over != config => forgot = true,
                    Some(_) => {}
                    None => c.base = Some(config.clone()),
                }
            }
            if forgot {
                i.chosen = None;
                if let Some(p) = &self.state_file {
                    let _ = std::fs::remove_file(p);
                }
                eprintln!(
                    "victi-shell: [wallpaper] of shell.toml changed: the choice made with `msg wallpaper` is let go"
                );
            }
            if i.base == config && !forgot && !login_changed {
                return;
            }
            i.base = config;
        }
        self.refresh();
    }

    pub fn order(&self, order: &Order) -> Result<String, String> {
        let answer = {
            let mut i = self.inner.lock().unwrap();
            match order {
                Order::Show => {
                    let from = if i.chosen.is_some() {
                        "chosen with `victi-shell msg wallpaper` (`wallpaper reset` goes back to shell.toml)"
                    } else {
                        "from [wallpaper] of shell.toml"
                    };
                    return Ok(format!("{}\n({from})", i.effective().describe(self.picture.as_deref())));
                }
                Order::Reset => {
                    i.chosen = None;
                    if let Some(p) = &self.state_file {
                        match std::fs::remove_file(p) {
                            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                                return Err(format!("{}: {e}", p.display()));
                            }
                            _ => {}
                        }
                    }
                    String::new()
                }
                _ => {
                    let mut saved = i.effective();
                    let answer = saved.apply(order)?;
                    let chosen = Chosen {
                        saved,
                        base: Some(i.base.clone()),
                    };
                    if let Some(p) = &self.state_file {
                        let json = serde_json::to_string_pretty(&chosen).map_err(|e| e.to_string())?;
                        crate::picture::write_whole(p, json.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))?;
                    }
                    i.chosen = Some(chosen);
                    answer
                }
            }
        };
        self.refresh();
        Ok(answer)
    }

    /// What the outputs show, the shipped picture as its file (or, missing,
    /// the shell's own, said once).
    fn shown(&self, i: &Inner) -> Saved {
        let saved = i.effective();
        if self.picture.is_none() && saved.wants_default() && !self.told_missing.swap(true, Ordering::SeqCst) {
            eprintln!(
                "victi-shell: wallpaper: the default picture {DEFAULT_PICTURE} is not installed \
                 (share/victi/wallpapers/ beside the scenes): showing the shell's own gradient"
            );
        }
        saved.resolved(self.picture.as_deref())
    }

    /// What each output's scene should show: the plain choices at once, the
    /// pictures through the worker.
    fn refresh(&self) {
        let (generation, saved, outputs) = {
            let mut i = self.inner.lock().unwrap();
            i.generation += 1;
            (i.generation, self.shown(&i), i.outputs.clone())
        };
        let feeds = self.feeds.lock().unwrap();
        for (name, feed) in feeds.iter() {
            let choice = if name == NO_OUTPUT {
                outputs.first().map_or(&saved.all, |o| saved.for_output(&o.name))
            } else {
                saved.for_output(name)
            };
            if let Some(lines) = plain_lines(choice) {
                feed.set(lines);
            }
        }
        drop(feeds);
        let _ = self.work.send(generation);
        if let Some(f) = self.listener.lock().unwrap().as_ref()
            && let Some(p) = self.picture_now()
        {
            f(&p);
        }
    }

    fn current(&self, generation: u64) -> bool {
        self.inner.lock().unwrap().generation == generation
    }
}

/// Removes the copies of the pictures no output shows (`used`: their
/// files' keys, [`Job::source_key`]), except those of a picture told to a
/// scene less than `keep` ago (`told`); returns when to look at those again.
fn sweep(cache: &Path, used: &HashSet<String>, told: &HashMap<String, Instant>, keep: Duration) -> Option<Instant> {
    let dir = std::fs::read_dir(cache).ok()?;
    let mut again: Option<Instant> = None;
    for f in dir.flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let key = name.split('-').next().unwrap_or_default();
        if used.contains(key) {
            continue;
        }
        match told.get(key) {
            Some(at) if at.elapsed() < keep => {
                let due = *at + keep;
                again = Some(again.map_or(due, |a| a.min(due)));
            }
            _ => {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    again
}

/// What is published: the wallpaper, and the PNG of a person's own picture.
pub type Publication = (LoginWall, Option<Vec<u8>>);

/// What the login screen and the lock are to show for `choice`: nothing
/// (the shell's own gradient: they have their own), VictiDE's own picture by
/// its name, a colour, or a person's own picture made smaller (the PNG with
/// it). `shipped` is VictiDE's default picture where it is installed.
pub fn login_wall(choice: &Choice, shipped: Option<&Path>) -> Result<Option<Publication>, String> {
    let fit_of = |fit: &str| match Fit::parse(fit).unwrap_or_default() {
        Fit::Contain | Fit::Center => published::Fit::Contain,
        Fit::Cover | Fit::Tile => published::Fit::Cover,
    };
    let builtin = |name: &str, fit: &str, background: &str| LoginWall::Builtin {
        name: name.to_owned(),
        fit: fit_of(fit),
        background: parse_hex(background).unwrap_or([0, 0, 0]),
    };
    Ok(match choice {
        Choice::Generated => None,
        Choice::Default { fit, background } => shipped.map(|p| {
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            (builtin(&name, fit, background), None)
        }),
        Choice::Color { color } => Some((LoginWall::Color(parse_hex(color).unwrap_or([0x1e, 0x21, 0x27])), None)),
        Choice::Picture { path, fit, background } => {
            if let Some(name) = shipped_name(Path::new(path), shipped) {
                return Ok(Some((builtin(&name, fit, background), None)));
            }
            let img = Image::open(Path::new(path))?;
            let small = img.thumbnail(published::PUBLISH_BOX.0, published::PUBLISH_BOX.1);
            drop(img);
            let fit = fit_of(fit);
            let background = parse_hex(background).unwrap_or_else(|| match fit {
                published::Fit::Contain => mean_colour(&small),
                published::Fit::Cover => [0, 0, 0],
            });
            let png = small.encode_png(false)?;
            Some((LoginWall::Picture { fit, background }, Some(png)))
        }
    })
}

pub use crate::published::Wall as LoginWall;

/// The name of one of VictiDE's own wallpapers if `path` is one of them, in
/// the shipped picture's directory (or the system's).
fn shipped_name(path: &Path, shipped: Option<&Path>) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    if path.extension()? != "png" || !published::BUILTIN.contains(&stem) {
        return None;
    }
    let dir = std::fs::canonicalize(path.parent()?).ok()?;
    let mut known = vec![PathBuf::from("/usr/share/victi/wallpapers")];
    known.extend(shipped.and_then(Path::parent).map(Path::to_path_buf));
    known
        .iter()
        .filter_map(|d| std::fs::canonicalize(d).ok())
        .any(|d| d == dir)
        .then(|| stem.to_owned())
}

/// Publishes the first output's wallpaper for the login screen and the lock
/// (or takes it back, with `login_screen = false`), once for each change:
/// `last` is what was published last, and the answer what is now.
fn publish_login(w: &Wallpapers, saved: &Saved, outputs: &[OutputInfo], last: Option<String>) -> Option<String> {
    let roots = w.login_roots.lock().unwrap().clone();
    if roots.is_empty() {
        return last;
    }
    let on = w.inner.lock().unwrap().login;
    let choice = outputs
        .first()
        .map_or(&saved.all, |o| saved.for_output(&o.name))
        .clone();
    let source = match &choice {
        Choice::Picture { path, .. } => std::fs::metadata(path)
            .map(|m| format!("{} {:?}", m.len(), m.modified().ok()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let key = format!("{on}|{choice:?}|{source}|{roots:?}");
    if last.as_deref() == Some(key.as_str()) {
        return last;
    }
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let wall = if on {
        login_wall(&choice, w.picture.as_deref())
    } else {
        Ok(None)
    };
    let wall = match wall {
        Ok(wall) => wall,
        Err(e) => {
            eprintln!("victi-shell: wallpaper for the login screen: {e}");
            return Some(key);
        }
    };
    for (root, make) in &roots {
        if *make && wall.is_some() {
            let _ = std::fs::create_dir_all(root);
        }
        let done = match &wall {
            Some((wall, png)) => published::publish(root, uid, wall, png.as_deref()).map(|_| ()),
            None => published::unpublish(root, uid),
        };
        if let Err(e) = done {
            eprintln!("victi-shell: wallpaper for the login screen: {e}");
        }
    }
    Some(key)
}

fn worker(me: Weak<Wallpapers>, rx: Receiver<u64>) {
    let mut decoded: Option<(PathBuf, std::time::SystemTime, Arc<Image>)> = None;
    // When a scene was last told each picture's copy, by the file's key.
    let mut told: HashMap<String, Instant> = HashMap::new();
    // What the last whole pass showed (its generation, the files' keys), and
    // when the copies kept for a while are looked at again.
    let mut shown: Option<(u64, HashSet<String>)> = None;
    let mut sweep_at: Option<Instant> = None;
    // What was last published for the login screen (`publish_login`).
    let mut published: Option<String> = None;
    loop {
        let asked = match sweep_at {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(g) => Some(g),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(g) => Some(g),
                Err(_) => return,
            },
        };
        let Some(mut generation) = asked else {
            // Only the cleaning put off; with a newer pass coming, that one cleans.
            let Some(w) = me.upgrade() else { return };
            let keep = Duration::from_millis(w.keep_told_ms.load(Ordering::Relaxed));
            sweep_at = match &shown {
                Some((g, used)) if w.current(*g) => sweep(&w.cache, used, &told, keep),
                _ => None,
            };
            told.retain(|_, at| at.elapsed() < keep);
            continue;
        };
        // Only the latest asks.
        while let Ok(g) = rx.try_recv() {
            generation = g;
        }
        let Some(w) = me.upgrade() else { return };
        let (saved, outputs) = {
            let i = w.inner.lock().unwrap();
            (w.shown(&i), i.outputs.clone())
        };
        let mut used = HashSet::new();
        for job in jobs(&saved, &outputs) {
            if !w.current(generation) {
                break;
            }
            let mtime = std::fs::metadata(&job.path).and_then(|m| m.modified()).ok();
            let cached = w.cache.join(job.cache_name());
            let source = if cached.is_file() {
                None
            } else {
                match &decoded {
                    Some((p, t, img)) if *p == job.path && Some(*t) == mtime => Some(img.clone()),
                    _ => match Image::open(&job.path) {
                        Ok(img) => {
                            let img = Arc::new(img);
                            decoded = mtime.map(|t| (job.path.clone(), t, img.clone()));
                            Some(img)
                        }
                        Err(e) => {
                            eprintln!("victi-shell: wallpaper: {e}");
                            continue;
                        }
                    },
                }
            };
            let made = match &source {
                Some(src) => make(&job, src, &w.cache),
                None => Ok(cached),
            };
            used.insert(job.source_key());
            match made {
                Ok(path) => {
                    if !w.current(generation) {
                        break;
                    }
                    let bg = job.background.unwrap_or([0, 0, 0]);
                    let mut lines = vec![
                        "fact wall.kind picture".to_owned(),
                        format!("text wall.path {}", crate::say::one_line(&path.display().to_string())),
                    ];
                    lines.extend(colour_lines(bg));
                    lines.push(TOLD.into());
                    told.insert(job.source_key(), Instant::now());
                    let feeds = w.feeds.lock().unwrap();
                    if let Some(f) = feeds.get(&job.output) {
                        f.set(lines.clone());
                    }
                    if outputs.first().is_some_and(|o| o.name == job.output)
                        && let Some(f) = feeds.get(NO_OUTPUT)
                    {
                        f.set(lines);
                    }
                }
                Err(e) => eprintln!("victi-shell: wallpaper for {}: {e}", job.output),
            }
        }
        // The decoded file is let go: a wallpaper changes seldom. And the
        // memory it took goes back to the system (glibc keeps what a thread
        // freed for that thread otherwise: some 20 MB for the rest of the
        // session after one 3840 × 2160 picture).
        if decoded.take().is_some() {
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            // SAFETY: malloc_trim only gives back memory nothing holds.
            unsafe {
                libc::malloc_trim(0);
            }
        }
        // The copies of a picture no output shows leave the cache (a minute
        // after a scene was last told one: [`KEEP_TOLD`]); those of one
        // still shown stay at every size (an output unplugged and plugged in
        // again). Not before the outputs are known: at the start that would
        // be all of them, and the next login would decode again.
        if w.current(generation) && !outputs.is_empty() {
            let effective = w.inner.lock().unwrap().effective();
            published = publish_login(&w, &effective, &outputs, published);
            let keep = Duration::from_millis(w.keep_told_ms.load(Ordering::Relaxed));
            sweep_at = sweep(&w.cache, &used, &told, keep);
            told.retain(|_, at| at.elapsed() < keep);
            shown = Some((generation, used));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wl::Transform;

    fn output(name: &str, x: i32, mode: (i32, i32), t: Transform, logical: (i32, i32)) -> OutputInfo {
        OutputInfo {
            name: name.into(),
            mode,
            transform: t,
            logical: (x, 0, logical.0, logical.1),
            make: String::new(),
            model: String::new(),
        }
    }

    #[test]
    fn orders_change_what_is_kept() {
        let mut s = Saved::default();
        s.apply(&Order::Color {
            hex: "#102030".into(),
            output: Some("DP-1".into()),
        })
        .unwrap();
        assert_eq!(
            s.for_output("DP-1"),
            &Choice::Color {
                color: "#102030".into()
            }
        );
        assert_eq!(s.for_output("HDMI-A-1"), &Choice::default());
        // A choice for all outputs replaces the outputs' own.
        s.apply(&Order::Default { output: None }).unwrap();
        assert!(s.outputs.is_empty());
        assert!(
            s.apply(&Order::Picture {
                path: "rel.jpg".into(),
                fit: None,
                output: None
            })
            .is_err()
        );
        assert!(
            s.apply(&Order::Picture {
                path: "/nonexistent.jpg".into(),
                fit: None,
                output: None
            })
            .is_err()
        );
    }

    #[test]
    fn a_picture_order_checks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.png");
        Image::filled(8, 4, [1, 2, 3]).save_png(&p, true).unwrap();
        let mut s = Saved::default();
        let said = s
            .apply(&Order::Picture {
                path: p.display().to_string(),
                fit: Some("contain".into()),
                output: None,
            })
            .unwrap();
        assert!(said.contains("8 × 4"));
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&json).unwrap(), s);
    }

    #[test]
    fn plain_choices_are_lines() {
        assert_eq!(
            plain_lines(&Choice::Generated).unwrap(),
            ["fact wall.kind generated", TOLD]
        );
        assert_eq!(
            plain_lines(&Choice::Color {
                color: "#ff0000".into()
            })
            .unwrap(),
            [
                "fact wall.kind color",
                "fact wall.r 1.0000",
                "fact wall.g 0.0000",
                "fact wall.b 0.0000",
                TOLD
            ]
        );
    }

    #[test]
    fn a_picture_is_made_at_the_outputs_own_pixels() {
        let outputs = [
            // A 4K panel at scale 1.5, and a 1080p one turned to portrait.
            output("DP-1", 0, (3840, 2160), Transform::Normal, (2560, 1440)),
            output("HDMI-A-1", 2560, (1920, 1080), Transform::Rot90, (1080, 1920)),
        ];
        let mut s = Saved {
            all: Choice::Picture {
                path: "/w.jpg".into(),
                fit: "cover".into(),
                background: String::new(),
            },
            ..Saved::default()
        };
        let j = jobs(&s, &outputs);
        assert_eq!(j.len(), 2);
        assert_eq!(j[0].px, (3840, 2160));
        assert_eq!(j[1].px, (1080, 1920), "the portrait one is made upright");
        assert!(j.iter().all(|j| j.place.is_none()));
        assert_ne!(j[0].cache_name(), j[1].cache_name());
        // Spanning: each gets its part of the whole layout.
        s.span = true;
        let j = jobs(&s, &outputs);
        let (me, all) = j[1].place.unwrap();
        assert_eq!(me, Rect::new(2560.0, 0.0, 1080.0, 1920.0));
        assert_eq!(all, Rect::new(0.0, 0.0, 3640.0, 1920.0));
        // An output with a choice of its own does not span.
        s.outputs.insert("DP-1".into(), Choice::Generated);
        assert_eq!(jobs(&s, &outputs).len(), 1);
    }

    #[test]
    fn the_worker_makes_the_picture_and_tells_the_scene() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.png");
        Image::filled(64, 32, [200, 10, 10]).save_png(&src, true).unwrap();
        let w = Wallpapers::new(
            dir.path().join("cache"),
            Some(dir.path().join("state/wallpaper.json")),
            None,
        );
        let feed = w.feed(Some("DP-1"));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (20, 10))]);
        w.order(&Order::Picture {
            path: src.display().to_string(),
            fit: None,
            output: None,
        })
        .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !feed.snapshot().1.iter().any(|l| l.starts_with("text wall.path")) {
            assert!(std::time::Instant::now() < end, "no picture made");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let lines = feed.snapshot().1;
        let path = lines.iter().find_map(|l| l.strip_prefix("text wall.path ")).unwrap();
        let made = Image::open(Path::new(path)).unwrap();
        assert_eq!((made.width, made.height), (40, 20));
        assert!(dir.path().join("state/wallpaper.json").is_file(), "the choice is kept");
        // Kept across a restart.
        let again = Wallpapers::new(
            dir.path().join("cache"),
            Some(dir.path().join("state/wallpaper.json")),
            None,
        );
        assert!(matches!(
            again.inner.lock().unwrap().effective().all,
            Choice::Picture { .. }
        ));
    }

    /// The first output's wallpaper is published for the login screen and the
    /// lock: a colour as it is, VictiDE's own by name, a person's own picture
    /// as a smaller PNG copy; `login_screen = false` takes it back.
    #[test]
    fn the_wallpaper_is_published_for_the_login_screen_and_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../wallpapers/victi-tide.png");
        let w = Wallpapers::new(cache, state, Some(shipped.clone()));
        let own = dir.path().join("own");
        let public = dir.path().join("public");
        std::fs::create_dir(&public).unwrap();
        w.set_login_roots(vec![(own.clone(), true), (public.clone(), false)]);
        w.set_outputs(vec![
            output("DP-1", 0, (200, 100), Transform::Normal, (200, 100)),
            output("HDMI-A-1", 200, (100, 100), Transform::Normal, (100, 100)),
        ]);
        // SAFETY: getuid cannot fail.
        let uid = unsafe { libc::getuid() };
        let wait = |root: &Path, want: &dyn Fn(&Option<published::Found>) -> bool| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                let got = published::read(root, uid).unwrap();
                if want(&got) {
                    return got;
                }
                assert!(std::time::Instant::now() < end, "never published as wanted: {got:?}");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        // By default: VictiDE's own picture, by name, for both.
        for root in [&own, &public] {
            let got = wait(root, &|f| f.is_some());
            assert_eq!(
                got.unwrap().wall,
                LoginWall::Builtin {
                    name: "victi-tide".into(),
                    fit: published::Fit::Cover,
                    background: [0, 0, 0]
                }
            );
        }
        // The first output's own colour.
        w.set_config(config(
            "[wallpaper]\nmode = \"color\"\ncolor = \"#102030\"\n[wallpaper.outputs.HDMI-A-1]\nmode = \"generated\"",
        ));
        wait(&public, &|f| {
            f.as_ref()
                .is_some_and(|f| f.wall == LoginWall::Color([0x10, 0x20, 0x30]))
        });
        // A picture of one's own: a copy, made smaller, never the file.
        let src = dir.path().join("photo.png");
        Image::filled(3000, 1000, [10, 200, 10]).save_png(&src, true).unwrap();
        w.set_config(config(&format!(
            "[wallpaper]\nmode = \"picture\"\npath = \"{}\"\nfit = \"contain\"",
            src.display()
        )));
        let got = wait(&public, &|f| {
            f.as_ref().is_some_and(|f| matches!(f.wall, LoginWall::Picture { .. }))
        })
        .unwrap();
        assert_eq!(
            got.wall,
            LoginWall::Picture {
                fit: published::Fit::Contain,
                background: [8, 160, 8]
            }
        );
        let png = got.picture.unwrap();
        assert_eq!(published::png_size(&png), Ok((2560, 853)));
        assert_ne!(png, std::fs::read(&src).unwrap());
        // The shipped pictures named as such are published by name.
        w.set_config(config(&format!(
            "[wallpaper]\nmode = \"picture\"\npath = \"{}\"",
            shipped.with_file_name("victi-blinds.png").display()
        )));
        wait(&own, &|f| {
            f.as_ref()
                .is_some_and(|f| matches!(&f.wall, LoginWall::Builtin { name, .. } if name == "victi-blinds"))
        });
        assert!(!own.join(uid.to_string()).join(published::PICTURE).exists());
        // Off: taken back from both.
        w.set_config(config("[wallpaper]\nlogin_screen = false"));
        wait(&own, &|f| f.is_none());
        wait(&public, &|f| f.is_none());
        assert!(!public.join(uid.to_string()).exists());
        // The shell's own gradient: nothing to publish (both have their own).
        let choice = Choice::Generated;
        assert!(login_wall(&choice, Some(&shipped)).unwrap().is_none());
        assert!(login_wall(&Choice::default(), None).unwrap().is_none());
    }

    fn config(toml: &str) -> WallpaperConfig {
        let c: victi_config::ShellConfig =
            victi_config::load_str(Path::new("shell.toml"), toml).expect("a good shell.toml");
        c.wallpaper
    }

    fn cache_and_state(dir: &Path) -> (PathBuf, Option<PathBuf>) {
        (dir.join("cache"), Some(dir.join("state/wallpaper.json")))
    }

    #[test]
    fn shell_toml_says_what_each_output_shows() {
        let c = config(
            "[wallpaper]\nmode = \"picture\"\npath = \"/p/a.jpg\"\nfit = \"contain\"\nbackground = \"#102030\"\nspan = true\n\
             [wallpaper.outputs.DP-1]\nmode = \"color\"\ncolor = \"#336699\"\n\
             [wallpaper.outputs.eDP-1]\nmode = \"picture\"\npath = \"/p/b.png\"\nfit = \"tile\"\n",
        );
        let s = Saved::from_config(&c);
        assert!(s.span);
        assert_eq!(
            s.all,
            Choice::Picture {
                path: "/p/a.jpg".into(),
                fit: "contain".into(),
                background: "#102030".into()
            }
        );
        assert_eq!(
            s.for_output("DP-1"),
            &Choice::Color {
                color: "#336699".into()
            }
        );
        assert_eq!(
            s.for_output("eDP-1"),
            &Choice::Picture {
                path: "/p/b.png".into(),
                fit: "tile".into(),
                background: String::new()
            }
        );
        assert_eq!(
            s.for_output("HDMI-A-1"),
            &s.all,
            "an output without a choice of its own"
        );
        // The default file is the shell's own wallpaper.
        assert_eq!(Saved::from_config(&WallpaperConfig::default()), Saved::default());
    }

    #[test]
    fn a_tilde_is_the_home_directory() {
        let home = std::env::var("HOME").expect("a home");
        let c = config("[wallpaper]\nmode = \"picture\"\npath = \"~/Pictures/w.png\"");
        assert_eq!(
            Saved::from_config(&c).all,
            Choice::Picture {
                path: format!("{home}/Pictures/w.png"),
                fit: "cover".into(),
                background: String::new()
            }
        );
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("/a/~/b"), "/a/~/b");
        assert_eq!(expand_home("~x/b"), "~x/b");
    }

    #[test]
    fn the_scene_follows_shell_toml_live() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let w = Wallpapers::new(cache, state, None);
        let feed = w.feed(Some("DP-1"));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#ff0000\""));
        assert_eq!(
            feed.snapshot().1,
            [
                "fact wall.kind color",
                "fact wall.r 1.0000",
                "fact wall.g 0.0000",
                "fact wall.b 0.0000",
                TOLD
            ]
        );
        w.set_config(config(
            "[wallpaper.outputs.DP-1]\nmode = \"color\"\ncolor = \"#00ff00\"",
        ));
        assert!(feed.snapshot().1.contains(&"fact wall.g 1.0000".to_owned()));
        w.set_config(WallpaperConfig::default());
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        assert!(
            !dir.path().join("state/wallpaper.json").exists(),
            "shell.toml is not copied to the state file"
        );
    }

    #[test]
    fn a_run_time_choice_goes_over_shell_toml_until_it_changes_or_is_reset() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let state_file = dir.path().join("state/wallpaper.json");
        let w = Wallpapers::new(cache.clone(), state.clone(), None);
        let feed = w.feed(None);
        let red = "[wallpaper]\nmode = \"color\"\ncolor = \"#ff0000\"";
        w.set_config(config(red));
        assert!(feed.snapshot().1.contains(&"fact wall.r 1.0000".to_owned()));
        // The order starts from what shell.toml says: span and the rest stay.
        w.order(&Order::Color {
            hex: "#0000ff".into(),
            output: None,
        })
        .unwrap();
        assert!(feed.snapshot().1.contains(&"fact wall.b 1.0000".to_owned()));
        assert!(state_file.is_file());
        let shown = w.order(&Order::Show).unwrap();
        assert!(shown.contains("#0000ff") && shown.contains("chosen with"), "{shown}");
        // Other keys of the file changing does not undo it ([wallpaper] is the same, `enabled` aside).
        w.set_config(config(&format!("{red}\nenabled = false")));
        assert!(feed.snapshot().1.contains(&"fact wall.b 1.0000".to_owned()));
        assert!(state_file.is_file());
        // It holds over a restart while shell.toml is as it was ...
        let again = Wallpapers::new(cache.clone(), state.clone(), None);
        let feed2 = again.feed(None);
        again.set_config(config(red));
        assert!(feed2.snapshot().1.contains(&"fact wall.b 1.0000".to_owned()));
        // ... and goes when the [wallpaper] of shell.toml was edited meanwhile.
        let third = Wallpapers::new(cache.clone(), state.clone(), None);
        let feed3 = third.feed(None);
        third.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#00ff00\""));
        assert!(
            feed3.snapshot().1.contains(&"fact wall.g 1.0000".to_owned()),
            "{:?}",
            feed3.snapshot().1
        );
        assert!(!state_file.exists(), "the choice that no longer holds is not kept");
        // The first one, edited while running.
        w.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#00ffff\""));
        assert!(feed.snapshot().1.contains(&"fact wall.g 1.0000".to_owned()));
        // A new choice, and `reset`.
        w.order(&Order::Generated { output: None }).unwrap();
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        assert!(state_file.is_file());
        w.order(&Order::Reset).unwrap();
        assert!(!state_file.exists());
        assert!(feed.snapshot().1.contains(&"fact wall.b 1.0000".to_owned()));
        assert!(
            w.order(&Order::Show)
                .unwrap()
                .contains("from [wallpaper] of shell.toml")
        );
        // Reset with nothing chosen is fine.
        w.order(&Order::Reset).unwrap();
    }

    #[test]
    fn a_state_file_of_the_stop_gap_days_is_read_and_takes_the_first_config() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        std::fs::create_dir_all(dir.path().join("state")).unwrap();
        // The shape before shell.toml had a section: no `base` in it.
        std::fs::write(
            dir.path().join("state/wallpaper.json"),
            r##"{"all":{"kind":"color","color":"#112233"},"outputs":{},"span":false}"##,
        )
        .unwrap();
        let w = Wallpapers::new(cache, state, None);
        let feed = w.feed(None);
        w.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#ff0000\""));
        assert!(
            feed.snapshot().1.contains(&"fact wall.r 0.0667".to_owned()),
            "{:?}",
            feed.snapshot().1
        );
        // From here on it is over that config: editing it lets the choice go.
        w.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#ff00ff\""));
        assert!(feed.snapshot().1.contains(&"fact wall.r 1.0000".to_owned()));
    }

    #[test]
    fn a_missing_picture_is_a_runtime_matter_not_a_failure_to_start() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let w = Wallpapers::new(cache, state, None);
        let feed = w.feed(Some("DP-1"));
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.set_config(config(
            "[wallpaper]\nmode = \"picture\"\npath = \"/no/such/wallpaper.jpg\"",
        ));
        // The scene keeps what it shows; nothing was made.
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        assert!(
            !dir.path()
                .join("cache")
                .read_dir()
                .is_ok_and(|mut d| d.next().is_some())
        );
    }

    /// Waits for the scene's feed to name a picture, and gives its path.
    fn picture_said(feed: &Feed) -> PathBuf {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(p) = feed.snapshot().1.iter().find_map(|l| l.strip_prefix("text wall.path ")) {
                return PathBuf::from(p);
            }
            assert!(std::time::Instant::now() < end, "no picture: {:?}", feed.snapshot().1);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn the_shipped_picture_is_where_the_shell_is_installed_or_checked_out() {
        let dirs = picture_dirs(
            Path::new("/opt/v/share/victi/scenes"),
            Some(Path::new("/x/bin/victi-shell")),
        );
        assert_eq!(
            dirs,
            [
                PathBuf::from("/opt/v/share/victi/wallpapers"),
                "/opt/v/share/victi/scenes/wallpapers".into(),
                "/x/share/victi/wallpapers".into(),
                "/usr/share/victi/wallpapers".into(),
            ]
        );
        // This checkout has it, as the e2e test runs it (`--scenes` the checkout).
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let found = default_picture(checkout, None).expect("wallpapers/victi-tide.png in the checkout");
        assert_eq!(found, checkout.join("wallpapers").join(DEFAULT_PICTURE));
        // An installed tree: beside the scenes.
        let dir = tempfile::tempdir().unwrap();
        let scenes = dir.path().join("share/victi/scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::create_dir_all(dir.path().join("share/victi/wallpapers")).unwrap();
        let tide = dir.path().join("share/victi/wallpapers").join(DEFAULT_PICTURE);
        std::fs::write(&tide, b"x").unwrap();
        assert_eq!(default_picture(&scenes, None), Some(tide));
    }

    /// A picture a scene was told stays in the cache a while after another
    /// choice: the scene may still be loading it, and a file gone is one
    /// scaena would not show there again, even made anew. Then it goes.
    #[test]
    fn a_picture_just_told_is_not_taken_from_the_cache_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.png");
        Image::filled(64, 32, [200, 10, 10]).save_png(&src, true).unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let w = Wallpapers::new(cache.clone(), state, None);
        w.keep_told_ms.store(1500, Ordering::Relaxed);
        let feed = w.feed(Some("DP-1"));
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.order(&Order::Picture {
            path: src.display().to_string(),
            fit: None,
            output: None,
        })
        .unwrap();
        let made = picture_said(&feed);
        // Another choice at once: the copy is kept a while…
        w.order(&Order::Generated { output: None }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        assert!(made.is_file(), "the copy just told is not taken away at once");
        // …and then goes, with nothing else asked.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while made.exists() {
            assert!(
                std::time::Instant::now() < end,
                "the copy of a picture not shown stays for good"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn by_default_every_output_shows_the_shipped_picture_covering_it() {
        let dir = tempfile::tempdir().unwrap();
        let tide = dir.path().join(DEFAULT_PICTURE);
        Image::filled(64, 32, [10, 120, 110]).save_png(&tide, true).unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let w = Wallpapers::new(cache, state, Some(tide.clone()));
        let feeds = [w.feed(Some("DP-1")), w.feed(Some("DP-2"))];
        w.set_outputs(vec![
            output("DP-1", 0, (40, 20), Transform::Normal, (40, 20)),
            output("DP-2", 40, (30, 30), Transform::Normal, (30, 30)),
        ]);
        // No [wallpaper] of the user's: shell.toml's defaults.
        w.set_config(config(""));
        for (feed, size) in feeds.iter().zip([(40, 20), (30, 30)]) {
            let made = Image::open(&picture_said(feed)).unwrap();
            assert_eq!(
                (made.width, made.height),
                size,
                "made at the output's pixels, covering it"
            );
            assert_eq!(&made.rgba[..4], &[10, 120, 110, 255]);
        }
        let said = w.order(&Order::Show).unwrap();
        assert!(
            said.contains("VictiDE's own picture") && said.contains("(cover)"),
            "{said}"
        );
        // `generated` in the file keeps the gradient.
        w.set_config(config("[wallpaper]\nmode = \"generated\""));
        assert_eq!(feeds[0].snapshot().1, ["fact wall.kind generated", TOLD]);
        // `msg wallpaper default` is the shipped picture, `generated` the
        // gradient, and `reset` goes back to the file.
        w.order(&Order::Default {
            output: Some("DP-2".into()),
        })
        .unwrap();
        picture_said(&feeds[1]);
        assert_eq!(feeds[0].snapshot().1, ["fact wall.kind generated", TOLD]);
        w.order(&Order::Reset).unwrap();
        assert_eq!(feeds[1].snapshot().1, ["fact wall.kind generated", TOLD]);
        w.set_config(config(""));
        w.order(&Order::Generated { output: None }).unwrap();
        assert_eq!(feeds[0].snapshot().1, ["fact wall.kind generated", TOLD]);
        w.order(&Order::Reset).unwrap();
        picture_said(&feeds[0]);
    }

    #[test]
    fn without_the_shipped_picture_the_default_is_the_gradient() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let w = Wallpapers::new(cache, state, None);
        let feed = w.feed(Some("DP-1"));
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.set_config(config(""));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
        assert!(w.told_missing.load(Ordering::SeqCst), "said in the log");
        assert!(w.order(&Order::Show).unwrap().contains("not installed"));
        // Said once only.
        w.set_config(config("[wallpaper]\nfit = \"contain\""));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated", TOLD]);
    }

    #[test]
    fn the_next_login_finds_the_pictures_made_and_does_not_decode_again() {
        let dir = tempfile::tempdir().unwrap();
        let tide = dir.path().join(DEFAULT_PICTURE);
        Image::filled(64, 32, [10, 120, 110]).save_png(&tide, true).unwrap();
        let (cache, state) = cache_and_state(dir.path());
        let outputs = || vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))];
        let first = Wallpapers::new(cache.clone(), state.clone(), Some(tide.clone()));
        let feed = first.feed(Some("DP-1"));
        first.set_outputs(outputs());
        let made = picture_said(&feed);
        drop((first, feed));
        // A copy of another picture, and of this one at a size no output has now.
        let stale = cache.join("0123456789abcdef-0000000000000000-8x8.png");
        Image::filled(8, 8, [0; 3]).save_png(&stale, true).unwrap();
        let name = made.file_name().unwrap().to_string_lossy().into_owned();
        let other_size = cache.join(name.replacen("-40x20.png", "-99x99.png", 1));
        assert_ne!(other_size, made);
        std::fs::copy(&made, &other_size).unwrap();
        let before = std::fs::metadata(&made).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));

        // The next login: nothing is known of the outputs at first.
        let next = Wallpapers::new(cache.clone(), state, Some(tide));
        let feed = next.feed(Some("DP-1"));
        next.set_config(config(""));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(made.is_file(), "the copies are not let go before the outputs are known");
        next.set_outputs(outputs());
        assert_eq!(picture_said(&feed), made);
        assert_eq!(
            std::fs::metadata(&made).unwrap().modified().unwrap(),
            before,
            "the copy made at the last login is shown as it is"
        );
        // Cleaning: the other picture's copy goes, this one's stay.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while stale.exists() {
            assert!(std::time::Instant::now() < end, "the copy of a picture not shown stays");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(other_size.is_file(), "this picture's copy at another size stays");
    }
}
