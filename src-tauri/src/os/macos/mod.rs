//! macOS adapters for Phase 1A (`AudioIn`, `Hotkey`, `Focus`, `TextInput`, `KillSwitch`) and
//! capability reporting.
//!
//! Backends: CoreAudio AudioQueue (`AudioToolbox`) for 16 kHz mono capture (microphone TCC consent;
//! persistent grants require Apple signing, #162); listen-only `CGEventTap` for global chords with
//! key-up and for the Esc-Esc kill switch (Input Monitoring consent; never swallows keys);
//! Accessibility (`AXUIElement`) + `proc_pidpath` for focus; `CGEventKeyboardSetUnicodeString` +
//! `IsSecureEventInputEnabled` for insertion; ScreenCaptureKit in Phase 1B.

pub mod a11y_tree;
pub mod audio;
pub mod clipboard;
pub mod drive;
pub mod focus;
pub mod hotkey;
pub mod keys;
pub mod kill_switch;
pub mod launcher;
pub mod switcher;
pub mod text_input;

use super::{
    AudioIn, Capabilities, CapabilityStatus as S, Clipboard, Focus, Hotkey, KillSwitch, TextInput,
};

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "macos").then(capabilities)
}

/// macOS has no Guide overlay yet (#237). The stub keeps this module answering on macOS CI.
pub fn guide_overlay() -> Option<Box<dyn super::GuideOverlay>> {
    cfg!(target_os = "macos").then(|| Box::new(super::UnsupportedGuideOverlay) as _)
}

pub fn audio_in() -> Option<Box<dyn AudioIn>> {
    cfg!(target_os = "macos").then(|| Box::new(audio::MacAudioIn::new()) as Box<dyn AudioIn>)
}

pub fn hotkey() -> Option<Box<dyn Hotkey>> {
    cfg!(target_os = "macos").then(|| Box::new(hotkey::MacHotkey::new()) as Box<dyn Hotkey>)
}

pub fn focus() -> Option<Box<dyn Focus>> {
    cfg!(target_os = "macos").then(|| Box::new(focus::MacFocus::new()) as Box<dyn Focus>)
}

pub fn text_input() -> Option<Box<dyn TextInput>> {
    cfg!(target_os = "macos")
        .then(|| Box::new(text_input::MacTextInput::new()) as Box<dyn TextInput>)
}

pub fn clipboard() -> Option<Box<dyn Clipboard>> {
    cfg!(target_os = "macos").then(|| Box::new(clipboard::MacClipboard) as Box<dyn Clipboard>)
}

pub fn kill_switch() -> Option<Box<dyn KillSwitch>> {
    cfg!(target_os = "macos")
        .then(|| Box::new(kill_switch::MacKillSwitch::new()) as Box<dyn KillSwitch>)
}

pub fn app_launcher() -> Option<Box<dyn super::launcher::AppLauncher>> {
    cfg!(target_os = "macos").then(|| Box::new(launcher::mac_app_launcher()) as _)
}

pub fn window_switcher() -> Option<Box<dyn super::switcher::WindowSwitcher>> {
    cfg!(target_os = "macos").then(|| Box::new(switcher::mac_window_switcher()) as _)
}

pub fn ui_tree_reader(
    exclusions: super::capture::Exclusions,
) -> Option<Box<dyn super::a11y_tree::UiTreeReader>> {
    cfg!(target_os = "macos").then(|| a11y_tree::mac_ui_tree_reader(exclusions))
}

pub fn capabilities() -> Capabilities {
    Capabilities {
        os: "macos",
        session: "native",
        audio_in: S::unknown(
            "checked when listening starts (persistent TCC consent requires Apple signing #162)",
            "Core Audio, microphone consent",
            "typed Find",
        ),
        hotkey: S::unknown(
            "checked when a chord is registered",
            "listen-only CGEventTap, Input Monitoring consent",
            "the Orbiter window's own shortcut",
        ),
        hotkey_release: S::unknown(
            "checked when a chord is registered",
            "listen-only CGEventTap, Input Monitoring consent",
            "press once to start listening, again to stop",
        ),
        text_input: S::unknown(
            "checked when dictation inserts",
            "Accessibility (AXUIElement) + CGEvent Unicode",
            "copy to clipboard",
        ),
        focus: S::unknown(
            "checked when dictation starts",
            "Accessibility (AXUIElement) + proc_pidpath",
            "copy to clipboard",
        ),
        kill_switch: S::unknown(
            "checked when the kill switch is armed",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::CapabilityState;

    #[test]
    fn macos_capabilities_report_runtime_checked_phase_1a_and_unsupported_capture() {
        let caps = capabilities();
        assert_eq!(caps.os, "macos");
        assert_eq!(caps.session, "native");
        assert_eq!(caps.audio_in.state, CapabilityState::Unknown);
        assert_eq!(caps.hotkey.state, CapabilityState::Unknown);
        assert_eq!(caps.hotkey_release.state, CapabilityState::Unknown);
        assert_eq!(caps.text_input.state, CapabilityState::Unknown);
        assert_eq!(caps.focus.state, CapabilityState::Unknown);
        assert_eq!(caps.kill_switch.state, CapabilityState::Unknown);
        assert_eq!(caps.capture.state, CapabilityState::Unsupported);
    }
}
