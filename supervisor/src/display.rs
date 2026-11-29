//! The display a session's sockets are named after, by scaena's rule: two
//! sessions of one user in one runtime directory (a nested VictiDE inside the
//! real one) each keep their own scenes, supervisor and lock daemon.
//!
//! `PLEAMAR_DISPLAY`, else `WAYLAND_DISPLAY` (a name, or a path whose last
//! part is taken), else `wayland-0`; a trailing `-wm` is dropped (limen's
//! window-manager socket is the same session as its client display, and
//! metator's bindings start programs with the client display). The lock
//! compiles this file in too (`lock/src/control.rs`).

/// The display of this process's session, from its environment.
pub fn socket_display() -> String {
    socket_display_from(
        std::env::var("PLEAMAR_DISPLAY").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
    )
}

/// The rule itself: the display asked for, else the Wayland display.
pub fn socket_display_from(asked: Option<&str>, wayland: Option<&str>) -> String {
    let d = asked
        .filter(|d| !d.is_empty())
        .or(wayland.filter(|d| !d.is_empty()))
        .unwrap_or("wayland-0");
    let name = d.trim_end_matches('/').rsplit('/').next().unwrap_or(d);
    let name = name.strip_suffix("-wm").unwrap_or(name);
    // A file name of its own: nothing that climbs or hides.
    let tidy: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    match tidy.trim_start_matches('.') {
        "" => "wayland-0".to_owned(),
        t => t.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::socket_display_from as d;

    #[test]
    fn the_display_is_named_as_scaena_names_it() {
        assert_eq!(d(None, Some("wayland-victi")), "wayland-victi");
        assert_eq!(d(None, Some("wayland-victi-wm")), "wayland-victi");
        assert_eq!(d(None, Some("/run/user/1000/limen-0")), "limen-0");
        assert_eq!(d(Some("other"), Some("wayland-1")), "other");
        assert_eq!(d(Some(""), Some("wayland-1")), "wayland-1");
        assert_eq!(d(None, None), "wayland-0");
        assert_eq!(d(None, Some("..")), "wayland-0");
        assert_eq!(d(None, Some("a b")), "a_b");
    }
}
