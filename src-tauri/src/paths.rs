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
    Ok(os_data_dir()?.join("orbit.sqlite"))
}

/// `md.tekt.orbit` under the OS data directory, ignoring `ORBIT_DATA_DIR`.
pub fn os_data_dir() -> Result<PathBuf, String> {
    let home =
        home_dir().ok_or("Could not find your home folder, so Orbiter cannot find its index.")?;
    Ok(if cfg!(windows) {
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
    })
}

/// The E2E harness writes this file into the folder it created for one run.
pub const E2E_MARKER: &str = "orbiter-e2e-workspace";
/// What an E2E launch writes back into that folder once both services listen.
pub const E2E_READY: &str = "orbiter-e2e-ready.json";

/// The folder an `ORBITER_E2E_PAIR=1` launch keeps its data in, or `None` for an ordinary launch.
///
/// That flag opens pairing with nobody at Preferences to approve it, so it must never meet a real
/// workspace: whatever asks `/pair` first gets the token. It is refused unless `ORBIT_DATA_DIR`
/// names a folder the harness created, carrying [`E2E_MARKER`], and none of `live`.
pub fn e2e_workspace(
    pair: Option<&str>,
    dir: Option<&std::ffi::OsStr>,
    live: &[PathBuf],
) -> Result<Option<PathBuf>, String> {
    if pair != Some("1") {
        return Ok(None);
    }
    let named = live
        .iter()
        .map(|dir| dir.display().to_string())
        .collect::<Vec<_>>()
        .join(" or ");
    let Some(dir) = dir.filter(|dir| !dir.is_empty()).map(PathBuf::from) else {
        return Err(format!(
            "ORBITER_E2E_PAIR=1 opens pairing without approval, so it needs ORBIT_DATA_DIR set to a \
                throwaway folder the E2E harness created. Refusing to open the live workspace at {named}."
        ));
    };
    let real = |path: &std::path::Path| dunce::canonicalize(path).unwrap_or(path.to_path_buf());
    let throwaway = real(&dir);
    if let Some(hit) = live.iter().find(|live| {
        let live = real(live);
        throwaway.starts_with(&live) || live.starts_with(&throwaway)
    }) {
        return Err(format!(
            "ORBITER_E2E_PAIR=1 with ORBIT_DATA_DIR={} would pair against the live workspace at {}. \
                Refusing to start.",
            dir.display(),
            hit.display()
        ));
    }
    if !throwaway.join(E2E_MARKER).is_file() {
        return Err(format!(
            "ORBITER_E2E_PAIR=1 with ORBIT_DATA_DIR={} has no {E2E_MARKER} file, so it is not a \
                workspace the E2E harness created. Refusing to pair against it.",
            dir.display()
        ));
    }
    Ok(Some(throwaway))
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

    fn throwaway() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(E2E_MARKER), "").unwrap();
        dir
    }

    #[test]
    fn an_ordinary_launch_ignores_the_e2e_guard() {
        let live = [PathBuf::from("/nowhere/md.tekt.orbit")];
        assert_eq!(e2e_workspace(None, None, &live), Ok(None));
        assert_eq!(e2e_workspace(Some("0"), None, &live), Ok(None));
    }

    #[test]
    fn e2e_pairing_without_a_throwaway_folder_names_the_live_workspace() {
        let live = tempfile::tempdir().unwrap();
        let live = [live.path().join("md.tekt.orbit")];
        for dir in [None, Some(std::ffi::OsStr::new(""))] {
            let error = e2e_workspace(Some("1"), dir, &live).unwrap_err();
            assert!(error.contains(&live[0].display().to_string()), "{error}");
            assert!(!error.contains("  "), "{error}");
        }
    }

    #[test]
    fn e2e_pairing_refuses_the_live_workspace_even_with_a_marker() {
        let live = throwaway();
        let inside = live.path().join("nested");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join(E2E_MARKER), "").unwrap();
        let lives = [live.path().to_path_buf()];
        for dir in [live.path(), inside.as_path()] {
            let error = e2e_workspace(Some("1"), Some(dir.as_os_str()), &lives).unwrap_err();
            assert!(
                error.contains(&live.path().display().to_string()),
                "{error}"
            );
        }
    }

    #[test]
    fn e2e_pairing_refuses_a_folder_the_harness_did_not_mark() {
        let dir = tempfile::tempdir().unwrap();
        let live = [PathBuf::from("/nowhere/md.tekt.orbit")];
        let error = e2e_workspace(Some("1"), Some(dir.path().as_os_str()), &live).unwrap_err();
        assert!(error.contains(&dir.path().display().to_string()), "{error}");
        assert!(error.contains(E2E_MARKER), "{error}");
    }

    #[test]
    fn e2e_pairing_accepts_the_harness_folder() {
        let dir = throwaway();
        let live = [PathBuf::from("/nowhere/md.tekt.orbit")];
        let chosen = e2e_workspace(Some("1"), Some(dir.path().as_os_str()), &live).unwrap();
        assert_eq!(chosen, Some(dunce::canonicalize(dir.path()).unwrap()));
    }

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
