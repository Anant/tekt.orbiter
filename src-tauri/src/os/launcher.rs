//! Model-free application launch (N14). Resolution is deterministic: a query is sanitised, scored
//! against a catalog, and a tie is refused rather than guessed. Platform backends live under
//! `os/<platform>/`; this file names no OS crate.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MAX_QUERY_LEN: usize = 128;
pub const CATALOG_CAP: usize = 4096;
/// How long a caller waits for a launched application to show a window.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(5);
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(2);

const MIN_SCORE: u32 = 400;

/// Spoken and typed shortcuts. The canonical name is what the catalog is matched against.
const ALIASES: &[(&str, &str)] = &[
    ("notepad", "notepad"),
    ("chrome", "google chrome"),
    ("google chrome", "google chrome"),
    ("vs code", "visual studio code"),
    ("vscode", "visual studio code"),
    ("code", "visual studio code"),
    ("visual studio code", "visual studio code"),
    ("slack", "slack"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub info: AppInfo,
    /// Absolute path, desktop id, or `.app` bundle. Never interpolated into a shell.
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    EmptyQuery,
    QueryTooLong,
    UnsafeQuery,
    NotFound(String),
    Ambiguous {
        query: String,
        candidates: Vec<String>,
    },
    Timeout,
    /// Stopped before anything was started.
    Cancelled,
    Unsupported(&'static str),
    Backend(String),
}

/// Asked last, right before the platform is told to act. Reading a catalog or a window list takes
/// long enough for the user to press Stop.
pub type Go<'a> = &'a dyn Fn() -> bool;

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyQuery => write!(f, "the application name is empty"),
            Self::QueryTooLong => write!(
                f,
                "the application name is longer than {MAX_QUERY_LEN} characters"
            ),
            Self::UnsafeQuery => write!(
                f,
                "the application name contains characters that are not allowed"
            ),
            Self::NotFound(q) => write!(f, "no installed application matches {q:?}"),
            Self::Ambiguous { query, candidates } => {
                write!(
                    f,
                    "{query:?} matches more than one application: {}",
                    candidates.join(", ")
                )
            }
            Self::Timeout => write!(f, "the application catalog or launch timed out"),
            Self::Cancelled => write!(f, "stopped before the application was started"),
            Self::Unsupported(why) => write!(f, "{why}"),
            Self::Backend(why) => write!(f, "{why}"),
        }
    }
}

pub trait AppLauncher: Send + Sync {
    fn list(&self) -> Result<Vec<AppInfo>, LaunchError>;
    fn resolve(&self, query: &str) -> Result<AppInfo, LaunchError>;
    /// Starts exactly this application. One that left the catalog is `NotFound`; it is never
    /// matched again by name.
    fn launch_app(&self, app: &AppInfo, go: Go<'_>) -> Result<(), LaunchError>;
    fn launch(&self, query: &str) -> Result<AppInfo, LaunchError> {
        let app = self.resolve(query)?;
        self.launch_app(&app, &|| true)?;
        Ok(app)
    }
}

pub fn native() -> Option<Box<dyn AppLauncher>> {
    super::windows::app_launcher()
        .or_else(super::linux::app_launcher)
        .or_else(super::macos::app_launcher)
}

pub fn sanitize_query(query: &str) -> Result<String, LaunchError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(LaunchError::EmptyQuery);
    }
    if trimmed.chars().count() > MAX_QUERY_LEN {
        return Err(LaunchError::QueryTooLong);
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LaunchError::UnsafeQuery);
    }
    if trimmed.contains("..") || trimmed.contains(REFUSED) {
        return Err(LaunchError::UnsafeQuery);
    }
    Ok(trimmed.to_string())
}

const REFUSED: [char; 9] = ['/', '\\', ';', '|', '&', '$', '`', '<', '>'];

/// An installed app's own name in a form `sanitize_query` accepts: once an app is started, its
/// window is found by asking for this name. `Films & TV` is also what nobody says out loud.
pub fn spoken_name(shown: &str) -> String {
    let words: String = shown
        .replace('&', " and ")
        .replace("..", " ")
        .chars()
        .map(|c| {
            if c.is_control() || REFUSED.contains(&c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut name = String::new();
    for word in words.split_whitespace() {
        if name.chars().count() + 1 + word.chars().count() > MAX_QUERY_LEN {
            break;
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(word);
    }
    name
}

/// `+` and `#` stay: they are the whole difference between Notepad and Notepad++. Speech and Linux
/// window classes spell the first one out. Letters of every script stay: Windows shows an app's name
/// in the user's language, and dropping them would leave most of the Start menu with no name at all.
pub fn normalize_name(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            // Lowercased alone it keeps its dot as a second, combining character that no `i`
            // written in lowercase has.
            if c == '\u{130}' {
                'i'
            } else if c.is_alphanumeric() || SUFFIXES.contains(&c) {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" plus plus", "++")
        .replace(" ++", "++")
}

const SUFFIXES: [char; 2] = ['+', '#'];

pub fn canonical_query(query: &str) -> String {
    let normalized = normalize_name(query);
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == normalized)
        .map(|(_, canon)| (*canon).to_string())
        .unwrap_or(normalized)
}

fn tokens(s: &str) -> Vec<&str> {
    s.split_whitespace().filter(|t| !t.is_empty()).collect()
}

fn score_against(query: &str, candidate: &str) -> u32 {
    if query.is_empty() || candidate.is_empty() {
        return 0;
    }
    if query == candidate {
        return 1000;
    }
    // Asking for Notepad++ is never answered by Notepad, even when nothing else is installed.
    let another = query
        .strip_prefix(candidate)
        .is_some_and(|rest| rest.starts_with(SUFFIXES));
    if another {
        return 0;
    }
    if candidate.starts_with(query) || query.starts_with(candidate) {
        return 800 + (query.len().min(candidate.len()) as u32).min(50);
    }
    let q = tokens(query);
    let c = tokens(candidate);
    if !q.is_empty()
        && q.iter()
            .all(|t| c.iter().any(|u| u == t || u.starts_with(t)))
    {
        return 600;
    }
    if candidate.contains(query) {
        return 400;
    }
    0
}

pub fn score_app(query: &str, app: &AppInfo) -> u32 {
    let q = canonical_query(query);
    let mut best = score_against(&q, &canonical_query(&app.name));
    best = best.max(score_against(&q, &normalize_name(&app.name)));
    best = best.max(score_against(
        &normalize_name(query),
        &normalize_name(&app.name),
    ));
    for alias in &app.aliases {
        best = best.max(score_against(&q, &canonical_query(alias)));
        best = best.max(score_against(
            &normalize_name(query),
            &normalize_name(alias),
        ));
    }
    best
}

/// Unique best match at or above `MIN_SCORE`. Equal scores are `Ambiguous`.
pub fn resolve_app<'a>(query: &str, catalog: &'a [AppInfo]) -> Result<&'a AppInfo, LaunchError> {
    let query = sanitize_query(query)?;
    let mut ranked: Vec<(u32, &AppInfo)> = catalog
        .iter()
        .map(|app| (score_app(&query, app), app))
        .filter(|(score, _)| *score >= MIN_SCORE)
        .collect();
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    let Some((best, winner)) = ranked.first().copied() else {
        return Err(LaunchError::NotFound(query));
    };
    let tied: Vec<String> = ranked
        .iter()
        .filter(|(score, app)| *score == best && app.id != winner.id)
        .map(|(_, app)| app.name.clone())
        .collect();
    if !tied.is_empty() {
        let mut candidates = vec![winner.name.clone()];
        candidates.extend(tied);
        candidates.sort();
        candidates.dedup();
        return Err(LaunchError::Ambiguous { query, candidates });
    }
    Ok(winner)
}

pub fn resolve_installed<'a>(
    query: &str,
    catalog: &'a [InstalledApp],
) -> Result<&'a InstalledApp, LaunchError> {
    let infos: Vec<AppInfo> = catalog.iter().map(|a| a.info.clone()).collect();
    let winner = resolve_app(query, &infos)?;
    catalog
        .iter()
        .find(|a| a.info.id == winner.id)
        .ok_or_else(|| LaunchError::NotFound(query.trim().to_string()))
}

fn exactly<'a>(
    app: &AppInfo,
    catalog: &'a [InstalledApp],
) -> Result<&'a InstalledApp, LaunchError> {
    catalog
        .iter()
        .find(|installed| installed.info == *app)
        .ok_or_else(|| LaunchError::NotFound(app.name.clone()))
}

/// Desktop `Exec` without a shell. Field codes (`%f`, `%U`, …) are dropped.
pub fn parse_desktop_exec(exec: &str) -> Result<Vec<String>, LaunchError> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut chars = exec.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), '\\') => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            (None, '\\') => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        return Err(LaunchError::Backend(
            "desktop Exec has an unclosed quote".into(),
        ));
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args.retain(|a| !is_desktop_field_code(a));
    if args.is_empty() {
        return Err(LaunchError::Backend("desktop Exec is empty".into()));
    }
    if args.iter().any(|a| {
        a.chars()
            .any(|c| matches!(c, ';' | '|' | '&' | '$' | '`' | '<' | '>'))
    }) {
        return Err(LaunchError::UnsafeQuery);
    }
    if args[0].contains("..") {
        return Err(LaunchError::UnsafeQuery);
    }
    Ok(args)
}

fn is_desktop_field_code(arg: &str) -> bool {
    let b = arg.as_bytes();
    b.len() == 2 && b[0] == b'%' && b[1].is_ascii_alphabetic()
}

pub fn parse_desktop_entry(text: &str) -> Option<(String, String, Vec<String>)> {
    let mut in_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut hidden = false;
    let mut no_display = false;
    let mut kind = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line.eq_ignore_ascii_case("[Desktop Entry]");
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Type" => kind = Some(v.trim().to_string()),
            "Name" if name.is_none() => name = Some(v.trim().to_string()),
            "Exec" => exec = Some(v.trim().to_string()),
            "Hidden" => hidden = v.trim().eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = v.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if hidden || no_display {
        return None;
    }
    if kind.as_deref().is_some_and(|k| k != "Application") {
        return None;
    }
    Some((name?, exec?, Vec::new()))
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        let exe = dir.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(exe);
        }
    }
    None
}

/// Starts an application and leaves it running. No timeout applies: the child is the user's app.
pub fn spawn_argv(program: &Path, args: &[String]) -> Result<(), LaunchError> {
    if program.as_os_str().is_empty() {
        return Err(LaunchError::Backend("launch program is empty".into()));
    }
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| LaunchError::Backend(format!("could not start {}: {e}", program.display())))?;
    reap_later(child);
    Ok(())
}

pub fn run_argv(program: &Path, args: &[&str], timeout: Duration) -> Result<String, LaunchError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| LaunchError::Backend(format!("could not start {}: {e}", program.display())))?;
    let status = wait_child(&mut child, timeout)?;
    let mut stdout = String::new();
    if let Some(mut out) = child.stdout.take() {
        use std::io::Read;
        let _ = out.read_to_string(&mut stdout);
    }
    if !status.success() {
        return Err(LaunchError::Backend(format!(
            "{} exited {}",
            program.display(),
            status.code().unwrap_or(-1)
        )));
    }
    Ok(stdout)
}

fn wait_child(
    child: &mut Child,
    timeout: Duration,
) -> Result<std::process::ExitStatus, LaunchError> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(LaunchError::Timeout);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(LaunchError::Backend(e.to_string())),
        }
    }
}

/// Waits so the exited child leaves no zombie. Never `wait_child`: that kills at its deadline.
fn reap_later(mut child: Child) {
    let _ = std::thread::Builder::new()
        .name("orbit-launch".into())
        .spawn(move || {
            let _ = child.wait();
        });
}

pub fn deadline_passed(start: Instant, timeout: Duration) -> bool {
    start.elapsed() >= timeout
}

/// In-memory launcher for tests. Records every successful launch.
pub struct FakeAppLauncher {
    catalog: Vec<InstalledApp>,
    launched: Mutex<Vec<String>>,
    fail: Option<LaunchError>,
}

impl FakeAppLauncher {
    pub fn with_defaults() -> Self {
        Self::from_names(&[
            ("notepad", "Notepad"),
            ("chrome", "Google Chrome"),
            ("code", "Visual Studio Code"),
            ("slack", "Slack"),
        ])
    }

    pub fn from_names(apps: &[(&str, &str)]) -> Self {
        let catalog = apps
            .iter()
            .map(|(id, name)| InstalledApp {
                info: AppInfo {
                    id: (*id).into(),
                    name: (*name).into(),
                    aliases: default_aliases(name),
                },
                target: format!("/fake/{id}"),
            })
            .collect();
        Self {
            catalog,
            launched: Mutex::new(Vec::new()),
            fail: None,
        }
    }

    pub fn failing(error: LaunchError) -> Self {
        let mut fake = Self::with_defaults();
        fake.fail = Some(error);
        fake
    }

    pub fn launched(&self) -> Vec<String> {
        self.launched.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

fn default_aliases(name: &str) -> Vec<String> {
    match normalize_name(name).as_str() {
        "google chrome" => vec!["Chrome".into()],
        "visual studio code" => vec!["VS Code".into(), "VSCode".into(), "Code".into()],
        _ => Vec::new(),
    }
}

impl AppLauncher for FakeAppLauncher {
    fn list(&self) -> Result<Vec<AppInfo>, LaunchError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        Ok(self.catalog.iter().map(|a| a.info.clone()).collect())
    }

    fn resolve(&self, query: &str) -> Result<AppInfo, LaunchError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        Ok(resolve_installed(query, &self.catalog)?.info.clone())
    }

    fn launch_app(&self, app: &AppInfo, go: Go<'_>) -> Result<(), LaunchError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        exactly(app, &self.catalog)?;
        if !go() {
            return Err(LaunchError::Cancelled);
        }
        if let Ok(mut launched) = self.launched.lock() {
            launched.push(app.id.clone());
        }
        Ok(())
    }
}

/// Collects installed apps from several places that list the same ones. The first entry with a name
/// keeps it: two entries with one name would make every request for that app a tie.
#[derive(Default)]
pub struct Catalog {
    apps: Vec<InstalledApp>,
    ids: HashSet<String>,
    names: HashSet<String>,
    targets: HashSet<String>,
}

impl Catalog {
    pub fn is_full(&self) -> bool {
        self.apps.len() >= CATALOG_CAP
    }

    pub fn add(&mut self, id: &str, name: &str, target: impl Into<String>) {
        let (name, target) = (spoken_name(name), target.into());
        let key = canonical_query(&name);
        if self.is_full()
            || key.is_empty()
            || self.ids.contains(id)
            || self.names.contains(&key)
            || self.targets.contains(&target)
        {
            return;
        }
        self.ids.insert(id.into());
        self.names.insert(key);
        self.targets.insert(target.clone());
        self.apps.push(InstalledApp {
            info: app_info(id, name),
            target,
        });
    }

    pub fn finish(mut self) -> Vec<InstalledApp> {
        self.apps
            .sort_by(|a, b| (&a.info.name, &a.info.id).cmp(&(&b.info.name, &b.info.id)));
        self.apps
    }
}

pub struct CatalogLauncher<B> {
    backend: B,
}

pub trait LaunchBackend: Send + Sync {
    fn catalog(&self) -> Result<Vec<InstalledApp>, LaunchError>;
    fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError>;
}

impl<B: LaunchBackend> CatalogLauncher<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }
}

impl<B: LaunchBackend> AppLauncher for CatalogLauncher<B> {
    fn list(&self) -> Result<Vec<AppInfo>, LaunchError> {
        Ok(self
            .backend
            .catalog()?
            .into_iter()
            .map(|a| a.info)
            .collect())
    }

    fn resolve(&self, query: &str) -> Result<AppInfo, LaunchError> {
        Ok(resolve_installed(query, &self.backend.catalog()?)?
            .info
            .clone())
    }

    fn launch_app(&self, app: &AppInfo, go: Go<'_>) -> Result<(), LaunchError> {
        let catalog = self.backend.catalog()?;
        let installed = exactly(app, &catalog)?;
        if !go() {
            return Err(LaunchError::Cancelled);
        }
        self.backend.spawn(installed)
    }
}

pub fn app_info(id: impl Into<String>, name: impl Into<String>) -> AppInfo {
    let name = name.into();
    AppInfo {
        aliases: default_aliases(&name),
        id: id.into(),
        name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<AppInfo> {
        FakeAppLauncher::with_defaults().list().unwrap()
    }

    #[test]
    fn resolves_spoken_names_exactly() {
        let cat = catalog();
        assert_eq!(resolve_app("Notepad", &cat).unwrap().id, "notepad");
        assert_eq!(resolve_app("Chrome", &cat).unwrap().id, "chrome");
        assert_eq!(resolve_app("VS Code", &cat).unwrap().id, "code");
        assert_eq!(resolve_app("Slack", &cat).unwrap().id, "slack");
        assert_eq!(resolve_app("vscode", &cat).unwrap().id, "code");
    }

    #[test]
    fn fuzzy_prefix_is_deterministic() {
        let cat = catalog();
        assert_eq!(resolve_app("note", &cat).unwrap().id, "notepad");
        assert_eq!(resolve_app("chro", &cat).unwrap().id, "chrome");
    }

    #[test]
    fn punctuation_that_names_another_app_is_kept() {
        let both = [app_info("notepad", "Notepad"), app_info("npp", "Notepad++")];
        for (query, id) in [
            ("Notepad", "notepad"),
            ("notepad", "notepad"),
            ("Notepad++", "npp"),
            ("notepad ++", "npp"),
            ("Notepad plus plus", "npp"),
        ] {
            assert_eq!(resolve_app(query, &both).unwrap().id, id, "{query}");
        }
        for (query, only) in [
            ("Notepad++", "Notepad"),
            ("C#", "C"),
            ("Notepad++ 8", "Notepad"),
        ] {
            assert!(
                matches!(
                    resolve_app(query, &[app_info("only", only)]),
                    Err(LaunchError::NotFound(_))
                ),
                "{query} was answered by {only}"
            );
        }
    }

    struct Slow<'a>(&'a std::sync::atomic::AtomicBool, Mutex<Vec<String>>);
    impl LaunchBackend for Slow<'_> {
        fn catalog(&self) -> Result<Vec<InstalledApp>, LaunchError> {
            // The user presses Stop while the catalog is being read.
            self.0.store(true, std::sync::atomic::Ordering::Release);
            Ok(vec![InstalledApp {
                info: app_info("notepad", "Notepad"),
                target: "/fake/notepad".into(),
            }])
        }
        fn spawn(&self, app: &InstalledApp) -> Result<(), LaunchError> {
            self.1.lock().unwrap().push(app.info.id.clone());
            Ok(())
        }
    }

    #[test]
    fn stop_during_the_catalog_scan_starts_nothing() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let stopped = AtomicBool::new(false);
        let launcher = CatalogLauncher::new(Slow(&stopped, Mutex::default()));
        let app = app_info("notepad", "Notepad");
        assert_eq!(
            launcher.launch_app(&app, &|| !stopped.load(Ordering::Acquire)),
            Err(LaunchError::Cancelled)
        );
        assert!(launcher.backend.1.lock().unwrap().is_empty());
        assert!(matches!(
            launcher.launch_app(&app_info("other", "Notepad"), &|| true),
            Err(LaunchError::NotFound(_))
        ));
        launcher.launch_app(&app, &|| true).unwrap();
        assert_eq!(*launcher.backend.1.lock().unwrap(), ["notepad"]);
    }

    #[test]
    fn a_tie_is_refused() {
        let cat = vec![
            app_info("chrome", "Google Chrome"),
            app_info("chromium", "Chromium"),
        ];
        match resolve_app("chrom", &cat) {
            Err(LaunchError::Ambiguous { candidates, .. }) => {
                assert!(candidates.iter().any(|c| c.contains("Chrome")));
                assert!(candidates.iter().any(|c| c.contains("Chromium")));
            }
            other => panic!("expected Ambiguous, got {other:?}"),
        }
    }

    #[test]
    fn rejects_injection_and_paths() {
        let fake = FakeAppLauncher::with_defaults();
        for q in [
            "",
            "   ",
            "notepad; calc",
            "notepad && calc",
            "$(reboot)",
            "../Windows/System32/cmd.exe",
            "C:\\Windows\\notepad.exe",
            "foo/bar",
            "note\npad",
        ] {
            assert!(fake.launch(q).is_err(), "{q:?} should be refused");
        }
        assert!(fake.launched().is_empty());
    }

    #[test]
    fn fake_records_launches() {
        let fake = FakeAppLauncher::with_defaults();
        fake.launch("Chrome").unwrap();
        fake.launch("VS Code").unwrap();
        assert_eq!(fake.launched(), vec!["chrome", "code"]);
    }

    #[test]
    fn desktop_exec_drops_field_codes_and_keeps_quoted_args() {
        let args = parse_desktop_exec(r#"/usr/bin/google-chrome-stable --new-window %U"#).unwrap();
        assert_eq!(args, vec!["/usr/bin/google-chrome-stable", "--new-window"]);
        let args = parse_desktop_exec(r#"code --goto "file name""#).unwrap();
        assert_eq!(args[0], "code");
        assert_eq!(args[2], "file name");
        assert!(parse_desktop_exec("foo; rm -rf /").is_err());
    }

    #[test]
    fn desktop_entry_skips_hidden_and_nodisplay() {
        let visible = "[Desktop Entry]\nType=Application\nName=Slack\nExec=slack %U\n";
        assert_eq!(parse_desktop_entry(visible).unwrap().0, "Slack");
        let hidden = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n";
        assert!(parse_desktop_entry(hidden).is_none());
        let nodisplay = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n";
        assert!(parse_desktop_entry(nodisplay).is_none());
    }

    #[test]
    fn a_name_listed_twice_is_one_app() {
        let mut catalog = Catalog::default();
        catalog.add("paint-box", "Paint Box", "/start/Paint Box.lnk");
        catalog.add("paintbox", "PAINT BOX", "/program/paintbox.exe");
        catalog.add("paint-box", "Other", "/other");
        catalog.add("copy", "Copy", "/start/Paint Box.lnk");
        catalog.add("paint-box++", "Paint Box++", "/program/plus.exe");
        let apps = catalog.finish();
        assert_eq!(apps.len(), 2, "{apps:?}");
        let found = |query| &resolve_installed(query, &apps).unwrap().target;
        assert_eq!(found("paint box"), "/start/Paint Box.lnk");
        assert_eq!(found("paint box++"), "/program/plus.exe");
    }

    #[test]
    fn an_installed_apps_name_can_always_be_asked_for() {
        let long = "word ".repeat(60);
        for (shown, spoken) in [
            ("Films & TV", "Films and TV"),
            ("R&D", "R and D"),
            ("Input/Output <beta>", "Input Output beta"),
            ("Wait... what", "Wait . what"),
            ("  Two   spaces ", "Two spaces"),
        ] {
            assert_eq!(spoken_name(shown), spoken);
        }
        for shown in ["Films & TV", "a....b", "C:\\x;y|z$`", "tab\there", &long] {
            let name = spoken_name(shown);
            assert_eq!(sanitize_query(&name), Ok(name.clone()), "{shown}");
        }
        assert_eq!(spoken_name(" & "), "and");
        assert_eq!(spoken_name("\n"), "");
    }

    #[test]
    fn a_name_in_any_script_is_found() {
        let apps = [
            app_info("a", "Калькулятор"),
            app_info("b", "電卓"),
            app_info("c", "Météo"),
        ];
        for (query, id) in [("калькулятор", "a"), ("電卓", "b"), ("météo", "c")] {
            assert_eq!(resolve_app(query, &apps).unwrap().id, id, "{query}");
        }
    }

    #[test]
    fn a_turkish_name_is_found_in_either_case() {
        let apps = [
            app_info("a", "Hesap Makinesi"),
            app_info("b", "İnternet Radyosu"),
        ];
        for (query, id) in [
            ("HESAP MAKİNESİ", "a"),
            ("hesap makinesi", "a"),
            ("Hesap Makinesi", "a"),
            ("İNTERNET RADYOSU", "b"),
            ("internet radyosu", "b"),
        ] {
            assert_eq!(resolve_app(query, &apps).unwrap().id, id, "{query}");
        }
    }

    #[test]
    fn unknown_name_is_not_found() {
        let cat = catalog();
        assert!(matches!(
            resolve_app("Definitely Not Installed", &cat),
            Err(LaunchError::NotFound(_))
        ));
    }
}
