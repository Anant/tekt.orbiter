//! Pure-Rust W3C `KeyboardEvent.code` mapping to macOS virtual keycodes (`HIToolbox/Events.h`
//! `kVK_*`) and `CGEventFlags` modifier masks. Compiled and tested on every target.

use crate::os::Chord;

pub const VK_ESCAPE: u16 = 0x35;

/// `CGEventFlags` modifier bitmasks from CoreGraphics.
pub const FLAG_SHIFT: u64 = 1 << 17;
pub const FLAG_CONTROL: u64 = 1 << 18;
pub const FLAG_ALTERNATE: u64 = 1 << 19;
pub const FLAG_COMMAND: u64 = 1 << 20;
pub const MODIFIER_MASK: u64 = FLAG_SHIFT | FLAG_CONTROL | FLAG_ALTERNATE | FLAG_COMMAND;

pub fn chord_event_flags(chord: &Chord) -> u64 {
    let mut flags = 0u64;
    if chord.shift {
        flags |= FLAG_SHIFT;
    }
    if chord.ctrl {
        flags |= FLAG_CONTROL;
    }
    if chord.alt {
        flags |= FLAG_ALTERNATE;
    }
    if chord.meta {
        flags |= FLAG_COMMAND;
    }
    flags
}

pub fn modifiers_match(event_flags: u64, chord: &Chord) -> bool {
    (event_flags & MODIFIER_MASK) == chord_event_flags(chord)
}

/// Translates a W3C `KeyboardEvent.code` name to a macOS virtual keycode (`CGKeyCode`).
pub fn code_to_keycode(code: &str) -> Option<u16> {
    match code {
        "KeyA" => Some(0x00),
        "KeyS" => Some(0x01),
        "KeyD" => Some(0x02),
        "KeyF" => Some(0x03),
        "KeyH" => Some(0x04),
        "KeyG" => Some(0x05),
        "KeyZ" => Some(0x06),
        "KeyX" => Some(0x07),
        "KeyC" => Some(0x08),
        "KeyV" => Some(0x09),
        "KeyB" => Some(0x0b),
        "KeyQ" => Some(0x0c),
        "KeyW" => Some(0x0d),
        "KeyE" => Some(0x0e),
        "KeyR" => Some(0x0f),
        "KeyY" => Some(0x10),
        "KeyT" => Some(0x11),
        "Digit1" => Some(0x12),
        "Digit2" => Some(0x13),
        "Digit3" => Some(0x14),
        "Digit4" => Some(0x15),
        "Digit6" => Some(0x16),
        "Digit5" => Some(0x17),
        "Equal" => Some(0x18),
        "Digit9" => Some(0x19),
        "Digit7" => Some(0x1a),
        "Minus" => Some(0x1b),
        "Digit8" => Some(0x1c),
        "Digit0" => Some(0x1d),
        "BracketRight" => Some(0x1e),
        "KeyO" => Some(0x1f),
        "KeyU" => Some(0x20),
        "BracketLeft" => Some(0x21),
        "KeyI" => Some(0x22),
        "KeyP" => Some(0x23),
        "Enter" => Some(0x24),
        "KeyL" => Some(0x25),
        "KeyJ" => Some(0x26),
        "Quote" => Some(0x27),
        "KeyK" => Some(0x28),
        "Semicolon" => Some(0x29),
        "Backslash" => Some(0x2a),
        "Comma" => Some(0x2b),
        "Slash" => Some(0x2c),
        "KeyN" => Some(0x2d),
        "KeyM" => Some(0x2e),
        "Period" => Some(0x2f),
        "Tab" => Some(0x30),
        "Space" => Some(0x31),
        "Backquote" => Some(0x32),
        "Backspace" => Some(0x33),
        "Escape" => Some(VK_ESCAPE),
        "F5" => Some(0x60),
        "F6" => Some(0x61),
        "F7" => Some(0x62),
        "F3" => Some(0x63),
        "F8" => Some(0x64),
        "F9" => Some(0x65),
        "F11" => Some(0x67),
        "F10" => Some(0x6d),
        "F12" => Some(0x6f),
        "Home" => Some(0x73),
        "PageUp" => Some(0x74),
        "Delete" => Some(0x75),
        "F4" => Some(0x76),
        "End" => Some(0x77),
        "F2" => Some(0x78),
        "PageDown" => Some(0x79),
        "F1" => Some(0x7a),
        "ArrowLeft" => Some(0x7b),
        "ArrowRight" => Some(0x7c),
        "ArrowDown" => Some(0x7d),
        "ArrowUp" => Some(0x7e),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_w3c_codes_to_macos_virtual_keycodes() {
        assert_eq!(code_to_keycode("Space"), Some(0x31));
        assert_eq!(code_to_keycode("Escape"), Some(VK_ESCAPE));
        assert_eq!(code_to_keycode("KeyA"), Some(0x00));
        assert_eq!(code_to_keycode("KeyV"), Some(0x09));
        assert_eq!(code_to_keycode("F12"), Some(0x6f));
        assert_eq!(code_to_keycode("UnknownKey"), None);
    }

    #[test]
    fn modifier_matching_ignores_non_chord_flags() {
        let chord = Chord {
            ctrl: false,
            alt: true,
            shift: true,
            meta: true,
            code: "Space".into(),
        };
        let extra_caps = chord_event_flags(&chord) | (1 << 16);
        assert!(modifiers_match(extra_caps, &chord));
        assert!(!modifiers_match(FLAG_COMMAND, &chord));
    }
}
