//! The desktop widgets in the running shell: which outputs run them, what
//! each output's scene is told, what the scenes ask (`wid.req`) and `msg
//! widgets …`. The maths and the file are `crate::widgets`.
//!
//! An output runs its widgets' scene only while `[widgets] enabled` and it
//! has widgets, or while the edit mode is on: a desktop without widgets
//! costs nothing. Each output's scene is a prepared copy with the parts its
//! widgets need (`widgets::prepare`): a new type there starts it again.
//! Whether a full-screen window covers the output (`dock::covers_output`)
//! is told to it (`wid.covered`): its surface closes, and with it every
//! service it listens to stops being read.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use victi_config::{WidgetItem, WidgetSize};

use super::Shell;
use crate::feed::Feed;
use crate::plan::{self, Planned};
use crate::say;
use crate::widgets::{self, Edit, Rect, Screen};
use crate::wl::OutputInfo;

/// The widgets' part of the shell's state.
#[derive(Default)]
pub(super) struct Desk {
    /// The edit mode, on every output.
    pub editing: bool,
    /// The outputs as the compositor describes them (make, model, size).
    pub screens: Vec<OutputInfo>,
    /// Each output's layout (`wid.layout`, `wid.output`, `wid.grid`).
    pub layout: HashMap<String, Arc<Feed>>,
    /// Each output's state (`wid.editing`, `wid.covered`).
    pub state: HashMap<String, Arc<Feed>>,
    /// The prepared copies, by the parts they hold.
    pub scenes: HashMap<String, PathBuf>,
}

/// One output, as the widgets see it.
pub(super) struct Place {
    pub name: String,
    pub screen: Screen,
    /// Its logical size.
    pub bounds: (i64, i64),
    /// What is left beside the bar, relative to its corner.
    pub usable: Rect,
    pub covered: bool,
}

impl Shell {
    /// The outputs metator names, with what the compositor says of each.
    pub(super) fn widget_places(&self) -> Vec<Place> {
        let state = self.wm.lock().unwrap().state.clone();
        let names = self.wm.lock().unwrap().outputs.clone().unwrap_or_default();
        let screens = self.desk.lock().unwrap().screens.clone();
        names
            .iter()
            .map(|name| {
                let info = screens.iter().find(|s| &s.name == name);
                let out = state.as_ref().and_then(|s| s.outputs.iter().find(|o| &o.name == name));
                let bounds = match (out, info) {
                    (Some(o), _) => (o.rect[2].round() as i64, o.rect[3].round() as i64),
                    (None, Some(i)) => (i64::from(i.logical.2), i64::from(i.logical.3)),
                    (None, None) => (1280, 720),
                };
                let usable = match out.and_then(|o| o.usable_area.map(|u| (o.rect, u))) {
                    Some((r, u)) => Rect {
                        x: (u[0] - r[0]).round() as i64,
                        y: (u[1] - r[1]).round() as i64,
                        w: u[2].round() as i64,
                        h: u[3].round() as i64,
                    },
                    None => Rect {
                        x: 0,
                        y: 0,
                        w: bounds.0,
                        h: bounds.1,
                    },
                };
                let covered = match (state.as_ref(), out) {
                    (Some(s), Some(o)) => s
                        .windows
                        .iter()
                        .any(|w| &w.output == name && crate::dock::covers_output(w, o)),
                    _ => false,
                };
                Place {
                    name: name.clone(),
                    screen: Screen {
                        name: name.clone(),
                        make: info.map(|i| i.make.clone()).unwrap_or_default(),
                        model: info.map(|i| i.model.clone()).unwrap_or_default(),
                    },
                    bounds,
                    usable,
                    covered,
                }
            })
            .collect()
    }

    /// The compositor described its outputs again.
    pub(super) fn widget_screens(&self, outputs: Vec<OutputInfo>) {
        let changed = {
            let mut desk = self.desk.lock().unwrap();
            let changed = desk.screens != outputs;
            desk.screens = outputs;
            changed
        };
        if changed {
            self.refresh_widgets();
            self.wake();
        }
    }

    fn widget_feed(map: &mut HashMap<String, Arc<Feed>>, name: &str) -> Arc<Feed> {
        map.entry(name.to_owned())
            .or_insert_with(|| Arc::new(Feed::default()))
            .clone()
    }

    pub(super) fn widget_layout_feed(&self, output: &str) -> Arc<Feed> {
        Shell::widget_feed(&mut self.desk.lock().unwrap().layout, output)
    }

    pub(super) fn widget_state_feed(&self, output: &str) -> Arc<Feed> {
        Shell::widget_feed(&mut self.desk.lock().unwrap().state, output)
    }

    /// Tells every output's widgets their layout and state again (each feed
    /// pushes only what changed).
    pub(super) fn refresh_widgets(&self) {
        // Read and pushed under one lock, as the other settings are: shell.toml's
        // watcher, metator's state and an edit here call it from threads of
        // their own, and the last to push must have read the newest settings.
        let _one_at_a_time = self.refreshing.lock().unwrap();
        let config = self.settings.lock().unwrap().0.widgets.clone();
        let places = self.widget_places();
        let all: Vec<Screen> = places.iter().map(|p| p.screen.clone()).collect();
        let editing = self.desk.lock().unwrap().editing;
        // The types, then the widgets of the plugins enabled.
        let mut gallery: Vec<serde_json::Value> = widgets::TYPES
            .iter()
            .map(|t| serde_json::json!({ "name": t.name, "title": t.title }))
            .collect();
        gallery.extend(
            self.plugins
                .widget_kinds()
                .into_iter()
                .map(|(id, name)| serde_json::json!({ "name": format!("plugin:{id}"), "title": name })),
        );
        let gallery = serde_json::Value::Array(gallery).to_string();
        let pinned = serde_json::Value::from(self.settings.lock().unwrap().0.dock.pinned.clone()).to_string();
        // The weather is asked for only while a weather widget is shown.
        let mut weather_shown = false;
        // The plugins whose widget is seen somewhere (they hear `open` and
        // `close` with "widget", so they work only while it is).
        let mut plugins_shown = std::collections::BTreeSet::new();
        let room = self.widgets_room();
        for p in &places {
            let items = if config.enabled {
                widgets::items_on(&config.items, &p.screen, &all)
            } else {
                Vec::new()
            };
            let items = if room.is_some() {
                widgets::plugin_items(items)
            } else {
                items
            };
            let layout = vec![
                format!("text wid.gallery {gallery}"),
                format!("text wid.pinned {pinned}"),
                format!("fact wx.allowed {}", config.weather.allowed()),
                format!("fact wid.grid {}", config.grid),
                format!("text wid.output {}", say::one_line(&widgets::identity(&p.screen, &all))),
                format!(
                    "text wid.layout {}",
                    widgets::layout_json_in(&items, p.bounds, room.unwrap_or([0; 4]))
                ),
            ];
            weather_shown |= items.iter().any(|i| i.kind == "weather") && (!p.covered || editing);
            if !p.covered || editing {
                plugins_shown.extend(
                    items
                        .iter()
                        .filter_map(|i| i.kind.strip_prefix("plugin:"))
                        .map(str::to_owned),
                );
            }
            self.widget_layout_feed(&p.name).set(layout);
            self.widget_state_feed(&p.name).set(vec![
                format!("fact wid.editing {editing}"),
                format!("fact wid.covered {}", p.covered && !editing),
            ]);
        }
        self.weather.set(config.weather.clone(), weather_shown);
        self.plugins.widgets_shown(plugins_shown);
    }

    /// The widget scenes that should run: one per output with widgets, or
    /// every output while the edit mode is on.
    pub(super) fn widget_plan(&self) -> Vec<Planned> {
        let config = self.settings.lock().unwrap().0.widgets.clone();
        if !config.enabled {
            return Vec::new();
        }
        let editing = self.desk.lock().unwrap().editing;
        let places = self.widget_places();
        let all: Vec<Screen> = places.iter().map(|p| p.screen.clone()).collect();
        let room = self.widgets_room();
        let mut out = Vec::new();
        for p in &places {
            let items = widgets::items_on(&config.items, &p.screen, &all);
            let items = if room.is_some() {
                widgets::plugin_items(items)
            } else {
                items
            };
            if items.is_empty() && !editing {
                continue;
            }
            match self.widget_scene(&items) {
                Some(scene) => out.push(plan::widgets(&p.name, scene)),
                None => continue,
            }
        }
        out
    }

    /// The copy of the scene with the parts these widgets need, made once
    /// for each set of parts.
    fn widget_scene(&self, items: &[&WidgetItem]) -> Option<PathBuf> {
        let (types, data, _) = widgets::needs(items);
        let name = widgets::copy_name(&types, &data);
        let mut desk = self.desk.lock().unwrap();
        if let Some(p) = desk.scenes.get(&name)
            && p.exists()
        {
            return Some(p.clone());
        }
        match self
            .copies
            .make(&name, |dir| widgets::prepare(&self.paths.scenes, dir, items))
        {
            Ok(path) => {
                desk.scenes.insert(name, path.clone());
                Some(path)
            }
            Err(e) => {
                eprintln!("victi-shell: widgets: {e}");
                None
            }
        }
    }

    /// Under a look that draws a shell of its own and does not keep
    /// VictiDE's widgets: the room its bar takes (top, right, bottom, left;
    /// none said, nothing), inside which VictiDE draws only the plugins'
    /// widgets. `None` otherwise.
    pub(super) fn widgets_room(&self) -> Option<[i64; 4]> {
        let (_, run) = self.shell_run()?;
        if crate::looks::shell_keeps(&run, "widgets") {
            return None;
        }
        let room = self.look_style().and_then(|s| s.room);
        Some(room.map_or([0; 4], |r| [r.top, r.right, r.bottom, r.left].map(|v| v.round() as i64)))
    }

    /// The edit mode on, off, or the other way.
    fn set_editing(&self, on: Option<bool>) -> bool {
        let now = {
            let mut desk = self.desk.lock().unwrap();
            desk.editing = on.unwrap_or(!desk.editing);
            desk.editing
        };
        self.refresh_widgets();
        self.wake();
        now
    }

    /// Makes `edit` in shell.toml, and applies it at once (the watcher
    /// brings the same back), so a second change right after builds on it.
    fn widget_edit(&self, edit: &Edit) -> Result<(), String> {
        let dir = self.paths.config_dir.clone().ok_or("no settings folder")?;
        let w = widgets::edit_file(&dir, edit)?;
        self.settings.lock().unwrap().0.widgets = w;
        self.refresh_widgets();
        self.wake();
        Ok(())
    }

    /// An item by id, with the place of the output it is on now.
    fn widget_item(&self, id: &str) -> Result<(WidgetItem, Option<Place>, Vec<Rect>), String> {
        let config = self.settings.lock().unwrap().0.widgets.clone();
        let item = config
            .items
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .ok_or_else(|| format!("there is no widget \"{id}\""))?;
        let places = self.widget_places();
        let all: Vec<Screen> = places.iter().map(|p| p.screen.clone()).collect();
        let place = places
            .into_iter()
            .find(|p| widgets::is_on(&item.output, &p.screen, &all));
        let others = match &place {
            Some(p) => widgets::items_on(&config.items, &p.screen, &all)
                .into_iter()
                .filter(|i| i.id != id)
                .map(Rect::of)
                .collect(),
            None => Vec::new(),
        };
        Ok((item, place, others))
    }

    /// A widget let go (or `msg widgets move`) at x, y: where it lands.
    fn widget_move(&self, id: &str, x: i64, y: i64) -> Result<(), String> {
        let (item, place, others) = self.widget_item(id)?;
        let grid = i64::from(self.settings.lock().unwrap().0.widgets.grid);
        let mut r = Rect::of(&item);
        r.x = x;
        r.y = y;
        let r = match &place {
            Some(p) => widgets::landing(r, &others, p.bounds, grid),
            None => r,
        };
        self.widget_edit(&Edit::Move(id.to_owned(), r.x, r.y))
    }

    fn widget_size(&self, id: &str, size: Option<&str>) -> Result<String, String> {
        let (item, place, _) = self.widget_item(id)?;
        let t = widgets::type_of(&item.kind).ok_or_else(|| format!("a {} widget has one size", item.kind))?;
        let size = match size {
            Some(s) => {
                let s: WidgetSize = s.parse()?;
                if !t.sizes.contains(&s) {
                    let names: Vec<&str> = t.sizes.iter().map(|z| z.name()).collect();
                    return Err(format!("a {} widget comes in {}", t.name, names.join(", ")));
                }
                s
            }
            None => widgets::next_size(t, item.size),
        };
        let (w, h) = widgets::size_px(size);
        let r = Rect {
            x: item.x,
            y: item.y,
            w,
            h,
        };
        let r = match &place {
            Some(p) => widgets::place(r, p.bounds, 1),
            None => r,
        };
        self.widget_edit(&Edit::Size(id.to_owned(), size, r.x, r.y))?;
        Ok(size.name().to_owned())
    }

    /// A new widget of `kind` on the output named (else the one the person is on).
    fn widget_add(&self, kind: &str, output: Option<&str>) -> Result<String, String> {
        let t = widgets::type_of(kind).ok_or_else(|| {
            let names: Vec<&str> = widgets::TYPES.iter().map(|t| t.name).collect();
            format!("'{kind}' is not a widget: {}", names.join(", "))
        })?;
        let places = self.widget_places();
        let all: Vec<Screen> = places.iter().map(|p| p.screen.clone()).collect();
        let here = output.map(str::to_owned).or_else(|| self.current_output());
        let place = places
            .iter()
            .find(|p| here.as_deref() == Some(p.name.as_str()))
            .or_else(|| places.first())
            .ok_or("no output is known yet")?;
        if let Some(o) = output
            && o != place.name
        {
            return Err(format!("there is no output {o}"));
        }
        let config = self.settings.lock().unwrap().0.widgets.clone();
        let mut item = widgets::new_item(
            &config.items,
            t,
            &place.screen,
            &all,
            place.usable,
            i64::from(config.grid),
        );
        // A plugin's: its kind names the plugin.
        if t.name == widgets::PLUGIN.name {
            item.kind = kind.to_owned();
        }
        let id = item.id.clone();
        self.widget_edit(&Edit::Add(item))?;
        Ok(id)
    }

    /// `msg widgets …`.
    pub(super) fn widgets_order(&self, order: crate::control::WidgetsOrder) -> Result<String, String> {
        use crate::control::WidgetsOrder as O;
        match order {
            O::Edit(on) => Ok(if self.set_editing(on) { "editing" } else { "done" }.to_owned()),
            O::Add(kind, output) => self.widget_add(&kind, output.as_deref()),
            O::Remove(id) => self.widget_edit(&Edit::Remove(id)).map(|()| String::new()),
            O::Move(id, x, y) => self.widget_move(&id, x, y).map(|()| String::new()),
            O::Size(id, size) => self.widget_size(&id, size.as_deref()),
            O::Set(id, key, value) => {
                let (item, _, _) = self.widget_item(&id)?;
                let t = widgets::type_of(&item.kind).ok_or_else(|| format!("a {} widget has no options", item.kind))?;
                let v = widgets::parse_option(t, &key, &value)?;
                self.widget_edit(&Edit::Set(id, key, v)).map(|()| String::new())
            }
            O::List => Ok(self.widgets_listed()),
            O::Enabled(on) => self.widget_edit(&Edit::Enabled(on)).map(|()| String::new()),
        }
    }

    /// Every widget of shell.toml, with the output it is on now (`null`:
    /// on none plugged in), one JSON object a line.
    fn widgets_listed(&self) -> String {
        let config = self.settings.lock().unwrap().0.widgets.clone();
        let places = self.widget_places();
        let all: Vec<Screen> = places.iter().map(|p| p.screen.clone()).collect();
        config
            .items
            .iter()
            .map(|i| {
                let on = places
                    .iter()
                    .find(|p| widgets::is_on(&i.output, &p.screen, &all))
                    .map(|p| p.name.clone());
                serde_json::json!({
                    "id": i.id, "type": i.kind, "output": i.output, "on": on,
                    "x": i.x, "y": i.y, "size": i.size.name(),
                })
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A widget scene's request, "SEQ WORDS…" (widgets/widgets.luau).
    pub(super) fn widget_request(&self, output: &str, request: &str) {
        let me = self.me.clone();
        let output = output.to_owned();
        let words: Vec<String> = request.split_whitespace().map(str::to_owned).collect();
        // The file and metator: never on the follower's thread.
        std::thread::spawn(move || {
            let Some(shell) = me.upgrade() else { return };
            if let Err(e) = shell.widget_act(&output, &words) {
                eprintln!("victi-shell: widgets: {}: {e}", words.join(" "));
            }
        });
    }

    fn widget_act(&self, output: &str, words: &[String]) -> Result<(), String> {
        let w: Vec<&str> = words.iter().map(String::as_str).collect();
        let num = |v: &str| v.parse::<i64>().map_err(|_| format!("'{v}' is not a number"));
        match w.as_slice() {
            [_seq, "move", id, x, y] => self.widget_move(id, num(x)?, num(y)?),
            [_seq, "place", id, x, y] => {
                let (item, place, _) = self.widget_item(id)?;
                let mut r = Rect::of(&item);
                r.x = num(x)?;
                r.y = num(y)?;
                if let Some(p) = &place {
                    let grid = i64::from(self.settings.lock().unwrap().0.widgets.grid);
                    r = widgets::place(r, p.bounds, grid);
                }
                self.widget_edit(&Edit::Move((*id).to_owned(), r.x, r.y))
            }
            [_seq, "size", id] => self.widget_size(id, None).map(|_| ()),
            [_seq, "remove", id] => self.widget_edit(&Edit::Remove((*id).to_owned())),
            [_seq, "add", kind] => self.widget_add(kind, Some(output)).map(|_| ()),
            [_seq, "set", id, key, value] => self
                .widgets_order(crate::control::WidgetsOrder::Set(
                    (*id).into(),
                    (*key).into(),
                    (*value).into(),
                ))
                .map(|_| ()),
            [_seq, "done"] => {
                self.set_editing(Some(false));
                Ok(())
            }
            [_seq, "edit"] => {
                self.set_editing(Some(true));
                Ok(())
            }
            // A shortcut starts next: this output first, so it opens here.
            [_seq, "launch"] => self.wm_act(&["focus-output".to_owned(), output.to_owned()]),
            // The workspaces widget: as the bar of this output asks.
            [seq, "wm", rest @ ..] => {
                self.bar_request(Some(output), &format!("{seq} wm {}", rest.join(" ")));
                Ok(())
            }
            [_seq, "dnd"] => self.answer(&["notifications", "dnd", "toggle"]).map(|_| ()),
            [_seq, "night"] => self.answer(&["night-light", "toggle"]).map(|_| ()),
            [_seq, "settings"] => self.answer(&["settings", "widgets"]).map(|_| ()),
            // The full-screen player, where there is one: its own order, on
            // the widget's monitor.
            [_seq, "player"] => self.answer(&["player", "open", output]).map(|_| ()),
            // A plugin's widget: what is done with its blocks (plugins/mod.rs).
            [_seq, "plugin", rest @ ..] => {
                self.plugins.scene_request(rest);
                Ok(())
            }
            _ => Err("not a request of the widgets'".into()),
        }
    }

    /// The scene of `kind` follows its requests.
    pub(super) fn widgets_follow(&self, output: &str) -> crate::group::Follow {
        let me = self.me.clone();
        let output = output.to_owned();
        crate::group::Follow {
            prefixes: vec!["wid.req".into()],
            heard: Arc::new(move |line| {
                if let (Some(shell), Some(v)) = (me.upgrade(), say::text_value(line, "wid.req"))
                    && !v.is_empty()
                {
                    shell.widget_request(&output, &v);
                }
            }),
        }
    }

    /// What a widget scene is fed.
    pub(super) fn widgets_feeds(&self, output: &str) -> Vec<Arc<Feed>> {
        vec![
            // The theme, in a shell look's style while one is applied (then
            // only the plugins' widgets are drawn here).
            self.look_style_feed.clone(),
            self.wm_feed(output),
            self.keyboard_feed.clone(),
            self.night_feed.clone(),
            self.relay.clone(),
            self.weather_feed.clone(),
            self.widget_layout_feed(output),
            self.widget_state_feed(output),
            self.plugins.widgets.clone(),
        ]
    }
}
