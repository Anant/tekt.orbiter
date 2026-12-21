//! Windows adapters. The Esc-Esc kill switch is a `WH_KEYBOARD_LL` hook that forwards every key.
//! Other adapters are still skeletons: WASAPI capture, `RegisterHotKey`, `SendInput`, Windows
//! Graphics Capture in Phase 1B.

mod kill;

use super::{Capabilities, CapabilityStatus as S, KillSwitch};

pub use kill::WindowsKillSwitch;

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "windows").then(capabilities)
}

pub fn kill_switch() -> Option<Box<dyn KillSwitch>> {
    cfg!(target_os = "windows").then(|| Box::new(WindowsKillSwitch::new()) as Box<dyn KillSwitch>)
}

pub fn capabilities() -> Capabilities {
    const NOT_YET: &str = "the Windows adapter is not built yet";
    Capabilities {
        os: "windows",
        session: "native",
        audio_in: S::unsupported(NOT_YET, "WASAPI", "typed Find"),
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
        kill_switch: if cfg!(target_os = "windows") {
            S::unknown(
                "checked when Orbiter starts and arms the Esc-Esc hook",
                "WH_KEYBOARD_LL, forwarding every key",
                "the stop hotkey or the indicator",
            )
        } else {
            S::unsupported(
                "the Windows kill switch is only armed on Windows",
                "WH_KEYBOARD_LL, forwarding every key",
                "the stop hotkey or the indicator",
            )
        },
        capture: S::unsupported(
            "screen capture is Phase 1B",
            "Windows Graphics Capture",
            "none needed in Phase 1A",
        ),
    }
}
