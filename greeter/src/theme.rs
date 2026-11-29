//! The appearance of the login screen: the system's `victi.toml`
//! (`/etc/victi/victi.toml`, read with victi-config; its defaults when it is
//! missing or wrong), with what was changed on the login screen itself (the
//! accessibility menu, remembered in the greeter's state) over it. It
//! reaches the scene as the shell's theme facts (the supervisor's
//! `facts.rs`, compiled in so there is one definition).

use std::path::Path;

use victi_config::{Appearance, Scheme, SharedConfig};

use crate::memory::Access;

// The supervisor's file also has the bar's and the notifications' lines.
#[allow(dead_code)]
#[path = "../../supervisor/src/facts.rs"]
mod facts;

/// The appearance in `dir/victi.toml`, or the defaults.
pub fn load(dir: &Path) -> Appearance {
    match victi_config::load_dir::<SharedConfig>(dir) {
        Ok(config) => config.appearance,
        Err(e) => {
            eprintln!("victi-greeter: {e}; using the default appearance");
            Appearance::default()
        }
    }
}

/// The font size of "Large text": half as big again, at least 16 pt.
pub fn large(size: f64) -> f64 {
    (size * 1.5).max(16.0).round()
}

/// Every accessibility setting as it stands: the remembered one, else the
/// system's.
pub fn resolved(base: &Appearance, access: &Access) -> Access {
    Access {
        high_contrast: Some(access.high_contrast.unwrap_or(base.high_contrast)),
        large_text: Some(access.large_text.unwrap_or(false)),
        reduced_motion: Some(access.reduced_motion.unwrap_or(base.reduced_motion)),
        light: Some(access.light.unwrap_or(base.scheme == Scheme::Light)),
    }
}

/// The appearance shown: the system's with the login screen's changes.
pub fn apply(base: &Appearance, access: &Access) -> Appearance {
    let r = resolved(base, access);
    let mut a = base.clone();
    a.high_contrast = r.high_contrast == Some(true);
    a.reduced_motion = r.reduced_motion == Some(true);
    a.scheme = if r.light == Some(true) {
        Scheme::Light
    } else {
        Scheme::Dark
    };
    if r.large_text == Some(true) {
        a.font_size = large(base.font_size);
    }
    a
}

/// One theme value for the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Fact(String, String),
    Text(String, String),
}

/// The theme facts for `appearance`.
pub fn lines(appearance: &Appearance) -> Vec<Line> {
    facts::theme_lines(appearance)
        .into_iter()
        .filter_map(|line| {
            let (kind, rest) = line.split_once(' ')?;
            let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
            match kind {
                "fact" => Some(Line::Fact(name.to_owned(), value.to_owned())),
                "text" => Some(Line::Text(name.to_owned(), value.to_owned())),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_settings_and_the_screens_own() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Appearance::default());
        std::fs::write(
            dir.path().join("victi.toml"),
            "version = 1\n[appearance]\nscheme = \"light\"\nfont_size = 14\nhigh_contrast = true\n",
        )
        .unwrap();
        let base = load(dir.path());
        assert_eq!(base.scheme, Scheme::Light);
        let none = Access::default();
        assert_eq!(apply(&base, &none), base);
        let r = resolved(&base, &none);
        assert_eq!(
            (r.high_contrast, r.large_text, r.reduced_motion, r.light),
            (Some(true), Some(false), Some(false), Some(true))
        );
        let changed = Access {
            high_contrast: Some(false),
            large_text: Some(true),
            reduced_motion: Some(true),
            light: Some(false),
        };
        let a = apply(&base, &changed);
        assert!(!a.high_contrast && a.reduced_motion);
        assert_eq!(a.scheme, Scheme::Dark);
        assert_eq!(a.font_size, 21.0);
        assert_eq!(large(11.0), 17.0);
        assert_eq!(large(8.0), 16.0);
        std::fs::write(dir.path().join("victi.toml"), "version = \n").unwrap();
        assert_eq!(load(dir.path()), Appearance::default());
    }

    #[test]
    fn the_supervisor_lines_become_facts_and_texts() {
        let lines = lines(&Appearance::default());
        assert!(lines.contains(&Line::Fact("scheme".into(), "dark".into())));
        assert!(lines.contains(&Line::Fact("font_size".into(), "11".into())));
        assert!(lines.contains(&Line::Text("font".into(), "Inter".into())));
    }
}
