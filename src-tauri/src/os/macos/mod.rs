//! macOS adapters. Skeleton for #209: the capability table is real, the adapters are not built
//! yet, so every row says which mechanism will back it and what to use meanwhile.
//!
//! Planned: Core Audio (`AVAudioEngine` input node) behind the microphone TCC prompt and a usage
//! string; a Carbon hot key for the chord; a listen-only `CGEventTap` for release and for the
//! Esc-Esc kill switch, which needs Input Monitoring and is never an active tap that could swallow
//! a key; Accessibility for insertion; ScreenCaptureKit in Phase 1B.

use super::{Capabilities, CapabilityStatus as S};

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "macos").then(capabilities)
}

/// macOS has no Guide overlay yet (#237). The stub keeps this module answering on macOS CI.
pub fn guide_overlay() -> Option<Box<dyn super::GuideOverlay>> {
    cfg!(target_os = "macos").then(|| Box::new(super::UnsupportedGuideOverlay) as _)
}

pub fn capabilities() -> Capabilities {
    const NOT_YET: &str = "the macOS adapter is not built yet";
    Capabilities {
        os: "macos",
        session: "native",
        audio_in: S::unsupported(NOT_YET, "Core Audio, microphone consent", "typed Find"),
        hotkey: S::unsupported(
            NOT_YET,
            "Carbon RegisterEventHotKey",
            "the Orbiter window's own shortcut",
        ),
        hotkey_release: S::unsupported(
            NOT_YET,
            "listen-only CGEventTap, Input Monitoring consent",
            "press once to start listening, again to stop",
        ),
        text_input: S::unsupported(NOT_YET, "Accessibility (AXUIElement)", "copy to clipboard"),
        focus: S::unsupported(
            NOT_YET,
            "NSWorkspace frontmostApplication",
            "copy to clipboard",
        ),
        kill_switch: S::unsupported(
            NOT_YET,
            "listen-only CGEventTap, Input Monitoring consent",
            "the stop hotkey or the indicator",
        ),
        capture: S::unsupported(
            "screen capture is Phase 1B",
            "ScreenCaptureKit, screen-recording consent",
            "none needed in Phase 1A",
        ),
    }
}
