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
//! | `launcher toggle` · `open` · `close` | the launcher (bind `toggle` to a key), on the output the pointer is on (else the focused one, else the primary one) |
//! | `launcher toggle\|open OUTPUT` | the launcher, on that output |
//! | `bar focus` | the keyboard to the bar of the focused output |
//! | `bar capture on` · `off` | the capture indicator |
//! | `notifications dnd [on\|off\|toggle]` | do not disturb |
//! | `notifications centre` | the notification centre, open or closed (opened where the launcher opens) |
//! | `notifications clear` | every notification dismissed |
//! | `wallpaper set PATH [cover\|contain\|center\|tile] [OUTPUT]` | a picture as the wallpaper, of every output or of one (`background` or `both`, as the wallpaper portal says them, are accepted and mean the same; `lockscreen` is refused) |
//! | `wallpaper color #RRGGBB [OUTPUT]` · `default [OUTPUT]` · `generated [OUTPUT]` · `span on\|off` | a plain colour, the picture VictiDE ships, the shell's own gradient, one picture across all outputs |
//! | `osd volume up\|down\|mute` · `osd mic mute` · `osd brightness up\|down` | change it and show it (key bindings) |
//! | `osd layout NAME` · `osd caps on\|off` · `osd num on\|off` | show a keyboard change |
//! | `session [toggle\|open\|close]` · `session lock\|logout\|suspend\|hibernate\|reboot\|poweroff` | the session menu (where the launcher opens); an action asks first |
//! | `session lock\|logout\|suspend\|hibernate\|reboot\|poweroff now` | the action at once, not asked again: for a surface that has asked already (a shell look's power menu, whose button is held to confirm; victi-hypr's `dispatch exit`). As the menu does it: `[session] actions` decides what may be done, log out ends the session through its launcher, the rest is asked of logind (whose polkit questions VictiDE's dialog asks); an inhibitor that blocks it is said in the log, and logind's own rules decide. Answers once it is done or refused (or, if logind is still asking for a password, once it was asked) |
//! | `session locked` | the screen lock says it locked (the clipboard history is cleared; the polkit dialog shows nothing until the unlock) |
//! | `session unlocked` | the screen lock says it unlocked (the polkit dialog shows what waited) |
//! | `screenshot [region\|window\|output]` | a screenshot: pick a region or a window (shown first on the output the pointer is on), or the whole output the pointer is on now (where the launcher opens) |
//! | `clipboard [toggle\|open\|close]` · `clipboard clear` | the clipboard history (where the launcher opens) |
//! | `player [toggle\|open\|close]` | the full-screen player (where the launcher opens), kept on that output while open |
//! | `player toggle\|open OUTPUT` | the player, on that output (a bar's now-playing element) |
//! | `settings [PAGE]` | starts `victi-settings` (on that page) |
//! | `updates [status\|check\|later\|run]` | the pending updates (`[updates]`, see updates.rs): how many and when they were counted; count them now (even with `check` off); put off the ones there are ("Later"); start `action` ("Update…") |
//! | `night-light [on\|off\|toggle\|status]` | the night light, for the moment: on until the next `to` of `[night_light]`, off until the next `from` (with `schedule = "manual"` or the light off in shell.toml, until it is edited); says the state after it (see nightlight.rs) |
//! | `dock focus` | the keyboard to the dock of the focused output |
//! | `dock pin ID [PLACE]` · `unpin ID` · `move ID PLACE` | `[dock] pinned` of shell.toml, edited |
//! | `dock autostart ID [on\|off]` | the program started with the session (`~/.config/autostart`), or not; without on or off, which |
//! | `dock quit APP_ID [DESKTOP_ID]` | its windows asked to close; once they have gone, its processes still there sent SIGTERM |
//! | `widgets [toggle]` · `widgets edit` · `widgets done` | the desktop widgets' edit mode, on every output (see widgets.rs) |
//! | `widgets add TYPE [OUTPUT]` | a widget of that type on that output (else where the pointer is), at the first free place; answers its id |
//! | `widgets remove ID` · `widgets move ID X Y` · `widgets size ID [s\|m\|l\|xl]` · `widgets set ID KEY VALUE` | a widget of `[[widgets.item]]` removed, moved (it lands as a drop does), sized (the next size without one), an option set |
//! | `widgets list` · `widgets on\|off` | the widgets as JSON, with the output each is on now; `[widgets] enabled` |
//! | `NAME EVENT [NUMBER]` | `emit EVENT [NUMBER]` to that group's scenes (`bar`, `notifications`, `launcher`, a component) |
//! | `status` | the groups, their pids; a host's restarts after a protocol error and the errors of each scene, if any |
//! | `memory [trim]` | the supervisor's own malloc counts (in use, free, mapped, the arenas' total, how many arenas); with `trim`, after giving its free pages back, and each scene host and metator told `memory trim` too (what the card let go of destroyed, malloc's free pages given back), a line each after the first with what they say |
//!
//! A word with a space in it travels in double quotes (`\"` and `\\` inside),
//! so a path to a picture can have spaces.

use std::io::{self, BufRead, BufReader, Write};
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
    Osd,
    SessionMenu,
    Screenshot,
    Clipboard,
    Player,
    /// Every dock.
    Docks,
    /// The dock of the output with the focus (one only).
    FocusedDock,
    /// The dock of one output (`None`: the one with no output named).
    Dock(Option<String>),
    /// A group by its name: a component of `[components]`.
    Named(String),
}

/// How a screenshot is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotMode {
    /// A rectangle dragged over the frozen screen.
    Region,
    /// A window, picked over the frozen screen.
    Window,
    /// The whole output with the focus, at once.
    Output,
}

/// What the session menu's actions are, by the words that name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Lock,
    Logout,
    Suspend,
    Hibernate,
    Reboot,
    Poweroff,
}

impl Power {
    pub fn parse(s: &str) -> Option<Power> {
        Some(match s {
            "lock" => Power::Lock,
            "logout" | "log-out" => Power::Logout,
            "suspend" | "sleep" => Power::Suspend,
            "hibernate" => Power::Hibernate,
            "reboot" | "restart" => Power::Reboot,
            "poweroff" | "power-off" | "shutdown" => Power::Poweroff,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Power::Lock => "lock",
            Power::Logout => "logout",
            Power::Suspend => "suspend",
            Power::Hibernate => "hibernate",
            Power::Reboot => "reboot",
            Power::Poweroff => "poweroff",
        }
    }

    /// Its number in the session menu's row (session/session.scn).
    pub fn index(self) -> u32 {
        self as u32
    }
}

/// A change of wallpaper. `output`: one output only (else all of them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wallpaper {
    Picture {
        path: String,
        fit: Option<String>,
        output: Option<String>,
    },
    Color {
        hex: String,
        output: Option<String>,
    },
    /// The picture VictiDE ships.
    Default {
        output: Option<String>,
    },
    /// The shell's own gradient.
    Generated {
        output: Option<String>,
    },
    Span(bool),
    Show,
    /// Back to what `[wallpaper]` of shell.toml says.
    Reset,
}

/// What `msg look` asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookOrder {
    Status,
    List,
    Apply(String),
    Revert,
    /// `look style`: the style the shell look applied gave (null: none);
    /// `look style set JSON`: the look gives it (its own processes only).
    Style(Option<String>),
}

/// A parsed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// `look status|apply ID|revert|list`: the look (docs/looks.md).
    Look(LookOrder),
    /// Lines to say to the target's scenes.
    Say(Target, Vec<String>),
    /// Lines that open what a person summons (the launcher, the session
    /// menu, the clipboard history, the notification centre): said after
    /// `text out.current NAME`, the output they are on now (the pointer's,
    /// else the focused one, else the primary one).
    Summon(Target, Vec<String>),
    Status,
    /// `memory [trim]`: malloc's counts of the supervisor's own (after
    /// giving its free pages back, with `trim`).
    Memory(bool),
    Wallpaper(Wallpaper),
    Screenshot(ShotMode),
    /// Lock at once; any other action opens the menu on it, which asks first.
    Session(Power),
    /// `session ACTION now`: at once, asked already by whoever asks.
    SessionNow(Power),
    /// The lock says the session is locked (`session locked`).
    SessionLocked,
    /// The lock says the session was unlocked (`session unlocked`).
    SessionUnlocked,
    ClipboardClear,
    /// `files status`: the launcher's index of files, as JSON.
    FilesStatus,
    /// `files rebuild`: the index made again from the disk.
    FilesRebuild,
    /// `victi-settings`, on a page if one is named.
    Settings(Option<String>),
    Dock(DockOrder),
    /// `night-light on|off|toggle|status`.
    NightLight(crate::wl::gamma::Order),
    /// `updates status|check|later|run`.
    Updates(UpdatesOrder),
    Widgets(WidgetsOrder),
}

/// What `victi-shell msg updates …` asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatesOrder {
    Status,
    Check,
    Later,
    Run,
}

/// What `victi-shell msg widgets …` asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetsOrder {
    /// The edit mode: on, off, or the other way (`None`).
    Edit(Option<bool>),
    /// A new widget of a type, on an output (else the one the pointer is on).
    Add(String, Option<String>),
    Remove(String),
    Move(String, i64, i64),
    /// The next size, or the one named.
    Size(String, Option<String>),
    Set(String, String, String),
    List,
    Enabled(bool),
}

/// What `victi-shell msg dock …` asks besides events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockOrder {
    /// `dock pin ID [PLACE]`, `dock unpin ID`, `dock move ID PLACE`.
    Pin(crate::dock::Pin),
    /// `dock autostart ID [on|off]`: started with the session, or not
    /// (without on or off: says which).
    Autostart(String, Option<bool>),
    /// `dock quit APP_ID [DESKTOP_ID]`: close its windows, then end it.
    Quit(String, Option<String>),
}

/// The lines that open a one-monitor scene on a given output (a bar's press,
/// `msg launcher open OUTPUT`): `text out.here NAME` and the event's `_here`
/// form, which the scene opens there instead of where the person is.
/// Without an output (a bar with no window manager), the event itself.
pub fn here_lines(output: Option<&str>, event: &str) -> Vec<String> {
    match output {
        Some(o) => vec![
            format!("text out.here {}", crate::say::one_line(o)),
            format!("emit {event}_here"),
        ],
        None => vec![format!("emit {event}")],
    }
}

fn event_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Reads the words of an order.
pub fn parse(words: &[&str]) -> Result<Order, String> {
    let say = |t: Target, l: &str| Ok(Order::Say(t, vec![l.to_owned()]));
    let summon = |t: Target, l: &str| Ok(Order::Summon(t, vec![l.to_owned()]));
    match words {
        ["status"] => Ok(Order::Status),
        ["memory"] => Ok(Order::Memory(false)),
        ["look"] | ["look", "status"] => Ok(Order::Look(LookOrder::Status)),
        ["look", "list"] => Ok(Order::Look(LookOrder::List)),
        ["look", "revert"] => Ok(Order::Look(LookOrder::Revert)),
        ["look", "apply", id] => Ok(Order::Look(LookOrder::Apply((*id).to_owned()))),
        ["look", "style"] => Ok(Order::Look(LookOrder::Style(None))),
        ["look", "style", "set", json] => Ok(Order::Look(LookOrder::Style(Some((*json).to_owned())))),
        ["look", ..] => Err("look: status, list, revert, apply ID, style or style set JSON".into()),
        ["memory", "trim"] => Ok(Order::Memory(true)),
        ["launcher", e @ ("toggle" | "open")] => summon(Target::Launcher, &format!("emit {e}")),
        ["launcher", "close"] => say(Target::Launcher, "emit close"),
        ["launcher", e @ ("toggle" | "open"), output] => Ok(Order::Say(Target::Launcher, here_lines(Some(output), e))),
        ["bar", "focus"] => say(Target::FocusedBar, "emit kb_enter"),
        ["bar", "capture", "on"] => say(Target::Bars, "fact capture.active true"),
        ["bar", "capture", "off"] => say(Target::Bars, "fact capture.active false"),
        ["notifications", "dnd"] | ["notifications", "dnd", "toggle"] => say(Target::Notifications, "emit dnd_toggle"),
        ["notifications", "dnd", "on"] => say(Target::Notifications, "emit dnd_set 1"),
        ["notifications", "dnd", "off"] => say(Target::Notifications, "emit dnd_set 0"),
        ["notifications", "centre" | "center"] => summon(Target::Notifications, "emit centre_toggle"),
        ["notifications", "clear"] => say(Target::Notifications, "emit clear_all"),
        ["wallpaper"] | ["wallpaper", "show" | "status"] => Ok(Order::Wallpaper(Wallpaper::Show)),
        ["wallpaper", "set", path, rest @ ..] if rest.len() <= 2 => {
            let (mut fit, mut output) = (None, None);
            for w in rest {
                // What the wallpaper portal says the picture is for. The
                // desktop's wallpaper is the only one there is.
                if matches!(*w, "background" | "both") {
                    continue;
                }
                if *w == "lockscreen" {
                    return Err("the lock screen has no wallpaper of its own".to_owned());
                }
                if crate::picture::Fit::parse(w).is_some() && fit.is_none() {
                    fit = Some((*w).to_owned());
                } else if output.is_none() {
                    output = Some((*w).to_owned());
                } else {
                    return Err(format!("cannot read '{}'", words.join(" ")));
                }
            }
            Ok(Order::Wallpaper(Wallpaper::Picture {
                path: (*path).to_owned(),
                fit,
                output,
            }))
        }
        ["wallpaper", "color" | "colour", hex, rest @ ..] if rest.len() <= 1 => {
            if crate::picture::parse_hex(hex).is_none() {
                return Err(format!("'{hex}' is not a colour: #RRGGBB"));
            }
            Ok(Order::Wallpaper(Wallpaper::Color {
                hex: (*hex).to_owned(),
                output: rest.first().map(|s| (*s).to_owned()),
            }))
        }
        ["wallpaper", "default", rest @ ..] if rest.len() <= 1 => Ok(Order::Wallpaper(Wallpaper::Default {
            output: rest.first().map(|s| (*s).to_owned()),
        })),
        ["wallpaper", "generated", rest @ ..] if rest.len() <= 1 => Ok(Order::Wallpaper(Wallpaper::Generated {
            output: rest.first().map(|s| (*s).to_owned()),
        })),
        ["wallpaper", "reset"] => Ok(Order::Wallpaper(Wallpaper::Reset)),
        ["wallpaper", "span", v @ ("on" | "off")] => Ok(Order::Wallpaper(Wallpaper::Span(*v == "on"))),
        ["osd", "volume", "up"] => say(Target::Osd, "emit vol_up"),
        ["osd", "volume", "down"] => say(Target::Osd, "emit vol_down"),
        ["osd", "volume", "mute"] => say(Target::Osd, "emit vol_mute"),
        ["osd", "mic" | "microphone", "mute"] => say(Target::Osd, "emit mic_mute"),
        ["osd", "brightness", "up"] => say(Target::Osd, "emit bright_up"),
        ["osd", "brightness", "down"] => say(Target::Osd, "emit bright_down"),
        ["osd", "layout", name @ ..] if !name.is_empty() => Ok(Order::Say(
            Target::Osd,
            vec![
                format!("text osd.layout {}", crate::say::one_line(&name.join(" "))),
                "emit show_layout".into(),
            ],
        )),
        ["osd", key @ ("caps" | "num"), v @ ("on" | "off")] => Ok(Order::Say(
            Target::Osd,
            vec![format!("fact osd.{key} {}", *v == "on"), format!("emit show_{key}")],
        )),
        ["session"] | ["session", "toggle"] => summon(Target::SessionMenu, "emit toggle"),
        ["session", "open"] => summon(Target::SessionMenu, "emit open"),
        ["session", "close"] => say(Target::SessionMenu, "emit close"),
        ["session", "locked"] => Ok(Order::SessionLocked),
        ["session", "unlocked"] => Ok(Order::SessionUnlocked),
        ["session", action] if Power::parse(action).is_some() => {
            Ok(Order::Session(Power::parse(action).expect("checked")))
        }
        ["session", action, "now"] if Power::parse(action).is_some() => {
            Ok(Order::SessionNow(Power::parse(action).expect("checked")))
        }
        ["screenshot"] => Ok(Order::Screenshot(ShotMode::Region)),
        ["screenshot", "region" | "area"] => Ok(Order::Screenshot(ShotMode::Region)),
        ["screenshot", "window"] => Ok(Order::Screenshot(ShotMode::Window)),
        ["screenshot", "output" | "screen" | "display"] => Ok(Order::Screenshot(ShotMode::Output)),
        ["clipboard"] | ["clipboard", "toggle"] => summon(Target::Clipboard, "emit toggle"),
        ["clipboard", "open"] => summon(Target::Clipboard, "emit open"),
        ["clipboard", "close"] => say(Target::Clipboard, "emit close"),
        ["clipboard", "clear"] => Ok(Order::ClipboardClear),
        ["files"] | ["files", "status"] => Ok(Order::FilesStatus),
        ["files", "rebuild"] => Ok(Order::FilesRebuild),
        ["player"] | ["player", "toggle"] => summon(Target::Player, "emit toggle"),
        ["player", "open"] => summon(Target::Player, "emit open"),
        ["player", "close"] => say(Target::Player, "emit close"),
        ["player", e @ ("toggle" | "open"), output] => Ok(Order::Say(Target::Player, here_lines(Some(output), e))),
        ["dock", "focus"] => say(Target::FocusedDock, "emit kb_enter"),
        ["dock", "pin", id] => Ok(Order::Dock(DockOrder::Pin(crate::dock::Pin::Add(
            (*id).to_owned(),
            None,
        )))),
        ["dock", "pin", id, at] => Ok(Order::Dock(DockOrder::Pin(crate::dock::Pin::Add(
            (*id).to_owned(),
            Some(
                at.parse()
                    .map_err(|_| format!("'{at}' is not a place (0 is the first)"))?,
            ),
        )))),
        ["dock", "unpin", id] => Ok(Order::Dock(DockOrder::Pin(crate::dock::Pin::Remove((*id).to_owned())))),
        ["dock", "move", id, at] => Ok(Order::Dock(DockOrder::Pin(crate::dock::Pin::Move(
            (*id).to_owned(),
            at.parse()
                .map_err(|_| format!("'{at}' is not a place (0 is the first)"))?,
        )))),
        ["dock", "autostart", id] => Ok(Order::Dock(DockOrder::Autostart((*id).to_owned(), None))),
        ["dock", "autostart", id, v @ ("on" | "off")] => {
            Ok(Order::Dock(DockOrder::Autostart((*id).to_owned(), Some(*v == "on"))))
        }
        ["dock", "quit", app] => Ok(Order::Dock(DockOrder::Quit((*app).to_owned(), None))),
        ["dock", "quit", app, desktop] => Ok(Order::Dock(DockOrder::Quit(
            (*app).to_owned(),
            Some((*desktop).to_owned()),
        ))),
        ["night-light" | "nightlight" | "night_light", rest @ ..] => {
            use crate::wl::gamma::Order as N;
            Ok(Order::NightLight(match rest {
                [] | ["status"] => N::Status,
                ["on"] => N::On,
                ["off"] => N::Off,
                ["toggle"] => N::Toggle,
                _ => return Err("night-light takes on, off, toggle or status".to_owned()),
            }))
        }
        ["updates", rest @ ..] => Ok(Order::Updates(match rest {
            [] | ["status"] => UpdatesOrder::Status,
            ["check"] => UpdatesOrder::Check,
            ["later"] => UpdatesOrder::Later,
            ["run"] => UpdatesOrder::Run,
            _ => return Err("updates takes status, check, later or run".to_owned()),
        })),
        ["widgets"] | ["widgets", "toggle"] => Ok(Order::Widgets(WidgetsOrder::Edit(None))),
        ["widgets", "edit"] => Ok(Order::Widgets(WidgetsOrder::Edit(Some(true)))),
        ["widgets", "done"] => Ok(Order::Widgets(WidgetsOrder::Edit(Some(false)))),
        ["widgets", "add", kind, rest @ ..] if rest.len() <= 1 => Ok(Order::Widgets(WidgetsOrder::Add(
            (*kind).to_owned(),
            rest.first().map(|o| (*o).to_owned()),
        ))),
        ["widgets", "remove", id] => Ok(Order::Widgets(WidgetsOrder::Remove((*id).to_owned()))),
        ["widgets", "move", id, x, y] => {
            let n = |v: &str| v.parse::<i64>().map_err(|_| format!("'{v}' is not a place in pixels"));
            Ok(Order::Widgets(WidgetsOrder::Move((*id).to_owned(), n(x)?, n(y)?)))
        }
        ["widgets", "size", id, rest @ ..] if rest.len() <= 1 => Ok(Order::Widgets(WidgetsOrder::Size(
            (*id).to_owned(),
            rest.first().map(|s| (*s).to_owned()),
        ))),
        ["widgets", "set", id, key, value @ ..] if !value.is_empty() => Ok(Order::Widgets(WidgetsOrder::Set(
            (*id).to_owned(),
            (*key).to_owned(),
            value.join(" "),
        ))),
        ["widgets", "list"] => Ok(Order::Widgets(WidgetsOrder::List)),
        ["widgets", v @ ("on" | "off")] => Ok(Order::Widgets(WidgetsOrder::Enabled(*v == "on"))),
        ["settings"] => Ok(Order::Settings(None)),
        ["settings", page] if !page.is_empty() => Ok(Order::Settings(Some((*page).to_owned()))),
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
                "dock" => Target::Docks,
                "osd" => Target::Osd,
                "session" => Target::SessionMenu,
                "screenshot" => Target::Screenshot,
                "clipboard" => Target::Clipboard,
                "player" => Target::Player,
                other => Target::Named(other.to_owned()),
            };
            Ok(Order::Say(target, vec![format!("emit {event}{value}")]))
        }
        [] => Err("say what: victi-shell msg COMPONENT EVENT [VALUE] (see victi-shell --help)".to_owned()),
        _ => Err(format!("cannot read '{}'", words.join(" "))),
    }
}

/// A word as the socket takes it: in double quotes if it has a space, a
/// quote or a backslash.
pub fn quote(w: &str) -> String {
    if !w.is_empty() && !w.contains(|c: char| c.is_whitespace() || c == '"' || c == '\\') {
        return w.to_owned();
    }
    let mut q = String::from("\"");
    for c in w.chars() {
        if c == '"' || c == '\\' {
            q.push('\\');
        }
        q.push(c);
    }
    q.push('"');
    q
}

/// The words of a line, as [`quote`] wrote them.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut in_word, mut quoted) = (false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            '\\' if quoted => match chars.next() {
                Some(n) => word.push(n),
                None => return Err("a line that ends in a backslash".into()),
            },
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quoted {
        return Err("a quote that is not closed".into());
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// Where the supervisor of this session listens: `$VICTI_SHELL_SOCKET`, else
/// in the runtime directory, and only if that is the user's alone. Never in
/// a shared `/tmp`, where another user could have bound the name first
/// (security review).
pub fn socket_path() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("VICTI_SHELL_SOCKET").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    let run = crate::rundir::runtime_dir().map_err(|why| format!("no socket for victi-shell: {why}"))?;
    Ok(run.join(format!("victi-shell-{}.sock", crate::display::socket_display())))
}

thread_local! {
    /// The `VICTI_LOOK_TOKEN` of the process that sent the order being
    /// answered on this thread (a look's own processes carry it), if any.
    static CALLER_TOKEN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The look token of the process whose order is being answered (see
/// [`CALLER_TOKEN`]): who asks for a change of the settings.
pub fn caller_token() -> Option<String> {
    CALLER_TOKEN.with(|t| t.borrow().clone())
}

/// The process at the other end of a connection, by the kernel's word
/// (`SO_PEERCRED`), and its look token.
fn peer_token(stream: &std::os::unix::net::UnixStream) -> Option<String> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: a socket of ours and a ucred of the size given.
    let r = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &raw mut len,
        )
    };
    if r != 0 || cred.pid <= 0 {
        return None;
    }
    let env = std::fs::read(format!("/proc/{}/environ", cred.pid)).ok()?;
    env.split(|b| *b == 0)
        .find_map(|v| v.strip_prefix(b"VICTI_LOOK_TOKEN="))
        .map(|t| String::from_utf8_lossy(t).into_owned())
}

/// Listens on the socket and answers each order with `answer`. A socket left
/// by a supervisor that is gone is replaced; one that answers is not.
pub fn listen(
    answer: impl Fn(&[&str]) -> Result<String, String> + Send + Sync + 'static,
    watch: impl Fn(&str, std::os::unix::net::UnixStream) + Send + Sync + 'static,
) -> io::Result<PathBuf> {
    let path = socket_path().map_err(io::Error::other)?;
    if crate::sockpath::connect(&path).is_ok() {
        return Err(io::Error::other(format!(
            "another victi-shell answers on {}",
            path.display()
        )));
    }
    let _ = std::fs::remove_file(&path);
    // However long the runtime directory (`sockpath`).
    let listener = crate::sockpath::bind(&path)?;
    let answer = std::sync::Arc::new(answer);
    let watch = std::sync::Arc::new(watch);
    std::thread::Builder::new().name("control".into()).spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let answer = answer.clone();
            let watch = watch.clone();
            std::thread::spawn(move || {
                let token = peer_token(&stream);
                CALLER_TOKEN.with(|t| *t.borrow_mut() = token);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let Ok(mut writer) = stream.try_clone() else { return };
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_err() {
                    return;
                }
                // `settings watch`: the connection stays open and is told
                // each change (settings.rs).
                // `plugin watch` too (plugins/mod.rs).
                if let Ok(w) = split(line.trim_end())
                    && w.len() == 2
                    && w[1] == "watch"
                    && (w[0] == "settings" || w[0] == "plugin")
                {
                    watch(&w[0], writer);
                    return;
                }
                // `plugin dev DIR` (victi-plugin run): the plugin runs for as
                // long as the connection stays open (plugins/dev.rs).
                if let Ok(w) = split(line.trim_end())
                    && w.len() == 3
                    && w[0] == "plugin"
                    && w[1] == "dev"
                {
                    watch(&format!("plugin dev {}", w[2]), writer);
                    return;
                }
                let reply = match split(line.trim_end()) {
                    Ok(owned) => {
                        let words: Vec<&str> = owned.iter().map(String::as_str).collect();
                        match answer(&words) {
                            Ok(s) if s.is_empty() => "ok".to_owned(),
                            Ok(s) => format!("ok {s}"),
                            Err(e) => format!("error {e}"),
                        }
                    }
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
    if words == ["settings", "watch"] || words == ["plugin", "watch"] {
        return watch_lines(&words[0], &mut io::stdout());
    }
    // A plugin run from its folder while this runs (victi-plugin run).
    if words.len() == 3 && words[0] == "plugin" && words[1] == "dev" {
        return stream_lines(&format!("plugin dev {}", quote(&words[2])), &mut io::stdout());
    }
    let path = socket_path()?;
    let mut stream =
        crate::sockpath::connect(&path).map_err(|e| format!("no victi-shell answers on {}: {e}", path.display()))?;
    stream
        // A screenshot of the output answers once it is saved; a look once
        // every scene of it was checked.
        .set_read_timeout(Some(Duration::from_secs(
            if words.first().is_some_and(|w| w == "look")
                || (words.first().is_some_and(|w| w == "settings") && words.get(2).is_some_and(|w| w == "look"))
            {
                180
            } else {
                20
            },
        )))
        .map_err(|e| e.to_string())?;
    let line: Vec<String> = words.iter().map(|w| quote(w)).collect();
    writeln!(stream, "{}", line.join(" ")).map_err(|e| e.to_string())?;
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

/// `victi-shell msg settings watch`: every line the supervisor sends, as it
/// comes, until it ends the connection (a look's logic reads them one by
/// one: `spawn` in a scene's Luau).
pub fn watch_lines(what: &str, out: &mut dyn Write) -> Result<String, String> {
    stream_lines(&format!("{what} watch"), out)
}

/// Sends an order whose connection stays open, and prints every line it
/// is told until the supervisor ends it.
fn stream_lines(order: &str, out: &mut dyn Write) -> Result<String, String> {
    let path = socket_path()?;
    let mut stream =
        crate::sockpath::connect(&path).map_err(|e| format!("no victi-shell answers on {}: {e}", path.display()))?;
    writeln!(stream, "{order}").map_err(|e| e.to_string())?;
    let mut lines = BufReader::new(stream).lines();
    match lines.next() {
        Some(Ok(first)) if first.starts_with("ok") => {}
        Some(Ok(first)) => return Err(first.strip_prefix("error ").unwrap_or(&first).to_owned()),
        _ => return Err("the supervisor ended the connection".into()),
    }
    for line in lines {
        let line = line.map_err(|e| e.to_string())?;
        writeln!(out, "{line}").map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(t: Target, l: &str) -> Result<Order, String> {
        Ok(Order::Say(t, vec![l.to_owned()]))
    }

    fn summon(t: Target, l: &str) -> Result<Order, String> {
        Ok(Order::Summon(t, vec![l.to_owned()]))
    }

    #[test]
    fn the_widgets_orders_are_read() {
        let p = |l: &str| parse(&l.split(' ').collect::<Vec<_>>());
        assert_eq!(p("widgets"), Ok(Order::Widgets(WidgetsOrder::Edit(None))));
        assert_eq!(p("widgets edit"), Ok(Order::Widgets(WidgetsOrder::Edit(Some(true)))));
        assert_eq!(p("widgets done"), Ok(Order::Widgets(WidgetsOrder::Edit(Some(false)))));
        assert_eq!(
            p("widgets add clock HEADLESS-2"),
            Ok(Order::Widgets(WidgetsOrder::Add(
                "clock".into(),
                Some("HEADLESS-2".into())
            )))
        );
        assert_eq!(
            p("widgets move clock-1 200 -8"),
            Ok(Order::Widgets(WidgetsOrder::Move("clock-1".into(), 200, -8)))
        );
        assert!(p("widgets move clock-1 a 8").is_err());
        assert_eq!(
            p("widgets size clock-1"),
            Ok(Order::Widgets(WidgetsOrder::Size("clock-1".into(), None)))
        );
        assert_eq!(
            p("widgets set s-1 apps foot firefox"),
            Ok(Order::Widgets(WidgetsOrder::Set(
                "s-1".into(),
                "apps".into(),
                "foot firefox".into()
            )))
        );
        assert_eq!(p("widgets off"), Ok(Order::Widgets(WidgetsOrder::Enabled(false))));
    }

    #[test]
    fn dock_orders() {
        use crate::dock::Pin;
        assert_eq!(
            parse(&["dock", "focus"]),
            Ok(Order::Say(Target::FocusedDock, vec!["emit kb_enter".into()]))
        );
        assert_eq!(
            parse(&["dock", "pin", "foot"]),
            Ok(Order::Dock(DockOrder::Pin(Pin::Add("foot".into(), None))))
        );
        assert_eq!(
            parse(&["dock", "pin", "foot", "0"]),
            Ok(Order::Dock(DockOrder::Pin(Pin::Add("foot".into(), Some(0)))))
        );
        assert!(parse(&["dock", "pin", "foot", "first"]).is_err());
        assert_eq!(
            parse(&["dock", "unpin", "foot"]),
            Ok(Order::Dock(DockOrder::Pin(Pin::Remove("foot".into()))))
        );
        assert_eq!(
            parse(&["dock", "move", "foot", "2"]),
            Ok(Order::Dock(DockOrder::Pin(Pin::Move("foot".into(), 2))))
        );
        assert_eq!(
            parse(&["dock", "autostart", "foot", "on"]),
            Ok(Order::Dock(DockOrder::Autostart("foot".into(), Some(true))))
        );
        assert_eq!(
            parse(&["dock", "autostart", "foot"]),
            Ok(Order::Dock(DockOrder::Autostart("foot".into(), None)))
        );
        assert_eq!(
            parse(&["dock", "quit", "org.telegram.desktop", "org.telegram.desktop"]),
            Ok(Order::Dock(DockOrder::Quit(
                "org.telegram.desktop".into(),
                Some("org.telegram.desktop".into())
            )))
        );
        assert_eq!(
            parse(&["dock", "kb_enter"]),
            Ok(Order::Say(Target::Docks, vec!["emit kb_enter".into()]))
        );
    }

    #[test]
    fn the_named_orders() {
        assert_eq!(parse(&["launcher", "toggle"]), summon(Target::Launcher, "emit toggle"));
        assert_eq!(parse(&["launcher", "open"]), summon(Target::Launcher, "emit open"));
        assert_eq!(parse(&["launcher", "close"]), say(Target::Launcher, "emit close"));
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
            summon(Target::Notifications, "emit centre_toggle")
        );
        assert_eq!(parse(&["status"]), Ok(Order::Status));
        assert_eq!(parse(&["memory"]), Ok(Order::Memory(false)));
        assert_eq!(parse(&["look"]), Ok(Order::Look(LookOrder::Status)));
        assert_eq!(
            parse(&["look", "apply", "victi-classic"]),
            Ok(Order::Look(LookOrder::Apply("victi-classic".into())))
        );
        assert_eq!(parse(&["look", "revert"]), Ok(Order::Look(LookOrder::Revert)));
        assert_eq!(parse(&["look", "list"]), Ok(Order::Look(LookOrder::List)));
        assert_eq!(parse(&["look", "style"]), Ok(Order::Look(LookOrder::Style(None))));
        assert_eq!(
            parse(&["look", "style", "set", "{}"]),
            Ok(Order::Look(LookOrder::Style(Some("{}".into()))))
        );
        assert!(parse(&["look", "style", "set"]).is_err());
        assert!(parse(&["look", "apply"]).is_err());
        assert_eq!(parse(&["memory", "trim"]), Ok(Order::Memory(true)));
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
    fn the_new_orders() {
        assert_eq!(
            parse(&["wallpaper", "set", "/p/a b.jpg", "contain", "DP-1"]),
            Ok(Order::Wallpaper(Wallpaper::Picture {
                path: "/p/a b.jpg".into(),
                fit: Some("contain".into()),
                output: Some("DP-1".into())
            }))
        );
        assert_eq!(
            parse(&["wallpaper", "set", "/p/a.jpg"]),
            Ok(Order::Wallpaper(Wallpaper::Picture {
                path: "/p/a.jpg".into(),
                fit: None,
                output: None
            }))
        );
        for target in ["background", "both"] {
            assert_eq!(
                parse(&["wallpaper", "set", "/p/a.jpg", target]),
                Ok(Order::Wallpaper(Wallpaper::Picture {
                    path: "/p/a.jpg".into(),
                    fit: None,
                    output: None
                }))
            );
        }
        assert!(parse(&["wallpaper", "set", "/p/a.jpg", "lockscreen"]).is_err());
        assert!(parse(&["wallpaper", "color", "nope"]).is_err());
        assert_eq!(
            parse(&["wallpaper", "color", "#102030"]),
            Ok(Order::Wallpaper(Wallpaper::Color {
                hex: "#102030".into(),
                output: None
            }))
        );
        assert_eq!(
            parse(&["wallpaper", "span", "on"]),
            Ok(Order::Wallpaper(Wallpaper::Span(true)))
        );
        assert_eq!(parse(&["wallpaper", "reset"]), Ok(Order::Wallpaper(Wallpaper::Reset)));
        assert_eq!(
            parse(&["wallpaper", "default"]),
            Ok(Order::Wallpaper(Wallpaper::Default { output: None }))
        );
        assert_eq!(
            parse(&["wallpaper", "generated", "DP-1"]),
            Ok(Order::Wallpaper(Wallpaper::Generated {
                output: Some("DP-1".into())
            }))
        );
        assert!(parse(&["wallpaper", "reset", "DP-1"]).is_err());
        assert_eq!(parse(&["osd", "volume", "up"]), say(Target::Osd, "emit vol_up"));
        assert_eq!(
            parse(&["osd", "layout", "English", "(US)"]),
            Ok(Order::Say(
                Target::Osd,
                vec!["text osd.layout English (US)".into(), "emit show_layout".into()]
            ))
        );
        assert_eq!(
            parse(&["osd", "caps", "on"]),
            Ok(Order::Say(
                Target::Osd,
                vec!["fact osd.caps true".into(), "emit show_caps".into()]
            ))
        );
        assert_eq!(parse(&["session"]), summon(Target::SessionMenu, "emit toggle"));
        assert_eq!(parse(&["session", "close"]), say(Target::SessionMenu, "emit close"));
        assert_eq!(parse(&["session", "restart"]), Ok(Order::Session(Power::Reboot)));
        assert_eq!(
            parse(&["session", "logout", "now"]),
            Ok(Order::SessionNow(Power::Logout))
        );
        assert_eq!(
            parse(&["session", "poweroff", "now"]),
            Ok(Order::SessionNow(Power::Poweroff))
        );
        assert_eq!(
            parse(&["session", "sleep", "now"]),
            Ok(Order::SessionNow(Power::Suspend))
        );
        assert!(parse(&["session", "logout", "later"]).is_err());
        assert_eq!(parse(&["session", "locked"]), Ok(Order::SessionLocked));
        assert_eq!(parse(&["session", "unlocked"]), Ok(Order::SessionUnlocked));
        assert_eq!(parse(&["screenshot"]), Ok(Order::Screenshot(ShotMode::Region)));
        assert_eq!(
            parse(&["screenshot", "output"]),
            Ok(Order::Screenshot(ShotMode::Output))
        );
        assert_eq!(parse(&["clipboard"]), summon(Target::Clipboard, "emit toggle"));
        assert_eq!(parse(&["clipboard", "open"]), summon(Target::Clipboard, "emit open"));
        assert_eq!(parse(&["clipboard", "clear"]), Ok(Order::ClipboardClear));
        assert_eq!(parse(&["files"]), Ok(Order::FilesStatus));
        assert_eq!(parse(&["files", "status"]), Ok(Order::FilesStatus));
        assert_eq!(parse(&["files", "rebuild"]), Ok(Order::FilesRebuild));
        assert_eq!(parse(&["player"]), summon(Target::Player, "emit toggle"));
        assert_eq!(parse(&["player", "toggle"]), summon(Target::Player, "emit toggle"));
        assert_eq!(parse(&["player", "open"]), summon(Target::Player, "emit open"));
        assert_eq!(parse(&["player", "close"]), say(Target::Player, "emit close"));
        assert_eq!(
            parse(&["player", "toggle", "DP-1"]),
            Ok(Order::Say(
                Target::Player,
                vec!["text out.here DP-1".into(), "emit toggle_here".into()]
            ))
        );
        assert_eq!(
            parse(&["player", "open", "HDMI-A-1"]),
            Ok(Order::Say(
                Target::Player,
                vec!["text out.here HDMI-A-1".into(), "emit open_here".into()]
            ))
        );
        assert!(parse(&["player", "close", "DP-1"]).is_err());
        assert_eq!(parse(&["player", "play_pause"]), say(Target::Player, "emit play_pause"));
        assert_eq!(parse(&["osd", "flash"]), say(Target::Osd, "emit flash"));
        assert_eq!(parse(&["settings"]), Ok(Order::Settings(None)));
        assert_eq!(
            parse(&["settings", "keyboard"]),
            Ok(Order::Settings(Some("keyboard".into())))
        );
        assert!(parse(&["settings", "a", "b"]).is_err());
        {
            use crate::wl::gamma::Order as N;
            assert_eq!(parse(&["updates"]), Ok(Order::Updates(UpdatesOrder::Status)));
            assert_eq!(parse(&["updates", "check"]), Ok(Order::Updates(UpdatesOrder::Check)));
            assert_eq!(parse(&["updates", "later"]), Ok(Order::Updates(UpdatesOrder::Later)));
            assert_eq!(parse(&["updates", "run"]), Ok(Order::Updates(UpdatesOrder::Run)));
            assert!(parse(&["updates", "install"]).is_err());
            assert_eq!(parse(&["night-light"]), Ok(Order::NightLight(N::Status)));
            assert_eq!(parse(&["night-light", "status"]), Ok(Order::NightLight(N::Status)));
            assert_eq!(parse(&["night-light", "on"]), Ok(Order::NightLight(N::On)));
            assert_eq!(parse(&["night-light", "off"]), Ok(Order::NightLight(N::Off)));
            assert_eq!(parse(&["night-light", "toggle"]), Ok(Order::NightLight(N::Toggle)));
            assert!(parse(&["night-light", "dim"]).is_err());
            assert!(parse(&["night-light", "on", "now"]).is_err());
        }
        assert_eq!(
            parse(&["launcher", "open", "HDMI-A-1"]),
            Ok(Order::Say(
                Target::Launcher,
                vec!["text out.here HDMI-A-1".into(), "emit open_here".into()]
            ))
        );
        assert_eq!(
            parse(&["launcher", "toggle", "DP-1"]),
            Ok(Order::Say(
                Target::Launcher,
                vec!["text out.here DP-1".into(), "emit toggle_here".into()]
            ))
        );
        assert!(parse(&["launcher", "close", "DP-1"]).is_err());
        // A bar with no window manager to name its output: the plain event.
        assert_eq!(here_lines(None, "toggle"), ["emit toggle"]);
        assert_eq!(
            here_lines(Some("wl output 3"), "centre_toggle"),
            ["text out.here wl output 3", "emit centre_toggle_here"]
        );
    }

    #[test]
    fn words_with_spaces_travel_quoted() {
        for w in ["plain", "two words", "a \"quote\"", "back\\slash", ""] {
            let line = format!("set {} end", quote(w));
            assert_eq!(split(&line).unwrap(), ["set", w, "end"], "{line}");
        }
        assert!(split("say \"open").is_err());
    }

    #[test]
    fn an_order_goes_round_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: only this test reads VICTI_SHELL_SOCKET.
        unsafe { std::env::set_var("VICTI_SHELL_SOCKET", dir.path().join("s.sock")) };
        listen(
            |w| {
                if w == ["ping"] {
                    Ok("pong".into())
                } else {
                    Err(format!("no {}", w.join(" ")))
                }
            },
            // `settings watch`: told two changes, then the end.
            |_, mut s| {
                let _ = writeln!(s, "ok watching");
                let _ = writeln!(s, "changed a {{}}");
                let _ = writeln!(s, "changed b {{}}");
            },
        )
        .unwrap();
        assert_eq!(send(&["ping".into()]), Ok("pong".into()));
        assert_eq!(send(&["pang".into()]), Err("no pang".into()));
        assert_eq!(send(&["two words".into()]), Err("no two words".into()));
        let mut out = Vec::new();
        assert_eq!(watch_lines("settings", &mut out), Ok(String::new()));
        assert_eq!(String::from_utf8(out).unwrap(), "changed a {}\nchanged b {}\n");
        // A second supervisor does not take the socket.
        assert!(listen(|_| Ok(String::new()), |_, _| {}).is_err());
    }
}
