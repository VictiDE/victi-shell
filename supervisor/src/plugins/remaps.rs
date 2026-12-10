//! The enabled plugins' key remap tables (victi-config's `plugin::remap`,
//! victi-session's docs/plugins.md, "Key remaps"): read from each plugin's
//! approved manifest, never from its host, and sent to metator
//! (`plugin-remaps`), which gives limen the rules for the focused window.
//! A plugin whose host hangs or crashes keeps its remaps; one turned off
//! keeps none.
//!
//! Left out: a plugin not enabled, not approved (or run from a folder with
//! `victi-plugin run`), without the `remap_keys` grant, turned off in
//! Settings (Keyboard, "Plugins' keys": `[plugins] keys_off`), or dropped
//! for the session by the panic combination, Ctrl+Alt+Shift+Escape, until
//! its switch is turned on again (`msg plugin keys-on ID`). The panic
//! combination ends a keyboard mode too, and a plugin dropped or turned
//! off cannot start one.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::Plugins;

impl Plugins {
    /// `plugin-remaps ...` for metator: every table that applies, in the
    /// order the plugins were enabled.
    pub fn remaps_request(&self) -> String {
        let dropped = self.keys_dropped.lock().unwrap().clone();
        let inner = self.inner.lock().unwrap();
        let mut line = String::from("plugin-remaps");
        for id in &inner.enabled {
            let Some(e) = inner.entries.get(id) else {
                continue;
            };
            let m = &e.plugin.manifest;
            if !e.approved
                || e.dev
                || !m.permissions.remap_keys
                || m.keys.remap.is_empty()
                || inner.keys_off.contains(id)
                || dropped.contains(id)
            {
                continue;
            }
            match victi_config::plugin::remap::wire(id, &m.keys) {
                Ok(words) => {
                    for w in words {
                        line.push(' ');
                        line.push_str(&w);
                    }
                }
                Err(e) => eprintln!("victi-shell: plugin {id}: key remaps not used: {e}"),
            }
        }
        line
    }

    /// Tells metator the tables when they changed (or metator came back:
    /// [`Plugins::metator_back`] forgets what was sent). Not on the
    /// caller's thread.
    pub fn send_remaps(&self) {
        let line = self.remaps_request();
        {
            let mut last = self.remaps_sent.lock().unwrap();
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
                eprintln!("victi-shell: plugin key remaps not sent to metator: {e}");
            }
        });
    }

    /// Whether the plugin's keys (its remaps and its keyboard mode) are
    /// off: in Settings, or for the session.
    pub fn keys_are_off(&self, id: &str) -> bool {
        self.inner.lock().unwrap().keys_off.iter().any(|x| x == id) || self.keys_dropped.lock().unwrap().contains(id)
    }

    /// The panic combination was pressed (metator's `plugin-keys-panic`):
    /// every enabled plugin that remaps keys or has a keyboard mode has
    /// them off for the session; a mode on ends. The plugins whose keys
    /// were on (for the one notification the shell gives).
    pub fn keys_panic(&self) -> Vec<String> {
        let ids: Vec<String> = {
            let inner = self.inner.lock().unwrap();
            inner
                .enabled
                .iter()
                .filter(|id| !inner.keys_off.contains(*id))
                .filter(|id| {
                    inner.entries.get(*id).is_some_and(|e| {
                        let m = &e.plugin.manifest;
                        (m.permissions.remap_keys && !m.keys.remap.is_empty())
                            || (m.permissions.keyboard_mode && m.keys.mode.is_some())
                    })
                })
                .cloned()
                .collect()
        };
        let newly: Vec<String> = {
            let mut d = self.keys_dropped.lock().unwrap();
            ids.into_iter().filter(|id| d.insert(id.clone())).collect()
        };
        eprintln!("victi-shell: the panic combination: plugins' keys off for the session");
        if let Some(p) = self.mode_on() {
            self.mode_end_now(&p, "the panic combination");
        }
        self.send_remaps();
        newly
    }

    /// `msg plugin keys-on ID`: the plugin's keys back on after the panic
    /// combination (Settings, turning its switch on).
    pub fn keys_on(&self, id: &str) -> bool {
        let was = self.keys_dropped.lock().unwrap().remove(id);
        if was {
            eprintln!("victi-shell: plugin {id}: keys on again");
            self.send_remaps();
        }
        was
    }

    /// `msg plugin keys-dropped`: the plugins whose keys the panic
    /// combination turned off for the session (Settings shows them off).
    pub fn keys_dropped_json(&self) -> Value {
        json!(self.keys_dropped.lock().unwrap().iter().collect::<Vec<_>>())
    }

    pub fn keys_dropped(&self) -> BTreeSet<String> {
        self.keys_dropped.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No plugin, no table; the panic combination with nothing on drops
    /// nothing, and a plugin's keys turned on that were not off say so.
    #[test]
    fn nothing_enabled_nothing_sent_and_the_panic_drops_nothing() {
        let p = Plugins::new();
        assert_eq!(p.remaps_request(), "plugin-remaps");
        assert!(p.keys_panic().is_empty());
        assert!(!p.keys_on("org.example.x"));
        assert_eq!(p.keys_dropped_json(), json!([]));
        assert!(!p.keys_are_off("org.example.x"));
    }
}
