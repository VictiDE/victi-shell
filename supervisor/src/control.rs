//! `victi-shell msg COMPONENT EVENT [VALUE]`: the supervisor's own socket,
//! for key bindings and scripts.
//!
//! The socket is `$VICTI_SHELL_SOCKET`, or
//! `$XDG_RUNTIME_DIR/victi-shell-DISPLAY.sock`, DISPLAY named as scaena names
//! it ([`crate::display`]): the supervisor and `victi-shell msg` of one session
//! meet there, and a second session in the same runtime directory has its own.
//! One request per connection, one line each way: the words of the order,
//! and `ok …` or `error …`.
//!
//! | Order | What it does |
//! |---|---|
//! | `launcher toggle` · `open` · `close` | the launcher (bind `toggle` to a key) |
//! | `bar focus` | the keyboard to the bar of the focused output |
//! | `bar capture on` · `off` | the capture indicator |
//! | `notifications dnd [on\|off\|toggle]` | do not disturb |
//! | `notifications centre` | the notification centre, open or closed |
//! | `notifications clear` | every notification dismissed |
//! | `NAME EVENT [NUMBER]` | `emit EVENT [NUMBER]` to that group's scenes (`bar`, `notifications`, `launcher`, a component) |
//! | `status` | the groups, their pids |

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

/// Who an order goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Every bar.
    Bars,
    /// The bar of the output with the focus (every bar, if that is not known).
    FocusedBar,
    Notifications,
    Launcher,
    /// A group by its name: a component of `[components]`.
    Named(String),
}

/// A parsed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// Lines to say to the target's scenes.
    Say(Target, Vec<String>),
    Status,
}

fn event_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Reads the words of an order.
pub fn parse(words: &[&str]) -> Result<Order, String> {
    let say = |t: Target, l: &str| Ok(Order::Say(t, vec![l.to_owned()]));
    match words {
        ["status"] => Ok(Order::Status),
        ["launcher", e @ ("toggle" | "open" | "close")] => say(Target::Launcher, &format!("emit {e}")),
        ["bar", "focus"] => say(Target::FocusedBar, "emit kb_enter"),
        ["bar", "capture", "on"] => say(Target::Bars, "fact capture.active true"),
        ["bar", "capture", "off"] => say(Target::Bars, "fact capture.active false"),
        ["notifications", "dnd"] | ["notifications", "dnd", "toggle"] => say(Target::Notifications, "emit dnd_toggle"),
        ["notifications", "dnd", "on"] => say(Target::Notifications, "emit dnd_set 1"),
        ["notifications", "dnd", "off"] => say(Target::Notifications, "emit dnd_set 0"),
        ["notifications", "centre" | "center"] => say(Target::Notifications, "emit centre_toggle"),
        ["notifications", "clear"] => say(Target::Notifications, "emit clear_all"),
        [name, event, rest @ ..] if rest.len() <= 1 => {
            if !event_name(event) {
                return Err(format!("'{event}' is not an event name"));
            }
            let value = match rest {
                [v] => {
                    v.parse::<f64>()
                        .map_err(|_| format!("the value of an event is a number, not '{v}'"))?;
                    format!(" {v}")
                }
                _ => String::new(),
            };
            let target = match *name {
                "bar" => Target::Bars,
                "notifications" => Target::Notifications,
                "launcher" => Target::Launcher,
                other => Target::Named(other.to_owned()),
            };
            Ok(Order::Say(target, vec![format!("emit {event}{value}")]))
        }
        [] => Err("say what: victi-shell msg COMPONENT EVENT [VALUE] (see victi-shell --help)".to_owned()),
        _ => Err(format!("cannot read '{}'", words.join(" "))),
    }
}

/// Where the supervisor of this session listens.
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("VICTI_SHELL_SOCKET").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| std::env::temp_dir().into_os_string()))
        .join(format!("victi-shell-{}.sock", crate::display::socket_display()))
}

/// Listens on the socket and answers each order with `answer`. A socket left
/// by a supervisor that is gone is replaced; one that answers is not.
pub fn listen(answer: impl Fn(&[&str]) -> Result<String, String> + Send + Sync + 'static) -> io::Result<PathBuf> {
    let path = socket_path();
    if UnixStream::connect(&path).is_ok() {
        return Err(io::Error::other(format!(
            "another victi-shell answers on {}",
            path.display()
        )));
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    let answer = std::sync::Arc::new(answer);
    std::thread::Builder::new().name("control".into()).spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let answer = answer.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let Ok(mut writer) = stream.try_clone() else { return };
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_err() {
                    return;
                }
                let words: Vec<&str> = line.split_whitespace().collect();
                let reply = match answer(&words) {
                    Ok(s) if s.is_empty() => "ok".to_owned(),
                    Ok(s) => format!("ok {s}"),
                    Err(e) => format!("error {e}"),
                };
                let _ = writeln!(writer, "{}", reply.replace('\n', "\\n"));
            });
        }
    })?;
    Ok(path)
}

/// `victi-shell msg …`: sends the words, returns the reply (without `ok `),
/// or the error.
pub fn send(words: &[String]) -> Result<String, String> {
    let path = socket_path();
    let mut stream =
        UnixStream::connect(&path).map_err(|e| format!("no victi-shell answers on {}: {e}", path.display()))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    writeln!(stream, "{}", words.join(" ")).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(stream)
        .read_line(&mut reply)
        .map_err(|e| e.to_string())?;
    let reply = reply.trim_end().replace("\\n", "\n");
    match reply.strip_prefix("error ") {
        Some(e) => Err(e.to_owned()),
        None => Ok(reply.strip_prefix("ok").unwrap_or(&reply).trim_start().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(t: Target, l: &str) -> Result<Order, String> {
        Ok(Order::Say(t, vec![l.to_owned()]))
    }

    #[test]
    fn the_named_orders() {
        assert_eq!(parse(&["launcher", "toggle"]), say(Target::Launcher, "emit toggle"));
        assert_eq!(parse(&["bar", "focus"]), say(Target::FocusedBar, "emit kb_enter"));
        assert_eq!(
            parse(&["bar", "capture", "on"]),
            say(Target::Bars, "fact capture.active true")
        );
        assert_eq!(
            parse(&["notifications", "dnd"]),
            say(Target::Notifications, "emit dnd_toggle")
        );
        assert_eq!(
            parse(&["notifications", "dnd", "on"]),
            say(Target::Notifications, "emit dnd_set 1")
        );
        assert_eq!(
            parse(&["notifications", "center"]),
            say(Target::Notifications, "emit centre_toggle")
        );
        assert_eq!(parse(&["status"]), Ok(Order::Status));
    }

    #[test]
    fn any_event_to_any_group() {
        assert_eq!(parse(&["bar", "kb_enter"]), say(Target::Bars, "emit kb_enter"));
        assert_eq!(
            parse(&["widgets", "pulse", "3"]),
            say(Target::Named("widgets".into()), "emit pulse 3")
        );
        assert!(parse(&["widgets", "pulse", "x"]).is_err());
        assert!(parse(&["widgets", "bad;name"]).is_err());
        assert!(parse(&[]).is_err());
        assert!(parse(&["a", "b", "c", "d"]).is_err());
    }

    #[test]
    fn an_order_goes_round_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: only this test reads VICTI_SHELL_SOCKET.
        unsafe { std::env::set_var("VICTI_SHELL_SOCKET", dir.path().join("s.sock")) };
        listen(|w| {
            if w == ["ping"] {
                Ok("pong".into())
            } else {
                Err(format!("no {}", w.join(" ")))
            }
        })
        .unwrap();
        assert_eq!(send(&["ping".into()]), Ok("pong".into()));
        assert_eq!(send(&["pang".into()]), Err("no pang".into()));
        // A second supervisor does not take the socket.
        assert!(listen(|_| Ok(String::new())).is_err());
    }
}
