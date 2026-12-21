//! Esc-Esc kill switch for Windows. A `WH_KEYBOARD_LL` hook observes every key and forwards it
//! with `CallNextHookEx`, so a single Esc still reaches the application that has focus. The
//! detector sees only Escape versus anything else: recording which other keys were pressed would
//! be a keylogger.
//!
//! The hook callback must return quickly. Windows silently removes a low-level hook that stalls,
//! and a blocked callback delays every key on the desktop. The trip sink therefore only cancels
//! the session token; UI work happens elsewhere.

use super::super::{
    Edge, EscEscDetector, KeyObservation, KillSwitch, KillSwitchError, KillTrip, ObservedKey, Sink,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct WindowsKillSwitch {
    inner: Arc<Mutex<Option<Armed>>>,
}

struct Armed {
    #[cfg(target_os = "windows")]
    thread_id: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl WindowsKillSwitch {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
        }
    }
}

impl Default for WindowsKillSwitch {
    fn default() -> Self {
        Self::new()
    }
}

impl KillSwitch for WindowsKillSwitch {
    fn arm(&mut self, on_trip: Sink<KillTrip>) -> Result<(), KillSwitchError> {
        self.disarm();
        #[cfg(not(target_os = "windows"))]
        {
            let _ = on_trip;
            Err(KillSwitchError::Unsupported)
        }
        #[cfg(target_os = "windows")]
        {
            hook::arm(self.inner.clone(), on_trip)
        }
    }

    fn disarm(&mut self) {
        let armed = self.inner.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(mut armed) = armed else {
            return;
        };
        #[cfg(target_os = "windows")]
        hook::request_quit(armed.thread_id);
        if let Some(join) = armed.join.take() {
            let _ = join.join();
        }
        #[cfg(target_os = "windows")]
        hook::clear();
    }
}

impl Drop for WindowsKillSwitch {
    fn drop(&mut self) {
        self.disarm();
    }
}

/// Shared by the hook callback: observe, maybe trip, never swallow.
pub(crate) fn observe_and_forward(
    detector: &mut EscEscDetector,
    on_trip: &Option<Sink<KillTrip>>,
    key: ObservedKey,
    edge: Edge,
    at: Duration,
) -> Option<KillTrip> {
    let observation = KeyObservation { key, edge, at };
    detector.observe(observation).filter(|_| on_trip.is_some())
}

pub(crate) fn origin() -> Instant {
    static ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

#[cfg(target_os = "windows")]
mod hook {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::OnceLock;

    const WH_KEYBOARD_LL: i32 = 13;
    const HC_ACTION: i32 = 0;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSKEYUP: u32 = 0x0105;
    const WM_QUIT: u32 = 0x0012;
    const VK_ESCAPE: u32 = 0x1B;

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct KbLlHook {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(
            id: i32,
            proc: HookProc,
            module: *mut c_void,
            thread: u32,
        ) -> *mut c_void;
        fn UnhookWindowsHookEx(hook: *mut c_void) -> i32;
        fn CallNextHookEx(hook: *mut c_void, code: i32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostThreadMessageW(thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    struct Live {
        detector: EscEscDetector,
        on_trip: Sink<KillTrip>,
        hook: *mut c_void,
    }

    // The hook handle is only used on the hook thread, and `clear` runs after that thread joins.
    unsafe impl Send for Live {}

    static LIVE: OnceLock<Mutex<Option<Live>>> = OnceLock::new();

    fn live() -> &'static Mutex<Option<Live>> {
        LIVE.get_or_init(|| Mutex::new(None))
    }

    pub fn arm(
        slot: Arc<Mutex<Option<Armed>>>,
        on_trip: Sink<KillTrip>,
    ) -> Result<(), KillSwitchError> {
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);
        let join = std::thread::Builder::new()
            .name("orbit-kill-switch".into())
            .spawn(move || run(on_trip, ready_tx))
            .map_err(|e| KillSwitchError::Backend(format!("kill switch thread: {e}")))?;
        match ready_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(thread_id)) => {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Armed {
                    thread_id,
                    join: Some(join),
                });
                Ok(())
            }
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => Err(KillSwitchError::Backend(
                "the Esc-Esc hook did not start".into(),
            )),
        }
    }

    pub fn request_quit(thread_id: u32) {
        unsafe {
            PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
        }
    }

    pub fn clear() {
        *live().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn run(
        on_trip: Sink<KillTrip>,
        ready: std::sync::mpsc::SyncSender<Result<u32, KillSwitchError>>,
    ) {
        let thread_id = unsafe { GetCurrentThreadId() };
        let module = unsafe { GetModuleHandleW(ptr::null()) };
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, callback, module, 0) };
        if hook.is_null() {
            let _ = ready.send(Err(KillSwitchError::Backend(
                "SetWindowsHookExW(WH_KEYBOARD_LL) failed".into(),
            )));
            return;
        }
        *live().lock().unwrap_or_else(|e| e.into_inner()) = Some(Live {
            detector: EscEscDetector::default(),
            on_trip,
            hook,
        });
        let _ = ready.send(Ok(thread_id));
        unsafe {
            let mut msg = std::mem::zeroed::<Msg>();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(hook);
        }
        clear();
    }

    unsafe extern "system" fn callback(code: i32, wparam: usize, lparam: isize) -> isize {
        if code == HC_ACTION {
            let info = &*(lparam as *const KbLlHook);
            if info.extra == crate::assist::drive::input::EVENT_TAG as usize {
                return CallNextHookEx(ptr::null_mut(), code, wparam, lparam);
            }
            let edge = match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => Some(Edge::Pressed),
                WM_KEYUP | WM_SYSKEYUP => Some(Edge::Released),
                _ => None,
            };
            if let Some(edge) = edge {
                let key = if info.vk_code == VK_ESCAPE {
                    ObservedKey::Escape
                } else {
                    ObservedKey::Other
                };
                let at = origin().elapsed();
                let trip_and_sink = {
                    let mut guard = live().lock().unwrap_or_else(|e| e.into_inner());
                    guard.as_mut().and_then(|state| {
                        let sink = Some(state.on_trip.clone());
                        observe_and_forward(&mut state.detector, &sink, key, edge, at)
                            .map(|trip| (trip, state.on_trip.clone()))
                    })
                };
                // Outside the lock: stop must not wait on the hook.
                if let Some((trip, sink)) = trip_and_sink {
                    sink(trip);
                }
            }
        }
        // Always forward. Returning a non-zero value would swallow the key.
        let hook = live()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.hook)
            .unwrap_or(ptr::null_mut());
        CallNextHookEx(hook, code, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::KillSwitch;

    #[test]
    fn observe_trips_on_double_escape_and_the_source_always_forwards() {
        let mut detector = EscEscDetector::default();
        let sink: Option<Sink<KillTrip>> = Some(Arc::new(|_| {}));
        assert!(observe_and_forward(
            &mut detector,
            &sink,
            ObservedKey::Escape,
            Edge::Pressed,
            Duration::from_millis(0)
        )
        .is_none());
        assert!(observe_and_forward(
            &mut detector,
            &sink,
            ObservedKey::Escape,
            Edge::Released,
            Duration::from_millis(40)
        )
        .is_none());
        assert!(observe_and_forward(
            &mut detector,
            &sink,
            ObservedKey::Escape,
            Edge::Pressed,
            Duration::from_millis(180)
        )
        .is_some());

        let source = include_str!("kill.rs");
        let hook = source
            .split("unsafe extern \"system\" fn callback")
            .nth(1)
            .expect("the Windows hook callback")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            hook.contains("CallNextHookEx"),
            "the hook must forward every key"
        );
        assert!(
            !hook.contains("return 1"),
            "returning 1 would swallow the key"
        );
    }

    #[test]
    fn arming_off_windows_is_unsupported_and_does_not_claim_a_hook() {
        if cfg!(target_os = "windows") {
            return;
        }
        let mut kill = WindowsKillSwitch::new();
        assert_eq!(
            kill.arm(Arc::new(|_| {})).err(),
            Some(KillSwitchError::Unsupported)
        );
    }
}
