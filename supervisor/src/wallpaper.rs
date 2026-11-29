//! The wallpaper: what each output's wallpaper scene shows, and the
//! pictures it shows, made here at each output's own pixels.
//!
//! A choice is the shell's own (a soft gradient in the accent's family,
//! drawn by the scene, `wallpaper/wallpaper.scn`), a plain colour, or a
//! picture with a fit (cover, contain, center, tile). One choice for every
//! output, or one per output; with `span`, one picture across all of them.
//!
//! A picture is never handed to a scene as it is: it is decoded once here,
//! fitted (cut, scaled, letterboxed, tiled) to the output's size in pixels
//! as it is seen (its mode, turned by its transform), and written to the
//! cache (`$XDG_CACHE_HOME/victi-shell/wallpaper/`). The scene draws that
//! copy over its whole surface, so it is shown pixel for pixel at any scale,
//! fractional too, on a turned output too, and the scene holds a picture the
//! size of its output, not of the file. The work runs on a thread of its
//! own; until it is done the scene keeps what it shows, and then cross-fades.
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
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};
use victi_config::{WallpaperConfig, WallpaperFit, WallpaperMode, WallpaperOutput};

use crate::control::Wallpaper as Order;
use crate::feed::Feed;
use crate::picture::{Fit, Image, Rect, fit_to, parse_hex};
use crate::wl::OutputInfo;

/// What one output shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Choice {
    /// The shell's own.
    #[default]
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
        match o.mode {
            WallpaperMode::Generated => Choice::Generated,
            WallpaperMode::Color => Choice::Color {
                color: o.color.to_string(),
            },
            WallpaperMode::Picture => Choice::Picture {
                path: expand_home(&o.path),
                fit: match o.fit {
                    WallpaperFit::Cover => Fit::Cover,
                    WallpaperFit::Contain => Fit::Contain,
                    WallpaperFit::Center => Fit::Center,
                    WallpaperFit::Tile => Fit::Tile,
                }
                .name()
                .to_owned(),
                background: o.background.map(|c| c.to_string()).unwrap_or_default(),
            },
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
                set(self, output, Choice::Generated);
                Ok(String::new())
            }
            Order::Span(on) => {
                self.span = *on;
                Ok(String::new())
            }
            Order::Show | Order::Reset => Ok(self.describe()),
        }
    }

    pub fn describe(&self) -> String {
        let one = |c: &Choice| match c {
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

/// What a scene is told for a choice that needs no picture made.
pub fn plain_lines(choice: &Choice) -> Option<Vec<String>> {
    match choice {
        Choice::Generated => Some(vec!["fact wall.kind generated".into()]),
        Choice::Color { color } => {
            let mut l = vec!["fact wall.kind color".into()];
            l.extend(colour_lines(parse_hex(color).unwrap_or([0x1e, 0x21, 0x27])));
            Some(l)
        }
        Choice::Picture { .. } => None,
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
    /// The cache file's name: everything that makes the picture.
    pub fn cache_name(&self) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.path.hash(&mut h);
        if let Ok(m) = std::fs::metadata(&self.path) {
            m.len().hash(&mut h);
            m.modified().ok().hash(&mut h);
        }
        self.fit.name().hash(&mut h);
        self.background.hash(&mut h);
        self.px.hash(&mut h);
        if let Some((a, b)) = self.place {
            for v in [a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h] {
                v.to_bits().hash(&mut h);
            }
        }
        format!("{:016x}-{}x{}.png", h.finish(), self.px.0, self.px.1)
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
    let t = img.resized(1, 1);
    [t.rgba[0], t.rgba[1], t.rgba[2]].map(|c| (f64::from(c) * 0.8) as u8)
}

/// Makes the picture of a job (or finds it made), and returns its path.
pub fn make(job: &Job, source: &Image, cache: &Path) -> Result<PathBuf, String> {
    let path = cache.join(job.cache_name());
    if path.is_file() {
        return Ok(path);
    }
    let bg = job.background.unwrap_or_else(|| mean_colour(source));
    let out = fit_to(source, job.px, job.fit, bg, job.place);
    out.save_png(&path, false)?;
    Ok(path)
}

/// The wallpapers of the running shell.
pub struct Wallpapers {
    inner: Mutex<Inner>,
    cache: PathBuf,
    state_file: Option<PathBuf>,
    feeds: Mutex<HashMap<String, Arc<Feed>>>,
    work: Sender<u64>,
}

struct Inner {
    /// `[wallpaper]` of shell.toml.
    base: WallpaperConfig,
    /// What was chosen at run time over `base`, and the `base` it was made over.
    chosen: Option<Chosen>,
    outputs: Vec<OutputInfo>,
    generation: u64,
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
    pub fn new(cache: PathBuf, state_file: Option<PathBuf>) -> Arc<Wallpapers> {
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
            }),
            cache,
            state_file,
            feeds: Mutex::new(HashMap::new()),
            work: tx,
        });
        let weak = Arc::downgrade(&w);
        std::thread::Builder::new()
            .name("wallpaper".into())
            .spawn(move || worker(weak, rx))
            .expect("a thread");
        w.refresh();
        w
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
            if i.base == config && !forgot {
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
                    return Ok(format!("{}\n({from})", i.effective().describe()));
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

    /// What each output's scene should show: the plain choices at once, the
    /// pictures through the worker.
    fn refresh(&self) {
        let (generation, saved, outputs) = {
            let mut i = self.inner.lock().unwrap();
            i.generation += 1;
            (i.generation, i.effective(), i.outputs.clone())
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
    }

    fn current(&self, generation: u64) -> bool {
        self.inner.lock().unwrap().generation == generation
    }
}

fn worker(me: Weak<Wallpapers>, rx: Receiver<u64>) {
    let mut decoded: Option<(PathBuf, std::time::SystemTime, Arc<Image>)> = None;
    while let Ok(mut generation) = rx.recv() {
        // Only the latest asks.
        while let Ok(g) = rx.try_recv() {
            generation = g;
        }
        let Some(w) = me.upgrade() else { return };
        let (saved, outputs) = {
            let i = w.inner.lock().unwrap();
            (i.effective(), i.outputs.clone())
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
            match made {
                Ok(path) => {
                    used.insert(path.clone());
                    if !w.current(generation) {
                        break;
                    }
                    let bg = job.background.unwrap_or([0, 0, 0]);
                    let mut lines = vec![
                        "fact wall.kind picture".to_owned(),
                        format!("text wall.path {}", crate::say::one_line(&path.display().to_string())),
                    ];
                    lines.extend(colour_lines(bg));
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
        // The decoded file is let go: a wallpaper changes seldom.
        decoded = None;
        // What is no longer shown leaves the cache.
        if w.current(generation)
            && let Ok(dir) = std::fs::read_dir(&w.cache)
        {
            for f in dir.flatten() {
                if !used.contains(&f.path()) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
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
        assert_eq!(s.for_output("HDMI-A-1"), &Choice::Generated);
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
        assert_eq!(plain_lines(&Choice::Generated).unwrap(), ["fact wall.kind generated"]);
        assert_eq!(
            plain_lines(&Choice::Color {
                color: "#ff0000".into()
            })
            .unwrap(),
            [
                "fact wall.kind color",
                "fact wall.r 1.0000",
                "fact wall.g 0.0000",
                "fact wall.b 0.0000"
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
        let w = Wallpapers::new(dir.path().join("cache"), Some(dir.path().join("state/wallpaper.json")));
        let feed = w.feed(Some("DP-1"));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated"]);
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
        let again = Wallpapers::new(dir.path().join("cache"), Some(dir.path().join("state/wallpaper.json")));
        assert!(matches!(
            again.inner.lock().unwrap().effective().all,
            Choice::Picture { .. }
        ));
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
        let w = Wallpapers::new(cache, state);
        let feed = w.feed(Some("DP-1"));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated"]);
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.set_config(config("[wallpaper]\nmode = \"color\"\ncolor = \"#ff0000\""));
        assert_eq!(
            feed.snapshot().1,
            [
                "fact wall.kind color",
                "fact wall.r 1.0000",
                "fact wall.g 0.0000",
                "fact wall.b 0.0000"
            ]
        );
        w.set_config(config(
            "[wallpaper.outputs.DP-1]\nmode = \"color\"\ncolor = \"#00ff00\"",
        ));
        assert!(feed.snapshot().1.contains(&"fact wall.g 1.0000".to_owned()));
        w.set_config(WallpaperConfig::default());
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated"]);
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
        let w = Wallpapers::new(cache.clone(), state.clone());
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
        let again = Wallpapers::new(cache.clone(), state.clone());
        let feed2 = again.feed(None);
        again.set_config(config(red));
        assert!(feed2.snapshot().1.contains(&"fact wall.b 1.0000".to_owned()));
        // ... and goes when the [wallpaper] of shell.toml was edited meanwhile.
        let third = Wallpapers::new(cache.clone(), state.clone());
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
        w.order(&Order::Default { output: None }).unwrap();
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated"]);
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
        let w = Wallpapers::new(cache, state);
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
        let w = Wallpapers::new(cache, state);
        let feed = w.feed(Some("DP-1"));
        w.set_outputs(vec![output("DP-1", 0, (40, 20), Transform::Normal, (40, 20))]);
        w.set_config(config(
            "[wallpaper]\nmode = \"picture\"\npath = \"/no/such/wallpaper.jpg\"",
        ));
        // The scene keeps what it shows; nothing was made.
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(feed.snapshot().1, ["fact wall.kind generated"]);
        assert!(
            !dir.path()
                .join("cache")
                .read_dir()
                .is_ok_and(|mut d| d.next().is_some())
        );
    }
}
