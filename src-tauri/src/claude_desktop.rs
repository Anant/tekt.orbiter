//! Writes the Orbiter entry into Claude Desktop's MCP config, after copying the file aside.
//!
//! The entry is a command and an argument. The pairing token stays in Orbiter's database: putting
//! it in this file would copy a credential into a config the user may sync or paste into a chat.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub struct Report {
    pub path: PathBuf,
    pub backup: Option<PathBuf>,
    pub command: PathBuf,
}

pub fn default_config_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("ORBIT_CLAUDE_CONFIG").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = crate::paths::home_dir().ok_or(
        "Could not find your home folder, so Orbiter cannot find Claude Desktop's config.",
    )?;
    let path = if cfg!(target_os = "macos") {
        home.join("Library")
            .join("Application Support")
            .join("Claude")
            .join("claude_desktop_config.json")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Claude")
            .join("claude_desktop_config.json")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("Claude")
            .join("claude_desktop_config.json")
    };
    Ok(path)
}

pub fn install(config: &Path, command: &Path) -> Result<Report, String> {
    if command.as_os_str().is_empty() {
        return Err(
            "Orbiter could not find its own program, so Claude Desktop was not changed.".into(),
        );
    }
    let command_text = command.to_string_lossy().to_string();
    if command_text.contains('\n') {
        return Err(
            "Orbiter's program path contains a newline, so Claude Desktop was not changed.".into(),
        );
    }
    let existing = if config.exists() {
        let raw = fs::read_to_string(config).map_err(|e| {
            format!(
                "Could not read {}: {e}. Claude Desktop was not changed.",
                config.display()
            )
        })?;
        Some(raw)
    } else {
        None
    };
    let mut root: Value = match &existing {
        Some(raw) if raw.trim().is_empty() => json!({}),
        Some(raw) => serde_json::from_str(raw).map_err(|e| {
            format!(
                "Could not read {} as JSON ({e}). Claude Desktop was not changed, and no backup was needed.",
                config.display()
            )
        })?,
        None => json!({}),
    };
    let Some(object) = root.as_object_mut() else {
        return Err(format!(
            "{} is not a JSON object, so Orbiter left it alone.",
            config.display()
        ));
    };
    let servers = object.entry("mcpServers".to_string()).or_insert(json!({}));
    if !servers.is_object() {
        return Err(format!(
            "mcpServers in {} is not a JSON object, so Orbiter left the file alone.",
            config.display()
        ));
    }
    let entry = servers
        .as_object_mut()
        .expect("mcpServers object")
        .entry("Orbiter".to_string())
        .or_insert(json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    let entry = entry.as_object_mut().expect("orbiter entry");
    entry.insert("command".to_string(), Value::String(command_text));
    entry.insert("args".to_string(), json!(["mcp"]));
    // The pairing token must not live in this file. Drop a token left by an earlier draft,
    // and any env var whose name says it is one, while leaving the rest of the entry alone.
    entry.remove("token");
    if let Some(map) = entry.get_mut("env").and_then(|value| value.as_object_mut()) {
        map.retain(|key, _| {
            let key = key.to_ascii_lowercase();
            !key.contains("token")
                && !key.contains("secret")
                && !key.contains("password")
                && key != "authorization"
        });
    }
    if entry
        .get("env")
        .and_then(|value| value.as_object())
        .is_some_and(|map| map.is_empty())
    {
        entry.remove("env");
    }

    let backup = if existing.is_some() {
        Some(backup_file(config)?)
    } else {
        None
    };
    if let Some(parent) = config.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }
    }
    let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n";
    if let Err(error) = replace_file(config, text.as_bytes()) {
        let saved = match &backup {
            Some(backup) => format!(" The previous file is still at {}.", backup.display()),
            None => String::new(),
        };
        return Err(format!(
            "Could not write {}.{saved} {error}",
            config.display()
        ));
    }
    Ok(Report {
        path: config.to_path_buf(),
        backup,
        command: command.to_path_buf(),
    })
}

fn backup_file(config: &Path) -> Result<PathBuf, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis())
        .unwrap_or(0);
    let name = config
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("claude_desktop_config.json");
    let dir = config.parent().unwrap_or_else(|| Path::new("."));
    for suffix in 0..100 {
        let extra = if suffix == 0 {
            String::new()
        } else {
            format!("-{suffix}")
        };
        let path = dir.join(format!("{name}.bak-{millis}{extra}"));
        if path.exists() {
            continue;
        }
        fs::copy(config, &path).map_err(|e| {
            format!(
                "Could not copy {} to {}: {e}. Claude Desktop was not changed.",
                config.display(),
                path.display()
            )
        })?;
        return Ok(path);
    }
    Err(format!(
        "Could not choose a backup name beside {}. Claude Desktop was not changed.",
        config.display()
    ))
}

#[cfg(unix)]
fn copy_mode(tmp: &Path, dest: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if dest.is_file() {
        fs::metadata(dest)
            .map_err(|e| e.to_string())?
            .permissions()
            .mode()
            & 0o777
    } else {
        0o600
    };
    let mut perms = fs::metadata(tmp).map_err(|e| e.to_string())?.permissions();
    perms.set_mode(mode);
    fs::set_permissions(tmp, perms).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn copy_mode(_tmp: &Path, _dest: &Path) -> Result<(), String> {
    Ok(())
}

fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "claude_desktop_config.json".to_string());
    let tmp = path.with_file_name(format!(
        "{name}.{}.{}.tmp",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    // A fresh file from `fs::write` follows the umask, so a 0600 config would become 0644 and
    // other MCP servers' credentials in the same file would be readable by every local user.
    if let Err(error) = copy_mode(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    // Unix rename replaces the destination. It must not delete the live config first: if the
    // rename then fails, every other MCP server in the file is gone.
    if fs::rename(&tmp, path).is_err() {
        if let Some(error) = replace_without_deleting(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "Could not replace {}. The previous file was left in place. {error}",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Windows will not rename onto a file that exists. Move the live file aside, move the new file
/// in, and put the live file back if the second move fails.
fn replace_without_deleting(tmp: &Path, path: &Path) -> Option<String> {
    if !path.exists() {
        return fs::rename(tmp, path).err().map(|error| error.to_string());
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".into());
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let aside = (0..100).find_map(|suffix| {
        let candidate = dir.join(format!(
            "{name}.{}.{}.{suffix}.aside",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        if candidate.exists() {
            None
        } else {
            Some(candidate)
        }
    });
    let Some(aside) = aside else {
        return Some(format!(
            "Could not choose a temporary name beside {}.",
            path.display()
        ));
    };
    if let Err(error) = fs::rename(path, &aside) {
        return Some(error.to_string());
    }
    if let Err(error) = fs::rename(tmp, path) {
        let _ = fs::rename(&aside, path);
        return Some(error.to_string());
    }
    let _ = fs::remove_file(&aside);
    None
}

pub fn describe(report: &Report) -> String {
    let command = report.command.display();
    match &report.backup {
        Some(backup) => format!(
            "Claude Desktop will use Orbiter ({command}). The previous config was copied to {}.",
            backup.display()
        ),
        None => format!(
            "Claude Desktop will use Orbiter ({command}). A new config was written to {}.",
            report.path.display()
        ),
    }
}

fn current_program() -> Result<PathBuf, String> {
    // An AppImage runs from a temporary mount. `current_exe` points inside that mount, which is
    // gone after Orbiter exits, so Claude Desktop would be left with a command that does not exist.
    if let Some(path) = std::env::var_os("APPIMAGE").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    std::env::current_exe().map_err(|e| {
        format!("Orbiter could not find its own program ({e}), so Claude Desktop was not changed.")
    })
}

/// True when `command` is the alpha.3 program path.
///
/// The default NSIS and MSI installs lived in a folder named `Orbit`
/// (`…\Orbit\Orbit.exe`, including `Program Files\Orbit`). A custom MSI
/// directory still installed the program as `Orbit.exe`, because alpha.3 had
/// no `mainBinaryName`. `Orbit.app` is the old Mac bundle. `Orbiter` and
/// `Orbiter.app` are the new locations and are not retired.
pub fn retired_orbit_program(command: &str) -> bool {
    let lower = command.replace('\\', "/").to_ascii_lowercase();
    if lower
        .split('/')
        .any(|segment| segment == "orbiter" || segment == "orbiter.app")
    {
        return false;
    }
    if lower.ends_with("/orbit/orbit.exe") || lower.ends_with("/orbit.exe") {
        return true;
    }
    lower.contains("/orbit.app/") && lower.ends_with("/orbit")
}

/// If Claude Desktop still points at the alpha.3 program and that file is gone, point it at
/// `current`. A missing config, a command that still exists, or any other path is left alone.
pub fn retarget_retired_command(config: &Path, current: &Path) -> Result<bool, String> {
    if !config.is_file() || !current.is_file() {
        return Ok(false);
    }
    let raw = match fs::read_to_string(config) {
        Ok(raw) => raw,
        Err(_) => return Ok(false),
    };
    let Ok(root) = serde_json::from_str::<Value>(&raw) else {
        return Ok(false);
    };
    let Some(command) = root
        .get("mcpServers")
        .and_then(|servers| servers.get("Orbiter"))
        .and_then(|entry| entry.get("command"))
        .and_then(|value| value.as_str())
    else {
        return Ok(false);
    };
    if !retired_orbit_program(command) || Path::new(command).exists() {
        return Ok(false);
    }
    install(config, current)?;
    Ok(true)
}

pub fn retarget_retired_install() -> Result<bool, String> {
    retarget_retired_command(&default_config_path()?, &current_program()?)
}

pub fn install_default() -> Result<String, String> {
    let config = default_config_path()?;
    let command = current_program()?;
    let report = install(&config, &command)?;
    Ok(describe(&report))
}

pub fn install_cli(args: &[String]) -> Result<String, String> {
    let mut config: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--config" => {
                let path = args.get(index + 1).ok_or(
                    "--config needs the path of claude_desktop_config.json. Claude Desktop was not changed.",
                )?;
                config = Some(PathBuf::from(path));
                index += 2;
            }
            other => {
                return Err(format!(
                    "Unknown argument '{other}'. Use 'orbiter mcp install' or 'orbiter mcp install --config <file>'."
                ));
            }
        }
    }
    let config = match config {
        Some(path) => path,
        None => default_config_path()?,
    };
    let command = current_program()?;
    let report = install(&config, &command)?;
    Ok(describe(&report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_existing_config_is_backed_up_and_other_servers_stay() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let original = json!({
            "preferences": { "theme": "dark" },
            "mcpServers": {
                "Other": { "command": "keep-me", "args": ["--stay"] },
                "Orbiter": { "command": "old", "args": ["nope"], "token": "sekret", "env": { "ORBIT_TOKEN": "sekret" } }
            }
        });
        fs::write(&config, serde_json::to_string_pretty(&original).unwrap()).unwrap();
        let command = dir.path().join("orbit");
        let report = install(&config, &command).unwrap();
        let backup = fs::read_to_string(report.backup.unwrap()).unwrap();
        assert!(backup.contains("sekret"));
        assert!(backup.contains("keep-me"));
        let written: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(written["preferences"]["theme"], "dark");
        assert_eq!(written["mcpServers"]["Other"]["command"], "keep-me");
        assert_eq!(written["mcpServers"]["Other"]["args"][0], "--stay");
        assert_eq!(
            written["mcpServers"]["Orbiter"]["command"],
            serde_json::Value::String(command.to_string_lossy().into_owned())
        );
        assert_eq!(written["mcpServers"]["Orbiter"]["args"][0], "mcp");
        let text = serde_json::to_string(&written["mcpServers"]["Orbiter"]).unwrap();
        assert!(!text.contains("sekret"));
        assert!(!text.contains("token"));
        assert!(written["mcpServers"]["Orbiter"].get("env").is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut locked = fs::metadata(&config).unwrap().permissions();
            locked.set_mode(0o600);
            fs::set_permissions(&config, locked).unwrap();
            install(&config, &command).unwrap();
            let mode = fs::metadata(&config).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "replacing the config widened its permissions");
        }
    }

    #[test]
    fn a_missing_file_is_created_and_broken_json_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("Claude").join("claude_desktop_config.json");
        let command = PathBuf::from("/usr/local/bin/orbit");
        let report = install(&config, &command).unwrap();
        assert!(report.backup.is_none());
        let written: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(written["mcpServers"]["Orbiter"]["args"][0], "mcp");

        fs::write(&config, "{ this is not json").unwrap();
        let err = install(&config, &command).unwrap_err();
        assert!(err.contains("not changed"), "{err}");
        assert_eq!(fs::read_to_string(&config).unwrap(), "{ this is not json");
        let backups = fs::read_dir(config.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
            .count();
        assert_eq!(backups, 0);
    }

    #[test]
    fn a_retired_orbit_program_is_the_old_install_folder_only() {
        assert!(retired_orbit_program(
            r"C:\Users\a\AppData\Local\Orbit\orbit.exe"
        ));
        assert!(retired_orbit_program(r"C:\Program Files\Orbit\Orbit.exe"));
        assert!(retired_orbit_program(r"D:\Tools\Orbit.exe"));
        assert!(!retired_orbit_program(
            r"C:\Users\a\AppData\Local\Orbiter\orbit.exe"
        ));
        assert!(!retired_orbit_program(
            r"C:\Program Files\Orbiter\orbit.exe"
        ));
        assert!(!retired_orbit_program("/usr/local/bin/orbit"));
        assert!(retired_orbit_program(
            "/Applications/Orbit.app/Contents/MacOS/orbit"
        ));
        assert!(retired_orbit_program(
            "/applications/orbit.app/Contents/MacOS/orbit"
        ));
        assert!(!retired_orbit_program(
            "/Applications/Orbiter.app/Contents/MacOS/orbit"
        ));
    }

    #[test]
    fn a_missing_retired_command_is_pointed_at_the_new_program() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        // `orbit` and `Orbit` are the same path on a case-insensitive disk, so the
        // new program and the still-installed alpha.3 folder stay in different directories.
        let current = dir.path().join("new").join("orbit.exe");
        fs::create_dir_all(current.parent().unwrap()).unwrap();
        fs::write(&current, b"bin").unwrap();
        let original = json!({
            "mcpServers": {
                "Other": { "command": "keep-me" },
                "Orbiter": { "command": r"C:\Users\a\AppData\Local\Orbit\orbit.exe", "args": ["mcp"] }
            }
        });
        fs::write(&config, serde_json::to_string_pretty(&original).unwrap()).unwrap();
        assert!(retarget_retired_command(&config, &current).unwrap());
        let written: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(written["mcpServers"]["Other"]["command"], "keep-me");
        assert_eq!(
            written["mcpServers"]["Orbiter"]["command"],
            serde_json::Value::String(current.to_string_lossy().into_owned())
        );

        let msi = json!({
            "mcpServers": {
                "Other": { "command": "keep-me" },
                "Orbiter": { "command": r"C:\Program Files\Orbit\Orbit.exe", "args": ["mcp"] }
            }
        });
        fs::write(&config, serde_json::to_string_pretty(&msi).unwrap()).unwrap();
        assert!(retarget_retired_command(&config, &current).unwrap());
        let moved: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(moved["mcpServers"]["Other"]["command"], "keep-me");
        assert_eq!(
            moved["mcpServers"]["Orbiter"]["command"],
            serde_json::Value::String(current.to_string_lossy().into_owned())
        );

        let custom = json!({
            "mcpServers": { "Orbiter": { "command": r"D:\Tools\Orbit.exe", "args": ["mcp"] } }
        });
        fs::write(&config, serde_json::to_string_pretty(&custom).unwrap()).unwrap();
        assert!(retarget_retired_command(&config, &current).unwrap());

        let current_name = json!({
            "mcpServers": { "Orbiter": { "command": r"C:\Program Files\Orbiter\orbit.exe", "args": ["mcp"] } }
        });
        fs::write(
            &config,
            serde_json::to_string_pretty(&current_name).unwrap(),
        )
        .unwrap();
        assert!(!retarget_retired_command(&config, &current).unwrap());
        let kept_new: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(
            kept_new["mcpServers"]["Orbiter"]["command"],
            current_name["mcpServers"]["Orbiter"]["command"]
        );

        fs::write(&config, serde_json::to_string_pretty(&original).unwrap()).unwrap();
        let live = dir.path().join("old").join("Orbit").join("orbit.exe");
        fs::create_dir_all(live.parent().unwrap()).unwrap();
        fs::write(&live, b"old").unwrap();
        let still_there = json!({
            "mcpServers": { "Orbiter": { "command": live.to_string_lossy(), "args": ["mcp"] } }
        });
        fs::write(&config, serde_json::to_string_pretty(&still_there).unwrap()).unwrap();
        assert!(!retarget_retired_command(&config, &current).unwrap());
        let kept: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(
            kept["mcpServers"]["Orbiter"]["command"],
            still_there["mcpServers"]["Orbiter"]["command"]
        );
    }
}
