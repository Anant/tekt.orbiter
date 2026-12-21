//! Windows adapters. The capability table is real; rows whose adapter is not built yet say which
//! Win32 mechanism will back it and what to use meanwhile.
//!
//! Built: `AudioIn` over WASAPI shared-mode capture, resampled to 16 kHz mono (`audio`, #214).
//!
//! Planned: `RegisterHotKey` for the chord
//! (key-down only) or a `WH_KEYBOARD_LL` hook when release is needed; the same hook, returning
//! `CallNextHookEx` for every key, for the Esc-Esc kill switch; `SendInput` with
//! `KEYEVENTF_UNICODE` for insertion, refused into elevated windows (UIPI); Windows Graphics
//! Capture in Phase 1B.

pub mod audio;
#[cfg(target_os = "windows")]
mod wasapi;

use super::{Capabilities, CapabilityStatus as S};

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
        text_input: S::unsupported(
            NOT_YET,
            "SendInput (KEYEVENTF_UNICODE)",
            "copy to clipboard",
        ),
        focus: S::unsupported(NOT_YET, "GetForegroundWindow", "copy to clipboard"),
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
