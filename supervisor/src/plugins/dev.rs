//! `victi-plugin run DIR`: a plugin run from its folder while it is being
//! written, for as long as that command runs. Its asks were shown and
//! agreed to by the command (on the terminal, or `--yes`); it is not
//! approved, nothing is installed, and nothing of it stays when the command
//! ends (its connection closes: the plugin stops and is forgotten). Every
//! change of its files starts it again ([`super::filewatch`]), and the
//! command is told each state.
//!
//! A plugin enabled from its installed copy under the same id is not
//! replaced: it is disabled first.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde_json::json;
use victi_config::plugin::Plugin;

use super::{Cmd, Entry, Plugins};

impl Plugins {
    /// `plugin dev DIR`, on a connection that stays open.
    pub fn dev(&self, dir: &str, mut s: UnixStream) {
        match self.dev_start(Path::new(dir), &s) {
            Ok(id) => {
                let _ = writeln!(s, "ok running {id}");
                let _ = s.set_read_timeout(None);
                let me = self.me.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("plugin {id} dev"))
                    .spawn(move || {
                        // Until the command ends: whatever it sends is ignored.
                        let mut buf = [0u8; 64];
                        while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
                        if let Some(p) = me.upgrade() {
                            p.dev_end(&id);
                        }
                    });
            }
            Err(e) => {
                let _ = writeln!(s, "error {}", e.replace('\n', " "));
            }
        }
    }

    fn dev_load(dir: &Path) -> Result<Plugin, String> {
        if !dir.is_absolute() {
            return Err(format!("{}: not an absolute path", dir.display()));
        }
        let p = Plugin::load(dir, victi_config::look::Origin::User)?;
        p.check()?;
        if let Some(why) = p.manifest.unmet(victi_config::look::version::Version::victide()) {
            return Err(why);
        }
        Ok(p)
    }

    fn dev_start(&self, dir: &Path, s: &UnixStream) -> Result<String, String> {
        let p = Self::dev_load(dir)?;
        let id = p.id().to_owned();
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.contains_key(&id) {
            return Err(format!("{id} is enabled already: disable it first"));
        }
        let (vals, _) = victi_config::options::values(&p.manifest.options, inner.options.get(&id));
        let mut e = Entry::new(p);
        e.options = serde_json::to_value(vals).unwrap_or_else(|_| json!({}));
        e.dev = true;
        e.dev_say = s.try_clone().ok();
        let e = self.start(&id, e);
        inner.entries.insert(id.clone(), e);
        if !inner.enabled.contains(&id) {
            inner.enabled.push(id.clone());
        }
        drop(inner);
        eprintln!("victi-shell: plugin {id}: run from {} (development)", dir.display());
        self.sources_check();
        self.files_check();
        self.publish();
        Ok(id)
    }

    /// Its files changed (or `plugin restart`): read again and started
    /// again; a folder that no longer passes the checks stops it, and says
    /// why.
    pub(super) fn dev_restart(&self, id: &str, dir: &Path) -> Result<String, String> {
        let loaded = Self::dev_load(dir);
        let mut inner = self.inner.lock().unwrap();
        let Some(mut old) = inner.entries.remove(id) else {
            return Err(format!("{id} is not running"));
        };
        if let Some(tx) = old.tx.take() {
            let _ = tx.send(Cmd::Stop);
        }
        let say = old.dev_say.take();
        let mut e = match &loaded {
            Ok(p) if p.id() == id => {
                let mut e = Entry::new(p.clone());
                e.options = old.options.clone();
                e
            }
            Ok(p) => {
                let mut e = Entry::new(old.plugin.clone());
                e.state = "failed";
                e.why = format!("its id is now {}: run it again", p.id());
                e
            }
            Err(why) => {
                let mut e = Entry::new(old.plugin.clone());
                e.state = "failed";
                e.why = why.clone();
                e
            }
        };
        e.dev = true;
        e.dev_say = say;
        let e = if e.state == "failed" { e } else { self.start(id, e) };
        let (state, why) = (e.state, e.why.clone());
        inner.entries.insert(id.to_owned(), e);
        drop(inner);
        self.dev_said(id, state, &why);
        self.sources_check();
        self.files_check();
        self.publish();
        loaded.map(|_| String::new())
    }

    /// The command that runs it is told a new state.
    pub(super) fn dev_said(&self, id: &str, state: &str, why: &str) {
        let _ = self.with(id, |e| {
            if let Some(s) = e.dev_say.as_mut()
                && writeln!(s, "{state} {}", why.replace('\n', " ")).is_err()
            {
                e.dev_say = None;
            }
        });
    }

    /// The command ended: the plugin stops and is forgotten.
    fn dev_end(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.entries.get(id).is_some_and(|e| e.dev) {
            return;
        }
        if let Some(e) = inner.entries.remove(id)
            && let Some(tx) = e.tx
        {
            let _ = tx.send(Cmd::Stop);
        }
        inner.enabled.retain(|x| x != id);
        drop(inner);
        eprintln!("victi-shell: plugin {id}: development run ended");
        self.sources_check();
        self.files_check();
        self.popup_gone(id);
        self.publish();
    }
}
