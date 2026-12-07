//! The shared appearance settings (`victi.toml`, read with `victi-config`)
//! as the scene's theme facts, the same lines the supervisor sends to the
//! shell's other scenes (`supervisor/src/facts.rs`, compiled in here so
//! there is one definition), applied to the embedded scene directly.

use std::path::Path;

use victi_config::{Appearance, SharedConfig};

// The supervisor's file also has the bar's and the notifications' lines,
// which the lock does not use.
#[allow(dead_code)]
#[path = "../../supervisor/src/facts.rs"]
mod facts;

/// The appearance in `dir/victi.toml`, or the defaults if the file is
/// missing or wrong (a lock must start whatever the settings say).
pub fn load(dir: Option<&Path>) -> Appearance {
    let mut a = match dir.map(victi_config::load_dir::<SharedConfig>) {
        None => Appearance::default(),
        Some(Ok(config)) => config.appearance,
        Some(Err(e)) => {
            eprintln!("victi-lock: {e}; using the default appearance");
            Appearance::default()
        }
    };
    if let Some(c) = look_accent() {
        a.accent = c;
    }
    a
}

/// The accent of the colours the shell look in use takes from the
/// wallpaper, which the supervisor keeps in `$XDG_RUNTIME_DIR/victi/
/// look-accent` (`#rrggbb`) while it does: the lock takes it as the
/// dialogs do. Anything else in the file is ignored.
fn look_accent() -> Option<victi_config::Color> {
    let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if !dir.is_absolute() {
        return None;
    }
    let text = std::fs::read_to_string(dir.join("victi/look-accent")).ok()?;
    text.trim().parse().ok()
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
    fn the_supervisor_lines_become_facts_and_texts() {
        let a = Appearance {
            high_contrast: true,
            font: "Noto Sans".into(),
            ..Appearance::default()
        };
        let lines = lines(&a);
        assert!(lines.contains(&Line::Fact("high_contrast".into(), "true".into())));
        assert!(lines.contains(&Line::Fact("font_size".into(), "11".into())));
        assert!(lines.contains(&Line::Text("font".into(), "Noto Sans".into())));
    }

    #[test]
    fn a_missing_settings_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("victi-lock-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(Some(&dir)), Appearance::default());
        std::fs::write(
            dir.join("victi.toml"),
            "version = 1\n[appearance]\nreduced_motion = true\nfont_size = 14\n",
        )
        .unwrap();
        let a = load(Some(&dir));
        assert!(a.reduced_motion);
        assert_eq!(a.font_size, 14.0);
        std::fs::write(dir.join("victi.toml"), "version = \n").unwrap();
        assert_eq!(load(Some(&dir)), Appearance::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
