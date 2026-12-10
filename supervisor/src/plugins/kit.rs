//! The kit: what a plugin shows, as data (victi-session's docs/plugins.md,
//! §4). A plugin hands blocks; [`blocks`] checks them (only the kit's
//! fields, tones that are the look's roles, icons of the kit's set, the
//! limits) in the plugin's host; [`flatten`] makes them the rows a scene of
//! the look draws, in the supervisor. Nothing here has a colour, a font or
//! a size: the look's components give them.

use serde_json::{Map, Value, json};
use victi_config::plugin::icons;

/// The look's colour roles a plugin may name.
pub const TONES: [&str; 8] = [
    "normal",
    "secondary",
    "muted",
    "accent",
    "accent2",
    "success",
    "warning",
    "danger",
];

/// A text's styles.
pub const TEXT_STYLES: [&str; 5] = ["body", "secondary", "caption", "large", "display"];
/// A button's styles.
pub const BUTTON_STYLES: [&str; 3] = ["normal", "primary", "danger"];
/// An indicator's states.
/// An indicator's states. `idle` is one with nothing to say now: VictiDE's
/// bar draws it as `busy`, and a look's tray may hide it (its item is
/// Passive).
pub const STATES: [&str; 6] = ["normal", "active", "attention", "warning", "busy", "idle"];
/// How deep an indicator's menu goes: its items, and one level of submenus.
pub const MENU_DEPTH: usize = 2;

/// The most blocks a popup holds (a card's counted, a list's items each
/// one), and a widget: the rows its scene unfolds (lib/kit.scn).
pub const MAX_POPUP: usize = 32;
pub const MAX_WIDGET: usize = 24;
/// The longest text of a block.
pub const MAX_TEXT: usize = 512;
/// A canvas: lines or areas, their points, the other items.
pub const MAX_SERIES: usize = 4;
pub const MAX_POINTS: usize = 128;
pub const MAX_SHAPES: usize = 32;
/// The most items of a list block, and of an indicator's menu.
pub const MAX_ITEMS: usize = 50;
pub const MAX_MENU: usize = 24;
/// A tree handed over larger than this, as JSON, is refused.
pub const MAX_JSON: usize = 64 * 1024;
/// A thumbnail row's height, in units of `ui`: its picture's box and its
/// label under it.
pub const THUMB_ROW: f64 = 132.0;

/// How many thumbnails a tree shows (cards' counted).
pub fn thumbnails(blocks: &[Value]) -> usize {
    blocks
        .iter()
        .map(|b| match b["type"].as_str() {
            Some("thumbnail") => 1,
            Some("card") => thumbnails(b["items"].as_array().map_or(&[][..], Vec::as_slice)),
            _ => 0,
        })
        .sum()
}

fn obj(v: &Value, what: &str) -> Result<Map<String, Value>, String> {
    match v {
        Value::Object(m) => Ok(m.clone()),
        Value::Array(a) if a.is_empty() => Ok(Map::new()),
        _ => Err(format!("{what}: a table of fields")),
    }
}

fn list(v: Option<&Value>, what: &str) -> Result<Vec<Value>, String> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a.clone()),
        Some(Value::Object(m)) if m.is_empty() => Ok(Vec::new()),
        _ => Err(format!("{what}: a list")),
    }
}

/// Checks the fields of a table against the allowed ones.
fn only(m: &Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    for k in m.keys() {
        if !allowed.contains(&k.as_str()) {
            let hint = if [
                "color",
                "colour",
                "background",
                "font",
                "family",
                "radius",
                "corner",
                "size_px",
                "size",
            ]
            .contains(&k.as_str())
            {
                " (colours, fonts and sizes are the look's: use tone)"
            } else {
                ""
            };
            return Err(format!("{what} has no field \"{k}\"{hint}"));
        }
    }
    Ok(())
}

fn text(m: &Map<String, Value>, key: &str, what: &str, max: usize) -> Result<String, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => {
            let s: String = s.chars().filter(|c| !c.is_control() || *c == '\n').collect();
            if s.chars().count() > max {
                Ok(s.chars().take(max).collect())
            } else {
                Ok(s)
            }
        }
        Some(Value::Number(n)) => Ok(n.to_string()),
        Some(Value::Bool(b)) => Ok(b.to_string()),
        Some(_) => Err(format!("{what}.{key}: a text")),
    }
}

fn number(m: &Map<String, Value>, key: &str, what: &str) -> Result<Option<f64>, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|f| f.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{what}.{key}: a number")),
        Some(_) => Err(format!("{what}.{key}: a number")),
    }
}

fn boolean(m: &Map<String, Value>, key: &str, what: &str) -> Result<bool, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{what}.{key}: true or false")),
    }
}

fn choice(m: &Map<String, Value>, key: &str, what: &str, of: &[&str], default: &str) -> Result<String, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(default.to_owned()),
        Some(Value::String(s)) if of.contains(&s.as_str()) => Ok(s.clone()),
        Some(_) => Err(format!("{what}.{key}: one of {}", of.join(", "))),
    }
}

fn tone(m: &Map<String, Value>, what: &str) -> Result<String, String> {
    choice(m, "tone", what, &TONES, "normal")
}

fn icon(m: &Map<String, Value>, key: &str, what: &str) -> Result<String, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) if icons::known(s) => Ok(s.clone()),
        Some(Value::String(s)) => Err(format!("{what}.{key}: \"{s}\" is not one of the kit's icons")),
        Some(_) => Err(format!("{what}.{key}: an icon's name")),
    }
}

fn id(m: &Map<String, Value>, what: &str, needed: bool) -> Result<String, String> {
    let s = text(m, "id", what, 64)?;
    if needed && s.is_empty() {
        return Err(format!("{what}: an id, to know it by when it is used"));
    }
    Ok(s)
}

/// An indicator as the plugin gives it, checked: `None` hides it.
pub fn indicator(v: &Value) -> Result<Option<Value>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let m = obj(v, "indicator")?;
    only(&m, &["icon", "text", "tooltip", "state", "menu"], "indicator")?;
    let mut count = 0;
    let items = menu_items(m.get("menu"), "indicator.menu", 1, &mut count)?;
    Ok(Some(json!({
        "icon": icon(&m, "icon", "indicator")?,
        "text": text(&m, "text", "indicator", 24)?,
        "tooltip": text(&m, "tooltip", "indicator", 256)?,
        "state": choice(&m, "state", "indicator", &STATES, "normal")?,
        "menu": items,
    })))
}

/// A menu's items, checked: each an id, a label, maybe a checkmark, maybe
/// off, maybe a submenu (`items`, [`MENU_DEPTH`] deep at most); "-" a
/// separator. [`MAX_MENU`] items in all, submenus' counted.
fn menu_items(v: Option<&Value>, what: &str, depth: usize, count: &mut usize) -> Result<Vec<Value>, String> {
    let menu = list(v, what)?;
    let mut items = Vec::new();
    for it in &menu {
        *count += 1;
        if *count > MAX_MENU {
            return Err(format!("indicator.menu: at most {MAX_MENU} items, a submenu's counted"));
        }
        if it.as_str() == Some("-") {
            items.push(json!({ "separator": true, "id": "", "label": "", "checked": -1, "enabled": true }));
            continue;
        }
        let im = obj(it, "a menu item")?;
        only(&im, &["id", "label", "checked", "enabled", "items"], "a menu item")?;
        let checked = match im.get("checked") {
            None | Some(Value::Null) => -1,
            Some(Value::Bool(b)) => i64::from(*b),
            Some(_) => return Err("a menu item's checked: true or false".into()),
        };
        let mut item = json!({
            "separator": false,
            "label": text(&im, "label", "a menu item", 80)?,
            "checked": checked,
            "enabled": !matches!(im.get("enabled"), Some(Value::Bool(false))),
        });
        match im.get("items") {
            None | Some(Value::Null) => item["id"] = json!(id(&im, "a menu item", true)?),
            Some(_) if depth >= MENU_DEPTH => {
                return Err(format!("{what}: a submenu in a submenu (one level at most)"));
            }
            Some(sub) => {
                // A submenu is opened, not chosen: its id is optional.
                item["id"] = json!(id(&im, "a menu item", false)?);
                let sub = menu_items(Some(sub), &format!("{what}.items"), depth + 1, count)?;
                if sub.is_empty() {
                    return Err(format!("{what}: a submenu with nothing in it"));
                }
                item["items"] = Value::Array(sub);
            }
        }
        items.push(item);
    }
    Ok(items)
}

/// Blocks as the plugin gives them, checked and normalised (`max` blocks,
/// a card's counted).
pub fn blocks(v: &Value, max: usize) -> Result<Vec<Value>, String> {
    let given = list(Some(v), "the blocks")?;
    let mut out = Vec::new();
    let mut count = 0usize;
    let mut canvases = 0usize;
    for b in &given {
        out.push(block(b, false, &mut count, &mut canvases)?);
    }
    if count > max {
        return Err(format!("more than {max} blocks"));
    }
    if canvases > 1 {
        return Err("one canvas a popup or widget (in this version)".into());
    }
    let size = serde_json::to_string(&out).map(|s| s.len()).unwrap_or(0);
    if size > MAX_JSON {
        return Err(format!("larger than {} KiB", MAX_JSON / 1024));
    }
    Ok(out)
}

fn block(v: &Value, in_card: bool, count: &mut usize, canvases: &mut usize) -> Result<Value, String> {
    *count += 1;
    let m = obj(v, "a block")?;
    let kind = m
        .get("type")
        .and_then(Value::as_str)
        .ok_or("a block made without the kit (kit.text{…}, kit.row{…}…)")?
        .to_owned();
    let w = kind.as_str();
    let t = |k: &str| text(&m, k, w, MAX_TEXT);
    Ok(match w {
        "heading" => {
            only(&m, &["type", "text"], w)?;
            json!({ "type": w, "text": text(&m, "text", w, 120)? })
        }
        "text" => {
            only(&m, &["type", "text", "style", "tone"], w)?;
            json!({ "type": w, "text": t("text")?, "style": choice(&m, "style", w, &TEXT_STYLES, "body")?, "tone": tone(&m, w)? })
        }
        "stat" => {
            only(&m, &["type", "value", "label", "icon", "tone"], w)?;
            json!({ "type": w, "value": text(&m, "value", w, 24)?, "label": text(&m, "label", w, 120)?, "icon": icon(&m, "icon", w)?, "tone": tone(&m, w)? })
        }
        "row" => {
            only(&m, &["type", "label", "sub", "icon", "value", "tone"], w)?;
            json!({ "type": w, "label": text(&m, "label", w, 120)?, "sub": text(&m, "sub", w, 200)?, "icon": icon(&m, "icon", w)?, "value": text(&m, "value", w, 60)?, "tone": tone(&m, w)? })
        }
        "toggle" => {
            only(&m, &["type", "id", "label", "sub", "on"], w)?;
            json!({ "type": w, "id": id(&m, w, true)?, "label": text(&m, "label", w, 120)?, "sub": text(&m, "sub", w, 200)?, "on": boolean(&m, "on", w)? })
        }
        "slider" => {
            only(&m, &["type", "id", "label", "value", "min", "max", "step"], w)?;
            let min = number(&m, "min", w)?.unwrap_or(0.0);
            let max = number(&m, "max", w)?.unwrap_or(1.0);
            if min >= max {
                return Err("slider: min must be less than max".into());
            }
            let step = number(&m, "step", w)?.unwrap_or(0.0).max(0.0);
            let value = number(&m, "value", w)?.unwrap_or(min).clamp(min, max);
            json!({ "type": w, "id": id(&m, w, true)?, "label": text(&m, "label", w, 120)?, "value": value, "min": min, "max": max, "step": step })
        }
        "button" => {
            only(&m, &["type", "id", "label", "icon", "style"], w)?;
            json!({ "type": w, "id": id(&m, w, true)?, "label": text(&m, "label", w, 40)?, "icon": icon(&m, "icon", w)?, "style": choice(&m, "style", w, &BUTTON_STYLES, "normal")? })
        }
        "buttons" => {
            only(&m, &["type", "items"], w)?;
            let items = list(m.get("items"), "buttons")?;
            if items.is_empty() || items.len() > 4 {
                return Err("buttons: 1 to 4 buttons".into());
            }
            let mut out = Vec::new();
            for b in &items {
                let mut n = 0;
                let b = block(b, true, &mut n, canvases)?;
                if b["type"] != "button" {
                    return Err("buttons: holds kit.button{…} only".into());
                }
                out.push(b);
            }
            json!({ "type": w, "items": out })
        }
        "list" => {
            only(&m, &["type", "id", "items", "max"], w)?;
            let items = list(m.get("items"), "list")?;
            let max = number(&m, "max", w)?.map_or(MAX_ITEMS, |n| n.clamp(1.0, MAX_ITEMS as f64) as usize);
            let mut out = Vec::new();
            for it in items.iter().take(max) {
                let im = obj(it, "a list item")?;
                only(&im, &["id", "title", "subtitle", "icon", "value"], "a list item")?;
                out.push(json!({
                    "id": id(&im, "a list item", true)?,
                    "title": text(&im, "title", "a list item", 120)?,
                    "subtitle": text(&im, "subtitle", "a list item", 200)?,
                    "icon": icon(&im, "icon", "a list item")?,
                    "value": text(&im, "value", "a list item", 40)?,
                }));
            }
            *count += out.len();
            json!({ "type": w, "id": id(&m, w, false)?, "items": out })
        }
        "field" => {
            only(&m, &["type", "id", "text", "placeholder"], w)?;
            json!({ "type": w, "id": id(&m, w, true)?, "text": text(&m, "text", w, 256)?, "placeholder": text(&m, "placeholder", w, 80)? })
        }
        "progress" => {
            only(&m, &["type", "value", "label", "tone"], w)?;
            let v = number(&m, "value", w)?.unwrap_or(0.0).clamp(0.0, 1.0);
            json!({ "type": w, "value": v, "label": text(&m, "label", w, 120)?, "tone": tone(&m, w)? })
        }
        "icon" => {
            only(&m, &["type", "name", "label", "tone"], w)?;
            let name = icon(&m, "name", w)?;
            if name.is_empty() {
                return Err("icon: its name".into());
            }
            json!({ "type": w, "name": name, "label": text(&m, "label", w, 120)?, "tone": tone(&m, w)? })
        }
        "separator" => {
            only(&m, &["type"], w)?;
            json!({ "type": w })
        }
        "card" => {
            only(&m, &["type", "items"], w)?;
            if in_card {
                return Err("card: not inside another card".into());
            }
            let items = list(m.get("items"), "card")?;
            let mut out = Vec::new();
            for b in &items {
                out.push(block(b, true, count, canvases)?);
            }
            json!({ "type": w, "items": out })
        }
        // A live picture of a window, by its id as the `windows` read gives
        // it: an opaque handle. The plugin never gets the pixels: the shell
        // captures and draws it (`super::thumbs`), and only in a popup.
        "thumbnail" => {
            only(&m, &["type", "window", "label", "id"], w)?;
            let window = m
                .get("window")
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .or_else(|| v.as_u64().map(|n| n.to_string()))
                })
                .ok_or("thumbnail: window, a window's id as the windows read gives it")?;
            if window.is_empty() || window.len() > 64 || window.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err("thumbnail: window, a window's id as the windows read gives it".into());
            }
            json!({ "type": w, "window": window, "label": text(&m, "label", w, 120)?, "id": id(&m, w, false)? })
        }
        "canvas" => {
            only(&m, &["type", "height", "items"], w)?;
            *canvases += 1;
            let h = number(&m, "height", w)?.unwrap_or(64.0).clamp(24.0, 240.0);
            json!({ "type": w, "height": h.round(), "items": canvas_items(m.get("items"))? })
        }
        other => return Err(format!("no block \"{other}\" in the kit")),
    })
}

fn canvas_items(v: Option<&Value>) -> Result<Vec<Value>, String> {
    let items = list(v, "canvas.items")?;
    let mut out = Vec::new();
    let (mut series, mut shapes) = (0usize, 0usize);
    let coord = |m: &Map<String, Value>, k: &str, what: &str| -> Result<f64, String> {
        Ok(number(m, k, what)?.unwrap_or(0.0).clamp(-0.5, 1.5))
    };
    for it in &items {
        let m = obj(it, "a canvas item")?;
        let kind = m.get("kind").and_then(Value::as_str).unwrap_or("").to_owned();
        let w = format!("canvas {kind}");
        match kind.as_str() {
            "line" | "area" => {
                only(&m, &["kind", "points", "tone", "width"], &w)?;
                series += 1;
                if series > MAX_SERIES {
                    return Err(format!("canvas: at most {MAX_SERIES} lines or areas"));
                }
                let pts = list(m.get("points"), &w)?;
                if pts.len() % 2 != 0 {
                    return Err(format!("{w}.points: x and y in turn"));
                }
                if pts.len() / 2 > MAX_POINTS {
                    return Err(format!("{w}: at most {MAX_POINTS} points"));
                }
                let mut p = Vec::new();
                for n in &pts {
                    let f = n
                        .as_f64()
                        .filter(|f| f.is_finite())
                        .ok_or_else(|| format!("{w}.points: numbers"))?;
                    p.push(json!(f.clamp(-0.5, 1.5)));
                }
                let width = number(&m, "width", &w)?.unwrap_or(1.5).clamp(1.0, 4.0);
                out.push(json!({ "kind": kind, "points": p, "tone": tone(&m, &w)?, "width": width }));
            }
            "rect" | "circle" | "text" | "image" => {
                shapes += 1;
                if shapes > MAX_SHAPES {
                    return Err(format!("canvas: at most {MAX_SHAPES} shapes"));
                }
                match kind.as_str() {
                    "rect" => {
                        only(&m, &["kind", "x", "y", "w", "h", "tone"], &w)?;
                        out.push(json!({ "kind": kind, "x": coord(&m, "x", &w)?, "y": coord(&m, "y", &w)?, "w": coord(&m, "w", &w)?, "h": coord(&m, "h", &w)?, "tone": tone(&m, &w)? }));
                    }
                    "circle" => {
                        only(&m, &["kind", "x", "y", "r", "tone"], &w)?;
                        out.push(json!({ "kind": kind, "x": coord(&m, "x", &w)?, "y": coord(&m, "y", &w)?, "r": coord(&m, "r", &w)?, "tone": tone(&m, &w)? }));
                    }
                    "text" => {
                        only(&m, &["kind", "x", "y", "text", "tone"], &w)?;
                        out.push(json!({ "kind": kind, "x": coord(&m, "x", &w)?, "y": coord(&m, "y", &w)?, "text": text(&m, "text", &w, 40)?, "tone": tone(&m, &w)? }));
                    }
                    _ => {
                        only(&m, &["kind", "x", "y", "w", "h", "src"], &w)?;
                        let src = text(&m, "src", &w, 255)?;
                        let own_file = victi_config::look::manifest::valid_inner_path(&src)
                            && victi_config::look::manifest::is_picture_name(&src);
                        if !own_file && !super::picture::is_name(&src) {
                            return Err(format!(
                                "{w}.src: a picture of the plugin's own (.png, .jpg, .webp) or one it fetched (victi.picture's name)"
                            ));
                        }
                        out.push(json!({ "kind": kind, "x": coord(&m, "x", &w)?, "y": coord(&m, "y", &w)?, "w": coord(&m, "w", &w)?, "h": coord(&m, "h", &w)?, "src": src }));
                    }
                }
            }
            other => {
                return Err(format!(
                    "canvas: no item \"{other}\" (line, area, rect, circle, text, image)"
                ));
            }
        }
    }
    Ok(out)
}

/// One search result, checked.
pub fn result(v: &Value) -> Result<Value, String> {
    let m = obj(v, "a result")?;
    only(&m, &["id", "title", "subtitle", "icon"], "a result")?;
    Ok(json!({
        "id": id(&m, "a result", true)?,
        "title": text(&m, "title", "a result", 120)?,
        "subtitle": text(&m, "subtitle", "a result", 200)?,
        "icon": icon(&m, "icon", "a result")?,
    }))
}

/// The index of a tone in [`TONES`] (what a scene picks its colour by).
pub fn tone_index(t: &str) -> usize {
    TONES.iter().position(|x| *x == t).unwrap_or(0)
}

/// An icon's glyph as text ("" for none).
pub fn glyph(name: &str) -> String {
    icons::glyph(name).map(String::from).unwrap_or_default()
}

/// The rows a scene draws, top to bottom: every row has the same fields
/// (`kind`, `id`, `text`, `sub`, `glyph`, `value`, `num`, `on`, `min`,
/// `max`, `step`, `tone`, `style`, `card`, `item`, `b`: a `buttons` row's
/// buttons), so a scene's model holds them; a list's items are rows of
/// kind `item`, a card's blocks carry `card` (`first`, `middle`, `last`,
/// `only`; `none` outside one). A canvas is a row of kind `canvas` whose
/// drawing is [`canvas_lines`].
pub fn flatten(blocks: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for b in blocks {
        if b["type"] == "card" {
            let inner: Vec<Value> = b["items"].as_array().cloned().unwrap_or_default();
            let mut rows = Vec::new();
            for x in &inner {
                flatten_one(x, &mut rows);
            }
            let n = rows.len();
            for (i, mut r) in rows.into_iter().enumerate() {
                r["card"] = json!(match (i, n) {
                    (_, 1) => "only",
                    (0, _) => "first",
                    (i, n) if i + 1 == n => "last",
                    _ => "middle",
                });
                out.push(r);
            }
        } else {
            flatten_one(b, &mut out);
        }
    }
    out
}

fn row(kind: &str) -> Value {
    json!({
        "kind": kind, "id": "", "text": "", "sub": "", "glyph": "", "value": "", "num": 0.0,
        "on": false, "min": 0.0, "max": 1.0, "step": 0.0, "tone": 0, "style": "", "card": "none",
        "item": "", "height": 0.0,
        "b0": "", "b1": "", "b2": "", "b3": "", "bi0": "", "bi1": "", "bi2": "", "bi3": "", "bs": 0, "bp": -1,
    })
}

fn flatten_one(b: &Value, out: &mut Vec<Value>) {
    let s = |k: &str| b[k].as_str().unwrap_or("").to_owned();
    let kind = s("type");
    let mut r = row(&kind);
    match kind.as_str() {
        "heading" | "text" => {
            r["text"] = json!(s("text"));
            r["style"] = json!(s("style"));
            r["tone"] = json!(tone_index(&s("tone")));
        }
        "stat" => {
            r["text"] = json!(s("value"));
            r["sub"] = json!(s("label"));
            r["glyph"] = json!(glyph(&s("icon")));
            r["tone"] = json!(tone_index(&s("tone")));
        }
        "row" => {
            r["text"] = json!(s("label"));
            r["sub"] = json!(s("sub"));
            r["glyph"] = json!(glyph(&s("icon")));
            r["value"] = json!(s("value"));
            r["tone"] = json!(tone_index(&s("tone")));
        }
        "toggle" => {
            r["id"] = json!(s("id"));
            r["text"] = json!(s("label"));
            r["sub"] = json!(s("sub"));
            r["on"] = b["on"].clone();
        }
        "slider" => {
            r["id"] = json!(s("id"));
            r["text"] = json!(s("label"));
            for k in ["min", "max", "step"] {
                r[k] = b[k].clone();
            }
            r["num"] = b["value"].clone();
        }
        "button" => {
            r["id"] = json!(s("id"));
            r["text"] = json!(s("label"));
            r["glyph"] = json!(glyph(&s("icon")));
            r["style"] = json!(s("style"));
        }
        "buttons" => {
            let items = b["items"].as_array().cloned().unwrap_or_default();
            r["bs"] = json!(items.len());
            for (i, x) in items.iter().enumerate() {
                r[format!("b{i}")] = json!(x["label"].as_str().unwrap_or(""));
                r[format!("bi{i}")] = json!(x["id"].as_str().unwrap_or(""));
                if x["style"] == "primary" && r["bp"] == -1 {
                    r["bp"] = json!(i);
                }
            }
        }
        "list" => {
            for it in b["items"].as_array().cloned().unwrap_or_default() {
                let mut i = row("item");
                i["id"] = json!(s("id"));
                i["item"] = it["id"].clone();
                i["text"] = it["title"].clone();
                i["sub"] = it["subtitle"].clone();
                i["glyph"] = json!(glyph(it["icon"].as_str().unwrap_or("")));
                i["value"] = it["value"].clone();
                out.push(i);
            }
            return;
        }
        "field" => {
            r["id"] = json!(s("id"));
            r["text"] = json!(s("text"));
            r["sub"] = json!(s("placeholder"));
        }
        "progress" => {
            r["num"] = b["value"].clone();
            r["text"] = json!(s("label"));
            r["tone"] = json!(tone_index(&s("tone")));
        }
        "icon" => {
            r["glyph"] = json!(glyph(&s("name")));
            r["text"] = json!(s("label"));
            r["tone"] = json!(tone_index(&s("tone")));
        }
        "separator" => {}
        "canvas" => {
            r["height"] = b["height"].clone();
        }
        // The window's id goes in `item`: what a press of it says.
        "thumbnail" => {
            r["id"] = json!(s("id"));
            r["item"] = json!(s("window"));
            r["text"] = json!(s("label"));
        }
        _ => return,
    }
    out.push(r);
}

/// The canvas of a tree, for a scene: its lines and areas as series
/// (`{kind, tone, width, points: [{x, y}]}`, at most [`MAX_SERIES`]), and
/// its other items as shapes (`{kind, x, y, w, h, r, text, tone, src}`).
pub fn canvas_lines(blocks: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let mut series = Vec::new();
    let mut shapes = Vec::new();
    let mut visit = |c: &Value| {
        for it in c["items"].as_array().into_iter().flatten() {
            match it["kind"].as_str().unwrap_or("") {
                "line" | "area" => {
                    let p = it["points"].as_array().cloned().unwrap_or_default();
                    let pts: Vec<Value> = p.chunks(2).map(|xy| json!({ "x": xy[0], "y": xy[1] })).collect();
                    series.push(json!({
                        "kind": it["kind"], "tone": tone_index(it["tone"].as_str().unwrap_or("")),
                        "width": it["width"], "points": pts,
                    }));
                }
                k => shapes.push(json!({
                    "kind": k,
                    "x": it["x"], "y": it["y"],
                    "w": it.get("w").cloned().unwrap_or(json!(0.0)),
                    "h": it.get("h").cloned().unwrap_or(json!(0.0)),
                    "r": it.get("r").cloned().unwrap_or(json!(0.0)),
                    "text": it.get("text").cloned().unwrap_or(json!("")),
                    "tone": tone_index(it["tone"].as_str().unwrap_or("")),
                    "src": it.get("src").cloned().unwrap_or(json!("")),
                    // The name the host gave its decoded picture.
                    "pic": it.get("pic").cloned().unwrap_or(Value::Null),
                })),
            }
        }
    };
    for b in blocks {
        if b["type"] == "canvas" {
            visit(b);
        } else if b["type"] == "card" {
            for x in b["items"].as_array().into_iter().flatten() {
                if x["type"] == "canvas" {
                    visit(x);
                }
            }
        }
    }
    (series, shapes)
}

/// The kinds of row as lib/kit.scn numbers them.
const KINDS: [&str; 15] = [
    "heading",
    "text",
    "stat",
    "row",
    "toggle",
    "slider",
    "button",
    "buttons",
    "item",
    "field",
    "progress",
    "icon",
    "separator",
    "canvas",
    "thumbnail",
];

/// A row's height in units of the scene's `ui` (1 at the default font
/// size): what lib/kit.scn draws it in.
fn height(r: &Value) -> f64 {
    let s = |k: &str| r[k].as_str().unwrap_or("");
    match s("kind") {
        "heading" => 28.0,
        "text" => {
            let (line, per) = match s("style") {
                "caption" => (17.0, 52.0),
                "large" => (30.0, 24.0),
                "display" => (44.0, 14.0),
                _ => (20.0, 44.0),
            };
            // An estimate of the lines it takes (at most six are drawn).
            let n = (s("text").chars().count() as f64 / per).ceil().clamp(1.0, 6.0);
            n * line + 8.0
        }
        "stat" => 64.0,
        "row" => {
            if s("sub").is_empty() {
                34.0
            } else {
                44.0
            }
        }
        "item" => 44.0,
        "toggle" => 44.0,
        "slider" => 56.0,
        "button" | "buttons" => 44.0,
        "field" => 40.0,
        "progress" => {
            if s("text").is_empty() {
                18.0
            } else {
                38.0
            }
        }
        "icon" => 76.0,
        "separator" => 13.0,
        "canvas" => r["height"].as_f64().unwrap_or(64.0),
        "thumbnail" => THUMB_ROW,
        _ => 0.0,
    }
}

/// Rows as a scene's model holds them (lib/kit.scn): the kind, a card's
/// place, a style as numbers (`k`, `c`, `st`); the words (`t`, `sub`,
/// `value`, `glyph`); `tone`, `num`, `lo`, `hi`, `on`; a row of buttons'
/// `bs`, `bp`, `b0`…`b3`; and where each starts, the room before it and
/// how tall it is (`y`, `g`, `h`, in units of `ui`). The total height is
/// the last row's `y + h`.
pub fn scene_rows(rows: &[Value]) -> (Vec<Value>, f64) {
    let mut out = Vec::new();
    let mut y = 0.0;
    let mut last_card = "none".to_owned();
    for r in rows {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_owned();
        let kind = s("kind");
        let Some(k) = KINDS.iter().position(|x| *x == kind) else {
            continue;
        };
        let card = s("card");
        // Room between blocks; more round a card.
        let g = if out.is_empty() || card == "middle" || card == "last" {
            0.0
        } else if card != "none" || last_card != "none" {
            8.0
        } else {
            4.0
        };
        y += g;
        let h = height(r);
        let c = ["none", "first", "middle", "last", "only"]
            .iter()
            .position(|x| *x == card)
            .unwrap_or(0);
        let style = s("style");
        let st = if kind == "button" || kind == "buttons" {
            BUTTON_STYLES.iter().position(|x| *x == style).unwrap_or(0)
        } else {
            TEXT_STYLES.iter().position(|x| *x == style).unwrap_or(0)
        };
        let num = r["num"].as_f64().unwrap_or(0.0);
        let value = if kind == "slider" {
            let step = r["step"].as_f64().unwrap_or(0.0);
            if step >= 1.0 || step == 0.0 && num.fract() == 0.0 {
                format!("{num:.0}")
            } else {
                format!("{num:.1}")
            }
        } else {
            s("value")
        };
        out.push(json!({
            "k": k + 1, "c": c, "st": st, "y": y, "g": g, "h": h,
            "t": s("text"), "sub": s("sub"), "value": value, "glyph": s("glyph"),
            "tone": r["tone"].as_u64().unwrap_or(0), "num": num,
            "lo": r["min"].as_f64().unwrap_or(0.0), "hi": r["max"].as_f64().unwrap_or(1.0),
            "on": r["on"].as_bool().unwrap_or(false),
            "bs": r["bs"].as_u64().unwrap_or(0), "bp": r["bp"].as_i64().unwrap_or(-1),
            "b0": s("b0"), "b1": s("b1"), "b2": s("b2"), "b3": s("b3"),
            // Whether its text, line under it and glyph are there (a scene
            // tests numbers and switches, not words).
            "ht": !s("text").is_empty(), "hs": !s("sub").is_empty(), "hg": !s("glyph").is_empty(),
        }));
        y += h;
        last_card = card;
    }
    (out, y)
}

/// A canvas as a scene draws it from two models: its lines and areas as
/// segments (`x`, `y`, `x2`, `y2` from 0 to 1, `tone`, `wd`, `area`), and
/// its rectangles, circles and words (`k` 1, 2, 3; `x`, `y`, `w`, `h`, `r`,
/// `t`, `tone`), and its pictures (`k` 4, `x`, `y`, `w`, `h`, `t` the
/// picture's name: the supervisor makes it the path of its file).
pub fn scene_canvas(series: &[Value], shapes: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let mut segs = Vec::new();
    for s in series {
        let pts: Vec<(f64, f64)> = s["points"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0)))
            .collect();
        for w in pts.windows(2) {
            segs.push(json!({
                "x": w[0].0, "y": w[0].1, "x2": w[1].0, "y2": w[1].1,
                "tone": s["tone"], "wd": s["width"].as_f64().unwrap_or(1.5),
                "area": s["kind"] == "area",
            }));
        }
    }
    let mut out = Vec::new();
    for s in shapes {
        let k = match s["kind"].as_str().unwrap_or("") {
            "rect" => 1,
            "circle" => 2,
            "text" => 3,
            "image" if s["pic"].is_string() => 4,
            _ => continue,
        };
        if k == 4 {
            out.push(
                json!({ "k": 4, "x": s["x"], "y": s["y"], "w": s["w"], "h": s["h"], "r": 0, "t": s["pic"], "tone": 0 }),
            );
            continue;
        }
        out.push(json!({
            "k": k, "x": s["x"], "y": s["y"], "w": s["w"], "h": s["h"], "r": s["r"],
            "t": s["text"], "tone": s["tone"],
        }));
    }
    (segs, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_is_a_handle_drawn_by_the_shell_and_a_popup_s_only() {
        let ok = json!([
            { "type": "thumbnail", "window": "limen-window-4", "label": "Terminal", "id": "pick" },
            { "type": "card", "items": [ { "type": "thumbnail", "window": "limen-window-5" } ] },
        ]);
        let b = blocks(&ok, MAX_POPUP).unwrap();
        assert_eq!(thumbnails(&b), 2);
        let rows = flatten(&b);
        assert_eq!(rows[0]["kind"], "thumbnail");
        assert_eq!(rows[0]["item"], "limen-window-4");
        assert_eq!(rows[0]["id"], "pick");
        let (scene, _) = scene_rows(&rows);
        assert_eq!(scene[0]["k"], 15);
        assert_eq!(scene[0]["h"], THUMB_ROW);
        // Pixels, a path or a picture cannot be given in place of a window.
        for bad in [
            json!([{ "type": "thumbnail" }]),
            json!([{ "type": "thumbnail", "window": "" }]),
            json!([{ "type": "thumbnail", "window": "a b" }]),
            json!([{ "type": "thumbnail", "window": "w", "src": "pic:x" }]),
            json!([{ "type": "thumbnail", "window": "w", "pixels": [1, 2, 3] }]),
            json!([{ "type": "thumbnail", "window": { "path": "/run/x.png" } }]),
        ] {
            assert!(blocks(&bad, MAX_POPUP).is_err(), "{bad}");
        }
    }

    #[test]
    fn blocks_take_only_the_kits_fields_and_the_looks_tones() {
        let ok = json!([
            { "type": "stat", "value": "14°", "label": "Clear", "icon": "cloud-sun", "tone": "accent" },
            { "type": "card", "items": [
                { "type": "row", "label": "Wind", "value": "9 km/h" },
                { "type": "toggle", "id": "t", "label": "On", "on": true },
            ]},
            { "type": "buttons", "items": [ { "type": "button", "id": "r", "label": "Refresh", "style": "primary" } ] },
            { "type": "list", "id": "l", "items": [ { "id": "a", "title": "A" }, { "id": "b", "title": "B" } ] },
            { "type": "canvas", "height": 64, "items": [ { "kind": "line", "points": [0, 1, 1, 0], "tone": "accent" } ] },
        ]);
        let b = blocks(&ok, MAX_POPUP).unwrap();
        assert_eq!(b.len(), 5);
        let refused = [
            (
                json!([{ "type": "text", "text": "x", "color": "#ff0000" }]),
                "colours, fonts and sizes",
            ),
            (
                json!([{ "type": "text", "text": "x", "tone": "#ff0000" }]),
                "tone: one of",
            ),
            (
                json!([{ "type": "text", "text": "x", "font": "Inter" }]),
                "no field \"font\"",
            ),
            (
                json!([{ "type": "stat", "value": "1", "icon": "sunny" }]),
                "not one of the kit's icons",
            ),
            (
                json!([{ "type": "card", "items": [{ "type": "card", "items": [] }] }]),
                "not inside another card",
            ),
            (json!([{ "type": "toggle", "label": "x" }]), "an id"),
            (json!([{ "type": "wobble" }]), "no block"),
            (json!([{ "text": "made by hand" }]), "without the kit"),
            (
                json!([{ "type": "canvas", "items": [{ "kind": "line", "points": [0, 1, 2] }] }]),
                "x and y in turn",
            ),
            (
                json!([{ "type": "canvas", "items": [{ "kind": "image", "src": "../../etc/x.png" }] }]),
                "picture of the plugin's own",
            ),
            (
                json!([{ "type": "canvas", "items": [] }, { "type": "canvas", "items": [] }]),
                "one canvas",
            ),
        ];
        for (v, why) in refused {
            let e = blocks(&v, MAX_POPUP).unwrap_err();
            assert!(e.contains(why), "{v}: {e}");
        }
        let many: Vec<Value> = (0..33).map(|_| json!({ "type": "separator" })).collect();
        assert!(
            blocks(&Value::Array(many), MAX_POPUP)
                .unwrap_err()
                .contains("more than 32")
        );
        // A list's items are rows of the popup: counted.
        let items: Vec<Value> = (0..32)
            .map(|i| json!({ "id": format!("i{i}"), "title": "x" }))
            .collect();
        let long = json!([{ "type": "heading", "text": "h" }, { "type": "list", "id": "l", "items": items }]);
        assert!(blocks(&long, MAX_POPUP).unwrap_err().contains("more than 32"));
    }

    #[test]
    fn rows_are_flat_with_cards_marked_and_list_items_their_own() {
        let b = blocks(
            &json!([
                { "type": "heading", "text": "H" },
                { "type": "card", "items": [ { "type": "row", "label": "a" }, { "type": "row", "label": "b" }, { "type": "row", "label": "c" } ] },
                { "type": "list", "id": "l", "items": [ { "id": "x", "title": "X", "icon": "copy" } ] },
                { "type": "buttons", "items": [ { "type": "button", "id": "p", "label": "P" }, { "type": "button", "id": "q", "label": "Q", "style": "primary" } ] },
            ]),
            MAX_POPUP,
        )
        .unwrap();
        let rows = flatten(&b);
        let cards: Vec<&str> = rows.iter().map(|r| r["card"].as_str().unwrap()).collect();
        assert_eq!(cards, ["none", "first", "middle", "last", "none", "none"]);
        assert_eq!(rows[4]["kind"], "item");
        assert_eq!(rows[4]["item"], "x");
        assert_eq!(rows[4]["glyph"], "\u{e1ca}");
        assert_eq!(rows[5]["bs"], 2);
        assert_eq!(rows[5]["bp"], 1);
        assert_eq!(rows[5]["bi1"], "q");
    }

    #[test]
    fn an_indicator_is_checked_and_nil_hides_it() {
        assert_eq!(indicator(&Value::Null).unwrap(), None);
        let i = indicator(&json!({ "icon": "coffee", "text": "a very long text that is longer than twenty-four", "menu": [ { "id": "r", "label": "Refresh" }, "-" ] }))
            .unwrap()
            .unwrap();
        assert_eq!(i["text"].as_str().unwrap().chars().count(), 24);
        assert_eq!(i["menu"][1]["separator"], true);
        assert!(indicator(&json!({ "icon": "coffee", "colour": "red" })).is_err());
        assert!(indicator(&json!({ "state": "angry" })).is_err());
    }

    #[test]
    fn scene_rows_are_numbered_and_placed() {
        let b = blocks(
            &json!([
                { "type": "heading", "text": "Hi" },
                { "type": "card", "items": [ { "type": "row", "label": "a" }, { "type": "slider", "id": "s", "label": "S", "value": 3, "min": 0, "max": 10, "step": 1 } ] },
                { "type": "canvas", "height": 80, "items": [ { "kind": "line", "points": [0, 0, 0.5, 1, 1, 0.5] }, { "kind": "circle", "x": 0.5, "y": 0.5, "r": 0.1 } ] },
            ]),
            MAX_POPUP,
        )
        .unwrap();
        let (rows, total) = scene_rows(&flatten(&b));
        let k: Vec<u64> = rows.iter().map(|r| r["k"].as_u64().unwrap()).collect();
        assert_eq!(k, [1, 4, 6, 14]);
        assert_eq!(rows[1]["c"], 1);
        assert_eq!(rows[2]["c"], 3);
        assert_eq!(rows[2]["value"], "3");
        // The card's rows touch; there is room before and after it.
        assert_eq!(
            rows[2]["y"].as_f64(),
            Some(rows[1]["y"].as_f64().unwrap() + rows[1]["h"].as_f64().unwrap())
        );
        assert_eq!(rows[1]["y"].as_f64(), Some(28.0 + 8.0));
        assert_eq!(total, rows[3]["y"].as_f64().unwrap() + 80.0);
        let (series, shapes) = canvas_lines(&b);
        let (segs, marks) = scene_canvas(&series, &shapes);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[1]["x"].as_f64(), Some(0.5));
        assert_eq!(marks[0]["k"], 2);
    }
}
