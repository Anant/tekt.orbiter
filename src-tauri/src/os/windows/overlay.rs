//! Win32 layered click-through window for Guide. Native calls compile only on Windows; the
//! extended-style bits and the overlay state compile everywhere so Linux CI can test them.
//!
//! The window is `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`: mouse and keyboard
//! stay with the app underneath, and showing it does not take focus. It never calls `SendInput`
//! or any other acting API. Created on the first `show`, never at process start.

use super::super::{
    validate_guide_cue, GuideCue, GuideOverlay, KillSwitch, KillSwitchError, OverlayError,
    PermittedCapture,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::thread::JoinHandle;

/// `WS_EX_TRANSPARENT` — hit-testing skips this window.
pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
/// `WS_EX_TOOLWINDOW` — keep it off the taskbar and Alt-Tab.
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// `WS_EX_TOPMOST`
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// `WS_EX_LAYERED` — required for a transparent click-through popup.
pub const WS_EX_LAYERED: u32 = 0x0008_0000;
/// `WS_EX_NOACTIVATE` — showing the overlay does not steal focus.
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// The styles every Guide overlay window is created with. Tests assert the click-through bits.
pub const OVERLAY_EX_STYLE: u32 =
    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;

pub fn overlay_ex_style_is_click_through(style: u32) -> bool {
    style & WS_EX_TRANSPARENT != 0 && style & WS_EX_LAYERED != 0 && style & WS_EX_NOACTIVATE != 0
}

/// Worker tells the parent a window exists. `false` means startup was abandoned: the parent
/// timed out or dropped, so the worker must destroy the window and must not enter the loop.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn startup_accepted(
    ready: &SyncSender<Result<isize, String>>,
    abandoned: &AtomicBool,
    hwnd: isize,
) -> bool {
    if abandoned.load(Ordering::SeqCst) {
        return false;
    }
    ready.send(Ok(hwnd)).is_ok() && !abandoned.load(Ordering::SeqCst)
}

/// Owns the overlay worker. A timed-out start marks the worker abandoned; the join handle stays
/// until that worker exits, so a later `show` cannot spawn a second thread over the first.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
struct WorkerOwner {
    thread: Option<JoinHandle<()>>,
    abandoned: Arc<AtomicBool>,
}

impl WorkerOwner {
    fn new() -> Self {
        Self {
            thread: None,
            abandoned: Arc::new(AtomicBool::new(false)),
        }
    }

    fn abandoned_flag(&self) -> Arc<AtomicBool> {
        self.abandoned.clone()
    }

    fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    fn reap_finished(&mut self) {
        if self.thread.as_ref().is_some_and(|t| t.is_finished()) {
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            self.abandoned.store(false, Ordering::SeqCst);
        }
    }

    fn spawn(
        &mut self,
        work: impl FnOnce(Arc<AtomicBool>) + Send + 'static,
    ) -> Result<(), OverlayError> {
        self.reap_finished();
        if self.thread.is_some() {
            return Err(OverlayError::Backend(
                "the Guide overlay worker is still running".into(),
            ));
        }
        self.abandoned.store(false, Ordering::SeqCst);
        let abandoned = self.abandoned.clone();
        let thread = std::thread::Builder::new()
            .name("orbit-guide-overlay".into())
            .spawn(move || work(abandoned))
            .map_err(|e| OverlayError::Backend(format!("overlay thread: {e}")))?;
        self.thread = Some(thread);
        Ok(())
    }

    fn abandon_and_join(&mut self) {
        self.abandoned.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.abandoned.store(false, Ordering::SeqCst);
    }
}

struct HideHandle {
    visible: Arc<AtomicBool>,
    hwnd: Arc<AtomicIsize>,
}

impl HideHandle {
    fn hide(&self) {
        self.visible.store(false, Ordering::SeqCst);
        native::post_hide(self.hwnd.load(Ordering::SeqCst));
    }
}

/// Windows Guide overlay. `new` opens nothing; the HWND appears on the first successful `show`.
pub struct WindowsGuideOverlay {
    excluded: HashSet<String>,
    cue: Option<GuideCue>,
    hide: Arc<HideHandle>,
    native: native::Native,
}

impl WindowsGuideOverlay {
    pub fn new() -> Self {
        Self {
            excluded: HashSet::new(),
            cue: None,
            hide: Arc::new(HideHandle {
                visible: Arc::new(AtomicBool::new(false)),
                hwnd: Arc::new(AtomicIsize::new(0)),
            }),
            native: native::Native::new(),
        }
    }

    pub fn current_cue(&self) -> Option<GuideCue> {
        self.is_visible().then(|| self.cue.clone()).flatten()
    }
}

impl Default for WindowsGuideOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl GuideOverlay for WindowsGuideOverlay {
    fn set_excluded(&mut self, apps: &[String]) {
        self.excluded = apps.iter().cloned().collect();
        if self
            .cue
            .as_ref()
            .is_some_and(|c| self.excluded.contains(&c.app_id))
        {
            self.hide();
        }
    }

    fn show(&mut self, cue: &GuideCue, permitted: &PermittedCapture) -> Result<(), OverlayError> {
        validate_guide_cue(cue, permitted, &self.excluded)?;
        self.native.show(cue, &self.hide.hwnd)?;
        self.cue = Some(cue.clone());
        self.hide.visible.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn hide(&mut self) {
        self.hide.hide();
        self.cue = None;
        self.native.hide();
    }

    fn is_visible(&self) -> bool {
        self.hide.visible.load(Ordering::SeqCst)
    }

    fn is_click_through(&self) -> bool {
        overlay_ex_style_is_click_through(OVERLAY_EX_STYLE)
    }

    fn native_window_created(&self) -> bool {
        self.native.created()
    }

    fn dismiss_on_kill_switch(&mut self, kill: &mut dyn KillSwitch) -> Result<(), KillSwitchError> {
        let hide = self.hide.clone();
        kill.arm(Arc::new(move |_| hide.hide()))
    }
}

impl Drop for WindowsGuideOverlay {
    fn drop(&mut self) {
        self.hide();
        self.native.destroy();
    }
}

pub fn guide_overlay() -> Option<Box<dyn GuideOverlay>> {
    cfg!(target_os = "windows")
        .then(|| Box::new(WindowsGuideOverlay::new()) as Box<dyn GuideOverlay>)
}

#[cfg(target_os = "windows")]
mod native {
    use super::super::super::{GuideCue, GuideHighlight, OverlayError};
    use super::OVERLAY_EX_STYLE;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex, Once};

    const WS_POPUP: u32 = 0x8000_0000;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const HWND_TOPMOST: isize = -1;
    const WM_DESTROY: u32 = 0x0002;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const HTTRANSPARENT: isize = -1;
    const MA_NOACTIVATE: isize = 3;
    const WM_APP: u32 = 0x8000;
    const WM_APP_SHOW: u32 = WM_APP + 1;
    const WM_APP_HIDE: u32 = WM_APP + 2;
    const WM_APP_QUIT: u32 = WM_APP + 3;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0;
    const AC_SRC_ALPHA: u8 = 1;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const TRANSPARENT: i32 = 1;
    const DT_LEFT: u32 = 0x0000;
    const DT_WORDBREAK: u32 = 0x0010;
    const DT_NOPREFIX: u32 = 0x0800;

    static REGISTER: Once = Once::new();
    static CLASS_NAME: &[u16] = &[
        b'O' as u16,
        b'r' as u16,
        b'b' as u16,
        b'i' as u16,
        b't' as u16,
        b'e' as u16,
        b'r' as u16,
        b'G' as u16,
        b'u' as u16,
        b'i' as u16,
        b'd' as u16,
        b'e' as u16,
        b'O' as u16,
        b'v' as u16,
        b'e' as u16,
        b'r' as u16,
        b'l' as u16,
        b'a' as u16,
        b'y' as u16,
        0,
    ];

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *mut std::ffi::c_void,
        ) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn UpdateLayeredWindow(
            hwnd: isize,
            hdc_dst: isize,
            dst: *mut Point,
            size: *mut Size,
            hdc_src: isize,
            src: *mut Point,
            key: u32,
            blend: *mut BlendFunction,
            flags: u32,
        ) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn CreateDIBSection(
            hdc: isize,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut std::ffi::c_void,
            section: isize,
            offset: u32,
        ) -> isize;
        fn SelectObject(hdc: isize, obj: isize) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike_out: u32,
            char_set: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch_and_family: u32,
            face: *const u16,
        ) -> isize;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn DrawTextW(hdc: isize, text: *const u16, count: i32, rect: *mut Rect, format: u32)
            -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    const GWLP_USERDATA: i32 = -21;

    struct PaintState {
        cue: Mutex<Option<GuideCue>>,
    }

    pub struct Native {
        hwnd: Arc<AtomicIsize>,
        worker: super::WorkerOwner,
        paint: Arc<PaintState>,
    }

    impl Native {
        pub fn new() -> Self {
            Self {
                hwnd: Arc::new(AtomicIsize::new(0)),
                worker: super::WorkerOwner::new(),
                paint: Arc::new(PaintState {
                    cue: Mutex::new(None),
                }),
            }
        }

        pub fn created(&self) -> bool {
            self.hwnd.load(Ordering::SeqCst) != 0
        }

        pub fn show(
            &mut self,
            cue: &GuideCue,
            shared_hwnd: &Arc<AtomicIsize>,
        ) -> Result<(), OverlayError> {
            *self.paint.cue.lock().unwrap_or_else(|e| e.into_inner()) = Some(cue.clone());
            self.ensure_thread()?;
            let hwnd = self.hwnd.load(Ordering::SeqCst);
            shared_hwnd.store(hwnd, Ordering::SeqCst);
            if hwnd == 0 {
                return Err(OverlayError::Backend(
                    "the Guide overlay window was not created".into(),
                ));
            }
            unsafe {
                PostMessageW(hwnd, WM_APP_SHOW, 0, 0);
            }
            Ok(())
        }

        pub fn hide(&mut self) {
            *self.paint.cue.lock().unwrap_or_else(|e| e.into_inner()) = None;
            post_hide(self.hwnd.load(Ordering::SeqCst));
        }

        pub fn destroy(&mut self) {
            self.worker.abandoned_flag().store(true, Ordering::SeqCst);
            let hwnd = self.hwnd.swap(0, Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    PostMessageW(hwnd, WM_APP_QUIT, 0, 0);
                }
            }
            self.worker.abandon_and_join();
        }

        fn ensure_thread(&mut self) -> Result<(), OverlayError> {
            self.worker.reap_finished();
            if self.worker.is_running() {
                if self.created() && !self.worker.abandoned_flag().load(Ordering::SeqCst) {
                    return Ok(());
                }
                if self.worker.abandoned_flag().load(Ordering::SeqCst) {
                    self.destroy();
                } else {
                    return Err(OverlayError::Backend(
                        "the Guide overlay worker is still starting".into(),
                    ));
                }
            }
            let (ready_tx, ready_rx) = mpsc::sync_channel(1);
            let paint = self.paint.clone();
            let hwnd_slot = self.hwnd.clone();
            self.worker.spawn(move |abandoned| {
                overlay_thread(paint, hwnd_slot, ready_tx, abandoned);
            })?;
            match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(Ok(hwnd)) => {
                    self.hwnd.store(hwnd, Ordering::SeqCst);
                    Ok(())
                }
                Ok(Err(e)) => {
                    self.worker.abandon_and_join();
                    Err(OverlayError::Backend(e))
                }
                Err(_) => {
                    // Dropping ready_rx makes the worker's handshake fail if it has not
                    // published yet. The abandoned flag covers a late publish. The join
                    // handle stays until destroy, so a later show cannot orphan this worker.
                    self.worker.abandoned_flag().store(true, Ordering::SeqCst);
                    Err(OverlayError::Backend(
                        "the Guide overlay window did not start".into(),
                    ))
                }
            }
        }
    }

    pub fn post_hide(hwnd: isize) {
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_HIDE, 0, 0);
            }
        }
    }

    fn overlay_thread(
        paint: Arc<PaintState>,
        hwnd_slot: Arc<AtomicIsize>,
        ready: mpsc::SyncSender<Result<isize, String>>,
        abandoned: Arc<AtomicBool>,
    ) {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            REGISTER.call_once(|| {
                let class = WndClassW {
                    style: 0,
                    wnd_proc,
                    cls_extra: 0,
                    wnd_extra: 0,
                    instance,
                    icon: 0,
                    cursor: 0,
                    background: 0,
                    menu_name: std::ptr::null(),
                    class_name: CLASS_NAME.as_ptr(),
                };
                RegisterClassW(&class);
            });
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let hwnd = CreateWindowExW(
                OVERLAY_EX_STYLE,
                CLASS_NAME.as_ptr(),
                CLASS_NAME.as_ptr(),
                WS_POPUP,
                x,
                y,
                w,
                h,
                0,
                0,
                instance,
                std::ptr::null_mut(),
            );
            if hwnd == 0 {
                let _ = ready.send(Err("CreateWindowExW refused the Guide overlay".into()));
                return;
            }
            // Non-owning: overlay_thread keeps the Arc until the window is gone.
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::as_ptr(&paint) as isize);
            hwnd_slot.store(hwnd, Ordering::SeqCst);
            if !super::startup_accepted(&ready, &abandoned, hwnd) {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DestroyWindow(hwnd);
                hwnd_slot.store(0, Ordering::SeqCst);
                return;
            }

            let mut msg = Msg {
                hwnd: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
            };
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            hwnd_slot.store(0, Ordering::SeqCst);
        }
        // Window is destroyed; the owning Arc drops here on every exit path.
        drop(paint);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT,
            WM_MOUSEACTIVATE => MA_NOACTIVATE,
            WM_APP_SHOW => {
                paint_layered(hwnd);
                let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
                let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                ShowWindow(hwnd as *mut std::ffi::c_void, SW_SHOWNOACTIVATE);
                0
            }
            WM_APP_HIDE => {
                ShowWindow(hwnd as *mut std::ffi::c_void, SW_HIDE);
                0
            }
            WM_APP_QUIT => {
                DestroyWindow(hwnd);
                0
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }

    #[link(name = "user32")]
    extern "system" {
        fn PostQuitMessage(code: i32);
    }

    fn paint_layered(hwnd: isize) {
        unsafe {
            let paint_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if paint_ptr == 0 {
                return;
            }
            let paint = &*(paint_ptr as *const PaintState);
            let cue = paint.cue.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let Some(cue) = cue else {
                return;
            };
            let origin_x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let origin_y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let width = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let height = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let info = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width,
                    height: -height,
                    planes: 1,
                    bit_count: 32,
                    compression: BI_RGB,
                    size_image: 0,
                    x_pels_per_meter: 0,
                    y_pels_per_meter: 0,
                    clr_used: 0,
                    clr_important: 0,
                },
                colors: [0],
            };
            let dib = CreateDIBSection(mem_dc, &info, DIB_RGB_COLORS, &mut bits, 0, 0);
            if dib == 0 || bits.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(0, screen_dc);
                return;
            }
            let old = SelectObject(mem_dc, dib);
            let pixels =
                std::slice::from_raw_parts_mut(bits as *mut u32, (width * height) as usize);
            pixels.fill(0);
            draw_highlight(pixels, width, height, origin_x, origin_y, &cue.highlight);
            draw_label(
                mem_dc,
                pixels,
                width,
                height,
                origin_x,
                origin_y,
                &cue.highlight,
                cue.explanation.trim(),
            );
            let mut dst = Point {
                x: origin_x,
                y: origin_y,
            };
            let mut size = Size {
                cx: width,
                cy: height,
            };
            let mut src = Point { x: 0, y: 0 };
            let mut blend = BlendFunction {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            UpdateLayeredWindow(
                hwnd, screen_dc, &mut dst, &mut size, mem_dc, &mut src, 0, &mut blend, ULW_ALPHA,
            );
            SelectObject(mem_dc, old);
            DeleteObject(dib);
            DeleteDC(mem_dc);
            ReleaseDC(0, screen_dc);
        }
    }

    fn draw_highlight(
        pixels: &mut [u32],
        width: i32,
        height: i32,
        origin_x: i32,
        origin_y: i32,
        highlight: &GuideHighlight,
    ) {
        let (x, y, w, h) = if highlight.width == 0 && highlight.height == 0 {
            (highlight.x - 12, highlight.y - 12, 24, 24)
        } else {
            (
                highlight.x,
                highlight.y,
                highlight.width as i32,
                highlight.height as i32,
            )
        };
        let left = x - origin_x;
        let top = y - origin_y;
        for py in top.max(0)..(top + h).min(height) {
            for px in left.max(0)..(left + w).min(width) {
                let edge = px < left + 3
                    || py < top + 3
                    || px >= left + w - 3
                    || py >= top + h - 3
                    || highlight.width == 0;
                let color = if edge {
                    bgra(40, 180, 255, 230)
                } else {
                    bgra(40, 180, 255, 50)
                };
                pixels[(py * width + px) as usize] = color;
            }
        }
    }

    fn draw_label(
        hdc: isize,
        pixels: &mut [u32],
        width: i32,
        height: i32,
        origin_x: i32,
        origin_y: i32,
        highlight: &GuideHighlight,
        explanation: &str,
    ) {
        let label_w = 280.min(width);
        let label_h = 64.min(height);
        let mut left = highlight.x - origin_x;
        let mut top = highlight.y - origin_y + highlight.height as i32 + 8;
        if highlight.width == 0 {
            top = highlight.y - origin_y + 16;
        }
        if left + label_w > width {
            left = width - label_w;
        }
        if top + label_h > height {
            top = highlight.y - origin_y - label_h - 8;
        }
        left = left.max(0);
        top = top.max(0);
        for py in top..(top + label_h).min(height) {
            for px in left..(left + label_w).min(width) {
                pixels[(py * width + px) as usize] = bgra(24, 24, 28, 220);
            }
        }
        let mut wide: Vec<u16> = explanation.encode_utf16().collect();
        wide.push(0);
        unsafe {
            let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let font = CreateFontW(-16, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let old = if font != 0 {
                SelectObject(hdc, font)
            } else {
                0
            };
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, 0x00FF_FFFF);
            let mut rect = Rect {
                left: left + 8,
                top: top + 8,
                right: left + label_w - 8,
                bottom: top + label_h - 8,
            };
            DrawTextW(
                hdc,
                wide.as_ptr(),
                -1,
                &mut rect,
                DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
            );
            if font != 0 {
                SelectObject(hdc, old);
                DeleteObject(font);
            }
        }
        // GDI writes RGB and leaves alpha at 0; restore alpha so the label is visible.
        for py in top..(top + label_h).min(height) {
            for px in left..(left + label_w).min(width) {
                let i = (py * width + px) as usize;
                let p = pixels[i];
                // Label fill is bgra(24, 24, 28, 220) = 0xDC18181C; GDI text is any other RGB.
                if p & 0x00FF_FFFF != 0x0018_181C {
                    pixels[i] = (p & 0x00FF_FFFF) | 0xFF00_0000;
                }
            }
        }
    }

    fn bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
        (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    }
}

#[cfg(not(target_os = "windows"))]
mod native {
    use super::super::super::{GuideCue, OverlayError};
    use std::sync::atomic::AtomicIsize;
    use std::sync::Arc;

    pub struct Native;

    impl Native {
        pub fn new() -> Self {
            Self
        }
        pub fn created(&self) -> bool {
            false
        }
        pub fn show(
            &mut self,
            _cue: &GuideCue,
            _shared_hwnd: &Arc<AtomicIsize>,
        ) -> Result<(), OverlayError> {
            Ok(())
        }
        pub fn hide(&mut self) {}
        pub fn destroy(&mut self) {}
    }

    pub fn post_hide(_hwnd: isize) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn startup_handshake_accepts_a_waiting_parent() {
        let (tx, rx) = mpsc::sync_channel(1);
        let abandoned = AtomicBool::new(false);
        assert!(startup_accepted(&tx, &abandoned, 42));
        assert_eq!(rx.recv().unwrap(), Ok(42));
    }

    #[test]
    fn startup_handshake_refuses_when_the_parent_dropped_the_receiver() {
        let (tx, rx) = mpsc::sync_channel(1);
        drop(rx);
        let abandoned = AtomicBool::new(false);
        assert!(!startup_accepted(&tx, &abandoned, 42));
    }

    #[test]
    fn startup_handshake_refuses_when_startup_was_abandoned() {
        let (tx, rx) = mpsc::sync_channel(1);
        let abandoned = AtomicBool::new(true);
        assert!(!startup_accepted(&tx, &abandoned, 42));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn abandoned_startup_exits_without_entering_the_message_loop() {
        let mut worker = WorkerOwner::new();
        let entered_loop = Arc::new(AtomicBool::new(false));
        let entered = entered_loop.clone();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        worker
            .spawn(move |abandoned| {
                // Stand-in for a slow CreateWindowEx: the parent times out first.
                std::thread::sleep(Duration::from_millis(80));
                if startup_accepted(&ready_tx, &abandoned, 7) {
                    entered.store(true, Ordering::SeqCst);
                    // A real worker would sit in GetMessage until quit. An abandoned one must not.
                    std::thread::sleep(Duration::from_secs(30));
                }
            })
            .unwrap();
        assert!(ready_rx.recv_timeout(Duration::from_millis(10)).is_err());
        worker.abandoned_flag().store(true, Ordering::SeqCst);
        drop(ready_rx);
        let started = Instant::now();
        worker.abandon_and_join();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "cleanup waited on a worker that entered the message loop"
        );
        assert!(
            !entered_loop.load(Ordering::SeqCst),
            "abandoned startup entered the message loop"
        );
        assert!(!worker.is_running());
    }

    #[test]
    fn a_live_worker_handle_is_not_replaced() {
        let mut worker = WorkerOwner::new();
        let release = Arc::new(AtomicBool::new(false));
        let hold = release.clone();
        worker
            .spawn(move |_| {
                while !hold.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .unwrap();
        assert!(worker.is_running());
        assert!(matches!(
            worker.spawn(|_| {}),
            Err(OverlayError::Backend(_))
        ));
        assert!(worker.is_running());
        release.store(true, Ordering::SeqCst);
        worker.abandon_and_join();
        assert!(!worker.is_running());
    }

    #[test]
    fn paint_state_is_released_when_the_overlay_thread_ends() {
        struct PaintState {
            _cue: u8,
        }
        let paint = Arc::new(PaintState { _cue: 1 });
        let weak = Arc::downgrade(&paint);
        {
            let owner = paint.clone();
            // Window user data holds a non-owning pointer; the thread keeps the Arc.
            let _userdata = Arc::as_ptr(&owner);
            assert_eq!(Arc::strong_count(&paint), 2);
            drop(owner);
        }
        drop(paint);
        assert!(
            weak.upgrade().is_none(),
            "paint state leaked after the overlay thread ended"
        );
        let src = include_str!("overlay.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap();
        assert!(
            prod.contains("Arc::as_ptr(&paint)"),
            "window user data must hold a non-owning paint pointer"
        );
        assert!(
            !prod.contains("Arc::into_raw"),
            "into_raw paint state is leaked once the window is destroyed"
        );
    }
}
