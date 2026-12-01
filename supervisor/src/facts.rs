//! Turns the settings into the lines a scene's control socket takes.
//!
//! Each line is one command for a running scene: `fact NAME VALUE` or
//! `text NAME VALUE`. The names are the ones the scenes declare:
//! lib/theme.scn for the theme, bar/bar.scn for the bar,
//! notifications/notifications.scn for the notifications.

use victi_config::{
    Appearance, BarConfig, BarModule, BarPosition, Corner, DockConfig, DockHide, NotificationsConfig, OsdConfig, Scheme,
};

/// The command lines that set every theme value in a scene, in a fixed order.
pub fn theme_lines(a: &Appearance) -> Vec<String> {
    let scheme = match a.scheme {
        Scheme::Dark => "dark",
        Scheme::Light => "light",
    };
    // A scene's colour channels run from 0 to 1.
    let channel = |v: u8| format!("{:.4}", f64::from(v) / 255.0);
    let dark = matches!(a.scheme, Scheme::Dark);
    let accent = [a.accent.r, a.accent.g, a.accent.b].map(|v| f64::from(v) / 255.0);
    let [s2r, s2g, s2b] = accent2(accent, dark);
    let [gr, gg, gb] = glow(accent, dark);
    vec![
        format!("fact scheme {scheme}"),
        format!("fact accent_r {}", channel(a.accent.r)),
        format!("fact accent_g {}", channel(a.accent.g)),
        format!("fact accent_b {}", channel(a.accent.b)),
        format!("fact accent2_r {s2r:.4}"),
        format!("fact accent2_g {s2g:.4}"),
        format!("fact accent2_b {s2b:.4}"),
        format!("fact glow_r {gr:.4}"),
        format!("fact glow_g {gg:.4}"),
        format!("fact glow_b {gb:.4}"),
        format!("fact font_size {}", a.font_size),
        format!("fact reduced_motion {}", a.reduced_motion),
        format!("fact high_contrast {}", a.high_contrast),
        format!("text font {}", one_line(&a.font)),
    ]
}

// ── colour maths for the theme ───────────────────────────────────────
//
// The scene language has no colour maths yet (scaena's S5 in
// the notes), so the two colours the look derives
// from the accent are worked out here and sent as facts (lib/theme.scn). When
// it has, `accent2` and `glow` become expressions in lib/theme.scn and these
// two functions go.

/// RGB (0 to 1) to hue (0 to 1), saturation and lightness, as HSL.
fn hsl(c: [f64; 3]) -> (f64, f64, f64) {
    let [r, g, b] = c;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-9 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

/// HSL (hue 0 to 1) to RGB (0 to 1).
fn rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(1.0) * 6.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m].map(|v| v.clamp(0.0, 1.0))
}

/// The second hue (the earlier design's `accent2`): the accent's hue turned −100°, at
/// saturation 0.72 and lightness 0.74 in the dark scheme, 0.42 in the light.
pub fn accent2(accent: [f64; 3], dark: bool) -> [f64; 3] {
    let (h, _, _) = hsl(accent);
    rgb(h - 100.0 / 360.0, 0.72, if dark { 0.74 } else { 0.42 })
}

/// The light under lit glass (the earlier design's `Tint._deep`): the accent with its
/// lightness capped (0.62 dark, 0.55 light) and its saturation kept at
/// least 0.6, so a pastel accent still reads as colour; a grey stays grey.
pub fn glow(accent: [f64; 3], dark: bool) -> [f64; 3] {
    let (h, s, l) = hsl(accent);
    let l = l.min(if dark { 0.62 } else { 0.55 });
    let s = if s < 0.08 { s } else { s.max(0.6) };
    rgb(h, s, l)
}

/// The bar's island height: the configured one (`[bar] height`), or more
/// when the font is large, so that text always fits (twice the body text,
/// rounded up to even: 30 px at 11 pt).
pub fn bar_height(configured: u32, font_size: f64) -> u32 {
    let text_px = font_size * 4.0 / 3.0;
    let needed = (text_px * 2.0 - 1e-6).ceil() as u32;
    configured.max(needed + needed % 2)
}

/// The room the bar keeps: its islands and a gap of 8 px on either side.
pub const BAR_GAP: u32 = 8;
pub fn bar_reserve(island: u32) -> u32 {
    island + 2 * BAR_GAP
}

/// The bar's settings: its edge and height, where each module goes, the clock.
pub fn bar_lines(bar: &BarConfig, height: u32, notifications_enabled: bool) -> Vec<String> {
    let edge = match bar.position {
        BarPosition::Top => "top",
        BarPosition::Bottom => "bottom",
    };
    let mut lines = vec![format!("fact bar_edge {edge}"), format!("fact bar_h {height}")];
    for module in BarModule::ALL {
        let sides = [
            ("left", &bar.modules_left),
            ("center", &bar.modules_center),
            ("right", &bar.modules_right),
        ];
        let (side, order) = sides
            .iter()
            .find_map(|(side, list)| list.iter().position(|m| *m == module).map(|i| (*side, i)))
            .unwrap_or(("off", 0));
        lines.push(format!("fact place.{module} {side}"));
        lines.push(format!("fact order.{module} {order}"));
    }
    lines.push(format!("text clock.format {}", one_line(&bar.clock.format)));
    lines.push(format!("fact clock.show_date {}", bar.clock.show_date));
    lines.push(format!("fact notif.enabled {notifications_enabled}"));
    lines
}

/// What `[osd]` tells the on-screen display: how long it stays after the last
/// change (the scene's own `hold_ms`; its step is in the scene's logic, see
/// `scenefile::prepare_tuned`).
pub fn osd_lines(o: &OsdConfig) -> Vec<String> {
    vec![format!("fact hold_ms {}", o.timeout_ms)]
}

/// Where the on-screen display's pill hangs: under the bar's islands at the
/// bar's edge (`osd.edge`, `osd.bar_h` the islands' height), or a gap from
/// the top edge when there is no bar (`osd.bar` false).
pub fn osd_bar_lines(bar: &BarConfig, island: u32) -> Vec<String> {
    let edge = match bar.position {
        BarPosition::Top => "top",
        BarPosition::Bottom => "bottom",
    };
    vec![
        format!("fact osd.edge {edge}"),
        format!("fact osd.bar_h {island}"),
        format!("fact osd.bar {}", bar.enabled),
    ]
}

/// The dock's settings: the icons' size and magnification, when it hides,
/// the launcher's button, the programs kept in it (JSON: a list of desktop
/// ids).
pub fn dock_lines(d: &DockConfig) -> Vec<String> {
    let hide = match d.hide {
        DockHide::UnderWindows => "under_windows",
        DockHide::Always => "always",
        DockHide::Never => "never",
    };
    vec![
        format!("fact dock.icon {}", d.icon_size),
        format!("fact dock.mag {}", d.magnification),
        format!("fact dock.hide {hide}"),
        format!("fact dock.launcher {}", d.launcher_button),
        format!("text dock.pinned {}", json_strings(&d.pinned)),
    ]
}

/// A list of strings as a JSON array (this file is compiled into the lock and
/// the greeter too, which have no JSON library).
fn json_strings(list: &[String]) -> String {
    let items: Vec<String> = list
        .iter()
        .map(|s| {
            let mut q = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' => q.push_str("\\\""),
                    '\\' => q.push_str("\\\\"),
                    c if (c as u32) < 0x20 => q.push_str(&format!("\\u{:04x}", c as u32)),
                    c => q.push(c),
                }
            }
            q.push('"');
            q
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The notifications' settings.
pub fn notification_lines(n: &NotificationsConfig) -> Vec<String> {
    let corner = match n.position {
        Corner::TopLeft => "top_left",
        Corner::TopRight => "top_right",
        Corner::BottomLeft => "bottom_left",
        Corner::BottomRight => "bottom_right",
    };
    vec![
        format!("fact corner {corner}"),
        format!("fact timeout_ms {}", n.timeout_ms),
        format!("fact max_visible {}", n.max_visible),
    ]
}

/// Do not disturb for the notifications scene.
pub fn dnd_lines(on: bool) -> Vec<String> {
    vec![format!("fact notif.dnd {on}")]
}

/// A line of the control protocol ends at a newline, so a value must not hold
/// one: whatever follows it would be read as another command.
fn one_line(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use victi_config::Color;

    #[test]
    fn default_appearance_lines() {
        let lines = theme_lines(&Appearance::default());
        assert_eq!(
            lines,
            [
                "fact scheme dark",
                "fact accent_r 0.3569",
                "fact accent_g 0.5529",
                "fact accent_b 0.9373",
                "fact accent2_r 0.5545",
                "fact accent2_g 0.9272",
                "fact accent2_b 0.5528",
                "fact glow_r 0.3076",
                "fact glow_g 0.5187",
                "fact glow_b 0.9324",
                "fact font_size 11",
                "fact reduced_motion false",
                "fact high_contrast false",
                "text font Inter",
            ]
        );
    }

    #[test]
    fn the_osd_hangs_under_the_bar() {
        let mut bar = BarConfig::default();
        assert_eq!(
            osd_bar_lines(&bar, 30),
            ["fact osd.edge top", "fact osd.bar_h 30", "fact osd.bar true"]
        );
        bar.position = BarPosition::Bottom;
        bar.enabled = false;
        assert_eq!(
            osd_bar_lines(&bar, 44),
            ["fact osd.edge bottom", "fact osd.bar_h 44", "fact osd.bar false"]
        );
    }

    #[test]
    fn accent2_is_the_accent_turned_and_glow_keeps_its_hue() {
        // The default accent, #5b8def (hue 220°): accent2 is green (hue 120°).
        let accent = [0x5b, 0x8d, 0xef].map(|v| f64::from(v) / 255.0);
        let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
        assert!(close(accent2(accent, true), [0.5545, 0.9272, 0.5528]));
        assert!(close(accent2(accent, false), [0.1203, 0.7224, 0.1176]));
        let (h, s, l) = hsl(glow(accent, true));
        assert!((h * 360.0 - 219.73).abs() < 0.1 && (s - 0.8222).abs() < 0.001 && (l - 0.62).abs() < 0.001);
        assert!((hsl(glow(accent, false)).2 - 0.55).abs() < 0.001);
        // A pastel accent keeps a saturation of at least 0.6; a grey stays grey.
        assert!((hsl(glow([0.8, 0.7, 0.9], true)).1 - 0.6).abs() < 0.001);
        assert!(close(glow([0.5, 0.5, 0.5], true), [0.5, 0.5, 0.5]));
        // Round trips.
        for c in [[1.0, 0.0, 0.5], [0.2, 0.9, 0.4], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]] {
            let (h, s, l) = hsl(c);
            assert!(close(rgb(h, s, l), c), "{c:?}");
        }
    }

    #[test]
    fn the_osd_is_told_how_long_to_stay() {
        assert_eq!(osd_lines(&OsdConfig::default()), ["fact hold_ms 1600"]);
        let o = OsdConfig {
            timeout_ms: 4000,
            ..OsdConfig::default()
        };
        assert_eq!(osd_lines(&o), ["fact hold_ms 4000"]);
    }

    #[test]
    fn every_value_is_formatted() {
        let a = Appearance {
            scheme: Scheme::Light,
            accent: Color::rgb(255, 0, 128),
            font: "Noto Sans".to_owned(),
            font_size: 12.5,
            reduced_motion: true,
            high_contrast: true,
        };
        let lines = theme_lines(&a);
        assert!(lines.contains(&"fact scheme light".to_owned()));
        assert!(lines.contains(&"fact accent_r 1.0000".to_owned()));
        assert!(lines.contains(&"fact accent_g 0.0000".to_owned()));
        assert!(lines.contains(&"fact accent_b 0.5020".to_owned()));
        assert!(lines.contains(&"fact font_size 12.5".to_owned()));
        assert!(lines.contains(&"fact reduced_motion true".to_owned()));
        assert!(lines.contains(&"fact high_contrast true".to_owned()));
        assert!(lines.contains(&"text font Noto Sans".to_owned()));
    }

    #[test]
    fn the_bar_says_where_each_module_goes() {
        let bar = BarConfig {
            position: BarPosition::Bottom,
            modules_left: vec![BarModule::Workspaces, BarModule::Title],
            modules_center: vec![BarModule::Clock],
            modules_right: vec![BarModule::Volume, BarModule::Battery],
            clock: victi_config::ClockConfig {
                format: "%H:%M".into(),
                show_date: false,
            },
            ..BarConfig::default()
        };
        let lines = bar_lines(&bar, 44, true);
        for want in [
            "fact bar_edge bottom",
            "fact bar_h 44",
            "fact place.workspaces left",
            "fact order.workspaces 0",
            "fact place.title left",
            "fact order.title 1",
            "fact place.clock center",
            "fact place.volume right",
            "fact order.volume 0",
            "fact order.battery 1",
            "fact place.tray off",
            "fact place.network off",
            "text clock.format %H:%M",
            "fact clock.show_date false",
            "fact notif.enabled true",
        ] {
            assert!(lines.iter().any(|l| l == want), "missing {want:?} in {lines:?}");
        }
    }

    #[test]
    fn the_bar_grows_with_a_large_font() {
        assert_eq!(bar_height(30, 11.0), 30);
        assert_eq!(bar_height(40, 11.0), 40);
        assert_eq!(bar_height(24, 11.0), 30);
        assert_eq!(bar_height(30, 20.0), 54);
        assert_eq!(bar_height(80, 20.0), 80);
        assert_eq!(bar_height(30, 16.0) % 2, 0);
        assert_eq!(bar_reserve(30), 46);
    }

    #[test]
    fn the_dock_is_told_its_settings() {
        let mut d = DockConfig::default();
        assert_eq!(
            dock_lines(&d),
            [
                "fact dock.icon 44",
                "fact dock.mag 1.4",
                "fact dock.hide under_windows",
                "fact dock.launcher true",
                "text dock.pinned []"
            ]
        );
        d.pinned = vec!["foot".into(), "org.mozilla.firefox".into()];
        d.hide = DockHide::Never;
        d.magnification = 1.0;
        let lines = dock_lines(&d);
        assert_eq!(lines[1], "fact dock.mag 1");
        assert_eq!(lines[2], "fact dock.hide never");
        assert_eq!(lines[4], "text dock.pinned [\"foot\",\"org.mozilla.firefox\"]");
        assert_eq!(json_strings(&["a\"b\\c".into()]), "[\"a\\\"b\\\\c\"]");
    }

    #[test]
    fn notification_settings_are_facts() {
        let n = NotificationsConfig {
            position: Corner::BottomLeft,
            timeout_ms: 0,
            max_visible: 3,
            ..NotificationsConfig::default()
        };
        assert_eq!(
            notification_lines(&n),
            ["fact corner bottom_left", "fact timeout_ms 0", "fact max_visible 3"]
        );
    }

    #[test]
    fn a_font_name_cannot_inject_a_command() {
        let a = Appearance {
            font: "Evil\nquit".to_owned(),
            ..Appearance::default()
        };
        let lines = theme_lines(&a);
        assert_eq!(lines.last().unwrap(), "text font Evilquit");
        assert!(lines.iter().all(|l| !l.contains('\n')));
    }
}
