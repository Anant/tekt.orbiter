//! Win32 host for paced insertion. Built only on Windows; the engine in `insert.rs` is what
//! every CI target tests.

#![cfg(target_os = "windows")]

use super::insert::{ClipboardSnapshot, FieldKind, InsertHost, PACE};
use crate::os::{Focus, FocusError, FocusTarget, InsertError, InsertText, TextInput};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::thread;
use windows::Win32::Foundation::{CloseHandle, HGLOBAL, HWND, MAX_PATH};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW, GetWindowThreadProcessId,
    GUITHREADINFO, GWL_STYLE,
};

const CF_UNICODETEXT: u32 = 13;
const ES_PASSWORD: i32 = 0x0020;
const EM_GETPASSWORDCHAR: u32 = 0x00D2;

pub struct WindowsFocus;

impl Focus for WindowsFocus {
    fn current(&self) -> Result<FocusTarget, FocusError> {
        current_target().map_err(|e| match e {
            InsertError::FocusMoved => FocusError::NoTarget,
            InsertError::Backend(s) => FocusError::Backend(s),
            other => FocusError::Backend(format!("{other:?}")),
        })
    }
}

pub struct WindowsTextInput {
    host: Win32Host,
}

impl WindowsTextInput {
    pub fn new() -> Self {
        Self { host: Win32Host }
    }
}

impl Default for WindowsTextInput {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInput for WindowsTextInput {
    fn insert(&mut self, target: &FocusTarget, text: &InsertText) -> Result<(), InsertError> {
        super::insert::insert_paced(&mut self.host, target, text)
    }
}

struct Win32Host;

impl InsertHost for Win32Host {
    fn current_focus(&self) -> Result<FocusTarget, InsertError> {
        current_target()
    }

    fn field_kind(&self) -> Result<FieldKind, InsertError> {
        Ok(focused_field_kind())
    }

    fn save_clipboard(&mut self) -> Result<ClipboardSnapshot, InsertError> {
        clipboard_snapshot()
    }

    fn restore_clipboard(&mut self, snapshot: &ClipboardSnapshot) -> Result<(), InsertError> {
        restore_clipboard(snapshot)
    }

    fn type_unicode(&mut self, unit: u16) -> Result<(), InsertError> {
        send_unicode(unit)
    }

    fn pace(&mut self) {
        thread::sleep(PACE);
    }
}

fn current_target() -> Result<FocusTarget, InsertError> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return Err(InsertError::FocusMoved);
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return Err(InsertError::Backend(
                "GetWindowThreadProcessId named no process for the foreground window".into(),
            ));
        }
        if pid == std::process::id() {
            return Err(InsertError::FocusMoved);
        }
        let app_id = process_image_name(pid)?;
        let control = focused_control(tid).unwrap_or(0);
        Ok(FocusTarget {
            app_id,
            pid,
            window: hwnd.0 as u64,
            control,
        })
    }
}

fn focused_control(tid: u32) -> Option<u64> {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut info).is_err() {
            return None;
        }
        let focus = info.hwndFocus;
        if focus.0.is_null() {
            None
        } else {
            Some(focus.0 as u64)
        }
    }
}

fn process_image_name(pid: u32) -> Result<String, InsertError> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| InsertError::Backend(format!("OpenProcess({pid}) failed: {e}")))?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.map_err(|e| InsertError::Backend(format!("QueryFullProcessImageNameW failed: {e}")))?;
        let path = OsString::from_wide(&buf[..len as usize]);
        let name = Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| {
                InsertError::Backend("the foreground process has no executable file name".into())
            })?;
        Ok(name)
    }
}

fn focused_field_kind() -> FieldKind {
    if uia_is_password() == Some(true) || win32_is_password() {
        return FieldKind::Password;
    }
    match uia_is_password() {
        Some(false) => FieldKind::Text,
        Some(true) => FieldKind::Password,
        None => {
            // UIA did not answer. A Win32 edit without ES_PASSWORD is still a text field;
            // anything else we could not inspect is refused rather than guessed.
            if focused_hwnd().is_some_and(is_edit_class) {
                FieldKind::Text
            } else {
                FieldKind::Unknown
            }
        }
    }
}

fn uia_is_password() -> Option<bool> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = uia.GetFocusedElement().ok()?;
        element.CurrentIsPassword().ok().map(|b| b.as_bool())
    }
}

fn win32_is_password() -> bool {
    let Some(hwnd) = focused_hwnd() else {
        return false;
    };
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        if style & ES_PASSWORD != 0 {
            return true;
        }
        if is_edit_class(hwnd) {
            let ch = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd,
                EM_GETPASSWORDCHAR,
                None,
                None,
            );
            return ch.0 != 0;
        }
        false
    }
}

fn focused_hwnd() -> Option<HWND> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&mut pid));
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut info).is_err() || info.hwndFocus.0.is_null() {
            return None;
        }
        Some(info.hwndFocus)
    }
}

fn is_edit_class(hwnd: HWND) -> bool {
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut buf);
        if n <= 0 {
            return false;
        }
        let name = String::from_utf16_lossy(&buf[..n as usize]);
        name.eq_ignore_ascii_case("Edit")
    }
}

fn clipboard_snapshot() -> Result<ClipboardSnapshot, InsertError> {
    unsafe {
        let sequence = GetClipboardSequenceNumber();
        OpenClipboard(None)
            .map_err(|e| InsertError::Backend(format!("OpenClipboard failed while saving: {e}")))?;
        let text = read_clipboard_unicode();
        let _ = CloseClipboard();
        Ok(ClipboardSnapshot { text, sequence })
    }
}

fn read_clipboard_unicode() -> Option<String> {
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        if handle.0.is_null() {
            return None;
        }
        let mem = HGLOBAL(handle.0);
        let ptr = GlobalLock(mem) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 1_000_000 {
                break;
            }
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        let _ = GlobalUnlock(mem);
        Some(text)
    }
}

fn restore_clipboard(snapshot: &ClipboardSnapshot) -> Result<(), InsertError> {
    unsafe {
        // Nothing on the clipboard moved, so putting the snapshot back would only fight a
        // listener that already saw the original generation.
        if GetClipboardSequenceNumber() == snapshot.sequence {
            return Ok(());
        }
        OpenClipboard(None).map_err(|e| {
            InsertError::Backend(format!("OpenClipboard failed while restoring: {e}"))
        })?;
        let result = write_clipboard_unicode(snapshot.text.as_deref().unwrap_or(""));
        let _ = CloseClipboard();
        result
    }
}

fn write_clipboard_unicode(text: &str) -> Result<(), InsertError> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};

    unsafe {
        EmptyClipboard().map_err(|e| {
            InsertError::Backend(format!("EmptyClipboard failed while restoring: {e}"))
        })?;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = wide.len() * 2;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| {
            InsertError::Backend(format!("GlobalAlloc failed while restoring clipboard: {e}"))
        })?;
        let ptr = GlobalLock(mem) as *mut u16;
        if ptr.is_null() {
            return Err(InsertError::Backend(
                "GlobalLock failed while restoring clipboard".into(),
            ));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(mem);
        if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_err() {
            return Err(InsertError::Backend(
                "SetClipboardData failed while restoring the clipboard".into(),
            ));
        }
        Ok(())
    }
}

fn send_unicode(unit: u16) -> Result<(), InsertError> {
    if unit == b'\r' as u16 || unit == b'\n' as u16 {
        return Err(InsertError::WouldSubmit);
    }
    unsafe {
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let sent = SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
        if sent != 2 {
            return Err(InsertError::Refused(
                "SendInput was blocked; the focused window may be elevated".into(),
            ));
        }
        Ok(())
    }
}
