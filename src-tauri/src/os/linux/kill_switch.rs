//! Linux Esc-Esc kill switch adapter.
//!
//! X11 uses the XRecord extension via `x11rb`: it observes key events passively without grabbing
//! or consuming any key, classifies every keycode strictly into `ObservedKey::Escape` or
//! `ObservedKey::Other` (never recording which other key was pressed), and feeds `EscEscDetector`.
//!
//! Wayland does not let an application observe keys sent to another, so on Wayland (and unknown
//! sessions) `arm()` returns `Err(KillSwitchError::Unsupported)`.

use super::Session;
use crate::os::{Edge, KillSwitch, KillSwitchError, KillTrip, ObservedKey, Sink};

/// Parses a single 32-byte X11 wire event from an XRecord reply.
/// Event type 2 is KeyPress, 3 is KeyRelease; byte 1 is the keycode (`detail`).
pub fn parse_xrecord_event(data: &[u8], escape_keycode: u8) -> Option<(ObservedKey, Edge)> {
    if data.len() < 2 {
        return None;
    }
    let kind = data[0] & 0x7f;
    let edge = match kind {
        2 => Edge::Pressed,
        3 => Edge::Released,
        _ => return None,
    };
    let key = if data[1] == escape_keycode {
        ObservedKey::Escape
    } else {
        ObservedKey::Other
    };
    Some((key, edge))
}

pub struct LinuxKillSwitch {
    session: Session,
    #[cfg(target_os = "linux")]
    active: Option<x11_record::XRecordKillSwitch>,
}

impl LinuxKillSwitch {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            #[cfg(target_os = "linux")]
            active: None,
        }
    }
}

impl KillSwitch for LinuxKillSwitch {
    fn arm(&mut self, on_trip: Sink<KillTrip>) -> Result<(), KillSwitchError> {
        if !matches!(self.session, Session::X11) {
            return Err(KillSwitchError::Unsupported);
        }
        #[cfg(target_os = "linux")]
        {
            self.disarm();
            let active = x11_record::XRecordKillSwitch::arm(on_trip)?;
            self.active = Some(active);
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = on_trip;
            Err(KillSwitchError::Unsupported)
        }
    }

    fn disarm(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.active = None;
        }
    }
}

#[cfg(target_os = "linux")]
mod x11_record {
    use super::super::keys::XK_ESCAPE;
    use super::*;
    use crate::os::{EscEscDetector, KeyObservation};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Instant;
    use x11rb::connection::Connection;
    use x11rb::protocol::record::{self, ConnectionExt as RecordExt, Range, Range8, CS};
    use x11rb::protocol::xproto::{ConnectionExt, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::rust_connection::RustConnection;

    pub struct XRecordKillSwitch {
        ctrl: RustConnection,
        context: record::Context,
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl XRecordKillSwitch {
        pub fn arm(on_trip: Sink<KillTrip>) -> Result<Self, KillSwitchError> {
            let (ctrl, _) = RustConnection::connect(None)
                .map_err(|e| KillSwitchError::Backend(format!("X11 connect failed: {e}")))?;
            let (data, _) = RustConnection::connect(None)
                .map_err(|e| KillSwitchError::Backend(format!("X11 data connect failed: {e}")))?;

            ctrl.record_query_version(1, 13)
                .map_err(|_| KillSwitchError::Unsupported)?
                .reply()
                .map_err(|_| KillSwitchError::Unsupported)?;

            let escape_keycode = resolve_escape_keycode(&ctrl)?;

            let context = ctrl
                .generate_id()
                .map_err(|e| KillSwitchError::Backend(e.to_string()))?;
            let empty = Range8 { first: 0, last: 0 };
            let range = Range {
                core_requests: empty,
                core_replies: empty,
                ext_requests: record::ExtRange {
                    major: empty,
                    minor: record::Range16 { first: 0, last: 0 },
                },
                ext_replies: record::ExtRange {
                    major: empty,
                    minor: record::Range16 { first: 0, last: 0 },
                },
                delivered_events: empty,
                device_events: Range8 {
                    first: KEY_PRESS_EVENT,
                    last: KEY_RELEASE_EVENT,
                },
                errors: empty,
                client_started: false,
                client_died: false,
            };

            ctrl.record_create_context(context, 0, &[CS::ALL_CLIENTS.into()], &[range])
                .map_err(|e| KillSwitchError::Backend(e.to_string()))?
                .check()
                .map_err(|e| KillSwitchError::Backend(e.to_string()))?;
            let _ = ctrl.flush();

            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = stop.clone();

            let worker = thread::Builder::new()
                .name("orbit-linux-killswitch".into())
                .spawn(move || {
                    let Ok(cookie) = data.record_enable_context(context) else {
                        return;
                    };
                    let origin = Instant::now();
                    let mut detector = EscEscDetector::default();
                    for reply in cookie {
                        if worker_stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(reply) = reply else {
                            break;
                        };
                        // category 0 = FromServer (device events), 5 = EndOfData
                        if reply.category == 5 {
                            break;
                        }
                        if reply.category != 0 {
                            continue;
                        }
                        for chunk in reply.data.chunks_exact(32) {
                            if let Some((key, edge)) = parse_xrecord_event(chunk, escape_keycode) {
                                let obs = KeyObservation {
                                    key,
                                    edge,
                                    at: origin.elapsed(),
                                };
                                if let Some(trip) = detector.observe(obs) {
                                    on_trip(trip);
                                }
                            }
                        }
                    }
                })
                .map_err(|e| {
                    let _ = ctrl.record_free_context(context);
                    KillSwitchError::Backend(format!("could not spawn kill-switch thread: {e}"))
                })?;

            Ok(Self {
                ctrl,
                context,
                stop,
                worker: Some(worker),
            })
        }
    }

    impl Drop for XRecordKillSwitch {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = self.ctrl.record_disable_context(self.context);
            let _ = self.ctrl.record_free_context(self.context);
            let _ = self.ctrl.flush();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    fn resolve_escape_keycode(conn: &RustConnection) -> Result<u8, KillSwitchError> {
        let setup = conn.setup();
        let min = setup.min_keycode;
        let count = setup.max_keycode.saturating_sub(min).saturating_add(1);
        let reply = conn
            .get_keyboard_mapping(min, count)
            .map_err(|e| KillSwitchError::Backend(e.to_string()))?
            .reply()
            .map_err(|e| KillSwitchError::Backend(e.to_string()))?;
        let per = reply.keysyms_per_keycode as usize;
        if per == 0 {
            return Err(KillSwitchError::Backend(
                "empty X11 keyboard mapping".into(),
            ));
        }
        for (idx, chunk) in reply.keysyms.chunks(per).enumerate() {
            if chunk.contains(&XK_ESCAPE) {
                return Ok(min.wrapping_add(idx as u8));
            }
        }
        Ok(9) // Standard evdev X11 keycode for Escape
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::{EscEscDetector, KeyObservation};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn parses_xrecord_events_without_naming_other_keys() {
        let mut press_esc = [0u8; 32];
        press_esc[0] = 2;
        press_esc[1] = 9;
        let mut rel_esc = [0u8; 32];
        rel_esc[0] = 3;
        rel_esc[1] = 9;
        let mut press_a = [0u8; 32];
        press_a[0] = 2;
        press_a[1] = 38;

        assert_eq!(
            parse_xrecord_event(&press_esc, 9),
            Some((ObservedKey::Escape, Edge::Pressed))
        );
        assert_eq!(
            parse_xrecord_event(&rel_esc, 9),
            Some((ObservedKey::Escape, Edge::Released))
        );
        assert_eq!(
            parse_xrecord_event(&press_a, 9),
            Some((ObservedKey::Other, Edge::Pressed))
        );

        let mut d = EscEscDetector::default();
        let seq = [(&press_esc, 0), (&rel_esc, 50), (&press_esc, 180)];
        let trips: Vec<_> = seq
            .into_iter()
            .filter_map(|(raw, ms)| {
                let (key, edge) = parse_xrecord_event(raw, 9)?;
                d.observe(KeyObservation {
                    key,
                    edge,
                    at: Duration::from_millis(ms),
                })
            })
            .collect();
        assert_eq!(trips.len(), 1);
    }

    #[test]
    fn wayland_and_unknown_sessions_report_kill_switch_unsupported() {
        for session in [Session::Wayland, Session::Unknown] {
            let mut ks = LinuxKillSwitch::new(session);
            assert_eq!(ks.arm(Arc::new(|_| {})), Err(KillSwitchError::Unsupported));
            ks.disarm();
        }
    }
}
