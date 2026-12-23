//! macOS `/Applications` catalog. Launch is `/usr/bin/open -a` with a catalog name, never a shell.

#[cfg(target_os = "macos")]
use crate::os::launcher::{app_info, deadline_passed, spawn_argv, LAUNCH_TIMEOUT, SCAN_TIMEOUT};
use crate::os::launcher::{CatalogLauncher, InstalledApp, LaunchBackend, LaunchError, CATALOG_CAP};
#[cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::time::Instant;

pub type MacAppLauncher = CatalogLauncher<MacLaunchBackend>;

pub fn mac_app_launcher() -> MacAppLauncher {
    CatalogLauncher::new(MacLaunchBackend)
}

pub struct MacLaunchBackend;

impl LaunchBackend for MacLaunchBackend {
    fn catalog(&self) -> Result<Vec<InstalledApp>, LaunchError> {
        #[cfg(target_os = "macos")]
        {
            scan_applications()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(LaunchError::Unsupported(
                "the macOS application catalog is only available on macOS",
            ))
        }
    }

    fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError> {
        #[cfg(target_os = "macos")]
        {
            spawn_argv(
                Path::new("/usr/bin/open"),
                &["-a".into(), app.info.name.clone()],
                LAUNCH_TIMEOUT,
            )
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = app;
            Err(LaunchError::Unsupported(
                "macOS application launch is only available on macOS",
            ))
        }
    }
}

#[cfg(target_os = "macos")]
fn scan_applications() -> Result<Vec<InstalledApp>, LaunchError> {
    let start = Instant::now();
    let mut apps = Vec::new();
    let mut dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Applications"));
    }
    for dir in dirs {
        walk_apps(&dir, &mut apps, start, 0)?;
    }
    apps.sort_by(|a, b| {
        a.info
            .name
            .cmp(&b.info.name)
            .then(a.info.id.cmp(&b.info.id))
    });
    Ok(apps)
}

#[cfg(target_os = "macos")]
fn walk_apps(
    dir: &Path,
    apps: &mut Vec<InstalledApp>,
    start: Instant,
    depth: u32,
) -> Result<(), LaunchError> {
    if depth > 2 || deadline_passed(start, SCAN_TIMEOUT) {
        if deadline_passed(start, SCAN_TIMEOUT) {
            return Err(LaunchError::Timeout);
        }
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if apps.len() >= CATALOG_CAP {
            break;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.ends_with(".app") {
            let stem = name.trim_end_matches(".app");
            let id = stem.to_ascii_lowercase().replace(' ', "-");
            if apps.iter().any(|a| a.info.id == id) {
                continue;
            }
            apps.push(InstalledApp {
                info: app_info(id, stem),
                target: path.to_string_lossy().into_owned(),
            });
        } else if path.is_dir() {
            walk_apps(&path, apps, start, depth + 1)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::launcher::AppLauncher;

    #[test]
    fn catalog_lists_without_launching() {
        let launcher = mac_app_launcher();
        match launcher.list() {
            Ok(apps) => assert!(apps.len() <= CATALOG_CAP),
            Err(LaunchError::Unsupported(_)) => {}
            Err(e) => panic!("catalog failed: {e}"),
        }
    }
}
