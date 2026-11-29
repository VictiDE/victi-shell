//! Screenshots through `ext-image-copy-capture-v1`, on a connection made for
//! the occasion: every output at once (the freeze frame a region or a window
//! is picked over), or one window alone by its `ext-foreign-toplevel-list-v1`
//! identifier. Frames go into shared memory and come back upright, as RGBA.

use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalList, registry_queue_init};
use wayland_client::protocol::wl_shm;
use wayland_client::{Connection, EventQueue, QueueHandle};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1;
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1, ext_image_capture_source_v1,
    ext_output_image_capture_source_manager_v1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_manager_v1, ext_image_copy_capture_session_v1,
};

use super::shm::ShmBuffer;
use super::{Client, Job, OutputInfo, ToplevelInfo, Transform, upright};
use crate::picture::Image;

/// How long the compositor gets to hand over a frame.
const PATIENCE: Duration = Duration::from_secs(5);

/// Every output as it is now, and the windows there are.
pub struct Snapshot {
    pub outputs: Vec<(OutputInfo, Image)>,
    pub windows: Vec<ToplevelInfo>,
}

struct Link {
    conn: Connection,
    queue: EventQueue<Client>,
    globals: GlobalList,
    client: Client,
}

impl Link {
    fn open() -> Result<Link, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland display: {e}"))?;
        let (globals, queue) = registry_queue_init::<Client>(&conn).map_err(|e| format!("the registry: {e}"))?;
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
        let mut link = Link {
            conn,
            queue,
            globals,
            client,
        };
        link.roundtrip()?;
        link.roundtrip()?;
        Ok(link)
    }

    fn qh(&self) -> QueueHandle<Client> {
        self.queue.handle()
    }

    fn roundtrip(&mut self) -> Result<(), String> {
        self.queue
            .roundtrip(&mut self.client)
            .map(|_| ())
            .map_err(|e| format!("the compositor went away: {e}"))
    }

    /// Dispatches until `done` holds, or fails once `deadline` has passed.
    fn until(&mut self, deadline: Instant, done: impl Fn(&Client) -> bool) -> Result<(), String> {
        loop {
            self.queue
                .dispatch_pending(&mut self.client)
                .map_err(|e| format!("the compositor went away: {e}"))?;
            if done(&self.client) {
                return Ok(());
            }
            self.conn
                .flush()
                .map_err(|e| format!("the compositor went away: {e}"))?;
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("the compositor did not hand over the frame in time".into());
            }
            if let Some(guard) = self.queue.prepare_read() {
                let mut p = libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: one pollfd that lives on this stack frame.
                let n = unsafe { libc::poll(&mut p, 1, left.as_millis().min(1000) as i32) };
                if n > 0 {
                    match guard.read() {
                        Ok(_) => {}
                        Err(wayland_client::backend::WaylandError::Io(e))
                            if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(e) => return Err(format!("the compositor went away: {e}")),
                    }
                }
            }
        }
    }

    fn managers(
        &self,
    ) -> Result<
        (
            wl_shm::WlShm,
            ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1,
        ),
        String,
    > {
        let qh = self.qh();
        let shm = self
            .globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "the compositor has no wl_shm")?;
        let copy = self
            .globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "the compositor does not offer ext-image-copy-capture-v1, which screenshots need")?;
        Ok((shm, copy))
    }

    /// Captures every source at once; the frames come back in their order.
    fn capture(
        &mut self,
        sources: &[(ext_image_capture_source_v1::ExtImageCaptureSourceV1, Transform)],
    ) -> Result<Vec<Image>, String> {
        let (shm, copy) = self.managers()?;
        let qh = self.qh();
        let first = self.client.jobs.len();
        let sessions: Vec<ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1> = sources
            .iter()
            .enumerate()
            .map(|(i, (source, _))| {
                self.client.jobs.push(Job::default());
                copy.create_session(
                    source,
                    ext_image_copy_capture_manager_v1::Options::empty(),
                    &qh,
                    first + i,
                )
            })
            .collect();
        let jobs = first..first + sources.len();
        let deadline = Instant::now() + PATIENCE;
        let all_described = {
            let jobs = jobs.clone();
            move |c: &Client| {
                jobs.clone()
                    .all(|j| c.jobs[j].constraints || c.jobs[j].failed.is_some())
            }
        };
        self.until(deadline, all_described)?;
        let mut buffers = Vec::new();
        let mut frames = Vec::new();
        for (i, session) in sessions.iter().enumerate() {
            let job = &self.client.jobs[first + i];
            if let Some(e) = &job.failed {
                return Err(e.clone());
            }
            let (w, h) = job.size.ok_or("the compositor gave no buffer size")?;
            let (format, opaque) = if job.formats.contains(&wl_shm::Format::Xrgb8888) {
                (wl_shm::Format::Xrgb8888, true)
            } else if job.formats.contains(&wl_shm::Format::Argb8888) {
                (wl_shm::Format::Argb8888, false)
            } else {
                return Err("the compositor offers no 8-bit shared-memory format for the capture".into());
            };
            let buffer = ShmBuffer::new(&shm, w, h, format, &qh)?;
            let frame = session.create_frame(&qh, first + i);
            frame.attach_buffer(&buffer.buffer);
            frame.damage_buffer(0, 0, w as i32, h as i32);
            frame.capture();
            buffers.push((buffer, w, h, opaque));
            frames.push(frame);
        }
        let all_done = {
            let jobs = jobs.clone();
            move |c: &Client| jobs.clone().all(|j| c.jobs[j].ready || c.jobs[j].failed.is_some())
        };
        let waited = self.until(deadline, all_done);
        let mut out = Vec::new();
        for (i, (buffer, w, h, opaque)) in buffers.iter().enumerate() {
            let job = &self.client.jobs[first + i];
            if let Some(e) = &job.failed {
                return Err(e.clone());
            }
            waited.clone()?;
            let transform = job.transform.unwrap_or(sources[i].1);
            let (uw, uh, rgba) = upright::upright(buffer.bytes(), *w, *h, buffer.stride, transform, *opaque);
            out.push(Image::new(uw, uh, rgba));
        }
        for f in frames {
            f.destroy();
        }
        for s in sessions {
            s.destroy();
        }
        for (s, _) in sources {
            s.destroy();
        }
        let _ = self.conn.flush();
        Ok(out)
    }

    fn toplevels(&mut self) -> Result<Option<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1>, String> {
        let qh = self.qh();
        let Ok(list) = self
            .globals
            .bind::<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, _, _>(&qh, 1..=1, ())
        else {
            return Ok(None);
        };
        self.roundtrip()?;
        self.roundtrip()?;
        Ok(Some(list))
    }
}

/// Every output, captured at once, and the windows of the toplevel list.
pub fn snapshot() -> Result<Snapshot, String> {
    let mut link = Link::open()?;
    let qh = link.qh();
    let manager: ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1 = link
        .globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "the compositor does not offer ext-output-image-capture-source-manager-v1")?;
    let infos: Vec<(OutputInfo, ext_image_capture_source_v1::ExtImageCaptureSourceV1)> = link
        .client
        .outputs
        .iter()
        .filter_map(|o| o.info().map(|i| (i, manager.create_source(&o.wl, &qh, ()))))
        .collect();
    if infos.is_empty() {
        return Err("the compositor names no output".into());
    }
    let sources: Vec<_> = infos.iter().map(|(i, s)| (s.clone(), i.transform)).collect();
    let images = link.capture(&sources)?;
    let windows = match link.toplevels()? {
        Some(_) => link
            .client
            .toplevels
            .iter()
            .filter(|t| !t.closed && !t.info.identifier.is_empty())
            .map(|t| t.info.clone())
            .collect(),
        None => Vec::new(),
    };
    Ok(Snapshot {
        outputs: infos.into_iter().map(|(i, _)| i).zip(images).collect(),
        windows,
    })
}

/// One window alone, as its client drew it (without the window manager's
/// frame), by its identifier.
pub fn window(identifier: &str) -> Result<Image, String> {
    let mut link = Link::open()?;
    if link.toplevels()?.is_none() {
        return Err("the compositor does not offer ext-foreign-toplevel-list-v1".into());
    }
    let qh = link.qh();
    let manager: ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1 =
        link.globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "the compositor cannot capture a window alone")?;
    let handle = link
        .client
        .toplevels
        .iter()
        .find(|t| t.info.identifier == identifier && !t.closed)
        .map(|t| t.handle.clone())
        .ok_or_else(|| format!("no window {identifier}"))?;
    let source = manager.create_source(&handle, &qh, ());
    link.capture(&[(source, Transform::Normal)])?
        .pop()
        .ok_or_else(|| "no frame".to_owned())
}
