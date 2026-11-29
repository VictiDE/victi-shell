//! The connection that lives as long as the shell: the outputs, and the
//! clipboard's data-control device.
//!
//! Outputs: every change (one plugged in or out, a new mode, a turn, a new
//! place) is told to the listener as the whole list.
//!
//! The clipboard: each new selection is read in one type (a picture if one
//! is offered, else text) on a thread of its own, so a slow or stuck owner
//! never holds the loop, and handed to the listener with the types it was
//! offered in, which say whether it may be kept (see clipboard.rs). The
//! listener can put an entry back on the clipboard ([`Watch::offer`]): this
//! connection then owns the selection and serves it as long as nobody
//! copies something else. Its offers carry a type of their own
//! ([`OWN_TYPE`]), so what it offers is not read back as new.

use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_seat;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::ext::data_control::v1::client::{ext_data_control_device_v1, ext_data_control_manager_v1};
use wayland_protocols_wlr::data_control::v1::client::{zwlr_data_control_device_v1, zwlr_data_control_manager_v1};

use super::{Client, ClipEvent, Offer, OutputInfo, Source};

/// Offered with everything the shell puts on the clipboard.
pub const OWN_TYPE: &str = "application/x-victi-shell-clipboard";

/// The most a selection is read up to, and how long its owner gets.
const READ_PATIENCE: Duration = Duration::from_secs(3);

/// What of the clipboard the shell keeps, asked for each new selection (so
/// a change of `[clipboard]` applies at once): nothing of it is read that
/// is not wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keeps {
    pub text: bool,
    pub pictures: bool,
}

impl Keeps {
    #[cfg(test)]
    pub const ALL: Keeps = Keeps {
        text: true,
        pictures: true,
    };
}

/// What the watch tells the shell.
pub trait Listener: Send + Sync {
    fn outputs(&self, outputs: Vec<OutputInfo>);
    /// A selection was read: in `mime`, out of the `offered` types.
    fn copied(&self, mime: String, bytes: Vec<u8>, offered: Vec<String>);
    /// A selection that is not read: the types it was offered in say it is
    /// secret (a password manager's), or no type of it is kept.
    fn skipped(&self, offered: Vec<String>);
    /// The clipboard is empty: emptied, or its owner went away.
    fn emptied(&self);
    /// What is kept of a new selection.
    fn keeps(&self) -> Keeps;
}

/// Something for the clipboard: the same bytes in every type listed.
#[derive(Clone)]
pub struct Content {
    pub types: Vec<String>,
    pub bytes: Arc<Vec<u8>>,
}

enum Command {
    Offer(Content),
}

/// The running watch.
pub struct Watch {
    tx: Sender<Command>,
    wake: OwnedFd,
}

impl Watch {
    /// Makes `content` the clipboard's selection.
    pub fn offer(&self, content: Content) {
        let _ = self.tx.send(Command::Offer(content));
        self.poke();
    }

    fn poke(&self) {
        // SAFETY: one byte into the pipe this value owns.
        unsafe { libc::write(self.wake.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
    }
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 fills the array with two descriptors we then own.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just made, owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// Starts the watch on its own thread. The clipboard's device is always run
/// (the screenshot tool puts its pictures on the clipboard through it); what
/// is read of a selection is up to [`Listener::keeps`]. Returns `None`
/// without a display.
pub fn start(listener: Arc<dyn Listener>) -> Option<Watch> {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("victi-shell: no Wayland display for the outputs and the clipboard: {e}");
            return None;
        }
    };
    let (wake_r, wake_w) = pipe().ok()?;
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("wayland".into())
        .spawn(move || {
            if let Err(e) = run(conn, listener, rx, wake_r) {
                eprintln!("victi-shell: the Wayland connection ended: {e}");
            }
        })
        .ok()?;
    Some(Watch { tx, wake: wake_w })
}

enum Device {
    Ext(
        ext_data_control_manager_v1::ExtDataControlManagerV1,
        ext_data_control_device_v1::ExtDataControlDeviceV1,
    ),
    Wlr(
        zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
        zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    ),
}

impl Device {
    fn source(&self, serial: u64, types: &[String], qh: &QueueHandle<Client>) -> Source {
        match self {
            Device::Ext(m, _) => {
                let s = m.create_data_source(qh, serial);
                for t in types {
                    s.offer(t.clone());
                }
                Source::Ext(s)
            }
            Device::Wlr(m, _) => {
                let s = m.create_data_source(qh, serial);
                for t in types {
                    s.offer(t.clone());
                }
                Source::Wlr(s)
            }
        }
    }

    fn set(&self, source: Option<&Source>) {
        match (self, source) {
            (Device::Ext(_, d), Some(Source::Ext(s))) => d.set_selection(Some(s)),
            (Device::Ext(_, d), None) => d.set_selection(None),
            (Device::Wlr(_, d), Some(Source::Wlr(s))) => d.set_selection(Some(s)),
            (Device::Wlr(_, d), None) => d.set_selection(None),
            _ => {}
        }
    }
}

/// The type a selection is read in: a picture if there is one, else text;
/// `None` if neither is offered or wanted.
pub fn chosen_type(offered: &[String], keeps: Keeps) -> Option<String> {
    const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/gif"];
    const TEXTS: [&str; 5] = [
        "text/plain;charset=utf-8",
        "text/plain",
        "UTF8_STRING",
        "STRING",
        "TEXT",
    ];
    if keeps.pictures {
        for want in PICTURES {
            if let Some(t) = offered.iter().find(|t| t.eq_ignore_ascii_case(want)) {
                return Some(t.clone());
            }
        }
    }
    if !keeps.text {
        return None;
    }
    for want in TEXTS {
        if let Some(t) = offered.iter().find(|t| t.eq_ignore_ascii_case(want)) {
            return Some(t.clone());
        }
    }
    offered.iter().find(|t| t.starts_with("text/plain")).cloned()
}

fn run(conn: Connection, listener: Arc<dyn Listener>, rx: Receiver<Command>, wake: OwnedFd) -> Result<(), String> {
    let (globals, mut queue) = registry_queue_init::<Client>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let mut client = Client {
        xdg_manager: globals.bind(&qh, 1..=3, ()).ok(),
        ..Client::default()
    };
    for g in globals.contents().clone_list() {
        if g.interface == "wl_output" {
            client.add_output(globals.registry(), g.name, g.version, &qh);
        }
    }
    let device = {
        let seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=7, ()).ok();
        match seat {
            Some(seat) => {
                if let Ok(m) =
                    globals.bind::<ext_data_control_manager_v1::ExtDataControlManagerV1, _, _>(&qh, 1..=1, ())
                {
                    let d = m.get_data_device(&seat, &qh, ());
                    Some(Device::Ext(m, d))
                } else if let Ok(m) =
                    globals.bind::<zwlr_data_control_manager_v1::ZwlrDataControlManagerV1, _, _>(&qh, 1..=2, ())
                {
                    let d = m.get_data_device(&seat, &qh, ());
                    Some(Device::Wlr(m, d))
                } else {
                    eprintln!("victi-shell: the compositor offers no data-control protocol: no clipboard history");
                    None
                }
            }
            None => None,
        }
    };

    let mut last_outputs: Option<Vec<OutputInfo>> = None;
    let mut ours: Option<(u64, Source, Content)> = None;
    let mut serial = 0u64;
    let mut current_offer: Option<Offer> = None;
    loop {
        queue.dispatch_pending(&mut client).map_err(|e| e.to_string())?;

        if client.outputs_changed {
            client.outputs_changed = false;
            let infos = client.output_infos();
            if last_outputs.as_ref() != Some(&infos) {
                last_outputs = Some(infos.clone());
                listener.outputs(infos);
            }
        }

        for event in std::mem::take(&mut client.clip_events) {
            match event {
                ClipEvent::Selection(offer) => {
                    if let Some(old) = current_offer.take() {
                        old.destroy();
                    }
                    let Some(offer) = offer else {
                        // Our own selection replaced by nothing is not "emptied" by somebody.
                        if ours.is_none() {
                            listener.emptied();
                        }
                        continue;
                    };
                    let offered = offer.mimes();
                    if offered.iter().any(|t| t == OWN_TYPE) {
                        current_offer = Some(offer);
                        continue;
                    }
                    match chosen_type(&offered, listener.keeps()) {
                        Some(mime) if !crate::clipboard::is_secret(&offered) => {
                            read_offer(&conn, &offer, mime, offered, listener.clone());
                        }
                        _ => listener.skipped(offered),
                    }
                    current_offer = Some(offer);
                }
                ClipEvent::Send(s, mime, fd) => {
                    if let Some((own, _, content)) = &ours
                        && *own == s
                        && (content.types.contains(&mime) || mime == OWN_TYPE)
                    {
                        let bytes = if mime == OWN_TYPE {
                            Arc::new(Vec::new())
                        } else {
                            content.bytes.clone()
                        };
                        std::thread::spawn(move || {
                            let mut f = std::fs::File::from(fd);
                            let _ = f.write_all(&bytes);
                        });
                    }
                }
                ClipEvent::Cancelled(s) => {
                    if ours.as_ref().is_some_and(|(own, _, _)| *own == s)
                        && let Some((_, source, _)) = ours.take()
                    {
                        source.destroy();
                    }
                }
                ClipEvent::Finished => {
                    eprintln!("victi-shell: the clipboard's device is gone");
                }
            }
        }

        loop {
            match rx.try_recv() {
                Ok(Command::Offer(content)) => {
                    if let Some(d) = &device {
                        serial += 1;
                        let mut types = content.types.clone();
                        types.push(OWN_TYPE.to_owned());
                        let source = d.source(serial, &types, &qh);
                        d.set(Some(&source));
                        if let Some((_, old, _)) = ours.replace((serial, source, content)) {
                            old.destroy();
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }

        conn.flush().map_err(|e| e.to_string())?;
        if let Some(guard) = queue.prepare_read() {
            let mut fds = [
                libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            // No timeout: an order pokes the pipe, and the `Watch` going
            // closes it (the order channel is then found disconnected).
            // SAFETY: two pollfds on this stack frame.
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
            if n > 0 && fds[0].revents != 0 {
                match guard.read() {
                    Ok(_) => {}
                    Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    }
                    Err(e) => return Err(e.to_string()),
                }
            } else {
                drop(guard);
            }
            if n > 0 && fds[1].revents != 0 {
                let mut sink = [0u8; 64];
                // SAFETY: reading into a local buffer from our own pipe.
                unsafe { libc::read(wake.as_raw_fd(), sink.as_mut_ptr().cast(), sink.len()) };
            }
        }
    }
}

/// Asks the owner for the selection in `mime` and reads it on a thread.
fn read_offer(conn: &Connection, offer: &Offer, mime: String, offered: Vec<String>, listener: Arc<dyn Listener>) {
    let Ok((read, write)) = pipe() else { return };
    offer.receive(&mime, write.as_fd());
    let _ = conn.flush();
    drop(write);
    let limit = crate::clipboard::MAX_ENTRY_BYTES;
    std::thread::spawn(move || {
        if let Some(bytes) = read_all(read, limit) {
            if !bytes.is_empty() {
                listener.copied(mime, bytes, offered);
            }
        } else {
            listener.skipped(offered);
        }
    });
}

/// Everything until the writer closes its end; `None` if it is more than
/// `limit` bytes or takes longer than [`READ_PATIENCE`].
fn read_all(fd: OwnedFd, limit: usize) -> Option<Vec<u8>> {
    let end = Instant::now() + READ_PATIENCE;
    let mut out = Vec::new();
    let mut file = std::fs::File::from(fd);
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let mut p = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one pollfd on this stack frame.
        if unsafe { libc::poll(&mut p, 1, left.as_millis().min(1000) as i32) } <= 0 {
            continue;
        }
        match file.read(&mut chunk) {
            Ok(0) => return Some(out),
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                if out.len() > limit {
                    return None;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_picture_is_read_before_its_text() {
        assert_eq!(
            chosen_type(&types(&["text/html", "image/png", "text/plain"]), Keeps::ALL).as_deref(),
            Some("image/png")
        );
        assert_eq!(
            chosen_type(&types(&["TEXT", "text/plain;charset=utf-8", "UTF8_STRING"]), Keeps::ALL).as_deref(),
            Some("text/plain;charset=utf-8")
        );
        assert_eq!(
            chosen_type(&types(&["text/plain;charset=iso-8859-1"]), Keeps::ALL).as_deref(),
            Some("text/plain;charset=iso-8859-1")
        );
        assert_eq!(
            chosen_type(&types(&["application/x-thing", "text/uri-list"]), Keeps::ALL),
            None
        );
    }

    #[test]
    fn what_is_not_kept_is_not_chosen() {
        let both = types(&["image/png", "text/plain"]);
        let text = Keeps {
            text: true,
            pictures: false,
        };
        let none = Keeps {
            text: false,
            pictures: false,
        };
        assert_eq!(chosen_type(&both, text).as_deref(), Some("text/plain"));
        assert_eq!(chosen_type(&types(&["image/png"]), text), None);
        assert_eq!(chosen_type(&both, none), None);
    }

    #[test]
    fn a_reader_stops_at_its_limit() {
        let (r, w) = pipe().unwrap();
        let writer = std::thread::spawn(move || {
            let mut f = std::fs::File::from(w);
            let _ = f.write_all(&[7u8; 5000]);
        });
        assert!(read_all(r, 1000).is_none());
        writer.join().unwrap();
        let (r, w) = pipe().unwrap();
        std::thread::spawn(move || {
            let mut f = std::fs::File::from(w);
            f.write_all(b"hello").unwrap();
        });
        assert_eq!(read_all(r, 1000).as_deref(), Some(&b"hello"[..]));
    }
}
