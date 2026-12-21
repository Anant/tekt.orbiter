//! macOS text insertion adapter.
//!
//! Checks Accessibility trust (`AXIsProcessTrusted`), refuses insertion while macOS Secure Event
//! Input is active (password fields), verifies focus has not moved off the bound `FocusTarget`,
//! and injects UTF-16 chunks via `CGEventKeyboardSetUnicodeString`. `InsertText` already excludes
//! line breaks and control characters, so insertion never sends Return.

use crate::os::{CancelFlag, FocusTarget, InsertError, InsertText, TextInput};

/// Splits `text` into UTF-16 chunks of at most `max_units` code units without splitting a
/// surrogate pair across chunks. `CGEventKeyboardSetUnicodeString` accepts at most 20 UTF-16 units.
pub fn chunk_utf16(text: &str, max_units: usize) -> Vec<Vec<u16>> {
    let limit = max_units.max(2);
    let mut chunks = Vec::new();
    let mut current = Vec::new();
    for ch in text.chars() {
        let mut buf = [0u16; 2];
        let encoded = ch.encode_utf16(&mut buf);
        if current.len() + encoded.len() > limit && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.extend_from_slice(encoded);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[derive(Default)]
pub struct MacTextInput;

impl MacTextInput {
    pub fn new() -> Self {
        Self
    }
}

impl TextInput for MacTextInput {
    fn insert(
        &mut self,
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn CancelFlag,
    ) -> Result<(), InsertError> {
        if cancel.is_cancelled() {
            return Err(InsertError::Cancelled);
        }
        #[cfg(target_os = "macos")]
        {
            cg_text::insert(target, text, cancel)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (target, text, cancel);
            Err(InsertError::Unsupported)
        }
    }
}

#[cfg(target_os = "macos")]
mod cg_text {
    use super::super::focus::MacFocus;
    use super::*;
    use crate::os::Focus;
    use std::ffi::c_void;
    use std::ptr;

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const MAX_UNICODE_UNITS: usize = 20;

    type CGEventRef = *mut c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn IsSecureEventInputEnabled() -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventKeyboardSetUnicodeString(
            event: CGEventRef,
            string_length: usize,
            unicode_string: *const u16,
        );
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    pub fn insert(
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn CancelFlag,
    ) -> Result<(), InsertError> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(InsertError::PermissionDenied);
        }
        if unsafe { IsSecureEventInputEnabled() } {
            return Err(InsertError::Refused(
                "macOS secure event input is active".into(),
            ));
        }
        let now = MacFocus::new()
            .current()
            .map_err(|_| InsertError::FocusMoved)?;
        if now.pid != target.pid {
            return Err(InsertError::FocusMoved);
        }

        for chunk in chunk_utf16(text.as_str(), MAX_UNICODE_UNITS) {
            if cancel.is_cancelled() {
                return Err(InsertError::Cancelled);
            }
            unsafe {
                let down = CGEventCreateKeyboardEvent(ptr::null(), 0, true);
                if down.is_null() {
                    return Err(InsertError::Backend(
                        "CGEventCreateKeyboardEvent returned null".into(),
                    ));
                }
                CGEventKeyboardSetUnicodeString(down, chunk.len(), chunk.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down);

                let up = CGEventCreateKeyboardEvent(ptr::null(), 0, false);
                if !up.is_null() {
                    CGEventKeyboardSetUnicodeString(up, chunk.len(), chunk.as_ptr());
                    CGEventPost(K_CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_utf16_without_splitting_surrogate_pairs() {
        let s = "hello 😀 world 😀!";
        let chunks = chunk_utf16(s, 7);
        assert!(chunks.iter().all(|c| c.len() <= 7));
        let reconstructed: String = chunks
            .iter()
            .map(|c| String::from_utf16(c).expect("surrogate pair was split"))
            .collect();
        assert_eq!(reconstructed, s);
    }

    #[test]
    fn empty_text_produces_no_chunks() {
        assert!(chunk_utf16("", 20).is_empty());
    }
}
