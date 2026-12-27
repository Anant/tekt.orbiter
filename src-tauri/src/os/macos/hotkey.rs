//! macOS global hotkey adapter backed by a listen-only `CGEventTap`.
//!
//! Using `kCGEventTapOptionListenOnly` delivers both key-down and key-up edges (so push-to-talk
//! supports release) without ever swallowing or blocking keys for other applications. Requires
//! macOS Input Monitoring consent; when absent, `register()` returns `HotkeyError::PermissionDenied`.

use crate::os::{Chord, Edge, Hotkey, HotkeyError, HotkeyEvent, HotkeyId, Sink};

/// Deduplicates held-key auto-repeat for a single registered chord.
#[derive(Default)]
pub(crate) struct MacEdgeTracker {
    held: bool,
}

impl MacEdgeTracker {
    pub(crate) fn on_key_down(&mut self, autorepeat: bool) -> Option<Edge> {
        if autorepeat || self.held {
            return None;
        }
        self.held = true;
        Some(Edge::Pressed)
    }

    pub(crate) fn on_key_up(&mut self) -> Option<Edge> {
        if !self.held {
            return None;
        }
        self.held = false;
        Some(Edge::Released)
    }
}

#[derive(Default)]
pub struct MacHotkey {
    #[cfg(target_os = "macos")]
    inner: Option<tap::TapHotkey>,
}

impl MacHotkey {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Hotkey for MacHotkey {
    fn supports_release(&self) -> bool {
        true
    }

    fn register(
        &mut self,
        chord: &Chord,
        events: Sink<HotkeyEvent>,
    ) -> Result<HotkeyId, HotkeyError> {
        #[cfg(target_os = "macos")]
        {
            let inner = match self.inner.as_mut() {
                Some(i) => i,
                None => {
                    let i = tap::TapHotkey::start()?;
                    self.inner = Some(i);
                    self.inner.as_mut().unwrap()
                }
            };
            inner.register(chord, events)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (chord, events);
            Err(HotkeyError::Unsupported)
        }
    }

    fn unregister(&mut self, id: HotkeyId) {
        #[cfg(target_os = "macos")]
        if let Some(inner) = self.inner.as_mut() {
            inner.unregister(id);
            if inner.is_empty() {
                self.inner = None;
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = id;
    }
}

#[cfg(target_os = "macos")]
mod tap {
    use super::super::keys::{code_to_keycode, modifiers_match};
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread::{self, JoinHandle};

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;
    const K_CG_EVENT_KEY_DOWN: u32 = 10;
    const K_CG_EVENT_KEY_UP: u32 = 11;
    const K_CG_KEYBOARD_EVENT_AUTOREPEAT: u32 = 8;
    const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;

    type CFMachPortRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFStringRef = *const c_void;
    type CGEventTapProxy = *mut c_void;
    type CGEventRef = *mut c_void;

    type CGEventTapCallBack = unsafe extern "C" fn(
        proxy: CGEventTapProxy,
        kind: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: CGEventTapCallBack,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
        fn CGEventGetFlags(event: CGEventRef) -> u64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopCommonModes: CFStringRef;
        static kCFRunLoopDefaultMode: CFStringRef;
        fn CFMachPortCreateRunLoopSource(
            allocator: *const c_void,
            port: CFMachPortRef,
            order: isize,
        ) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRunInMode(
            mode: CFStringRef,
            seconds: f64,
            return_after_source_handled: u8,
        ) -> i32;
        fn CFRunLoopStop(rl: CFRunLoopRef);
        fn CFRetain(cf: *const c_void) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    struct Registration {
        id: HotkeyId,
        chord: Chord,
        keycode: u16,
        sink: Sink<HotkeyEvent>,
        tracker: MacEdgeTracker,
    }

    struct Shared {
        regs: Mutex<Vec<Registration>>,
    }

    unsafe extern "C" fn tap_callback(
        _proxy: CGEventTapProxy,
        kind: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef {
        if user_info.is_null() || event.is_null() {
            return event;
        }
        let shared = &*(user_info as *const Shared);
        let keycode = CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) as u16;
        let autorepeat = CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_AUTOREPEAT) != 0;
        let flags = CGEventGetFlags(event);

        let dispatch = {
            let mut regs = shared.regs.lock().unwrap_or_else(|e| e.into_inner());
            match kind {
                K_CG_EVENT_KEY_DOWN => regs
                    .iter_mut()
                    .find(|r| r.keycode == keycode && modifiers_match(flags, &r.chord))
                    .and_then(|r| {
                        r.tracker
                            .on_key_down(autorepeat)
                            .map(|edge| (r.id, edge, r.sink.clone()))
                    }),
                K_CG_EVENT_KEY_UP => regs
                    .iter_mut()
                    .find(|r| r.keycode == keycode)
                    .and_then(|r| {
                        r.tracker
                            .on_key_up()
                            .map(|edge| (r.id, edge, r.sink.clone()))
                    }),
                _ => None,
            }
        };
        if let Some((id, edge, sink)) = dispatch {
            sink(HotkeyEvent { id, edge });
        }
        event
    }

    struct RunLoopHandle(CFRunLoopRef);
    unsafe impl Send for RunLoopHandle {}

    pub struct TapHotkey {
        shared: Arc<Shared>,
        next_id: u32,
        run_loop: RunLoopHandle,
        stop: Arc<std::sync::atomic::AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl TapHotkey {
        pub fn start() -> Result<Self, HotkeyError> {
            let shared = Arc::new(Shared {
                regs: Mutex::new(Vec::new()),
            });
            let worker_shared = shared.clone();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let worker_stop = stop.clone();
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<RunLoopHandle, HotkeyError>>(1);

            let worker = thread::Builder::new()
                .name("orbit-macos-hotkey".into())
                .spawn(move || {
                    let mask = (1u64 << K_CG_EVENT_KEY_DOWN) | (1u64 << K_CG_EVENT_KEY_UP);
                    let user_info = Arc::as_ptr(&worker_shared) as *mut c_void;
                    let port = unsafe {
                        CGEventTapCreate(
                            K_CG_HID_EVENT_TAP,
                            K_CG_HEAD_INSERT_EVENT_TAP,
                            K_CG_EVENT_TAP_OPTION_LISTEN_ONLY,
                            mask,
                            tap_callback,
                            user_info,
                        )
                    };
                    if port.is_null() {
                        let _ = ready_tx.send(Err(HotkeyError::PermissionDenied));
                        return;
                    }
                    let source = unsafe { CFMachPortCreateRunLoopSource(ptr::null(), port, 0) };
                    if source.is_null() {
                        unsafe { CFRelease(port) };
                        let _ = ready_tx.send(Err(HotkeyError::Backend(
                            "CFMachPortCreateRunLoopSource returned null".into(),
                        )));
                        return;
                    }
                    let rl = unsafe { CFRunLoopGetCurrent() };
                    unsafe {
                        CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                        CGEventTapEnable(port, true);
                        CFRetain(rl);
                    }
                    if ready_tx.send(Ok(RunLoopHandle(rl))).is_err() {
                        unsafe {
                            CGEventTapEnable(port, false);
                            CFRelease(source);
                            CFRelease(port);
                            CFRelease(rl);
                        }
                        return;
                    }
                    while !worker_stop.load(std::sync::atomic::Ordering::Acquire) {
                        unsafe {
                            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0);
                        }
                    }
                    unsafe {
                        CGEventTapEnable(port, false);
                        CFRelease(source);
                        CFRelease(port);
                    }
                })
                .map_err(|e| HotkeyError::Backend(format!("could not spawn hotkey thread: {e}")))?;

            match ready_rx.recv() {
                Ok(Ok(run_loop)) => Ok(Self {
                    shared,
                    next_id: 1,
                    run_loop,
                    stop,
                    worker: Some(worker),
                }),
                Ok(Err(e)) => {
                    let _ = worker.join();
                    Err(e)
                }
                Err(_) => {
                    let _ = worker.join();
                    Err(HotkeyError::Backend("hotkey thread exited early".into()))
                }
            }
        }

        pub fn register(
            &mut self,
            chord: &Chord,
            sink: Sink<HotkeyEvent>,
        ) -> Result<HotkeyId, HotkeyError> {
            let keycode = code_to_keycode(&chord.code).ok_or_else(|| {
                HotkeyError::Invalid(format!("unsupported key code: {}", chord.code))
            })?;
            let mut regs = self.shared.regs.lock().unwrap_or_else(|e| e.into_inner());
            if regs.iter().any(|r| &r.chord == chord) {
                return Err(HotkeyError::Conflict);
            }
            let id = HotkeyId(self.next_id);
            self.next_id += 1;
            regs.push(Registration {
                id,
                chord: chord.clone(),
                keycode,
                sink,
                tracker: MacEdgeTracker::default(),
            });
            Ok(id)
        }

        pub fn unregister(&mut self, id: HotkeyId) {
            let mut regs = self.shared.regs.lock().unwrap_or_else(|e| e.into_inner());
            regs.retain(|r| r.id != id);
        }

        pub fn is_empty(&self) -> bool {
            self.shared
                .regs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty()
        }
    }

    impl Drop for TapHotkey {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Release);
            unsafe { CFRunLoopStop(self.run_loop.0) };
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            unsafe { CFRelease(self.run_loop.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_edge_tracker_suppresses_autorepeat() {
        let mut t = MacEdgeTracker::default();
        assert_eq!(t.on_key_down(false), Some(Edge::Pressed));
        assert_eq!(t.on_key_down(true), None);
        assert_eq!(t.on_key_down(false), None);
        assert_eq!(t.on_key_up(), Some(Edge::Released));
        assert_eq!(t.on_key_up(), None);
    }

    #[test]
    fn mac_hotkey_declares_release_support() {
        let hk = MacHotkey::new();
        assert!(hk.supports_release());
    }
}
