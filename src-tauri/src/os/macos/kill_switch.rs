//! macOS Esc-Esc kill switch backed by a listen-only `CGEventTap`.
//!
//! Observes every key without consuming or modifying any event (`kCGEventTapOptionListenOnly`),
//! classifies each keycode strictly into `ObservedKey::Escape` or `ObservedKey::Other`, and feeds
//! `EscEscDetector`. Requires Input Monitoring consent; if absent, `arm()` returns
//! `KillSwitchError::PermissionDenied`.

use super::keys::VK_ESCAPE;
use crate::os::{Edge, KillSwitch, KillSwitchError, KillTrip, ObservedKey, Sink};

pub fn classify_mac_key(keycode: u16, is_key_down: bool) -> (ObservedKey, Edge) {
    let key = if keycode == VK_ESCAPE {
        ObservedKey::Escape
    } else {
        ObservedKey::Other
    };
    let edge = if is_key_down {
        Edge::Pressed
    } else {
        Edge::Released
    };
    (key, edge)
}

#[derive(Default)]
pub struct MacKillSwitch {
    #[cfg(target_os = "macos")]
    active: Option<tap::TapKillSwitch>,
}

impl MacKillSwitch {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KillSwitch for MacKillSwitch {
    fn arm(&mut self, on_trip: Sink<KillTrip>) -> Result<(), KillSwitchError> {
        #[cfg(target_os = "macos")]
        {
            self.disarm();
            let active = tap::TapKillSwitch::arm(on_trip)?;
            self.active = Some(active);
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = on_trip;
            Err(KillSwitchError::Unsupported)
        }
    }

    fn disarm(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.active = None;
        }
    }
}

#[cfg(target_os = "macos")]
mod tap {
    use super::*;
    use crate::os::{EscEscDetector, KeyObservation};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Instant;

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;
    const K_CG_EVENT_KEY_DOWN: u32 = 10;
    const K_CG_EVENT_KEY_UP: u32 = 11;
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

    struct State {
        origin: Instant,
        detector: Mutex<EscEscDetector>,
        on_trip: Sink<KillTrip>,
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
        let is_down = match kind {
            K_CG_EVENT_KEY_DOWN => true,
            K_CG_EVENT_KEY_UP => false,
            _ => return event,
        };
        let state = &*(user_info as *const State);
        let keycode = CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) as u16;
        let (key, edge) = classify_mac_key(keycode, is_down);
        let obs = KeyObservation {
            key,
            edge,
            at: state.origin.elapsed(),
        };
        let trip = {
            let mut d = state.detector.lock().unwrap_or_else(|e| e.into_inner());
            d.observe(obs)
        };
        if let Some(trip) = trip {
            (state.on_trip)(trip);
        }
        event
    }

    struct RunLoopHandle(CFRunLoopRef);
    unsafe impl Send for RunLoopHandle {}

    pub struct TapKillSwitch {
        run_loop: RunLoopHandle,
        stop: Arc<std::sync::atomic::AtomicBool>,
        worker: Option<JoinHandle<()>>,
        _state: Arc<State>,
    }

    impl TapKillSwitch {
        pub fn arm(on_trip: Sink<KillTrip>) -> Result<Self, KillSwitchError> {
            let state = Arc::new(State {
                origin: Instant::now(),
                detector: Mutex::new(EscEscDetector::default()),
                on_trip,
            });
            let worker_state = state.clone();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let worker_stop = stop.clone();
            let (ready_tx, ready_rx) =
                mpsc::sync_channel::<Result<RunLoopHandle, KillSwitchError>>(1);

            let worker = thread::Builder::new()
                .name("orbit-macos-killswitch".into())
                .spawn(move || {
                    let mask = (1u64 << K_CG_EVENT_KEY_DOWN) | (1u64 << K_CG_EVENT_KEY_UP);
                    let user_info = Arc::as_ptr(&worker_state) as *mut c_void;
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
                        let _ = ready_tx.send(Err(KillSwitchError::PermissionDenied));
                        return;
                    }
                    let source = unsafe { CFMachPortCreateRunLoopSource(ptr::null(), port, 0) };
                    if source.is_null() {
                        unsafe { CFRelease(port) };
                        let _ = ready_tx.send(Err(KillSwitchError::Backend(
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
                .map_err(|e| {
                    KillSwitchError::Backend(format!("could not spawn kill-switch thread: {e}"))
                })?;

            match ready_rx.recv() {
                Ok(Ok(run_loop)) => Ok(Self {
                    run_loop,
                    stop,
                    worker: Some(worker),
                    _state: state,
                }),
                Ok(Err(e)) => {
                    let _ = worker.join();
                    Err(e)
                }
                Err(_) => {
                    let _ = worker.join();
                    Err(KillSwitchError::Backend(
                        "kill-switch thread exited early".into(),
                    ))
                }
            }
        }
    }

    impl Drop for TapKillSwitch {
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
    use crate::os::{EscEscDetector, KeyObservation};
    use std::time::Duration;

    #[test]
    fn classifies_escape_and_other_keys_for_detector() {
        assert_eq!(
            classify_mac_key(VK_ESCAPE, true),
            (ObservedKey::Escape, Edge::Pressed)
        );
        assert_eq!(
            classify_mac_key(VK_ESCAPE, false),
            (ObservedKey::Escape, Edge::Released)
        );
        assert_eq!(
            classify_mac_key(0x00, true),
            (ObservedKey::Other, Edge::Pressed)
        );

        let mut d = EscEscDetector::default();
        let events = [
            (VK_ESCAPE, true, 0),
            (VK_ESCAPE, false, 40),
            (VK_ESCAPE, true, 160),
        ];
        let trips: Vec<_> = events
            .into_iter()
            .filter_map(|(kc, down, ms)| {
                let (key, edge) = classify_mac_key(kc, down);
                d.observe(KeyObservation {
                    key,
                    edge,
                    at: Duration::from_millis(ms),
                })
            })
            .collect();
        assert_eq!(trips.len(), 1);
    }
}
