//! What is in front, for the edge handle: which browser, if it is one, and whether it fills the screen.
//! Never a window title, which can be the name of a chat.

use crate::browsers;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Front {
    /// The name Orbiter Link reports for this browser. None for any other app.
    pub browser: Option<&'static str>,
    pub fullscreen: bool,
}

/// None where the desktop does not say, which is every Wayland one.
pub fn now() -> Option<Front> {
    platform()
}

#[cfg(windows)]
fn platform() -> Option<Front> {
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    let state = unsafe { SHQueryUserNotificationState() }.ok();
    Some(Front {
        browser: crate::os::windows::front_app().and_then(|exe| browsers::of_app(&exe)),
        fullscreen: state.is_some_and(|state| {
            [
                QUNS_BUSY,
                QUNS_PRESENTATION_MODE,
                QUNS_RUNNING_D3D_FULL_SCREEN,
            ]
            .contains(&state)
        }),
    })
}

#[cfg(target_os = "linux")]
fn platform() -> Option<Front> {
    // XWayland answers for its own windows only, so on Wayland its answer is not the desktop's.
    if crate::dock::wayland() {
        return None;
    }
    // Nothing in front is an answer: the browser that was may have crashed.
    let Some((class, fullscreen)) = crate::os::linux::front_app() else {
        return Some(Front::default());
    };
    Some(Front {
        browser: browsers::of_app(&class),
        fullscreen,
    })
}

/// NSWorkspace says which app is in front without the Accessibility permission. A full-screen app has
/// a space of its own, which the handle is not on.
#[cfg(target_os = "macos")]
fn platform() -> Option<Front> {
    use std::ffi::{c_char, c_void};
    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
        fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
    }
    let pid = unsafe {
        let object: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let number: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let pool = objc_autoreleasePoolPush();
        // A message to nil answers nil, and then 0.
        let workspace = object(
            objc_getClass(c"NSWorkspace".as_ptr()),
            sel_registerName(c"sharedWorkspace".as_ptr()),
        );
        let app = object(
            workspace,
            sel_registerName(c"frontmostApplication".as_ptr()),
        );
        let pid = number(app, sel_registerName(c"processIdentifier".as_ptr()));
        objc_autoreleasePoolPop(pool);
        pid
    };
    if pid <= 0 {
        return None;
    }
    let mut path = [0u8; 4096];
    let len = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = String::from_utf8_lossy(&path[..usize::try_from(len).ok()?]);
    Some(Front {
        browser: browsers::of_app(&crate::os::macos::focus::app_id_from_path(&path)),
        fullscreen: false,
    })
}
