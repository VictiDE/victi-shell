//! How much the supervisor says.
//!
//! Always (the session's log at its usual level): what changes the shell
//! as a person sees it or what went wrong: a part started, stopped, given
//! up, restarted after a failure, a host that does not answer, a request
//! that cannot be carried out, a setting that does not apply.
//!
//! Only with `VICTI_SHELL_LOG=debug`: what is routine (a scene added to a
//! host that answers, waiting a moment for a host that is starting, a
//! clipboard entry put back), the scene hosts' own standard output (scaena
//! says there what each surface, frame cycle and scene start did), and the
//! traces of a click on the bar (`Shell::trace`). Debug
//! lines carry the time of day (UTC, to the millisecond), to be read beside
//! limen's.

use std::sync::OnceLock;

/// Whether debug lines are said (`VICTI_SHELL_LOG=debug`).
pub fn debug_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| level_is_debug(std::env::var("VICTI_SHELL_LOG").ok().as_deref()))
}

fn level_is_debug(v: Option<&str>) -> bool {
    v.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "debug" | "trace"))
}

/// The time of day, `HH:MM:SS.mmm` (UTC).
pub fn clock() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let ms = now.as_millis() % 86_400_000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// A line for `VICTI_SHELL_LOG=debug` only: `victi-shell: HH:MM:SS.mmm debug · …`.
#[macro_export]
macro_rules! debug {
    ($($t:tt)*) => {
        if $crate::log::debug_on() {
            eprintln!("victi-shell: {} debug · {}", $crate::log::clock(), format!($($t)*));
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_is_read() {
        assert!(level_is_debug(Some("debug")));
        assert!(level_is_debug(Some(" DEBUG ")));
        assert!(level_is_debug(Some("trace")));
        assert!(!level_is_debug(Some("info")));
        assert!(!level_is_debug(None));
        let c = clock();
        assert_eq!(c.len(), 12, "{c}");
        assert_eq!(&c[2..3], ":");
    }
}
