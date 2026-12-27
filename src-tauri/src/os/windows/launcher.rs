//! Windows Start Menu, App Paths and AppsFolder catalog. The AppsFolder is the only one of the three
//! that has the packaged (Store, UWP, MSIX) apps. Launch never goes through `cmd.exe`.

#![cfg(target_os = "windows")]

use super::{packaged, shell};
use crate::os::launcher::{
    deadline_passed, spawn_argv, Catalog, CatalogLauncher, InstalledApp, LaunchBackend,
    LaunchError, SCAN_TIMEOUT,
};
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
        let mut apps = Catalog::default();
        for dir in start_menu_dirs() {
            walk_start_menu(&dir, &mut apps, start)?;
        }
        // Before App Paths, which can name a packaged app's executable inside `WindowsApps`: Windows
        // may refuse to start that directly. Never fatal: a slow or broken shell must not take the
        // rest away, so what follows has a deadline of its own.
        match shell::apps_folder(SCAN_TIMEOUT) {
            Ok((found, whole)) => {
                if !whole {
                    eprintln!("The AppsFolder was too slow; some packaged apps are not listed.");
                }
                packaged::add_shell_apps(&mut apps, found);
            }
            Err(error) => eprintln!("Packaged apps cannot be listed: {error}"),
        }
        let start = Instant::now();
        read_app_paths(HKEY_LOCAL_MACHINE, &mut apps, start)?;
        read_app_paths(HKEY_CURRENT_USER, &mut apps, start)?;
        Ok(apps.finish())
    }

    fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError> {
        if packaged::is_launch_target(&app.target) {
            return shell_open(&app.target);
        }
        let path = Path::new(&app.target);
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && path.is_file()
        {
            return spawn_argv(path, &[]);
        }
        shell_open(&app.target)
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

fn walk_start_menu(dir: &Path, apps: &mut Catalog, start: Instant) -> Result<(), LaunchError> {
    if deadline_passed(start, SCAN_TIMEOUT) {
        return Err(LaunchError::Timeout);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if apps.is_full() {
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
        apps.add(&id, stem, path.to_string_lossy());
    }
    Ok(())
}

fn read_app_paths(root: HKEY, apps: &mut Catalog, start: Instant) -> Result<(), LaunchError> {
    unsafe {
        let mut key = HKEY::default();
        let sub = HSTRING::from(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");
        if RegOpenKeyExW(root, &sub, Some(0), KEY_READ, &mut key) != ERROR_SUCCESS {
            return Ok(());
        }
        let mut index = 0u32;
        loop {
            if apps.is_full() || deadline_passed(start, SCAN_TIMEOUT) {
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
                apps.add(&stem.to_ascii_lowercase(), stem, path);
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

fn shell_open(target: &str) -> Result<(), LaunchError> {
    let file = HSTRING::from(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(LaunchError::Backend(format!(
            "ShellExecuteW refused {target}"
        )));
    }
    Ok(())
}
