//! Linux adapters for Phase 1A (`AudioIn`, `Hotkey`, `Focus`, `TextInput`, `KillSwitch`) and
//! session-aware capability reporting.
//!
//! X11: PipeWire / PulseAudio capture (`libpulse-simple.so.0` loaded dynamically); `XGrabKey` via
//! `x11rb` for global chords with key-up; `_NET_ACTIVE_WINDOW` + `WM_CLASS` for focus; XTest for
//! insertion; XRecord (passive, never grabs) for the Esc-Esc kill switch; X11 capture in Phase 1B.
//!
//! Wayland denies global key observation, reliable global key release, and synthetic text input by
//! design. All of those are reported as unavailable in `Capabilities` and return explicit
//! `Unsupported` / `Unknowable` errors rather than failing silently.

#[cfg(target_os = "linux")]
mod atspi;
#[cfg(target_os = "linux")]
pub mod drive;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
pub fn assist_capture(exclusions: super::capture::Exclusions) -> super::capture::AssistCapture {
    super::capture::AssistCapture::new(Box::new(|| x11::open(Session::current())), exclusions)
}

/// The class of the app in front, and whether it is full screen. X11 only.
#[cfg(target_os = "linux")]
pub fn front_app() -> Option<(String, bool)> {
    (Session::current() == Session::X11)
        .then(focus::x11_focus::front)
        .flatten()
}

pub mod a11y_tree;
pub mod audio;
pub mod clipboard;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    X11,
    Wayland,
    Unknown,
}

impl Session {
    /// The same order `linux_session` in `main.rs` uses for the window, so the two never disagree
    /// about one machine: any sign of Wayland wins, because XWayland also sets `DISPLAY`.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Self {
        let kind = var("XDG_SESSION_TYPE").unwrap_or_default().to_lowercase();
        if kind == "wayland" || var("WAYLAND_DISPLAY").is_some() {
            Self::Wayland
        } else if kind == "x11" || var("DISPLAY").is_some() {
            Self::X11
        } else {
            Self::Unknown
        }
    }

    pub fn current() -> Self {
        Self::from_env(|k| std::env::var(k).ok())
    }

    fn name(self) -> &'static str {
        match self {
            Self::X11 => "x11",
            Self::Wayland => "wayland",
            Self::Unknown => "unknown",
        }
    }
}

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "linux").then(|| {
        let session = Session::current();
        let mut caps = capabilities(session);
        if session == Session::X11 && std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            caps.capture = S::missing("no X11 display", "X11", "turn off assist");
        }
        caps
    })
}

pub fn audio_in() -> Option<Box<dyn AudioIn>> {
    cfg!(target_os = "linux").then(|| Box::new(audio::LinuxAudioIn::new()) as Box<dyn AudioIn>)
}

pub fn hotkey(session: Session) -> Option<Box<dyn Hotkey>> {
    cfg!(target_os = "linux")
        .then(|| Box::new(hotkey::LinuxHotkey::new(session)) as Box<dyn Hotkey>)
}

pub fn focus(session: Session) -> Option<Box<dyn Focus>> {
    cfg!(target_os = "linux").then(|| Box::new(focus::LinuxFocus::new(session)) as Box<dyn Focus>)
}

pub fn text_input(session: Session) -> Option<Box<dyn TextInput>> {
    cfg!(target_os = "linux")
        .then(|| Box::new(text_input::LinuxTextInput::new(session)) as Box<dyn TextInput>)
}

/// X11 only. A Wayland compositor drops a copy from a window without focus and does not say so.
pub fn clipboard(session: Session) -> Option<Box<dyn Clipboard>> {
    (cfg!(target_os = "linux") && session == Session::X11)
        .then(|| Box::new(clipboard::LinuxClipboard) as Box<dyn Clipboard>)
}

pub fn kill_switch(session: Session) -> Option<Box<dyn KillSwitch>> {
    cfg!(target_os = "linux")
        .then(|| Box::new(kill_switch::LinuxKillSwitch::new(session)) as Box<dyn KillSwitch>)
}

pub fn app_launcher() -> Option<Box<dyn super::launcher::AppLauncher>> {
    cfg!(target_os = "linux").then(|| Box::new(launcher::linux_app_launcher()) as _)
}

pub fn window_switcher() -> Option<Box<dyn super::switcher::WindowSwitcher>> {
    cfg!(target_os = "linux")
        .then(|| Box::new(switcher::linux_window_switcher(Session::current())) as _)
}

pub fn ui_tree_reader(
    exclusions: super::capture::Exclusions,
) -> Option<Box<dyn super::a11y_tree::UiTreeReader>> {
    cfg!(target_os = "linux").then(|| a11y_tree::linux_ui_tree_reader(exclusions))
}

/// Linux has no Guide overlay yet (#228). The stub keeps this module answering on Linux CI.
pub fn guide_overlay() -> Option<Box<dyn super::GuideOverlay>> {
    cfg!(target_os = "linux").then(|| Box::new(super::UnsupportedGuideOverlay) as _)
}

pub fn capabilities(session: Session) -> Capabilities {
    let audio_in = S::unknown(
        "checked when listening starts",
        "PipeWire / PulseAudio",
        "typed Find",
    );
    let capture = |backend| {
        S::unsupported(
            "no trusted screen ownership or input observer without native X11",
            backend,
            "none needed in Phase 1A",
        )
    };
    let press_twice = "press once to start listening, again to stop";
    let stop = "the stop hotkey or the indicator";
    match session {
        Session::X11 => Capabilities {
            os: "linux",
            session: session.name(),
            audio_in,
            hotkey: S::unknown(
                "checked when a chord is registered",
                "XGrabKey",
                "the Orbiter window's own shortcut",
            ),
            hotkey_release: S::unknown(
                "checked when a chord is registered",
                "XGrabKey KeyRelease",
                press_twice,
            ),
            text_input: S::unknown(
                "checked when dictation inserts",
                "XTest",
                "copy to clipboard",
            ),
            focus: S::unknown(
                "checked when dictation starts",
                "_NET_ACTIVE_WINDOW",
                "copy to clipboard",
            ),
            kill_switch: S::unknown(
                "checked when the kill switch is armed",
                "XRecord, observing without a grab",
                stop,
            ),
            capture: S::unknown(
                "checked only when assist is enabled",
                "X11 GetImage / XComposite",
                "turn off assist",
            ),
        },
        Session::Wayland => Capabilities {
            os: "linux",
            session: session.name(),
            audio_in,
            hotkey: S::unsupported(
                "Wayland does not allow global key grabs without a compositor portal",
                "xdg-desktop-portal GlobalShortcuts",
                "the Orbiter window's own shortcut",
            ),
            hotkey_release: S::unsupported(
                "Wayland does not reliably report global key release",
                "none",
                press_twice,
            ),
            text_input: S::unsupported(
                "Wayland gives no permitted path to type into another application",
                "none",
                "copy to clipboard",
            ),
            focus: S::unsupported(
                "Wayland does not say which application has focus",
                "none",
                "copy to clipboard",
            ),
            kill_switch: S::unsupported(
                "Wayland does not let an application observe keys sent to another",
                "none",
                stop,
            ),
            capture: capture("xdg-desktop-portal ScreenCast"),
        },
        Session::Unknown => {
            let unknown = |fallback| {
                S::unknown(
                    "the display session could not be identified",
                    "none",
                    fallback,
                )
            };
            Capabilities {
                os: "linux",
                session: session.name(),
                audio_in,
                hotkey: unknown("the Orbiter window's own shortcut"),
                hotkey_release: unknown(press_twice),
                text_input: unknown("copy to clipboard"),
                focus: unknown("copy to clipboard"),
                kill_switch: unknown(stop),
                capture: capture("none"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::CapabilityState;

    #[test]
    fn session_comes_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(
            Session::from_env(env(&[("XDG_SESSION_TYPE", "Wayland")])),
            Session::Wayland
        );
        assert_eq!(
            Session::from_env(env(&[
                ("XDG_SESSION_TYPE", "x11"),
                ("WAYLAND_DISPLAY", "w")
            ])),
            Session::Wayland
        );
        assert_eq!(
            Session::from_env(env(&[("XDG_SESSION_TYPE", "x11")])),
            Session::X11
        );
        assert_eq!(
            Session::from_env(env(&[("WAYLAND_DISPLAY", "wayland-0")])),
            Session::Wayland
        );
        assert_eq!(Session::from_env(env(&[("DISPLAY", ":0")])), Session::X11);
        assert_eq!(Session::from_env(env(&[])), Session::Unknown);
    }

    #[test]
    fn wayland_reports_unreliable_capabilities_as_unsupported() {
        let caps = capabilities(Session::Wayland);
        assert_eq!(caps.hotkey_release.state, CapabilityState::Unsupported);
        assert_eq!(caps.text_input.state, CapabilityState::Unsupported);
        assert_eq!(caps.focus.state, CapabilityState::Unsupported);
        assert_eq!(caps.kill_switch.state, CapabilityState::Unsupported);
        assert!(caps.kill_switch.reason.contains("observe keys"));
        assert_eq!(caps.text_input.fallback, Some("copy to clipboard"));
        assert_eq!(caps.audio_in.state, CapabilityState::Unknown);
    }

    #[test]
    fn x11_reports_runtime_checked_capabilities_including_lazy_capture() {
        let caps = capabilities(Session::X11);
        assert_eq!(caps.audio_in.state, CapabilityState::Unknown);
        assert_eq!(caps.hotkey.state, CapabilityState::Unknown);
        assert_eq!(caps.hotkey_release.state, CapabilityState::Unknown);
        assert_eq!(caps.text_input.state, CapabilityState::Unknown);
        assert_eq!(caps.focus.state, CapabilityState::Unknown);
        assert_eq!(caps.kill_switch.state, CapabilityState::Unknown);
        assert_eq!(caps.capture.state, CapabilityState::Unknown);
        for session in [Session::Wayland, Session::Unknown] {
            assert_eq!(
                capabilities(session).capture.state,
                CapabilityState::Unsupported
            );
        }
    }

    #[test]
    fn linux_guide_overlay_is_unsupported_until_its_own_issue() {
        let Some(mut overlay) = guide_overlay() else {
            return;
        };
        let permitted = crate::os::PermittedCapture {
            target: crate::os::CaptureTarget::Window(1),
            app_id: "code".into(),
            origin_x: 0,
            origin_y: 0,
            width: 100,
            height: 100,
        };
        let cue = crate::os::GuideCue {
            highlight: crate::os::GuideHighlight {
                x: 10,
                y: 10,
                width: 8,
                height: 8,
            },
            explanation: "here".into(),
            capture: crate::os::CaptureTarget::Window(1),
            app_id: "code".into(),
        };
        assert_eq!(
            overlay.show(&cue, &permitted),
            Err(crate::os::OverlayError::Unsupported)
        );
        assert!(!overlay.native_window_created());
        assert!(overlay.is_click_through());
    }
}
