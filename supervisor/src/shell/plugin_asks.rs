//! What a plugin's host asks the shell (victi-session's docs/plugins.md,
//! §6): the system's state, a change of it, the clipboard history, a
//! notification. Every question is checked against the plugin's approved
//! manifest here again, whatever its host checked.

use serde_json::{Value, json};
use victi_config::plugin::manifest::Manifest;

use super::Shell;
use crate::clipboard::Kind as ClipKind;

impl Shell {
    pub(crate) fn plugin_asks(
        &self,
        id: &str,
        m: &Manifest,
        what: &str,
        name: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let p = &m.permissions;
        match what {
            "get" => {
                if !p.read.iter().any(|r| r == name) {
                    return Err(format!("{id} has no permission to read \"{name}\""));
                }
                self.plugin_read(name)
            }
            "set" => {
                if !p.control.iter().any(|c| c == name) {
                    return Err(format!("{id} has no permission to control \"{name}\""));
                }
                self.plugin_control(name, args).map(|()| Value::Null)
            }
            "history" => {
                if !p.clipboard_history {
                    return Err(format!("{id} has no permission to read the clipboard history"));
                }
                self.history_for_plugin()
            }
            "restore" => {
                if !p.clipboard_history {
                    return Err(format!("{id} has no permission to use the clipboard history"));
                }
                self.history_for_plugin()?;
                let entry = args.as_u64().and_then(|i| self.history.lock().unwrap().get(i).cloned());
                let e = entry.ok_or("no such entry in the history")?;
                let id = self.remember(e.kind.clone(), &e.mime, (*e.bytes).clone());
                if let Some(id) = id {
                    self.offer_entry(id);
                }
                Ok(Value::Null)
            }
            "copy" => {
                if !p.clipboard_write {
                    return Err(format!("{id} has no permission to copy"));
                }
                let text = args.as_str().ok_or("copy: a text")?;
                if *self.locked.lock().unwrap() {
                    return Err("the session is locked".into());
                }
                self.copy(ClipKind::Text, "text/plain;charset=utf-8", text.as_bytes().to_vec());
                Ok(Value::Null)
            }
            "notify" => {
                if !p.notify {
                    return Err(format!("{id} has no permission to notify"));
                }
                let n = self.notifier().ok_or("no notification service")?;
                let title = args["title"].as_str().unwrap_or("");
                let body = args["body"].as_str().unwrap_or("");
                n.send(&m.plugin.name, title, body, "", None, &[], Box::new(|_| {}))?;
                Ok(Value::Null)
            }
            other => Err(format!("no question \"{other}\"")),
        }
    }

    /// The history as a plugin with the grant reads it: text entries only,
    /// never while the session is locked or the history is off.
    fn history_for_plugin(&self) -> Result<Value, String> {
        if *self.locked.lock().unwrap() {
            return Err("the session is locked".into());
        }
        if !self.settings.lock().unwrap().0.clipboard.enabled {
            return Err("the clipboard history is off".into());
        }
        let h = self.history.lock().unwrap();
        let list: Vec<Value> = h
            .entries()
            .filter(|e| matches!(e.kind, ClipKind::Text))
            .take(200)
            .map(|e| {
                let text = String::from_utf8_lossy(&e.bytes);
                let text: String = text.chars().take(4096).collect();
                json!({ "id": e.id, "text": text, "when": e.when })
            })
            .collect();
        Ok(Value::Array(list))
    }

    /// `read` grants the shell answers itself (`load` the host reads).
    pub(super) fn plugin_read(&self, name: &str) -> Result<Value, String> {
        let wm = self.wm.lock().unwrap();
        let state = wm.state.as_ref().ok_or("the window manager has said nothing yet")?;
        Ok(match name {
            "outputs" => Value::Array(
                state
                    .outputs
                    .iter()
                    .map(|o| json!({ "name": o.name, "focused": o.focused, "primary": o.primary, "rect": o.rect }))
                    .collect(),
            ),
            "workspaces" => Value::Array(
                state
                    .outputs
                    .iter()
                    .flat_map(|o| {
                        o.workspaces.iter().map(move |w| {
                            json!({ "output": o.name, "index": w.index, "active": w.active, "occupied": w.occupied })
                        })
                    })
                    .collect(),
            ),
            "windows" => Value::Array(
                state
                    .windows
                    .iter()
                    .map(|w| json!({ "id": w.window, "app_id": w.app_id, "title": w.title, "output": w.output, "visible": w.visible }))
                    .collect(),
            ),
            "layout" => json!({ "layout": state.layout, "keyboard": state.keyboard.as_ref().map(|k| k.name.clone()) }),
            other => return Err(format!("\"{other}\" is not given to plugins in this version")),
        })
    }

    /// `control` grants: through metator's actions, as the bar asks.
    fn plugin_control(&self, name: &str, args: &Value) -> Result<(), String> {
        let word = |k: &str| {
            args[k]
                .as_str()
                .map(str::to_owned)
                .or_else(|| args[k].as_u64().map(|n| n.to_string()))
        };
        match name {
            "workspaces" => {
                let n = word("workspace").ok_or("workspaces: { workspace = N }")?;
                self.wm_act(&["focus-workspace".to_owned(), n])
            }
            "windows" => {
                let w = word("window").ok_or("windows: { window = ID, action = \"focus\" | \"close\" }")?;
                let action = match args["action"].as_str().unwrap_or("focus") {
                    "focus" => "focus-window",
                    "close" => "close-window",
                    other => return Err(format!("windows: no action \"{other}\"")),
                };
                self.wm_act(&[action.to_owned(), w])
            }
            "notifications" => {
                let on = args["dnd"].as_bool().ok_or("notifications: { dnd = true | false }")?;
                self.answer(&["notifications", "dnd", if on { "on" } else { "off" }])
                    .map(|_| ())
            }
            "night-light" => {
                let on = args["on"].as_bool().ok_or("night-light: { on = true | false }")?;
                self.answer(&["night-light", if on { "on" } else { "off" }]).map(|_| ())
            }
            other => Err(format!("\"{other}\" cannot be controlled by plugins in this version")),
        }
    }
}
