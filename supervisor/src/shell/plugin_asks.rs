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
                self.plugin_control(name, args).map(|()| Value::Bool(true))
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
            // Arranging the shell (victi.arrange): its whole arrangement,
            // or the places as they are.
            "arrange" => {
                if !p.arrange {
                    return Err(format!("{id} has no permission to arrange the shell"));
                }
                match name {
                    "set" => {
                        let ops: Vec<victi_config::arrange::Op> =
                            serde_json::from_value(args.clone()).map_err(|e| format!("arrange: {e}"))?;
                        self.plugins.set_arrange(id, ops)?;
                        Ok(Value::Bool(true))
                    }
                    "places" => Ok(self.places.report()),
                    other => Err(format!("arrange: no \"{other}\"")),
                }
            }
            other => Err(format!("no question \"{other}\"")),
        }
    }

    /// The panic combination, Ctrl+Alt+Shift+Escape (metator's
    /// `plugin-keys-panic`): plugins' remaps and keyboard mode off for the
    /// session, said once in a notification naming them.
    pub(crate) fn plugin_keys_panic(&self) {
        let ids = self.plugins.keys_panic();
        if ids.is_empty() {
            return;
        }
        let names: Vec<String> = ids
            .iter()
            .map(|id| {
                victi_config::plugin::find(id)
                    .map(|p| p.manifest.plugin.name.clone())
                    .unwrap_or_else(|_| id.clone())
            })
            .collect();
        let body = format!(
            "Key remaps and keyboard modes of {} are off until you turn them on in Settings, Keyboard.",
            names.join(", ")
        );
        if let Some(n) = self.notifier()
            && let Err(e) = n.send(
                "Settings",
                "Plugins' keys turned off",
                &body,
                "input-keyboard",
                None,
                &[],
                Box::new(|_| {}),
            )
        {
            eprintln!("victi-shell: {e}");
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

    /// `read` grants the shell answers itself (`load` the host reads):
    /// the window manager's, the notifications', and those the plugins'
    /// sources read once for all (plugins/system.rs).
    pub(super) fn plugin_read(&self, name: &str) -> Result<Value, String> {
        match name {
            "battery" | "volume" | "network" | "media" => return self.plugins.system_read(name),
            "notifications" => return Ok(self.notifications_for_plugins()),
            _ => {}
        }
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
                let n = word("workspace")
                    .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or("workspaces: { workspace = N }")?;
                self.wm_act(&["focus-workspace".to_owned(), n])
            }
            "windows" => {
                const HOW: &str =
                    "windows: { window = ID, action = \"focus\" | \"close\" | \"minimize\" | \"move\", workspace = N }";
                // A window's id as the `windows` read gives it, of a window
                // the window manager has now.
                let w = word("window").filter(|w| !w.is_empty()).ok_or(HOW)?;
                let state = self.wm_state().ok_or("no window manager")?;
                if !state.windows.iter().any(|x| x.window == w) {
                    return Err(format!("windows: no window {w}"));
                }
                match args["action"].as_str().unwrap_or("focus") {
                    "focus" => self.wm_act(&["focus-window".to_owned(), w]),
                    "close" => self.wm_act(&["close-window".to_owned(), w]),
                    "minimize" => self.wm_act(&["minimize-window".to_owned(), w]),
                    "move" => {
                        let ws = word("workspace")
                            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                            .ok_or(HOW)?;
                        self.wm_act(&["move-window-to-workspace".to_owned(), ws, "--window".to_owned(), w])
                    }
                    other => Err(format!("windows: no action \"{other}\" ({HOW})")),
                }
            }
            "volume" | "media" => self.plugins.system_control(name, args),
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

    /// A plugin's indicator pressed on a look's own bar (Planum's panel) at
    /// `x` of `output`: its popup at that point of the panel's edge (the
    /// side of the usable area the panel reserves), or the plugin's press
    /// when it has none (`Plugins::activated`).
    pub(crate) fn plugin_pop(&self, output: Option<&str>, key: &str, x: &str) {
        let x: f64 = x.parse().unwrap_or(-1.0);
        let point = {
            let wm = self.wm.lock().unwrap();
            wm.state.as_ref().and_then(|st| {
                let o = st.outputs.iter().find(|o| Some(o.name.as_str()) == output)?;
                (x >= 0.0).then(|| edge_point(o.rect, o.usable_area.unwrap_or(o.rect), x))
            })
        };
        let (px, py) = point.unwrap_or((-1.0, -1.0));
        self.plugins.activated(key, px.round() as i32, py.round() as i32);
    }

    /// Where a plugin's popup goes under a shell look: on the output that
    /// holds the point (global logical pixels; none given, the one the
    /// pointer is on, else the focused one, and the middle of the edge its
    /// bar is on), placed by `plugins::place` with the room the look's
    /// style says, its width and height from the font size and its rows.
    pub(crate) fn place_popup(&self, x: f64, y: f64, body: f64) -> Option<crate::plugins::popup::Placed> {
        use crate::plugins::place;
        let font = self.settings.lock().unwrap().1.font_size;
        let ui = font / 11.0;
        let room = self
            .look_style()
            .and_then(|s| s.room)
            .map_or([0.0; 4], |r| [r.top, r.right, r.bottom, r.left]);
        let wm = self.wm.lock().unwrap();
        let st = wm.state.as_ref()?;
        let holds = |r: [f64; 4]| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3];
        // (0, 0) is what a tray that does not know the point sends (the
        // status-notifier convention, and scaena's `tray.activate`): no point.
        let given = x >= 0.0 && y >= 0.0 && (x, y) != (0.0, 0.0);
        let out = st
            .outputs
            .iter()
            .find(|o| given && holds(o.rect))
            .or_else(|| st.outputs.iter().find(|o| o.pointer))
            .or_else(|| st.outputs.iter().find(|o| o.focused))
            .or_else(|| st.outputs.first())?;
        let r = out.rect;
        let at = if given && holds(r) {
            (x, y)
        } else {
            // The middle of the edge the look's bar is on (the top without one).
            let [top, right, bottom, left] = room;
            let most = top.max(right).max(bottom).max(left);
            if most > 0.0 && most == bottom {
                (r[0] + r[2] / 2.0, r[1] + r[3])
            } else if most > 0.0 && most == left {
                (r[0], r[1] + r[3] / 2.0)
            } else if most > 0.0 && most == right && most != top {
                (r[0] + r[2], r[1] + r[3] / 2.0)
            } else {
                (r[0] + r[2] / 2.0, r[1])
            }
        };
        let w = (320.0 * ui).round();
        let want = 2.0 * 12.0 + (36.0 * ui).round() + body * ui + 4.0;
        let usable = out.usable_area.unwrap_or(r);
        let (px, py, h) = place::place(r, usable, room, at, (w, want));
        Some(crate::plugins::popup::Placed {
            output: out.name.clone(),
            x: px,
            y: py,
            w,
            h,
        })
    }

    /// `read = ["notifications"]`: how many the centre holds and whether
    /// do not disturb is on; never what they say.
    pub(crate) fn notifications_for_plugins(&self) -> Value {
        let v = self.relay_values.lock().unwrap();
        json!({ "count": v.0.parse::<u64>().unwrap_or(0), "dnd": v.1 == "true" })
    }
}

/// The point a look's own panel was pressed at, global: `x` from the
/// output's left, on the edge of the usable area its panel reserves (the
/// bottom one when it reserves as much at both, or nothing).
fn edge_point(rect: [f64; 4], usable: [f64; 4], x: f64) -> (f64, f64) {
    let below = (rect[1] + rect[3]) - (usable[1] + usable[3]);
    let above = usable[1] - rect[1];
    let y = if below >= above {
        usable[1] + usable[3] - 1.0
    } else {
        usable[1]
    };
    (rect[0] + x.clamp(0.0, (rect[2] - 1.0).max(0.0)), y)
}

#[cfg(test)]
mod tests {
    //! Every grant the shell answers: refused without it (the error names
    //! it), answered with it, and a change refused without the control
    //! grant even when the read grant is there.

    use serde_json::json;
    use victi_config::plugin::manifest::Manifest;

    fn manifest(perms: &str) -> Manifest {
        Manifest::parse(&format!(
            "[plugin]\nid = \"g\"\nname = \"G\"\nversion = \"1.0.0\"\nkind = \"shell\"\n[requires]\napi = 1\n\
             [shell]\nmain = \"main.luau\"\nprovides = [\"indicator\"]\n[permissions]\n{perms}\n"
        ))
        .unwrap()
    }

    #[test]
    fn each_read_and_control_grant_is_served_and_refused_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let shell = super::super::tests::bare_shell(dir.path());
        {
            let mut s = shell.plugins.sources.lock().unwrap();
            s.fake.insert(
                "battery".into(),
                json!({ "present": true, "percent": 81, "charging": false, "full": false }),
            );
            s.fake.insert(
                "volume".into(),
                json!({ "present": true, "volume": 0.4, "muted": false }),
            );
            s.fake.insert(
                "network".into(),
                json!({ "online": true, "kind": "wifi", "name": "home" }),
            );
            s.fake.insert(
                "media".into(),
                json!({ "present": true, "playing": true, "title": "Song" }),
            );
        }
        shell.notifications_said("fact notif.count 3");
        let none = manifest("");
        for what in ["battery", "volume", "network", "media", "notifications"] {
            let e = shell.plugin_asks("g", &none, "get", what, &json!(null)).unwrap_err();
            assert!(e.contains(&format!("no permission to read \"{what}\"")), "{what}: {e}");
            let with = manifest(&format!("read = [\"{what}\"]"));
            let v = shell.plugin_asks("g", &with, "get", what, &json!(null)).unwrap();
            assert!(v.is_object(), "{what}: {v}");
        }
        let with = manifest("read = [\"notifications\"]");
        assert_eq!(
            shell
                .plugin_asks("g", &with, "get", "notifications", &json!(null))
                .unwrap(),
            json!({ "count": 3, "dnd": false })
        );
        let with = manifest("read = [\"battery\"]");
        assert_eq!(
            shell.plugin_asks("g", &with, "get", "battery", &json!(null)).unwrap()["percent"],
            81
        );

        // Control: refused with only the read grant; done with the control grant.
        for (what, args) in [
            ("volume", json!({ "volume": 0.5 })),
            ("media", json!({ "action": "next" })),
        ] {
            let read_only = manifest(&format!("read = [\"{what}\"]"));
            let e = shell.plugin_asks("g", &read_only, "set", what, &args).unwrap_err();
            assert!(
                e.contains(&format!("no permission to control \"{what}\"")),
                "{what}: {e}"
            );
            let control = manifest(&format!("control = [\"{what}\"]"));
            shell.plugin_asks("g", &control, "set", what, &args).unwrap();
        }
        let done = shell.plugins.sources.lock().unwrap().controlled.clone();
        assert_eq!(
            done,
            [
                ("volume".to_owned(), json!({ "volume": 0.5 })),
                ("media".to_owned(), json!({ "action": "next" }))
            ]
        );
        // The window manager's grants: refused without, and their arguments
        // checked (no words for a window's id or a workspace).
        for what in ["windows", "workspaces", "notifications", "night-light"] {
            let read_only = manifest(if what == "night-light" {
                ""
            } else {
                "read = [\"windows\"]"
            });
            let e = shell.plugin_asks("g", &read_only, "set", what, &json!({})).unwrap_err();
            assert!(
                e.contains(&format!("no permission to control \"{what}\"")),
                "{what}: {e}"
            );
        }
        let c = manifest("control = [\"windows\", \"workspaces\"]");
        // A window is named by the id the `windows` read gives, and only one
        // the window manager has is passed on to it.
        let e = shell
            .plugin_asks(
                "g",
                &c,
                "set",
                "windows",
                &json!({ "window": "limen-window-7", "action": "close" }),
            )
            .unwrap_err();
        assert!(e.contains("no window manager"), "{e}");
        shell.wm.lock().unwrap().state = Some(crate::metator::State {
            windows: vec![crate::metator::WindowGeom {
                window: "limen-window-7".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        for (args, why) in [
            (
                json!({ "window": "1; rm", "action": "close" }),
                "windows: no window 1; rm",
            ),
            (json!({ "window": "", "action": "close" }), "windows: {"),
            (
                json!({ "window": "limen-window-7", "action": "move", "workspace": "x y" }),
                "windows: {",
            ),
            (
                json!({ "window": "limen-window-7", "action": "explode" }),
                "windows: no action",
            ),
        ] {
            let e = shell.plugin_asks("g", &c, "set", "windows", &args).unwrap_err();
            assert!(e.contains(why), "{args}: {e}");
        }
        assert!(
            shell
                .plugin_asks("g", &c, "set", "workspaces", &json!({ "workspace": "--follow" }))
                .is_err()
        );
        // The clipboard and notifications: each its own grant.
        for (what, args, why) in [
            ("history", json!(null), "read the clipboard history"),
            ("restore", json!(1), "use the clipboard history"),
            ("copy", json!("x"), "permission to copy"),
            ("notify", json!({ "title": "t" }), "permission to notify"),
        ] {
            let e = shell
                .plugin_asks("g", &manifest("read = [\"windows\"]"), what, "", &args)
                .unwrap_err();
            assert!(e.contains(why), "{what}: {e}");
        }
    }

    /// Planum's panel at the bottom (46 px reserved), then at the top, on
    /// an output right of another: the point on the panel's inner edge.
    #[test]
    fn a_press_on_a_looks_own_panel_is_on_its_edge() {
        let rect = [1280.0, 0.0, 1920.0, 1080.0];
        assert_eq!(
            super::edge_point(rect, [1280.0, 0.0, 1920.0, 1034.0], 1700.0),
            (2980.0, 1033.0)
        );
        assert_eq!(
            super::edge_point(rect, [1280.0, 46.0, 1920.0, 1034.0], 1700.0),
            (2980.0, 46.0)
        );
        assert_eq!(super::edge_point(rect, rect, 5000.0), (3199.0, 1079.0));
    }
}
