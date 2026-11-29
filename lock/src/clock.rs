//! The time and the date as the lock shows them, in the user's locale
//! (`LC_TIME`), and when the minute changes.

use std::ffi::{CStr, CString};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `strftime` of the local time now.
fn format(pattern: &str) -> String {
    let Ok(pattern) = CString::new(pattern) else {
        return String::new();
    };
    // SAFETY: localtime_r and strftime with buffers of our own.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::new();
        }
        let mut buf = [0 as libc::c_char; 128];
        let n = libc::strftime(buf.as_mut_ptr(), buf.len(), pattern.as_ptr(), &tm);
        if n == 0 {
            return String::new();
        }
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

/// Uses the environment's locale for dates.
pub fn init_locale() {
    // SAFETY: an empty string selects the environment's locale.
    unsafe { libc::setlocale(libc::LC_TIME, c"".as_ptr()) };
}

/// `14:05`
pub fn time() -> String {
    format("%H:%M")
}

/// `Sunday, 29 November`, in the locale's words.
pub fn date() -> String {
    format("%A, %e %B").replace("  ", " ")
}

/// How long until the next minute begins (and a little past it).
pub fn until_next_minute() -> Duration {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let into = Duration::from_nanos((secs.as_nanos() % 60_000_000_000) as u64);
    Duration::from_secs(60) - into + Duration::from_millis(20)
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_and_date_are_written_out() {
        let t = super::time();
        assert_eq!(t.len(), 5, "{t}");
        assert_eq!(&t[2..3], ":");
        assert!(!super::date().is_empty());
        assert!(super::until_next_minute() <= std::time::Duration::from_secs(61));
    }
}
