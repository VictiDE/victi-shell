//! A look's face, checked and made ready: shared by the lock (`victi-lock`)
//! and the login screen (`victi-greeter`, which compiles this file in), so
//! both check and load a face the same way (victi-session's docs/looks.md,
//! "Faces"; victi-config's `look::face` for the rules).
//!
//! [`load`] checks the face's folder as `victi-look verify` does (and that
//! its motion is what it declares), copies it with the shell's `lib/`
//! (restyled) into a folder of the program's own, and has it compiled by a
//! process of its own (`PROGRAM --check-face SCENE`, at most
//! [`CHECK_PATIENCE`], with limits on its time and memory). The program
//! itself never compiles nor draws a face: a worker does
//! (src/facework.rs, src/facerelay.rs).

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

use pleamar::embed::{Options, Scene};
use victi_config::look::{
    self, face as lf,
    manifest::{FaceOf, ScreenFace},
};

/// The program's name, for its log.
fn program() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "victi".into())
}

/// How long the face's scene may take to compile, in a process of its own.
pub const CHECK_PATIENCE: Duration = Duration::from_secs(3);
/// A face that passed, its files in the program's own folder.
pub struct Face {
    /// The look's id.
    pub id: String,
    /// Where the program's zone goes, its size, whether the face moves.
    pub how: ScreenFace,
    look_dir: PathBuf,
    /// The face's scene, in the look.
    rel: String,
    pub copy: lf::Prepared,
}

impl Face {
    /// The face is still what was checked: the look's files and the lock's
    /// copy of them. A face edited in place since is refused (and checked
    /// again).
    pub fn still_as_checked(&self) -> Result<(), String> {
        let now = lf::check_declared(&self.look_dir, &self.rel, &self.how)
            .map_err(|e| format!("it no longer passes: {e}"))?;
        if now.hash != self.copy.hash {
            return Err("it was changed since it was checked".into());
        }
        let copy = lf::hash(&self.copy.folder, &now.files)?;
        if copy != self.copy.hash {
            return Err("the program's copy of it was changed".into());
        }
        Ok(())
    }
}

impl Face {
    /// The hash of its files, as checked (the login screen compares it with
    /// the administrator's choice; the lock does not ask).
    #[allow(dead_code)]
    pub fn hash(&self) -> &str {
        &self.copy.hash
    }

    /// Says in the log that it is ready, and where the program's zone goes.
    pub fn ready_said(&self) {
        eprintln!(
            "{}: the face of the look {} is ready; the zone at {} ({}), {}",
            program(),
            self.id,
            self.how.anchor.name(),
            self.how.size.name(),
            self.how.motion.name()
        );
    }
}

/// Checks the face (`which` of the look in `look_dir`) as `victi-look
/// verify` does, copies it with the shell's `lib/` into `dest`, and has it
/// compiled by a process of its own (`--check-face`, [`CHECK_PATIENCE`]).
pub fn load(
    id: &str,
    look_dir: &Path,
    manifest: &look::manifest::Manifest,
    which: FaceOf,
    root: &Path,
    dest: &Path,
) -> Result<Face, String> {
    let (rel, how) = manifest.face_of(which).ok_or("the look has no such face")?;
    let checked = lf::check_declared(look_dir, rel, how)?;
    let copy = lf::prepare(look_dir, &checked, root, &manifest.style, dest)?;
    check_in_child(&copy.scene)?;
    Ok(Face {
        id: id.to_owned(),
        how: how.clone(),
        look_dir: look_dir.to_owned(),
        rel: rel.to_owned(),
        copy,
    })
}

/// Compiles the face's scene in a process of its own (this program with
/// `--check-face`), at most [`CHECK_PATIENCE`], with a limit on its time
/// and memory: a scene that makes the compiler panic, loop or eat memory
/// takes that process down, not the program.
fn check_in_child(scene: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot run the check: {e}"))?;
    let mut command = Command::new(exe);
    command
        .arg("--check-face")
        .arg(scene)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // SAFETY: only setrlimit, which is async-signal-safe, between fork and exec.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            let cpu = libc::rlimit {
                rlim_cur: 10,
                rlim_max: 10,
            };
            libc::setrlimit(libc::RLIMIT_CPU, &cpu);
            let mem = libc::rlimit {
                rlim_cur: 4 << 30,
                rlim_max: 4 << 30,
            };
            libc::setrlimit(libc::RLIMIT_AS, &mem);
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|e| format!("cannot run the check: {e}"))?;
    let until = Instant::now() + CHECK_PATIENCE;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("it did not compile within {} s", CHECK_PATIENCE.as_secs()));
            }
            Err(e) => return Err(format!("the check: {e}")),
        }
    };
    let mut said = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.by_ref().take(16 * 1024).read_to_string(&mut said);
    }
    if status.success() {
        return Ok(());
    }
    let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    // The compiler's first error says where and what (its last line only
    // how many there were).
    let first = said
        .lines()
        .map(str::trim)
        .find(|l| l.contains("error"))
        .unwrap_or(last);
    match status.code() {
        Some(101) => Err(format!("its compiler panicked ({last})")),
        Some(_) => Err(format!("it does not compile: {first}")),
        None => Err(format!("its check was killed ({status})")),
    }
}

/// `PROGRAM --check-face SCENE`: compiles the scene and exits 0 if it
/// does (the program runs it before it loads a face, [`check_in_child`]).
pub fn check_main(scene: &Path) -> ExitCode {
    // In the face's box too (src/facebox.rs): its copy's folder (the face
    // and the shell's `lib/`) and the system's files, nothing else.
    if let Some(dest) = scene.parent().and_then(Path::parent)
        && let Err(e) = crate::facebox::enter(&crate::facebox::Allowed {
            face_dir: dest,
            files: Vec::new(),
        })
    {
        eprintln!("{}: cannot shut the check in: {e}", scene.display());
        return ExitCode::FAILURE;
    }
    #[cfg(debug_assertions)]
    if let Ok(src) = std::fs::read_to_string(scene) {
        // Stand-ins for a compiler that panics or never returns, which no
        // known scene makes scaena's do: only in a debug build (the tests').
        if src.contains("// victi-test: panic") {
            panic!("the compiler panicked (a test's face)");
        }
        if src.contains("// victi-test: hang") {
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
    if scene.with_extension("luau").exists() {
        eprintln!("{}: a face has no logic", scene.display());
        return ExitCode::FAILURE;
    }
    match Scene::load(
        scene,
        Options {
            reduced_motion: false,
            hot_reload: false,
        },
    ) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The battery for the face (`battery.present`, `battery.level`,
/// `battery.charging`): the system's first battery that powers it (not a
/// mouse's), from /sys/class/power_supply.
pub fn battery() -> [(&'static str, String); 3] {
    battery_in(Path::new("/sys/class/power_supply"))
}

fn battery_in(root: &Path) -> [(&'static str, String); 3] {
    let read = |p: PathBuf| {
        std::fs::read_to_string(p)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default()
    };
    let mut found = None;
    if let Ok(dir) = std::fs::read_dir(root) {
        let mut names: Vec<PathBuf> = dir.flatten().map(|e| e.path()).collect();
        names.sort();
        for p in names {
            if read(p.join("type")) == "Battery" && read(p.join("scope")) != "Device" && read(p.join("present")) != "0"
            {
                let level: u32 = read(p.join("capacity")).parse().unwrap_or(0);
                let charging = matches!(read(p.join("status")).as_str(), "Charging" | "Full");
                found = Some((level.min(100), charging));
                break;
            }
        }
    }
    let (present, (level, charging)) = match found {
        Some(f) => (true, f),
        None => (false, (0, false)),
    };
    [
        ("battery.present", present.to_string()),
        ("battery.level", level.to_string()),
        ("battery.charging", charging.to_string()),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_is_the_systems_not_a_mouses() {
        let t = tempfile::tempdir().unwrap();
        let w = |p: &str, v: &str| {
            let p = t.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        assert_eq!(battery_in(t.path())[0].1, "false");
        w("AC/type", "Mains\n");
        w("hidpp_battery_0/type", "Battery\n");
        w("hidpp_battery_0/scope", "Device\n");
        w("hidpp_battery_0/capacity", "12\n");
        assert_eq!(battery_in(t.path())[0].1, "false");
        w("BAT0/type", "Battery\n");
        w("BAT0/capacity", "87\n");
        w("BAT0/status", "Charging\n");
        let b = battery_in(t.path());
        assert_eq!(b[0].1, "true");
        assert_eq!(b[1].1, "87");
        assert_eq!(b[2].1, "true");
    }
}
