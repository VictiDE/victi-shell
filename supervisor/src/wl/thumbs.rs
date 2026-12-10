//! Live window thumbnails for plugins' popups (`crate::plugins::thumbs`):
//! one capture session per window through `ext-image-copy-capture-v1`, by
//! the window's `ext-foreign-toplevel-list-v1` handle, on a connection and
//! a thread of their own that exist only while some thumbnail is wanted.
//!
//! - **What it costs at rest: nothing.** No thread, no connection while no
//!   popup with thumbnails is open; while one is, the thread sleeps in
//!   `poll` on the connection and a pipe for orders, and a window that does
//!   not change sends nothing (the compositor answers a frame only once the
//!   window was damaged since the last one).
//! - **Rate**: a window's next frame is asked for no sooner than
//!   [`PERIOD`] after the last one came: at most four pictures a second.
//! - **Size**: each frame is made at most [`victi_config::plugin::manifest::THUMBNAIL_SIDE`]
//!   pixels on its longest side here, from the shared memory, before
//!   anything else sees it ([`downscale`]); the full-size frame never leaves
//!   this thread.
//! - What is captured is the caller's to decide (the plugin's grant, the
//!   lock, secret windows: `crate::plugins::thumbs::plan`): this thread
//!   captures exactly the identifiers it is given and drops a session as
//!   soon as its identifier is no longer among them.

use std::collections::HashMap;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_shm;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1;
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1, ext_image_capture_source_v1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1, ext_image_copy_capture_manager_v1, ext_image_copy_capture_session_v1,
};

use super::shm::ShmBuffer;
use super::{Client, Job};
use crate::picture::Image;

/// The least time between two pictures of one window.
pub const PERIOD: Duration = Duration::from_millis(1000 / victi_config::plugin::manifest::THUMBNAIL_RATE as u64);
/// How long a session that failed waits before it is made again, and how
/// many times in a row it may fail before it is left until the set changes.
const RETRY: Duration = Duration::from_secs(1);
const MAX_FAILS: u32 = 5;

/// The capture thread, while it runs: dropping it ends the thread and its
/// connection.
pub struct Worker {
    tx: Sender<Vec<String>>,
    wake: OwnedFd,
}

impl Worker {
    /// The windows to capture now, by their `ext-foreign-toplevel-list-v1`
    /// identifiers; the rest are let go at once.
    pub fn set(&self, ids: Vec<String>) {
        let _ = self.tx.send(ids);
        // SAFETY: one byte into the pipe this value owns.
        unsafe { libc::write(self.wake.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
    }
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 fills the array with two descriptors we then own.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just made, owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// What is done with each picture made: the window's capture identifier
/// and the picture.
pub type OnFrame = Box<dyn Fn(&str, Image) + Send>;

/// Starts the thread; `frame` hears each picture (the identifier, the
/// picture already made small). `None` without a display.
pub fn start(frame: OnFrame) -> Option<Worker> {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("victi-shell: no Wayland display for window thumbnails: {e}");
            return None;
        }
    };
    let (wake_r, wake_w) = pipe().ok()?;
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("thumbnails".into())
        .spawn(move || {
            if let Err(e) = run(conn, rx, wake_r, frame) {
                eprintln!("victi-shell: window thumbnails: {e}");
            }
        })
        .ok()?;
    Some(Worker { tx, wake: wake_w })
}

/// A picture of `w` × `h` pixels in shared memory (`XRGB8888` or
/// `ARGB8888`: B, G, R, A in memory), made at most `side` pixels on its
/// longest side: each pixel the average of the ones it covers. Never larger
/// than it was.
pub fn downscale(buf: &[u8], w: u32, h: u32, stride: usize, side: u32, opaque: bool) -> Image {
    let scale = (f64::from(side) / f64::from(w.max(h).max(1))).min(1.0);
    let ow = ((f64::from(w) * scale).round() as u32).max(1);
    let oh = ((f64::from(h) * scale).round() as u32).max(1);
    let mut out = vec![0u8; ow as usize * oh as usize * 4];
    for oy in 0..oh {
        let y0 = (u64::from(oy) * u64::from(h) / u64::from(oh)) as u32;
        let y1 = ((u64::from(oy + 1) * u64::from(h)).div_ceil(u64::from(oh)) as u32).clamp(y0 + 1, h.max(1));
        for ox in 0..ow {
            let x0 = (u64::from(ox) * u64::from(w) / u64::from(ow)) as u32;
            let x1 = ((u64::from(ox + 1) * u64::from(w)).div_ceil(u64::from(ow)) as u32).clamp(x0 + 1, w.max(1));
            let mut sum = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1 {
                let row = y as usize * stride;
                for x in x0..x1 {
                    let i = row + x as usize * 4;
                    if let Some(p) = buf.get(i..i + 4) {
                        sum[0] += u64::from(p[2]);
                        sum[1] += u64::from(p[1]);
                        sum[2] += u64::from(p[0]);
                        sum[3] += if opaque { 255 } else { u64::from(p[3]) };
                        n += 1;
                    }
                }
            }
            let o = (oy as usize * ow as usize + ox as usize) * 4;
            for c in 0..4 {
                out[o + c] = sum[c].checked_div(n).unwrap_or(0) as u8;
            }
        }
    }
    Image::new(ow, oh, out)
}

/// One window being captured.
struct Session {
    job: usize,
    source: ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    session: ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
    buffer: Option<(ShmBuffer, u32, u32, bool)>,
    frame: Option<ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1>,
    /// No frame is asked for before then.
    next: Instant,
}

impl Session {
    fn end(self) {
        if let Some(f) = self.frame {
            f.destroy();
        }
        self.session.destroy();
        self.source.destroy();
        if let Some((b, ..)) = self.buffer {
            b.buffer.destroy();
        }
    }
}

fn run(conn: Connection, rx: Receiver<Vec<String>>, wake: OwnedFd, frame: OnFrame) -> Result<(), String> {
    let (globals, mut queue) = registry_queue_init::<Client>(&conn).map_err(|e| e.to_string())?;
    let qh: QueueHandle<Client> = queue.handle();
    let mut client = Client::default();
    let shm: wl_shm::WlShm = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "the compositor has no wl_shm")?;
    let copy: ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "the compositor does not offer ext-image-copy-capture-v1")?;
    let sources: ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1 =
        globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "the compositor cannot capture a window alone")?;
    let _list: ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "the compositor does not offer ext-foreign-toplevel-list-v1")?;
    queue.roundtrip(&mut client).map_err(|e| e.to_string())?;

    let side = victi_config::plugin::manifest::THUMBNAIL_SIDE;
    let mut wanted: Vec<String> = Vec::new();
    let mut sessions: HashMap<String, Session> = HashMap::new();
    let mut fails: HashMap<String, (u32, Instant)> = HashMap::new();
    loop {
        queue.dispatch_pending(&mut client).map_err(|e| e.to_string())?;
        loop {
            match rx.try_recv() {
                Ok(ids) => {
                    if ids != wanted {
                        fails.clear();
                    }
                    wanted = ids;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        let now = Instant::now();
        // Let go of what is no longer wanted, or whose window went.
        let closed = |id: &str, c: &Client| {
            c.toplevels
                .iter()
                .find(|t| t.info.identifier == id)
                .is_none_or(|t| t.closed)
        };
        let gone: Vec<String> = sessions
            .keys()
            .filter(|id| !wanted.contains(id) || closed(id, &client))
            .cloned()
            .collect();
        for id in gone {
            if let Some(s) = sessions.remove(&id) {
                s.end();
            }
        }
        // A session for each wanted window that has none.
        for id in &wanted {
            if sessions.contains_key(id) {
                continue;
            }
            if fails.get(id).is_some_and(|(n, at)| *n >= MAX_FAILS || now < *at) {
                continue;
            }
            let Some(handle) = client
                .toplevels
                .iter()
                .find(|t| t.info.identifier == *id && !t.closed)
                .map(|t| t.handle.clone())
            else {
                continue;
            };
            let source: ext_image_capture_source_v1::ExtImageCaptureSourceV1 = sources.create_source(&handle, &qh, ());
            let job = client.jobs.len();
            client.jobs.push(Job::default());
            let session = copy.create_session(&source, ext_image_copy_capture_manager_v1::Options::empty(), &qh, job);
            sessions.insert(
                id.clone(),
                Session {
                    job,
                    source,
                    session,
                    buffer: None,
                    frame: None,
                    next: now,
                },
            );
        }
        // Frames that came, frames that failed, frames to ask for.
        let mut failed: Vec<String> = Vec::new();
        for (id, s) in sessions.iter_mut() {
            let j = &mut client.jobs[s.job];
            if j.stopped {
                failed.push(id.clone());
                continue;
            }
            if s.frame.is_some() && j.failed.is_some() {
                // A size that changed: a new buffer and a new frame at once;
                // anything else: the session is made again later.
                let resized =
                    matches!((&s.buffer, j.size), (Some((_, w, h, _)), Some((nw, nh))) if (*w, *h) != (nw, nh));
                if let Some(f) = s.frame.take() {
                    f.destroy();
                }
                j.failed = None;
                if !resized {
                    failed.push(id.clone());
                }
                continue;
            }
            if s.frame.is_some() && j.ready {
                if let Some(f) = s.frame.take() {
                    f.destroy();
                }
                j.ready = false;
                if let Some((buffer, w, h, opaque)) = &s.buffer {
                    frame(id, downscale(buffer.bytes(), *w, *h, buffer.stride, side, *opaque));
                }
                s.next = now + PERIOD;
                fails.remove(id);
                continue;
            }
            if s.frame.is_some() || !j.constraints || now < s.next {
                continue;
            }
            let Some((w, h)) = j.size else { continue };
            if !s.buffer.as_ref().is_some_and(|(_, bw, bh, _)| (*bw, *bh) == (w, h)) {
                let (format, opaque) = if j.formats.contains(&wl_shm::Format::Xrgb8888) {
                    (wl_shm::Format::Xrgb8888, true)
                } else if j.formats.contains(&wl_shm::Format::Argb8888) {
                    (wl_shm::Format::Argb8888, false)
                } else {
                    failed.push(id.clone());
                    continue;
                };
                if let Some((old, ..)) = s.buffer.take() {
                    old.buffer.destroy();
                }
                match ShmBuffer::new(&shm, w, h, format, &qh) {
                    Ok(b) => s.buffer = Some((b, w, h, opaque)),
                    Err(_) => {
                        failed.push(id.clone());
                        continue;
                    }
                }
            }
            let Some((buffer, w, h, _)) = &s.buffer else { continue };
            j.ready = false;
            j.failed = None;
            let f = s.session.create_frame(&qh, s.job);
            f.attach_buffer(&buffer.buffer);
            f.damage_buffer(0, 0, *w as i32, *h as i32);
            f.capture();
            s.frame = Some(f);
        }
        for id in failed {
            if let Some(s) = sessions.remove(&id) {
                s.end();
            }
            let e = fails.entry(id).or_insert((0, now));
            e.0 += 1;
            e.1 = now + RETRY;
        }
        conn.flush().map_err(|e| e.to_string())?;

        // Sleep until the compositor says something, an order comes, or the
        // next frame of a window may be asked for.
        let due = sessions
            .values()
            .filter(|s| s.frame.is_none() && client.jobs[s.job].constraints)
            .map(|s| s.next)
            .chain(
                fails
                    .iter()
                    .filter(|&(id, &(n, _))| n < MAX_FAILS && wanted.contains(id) && !sessions.contains_key(id))
                    .map(|(_, &(_, at))| at),
            )
            .min();
        let timeout = due.map_or(-1, |t| {
            let left = t.saturating_duration_since(Instant::now());
            left.as_millis().clamp(1, 60_000) as i32
        });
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
            // SAFETY: two pollfds on this stack frame.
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
                if fds[1].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                    // The `Worker` is gone: nothing is wanted any more.
                    for (_, s) in sessions.drain() {
                        s.end();
                    }
                    let _ = conn.flush();
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame is made at most 320 pixels on its longest side, keeps its
    /// proportions, is never made larger, and each pixel is the average of
    /// those it covers (B, G, R in memory become R, G, B).
    #[test]
    fn a_frame_is_made_small_and_averaged() {
        let (w, h) = (1920u32, 1080u32);
        let stride = w as usize * 4;
        let mut buf = vec![0u8; stride * h as usize];
        // Left half red, right half blue (in memory: B, G, R, X).
        for y in 0..h as usize {
            for x in 0..w as usize {
                let i = y * stride + x * 4;
                if x < w as usize / 2 {
                    buf[i + 2] = 255;
                } else {
                    buf[i] = 255;
                }
            }
        }
        let img = downscale(&buf, w, h, stride, 320, true);
        assert_eq!((img.width, img.height), (320, 180));
        assert_eq!(&img.rgba[0..4], &[255, 0, 0, 255]);
        let last = (img.width as usize - 1) * 4;
        assert_eq!(&img.rgba[last..last + 4], &[0, 0, 255, 255]);
        let small = downscale(&buf[..stride * 10], 100, 10, stride, 320, true);
        assert_eq!((small.width, small.height), (100, 10));
        let tall = downscale(&buf, 200, 1000, stride, 320, true);
        assert_eq!((tall.width, tall.height), (64, 320));
    }

    #[test]
    fn at_most_four_a_second() {
        assert!(PERIOD >= Duration::from_millis(250));
    }
}
