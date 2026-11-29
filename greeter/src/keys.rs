//! What a key means to the login screen, from what scaena's keyboard made of
//! it.
//!
//! The compositor's keymap and modifiers go to scaena's keyboard
//! (`pleamar::embed::Host::keymap`, `Host::modifiers`; the group with a layout
//! chosen on the login screen), which turns a key into its keysym and its
//! text with libxkbcommon, composing dead keys and the Compose key with the
//! locale's compose table. The greeter asks it with `Keys::translate`, never
//! `Sheet::key_event`: no key reaches the scene (and its sheets are
//! `TextTo::Nothing`, so none would if one were handed to them).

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
        keysyms::KEY_Escape => Some(Key::Escape),
        keysyms::KEY_BackSpace => Some(Key::Backspace),
        keysyms::KEY_Tab if mods.shift => Some(Key::BackTab),
        keysyms::KEY_ISO_Left_Tab => Some(Key::BackTab),
        keysyms::KEY_Tab => Some(Key::Tab),
        keysyms::KEY_Up | keysyms::KEY_KP_Up => Some(Key::Up),
        keysyms::KEY_Down | keysyms::KEY_KP_Down => Some(Key::Down),
        keysyms::KEY_Left | keysyms::KEY_KP_Left => Some(Key::Left),
        keysyms::KEY_Right | keysyms::KEY_KP_Right => Some(Key::Right),
        keysyms::KEY_Home | keysyms::KEY_KP_Home => Some(Key::Home),
        keysyms::KEY_End | keysyms::KEY_KP_End => Some(Key::End),
        keysyms::KEY_u | keysyms::KEY_U if mods.ctrl => Some(Key::ClearLine),
        _ if mods.ctrl || mods.alt || mods.logo => None,
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use pleamar::embed::{KeyState, Keys};

    use super::meaning;
    use crate::state::Key;

    /// Linux key codes.
    const KEY_Q: u32 = 16;
    const KEY_W: u32 = 17;
    const KEY_E: u32 = 18;
    const KEY_U: u32 = 22;
    const KEY_A: u32 = 30;
    const KEY_TAB: u32 = 15;
    const KEY_UP: u32 = 103;
    const KEY_APOSTROPHE: u32 = 40;
    const KEY_ENTER: u32 = 28;
    const KEY_ESC: u32 = 1;

    fn keys(layout: &str, variant: &str) -> Keys {
        let keys = Keys::default();
        keys.keymap_names(layout, variant, None).expect("the test keymap");
        keys
    }

    fn texts(keys: &Keys, codes: &[u32]) -> String {
        let mut out = String::new();
        for &code in codes {
            if let Some(Key::Text(ref t)) = keys.translate(code, KeyState::Pressed).and_then(meaning) {
                out.push_str(t);
            }
            keys.translate(code, KeyState::Released);
        }
        out
    }

    /// US international: a dead acute and an e type one é; Russian: its letters.
    #[test]
    fn dead_keys_compose_and_other_layouts_type_their_letters() {
        let us = keys("us", "intl");
        let t = us.translate(KEY_APOSTROPHE, KeyState::Pressed).unwrap();
        assert!(t.composing && meaning(t).is_none(), "a dead key types nothing yet");
        assert_eq!(texts(&us, &[KEY_E, KEY_A, KEY_APOSTROPHE, KEY_A]), "éaá");
        assert_eq!(texts(&keys("ru", ""), &[KEY_Q, KEY_W, KEY_E]), "йцу");
    }

    /// The keys that move and answer are the greeter's in any layout; chords
    /// type nothing; Shift+Tab goes back.
    #[test]
    fn the_greeters_keys() {
        for k in [keys("ru", ""), keys("us", "")] {
            let key = |code| k.translate(code, KeyState::Pressed).and_then(meaning);
            assert_eq!(key(KEY_ENTER), Some(Key::Enter));
            assert_eq!(key(KEY_ESC), Some(Key::Escape));
            assert_eq!(key(KEY_TAB), Some(Key::Tab));
            assert_eq!(key(KEY_UP), Some(Key::Up));
            // Shift (its xkb modifier bit, as wl_keyboard.modifiers says it).
            k.modifiers(1, 0, 0, 0);
            assert_eq!(key(KEY_TAB), Some(Key::BackTab));
            k.modifiers(0, 0, 0, 0);
        }
        let us = keys("us", "");
        let key = |code| us.translate(code, KeyState::Pressed).and_then(meaning);
        us.modifiers(1 << 2, 0, 0, 0);
        assert_eq!(key(KEY_U), Some(Key::ClearLine));
        assert_eq!(key(KEY_A), None, "Ctrl+A types nothing");
    }
}
