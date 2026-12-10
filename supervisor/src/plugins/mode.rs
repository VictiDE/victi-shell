//! A plugin's keyboard mode (victi-session's docs/plugins.md, "Keys";
//! metator's `src/chrome/keymode.rs`): asked for by the plugin with
//! `victi.keys.mode()` from the handler of its own mode shortcut, checked
//! here again, held by metator, shown by the shell.
//!
//! - **The gate.** A press of the plugin's mode shortcut, told by metator
//!   (`plugin-key`), arms one start for that plugin for a second; the
//!   host lets `victi.keys.mode()` be called only inside that action's
//!   handler, once; an ask without an armed press is refused, and the press
//!   is spent either way. A flood of asks starts nothing: one press, one
//!   mode, and metator refuses a second mode while one is on.
//! - **The table** is the approved manifest's (`[keys.mode]`), never what
//!   the plugin says at run time.
//! - **metator** takes the keyboard and says each listed key as its
//!   action's name (`plugin-mode`); the plugin hears `on("mode", name)`
//!   and, at the end, `on("mode-end", why)`.
//! - **The panel** (plugpop/plugpop.scn's `keymode` surface, in the look's
//!   style under every look): the plugin's name and the mode's label, each
//!   key with its label, and Escape; shown from metator's
//!   `plugin-mode-start` until its `plugin-mode-end`.
//! - **The end** comes from metator (Escape, the timeout, an unlisted key,
//!   the lock, the focus going, a prompt shown) or from here: the plugin
//!   leaves it (`victi.keys.leave()`), stops, is turned off, fails or hangs
//!   (its host stopped by the watchdog), a press outside the panel, or
//!   metator going away.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use victi_config::plugin::keys::{ModeSpec, Unlisted};
use victi_config::plugin::manifest::Manifest;

use super::Plugins;

/// How long a press of the mode's shortcut lets the mode start.
pub const ARMED_FOR: Duration = Duration::from_secs(1);

/// The mode's state.
#[derive(Debug, Default)]
pub struct ModeState {
    /// A press of a plugin's mode shortcut, and when.
    armed: Option<(String, Instant)>,
    /// The mode metator accepted: whose, and whether it holds the keyboard
    /// (the panel is shown).
    active: Option<Active>,
}

#[derive(Debug, Clone)]
struct Active {
    plugin: String,
    output: String,
    shown: bool,
}

/// `plugin-mode ...` for metator, from the approved manifest's table.
pub fn request(id: &str, m: &ModeSpec) -> String {
    let mut line = format!(
        "plugin-mode {id} {} {}",
        (m.timeout * 1000.0).round() as u64,
        match m.unlisted {
            Unlisted::End => "end",
            Unlisted::Swallow => "swallow",
        }
    );
    for (key, action) in &m.keys {
        line.push_str(&format!(" {key} {action}"));
    }
    line
}

/// The panel's rows: each key and what it does, then Escape.
fn rows(m: &ModeSpec) -> Value {
    let mut out: Vec<Value> = m
        .keys
        .iter()
        .map(|(key, action)| {
            let k = key
                .parse::<victi_config::Chord>()
                .map_or(key.clone(), |c| c.to_string());
            json!({ "k": k, "t": m.label_of(action) })
        })
        .collect();
    out.push(json!({ "k": "Esc", "t": "Leave" }));
    Value::Array(out)
}

/// A request to metator; its answer.
fn to_metator(line: &str) -> Result<Value, String> {
    let path = crate::metator::socket_path().ok_or("the window manager is not running")?;
    crate::metator::request(&path, line).map_err(|e| e.to_string())
}

impl Plugins {
    /// A plugin's shortcut was pressed: if it is the one that starts its
    /// mode, one start is armed.
    pub(super) fn mode_arm(&self, id: &str, action: &str) {
        let starts = self
            .with(id, |e| {
                e.plugin.manifest.permissions.keyboard_mode
                    && e.plugin.manifest.keys.mode.as_ref().is_some_and(|m| m.action == action)
            })
            .unwrap_or(false);
        let mut s = self.mode.lock().unwrap();
        s.armed = starts.then(|| (id.to_owned(), Instant::now()));
    }

    /// The plugin's `victi.keys.mode()` (`enter`) or `victi.keys.leave()`
    /// (`leave`), checked against its approved manifest.
    pub(super) fn mode_ask(&self, id: &str, m: &Manifest, what: &str) -> Result<Value, String> {
        let spec = match (&m.keys.mode, m.permissions.keyboard_mode) {
            (Some(spec), true) => spec.clone(),
            _ => return Err(format!("{id} has no permission to take the keyboard")),
        };
        match what {
            "enter" if self.keys_are_off(id) => Err(format!(
                "{id}'s keys are off (Settings, Keyboard, or {} for the session)",
                victi_config::plugin::keys::PANIC
            )),
            "enter" => {
                {
                    let mut s = self.mode.lock().unwrap();
                    let armed = s.armed.take();
                    if !armed.is_some_and(|(p, at)| p == id && at.elapsed() <= ARMED_FOR) {
                        return Err("the keyboard mode starts only from a press of its own shortcut".into());
                    }
                    if let Some(a) = &s.active {
                        return Err(format!("another keyboard mode is on ({}'s)", a.plugin));
                    }
                    // Noted before metator is asked: its `plugin-mode-start`
                    // may come before its answer.
                    s.active = Some(Active {
                        plugin: id.to_owned(),
                        output: String::new(),
                        shown: false,
                    });
                }
                // A plugin's popup holds the keyboard: it closes first, and
                // metator is asked again until its surface has gone.
                let popup = self.popup_open.lock().unwrap().is_some();
                self.popup_close();
                let line = request(id, &spec);
                let mut answer = to_metator(&line);
                for _ in 0..10 {
                    match &answer {
                        Err(e) if popup && e.contains("victi-plugpop") => {
                            std::thread::sleep(Duration::from_millis(100));
                            answer = to_metator(&line);
                        }
                        _ => break,
                    }
                }
                let mut s = self.mode.lock().unwrap();
                match answer {
                    Ok(answer) => {
                        if let Some(a) = s.active.as_mut().filter(|a| a.plugin == id && a.output.is_empty()) {
                            answer["output"].as_str().unwrap_or("").clone_into(&mut a.output);
                        }
                        Ok(Value::Bool(true))
                    }
                    Err(e) => {
                        if s.active.as_ref().is_some_and(|a| a.plugin == id && !a.shown) {
                            s.active = None;
                        }
                        Err(e)
                    }
                }
            }
            "leave" => {
                let on = self
                    .mode
                    .lock()
                    .unwrap()
                    .active
                    .as_ref()
                    .is_some_and(|a| a.plugin == id);
                if on {
                    to_metator(&format!("plugin-mode-end {id}"))?;
                }
                Ok(Value::Null)
            }
            other => Err(format!("no keyboard mode question \"{other}\"")),
        }
    }

    /// What metator says of the mode: `plugin-mode-start`, `plugin-mode`
    /// (an action's name) and `plugin-mode-end` (why).
    pub fn mode_event(&self, v: &Value) {
        let plugin = v["plugin"].as_str().unwrap_or("");
        let mine = self
            .mode
            .lock()
            .unwrap()
            .active
            .as_ref()
            .is_some_and(|a| a.plugin == plugin);
        match v["event"].as_str().unwrap_or("") {
            "plugin-mode-start" if mine => {
                if let Some(a) = self.mode.lock().unwrap().active.as_mut() {
                    a.shown = true;
                    if let Some(o) = v["output"].as_str() {
                        o.clone_into(&mut a.output);
                    }
                }
                self.mode_say();
            }
            "plugin-mode" if mine => {
                let action = v["action"].as_str().unwrap_or("");
                let listed = self
                    .with(plugin, |e| {
                        e.plugin
                            .manifest
                            .keys
                            .mode
                            .as_ref()
                            .is_some_and(|m| m.keys.values().any(|a| a == action))
                    })
                    .unwrap_or(false);
                if listed {
                    let _ = self.event(plugin, "mode", vec![json!(action)]);
                }
            }
            "plugin-mode-end" => {
                let was = {
                    let mut s = self.mode.lock().unwrap();
                    if s.active.as_ref().is_some_and(|a| a.plugin == plugin) {
                        s.active.take()
                    } else {
                        None
                    }
                };
                if was.is_some() {
                    self.mode_say();
                    let _ = self.event(plugin, "mode-end", vec![v["why"].clone()]);
                }
            }
            _ => {}
        }
    }

    /// The mode's plugin is no longer enabled and running (turned off,
    /// stopped, failed, its host stopped by the watchdog): the mode ends.
    pub(super) fn mode_check(&self) {
        let Some(plugin) = self.mode.lock().unwrap().active.as_ref().map(|a| a.plugin.clone()) else {
            return;
        };
        let runs = {
            let inner = self.inner.lock().unwrap();
            inner.enabled.contains(&plugin)
                && inner
                    .entries
                    .get(&plugin)
                    .is_some_and(|e| e.state == "running" && e.tx.is_some())
        };
        if !runs {
            self.mode_end_now(&plugin, "its plugin stopped");
        }
    }

    /// Ends the mode from here (and forgets it at once: metator's
    /// `plugin-mode-end` that follows finds nothing).
    pub(super) fn mode_end_now(&self, plugin: &str, why: &str) {
        let was = self.mode.lock().unwrap().active.take();
        if was.is_none() {
            return;
        }
        eprintln!("victi-shell: plugin {plugin}: keyboard mode ended: {why}");
        self.mode_say();
        let line = format!("plugin-mode-end {plugin}");
        std::thread::spawn(move || {
            if let Err(e) = to_metator(&line) {
                eprintln!("victi-shell: the keyboard mode's end not told to metator: {e}");
            }
        });
    }

    /// metator went away (or came back): no mode is on.
    pub fn mode_metator_gone(&self) {
        let mut s = self.mode.lock().unwrap();
        s.armed = None;
        if s.active.take().is_some() {
            drop(s);
            self.mode_say();
        }
    }

    /// A press outside the panel (`pop.req` "SEQ keymode close"): the mode
    /// ends.
    pub(super) fn mode_close_pressed(&self) {
        let plugin = self.mode.lock().unwrap().active.as_ref().map(|a| a.plugin.clone());
        if let Some(p) = plugin {
            self.mode_end_now(&p, "a press outside its panel");
        }
    }

    /// Whether a mode is on, and whose (`plugin status`, tests).
    pub fn mode_on(&self) -> Option<String> {
        self.mode.lock().unwrap().active.as_ref().map(|a| a.plugin.clone())
    }

    /// The panel's lines for plugpop/plugpop.scn: `km.screen` (empty:
    /// hidden), `km.title`, `km.glyph`, `km.rows`.
    fn mode_say(&self) {
        let active = self.mode.lock().unwrap().active.clone().filter(|a| a.shown);
        let shown = active.and_then(|a| {
            self.with(&a.plugin, |e| {
                let m = &e.plugin.manifest;
                let mode = m.keys.mode.as_ref()?;
                let title = if mode.label.is_empty() {
                    m.plugin.name.clone()
                } else {
                    format!("{}: {}", m.plugin.name, mode.label)
                };
                Some((a.output.clone(), title, super::kit::glyph(&m.plugin.icon), rows(mode)))
            })
            .flatten()
        });
        let one = |s: &str| s.replace(['\n', '\r'], " ");
        let lines = match shown {
            Some((output, title, glyph, rows)) => vec![
                format!("text km.rows {rows}"),
                format!("text km.title {}", one(&title)),
                format!("text km.glyph {glyph}"),
                format!("text km.screen {}", one(&output)),
            ],
            None => vec!["text km.screen ".to_owned()],
        };
        self.mode_feed.set(lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ModeSpec {
        let m = Manifest::parse(
            r#"
[plugin]
id = "resize"
name = "Resize"
version = "1.0.0"
author = "A"
licence = "MIT"
description = "d"
kind = "automation"
icon = "gear"
[requires]
api = 1
victide = ">=0.3.0"
[shell]
main = "main.luau"
provides = []
[permissions]
keyboard_mode = true
[[keys.actions]]
name = "resize"
label = "Resize mode"
chord = "Super+R"
[keys.mode]
action = "resize"
label = "Resize"
timeout = 5
unlisted = "swallow"
keys = { h = "narrower", "Shift+l" = "much-wider", Return = "done" }
[keys.mode.labels]
narrower = "Narrower"
"#,
        )
        .unwrap();
        m.keys.mode.unwrap()
    }

    /// metator is asked for the approved table, nothing the plugin says at
    /// run time; the panel lists each key with its label, and Escape.
    #[test]
    fn the_table_is_the_manifest_s_and_the_panel_lists_it() {
        let s = spec();
        assert_eq!(
            request("resize", &s),
            "plugin-mode resize 5000 swallow Return done Shift+l much-wider h narrower"
        );
        let r = rows(&s);
        let r = r.as_array().unwrap();
        assert_eq!(r.last().unwrap(), &json!({ "k": "Esc", "t": "Leave" }));
        assert!(r.contains(&json!({ "k": "H", "t": "Narrower" })));
        assert!(r.contains(&json!({ "k": "Shift+L", "t": "much-wider" })));
    }

    /// No mode without a press of its own shortcut: an ask with nothing
    /// armed, by another plugin, or twice for one press is refused before
    /// metator is asked.
    #[test]
    fn a_mode_needs_a_press_of_its_own_shortcut_and_one_press_starts_one() {
        let p = Plugins::new();
        let m = Manifest::parse(
            r#"
[plugin]
id = "resize"
name = "Resize"
version = "1.0.0"
author = "A"
licence = "MIT"
description = "d"
kind = "automation"
icon = "gear"
[requires]
api = 1
victide = ">=0.3.0"
[shell]
main = "main.luau"
provides = []
[permissions]
keyboard_mode = true
[[keys.actions]]
name = "resize"
label = "Resize mode"
chord = "Super+R"
[keys.mode]
action = "resize"
keys = { h = "narrower" }
"#,
        )
        .unwrap();
        // Nothing armed.
        let e = p.mode_ask("resize", &m, "enter").unwrap_err();
        assert!(e.contains("press of its own shortcut"), "{e}");
        // Armed for another plugin.
        p.mode.lock().unwrap().armed = Some(("other".into(), Instant::now()));
        assert!(p.mode_ask("resize", &m, "enter").is_err());
        // Armed too long ago.
        p.mode.lock().unwrap().armed = Some(("resize".into(), Instant::now() - ARMED_FOR * 2));
        assert!(p.mode_ask("resize", &m, "enter").is_err());
        // The press is spent by the first ask, whatever came of it.
        assert!(p.mode.lock().unwrap().armed.is_none());
        // A plugin without the grant.
        let mut no = m.clone();
        no.permissions.keyboard_mode = false;
        p.mode.lock().unwrap().armed = Some(("resize".into(), Instant::now()));
        assert!(
            p.mode_ask("resize", &no, "enter")
                .unwrap_err()
                .contains("no permission")
        );
        // A press of a plugin that is not enabled arms nothing.
        p.mode_arm("resize", "resize");
        assert!(p.mode.lock().unwrap().armed.is_none());
        // An event of a mode not on reaches nobody.
        p.mode_event(&json!({ "event": "plugin-mode", "plugin": "resize", "action": "narrower" }));
        assert!(p.mode_on().is_none());
    }

    /// A mode whose plugin is not running (turned off, stopped, its host
    /// stopped by the watchdog) ends at the next look at the registry, and
    /// the panel goes; metator going away ends it too.
    #[test]
    fn a_mode_ends_with_its_plugin_and_with_metator() {
        let p = Plugins::new();
        let on = |p: &Plugins| {
            p.mode.lock().unwrap().active = Some(Active {
                plugin: "resize".into(),
                output: "HEADLESS-1".into(),
                shown: true,
            });
        };
        on(&p);
        assert_eq!(p.mode_on().as_deref(), Some("resize"));
        p.mode_check();
        assert!(p.mode_on().is_none());
        assert!(p.mode_feed.snapshot().1.contains(&"text km.screen ".to_owned()));
        on(&p);
        p.mode_metator_gone();
        assert!(p.mode_on().is_none());
        // Its end told by metator after: nothing to end, nothing heard.
        p.mode_event(&json!({ "event": "plugin-mode-end", "plugin": "resize", "why": "ended" }));
        assert!(p.mode_on().is_none());
    }
}
