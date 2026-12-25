//! Remembers the last window in front that was not Orbiter's, for a dictation started while Orbiter
//! has the keyboard (#377). Windows does not keep that, and the order of the windows on screen does
//! not say it: one held on top of the others is first whether or not it was ever used.
//!
//! Only the handle is kept. No title is read.

#![cfg(target_os = "windows")]

use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

static LAST: AtomicIsize = AtomicIsize::new(0);

/// The taskbar, the tray flyout, the desktop and the Alt-Tab list are in front for a moment on the
/// way to Orbiter. Nobody dictates into them, and one of them would replace the window that counts.
const SHELL: [&str; 9] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Progman",
    "WorkerW",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
];

/// Call once, on a thread that runs a message loop: that is where Windows delivers the event.
pub fn watch() -> Result<(), String> {
    note(unsafe { GetForegroundWindow() });
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        return Err("SetWinEventHook was refused".into());
    }
    Ok(())
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    note(hwnd);
}

fn note(hwnd: HWND) {
    if !hwnd.is_invalid() && owner(hwnd).is_some() && !SHELL.contains(&class(hwnd).as_str()) {
        LAST.store(hwnd.0 as isize, Ordering::SeqCst);
    }
}

/// The remembered window and its process, while it is still on screen.
pub fn last() -> Option<(HWND, u32)> {
    let hwnd = HWND(LAST.load(Ordering::SeqCst) as *mut _);
    let up = unsafe {
        IsWindow(Some(hwnd)).as_bool()
            && IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
    };
    owner(hwnd).filter(|_| up).map(|pid| (hwnd, pid))
}

/// The process that owns `hwnd`, unless that is Orbiter.
fn owner(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0 && pid != std::process::id()).then_some(pid)
}

fn class(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
    };

    #[test]
    fn orbiters_own_window_is_never_remembered() {
        let own = unsafe {
            CreateWindowExW(
                // `quiet`'s test is watching the foreground window at the same time.
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("orbiter foreground test"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .expect("this check needs a desktop to put a window on");
        note(own);
        assert_ne!(LAST.load(Ordering::SeqCst), own.0 as isize);
        // Even if it were, it would not be offered.
        LAST.store(own.0 as isize, Ordering::SeqCst);
        assert!(last().is_none());
        let _ = unsafe { DestroyWindow(own) };
        assert!(last().is_none());
    }
}
