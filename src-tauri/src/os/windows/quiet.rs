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
    GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_TOPMOST,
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
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindow, IsZoomed,
        PeekMessageW, SetForegroundWindow, GW_HWNDPREV, MSG, PM_REMOVE, SW_MAXIMIZE, SW_MINIMIZE,
        SW_SHOW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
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
        probe();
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
        listen(&orbiter, &editor, unchanged("hidden", place()));
        listen(&orbiter, &editor, unchanged("already up", place()));

        let _ = unsafe { ShowWindow(orbiter.0, SW_MAXIMIZE) };
        editor.focus();
        listen(&orbiter, &editor, unchanged("maximised", place()));
        assert!(unsafe { IsZoomed(orbiter.0).as_bool() });

        orbiter.quiet().hide();
        assert!(!unsafe { IsWindowVisible(orbiter.0).as_bool() });
        editor.focus();
        listen(
            &orbiter,
            &editor,
            unchanged("maximised, then hidden", place()),
        );

        // The microphone can open before the window is shown.
        orbiter.quiet().hide();
        editor.focus();
        orbiter.send_behind(editor.0);
        orbiter.quiet().set_topmost(true).unwrap();
        orbiter.quiet().show().unwrap();
        assert!(orbiter.quiet().is_topmost() && orbiter.is_above(editor.0));
        assert_eq!(unsafe { GetForegroundWindow() }, editor.0);
        orbiter.quiet().set_topmost(false).unwrap();

        orbiter.quiet().hide();
        let _ = unsafe { ShowWindow(orbiter.0, SW_MINIMIZE) };
        editor.focus();
        orbiter.quiet().show().unwrap();
        state("the test itself", &orbiter, &editor);
        assert!(!unsafe { IsIconic(orbiter.0).as_bool() });
        assert_eq!(unsafe { GetForegroundWindow() }, editor.0);
    }

    // ---- #377 PROBE, temporary: what restoring a minimised window does to the foreground ----
    use std::io::Write as _;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetClassNameW, GetWindowPlacement, GetWindowThreadProcessId,
        RegisterClassW, SetWindowLongW, SetWindowPlacement, SHOW_WINDOW_CMD, SW_RESTORE,
        SW_SHOWMINNOACTIVE, SW_SHOWNA, WINDOWPLACEMENT, WM_ACTIVATE, WNDCLASSW, WS_EX_NOACTIVATE,
    };
    fn say(line: String) {
        let _ = writeln!(std::io::stderr(), "PROBE {line}");
    }
    fn name(h: HWND, own: HWND, editor: HWND) -> String {
        if h == own {
            return "ORBITER".into();
        }
        if h == editor {
            return "editor".into();
        }
        let mut b = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut b) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        format!(
            "{:?}/{}/{}",
            h.0,
            String::from_utf16_lossy(&b[..n.max(0) as usize]),
            if pid == std::process::id() {
                "mine"
            } else {
                "other"
            }
        )
    }
    extern "system" fn logged(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_ACTIVATE {
            say(format!("    WM_ACTIVATE {:x}", w.0));
        }
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    fn plain() -> Real {
        let class = w!("orbiter quiet probe");
        let c = WNDCLASSW {
            lpfnWndProc: Some(logged),
            lpszClassName: class,
            ..Default::default()
        };
        unsafe { RegisterClassW(&c) };
        Real(
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    PCWSTR::null(),
                    WS_OVERLAPPEDWINDOW,
                    700,
                    120,
                    431,
                    377,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .unwrap(),
        )
    }
    fn state(tag: &str, w: &Real, editor: &Editor) {
        let mut p = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = GetWindowPlacement(w.0, &mut p);
            let r = w.quiet().rect().unwrap();
            say(format!(
                "{tag}: fg={} above={} iconic={} zoomed={} rect={},{},{},{} placement show={} flags={:x}",
                name(GetForegroundWindow(), w.0, editor.0),
                w.is_above(editor.0),
                IsIconic(w.0).as_bool(),
                IsZoomed(w.0).as_bool(),
                r.left, r.top, r.right, r.bottom, p.showCmd, p.flags.0
            ))
        }
    }
    fn restore(how: &str, w: &Real) {
        let show = |c: SHOW_WINDOW_CMD| unsafe {
            let _ = ShowWindow(w.0, c);
        };
        let quietly = |c: SHOW_WINDOW_CMD| unsafe {
            let ex = GetWindowLongW(w.0, GWL_EXSTYLE);
            SetWindowLongW(w.0, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as i32);
            show(c);
            let now = GetWindowLongW(w.0, GWL_EXSTYLE);
            SetWindowLongW(w.0, GWL_EXSTYLE, now & !(WS_EX_NOACTIVATE.0 as i32));
        };
        match how {
            "SHOWNOACTIVATE" => show(SW_SHOWNOACTIVATE),
            "SHOWNA" => show(SW_SHOWNA),
            "hide+SHOWNOACTIVATE" => {
                show(SW_HIDE);
                show(SW_SHOWNOACTIVATE)
            }
            "NOACTIVATE+SHOWNOACTIVATE" => quietly(SW_SHOWNOACTIVATE),
            "NOACTIVATE+RESTORE" => quietly(SW_RESTORE),
            "NOACTIVATE+MAXIMIZE" => quietly(SW_MAXIMIZE),
            "placement" => unsafe {
                let mut p = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let _ = GetWindowPlacement(w.0, &mut p);
                p.showCmd = SW_SHOWNOACTIVATE.0 as u32;
                let _ = SetWindowPlacement(w.0, &p);
            },
            _ => unreachable!(),
        }
    }
    fn round(who: &str, editor: &Editor) {
        for how in [
            "SHOWNOACTIVATE",
            "SHOWNOACTIVATE",
            "SHOWNA",
            "hide+SHOWNOACTIVATE",
            "NOACTIVATE+SHOWNOACTIVATE",
            "NOACTIVATE+RESTORE",
            "NOACTIVATE+MAXIMIZE",
            "placement",
        ] {
            for (from, max, minimise) in [
                ("normal", false, SW_MINIMIZE),
                ("maximised", true, SW_MINIMIZE),
                ("normal, never active", false, SW_SHOWMINNOACTIVE),
                ("maximised, still up", true, SW_SHOWNA),
                ("maximised, hidden", true, SW_HIDE),
            ] {
                let w = plain();
                w.quiet().show().unwrap();
                if max {
                    let _ = unsafe { ShowWindow(w.0, SW_MAXIMIZE) };
                }
                if minimise == SW_MINIMIZE {
                    let _ = unsafe { SetForegroundWindow(w.0) };
                    pump();
                }
                let _ = unsafe { ShowWindow(w.0, minimise) };
                editor.focus();
                pump();
                let tag = format!("[{who}] {how}, from {from}");
                state(&format!("{tag} | minimised"), &w, editor);
                restore(how, &w);
                state(&format!("{tag} | restored "), &w, editor);
                pump();
                std::thread::sleep(Duration::from_millis(60));
                pump();
                state(&format!("{tag} | later    "), &w, editor);
            }
        }
    }
    #[test]
    #[ignore = "started by the probe"]
    fn probe_child() {
        let w = Real::new(60, 420, 400, 200);
        let _ = unsafe { ShowWindow(w.0, SW_SHOW) };
        let _ = writeln!(std::io::stderr(), "\nCHILD {}", w.0 .0 as isize);
        for _ in 0..6000 {
            pump();
        }
    }
    fn probe() {
        use std::io::BufRead as _;
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(150));
            say("took too long".into());
            std::process::exit(1);
        });
        {
            let editor = Editor::new();
            editor.focus();
            round("same process", &editor);
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "--nocapture",
                "os::windows::quiet::tests::probe_child",
            ])
            .stderr(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = std::io::BufReader::new(child.stderr.take().unwrap()).lines();
        let h = lines
            .find_map(|l| l.ok()?.strip_prefix("CHILD ")?.parse::<isize>().ok())
            .expect("child window");
        let theirs = Editor(HWND(h as *mut _), Arc::new(AtomicBool::new(true)), None);
        theirs.focus();
        round("other process", &theirs);
        let _ = child.kill();
        let _ = child.wait();
    }
    // ---- end of the probe ----
}
