//! `victi-shell`: starts the shell's scenes, keeps them running and keeps
//! them themed.
//!
//! One `scaena` process runs per group of scenes (milestone 1: the bar). A
//! group that exits is started again with a back-off, and given up after
//! repeated quick failures. The values of `victi.toml` are pushed into every
//! running scene as facts, with `scaena --say`, and again whenever the file
//! changes. SIGTERM and SIGINT stop the children and exit.

mod facts;
mod group;
mod policy;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use victi_config::{ConfigEvent, SharedConfig};

use group::{GroupSpec, Outcome, Say, ScaenaSay, Stop, Theme, Timing};

const HELP: &str = "victi-shell [options]
  Runs the VictiDE shell: one scaena process per group of scenes, restarted
  when it exits, and kept in step with victi.toml.

  --scenes DIR      where the shell's scenes are (bar/bar.scn, ...). Default: .
  --scaena PATH     the scaena binary. Default: scaena, found on PATH
  --config-dir DIR  where victi.toml is. Default: ~/.config/victi
  -h, --help        this text
  --version         the version";

#[derive(Debug, PartialEq, Eq)]
struct Cli {
    scenes: PathBuf,
    scaena: OsString,
    config_dir: Option<PathBuf>,
}

enum Parsed {
    Run(Cli),
    Help,
    Version,
}

fn parse_args(args: Vec<String>) -> Result<Parsed, String> {
    let mut cli = Cli { scenes: PathBuf::from("."), scaena: OsString::from("scaena"), config_dir: None };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--scenes" => cli.scenes = PathBuf::from(value("--scenes")?),
            "--scaena" => cli.scaena = OsString::from(value("--scaena")?),
            "--config-dir" => cli.config_dir = Some(PathBuf::from(value("--config-dir")?)),
            "-h" | "--help" => return Ok(Parsed::Help),
            "--version" => return Ok(Parsed::Version),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Parsed::Run(cli))
}

/// The groups of scenes to run: one scaena process each.
fn groups(scenes: &Path, scaena: &OsString) -> Vec<GroupSpec> {
    let group = |name: &str, scene: &str| GroupSpec {
        name: name.to_owned(),
        program: scaena.clone(),
        args: vec![
            "--scene".into(),
            scenes.join(scene).into(),
            // The name `scaena --say` reaches this process by, instead of the scene file's.
            "--answer-as".into(),
            format!("victi-{name}").into(),
            "--no-hud".into(),
        ],
        say_name: format!("victi-{name}"),
    };
    // Milestone 1: only the bar.
    vec![group("bar", "bar/bar.scn")]
}

/// What a configuration event does to the theme.
fn apply_event(theme: &Theme, event: ConfigEvent<SharedConfig>) {
    match event {
        ConfigEvent::Updated(config) => theme.set(facts::theme_lines(&config.appearance)),
        ConfigEvent::Failed(e) => eprintln!("victi-shell: {e}; keeping the last good values"),
    }
}

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1).collect()) {
        Ok(Parsed::Run(cli)) => cli,
        Ok(Parsed::Help) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Version) => {
            println!("victi-shell {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("victi-shell: {e}\n{HELP}");
            return ExitCode::from(2);
        }
    };

    let specs = groups(&cli.scenes, &cli.scaena);
    for spec in &specs {
        // The scene file is the value of `--scene`, the second argument: it must exist.
        if let Some(scene) = spec.args.get(1).map(Path::new).filter(|p| !p.is_file()) {
            eprintln!("victi-shell: {}: no scene at {} (see --scenes)", spec.name, scene.display());
            return ExitCode::from(2);
        }
    }

    let stop = Arc::new(Stop::default());
    let mut signals = match signal_hook::iterator::Signals::new([signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT]) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("victi-shell: cannot listen for signals: {e}");
            return ExitCode::FAILURE;
        }
    };
    {
        let stop = stop.clone();
        std::thread::spawn(move || {
            if let Some(signal) = signals.forever().next() {
                eprintln!("victi-shell: signal {signal}, stopping");
                stop.trigger();
            }
        });
    }

    // The theme: the values of victi.toml, now and whenever the file changes.
    let theme = Arc::new(Theme::default());
    let dir = cli.config_dir.or_else(victi_config::config_dir);
    let _watch = match dir.as_deref().map(victi_config::watch_channel::<SharedConfig>) {
        Some(Ok((handle, rx))) => {
            // The first event comes at once; scenes should start with real values.
            if let Ok(first) = rx.recv_timeout(Duration::from_secs(2)) {
                apply_event(&theme, first);
            }
            let theme = theme.clone();
            std::thread::spawn(move || {
                while let Ok(event) = rx.recv() {
                    apply_event(&theme, event);
                }
            });
            Some(handle)
        }
        other => {
            if let Some(Err(e)) = other {
                eprintln!("victi-shell: cannot watch the settings: {e}");
            } else {
                eprintln!("victi-shell: no settings directory: using the defaults");
            }
            None
        }
    };
    if theme.snapshot().0 == 0 {
        theme.set(facts::theme_lines(&SharedConfig::default().appearance));
    }

    let say: Arc<dyn Say> = Arc::new(ScaenaSay { scaena: cli.scaena.clone() });
    let handles: Vec<_> = specs.into_iter().map(|spec| group::spawn_group(spec, Timing::default(), stop.clone(), theme.clone(), say.clone())).collect();

    // Run until a signal arrives, or until every group has been given up.
    while !stop.is_set() && handles.iter().any(|h| !h.is_finished()) {
        stop.wait(Duration::from_millis(250));
    }
    stop.trigger();
    let outcomes: Vec<Outcome> = handles.into_iter().map(|h| h.join().unwrap_or(Outcome::GaveUp)).collect();
    if outcomes.contains(&Outcome::GaveUp) { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments_are_read() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&["--scenes", "/s", "--scaena", "/bin/sc", "--config-dir", "/c"])) else {
            panic!("did not parse");
        };
        assert_eq!(cli, Cli { scenes: "/s".into(), scaena: "/bin/sc".into(), config_dir: Some("/c".into()) });
    }

    #[test]
    fn defaults_apply() {
        let Ok(Parsed::Run(cli)) = parse_args(args(&[])) else { panic!("did not parse") };
        assert_eq!(cli, Cli { scenes: ".".into(), scaena: "scaena".into(), config_dir: None });
    }

    #[test]
    fn bad_arguments_are_refused() {
        assert!(parse_args(args(&["--scenes"])).is_err());
        assert!(parse_args(args(&["--nope"])).is_err());
        assert!(matches!(parse_args(args(&["--help"])), Ok(Parsed::Help)));
    }

    #[test]
    fn the_bar_group_runs_scaena_on_the_bar_scene() {
        let specs = groups(Path::new("/s"), &OsString::from("scaena"));
        assert_eq!(specs.len(), 1);
        let bar = &specs[0];
        assert_eq!(bar.program, "scaena");
        assert_eq!(bar.args[..2], ["--scene", "/s/bar/bar.scn"]);
        assert!(bar.args.iter().any(|a| a == "victi-bar"));
        assert_eq!(bar.say_name, "victi-bar");
    }

    #[test]
    fn config_events_update_the_theme() {
        let theme = Theme::default();
        assert_eq!(theme.snapshot().0, 0);
        let mut config = SharedConfig::default();
        config.appearance.high_contrast = true;
        apply_event(&theme, ConfigEvent::Updated(config));
        let (version, lines) = theme.snapshot();
        assert_eq!(version, 1);
        assert!(lines.contains(&"fact high_contrast true".to_owned()));

        // An invalid file keeps the last good values.
        let error = victi_config::load_str::<SharedConfig>(Path::new("victi.toml"), "version = ").unwrap_err();
        apply_event(&theme, ConfigEvent::Failed(error));
        assert_eq!(theme.snapshot().0, 1);
    }
}
