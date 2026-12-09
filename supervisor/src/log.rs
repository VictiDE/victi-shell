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

use std::io::Write;
use std::sync::OnceLock;

/// A line on stderr (the session's log), in one write: the crate's
/// `eprintln!`. std's writes the pieces of its format one by one, unbuffered,
/// and the scenes and the programs they start write to the same stderr: a
/// line of theirs could land between two pieces of one of ours. A failed
/// write is let go (std's would panic).
pub fn line(args: std::fmt::Arguments) {
    let _ = line_to(&mut std::io::stderr().lock(), args);
}

/// [`line`] to any writer: the text and its newline in one `write_all`.
fn line_to(w: &mut impl Write, args: std::fmt::Arguments) -> std::io::Result<()> {
    let mut text = args.to_string();
    text.push('\n');
    w.write_all(text.as_bytes())
}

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

    /// A writer that keeps each `write` call apart.
    #[derive(Default)]
    struct Writes(Vec<Vec<u8>>);

    impl Write for Writes {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.push(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_line_is_one_write() {
        let mut w = Writes::default();
        let name = "look:entry";
        let id = 4242;
        line_to(&mut w, format_args!("victi-shell: {name}: started (pid {id})")).unwrap();
        assert_eq!(w.0, [b"victi-shell: look:entry: started (pid 4242)\n".to_vec()]);
        // std's own, for comparison: the same line in several writes.
        let mut std_writes = Writes::default();
        writeln!(std_writes, "victi-shell: {name}: started (pid {id})").unwrap();
        assert!(std_writes.0.len() > 1, "{:?}", std_writes.0.len());
    }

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
