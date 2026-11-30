//! Notifications the supervisor sends itself (a screenshot taken, with
//! "Open" and "Copy path"; Settings that could not be started), through
//! `org.freedesktop.Notifications` on the session bus, and the actions people
//! press on them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use zbus::zvariant::Value;

type OnAction = Box<dyn Fn(&str) + Send>;

/// The session bus, and what to do when an action of ours is pressed.
pub struct Notifier {
    conn: zbus::blocking::Connection,
    waiting: Arc<Mutex<HashMap<u32, OnAction>>>,
}

impl Notifier {
    /// Connects, and listens for actions on a thread of its own.
    pub fn connect() -> Result<Notifier, String> {
        let conn = zbus::blocking::Connection::session().map_err(|e| format!("no session bus: {e}"))?;
        let waiting: Arc<Mutex<HashMap<u32, OnAction>>> = Arc::new(Mutex::new(HashMap::new()));
        for signal in ["ActionInvoked", "NotificationClosed"] {
            let conn = conn.clone();
            let waiting = waiting.clone();
            std::thread::Builder::new()
                .name(format!("notify-{signal}"))
                .spawn(move || {
                    let Ok(proxy) = proxy(&conn) else { return };
                    let Ok(stream) = proxy.receive_signal(signal) else {
                        return;
                    };
                    for msg in stream {
                        let body = msg.body();
                        if signal == "ActionInvoked" {
                            if let Ok((id, key)) = body.deserialize::<(u32, String)>()
                                && let Some(f) = waiting.lock().unwrap().get(&id)
                            {
                                f(&key);
                            }
                        } else if let Ok((id, _)) = body.deserialize::<(u32, u32)>() {
                            // Forgotten a little later: the two signals come on
                            // threads of their own, and a card acted on is
                            // closed too, maybe heard here first.
                            let waiting = waiting.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_secs(5));
                                waiting.lock().unwrap().remove(&id);
                            });
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        Ok(Notifier { conn, waiting })
    }

    /// Whether a notification server holds the name now. Asked without
    /// starting one: while the shell's own (a scene) is starting again,
    /// D-Bus could start another desktop's that happens to be installed.
    pub fn is_served(&self) -> bool {
        let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&self.conn) else {
            return false;
        };
        let Ok(name) = zbus::names::BusName::try_from("org.freedesktop.Notifications") else {
            return false;
        };
        dbus.name_has_owner(name).unwrap_or(false)
    }

    /// Shows a notification from `app` (the name it is shown under).
    /// `actions`: (key, label); `image`: a picture's path shown with it.
    /// `on_action` hears the key of the one pressed.
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        app: &str,
        summary: &str,
        body: &str,
        icon: &str,
        image: Option<&str>,
        actions: &[(&str, &str)],
        on_action: OnAction,
    ) -> Result<u32, String> {
        let proxy = proxy(&self.conn)?;
        let flat: Vec<&str> = actions.iter().flat_map(|(k, l)| [*k, *l]).collect();
        let mut hints: HashMap<&str, Value> = HashMap::new();
        if let Some(p) = image {
            hints.insert("image-path", Value::from(p));
        }
        hints.insert("desktop-entry", Value::from("victi-shell"));
        let id: u32 = proxy
            .call("Notify", &(app, 0u32, icon, summary, body, flat, hints, -1i32))
            .map_err(|e| format!("cannot notify: {e}"))?;
        self.waiting.lock().unwrap().insert(id, on_action);
        Ok(id)
    }
}

fn proxy(conn: &zbus::blocking::Connection) -> Result<zbus::blocking::Proxy<'static>, String> {
    zbus::blocking::Proxy::new_owned(
        conn.clone(),
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .map_err(|e| e.to_string())
}
