//! Linux `.desktop` catalog. `Exec` is parsed into argv and spawned without a shell.

use crate::os::launcher::{
    app_info, deadline_passed, parse_desktop_entry, CatalogLauncher, InstalledApp, LaunchBackend,
    LaunchError, CATALOG_CAP, SCAN_TIMEOUT,
};
#[cfg(target_os = "linux")]
use crate::os::launcher::{find_on_path, parse_desktop_exec, spawn_argv};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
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

fn scan_desktop_files() -> Result<Vec<InstalledApp>, LaunchError> {
    scan_desktop_dirs(&desktop_dirs())
}

fn scan_desktop_dirs(dirs: &[PathBuf]) -> Result<Vec<InstalledApp>, LaunchError> {
    let start = Instant::now();
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        walk_desktop_dir(dir, &mut apps, &mut seen, start)?;
    }
    apps.sort_by(|a, b| {
        a.info
            .name
            .cmp(&b.info.name)
            .then(a.info.id.cmp(&b.info.id))
    });
    Ok(apps)
}

fn desktop_dirs() -> Vec<PathBuf> {
    desktop_dirs_from(|key| std::env::var(key).ok())
}

fn desktop_dirs_from(env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = env("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        dirs.push(PathBuf::from(data_home.trim_end_matches('/')).join("applications"));
    } else if let Some(home) = env("HOME").filter(|value| !value.is_empty()) {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let data_dirs = env("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for dir in data_dirs.split(':') {
        let dir = dir.trim().trim_end_matches('/');
        if !dir.is_empty() {
            dirs.push(PathBuf::from(dir).join("applications"));
        }
    }
    dirs
}

fn walk_desktop_dir(
    dir: &Path,
    apps: &mut Vec<InstalledApp>,
    seen: &mut HashSet<String>,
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
            walk_desktop_dir(&path, apps, seen, start)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        // Record the ID before Hidden/NoDisplay filtering so a user override masks the system copy.
        if !seen.insert(id.clone()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some((name, _exec, _)) = parse_desktop_entry(&text) else {
            continue;
        };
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
    spawn_argv(&program, &argv[1..])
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
            Err(LaunchError::Unsupported(_)) => {
                assert!(!cfg!(target_os = "linux"));
            }
            Err(e) => panic!("catalog failed: {e}"),
        }
    }

    #[test]
    fn xdg_data_home_is_scanned_before_system_dirs() {
        let dirs = desktop_dirs_from(|key| match key {
            "XDG_DATA_HOME" => Some("/custom/data".into()),
            "HOME" => Some("/home/user".into()),
            "XDG_DATA_DIRS" => Some("/opt/share:/usr/share".into()),
            _ => None,
        });
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/custom/data/applications"),
                PathBuf::from("/opt/share/applications"),
                PathBuf::from("/usr/share/applications"),
            ]
        );

        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("custom-home/applications");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("custom-app.desktop"),
            "[Desktop Entry]\nType=Application\nName=Custom App\nExec=custom-app\n",
        )
        .unwrap();
        let apps = scan_desktop_dirs(&[user]).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].info.id, "custom-app");
        assert_eq!(apps[0].info.name, "Custom App");
    }

    #[test]
    fn hidden_user_override_masks_the_system_desktop_file() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user/applications");
        let system = root.path().join("system/applications");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(
            user.join("firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox\nHidden=true\n",
        )
        .unwrap();
        std::fs::write(
            system.join("firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox\n",
        )
        .unwrap();
        std::fs::write(
            system.join("slack.desktop"),
            "[Desktop Entry]\nType=Application\nName=Slack\nExec=slack\n",
        )
        .unwrap();
        let apps = scan_desktop_dirs(&[user, system]).unwrap();
        assert!(apps.iter().all(|a| a.info.id != "firefox"));
        assert!(apps.iter().any(|a| a.info.id == "slack"));
    }

    /// The real launcher and switcher behind one approved step each, with no window reader.
    #[test]
    #[ignore = "requires an isolated Xvfb display, a window manager and xterm"]
    fn x11_opens_and_switches_real_apps_and_leaves_them_running() {
        use crate::assist::drive::{
            inline::tests::approving,
            safety::{PreviewSafety, Safety},
            stage::{NoHands, Stage},
            Drive,
        };
        use crate::assist::{Mode, NamedApp, PlanRequest};
        use crate::os::{a11y_tree, launcher, switcher};
        use std::{sync::Arc, time::Duration};
        let run = |app: &str, may_launch: bool| {
            let safety: Arc<dyn Safety> = Arc::new(PreviewSafety::default());
            let stage = Stage::new(
                NoHands,
                launcher::native().unwrap(),
                switcher::native().unwrap(),
                a11y_tree::native(safety.exclusions().clone()).unwrap(),
                safety,
                may_launch,
            );
            let mut request = PlanRequest::new(app);
            request.mode = Mode::Drive;
            request.open_only = true;
            let mut window = approving();
            let mut drive = Drive::begin(Default::default(), request, stage, &mut window).unwrap();
            let result = drive.run_turn(&NamedApp(app.into()), &mut window);
            (result.is_ok(), drive.report(&result))
        };
        let missing = run("XTerm", false);
        assert!(
            !missing.0 && missing.1.contains("XTerm is not open"),
            "{missing:?}"
        );
        let opened = run("XTerm", true);
        assert!(opened.0, "{opened:?}");
        // Longer than LAUNCH_TIMEOUT: a launched app must outlive the wait for its window.
        std::thread::sleep(launcher::LAUNCH_TIMEOUT + Duration::from_secs(2));
        let windows = switcher::native().unwrap().list().unwrap();
        assert_eq!(windows.len(), 1, "{windows:?}");
        let switched = run("XTerm", false);
        assert!(switched.0, "{switched:?}");
        assert_eq!(switcher::native().unwrap().list().unwrap().len(), 1);
    }
}
