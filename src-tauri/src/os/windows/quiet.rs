//! Showing, raising and holding Orbiter's own window without taking the keyboard from the app in
//! use, and without moving or resizing it (#377).
//!
//! Tauri cannot do either. In tao 0.37 every change of a window flag, always-on-top included, ends
//! in `ShowWindow(SW_SHOW)`, which activates the window. Its `SetWindowPos` a few lines above asks
//! not to. The flag tao keeps for "visible" is not told about a window shown here, so `hide` is
//! here too: tao's own does nothing for a window it believes is hidden.

#![cfg(target_os = "windows")]

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, IsIconic, IsWindowVisible, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNA,
    SW_SHOWNOACTIVATE, WS_EX_TOPMOST,
};

/// One of Orbiter's own windows.
#[derive(Clone, Copy)]
pub struct QuietWindow(HWND);

impl QuietWindow {
    /// From the raw handle: tauri's `HWND` comes from its own copy of the `windows` crate.
    pub fn new(hwnd: isize) -> Self {
        Self(HWND(hwnd as *mut _))
    }

    /// Brings a hidden or minimised window onto the screen, the size it was. One that is already
    /// there is left alone.
    ///
    /// Windows brings a minimised window back in front of everything, whatever it is asked, while
    /// that window is still the active one of its own thread. It can stay that long after another
    /// app came to the front. A hidden window is not treated so, hence the hide first.
    pub fn show(self) -> Result<(), String> {
        unsafe {
            let minimised = IsIconic(self.0).as_bool();
            if IsWindowVisible(self.0).as_bool() && !minimised {
                return Ok(());
            }
            // `SW_SHOWNA` would leave a minimised window minimised, and `SW_SHOWNOACTIVATE` takes a
            // hidden one out of maximised.
            if minimised {
                self.hide();
                let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(self.0, SW_SHOWNA);
            }
            if IsIconic(self.0).as_bool() || !IsWindowVisible(self.0).as_bool() {
                return Err("The window could not be shown.".into());
            }
            Ok(())
        }
    }

    /// Back from maximised to its ordinary size. Tauri's `unmaximize` activates the window. A hidden
    /// one is shown by this.
    pub fn unmaximise(self) {
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(self) {
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    /// Holds the window above the others, or lets go of it at the top of the ordinary ones.
    ///
    /// Windows does not put a window that is behind the one in use on top without activating it.
    /// It places the window just behind the one in use instead, and still reports success. Raised
    /// to the top of the ordinary windows first, which is allowed, it can then be held.
    pub fn set_topmost(self, on: bool) -> Result<(), String> {
        if !on {
            return self.place(HWND_NOTOPMOST);
        }
        if !self.is_topmost() {
            self.place(HWND_NOTOPMOST)?;
        }
        self.place(HWND_TOPMOST)?;
        if !self.is_topmost() {
            return Err("Windows left the window among the ordinary ones.".into());
        }
        Ok(())
    }

    fn place(self, after: HWND) -> Result<(), String> {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.0, Some(after), 0, 0, 0, 0, flags) }.map_err(|e| e.to_string())
    }

    fn is_topmost(self) -> bool {
        unsafe { GetWindowLongW(self.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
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
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetActiveWindow, SendInput, SetActiveWindow, INPUT, INPUT_MOUSE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindow,
        GetWindowRect, IsZoomed, PeekMessageW, SetForegroundWindow, GW_HWNDPREV, MSG, PM_REMOVE,
        SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, SW_SHOW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };

    fn pump() {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        std::thread::sleep(Duration::from_millis(5));
    }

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
                    pump();
                }
            });
            let hwnd = HWND(rx.recv().unwrap() as *mut _);
            Self(hwnd, open, Some(thread))
        }

        fn focus(&self) {
            for _ in 0..100 {
                // Windows gives the foreground only to a process that has just had input. A mouse that
                // does not move will do; a tap of Alt opens the window's menu, and its thread stays there.
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    ..Default::default()
                };
                unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
                let _ = unsafe { SetForegroundWindow(self.0) };
                pump();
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
            // Closing the window in front talks to the windows of this thread, so a plain join never
            // returns, and a failed check would hang the job instead of failing it.
            while self.2.as_ref().is_some_and(|thread| !thread.is_finished()) {
                pump();
            }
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

        fn place(&self) -> RECT {
            let mut rect = RECT::default();
            unsafe { GetWindowRect(self.0, &mut rect) }.unwrap();
            rect
        }

        fn is_zoomed(&self) -> bool {
            unsafe { IsZoomed(self.0) }.as_bool()
        }

        /// Used, then left for the editor, and put `away`. Returns the place it had. Left `active`,
        /// its own thread still counts it as the active window. Windows does that by chance, so it is
        /// tried until it has.
        fn leave(
            &self,
            editor: &Editor,
            zoomed: bool,
            away: Option<SHOW_WINDOW_CMD>,
            active: bool,
        ) -> RECT {
            for _ in 0..100 {
                self.quiet().show().unwrap();
                if zoomed {
                    let _ = unsafe { ShowWindow(self.0, SW_MAXIMIZE) };
                } else if self.is_zoomed() {
                    self.quiet().unmaximise();
                }
                if active {
                    let _ = unsafe { SetActiveWindow(self.0) };
                }
                editor.focus();
                let before = self.place();
                if let Some(away) = away {
                    let _ = unsafe { ShowWindow(self.0, away) };
                    editor.focus();
                }
                if !active || unsafe { GetActiveWindow() } == self.0 {
                    return before;
                }
            }
            panic!("the window was never left active, so this check would prove nothing");
        }

        /// Behind the app in use, where the user left it. Windows treats a window there differently.
        fn send_behind(&self, front: HWND) {
            self.quiet().place(front).unwrap();
            assert!(!self.is_above(front));
        }

        /// What the user sees, which the topmost style alone does not prove.
        fn is_above(&self, other: HWND) -> bool {
            let mut next = other;
            while let Ok(window) = unsafe { GetWindow(next, GW_HWNDPREV) } {
                if window == self.0 {
                    return true;
                }
                next = window;
            }
            false
        }
    }

    impl Drop for Real {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    /// What the voice shortcut does to Orbiter's window when listening starts, then when it ends.
    fn listen(orbiter: &Real, editor: &Editor, mut check: impl FnMut(&str)) {
        let window = orbiter.quiet();
        orbiter.send_behind(editor.0);
        window.show().unwrap();
        check("shown");
        window.set_topmost(true).unwrap();
        assert!(window.is_topmost() && orbiter.is_above(editor.0));
        check("held on top");
        window.set_topmost(true).unwrap();
        window.set_topmost(true).unwrap();
        assert!(window.is_topmost());
        check("raised while held");
        window.set_topmost(false).unwrap();
        assert!(!window.is_topmost() && orbiter.is_above(editor.0));
        check("let go");
    }

    /// Real windows, on the desktop CI's Windows job has. One test, because there is only one
    /// foreground window and the harness runs tests side by side.
    #[test]
    fn listening_leaves_the_foreground_window_and_orbiters_place_alone() {
        // Temporary (#377): the failure came and went, so once proves nothing.
        probe();
        panic!("PROBE done");
    }

    // ---- #377 PROBE, temporary ----
    thread_local! {
        static LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        static OLD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    }

    unsafe extern "system" fn seen(
        window: HWND,
        message: u32,
        w: windows::Win32::Foundation::WPARAM,
        l: windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{CallWindowProcW, WINDOWPOS};
        let line = match message {
            0x46 | 0x47 => {
                let p = &*(l.0 as *const WINDOWPOS);
                let after = p.hwndInsertAfter.0 as isize;
                Some(format!(
                    "{} after={} flags={:#x}",
                    if message == 0x46 {
                        "CHANGING"
                    } else {
                        "CHANGED"
                    },
                    match after {
                        0 => "TOP".into(),
                        1 => "BOTTOM".into(),
                        -1 => "TOPMOST".into(),
                        -2 => "NOTOPMOST".into(),
                        _ if p.hwndInsertAfter == GetForegroundWindow() => "FRONT".into(),
                        other => format!("{other:#x}"),
                    },
                    p.flags.0
                ))
            }
            0x06 => Some(format!("ACTIVATE {:#x}", w.0)),
            0x1c => Some(format!("ACTIVATEAPP {}", w.0)),
            0x86 => Some(format!("NCACTIVATE {}", w.0)),
            _ => None,
        };
        if let Some(line) = line {
            LOG.with(|log| log.borrow_mut().push(line));
        }
        let old = OLD.with(|old| old.get());
        CallWindowProcW(std::mem::transmute(old), window, message, w, l)
    }

    fn probe() {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWLP_WNDPROC};
        let editor = Editor::new();
        let orbiter = Real::new(700, 120, 431, 377);
        let old = unsafe { SetWindowLongPtrW(orbiter.0, GWLP_WNDPROC, seen as *const () as isize) };
        OLD.with(|cell| cell.set(old));
        editor.focus();
        let window = orbiter.quiet();
        let say = |line: &str| {
            let line = format!(
                "-- {line}: topmost={} above={} active={} front={}",
                window.is_topmost(),
                orbiter.is_above(editor.0),
                unsafe { GetActiveWindow() } == orbiter.0,
                unsafe { GetForegroundWindow() } == editor.0,
            );
            LOG.with(|log| log.borrow_mut().push(line));
        };
        let began = std::time::Instant::now();
        for (pumped, zoomed) in [(false, true), (true, true), (false, false), (true, false)] {
            let (mut rounds, mut fell, mut shown) = (0, 0, 0);
            let until = began.elapsed() + Duration::from_secs(30);
            while rounds < 300 && began.elapsed() < until {
                rounds += 1;
                orbiter.leave(&editor, zoomed, Some(SW_MINIMIZE), true);
                LOG.with(|log| log.borrow_mut().clear());
                orbiter.send_behind(editor.0);
                say("behind");
                window.show().unwrap();
                say("shown");
                for name in ["held", "raised", "raised again"] {
                    if pumped {
                        pump();
                    }
                    window.set_topmost(true).unwrap();
                    say(name);
                }
                if pumped {
                    pump();
                }
                window.set_topmost(false).unwrap();
                say("let go");
                let fallen = !orbiter.is_above(editor.0);
                if fallen {
                    fell += 1;
                    window.set_topmost(false).unwrap();
                    say("again");
                    window.set_topmost(true).unwrap();
                    window.set_topmost(false).unwrap();
                    say("held and let go");
                }
                // The first good one too, to compare with.
                if (fallen && fell <= 3) || (!fallen && shown == 0) {
                    shown += usize::from(!fallen);
                    eprintln!("PROBE pumped={pumped} zoomed={zoomed} round {rounds} fell={fallen}");
                    LOG.with(|log| {
                        for line in log.borrow().iter() {
                            eprintln!("PROBE    {line}");
                        }
                    });
                }
                pump();
            }
            eprintln!("PROBE TOTAL pumped={pumped} zoomed={zoomed}: fell {fell} of {rounds}");
        }
    }
    // ---- end of the probe ----

    #[allow(dead_code)]
    fn once() {
        let editor = Editor::new();
        let orbiter = Real::new(700, 120, 431, 377);
        let unchanged = |state: &str, before: RECT| {
            let state = state.to_string();
            let orbiter = &orbiter;
            move |step: &str| {
                let foreground = unsafe { GetForegroundWindow() };
                assert_ne!(
                    foreground, orbiter.0,
                    "{state}, {step}: took the foreground"
                );
                assert_eq!(foreground, editor.0, "{state}, {step}: foreground changed");
                assert_eq!(orbiter.place(), before, "{state}, {step}: moved or resized");
            }
        };

        editor.focus();
        listen(&orbiter, &editor, unchanged("new", orbiter.place()));

        for active in [false, true] {
            for zoomed in [false, true] {
                for (name, away) in [
                    ("already up", None),
                    ("hidden", Some(SW_HIDE)),
                    ("minimised", Some(SW_MINIMIZE)),
                ] {
                    let state = format!("{name}, maximised {zoomed}, left active {active}");
                    let before = orbiter.leave(&editor, zoomed, away, active);
                    listen(&orbiter, &editor, unchanged(&state, before));
                    assert_eq!(orbiter.is_zoomed(), zoomed, "{state}");
                }
            }

            // Docking takes it out of maximised first, up or hidden.
            for away in [None, Some(SW_HIDE)] {
                orbiter.leave(&editor, true, away, active);
                orbiter.quiet().unmaximise();
                assert!(!orbiter.is_zoomed());
                assert_eq!(unsafe { GetForegroundWindow() }, editor.0);
            }
        }

        // The microphone can open before the window is shown.
        orbiter.leave(&editor, false, Some(SW_HIDE), false);
        orbiter.send_behind(editor.0);
        orbiter.quiet().set_topmost(true).unwrap();
        orbiter.quiet().show().unwrap();
        assert!(orbiter.quiet().is_topmost() && orbiter.is_above(editor.0));
        assert_eq!(unsafe { GetForegroundWindow() }, editor.0);
        orbiter.quiet().set_topmost(false).unwrap();
    }
}
