//! Win32 window enumeration and focus. Matching uses the process image name, or for a packaged app the
//! name the shell shows for it. Titles are read to skip empty tool windows, and for an app inside
//! `ApplicationFrameHost.exe` that nothing else names (`packaged`).

#![cfg(target_os = "windows")]

use super::{packaged, shell};
use crate::os::launcher::spoken_name;
use crate::os::switcher::{
    display_name_for_app_id, CatalogSwitcher, SwitchBackend, SwitchError, WindowInfo, WINDOW_CAP,
};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    SW_RESTORE,
};

pub type WindowsWindowSwitcher = CatalogSwitcher<WindowsSwitchBackend>;

pub fn windows_window_switcher() -> WindowsWindowSwitcher {
    CatalogSwitcher::new(WindowsSwitchBackend)
}

pub struct WindowsSwitchBackend;

impl SwitchBackend for WindowsSwitchBackend {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        let mut handles: Vec<HWND> = Vec::new();
        unsafe {
            EnumWindows(
                Some(shell::collect),
                LPARAM(&mut handles as *mut Vec<HWND> as isize),
            )
        }
        .map_err(|e| SwitchError::Backend(format!("EnumWindows failed: {e}")))?;
        Ok(handles
            .into_iter()
            .filter_map(window_info)
            .take(WINDOW_CAP)
            .collect())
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

fn window_info(hwnd: HWND) -> Option<WindowInfo> {
    let mut title = [0u16; 8];
    if !unsafe { IsWindowVisible(hwnd) }.as_bool()
        || unsafe { GetWindowTextW(hwnd, &mut title) } == 0
    {
        return None;
    }
    let win = shell::win(hwnd);
    if win.pid == 0 {
        return None;
    }
    let image = process_image_name(win.pid).unwrap_or_else(|_| "unknown".into());
    if !packaged::is_app(&shell::class(hwnd), &image, shell::cloaked(hwnd)) {
        return None;
    }
    let (app_id, app_name) = if packaged::is_frame_host(&image) {
        // `None` until the app in a new frame can be told: it is not listed under the host's name.
        let app = shell::app_in(&shell::frame(win, &|pid| process_image_name(pid).ok()))?;
        (app.app_id, app.app_name)
    } else {
        let name = shell::process_app_id(win.pid)
            .and_then(|id| shell::shown_name(&id))
            .map(|name| spoken_name(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| display_name_for_app_id(&image));
        (image, name)
    };
    Some(WindowInfo {
        id: win.window,
        app_id,
        app_name,
        // The frame's own process, not the app's: it is the one that stays with this window, and the
        // tree reader answers with the same one.
        pid: win.pid,
    })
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
