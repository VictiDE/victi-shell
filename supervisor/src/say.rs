//! Talking to a running scene on its control socket, the one `scaena --say`
//! uses: `$PLEAMAR_SOCKETS/NAME.sock`, or
//! `$XDG_RUNTIME_DIR/scaena/DISPLAY/NAME.sock` (DISPLAY: [`crate::display`]).
//!
//! Orders (`fact`, `text`, `emit`) are lines; the scene answers only when
//! it does not understand one (`? …`). `watch 0 PREFIX…` turns the
//! connection into a stream of the changes of the facts and texts whose
//! names start so (`text shell.req 3 wm toggle-mode`).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Sends command lines to a running scene.
pub trait Say: Send + Sync {
    fn say(&self, scene: &str, lines: &[String]) -> io::Result<()>;
}

/// Where the scene called `name` listens: `$PLEAMAR_SOCKETS`, else the
/// directory of this session's display under `$XDG_RUNTIME_DIR/scaena`, as
/// scaena names it (the scenes this supervisor starts get its
/// `WAYLAND_DISPLAY`).
///
/// Without a runtime directory of the user's alone there is none: scaena
/// makes no socket then either, and a name in a shared `/tmp` could be
/// another user's.
pub fn socket_path(name: &str) -> io::Result<PathBuf> {
    let dir = match std::env::var_os("PLEAMAR_SOCKETS").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => crate::rundir::runtime_dir()
            .map_err(|why| io::Error::other(format!("no scene sockets: {why}")))?
            .join("scaena")
            .join(crate::display::socket_display()),
    };
    Ok(dir.join(format!("{name}.sock")))
}

/// Removes what a scene that has stopped left of its control socket: the
/// socket, the `.display` file beside it, and the link scaena keeps at the
/// old name (`$XDG_RUNTIME_DIR/scaena/NAME.sock`) to it. A scene ended by a
/// signal leaves them, one set per bar of an output that went. Nothing is
/// removed while something answers on the socket (a scene of that name that
/// runs now); the link only if it still points at this display's socket.
pub fn remove_dead_socket(name: &str) {
    let Ok(path) = socket_path(name) else {
        return;
    };
    // The old name is `$XDG_RUNTIME_DIR/scaena/NAME.sock`: not with PLEAMAR_SOCKETS.
    let named = std::env::var_os("PLEAMAR_SOCKETS").is_some_and(|d| !d.is_empty());
    remove_dead_socket_at(&path, !named);
}

fn remove_dead_socket_at(path: &std::path::Path, old_name: bool) {
    let answers = |p: &std::path::Path| crate::sockpath::connect(p).is_ok();
    if answers(path) {
        return;
    }
    let is_socket = {
        use std::os::unix::fs::FileTypeExt;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket())
    };
    if is_socket {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_file(path.with_extension("display"));
    let (true, Some(file), Some(display), Some(root)) = (
        old_name,
        path.file_name(),
        path.parent().and_then(|p| p.file_name()),
        path.parent().and_then(|p| p.parent()),
    ) else {
        return;
    };
    let old = root.join(file);
    if std::fs::read_link(&old).is_ok_and(|to| to == std::path::Path::new(display).join(file)) && !answers(&old) {
        let _ = std::fs::remove_file(&old);
    }
}

/// Whether something answers on the socket of `name` now.
pub fn answers(name: &str) -> bool {
    socket_path(name).is_ok_and(|p| crate::sockpath::connect(&p).is_ok())
}

/// Straight down the socket: one connection per batch, the lines in order.
pub struct SocketSay;

impl Say for SocketSay {
    fn say(&self, scene: &str, lines: &[String]) -> io::Result<()> {
        let mut stream = crate::sockpath::connect(&socket_path(scene)?)?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut batch = String::new();
        for line in lines {
            batch.push_str(line);
            batch.push('\n');
        }
        stream.write_all(batch.as_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        // The scene closes its end once it has read everything; whatever it
        // wrote meanwhile is a line it did not understand.
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        let complaints: Vec<&str> = answer.lines().filter(|l| l.starts_with('?')).collect();
        if complaints.is_empty() {
            Ok(())
        } else {
            Err(io::Error::other(complaints.join("; ")))
        }
    }
}

/// Asks a running scene something (`get NAME`) and returns its answer.
pub fn ask(scene: &str, question: &str) -> io::Result<String> {
    let mut stream = crate::sockpath::connect(&socket_path(scene)?)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(format!("{question}\n").as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer.trim().to_owned())
}

/// A line of a control order must stay one line: whatever follows a newline
/// would be read as another order.
pub fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

/// Follows the facts and texts whose names start with `prefixes`: calls
/// `heard` with each line (`text NAME VALUE`, `fact NAME VALUE`) until the
/// scene goes away. `connected` is given the connection first, to keep a
/// handle that ends the follow (a shutdown wakes the read); false from it
/// ends the follow at once. Returns once the connection ends. It sleeps in
/// the read: nothing is looked at on a timer.
pub fn follow(
    scene: &str,
    prefixes: &[String],
    connected: &dyn Fn(&UnixStream) -> bool,
    heard: &dyn Fn(&str),
) -> io::Result<()> {
    let mut stream = crate::sockpath::connect(&socket_path(scene)?)?;
    if !connected(&stream) {
        return Ok(());
    }
    stream.write_all(format!("watch 0 {}\n", prefixes.join(" ")).as_bytes())?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        match reader.read_line(&mut line) {
            Ok(0) => return Ok(()),
            Ok(_) => {
                let l = line.trim_end_matches('\n');
                if !l.is_empty() {
                    heard(l);
                }
                line.clear();
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// The value of a followed text line, `text NAME VALUE`, if it is that name.
/// Escapes the scene adds (`\n`, `\\`) are undone.
pub fn text_value(line: &str, name: &str) -> Option<String> {
    let rest = line.strip_prefix("text ")?.strip_prefix(name)?;
    let value = rest.strip_prefix(' ').or_else(|| rest.is_empty().then_some(""))?;
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// The value of a followed fact line, `fact NAME VALUE`, if it is that name.
pub fn fact_value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.strip_prefix("fact ")?.strip_prefix(name)?.strip_prefix(' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn values_are_read_from_followed_lines() {
        assert_eq!(
            text_value("text shell.req 3 wm toggle-mode", "shell.req").as_deref(),
            Some("3 wm toggle-mode")
        );
        assert_eq!(text_value("text shell.req", "shell.req").as_deref(), Some(""));
        assert_eq!(text_value("text shell.request 3", "shell.req"), None);
        assert_eq!(
            text_value("text a.b two\\nlines \\\\ end", "a.b").as_deref(),
            Some("two\nlines \\ end")
        );
        assert_eq!(fact_value("fact notif.count 3", "notif.count"), Some("3"));
        assert_eq!(fact_value("fact notif.counter 3", "notif.count"), None);
    }

    #[test]
    fn a_dead_scenes_socket_goes_and_a_live_ones_stays() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("wayland-9");
        std::fs::create_dir(&dir).unwrap();
        let socket = |name: &str| {
            let path = dir.join(format!("{name}.sock"));
            let listener = UnixListener::bind(&path).unwrap();
            std::fs::write(path.with_extension("display"), "/run/wayland-9").unwrap();
            let old = root.path().join(format!("{name}.sock"));
            std::os::unix::fs::symlink(format!("wayland-9/{name}.sock"), &old).unwrap();
            (path, old, listener)
        };
        // What a scene that is gone leaves: a socket file nobody listens on.
        // Not by dropping a listener: a child another test forks meanwhile
        // holds a copy of every descriptor until it execs, and a listener
        // dropped then still takes connections through it. A datagram
        // socket's file refuses a stream, whoever holds it.
        let gone = |name: &str| {
            let (path, old, listener) = socket(name);
            drop(listener);
            std::fs::remove_file(&path).unwrap();
            drop(std::os::unix::net::UnixDatagram::bind(&path).unwrap());
            (path, old)
        };
        let (dead, dead_old) = gone("victi-bar-OUT-2");
        remove_dead_socket_at(&dead, true);
        assert!(dead.symlink_metadata().is_err());
        assert!(!dead.with_extension("display").exists());
        assert!(dead_old.symlink_metadata().is_err());
        // One that answers: all of it stays.
        let (live, live_old, _listener) = socket("victi-bar-OUT-1");
        remove_dead_socket_at(&live, true);
        assert!(live.exists() && live.with_extension("display").exists());
        assert!(live_old.symlink_metadata().is_ok());
        // A link at the old name to another display's socket stays.
        let (launcher, _) = gone("victi-launcher");
        let other = root.path().join("victi-launcher.sock");
        std::fs::remove_file(&other).unwrap();
        std::os::unix::fs::symlink("wayland-1/victi-launcher.sock", &other).unwrap();
        remove_dead_socket_at(&launcher, true);
        assert!(launcher.symlink_metadata().is_err());
        assert!(other.symlink_metadata().is_ok());
    }

    #[test]
    fn one_line_drops_line_breaks() {
        assert_eq!(one_line("a\nquit\r"), "a quit ");
    }

    #[test]
    fn said_lines_arrive_in_order_and_complaints_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: the tests that read PLEAMAR_SOCKETS all set it to the same kind of value.
        unsafe { std::env::set_var("PLEAMAR_SOCKETS", dir.path()) };
        let listener = UnixListener::bind(dir.path().join("scene.sock")).unwrap();
        let server = std::thread::spawn(move || {
            let mut got = Vec::new();
            for answer in ["", "? I don't understand 'nope'"] {
                let (s, _) = listener.accept().unwrap();
                let mut w = s.try_clone().unwrap();
                let mut lines = Vec::new();
                for l in BufReader::new(s).lines() {
                    lines.push(l.unwrap());
                }
                if !answer.is_empty() {
                    writeln!(w, "{answer}").unwrap();
                }
                got.push(lines);
            }
            got
        });
        SocketSay
            .say("scene", &["fact a 1".into(), "text b two words".into()])
            .unwrap();
        let err = SocketSay.say("scene", &["nope".into()]).unwrap_err();
        assert!(err.to_string().contains("don't understand"));
        let got = server.join().unwrap();
        assert_eq!(got[0], ["fact a 1", "text b two words"]);
    }
}
