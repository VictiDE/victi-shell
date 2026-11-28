//! Turns the shared appearance settings into the lines `scaena --say` takes.
//!
//! Each line is one command for a running scene: `fact NAME VALUE` or
//! `text NAME VALUE`. The names are the ones lib/theme.scn declares.

use victi_config::{Appearance, Scheme};

/// The command lines that set every theme value in a scene, in a fixed order.
pub fn theme_lines(a: &Appearance) -> Vec<String> {
    let scheme = match a.scheme {
        Scheme::Dark => "dark",
        Scheme::Light => "light",
    };
    // A scene's colour channels run from 0 to 1.
    let channel = |v: u8| format!("{:.4}", f64::from(v) / 255.0);
    vec![
        format!("fact scheme {scheme}"),
        format!("fact accent_r {}", channel(a.accent.r)),
        format!("fact accent_g {}", channel(a.accent.g)),
        format!("fact accent_b {}", channel(a.accent.b)),
        format!("fact font_size {}", a.font_size),
        format!("fact reduced_motion {}", a.reduced_motion),
        format!("fact high_contrast {}", a.high_contrast),
        format!("text font {}", one_line(&a.font)),
    ]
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
                "fact font_size 11",
                "fact reduced_motion false",
                "fact high_contrast false",
                "text font Inter",
            ]
        );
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
    fn a_font_name_cannot_inject_a_command() {
        let a = Appearance { font: "Evil\nquit".to_owned(), ..Appearance::default() };
        let lines = theme_lines(&a);
        assert_eq!(lines.last().unwrap(), "text font Evilquit");
        assert!(lines.iter().all(|l| !l.contains('\n')));
    }
}
