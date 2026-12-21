//! Linux global hotkey adapter.
//!
//! X11 uses `XGrabKey` via `x11rb` and reports both `Pressed` and `Released` edges, filtering
//! X11 auto-repeat so a held key emits one `Pressed` and one `Released`.
//!
//! Wayland denies global key grabs and does not reliably deliver global key release, so on
//! Wayland (and unknown sessions) `supports_release()` is `false` and `register()` returns
//! `Err(HotkeyError::Unsupported)` rather than failing silently.

use super::Session;
use crate::os::{Chord, Edge, Hotkey, HotkeyError, HotkeyEvent, HotkeyId, Sink};

/// Deduplicates held-key auto-repeat for a single grabbed chord.
/// X11 synthesizes a `KeyRelease` immediately followed by a `KeyPress` with the same timestamp
/// when a key repeats; we also suppress duplicate `Pressed` while already held.
#[derive(Default)]
pub(crate) struct EdgeTracker {
    held: bool,
}

impl EdgeTracker {
    pub(crate) fn on_press(&mut self) -> Option<Edge> {
        if self.held {
            return None;
        }
        self.held = true;
        Some(Edge::Pressed)
    }

    /// `is_autorepeat` is true when the X11 event queue already holds a matching `KeyPress`
    /// with the exact same timestamp.
    pub(crate) fn on_release(&mut self, is_autorepeat: bool) -> Option<Edge> {
        if is_autorepeat || !self.held {
            return None;
        }
        self.held = false;
        Some(Edge::Released)
    }
}

pub struct LinuxHotkey {
    session: Session,
    #[cfg(target_os = "linux")]
    x11: Option<x11_backend::X11Hotkey>,
}

impl LinuxHotkey {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            #[cfg(target_os = "linux")]
            x11: None,
        }
    }
}

impl Hotkey for LinuxHotkey {
    fn supports_release(&self) -> bool {
        matches!(self.session, Session::X11)
    }

    fn register(
        &mut self,
        chord: &Chord,
        events: Sink<HotkeyEvent>,
    ) -> Result<HotkeyId, HotkeyError> {
        if !matches!(self.session, Session::X11) {
            return Err(HotkeyError::Unsupported);
        }
        #[cfg(target_os = "linux")]
        {
            let backend = match self.x11.as_mut() {
                Some(b) => b,
                None => {
                    let b = x11_backend::X11Hotkey::connect()?;
                    self.x11 = Some(b);
                    self.x11.as_mut().unwrap()
                }
            };
            backend.register(chord, events)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (chord, events);
            Err(HotkeyError::Unsupported)
        }
    }

    fn unregister(&mut self, id: HotkeyId) {
        #[cfg(target_os = "linux")]
        if let Some(backend) = self.x11.as_mut() {
            backend.unregister(id);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = id;
    }
}

#[cfg(target_os = "linux")]
mod x11_backend {
    use super::super::keys::{chord_modifiers, code_to_keysym, LOCK_MASKS};
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::errors::ReplyError;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;

    struct Registration {
        id: HotkeyId,
        chord: Chord,
        keycode: u8,
        modifiers: u16,
        sink: Sink<HotkeyEvent>,
        tracker: EdgeTracker,
    }

    pub struct X11Hotkey {
        conn: Arc<RustConnection>,
        root: u32,
        next_id: u32,
        registrations: Arc<Mutex<Vec<Registration>>>,
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl X11Hotkey {
        pub fn connect() -> Result<Self, HotkeyError> {
            let (conn, screen_num) = RustConnection::connect(None)
                .map_err(|e| HotkeyError::Backend(format!("X11 connect failed: {e}")))?;
            let root = conn.setup().roots[screen_num].root;
            Ok(Self {
                conn: Arc::new(conn),
                root,
                next_id: 1,
                registrations: Arc::new(Mutex::new(Vec::new())),
                stop: Arc::new(AtomicBool::new(false)),
                worker: None,
            })
        }

        fn resolve_keycode(&self, keysym: u32) -> Result<u8, HotkeyError> {
            let setup = self.conn.setup();
            let min = setup.min_keycode;
            let count = setup.max_keycode.saturating_sub(min).saturating_add(1);
            let reply = self
                .conn
                .get_keyboard_mapping(min, count)
                .map_err(|e| HotkeyError::Backend(e.to_string()))?
                .reply()
                .map_err(|e| HotkeyError::Backend(e.to_string()))?;
            let per = reply.keysyms_per_keycode as usize;
            if per == 0 {
                return Err(HotkeyError::Invalid("empty X11 keyboard mapping".into()));
            }
            for (idx, chunk) in reply.keysyms.chunks(per).enumerate() {
                if chunk.contains(&keysym) {
                    return Ok(min.wrapping_add(idx as u8));
                }
            }
            Err(HotkeyError::Invalid(format!(
                "keysym 0x{keysym:x} is not mapped in this X11 keymap"
            )))
        }

        pub fn register(
            &mut self,
            chord: &Chord,
            sink: Sink<HotkeyEvent>,
        ) -> Result<HotkeyId, HotkeyError> {
            let keysym = code_to_keysym(&chord.code).ok_or_else(|| {
                HotkeyError::Invalid(format!("unsupported key code: {}", chord.code))
            })?;
            let keycode = self.resolve_keycode(keysym)?;
            let modifiers = chord_modifiers(chord);

            {
                let regs = self.registrations.lock().unwrap_or_else(|e| e.into_inner());
                if regs.iter().any(|r| &r.chord == chord) {
                    return Err(HotkeyError::Conflict);
                }
            }

            let mut grabbed = Vec::new();
            for lock in LOCK_MASKS {
                let mask = ModMask::from(modifiers | lock);
                match self
                    .conn
                    .grab_key(
                        false,
                        self.root,
                        mask,
                        keycode,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .map_err(|e| HotkeyError::Backend(e.to_string()))?
                    .check()
                {
                    Ok(()) => grabbed.push(mask),
                    Err(ReplyError::X11Error(err)) if err.error_code == 10 => {
                        for m in grabbed {
                            let _ = self.conn.ungrab_key(keycode, self.root, m);
                        }
                        let _ = self.conn.flush();
                        return Err(HotkeyError::Conflict);
                    }
                    Err(e) => {
                        for m in grabbed {
                            let _ = self.conn.ungrab_key(keycode, self.root, m);
                        }
                        let _ = self.conn.flush();
                        return Err(HotkeyError::Backend(e.to_string()));
                    }
                }
            }
            let _ = self.conn.flush();

            let id = HotkeyId(self.next_id);
            self.next_id += 1;
            {
                let mut regs = self.registrations.lock().unwrap_or_else(|e| e.into_inner());
                regs.push(Registration {
                    id,
                    chord: chord.clone(),
                    keycode,
                    modifiers,
                    sink,
                    tracker: EdgeTracker::default(),
                });
            }
            self.ensure_worker()?;
            Ok(id)
        }

        fn ensure_worker(&mut self) -> Result<(), HotkeyError> {
            if self.worker.is_some() {
                return Ok(());
            }
            self.stop.store(false, Ordering::SeqCst);
            let conn = self.conn.clone();
            let regs = self.registrations.clone();
            let stop = self.stop.clone();
            let handle = thread::Builder::new()
                .name("orbit-linux-hotkey".into())
                .spawn(move || {
                    let mut pending: Option<Event> = None;
                    while !stop.load(Ordering::SeqCst) {
                        let ev = match pending.take() {
                            Some(e) => Some(e),
                            None => match conn.poll_for_event() {
                                Ok(e) => e,
                                Err(_) => break,
                            },
                        };
                        let Some(ev) = ev else {
                            thread::sleep(Duration::from_millis(10));
                            continue;
                        };
                        match ev {
                            Event::KeyPress(kp) => {
                                let clean_mod = u16::from(kp.state) & !(0x0002 | 0x0010);
                                let dispatch = {
                                    let mut guard = regs.lock().unwrap_or_else(|e| e.into_inner());
                                    guard
                                        .iter_mut()
                                        .find(|r| {
                                            r.keycode == kp.detail && r.modifiers == clean_mod
                                        })
                                        .and_then(|r| {
                                            r.tracker
                                                .on_press()
                                                .map(|edge| (r.id, edge, r.sink.clone()))
                                        })
                                };
                                if let Some((id, edge, sink)) = dispatch {
                                    sink(HotkeyEvent { id, edge });
                                }
                            }
                            Event::KeyRelease(kr) => {
                                // Peek next event to detect X11 auto-repeat (KeyRelease + KeyPress
                                // with identical timestamp and keycode).
                                let next = conn.poll_for_event().ok().flatten();
                                let is_repeat = matches!(
                                    &next,
                                    Some(Event::KeyPress(kp))
                                        if kp.detail == kr.detail && kp.time == kr.time
                                );
                                if !is_repeat {
                                    pending = next;
                                }
                                let dispatch = {
                                    let mut guard = regs.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.iter_mut().find(|r| r.keycode == kr.detail).and_then(
                                        |r| {
                                            r.tracker
                                                .on_release(is_repeat)
                                                .map(|edge| (r.id, edge, r.sink.clone()))
                                        },
                                    )
                                };
                                if let Some((id, edge, sink)) = dispatch {
                                    sink(HotkeyEvent { id, edge });
                                }
                            }
                            _ => {}
                        }
                    }
                })
                .map_err(|e| HotkeyError::Backend(format!("could not spawn hotkey thread: {e}")))?;
            self.worker = Some(handle);
            Ok(())
        }

        pub fn unregister(&mut self, id: HotkeyId) {
            let removed = {
                let mut regs = self.registrations.lock().unwrap_or_else(|e| e.into_inner());
                let pos = regs.iter().position(|r| r.id == id);
                pos.map(|i| regs.remove(i))
            };
            if let Some(reg) = removed {
                for lock in LOCK_MASKS {
                    let mask = ModMask::from(reg.modifiers | lock);
                    let _ = self.conn.ungrab_key(reg.keycode, self.root, mask);
                }
                let _ = self.conn.flush();
            }
            let empty = self
                .registrations
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty();
            if empty {
                self.stop_worker();
            }
        }

        fn stop_worker(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    impl Drop for X11Hotkey {
        fn drop(&mut self) {
            let regs: Vec<(u8, u16)> = {
                let mut guard = self.registrations.lock().unwrap_or_else(|e| e.into_inner());
                guard.drain(..).map(|r| (r.keycode, r.modifiers)).collect()
            };
            for (keycode, modifiers) in regs {
                for lock in LOCK_MASKS {
                    let mask = ModMask::from(modifiers | lock);
                    let _ = self.conn.ungrab_key(keycode, self.root, mask);
                }
            }
            let _ = self.conn.flush();
            self.stop_worker();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn edge_tracker_deduplicates_held_key_and_x11_autorepeat() {
        let mut t = EdgeTracker::default();
        assert_eq!(t.on_press(), Some(Edge::Pressed));
        assert_eq!(t.on_press(), None);
        assert_eq!(t.on_release(true), None);
        assert_eq!(t.on_press(), None);
        assert_eq!(t.on_release(false), Some(Edge::Released));
        assert_eq!(t.on_release(false), None);
    }

    #[test]
    fn wayland_and_unknown_sessions_report_hotkey_unsupported() {
        let chord = Chord {
            ctrl: true,
            alt: false,
            shift: true,
            meta: false,
            code: "Space".into(),
        };
        for session in [Session::Wayland, Session::Unknown] {
            let mut hk = LinuxHotkey::new(session);
            assert!(!hk.supports_release());
            assert_eq!(
                hk.register(&chord, Arc::new(|_| {})),
                Err(HotkeyError::Unsupported)
            );
        }
    }

    #[test]
    fn x11_session_reports_release_support() {
        let hk = LinuxHotkey::new(Session::X11);
        assert!(hk.supports_release());
    }
}
