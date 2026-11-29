//! A block of shared memory for one `wl_buffer`: a memfd mapped into this
//! process, handed to the compositor through `wl_shm`.

use std::os::fd::{AsFd, FromRawFd, OwnedFd};

use wayland_client::QueueHandle;
use wayland_client::protocol::{wl_buffer, wl_shm};

use super::Client;

pub struct ShmBuffer {
    pub buffer: wl_buffer::WlBuffer,
    pub stride: usize,
    map: *mut u8,
    len: usize,
    _fd: OwnedFd,
}

// SAFETY: the mapping is owned by this value alone and only read through `&self`.
unsafe impl Send for ShmBuffer {}

impl ShmBuffer {
    pub fn new(
        shm: &wl_shm::WlShm,
        w: u32,
        h: u32,
        format: wl_shm::Format,
        qh: &QueueHandle<Client>,
    ) -> Result<ShmBuffer, String> {
        let stride = w as usize * 4;
        let len = stride * h as usize;
        if len == 0 {
            return Err("an empty buffer".into());
        }
        // SAFETY: plain system calls on a descriptor this function owns.
        let fd = unsafe {
            let raw = libc::memfd_create(c"victi-shell-capture".as_ptr(), libc::MFD_CLOEXEC);
            if raw < 0 {
                return Err(format!("memfd_create: {}", std::io::Error::last_os_error()));
            }
            OwnedFd::from_raw_fd(raw)
        };
        use std::os::fd::AsRawFd;
        // SAFETY: as above.
        if unsafe { libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) } != 0 {
            return Err(format!("ftruncate: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: a shared mapping of the whole file, unmapped in Drop.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(format!("mmap: {}", std::io::Error::last_os_error()));
        }
        let pool = shm.create_pool(fd.as_fd(), len as i32, qh, ());
        let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, qh, ());
        pool.destroy();
        Ok(ShmBuffer {
            buffer,
            stride,
            map: map.cast(),
            len,
            _fd: fd,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the mapping is `len` bytes long and lives as long as self.
        unsafe { std::slice::from_raw_parts(self.map, self.len) }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        // SAFETY: the mapping made in `new`, not used after this.
        unsafe { libc::munmap(self.map.cast(), self.len) };
    }
}
