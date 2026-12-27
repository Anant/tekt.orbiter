//! Puts a dictation that lost its target on the clipboard (#377). It replaces what the user had
//! copied, because it has to still be there when they paste, and the message says that it was copied.

#![cfg(target_os = "windows")]

use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

/// Anything with this format on it is left out of clipboard history and its cloud sync: what was
/// said stays on this computer (principle 2).
const KEEP_OUT_OF_HISTORY: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");

pub struct WindowsClipboard;

impl crate::os::Clipboard for WindowsClipboard {
    fn copy(&mut self, text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let _open = Open::new()?;
        unsafe {
            EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
            put(CF_UNICODETEXT.0 as u32, &units)?;
            let private = RegisterClipboardFormatW(KEEP_OUT_OF_HISTORY);
            if private == 0 || put(private, &[0u16]).is_err() {
                let _ = EmptyClipboard();
                return Err("Windows would not keep it out of the clipboard history".into());
            }
        }
        Ok(())
    }

    fn paste_keys(&self) -> &'static str {
        "Ctrl+V"
    }
}

unsafe fn put(format: u32, units: &[u16]) -> Result<(), String> {
    let block: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(units))
        .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
    let at = GlobalLock(block) as *mut u16;
    if at.is_null() {
        let _ = GlobalFree(Some(block));
        return Err("GlobalLock failed".into());
    }
    std::ptr::copy_nonoverlapping(units.as_ptr(), at, units.len());
    let _ = GlobalUnlock(block);
    // Windows owns the block once this succeeds.
    if let Err(error) = SetClipboardData(format, Some(HANDLE(block.0))) {
        let _ = GlobalFree(Some(block));
        return Err(format!("SetClipboardData failed: {error}"));
    }
    Ok(())
}

/// The open clipboard and the window that owns it. `SetClipboardData` needs an owner, and this
/// thread has no window of its own.
struct Open(HWND);

impl Open {
    fn new() -> Result<Self, String> {
        let owner = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
        // Clipboard managers open it for a moment after every copy.
        for _ in 0..20 {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self(owner));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = unsafe { DestroyWindow(owner) };
        Err("another app is holding the clipboard".into())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::Clipboard;
    use windows::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable};

    #[test]
    fn a_copy_can_be_pasted_and_stays_out_of_the_clipboard_history() {
        let said = "naïve café, 日本語 🚀";
        WindowsClipboard.copy(said).unwrap();
        let _open = Open::new().unwrap();
        let read = unsafe {
            let data = GetClipboardData(CF_UNICODETEXT.0 as u32).unwrap();
            let at = GlobalLock(HGLOBAL(data.0)) as *const u16;
            let text = PCWSTR(at).to_string().unwrap();
            let _ = GlobalUnlock(HGLOBAL(data.0));
            text
        };
        assert_eq!(read, said);
        let private = unsafe { RegisterClipboardFormatW(KEEP_OUT_OF_HISTORY) };
        assert!(unsafe { IsClipboardFormatAvailable(private) }.is_ok());
    }
}
