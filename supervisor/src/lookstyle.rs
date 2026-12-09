//! A shell look's style, told by the look itself: `msg look style set JSON`
//! (docs/looks.md, "A shell look's style"). A shell of its own (Vitreus)
//! draws in colours that change while it runs (a theme, the wallpaper's
//! colours, its glass settings); VictiDE's parts that stay with it (the
//! dialogs, the lock, the kit that draws plugins' popups and widgets) take
//! them from here: the colour roles of `lib/theme.scn`, the glass, the
//! corners, the typeface, the springs and the room the look's bar takes.
//!
//! Only the shell look applied may set it (its processes carry its token);
//! it is forgotten when that look goes. What is kept is checked: every key
//! known (a key of a later version is an error, as in every VictiDE file),
//! colours as `#rrggbb`, numbers within their range, words short.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use victi_config::Color;

/// The version of the message this VictiDE reads.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// [`VERSION`].
    pub version: u32,
    /// The look's id: the one applied, or the message is refused.
    pub look: String,
    /// Whether its colours are a dark or a light scheme.
    pub scheme: Scheme,
    /// The look's own name for the shape it is drawn in (Vitreus: glass,
    /// retro, uwu, …), words only.
    #[serde(default)]
    pub shape: String,
    pub colors: Colors,
    #[serde(default)]
    pub glass: Option<Glass>,
    #[serde(default)]
    pub radius: Option<Radius>,
    #[serde(default)]
    pub font: Option<Font>,
    /// Springs by the look's name for them: stiffness and damping.
    #[serde(default)]
    pub motion: BTreeMap<String, [f64; 2]>,
    /// The room its own bar takes along each edge of a monitor, in logical
    /// pixels: what a popup or a widget of VictiDE's keeps clear of.
    #[serde(default)]
    pub room: Option<Room>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Dark,
    Light,
}

/// The colour roles of `lib/theme.scn` (and the accent's two shades and
/// the colour of what sits on it). `fg`, `bg`, `surface_0` and `accent` are
/// required; a role left out is VictiDE's own for the scheme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub fg: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg_2: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg_3: Option<Color>,
    pub bg: Color,
    pub surface_0: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_1: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_2: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_line: Option<Color>,
    pub accent: Color,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_lo: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_hi: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_accent: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_danger: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_warning: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_success: Option<Color>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glass {
    /// Glass at all (off: flat plates of `surface_0`).
    pub on: bool,
    /// How solid the glass is, 0 to 1.
    pub opacity: f64,
    /// How frosted, 0 (clear) to 1.
    #[serde(default = "one")]
    pub frost: f64,
    /// The glass bends what is behind it (a lens), not only blurs it.
    #[serde(default)]
    pub bend: bool,
    /// The light along its edge, 0 to 2 (1: the look's usual).
    #[serde(default = "one")]
    pub rim: f64,
    /// Its colour.
    pub tint: Color,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Radius {
    /// A panel's or a popup's corners, logical pixels.
    pub panel: f64,
    /// A card's inside a panel.
    pub card: f64,
    /// A button's, a row's.
    pub control: f64,
    /// The windows' (the look's own setting of them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Font {
    /// The family its words are drawn in.
    pub family: String,
    /// A font file of the look's own run copy that holds it (a scene reads
    /// it with `font file`), when the system may not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The body text's size and the small one, logical pixels.
    pub size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// The most a message may be: it is a handful of colours and numbers.
pub const MOST_BYTES: usize = 16 * 1024;

fn within(what: &str, v: f64, lo: f64, hi: f64) -> Result<(), String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{what} must be from {lo} to {hi}, not {v}"))
    }
}

fn words(what: &str, s: &str, most: usize) -> Result<(), String> {
    if s.len() > most || s.chars().any(char::is_control) {
        return Err(format!("{what} must be one line of at most {most} bytes"));
    }
    Ok(())
}

/// The message read and checked; `look` is the id of the shell look
/// applied, `look_dir` its run copy (a font file must be in it).
pub fn parse(text: &str, look: &str, look_dir: Option<&std::path::Path>) -> Result<Style, String> {
    if text.len() > MOST_BYTES {
        return Err(format!("a look's style is at most {MOST_BYTES} bytes"));
    }
    let s: Style = serde_json::from_str(text).map_err(|e| format!("a look's style: {e}"))?;
    if s.version != VERSION {
        return Err(format!(
            "a look's style of version {}: this VictiDE reads version {VERSION}",
            s.version
        ));
    }
    if s.look != look {
        return Err(format!("the style of '{}', but the look applied is '{look}'", s.look));
    }
    words("shape", &s.shape, 32)?;
    if let Some(g) = &s.glass {
        within("glass.opacity", g.opacity, 0.0, 1.0)?;
        within("glass.frost", g.frost, 0.0, 1.0)?;
        within("glass.rim", g.rim, 0.0, 2.0)?;
    }
    if let Some(r) = &s.radius {
        within("radius.panel", r.panel, 0.0, 64.0)?;
        within("radius.card", r.card, 0.0, 64.0)?;
        within("radius.control", r.control, 0.0, 64.0)?;
        if let Some(w) = r.window {
            within("radius.window", w, 0.0, 64.0)?;
        }
    }
    if let Some(f) = &s.font {
        words("font.family", &f.family, 128)?;
        if f.family.trim().is_empty() {
            return Err("font.family is empty".into());
        }
        within("font.size", f.size, 6.0, 48.0)?;
        if let Some(small) = f.small {
            within("font.small", small, 6.0, 48.0)?;
        }
        if let Some(file) = &f.file {
            words("font.file", file, 4096)?;
            let p = std::path::Path::new(file);
            let inside = look_dir.is_some_and(|d| {
                p.is_absolute() && p.starts_with(d) && !p.components().any(|c| c == std::path::Component::ParentDir)
            });
            if !inside {
                return Err("font.file must be a file of the look's own folder".into());
            }
        }
    }
    if s.motion.len() > 16 {
        return Err("at most 16 springs".into());
    }
    for (name, [stiffness, damping]) in &s.motion {
        words("a spring's name", name, 32)?;
        within(&format!("motion.{name}'s stiffness"), *stiffness, 1.0, 5000.0)?;
        within(&format!("motion.{name}'s damping"), *damping, 0.0, 500.0)?;
    }
    if let Some(r) = &s.room {
        for (what, v) in [
            ("top", r.top),
            ("right", r.right),
            ("bottom", r.bottom),
            ("left", r.left),
        ] {
            within(&format!("room.{what}"), v, 0.0, 512.0)?;
        }
    }
    Ok(s)
}

/// What the surfaces VictiDE draws for plugins under a shell look are told
/// (`ls_*` of lib/theme.scn) besides the theme: each colour role as one
/// number 0xRRGGBB (-1: VictiDE's own), the corners (-1: VictiDE's), the
/// glass. Without a style, every one back to VictiDE's. (The scheme and
/// the typeface go in their theme: `Shell::push_theme`.)
pub fn scene_lines(s: Option<&Style>) -> Vec<String> {
    let packed = |c: Option<Color>| c.map_or(-1, |c| (i64::from(c.r) << 16) | (i64::from(c.g) << 8) | i64::from(c.b));
    let c = s.map(|s| &s.colors);
    let mut out = vec![
        format!("fact ls_fg {}", packed(c.map(|c| c.fg))),
        format!("fact ls_fg_2 {}", packed(c.and_then(|c| c.fg_2))),
        format!("fact ls_fg_3 {}", packed(c.and_then(|c| c.fg_3))),
        format!("fact ls_bg {}", packed(c.map(|c| c.bg))),
        format!("fact ls_surface_0 {}", packed(c.map(|c| c.surface_0))),
        format!("fact ls_surface_1 {}", packed(c.and_then(|c| c.surface_1))),
        format!("fact ls_surface_2 {}", packed(c.and_then(|c| c.surface_2))),
        format!("fact ls_edge_line {}", packed(c.and_then(|c| c.edge_line))),
        format!("fact ls_tone_danger {}", packed(c.and_then(|c| c.tone_danger))),
        format!("fact ls_tone_warning {}", packed(c.and_then(|c| c.tone_warning))),
        format!("fact ls_tone_success {}", packed(c.and_then(|c| c.tone_success))),
    ];
    let r = s.and_then(|s| s.radius.as_ref());
    let n = |v: Option<f64>| v.map_or("-1".to_owned(), |v| format!("{:.1}", v.clamp(0.0, 64.0)));
    out.push(format!("fact ls_r_panel {}", n(r.map(|r| r.panel))));
    out.push(format!("fact ls_r_card {}", n(r.map(|r| r.card))));
    out.push(format!("fact ls_r_control {}", n(r.map(|r| r.control))));
    let g = s.and_then(|s| s.glass.as_ref());
    out.push(format!("fact ls_glass {}", g.map_or(-1, |g| i64::from(g.on))));
    out.push(format!(
        "fact ls_glass_opacity {:.3}",
        g.map_or(1.0, |g| g.opacity.clamp(0.0, 1.0))
    ));
    out.push(format!(
        "fact ls_frost {:.3}",
        g.map_or(1.0, |g| g.frost.clamp(0.0, 1.0))
    ));
    out.push(format!("fact ls_rim {:.3}", g.map_or(1.0, |g| g.rim.clamp(0.0, 2.0))));
    out.push(format!("fact ls_tint {}", packed(g.map(|g| g.tint))));
    out
}

/// Where the style is kept for VictiDE's other programs (the lock, the
/// portal's dialogs, a plugin's kit): `$XDG_RUNTIME_DIR/victi/look-style.json`.
pub fn path() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    dir.is_absolute().then(|| dir.join("victi").join("look-style.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VITREUS: &str = r##"{"version":1,"look":"vitreus","scheme":"dark","shape":"glass",
        "colors":{"fg":"#f5f7f5","fg_2":"#c2c7cc","fg_3":"#a9aeb3","bg":"#0b0e11","surface_0":"#1b2127",
            "surface_1":"#161a1f","surface_2":"#3a4048","edge_line":"#43494e","accent":"#9ed6bd",
            "accent_lo":"#6cbc9c","accent_hi":"#dcf8ec","on_accent":"#10161a","tone_danger":"#ef4444",
            "tone_warning":"#f2b84b","tone_success":"#5fd38a"},
        "glass":{"on":true,"opacity":1,"frost":1,"bend":false,"rim":1,"tint":"#1b2127"},
        "radius":{"panel":22,"card":19,"control":14,"window":22},
        "font":{"family":"Space Grotesk","file":"/run/look/vitreus/fonts/SpaceGrotesk.ttf","size":14.5,"small":12.5},
        "motion":{"calm":[208,27],"quick":[581,47]},
        "room":{"top":56,"right":0,"bottom":0,"left":0}}"##;

    fn dir() -> &'static std::path::Path {
        std::path::Path::new("/run/look/vitreus")
    }

    #[test]
    fn vitreus_s_message_is_read() {
        let s = parse(VITREUS, "vitreus", Some(dir())).unwrap();
        assert_eq!(s.colors.accent, Color::rgb(0x9e, 0xd6, 0xbd));
        assert_eq!(s.scheme, Scheme::Dark);
        assert_eq!(s.room.unwrap().top, 56.0);
        // Written back as it was read.
        let again: Style = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }

    #[test]
    fn only_the_look_applied_and_only_known_keys() {
        assert!(
            parse(VITREUS, "other", Some(dir()))
                .unwrap_err()
                .contains("the look applied is 'other'")
        );
        let extra = VITREUS.replacen("\"shape\"", "\"paint\":1,\"shape\"", 1);
        assert!(parse(&extra, "vitreus", Some(dir())).is_err());
        let later = VITREUS.replacen("\"version\":1", "\"version\":2", 1);
        assert!(parse(&later, "vitreus", Some(dir())).unwrap_err().contains("version 2"));
    }

    #[test]
    fn colours_numbers_and_files_are_checked() {
        let bad = VITREUS.replacen("#9ed6bd", "mint", 1);
        assert!(parse(&bad, "vitreus", Some(dir())).is_err());
        let bad = VITREUS.replacen("\"opacity\":1", "\"opacity\":7", 1);
        assert!(
            parse(&bad, "vitreus", Some(dir()))
                .unwrap_err()
                .contains("glass.opacity")
        );
        let bad = VITREUS.replacen("/run/look/vitreus/fonts", "/etc", 1);
        assert!(parse(&bad, "vitreus", Some(dir())).unwrap_err().contains("font.file"));
        let bad = VITREUS.replacen("/run/look/vitreus/fonts", "/run/look/vitreus/../../etc", 1);
        assert!(parse(&bad, "vitreus", Some(dir())).is_err());
        assert!(parse(&"x".repeat(MOST_BYTES + 1), "vitreus", Some(dir())).is_err());
    }

    /// The surfaces VictiDE draws for plugins are told the look's colours
    /// packed, its corners and glass, its scheme and typeface; without a
    /// style, VictiDE's own (every one -1).
    #[test]
    fn the_kit_is_told_the_look_s_tokens_and_falls_back_without_them() {
        let s = parse(VITREUS, "vitreus", Some(dir())).unwrap();
        let lines = scene_lines(Some(&s));
        assert!(lines.contains(&format!("fact ls_fg {}", 0xf5f7f5)), "{lines:?}");
        assert!(lines.contains(&format!("fact ls_tint {}", 0x1b2127)));
        assert!(lines.contains(&"fact ls_r_card 19.0".to_owned()));
        assert!(lines.contains(&"fact ls_glass 1".to_owned()));
        let least = r##"{"version":1,"look":"l","scheme":"light",
            "colors":{"fg":"#101010","bg":"#ffffff","surface_0":"#f0f0f0","accent":"#2060d0"}}"##;
        let lines = scene_lines(Some(&parse(least, "l", None).unwrap()));
        assert!(lines.contains(&"fact ls_fg_2 -1".to_owned()) && lines.contains(&"fact ls_glass -1".to_owned()));
        for l in scene_lines(None) {
            assert!(l.ends_with(" -1") || l.ends_with(" 1.000"), "{l}");
        }
    }

    #[test]
    fn the_least_is_four_colours() {
        let least = r##"{"version":1,"look":"l","scheme":"light",
            "colors":{"fg":"#101010","bg":"#ffffff","surface_0":"#f0f0f0","accent":"#2060d0"}}"##;
        let s = parse(least, "l", None).unwrap();
        assert!(s.glass.is_none() && s.font.is_none() && s.motion.is_empty());
    }
}
