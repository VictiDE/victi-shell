//! The screen-sampling indicator (victi-session's docs/plugins.md,
//! "Window thumbnails"): while a plugin holds live window thumbnails, the
//! bar shows the item `screen_sampling`, naming it. A press lists them,
//! each with "Stop": the shell's own list, drawn by the plugins' popup
//! scene as a popup of the key [`KEY`] (no plugin id has an underscore, so
//! none can take it); under a shell look the item is a status-notifier
//! item of the shell's, whose activation opens the same list.
//!
//! "Stop" takes the plugin's thumbnails away for the session
//! ([`Plugins::sampling_stop`]); Settings shows it stopped until it is
//! turned on again (`psample:ID`), as the panic combination's plugins'
//! keys.
//!
//! The bars are told `fact sampling.on`, `text sampling.who` (the names)
//! and `text sampling.glyph` ([`Plugins::sampling_feed`]).

use serde_json::{Value, json};

use super::{Plugins, kit};

/// The key of the shell's list of the plugins watching the screen: the
/// bar's protected item's name, and its popup's.
pub const KEY: &str = "screen_sampling";

/// Its title, as the popup and the tray item name it.
pub const TITLE: &str = "Screen sampling";

/// What a plugin is doing with the screen, as the list says it.
const THUMBNAILS: &str = "Shows live pictures of your windows";

impl Plugins {
    /// The plugins watching the screen now: id and name.
    pub fn sampling_now(&self) -> Vec<(String, String)> {
        let Some(id) = self.thumbs_live() else {
            return Vec::new();
        };
        let name = self
            .with(&id, |e| e.plugin.manifest.plugin.name.clone())
            .unwrap_or_else(|| id.clone());
        vec![(id, name)]
    }

    /// The plugins that may watch the screen now (running, granted, not
    /// stopped): the list a press on the item shows, each with "Stop". A
    /// plugin's thumbnails live only while its popup is open, and the list
    /// is a popup of its own, so it names every one that may, not only
    /// the one that did a moment ago.
    pub fn sampling_may(&self) -> Vec<(String, String)> {
        let stopped = self.sampling_stopped();
        let inner = self.inner.lock().unwrap();
        inner
            .enabled
            .iter()
            .filter(|id| !stopped.contains(id))
            .filter_map(|id| inner.entries.get(id).map(|e| (id, e)))
            .filter(|(_, e)| e.state == "running" && e.approved && e.plugin.manifest.permissions.window_thumbnails)
            .map(|(id, e)| (id.clone(), e.plugin.manifest.plugin.name.clone()))
            .collect()
    }

    /// The list's blocks (the kit's), as the popup draws them.
    pub(super) fn sampling_blocks(&self) -> Value {
        let mut blocks = vec![json!({
            "type": "text", "style": "secondary", "text":
                "These plugins can see your screen. Stop takes it away for this session; \
                 Settings, Plugins turns it on again.",
        })];
        let live: Vec<String> = self.sampling_now().into_iter().map(|(id, _)| id).collect();
        for (id, name) in self.sampling_may() {
            let sub = if live.contains(&id) {
                format!("{THUMBNAILS}: now")
            } else {
                format!("{THUMBNAILS} while its popup is open")
            };
            blocks.push(json!({ "type": "card", "items": [
                { "type": "row", "label": name, "sub": sub, "icon": "eye" },
                { "type": "buttons", "items": [
                    { "type": "button", "id": format!("stop:{id}"), "label": "Stop", "style": "danger" },
                ]},
            ]}));
        }
        // Checked as a plugin's are: the same rows, the same drawing.
        Value::Array(kit::blocks(&Value::Array(blocks), kit::MAX_POPUP).unwrap_or_default())
    }

    /// The bars' lines.
    pub(super) fn sampling_lines(&self) -> Vec<String> {
        let now = self.sampling_now();
        let who: Vec<&str> = now.iter().map(|(_, n)| n.as_str()).collect();
        // Short enough for a bar: the names, cut at 40 characters.
        let mut who = who.join(", ").replace(['\n', '\r'], " ");
        if who.chars().count() > 40 {
            who = who.chars().take(39).collect::<String>() + "…";
        }
        vec![
            format!("fact sampling.on {}", !now.is_empty()),
            format!("text sampling.who {who}"),
            format!("text sampling.glyph {}", kit::glyph("eye")),
        ]
    }

    /// The status-notifier item under a shell look: an entry as the
    /// plugins' list gives them ([`super::sni`] reads it the same way).
    pub(super) fn sampling_entry(&self) -> Option<Value> {
        let now = self.sampling_now();
        if now.is_empty() {
            return None;
        }
        let who: Vec<&str> = now.iter().map(|(_, n)| n.as_str()).collect();
        Some(json!({
            "id": KEY, "name": TITLE, "enabled": true, "state": "running",
            "indicator": {
                "icon": "eye", "text": "", "state": "attention",
                "tooltip": format!("Seeing your screen: {}", who.join(", ")),
            },
        }))
    }

    /// Something changed what is watched: the bars, the popup and the tray
    /// told (only a change is sent).
    pub(super) fn sampling_changed(&self) {
        self.sampling_feed.set(self.sampling_lines());
        self.publish();
    }

    /// A press in the list: "stop:ID".
    pub(super) fn sampling_act(&self, n: u64) -> Result<(), String> {
        let blocks = self.sampling_blocks();
        let rows = kit::flatten(blocks.as_array().map_or(&[][..], Vec::as_slice));
        let (i, what) = ((n / 8) as usize, n % 8);
        let r = rows.get(i).ok_or_else(|| format!("{KEY}: no row {i}"))?;
        if r["kind"] != "buttons" || what == 0 {
            return Err(format!("{KEY}: nothing to press in row {i}"));
        }
        let element = r[format!("bi{}", what - 1)].as_str().unwrap_or("");
        let id = element
            .strip_prefix("stop:")
            .ok_or_else(|| format!("{KEY}: no stop in row {i}"))?;
        self.sampling_stop(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key is no plugin's: an id has no underscore.
    #[test]
    fn the_list_s_key_is_no_plugin_s() {
        let toml = format!(
            "[plugin]\nid = \"{KEY}\"\nname = \"x\"\nversion = \"1.0.0\"\nkind = \"shell\"\n\
             [requires]\napi = 1\n[shell]\nmain = \"main.luau\"\nprovides = [\"indicator\"]\n"
        );
        assert!(victi_config::plugin::manifest::Manifest::parse(&toml).is_err());
    }

    /// Nothing watched: the bars say so, there is no list and no tray item.
    #[test]
    fn nothing_watched_nothing_shown() {
        let p = Plugins::new();
        assert!(p.sampling_now().is_empty());
        assert!(p.sampling_entry().is_none());
        assert_eq!(p.sampling_lines()[0], "fact sampling.on false");
        assert_eq!(
            p.sampling_blocks().as_array().unwrap().len(),
            1,
            "{}",
            p.sampling_blocks()
        );
    }
}
