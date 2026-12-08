//! Native folder validation. Uses OS path semantics (drive letters, UNC, Unicode) rather than string rules.

use std::path::PathBuf;

pub fn project_folder(folder: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(folder.trim());
    if !path.is_absolute() {
        return Err("Use an absolute folder path for this computer.".into());
    }
    if !path.is_dir() {
        return Err("This folder does not exist on this computer. Edit the project to choose its folder here.".into());
    }
    // dunce strips Windows `\\?\` verbatim prefixes that Explorer and PowerShell handle poorly.
    dunce::canonicalize(&path).map_err(|e| e.to_string())
}

pub fn home_dir() -> Option<PathBuf> {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Where the desktop app stores `orbit.sqlite`.
///
/// The stdio MCP process is not a Tauri app, so it cannot ask `app.path().app_data_dir()`.
/// This has to stay the same folder: identifier `md.tekt.orbit` under the OS data directory,
/// which is what Tauri uses for that identifier. `ORBIT_DATA_DIR` overrides it for tests.
pub fn orbit_database() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("ORBIT_DATA_DIR").filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir).join("orbit.sqlite"));
    }
    let home =
        home_dir().ok_or("Could not find your home folder, so Orbiter cannot find its index.")?;
    let dir = if cfg!(windows) {
        std::env::var_os("APPDATA")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("md.tekt.orbit")
    } else if cfg!(target_os = "macos") {
        home.join("Library")
            .join("Application Support")
            .join("md.tekt.orbit")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"))
            .join("md.tekt.orbit")
    };
    Ok(dir.join("orbit.sqlite"))
}

/// Opens the index the desktop app is using. A missing file is reported: MCP does not create a
/// second, empty database beside the real one.
pub fn open_orbit_database() -> Result<rusqlite::Connection, String> {
    let path = orbit_database()?;
    if !path.is_file() {
        return Err(format!(
            "Orbiter has no index at {}. Open Orbiter once so it can create its data, then try again.",
            path.display()
        ));
    }
    let conn = rusqlite::Connection::open(&path)
        .map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    // The desktop app already sets WAL. Setting it again is what lets this process write while
    // the window holds the other connection.
    conn.execute_batch("PRAGMA journal_mode=WAL;")
        .map_err(|e| e.to_string())?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_and_missing_folders() {
        assert!(project_folder("relative/path").is_err());
        assert!(project_folder("").is_err());
        let missing = std::env::temp_dir().join("orbit-definitely-missing-folder-ø");
        assert!(project_folder(missing.to_str().unwrap()).is_err());
    }

    #[test]
    fn accepts_unicode_and_metacharacter_folders() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Projets ø 日本 $HOME ; & 'q'");
        std::fs::create_dir_all(&dir).unwrap();
        let resolved = project_folder(dir.to_str().unwrap()).unwrap();
        assert!(resolved.is_dir());
        assert!(resolved.to_string_lossy().contains("日本"));
    }
}
