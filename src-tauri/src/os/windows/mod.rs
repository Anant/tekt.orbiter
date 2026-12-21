//! Windows adapters. The capability table is real. The hotkey adapter (#215) registers through
//! `tauri-plugin-global-shortcut`; audio, insertion, focus and the kill switch are not built yet.
//!
//! `RegisterHotKey` reports key-down. The plugin's Windows backend polls the key and reports
//! key-up, so hold-to-talk can end on release. The Esc-Esc kill switch still needs a
//! `WH_KEYBOARD_LL` hook that forwards every key. Capture stays Phase 1B.

mod hotkey;

pub use hotkey::{plugin_hotkey, PluginHotkey};

use super::{Capabilities, CapabilityStatus as S};

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "windows").then(capabilities)
}

pub fn capabilities() -> Capabilities {
    const NOT_YET: &str = "the Windows adapter is not built yet";
    Capabilities {
        os: "windows",
        session: "native",
        audio_in: S::unsupported(NOT_YET, "WASAPI", "typed Find"),
        hotkey: S::unknown(
            "the Windows hotkey registers when Orbiter starts; this report is taken before that",
            "tauri-plugin-global-shortcut (RegisterHotKey)",
            "the Orbiter window's own shortcut",
        ),
        hotkey_release: S::unknown(
            "key-up is reported after RegisterHotKey by polling the key; this report is taken before registration",
            "GetAsyncKeyState after RegisterHotKey",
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
