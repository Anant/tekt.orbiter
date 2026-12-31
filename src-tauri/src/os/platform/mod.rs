//! Native Phase 1B adapters. Neither constructing the desktop nor building
//! the capture gate opens a display, installs hooks or starts a portal.
#[cfg(target_os = "linux")]
use super::linux as native;
#[cfg(target_os = "macos")]
use super::macos as native;
#[cfg(target_os = "windows")]
use super::windows as native;

#[cfg(target_os = "linux")]
pub type DriveDesktop<F> = native::drive::LinuxDesktop<F>;
#[cfg(target_os = "macos")]
pub type DriveDesktop<F> = native::drive::MacDesktop<F>;
#[cfg(target_os = "windows")]
pub type DriveDesktop<F> = native::drive::WindowsDesktop<F>;

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn assist_capture(exclusions: super::capture::Exclusions) -> super::capture::AssistCapture {
    native::assist_capture(exclusions)
}

/// Whether Drive can read a window and act in it here, now, or why not. Asked before the user is
/// asked for anything and before a model is sent anything. It takes no permission and prompts for none.
pub fn drive_ready() -> Result<(), &'static str> {
    #[cfg(target_os = "windows")]
    return Ok(());
    #[cfg(target_os = "linux")]
    return native::drive::ready(native::Session::current());
    #[cfg(target_os = "macos")]
    return native::drive::ready();
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    Err("On this computer the Drive preview can only open an app or switch to it. Try “open” or “switch to” and the app's name.")
}

/// Pinned to no window, so it acts nowhere until `Hands::pin`. The stage replaces the effect with
/// its own classification, so what is returned here must never be `Other`.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub fn drive_hands() -> impl crate::assist::drive::stage::Hands + Send {
    let parameters = |command: &freefall_lines::Command| {
        Ok((crate::assist::drive::Effect::Unknown, command.raw.clone()))
    };
    #[cfg(target_os = "macos")]
    return DriveDesktop::new(parameters);
    #[cfg(not(target_os = "macos"))]
    DriveDesktop {
        pid: 0,
        window: 0,
        parameters,
    }
}
#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn drive_hands() -> impl crate::assist::drive::stage::Hands + Send {
    crate::assist::drive::stage::NoHands
}

/// Whether Command does here what Control does elsewhere. Anywhere else it is the desktop's own key.
pub const COMMAND_IS_MAIN: bool = cfg!(target_os = "macos");

/// Whether Guide can look at a window and point at it here. Only Windows has both the capture
/// backend (#225) and the pointer overlay (#236) it needs.
pub const GUIDES: bool = cfg!(target_os = "windows");

/// The window Guide would look at. Reading it takes no picture.
pub fn guide_target() -> Result<Option<super::PermittedCapture>, super::CaptureError> {
    super::windows::front_window()
}

/// Guide's capture gate. Off Windows it exists and refuses to open.
pub fn guide_capture(exclusions: super::capture::Exclusions) -> super::capture::AssistCapture {
    super::windows::assist_capture(exclusions)
}
