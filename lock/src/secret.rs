//! The password while it is typed and checked.
//!
//! It lives in one fixed buffer that is allocated once, locked into memory
//! (`mlock`, so it is never written to swap) and never grows, so no copy of
//! it is left behind by a reallocation. It is overwritten with zeros when
//! cleared and when dropped. It has no `Debug`, `Display` or `Clone`: it
//! cannot end up in a log by accident.

use std::sync::atomic::{Ordering, compiler_fence};

/// The most bytes a password may have. Typing more is ignored.
pub const CAPACITY: usize = 512;

pub struct Secret {
    buf: Box<[u8; CAPACITY]>,
    len: usize,
    locked: bool,
}

impl Default for Secret {
    fn default() -> Self {
        Self::new()
    }
}

impl Secret {
    pub fn new() -> Self {
        let buf = Box::new([0u8; CAPACITY]);
        // SAFETY: the pointer and length describe the box's memory, which
        // lives until `drop` unlocks it.
        let locked = unsafe { libc::mlock(buf.as_ptr().cast(), CAPACITY) } == 0;
        Self {
            buf,
            len: 0,
            locked,
        }
    }

    /// Appends a character's UTF-8 bytes; false if there is no room.
    pub fn push_str(&mut self, s: &str) -> bool {
        let bytes = s.as_bytes();
        if self.len + bytes.len() > CAPACITY {
            return false;
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        true
    }

    /// Removes the last character.
    pub fn pop(&mut self) {
        while self.len > 0 {
            self.len -= 1;
            let b = self.buf[self.len];
            self.buf[self.len] = 0;
            // Stop at the first byte of a character (not a continuation byte).
            if b & 0xc0 != 0x80 {
                break;
            }
        }
    }

    /// How many characters there are: what the dots show.
    pub fn chars(&self) -> usize {
        self.bytes().iter().filter(|b| *b & 0xc0 != 0x80).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes, for the authenticator only.
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Moves the content into a new secret and clears this one.
    pub fn take(&mut self) -> Secret {
        let mut other = Secret::new();
        other.buf[..self.len].copy_from_slice(&self.buf[..self.len]);
        other.len = self.len;
        self.clear();
        other
    }

    /// Overwrites everything with zeros.
    pub fn clear(&mut self) {
        wipe(&mut self.buf[..]);
        self.len = 0;
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
        if self.locked {
            // SAFETY: the same memory `new` locked.
            unsafe { libc::munlock(self.buf.as_ptr().cast(), CAPACITY) };
        }
    }
}

/// Zeros that the compiler may not leave out because nothing reads them
/// afterwards.
pub fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: a valid, aligned pointer to a byte of the slice.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_are_counted_and_removed_whole() {
        let mut s = Secret::new();
        assert!(s.push_str("a"));
        assert!(s.push_str("é"));
        assert!(s.push_str("€"));
        assert_eq!(s.chars(), 3);
        assert_eq!(s.bytes().len(), 1 + 2 + 3);
        s.pop();
        assert_eq!(s.bytes(), "aé".as_bytes());
        s.pop();
        s.pop();
        assert!(s.is_empty());
        s.pop();
        assert!(s.is_empty());
    }

    #[test]
    fn take_moves_and_clears() {
        let mut s = Secret::new();
        s.push_str("secret");
        let t = s.take();
        assert_eq!(t.bytes(), b"secret");
        assert!(s.is_empty());
        assert!(s.buf.iter().all(|b| *b == 0), "the old buffer still holds it");
    }

    #[test]
    fn it_does_not_grow_past_its_capacity() {
        let mut s = Secret::new();
        for _ in 0..CAPACITY {
            assert!(s.push_str("x"));
        }
        assert!(!s.push_str("x"));
        assert_eq!(s.chars(), CAPACITY);
    }
}
