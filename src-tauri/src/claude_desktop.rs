//! Checks and repairs the Orbiter entry in Claude Desktop's MCP config.
//!
//! The entry is a command and an argument. The pairing token stays in Orbiter's database: putting
//! it in this file would copy a credential into a config the user may sync or paste into a chat.
//! A timestamped backup is written before any byte of an existing file is replaced. A file that
//! is not a JSON object is left as it was, with no backup, because there is nothing to restore
//! from a copy of a file Orbiter refused to understand.

use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
use std::cell::RefCell;

const STATUS_MISSING: &str = "missing";
const STATUS_VALID: &str = "valid";
const STATUS_STALE: &str = "stale";
const STATUS_MALFORMED: &str = "malformed";
const STATUS_REPAIRED: &str = "repaired";

#[cfg(test)]
thread_local! {
    static BEFORE_WRITE: RefCell<Option<Box<dyn Fn(&Path) -> Result<(), String>>>> = RefCell::new(None);
}

/// Runs at the start of a config replace, before the temporary file is created. Tests use it
/// to prove a backup is already on disk while the live file still has its old bytes.
#[cfg(test)]
fn before_config_write(path: &Path) -> Result<(), String> {
    BEFORE_WRITE.with(|cell| match cell.borrow().as_ref() {
        Some(hook) => hook(path),
        None => Ok(()),
    })
}

#[cfg(not(test))]
fn before_config_write(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[derive(Debug)]
pub struct Report {
    pub path: PathBuf,
    pub backup: Option<PathBuf>,
    pub command: PathBuf,
}

/// What Settings shows for the optional assistant step. `repaired` means this call wrote the
/// file. `malformed` means it refused to. Neither check nor repair puts the pairing token here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeReport {
    pub status: String,
    pub changed: bool,
    pub path: String,
    pub backup: Option<String>,
    pub message: String,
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

enum ReadConfig {
    Absent,
    Present { raw: String, root: Value },
    Malformed { message: String },
}

fn validate_command(command: &Path) -> Result<String, String> {
    if command.as_os_str().is_empty() {
        return Err(
            "Orbiter could not find its own program, so Claude Desktop was not changed.".into(),
        );
    }
    let command_text = command.to_string_lossy().to_string();
    if command_text.contains('\n') || command_text.contains('\r') {
        return Err(
            "Orbiter's program path contains a newline, so Claude Desktop was not changed.".into(),
        );
    }
    Ok(command_text)
}

fn read_config(config: &Path) -> Result<ReadConfig, String> {
    if !config.exists() {
        return Ok(ReadConfig::Absent);
    }
    let raw = fs::read_to_string(config).map_err(|e| {
        format!(
            "Could not read {}: {e}. Claude Desktop was not changed.",
            config.display()
        )
    })?;
    if raw.trim().is_empty() {
        return Ok(ReadConfig::Present {
            raw,
            root: json!({}),
        });
    }
    let root: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            return Ok(ReadConfig::Malformed {
                message: format!(
                    "Could not read {} as JSON ({error}). Claude Desktop was not changed, and no backup was written.",
                    config.display()
                ),
            });
        }
    };
    if !root.is_object() {
        return Ok(ReadConfig::Malformed {
            message: format!(
                "{} is not a JSON object. Claude Desktop was not changed, and no backup was written.",
                config.display()
            ),
        });
    }
    if root
        .get("mcpServers")
        .is_some_and(|servers| !servers.is_object())
    {
        return Ok(ReadConfig::Malformed {
            message: format!(
                "mcpServers in {} is not a JSON object. Claude Desktop was not changed, and no backup was written.",
                config.display()
            ),
        });
    }
    Ok(ReadConfig::Present { raw, root })
}

fn secret_env_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.contains("token")
        || key.contains("secret")
        || key.contains("password")
        || key == "authorization"
}

fn forbidden_entry_key(key: &str) -> bool {
    matches!(key, "token" | "url" | "headers" | "type")
}

fn entry_is_valid(entry: &Value, command: &str) -> bool {
    let Some(object) = entry.as_object() else {
        return false;
    };
    if object.get("command").and_then(|value| value.as_str()) != Some(command) {
        return false;
    }
    let Some(args) = object.get("args").and_then(|value| value.as_array()) else {
        return false;
    };
    if args.len() != 1 || args[0].as_str() != Some("mcp") {
        return false;
    }
    if object.keys().any(|key| forbidden_entry_key(key)) {
        return false;
    }
    if let Some(env) = object.get("env") {
        let Some(map) = env.as_object() else {
            return false;
        };
        if map.is_empty() || map.keys().any(|key| secret_env_key(key)) {
            return false;
        }
    }
    true
}

fn classify(root: &Value, command: &str) -> &'static str {
    match root
        .get("mcpServers")
        .and_then(|servers| servers.get("Orbiter"))
    {
        Some(entry) if entry_is_valid(entry, command) => STATUS_VALID,
        Some(_) => STATUS_STALE,
        None => STATUS_MISSING,
    }
}

/// The stdio entry Claude Desktop runs. URL, headers, and token are removed so a pasted
/// HTTP connection cannot leave the pairing token in this file.
fn apply_entry(root: &Value, command: &str) -> Value {
    let mut root = root.clone();
    let object = root.as_object_mut().expect("config object");
    let servers = object.entry("mcpServers".to_string()).or_insert(json!({}));
    let servers = servers.as_object_mut().expect("mcpServers object");
    let entry = servers.entry("Orbiter".to_string()).or_insert(json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    let entry = entry.as_object_mut().expect("orbiter entry");
    entry.insert("command".to_string(), Value::String(command.to_string()));
    entry.insert("args".to_string(), json!(["mcp"]));
    entry.remove("token");
    entry.remove("url");
    entry.remove("headers");
    entry.remove("type");
    // `null`, an array, or a string is not a map of env vars. Leaving it in place makes
    // the next check call the entry stale after this repair reported success.
    if entry.get("env").is_some_and(|value| !value.is_object()) {
        entry.remove("env");
    }
    if let Some(map) = entry.get_mut("env").and_then(|value| value.as_object_mut()) {
        map.retain(|key, _| !secret_env_key(key));
    }
    if entry
        .get("env")
        .and_then(|value| value.as_object())
        .is_some_and(|map| map.is_empty())
    {
        entry.remove("env");
    }
    root
}

fn render(root: &Value) -> Result<String, String> {
    Ok(serde_json::to_string_pretty(root).map_err(|error| error.to_string())? + "\n")
}

fn report(
    status: &str,
    changed: bool,
    config: &Path,
    backup: Option<PathBuf>,
    message: String,
) -> ClaudeReport {
    ClaudeReport {
        status: status.to_string(),
        changed,
        path: config.display().to_string(),
        backup: backup.map(|path| path.display().to_string()),
        message,
    }
}

fn malformed_report(config: &Path, message: String) -> ClaudeReport {
    report(STATUS_MALFORMED, false, config, None, message)
}

fn valid_message(command: &Path) -> String {
    format!(
        "Claude Desktop already starts Orbiter ({}). The config was not changed.",
        command.display()
    )
}

fn missing_message(config: &Path) -> String {
    format!(
        "Claude Desktop has no Orbiter entry in {}. Check and repair can add one. The pairing token is not written into that file.",
        config.display()
    )
}

fn stale_message(config: &Path, command: &Path) -> String {
    format!(
        "Claude Desktop's Orbiter entry in {} does not match this program ({}). Check and repair copies the file before changing it. The pairing token is not written into that file.",
        config.display(),
        command.display()
    )
}

fn repaired_message(command: &Path, config: &Path, backup: Option<&Path>) -> String {
    match backup {
        Some(backup) => format!(
            "Claude Desktop will use Orbiter ({}). The previous config was copied to {} before it was changed.",
            command.display(),
            backup.display()
        ),
        None => format!(
            "Claude Desktop will use Orbiter ({}). A new config was written to {}.",
            command.display(),
            config.display()
        ),
    }
}

/// Read-only. Does not create a backup and does not write the config.
pub fn check(config: &Path, command: &Path) -> Result<ClaudeReport, String> {
    let command_text = validate_command(command)?;
    match read_config(config)? {
        ReadConfig::Malformed { message } => Ok(malformed_report(config, message)),
        ReadConfig::Absent => Ok(report(
            STATUS_MISSING,
            false,
            config,
            None,
            missing_message(config),
        )),
        ReadConfig::Present { root, .. } => {
            let status = classify(&root, &command_text);
            let message = match status {
                STATUS_VALID => valid_message(command),
                STATUS_STALE => stale_message(config, command),
                _ => missing_message(config),
            };
            Ok(report(status, false, config, None, message))
        }
    }
}

/// Writes a correct stdio entry when the file is missing or the entry is wrong.
/// An existing file is copied to a timestamped backup before it is replaced.
/// Malformed JSON is returned as `malformed` and the file is not touched.
pub fn repair(config: &Path, command: &Path) -> Result<ClaudeReport, String> {
    let command_text = validate_command(command)?;
    match read_config(config)? {
        ReadConfig::Malformed { message } => Ok(malformed_report(config, message)),
        ReadConfig::Absent => {
            let text = render(&apply_entry(&json!({}), &command_text))?;
            write_new(config, &text)?;
            Ok(report(
                STATUS_REPAIRED,
                true,
                config,
                None,
                repaired_message(command, config, None),
            ))
        }
        ReadConfig::Present { raw, root } => {
            if classify(&root, &command_text) == STATUS_VALID {
                return Ok(report(
                    STATUS_VALID,
                    false,
                    config,
                    None,
                    valid_message(command),
                ));
            }
            let next = apply_entry(&root, &command_text);
            if classify(&next, &command_text) != STATUS_VALID {
                return Err(format!(
                    "Claude Desktop's Orbiter entry in {} could not be repaired, so the file was not changed.",
                    config.display()
                ));
            }
            let text = render(&next)?;
            if text == raw {
                return Ok(report(
                    STATUS_VALID,
                    false,
                    config,
                    None,
                    valid_message(command),
                ));
            }
            let backup = commit_existing(config, &raw, &text)?;
            Ok(report(
                STATUS_REPAIRED,
                true,
                config,
                Some(backup.clone()),
                repaired_message(command, config, Some(&backup)),
            ))
        }
    }
}

fn write_new(config: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = config.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }
    }
    replace_file(config, text.as_bytes()).map_err(|error| {
        format!(
            "Could not write {}. Claude Desktop was not changed. {error}",
            config.display()
        )
    })
}

/// The backup is compared with the bytes about to be replaced. If they differ, the live file
/// is left alone: a backup that is not the file we are about to change is not a backup.
fn commit_existing(config: &Path, original: &str, text: &str) -> Result<PathBuf, String> {
    let backup = backup_file(config)?;
    let copied = fs::read_to_string(&backup).map_err(|error| {
        format!(
            "Could not read the backup {}: {error}. Claude Desktop was not changed.",
            backup.display()
        )
    })?;
    let still = fs::read_to_string(config).map_err(|error| {
        format!(
            "Could not re-read {}: {error}. Claude Desktop was not changed.",
            config.display()
        )
    })?;
    if copied != original || still != original {
        return Err(format!(
            "The backup of {} did not match the file, so Claude Desktop was not changed.",
            config.display()
        ));
    }
    if let Err(error) = replace_file(config, text.as_bytes()) {
        return Err(format!(
            "Could not write {}. The previous file is still at {}. {error}",
            config.display(),
            backup.display()
        ));
    }
    Ok(backup)
}

pub fn install(config: &Path, command: &Path) -> Result<Report, String> {
    let written = repair(config, command)?;
    if written.status == STATUS_MALFORMED {
        return Err(written.message);
    }
    Ok(Report {
        path: config.to_path_buf(),
        backup: written.backup.map(PathBuf::from),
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
    // Before the temporary file exists, so a refused write cannot be the thing that
    // creates the backup. The backup has to already be the unchanged config.
    before_config_write(path)?;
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

pub fn check_default() -> Result<ClaudeReport, String> {
    check(&default_config_path()?, &current_program()?)
}

pub fn repair_default() -> Result<ClaudeReport, String> {
    repair(&default_config_path()?, &current_program()?)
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
    let report = repair(&config, &current_program()?)?;
    if report.status == STATUS_MALFORMED {
        return Err(report.message);
    }
    Ok(report.message)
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
        assert_eq!(report.path, config);
        assert_eq!(report.command, command);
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

    fn backups(config: &Path) -> Vec<PathBuf> {
        let dir = config.parent().unwrap();
        let mut found = fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(".bak-"))
            })
            .collect::<Vec<_>>();
        found.sort();
        found
    }

    struct ClearHook;
    impl Drop for ClearHook {
        fn drop(&mut self) {
            BEFORE_WRITE.with(|cell| *cell.borrow_mut() = None);
        }
    }

    #[test]
    fn check_names_each_assistant_status_and_does_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");

        let missing = check(&config, &command).unwrap();
        assert_eq!(missing.status, STATUS_MISSING);
        assert!(!missing.changed);
        assert!(!config.exists());

        let original = "{ this is not json";
        fs::write(&config, original).unwrap();
        let malformed = check(&config, &command).unwrap();
        assert_eq!(malformed.status, STATUS_MALFORMED);
        assert!(!malformed.changed);
        assert!(
            malformed.message.contains("not changed"),
            "{}",
            malformed.message
        );
        assert_eq!(fs::read_to_string(&config).unwrap(), original);

        fs::write(&config, r#"{"mcpServers":[]}"#).unwrap();
        let servers = check(&config, &command).unwrap();
        assert_eq!(servers.status, STATUS_MALFORMED);
        assert_eq!(fs::read_to_string(&config).unwrap(), r#"{"mcpServers":[]}"#);

        let stale_body = json!({
            "mcpServers": {
                "Orbiter": {
                    "command": "old",
                    "args": ["mcp"],
                    "token": "sekret",
                    "url": "http://127.0.0.1:1/mcp",
                    "headers": { "Authorization": "Bearer sekret" }
                }
            }
        });
        let stale_text = serde_json::to_string_pretty(&stale_body).unwrap();
        fs::write(&config, &stale_text).unwrap();
        let stale = check(&config, &command).unwrap();
        assert_eq!(stale.status, STATUS_STALE);
        assert!(!stale.changed);
        assert!(stale.backup.is_none());
        assert_eq!(fs::read_to_string(&config).unwrap(), stale_text);
        assert!(backups(&config).is_empty());

        let valid_body = json!({
            "mcpServers": { "Orbiter": { "command": command.to_string_lossy(), "args": ["mcp"] } }
        });
        let valid_text = serde_json::to_string_pretty(&valid_body).unwrap() + "\n";
        fs::write(&config, &valid_text).unwrap();
        let valid = check(&config, &command).unwrap();
        assert_eq!(valid.status, STATUS_VALID);
        assert!(!valid.changed);
        assert_eq!(fs::read_to_string(&config).unwrap(), valid_text);
        assert!(backups(&config).is_empty());
    }

    #[test]
    fn a_backup_is_written_before_the_config_changes() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");
        let original = r#"{"preferences":{"theme":"dark"},"mcpServers":{"Other":{"command":"keep-me","env":{"OTHER_TOKEN":"keep-other"}},"Orbiter":{"command":"old","args":["serve"],"token":"sekret","url":"http://127.0.0.1:41479/mcp","headers":{"Authorization":"Bearer sekret"}}}}"#;
        fs::write(&config, original).unwrap();
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = seen.clone();
        let watched = config.clone();
        let expected = original.to_string();
        let _clear = ClearHook;
        BEFORE_WRITE.with(|cell| {
            *cell.borrow_mut() = Some(Box::new(move |path| {
                assert_eq!(path, watched.as_path());
                let found = backups(&watched);
                assert_eq!(
                    found.len(),
                    1,
                    "backup was not on disk before the config write"
                );
                assert_eq!(fs::read_to_string(&found[0]).unwrap(), expected);
                assert_eq!(
                    fs::read_to_string(&watched).unwrap(),
                    expected,
                    "the config changed before the backup was written"
                );
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }));
        });
        let report = repair(&config, &command).unwrap();
        assert!(seen.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(report.status, STATUS_REPAIRED);
        assert!(report.changed);
        let backup = report.backup.expect("backup path");
        assert!(backup.contains(".bak-"));
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        let written: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(written["preferences"]["theme"], "dark");
        assert_eq!(written["mcpServers"]["Other"]["command"], "keep-me");
        assert_eq!(
            written["mcpServers"]["Other"]["env"]["OTHER_TOKEN"],
            "keep-other"
        );
        assert_eq!(
            written["mcpServers"]["Orbiter"]["command"],
            serde_json::Value::String(command.to_string_lossy().into_owned())
        );
        assert_eq!(written["mcpServers"]["Orbiter"]["args"][0], "mcp");
        let entry = serde_json::to_string(&written["mcpServers"]["Orbiter"]).unwrap();
        assert!(!entry.contains("sekret"));
        assert!(!entry.contains("Bearer"));
        assert!(!entry.contains("token"));
        assert!(!entry.contains("url"));
        assert!(!entry.contains("Authorization"));
        assert_ne!(fs::read_to_string(&config).unwrap(), original);
    }

    #[test]
    fn a_refused_write_leaves_the_backup_and_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");
        let original = r#"{"mcpServers":{"Orbiter":{"command":"old","args":["mcp"]}}}"#;
        fs::write(&config, original).unwrap();
        let _clear = ClearHook;
        BEFORE_WRITE.with(|cell| {
            *cell.borrow_mut() = Some(Box::new(|_| {
                Err("the write was refused before it replaced the config".into())
            }));
        });
        let error = repair(&config, &command).unwrap_err();
        assert!(error.contains("still at"), "{error}");
        assert_eq!(fs::read_to_string(&config).unwrap(), original);
        let found = backups(&config);
        assert_eq!(found.len(), 1);
        assert_eq!(fs::read_to_string(&found[0]).unwrap(), original);
    }

    #[test]
    fn repairing_a_malformed_config_leaves_the_original_file_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");
        let cases = [
            "{ this is not json",
            "[]",
            "\"orbiter\"",
            r#"{"mcpServers":"nope"}"#,
            r#"{"mcpServers":["Orbiter"]}"#,
        ];
        for original in cases {
            fs::write(&config, original).unwrap();
            let report = repair(&config, &command).unwrap();
            assert_eq!(report.status, STATUS_MALFORMED, "{original}");
            assert!(!report.changed, "{original}");
            assert!(report.backup.is_none(), "{original}");
            assert!(report.message.contains("not changed"), "{}", report.message);
            assert_eq!(fs::read_to_string(&config).unwrap(), original);
            assert!(backups(&config).is_empty(), "{original}");
        }
    }

    #[test]
    fn a_valid_config_is_not_backed_up_or_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");
        let body = json!({
            "preferences": { "theme": "dark" },
            "mcpServers": { "Orbiter": { "command": command.to_string_lossy(), "args": ["mcp"], "env": { "LOG": "1" } } }
        });
        let text = serde_json::to_string(&body).unwrap();
        fs::write(&config, &text).unwrap();
        let report = repair(&config, &command).unwrap();
        assert_eq!(report.status, STATUS_VALID);
        assert!(!report.changed);
        assert!(report.backup.is_none());
        assert_eq!(fs::read_to_string(&config).unwrap(), text);
        assert!(backups(&config).is_empty());
    }

    #[test]
    fn a_non_object_env_is_removed_and_the_next_check_is_valid() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("claude_desktop_config.json");
        let command = dir.path().join("orbiter");
        let original = json!({
            "mcpServers": {
                "Other": { "command": "keep-me" },
                "Orbiter": { "command": "old", "args": ["mcp"], "env": null }
            }
        });
        fs::write(&config, serde_json::to_string_pretty(&original).unwrap()).unwrap();
        let report = repair(&config, &command).unwrap();
        assert_eq!(report.status, STATUS_REPAIRED);
        assert!(report.changed);
        assert!(report.backup.is_some());
        let written: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert!(written["mcpServers"]["Orbiter"].get("env").is_none());
        assert_eq!(written["mcpServers"]["Other"]["command"], "keep-me");
        assert_eq!(check(&config, &command).unwrap().status, STATUS_VALID);
        let second = repair(&config, &command).unwrap();
        assert_eq!(second.status, STATUS_VALID);
        assert!(!second.changed);
        assert!(second.backup.is_none());

        let array = json!({
            "mcpServers": {
                "Orbiter": {
                    "command": command.to_string_lossy(),
                    "args": ["mcp"],
                    "env": ["nope"]
                }
            }
        });
        fs::write(&config, serde_json::to_string_pretty(&array).unwrap()).unwrap();
        let fixed = repair(&config, &command).unwrap();
        assert_eq!(fixed.status, STATUS_REPAIRED);
        let after: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
        assert!(after["mcpServers"]["Orbiter"].get("env").is_none());
        assert_eq!(check(&config, &command).unwrap().status, STATUS_VALID);
    }
}
