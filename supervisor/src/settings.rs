//! `victi-shell msg settings …`: VictiDE's settings over the shell's socket,
//! for a look that shows them in its own settings (victi-config's settings
//! interface, `victi_config::settings::iface`, the code VictiDE's Settings
//! window reads and writes through).
//!
//! | Order | Answer |
//! |---|---|
//! | `settings pages` | the pages, in order: `[{id, title, subtitle, icon, rows, elsewhere}]` |
//! | `settings rows PAGE` | the page's rows: `[{id, page, section, kind, label, help, min, max, step, unit, decimals, choices, value, shown, default, modified, enabled, why, file, key, words, owner}]` |
//! | `settings get ID` | one row |
//! | `settings set ID VALUE…` | the value set (the words joined by spaces), checked and written as Settings writes it: the row as it now is, or `error …` saying why not |
//! | `settings take ID CHORD` | a shortcut given keys another one has: that one loses them |
//! | `settings reset ID` | the row back to its default (its key leaves the file) |
//! | `settings watch` | the connection stays open: `ok watching`, then a line `changed ID ROW` for each row whose value changed, from anywhere (this socket, VictiDE's Settings, an editor), once per change; `pages` when rows came or went (a shortcut added or removed) |
//! | `settings open [PAGE]` | VictiDE's Settings window, on that page (as `settings PAGE`) |
//!
//! The look's own row `look` (Appearance): its choices are the looks that
//! can be applied here, `set look ID` applies one (the answer comes when it
//! is applied; a look reverting itself is ended with it, as `msg look`).

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use victi_config::settings::catalog::Page;
use victi_config::settings::iface::{self, Context, Row};
use victi_config::settings::store::Store;
use victi_config::{LimenConfig, MetatorConfig, SharedConfig, ShellConfig, WatchHandle};

/// The settings, read and written, and who listens for their changes.
pub struct Settings {
    store: Mutex<Store>,
    ctx: Mutex<Context>,
    /// What each row was last seen as (its value, whether it is enabled,
    /// why not), to tell what changed.
    seen: Mutex<BTreeMap<String, String>>,
    listeners: Mutex<Vec<UnixStream>>,
    watches: Mutex<Vec<WatchHandle>>,
}

impl Settings {
    /// The settings of `dir`, not watched yet.
    pub fn new(dir: &Path) -> Arc<Settings> {
        let store = Store::open(dir);
        let seen = iface::values(&store, &Context::default()).into_iter().collect();
        Arc::new(Settings {
            store: Mutex::new(store),
            ctx: Mutex::new(Context::default()),
            seen: Mutex::new(seen),
            listeners: Mutex::new(Vec::new()),
            watches: Mutex::new(Vec::new()),
        })
    }

    /// Watches the four files: any change of them, from anywhere, is told
    /// to those who listen.
    pub fn watch(self: &Arc<Self>, dir: &Path) {
        fn one<T: victi_config::ConfigFile>(dir: &Path, me: Weak<Settings>) -> Option<WatchHandle> {
            victi_config::watch::<T>(dir, move |_| {
                if let Some(me) = me.upgrade() {
                    me.changed();
                }
            })
            .map_err(|e| eprintln!("victi-shell: settings: cannot watch {}: {e}", T::FILE_NAME))
            .ok()
        }
        let me = Arc::downgrade(self);
        let mut w = self.watches.lock().unwrap();
        w.extend(one::<SharedConfig>(dir, me.clone()));
        w.extend(one::<MetatorConfig>(dir, me.clone()));
        w.extend(one::<LimenConfig>(dir, me.clone()));
        w.extend(one::<ShellConfig>(dir, me));
    }

    /// The name of the shell look applied (its notes on the pages), and
    /// what it has a control of its own for (`owner` on those rows).
    /// With the applied look's own options (`look:ID:KEY` rows of
    /// Appearance), if it has any.
    pub fn set_look(
        &self,
        shell_look: Option<String>,
        owns: BTreeMap<String, String>,
        options: Option<(String, String, victi_config::options::Schema)>,
        arrange: Option<victi_config::settings::arrangement::ArrangeContext>,
    ) {
        let mut c = self.ctx.lock().unwrap();
        c.shell_look = shell_look;
        c.owns = owns;
        c.arrange = arrange;
        c.look_options = None;
        if let Some((id, name, o)) = options {
            *c = c.clone().with_look_options(&id, &name, &o);
        }
    }

    /// The plugins whose keys the panic combination turned off for the
    /// session (their `pkeys:ID` rows show them off).
    pub fn set_keys_dropped(&self, dropped: std::collections::BTreeSet<String>) {
        self.ctx.lock().unwrap().keys_dropped = dropped;
    }

    /// The plugins whose screen sampling was stopped from the bar for the
    /// session (their `psample:ID` rows show them off).
    pub fn set_sampling_stopped(&self, stopped: std::collections::BTreeSet<String>) {
        self.ctx.lock().unwrap().sampling_stopped = stopped;
    }

    fn ctx(&self) -> Context {
        self.ctx.lock().unwrap().clone()
    }

    /// `settings WORDS` but `watch`, `open` and the look's row, which the
    /// shell answers.
    pub fn answer(&self, words: &[&str]) -> Result<String, String> {
        let ctx = self.ctx();
        let json = |v: &dyn erased::Json| v.json();
        match words {
            ["pages"] => {
                let mut store = self.store.lock().unwrap();
                store.reload();
                Ok(json(&iface::pages(&store, &ctx)))
            }
            // An entry's page (`rules:2`), or a new one's with what is typed
            // so far (`rules:new { app_id = "foot" }`).
            ["rows", page, draft @ ..] if victi_config::settings::lists::is_record(page) => {
                let draft = victi_config::settings::lists::draft(&draft.join(" "))?;
                let mut store = self.store.lock().unwrap();
                store.reload();
                Ok(json(&victi_config::settings::lists::record_rows(&store, page, &draft, &ctx)?))
            }
            // A plugin's options (victi-config's `options`).
            ["rows", page] if page.starts_with("plugin:") => {
                let mut store = self.store.lock().unwrap();
                store.reload();
                Ok(json(&victi_config::options::plugin_rows(&store, &page["plugin:".len()..])?))
            }
            ["rows", page] => {
                let page = Page::from_id(page).ok_or_else(|| format!("no page {page}"))?;
                let mut store = self.store.lock().unwrap();
                store.reload();
                Ok(json(&iface::rows(&store, page, &ctx)))
            }
            ["get", id] => {
                let mut store = self.store.lock().unwrap();
                store.reload();
                iface::row(&store, id, &ctx)
                    .map(|r| json(&r))
                    .ok_or_else(|| format!("no row {id}"))
            }
            ["set", id, value @ ..] => {
                let r = {
                    let mut store = self.store.lock().unwrap();
                    iface::set(&mut store, id, &value.join(" "), &ctx)?
                };
                eprintln!("victi-shell: settings: {id} set ({})", r.shown);
                self.changed();
                Ok(json(&r))
            }
            ["take", id, chord] => {
                let r = {
                    let mut store = self.store.lock().unwrap();
                    iface::set_binding(&mut store, id, chord, true, &ctx)?
                };
                eprintln!("victi-shell: settings: {id} took {chord}");
                self.changed();
                Ok(json(&r))
            }
            ["add", id, value @ ..] => {
                {
                    let mut store = self.store.lock().unwrap();
                    if victi_config::settings::arrangement::is_arrange(id) {
                        victi_config::settings::arrangement::add(&mut store, &ctx, id, &value.join(" "))?;
                    } else {
                        victi_config::settings::lists::add(&mut store, id, &value.join(" "))?;
                    }
                }
                eprintln!("victi-shell: settings: {id}: added");
                self.changed();
                Ok("ok".into())
            }
            ["remove", id, n] => {
                let n: usize = n.parse().map_err(|_| format!("“{n}” is not a place in the list"))?;
                {
                    let mut store = self.store.lock().unwrap();
                    if victi_config::settings::arrangement::is_arrange(id) {
                        victi_config::settings::arrangement::remove(&mut store, &ctx, id, n)?;
                    } else {
                        victi_config::settings::lists::remove(&mut store, id, n)?;
                    }
                }
                eprintln!("victi-shell: settings: {id}: {n} taken out");
                self.changed();
                Ok("ok".into())
            }
            ["move", id, from, to] => {
                let (Ok(from), Ok(to)) = (from.parse::<usize>(), to.parse::<usize>()) else {
                    return Err("move ID FROM TO: places in the list, from 0".into());
                };
                {
                    let mut store = self.store.lock().unwrap();
                    if victi_config::settings::arrangement::is_arrange(id) {
                        victi_config::settings::arrangement::move_to(&mut store, &ctx, id, from, to)?;
                    } else {
                        victi_config::settings::lists::move_to(&mut store, id, from, to)?;
                    }
                }
                eprintln!("victi-shell: settings: {id}: {from} moved to {to}");
                self.changed();
                Ok("ok".into())
            }
            ["reset", id] => {
                let r = {
                    let mut store = self.store.lock().unwrap();
                    iface::reset(&mut store, id, &ctx)?
                };
                eprintln!("victi-shell: settings: {id} reset");
                self.changed();
                Ok(json(&r))
            }
            _ => Err(
                "settings: pages, rows PAGE, rows LIST:N, rows LIST:new {…}, get ID, set ID VALUE, take ID CHORD, reset ID, add LIST VALUE|{…}, remove LIST N, move LIST FROM TO, watch, open [PAGE]".into(),
            ),
        }
    }

    /// Someone listens: told every change from now on.
    pub fn listen(&self, mut stream: UnixStream) {
        let _ = stream.set_read_timeout(None);
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
        if writeln!(stream, "ok watching").is_ok() {
            self.listeners.lock().unwrap().push(stream);
        }
    }

    /// The files may have changed: each row whose value (or whether it can
    /// be changed) is not what it was is told once, to everyone listening.
    pub fn changed(&self) {
        let ctx = self.ctx();
        let lines = {
            let mut store = self.store.lock().unwrap();
            store.reload();
            let now: BTreeMap<String, String> = iface::values(&store, &ctx).into_iter().collect();
            let mut seen = self.seen.lock().unwrap();
            let mut lines = Vec::new();
            if now.keys().ne(seen.keys()) {
                lines.push("pages".to_owned());
            }
            for (id, v) in &now {
                if seen.get(id) != Some(v)
                    && let Some(r) = iface::row(&store, id, &ctx)
                {
                    lines.push(format!("changed {id} {}", erased::Json::json(&r)));
                }
            }
            *seen = now;
            lines
        };
        if lines.is_empty() {
            return;
        }
        let mut listeners = self.listeners.lock().unwrap();
        listeners.retain_mut(|s| lines.iter().all(|l| writeln!(s, "{l}").is_ok()));
    }
}

/// The look row of Appearance: the looks that can be applied here.
pub fn look_row(list: &serde_json::Value) -> Row {
    let mut r = victi_config::settings::iface::look_row_base();
    let mut active = None;
    for l in list.as_array().into_iter().flatten() {
        if !l["unmet"].is_null() {
            continue;
        }
        let id = l["id"].as_str().unwrap_or("").to_owned();
        if l["active"].as_bool() == Some(true) {
            active = Some(id.clone());
        }
        r.choices.push(iface::Choice {
            label: l["name"].as_str().unwrap_or(&id).to_owned(),
            value: id,
        });
    }
    r.shown = active
        .as_ref()
        .and_then(|a| r.choices.iter().find(|c| &c.value == a))
        .map(|c| c.label.clone())
        .unwrap_or_default();
    r.value = active.map(toml::Value::String);
    r
}

mod erased {
    /// Rows and pages as one line of JSON.
    pub trait Json {
        fn json(&self) -> String;
    }

    impl<T: serde::Serialize + ?Sized> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap_or_else(|_| "null".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    fn lines_now(r: &mut BufReader<UnixStream>) -> Vec<String> {
        r.get_ref()
            .set_read_timeout(Some(std::time::Duration::from_millis(300)))
            .unwrap();
        let mut out = Vec::new();
        let mut l = String::new();
        while r.read_line(&mut l).map(|n| n > 0).unwrap_or(false) {
            out.push(l.trim_end().to_owned());
            l.clear();
        }
        out
    }

    #[test]
    fn a_change_is_told_once_to_each_listener_and_answers_the_row() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::new(dir.path());
        let (a, theirs) = UnixStream::pair().unwrap();
        s.listen(a);
        let mut r = BufReader::new(theirs);
        assert_eq!(lines_now(&mut r), vec!["ok watching"]);
        let answer = s.answer(&["set", "scheme", "light"]).unwrap();
        let row: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(row["value"], "light");
        // The watcher's own events for the same write change nothing more.
        s.changed();
        s.changed();
        let told = lines_now(&mut r);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("changed scheme {"), "{told:?}");
        // A file written by someone else is told too.
        let path = dir.path().join("victi.toml");
        let t = std::fs::read_to_string(&path).unwrap().replace("light", "dark");
        std::fs::write(&path, t).unwrap();
        s.changed();
        let told = lines_now(&mut r);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("\"value\":\"dark\""), "{told:?}");
    }

    #[test]
    fn a_change_from_an_editor_is_heard_through_the_watch() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::new(dir.path());
        s.watch(dir.path());
        let (a, theirs) = UnixStream::pair().unwrap();
        s.listen(a);
        let mut r = BufReader::new(theirs);
        assert_eq!(lines_now(&mut r), vec!["ok watching"]);
        std::fs::write(
            dir.path().join("limen.toml"),
            "[input.touchpad]\nnatural_scroll = false\n",
        )
        .unwrap();
        let mut told = Vec::new();
        for _ in 0..20 {
            told.extend(lines_now(&mut r));
            if !told.is_empty() {
                break;
            }
        }
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("changed tp_natural "), "{told:?}");
    }

    #[test]
    fn refused_values_answer_why() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::new(dir.path());
        assert!(
            s.answer(&["set", "font_size", "900"])
                .unwrap_err()
                .contains("must be from")
        );
        assert!(s.answer(&["rows", "nowhere"]).is_err());
        let pages: serde_json::Value = serde_json::from_str(&s.answer(&["pages"]).unwrap()).unwrap();
        assert_eq!(pages[0]["id"], "appearance");
        let rows: serde_json::Value = serde_json::from_str(&s.answer(&["rows", "pointer"]).unwrap()).unwrap();
        assert!(rows.as_array().unwrap().iter().any(|r| r["id"] == "tp_natural"));
    }
}
