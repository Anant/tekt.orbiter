//! macOS window switcher. Focusing a running app is `/usr/bin/open -a` with the catalog name.

#[cfg(target_os = "macos")]
use crate::os::launcher::{run_argv, spawn_argv};
#[cfg(target_os = "macos")]
use crate::os::switcher::SWITCH_TIMEOUT;
use crate::os::switcher::{
    display_name_for_app_id, CatalogSwitcher, SwitchBackend, SwitchError, WindowInfo, WINDOW_CAP,
};
#[cfg(target_os = "macos")]
use std::path::Path;

pub type MacWindowSwitcher = CatalogSwitcher<MacSwitchBackend>;

pub fn mac_window_switcher() -> MacWindowSwitcher {
    CatalogSwitcher::new(MacSwitchBackend)
}

pub struct MacSwitchBackend;

impl SwitchBackend for MacSwitchBackend {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        #[cfg(target_os = "macos")]
        {
            list_apps()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(SwitchError::Unsupported(
                "the macOS window switcher is only available on macOS",
            ))
        }
    }

    fn focus_window(&self, window: &WindowInfo) -> Result<(), SwitchError> {
        #[cfg(target_os = "macos")]
        {
            spawn_argv(
                Path::new("/usr/bin/open"),
                &["-a".into(), window.app_name.clone()],
                SWITCH_TIMEOUT,
            )
            .map_err(SwitchError::from)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
            Err(SwitchError::Unsupported(
                "the macOS window switcher is only available on macOS",
            ))
        }
    }
}

#[cfg(target_os = "macos")]
fn list_apps() -> Result<Vec<WindowInfo>, SwitchError> {
    // `lsappinfo list` prints bundle ids without going through a shell. Window titles are not read.
    let lsappinfo = Path::new("/usr/bin/lsappinfo");
    if !lsappinfo.is_file() {
        return Err(SwitchError::Backend("lsappinfo is missing".into()));
    }
    let stdout = run_argv(lsappinfo, &["list"], SWITCH_TIMEOUT).map_err(SwitchError::from)?;
    Ok(parse_lsappinfo(&stdout))
}

pub fn parse_lsappinfo(stdout: &str) -> Vec<WindowInfo> {
    let mut out = Vec::new();
    let mut pid = 0u32;
    let mut name = String::new();
    for line in stdout.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("pid = ") {
            pid = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
        if let Some(rest) = line.strip_prefix("bundleID = ") {
            name = rest.trim_matches('"').to_string();
        }
        if pid != 0 && !name.is_empty() {
            let app_id = name.clone();
            out.push(WindowInfo {
                id: pid as u64,
                app_name: display_name_for_app_id(&app_id),
                app_id,
                pid,
            });
            pid = 0;
            name.clear();
            if out.len() >= WINDOW_CAP {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsappinfo_bundle_ids() {
        let text = "pid = 12\nbundleID = \"com.google.Chrome\"\npid = 15\nbundleID = \"com.tinyspeck.slackmacgap\"\n";
        let windows = parse_lsappinfo(text);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].pid, 12);
        assert_eq!(windows[0].app_id, "com.google.Chrome");
    }
}
