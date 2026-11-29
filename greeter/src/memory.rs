//! What the greeter remembers between logins, in its state directory
//! (`/var/lib/victi-greeter/state.toml`, owned by the greeter's user): who
//! logged in last, the session each user chose last, and the accessibility
//! settings changed on the login screen. Nothing else, and never anything
//! typed into a field.
//!
//! A file that is missing or cannot be read is an empty memory; it is
//! written whole into a file beside it and renamed over, so a crash leaves
//! the old one or the new one, never half of one.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// The accessibility settings changed on the login screen (each `None`
/// while the system's `victi.toml` decides).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Access {
    pub high_contrast: Option<bool>,
    pub large_text: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub light: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Memory {
    /// The login that started a session last.
    pub last_user: Option<String>,
    /// The session id each login chose last.
    pub sessions: BTreeMap<String, String>,
    pub access: Access,
}

impl Memory {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("state.toml")
    }

    /// The memory in `dir`, or an empty one.
    pub fn load(dir: &Path) -> Memory {
        let path = Self::file(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!(
                    "victi-greeter: {} cannot be read ({e}); starting afresh",
                    path.display()
                );
                Memory::default()
            }),
            Err(_) => Memory::default(),
        }
    }

    /// Writes it to `dir`, which must exist.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        let path = Self::file(dir);
        let tmp = dir.join(format!(".state.toml.{}", std::process::id()));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(b"# victi-greeter's memory: the last user, each user's last session, accessibility\n")?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &path)
    }

    /// The session `login` chose last.
    pub fn session_of(&self, login: &str) -> Option<&str> {
        self.sessions.get(login).map(String::as_str)
    }

    /// `login` started `session`.
    pub fn started(&mut self, login: &str, session: &str) {
        self.last_user = Some(login.to_owned());
        // A bounded list: the most anyone has is a few people.
        if self.sessions.len() >= 64 && !self.sessions.contains_key(login) {
            let first = self.sessions.keys().next().cloned();
            if let Some(k) = first {
                self.sessions.remove(&k);
            }
        }
        self.sessions.insert(login.to_owned(), session.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_kept_between_runs() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Memory::load(dir.path()), Memory::default());
        let mut m = Memory::default();
        m.started("alice", "victi");
        m.started("bob", "plasma");
        m.access.high_contrast = Some(true);
        m.save(dir.path()).unwrap();
        let back = Memory::load(dir.path());
        assert_eq!(back, m);
        assert_eq!(back.last_user.as_deref(), Some("bob"));
        assert_eq!(back.session_of("alice"), Some("victi"));
        assert_eq!(back.session_of("carol"), None);
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(Memory::file(dir.path()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        // Nothing left beside it.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_broken_file_is_an_empty_memory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(Memory::file(dir.path()), "last_user = [").unwrap();
        assert_eq!(Memory::load(dir.path()), Memory::default());
        std::fs::write(Memory::file(dir.path()), "what = 1\n").unwrap();
        assert_eq!(Memory::load(dir.path()), Memory::default());
    }

    #[test]
    fn it_stays_small() {
        let mut m = Memory::default();
        for i in 0..100 {
            m.started(&format!("u{i}"), "s");
        }
        assert_eq!(m.sessions.len(), 64);
        assert_eq!(m.session_of("u99"), Some("s"));
    }
}
