//! The keyboard layouts of the login screen: the system's.
//!
//! limen reads `[input.keyboard]` of a `limen.toml`. When the system has its
//! own for VictiDE (`/etc/victi/limen.toml`), limen is pointed at that
//! directory and reads it whole (outputs and all). Otherwise the layouts
//! come from what systemd-localed keeps for X11 and Wayland compositors
//! (`/etc/X11/xorg.conf.d/00-keyboard.conf`, written by `localectl
//! set-x11-keymap`), and the wrapper writes a `limen.toml` of its own with
//! just those.

use std::path::Path;

/// The xkb names of a keyboard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Xkb {
    pub layout: String,
    pub variant: String,
    pub options: String,
    pub model: String,
}

/// `Option "XkbLayout" "us,de"` and its siblings in an xorg.conf snippet.
pub fn from_xorg(text: &str) -> Xkb {
    let mut x = Xkb::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        let (Some(word), [key, value, ..]) = (line.split_whitespace().next(), quoted.as_slice()) else {
            continue;
        };
        if !word.eq_ignore_ascii_case("Option") {
            continue;
        }
        let value = (*value).to_owned();
        match key.to_ascii_lowercase().as_str() {
            "xkblayout" => x.layout = value,
            "xkbvariant" => x.variant = value,
            "xkboptions" => x.options = value,
            "xkbmodel" => x.model = value,
            _ => {}
        }
    }
    x
}

/// xkb names are lists of words without spaces, control characters or quotes.
fn plain(v: &str) -> bool {
    !v.chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\')
}

/// A `limen.toml` with these layouts (the defaults where they say nothing).
pub fn limen_toml(x: &Xkb) -> String {
    let mut out =
        String::from("# Written by victi-greeter-session for the login screen.\nversion = 1\n\n[input.keyboard]\n");
    let layout = if x.layout.is_empty() || !plain(&x.layout) {
        "us"
    } else {
        &x.layout
    };
    out.push_str(&format!("layout = \"{layout}\"\n"));
    for (key, value) in [("variant", &x.variant), ("options", &x.options), ("model", &x.model)] {
        if !value.is_empty() && plain(value) {
            out.push_str(&format!("{key} = \"{value}\"\n"));
        }
    }
    out
}

/// Where limen's settings are for the login screen: the system's
/// directory if it has a `limen.toml`; else `private`, with one written
/// from localed's keyboard file.
pub fn limen_config(system: &Path, localed: &Path, private: &Path) -> std::io::Result<std::path::PathBuf> {
    if system.join("limen.toml").is_file() {
        return Ok(system.to_owned());
    }
    let xkb = std::fs::read_to_string(localed)
        .map(|t| from_xorg(&t))
        .unwrap_or_default();
    std::fs::write(private.join("limen.toml"), limen_toml(&xkb))?;
    Ok(private.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCALED: &str = r#"# Written by systemd-localed(8), read by systemd-localed and Xorg. It's
# probably wise not to edit this file manually. Use localectl(1) to
# update this file.
Section "InputClass"
        Identifier "system-keyboard"
        MatchIsKeyboard "on"
        Option "XkbLayout" "us,de"
        Option "XkbModel" "pc105"
        Option "XkbVariant" ",nodeadkeys"
        Option "XkbOptions" "grp:alt_shift_toggle,ctrl:nocaps"
EndSection
"#;

    #[test]
    fn localeds_file_is_read() {
        let x = from_xorg(LOCALED);
        assert_eq!(
            x,
            Xkb {
                layout: "us,de".into(),
                variant: ",nodeadkeys".into(),
                options: "grp:alt_shift_toggle,ctrl:nocaps".into(),
                model: "pc105".into(),
            }
        );
        assert_eq!(from_xorg(""), Xkb::default());
        assert_eq!(from_xorg("# Option \"XkbLayout\" \"fr\"\n").layout, "");
    }

    /// What is written is a limen.toml victi-config accepts, with the layouts.
    #[test]
    fn the_written_file_is_one_limen_reads() {
        for x in [from_xorg(LOCALED), Xkb::default()] {
            let text = limen_toml(&x);
            let config: victi_config::LimenConfig =
                victi_config::load_str(Path::new("limen.toml"), &text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            let k = &config.input.keyboard;
            if x.layout.is_empty() {
                assert_eq!(k.layout, "us");
            } else {
                assert_eq!(
                    (k.layout.as_str(), k.variant.as_str(), k.model.as_str()),
                    ("us,de", ",nodeadkeys", "pc105")
                );
                assert_eq!(k.options, "grp:alt_shift_toggle,ctrl:nocaps");
            }
        }
        // Something odd in the file is left out, not written.
        let odd = Xkb {
            layout: "us\" evil".into(),
            options: "a b".into(),
            ..Xkb::default()
        };
        let text = limen_toml(&odd);
        assert!(text.contains("layout = \"us\"") && !text.contains("evil") && !text.contains("options"));
    }

    #[test]
    fn the_systems_own_limen_toml_wins() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("etc-victi");
        let private = dir.path().join("private");
        std::fs::create_dir_all(&system).unwrap();
        std::fs::create_dir_all(&private).unwrap();
        let localed = dir.path().join("00-keyboard.conf");
        std::fs::write(&localed, LOCALED).unwrap();
        assert_eq!(limen_config(&system, &localed, &private).unwrap(), private);
        assert!(
            std::fs::read_to_string(private.join("limen.toml"))
                .unwrap()
                .contains("us,de")
        );
        std::fs::write(system.join("limen.toml"), "version = 1\n").unwrap();
        assert_eq!(limen_config(&system, &localed, &private).unwrap(), system);
        // No localed file: the default layout.
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        limen_config(&dir.path().join("none"), &dir.path().join("none.conf"), &other).unwrap();
        assert!(
            std::fs::read_to_string(other.join("limen.toml"))
                .unwrap()
                .contains("layout = \"us\"")
        );
    }
}
