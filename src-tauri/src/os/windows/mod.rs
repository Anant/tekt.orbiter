//! Windows adapters. The capability table is real on every target. Rows whose adapter is not
//! built yet say which Win32 mechanism will back it and what to use meanwhile.
//!
//! Built: `AudioIn` over WASAPI shared-mode capture, resampled to 16 kHz mono (`audio`, #214).
//! The insert-only `TextInput` adapter and the `Focus` reader are built here for #218.
//!
//! Insertion is paced `SendInput` with `KEYEVENTF_UNICODE`. It never posts Enter and never
//! touches the clipboard: a Unicode type does not own a clipboard change, so restoring one
//! would erase whatever the user copied while dictation ran. Password and secure fields are
//! refused (UI Automation `IsPassword`, then Win32 `ES_PASSWORD`). Focus is the foreground
//! window, the focused control, and the UI Automation element, rebound at the start of
//! dictation and checked again before every unit. Stop is checked before every unit too.
//!
//! Planned: `RegisterHotKey` for the chord (key-down only) or a `WH_KEYBOARD_LL` hook when
//! release is needed; the same hook, returning `CallNextHookEx` for every key, for the Esc-Esc
//! kill switch; Windows Graphics Capture in Phase 1B.

pub mod audio;
mod identity;
mod insert;
#[cfg(target_os = "windows")]
mod native;
#[cfg(target_os = "windows")]
mod wasapi;

use super::{Capabilities, CapabilityStatus as S};

#[cfg(target_os = "windows")]
#[allow(unused_imports)]
pub use native::{WindowsFocus, WindowsTextInput};

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "windows").then(capabilities)
}

pub fn capabilities() -> Capabilities {
    const NOT_YET: &str = "the Windows adapter is not built yet";
    Capabilities {
        os: "windows",
        session: "native",
        audio_in: audio::status_unprobed(),
        hotkey: S::unsupported(
            NOT_YET,
            "RegisterHotKey",
            "the Orbiter window's own shortcut",
        ),
        hotkey_release: S::unsupported(
            NOT_YET,
            "WH_KEYBOARD_LL",
            "press once to start listening, again to stop",
        ),
        text_input: S::unknown(
            "the Windows insert adapter is built; this machine has not been probed",
            "SendInput (KEYEVENTF_UNICODE)",
            "copy to clipboard",
        ),
        focus: S::unknown(
            "the Windows focus reader is built; this machine has not been probed",
            "GetForegroundWindow",
            "copy to clipboard",
        ),
        kill_switch: S::unsupported(
            NOT_YET,
            "WH_KEYBOARD_LL, forwarding every key",
            "the stop hotkey or the indicator",
        ),
        capture: S::unsupported(
            "screen capture is Phase 1B",
            "Windows Graphics Capture",
            "none needed in Phase 1A",
        ),
    }
}
