//! Installed browsers, and the command that opens a link in one of them.
//!
//! Detection and launch take a [`Host`]: files, environment, and the one-line
//! answers of `xdg-settings get default-web-browser`, the macOS https handler,
//! and the Windows https ProgId. Tests pass a fixture for each OS. [`Live`] is
//! the only path that reads the machine, and only when a real open is asked for.
//!
//! The URL is always its own argument. A browser that is not installed becomes
//! the system opener, and the plan says which browser was missing. `cmd /c start`
//! is not that opener: a query string contains `&`, and `start` would re-parse it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::process::{Command, Stdio};

const PROBE_XDG: &str = "xdg-default-browser";
const PROBE_MAC: &str = "macos-https-handler";
const PROBE_WIN: &str = "windows-https-progid";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

pub fn current_os() -> Os {
    if cfg!(target_os = "macos") {
        Os::Macos
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Chromium,
    Gecko,
    Safari,
    Generic,
}

struct Spec {
    id: &'static str,
    name: &'static str,
    family: Family,
    aliases: &'static [&'static str],
    macos_app: &'static str,
    macos_exe: &'static str,
    macos_bundle: &'static str,
    /// Prefixes of the Windows https ProgId. `FirefoxURL-<hash>` counts.
    progids: &'static [&'static str],
    /// `(environment variable, path under that root)`.
    windows_paths: &'static [(&'static str, &'static str)],
    linux_bins: &'static [&'static str],
    linux_desktops: &'static [&'static str],
}

fn specs() -> &'static [Spec] {
    &[
        Spec {
            id: "safari",
            name: "Safari",
            family: Family::Safari,
            aliases: &[],
            macos_app: "Safari.app",
            macos_exe: "Safari",
            macos_bundle: "com.apple.Safari",
            progids: &[],
            windows_paths: &[],
            linux_bins: &[],
            linux_desktops: &[],
        },
        Spec {
            id: "chrome",
            name: "Chrome",
            family: Family::Chromium,
            aliases: &["google chrome", "google-chrome", "google-chrome-stable"],
            macos_app: "Google Chrome.app",
            macos_exe: "Google Chrome",
            macos_bundle: "com.google.Chrome",
            progids: &["ChromeHTML"],
            windows_paths: &[
                ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
                ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
                ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
            ],
            linux_bins: &["google-chrome-stable", "google-chrome"],
            linux_desktops: &["google-chrome.desktop", "google-chrome-stable.desktop"],
        },
        Spec {
            id: "firefox",
            name: "Firefox",
            family: Family::Gecko,
            aliases: &["mozilla firefox", "firefox web browser", "firefox-esr"],
            macos_app: "Firefox.app",
            macos_exe: "firefox",
            macos_bundle: "org.mozilla.firefox",
            progids: &["FirefoxURL"],
            windows_paths: &[
                ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
                ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
            ],
            linux_bins: &["firefox", "firefox-esr"],
            linux_desktops: &[
                "firefox.desktop",
                "firefox-esr.desktop",
                "org.mozilla.firefox.desktop",
                "firefox_firefox.desktop",
            ],
        },
        Spec {
            id: "edge",
            name: "Edge",
            family: Family::Chromium,
            aliases: &["microsoft edge", "msedge", "microsoft-edge"],
            macos_app: "Microsoft Edge.app",
            macos_exe: "Microsoft Edge",
            macos_bundle: "com.microsoft.edgemac",
            progids: &["MSEdgeHTM"],
            windows_paths: &[
                (
                    "ProgramFiles(x86)",
                    r"Microsoft\Edge\Application\msedge.exe",
                ),
                ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
            ],
            linux_bins: &["microsoft-edge-stable", "microsoft-edge"],
            linux_desktops: &["microsoft-edge.desktop", "microsoft-edge-stable.desktop"],
        },
        Spec {
            id: "brave",
            name: "Brave",
            family: Family::Chromium,
            aliases: &["brave browser", "brave-browser"],
            macos_app: "Brave Browser.app",
            macos_exe: "Brave Browser",
            macos_bundle: "com.brave.Browser",
            progids: &["BraveHTML"],
            windows_paths: &[
                (
                    "ProgramFiles",
                    r"BraveSoftware\Brave-Browser\Application\brave.exe",
                ),
                (
                    "ProgramFiles(x86)",
                    r"BraveSoftware\Brave-Browser\Application\brave.exe",
                ),
                (
                    "LOCALAPPDATA",
                    r"BraveSoftware\Brave-Browser\Application\brave.exe",
                ),
            ],
            linux_bins: &["brave-browser", "brave"],
            linux_desktops: &["brave-browser.desktop", "brave.desktop"],
        },
        Spec {
            id: "chromium",
            name: "Chromium",
            family: Family::Chromium,
            aliases: &["chromium-browser"],
            macos_app: "Chromium.app",
            macos_exe: "Chromium",
            macos_bundle: "org.chromium.Chromium",
            progids: &["ChromiumHTM"],
            windows_paths: &[
                ("LOCALAPPDATA", r"Chromium\Application\chrome.exe"),
                ("ProgramFiles", r"Chromium\Application\chrome.exe"),
            ],
            linux_bins: &["chromium", "chromium-browser"],
            linux_desktops: &["chromium.desktop", "chromium-browser.desktop"],
        },
        Spec {
            id: "opera",
            name: "Opera",
            family: Family::Chromium,
            aliases: &["opera browser"],
            macos_app: "Opera.app",
            macos_exe: "Opera",
            macos_bundle: "com.operasoftware.Opera",
            progids: &["OperaStable", "OperaHTML"],
            windows_paths: &[("LOCALAPPDATA", r"Programs\Opera\opera.exe")],
            linux_bins: &["opera"],
            linux_desktops: &["opera.desktop"],
        },
        Spec {
            id: "vivaldi",
            name: "Vivaldi",
            family: Family::Chromium,
            aliases: &["vivaldi browser"],
            macos_app: "Vivaldi.app",
            macos_exe: "Vivaldi",
            macos_bundle: "com.vivaldi.Vivaldi",
            progids: &["VivaldiHTM"],
            windows_paths: &[
                ("LOCALAPPDATA", r"Vivaldi\Application\vivaldi.exe"),
                ("ProgramFiles", r"Vivaldi\Application\vivaldi.exe"),
            ],
            linux_bins: &["vivaldi-stable", "vivaldi"],
            linux_desktops: &["vivaldi-stable.desktop", "vivaldi.desktop"],
        },
        Spec {
            id: "arc",
            name: "Arc",
            family: Family::Chromium,
            aliases: &["arc browser"],
            macos_app: "Arc.app",
            macos_exe: "Arc",
            macos_bundle: "company.thebrowser.Browser",
            progids: &[],
            windows_paths: &[("LOCALAPPDATA", r"Programs\Arc\Arc.exe")],
            linux_bins: &[],
            linux_desktops: &[],
        },
        Spec {
            id: "librewolf",
            name: "LibreWolf",
            family: Family::Gecko,
            aliases: &["libre wolf"],
            macos_app: "LibreWolf.app",
            macos_exe: "librewolf",
            macos_bundle: "io.gitlab.librewolf-community",
            progids: &["LibreWolf"],
            windows_paths: &[("ProgramFiles", r"LibreWolf\librewolf.exe")],
            linux_bins: &["librewolf"],
            linux_desktops: &["librewolf.desktop", "io.gitlab.librewolf-community.desktop"],
        },
        Spec {
            id: "waterfox",
            name: "Waterfox",
            family: Family::Gecko,
            aliases: &[],
            macos_app: "Waterfox.app",
            macos_exe: "waterfox",
            macos_bundle: "net.waterfox.waterfox",
            progids: &["WaterfoxURL"],
            windows_paths: &[("ProgramFiles", r"Waterfox\waterfox.exe")],
            linux_bins: &["waterfox"],
            linux_desktops: &["waterfox.desktop"],
        },
    ]
}

/// What a detector is allowed to look at. Fixtures implement this; [`Live`] reads the machine.
pub trait Host {
    fn env(&self, key: &str) -> Option<String>;
    fn exists(&self, path: &str) -> bool;
    fn read(&self, path: &str) -> Option<String>;
    fn list(&self, dir: &str) -> Vec<String>;
    /// `xdg-default-browser`, `macos-https-handler`, or `windows-https-progid`.
    fn probe(&self, key: &str) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledBrowser {
    pub id: String,
    pub name: String,
    pub program: String,
    pub desktop_id: String,
    pub bundle_id: String,
    pub default: bool,
    family: Family,
    exec_tail: Vec<String>,
    flatpak: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    /// The browser that will open, or `system default` when the choice is not installed.
    pub opened_in: String,
    pub fallback: Option<String>,
    pub warning: Option<String>,
    pub system_default: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Opened {
    pub browser: String,
    pub fallback: Option<String>,
    pub warning: Option<String>,
}

/// A command argument: a browser name, or `{ name, profile }` when the profile is known.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum BrowserChoice {
    Name(String),
    Named(BrowserName),
}

#[derive(Debug, Deserialize)]
pub struct BrowserName {
    #[serde(alias = "browser")]
    pub name: String,
    #[serde(default)]
    pub profile: String,
}

impl BrowserChoice {
    pub fn name_and_profile(&self) -> (&str, &str) {
        match self {
            Self::Name(name) => (name, ""),
            Self::Named(named) => (&named.name, &named.profile),
        }
    }
}

pub struct Live;

impl Host for Live {
    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|value| !value.is_empty())
    }

    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn list(&self, dir: &str) -> Vec<String> {
        let mut names = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return names;
        };
        for entry in entries.flatten() {
            names.push(entry.path().to_string_lossy().into_owned());
        }
        names.sort();
        names
    }

    fn probe(&self, key: &str) -> Option<String> {
        live_probe(key)
    }
}

pub fn detect(os: Os, host: &dyn Host) -> Vec<InstalledBrowser> {
    let mut found = match os {
        Os::Macos => detect_macos(host),
        Os::Windows => detect_windows(host),
        Os::Linux => detect_linux(host),
    };
    found.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then(left.program.cmp(&right.program))
    });
    found
}

/// A name we know how to launch, or `None` for a label the person typed.
pub fn known_browser(raw: &str) -> Option<&'static str> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    for spec in specs() {
        if raw.eq_ignore_ascii_case(spec.name)
            || raw.eq_ignore_ascii_case(spec.id)
            || spec
                .aliases
                .iter()
                .any(|alias| raw.eq_ignore_ascii_case(alias))
        {
            return Some(spec.name);
        }
    }
    None
}

/// The browser an app in front is: an executable name on Windows, a bundle name on macOS, a `WM_CLASS`
/// on X11. Windows gives Chromium and Chrome one name, `chrome.exe`, and it comes back as Chrome.
pub fn of_app(app: &str) -> Option<&'static str> {
    let app = app.trim();
    let bare = match app
        .len()
        .checked_sub(4)
        .and_then(|at| app.split_at_checked(at))
    {
        Some((name, exe)) if exe.eq_ignore_ascii_case(".exe") => name,
        _ => app,
    };
    known_browser(bare).or_else(|| {
        let same = |name: &str| !name.is_empty() && name.eq_ignore_ascii_case(bare);
        specs()
            .iter()
            .find(|spec| {
                same(spec.macos_exe)
                    || same(spec.macos_app.trim_end_matches(".app"))
                    || spec.linux_bins.iter().any(|bin| same(bin))
            })
            .map(|spec| spec.name)
    })
}

pub fn canonical_name(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("The browser name is empty.".into());
    }
    if raw.chars().count() > 40 {
        return Err("That browser name is too long.".into());
    }
    if raw.chars().any(char::is_control) {
        return Err("That browser name has a character Orbiter will not store.".into());
    }
    if let Some(name) = known_browser(raw) {
        return Ok(name.to_string());
    }
    if raw.chars().any(|c| {
        matches!(
            c,
            '/' | '\\' | '"' | '\'' | ';' | '&' | '$' | '`' | '|' | '<' | '>' | '='
        )
    }) {
        return Err("That browser name has a character Orbiter will not store.".into());
    }
    Ok(raw.to_string())
}

/// A profile is a name, not a path and not a flag. Empty means the browser's current profile.
pub fn check_profile(profile: &str) -> Result<(), String> {
    if profile.is_empty() {
        return Ok(());
    }
    if profile.chars().count() > 80 || profile.starts_with('-') || profile.contains("..") {
        return Err(
            "That browser profile has a character Orbiter will not put on a command line.".into(),
        );
    }
    if !profile
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
    {
        return Err(
            "That browser profile has a character Orbiter will not put on a command line.".into(),
        );
    }
    Ok(())
}

pub fn launch_command(
    os: Os,
    host: &dyn Host,
    browser: &str,
    profile: &str,
    url: &str,
) -> Result<LaunchPlan, String> {
    let browser = browser.trim();
    if browser.is_empty() {
        return Err("Name the browser to open this link in.".into());
    }
    if url.is_empty() || url.chars().any(char::is_control) {
        return Err("That link cannot be opened.".into());
    }
    let profile = profile.trim();
    check_profile(profile)?;
    let wanted = canonical_name(browser)?;
    if let Some(found) = detect(os, host)
        .into_iter()
        .find(|installed| same_browser(installed, browser) || installed.name == wanted)
    {
        return plan_for(found, profile, url);
    }
    let (program, args) = system_opener(os, url);
    Ok(LaunchPlan {
        program,
        args,
        opened_in: "system default".into(),
        fallback: Some(format!(
            "{wanted} is not installed, so this opens in the system default browser."
        )),
        warning: None,
        system_default: true,
    })
}

pub fn open_installed(browser: &str, profile: &str, url: &str) -> Result<Opened, String> {
    let plan = launch_command(current_os(), &Live, browser, profile, url)?;
    spawn(&plan)?;
    Ok(Opened {
        browser: plan.opened_in,
        fallback: plan.fallback,
        warning: plan.warning,
    })
}

pub fn spawn(plan: &LaunchPlan) -> Result<(), String> {
    let mut command = Command::new(&plan.program);
    command
        .args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|error| launch_failure(plan, &error))?;
    // Dropping the child without waiting leaves a zombie for the life of the process.
    let _ = std::thread::Builder::new()
        .name("orbit-browser".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

fn launch_failure(plan: &LaunchPlan, error: &std::io::Error) -> String {
    if plan.system_default {
        format!("Could not open the system default browser: {error}")
    } else {
        format!("Could not open {}: {error}", plan.opened_in)
    }
}

fn system_opener(os: Os, url: &str) -> (String, Vec<String>) {
    match os {
        Os::Linux => ("xdg-open".into(), vec![url.to_string()]),
        Os::Macos => ("/usr/bin/open".into(), vec![url.to_string()]),
        // rundll32 takes the URL as one argument. `start` would hand it back to cmd.
        Os::Windows => (
            "rundll32".into(),
            vec!["url.dll,FileProtocolHandler".into(), url.to_string()],
        ),
    }
}

fn plan_for(found: InstalledBrowser, profile: &str, url: &str) -> Result<LaunchPlan, String> {
    let mut warning = None;
    let mut args = if found.flatpak {
        flatpak_args(&found.exec_tail, found.family, profile, url)
    } else {
        family_args(
            found.family,
            &found.name,
            &found.exec_tail,
            profile,
            url,
            &mut warning,
        )
    };
    // Snap Firefox is `Exec=env BAMF_DESKTOP_FILE_HINT=… /snap/bin/firefox %u`.
    // The program is `env`. Replacing that tail with only `-new-tab` runs
    // `env -new-tab <url>`, which exits without starting Firefox.
    if !found.flatpak && !matches!(found.family, Family::Generic) {
        if let Some((assignments, binary)) = env_wrapper(&found.program, &found.exec_tail) {
            let mut wrapped = assignments;
            wrapped.push(binary);
            wrapped.append(&mut args);
            args = wrapped;
        }
    }
    Ok(LaunchPlan {
        program: found.program,
        args,
        opened_in: found.name,
        fallback: None,
        warning,
        system_default: false,
    })
}

fn family_args(
    family: Family,
    name: &str,
    exec_tail: &[String],
    profile: &str,
    url: &str,
    warning: &mut Option<String>,
) -> Vec<String> {
    match family {
        Family::Gecko => gecko_args(profile, url),
        Family::Chromium => chromium_args(profile, url),
        Family::Safari => {
            if !profile.is_empty() {
                *warning = Some(format!(
                    "Safari has no profile flag, so {profile} was not selected."
                ));
            }
            vec![url.to_string()]
        }
        Family::Generic => {
            if !profile.is_empty() {
                *warning = Some(format!(
                    "{name} has no profile flag Orbiter knows, so {profile} was not selected."
                ));
            }
            let mut args = argv_from_exec(exec_tail, url);
            if !args.iter().any(|arg| arg == url) {
                args.push(url.to_string());
            }
            args
        }
    }
}

/// `env KEY=value /path/to/browser`. The binary is the first token that is not
/// an assignment. Field codes after it belong to the browser, not the wrapper.
fn env_wrapper(program: &str, tail: &[String]) -> Option<(Vec<String>, String)> {
    if !file_name_of(program).eq_ignore_ascii_case("env") {
        return None;
    }
    let mut index = 0;
    while index < tail.len() && is_env_assignment(&tail[index]) {
        index += 1;
    }
    let binary = tail.get(index)?;
    if binary.is_empty() || is_desktop_code(binary) || binary.starts_with('-') {
        return None;
    }
    Some((tail[..index].to_vec(), binary.clone()))
}

fn is_env_assignment(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn gecko_args(profile: &str, url: &str) -> Vec<String> {
    let mut args = Vec::new();
    if !profile.is_empty() {
        args.push("-P".into());
        args.push(profile.to_string());
    }
    args.push("-new-tab".into());
    args.push(url.to_string());
    args
}

fn chromium_args(profile: &str, url: &str) -> Vec<String> {
    let mut args = Vec::new();
    if !profile.is_empty() {
        args.push(format!("--profile-directory={profile}"));
    }
    args.push(url.to_string());
    args
}

/// Profile flags go after the Flatpak app id. `%u` and the `@@` file-forwarding
/// markers are not arguments: a URL is not a file, and a literal `%u` would open nothing.
fn flatpak_args(exec_tail: &[String], family: Family, profile: &str, url: &str) -> Vec<String> {
    let mut args: Vec<String> = exec_tail
        .iter()
        .filter(|token| !is_desktop_code(token))
        .cloned()
        .collect();
    match family {
        Family::Gecko => {
            if !profile.is_empty() {
                args.push("-P".into());
                args.push(profile.to_string());
            }
            args.push("-new-tab".into());
        }
        Family::Chromium => {
            if !profile.is_empty() {
                args.push(format!("--profile-directory={profile}"));
            }
        }
        Family::Safari | Family::Generic => {}
    }
    args.push(url.to_string());
    args
}

fn is_desktop_code(token: &str) -> bool {
    token.starts_with("@@")
        || matches!(
            token,
            "%u" | "%U"
                | "%f"
                | "%F"
                | "%c"
                | "%k"
                | "%i"
                | "%d"
                | "%D"
                | "%n"
                | "%N"
                | "%v"
                | "%m"
        )
}

fn argv_from_exec(tokens: &[String], url: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut tokens = tokens.iter().peekable();
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "%u" | "%U" | "%f" | "%F" => args.push(url.to_string()),
            "%i" => {
                let _icon = tokens.next();
            }
            other if is_desktop_code(other) => {}
            other => args.push(other.to_string()),
        }
    }
    args
}

fn same_browser(installed: &InstalledBrowser, request: &str) -> bool {
    let request = request.trim();
    if request.is_empty() {
        return false;
    }
    request.eq_ignore_ascii_case(&installed.name)
        || request.eq_ignore_ascii_case(&installed.id)
        || (!installed.desktop_id.is_empty() && request.eq_ignore_ascii_case(&installed.desktop_id))
        || (!installed.bundle_id.is_empty() && request.eq_ignore_ascii_case(&installed.bundle_id))
}

fn mark_default(found: &mut [InstalledBrowser], choose: impl Fn(&InstalledBrowser) -> bool) {
    let chosen = found.iter().position(choose);
    for (index, browser) in found.iter_mut().enumerate() {
        browser.default = Some(index) == chosen;
    }
}

fn detect_macos(host: &dyn Host) -> Vec<InstalledBrowser> {
    let mut roots = vec![
        "/Applications".to_string(),
        "/System/Applications".to_string(),
    ];
    if let Some(home) = host.env("HOME").filter(|home| !home.is_empty()) {
        roots.push(format!("{home}/Applications"));
    }
    let mut found = Vec::new();
    for spec in specs() {
        if spec.macos_app.is_empty() {
            continue;
        }
        let Some(program) = roots.iter().find_map(|root| macos_binary(host, root, spec)) else {
            continue;
        };
        found.push(known(spec, program, String::new(), spec.macos_bundle));
    }
    if let Some(bundle) = host.probe(PROBE_MAC) {
        let bundle = bundle.trim().trim_matches('"').to_string();
        mark_default(&mut found, |browser| {
            browser.bundle_id.eq_ignore_ascii_case(&bundle)
        });
    }
    found
}

fn macos_binary(host: &dyn Host, root: &str, spec: &Spec) -> Option<String> {
    let bundle = format!("{root}/{}", spec.macos_app);
    let program = format!("{bundle}/Contents/MacOS/{}", spec.macos_exe);
    if host.exists(&program) || host.exists(&bundle) {
        Some(program)
    } else {
        None
    }
}

fn detect_windows(host: &dyn Host) -> Vec<InstalledBrowser> {
    let mut found = Vec::new();
    for spec in specs() {
        if spec.windows_paths.is_empty() {
            continue;
        }
        let Some(program) = find_windows(host, spec) else {
            continue;
        };
        found.push(known(spec, program, String::new(), ""));
    }
    if let Some(progid) = host.probe(PROBE_WIN) {
        let progid = progid.trim().to_string();
        mark_default(&mut found, |browser| {
            progid_matches(&progid, browser_progids(&browser.id))
        });
    }
    found
}

fn find_windows(host: &dyn Host, spec: &Spec) -> Option<String> {
    for (key, relative) in spec.windows_paths {
        let Some(root) = host.env(key).filter(|value| !value.is_empty()) else {
            continue;
        };
        let path = format!(
            "{}\\{}",
            root.trim_end_matches(['\\', '/']),
            relative.trim_start_matches(['\\', '/'])
        );
        if host.exists(&path) {
            return Some(path);
        }
    }
    None
}

fn browser_progids(id: &str) -> &'static [&'static str] {
    specs()
        .iter()
        .find(|spec| spec.id == id)
        .map(|spec| spec.progids)
        .unwrap_or(&[])
}

fn progid_matches(progid: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| {
        progid.eq_ignore_ascii_case(prefix)
            || progid.get(prefix.len()..).is_some_and(|rest| {
                rest.starts_with('-') && progid[..prefix.len()].eq_ignore_ascii_case(prefix)
            })
    })
}

/// `reg query` prints the value after `REG_SZ`. The fixture and the live probe share this parse.
pub fn parse_reg_progid(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("ProgId") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let _kind = parts.next()?;
        return parts.next().map(str::to_string);
    }
    None
}

fn detect_linux(host: &dyn Host) -> Vec<InstalledBrowser> {
    let mut hits = scan_desktops(host);
    let mut found = Vec::new();
    for spec in specs() {
        if spec.linux_bins.is_empty() && spec.linux_desktops.is_empty() {
            continue;
        }
        if let Some(index) = hits.iter().position(|hit| spec_matches_desktop(spec, hit)) {
            let hit = hits.remove(index);
            hits.retain(|other| {
                !spec_matches_desktop(spec, other) && !spec_matches_name(spec, other)
            });
            found.push(InstalledBrowser {
                id: spec.id.into(),
                name: spec.name.into(),
                program: hit.program,
                desktop_id: hit.desktop_id,
                bundle_id: String::new(),
                default: false,
                family: spec.family,
                exec_tail: hit.tail,
                flatpak: hit.flatpak,
            });
        } else if let Some(program) = find_linux_bin(host, spec) {
            hits.retain(|other| !spec_matches_name(spec, other));
            found.push(known(spec, program, String::new(), ""));
        } else if let Some(index) = hits.iter().position(|hit| spec_matches_name(spec, hit)) {
            let hit = hits.remove(index);
            hits.retain(|other| !spec_matches_name(spec, other));
            let family = infer_family(&hit.bin_name);
            found.push(InstalledBrowser {
                id: spec.id.into(),
                name: spec.name.into(),
                program: hit.program,
                desktop_id: hit.desktop_id,
                bundle_id: String::new(),
                default: false,
                family,
                exec_tail: hit.tail,
                flatpak: hit.flatpak,
            });
        }
    }
    for hit in hits {
        let family = infer_family(&hit.bin_name);
        found.push(InstalledBrowser {
            id: hit.desktop_id.trim_end_matches(".desktop").to_string(),
            name: if hit.name.is_empty() {
                hit.bin_name.clone()
            } else {
                hit.name
            },
            program: hit.program,
            desktop_id: hit.desktop_id,
            bundle_id: String::new(),
            default: false,
            family,
            exec_tail: hit.tail,
            flatpak: hit.flatpak,
        });
    }
    if let Some(desktop_id) = linux_default_id(host) {
        mark_default(&mut found, |browser| {
            browser.desktop_id.eq_ignore_ascii_case(&desktop_id)
                || linux_desktop_ids(&browser.id)
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(&desktop_id))
        });
    }
    found
}

fn known(spec: &Spec, program: String, desktop_id: String, bundle_id: &str) -> InstalledBrowser {
    InstalledBrowser {
        id: spec.id.into(),
        name: spec.name.into(),
        program,
        desktop_id,
        bundle_id: bundle_id.into(),
        default: false,
        family: spec.family,
        exec_tail: Vec::new(),
        flatpak: false,
    }
}

fn linux_desktop_ids(id: &str) -> &'static [&'static str] {
    specs()
        .iter()
        .find(|spec| spec.id == id)
        .map(|spec| spec.linux_desktops)
        .unwrap_or(&[])
}

fn spec_matches_desktop(spec: &Spec, hit: &DesktopHit) -> bool {
    spec.linux_desktops
        .iter()
        .any(|id| hit.desktop_id.eq_ignore_ascii_case(id))
        || spec
            .linux_bins
            .iter()
            .any(|bin| hit.bin_name.eq_ignore_ascii_case(bin))
}

fn spec_matches_name(spec: &Spec, hit: &DesktopHit) -> bool {
    let name = hit.name.trim();
    if name.is_empty() {
        return false;
    }
    name.eq_ignore_ascii_case(spec.name)
        || name.eq_ignore_ascii_case(spec.id)
        || spec
            .aliases
            .iter()
            .any(|alias| name.eq_ignore_ascii_case(alias))
}

fn infer_family(bin: &str) -> Family {
    let bin = bin.to_ascii_lowercase();
    if bin.contains("firefox") || bin.contains("librewolf") || bin.contains("waterfox") {
        Family::Gecko
    } else if bin.contains("chrome")
        || bin.contains("chromium")
        || bin.contains("brave")
        || bin.contains("edge")
        || bin.contains("opera")
        || bin.contains("vivaldi")
    {
        Family::Chromium
    } else {
        Family::Generic
    }
}

struct DesktopHit {
    desktop_id: String,
    name: String,
    bin_name: String,
    program: String,
    tail: Vec<String>,
    flatpak: bool,
}

fn scan_desktops(host: &dyn Host) -> Vec<DesktopHit> {
    let mut hits = Vec::new();
    let mut seen = BTreeSet::new();
    for dir in application_dirs(host) {
        let mut files = host.list(&dir);
        files.sort();
        for path in files {
            let Some(file_name) = file_name(&path) else {
                continue;
            };
            if !file_name.ends_with(".desktop") || !seen.insert(file_name.clone()) {
                continue;
            }
            let Some(text) = host.read(&path) else {
                continue;
            };
            if let Some(hit) = read_desktop(&file_name, &text, host) {
                hits.push(hit);
            }
        }
    }
    hits
}

fn read_desktop(file_name: &str, text: &str, host: &dyn Host) -> Option<DesktopHit> {
    let entry = desktop_entry(text);
    if !is_browser_entry(&entry) {
        return None;
    }
    if let Some(try_exec) = entry.get("TryExec") {
        if resolve_program(Os::Linux, host, try_exec.trim()).is_none() {
            return None;
        }
    }
    let exec = entry.get("Exec")?;
    let tokens = split_exec(exec);
    let program_token = tokens.first()?.clone();
    let program = resolve_program(Os::Linux, host, &program_token)?;
    let bin_name = file_name_of(&program_token);
    let flatpak = bin_name.eq_ignore_ascii_case("flatpak");
    Some(DesktopHit {
        desktop_id: file_name.to_string(),
        name: entry.get("Name").cloned().unwrap_or_default(),
        bin_name,
        program,
        tail: tokens.into_iter().skip(1).collect(),
        flatpak,
    })
}

fn is_browser_entry(entry: &std::collections::BTreeMap<String, String>) -> bool {
    if entry
        .get("Type")
        .is_none_or(|kind| !kind.eq_ignore_ascii_case("Application"))
    {
        return false;
    }
    if desktop_flag(entry.get("Hidden")) {
        return false;
    }
    let mime = entry.get("MimeType").map(String::as_str).unwrap_or("");
    if mime.split(';').any(|token| {
        let token = token.trim();
        token == "x-scheme-handler/http" || token == "x-scheme-handler/https"
    }) {
        return true;
    }
    entry.get("Categories").is_some_and(|categories| {
        categories
            .split(';')
            .any(|token| token.trim().eq_ignore_ascii_case("WebBrowser"))
    })
}

fn desktop_flag(value: Option<&String>) -> bool {
    value.is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
}

fn desktop_entry(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut entry = std::collections::BTreeMap::new();
    let mut in_main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            in_main = rest.trim_end_matches(']') == "Desktop Entry";
            continue;
        }
        if !in_main {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            entry.insert(key.trim().to_string(), unescape_desktop(value.trim()));
        }
    }
    entry
}

fn unescape_desktop(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn split_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;
    for character in exec.chars() {
        if escape {
            current.push(character);
            escape = false;
            continue;
        }
        if character == '\\' && quote != Some('\'') {
            escape = true;
            continue;
        }
        if let Some(mark) = quote {
            if character == mark {
                quote = None;
            } else {
                current.push(character);
            }
            continue;
        }
        if character == '"' || character == '\'' {
            quote = Some(character);
            continue;
        }
        if character.is_whitespace() {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(character);
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn find_linux_bin(host: &dyn Host, spec: &Spec) -> Option<String> {
    for bin in spec.linux_bins {
        if let Some(program) = resolve_program(Os::Linux, host, bin) {
            return Some(program);
        }
    }
    None
}

fn resolve_program(os: Os, host: &dyn Host, token: &str) -> Option<String> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if token.contains('/') || token.contains('\\') {
        return host.exists(token).then(|| token.to_string());
    }
    for dir in search_dirs(os, host) {
        let candidate = join_path(os, &dir, token);
        if host.exists(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn search_dirs(os: Os, host: &dyn Host) -> Vec<String> {
    let mut dirs = Vec::new();
    if let Some(path) = host.env("PATH") {
        for dir in path.split(path_sep(os)) {
            let dir = dir.trim();
            if !dir.is_empty() && !dirs.iter().any(|have: &String| have == dir) {
                dirs.push(dir.to_string());
            }
        }
    }
    if os != Os::Windows {
        for dir in ["/usr/bin", "/usr/local/bin", "/bin", "/snap/bin"] {
            if !dirs.iter().any(|have| have == dir) {
                dirs.push((*dir).to_string());
            }
        }
    }
    dirs
}

fn path_sep(os: Os) -> char {
    match os {
        Os::Windows => ';',
        Os::Macos | Os::Linux => ':',
    }
}

fn join_path(os: Os, dir: &str, name: &str) -> String {
    let sep = match os {
        Os::Windows => '\\',
        Os::Macos | Os::Linux => '/',
    };
    format!("{}{sep}{name}", dir.trim_end_matches(['/', '\\']))
}

fn application_dirs(host: &dyn Host) -> Vec<String> {
    let mut dirs = Vec::new();
    if let Some(data_home) = host.env("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        dirs.push(format!("{}/applications", data_home.trim_end_matches('/')));
    } else if let Some(home) = host.env("HOME").filter(|value| !value.is_empty()) {
        dirs.push(format!("{home}/.local/share/applications"));
    }
    let data_dirs = host
        .env("XDG_DATA_DIRS")
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for dir in data_dirs.split(':') {
        let dir = dir.trim().trim_end_matches('/');
        if !dir.is_empty() {
            dirs.push(format!("{dir}/applications"));
        }
    }
    dirs
}

/// `xdg-settings` wins when it names a desktop file. mimeapps.list is the same
/// fact written down, used when the command is missing.
fn linux_default_id(host: &dyn Host) -> Option<String> {
    if let Some(raw) = host.probe(PROBE_XDG) {
        let id = raw.split_whitespace().next().unwrap_or("").trim();
        if id.ends_with(".desktop") {
            return Some(id.to_string());
        }
    }
    for path in mimeapps_paths(host) {
        if let Some(text) = host.read(&path) {
            if let Some(id) = mime_default_desktop(&text) {
                if id.ends_with(".desktop") {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn mimeapps_paths(host: &dyn Host) -> Vec<String> {
    let mut paths = Vec::new();
    let home = host.env("HOME").unwrap_or_default();
    if let Some(config) = host
        .env("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
    {
        paths.push(format!("{}/mimeapps.list", config.trim_end_matches('/')));
    } else if !home.is_empty() {
        paths.push(format!("{home}/.config/mimeapps.list"));
    }
    if let Some(data_home) = host.env("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        paths.push(format!(
            "{}/applications/mimeapps.list",
            data_home.trim_end_matches('/')
        ));
    } else if !home.is_empty() {
        paths.push(format!("{home}/.local/share/applications/mimeapps.list"));
    }
    let config_dirs = host
        .env("XDG_CONFIG_DIRS")
        .unwrap_or_else(|| "/etc/xdg".to_string());
    for dir in config_dirs.split(':') {
        let dir = dir.trim().trim_end_matches('/');
        if !dir.is_empty() {
            paths.push(format!("{dir}/mimeapps.list"));
        }
    }
    paths.push("/usr/share/applications/mimeapps.list".into());
    paths
}

fn mime_default_desktop(text: &str) -> Option<String> {
    let mut https = None;
    let mut http = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("x-scheme-handler/https=") {
            https = first_desktop(rest);
        } else if let Some(rest) = line.strip_prefix("x-scheme-handler/http=") {
            http = first_desktop(rest);
        }
    }
    https.or(http)
}

fn first_desktop(value: &str) -> Option<String> {
    let id = value.split(';').next().unwrap_or("").trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn file_name(path: &str) -> Option<String> {
    let name = file_name_of(path);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn file_name_of(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// The https handler's bundle id inside a `plutil -convert json` export of
/// `com.apple.launchservices.secure.plist`.
pub fn parse_launch_services(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let handlers = value.get("LSHandlers")?.as_array()?;
    for handler in handlers {
        if handler
            .get("LSHandlerURLScheme")
            .and_then(|scheme| scheme.as_str())
            == Some("https")
        {
            return handler
                .get("LSHandlerRoleAll")
                .and_then(|role| role.as_str())
                .map(str::to_string);
        }
    }
    None
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn live_probe(key: &str) -> Option<String> {
    match key {
        PROBE_XDG => xdg_default(),
        PROBE_MAC => macos_handler(),
        PROBE_WIN => windows_progid(),
        _ => None,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn live_probe(_key: &str) -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn xdg_default() -> Option<String> {
    command_stdout("xdg-settings", &["get", "default-web-browser"])
}

#[cfg(not(target_os = "linux"))]
fn xdg_default() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn macos_handler() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let plist = format!(
        "{home}/Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist"
    );
    if !std::path::Path::new(&plist).is_file() {
        return None;
    }
    let text = command_stdout("plutil", &["-convert", "json", "-o", "-", &plist])?;
    parse_launch_services(&text)
}

#[cfg(not(target_os = "macos"))]
fn macos_handler() -> Option<String> {
    None
}

#[cfg(windows)]
fn windows_progid() -> Option<String> {
    let text = command_stdout(
        "reg",
        &[
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ],
    )?;
    parse_reg_progid(&text)
}

#[cfg(not(windows))]
fn windows_progid() -> Option<String> {
    None
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_in_front_is_named_as_link_names_itself() {
        for (app, name) in [
            ("chrome.exe", "Chrome"),
            ("msedge.EXE", "Edge"),
            ("brave.exe", "Brave"),
            ("Google-chrome", "Chrome"),
            ("Google Chrome", "Chrome"),
            ("Brave-browser", "Brave"),
            ("Brave Browser", "Brave"),
            ("Chromium-browser", "Chromium"),
            ("Vivaldi-stable", "Vivaldi"),
            ("firefox", "Firefox"),
            ("Firefox-esr", "Firefox"),
            ("Microsoft-edge", "Edge"),
            ("Arc", "Arc"),
        ] {
            assert_eq!(of_app(app), Some(name), "{app}");
        }
        for app in [
            "",
            ".exe",
            "Code",
            "explorer.exe",
            "orbit",
            "é.exe",
            "chromedriver",
        ] {
            assert_eq!(of_app(app), None, "{app}");
        }
    }

    struct MapHost {
        env: Vec<(String, String)>,
        files: Vec<(String, String)>,
        probes: Vec<(String, String)>,
    }

    impl MapHost {
        fn new() -> Self {
            Self {
                env: Vec::new(),
                files: Vec::new(),
                probes: Vec::new(),
            }
        }

        fn env(mut self, key: &str, value: &str) -> Self {
            self.env.push((key.into(), value.into()));
            self
        }

        fn file(mut self, path: &str, body: &str) -> Self {
            self.files.push((path.into(), body.into()));
            self
        }

        fn probe(mut self, key: &str, value: &str) -> Self {
            self.probes.push((key.into(), value.into()));
            self
        }
    }

    impl Host for MapHost {
        fn env(&self, key: &str) -> Option<String> {
            self.env
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        }

        fn exists(&self, path: &str) -> bool {
            if self.files.iter().any(|(file, _)| file == path) {
                return true;
            }
            let prefix = nested_prefix(path);
            self.files.iter().any(|(file, _)| file.starts_with(&prefix))
        }

        fn read(&self, path: &str) -> Option<String> {
            self.files
                .iter()
                .find(|(file, _)| file == path)
                .map(|(_, body)| body.clone())
        }

        fn list(&self, dir: &str) -> Vec<String> {
            let prefix = nested_prefix(dir);
            let mut names: Vec<String> = self
                .files
                .iter()
                .filter_map(|(file, _)| {
                    let rest = file.strip_prefix(&prefix)?;
                    if rest.contains('/') || rest.contains('\\') {
                        None
                    } else {
                        Some(file.clone())
                    }
                })
                .collect();
            names.sort();
            names
        }

        fn probe(&self, key: &str) -> Option<String> {
            self.probes
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        }
    }

    fn nested_prefix(path: &str) -> String {
        let sep = if path.contains('\\') { '\\' } else { '/' };
        format!("{}{sep}", path.trim_end_matches(['/', '\\']))
    }

    const URL: &str = "https://chatgpt.com/c/abc?x=1&y=2";

    /// Linux Mint's Firefox is the distro desktop file plus `xdg-settings`. There is
    /// no Mint-specific branch: Cinnamon reports the default the same way other
    /// desktops do, and a special case would miss the next one.
    const MINT_FIREFOX: &str = "\
[Desktop Entry]
Version=1.0
Name=Firefox Web Browser
GenericName=Web Browser
Comment=Browse the World Wide Web
Exec=firefox %u
Icon=firefox
Terminal=false
Type=Application
Categories=Network;WebBrowser;
MimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
StartupNotify=true
";

    const TERMINAL: &str = "\
[Desktop Entry]
Name=Terminal
Exec=gnome-terminal
Type=Application
Categories=System;TerminalEmulator;
";

    const HIDDEN_CHROME: &str = "\
[Desktop Entry]
Name=Google Chrome
Exec=google-chrome-stable %U
Type=Application
Hidden=true
Categories=Network;WebBrowser;
MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;
";

    fn mint_host() -> MapHost {
        MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin:/bin")
            .env("XDG_CURRENT_DESKTOP", "X-Cinnamon")
            .file("/usr/share/applications/firefox.desktop", MINT_FIREFOX)
            .file(
                "/usr/share/applications/org.gnome.Terminal.desktop",
                TERMINAL,
            )
            .file(
                "/usr/share/applications/google-chrome.desktop",
                HIDDEN_CHROME,
            )
            .file("/usr/bin/firefox", "")
            .file(
                "/home/mint/.config/mimeapps.list",
                "[Default Applications]\nx-scheme-handler/https=google-chrome.desktop\n",
            )
            .probe(PROBE_XDG, "firefox.desktop\n")
    }

    #[test]
    fn linux_mint_firefox_is_the_default_and_chrome_falls_back() {
        let host = mint_host();
        let found = detect(Os::Linux, &host);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "Firefox");
        assert_eq!(found[0].id, "firefox");
        assert_eq!(found[0].desktop_id, "firefox.desktop");
        assert_eq!(found[0].program, "/usr/bin/firefox");
        assert!(found[0].default);

        let opened = launch_command(Os::Linux, &host, "Firefox", "default-release", URL).unwrap();
        assert_eq!(opened.program, "/usr/bin/firefox");
        assert_eq!(opened.args, vec!["-P", "default-release", "-new-tab", URL]);
        assert!(opened.fallback.is_none());
        assert!(opened.args.iter().all(|arg| !arg.contains("%u")));

        let missing = launch_command(Os::Linux, &host, "Chrome", "", URL).unwrap();
        assert!(missing.system_default);
        assert_eq!(missing.program, "xdg-open");
        assert_eq!(missing.args, vec![URL]);
        assert!(missing.fallback.unwrap().contains("Chrome"));
    }

    #[test]
    fn xdg_settings_beats_mimeapps_and_mimeapps_covers_a_missing_command() {
        let host = mint_host();
        assert_eq!(linux_default_id(&host).as_deref(), Some("firefox.desktop"));

        let files_only = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin")
            .file("/usr/share/applications/firefox.desktop", MINT_FIREFOX)
            .file("/usr/bin/firefox", "")
            .file(
                "/home/mint/.config/mimeapps.list",
                "[Default Applications]\nx-scheme-handler/https=firefox.desktop\n",
            );
        let found = detect(Os::Linux, &files_only);
        assert!(found
            .iter()
            .any(|browser| browser.name == "Firefox" && browser.default));
    }

    #[test]
    fn a_flatpak_desktop_file_does_not_keep_the_url_field_code() {
        let desktop = "\
[Desktop Entry]
Name=Firefox
Exec=/usr/bin/flatpak run --file-forwarding org.mozilla.firefox @@u %u @@
Type=Application
MimeType=x-scheme-handler/https;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin")
            .file(
                "/usr/share/applications/org.mozilla.firefox.desktop",
                desktop,
            )
            .file("/usr/bin/flatpak", "");
        let opened = launch_command(Os::Linux, &host, "Firefox", "default-release", URL).unwrap();
        assert_eq!(opened.program, "/usr/bin/flatpak");
        assert_eq!(opened.args.last().map(String::as_str), Some(URL));
        assert!(opened.args.iter().any(|arg| arg == "-P"));
        assert!(opened
            .args
            .iter()
            .all(|arg| arg != "%u" && arg != "@@u" && arg != "@@"));
    }

    #[test]
    fn chrome_and_firefox_on_linux_launch_the_one_that_was_asked_for() {
        let chrome = "\
[Desktop Entry]
Name=Google Chrome
Exec=/usr/bin/google-chrome-stable %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/https;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin")
            .file("/usr/share/applications/firefox.desktop", MINT_FIREFOX)
            .file("/usr/share/applications/google-chrome.desktop", chrome)
            .file("/usr/bin/firefox", "")
            .file("/usr/bin/google-chrome-stable", "")
            .probe(PROBE_XDG, "firefox.desktop");
        let found = detect(Os::Linux, &host);
        assert!(found
            .iter()
            .any(|browser| browser.name == "Firefox" && browser.default));
        assert!(found
            .iter()
            .any(|browser| browser.name == "Chrome" && !browser.default));
        let opened = launch_command(Os::Linux, &host, "google chrome", "Profile 1", URL).unwrap();
        assert_eq!(opened.program, "/usr/bin/google-chrome-stable");
        assert_eq!(opened.args, vec!["--profile-directory=Profile 1", URL]);
    }

    #[test]
    fn a_wrapper_desktop_file_matching_a_known_alias_folds_into_the_real_browser() {
        let chrome = "\
[Desktop Entry]
Name=Google Chrome
Exec=/usr/bin/google-chrome-stable %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/https;
";
        let wrapper = "\
[Desktop Entry]
Name=Google Chrome
Exec=/usr/local/bin/box-chrome --new-window %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/http;x-scheme-handler/https;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/local/bin:/usr/bin")
            .file(
                "/home/mint/.local/share/applications/box-chrome.desktop",
                wrapper,
            )
            .file("/usr/share/applications/google-chrome.desktop", chrome)
            .file("/usr/local/bin/box-chrome", "")
            .file("/usr/bin/google-chrome-stable", "");
        let found = detect(Os::Linux, &host);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "Chrome");
        assert_eq!(found[0].id, "chrome");
        assert_eq!(found[0].desktop_id, "google-chrome.desktop");
        assert_eq!(found[0].program, "/usr/bin/google-chrome-stable");
    }

    #[test]
    fn a_distinct_browser_whose_name_only_contains_a_known_name_is_not_folded() {
        let chrome = "\
[Desktop Entry]
Name=Google Chrome
Exec=/usr/bin/google-chrome-stable %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/https;
";
        let beta = "\
[Desktop Entry]
Name=Google Chrome Beta
Exec=/usr/bin/google-chrome-beta %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/https;
";
        let remote = "\
[Desktop Entry]
Name=Chrome Remote Desktop
Exec=/usr/bin/chrome-remote-desktop
Type=Application
Categories=Network;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin")
            .file("/usr/share/applications/google-chrome.desktop", chrome)
            .file("/usr/share/applications/google-chrome-beta.desktop", beta)
            .file(
                "/usr/share/applications/chrome-remote-desktop.desktop",
                remote,
            )
            .file("/usr/bin/google-chrome-stable", "")
            .file("/usr/bin/google-chrome-beta", "")
            .file("/usr/bin/chrome-remote-desktop", "");
        let found = detect(Os::Linux, &host);
        let names: Vec<&str> = found.iter().map(|browser| browser.name.as_str()).collect();
        assert_eq!(names, vec!["Chrome", "Google Chrome Beta"]);
    }

    #[test]
    fn a_name_only_wrapper_keeps_its_exec_arguments_when_launched() {
        let wrapper = "\
[Desktop Entry]
Name=Mozilla Firefox
Exec=/usr/local/bin/my-launcher --open %U
Type=Application
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/https;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/local/bin:/usr/bin")
            .file(
                "/home/mint/.local/share/applications/my-launcher.desktop",
                wrapper,
            )
            .file("/usr/local/bin/my-launcher", "");
        let found = detect(Os::Linux, &host);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Firefox");
        let plan = launch_command(Os::Linux, &host, "Firefox", "", URL).unwrap();
        assert_eq!(plan.program, "/usr/local/bin/my-launcher");
        assert_eq!(plan.args, vec!["--open", URL]);
    }

    #[test]
    fn macos_chrome_keeps_its_profile_and_a_missing_browser_uses_open() {
        let host = MapHost::new()
            .env("HOME", "/Users/rahul")
            .file(
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                "",
            )
            .file("/System/Applications/Safari.app/Contents/MacOS/Safari", "")
            .probe(PROBE_MAC, "com.apple.Safari");
        let found = detect(Os::Macos, &host);
        let safari = found
            .iter()
            .find(|browser| browser.name == "Safari")
            .unwrap();
        assert!(safari.default);
        assert_eq!(safari.bundle_id, "com.apple.Safari");
        let chrome = found
            .iter()
            .find(|browser| browser.name == "Chrome")
            .unwrap();
        assert!(!chrome.default);
        assert_eq!(
            chrome.program,
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
        );

        let opened = launch_command(Os::Macos, &host, "Chrome", "Profile 1", URL).unwrap();
        assert_eq!(opened.program, chrome.program);
        assert_eq!(opened.args, vec!["--profile-directory=Profile 1", URL]);
        assert!(!opened.system_default);
        // `open -a` drops the profile flag once Chrome is already running.
        assert_ne!(opened.program, "/usr/bin/open");

        let safari_profile = launch_command(Os::Macos, &host, "Safari", "Work", URL).unwrap();
        assert!(safari_profile.warning.unwrap().contains("Work"));
        assert!(safari_profile.fallback.is_none());
        assert_eq!(safari_profile.args, vec![URL]);

        let missing = launch_command(Os::Macos, &host, "Brave", "", URL).unwrap();
        assert_eq!(missing.program, "/usr/bin/open");
        assert_eq!(missing.args, vec![URL]);
        assert!(missing.fallback.unwrap().contains("Brave"));
    }

    #[test]
    fn windows_firefox_keeps_its_profile_and_edge_is_the_default() {
        let host = MapHost::new()
            .env("ProgramFiles", r"C:\Program Files")
            .env("ProgramFiles(x86)", r"C:\Program Files (x86)")
            .env("LOCALAPPDATA", r"C:\Users\Rahul\AppData\Local")
            .file(r"C:\Program Files\Mozilla Firefox\firefox.exe", "")
            .file(
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                "",
            )
            .probe(PROBE_WIN, "MSEdgeHTM");
        let found = detect(Os::Windows, &host);
        let edge = found.iter().find(|browser| browser.name == "Edge").unwrap();
        assert!(edge.default);
        assert_eq!(
            edge.program,
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
        );
        let firefox = found
            .iter()
            .find(|browser| browser.name == "Firefox")
            .unwrap();
        assert!(!firefox.default);

        let opened = launch_command(Os::Windows, &host, "firefox", "default-release", URL).unwrap();
        assert_eq!(opened.program, firefox.program);
        assert_eq!(opened.args, vec!["-P", "default-release", "-new-tab", URL]);

        let hashed = MapHost::new()
            .env("ProgramFiles", r"C:\Program Files")
            .file(r"C:\Program Files\Mozilla Firefox\firefox.exe", "")
            .probe(PROBE_WIN, "FirefoxURL-308046B0AF4A39CB");
        let found = detect(Os::Windows, &hashed);
        assert!(found[0].default);
    }

    #[test]
    fn a_snap_firefox_keeps_the_env_wrapper_and_one_url_argument() {
        let desktop = "\
[Desktop Entry]
Name=Firefox
Exec=env BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/firefox_firefox.desktop /snap/bin/firefox %u
Type=Application
MimeType=x-scheme-handler/https;
";
        let host = MapHost::new()
            .env("HOME", "/home/mint")
            .env("PATH", "/usr/bin")
            .file("/usr/share/applications/firefox_firefox.desktop", desktop)
            .file("/usr/bin/env", "");
        let opened = launch_command(Os::Linux, &host, "Firefox", "", URL).unwrap();
        assert_eq!(opened.program, "/usr/bin/env");
        assert_eq!(
            opened.args,
            vec![
                "BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/firefox_firefox.desktop",
                "/snap/bin/firefox",
                "-new-tab",
                URL,
            ]
        );
        assert!(opened.fallback.is_none());
        assert!(!opened.system_default);
        assert!(opened.args.iter().all(|arg| arg != "%u"));
    }

    #[test]
    fn a_missing_browser_on_every_os_falls_back_without_a_shell() {
        let host = MapHost::new();
        let cases = [
            (Os::Linux, "xdg-open"),
            (Os::Macos, "/usr/bin/open"),
            (Os::Windows, "rundll32"),
        ];
        for (os, program) in cases {
            let plan = launch_command(os, &host, "Firefox", "", URL).unwrap();
            assert_eq!(plan.program, program, "{os:?}");
            assert!(plan.args.iter().any(|arg| arg == URL), "{os:?}");
            assert!(plan.system_default);
            assert!(plan.fallback.unwrap().contains("Firefox"));
            assert!(!plan.program.contains("cmd"));
            assert!(plan.args.iter().all(|arg| arg != "start"));
        }
    }

    #[test]
    fn a_profile_or_a_browser_name_that_could_be_a_flag_is_refused() {
        let host = mint_host();
        let refused = launch_command(Os::Linux, &host, "Firefox", "a;rm", URL).unwrap_err();
        assert!(refused.contains("profile"));
        assert!(launch_command(Os::Linux, &host, "Firefox", "-sneaky", URL).is_err());
        assert!(launch_command(Os::Linux, &host, "firefox;rm", "", URL).is_err());
        assert!(launch_command(Os::Linux, &host, "", "", URL).is_err());
    }

    #[test]
    fn a_browser_choice_is_a_name_or_a_name_and_profile() {
        let name: BrowserChoice = serde_json::from_str("\"Firefox\"").unwrap();
        assert_eq!(name.name_and_profile(), ("Firefox", ""));
        let detailed: BrowserChoice =
            serde_json::from_str(r#"{"name":"Firefox","profile":"default-release"}"#).unwrap();
        assert_eq!(detailed.name_and_profile(), ("Firefox", "default-release"));
        let alias: BrowserChoice =
            serde_json::from_str(r#"{"browser":"Chrome","profile":"Default"}"#).unwrap();
        assert_eq!(alias.name_and_profile(), ("Chrome", "Default"));
    }

    #[test]
    fn reg_and_launch_services_parsers_read_the_handler_line() {
        let reg = "\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice
    ProgId    REG_SZ    MSEdgeHTM
";
        assert_eq!(parse_reg_progid(reg).as_deref(), Some("MSEdgeHTM"));
        let plist = r#"{
            "LSHandlers": [
                {"LSHandlerURLScheme": "http", "LSHandlerRoleAll": "com.google.Chrome"},
                {"LSHandlerURLScheme": "https", "LSHandlerRoleAll": "org.mozilla.firefox"}
            ]
        }"#;
        assert_eq!(
            parse_launch_services(plist).as_deref(),
            Some("org.mozilla.firefox")
        );
    }
}
