//! The applied look's places and items (victi-config's `arrange`): the
//! table in effect, the plugins' arrangements and the person's, worked out
//! and told to the scenes that draw them as data (`text arrange.PLACE`,
//! `fact arr.ITEM`), one feed per part. Nothing here wakes at rest: the
//! work is done when victi.toml, shell.toml, the look or a plugin's
//! arrangement or indicator changes, and a feed moves only when its lines
//! do.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use victi_config::arrange::{self, Arrangement, Layer, Live, Owner, Resolved, Table};
use victi_config::settings::arrangement::ArrangeContext;

use crate::feed::Feed;
use crate::scenefile;

/// What the places are worked out from.
#[derive(Default)]
struct State {
    /// The look applied: its id and name.
    look: String,
    name: String,
    /// The table in effect; `None` under a shell look (its shell is its own).
    table: Option<Table>,
    /// The look's own default arrangement (a derived look's).
    look_default: Option<Arrangement>,
    layers: Vec<Layer>,
    live: Live,
    /// The person's arrangement of this look, as victi.toml has it.
    person: Arrangement,
    /// What was worked out last, and the notes already said.
    resolved: Resolved,
    said: Vec<String>,
    /// What Settings was told last (`arrange.toml` in the runtime dir).
    told: Option<String>,
}

#[derive(Default)]
pub struct Places {
    state: Mutex<State>,
    /// One feed per part (`bar`, `session`, …), made when first asked.
    feeds: Mutex<BTreeMap<String, Arc<Feed>>>,
}

/// The table in effect for a look: VictiDE's own (`lib/places.toml` of the
/// shell's scenes, the bar's defaults from shell.toml), without the parts a
/// `parts` look replaces, with the look's own `places.toml`. A shell look:
/// none. What cannot be read is said and left out (VictiDE's own then).
pub fn table_for(scenes: &Path, look: &victi_config::look::Look, bar: &victi_config::BarConfig) -> Option<Table> {
    use victi_config::look::Kind;
    let m = &look.manifest;
    if m.look.kind == Kind::Shell {
        return None;
    }
    let shell = Table::load(&scenes.join("lib"), &Owner::Shell)
        .map_err(|e| eprintln!("victi-shell: places: {e}"))
        .unwrap_or_default()
        .with_bar_modules(bar);
    let replaced: Vec<String> = m.parts.keys().cloned().collect();
    let own = match (&look.dir, m.look.kind) {
        (Some(dir), Kind::Parts) => Table::load(dir, &Owner::Look { parts: &replaced })
            .map_err(|e| eprintln!("victi-shell: look {}: places: {e}", m.look.id))
            .ok(),
        _ => None,
    };
    Some(Table::effective(&shell, own.as_ref(), &replaced))
}

impl Places {
    /// The look applied, its table and its own default arrangement.
    pub fn set_look(&self, id: &str, name: &str, table: Option<Table>, look_default: Option<Arrangement>) {
        let mut s = self.state.lock().unwrap();
        s.look = id.to_owned();
        s.name = name.to_owned();
        s.table = table;
        s.look_default = look_default;
    }

    /// The person's arrangements (victi.toml's `[look.arrangement]`).
    pub fn set_person(&self, all: &BTreeMap<String, toml::Table>) {
        let mut s = self.state.lock().unwrap();
        let (a, notes) = all.get(&s.look).map(Arrangement::from_table).unwrap_or_default();
        for n in notes {
            eprintln!("victi-shell: places: victi.toml, [look.arrangement.{}]: {n}", s.look);
        }
        s.person = a;
    }

    /// The plugins' arrangements and the indicators shown now.
    pub fn set_plugins(&self, layers: Vec<Layer>, plugins: Vec<(String, String)>) {
        let mut s = self.state.lock().unwrap();
        s.layers = layers;
        s.live.plugins = plugins;
    }

    /// Works the places out and tells the scenes.
    pub fn push(&self) {
        self.tell_settings();
        let mut s = self.state.lock().unwrap();
        let Some(table) = s.table.clone() else {
            s.resolved = Resolved::default();
            drop(s);
            for f in self.feeds.lock().unwrap().values() {
                f.set(Vec::new());
            }
            return;
        };
        let r = arrange::resolve(&table, s.look_default.as_ref(), &s.layers, &s.person, &s.live);
        // Each note once while it holds.
        for n in &r.notes {
            if !s.said.contains(n) {
                eprintln!("victi-shell: places: {n}");
            }
        }
        s.said = r.notes.clone();
        s.resolved = r.clone();
        drop(s);
        let mut feeds = self.feeds.lock().unwrap();
        for part in table.parts() {
            feeds
                .entry(part.clone())
                .or_insert_with(|| Arc::new(Feed::default()))
                .set(arrange::scene_lines(&table, &r, &part));
        }
        for (part, f) in feeds.iter() {
            if !table.parts().contains(part) {
                f.set(Vec::new());
            }
        }
    }

    /// The feed of a part, if the scene takes it: it declares every place
    /// of the part (`text arrange.PLACE`) and every item (`fact arr.ITEM`)
    /// as the table in effect has them; a scene that declares none of them
    /// is not told.
    pub fn feed_for(&self, part: &str, scene: &Path) -> Option<Arc<Feed>> {
        let names: Vec<(&'static str, String)> = {
            let s = self.state.lock().unwrap();
            let t = s.table.as_ref()?;
            t.places_of(part)
                .map(|p| ("text", format!("arrange.{}", p.id)))
                .chain(t.fact_items(part).map(|i| ("fact", format!("arr.{}", i.id))))
                .chain(std::iter::once(("text", "arrange.hidden".to_owned())))
                .collect()
        };
        if names.len() == 1 {
            return None;
        }
        let text = std::fs::read_to_string(scene).ok()?;
        let all = names.iter().all(|(k, n)| scenefile::declares_in(&text, k, n));
        if !all {
            if names.iter().any(|(k, n)| scenefile::declares_in(&text, k, n)) {
                eprintln!(
                    "victi-shell: places: {} declares some of the {part} part's places and items, not all: not told them",
                    scene.display()
                );
            }
            return None;
        }
        Some(
            self.feeds
                .lock()
                .unwrap()
                .entry(part.to_owned())
                .or_insert_with(|| Arc::new(Feed::default()))
                .clone(),
        )
    }

    /// Settings (its own process) reads what it needs to arrange the look
    /// from the runtime dir (victi-config's `arrangement::context_path`):
    /// written when it changes, taken away under a shell look.
    fn tell_settings(&self) {
        let text = self.context().map(|c| c.to_text());
        let mut s = self.state.lock().unwrap();
        if s.told == text {
            return;
        }
        let Some(path) = victi_config::settings::arrangement::context_path() else {
            return;
        };
        let done = match &text {
            Some(t) => path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
                let tmp = path.with_extension("toml.new");
                std::fs::write(&tmp, t)?;
                std::fs::rename(&tmp, &path)
            }),
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        };
        match done {
            Ok(()) => s.told = text,
            Err(e) => eprintln!("victi-shell: places: {}: {e}", path.display()),
        }
    }

    /// What the settings interface needs for the `arrange:PLACE` rows; none
    /// under a shell look.
    pub fn context(&self) -> Option<ArrangeContext> {
        let s = self.state.lock().unwrap();
        Some(ArrangeContext {
            look: s.look.clone(),
            name: s.name.clone(),
            table: s.table.clone()?,
            look_default: s.look_default.clone(),
            layers: s.layers.clone(),
            live: s.live.clone(),
        })
    }

    /// `msg arrange`, and what a plugin with the grant reads
    /// (`victi.arrange.places`): each place with what it shows and who put
    /// it there, what is not shown, the notes.
    pub fn report(&self) -> serde_json::Value {
        use serde_json::json;
        let s = self.state.lock().unwrap();
        let Some(t) = &s.table else {
            return json!({ "look": s.look, "places": [], "note": "a shell look arranges its own shell" });
        };
        let item = |x: &arrange::Placed| json!({ "item": x.item, "label": x.label, "kind": x.kind, "by": x.by });
        let places: Vec<serde_json::Value> = s
            .resolved
            .places
            .iter()
            .filter_map(|(id, l)| {
                let p = t.place(id)?;
                Some(json!({
                    "id": id, "part": p.part, "group": p.group, "label": p.label, "takes": p.takes,
                    "max": p.max, "items": l.iter().map(item).collect::<Vec<_>>(),
                }))
            })
            .collect();
        json!({
            "look": s.look,
            "places": places,
            "hidden": s.resolved.hidden.iter().map(item).collect::<Vec<_>>(),
            "notes": s.resolved.notes,
            "protected": arrange::PROTECTED.iter().map(|(n, _, _)| *n).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell_table() -> Table {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lib");
        Table::load(&dir, &Owner::Shell).expect("lib/places.toml reads")
    }

    #[test]
    fn the_shells_own_table_reads_and_keeps_todays_bar() {
        let t = shell_table();
        assert!(!t.places.is_empty());
        let r = arrange::resolve(&t, None, &[], &Arrangement::default(), &Live::default());
        assert_eq!(r.shown("bar_start"), ["workspaces", "title"]);
        assert_eq!(r.shown("bar_centre"), ["media", "clock"]);
        assert_eq!(r.shown("bar_end")[..2], ["capture", "session"]);
        assert_eq!(
            r.shown("session_rows"),
            [
                "settings",
                "lock",
                "logout",
                "suspend",
                "hibernate",
                "restart",
                "poweroff"
            ]
        );
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        // Every module of shell.toml's lists is an item of the bar.
        for m in victi_config::BarModule::ALL {
            assert!(t.item(m.name()).is_some(), "{}", m.name());
        }
    }

    #[test]
    fn scenes_are_told_only_what_they_declare_all_of() {
        let p = Places::default();
        p.set_look("victi", "Victi", Some(shell_table()), None);
        p.push();
        let dir = tempfile::tempdir().unwrap();
        let some = dir.path().join("some.scn");
        std::fs::write(&some, "scene S {\n    text arrange.session_rows = \"[]\"\n}\n").unwrap();
        assert!(p.feed_for("session", &some).is_none());
        let shell_session = Path::new(env!("CARGO_MANIFEST_DIR")).join("../session/session.scn");
        let f = p
            .feed_for("session", &shell_session)
            .expect("the session menu declares its places");
        let (_, lines) = f.snapshot();
        assert!(lines.iter().any(|l| l == "fact arr.lock 1"), "{lines:?}");
        // A shell look: nothing.
        p.set_look("vitreus", "Vitreus", None, None);
        p.push();
        assert!(p.context().is_none());
        assert!(p.feed_for("session", &shell_session).is_none());
        assert!(f.snapshot().1.is_empty());
    }

    #[test]
    fn a_plugins_layer_goes_when_it_is_gone() {
        let p = Places::default();
        p.set_look("victi", "Victi", Some(shell_table()), None);
        p.set_plugins(
            vec![Layer {
                plugin: "tidy".into(),
                name: "Tidy".into(),
                ops: vec![arrange::Op::Hide { item: "clock".into() }],
            }],
            vec![],
        );
        p.push();
        let shell_bar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bar/bar.scn");
        let f = p.feed_for("bar", &shell_bar).expect("the bar declares its places");
        assert!(f.snapshot().1.iter().any(|l| l == "fact arr.clock -1"));
        assert_eq!(p.report()["hidden"][0]["by"]["plugin"], "tidy");
        p.set_plugins(vec![], vec![]);
        p.push();
        assert!(
            f.snapshot().1.iter().any(|l| l == "fact arr.clock 101"),
            "{:?}",
            f.snapshot().1
        );
    }
}
