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
        state("listen before topmost", orbiter.0);
        window.set_topmost(true).unwrap();
        state("listen after topmost", orbiter.0);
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

    // ---- #377 PROBE, temporary: what the CI runner does with HWND_TOPMOST ----
    use std::io::Write as _;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        GetLastError, SetLastError, LPARAM, LRESULT, WIN32_ERROR, WPARAM,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetClassNameW, GetWindow, GetWindowThreadProcessId, RegisterClassW,
        SetWindowLongW, GW_HWNDNEXT, GW_HWNDPREV, SWP_NOSENDCHANGING, WINDOWPOS, WINDOW_STYLE,
        WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WNDCLASSW, WS_CAPTION, WS_EX_ACCEPTFILES,
        WS_EX_APPWINDOW, WS_EX_WINDOWEDGE, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };

    fn say(line: String) {
        let _ = writeln!(std::io::stderr(), "PROBE {line}");
    }
    fn class(h: HWND) -> String {
        let mut b = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut b) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
    fn who(h: HWND) -> String {
        if h.is_invalid() {
            return "none".into();
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) };
        let mine = if pid == std::process::id() {
            "mine"
        } else {
            "other"
        };
        format!(
            "{:?}/{}/{mine}/ex={ex:x}/vis={}",
            h.0,
            class(h),
            unsafe { IsWindowVisible(h) }.as_bool()
        )
    }
    fn state(tag: &str, h: HWND) {
        unsafe {
            say(format!(
                "{tag}: ex={:x} top={} vis={} fg=[{}] prev=[{}] next=[{}]",
                GetWindowLongW(h, GWL_EXSTYLE),
                GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0,
                IsWindowVisible(h).as_bool(),
                who(GetForegroundWindow()),
                GetWindow(h, GW_HWNDPREV)
                    .map(who)
                    .unwrap_or_else(|_| "none".into()),
                GetWindow(h, GW_HWNDNEXT)
                    .map(who)
                    .unwrap_or_else(|_| "none".into()),
            ))
        }
    }
    fn pump() {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m) };
        }
    }
    extern "system" fn logged(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED {
            let p = unsafe { &*(l.0 as *const WINDOWPOS) };
            say(format!(
                "  msg {m:x} after={:?} flags={:x}",
                p.hwndInsertAfter.0, p.flags.0
            ));
        }
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    fn plain(tao: bool) -> Real {
        let name = w!("orbiter quiet probe");
        let c = WNDCLASSW {
            lpfnWndProc: Some(logged),
            lpszClassName: name,
            ..Default::default()
        };
        unsafe { RegisterClassW(&c) };
        let (ex, style): (_, WINDOW_STYLE) = if tao {
            (
                WS_EX_APPWINDOW | WS_EX_ACCEPTFILES | WS_EX_WINDOWEDGE,
                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX,
            )
        } else {
            (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW)
        };
        Real(
            unsafe {
                CreateWindowExW(
                    ex,
                    name,
                    PCWSTR::null(),
                    style,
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
    fn top(
        tag: &str,
        h: HWND,
        after: HWND,
        extra: windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS,
    ) {
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let r = unsafe {
            SetWindowPos(
                h,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | extra,
            )
        };
        let e = unsafe { GetLastError() };
        state(&format!("{tag} -> {r:?} last={}", e.0), h);
    }
    fn scenario(name: &str, w: &Real, pump_it: bool) {
        let h = w.0;
        let none = Default::default();
        state(&format!("{name} created"), h);
        w.quiet().show().unwrap();
        if pump_it {
            pump();
        }
        state(&format!("{name} shown"), h);
        top(&format!("{name} topmost#1"), h, HWND_TOPMOST, none);
        if pump_it {
            pump();
            state(&format!("{name} pumped"), h);
        }
        std::thread::sleep(Duration::from_millis(100));
        state(&format!("{name} +100ms"), h);
        top(&format!("{name} topmost#2"), h, HWND_TOPMOST, none);
        top(&format!("{name} notopmost"), h, HWND_NOTOPMOST, none);
        top(&format!("{name} topmost#3"), h, HWND_TOPMOST, none);
        top(
            &format!("{name} nosendchanging"),
            h,
            HWND_TOPMOST,
            SWP_NOSENDCHANGING,
        );
        std::thread::sleep(Duration::from_millis(400));
        top(&format!("{name} topmost#4 +400ms"), h, HWND_TOPMOST, none);
        top(&format!("{name} notopmost#2"), h, HWND_NOTOPMOST, none);
    }
    /// A window of another process, when run as the child below.
    #[test]
    #[ignore = "started by the probe"]
    fn probe_child() {
        let w = Real::new(60, 420, 400, 200);
        let _ = unsafe { ShowWindow(w.0, SW_SHOW) };
        let _ = writeln!(std::io::stderr(), "\nCHILD {}", w.0 .0 as isize);
        for _ in 0..3000 {
            pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn probe() {
        use std::io::BufRead as _;
        say(format!(
            "start pid={} fg=[{}]",
            std::process::id(),
            who(unsafe { GetForegroundWindow() })
        ));
        scenario(
            "A0 static, before any focus call",
            &Real::new(700, 120, 431, 377),
            false,
        );
        let editor = Editor::new();
        state("editor opened", editor.0);
        scenario(
            "A1 static, editor open, never focused by us",
            &Real::new(700, 120, 431, 377),
            false,
        );
        editor.focus();
        state("editor focused", editor.0);
        scenario("A static", &Real::new(700, 120, 431, 377), false);
        editor.focus();
        scenario("B static pumped", &Real::new(700, 120, 431, 377), true);
        editor.focus();
        scenario("C class", &plain(false), false);
        editor.focus();
        scenario("D class pumped", &plain(false), true);
        editor.focus();
        scenario("E tao styles pumped", &plain(true), true);
        editor.focus();
        {
            let w = Real::new(700, 120, 431, 377);
            top("F hidden topmost", w.0, HWND_TOPMOST, Default::default());
            w.quiet().show().unwrap();
            state("F then shown", w.0);
        }
        {
            let w = Real::new(700, 120, 431, 377);
            w.quiet().show().unwrap();
            let _ = unsafe { SetForegroundWindow(w.0) };
            pump();
            scenario("G own foreground", &w, true);
        }
        {
            let w = Real::new(700, 120, 431, 377);
            w.quiet().show().unwrap();
            let r = unsafe {
                SetWindowLongW(
                    w.0,
                    GWL_EXSTYLE,
                    (WS_EX_TOPMOST | WS_EX_WINDOWEDGE).0 as i32,
                )
            };
            state(&format!("H set by style, was {r:x}"), w.0);
        }
        editor.focus();
        {
            let other = Editor::new();
            editor.focus();
            top(
                "I window of a pumping thread",
                other.0,
                HWND_TOPMOST,
                Default::default(),
            );
            top("I again", other.0, HWND_TOPMOST, Default::default());
        }
        // The real case: the app being dictated into is another process.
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
        state("child focused", theirs.0);
        scenario(
            "J static, other process in front",
            &Real::new(700, 120, 431, 377),
            false,
        );
        theirs.focus();
        scenario(
            "K tao styles pumped, other process in front",
            &plain(true),
            true,
        );
        let _ = child.kill();
        let _ = child.wait();
    }
    // ---- end of the probe ----
}
