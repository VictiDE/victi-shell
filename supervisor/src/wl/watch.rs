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
//! listener can put an entry on the clipboard ([`Watch::offer`]): this
//! connection then owns the selection and serves it as long as nobody
//! copies something else. Its offers carry a type of their own
//! ([`OWN_TYPE`]), so what it offers is not read back as new. When the
//! owner of a selection goes away, the listener hears it with the
//! selection's number and asks for its entry back ([`Watch::restore`]),
//! which is put back only if nothing happened to the clipboard since
//! (`selection.rs`).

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

use super::selection::{After, Seen, Selection};
use super::{Client, ClipEvent, Offer, OutputInfo, Source};

/// Offered with everything the shell puts on the clipboard.
pub const OWN_TYPE: &str = "application/x-victi-shell-clipboard";

/// How long an empty clipboard stays empty before its last entry is put
/// back: a program that copies just as another quits (the usual race) has
/// made its copy by then, and the restore is not made.
const RESTORE_AFTER: Duration = Duration::from_millis(60);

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
    /// The selection of generation `generation` was read: in `mime`, out of the
    /// `offered` types.
    fn copied(&self, generation: u64, mime: String, bytes: Vec<u8>, offered: Vec<String>);
    /// The selection of generation `generation` is not kept: the types it was
    /// offered in say it is secret (a password manager's), no type of it is
    /// kept, or it could not be read.
    fn skipped(&self, generation: u64, offered: Vec<String>);
    /// The clipboard is empty since `since`: its owner went away, and its
    /// selection was `of`. [`Watch::restore`] with `since` puts back what
    /// it had copied, unless the clipboard changed meanwhile.
    fn emptied(&self, since: u64, of: u64);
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
    Restore(u64, Content),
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

    /// Puts `content` back on a clipboard that is empty since generation
    /// `since` ([`Listener::emptied`]): only if it still is, and nothing
    /// else happened to it since.
    pub fn restore(&self, since: u64, content: Content) {
        let _ = self.tx.send(Command::Restore(since, content));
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
    let mut selection: Selection<Content> = Selection::default();
    // A restore on its way: for the empty selection of that number, not
    // before that time, then after the answer to that sync.
    let mut restoring: Option<(u64, Instant, Option<u64>)> = None;
    let mut syncs = 0u64;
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
                        // Its owner went: the listener may want it back.
                        if let After::Emptied { since, of } = selection.seen(Seen::Nothing) {
                            listener.emptied(since, of);
                        }
                        continue;
                    };
                    let offered = offer.mimes();
                    if offered.iter().any(|t| t == OWN_TYPE) {
                        if let After::Replaced { theirs } = selection.seen(Seen::Ours) {
                            eprintln!(
                                "victi-shell: the clipboard: the entry put back after its program quit replaced a copy made in that moment (selection {theirs}): the compositor took the copy first, and data-control cannot put back only if still empty"
                            );
                        }
                        current_offer = Some(offer);
                        continue;
                    }
                    selection.seen(Seen::Theirs);
                    let generation = selection.generation();
                    match chosen_type(&offered, listener.keeps()) {
                        Some(mime) if !crate::clipboard::is_secret(&offered) => {
                            read_offer(&conn, &offer, generation, mime, offered, listener.clone());
                        }
                        _ => listener.skipped(generation, offered),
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

        let mut set = |content: Content, ours: &mut Option<(u64, Source, Content)>| {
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
        };
        loop {
            match rx.try_recv() {
                Ok(Command::Offer(content)) => {
                    selection.offered();
                    set(content, &mut ours);
                }
                Ok(Command::Restore(since, content)) => {
                    if !selection.restore(since, content) {
                        crate::debug!("the clipboard changed since it went empty ({since}): nothing put back");
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        // A restore: a moment after the clipboard went empty, then a round
        // trip (everything the compositor took before it, a copy too, has
        // come back by its answer, held in no buffer of the compositor's),
        // then what came meanwhile read, and only if nothing did, the set.
        let mut wait: Option<Duration> = None;
        match (selection.waiting_since(), restoring) {
            (None, _) => restoring = None,
            (Some(since), Some((s, _, _))) if s != since => restoring = None,
            _ => {}
        }
        if let Some(since) = selection.waiting_since() {
            let (_, not_before, sync) = restoring.get_or_insert((since, Instant::now() + RESTORE_AFTER, None));
            let now = Instant::now();
            if now < *not_before {
                wait = Some(*not_before - now);
            } else if sync.is_none() {
                syncs += 1;
                conn.display().sync(&qh, syncs);
                *sync = Some(syncs);
            } else if sync.is_some_and(|n| client.synced >= n) {
                drain(&conn, &mut queue, &mut client)?;
                if !client.clip_events.is_empty() {
                    continue;
                }
                restoring = None;
                if let Some(content) = selection.due() {
                    crate::debug!("the clipboard is empty since its program quit: its last entry put back");
                    set(content, &mut ours);
                }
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
            // No timeout but a restore's moment: an order pokes the pipe,
            // and the `Watch` going closes it (the order channel is then
            // found disconnected).
            // SAFETY: two pollfds on this stack frame.
            let timeout = wait.map_or(-1, |w| w.as_millis().clamp(1, 1000) as i32);
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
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

/// What has come from the compositor and not been read yet, read and
/// dispatched now, without waiting.
fn drain(conn: &Connection, queue: &mut wayland_client::EventQueue<Client>, client: &mut Client) -> Result<(), String> {
    conn.flush().map_err(|e| e.to_string())?;
    queue.dispatch_pending(client).map_err(|e| e.to_string())?;
    if let Some(guard) = queue.prepare_read() {
        let mut p = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one pollfd on this stack frame; no waiting.
        if unsafe { libc::poll(&mut p, 1, 0) } > 0 {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.to_string()),
            }
        } else {
            drop(guard);
        }
    }
    queue.dispatch_pending(client).map_err(|e| e.to_string())?;
    Ok(())
}

/// Asks the owner for the selection (of generation `generation`) in `mime` and
/// reads it on a thread; the listener hears of it either way.
fn read_offer(
    conn: &Connection,
    offer: &Offer,
    generation: u64,
    mime: String,
    offered: Vec<String>,
    listener: Arc<dyn Listener>,
) {
    let Ok((read, write)) = pipe() else {
        listener.skipped(generation, offered);
        return;
    };
    offer.receive(&mime, write.as_fd());
    let _ = conn.flush();
    drop(write);
    let limit = crate::clipboard::MAX_ENTRY_BYTES;
    std::thread::spawn(move || match read_all(read, limit) {
        Some(bytes) if !bytes.is_empty() => listener.copied(generation, mime, bytes, offered),
        _ => listener.skipped(generation, offered),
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
