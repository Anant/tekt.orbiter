//! Windows adapters. The capability table is real on every target. Rows whose adapter is not
//! built yet say which Win32 mechanism will back it and what to use meanwhile.
//!
//! Built: `AudioIn` over WASAPI shared-mode capture, resampled to 16 kHz mono (`audio`, #214).
//! The hotkey adapter (#215) registers through `tauri-plugin-global-shortcut`. `RegisterHotKey`
//! reports key-down; the plugin's Windows backend polls the key and reports key-up, so
//! hold-to-talk can end on release. The insert-only `TextInput` adapter and the `Focus` reader
//! are built here for #218. The Esc-Esc kill switch is a `WH_KEYBOARD_LL` hook that forwards
//! every key (`kill`). The Guide pointer overlay (#236) is a layered, click-through,
//! never-activating window that Guide mode uses to highlight a permitted target.
//!
//! Insertion is paced `SendInput` with `KEYEVENTF_UNICODE`. It never posts Enter and never
//! touches the clipboard while it types: a Unicode type does not own a clipboard change, so restoring one
//! would erase whatever the user copied while dictation ran. Password and secure fields are
//! refused (UI Automation `IsPassword`, then Win32 `ES_PASSWORD`). Focus is the foreground
//! window, the focused control, and the UI Automation element, rebound at the start of
//! dictation and checked again before every unit. Stop is checked before every unit too. When that
//! target is gone the words go to the clipboard instead (`clipboard`, #377). Started from Orbiter's
//! own window, dictation goes to the window used before it (`foreground`).
//!
//! `quiet` shows, raises and holds Orbiter's own window without activating or resizing it.
//!
//! Built (#225): Windows Graphics Capture for Phase 1B assist. `capture.rs` holds every decision
//! and is compiled and tested on every OS; `wgc.rs` is the Win32 half and exists only on Windows.
//! Both are reached only through `assist_capture`, whose gate opens nothing until assist is on.
//!
//! Packaged apps draw inside windows another process owns. `packaged` says whose such a window is and
//! what belongs to it, for the switcher, the tree reader and Drive's hit test; `shell` is its Win32 half.

#[cfg(target_os = "windows")]
mod a11y_tree;
pub mod audio;
pub mod capture;
#[cfg(target_os = "windows")]
mod clipboard;
#[cfg(target_os = "windows")]
pub mod drive;
#[cfg(all(test, target_os = "windows"))]
mod e2e;
#[cfg(target_os = "windows")]
pub mod foreground;
mod hotkey;
mod identity;
mod insert;
mod kill;
#[cfg(target_os = "windows")]
mod launcher;
#[cfg(target_os = "windows")]
mod native;
mod overlay;
mod packaged;
#[cfg(target_os = "windows")]
pub mod quiet;
#[cfg(target_os = "windows")]
mod shell;
#[cfg(target_os = "windows")]
mod switcher;
mod tree_walk;
#[cfg(target_os = "windows")]
mod wasapi;
#[cfg(target_os = "windows")]
mod wgc;

pub use hotkey::{plugin_hotkey, PluginHotkey};
pub use kill::WindowsKillSwitch;
pub use overlay::guide_overlay;

use super::capture::{AssistCapture, Exclusions, OpenSource};
use super::{Capabilities, CapabilityStatus as S, KillSwitch};

#[cfg(target_os = "windows")]
#[allow(unused_imports)]
pub use native::{WindowsFocus, WindowsTextInput};

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "windows").then(capabilities)
}

pub fn kill_switch() -> Option<Box<dyn KillSwitch>> {
    cfg!(target_os = "windows").then(|| Box::new(WindowsKillSwitch::new()) as Box<dyn KillSwitch>)
}

#[cfg(target_os = "windows")]
pub fn front_app() -> Option<String> {
    native::front_app()
}

#[cfg(target_os = "windows")]
pub fn focus() -> Option<Box<dyn super::Focus>> {
    Some(Box::new(native::WindowsFocus))
}

#[cfg(not(target_os = "windows"))]
pub fn focus() -> Option<Box<dyn super::Focus>> {
    None
}

#[cfg(target_os = "windows")]
pub fn text_input() -> Option<Box<dyn super::TextInput>> {
    Some(Box::new(native::WindowsTextInput::new()))
}

#[cfg(not(target_os = "windows"))]
pub fn text_input() -> Option<Box<dyn super::TextInput>> {
    None
}

#[cfg(target_os = "windows")]
pub fn clipboard() -> Option<Box<dyn super::Clipboard>> {
    Some(Box::new(clipboard::WindowsClipboard))
}

#[cfg(not(target_os = "windows"))]
pub fn clipboard() -> Option<Box<dyn super::Clipboard>> {
    None
}

#[cfg(target_os = "windows")]
pub fn app_launcher() -> Option<Box<dyn super::launcher::AppLauncher>> {
    Some(Box::new(launcher::windows_app_launcher()))
}

#[cfg(not(target_os = "windows"))]
pub fn app_launcher() -> Option<Box<dyn super::launcher::AppLauncher>> {
    None
}

#[cfg(target_os = "windows")]
pub fn window_switcher() -> Option<Box<dyn super::switcher::WindowSwitcher>> {
    Some(Box::new(switcher::windows_window_switcher()))
}

#[cfg(not(target_os = "windows"))]
pub fn window_switcher() -> Option<Box<dyn super::switcher::WindowSwitcher>> {
    None
}

#[cfg(target_os = "windows")]
pub fn ui_tree_reader(exclusions: Exclusions) -> Option<Box<dyn super::a11y_tree::UiTreeReader>> {
    Some(Box::new(a11y_tree::WindowsUiTreeReader::new(exclusions)))
}

#[cfg(not(target_os = "windows"))]
pub fn ui_tree_reader(_: Exclusions) -> Option<Box<dyn super::a11y_tree::UiTreeReader>> {
    None
}

pub fn capabilities() -> Capabilities {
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

/// What the user was looking at before they turned to Orbiter. `None` when no app window is open.
#[cfg(target_os = "windows")]
pub fn front_window() -> Result<Option<super::PermittedCapture>, super::CaptureError> {
    wgc::front_window()
}

#[cfg(not(target_os = "windows"))]
pub fn front_window() -> Result<Option<super::PermittedCapture>, super::CaptureError> {
    Err(super::CaptureError::Unsupported)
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
    use super::super::fake::FakeKillSwitch;
    use super::super::{
        Capture, CaptureError, CaptureTarget, Edge, GuideCue, GuideHighlight, GuideOverlay,
        ObservedKey, OverlayError, PermittedCapture,
    };
    use super::overlay::{
        overlay_ex_style_is_click_through, WindowsGuideOverlay, OVERLAY_EX_STYLE, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    };
    use super::*;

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
            cap.capture(
                &CaptureTarget::Display(0),
                &crate::session::CancelToken::new()
            ),
            Err(CaptureError::AssistOff)
        );
        if !cfg!(target_os = "windows") {
            assert_eq!(cap.enable_assist(), Err(CaptureError::Unsupported));
            assert!(!cap.assist_enabled());
        }
    }

    fn permitted(app: &str) -> PermittedCapture {
        PermittedCapture {
            target: CaptureTarget::Window(7),
            app_id: app.into(),
            origin_x: 10,
            origin_y: 20,
            width: 800,
            height: 600,
        }
    }

    fn cue(app: &str) -> GuideCue {
        GuideCue {
            highlight: GuideHighlight {
                x: 40,
                y: 50,
                width: 80,
                height: 24,
            },
            explanation: "The Save button".into(),
            capture: CaptureTarget::Window(7),
            app_id: app.into(),
        }
    }

    #[test]
    fn overlay_style_is_layered_transparent_and_never_activates() {
        assert!(overlay_ex_style_is_click_through(OVERLAY_EX_STYLE));
        assert_eq!(OVERLAY_EX_STYLE & WS_EX_TRANSPARENT, WS_EX_TRANSPARENT);
        assert_eq!(OVERLAY_EX_STYLE & WS_EX_LAYERED, WS_EX_LAYERED);
        assert_eq!(OVERLAY_EX_STYLE & WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        let overlay = WindowsGuideOverlay::new();
        assert!(overlay.is_click_through());
        assert!(!overlay.native_window_created());
        assert!(!overlay.is_visible());
    }

    #[test]
    fn show_highlights_a_permitted_target_and_stays_click_through() {
        let mut overlay = WindowsGuideOverlay::new();
        overlay
            .show(&cue("code.exe"), &permitted("code.exe"))
            .unwrap();
        assert!(overlay.is_visible());
        assert!(overlay.is_click_through());
        assert_eq!(
            overlay.current_cue().unwrap().explanation,
            "The Save button"
        );
        overlay.hide();
        assert!(!overlay.is_visible());
        assert!(overlay.current_cue().is_none());
        assert!(overlay.is_click_through());
    }

    #[test]
    fn excluded_apps_are_never_highlighted() {
        let mut overlay = WindowsGuideOverlay::new();
        overlay.set_excluded(&["1password.exe".into()]);
        assert_eq!(
            overlay.show(&cue("1password.exe"), &permitted("1password.exe")),
            Err(OverlayError::Excluded("1password.exe".into()))
        );
        assert!(!overlay.is_visible());
        overlay
            .show(&cue("code.exe"), &permitted("code.exe"))
            .unwrap();
        overlay.set_excluded(&["code.exe".into()]);
        assert!(
            !overlay.is_visible(),
            "excluding the highlighted app must hide the overlay"
        );
    }

    #[test]
    fn a_target_not_tied_to_the_permitted_capture_is_refused() {
        let mut overlay = WindowsGuideOverlay::new();
        let mut stray = cue("code.exe");
        stray.capture = CaptureTarget::Display(0);
        assert_eq!(
            overlay.show(&stray, &permitted("code.exe")),
            Err(OverlayError::NotPermitted)
        );
        assert!(!overlay.is_visible());
        assert!(!overlay.native_window_created());
    }

    #[test]
    fn esc_esc_hides_the_overlay_immediately_and_still_forwards_every_key() {
        let mut overlay = WindowsGuideOverlay::new();
        let mut kill = FakeKillSwitch::default();
        overlay.dismiss_on_kill_switch(&mut kill).unwrap();
        overlay
            .show(&cue("code.exe"), &permitted("code.exe"))
            .unwrap();
        assert!(overlay.is_visible());

        kill.key(ObservedKey::Escape, Edge::Pressed, 0);
        kill.key(ObservedKey::Escape, Edge::Released, 40);
        assert!(
            overlay.is_visible(),
            "a single Esc must not dismiss the overlay"
        );

        kill.key(ObservedKey::Escape, Edge::Pressed, 80);
        assert!(
            !overlay.is_visible(),
            "Esc-Esc must hide the overlay in the same turn as the trip"
        );
        kill.key(ObservedKey::Escape, Edge::Released, 120);
        assert_eq!(
            kill.forwarded().len(),
            4,
            "the kill switch swallowed a key while dismissing the overlay"
        );
        assert!(overlay.is_click_through());
    }
}
