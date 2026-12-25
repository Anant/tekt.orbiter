//! Showing, raising and holding Orbiter's own window without taking the keyboard from the app in
//! use, and without moving or resizing it (#377).
//!
//! Tauri cannot do either. In tao 0.37 every change of a window flag, always-on-top included, ends
//! in `ShowWindow(SW_SHOW)`, which activates the window. Its `SetWindowPos` a few lines above asks
//! not to. The flag tao keeps for "visible" is not told about a window shown here, so `hide` is
//! here too: tao's own does nothing for a window it believes is hidden.

#![cfg(target_os = "windows")]

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, IsWindowVisible, SetWindowPos, ShowWindow, HWND_NOTOPMOST,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
};

/// One of Orbiter's own windows.
#[derive(Clone, Copy)]
pub struct QuietWindow(HWND);

impl QuietWindow {
    /// From the raw handle: tauri's `HWND` comes from its own copy of the `windows` crate.
    pub fn new(hwnd: isize) -> Self {
        Self(HWND(hwnd as *mut _))
    }

    /// Brings a hidden or minimised window onto the screen. One that is already there is left
    /// alone: `SW_SHOWNOACTIVATE` puts a snapped or maximised window back to its restored size.
    pub fn show(self) -> Result<(), String> {
        unsafe {
            let minimised = IsIconic(self.0).as_bool();
            if IsWindowVisible(self.0).as_bool() && !minimised {
                return Ok(());
            }
            let before = self.rect()?;
            let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
            if IsIconic(self.0).as_bool() || !IsWindowVisible(self.0).as_bool() {
                return Err("The window could not be shown.".into());
            }
            // A minimised window is parked off screen, and Windows knows where it goes back to.
            if !minimised && self.rect()? != before {
                SetWindowPos(
                    self.0,
                    None,
                    before.left,
                    before.top,
                    before.right - before.left,
                    before.bottom - before.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
                .map_err(|e| format!("The window could not be put back in its place: {e}"))?;
            }
            Ok(())
        }
    }

    pub fn hide(self) {
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    pub fn set_topmost(self, on: bool) -> Result<(), String> {
        unsafe {
            SetWindowPos(
                self.0,
                Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| e.to_string())
    }

    fn rect(self) -> Result<RECT, String> {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.0, &mut rect) }.map_err(|e| e.to_string())?;
        Ok(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowLongW,
        IsZoomed, PeekMessageW, SetForegroundWindow, GWL_EXSTYLE, MSG, PM_REMOVE, SW_MAXIMIZE,
        SW_MINIMIZE, SW_SHOW, WINDOW_EX_STYLE, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
    };

    /// The app being dictated into. On a thread of its own, as another program's window is: windows
    /// of one thread share their focus, and Orbiter never shares its thread with that app.
    struct Editor(HWND, Arc<AtomicBool>, Option<JoinHandle<()>>);

    impl Editor {
        fn new() -> Self {
            let (tx, rx) = std::sync::mpsc::channel();
            let open = Arc::new(AtomicBool::new(true));
            let still = open.clone();
            let thread = std::thread::spawn(move || {
                let window = Real::new(40, 40, 500, 300);
                let _ = unsafe { ShowWindow(window.0, SW_SHOW) };
                tx.send(window.0 .0 as isize).unwrap();
                while still.load(Ordering::SeqCst) {
                    let mut message = MSG::default();
                    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                        unsafe { DispatchMessageW(&message) };
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let hwnd = HWND(rx.recv().unwrap() as *mut _);
            Self(hwnd, open, Some(thread))
        }

        fn focus(&self) {
            for _ in 0..100 {
                // Windows gives the foreground only to a process that has just had input.
                let alt = |flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_MENU,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                };
                let tap = [alt(KEYBD_EVENT_FLAGS(0)), alt(KEYEVENTF_KEYUP)];
                unsafe { SendInput(&tap, std::mem::size_of::<INPUT>() as i32) };
                let _ = unsafe { SetForegroundWindow(self.0) };
                if unsafe { GetForegroundWindow() } == self.0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("the editor never got the foreground, so this check would prove nothing");
        }
    }

    impl Drop for Editor {
        fn drop(&mut self) {
            self.1.store(false, Ordering::SeqCst);
            let _ = self.2.take().map(|thread| thread.join());
        }
    }

    struct Real(HWND);

    impl Real {
        fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("orbiter quiet window test"),
                    WS_OVERLAPPEDWINDOW,
                    x,
                    y,
                    width,
                    height,
                    None,
                    None,
                    None,
                    None,
                )
            };
            Self(hwnd.expect("this check needs a desktop to put two windows on"))
        }

        fn quiet(&self) -> QuietWindow {
            QuietWindow::new(self.0 .0 as isize)
        }

        fn topmost(&self) -> bool {
            unsafe { GetWindowLongW(self.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
        }
    }

    impl Drop for Real {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    /// What the voice shortcut does to Orbiter's window when listening starts, then when it ends.
    fn listen(orbiter: &Real, mut check: impl FnMut(&str)) {
        let window = orbiter.quiet();
        window.show().unwrap();
        check("shown");
        window.set_topmost(true).unwrap();
        assert!(orbiter.topmost());
        check("held on top");
        window.set_topmost(true).unwrap();
        window.set_topmost(true).unwrap();
        check("raised while held");
        window.set_topmost(false).unwrap();
        assert!(!orbiter.topmost());
        check("let go");
    }

    /// Real windows, on the desktop CI's Windows job has. One test, because there is only one
    /// foreground window and the harness runs tests side by side.
    #[test]
    fn listening_leaves_the_foreground_window_and_orbiters_place_alone() {
        let editor = Editor::new();
        let orbiter = Real::new(700, 120, 431, 377);
        let place = || orbiter.quiet().rect().unwrap();
        let unchanged = |state: &str, before: RECT| {
            let state = state.to_string();
            move |step: &str| {
                let foreground = unsafe { GetForegroundWindow() };
                assert_ne!(
                    foreground, orbiter.0,
                    "{state}, {step}: took the foreground"
                );
                assert_eq!(foreground, editor.0, "{state}, {step}: foreground changed");
                assert_eq!(place(), before, "{state}, {step}: moved or resized");
            }
        };

        editor.focus();
        listen(&orbiter, unchanged("hidden", place()));
        listen(&orbiter, unchanged("already up", place()));

        let _ = unsafe { ShowWindow(orbiter.0, SW_MAXIMIZE) };
        editor.focus();
        listen(&orbiter, unchanged("maximised", place()));
        assert!(unsafe { IsZoomed(orbiter.0).as_bool() });

        orbiter.quiet().hide();
        assert!(!unsafe { IsWindowVisible(orbiter.0).as_bool() });
        editor.focus();
        listen(&orbiter, unchanged("maximised, then hidden", place()));

        orbiter.quiet().hide();
        let _ = unsafe { ShowWindow(orbiter.0, SW_MINIMIZE) };
        editor.focus();
        orbiter.quiet().show().unwrap();
        assert!(!unsafe { IsIconic(orbiter.0).as_bool() });
        assert_eq!(unsafe { GetForegroundWindow() }, editor.0);
    }
}
