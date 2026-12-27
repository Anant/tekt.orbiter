//! Windows Graphics Capture: every decision the backend makes, as plain functions of the values
//! Win32 hands back, so they compile and are tested on every OS. `wgc.rs` reads those values and
//! does nothing else.
//!
//! Portions adapted from Freefall, clients/windows/src/frame.rs (`capture_unavailable`,
//! `Bgra::from_rows`) and clients/windows/src/winlist.rs (`RawWindow`, `on_screen`), at commit
//! 67d3757 of https://github.com/walidboulanouar/freefall.
//! Copyright (c) 2026 Freefall contributors. MIT License; the full text is in
//! THIRD_PARTY_LICENSES/freefall-MIT.txt. Changed for Orbiter: errors are `CaptureError` variants
//! rather than strings, the Windows build is checked, and owners are collected for exclusions.

use crate::os::capture::{normalize_app_id, AppIdentity};
use crate::os::{CaptureError, CaptureFrame, CaptureTarget, PermittedCapture};

/// Windows 10 1903, the first build with `CreateForWindow` and `CreateForMonitor`.
pub const WGC_MIN_BUILD: u32 = 18_362;
/// Windows 11. Before it, a minimized window or a locked desktop composes no frames.
pub const WIN11_BUILD: u32 = 22_000;

/// Why WGC cannot run in this process, or `None` when it can. `session` is the process's Windows
/// session (0 is a service or SSH logon with no desktop), `build` the OS build number,
/// `supported` what `GraphicsCaptureSession::IsSupported` answered.
pub fn wgc_unavailable(
    session: Option<u32>,
    build: Option<u32>,
    supported: Result<bool, String>,
) -> Option<CaptureError> {
    if session == Some(0) {
        return Some(CaptureError::ApiUnavailable(
            "Orbiter is running in Windows session 0 (a service or SSH logon), which has no \
             desktop to capture; run it from a signed-in desktop session"
                .into(),
        ));
    }
    if let Some(b) = build.filter(|b| *b < WGC_MIN_BUILD) {
        return Some(CaptureError::ApiUnavailable(format!(
            "Windows Graphics Capture needs Windows 10 version 1903 (build {WGC_MIN_BUILD}) or \
             later; this is build {b}"
        )));
    }
    match supported {
        Ok(true) => None,
        Ok(false) => Some(CaptureError::ApiUnavailable(
            "Windows says Windows Graphics Capture is not available in this session: a remote or \
             virtual session, the Basic Display Adapter, or a policy can turn it off"
                .into(),
        )),
        Err(e) => Some(CaptureError::ApiUnavailable(format!(
            "the Windows Graphics Capture check failed: {e}"
        ))),
    }
}

// HRESULTs, as the i32 `windows::core::HRESULT` carries.
const fn hr(v: u32) -> i32 {
    v as i32
}
pub const E_ACCESSDENIED: i32 = hr(0x8007_0005);
pub const E_INVALIDARG: i32 = hr(0x8007_0057);
pub const E_NOINTERFACE: i32 = hr(0x8000_4002);
pub const REGDB_E_CLASSNOTREG: i32 = hr(0x8004_0154);
pub const CLASS_E_CLASSNOTAVAILABLE: i32 = hr(0x8004_0111);
pub const ERROR_INVALID_WINDOW_HANDLE: i32 = hr(0x8007_0578);
pub const DXGI_ERROR_UNSUPPORTED: i32 = hr(0x887A_0004);
pub const DXGI_ERROR_DEVICE_REMOVED: i32 = hr(0x887A_0005);
pub const DXGI_ERROR_DEVICE_HUNG: i32 = hr(0x887A_0006);
pub const DXGI_ERROR_DEVICE_RESET: i32 = hr(0x887A_0007);
pub const DXGI_ERROR_DRIVER_INTERNAL_ERROR: i32 = hr(0x887A_0020);
pub const DXGI_ERROR_NOT_CURRENTLY_AVAILABLE: i32 = hr(0x887A_0022);
pub const DXGI_ERROR_SESSION_DISCONNECTED: i32 = hr(0x887A_0028);

/// A failed Win32/WinRT call during capture as a named error. `step` says which call, `adapter`
/// names the GPU the capture device was made on, when known, so a dual-GPU report says which.
pub fn map_hresult(step: &str, code: i32, message: &str, adapter: Option<&str>) -> CaptureError {
    let detail = format!("{step}: {message} ({:#010x})", code as u32);
    let on = adapter.map(|a| format!(" on {a}")).unwrap_or_default();
    match code {
        E_ACCESSDENIED => CaptureError::PermissionDenied,
        ERROR_INVALID_WINDOW_HANDLE | E_INVALIDARG => CaptureError::TargetGone,
        REGDB_E_CLASSNOTREG | CLASS_E_CLASSNOTAVAILABLE | E_NOINTERFACE => {
            CaptureError::ApiUnavailable(format!(
                "Windows Graphics Capture is not registered on this system: {detail}"
            ))
        }
        DXGI_ERROR_SESSION_DISCONNECTED | DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => {
            CaptureError::Background(format!(
                "the desktop is not available to capture (locked, disconnected or switched): \
                 {detail}"
            ))
        }
        DXGI_ERROR_UNSUPPORTED
        | DXGI_ERROR_DEVICE_REMOVED
        | DXGI_ERROR_DEVICE_HUNG
        | DXGI_ERROR_DEVICE_RESET
        | DXGI_ERROR_DRIVER_INTERNAL_ERROR => CaptureError::GpuMismatch(format!(
            "the capture device{on} cannot read this display; on a laptop with two GPUs the \
             display is usually driven by the other one, or Windows switched GPUs mid-capture: \
             {detail}"
        )),
        _ => CaptureError::Backend(detail),
    }
}

/// Why no frame arrived before the deadline. Windows 10 composes nothing for a minimized window or
/// while the secure desktop is up, so those get their own name rather than a generic timeout.
pub fn no_frame(build: u32, iconic: bool, desktop_locked: bool) -> CaptureError {
    if desktop_locked {
        return CaptureError::Background(
            "the desktop is locked; Windows composes no frames until it is unlocked".into(),
        );
    }
    if iconic {
        return CaptureError::Background(if build < WIN11_BUILD {
            "the window is minimized, and Windows 10 composes no frames for a minimized window; \
             restore it and try again"
                .into()
        } else {
            "the window is minimized; restore it and try again".into()
        });
    }
    CaptureError::NoFrame("Windows Graphics Capture sent no frame in time".into())
}

/// Rows of a mapped staging texture (`row_pitch` bytes apart, the last row possibly unpadded) as a
/// packed frame. A short readback is an error. A frame of all zero bytes — alpha included, which
/// the compositor never produces for a real window or desktop — is what WGC hands back when the
/// device sits on a GPU that does not drive the display, so it is `GpuMismatch`, not a black frame.
pub fn read_rows(
    width: u32,
    height: u32,
    row_pitch: usize,
    src: &[u8],
    adapter: Option<&str>,
) -> Result<CaptureFrame, CaptureError> {
    let row = width as usize * 4;
    if width == 0
        || height == 0
        || row_pitch < row
        || src.len() < row_pitch * (height as usize - 1) + row
    {
        return Err(CaptureError::NoFrame(format!(
            "short texture readback: {width}x{height}, pitch {row_pitch}, {} bytes",
            src.len()
        )));
    }
    let mut bgra = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        bgra.extend_from_slice(&src[y * row_pitch..y * row_pitch + row]);
    }
    if bgra.iter().all(|b| *b == 0) {
        let on = adapter.map(|a| format!(" ({a})")).unwrap_or_default();
        return Err(CaptureError::GpuMismatch(format!(
            "the frame came back empty, every pixel transparent black: the capture device{on} is \
             on a GPU that does not drive this display (common on dual-GPU laptops)"
        )));
    }
    Ok(CaptureFrame {
        width,
        height,
        bgra,
    })
}

/// One top-level window as EnumWindows reports it. HWND as an integer so this stays OS-neutral.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawWindow {
    pub hwnd: u64,
    pub pid: u32,
    pub visible: bool,
    /// DWMWA_CLOAKED: on another virtual desktop, or a suspended Store app frame.
    pub cloaked: bool,
    pub iconic: bool,
    /// DWMWA_EXTENDED_FRAME_BOUNDS, `[left, top, right, bottom]` in physical pixels.
    pub bounds: [i32; 4],
    /// Processes of its child windows. A Store app is drawn by ApplicationFrameHost.exe with the
    /// app's own CoreWindow as a child, and any window can host another process's child window,
    /// so every one of them counts as an owner of the pixels.
    pub child_pids: Vec<u32>,
    /// See [`is_app_window`].
    pub app_window: bool,
}

/// Whether a window is one a person would say they are "in". Menus and tooltips have no title. The
/// taskbar, the desktop, other tools' overlays and always-on-top strips carry one of these styles,
/// and most sort in front of the real window.
pub fn is_app_window(titled: bool, ex_style: u32) -> bool {
    const TOPMOST: u32 = 0x0000_0008;
    const TRANSPARENT: u32 = 0x0000_0020;
    const TOOLWINDOW: u32 = 0x0000_0080;
    const NOACTIVATE: u32 = 0x0800_0000;
    titled && ex_style & (TOPMOST | TRANSPARENT | TOOLWINDOW | NOACTIVATE) == 0
}

impl RawWindow {
    pub fn on_screen(&self) -> bool {
        self.visible
            && !self.cloaked
            && !self.iconic
            && self.bounds[2] > self.bounds[0]
            && self.bounds[3] > self.bounds[1]
    }

    fn intersects(&self, r: [i32; 4]) -> bool {
        self.bounds[0] < r[2]
            && r[0] < self.bounds[2]
            && self.bounds[1] < r[3]
            && r[1] < self.bounds[3]
    }

    fn pids(&self) -> impl Iterator<Item = u32> + '_ {
        std::iter::once(self.pid).chain(self.child_pids.iter().copied())
    }
}

/// Executable file name for a pid, `None` when the process cannot be opened or has gone.
pub type ImageName<'a> = &'a dyn Fn(u32) -> Option<String>;

fn identities(pids: impl Iterator<Item = u32>, image: ImageName) -> Vec<AppIdentity> {
    let mut seen: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    for pid in pids {
        if seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        // An unnamed owner stays in the list with an empty id: `Exclusions::check` refuses it.
        let app_id = image(pid).unwrap_or_default();
        out.push(AppIdentity { app_id, pid });
    }
    out
}

/// Owners of a window capture: the window's process and its child windows'.
pub fn window_owners(window: &RawWindow, image: ImageName) -> Vec<AppIdentity> {
    identities(window.pids(), image)
}

/// The app window nearest the front that is not `own`'s: what the user was looking at before they
/// turned to Orbiter. `windows` is in EnumWindows order, front first. The app id is empty when the
/// process would not say, which every later check refuses.
pub fn front_window(windows: &[RawWindow], own: u32, image: ImageName) -> Option<PermittedCapture> {
    let window = windows
        .iter()
        .find(|w| w.pid != own && w.app_window && w.on_screen())?;
    // A Store app's own process, not the host that frames it.
    let owners = window_owners(window, image);
    let app = owners
        .iter()
        .find(|o| normalize_app_id(&o.app_id) != "applicationframehost")
        .or(owners.first())?;
    let [left, top, right, bottom] = window.bounds;
    Some(PermittedCapture {
        target: CaptureTarget::Window(window.hwnd),
        app_id: app.app_id.clone(),
        origin_x: left,
        origin_y: top,
        width: u32::try_from(right.checked_sub(left)?).ok()?,
        height: u32::try_from(bottom.checked_sub(top)?).ok()?,
    })
}

/// Owners of a display capture: every on-screen top-level window overlapping `monitor`, with its
/// children. Minimized, cloaked and hidden windows are not in the frame and are left out.
pub fn display_owners(
    windows: &[RawWindow],
    monitor: [i32; 4],
    image: ImageName,
) -> Vec<AppIdentity> {
    identities(
        windows
            .iter()
            .filter(|w| w.on_screen() && w.intersects(monitor))
            .flat_map(RawWindow::pids),
        image,
    )
}

/// Monitors as `(handle, primary, [l, t, r, b])`, primary first, then left to right, top to
/// bottom: the order `CaptureTarget::Display` indexes.
pub fn order_monitors<H>(mut found: Vec<(H, bool, [i32; 4])>) -> Vec<(H, [i32; 4])> {
    found.sort_by_key(|(_, primary, r)| (!primary, r[0], r[1]));
    found.into_iter().map(|(h, _, r)| (h, r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgc_unavailable_names_the_cause() {
        assert_eq!(wgc_unavailable(Some(1), Some(22_631), Ok(true)), None);
        assert_eq!(wgc_unavailable(None, None, Ok(true)), None);
        let s0 = wgc_unavailable(Some(0), Some(22_631), Ok(true)).unwrap();
        assert!(
            matches!(&s0, CaptureError::ApiUnavailable(m) if m.contains("session 0")),
            "{s0:?}"
        );
        let old = wgc_unavailable(Some(1), Some(17_763), Ok(true)).unwrap();
        assert!(
            matches!(&old, CaptureError::ApiUnavailable(m) if m.contains("1903") && m.contains("17763")),
            "{old:?}"
        );
        let off = wgc_unavailable(Some(1), Some(19_045), Ok(false)).unwrap();
        assert!(
            matches!(&off, CaptureError::ApiUnavailable(m) if m.contains("not available")),
            "{off:?}"
        );
        let err =
            wgc_unavailable(Some(1), Some(19_045), Err("class not registered".into())).unwrap();
        assert!(
            matches!(&err, CaptureError::ApiUnavailable(m) if m.contains("class not registered")),
            "{err:?}"
        );
    }

    #[test]
    fn gpu_failures_are_named_as_dual_gpu_and_name_the_adapter() {
        for code in [
            DXGI_ERROR_UNSUPPORTED,
            DXGI_ERROR_DEVICE_REMOVED,
            DXGI_ERROR_DEVICE_HUNG,
            DXGI_ERROR_DEVICE_RESET,
            DXGI_ERROR_DRIVER_INTERNAL_ERROR,
        ] {
            let e = map_hresult("frame pool", code, "boom", Some("Intel(R) UHD Graphics"));
            match e {
                CaptureError::GpuMismatch(m) => {
                    assert!(m.contains("two GPUs"), "{m}");
                    assert!(m.contains("Intel(R) UHD Graphics"), "{m}");
                    assert!(m.contains("frame pool"), "{m}");
                }
                other => panic!("{code:#x} -> {other:?}"),
            }
        }
    }

    #[test]
    fn other_hresults_map_to_their_own_names() {
        assert_eq!(
            map_hresult("x", E_ACCESSDENIED, "", None),
            CaptureError::PermissionDenied
        );
        assert_eq!(
            map_hresult("x", ERROR_INVALID_WINDOW_HANDLE, "", None),
            CaptureError::TargetGone
        );
        assert_eq!(
            map_hresult("x", E_INVALIDARG, "", None),
            CaptureError::TargetGone
        );
        assert!(matches!(
            map_hresult("x", REGDB_E_CLASSNOTREG, "", None),
            CaptureError::ApiUnavailable(_)
        ));
        assert!(matches!(
            map_hresult("x", DXGI_ERROR_SESSION_DISCONNECTED, "", None),
            CaptureError::Background(_)
        ));
        match map_hresult("start", hr(0x8000_4005), "Unspecified error", None) {
            CaptureError::Backend(m) => assert_eq!(m, "start: Unspecified error (0x80004005)"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn windows_10_background_capture_says_why() {
        let w10 = no_frame(19_045, true, false);
        assert!(
            matches!(&w10, CaptureError::Background(m) if m.contains("Windows 10")),
            "{w10:?}"
        );
        let w11 = no_frame(22_631, true, false);
        assert!(
            matches!(&w11, CaptureError::Background(m) if !m.contains("Windows 10")),
            "{w11:?}"
        );
        assert!(
            matches!(no_frame(19_045, false, true), CaptureError::Background(m) if m.contains("locked"))
        );
        assert!(matches!(
            no_frame(19_045, false, false),
            CaptureError::NoFrame(_)
        ));
    }

    #[test]
    fn readback_drops_padding_and_refuses_short_or_empty_buffers() {
        // 2x2, pitch 12 (4 bytes padding), last row unpadded.
        let src = [
            1, 2, 3, 255, 5, 6, 7, 255, 0, 0, 0, 0, //
            9, 10, 11, 255, 13, 14, 15, 255,
        ];
        let f = read_rows(2, 2, 12, &src, None).unwrap();
        assert_eq!(
            f.bgra,
            [1, 2, 3, 255, 5, 6, 7, 255, 9, 10, 11, 255, 13, 14, 15, 255]
        );
        assert!(matches!(
            read_rows(2, 2, 12, &src[..19], None),
            Err(CaptureError::NoFrame(_))
        ));
        assert!(matches!(
            read_rows(2, 2, 4, &src, None),
            Err(CaptureError::NoFrame(_))
        ));
        assert!(matches!(
            read_rows(0, 2, 12, &src, None),
            Err(CaptureError::NoFrame(_))
        ));
    }

    #[test]
    fn an_all_zero_frame_is_a_dual_gpu_error_but_opaque_black_is_a_frame() {
        let zero = vec![0u8; 16];
        let e = read_rows(2, 2, 8, &zero, Some("NVIDIA GeForce RTX 4060 Laptop GPU")).unwrap_err();
        assert!(
            matches!(&e, CaptureError::GpuMismatch(m) if m.contains("dual-GPU") && m.contains("NVIDIA")),
            "{e:?}"
        );
        let black = [0, 0, 0, 255].repeat(4);
        assert!(read_rows(2, 2, 8, &black, None).is_ok());
    }

    fn win(hwnd: u64, pid: u32, bounds: [i32; 4]) -> RawWindow {
        RawWindow {
            hwnd,
            pid,
            visible: true,
            bounds,
            ..Default::default()
        }
    }

    fn names(pid: u32) -> Option<String> {
        match pid {
            10 => Some("explorer.exe".into()),
            20 => Some("ApplicationFrameHost.exe".into()),
            21 => Some("1Password.exe".into()),
            30 => Some("notepad.exe".into()),
            _ => None,
        }
    }

    #[test]
    fn a_store_app_window_is_owned_by_the_frame_host_and_the_app() {
        let mut frame = win(1, 20, [0, 0, 100, 100]);
        frame.child_pids = vec![21, 20];
        let owners = window_owners(&frame, &names);
        let ids: Vec<_> = owners.iter().map(|o| o.app_id.as_str()).collect();
        assert_eq!(ids, ["ApplicationFrameHost.exe", "1Password.exe"]);
    }

    #[test]
    fn the_front_window_is_the_one_behind_orbiter_not_the_taskbar_or_a_menu() {
        let app = |hwnd, pid, bounds| RawWindow {
            app_window: true,
            ..win(hwnd, pid, bounds)
        };
        let mut minimized = app(4, 21, [0, 0, 9, 9]);
        minimized.iconic = true;
        let windows = [
            win(1, 10, [0, 1040, 1920, 1080]),
            app(2, 99, [900, 0, 1200, 400]),
            win(3, 30, [10, 10, 90, 200]),
            minimized,
            app(5, 30, [-1900, 20, -1100, 620]),
            app(6, 21, [0, 0, 1920, 1080]),
        ];
        assert_eq!(
            front_window(&windows, 99, &names),
            Some(PermittedCapture {
                target: CaptureTarget::Window(5),
                app_id: "notepad.exe".into(),
                origin_x: -1900,
                origin_y: 20,
                width: 800,
                height: 600,
            })
        );
        assert_eq!(front_window(&windows[..4], 99, &names), None);
    }

    #[test]
    fn a_store_app_in_front_is_named_by_the_app_and_a_protected_one_by_nothing() {
        let mut store = win(1, 20, [0, 0, 100, 100]);
        store.app_window = true;
        store.child_pids = vec![20, 21];
        let front = |w: &RawWindow| front_window(std::slice::from_ref(w), 99, &names);
        assert_eq!(front(&store).unwrap().app_id, "1Password.exe");
        store.pid = 77;
        store.child_pids.clear();
        assert_eq!(front(&store).unwrap().app_id, "");
    }

    #[test]
    fn only_a_titled_window_without_overlay_styles_is_an_app_window() {
        assert!(is_app_window(true, 0x0000_0100));
        assert!(!is_app_window(false, 0x0000_0100));
        for style in [0x8, 0x20, 0x80, 0x0800_0000] {
            assert!(!is_app_window(true, 0x0000_0100 | style), "{style:#x}");
        }
        assert!(!is_app_window(
            true,
            super::super::overlay::OVERLAY_EX_STYLE
        ));
    }

    #[test]
    fn a_display_is_owned_by_every_on_screen_window_on_it() {
        let monitor = [0, 0, 1920, 1080];
        let mut minimized = win(3, 21, [0, 0, 500, 500]);
        minimized.iconic = true;
        let mut cloaked = win(4, 21, [0, 0, 500, 500]);
        cloaked.cloaked = true;
        let windows = [
            win(1, 10, [0, 0, 1920, 1080]),
            win(2, 30, [100, 100, 600, 600]),
            minimized,
            cloaked,
            win(5, 21, [1920, 0, 3840, 1080]), // on the next monitor
            win(6, 30, [1900, 0, 2100, 300]),  // straddles: counts
        ];
        let ids: Vec<_> = display_owners(&windows, monitor, &names)
            .into_iter()
            .map(|o| o.app_id)
            .collect();
        assert_eq!(ids, ["explorer.exe", "notepad.exe"]);
    }

    #[test]
    fn an_unnamed_process_stays_in_the_list_with_an_empty_id() {
        let w = win(1, 99, [0, 0, 10, 10]);
        let owners = window_owners(&w, &names);
        assert_eq!(
            owners,
            [AppIdentity {
                app_id: String::new(),
                pid: 99
            }]
        );
    }

    #[test]
    fn monitors_index_primary_first() {
        let found = vec![
            ("b", false, [1920, 0, 3840, 1080]),
            ("c", false, [-1280, 0, 0, 1024]),
            ("a", true, [0, 0, 1920, 1080]),
        ];
        let order: Vec<_> = order_monitors(found).into_iter().map(|(h, _)| h).collect();
        assert_eq!(order, ["a", "c", "b"]);
    }
}
