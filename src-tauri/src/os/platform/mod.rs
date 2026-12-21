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
