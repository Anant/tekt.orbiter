//! Windows adapters. The capability table is real; rows whose adapter is not built yet say which
//! Win32 mechanism will back it and what to use meanwhile.
//!
//! Built: `AudioIn` over WASAPI shared-mode capture, resampled to 16 kHz mono (`audio`, #214).
//! The hotkey adapter (#215) registers through `tauri-plugin-global-shortcut`. `RegisterHotKey`
//! reports key-down; the plugin's Windows backend polls the key and reports key-up, so
//! hold-to-talk can end on release.
//!
//! Planned: the Esc-Esc kill switch as a `WH_KEYBOARD_LL` hook that forwards every key;
//! `SendInput` with `KEYEVENTF_UNICODE` for insertion, refused into elevated windows (UIPI).
//!
//! Built (#225): Windows Graphics Capture for Phase 1B assist. `capture.rs` holds every decision
//! and is compiled and tested on every OS; `wgc.rs` is the Win32 half and exists only on Windows.
//! Both are reached only through `assist_capture`, whose gate opens nothing until assist is on.

pub mod audio;
pub mod capture;
mod hotkey;
#[cfg(target_os = "windows")]
mod wasapi;
#[cfg(target_os = "windows")]
mod wgc;

pub use hotkey::{plugin_hotkey, PluginHotkey};

use super::capture::{AssistCapture, Exclusions, OpenSource};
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
        // Built, but deliberately not probed: checking WGC here would touch the capture API before
        // the user turned assist on. Phase 1A therefore reports it unknown, never available.
        capture: S::unknown(
            "screen capture is Phase 1B assist; Windows is checked only when you turn assist on",
            "Windows Graphics Capture",
            "none needed in Phase 1A",
        ),
    }
}

/// Windows capture behind the assist gate. Building it asks Windows for nothing; the backend is
/// opened by `AssistCapture::enable_assist` and by nothing else.
pub fn assist_capture(exclusions: Exclusions) -> AssistCapture {
    AssistCapture::new(opener(), exclusions)
}

#[cfg(target_os = "windows")]
fn opener() -> OpenSource {
    Box::new(|| Ok(Box::new(wgc::WgcSource::open()?) as Box<dyn super::capture::CaptureSource>))
}

#[cfg(not(target_os = "windows"))]
fn opener() -> OpenSource {
    Box::new(|| Err(super::CaptureError::Unsupported))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::{Capture, CaptureError, CaptureTarget};

    #[test]
    fn the_capability_report_never_claims_or_probes_capture() {
        let caps = capabilities();
        assert_eq!(caps.capture.state, crate::os::CapabilityState::Unknown);
        assert!(caps.capture.reason.contains("assist"));
    }

    #[test]
    fn windows_capture_is_off_until_assist_and_off_windows_cannot_be_enabled() {
        let ex = Exclusions::default();
        ex.set(Vec::<String>::new());
        let mut cap = assist_capture(ex);
        cap.permit(CaptureTarget::Display(0));
        assert_eq!(
            cap.capture(&CaptureTarget::Display(0)),
            Err(CaptureError::AssistOff)
        );
        if !cfg!(target_os = "windows") {
            assert_eq!(cap.enable_assist(), Err(CaptureError::Unsupported));
            assert!(!cap.assist_enabled());
        }
    }
}
