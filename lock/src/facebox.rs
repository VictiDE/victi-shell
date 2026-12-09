//! The box a face's worker runs in (src/facework.rs): set up by the worker
//! itself, first thing after it starts and before it reads the face, so
//! nothing of the face ever runs outside it. Shared by `victi-lock` and
//! `victi-greeter`.
//!
//! - **No new privileges** (`PR_SET_NO_NEW_PRIVS`), not dumpable, killed
//!   with its parent (`PR_SET_PDEATHSIG`).
//! - **Files** (Landlock, where the kernel has it): read-only the face's own
//!   copy, the system's files (`/usr`, `/etc`, `/sys`, its own `/proc`
//!   entry), the wallpaper and the user's picture when the face is told them
//!   (each one file); the graphics card's devices (`/dev/dri`) read and
//!   written. Nothing else can be opened, nothing at all written, nothing run.
//!   Signals only within the box, and no abstract sockets (Landlock 6).
//! - **System calls** (seccomp): no new socket (`socket`; a connected pair
//!   between its own threads, `socketpair`, reaches nothing and is allowed),
//!   no `connect`, `bind`, `listen`, `accept`; no `execve`; no new process (threads only);
//!   no signal to anyone but itself; no `ptrace`, no other process's memory;
//!   no raising a limit; no `io_uring` (which would get round the rest), no
//!   `bpf`, no `perf_event_open`, no keyrings, no mounts or namespaces, no
//!   `TIOCSTI`. What is refused fails with `EPERM`; a system call of another
//!   architecture kills it.
//!
//! Its limits (time on the processor, memory) are set by the program that
//! starts it (src/facerelay.rs), which it cannot raise.

use std::{ffi::CString, os::fd::AsRawFd, path::Path};

/// Landlock's system calls (the same numbers on every architecture).
const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
const SYS_LANDLOCK_ADD_RULE: libc::c_long = 445;
const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;

const FS_EXECUTE: u64 = 1 << 0;
const FS_WRITE_FILE: u64 = 1 << 1;
const FS_READ_FILE: u64 = 1 << 2;
const FS_READ_DIR: u64 = 1 << 3;
const FS_IOCTL_DEV: u64 = 1 << 15;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

#[repr(C, packed)]
struct PathBeneath {
    allowed_access: u64,
    parent_fd: i32,
}

/// What the worker may read besides the system's files.
pub struct Allowed<'a> {
    /// The face's own copy (its scene and pictures, the shell's `lib/`).
    pub face_dir: &'a Path,
    /// Single files: the wallpaper, the user's picture.
    pub files: Vec<&'a Path>,
}

/// Shuts the worker in. Anything the kernel lacks is said and the rest
/// still applied; a failure to apply seccomp is an error (the worker then
/// does not run the face).
pub fn enter(allowed: &Allowed) -> Result<(), String> {
    // SAFETY: plain prctl calls with valid arguments.
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return Err(format!("no_new_privs: {}", std::io::Error::last_os_error()));
        }
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
    if let Err(e) = landlock(allowed) {
        eprintln!("face worker: files not shut off ({e}); system calls still are");
    }
    seccomp()
}

/// Whether this kernel has Landlock, and its version.
pub fn landlock_abi() -> i64 {
    // SAFETY: the version query takes no attribute.
    unsafe { libc::syscall(SYS_LANDLOCK_CREATE_RULESET, std::ptr::null::<u8>(), 0usize, 1u32) }
}

fn landlock(allowed: &Allowed) -> Result<(), String> {
    let abi = landlock_abi();
    if abi < 1 {
        return Err("the kernel has no Landlock".into());
    }
    // Every right on files this version knows is handled (refused unless allowed).
    let mut fs = (1u64 << 13) - 1;
    if abi >= 2 {
        fs |= 1 << 13; // refer
    }
    if abi >= 3 {
        fs |= 1 << 14; // truncate
    }
    if abi >= 5 {
        fs |= FS_IOCTL_DEV;
    }
    let attr = RulesetAttr {
        handled_access_fs: fs,
        handled_access_net: if abi >= 4 { 0b11 } else { 0 },
        scoped: if abi >= 6 { 0b11 } else { 0 },
    };
    let size = match abi {
        1..=3 => std::mem::size_of::<u64>(),
        4 | 5 => 2 * std::mem::size_of::<u64>(),
        _ => std::mem::size_of::<RulesetAttr>(),
    };
    // SAFETY: a valid attribute of that size.
    let ruleset = unsafe { libc::syscall(SYS_LANDLOCK_CREATE_RULESET, &attr as *const RulesetAttr, size, 0u32) };
    if ruleset < 0 {
        return Err(format!("no ruleset: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: a fresh descriptor, owned from here.
    let ruleset = unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(ruleset as i32) };
    let read_dir = FS_READ_FILE | FS_READ_DIR;
    let add = |path: &Path, access: u64| {
        let Ok(c) = CString::new(path.as_os_str().as_encoded_bytes()) else {
            return;
        };
        // SAFETY: a valid C string; O_PATH opens nothing but a handle.
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if fd < 0 {
            return;
        }
        // SAFETY: a fresh descriptor, owned here.
        let fd = unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd) };
        // A file takes only the rights of a file.
        let is_dir = std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false);
        let access = if is_dir {
            access & fs
        } else {
            access & (FS_EXECUTE | FS_WRITE_FILE | FS_READ_FILE | (1 << 14) | FS_IOCTL_DEV) & fs
        };
        let rule = PathBeneath {
            allowed_access: access,
            parent_fd: fd.as_raw_fd(),
        };
        // SAFETY: our ruleset and a valid rule.
        unsafe {
            libc::syscall(
                SYS_LANDLOCK_ADD_RULE,
                ruleset.as_raw_fd(),
                1u32,
                &rule as *const PathBeneath,
                0u32,
            )
        };
    };
    add(allowed.face_dir, read_dir);
    for f in &allowed.files {
        add(f, FS_READ_FILE);
    }
    for sys in [
        "/usr",
        "/etc",
        "/sys",
        "/opt",
        "/nix/store",
        "/run/opengl-driver",
        "/var/cache/fontconfig",
        "/proc/self",
    ] {
        add(Path::new(sys), read_dir);
    }
    for dev in ["/dev/null", "/dev/zero", "/dev/urandom"] {
        add(Path::new(dev), FS_READ_FILE | FS_WRITE_FILE);
    }
    add(Path::new("/dev/dri"), read_dir | FS_WRITE_FILE | FS_IOCTL_DEV);
    // SAFETY: our ruleset; no_new_privs is set.
    if unsafe { libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset.as_raw_fd(), 0u32) } != 0 {
        return Err(format!("not applied: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xC000_00B7;

const RET_ALLOW: u32 = 0x7fff_0000;
const RET_KILL_PROCESS: u32 = 0x8000_0000;
const RET_ERRNO: u32 = 0x0005_0000;

/// The system calls refused outright.
fn refused() -> Vec<libc::c_long> {
    let mut v = vec![
        // `socket` makes what could reach out; a connected pair
        // (`socketpair`, scaena's wake-ups between its own threads) reaches
        // nothing and stays allowed.
        libc::SYS_socket,
        libc::SYS_connect,
        libc::SYS_bind,
        libc::SYS_listen,
        libc::SYS_accept,
        libc::SYS_accept4,
        libc::SYS_execve,
        libc::SYS_execveat,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_setrlimit,
        libc::SYS_prlimit64,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
        libc::SYS_kexec_load,
        libc::SYS_reboot,
        libc::SYS_swapon,
        libc::SYS_swapoff,
        libc::SYS_acct,
        libc::SYS_userfaultfd,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_open_by_handle_at,
        libc::SYS_name_to_handle_at,
        libc::SYS_pidfd_open,
        libc::SYS_pidfd_send_signal,
        libc::SYS_pidfd_getfd,
        libc::SYS_tkill,
        libc::SYS_kcmp,
        libc::SYS_process_madvise,
        libc::SYS_fanotify_init,
        libc::SYS_quotactl,
        libc::SYS_personality,
        libc::SYS_rt_sigqueueinfo,
        libc::SYS_rt_tgsigqueueinfo,
    ];
    #[cfg(target_arch = "x86_64")]
    v.extend([
        libc::SYS_fork,
        libc::SYS_vfork,
        libc::SYS_iopl,
        libc::SYS_ioperm,
        libc::SYS_uselib,
    ]);
    v
}

fn stmt(code: u16, k: u32) -> libc::sock_filter {
    libc::sock_filter { code, jt: 0, jf: 0, k }
}

fn jump(code: u16, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter { code, jt, jf, k }
}

const LD_ABS: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const JEQ: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const JSET: u16 = 0x45; // BPF_JMP | BPF_JSET | BPF_K
const RET: u16 = 0x06; // BPF_RET | BPF_K

/// Where in `seccomp_data` the low half of argument `i` is (little endian).
fn arg(i: u32) -> u32 {
    16 + 8 * i
}

/// The filter: see the module's text.
pub fn filter(own_pid: u32) -> Vec<libc::sock_filter> {
    let eperm = RET_ERRNO | libc::EPERM as u32;
    let mut f = vec![
        stmt(LD_ABS, 4),
        jump(JEQ, AUDIT_ARCH, 1, 0),
        stmt(RET, RET_KILL_PROCESS),
        stmt(LD_ABS, 0),
    ];
    for nr in refused() {
        f.push(jump(JEQ, nr as u32, 0, 1));
        f.push(stmt(RET, eperm));
    }
    // clone3: "not here" (glibc then makes its threads with clone).
    f.push(jump(JEQ, libc::SYS_clone3 as u32, 0, 1));
    f.push(stmt(RET, RET_ERRNO | libc::ENOSYS as u32));
    // clone: threads only.
    f.extend([
        jump(JEQ, libc::SYS_clone as u32, 0, 3),
        stmt(LD_ABS, arg(0)),
        jump(JSET, libc::CLONE_THREAD as u32, 1, 0),
        stmt(RET, eperm),
        stmt(LD_ABS, 0),
    ]);
    // kill and tgkill: only itself (abort raises SIGABRT on itself).
    for nr in [libc::SYS_kill, libc::SYS_tgkill] {
        f.extend([
            jump(JEQ, nr as u32, 0, 3),
            stmt(LD_ABS, arg(0)),
            jump(JEQ, own_pid, 1, 0),
            stmt(RET, eperm),
            stmt(LD_ABS, 0),
        ]);
    }
    // ioctl: never a character pushed into a terminal.
    f.extend([
        jump(JEQ, libc::SYS_ioctl as u32, 0, 4),
        stmt(LD_ABS, arg(1)),
        jump(JEQ, libc::TIOCSTI as u32, 1, 0),
        jump(JEQ, libc::TIOCLINUX as u32, 0, 1),
        stmt(RET, eperm),
        stmt(LD_ABS, 0),
    ]);
    f.push(stmt(RET, RET_ALLOW));
    f
}

fn seccomp() -> Result<(), String> {
    // SAFETY: getpid cannot fail.
    let pid = unsafe { libc::getpid() } as u32;
    let mut f = filter(pid);
    let prog = libc::sock_fprog {
        len: f.len() as u16,
        filter: f.as_mut_ptr(),
    };
    // SAFETY: a valid program that outlives the call; no_new_privs is set.
    let r = unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &prog as *const libc::sock_fprog,
        )
    };
    if r != 0 {
        return Err(format!("seccomp: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run in a process of its own (the box cannot be left again): what
    /// the box refuses is refused, and what a face's worker needs still
    /// works.
    #[test]
    fn the_box_refuses_what_it_says() {
        if std::env::var_os("VICTI_FACE_BOX_CHILD").is_some() {
            std::process::exit(inside());
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["the_box_refuses_what_it_says", "--test-threads=1", "--nocapture"])
            .env("VICTI_FACE_BOX_CHILD", "1")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = out.id();
        let out = out.wait_with_output().unwrap();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("victi-face-box-{pid}")));
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// 0, or the number of the check that failed.
    fn inside() -> i32 {
        let dir = std::env::temp_dir().join(format!("victi-face-box-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("face.scn"), b"scene F { }");
        if enter(&Allowed {
            face_dir: &dir,
            files: vec![],
        })
        .is_err()
        {
            return 10;
        }
        // SAFETY: plain system calls.
        unsafe {
            if libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) >= 0 {
                return 11;
            }
            if libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) >= 0 {
                return 12;
            }
            // A connected pair between its own threads still works.
            let mut pair = [0; 2];
            if libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
                0,
                pair.as_mut_ptr(),
            ) != 0
            {
                return 23;
            }
            libc::close(pair[0]);
            libc::close(pair[1]);
            if libc::kill(libc::getppid(), 0) == 0 {
                return 13;
            }
            let none = libc::rlimit {
                rlim_cur: libc::RLIM_INFINITY,
                rlim_max: libc::RLIM_INFINITY,
            };
            if libc::setrlimit(libc::RLIMIT_CPU, &none) == 0 {
                return 14;
            }
            let argv = [c"/bin/true".as_ptr(), std::ptr::null()];
            libc::execv(c"/bin/true".as_ptr(), argv.as_ptr());
            #[cfg(target_arch = "x86_64")]
            if libc::syscall(libc::SYS_fork) >= 0 {
                return 16;
            }
            // Itself it may signal.
            if libc::kill(libc::getpid(), 0) != 0 {
                return 18;
            }
        }
        // A thread is still made.
        if std::thread::spawn(|| 1).join().ok() != Some(1) {
            return 17;
        }
        if landlock_abi() >= 1 {
            // Its own folder it reads; nothing of a home; nothing written.
            if std::fs::read(dir.join("face.scn")).is_err() {
                return 19;
            }
            if let Some(home) = std::env::var_os("HOME")
                && std::fs::read_dir(&home).is_ok()
            {
                return 20;
            }
            if std::fs::write(dir.join("written"), b"x").is_ok() {
                return 21;
            }
            if Path::new("/etc/hostname").exists() && std::fs::read_to_string("/etc/hostname").is_err() {
                return 22;
            }
        }
        0
    }
}
