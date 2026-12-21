//! macOS focused-window lookup via Accessibility (`AXUIElement`) and `proc_pidpath`.
//! Never reads window titles (`AXTitle`), which may contain message or document text.

use crate::os::{Focus, FocusError, FocusTarget};

/// Extracts a stable application identifier from a macOS executable path (`.app` bundle name if
/// inside an app bundle, otherwise the executable basename).
pub fn app_id_from_path(path: &str) -> String {
    for component in path.split('/') {
        if let Some(bundle) = component.strip_suffix(".app") {
            if !bundle.is_empty() {
                return bundle.to_string();
            }
        }
    }
    path.rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

#[derive(Default)]
pub struct MacFocus;

impl MacFocus {
    pub fn new() -> Self {
        Self
    }
}

impl Focus for MacFocus {
    fn current(&self) -> Result<FocusTarget, FocusError> {
        #[cfg(target_os = "macos")]
        {
            ax::current()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(FocusError::Unknowable)
        }
    }
}

#[cfg(target_os = "macos")]
mod ax {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    type AXUIElementRef = *mut c_void;
    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> i32;
        fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: bool,
        ) -> CFStringRef;
        fn CFRelease(cf: CFTypeRef);
    }

    extern "C" {
        fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
    }

    fn cf_str(s: &str) -> CFStringRef {
        unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                false,
            )
        }
    }

    pub fn current() -> Result<FocusTarget, FocusError> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(FocusError::Unknowable);
        }
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return Err(FocusError::Backend(
                "AXUIElementCreateSystemWide returned null".into(),
            ));
        }

        let attr_app = cf_str("AXFocusedApplication");
        let mut app_val: CFTypeRef = ptr::null();
        let rc = unsafe { AXUIElementCopyAttributeValue(system, attr_app, &mut app_val) };
        unsafe {
            CFRelease(attr_app);
            CFRelease(system as CFTypeRef);
        }
        if rc != 0 || app_val.is_null() {
            return Err(FocusError::NoTarget);
        }

        let mut pid: i32 = 0;
        let pid_rc = unsafe { AXUIElementGetPid(app_val as AXUIElementRef, &mut pid) };

        let attr_win = cf_str("AXFocusedWindow");
        let mut win_val: CFTypeRef = ptr::null();
        let _ = unsafe {
            AXUIElementCopyAttributeValue(app_val as AXUIElementRef, attr_win, &mut win_val)
        };
        let window = win_val as u64;
        unsafe {
            CFRelease(attr_win);
            if !win_val.is_null() {
                CFRelease(win_val);
            }
            CFRelease(app_val);
        }

        if pid_rc != 0 || pid <= 0 {
            return Err(FocusError::NoTarget);
        }

        let mut buf = [0u8; 4096];
        let len = unsafe { proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        let app_id = if len > 0 {
            let path = String::from_utf8_lossy(&buf[..len as usize]);
            app_id_from_path(&path)
        } else {
            format!("pid:{pid}")
        };

        Ok(FocusTarget {
            app_id,
            pid: pid as u32,
            window,
            // Accessibility names the application and window, not a control id we can compare.
            control: 0,
            element: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_app_bundle_or_binary_name_from_proc_pidpath() {
        assert_eq!(
            app_id_from_path("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"),
            "Visual Studio Code"
        );
        assert_eq!(app_id_from_path("/usr/local/bin/nvim"), "nvim");
        assert_eq!(app_id_from_path(""), "unknown");
    }
}
