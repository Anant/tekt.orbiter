//! Win32 host for paced insertion. Built only on Windows; the engine in `insert.rs` is what
//! every CI target tests.

#![cfg(target_os = "windows")]

use super::foreground;
use super::identity::element_identity;
use super::insert::{FieldKind, InsertHost, PACE};
use crate::os::{CancelFlag, Focus, FocusError, FocusTarget, InsertError, InsertText, TextInput};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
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
    SetForegroundWindow, GUITHREADINFO, GWL_STYLE,
};

const ES_PASSWORD: i32 = 0x0020;
const EM_GETPASSWORDCHAR: u32 = 0x00D2;

/// How long a window handed the keyboard back has to show which field has the caret.
const HAND_BACK: Duration = Duration::from_millis(600);
const HAND_BACK_POLL: Duration = Duration::from_millis(40);

pub struct WindowsFocus;

impl Focus for WindowsFocus {
    fn current(&self) -> Result<FocusTarget, FocusError> {
        current_target().map_err(|e| match e {
            InsertError::FocusMoved => FocusError::NoTarget,
            InsertError::Backend(s) => FocusError::Backend(s),
            InsertError::Refused(s) => FocusError::Backend(s),
            other => FocusError::Backend(format!("{other:?}")),
        })
    }

    fn previous(&self) -> Option<FocusTarget> {
        let (hwnd, pid) = foreground::last()?;
        Some(FocusTarget {
            app_id: process_image_name(pid).ok()?,
            pid,
            window: hwnd.0 as u64,
            control: 0,
            element: 0,
        })
    }

    fn hand_back(&self, window: &FocusTarget) -> Result<FocusTarget, FocusError> {
        // The handle may have been given to another window since.
        let (hwnd, _) = foreground::last()
            .filter(|(hwnd, pid)| (hwnd.0 as u64, *pid) == (window.window, window.pid))
            .ok_or(FocusError::NoTarget)?;
        // Windows allows this from the process that is in front, which is the only time it is asked.
        if !unsafe { SetForegroundWindow(hwnd) }.as_bool() {
            return Err(FocusError::Backend(
                "SetForegroundWindow was refused".into(),
            ));
        }
        // An app puts its caret back after its window is in front, and a browser a moment later
        // still, so the field counts once it reads the same twice.
        let until = Instant::now() + HAND_BACK;
        let mut seen = None;
        while Instant::now() < until {
            thread::sleep(HAND_BACK_POLL);
            let now = current_target().ok().filter(|t| t.window == window.window);
            if now.is_some() && now == seen {
                return now.ok_or(FocusError::NoTarget);
            }
            seen = now;
        }
        Err(FocusError::NoTarget)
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
    fn insert(
        &mut self,
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn CancelFlag,
    ) -> Result<(), InsertError> {
        super::insert::insert_paced(&mut self.host, target, text, cancel)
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

    fn type_unicode(&mut self, unit: u16) -> Result<(), InsertError> {
        send_unicode(unit)
    }

    fn pace(&mut self) {
        thread::sleep(PACE);
    }
}

/// The executable in front, whoever's it is. Asks nothing of the app itself, unlike `current_target`.
pub(super) fn front_app() -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    (pid != 0).then(|| process_image_name(pid).ok()).flatten()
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
        let classic_edit = focused_hwnd().is_some_and(is_edit_class);
        let runtime = uia_runtime_id();
        let element = element_identity(runtime.as_deref(), control, classic_edit)?;
        Ok(FocusTarget {
            app_id,
            pid,
            window: hwnd.0 as u64,
            control,
            element,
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

pub(super) fn process_image_name(pid: u32) -> Result<String, InsertError> {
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

fn uia_focused() -> Option<windows::Win32::UI::Accessibility::IUIAutomationElement> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        uia.GetFocusedElement().ok()
    }
}

fn uia_is_password() -> Option<bool> {
    uia_focused()
        .and_then(|element| unsafe { element.CurrentIsPassword().ok().map(|b| b.as_bool()) })
}

fn uia_runtime_id() -> Option<Vec<i32>> {
    let element = uia_focused()?;
    unsafe {
        let psa = element.GetRuntimeId().ok()?;
        if psa.is_null() {
            return None;
        }
        let ids = read_runtime_id(psa);
        let _ = SafeArrayDestroy(psa);
        ids
    }
}

pub(super) unsafe fn read_runtime_id(psa: *mut SAFEARRAY) -> Option<Vec<i32>> {
    let lb = SafeArrayGetLBound(psa, 1).ok()?;
    let ub = SafeArrayGetUBound(psa, 1).ok()?;
    if ub < lb {
        return None;
    }
    let mut ids = Vec::with_capacity((ub - lb + 1) as usize);
    for i in lb..=ub {
        let mut value = 0i32;
        SafeArrayGetElement(psa, &i, &mut value as *mut i32 as *mut _).ok()?;
        ids.push(value);
    }
    if ids.is_empty() {
        None
    } else {
        Some(ids)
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
