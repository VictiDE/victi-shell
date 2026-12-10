//! `victi-shell`: starts the shell's scenes, keeps them running, themed and
//! told what they show, and carries out what they ask.
//!
//! One `scaena` process runs per group of scenes: a bar per output, the
//! notifications, the launcher, and the extra components of shell.toml. A
//! group that exits is started again with a back-off, and given up after
//! repeated quick failures. victi.toml and shell.toml are watched: a change
//! reaches the running scenes as facts, or starts and stops groups. The
//! window manager's state comes from metator's socket and goes to each bar;
//! what a bar asks for goes back to metator. `victi-shell msg` talks to a
//! running supervisor. SIGTERM and SIGINT stop everything and exit.

/// Every line the supervisor says on stderr goes there in one write (see
/// [`log::line`]): this takes the place of std's `eprintln!` in the whole
/// crate, which writes a line in pieces, between which a child's own output
/// on the same stderr (the session's log) could land and tear the line.
macro_rules! eprintln {
    () => {
        $crate::log::line(format_args!(""))
    };
    ($($t:tt)*) => {
        $crate::log::line(format_args!($($t)*))
    };
}

mod clipboard;
mod control;
mod copies;
mod display;
mod dock;
mod exec;
mod facts;
mod faults;
mod feed;
mod files;
mod flatpak;
mod group;
mod hold;
mod log;
mod looks;
mod lookstyle;
mod lyrics;
mod memory;
mod metator;
mod netagent;
mod nightlight;
mod notify;
mod palette;
mod picture;
mod places;
mod plan;
mod plugins;
mod policy;
mod polkit;
mod power;
// What the session publishes for the login screen and the lock: the
// greeter's file, so the writer and the readers share one format and one
// set of checks.
#[path = "../../greeter/src/published.rs"]
#[allow(dead_code)]
mod published;
mod quit;
mod rundir;
// The same file in every VictiDE part: never reformatted here (see its head).
#[rustfmt::skip]
mod sockpath;
// The same file in every VictiDE program: never reformatted here (see its head).
#[rustfmt::skip]
mod victi_version;
mod say;
mod scenefile;
mod screenshot;
mod settings;
mod shell;
mod updates;
mod wallpaper;
mod weather;
mod widgets;
mod wl;
mod x11;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use victi_config::{ConfigEvent, SharedConfig, ShellConfig};

use group::{Stop, Timing};
use shell::{Paths, Shell};

const HELP: &str = "victi-shell [options]
  Runs the VictiDE shell: the bars, the docks, the notifications, the launcher, the
  wallpapers, the on-screen display, the session menu, the screenshot tool,
  the clipboard history and the components of shell.toml, in two `scaena
  host` processes (victi-host; victi-host-private for the session menu, the
  screenshot tool and the clipboard), restarted when they fail, kept in step
  with victi.toml and shell.toml, and connected to metator.
  [shell] host = false in shell.toml runs a scaena process per scene instead;
  VICTI_SHELL_HOST=off|on overrides it.
  VICTI_SHELL_LOG=debug says the routine too (with the time of day), the
  hosts' own output, and the traces of a click on the bar.

  --scenes DIR      where the shell's scenes are (bar/bar.scn, ...). Default:
                    $VICTI_SCENES, PREFIX/share/victi/scenes next to this
                    program (PREFIX/bin/victi-shell), /usr/share/victi/scenes,
                    or the current directory
  --scaena PATH     the scaena binary. Default: scaena, found on PATH
  --config-dir DIR  where victi.toml and shell.toml are. Default: ~/.config/victi
  -h, --help        this text
  --version         the version

victi-shell terminal [--] [COMMAND...]
  Opens the default terminal, running COMMAND in it when given: the first
  terminal xdg-terminals.list names (~/.config/victi-xdg-terminals.list,
  ~/.config/xdg-terminals.list, /etc/xdg/..., as the xdg-terminal-exec
  specification reads them; Settings, Default apps, writes it), else foot,
  else another installed terminal. metator's Super+Return runs it, and the
  launcher's and the dock's entries that run in a terminal unless
  [launcher] terminal names one.

victi-shell hold [--] COMMAND...
  Runs COMMAND, then says how it ended (its exit status) and waits for a
  key: run in a terminal, the window stays open on what COMMAND said, with
  any terminal. The updates' Update… runs
  victi-shell terminal -- victi-shell hold -- sudo pacman -Syu.

victi-shell palette [--json-only] [--dark -1|0|1] [--glass] PICTURE
  A colour scheme from a picture, as Iris (iris-colors) makes it, printed as
  Iris's JSON (bg, surface, fg, dim, accent, red, green, yellow, dark): what
  a shell look that takes its colours from the wallpaper runs in place of
  Iris where Iris is not installed (src/palette.rs).

victi-shell plugin-host ID DIR | --check DIR
  A shell plugin's own process, started by the supervisor for each enabled
  plugin (victi-session's docs/plugins.md); --check compiles a plugin's
  Luau files and says the first error (victi-plugin check runs it).

victi-shell msg COMPONENT EVENT [VALUE]
  Tells the running shell something. For a key binding in metator.toml:
  spawn = [\"victi-shell\", \"msg\", \"launcher\", \"toggle\"].

  launcher toggle|open|close        the launcher, on the output the pointer is on
  launcher toggle|open OUTPUT       the launcher, on that output
  bar focus                         the keyboard to the bar (arrows, Enter, Escape)
  bar capture on|off                the capture indicator
  notifications dnd [on|off|toggle] do not disturb
  notifications centre              the notification centre
  notifications clear               dismiss every notification
  wallpaper set PATH [cover|contain|center|tile] [OUTPUT]
                                    a picture as the wallpaper (all outputs, or one)
  wallpaper color #RRGGBB [OUTPUT]  a plain colour
  wallpaper default [OUTPUT]        the picture VictiDE ships (Tide)
  wallpaper generated [OUTPUT]      the shell's own gradient
  wallpaper span on|off             one picture across every output
  wallpaper reset                   back to [wallpaper] of shell.toml
  wallpaper                         what each output shows (and where it is from)
  osd volume up|down|mute           the volume, shown (bind XF86AudioRaiseVolume…)
  osd mic mute                      the microphone
  osd brightness up|down            the backlight, where there is one
  osd layout NAME | caps on|off | num on|off   show a keyboard change
  session [toggle|open|close]       the session menu (lock, log out, sleep, restart…)
  session lock                      lock now
  session logout|suspend|hibernate|reboot|poweroff
                                    the menu, asking before it does that
  screenshot [region|window|output] pick a region or a window, or the output now;
                                    saved as [screenshot] of shell.toml says
  clipboard [toggle|open|close]     the clipboard history
  clipboard clear                   forget it
  files [status]                    the launcher's index of files, as JSON
  files rebuild                     the index made again from the disk
  player [toggle|open|close]        the full-screen player (what plays now)
  player toggle|open OUTPUT         the player, on that output
  settings [PAGE]                   victi-settings, on that page (keyboard, bar, …)
  updates [status|check|later|run] the pending updates: count them now, put them off,
                                    or open the terminal that installs them
  night-light [on|off|toggle|status]
                                    the night light now: on until the next morning
                                    of [night_light], off until the next evening
  dock focus                        the keyboard to the dock (arrows, Enter, Escape)
  dock pin|unpin ID · move ID PLACE [dock] pinned of shell.toml (ID: a desktop file id)
  dock autostart ID [on|off]        start it with the session (~/.config/autostart)
  dock quit APP_ID [DESKTOP_ID]     close its windows; once gone, end what is left
  widgets [toggle|edit|done]        the desktop widgets' edit mode, on every output
  widgets add TYPE [OUTPUT]         a widget (clock, calendar, media, system…) there
  widgets remove|size ID · move ID X Y · set ID KEY VALUE · list · on|off
                                    [[widgets.item]] of shell.toml, edited
  plugin list · status ID          the plugins installed, and how each one runs (JSON)
  plugin enable|disable|restart ID  turn one on (approved first) or off, or start it again
  plugin search WORDS · show ID     what the search providers answer, what one shows
  plugin press|scroll|menu|open|close|action|result ID …
                                    what a panel sends to a plugin
  plugin watch                      a line of JSON at every change of the plugins
  NAME EVENT [NUMBER]               emit EVENT to that group's scenes
  look [status]                     the look in use, as JSON (state, previous, why)
  look apply ID · revert · list     apply a look (checked first; turned back if a part
                                    does not come up), the one before, those installed
  status                            what runs";

#[derive(Debug, PartialEq, Eq)]
struct Cli {
    /// `None`: found by `default_scenes`.
    scenes: Option<PathBuf>,
    scaena: OsString,
    config_dir: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Run(Cli),
    Msg(Vec<String>),
    /// `terminal [--] [COMMAND...]`: the command (empty: none).
    Terminal(Vec<String>),
    /// `hold [--] COMMAND...`: the command, then a key.
    Hold(Vec<String>),
    /// `palette ARGS...`: Iris's command line.
    Palette(Vec<String>),
    /// `plugin-host ID DIR` or `plugin-host --check DIR`: a plugin's process.
    PluginHost(Vec<String>),
    Help,
    Version,
}

fn parse_args(args: Vec<String>) -> Result<Parsed, String> {
    if args.first().is_some_and(|a| a == "msg") {
        return Ok(Parsed::Msg(args[1..].to_vec()));
    }
    if args.first().is_some_and(|a| a == "plugin-host") {
        return Ok(Parsed::PluginHost(args[1..].to_vec()));
    }
    if args.first().is_some_and(|a| a == "palette") {
        return Ok(Parsed::Palette(args[1..].to_vec()));
    }
    if args.first().is_some_and(|a| a == "terminal" || a == "hold") {
        let rest = &args[1..];
        let command = rest.strip_prefix(&["--".to_owned()]).unwrap_or(rest).to_vec();
        return Ok(if args[0] == "hold" {
            Parsed::Hold(command)
        } else {
            Parsed::Terminal(command)
        });
    }
    let mut cli = Cli {
        scenes: None,
        scaena: OsString::from("scaena"),
        config_dir: None,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--scenes" => cli.scenes = Some(PathBuf::from(value("--scenes")?)),
            "--scaena" => cli.scaena = OsString::from(value("--scaena")?),
            "--config-dir" => cli.config_dir = Some(PathBuf::from(value("--config-dir")?)),
            "-h" | "--help" => return Ok(Parsed::Help),
            "--version" => return Ok(Parsed::Version),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Parsed::Run(cli))
}

/// Where the scenes may be, in order: `$VICTI_SCENES` (as the session
/// launcher names them), the install layout next to this program
/// (`PREFIX/bin/victi-shell` → `PREFIX/share/victi/scenes`), the system
/// one, the current directory (a checkout).
fn scene_dirs(env: Option<OsString>, exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = env.filter(|d| !d.is_empty()) {
        out.push(PathBuf::from(dir));
    }
    if let Some(prefix) = exe.as_deref().and_then(|e| e.parent()).and_then(|bin| bin.parent()) {
        out.push(prefix.join("share/victi/scenes"));
    }
    out.push(PathBuf::from("/usr/share/victi/scenes"));
    out.push(PathBuf::from("."));
    out
}

fn default_scenes() -> PathBuf {
    let exe = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    scene_dirs(std::env::var_os("VICTI_SCENES"), exe)
        .into_iter()
        .find(|d| d.join("bar/bar.scn").is_file())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Watches one settings file and hands each good value to `apply`.
fn watch_settings<T: victi_config::ConfigFile>(
    dir: Option<&std::path::Path>,
    apply: impl Fn(T) + Send + 'static,
) -> Option<victi_config::WatchHandle> {
    let name = T::FILE_NAME;
    let Some(dir) = dir else {
        eprintln!("victi-shell: no settings directory: {name} has its defaults");
        return None;
    };
    match victi_config::watch_channel::<T>(dir) {
        Ok((handle, rx)) => {
            let take = move |event: ConfigEvent<T>| match event {
                ConfigEvent::Updated(value) => apply(value),
                ConfigEvent::Failed(e) => eprintln!("victi-shell: {e}; keeping the last good values"),
            };
            // The first event comes at once: scenes should start with real values.
            if let Ok(first) = rx.recv_timeout(Duration::from_secs(2)) {
                take(first);
            }
            std::thread::spawn(move || {
                while let Ok(event) = rx.recv() {
                    take(event);
                }
            });
            Some(handle)
        }
        Err(e) => {
            eprintln!("victi-shell: cannot watch {name}: {e}");
            None
        }
    }
}

fn run(cli: Cli) -> ExitCode {
    // Before any thread: malloc's arenas and thresholds bounded, so what a
    // large output's wallpaper took goes back (found in a soak run; memory.rs).
    memory::bound();
    // Programs installed with Flatpak or Snap are in the docks and the
    // launcher (scaena's `apps`, its icons, the dock's own look-ups) even
    // when the session was not started from a login shell that named their
    // folders, as in Settings; the hosts and what they start inherit it.
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(dirs) = dock::data_dirs_with_exports(
        std::env::var("XDG_DATA_DIRS").ok().as_deref(),
        home.as_deref(),
        &|p: &Path| p.is_dir(),
    ) {
        // SAFETY: nothing else runs yet (no thread has been started), so
        // nothing reads the environment meanwhile.
        unsafe { std::env::set_var("XDG_DATA_DIRS", &dirs) };
    }
    let scenes = cli.scenes.clone().unwrap_or_else(default_scenes);
    if !scenes.join("bar/bar.scn").is_file() {
        eprintln!("victi-shell: no scenes at {} (see --scenes)", scenes.display());
        return ExitCode::from(2);
    }
    let scenes = std::fs::canonicalize(&scenes).unwrap_or(scenes);
    // The supervisor's own folder (scene files, freeze frames of the
    // screen): the user's alone, never a name in a shared /tmp.
    let own = match rundir::own_dir(&format!("victi-shell-{}", std::process::id()), "victi-shell") {
        Ok((own, None)) => own,
        Ok((own, Some(why))) => {
            eprintln!("victi-shell: {why}; keeping its files in {}", own.display());
            own
        }
        Err(e) => {
            eprintln!("victi-shell: cannot make a folder of its own: {e}");
            return ExitCode::FAILURE;
        }
    };

    // What supervisors that were killed left: of this session's, every
    // process still leaving is stopped and waited for before anything of
    // this one starts (their names and sockets are free then, found in a soak
    // run); then their folders go. The record of this one's own children
    // starts here.
    let display = display::socket_display();
    rundir::OWN.keep(&own, &display);
    let left = rundir::take_over("victi-shell", &display, Duration::from_secs(2));
    for (pid, exe, killed) in &left.stopped {
        eprintln!(
            "victi-shell: stopped {exe} (pid {pid}), left by a supervisor that is gone{}",
            if *killed { ", with SIGKILL" } else { "" }
        );
    }
    for gone in &left.removed {
        eprintln!(
            "victi-shell: removed {}, left by a supervisor that is gone",
            gone.display()
        );
    }

    let stop = Arc::new(Stop::default());
    let mut signals =
        match signal_hook::iterator::Signals::new([signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT]) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("victi-shell: cannot listen for signals: {e}");
                return ExitCode::FAILURE;
            }
        };
    let shell = Shell::new(
        Paths {
            scenes,
            scaena: cli.scaena.clone(),
            own: own.clone(),
            config_dir: cli.config_dir.clone().or_else(victi_config::config_dir),
        },
        stop.clone(),
        Arc::new(say::SocketSay),
        Timing::default(),
    );
    {
        let shell = shell.clone();
        std::thread::spawn(move || {
            if let Some(signal) = signals.forever().next() {
                eprintln!("victi-shell: signal {signal}, stopping");
                shell.stop.trigger();
                shell.wake();
            }
        });
    }

    // The settings, now and whenever they change.
    let dir = cli.config_dir.clone().or_else(victi_config::config_dir);
    let _appearance = {
        let shell = shell.clone();
        watch_settings::<SharedConfig>(dir.as_deref(), move |c| {
            shell.set_appearance(c.appearance.clone());
            shell.set_shared(c);
        })
    };
    let _shell_toml = {
        let shell = shell.clone();
        watch_settings::<ShellConfig>(dir.as_deref(), move |c| shell.set_shell_config(c))
    };
    shell.set_shell_config(shell_config_now(dir.as_deref()));
    // The outputs (for the wallpaper) and the clipboard's history.
    shell.start_wayland();
    // A shell started again while the session is locked keeps its polkit dialog hidden.
    shell.learn_lock();
    // nm-applet or blueman-applet, if they run, keep the network dialog's roles.
    shell.watch_agents();
    // The pending updates, when [updates] check is on.
    shell.start_updates();

    // metator.
    {
        let shell = shell.clone();
        std::thread::Builder::new()
            .name("metator".into())
            .spawn(move || {
                let keep = || !shell.stop.is_set();
                let wait = |d| shell.stop.wait(d);
                // metator (back): the plugins' shortcuts go to it again.
                let was = std::cell::Cell::new(false);
                metator::run_client(
                    &keep,
                    &wait,
                    &|state| {
                        if state.is_some() && !was.get() {
                            shell.plugins.metator_back();
                        }
                        // A mode does not outlive metator.
                        if state.is_none() || !was.get() {
                            shell.plugins.mode_metator_gone();
                        }
                        was.set(state.is_some());
                        shell.set_wm(state);
                    },
                    &|v| {
                        if v["event"] == "plugin-keys-panic" {
                            shell.plugin_keys_panic();
                        } else if v["event"] == "plugin-key" {
                            let (plugin, action) =
                                (v["plugin"].as_str().unwrap_or(""), v["action"].as_str().unwrap_or(""));
                            if let Err(e) = shell.plugins.shortcut_pressed(plugin, action) {
                                eprintln!("victi-shell: plugin shortcut: {e}");
                            }
                        } else {
                            shell.plugins.mode_event(v);
                        }
                    },
                );
            })
            .expect("a thread");
    }

    // `victi-shell msg`.
    let control = {
        let shell = shell.clone();
        let listener = shell.clone();
        match control::listen(
            move |words| shell.answer(words),
            move |what, stream| {
                if what == "plugin" {
                    listener.plugins.listen(stream);
                } else if let Some(dir) = what.strip_prefix("plugin dev ") {
                    listener.plugins.dev(dir, stream);
                } else {
                    listener.settings_listen(stream);
                }
            },
        ) {
            Ok(path) => Some(path),
            Err(e) => {
                eprintln!("victi-shell: {e}");
                let _ = std::fs::remove_dir_all(&own);
                return ExitCode::FAILURE;
            }
        }
    };

    // Give metator a moment to name the outputs, so the bars start where they belong.
    let begun = Instant::now();
    while !shell.wm_known() && begun.elapsed() < Duration::from_millis(1500) && !stop.is_set() {
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut failed = false;
    loop {
        // Taken before looking: a wake-up while it looks is not missed.
        let seen = shell.wakes();
        shell.reconcile();
        shell.learn_output_from_bar();
        shell.watch_look();
        if !shell.any_alive() {
            eprintln!("victi-shell: every group has been given up");
            failed = true;
            break;
        }
        // Woken by what changes the plan (settings, outputs, a group that
        // ended); without a window manager the bar is asked for its output
        // every half second until it says.
        let next = if shell.learning_output() {
            Duration::from_millis(500)
        } else if shell.notes_waiting() || shell.look_trial_on() {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(60)
        };
        if shell.sleep(seen, next) {
            break;
        }
    }
    stop.trigger();
    shell.stop_all();
    if let Some(path) = control {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_dir_all(&own);
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

/// shell.toml as it is now (the watcher's first value comes the same way;
/// this covers a directory that cannot be watched).
fn shell_config_now(dir: Option<&std::path::Path>) -> ShellConfig {
    dir.and_then(|d| victi_config::load_dir::<ShellConfig>(d).ok())
        .unwrap_or_default()
}

/// A picture's path is the caller's: made whole here, where the caller's
/// directory is known (`victi-shell msg wallpaper set ./a.jpg`).
fn absolute_paths(mut words: Vec<String>) -> Vec<String> {
    if words.len() >= 3 && words[0] == "wallpaper" && words[1] == "set" {
        let p = PathBuf::from(&words[2]);
        let p = match words[2].strip_prefix("~/") {
            Some(rest) => std::env::var_os("HOME").map_or(p.clone(), |h| PathBuf::from(h).join(rest)),
            None => p,
        };
        let full = if p.is_absolute() {
            p
        } else {
            std::env::current_dir().map_or(p.clone(), |d| d.join(p))
        };
        words[2] = full.display().to_string();
    }
    words
}

/// `victi-shell terminal`: becomes the default terminal (the process is
/// replaced, so the activation token metator or scaena gave it, and its
/// session, are the terminal's).
fn terminal(command: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt;
    use victi_config::xdg::{Applications, Dirs, Locale, terminals};
    let dirs = Dirs::from_env();
    let apps = Applications::load(&dirs, &Locale::from_env());
    let Some(t) = terminals::resolve(&dirs, &apps) else {
        eprintln!(
            "victi-shell: no terminal is installed (no desktop entry in the TerminalEmulator category); choose one in Settings, Default apps, or name one in xdg-terminals.list"
        );
        return ExitCode::FAILURE;
    };
    let words = t.command(command);
    let err = std::process::Command::new(&words[0]).args(&words[1..]).exec();
    eprintln!("victi-shell: cannot run the terminal {} ({}): {err}", t.id, words[0]);
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1).collect()) {
        Ok(Parsed::Run(cli)) => run(cli),
        Ok(Parsed::Msg(words)) => match control::send(&absolute_paths(words)) {
            Ok(reply) => {
                if !reply.is_empty() {
                    println!("{reply}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("victi-shell: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(Parsed::Terminal(command)) => terminal(&command),
        Ok(Parsed::Hold(command)) => hold::hold(&command),
        Ok(Parsed::PluginHost(args)) => ExitCode::from(plugins::host::main(&args) as u8),
        Ok(Parsed::Palette(args)) => match palette::command(&args) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("victi-shell palette: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(Parsed::Help) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Parsed::Version) => {
            println!("{}", victi_version::line("victi-shell"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("victi-shell: {e}\n{HELP}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments_are_read() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--scenes", "/s", "--scaena", "/bin/sc", "--config-dir", "/c"]))
        else {
            panic!("did not parse");
        };
        assert_eq!(
            cli,
            Cli {
                scenes: Some("/s".into()),
                scaena: "/bin/sc".into(),
                config_dir: Some("/c".into())
            }
        );
    }

    #[test]
    fn defaults_apply() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&[])) else {
            panic!("did not parse")
        };
        assert_eq!(
            cli,
            Cli {
                scenes: None,
                scaena: "scaena".into(),
                config_dir: None
            }
        );
    }

    #[test]
    fn scenes_are_looked_for_where_the_session_installs_them() {
        let d = scene_dirs(Some("/s".into()), Some(PathBuf::from("/opt/victi/bin/victi-shell")));
        assert_eq!(
            d,
            [
                PathBuf::from("/s"),
                "/opt/victi/share/victi/scenes".into(),
                "/usr/share/victi/scenes".into(),
                ".".into()
            ]
        );
        assert_eq!(scene_dirs(None, None)[0], PathBuf::from("/usr/share/victi/scenes"));
    }

    #[test]
    fn bad_arguments_are_refused() {
        assert!(parse_args(args(&["--scenes"])).is_err());
        assert!(parse_args(args(&["--nope"])).is_err());
        assert!(matches!(parse_args(args(&["--help"])), Ok(Parsed::Help)));
    }

    #[test]
    fn terminal_takes_the_command_after_it() {
        assert_eq!(parse_args(args(&["terminal"])), Ok(Parsed::Terminal(vec![])));
        assert_eq!(
            parse_args(args(&["terminal", "--", "btop", "-x"])),
            Ok(Parsed::Terminal(args(&["btop", "-x"])))
        );
        assert_eq!(
            parse_args(args(&["terminal", "htop"])),
            Ok(Parsed::Terminal(args(&["htop"])))
        );
        assert_eq!(
            parse_args(args(&["hold", "--", "sudo", "pacman", "-Syu"])),
            Ok(Parsed::Hold(args(&["sudo", "pacman", "-Syu"])))
        );
    }

    #[test]
    fn msg_takes_the_rest_as_words() {
        assert_eq!(
            parse_args(args(&["msg", "launcher", "toggle"])),
            Ok(Parsed::Msg(args(&["launcher", "toggle"])))
        );
    }

    #[test]
    fn the_example_shell_toml_is_valid_and_shows_every_module() {
        use victi_config::{BarModule, ShellConfig};
        let source = include_str!("../../examples/shell.toml");
        let config: ShellConfig =
            victi_config::load_str(std::path::Path::new("shell.toml"), source).expect("examples/shell.toml loads");
        let mut shown: Vec<String> = [
            &config.bar.modules_left,
            &config.bar.modules_center,
            &config.bar.modules_right,
        ]
        .into_iter()
        .flatten()
        .map(|m| m.to_string())
        .collect();
        shown.sort();
        let mut all: Vec<String> = BarModule::ALL.iter().map(|m| m.to_string()).collect();
        all.sort();
        assert_eq!(shown, all, "every module once");
        // The bar is told to put each of them somewhere.
        let lines = crate::facts::bar_lines(&config.bar, 40, true);
        for m in BarModule::ALL {
            assert!(
                !lines.contains(&format!("fact place.{} off", m.name())),
                "{} is off in the example",
                m.name()
            );
        }
        assert_eq!((config.lock.idle_after, config.lock.lock_before_sleep), (300, true));
    }

    #[test]
    fn the_example_shell_toml_shows_the_shells_own_values_for_every_feature() {
        use victi_config::ShellConfig;
        let source = include_str!("../../examples/shell.toml");
        let config: ShellConfig =
            victi_config::load_str(std::path::Path::new("shell.toml"), source).expect("examples/shell.toml loads");
        // Every table is there with the values the shell has without a file.
        let own = ShellConfig::default();
        assert_eq!(config.wallpaper, own.wallpaper);
        assert_eq!(config.osd, own.osd);
        assert_eq!(config.session, own.session);
        assert_eq!(config.screenshot, own.screenshot);
        assert_eq!(config.clipboard, own.clipboard);
        assert_eq!(config.player, own.player);
        assert_eq!(config.night_light, own.night_light);
        assert_eq!(config.shell, own.shell);
        assert_eq!(config.polkit, own.polkit);
        assert_eq!(config.network, own.network);
        assert_eq!(config.bluetooth, own.bluetooth);
        assert_eq!(config.updates, own.updates);
        for table in [
            "[wallpaper]",
            "[osd]",
            "[session]",
            "[screenshot]",
            "[clipboard]",
            "[player]",
            "[night_light]",
            "[shell]",
            "[polkit]",
            "[network]",
            "[bluetooth]",
            "[updates]",
        ] {
            assert!(source.contains(&format!("\n{table}\n")), "{table}");
        }
        // What the scenes have of themselves is what the settings default to.
        assert_eq!(
            crate::scenefile::Tuning {
                osd_step: own.osd.step,
                countdown: own.session.countdown,
                player_bands: own.player.bands,
                player_spectrum: own.player.spectrum,
            },
            crate::scenefile::Tuning::SCENES
        );
    }
}
