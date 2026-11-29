//! What a key means to the lock, from what scaena's keyboard made of it.
//!
//! The compositor's keymap and modifiers go to scaena's keyboard
//! (`pleamar::embed::Host::keymap`, `Host::modifiers`), which turns a key into
//! its keysym and its text with libxkbcommon, composing dead keys and the
//! Compose key with the locale's compose table. The lock asks it with
//! `Keys::translate`, never `Sheet::key_event`: no key reaches the scene, not
//! even the ones that type nothing (and its sheets are `TextTo::Nothing`, so
//! none would if one were handed to them).

use pleamar::embed::Typed;
use xkbcommon::xkb::keysyms;

use crate::state::Key;

/// The key as the state machine's key, or `None` for a key that means
/// nothing here (a modifier, a dead key waiting for the next one, a chord).
/// What `typed` held is wiped as it goes: its text moves into the key (wiped
/// when the key is dropped), its keysym's name is wiped here (it says what
/// was typed as surely as the text does).
pub fn meaning(mut typed: Typed) -> Option<Key> {
    let text = typed.text.take().map(Key::Text);
    // SAFETY: zeros are valid UTF-8.
    crate::secret::wipe(unsafe { typed.name.as_bytes_mut() });
    let mods = typed.mods;
    match typed.keysym {
        keysyms::KEY_Return | keysyms::KEY_KP_Enter | keysyms::KEY_ISO_Enter => Some(Key::Enter),
        keysyms::KEY_Escape => Some(Key::Clear),
        keysyms::KEY_BackSpace => Some(Key::Backspace),
        keysyms::KEY_u | keysyms::KEY_U if mods.ctrl => Some(Key::Clear),
        _ if mods.ctrl || mods.alt || mods.logo => None,
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use pleamar::embed::{KeyState, Keys};

    use super::meaning;
    use crate::state::{Action, Key, Lock};

    /// Linux key codes.
    const KEY_Q: u32 = 16;
    const KEY_W: u32 = 17;
    const KEY_E: u32 = 18;
    const KEY_U: u32 = 22;
    const KEY_A: u32 = 30;
    const KEY_C: u32 = 46;
    const KEY_F: u32 = 33;
    const KEY_APOSTROPHE: u32 = 40;
    const KEY_ENTER: u32 = 28;
    const KEY_ESC: u32 = 1;
    const KEY_BACKSPACE: u32 = 14;

    fn keys(layout: &str, variant: &str) -> Keys {
        let keys = Keys::default();
        keys.keymap_names(layout, variant, None).expect("the test keymap");
        keys
    }

    /// Types the codes into a fresh lock and submits: what would be checked.
    fn typed(keys: &Keys, codes: &[u32]) -> Vec<u8> {
        let mut lock = Lock::new();
        let now = Instant::now();
        for &code in codes {
            if let Some(key) = keys.translate(code, KeyState::Pressed).and_then(meaning) {
                lock.key(key, now);
            }
            keys.translate(code, KeyState::Released);
        }
        match lock.key(Key::Enter, now) {
            Action::Check(secret) => secret.bytes().to_vec(),
            other => panic!("nothing to check: {other:?}"),
        }
    }

    /// US international: a dead acute and an e type one é into the field.
    #[test]
    fn a_dead_key_composes_into_the_password() {
        let keys = keys("us", "intl");
        let t = keys.translate(KEY_APOSTROPHE, KeyState::Pressed).unwrap();
        assert!(t.composing && t.text.is_none(), "the dead key waits");
        assert!(meaning(t).is_none(), "a dead key types nothing yet");
        keys.translate(KEY_APOSTROPHE, KeyState::Released);
        let e = keys.translate(KEY_E, KeyState::Pressed).unwrap();
        assert_eq!((e.text.as_deref(), e.composing), (Some("é"), false));
        assert_eq!(
            typed(&keys, &[KEY_C, KEY_A, KEY_F, KEY_APOSTROPHE, KEY_E]),
            "café".as_bytes()
        );
    }

    /// A non-Latin layout: the keys type its letters.
    #[test]
    fn a_non_latin_layout_types_its_letters() {
        assert_eq!(typed(&keys("ru", ""), &[KEY_Q, KEY_W, KEY_E]), "йцу".as_bytes());
        assert_eq!(typed(&keys("gr", ""), &[KEY_A, KEY_F]), "αφ".as_bytes());
    }

    /// Enter, Escape and Backspace are the lock's in any layout, Ctrl+U
    /// clears; a chord types nothing.
    #[test]
    fn the_lock_keys_and_chords() {
        let ru = keys("ru", "");
        for keys in [&ru, &keys("us", "")] {
            let key = |code| keys.translate(code, KeyState::Pressed).and_then(meaning);
            assert_eq!(key(KEY_ENTER), Some(Key::Enter));
            assert_eq!(key(KEY_ESC), Some(Key::Clear));
            assert_eq!(key(KEY_BACKSPACE), Some(Key::Backspace));
        }
        let keys = keys("us", "");
        let key = |code| keys.translate(code, KeyState::Pressed).and_then(meaning);
        // Control held (its xkb modifier bit, as wl_keyboard.modifiers says it).
        keys.modifiers(1 << 2, 0, 0, 0);
        assert_eq!(key(KEY_U), Some(Key::Clear));
        assert_eq!(key(KEY_A), None, "Ctrl+A types nothing");
        keys.modifiers(0, 0, 0, 0);
        assert!(matches!(key(KEY_A), Some(Key::Text(_))));
    }
}
