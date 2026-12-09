//! What a face's worker and the program that shows it (the lock, the login
//! screen) say to each other: small messages on a `SOCK_SEQPACKET` pair,
//! one message a packet, a descriptor only with [`Up::Pool`].
//!
//! Shared by `victi-lock` and `victi-greeter` (which compiles this file in).
//! The program reads what the worker says with [`Up::read`], which takes
//! nothing it does not expect: every number is bounded, every name and
//! value is short UTF-8, and a packet that is not one of these ends the
//! face. The worker is never trusted; the program is.

use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
};

/// The longest packet either side sends.
pub const MAX_PACKET: usize = 4096;
/// The most damage rectangles a commit carries (more are merged into one).
pub const MAX_DAMAGE: usize = 32;
/// The largest side of a buffer, in pixels.
pub const MAX_SIDE: u32 = 16384;
/// The most monitors a face draws.
pub const MAX_SLOTS: u8 = 8;

/// From the program to the worker.
#[derive(Debug, Clone, PartialEq)]
pub enum Down {
    /// A monitor's size (logical) and whole scale: its copy of the face
    /// draws it from its top left corner.
    Size { slot: u8, w: u32, h: u32, scale: u32 },
    /// A value of the contract for every copy: a fact or a text.
    Value { text: bool, name: String, value: String },
    /// A value for one copy only (its monitor's size, where the zone is).
    ValueOn {
        slot: u8,
        text: bool,
        name: String,
        value: String,
    },
    /// The frame callback of that copy's surface is done.
    Frame { slot: u8, time: u32 },
    /// The program's compositor let go of that buffer.
    Release { buffer: u32 },
    /// Answer with [`Up::Pong`] once every copy has drawn what it was told.
    Ping { n: u32 },
    /// That monitor is gone.
    Remove { slot: u8 },
}

/// What a commit does with the surface's buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Attach {
    Keep,
    None,
    Buffer(u32),
}

/// From the worker to the program.
#[derive(Debug)]
pub enum Up {
    /// Shared memory for frames: the descriptor comes with it.
    Pool {
        pool: u32,
        size: u32,
        fd: OwnedFd,
    },
    PoolResize {
        pool: u32,
        size: u32,
    },
    PoolGone {
        pool: u32,
    },
    Buffer {
        buffer: u32,
        pool: u32,
        offset: u32,
        w: u32,
        h: u32,
        stride: u32,
        format: u32,
    },
    BufferGone {
        buffer: u32,
    },
    /// A copy's surface committed: its buffer, its scale, the damage, and
    /// whether it asked for a frame callback.
    Commit {
        slot: u8,
        attach: Attach,
        scale: u32,
        frame: bool,
        damage: Vec<[i32; 4]>,
    },
    Pong {
        n: u32,
    },
    /// The worker cannot go on, and why.
    Failed {
        why: String,
    },
}

/// Formats `wl_shm` frames may be in: ARGB8888, XRGB8888.
pub const FORMATS: [u32; 2] = [0, 1];

struct Writer(Vec<u8>);

impl Writer {
    fn new(tag: u8) -> Writer {
        Writer(vec![tag])
    }
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn i32(mut self, v: i32) -> Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn str(mut self, s: &str) -> Self {
        let s = truncate(s, 1024);
        self.0.extend_from_slice(&(s.len() as u16).to_le_bytes());
        self.0.extend_from_slice(s.as_bytes());
        self
    }
}

/// At most `max` bytes of `s`, cut at a character's edge.
fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&mut self) -> Result<u8, String> {
        let (&v, rest) = self.0.split_first().ok_or("a short packet")?;
        self.0 = rest;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16, String> {
        if self.0.len() < 2 {
            return Err("a short packet".into());
        }
        let v = u16::from_le_bytes([self.0[0], self.0[1]]);
        self.0 = &self.0[2..];
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32, String> {
        if self.0.len() < 4 {
            return Err("a short packet".into());
        }
        let v = u32::from_le_bytes(self.0[..4].try_into().unwrap());
        self.0 = &self.0[4..];
        Ok(v)
    }
    fn i32(&mut self) -> Result<i32, String> {
        self.u32().map(|v| v as i32)
    }
    fn str(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        if n > 1024 || self.0.len() < n {
            return Err("a string too long".into());
        }
        let s = std::str::from_utf8(&self.0[..n]).map_err(|_| "a string not UTF-8")?;
        self.0 = &self.0[n..];
        Ok(s.to_owned())
    }
    fn end(&self) -> Result<(), String> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err("a packet too long".into())
        }
    }
}

impl Down {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Down::Size { slot, w, h, scale } => Writer::new(1).u8(*slot).u32(*w).u32(*h).u32(*scale),
            Down::Value { text, name, value } => Writer::new(2).u8(*text as u8).str(name).str(value),
            Down::ValueOn {
                slot,
                text,
                name,
                value,
            } => Writer::new(3).u8(*slot).u8(*text as u8).str(name).str(value),
            Down::Frame { slot, time } => Writer::new(4).u8(*slot).u32(*time),
            Down::Release { buffer } => Writer::new(5).u32(*buffer),
            Down::Ping { n } => Writer::new(6).u32(*n),
            Down::Remove { slot } => Writer::new(7).u8(*slot),
        }
        .0
    }

    pub fn decode(b: &[u8]) -> Result<Down, String> {
        let mut r = Reader(b);
        let slot = |r: &mut Reader| -> Result<u8, String> {
            let s = r.u8()?;
            if s < MAX_SLOTS {
                Ok(s)
            } else {
                Err("no such monitor".into())
            }
        };
        let d = match r.u8()? {
            1 => Down::Size {
                slot: slot(&mut r)?,
                w: r.u32()?.min(MAX_SIDE),
                h: r.u32()?.min(MAX_SIDE),
                scale: r.u32()?.clamp(1, 4),
            },
            2 => Down::Value {
                text: r.u8()? != 0,
                name: r.str()?,
                value: r.str()?,
            },
            3 => Down::ValueOn {
                slot: slot(&mut r)?,
                text: r.u8()? != 0,
                name: r.str()?,
                value: r.str()?,
            },
            4 => Down::Frame {
                slot: slot(&mut r)?,
                time: r.u32()?,
            },
            5 => Down::Release { buffer: r.u32()? },
            6 => Down::Ping { n: r.u32()? },
            7 => Down::Remove { slot: slot(&mut r)? },
            t => return Err(format!("an unknown message {t}")),
        };
        r.end()?;
        Ok(d)
    }
}

impl Up {
    /// The packet, and the descriptor that goes with it.
    pub fn encode(&self) -> (Vec<u8>, Option<RawFd>) {
        let (w, fd) = match self {
            Up::Pool { pool, size, fd } => (Writer::new(101).u32(*pool).u32(*size), Some(fd.as_raw_fd())),
            Up::PoolResize { pool, size } => (Writer::new(102).u32(*pool).u32(*size), None),
            Up::PoolGone { pool } => (Writer::new(103).u32(*pool), None),
            Up::Buffer {
                buffer,
                pool,
                offset,
                w,
                h,
                stride,
                format,
            } => (
                Writer::new(104)
                    .u32(*buffer)
                    .u32(*pool)
                    .u32(*offset)
                    .u32(*w)
                    .u32(*h)
                    .u32(*stride)
                    .u32(*format),
                None,
            ),
            Up::BufferGone { buffer } => (Writer::new(105).u32(*buffer), None),
            Up::Commit {
                slot,
                attach,
                scale,
                frame,
                damage,
            } => {
                let (kind, id) = match attach {
                    Attach::Keep => (0, 0),
                    Attach::None => (1, 0),
                    Attach::Buffer(b) => (2, *b),
                };
                let damage: Vec<[i32; 4]> = if damage.len() > MAX_DAMAGE {
                    vec![[0, 0, i32::MAX, i32::MAX]]
                } else {
                    damage.clone()
                };
                let mut w = Writer::new(106)
                    .u8(*slot)
                    .u8(kind)
                    .u32(id)
                    .u32(*scale)
                    .u8(*frame as u8)
                    .u8(damage.len() as u8);
                for d in damage {
                    w = w.i32(d[0]).i32(d[1]).i32(d[2]).i32(d[3]);
                }
                (w, None)
            }
            Up::Pong { n } => (Writer::new(107).u32(*n), None),
            Up::Failed { why } => (Writer::new(108).str(why), None),
        };
        (w.0, fd)
    }

    /// Reads one packet of the worker's; `fd` is the descriptor that came
    /// with it, if any (only [`Up::Pool`] may bring one).
    pub fn decode(b: &[u8], fd: Option<OwnedFd>) -> Result<Up, String> {
        let mut r = Reader(b);
        let tag = r.u8()?;
        if tag != 101 && fd.is_some() {
            return Err("a descriptor with a message that has none".into());
        }
        let u = match tag {
            101 => Up::Pool {
                pool: r.u32()?,
                size: r.u32()?,
                fd: fd.ok_or("shared memory without its descriptor")?,
            },
            102 => Up::PoolResize {
                pool: r.u32()?,
                size: r.u32()?,
            },
            103 => Up::PoolGone { pool: r.u32()? },
            104 => Up::Buffer {
                buffer: r.u32()?,
                pool: r.u32()?,
                offset: r.u32()?,
                w: r.u32()?,
                h: r.u32()?,
                stride: r.u32()?,
                format: r.u32()?,
            },
            105 => Up::BufferGone { buffer: r.u32()? },
            106 => {
                let slot = r.u8()?;
                if slot >= MAX_SLOTS {
                    return Err("no such monitor".into());
                }
                let kind = r.u8()?;
                let id = r.u32()?;
                let attach = match kind {
                    0 => Attach::Keep,
                    1 => Attach::None,
                    2 => Attach::Buffer(id),
                    _ => return Err("an unknown attach".into()),
                };
                let scale = r.u32()?;
                let frame = r.u8()? != 0;
                let n = r.u8()? as usize;
                if n > MAX_DAMAGE {
                    return Err("too much damage".into());
                }
                let mut damage = Vec::with_capacity(n);
                for _ in 0..n {
                    damage.push([r.i32()?, r.i32()?, r.i32()?, r.i32()?]);
                }
                Up::Commit {
                    slot,
                    attach,
                    scale,
                    frame,
                    damage,
                }
            }
            107 => Up::Pong { n: r.u32()? },
            108 => Up::Failed { why: r.str()? },
            t => return Err(format!("an unknown message {t}")),
        };
        r.end()?;
        Ok(u)
    }
}

/// Sends one packet, with a descriptor if given. Without `wait` a full
/// socket is an error (`WouldBlock`): the program never waits for the
/// worker; the worker waits for the program.
pub fn send(sock: RawFd, bytes: &[u8], fd: Option<RawFd>, wait: bool) -> io::Result<()> {
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr() as *mut _,
        iov_len: bytes.len(),
    };
    // SAFETY: a zeroed msghdr is valid; the buffers below outlive the call.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    // Room for one descriptor (CMSG_SPACE of an int), aligned as a cmsghdr.
    let mut control = [0u64; 4];
    if let Some(fd) = fd {
        // SAFETY: CMSG_* on our own buffer, which is large enough for one fd.
        unsafe {
            let space = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize;
            msg.msg_control = control.as_mut_ptr().cast();
            msg.msg_controllen = space as _;
            let c = libc::CMSG_FIRSTHDR(&msg);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
            std::ptr::write_unaligned(libc::CMSG_DATA(c).cast::<RawFd>(), fd);
        }
    }
    // SAFETY: a valid msghdr; MSG_NOSIGNAL: a closed peer is an error, not SIGPIPE.
    let flags = libc::MSG_NOSIGNAL | if wait { 0 } else { libc::MSG_DONTWAIT };
    let n = unsafe { libc::sendmsg(sock, &msg, flags) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// What [`recv`] got.
pub enum Got {
    Packet(Vec<u8>, Option<OwnedFd>),
    /// Nothing waiting.
    Nothing,
    /// The other side is gone.
    Closed,
}

/// Receives one packet without waiting. A packet cut short, or one with more
/// than one descriptor, is an error (its descriptors are closed).
pub fn recv(sock: RawFd) -> io::Result<Got> {
    let mut buf = vec![0u8; MAX_PACKET];
    let mut iov = libc::iovec {
        iov_base: buf.as_mut_ptr().cast(),
        iov_len: buf.len(),
    };
    let mut control = [0u64; 8];
    // SAFETY: a zeroed msghdr is valid; the buffers outlive the call.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = std::mem::size_of_val(&control) as _;
    // SAFETY: a valid msghdr; descriptors received are close-on-exec.
    let n = unsafe { libc::recvmsg(sock, &mut msg, libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return match e.kind() {
            io::ErrorKind::WouldBlock => Ok(Got::Nothing),
            _ => Err(e),
        };
    }
    // Every descriptor that came is owned (and so closed) from here.
    let mut fds = Vec::new();
    // SAFETY: walking the control messages the kernel wrote into our buffer.
    unsafe {
        let mut c = libc::CMSG_FIRSTHDR(&msg);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                let data = libc::CMSG_DATA(c);
                let len = (*c).cmsg_len as usize - (data as usize - c as usize);
                for i in 0..len / std::mem::size_of::<RawFd>() {
                    let fd = std::ptr::read_unaligned(data.cast::<RawFd>().add(i));
                    fds.push(OwnedFd::from_raw_fd(fd));
                }
            }
            c = libc::CMSG_NXTHDR(&msg, c);
        }
    }
    if n == 0 {
        return Ok(Got::Closed);
    }
    if msg.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) != 0 || fds.len() > 1 {
        return Err(io::Error::other("a packet cut short or with several descriptors"));
    }
    buf.truncate(n as usize);
    Ok(Got::Packet(buf, fds.pop()))
}

/// A `SOCK_SEQPACKET` pair, close-on-exec.
pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: a plain system call writing two descriptors into our array.
    let r = unsafe {
        libc::socketpair(
            libc::AF_UNIX,
            libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
            0,
            fds.as_mut_ptr(),
        )
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: two fresh descriptors, owned from here.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

#[cfg(test)]
impl PartialEq for Up {
    /// Equal as they go on the wire (a pool's descriptor by its number).
    fn eq(&self, other: &Self) -> bool {
        format!("{self:?}") == format!("{other:?}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_go_and_come_back_as_they_were() {
        for d in [
            Down::Size {
                slot: 1,
                w: 1920,
                h: 1080,
                scale: 2,
            },
            Down::Value {
                text: true,
                name: "clock_text".into(),
                value: "12:04".into(),
            },
            Down::ValueOn {
                slot: 0,
                text: false,
                name: "zone.x".into(),
                value: "800".into(),
            },
            Down::Frame { slot: 3, time: 99 },
            Down::Release { buffer: 7 },
            Down::Ping { n: 4 },
            Down::Remove { slot: 2 },
        ] {
            assert_eq!(Down::decode(&d.encode()).unwrap(), d);
        }
        let c = Up::Commit {
            slot: 1,
            attach: Attach::Buffer(9),
            scale: 1,
            frame: true,
            damage: vec![[0, 0, 10, 10], [5, 5, 1, 1]],
        };
        let (b, fd) = c.encode();
        assert!(fd.is_none());
        assert_eq!(Up::decode(&b, None).unwrap(), c);
        let (b, _) = Up::Failed { why: "x".into() }.encode();
        assert_eq!(Up::decode(&b, None).unwrap(), Up::Failed { why: "x".into() });
    }

    /// What the worker says is read strictly: nothing unknown, nothing
    /// too long, no descriptor where none belongs.
    #[test]
    fn the_workers_packets_are_read_strictly() {
        let (b, _) = Up::Pong { n: 1 }.encode();
        let mut long = b.clone();
        long.push(0);
        assert!(Up::decode(&long, None).is_err());
        assert!(Up::decode(&b[..3], None).is_err());
        assert!(Up::decode(&[200], None).is_err());
        assert!(Up::decode(&[], None).is_err());
        let (a, b2) = pair().unwrap();
        assert!(Up::decode(&b, Some(a)).unwrap_err().contains("descriptor"));
        drop(b2);
        // A commit for a monitor out of range, or with too much damage.
        let mut c = vec![106, MAX_SLOTS, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0];
        assert!(Up::decode(&c, None).is_err());
        c[1] = 0;
        c[12] = 200;
        assert!(Up::decode(&c, None).is_err());
        // A string that is not UTF-8.
        assert!(Up::decode(&[108, 2, 0, 0xff, 0xfe], None).is_err());
    }

    #[test]
    fn a_descriptor_crosses_with_its_packet() {
        let (a, b) = pair().unwrap();
        let (x, _y) = pair().unwrap();
        let up = Up::Pool {
            pool: 1,
            size: 4096,
            fd: x,
        };
        let (bytes, fd) = up.encode();
        send(a.as_raw_fd(), &bytes, fd, false).unwrap();
        match recv(b.as_raw_fd()).unwrap() {
            Got::Packet(p, Some(fd)) => match Up::decode(&p, Some(fd)).unwrap() {
                Up::Pool { pool, size, .. } => assert_eq!((pool, size), (1, 4096)),
                other => panic!("{other:?}"),
            },
            _ => panic!("no packet"),
        }
        assert!(matches!(recv(b.as_raw_fd()).unwrap(), Got::Nothing));
        drop(a);
        assert!(matches!(recv(b.as_raw_fd()).unwrap(), Got::Closed));
    }
}
