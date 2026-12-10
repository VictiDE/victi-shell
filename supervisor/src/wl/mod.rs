//! The supervisor's own Wayland client: what scaena's services do not offer
//! a scene, done once here for the whole shell.
//!
//! - the outputs as the compositor describes them (`wl_output` 4 and
//!   `xdg_output`): connector name, mode in pixels, transform, logical place
//!   and size, which the wallpaper needs to scale a picture to each output's
//!   own pixels ([`watch`]);
//! - screenshots through `ext-image-copy-capture-v1`: an output, or a window
//!   by its `ext-foreign-toplevel-list-v1` handle, into shared memory, turned
//!   upright ([`capture`]);
//! - the clipboard history's manager, through `ext-data-control-v1` (or
//!   `wlr-data-control-unstable-v1` where only that is offered): every new
//!   selection read, and a chosen entry offered again ([`watch`]).
//!
//! - the night light: `wlr-gamma-control` ramps on every output
//!   ([`gamma`]), on a connection of its own that lives as long as the
//!   shell, so the ramps go when the supervisor does.
//!
//! Captures use a connection of their own, made for the occasion; the
//! outputs and the clipboard share one that lives as long as the shell.

pub mod capture;
pub mod gamma;
pub mod selection;
mod shm;
pub mod thumbs;
pub mod upright;
pub mod watch;

use std::os::fd::OwnedFd;
use std::sync::Mutex;

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::{wl_buffer, wl_callback, wl_output, wl_registry, wl_seat, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1, ext_data_control_manager_v1, ext_data_control_offer_v1, ext_data_control_source_v1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1, ext_foreign_toplevel_list_v1,
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1, ext_image_capture_source_v1,
    ext_output_image_capture_source_manager_v1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1, ext_image_copy_capture_manager_v1, ext_image_copy_capture_session_v1,
};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1, zwlr_data_control_manager_v1, zwlr_data_control_offer_v1, zwlr_data_control_source_v1,
};

pub use upright::Transform;

/// An output as the compositor describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputInfo {
    /// The connector name (`DP-1`), as metator names outputs too.
    pub name: String,
    /// The current mode, in pixels, as the panel scans out (before the transform).
    pub mode: (i32, i32),
    pub transform: Transform,
    /// Where it is in the layout and how big, in logical pixels (`xdg_output`).
    pub logical: (i32, i32, i32, i32),
    /// The monitor's make and model, as `wl_output.geometry` says them
    /// (the desktop widgets know a monitor by them).
    pub make: String,
    pub model: String,
}

impl OutputInfo {
    /// Its size in pixels as it is seen: the mode, turned by the transform.
    /// A picture for it at this size is drawn pixel for pixel, at any scale.
    pub fn upright_pixels(&self) -> (u32, u32) {
        let (w, h) = (self.mode.0.max(1) as u32, self.mode.1.max(1) as u32);
        if self.transform.swaps_sides() { (h, w) } else { (w, h) }
    }
}

/// What is known of one `wl_output` while it is being described.
pub(crate) struct Output {
    pub global: u32,
    pub wl: wl_output::WlOutput,
    xdg: Option<zxdg_output_v1::ZxdgOutputV1>,
    name: String,
    mode: (i32, i32),
    transform: Transform,
    logical_pos: Option<(i32, i32)>,
    logical_size: Option<(i32, i32)>,
    make: String,
    model: String,
}

impl Output {
    pub fn info(&self) -> Option<OutputInfo> {
        if self.name.is_empty() || self.mode.0 <= 0 {
            return None;
        }
        let (x, y) = self.logical_pos.unwrap_or((0, 0));
        let (w, h) = self.logical_size.unwrap_or_else(|| {
            let (w, h) = (self.mode.0, self.mode.1);
            if self.transform.swaps_sides() { (h, w) } else { (w, h) }
        });
        Some(OutputInfo {
            name: self.name.clone(),
            mode: self.mode,
            transform: self.transform,
            logical: (x, y, w, h),
            make: self.make.clone(),
            model: self.model.clone(),
        })
    }
}

/// A window of `ext-foreign-toplevel-list-v1`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToplevelInfo {
    /// The compositor's identifier, which metator calls `window`.
    pub identifier: String,
    pub title: String,
    pub app_id: String,
}

pub(crate) struct Toplevel {
    pub handle: ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
    pub info: ToplevelInfo,
    pub closed: bool,
}

/// One capture going on: what the session said, and how the frame ended.
#[derive(Default)]
pub(crate) struct Job {
    pub size: Option<(u32, u32)>,
    pub formats: Vec<wl_shm::Format>,
    pub constraints: bool,
    pub transform: Option<Transform>,
    pub ready: bool,
    pub failed: Option<String>,
    /// The session was stopped (its window went).
    pub stopped: bool,
}

/// The data offered with one selection: its types, as they are announced.
#[derive(Default)]
pub(crate) struct OfferData(pub Mutex<Vec<String>>);

/// A selection offered to the manager, from either protocol.
#[derive(Clone)]
pub(crate) enum Offer {
    Ext(ext_data_control_offer_v1::ExtDataControlOfferV1),
    Wlr(zwlr_data_control_offer_v1::ZwlrDataControlOfferV1),
}

impl Offer {
    pub fn mimes(&self) -> Vec<String> {
        let data = match self {
            Offer::Ext(o) => o.data::<OfferData>(),
            Offer::Wlr(o) => o.data::<OfferData>(),
        };
        data.map(|d| d.0.lock().unwrap().clone()).unwrap_or_default()
    }

    pub fn receive(&self, mime: &str, fd: std::os::fd::BorrowedFd<'_>) {
        match self {
            Offer::Ext(o) => o.receive(mime.to_owned(), fd),
            Offer::Wlr(o) => o.receive(mime.to_owned(), fd),
        }
    }

    pub fn destroy(&self) {
        match self {
            Offer::Ext(o) => o.destroy(),
            Offer::Wlr(o) => o.destroy(),
        }
    }
}

/// The manager's own selection, from either protocol.
pub(crate) enum Source {
    Ext(ext_data_control_source_v1::ExtDataControlSourceV1),
    Wlr(zwlr_data_control_source_v1::ZwlrDataControlSourceV1),
}

impl Source {
    pub fn destroy(&self) {
        match self {
            Source::Ext(s) => s.destroy(),
            Source::Wlr(s) => s.destroy(),
        }
    }
}

/// What a data-control device says, for whoever runs the clipboard.
pub(crate) enum ClipEvent {
    /// A new selection (`None`: the clipboard was emptied, or its owner left).
    Selection(Option<Offer>),
    /// Our own source is asked for its data in this type.
    Send(u64, String, OwnedFd),
    /// Our own source was replaced by somebody else's.
    Cancelled(u64),
    /// The device is gone (the seat went away).
    Finished,
}

/// The one state every connection of the supervisor uses; each binds only
/// what it needs.
#[derive(Default)]
pub struct Client {
    pub(crate) outputs: Vec<Output>,
    pub(crate) xdg_manager: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1>,
    pub(crate) outputs_changed: bool,
    pub(crate) toplevels: Vec<Toplevel>,
    pub(crate) jobs: Vec<Job>,
    pub(crate) clip_events: Vec<ClipEvent>,
    /// The last `wl_display.sync` answered (its number).
    pub(crate) synced: u64,
}

impl Client {
    /// Binds a `wl_output` global (and its `xdg_output`, if the manager is there).
    pub(crate) fn add_output(
        &mut self,
        registry: &wl_registry::WlRegistry,
        global: u32,
        version: u32,
        qh: &QueueHandle<Client>,
    ) {
        let wl = registry.bind::<wl_output::WlOutput, _, _>(global, version.min(4), qh, global);
        let xdg = self.xdg_manager.as_ref().map(|m| m.get_xdg_output(&wl, qh, global));
        self.outputs.push(Output {
            global,
            wl,
            xdg,
            name: String::new(),
            mode: (0, 0),
            transform: Transform::Normal,
            logical_pos: None,
            logical_size: None,
            make: String::new(),
            model: String::new(),
        });
        self.outputs_changed = true;
    }

    /// The outputs that are fully described, in the order they came.
    pub fn output_infos(&self) -> Vec<OutputInfo> {
        self.outputs.iter().filter_map(Output::info).collect()
    }

    fn output_mut(&mut self, global: u32) -> Option<&mut Output> {
        self.outputs.iter_mut().find(|o| o.global == global)
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Client {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => state.add_output(registry, name, version, qh),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = state.outputs.iter().position(|o| o.global == name) {
                    let o = state.outputs.remove(i);
                    if let Some(x) = o.xdg {
                        x.destroy();
                    }
                    if o.wl.version() >= 3 {
                        o.wl.release();
                    }
                    state.outputs_changed = true;
                }
            }
            _ => {}
        }
    }
}

/// A `wl_display.sync` answered: everything the compositor sent before it has come.
impl Dispatch<wl_callback::WlCallback, u64> for Client {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        n: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.synced = state.synced.max(*n);
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for Client {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        global: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = state.output_mut(*global) else { return };
        match event {
            wl_output::Event::Geometry {
                transform, make, model, ..
            } => {
                if let WEnum::Value(t) = transform {
                    o.transform = Transform::from_wl(t);
                }
                o.make = make;
                o.model = model;
            }
            wl_output::Event::Mode {
                flags, width, height, ..
            } => {
                if let WEnum::Value(f) = flags
                    && f.contains(wl_output::Mode::Current)
                {
                    o.mode = (width, height);
                }
            }
            wl_output::Event::Name { name } => o.name = name,
            wl_output::Event::Done => state.outputs_changed = true,
            _ => {}
        }
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, u32> for Client {
    fn event(
        state: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        global: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = state.output_mut(*global) else { return };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => o.logical_pos = Some((x, y)),
            zxdg_output_v1::Event::LogicalSize { width, height } => o.logical_size = Some((width, height)),
            zxdg_output_v1::Event::Name { name } if o.name.is_empty() => o.name = name,
            zxdg_output_v1::Event::Done => state.outputs_changed = true,
            _ => {}
        }
    }
}

impl Dispatch<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, ()> for Client {
    fn event(
        state: &mut Self,
        _: &ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.toplevels.push(Toplevel {
                handle: toplevel,
                info: ToplevelInfo::default(),
                closed: false,
            });
        }
    }

    event_created_child!(Client, ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, ()> for Client {
    fn event(
        state: &mut Self,
        handle: &ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(t) = state.toplevels.iter_mut().find(|t| &t.handle == handle) else {
            return;
        };
        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => t.info.title = title,
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => t.info.app_id = app_id,
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => t.info.identifier = identifier,
            ext_foreign_toplevel_handle_v1::Event::Closed => t.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1, usize> for Client {
    fn event(
        state: &mut Self,
        _: &ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        job: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(j) = state.jobs.get_mut(*job) else { return };
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => j.size = Some((width, height)),
            ext_image_copy_capture_session_v1::Event::ShmFormat {
                format: WEnum::Value(f),
            } => j.formats.push(f),
            ext_image_copy_capture_session_v1::Event::Done => j.constraints = true,
            ext_image_copy_capture_session_v1::Event::Stopped => {
                j.stopped = true;
                j.failed
                    .get_or_insert_with(|| "the compositor stopped the capture".to_owned());
            }
            _ => {}
        }
    }
}

impl Dispatch<ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1, usize> for Client {
    fn event(
        state: &mut Self,
        _: &ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        job: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(j) = state.jobs.get_mut(*job) else { return };
        match event {
            ext_image_copy_capture_frame_v1::Event::Transform {
                transform: WEnum::Value(t),
            } => j.transform = Some(Transform::from_wl(t)),
            ext_image_copy_capture_frame_v1::Event::Ready => j.ready = true,
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                j.failed = Some(match reason {
                    WEnum::Value(r) => format!("the capture failed ({r:?})"),
                    WEnum::Unknown(n) => format!("the capture failed (reason {n})"),
                });
            }
            _ => {}
        }
    }
}

// ── data control: the same events from either protocol ─────────────────

macro_rules! data_control {
    ($device:ident, $offer:ident, $source:ident, $variant:ident) => {
        impl Dispatch<$device::Device, ()> for Client {
            fn event(state: &mut Self, _: &$device::Device, event: $device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                match event {
                    $device::Event::Selection { id } => state.clip_events.push(ClipEvent::Selection(id.map(Offer::$variant))),
                    $device::Event::Finished => state.clip_events.push(ClipEvent::Finished),
                    // The primary selection is not kept; its offer is let go.
                    $device::Event::PrimarySelection { id: Some(o) } => o.destroy(),
                    _ => {}
                }
            }

            event_created_child!(Client, $device::Device, [
                $device::EVT_DATA_OFFER_OPCODE => ($offer::Offer, OfferData::default()),
            ]);
        }

        impl Dispatch<$offer::Offer, OfferData> for Client {
            fn event(_: &mut Self, _: &$offer::Offer, event: $offer::Event, data: &OfferData, _: &Connection, _: &QueueHandle<Self>) {
                if let $offer::Event::Offer { mime_type } = event {
                    data.0.lock().unwrap().push(mime_type);
                }
            }
        }

        impl Dispatch<$source::Source, u64> for Client {
            fn event(state: &mut Self, _: &$source::Source, event: $source::Event, serial: &u64, _: &Connection, _: &QueueHandle<Self>) {
                match event {
                    $source::Event::Send { mime_type, fd } => state.clip_events.push(ClipEvent::Send(*serial, mime_type, fd)),
                    $source::Event::Cancelled => state.clip_events.push(ClipEvent::Cancelled(*serial)),
                    _ => {}
                }
            }
        }
    };
}

mod ext_dc {
    pub use super::ext_data_control_device_v1::{EVT_DATA_OFFER_OPCODE, Event, ExtDataControlDeviceV1 as Device};
}
mod ext_offer {
    pub use super::ext_data_control_offer_v1::{Event, ExtDataControlOfferV1 as Offer};
}
mod ext_source {
    pub use super::ext_data_control_source_v1::{Event, ExtDataControlSourceV1 as Source};
}
mod wlr_dc {
    pub use super::zwlr_data_control_device_v1::{EVT_DATA_OFFER_OPCODE, Event, ZwlrDataControlDeviceV1 as Device};
}
mod wlr_offer {
    pub use super::zwlr_data_control_offer_v1::{Event, ZwlrDataControlOfferV1 as Offer};
}
mod wlr_source {
    pub use super::zwlr_data_control_source_v1::{Event, ZwlrDataControlSourceV1 as Source};
}

data_control!(ext_dc, ext_offer, ext_source, Ext);
data_control!(wlr_dc, wlr_offer, wlr_source, Wlr);

// Objects whose events the supervisor does not need.
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: zxdg_output_manager_v1::ZxdgOutputManagerV1);
delegate_noop!(Client: ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1);
delegate_noop!(Client: ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Client: ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Client: ext_image_capture_source_v1::ExtImageCaptureSourceV1);
delegate_noop!(Client: ext_data_control_manager_v1::ExtDataControlManagerV1);
delegate_noop!(Client: zwlr_data_control_manager_v1::ZwlrDataControlManagerV1);
