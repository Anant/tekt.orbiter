//! Windows Start Menu and App Paths catalog. Launch never goes through `cmd.exe`.

#![cfg(target_os = "windows")]

use crate::os::launcher::{
    app_info, deadline_passed, find_on_path, spawn_argv, CatalogLauncher, InstalledApp,
    LaunchBackend, LaunchError, CATALOG_CAP, LAUNCH_TIMEOUT, SCAN_TIMEOUT,
};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub type WindowsAppLauncher = CatalogLauncher<WindowsLaunchBackend>;

pub fn windows_app_launcher() -> WindowsAppLauncher {
    CatalogLauncher::new(WindowsLaunchBackend)
}

pub struct WindowsLaunchBackend;

impl LaunchBackend for WindowsLaunchBackend {
    fn catalog(&self) -> Result<Vec<InstalledApp>, LaunchError> {
        let start = Instant::now();
        let mut apps = Vec::new();
        for dir in start_menu_dirs() {
            walk_start_menu(&dir, &mut apps, start)?;
        }
        read_app_paths(HKEY_LOCAL_MACHINE, &mut apps, start)?;
        read_app_paths(HKEY_CURRENT_USER, &mut apps, start)?;
        if let Some(notepad) = find_on_path("notepad").or_else(system32_notepad) {
            push_unique(
                &mut apps,
                InstalledApp {
                    info: app_info("notepad", "Notepad"),
                    target: notepad.to_string_lossy().into_owned(),
                },
            );
        }
        apps.sort_by(|a, b| {
            a.info
                .name
                .cmp(&b.info.name)
                .then(a.info.id.cmp(&b.info.id))
        });
        Ok(apps)
    }

    fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError> {
        let path = Path::new(&app.target);
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && path.is_file()
        {
            return spawn_argv(path, &[], LAUNCH_TIMEOUT);
        }
        shell_open(path)
    }
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(program_data) = std::env::var("ProgramData") {
        dirs.push(PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    dirs
}

fn walk_start_menu(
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
            walk_start_menu(&path, apps, start)?;
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !ext.eq_ignore_ascii_case("lnk") && !ext.eq_ignore_ascii_case("exe") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.eq_ignore_ascii_case("uninstall") {
            continue;
        }
        let id = stem.to_ascii_lowercase().replace(' ', "-");
        push_unique(
            apps,
            InstalledApp {
                info: app_info(id, stem),
                target: path.to_string_lossy().into_owned(),
            },
        );
    }
    Ok(())
}

fn read_app_paths(
    root: HKEY,
    apps: &mut Vec<InstalledApp>,
    start: Instant,
) -> Result<(), LaunchError> {
    unsafe {
        let mut key = HKEY::default();
        let sub = HSTRING::from(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");
        if RegOpenKeyExW(root, &sub, Some(0), KEY_READ, &mut key) != ERROR_SUCCESS {
            return Ok(());
        }
        let mut index = 0u32;
        loop {
            if apps.len() >= CATALOG_CAP || deadline_passed(start, SCAN_TIMEOUT) {
                let _ = RegCloseKey(key);
                if deadline_passed(start, SCAN_TIMEOUT) {
                    return Err(LaunchError::Timeout);
                }
                break;
            }
            let mut name = [0u16; 260];
            let mut name_len = name.len() as u32;
            let status = RegEnumKeyExW(
                key,
                index,
                Some(windows::core::PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            );
            if status != ERROR_SUCCESS {
                break;
            }
            index += 1;
            let exe = String::from_utf16_lossy(&name[..name_len as usize]);
            let mut child = HKEY::default();
            let child_name = HSTRING::from(exe.as_str());
            if RegOpenKeyExW(key, &child_name, Some(0), KEY_READ, &mut child) != ERROR_SUCCESS {
                continue;
            }
            if let Some(path) = query_default_string(child) {
                let stem = Path::new(&exe)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&exe);
                push_unique(
                    apps,
                    InstalledApp {
                        info: app_info(stem.to_ascii_lowercase(), display_from_stem(stem)),
                        target: path,
                    },
                );
            }
            let _ = RegCloseKey(child);
        }
        let _ = RegCloseKey(key);
    }
    Ok(())
}

fn query_default_string(key: HKEY) -> Option<String> {
    unsafe {
        let mut ty = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        if RegQueryValueExW(
            key,
            PCWSTR::null(),
            None,
            Some(&mut ty),
            None,
            Some(&mut size),
        ) != ERROR_SUCCESS
            || size < 2
        {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if RegQueryValueExW(
            key,
            PCWSTR::null(),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let wide: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect();
        let path = String::from_utf16_lossy(&wide);
        let trimmed = path.trim().trim_matches('"');
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn display_from_stem(stem: &str) -> String {
    match stem.to_ascii_lowercase().as_str() {
        "chrome" => "Google Chrome".into(),
        "code" => "Visual Studio Code".into(),
        "notepad" => "Notepad".into(),
        "slack" => "Slack".into(),
        other => other.to_string(),
    }
}

fn push_unique(apps: &mut Vec<InstalledApp>, app: InstalledApp) {
    if apps
        .iter()
        .any(|a| a.info.id == app.info.id || a.target == app.target)
    {
        return;
    }
    apps.push(app);
}

fn system32_notepad() -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot")?;
    let path = PathBuf::from(root).join(r"System32\notepad.exe");
    path.is_file().then_some(path)
}

fn shell_open(path: &Path) -> Result<(), LaunchError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(LaunchError::Backend(format!(
            "ShellExecuteW refused {}",
            path.display()
        )));
    }
    Ok(())
}
