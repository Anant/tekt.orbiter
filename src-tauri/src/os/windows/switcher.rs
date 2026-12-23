//! Win32 window enumeration and focus. Titles are read only to skip empty tool windows; matching
//! uses the process image name.

#![cfg(target_os = "windows")]

use crate::os::switcher::{
    display_name_for_app_id, CatalogSwitcher, SwitchBackend, SwitchError, WindowInfo, WINDOW_CAP,
};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetForegroundWindow, ShowWindow, SW_RESTORE,
};

pub type WindowsWindowSwitcher = CatalogSwitcher<WindowsSwitchBackend>;

pub fn windows_window_switcher() -> WindowsWindowSwitcher {
    CatalogSwitcher::new(WindowsSwitchBackend)
}

pub struct WindowsSwitchBackend;

impl SwitchBackend for WindowsSwitchBackend {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        let mut found: Vec<WindowInfo> = Vec::new();
        unsafe {
            EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut _ as isize))
                .map_err(|e| SwitchError::Backend(format!("EnumWindows failed: {e}")))?;
        }
        Ok(found)
    }

    fn focus_window(&self, window: &WindowInfo) -> Result<(), SwitchError> {
        let hwnd = HWND(window.id as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err(SwitchError::Backend(
                    "SetForegroundWindow was refused; the target may be elevated".into(),
                ));
            }
        }
        Ok(())
    }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = &mut *(lparam.0 as *mut Vec<WindowInfo>);
    if found.len() >= WINDOW_CAP {
        return BOOL(0);
    }
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut title = [0u16; 8];
    if GetWindowTextW(hwnd, &mut title) == 0 {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }
    let app_id = process_image_name(pid).unwrap_or_else(|_| "unknown".into());
    found.push(WindowInfo {
        id: hwnd.0 as u64,
        app_name: display_name_for_app_id(&app_id),
        app_id,
        pid,
    });
    BOOL(1)
}

fn process_image_name(pid: u32) -> Result<String, SwitchError> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| SwitchError::Backend(format!("OpenProcess({pid}) failed: {e}")))?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.map_err(|e| SwitchError::Backend(format!("QueryFullProcessImageNameW failed: {e}")))?;
        let path = OsString::from_wide(&buf[..len as usize]);
        Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| SwitchError::Backend("the process has no executable file name".into()))
    }
}
