//! Pure-Rust W3C `KeyboardEvent.code` and Unicode character mapping to X11 keysyms and modifier
//! masks. Compiled and tested on every target.

use crate::os::Chord;

pub const XK_SHIFT_L: u32 = 0xffe1;
pub const XK_ESCAPE: u32 = 0xff1b;
pub const XK_TAB: u32 = 0xff09;

/// X11 modifier masks for `XGrabKey`.
pub const MOD_SHIFT: u16 = 1 << 0;
pub const MOD_LOCK: u16 = 1 << 1; // CapsLock
pub const MOD_CONTROL: u16 = 1 << 2;
pub const MOD_MOD1: u16 = 1 << 3; // Alt
pub const MOD_MOD2: u16 = 1 << 4; // NumLock
pub const MOD_MOD4: u16 = 1 << 6; // Super / Meta

/// CapsLock and NumLock combinations that must also be grabbed so a chord still fires when either
/// lock is active.
pub const LOCK_MASKS: [u16; 4] = [0, MOD_LOCK, MOD_MOD2, MOD_LOCK | MOD_MOD2];

pub fn chord_modifiers(chord: &Chord) -> u16 {
    let mut mask = 0u16;
    if chord.shift {
        mask |= MOD_SHIFT;
    }
    if chord.ctrl {
        mask |= MOD_CONTROL;
    }
    if chord.alt {
        mask |= MOD_MOD1;
    }
    if chord.meta {
        mask |= MOD_MOD4;
    }
    mask
}

/// Translates a W3C `KeyboardEvent.code` string to an X11 keysym.
pub fn code_to_keysym(code: &str) -> Option<u32> {
    if let Some(letter) = code.strip_prefix("Key") {
        let mut chars = letter.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_uppercase() {
                return Some(c.to_ascii_lowercase() as u32);
            }
        }
    }
    if let Some(digit) = code.strip_prefix("Digit") {
        let mut chars = digit.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_digit() {
                return Some(c as u32);
            }
        }
    }
    match code {
        "Space" => Some(0x0020),
        "Escape" => Some(XK_ESCAPE),
        "Tab" => Some(XK_TAB),
        "Enter" => Some(0xff0d),
        "Backspace" => Some(0xff08),
        "Delete" => Some(0xffff),
        "Insert" => Some(0xff63),
        "Home" => Some(0xff50),
        "End" => Some(0xff57),
        "PageUp" => Some(0xff55),
        "PageDown" => Some(0xff56),
        "ArrowLeft" => Some(0xff51),
        "ArrowUp" => Some(0xff52),
        "ArrowRight" => Some(0xff53),
        "ArrowDown" => Some(0xff54),
        "Minus" => Some(0x002d),
        "Equal" => Some(0x003d),
        "BracketLeft" => Some(0x005b),
        "BracketRight" => Some(0x005d),
        "Backslash" => Some(0x005c),
        "Semicolon" => Some(0x003b),
        "Quote" => Some(0x0027),
        "Backquote" => Some(0x0060),
        "Comma" => Some(0x002c),
        "Period" => Some(0x002e),
        "Slash" => Some(0x002f),
        "F1" => Some(0xffbe),
        "F2" => Some(0xffbf),
        "F3" => Some(0xffc0),
        "F4" => Some(0xffc1),
        "F5" => Some(0xffc2),
        "F6" => Some(0xffc3),
        "F7" => Some(0xffc4),
        "F8" => Some(0xffc5),
        "F9" => Some(0xffc6),
        "F10" => Some(0xffc7),
        "F11" => Some(0xffc8),
        "F12" => Some(0xffc9),
        _ => None,
    }
}

/// Translates a printable character (or tab) from an `InsertText` into an X11 keysym.
/// Refuses line breaks and control characters so insertion can never synthesize Enter.
pub fn char_to_keysym(c: char) -> Option<u32> {
    if matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
        return None;
    }
    if c == '\t' {
        return Some(XK_TAB);
    }
    if c.is_control() {
        return None;
    }
    let cp = c as u32;
    if (0x20..=0x7e).contains(&cp) || (0xa0..=0xff).contains(&cp) {
        Some(cp)
    } else if cp <= 0x0010_ffff {
        Some(0x0100_0000 | cp)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_w3c_codes_to_x11_keysyms() {
        assert_eq!(code_to_keysym("Space"), Some(0x0020));
        assert_eq!(code_to_keysym("KeyV"), Some(b'v' as u32));
        assert_eq!(code_to_keysym("Digit5"), Some(b'5' as u32));
        assert_eq!(code_to_keysym("Escape"), Some(XK_ESCAPE));
        assert_eq!(code_to_keysym("F12"), Some(0xffc9));
        assert_eq!(code_to_keysym("NoSuchKey"), None);
    }

    #[test]
    fn chord_modifier_mask_combines_bits() {
        let chord = Chord {
            ctrl: true,
            alt: true,
            shift: false,
            meta: true,
            code: "Space".into(),
        };
        assert_eq!(chord_modifiers(&chord), MOD_CONTROL | MOD_MOD1 | MOD_MOD4);
    }

    #[test]
    fn char_to_keysym_accepts_text_and_refuses_newlines_and_controls() {
        assert_eq!(char_to_keysym('A'), Some(0x41));
        assert_eq!(char_to_keysym('\t'), Some(XK_TAB));
        assert_eq!(char_to_keysym('é'), Some(0xe9));
        assert_eq!(char_to_keysym('—'), Some(0x0100_2014));
        assert_eq!(char_to_keysym('\n'), None);
        assert_eq!(char_to_keysym('\r'), None);
        assert_eq!(char_to_keysym('\u{2028}'), None);
        assert_eq!(char_to_keysym('\u{1b}'), None);
    }
}
