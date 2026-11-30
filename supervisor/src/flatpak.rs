//! Flatpak instances, as Flatpak itself lists them (`flatpak ps`) but read
//! from the files, so the `flatpak` program is not needed:
//! `$XDG_RUNTIME_DIR/.flatpak/INSTANCE/` holds `info` (a key file:
//! `[Application] name=APP_ID`), `bwrapinfo.json` (`child-pid`: the host pid
//! of the sandbox's init, bwrap's child, pid 1 inside; `pid-namespace`: the
//! inode of its pid namespace) and `pid` (the outer bwrap, the init's
//! parent). The app's main process is the init's child; the instance ends
//! when it does (the init leaves with its child, and the kernel ends what
//! is left in the namespace).

use std::fs;
use std::path::Path;

use crate::quit::{Proc, Procs};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// The folder's name, `instance-id`.
    pub id: String,
    /// `[Application] name`: the Flatpak app id.
    pub app: String,
    /// `child-pid`: the sandbox's init.
    pub init: u32,
    /// `pid-namespace`, if written.
    pub pid_ns: Option<u64>,
    /// The `pid` file: the outer bwrap, if written.
    pub outer: Option<u32>,
}

/// `[Application] name=` of an `info` key file.
fn app_of(info: &str) -> Option<String> {
    let mut in_app = false;
    for line in info.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_app = l == "[Application]";
            continue;
        }
        if in_app
            && let Some(("name", v)) = l.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
            && !v.is_empty()
        {
            return Some(v.to_owned());
        }
    }
    None
}

/// Every instance under `runtime_dir/.flatpak` (folders without an `info`
/// or a `child-pid`, such as the per-app `APP_ID/` ones, are not instances).
pub fn instances(runtime_dir: &Path) -> Vec<Instance> {
    let Ok(dir) = fs::read_dir(runtime_dir.join(".flatpak")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in dir.flatten() {
        let path = e.path();
        let Some(id) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(app) = fs::read_to_string(path.join("info")).ok().as_deref().and_then(app_of) else {
            continue;
        };
        let Ok(json) = fs::read_to_string(path.join("bwrapinfo.json")) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) else {
            continue;
        };
        let Some(init) = v["child-pid"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
            .filter(|p| *p > 1)
        else {
            continue;
        };
        let outer = fs::read_to_string(path.join("pid"))
            .ok()
            .and_then(|s| s.trim().parse().ok());
        out.push(Instance {
            id,
            app,
            init,
            pid_ns: v["pid-namespace"].as_u64(),
            outer,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

impl Instance {
    /// The init as it is now, if it is this instance's: running, the same
    /// user's, bwrap, in the namespace written, the outer bwrap its parent.
    /// A stale folder (an instance that ended, its pid given to another
    /// process) is refused.
    pub fn verify(&self, procs: &dyn Procs, uid: u32) -> Result<Proc, String> {
        let p = procs
            .read(self.init)
            .ok_or_else(|| format!("its sandbox (pid {}) is gone", self.init))?;
        if p.uid != uid {
            return Err(format!("pid {} is another user's", p.pid));
        }
        if p.comm != "bwrap" {
            return Err(format!("pid {} is {}, not its sandbox's bwrap", p.pid, p.comm));
        }
        if let (Some(want), Some(is)) = (self.pid_ns, procs.pid_ns(self.init))
            && want != is
        {
            return Err(format!("pid {} is not in the instance's pid namespace", p.pid));
        }
        if let Some(outer) = self.outer
            && procs.read(outer).is_some()
            && procs.parent(self.init) != Some(outer)
        {
            return Err(format!(
                "pid {} is not the instance's sandbox (its parent is not {outer})",
                p.pid
            ));
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quit::tests::{FakeProcs, UID, guard, session};
    use crate::quit::{Facts, Plan, Scope};

    /// The files of an instance as Flatpak 1.18 writes them.
    fn write(rt: &Path, id: &str, app: &str, init: u32, outer: u32) {
        let d = rt.join(".flatpak").join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("info"),
            format!(
                "[Application]\nname={app}\nruntime=runtime/org.gnome.Platform/x86_64/50\n\n[Instance]\ninstance-id={id}\n\
                 app-path=/var/lib/flatpak/app/{app}/x86_64/stable/x/files\nsession-bus-proxy=true\n\n[Context]\nsockets=wayland;\n"
            ),
        )
        .unwrap();
        fs::write(
            d.join("bwrapinfo.json"),
            format!("{{\n    \"child-pid\": {init},\n    \"mnt-namespace\": 4026533802,\n    \"pid-namespace\": 4026533803\n}}\n"),
        )
        .unwrap();
        fs::write(d.join("pid"), format!("{outer}\n")).unwrap();
    }

    #[test]
    fn instances_are_read_from_the_runtime_folder() {
        let rt = tempfile::tempdir().unwrap();
        assert!(instances(rt.path()).is_empty(), "no .flatpak at all");
        write(
            rt.path(),
            "1441438861",
            "io.missioncenter.MissionCenter",
            3086461,
            3086195,
        );
        write(rt.path(), "22", "org.telegram.desktop", 700, 699);
        // The per-app folder Flatpak keeps beside the instances.
        fs::create_dir_all(rt.path().join(".flatpak/io.missioncenter.MissionCenter/xdg-run")).unwrap();
        fs::write(rt.path().join(".flatpak/io.missioncenter.MissionCenter/.ref"), "").unwrap();
        // One being set up: no bwrapinfo.json yet.
        fs::create_dir_all(rt.path().join(".flatpak/33")).unwrap();
        fs::write(rt.path().join(".flatpak/33/info"), "[Application]\nname=x.y\n").unwrap();
        // A broken one.
        fs::create_dir_all(rt.path().join(".flatpak/44")).unwrap();
        fs::write(rt.path().join(".flatpak/44/info"), "[Instance]\nname=x.y\n").unwrap();
        fs::write(rt.path().join(".flatpak/44/bwrapinfo.json"), "{\"child-pid\": 5}").unwrap();
        let found = instances(rt.path());
        assert_eq!(
            found,
            [
                Instance {
                    id: "1441438861".into(),
                    app: "io.missioncenter.MissionCenter".into(),
                    init: 3086461,
                    pid_ns: Some(4026533803),
                    outer: Some(3086195),
                },
                Instance {
                    id: "22".into(),
                    app: "org.telegram.desktop".into(),
                    init: 700,
                    pid_ns: Some(4026533803),
                    outer: Some(699),
                },
            ]
        );
    }

    /// A Flatpak as it runs: the outer bwrap, the init, the app and a helper
    /// of its; the bus proxy's own bwrap beside it; another app's instance.
    fn sandboxes() -> FakeProcs {
        let mut f = session();
        f.put(
            699,
            90,
            699,
            0,
            69,
            UID,
            "bwrap",
            &["bwrap", "--args", "40", "--", "telegram-desktop"],
        );
        f.add(700, 699, 70, UID, "bwrap");
        f.add(701, 700, 71, UID, "telegram-deskto");
        f.add(702, 701, 72, UID, "QtWebEngineProc");
        f.add(710, 1, 73, UID, "bwrap");
        f.add(711, 710, 74, UID, "xdg-dbus-proxy");
        f.put(899, 90, 899, 0, 89, UID, "bwrap", &["bwrap"]);
        f.add(900, 899, 90, UID, "bwrap");
        f.add(901, 900, 91, UID, "missioncenter");
        f.ns.insert(700, 4026533803);
        f.ns.insert(900, 4026533999);
        f
    }

    fn telegram() -> Instance {
        Instance {
            id: "22".into(),
            app: "org.telegram.desktop".into(),
            init: 700,
            pid_ns: Some(4026533803),
            outer: Some(699),
        }
    }

    #[test]
    fn a_stale_instance_is_refused() {
        let mut f = sandboxes();
        assert_eq!(telegram().verify(&f, UID).unwrap().pid, 700);
        // Another namespace: a pid given to another sandbox.
        let mut other = telegram();
        other.pid_ns = Some(1);
        assert!(other.verify(&f, UID).unwrap_err().contains("namespace"));
        // Not bwrap.
        let mut other = telegram();
        other.init = 701;
        other.pid_ns = None;
        assert!(other.verify(&f, UID).unwrap_err().contains("not its sandbox's bwrap"));
        // Not under the outer bwrap written.
        let mut other = telegram();
        other.outer = Some(899);
        assert!(other.verify(&f, UID).unwrap_err().contains("parent"));
        assert!(telegram().verify(&f, 1001).unwrap_err().contains("another user"));
        f.end(700);
        assert!(telegram().verify(&f, UID).unwrap_err().contains("gone"));
    }

    #[test]
    fn a_sandboxed_program_is_its_instance() {
        let f = sandboxes();
        let facts = Facts {
            app: "org.telegram.desktop".into(),
            desktop: Some("org.telegram.desktop".into()),
            // limen tells no pid for a client of a security context; the tray
            // item's bus name is the proxy's.
            window_pids: vec![None],
            tray: vec![711],
            flatpak: vec![
                telegram(),
                Instance {
                    id: "11".into(),
                    app: "io.missioncenter.MissionCenter".into(),
                    init: 900,
                    pid_ns: Some(4026533999),
                    outer: Some(899),
                },
            ],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        let pids = |v: &[Proc]| v.iter().map(|p| p.pid).collect::<Vec<_>>();
        // The app's main process first; then the rest of its sandbox, never bwrap.
        assert_eq!(pids(&plan.first), [701]);
        assert!(
            matches!(&plan.scopes[..], [Scope::Flatpak { init, app }] if init.pid == 700 && app == "org.telegram.desktop")
        );
        assert_eq!(pids(&plan.recorded), [701, 702]);
        assert!(
            plan.notes.iter().any(|n| n.contains("xdg-dbus-proxy")),
            "{:?}",
            plan.notes
        );
        // No instance of it: said, nothing else.
        let facts = Facts {
            flatpak: vec![],
            ..facts
        };
        let plan = Plan::make(&facts, &f, &guard());
        assert!(plan.first.is_empty());
        assert!(
            plan.notes.iter().any(|n| n.contains("no Flatpak instance")),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn an_x11_client_inside_a_sandbox_brings_its_instance() {
        // A Flatpak that is an X11 program: its window's client is found by
        // the X server, inside the sandbox; the app id is its WM_CLASS.
        let mut f = sandboxes();
        f.cmd(701, "/app/bin/telegram-desktop", &["telegram-desktop"]);
        let facts = Facts {
            app: "TelegramDesktop".into(),
            names: crate::quit::Names::new(
                "telegramdesktop",
                None,
                Some("[Desktop Entry]\nExec=telegram-desktop\n"),
            ),
            window_pids: vec![Some(111)],
            x11: vec![crate::x11::XWindow {
                id: 1,
                class: "TelegramDesktop".into(),
                instance: "telegram-desktop".into(),
                title: "Telegram".into(),
                pid: Some(701),
                how: crate::x11::How::XRes,
            }],
            flatpak: vec![telegram()],
            ..Facts::default()
        };
        let plan = Plan::make(&facts, &f, &guard());
        assert!(matches!(&plan.scopes[..], [Scope::Flatpak { .. }]), "{plan:?}");
        assert_eq!(plan.recorded.iter().map(|p| p.pid).collect::<Vec<_>>(), [701, 702]);
    }
}
