//! Native Phase 1B adapters. Neither constructing the desktop nor building
//! the capture gate opens a display, installs hooks or starts a portal.
#[cfg(target_os = "linux")]
use super::linux as native;
#[cfg(target_os = "windows")]
use super::windows as native;

#[cfg(target_os = "linux")]
pub type DriveDesktop<F> = native::drive::LinuxDesktop<F>;
#[cfg(target_os = "windows")]
pub type DriveDesktop<F> = native::drive::WindowsDesktop<F>;

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn assist_capture(exclusions: super::capture::Exclusions) -> super::capture::AssistCapture {
    native::assist_capture(exclusions)
}

/// Whether Drive reads a window and acts in it here. macOS has the accessibility tree reader (N17)
/// and no input desktop. Linux has both, and Drive's risk rules have only been held against what
/// Windows apps say (#338), so off Windows Drive opens and switches apps and reads nothing.
pub const READS_WINDOWS: bool = cfg!(target_os = "windows");

/// Pinned to no window, so it acts nowhere until `Hands::pin`. The stage replaces the effect with
/// its own classification, so what is returned here must never be `Other`.
#[cfg(target_os = "windows")]
pub fn drive_hands() -> impl crate::assist::drive::stage::Hands + Send {
    DriveDesktop {
        pid: 0,
        window: 0,
        parameters: |command: &freefall_lines::Command| {
            Ok((crate::assist::drive::Effect::Unknown, command.raw.clone()))
        },
    }
}
#[cfg(not(target_os = "windows"))]
pub fn drive_hands() -> impl crate::assist::drive::stage::Hands + Send {
    crate::assist::drive::stage::NoHands
}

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
