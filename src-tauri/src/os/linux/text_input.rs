//! Linux text insertion adapter.
//!
//! X11 uses the XTest extension via `x11rb` after verifying `_NET_ACTIVE_WINDOW` still matches
//! the bound `FocusTarget`. `InsertText` already excludes line breaks and control characters,
//! so insertion never synthesizes Enter.
//!
//! Wayland gives no permitted path to inject text into another application, so on Wayland (and
//! unknown sessions) `insert()` returns `Err(InsertError::Unsupported)` rather than failing
//! silently.

use super::Session;
use crate::os::{CancelFlag, FocusTarget, InsertError, InsertText, TextInput};

/// Looks up `(keycode, needs_shift)` for `keysym` inside a flat X11 keyboard mapping reply.
pub fn find_keycode_for_keysym(
    min_keycode: u8,
    keysyms_per_keycode: usize,
    keysyms: &[u32],
    target_keysym: u32,
) -> Option<(u8, bool)> {
    if keysyms_per_keycode == 0 {
        return None;
    }
    for (idx, chunk) in keysyms.chunks(keysyms_per_keycode).enumerate() {
        let keycode = min_keycode.wrapping_add(idx as u8);
        if chunk.first() == Some(&target_keysym) {
            return Some((keycode, false));
        }
        if chunk.get(1) == Some(&target_keysym) {
            return Some((keycode, true));
        }
    }
    None
}

pub struct LinuxTextInput {
    session: Session,
}

impl LinuxTextInput {
    pub fn new(session: Session) -> Self {
        Self { session }
    }
}

impl TextInput for LinuxTextInput {
    fn insert(
        &mut self,
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn CancelFlag,
    ) -> Result<(), InsertError> {
        if cancel.is_cancelled() {
            return Err(InsertError::Cancelled);
        }
        if !matches!(self.session, Session::X11) {
            return Err(InsertError::Unsupported);
        }
        #[cfg(target_os = "linux")]
        {
            x11_text::insert(target, text, cancel)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (target, text, cancel);
            Err(InsertError::Unsupported)
        }
    }
}

#[cfg(target_os = "linux")]
mod x11_text {
    use super::super::focus::x11_focus;
    use super::super::keys::{char_to_keysym, XK_SHIFT_L};
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::protocol::xtest::ConnectionExt as XTestExt;
    use x11rb::rust_connection::RustConnection;

    pub fn insert(
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn CancelFlag,
    ) -> Result<(), InsertError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| InsertError::Backend(format!("X11 connect failed: {e}")))?;
        let root = conn.setup().roots[screen_num].root;

        conn.xtest_get_version(2, 2)
            .map_err(|_| InsertError::Unsupported)?
            .reply()
            .map_err(|_| InsertError::Unsupported)?;

        let active = x11_focus::active_window(&conn, root).map_err(|_| InsertError::FocusMoved)?;
        if active as u64 != target.window {
            return Err(InsertError::FocusMoved);
        }

        let setup = conn.setup();
        let min = setup.min_keycode;
        let count = setup.max_keycode.saturating_sub(min).saturating_add(1);
        let map = conn
            .get_keyboard_mapping(min, count)
            .map_err(|e| InsertError::Backend(e.to_string()))?
            .reply()
            .map_err(|e| InsertError::Backend(e.to_string()))?;
        let per = map.keysyms_per_keycode as usize;
        if per == 0 {
            return Err(InsertError::Backend("empty X11 keyboard mapping".into()));
        }

        let shift_code = find_keycode_for_keysym(min, per, &map.keysyms, XK_SHIFT_L)
            .map(|(kc, _)| kc)
            .unwrap_or(50);

        let spare_code = map
            .keysyms
            .chunks(per)
            .enumerate()
            .rev()
            .find(|(_, chunk)| chunk.iter().all(|&ks| ks == 0))
            .map(|(idx, _)| min.wrapping_add(idx as u8));

        let send_key = |kc: u8, shift: bool| -> Result<(), InsertError> {
            if shift {
                conn.xtest_fake_input(KEY_PRESS_EVENT, shift_code, 0, root, 0, 0, 0)
                    .map_err(|e| InsertError::Backend(e.to_string()))?;
            }
            conn.xtest_fake_input(KEY_PRESS_EVENT, kc, 0, root, 0, 0, 0)
                .map_err(|e| InsertError::Backend(e.to_string()))?;
            conn.xtest_fake_input(KEY_RELEASE_EVENT, kc, 0, root, 0, 0, 0)
                .map_err(|e| InsertError::Backend(e.to_string()))?;
            if shift {
                conn.xtest_fake_input(KEY_RELEASE_EVENT, shift_code, 0, root, 0, 0, 0)
                    .map_err(|e| InsertError::Backend(e.to_string()))?;
            }
            Ok(())
        };

        for ch in text.as_str().chars() {
            if cancel.is_cancelled() {
                return Err(InsertError::Cancelled);
            }
            let keysym = char_to_keysym(ch).ok_or(InsertError::ControlCharacter)?;
            if let Some((kc, needs_shift)) = find_keycode_for_keysym(min, per, &map.keysyms, keysym)
            {
                send_key(kc, needs_shift)?;
            } else if let Some(spare) = spare_code {
                let mut entry = vec![0u32; per];
                entry[0] = keysym;
                conn.change_keyboard_mapping(1, spare, per as u8, &entry)
                    .map_err(|e| InsertError::Backend(e.to_string()))?;
                let _ = conn.flush();
                send_key(spare, false)?;
                let zeros = vec![0u32; per];
                let _ = conn.change_keyboard_mapping(1, spare, per as u8, &zeros);
            } else {
                return Err(InsertError::Refused(format!(
                    "no X11 keycode available for character U+{:04X}",
                    ch as u32
                )));
            }
        }
        conn.flush()
            .map_err(|e| InsertError::Backend(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_unshifted_and_shifted_keysyms_in_keymap() {
        // 3 keycodes starting at 8, 2 keysyms per keycode:
        // keycode 8: ('a', 'A'), keycode 9: ('1', '!'), keycode 10: (0, 0)
        let map = [b'a' as u32, b'A' as u32, b'1' as u32, b'!' as u32, 0, 0];
        assert_eq!(
            find_keycode_for_keysym(8, 2, &map, b'a' as u32),
            Some((8, false))
        );
        assert_eq!(
            find_keycode_for_keysym(8, 2, &map, b'A' as u32),
            Some((8, true))
        );
        assert_eq!(
            find_keycode_for_keysym(8, 2, &map, b'!' as u32),
            Some((9, true))
        );
        assert_eq!(find_keycode_for_keysym(8, 2, &map, b'z' as u32), None);
    }

    #[test]
    fn wayland_and_unknown_sessions_refuse_text_insertion_as_unsupported() {
        let target = FocusTarget {
            app_id: "code".into(),
            pid: 1,
            window: 42,
            control: 0,
            element: 0,
        };
        let text = InsertText::new("hello").unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        for session in [Session::Wayland, Session::Unknown] {
            let mut ti = LinuxTextInput::new(session);
            assert_eq!(
                ti.insert(&target, &text, &cancel),
                Err(InsertError::Unsupported)
            );
        }
    }
}
