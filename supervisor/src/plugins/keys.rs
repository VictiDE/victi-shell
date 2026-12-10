//! The enabled plugins' shortcuts (victi-config's `plugin::keys`,
//! victi-session's docs/plugins.md, "Keys"): worked out from what each
//! declares, the person's own keys (`[plugins.keys]`) and every binding
//! the window manager has already, which wins; sent to metator
//! (`plugin-keys`), which tells the action's name back when one is pressed
//! (`plugin-key`), never the key. The plugin hears `on("key", name)`.

use serde_json::{Value, json};
use victi_config::plugin::keys::{self, Bound};

use super::Plugins;

impl Plugins {
    /// Every enabled plugin's shortcuts as they stand, in the order the
    /// plugins were enabled (an earlier one keeps a chord a later one
    /// proposes too).
    pub fn shortcuts(&self) -> Vec<Bound> {
        let taken = taken_chords();
        let inner = self.inner.lock().unwrap();
        let overrides = inner.keys.clone();
        let parts: Vec<(&str, &keys::KeysPart)> = inner
            .enabled
            .iter()
            .filter_map(|id| inner.entries.get(id))
            .filter(|e| !e.dev || e.state == "running")
            .map(|e| (e.plugin.id(), &e.plugin.manifest.keys))
            .collect();
        keys::effective(parts, &overrides, &taken)
    }

    /// `plugin-keys ...` for metator: the bound ones.
    pub fn shortcuts_request(&self) -> String {
        let mut line = String::from("plugin-keys");
        for b in self.shortcuts() {
            if let Some(c) = &b.chord {
                line.push_str(&format!(" {c} {} {}", b.plugin, b.action));
            }
        }
        line
    }

    /// Tells metator the shortcuts (after the enabled plugins changed, the
    /// person's keys changed, metator.toml changed, or metator came back). Not on the caller's
    /// thread: metator may be slow to answer.
    pub fn send_shortcuts(&self) {
        self.send_remaps();
        let line = self.shortcuts_request();
        {
            let mut last = self.keys_sent.lock().unwrap();
            if last.as_deref() == Some(line.as_str()) {
                return;
            }
            *last = Some(line.clone());
        }
        std::thread::spawn(move || {
            let Some(path) = crate::metator::socket_path() else {
                return;
            };
            if let Err(e) = crate::metator::request(&path, &line) {
                eprintln!("victi-shell: plugin shortcuts not sent to metator: {e}");
            }
        });
    }

    /// metator came back (or went): the shortcuts are sent again.
    pub fn metator_back(&self) {
        *self.keys_sent.lock().unwrap() = None;
        *self.remaps_sent.lock().unwrap() = None;
        self.send_shortcuts();
        self.send_remaps();
    }

    /// A plugin's shortcut was pressed (metator's `plugin-key`): the
    /// plugin hears the action's name, if it declares it and runs.
    pub fn shortcut_pressed(&self, id: &str, action: &str) -> Result<(), String> {
        let declared = self
            .with(id, |e| e.plugin.manifest.keys.action(action).is_some())
            .unwrap_or(false);
        if !declared {
            return Err(format!("{id} has no shortcut \"{action}\""));
        }
        // The press of its mode's shortcut lets the mode start, once.
        self.mode_arm(id, action);
        self.event(id, "key", vec![json!(action)])
    }

    /// `msg plugin keys`: the shortcuts as Settings lists them.
    pub fn shortcuts_json(&self) -> Value {
        json!(self.shortcuts())
    }
}

/// The chords the window manager binds already, with what to call each
/// in a note: metator.toml's `[[bindings]]` (its defaults if it has none).
fn taken_chords() -> Vec<(victi_config::Chord, String)> {
    let cfg = victi_config::config_dir()
        .and_then(|d| victi_config::load_dir::<victi_config::MetatorConfig>(&d).ok())
        .unwrap_or_default();
    let mut out: Vec<(victi_config::Chord, String)> = cfg
        .bindings
        .iter()
        .map(|b| (b.chord.clone(), "a shortcut in Settings, Keyboard shortcuts".to_owned()))
        .collect();
    // The panic combination, which drops plugins' remaps and modes.
    if let Ok(p) = keys::PANIC.parse() {
        out.push((p, "kept for dropping plugins' keys".to_owned()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// metator hears no chord of a plugin that is not enabled, and a
    /// press of an undeclared action reaches nobody.
    #[test]
    fn no_plugin_no_shortcut_and_an_undeclared_action_is_refused() {
        let p = Plugins::new();
        assert_eq!(p.shortcuts_request(), "plugin-keys");
        assert!(p.shortcut_pressed("nobody", "anything").is_err());
    }
}
