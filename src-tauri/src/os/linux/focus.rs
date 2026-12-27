//! Linux focused-window lookup.
//!
//! X11 reads `_NET_ACTIVE_WINDOW`, `_NET_WM_PID` and `WM_CLASS` (never window titles).
//! Wayland does not expose the focused window of another client, so it returns
//! `Err(FocusError::Unknowable)`.

use super::Session;
use crate::os::{Focus, FocusError, FocusTarget};

/// Extracts the application class from an X11 `WM_CLASS` property (`instance\0Class\0`).
/// Prefers the class name (second string), falling back to the instance name if only one is set.
pub fn parse_wm_class(raw: &[u8]) -> Option<String> {
    let parts: Vec<&str> = raw
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|s| std::str::from_utf8(s).ok())
        .collect();
    parts
        .get(1)
        .or_else(|| parts.first())
        .map(|s| (*s).to_string())
}

pub struct LinuxFocus {
    session: Session,
}

impl LinuxFocus {
    pub fn new(session: Session) -> Self {
        Self { session }
    }
}

impl Focus for LinuxFocus {
    fn current(&self) -> Result<FocusTarget, FocusError> {
        if !matches!(self.session, Session::X11) {
            return Err(FocusError::Unknowable);
        }
        #[cfg(target_os = "linux")]
        {
            x11_focus::current()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(FocusError::Unknowable)
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod x11_focus {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    use x11rb::rust_connection::RustConnection;

    pub fn active_window(conn: &RustConnection, root: u32) -> Result<u32, FocusError> {
        let atom = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .map_err(|e| FocusError::Backend(e.to_string()))?
            .reply()
            .map_err(|e| FocusError::Backend(e.to_string()))?
            .atom;
        let reply = conn
            .get_property(false, root, atom, AtomEnum::WINDOW, 0, 1)
            .map_err(|e| FocusError::Backend(e.to_string()))?
            .reply()
            .map_err(|e| FocusError::Backend(e.to_string()))?;
        let win = reply.value32().and_then(|mut it| it.next()).unwrap_or(0);
        if win == 0 {
            return Err(FocusError::NoTarget);
        }
        Ok(win)
    }

    /// The class of the window in front, and whether it is full screen.
    pub fn front() -> Option<(String, bool)> {
        let (conn, screen_num) = RustConnection::connect(None).ok()?;
        let win = active_window(&conn, conn.setup().roots[screen_num].root).ok()?;
        let atom = |name: &[u8]| Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom);
        let read = |property: u32, kind: AtomEnum| {
            conn.get_property(false, win, property, kind, 0, 1024)
                .ok()?
                .reply()
                .ok()
        };
        let class = read(AtomEnum::WM_CLASS.into(), AtomEnum::STRING)
            .and_then(|class| parse_wm_class(&class.value))?;
        let full = atom(b"_NET_WM_STATE_FULLSCREEN")?;
        let states = read(atom(b"_NET_WM_STATE")?, AtomEnum::ATOM);
        let fullscreen = states
            .and_then(|states| Some(states.value32()?.any(|state| state == full)))
            .unwrap_or(false);
        Some((class, fullscreen))
    }

    pub fn current() -> Result<FocusTarget, FocusError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| FocusError::Backend(format!("X11 connect failed: {e}")))?;
        let root = conn.setup().roots[screen_num].root;
        let win = active_window(&conn, root)?;

        let pid_atom = conn
            .intern_atom(false, b"_NET_WM_PID")
            .map_err(|e| FocusError::Backend(e.to_string()))?
            .reply()
            .map_err(|e| FocusError::Backend(e.to_string()))?
            .atom;
        let pid = conn
            .get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut it| it.next()))
            .unwrap_or(0);

        let class_reply = conn
            .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024)
            .ok()
            .and_then(|c| c.reply().ok());
        let app_id = class_reply
            .as_ref()
            .and_then(|r| parse_wm_class(&r.value))
            .unwrap_or_else(|| "unknown".into());

        Ok(FocusTarget {
            app_id,
            pid,
            window: win as u64,
            // X11 names the window, not the widget inside it.
            control: 0,
            element: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wm_class_preferring_class_over_instance() {
        assert_eq!(
            parse_wm_class(b"navigator\0firefox\0"),
            Some("firefox".into())
        );
        assert_eq!(parse_wm_class(b"code\0"), Some("code".into()));
        assert_eq!(parse_wm_class(b"\0\0"), None);
    }

    #[test]
    fn wayland_and_unknown_sessions_report_focus_unknowable() {
        for session in [Session::Wayland, Session::Unknown] {
            let f = LinuxFocus::new(session);
            assert_eq!(f.current(), Err(FocusError::Unknowable));
        }
    }
}
