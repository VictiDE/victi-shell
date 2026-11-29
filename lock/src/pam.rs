//! Checking a password with PAM (Linux-PAM), through its C interface.
//!
//! Only `pam_authenticate` is called, as other screen lockers do: the
//! account and the session were set up when the user logged in. The
//! conversation answers every hidden prompt with the password, an open
//! prompt with nothing, and passes messages to the log. Every copy of the
//! password made here (the answers PAM frees itself) is in memory PAM hands
//! back to `free`; Linux-PAM's modules wipe their copies before freeing.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use crate::{secret::Secret, state::Verdict};

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_AUTH_ERR: c_int = 7;
const PAM_CRED_INSUFFICIENT: c_int = 8;
const PAM_AUTHINFO_UNAVAIL: c_int = 9;
const PAM_USER_UNKNOWN: c_int = 10;
const PAM_MAXTRIES: c_int = 11;
const PAM_CONV_ERR: c_int = 19;
const PAM_PERM_DENIED: c_int = 6;

const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;

const PAM_DISALLOW_NULL_AUTHTOK: c_int = 0x0001;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type Conversation = unsafe extern "C" fn(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Conversation,
    appdata_ptr: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConv,
        pamh: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut c_void, status: c_int) -> c_int;
    fn pam_strerror(pamh: *mut c_void, errnum: c_int) -> *const c_char;
}

/// The conversation: hidden prompts get the password.
unsafe extern "C" fn converse(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int {
    if num_msg <= 0 || msg.is_null() || resp.is_null() || appdata.is_null() {
        return PAM_CONV_ERR;
    }
    let n = num_msg as usize;
    // SAFETY: `appdata` is the `&Secret` `check` passes, alive for the call.
    let password = unsafe { &*(appdata as *const Secret) };
    // SAFETY: calloc of n responses; PAM frees the array and each `resp`.
    let answers = unsafe { libc::calloc(n, std::mem::size_of::<PamResponse>()) } as *mut PamResponse;
    if answers.is_null() {
        return PAM_BUF_ERR;
    }
    for i in 0..n {
        // SAFETY: Linux-PAM passes an array of `n` message pointers.
        let m = unsafe { &**msg.add(i) };
        let text = if m.msg.is_null() {
            String::new()
        } else {
            // SAFETY: a NUL-terminated string from PAM.
            unsafe { CStr::from_ptr(m.msg) }.to_string_lossy().into_owned()
        };
        // SAFETY: inside the calloc'd array.
        let answer = unsafe { &mut *answers.add(i) };
        match m.msg_style {
            PAM_PROMPT_ECHO_OFF => {
                let bytes = password.bytes();
                // SAFETY: room for the bytes and the NUL, zeroed.
                let copy = unsafe { libc::calloc(bytes.len() + 1, 1) } as *mut u8;
                if copy.is_null() {
                    free_answers(answers, i);
                    return PAM_BUF_ERR;
                }
                // SAFETY: `copy` has room for `bytes.len()` bytes.
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len()) };
                answer.resp = copy.cast();
            }
            // The user is known; a module asking for more (a token's PIN on
            // an open prompt) gets an empty answer.
            PAM_PROMPT_ECHO_ON => {
                // SAFETY: one zeroed byte.
                answer.resp = unsafe { libc::calloc(1, 1) }.cast();
            }
            PAM_ERROR_MSG => eprintln!("victi-lock: PAM: {text}"),
            PAM_TEXT_INFO => eprintln!("victi-lock: PAM says: {text}"),
            _ => {
                free_answers(answers, i);
                return PAM_CONV_ERR;
            }
        }
    }
    // SAFETY: PAM's out pointer.
    unsafe { *resp = answers };
    PAM_SUCCESS
}

/// Frees the first `filled` answers (wiping them) and the array.
fn free_answers(answers: *mut PamResponse, filled: usize) {
    for i in 0..filled {
        // SAFETY: inside the array; `resp` is null or calloc'd with a NUL.
        unsafe {
            let r = &mut *answers.add(i);
            if !r.resp.is_null() {
                let len = libc::strlen(r.resp);
                crate::secret::wipe(std::slice::from_raw_parts_mut(r.resp.cast::<u8>(), len));
                libc::free(r.resp.cast());
            }
        }
    }
    // SAFETY: the calloc'd array.
    unsafe { libc::free(answers.cast()) };
}

/// Checks `password` for `user` with the PAM service `service` (a file in
/// `/etc/pam.d`). Blocks: PAM modules wait (pam_unix waits about two seconds
/// after a wrong password), so this runs off the UI's thread.
pub fn check(service: &str, user: &str, password: &Secret) -> Verdict {
    let (Ok(service_c), Ok(user_c)) = (CString::new(service), CString::new(user)) else {
        return Verdict::Error("a NUL in the service or user name".into());
    };
    let conv = PamConv {
        conv: converse,
        appdata_ptr: password as *const Secret as *mut c_void,
    };
    let mut handle: *mut c_void = std::ptr::null_mut();
    // SAFETY: valid strings and conversation for the call; `handle` out.
    let started = unsafe { pam_start(service_c.as_ptr(), user_c.as_ptr(), &conv, &mut handle) };
    if started != PAM_SUCCESS || handle.is_null() {
        return Verdict::Error(format!("pam_start failed ({started})"));
    }
    // SAFETY: a handle from pam_start.
    let status = unsafe { pam_authenticate(handle, PAM_DISALLOW_NULL_AUTHTOK) };
    let reason = if status == PAM_SUCCESS {
        String::new()
    } else {
        // SAFETY: pam_strerror returns a static string.
        let s = unsafe { pam_strerror(handle, status) };
        if s.is_null() {
            format!("PAM error {status}")
        } else {
            // SAFETY: a NUL-terminated static string.
            unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
        }
    };
    // SAFETY: the same handle, ended once.
    unsafe { pam_end(handle, status) };
    match status {
        PAM_SUCCESS => Verdict::Right,
        PAM_AUTH_ERR | PAM_USER_UNKNOWN | PAM_MAXTRIES | PAM_PERM_DENIED
        | PAM_CRED_INSUFFICIENT => Verdict::Wrong,
        PAM_AUTHINFO_UNAVAIL => Verdict::Error(reason),
        _ => Verdict::Error(reason),
    }
}

/// The name of the user this process runs as.
pub fn user_name() -> Option<String> {
    // SAFETY: getpwuid_r with a buffer of our own.
    unsafe {
        let uid = libc::getuid();
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let mut buf = vec![0 as c_char; 4096];
        let rc = libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut result);
        if rc != 0 || result.is_null() || pw.pw_name.is_null() {
            return None;
        }
        Some(CStr::from_ptr(pw.pw_name).to_string_lossy().into_owned())
    }
}
