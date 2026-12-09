//! Where the pointer and the focused window are, in the coordinate space the placement math expects.
//!
//! macOS reports global points with a top-left origin (the same space as `CGDisplayBounds`).
//! Tao's cursor multiplies those points by the primary scale and flips Y with the pixel height,
//! which lands on the wrong screen once a 2x display sits beside a 1x one. `CGEventGetLocation`
//! is already in that point space, on both Apple chips (`CGFloat` is `f64`).
//!
//! Windows reports physical pixels, the same space as `GetMonitorInfo` work areas.
//!
//! Linux has no equivalent that is right on both X11 and Wayland. The window asks Tao for the
//! cursor and, on Wayland, says so instead of trusting the `(0, 0)` Tao returns.

use serde::Serialize;

#[derive(Serialize)]
pub struct ScreenPoint {
    pub x: f64,
    pub y: f64,
    /// True when `x`/`y` are already global points. False when they are physical pixels.
    pub points: bool,
}

pub fn pointer() -> Option<ScreenPoint> {
    platform_pointer()
}

pub fn focus() -> Option<ScreenPoint> {
    platform_focus()
}

#[cfg(target_os = "macos")]
fn platform_pointer() -> Option<ScreenPoint> {
    #[repr(C)]
    struct CgPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CGEventGetLocation(event: *mut std::ffi::c_void) -> CgPoint;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(value: *const std::ffi::c_void);
    }
    unsafe {
        let event = CGEventCreate(std::ptr::null_mut());
        if event.is_null() {
            return None;
        }
        let point = CGEventGetLocation(event);
        CFRelease(event);
        if !point.x.is_finite() || !point.y.is_finite() {
            return None;
        }
        Some(ScreenPoint {
            x: point.x,
            y: point.y,
            points: true,
        })
    }
}

#[cfg(target_os = "macos")]
fn platform_focus() -> Option<ScreenPoint> {
    // The pointer is the active screen. A foreign window's frame is a different conversion
    // (AppKit's bottom-left origin) and a mismatched one would pick the wrong display.
    None
}

#[cfg(windows)]
fn platform_pointer() -> Option<ScreenPoint> {
    let point = cursor_pos()?;
    Some(ScreenPoint {
        x: point.0,
        y: point.1,
        points: false,
    })
}

#[cfg(windows)]
fn platform_focus() -> Option<ScreenPoint> {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        // A minimised window is parked around -32000. That is not a screen.
        if rect.left < -16_000
            || rect.top < -16_000
            || rect.right <= rect.left
            || rect.bottom <= rect.top
        {
            return None;
        }
        Some(ScreenPoint {
            x: (f64::from(rect.left) + f64::from(rect.right)) / 2.0,
            y: (f64::from(rect.top) + f64::from(rect.bottom)) / 2.0,
            points: false,
        })
    }
}

#[cfg(windows)]
fn cursor_pos() -> Option<(f64, f64)> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(point: *mut Point) -> i32;
    }
    unsafe {
        let mut point = Point { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        Some((f64::from(point.x), f64::from(point.y)))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_pointer() -> Option<ScreenPoint> {
    None
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_focus() -> Option<ScreenPoint> {
    None
}
