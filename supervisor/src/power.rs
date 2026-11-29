//! What the session menu does: lock, log out, and logind's suspend,
//! hibernate, reboot and power off.
//!
//! logind (`org.freedesktop.login1` on the system bus) says what this seat
//! may do (`CanSuspend`, …: `yes`, `challenge` (it asks for a password),
//! `no`, `na`) and who holds an inhibitor; the menu shows the ones that
//! block an action and asks before going past them. The actions are called
//! with `interactive` set, so polkit may ask.
//!
//! Locking runs `victi-lock`, which asks the lock daemon of the session to
//! lock (and locks by itself if none answers). Logging out ends the VictiDE
//! session the way victi-session ends it: SIGTERM to the session launcher
//! (victi-session/docs/session.md, "Ending"), which stops every part in
//! order. The launcher is the process named by `VICTI_SESSION_PID`, or this
//! shell's parent if that is `victi-session`; without either there is no
//! session of VictiDE's to end, and the menu says so.

use std::time::Duration;

use serde_json::json;

use crate::control::Power;

/// What logind says this seat may do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Abilities {
    pub suspend: bool,
    pub hibernate: bool,
    pub reboot: bool,
    pub poweroff: bool,
    /// What it says when it cannot answer at all (no system bus, no logind).
    pub problem: Option<String>,
}

/// An inhibitor, as `ListInhibitors` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inhibitor {
    pub what: String,
    pub who: String,
    pub why: String,
    pub mode: String,
    pub uid: u32,
    pub pid: u32,
}

impl Inhibitor {
    /// Whether it blocks `action` (delay inhibitors only hold it a moment).
    pub fn blocks(&self, action: Power) -> bool {
        if self.mode != "block" {
            return false;
        }
        let word = match action {
            Power::Suspend | Power::Hibernate => "sleep",
            Power::Reboot | Power::Poweroff => "shutdown",
            Power::Lock | Power::Logout => return false,
        };
        self.what.split(':').any(|w| w == word)
    }
}

/// The inhibitors in the way of `action`, as the menu shows them.
pub fn blockers_json(inhibitors: &[Inhibitor], action: Power) -> String {
    let rows: Vec<serde_json::Value> = inhibitors
        .iter()
        .filter(|i| i.blocks(action))
        .map(|i| json!({ "who": if i.who.is_empty() { "A program" } else { &i.who }, "why": i.why }))
        .collect();
    serde_json::Value::Array(rows).to_string()
}

fn manager() -> Result<zbus::blocking::Proxy<'static>, String> {
    let conn = zbus::blocking::Connection::system().map_err(|e| format!("no system bus: {e}"))?;
    zbus::blocking::Proxy::new_owned(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .map_err(|e| format!("no logind: {e}"))
}

/// What may be done, and who is in the way.
pub fn query() -> (Abilities, Vec<Inhibitor>) {
    let proxy = match manager() {
        Ok(p) => p,
        Err(e) => {
            return (
                Abilities {
                    problem: Some(e),
                    ..Abilities::default()
                },
                Vec::new(),
            );
        }
    };
    let can = |method: &str| -> Result<bool, String> {
        let answer: String = proxy.call(method, &()).map_err(|e| e.to_string())?;
        Ok(matches!(answer.as_str(), "yes" | "challenge"))
    };
    let mut a = Abilities::default();
    match can("CanPowerOff") {
        Ok(v) => a.poweroff = v,
        Err(e) => {
            a.problem = Some(format!("logind does not answer: {e}"));
            return (a, Vec::new());
        }
    }
    a.reboot = can("CanReboot").unwrap_or(false);
    a.suspend = can("CanSuspend").unwrap_or(false);
    a.hibernate = can("CanHibernate").unwrap_or(false);
    let list: Vec<(String, String, String, String, u32, u32)> = proxy.call("ListInhibitors", &()).unwrap_or_default();
    let inhibitors = list
        .into_iter()
        .map(|(what, who, why, mode, uid, pid)| Inhibitor {
            what,
            who,
            why,
            mode,
            uid,
            pid,
        })
        .collect();
    (a, inhibitors)
}

/// Asks logind for a suspend, hibernate, reboot or power off.
pub fn logind(action: Power) -> Result<(), String> {
    let method = match action {
        Power::Suspend => "Suspend",
        Power::Hibernate => "Hibernate",
        Power::Reboot => "Reboot",
        Power::Poweroff => "PowerOff",
        Power::Lock | Power::Logout => return Err("not logind's".into()),
    };
    let proxy = manager()?;
    proxy.call::<_, _, ()>(method, &(true,)).map_err(|e| match e {
        zbus::Error::MethodError(name, Some(text), _) => format!("{text} ({name})"),
        other => other.to_string(),
    })
}

/// Runs the lock command (`[session] lock_command`, `victi-lock` by default),
/// which asks the session's lock daemon.
pub fn lock(command: &[String]) -> Result<(), String> {
    let program = command.first().map_or("", String::as_str);
    crate::exec::spawn_detached(command)
        .map(|_| ())
        .map_err(|e| format!("cannot run {program}: {e}"))
}

/// What the menu may offer: what logind allows and the session is able to
/// do, cut down to the actions `[session] actions` lists.
pub fn offered(
    mut a: Abilities,
    can_logout: bool,
    offers: impl Fn(victi_config::SessionAction) -> bool,
) -> (Abilities, bool) {
    use victi_config::SessionAction as A;
    a.suspend &= offers(A::Suspend);
    a.hibernate &= offers(A::Hibernate);
    a.reboot &= offers(A::Reboot);
    a.poweroff &= offers(A::Poweroff);
    (a, can_logout && offers(A::Logout))
}

/// The VictiDE session launcher that runs this shell, if there is one.
pub fn launcher_pid() -> Option<i32> {
    if let Some(pid) = std::env::var("VICTI_SESSION_PID")
        .ok()
        .and_then(|p| p.trim().parse::<i32>().ok())
        .filter(|p| *p > 1)
    {
        return Some(pid);
    }
    // SAFETY: getppid has no preconditions.
    let parent = unsafe { libc::getppid() };
    let comm = std::fs::read_to_string(format!("/proc/{parent}/comm")).ok()?;
    (comm.trim() == "victi-session").then_some(parent)
}

/// Ends the session: SIGTERM to its launcher.
pub fn logout() -> Result<(), String> {
    let pid = launcher_pid().ok_or_else(|| {
        "this shell was not started by the VictiDE session (victi-session), so there is no session to end".to_owned()
    })?;
    // SAFETY: kill(2) with plain integers.
    if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        return Err(format!("cannot end the session: {}", std::io::Error::last_os_error()));
    }
    // The launcher stops this shell too; nothing more to do here.
    std::thread::sleep(Duration::from_millis(10));
    Ok(())
}

/// The lines the session menu is told.
pub fn lines(a: &Abilities, inhibitors: &[Inhibitor], can_logout: bool) -> Vec<String> {
    let all: Vec<serde_json::Value> = inhibitors
        .iter()
        .filter(|i| i.mode == "block")
        .map(|i| json!({ "who": i.who, "why": i.why, "what": i.what }))
        .collect();
    vec![
        format!("fact can.suspend {}", a.suspend),
        format!("fact can.hibernate {}", a.hibernate),
        format!("fact can.reboot {}", a.reboot),
        format!("fact can.poweroff {}", a.poweroff),
        format!("fact can.logout {can_logout}"),
        format!(
            "text session.problem {}",
            crate::say::one_line(a.problem.as_deref().unwrap_or(""))
        ),
        format!("text session.inhibitors {}", serde_json::Value::Array(all)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inh(what: &str, mode: &str) -> Inhibitor {
        Inhibitor {
            what: what.into(),
            who: "Firefox".into(),
            why: "Playing video".into(),
            mode: mode.into(),
            uid: 1000,
            pid: 42,
        }
    }

    #[test]
    fn only_block_inhibitors_of_the_right_kind_are_in_the_way() {
        assert!(inh("sleep:idle", "block").blocks(Power::Suspend));
        assert!(!inh("sleep", "delay").blocks(Power::Suspend));
        assert!(!inh("idle", "block").blocks(Power::Suspend));
        assert!(inh("shutdown", "block").blocks(Power::Poweroff));
        assert!(inh("shutdown:sleep", "block").blocks(Power::Reboot));
        assert!(!inh("shutdown", "block").blocks(Power::Hibernate));
        assert!(!inh("shutdown", "block").blocks(Power::Lock));
        let j: serde_json::Value = serde_json::from_str(&blockers_json(
            &[inh("shutdown", "block"), inh("sleep", "block")],
            Power::Reboot,
        ))
        .unwrap();
        assert_eq!(j.as_array().unwrap().len(), 1);
        assert_eq!(j[0]["who"], "Firefox");
    }

    #[test]
    fn without_a_system_bus_nothing_is_offered() {
        // SAFETY: only this test reads the variable in this process.
        unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/victi-test-bus") };
        let (a, i) = query();
        assert!(!a.poweroff && !a.reboot && !a.suspend && !a.hibernate);
        assert!(a.problem.is_some());
        assert!(i.is_empty());
        let l = lines(&a, &i, false);
        assert!(l.contains(&"fact can.poweroff false".to_owned()));
        assert!(l.iter().any(|l| l.starts_with("text session.problem no system bus")));
    }

    #[test]
    fn the_menu_offers_what_both_logind_and_the_settings_allow() {
        use victi_config::SessionAction as A;
        let all = Abilities {
            suspend: true,
            hibernate: true,
            reboot: true,
            poweroff: true,
            problem: None,
        };
        let (a, out) = offered(all.clone(), true, |_| true);
        assert!(a.suspend && a.hibernate && a.reboot && a.poweroff && out);
        let (a, out) = offered(all.clone(), true, |x| matches!(x, A::Suspend | A::Lock));
        assert!(a.suspend && !a.hibernate && !a.reboot && !a.poweroff && !out);
        // Never more than logind says or the launcher makes possible.
        let (a, out) = offered(Abilities::default(), false, |_| true);
        assert!(!a.suspend && !a.hibernate && !a.reboot && !a.poweroff && !out);
        let (_, out) = offered(all, false, |_| true);
        assert!(!out);
    }

    #[test]
    fn a_launcher_is_found_by_its_variable() {
        // SAFETY: as above.
        unsafe { std::env::set_var("VICTI_SESSION_PID", "4242") };
        assert_eq!(launcher_pid(), Some(4242));
        unsafe { std::env::set_var("VICTI_SESSION_PID", "1") };
        assert_ne!(launcher_pid(), Some(1), "never init");
        unsafe { std::env::remove_var("VICTI_SESSION_PID") };
    }
}
