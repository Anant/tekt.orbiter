//! X11 window switcher. Prefers `_NET_CLIENT_LIST` + `WM_CLASS`; falls back to `wmctrl` then
//! `xdotool` when those helpers are on PATH. Wayland returns `Unsupported`.

#[cfg(target_os = "linux")]
use crate::os::launcher::{find_on_path, run_argv};
#[cfg(target_os = "linux")]
use crate::os::switcher::SWITCH_TIMEOUT;
use crate::os::switcher::{
    display_name_for_app_id, CatalogSwitcher, SwitchBackend, SwitchError, WindowInfo, WINDOW_CAP,
};

pub type LinuxWindowSwitcher = CatalogSwitcher<LinuxSwitchBackend>;

pub fn linux_window_switcher(session: super::Session) -> LinuxWindowSwitcher {
    CatalogSwitcher::new(LinuxSwitchBackend { session })
}

pub struct LinuxSwitchBackend {
    session: super::Session,
}

impl SwitchBackend for LinuxSwitchBackend {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        if !matches!(self.session, super::Session::X11) {
            return Err(SwitchError::Unsupported(
                "window switching needs an X11 session; Wayland does not expose other clients' windows",
            ));
        }
        #[cfg(target_os = "linux")]
        {
            x11_windows().or_else(|_| helper_windows())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(SwitchError::Unsupported(
                "the Linux window switcher is only available on Linux",
            ))
        }
    }

    fn focus_window(&self, window: &WindowInfo) -> Result<(), SwitchError> {
        if !matches!(self.session, super::Session::X11) {
            return Err(SwitchError::Unsupported(
                "window switching needs an X11 session; Wayland does not expose other clients' windows",
            ));
        }
        #[cfg(target_os = "linux")]
        {
            x11_focus(window.id).or_else(|_| helper_focus(window))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = window;
            Err(SwitchError::Unsupported(
                "the Linux window switcher is only available on Linux",
            ))
        }
    }
}

#[cfg(target_os = "linux")]
fn x11_windows() -> Result<Vec<WindowInfo>, SwitchError> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    use x11rb::rust_connection::RustConnection;

    let (conn, screen_num) = RustConnection::connect(None)
        .map_err(|e| SwitchError::Backend(format!("X11 connect failed: {e}")))?;
    let root = conn.setup().roots[screen_num].root;
    let atom = conn
        .intern_atom(false, b"_NET_CLIENT_LIST")
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .reply()
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .atom;
    let reply = conn
        .get_property(false, root, atom, AtomEnum::WINDOW, 0, WINDOW_CAP as u32)
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .reply()
        .map_err(|e| SwitchError::Backend(e.to_string()))?;
    let pid_atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .reply()
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .atom;
    let mut out = Vec::new();
    if let Some(ids) = reply.value32() {
        for win in ids.take(WINDOW_CAP) {
            let class_reply = conn
                .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024)
                .ok()
                .and_then(|c| c.reply().ok());
            let app_id = class_reply
                .as_ref()
                .and_then(|r| super::focus::parse_wm_class(&r.value))
                .unwrap_or_else(|| "unknown".into());
            let pid = conn
                .get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1)
                .ok()
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32().and_then(|mut it| it.next()))
                .unwrap_or(0);
            out.push(WindowInfo {
                id: win as u64,
                app_name: display_name_for_app_id(&app_id),
                app_id,
                pid,
            });
        }
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
fn x11_focus(window: u64) -> Result<(), SwitchError> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};
    use x11rb::rust_connection::RustConnection;

    let (conn, screen_num) = RustConnection::connect(None)
        .map_err(|e| SwitchError::Backend(format!("X11 connect failed: {e}")))?;
    let root = conn.setup().roots[screen_num].root;
    let atom = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .reply()
        .map_err(|e| SwitchError::Backend(e.to_string()))?
        .atom;
    let event = ClientMessageEvent::new(32, window as u32, atom, [1, 0, 0, 0, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .map_err(|e| SwitchError::Backend(e.to_string()))?;
    conn.flush()
        .map_err(|e| SwitchError::Backend(e.to_string()))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn helper_windows() -> Result<Vec<WindowInfo>, SwitchError> {
    if let Some(wmctrl) = find_on_path("wmctrl") {
        let stdout = run_argv(&wmctrl, &["-lp"], SWITCH_TIMEOUT).map_err(SwitchError::from)?;
        return Ok(parse_wmctrl_lp(&stdout));
    }
    Err(SwitchError::Backend(
        "X11 window list failed and wmctrl is not installed".into(),
    ))
}

#[cfg(target_os = "linux")]
fn helper_focus(window: &WindowInfo) -> Result<(), SwitchError> {
    let id = format!("0x{:x}", window.id);
    if let Some(wmctrl) = find_on_path("wmctrl") {
        run_argv(&wmctrl, &["-ia", &id], SWITCH_TIMEOUT).map_err(SwitchError::from)?;
        return Ok(());
    }
    if let Some(xdotool) = find_on_path("xdotool") {
        let dec = window.id.to_string();
        run_argv(&xdotool, &["windowactivate", &dec], SWITCH_TIMEOUT).map_err(SwitchError::from)?;
        return Ok(());
    }
    Err(SwitchError::Backend(
        "could not focus the window: X11 failed and neither wmctrl nor xdotool is installed".into(),
    ))
}

pub fn parse_wmctrl_lp(stdout: &str) -> Vec<WindowInfo> {
    let mut out = Vec::new();
    for line in stdout.lines().take(WINDOW_CAP) {
        let mut parts = line.split_whitespace();
        let Some(id_hex) = parts.next() else { continue };
        let Some(_desk) = parts.next() else { continue };
        let Some(pid) = parts.next().and_then(|p| p.parse().ok()) else {
            continue;
        };
        let id = u64::from_str_radix(id_hex.trim_start_matches("0x"), 16).unwrap_or(0);
        if id == 0 {
            continue;
        }
        // wmctrl -lp columns are id, desktop, pid, host, title. Titles are ignored.
        let app_id = format!("pid-{pid}");
        out.push(WindowInfo {
            id,
            app_name: display_name_for_app_id(&app_id),
            app_id,
            pid,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::switcher::WindowSwitcher;

    #[test]
    fn parses_wmctrl_lp_without_using_titles() {
        let text =
            "0x03c00007  0 4242 hostname Secret Chat Title\n0x03c00008  0 99 hostname Other\n";
        let windows = parse_wmctrl_lp(text);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, 0x03c00007);
        assert_eq!(windows[0].pid, 4242);
        assert!(!windows[0].app_name.contains("Secret"));
    }

    #[test]
    fn wayland_refuses_to_switch() {
        let switcher = linux_window_switcher(super::super::Session::Wayland);
        assert!(matches!(switcher.list(), Err(SwitchError::Unsupported(_))));
    }
}
