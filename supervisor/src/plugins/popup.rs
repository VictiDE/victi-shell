//! A plugin's popup (plugpop/plugpop.scn): opened by a press of its
//! indicator at the point the press was, placed by [`super::place`], one at
//! a time; closed by a press outside it, Escape, a second press of its
//! indicator, or its plugin going. The indicator is VictiDE's bar's (`SEQ
//! plugin popup KEY X Y`, the point on the bar's output) or, under a look
//! whose bar is not VictiDE's, its status-notifier item (the item's
//! `Activate` x and y). The plugin hears `open` and `close` with "popup".

use std::sync::Arc;

use serde_json::{Value, json};
use victi_config::plugin::manifest::Provide;

use super::Plugins;

/// Where the popup of a press at a point goes: given the point (global
/// logical pixels) and the height its rows take (in units of `ui`), the
/// output, the popup's place on it, its width and height. The shell gives
/// it (it knows the outputs, the look's room and the font size); `None`
/// when no output holds the point and none has the focus.
pub type Placer = Arc<dyn Fn(f64, f64, f64) -> Option<Placed> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub output: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The popup open now.
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub key: String,
    pub at: (f64, f64),
    pub placed: Placed,
}

impl Plugins {
    /// How the shell places a popup (see [`Placer`]).
    pub fn set_placer(&self, p: Placer) {
        *self.placer.lock().unwrap() = Some(p);
    }

    /// Whether `key` provides an applet (a popup).
    fn has_applet(&self, key: &str) -> bool {
        if key == super::sampling::KEY {
            return !self.sampling_may().is_empty();
        }
        self.with(key, |e| {
            e.plugin
                .manifest
                .shell
                .as_ref()
                .is_some_and(|s| s.provides(Provide::Applet))
        })
        .unwrap_or(false)
    }

    /// The tray item's left button (`Activate x y`): its popup opened at
    /// the point, or closed if it is open; a plugin without one hears the
    /// press.
    pub fn activated(&self, key: &str, x: i32, y: i32) {
        if !self.has_applet(key) {
            let _ = self.event(key, "press", vec![json!("left")]);
            return;
        }
        let was = self.popup_open.lock().unwrap().as_ref().map(|o| o.key.clone());
        self.popup_close();
        if was.as_deref() == Some(key) {
            return;
        }
        let body = if key == super::sampling::KEY {
            super::drawn(key, &self.sampling_blocks())["h"].as_f64().unwrap_or(0.0)
        } else {
            self.with(key, |e| super::drawn(key, &e.popup)["h"].as_f64().unwrap_or(0.0))
                .unwrap_or(0.0)
        };
        let placer = self.placer.lock().unwrap().clone();
        let Some(placed) = placer.and_then(|p| p(f64::from(x), f64::from(y), body)) else {
            return;
        };
        *self.popup_open.lock().unwrap() = Some(Open {
            key: key.to_owned(),
            at: (f64::from(x), f64::from(y)),
            placed,
        });
        let _ = self.event(key, "open", vec![json!("popup")]);
        self.popup_say();
    }

    /// Closes the popup open, if any (its plugin hears `close`).
    pub fn popup_close(&self) {
        let was = self.popup_open.lock().unwrap().take();
        if let Some(o) = was {
            let _ = self.event(&o.key, "close", vec![json!("popup")]);
            self.popup_say();
        }
    }

    /// Its plugin went: its popup closes (it is not told).
    pub(super) fn popup_gone(&self, key: &str) {
        let mut open = self.popup_open.lock().unwrap();
        if open.as_ref().is_some_and(|o| o.key == key) {
            *open = None;
            drop(open);
            self.popup_say();
        }
    }

    /// The popup open, if any.
    #[cfg(test)]
    pub fn popup_shown(&self) -> Option<Open> {
        self.popup_open.lock().unwrap().clone()
    }

    /// What the popup's scene asks (`pop.req` "SEQ close" or "SEQ plugin …").
    pub fn popup_request(&self, line: &str) {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [_seq, "close"] => self.popup_close(),
            // A press on the bar's screen-sampling item under the popup:
            // the list opens in its place, under the item.
            [_seq, "sampling"] => {
                let at = self
                    .popup_open
                    .lock()
                    .unwrap()
                    .as_ref()
                    .and_then(|o| self.sampling_at.lock().unwrap().get(&o.placed.output).copied());
                if let Some(r) = at
                    && !self.sampling_may().is_empty()
                {
                    // Under the item's middle, its origin the output's.
                    let x = r[4] + r[0] + r[2] / 2.0;
                    let y = r[5] + r[1] + r[3];
                    self.popup_close();
                    self.activated(super::sampling::KEY, x.round() as i32, y.round() as i32);
                }
            }
            // A press outside the keyboard mode's panel.
            [_seq, "keymode", "close"] => self.mode_close_pressed(),
            [_seq, "plugin", rest @ ..] => {
                // Only the popup open: a scene asks nothing of another plugin.
                let open = self.popup_open.lock().unwrap().as_ref().map(|o| o.key.clone());
                if matches!(rest, ["act" | "field", key, "popup", ..] if open.as_deref() == Some(*key)) {
                    self.scene_request(rest);
                }
            }
            _ => {}
        }
    }

    /// The popup's height follows its rows; it goes when its plugin stops
    /// showing one (stopped, disabled, no applet).
    pub(super) fn popup_follow(&self, popups: &serde_json::Map<String, Value>) {
        let open = self.popup_open.lock().unwrap().clone();
        let Some(o) = open else {
            self.popup_say_with(popups);
            return;
        };
        let Some(p) = popups.get(&o.key) else {
            *self.popup_open.lock().unwrap() = None;
            self.popup_say_with(popups);
            return;
        };
        let body = p["h"].as_f64().unwrap_or(0.0);
        let placer = self.placer.lock().unwrap().clone();
        if let Some(placed) = placer.and_then(|f| f(o.at.0, o.at.1, body))
            && placed != o.placed
            && let Some(now) = self.popup_open.lock().unwrap().as_mut()
            && now.key == o.key
        {
            now.placed = placed;
        }
        self.popup_say_with(popups);
    }

    /// A bar tells where its screen-sampling item is on its output: x, y,
    /// w, h on it, then the output's origin (global).
    pub fn sampling_at(&self, output: &str, at: [f64; 6]) {
        self.sampling_at.lock().unwrap().insert(output.to_owned(), at);
        self.popup_say();
    }

    fn popup_say(&self) {
        let popups = self.popups_now();
        self.popup_say_with(&popups);
    }

    pub(super) fn popups_now(&self) -> serde_json::Map<String, Value> {
        let mut popups = serde_json::Map::new();
        // The shell's own list of the plugins that may see the screen.
        if !self.sampling_may().is_empty() {
            popups.insert(
                super::sampling::KEY.to_owned(),
                super::drawn(super::sampling::KEY, &self.sampling_blocks()),
            );
        }
        let inner = self.inner.lock().unwrap();
        for id in &inner.enabled {
            let Some(e) = inner.entries.get(id) else { continue };
            if e.plugin
                .manifest
                .shell
                .as_ref()
                .is_some_and(|s| s.provides(Provide::Applet))
            {
                popups.insert(id.clone(), super::drawn(id, &e.popup));
            }
        }
        popups
    }

    /// The popup's scene told what is open, where, and the popups' rows.
    fn popup_say_with(&self, popups: &serde_json::Map<String, Value>) {
        let open = self.popup_open.lock().unwrap().clone();
        let (name, glyph) = open
            .as_ref()
            .and_then(|o| {
                if o.key == super::sampling::KEY {
                    return Some((super::sampling::TITLE.to_owned(), super::kit::glyph("eye")));
                }
                self.with(&o.key, |e| {
                    (
                        e.plugin.manifest.plugin.name.clone(),
                        super::kit::glyph(e.indicator["icon"].as_str().unwrap_or(&e.plugin.manifest.plugin.icon)),
                    )
                })
            })
            .unwrap_or_default();
        let one = |s: &str| s.replace(['\n', '\r'], " ");
        let mut lines = vec![format!("text plugins.popups {}", Value::Object(popups.clone()))];
        match &open {
            Some(o) => lines.extend([
                format!("fact pop.x {:.0}", o.placed.x),
                format!("fact pop.y {:.0}", o.placed.y),
                format!("fact pop.w {:.0}", o.placed.w),
                format!("fact pop.h {:.0}", o.placed.h),
                // The point it was opened at (global; 0, 0: none was told).
                format!("fact pop.ax {:.0}", o.at.0),
                format!("fact pop.ay {:.0}", o.at.1),
                format!("text pop.name {}", one(&name)),
                format!("text pop.glyph {glyph}"),
                format!("text pop.key {}", o.key),
                format!("text pop.screen {}", one(&o.placed.output)),
            ]),
            None => lines.extend(["text pop.screen ".to_owned(), "text pop.key ".to_owned()]),
        }
        // The bar's screen-sampling item under it, on its output, while the
        // bar shows it (w 0: not shown, none there, or the list is open).
        let samp = open
            .as_ref()
            .filter(|o| o.key != super::sampling::KEY && !self.sampling_now().is_empty())
            .and_then(|o| self.sampling_at.lock().unwrap().get(&o.placed.output).copied())
            .unwrap_or([0.0; 6]);
        lines.extend([
            format!("fact pop.sx {:.0}", samp[0]),
            format!("fact pop.sy {:.0}", samp[1]),
            format!("fact pop.sw {:.0}", samp[2]),
            format!("fact pop.sh {:.0}", samp[3]),
        ]);
        self.popup_feed.set(lines);
        self.bar_open.set(vec![format!(
            "text plugins.open {}",
            open.as_ref().map_or("", |o| o.key.as_str())
        )]);
        // What its thumbnails show follows what is open and what it drew.
        self.thumbs_check();
    }
}
