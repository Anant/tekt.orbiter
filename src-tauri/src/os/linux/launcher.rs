//! Linux `.desktop` catalog. `Exec` is parsed into argv and spawned without a shell.

#[cfg(target_os = "linux")]
use crate::os::launcher::{
    app_info, deadline_passed, find_on_path, parse_desktop_entry, parse_desktop_exec, spawn_argv,
    LAUNCH_TIMEOUT, SCAN_TIMEOUT,
};
use crate::os::launcher::{CatalogLauncher, InstalledApp, LaunchBackend, LaunchError, CATALOG_CAP};
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::time::Instant;

pub type LinuxAppLauncher = CatalogLauncher<LinuxLaunchBackend>;

pub fn linux_app_launcher() -> LinuxAppLauncher {
    CatalogLauncher::new(LinuxLaunchBackend)
}

pub struct LinuxLaunchBackend;

impl LaunchBackend for LinuxLaunchBackend {
    fn catalog(&self) -> Result<Vec<InstalledApp>, LaunchError> {
        #[cfg(target_os = "linux")]
        {
            scan_desktop_files()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(LaunchError::Unsupported(
                "the Linux application catalog is only available on Linux",
            ))
        }
    }

    fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError> {
        #[cfg(target_os = "linux")]
        {
            spawn_desktop(app)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = app;
            Err(LaunchError::Unsupported(
                "Linux application launch is only available on Linux",
            ))
        }
    }
}

#[cfg(target_os = "linux")]
fn scan_desktop_files() -> Result<Vec<InstalledApp>, LaunchError> {
    let start = Instant::now();
    let mut apps = Vec::new();
    for dir in desktop_dirs() {
        walk_desktop_dir(&dir, &mut apps, start)?;
    }
    apps.sort_by(|a, b| {
        a.info
            .name
            .cmp(&b.info.name)
            .then(a.info.id.cmp(&b.info.id))
    });
    Ok(apps)
}

#[cfg(target_os = "linux")]
fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_DIRS") {
        for part in xdg.split(':').filter(|s| !s.is_empty()) {
            dirs.push(PathBuf::from(part).join("applications"));
        }
    }
    dirs
}

#[cfg(target_os = "linux")]
fn walk_desktop_dir(
    dir: &Path,
    apps: &mut Vec<InstalledApp>,
    start: Instant,
) -> Result<(), LaunchError> {
    if deadline_passed(start, SCAN_TIMEOUT) {
        return Err(LaunchError::Timeout);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if apps.len() >= CATALOG_CAP {
            break;
        }
        if deadline_passed(start, SCAN_TIMEOUT) {
            return Err(LaunchError::Timeout);
        }
        let path = entry.path();
        if path.is_dir() {
            walk_desktop_dir(&path, apps, start)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some((name, _exec, _)) = parse_desktop_entry(&text) else {
            continue;
        };
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&name)
            .to_string();
        if apps.iter().any(|a| a.info.id == id) {
            continue;
        }
        apps.push(InstalledApp {
            info: app_info(id, name),
            target: path.to_string_lossy().into_owned(),
        });
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn spawn_desktop(app: &InstalledApp) -> Result<(), LaunchError> {
    let text = std::fs::read_to_string(&app.target)
        .map_err(|e| LaunchError::Backend(format!("could not read {}: {e}", app.target)))?;
    let (_, exec, _) = parse_desktop_entry(&text).ok_or_else(|| {
        LaunchError::Backend(format!("{} is not a launchable desktop entry", app.target))
    })?;
    let argv = parse_desktop_exec(&exec)?;
    let program = resolve_program(&argv[0])?;
    spawn_argv(&program, &argv[1..], LAUNCH_TIMEOUT)
}

#[cfg(target_os = "linux")]
fn resolve_program(program: &str) -> Result<PathBuf, LaunchError> {
    let path = Path::new(program);
    if path.is_absolute() {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        return Err(LaunchError::Backend(format!(
            "{program} is not an executable file"
        )));
    }
    find_on_path(program)
        .ok_or_else(|| LaunchError::Backend(format!("{program} was not found on PATH")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::launcher::AppLauncher;

    #[test]
    fn catalog_lists_without_launching() {
        let launcher = linux_app_launcher();
        match launcher.list() {
            Ok(apps) => {
                assert!(apps.len() <= CATALOG_CAP);
            }
            Err(LaunchError::Unsupported(_)) => {}
            Err(e) => panic!("catalog failed: {e}"),
        }
    }
}
