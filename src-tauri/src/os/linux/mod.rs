//! Linux adapters. Skeleton for #209: the capability table is real, the adapters are not built
//! yet. What is possible differs by session, so the table does too.
//!
//! X11 planned: PipeWire or PulseAudio capture; `XGrabKey` for the chord with release; XRecord,
//! which observes without grabbing, for the Esc-Esc kill switch; XTest for insertion; X11 capture
//! in Phase 1B.
//!
//! Wayland denies global key observation and synthetic input by design. The GlobalShortcuts portal
//! may give the chord, where the compositor implements it; there is no portal for observing Esc, so
//! the kill switch is unsupported there and stop comes from the hotkey or the indicator; insertion
//! falls back to the clipboard; capture is the ScreenCast portal in Phase 1B.

use super::{Capabilities, CapabilityStatus as S};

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

    fn name(self) -> &'static str {
        match self {
            Self::X11 => "x11",
            Self::Wayland => "wayland",
            Self::Unknown => "unknown",
        }
    }
}

pub fn report() -> Option<Capabilities> {
    cfg!(target_os = "linux").then(|| capabilities(Session::from_env(|k| std::env::var(k).ok())))
}

/// Linux has no Guide overlay yet (#228). The stub keeps this module answering on Linux CI.
pub fn guide_overlay() -> Option<Box<dyn super::GuideOverlay>> {
    cfg!(target_os = "linux").then(|| Box::new(super::UnsupportedGuideOverlay) as _)
}

pub fn capabilities(session: Session) -> Capabilities {
    const NOT_YET: &str = "the Linux adapter is not built yet";
    let audio_in = S::unsupported(NOT_YET, "PipeWire / PulseAudio", "typed Find");
    let capture = |backend| {
        S::unsupported(
            "screen capture is Phase 1B",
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
            hotkey: S::unsupported(NOT_YET, "XGrabKey", "the Orbiter window's own shortcut"),
            hotkey_release: S::unsupported(NOT_YET, "XGrabKey KeyRelease", press_twice),
            text_input: S::unsupported(NOT_YET, "XTest", "copy to clipboard"),
            focus: S::unsupported(NOT_YET, "_NET_ACTIVE_WINDOW", "copy to clipboard"),
            kill_switch: S::unsupported(NOT_YET, "XRecord, observing without a grab", stop),
            capture: capture("X11 GetImage / XComposite"),
        },
        Session::Wayland => Capabilities {
            os: "linux",
            session: session.name(),
            audio_in,
            hotkey: S::unknown(
                "depends on the compositor implementing the GlobalShortcuts portal",
                "xdg-desktop-portal GlobalShortcuts",
                "the Orbiter window's own shortcut",
            ),
            hotkey_release: S::unknown(
                "the portal reports release only on some compositors",
                "GlobalShortcuts Deactivated signal",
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
    fn wayland_says_why_the_kill_switch_is_missing() {
        let caps = capabilities(Session::Wayland);
        assert!(caps.kill_switch.reason.contains("observe keys"));
        assert_eq!(caps.text_input.fallback, Some("copy to clipboard"));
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
