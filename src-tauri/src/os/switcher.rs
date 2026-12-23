//! Model-free window switching (N14). Matching uses application identity, not window titles:
//! titles hold message and document text. A tie is refused rather than guessed.

use super::launcher::{self, resolve_app, sanitize_query, AppInfo, Go, LaunchError};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Mutex;
use std::time::Duration;

pub const SWITCH_TIMEOUT: Duration = Duration::from_secs(2);
pub const WINDOW_CAP: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub app_id: String,
    pub app_name: String,
    pub pid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchError {
    Launch(LaunchError),
    NotFound(String),
    Ambiguous {
        query: String,
        candidates: Vec<String>,
    },
    Timeout,
    /// Stopped before any window was switched to.
    Cancelled,
    Unsupported(&'static str),
    Backend(String),
}

impl fmt::Display for SwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Launch(e) => write!(f, "{e}"),
            Self::NotFound(q) => write!(f, "no running window matches {q:?}"),
            Self::Ambiguous { query, candidates } => {
                write!(
                    f,
                    "{query:?} matches more than one window: {}",
                    candidates.join(", ")
                )
            }
            Self::Timeout => write!(f, "listing or focusing a window timed out"),
            Self::Cancelled => write!(f, "stopped before the window was switched to"),
            Self::Unsupported(why) => write!(f, "{why}"),
            Self::Backend(why) => write!(f, "{why}"),
        }
    }
}

impl From<LaunchError> for SwitchError {
    fn from(value: LaunchError) -> Self {
        match value {
            LaunchError::Timeout => Self::Timeout,
            LaunchError::Cancelled => Self::Cancelled,
            LaunchError::Unsupported(s) => Self::Unsupported(s),
            LaunchError::Backend(s) => Self::Backend(s),
            other => Self::Launch(other),
        }
    }
}

pub trait WindowSwitcher: Send + Sync {
    fn list(&self) -> Result<Vec<WindowInfo>, SwitchError>;
    fn resolve(&self, query: &str) -> Result<WindowInfo, SwitchError>;
    fn focus(&self, query: &str) -> Result<WindowInfo, SwitchError>;
    /// Focuses exactly this window. A window that closed, or whose id now belongs to another
    /// process, is `NotFound`; it is never matched again by name.
    fn focus_window(&self, window: &WindowInfo, go: Go<'_>) -> Result<(), SwitchError>;
}

pub fn native() -> Option<Box<dyn WindowSwitcher>> {
    super::windows::window_switcher()
        .or_else(super::linux::window_switcher)
        .or_else(super::macos::window_switcher)
}

pub fn resolve_window<'a>(
    query: &str,
    windows: &'a [WindowInfo],
) -> Result<&'a WindowInfo, SwitchError> {
    let query = sanitize_query(query)?;
    let catalog: Vec<AppInfo> = windows
        .iter()
        .map(|w| AppInfo {
            id: format!("{}:{}", w.app_id, w.id),
            name: w.app_name.clone(),
            aliases: vec![w.app_id.clone()],
        })
        .collect();
    match resolve_app(&query, &catalog) {
        Ok(winner) => windows
            .iter()
            .find(|w| format!("{}:{}", w.app_id, w.id) == winner.id)
            .ok_or(SwitchError::NotFound(query)),
        Err(LaunchError::NotFound(_)) => Err(SwitchError::NotFound(query)),
        Err(LaunchError::Ambiguous { query, .. }) => {
            let mut candidates: Vec<String> = windows
                .iter()
                .filter(|w| {
                    resolve_app(
                        &query,
                        &[AppInfo {
                            id: format!("{}:{}", w.app_id, w.id),
                            name: w.app_name.clone(),
                            aliases: vec![w.app_id.clone()],
                        }],
                    )
                    .is_ok()
                })
                .map(|w| format!("{} ({})", w.app_name, w.id))
                .collect();
            candidates.sort();
            Err(SwitchError::Ambiguous { query, candidates })
        }
        Err(other) => Err(other.into()),
    }
}

fn still_open(window: &WindowInfo, windows: &[WindowInfo]) -> Result<(), SwitchError> {
    if windows.contains(window) {
        return Ok(());
    }
    Err(SwitchError::NotFound(window.app_name.clone()))
}

pub struct FakeWindowSwitcher {
    windows: Vec<WindowInfo>,
    focused: Mutex<Option<u64>>,
    fail: Option<SwitchError>,
}

impl FakeWindowSwitcher {
    pub fn with_defaults() -> Self {
        Self {
            windows: vec![
                WindowInfo {
                    id: 1,
                    app_id: "notepad".into(),
                    app_name: "Notepad".into(),
                    pid: 11,
                },
                WindowInfo {
                    id: 2,
                    app_id: "chrome".into(),
                    app_name: "Google Chrome".into(),
                    pid: 22,
                },
                WindowInfo {
                    id: 3,
                    app_id: "code".into(),
                    app_name: "Visual Studio Code".into(),
                    pid: 33,
                },
                WindowInfo {
                    id: 4,
                    app_id: "slack".into(),
                    app_name: "Slack".into(),
                    pid: 44,
                },
            ],
            focused: Mutex::new(None),
            fail: None,
        }
    }

    pub fn two_chromes() -> Self {
        Self {
            windows: vec![
                WindowInfo {
                    id: 2,
                    app_id: "chrome".into(),
                    app_name: "Google Chrome".into(),
                    pid: 22,
                },
                WindowInfo {
                    id: 5,
                    app_id: "chrome".into(),
                    app_name: "Google Chrome".into(),
                    pid: 23,
                },
            ],
            focused: Mutex::new(None),
            fail: None,
        }
    }

    pub fn focused(&self) -> Option<u64> {
        self.focused.lock().ok().and_then(|g| *g)
    }
}

impl WindowSwitcher for FakeWindowSwitcher {
    fn list(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        Ok(self.windows.clone())
    }

    fn resolve(&self, query: &str) -> Result<WindowInfo, SwitchError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        Ok(resolve_window(query, &self.windows)?.clone())
    }

    fn focus(&self, query: &str) -> Result<WindowInfo, SwitchError> {
        let window = self.resolve(query)?;
        if let Ok(mut focused) = self.focused.lock() {
            *focused = Some(window.id);
        }
        Ok(window)
    }

    fn focus_window(&self, window: &WindowInfo, go: Go<'_>) -> Result<(), SwitchError> {
        still_open(window, &self.list()?)?;
        if !go() {
            return Err(SwitchError::Cancelled);
        }
        if let Ok(mut focused) = self.focused.lock() {
            *focused = Some(window.id);
        }
        Ok(())
    }
}

pub struct CatalogSwitcher<B> {
    backend: B,
}

pub trait SwitchBackend: Send + Sync {
    fn windows(&self) -> Result<Vec<WindowInfo>, SwitchError>;
    fn focus_window(&self, window: &WindowInfo) -> Result<(), SwitchError>;
}

impl<B: SwitchBackend> CatalogSwitcher<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }
}

impl<B: SwitchBackend> WindowSwitcher for CatalogSwitcher<B> {
    fn list(&self) -> Result<Vec<WindowInfo>, SwitchError> {
        self.backend.windows()
    }

    fn resolve(&self, query: &str) -> Result<WindowInfo, SwitchError> {
        Ok(resolve_window(query, &self.backend.windows()?)?.clone())
    }

    fn focus(&self, query: &str) -> Result<WindowInfo, SwitchError> {
        let window = resolve_window(query, &self.backend.windows()?)?.clone();
        self.backend.focus_window(&window)?;
        Ok(window)
    }

    fn focus_window(&self, window: &WindowInfo, go: Go<'_>) -> Result<(), SwitchError> {
        still_open(window, &self.backend.windows()?)?;
        if !go() {
            return Err(SwitchError::Cancelled);
        }
        self.backend.focus_window(window)
    }
}

pub fn display_name_for_app_id(app_id: &str) -> String {
    let stem = launcher::normalize_name(app_id);
    match stem.as_str() {
        "chrome" | "google chrome" | "chrome exe" => "Google Chrome".into(),
        "code" | "code exe" => "Visual Studio Code".into(),
        "notepad" | "notepad exe" => "Notepad".into(),
        "slack" | "slack exe" => "Slack".into(),
        _ => app_id
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(app_id)
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_by_spoken_app_name() {
        let fake = FakeWindowSwitcher::with_defaults();
        assert_eq!(fake.focus("Chrome").unwrap().id, 2);
        assert_eq!(fake.focused(), Some(2));
        assert_eq!(fake.focus("Notepad").unwrap().app_id, "notepad");
        assert_eq!(fake.focus("VS Code").unwrap().id, 3);
        assert_eq!(fake.focus("Slack").unwrap().id, 4);
    }

    #[test]
    fn two_windows_of_the_same_app_are_ambiguous() {
        let fake = FakeWindowSwitcher::two_chromes();
        match fake.focus("Chrome") {
            Err(SwitchError::Ambiguous { candidates, .. }) => {
                assert_eq!(candidates.len(), 2);
                assert!(candidates.iter().any(|c| c.contains("(2)")));
                assert!(candidates.iter().any(|c| c.contains("(5)")));
            }
            other => panic!("expected Ambiguous, got {other:?}"),
        }
        assert_eq!(fake.focused(), None);
    }

    #[test]
    fn rejects_injection() {
        let fake = FakeWindowSwitcher::with_defaults();
        assert!(fake.focus("chrome; rm -rf /").is_err());
        assert!(fake.focus("../chrome").is_err());
        assert_eq!(fake.focused(), None);
    }

    #[test]
    fn an_exact_window_is_focused_even_when_its_name_is_a_tie() {
        let fake = FakeWindowSwitcher::two_chromes();
        let second = fake.list().unwrap()[1].clone();
        fake.focus_window(&second, &|| true).unwrap();
        assert_eq!(fake.focused(), Some(5));
        let reused = WindowInfo { pid: 99, ..second };
        assert!(matches!(
            fake.focus_window(&reused, &|| true),
            Err(SwitchError::NotFound(_))
        ));
    }

    #[test]
    fn stop_while_windows_are_listed_switches_to_nothing() {
        let fake = FakeWindowSwitcher::with_defaults();
        let window = fake.list().unwrap()[0].clone();
        assert_eq!(
            fake.focus_window(&window, &|| false),
            Err(SwitchError::Cancelled)
        );
        assert_eq!(fake.focused(), None);
    }

    #[test]
    fn an_open_notepad_is_not_notepad_plus_plus() {
        let window = |id, app_id: &str| WindowInfo {
            id,
            app_id: app_id.into(),
            app_name: display_name_for_app_id(app_id),
            pid: id as u32,
        };
        let (plain, plus) = (window(1, "notepad.exe"), window(2, "notepad++.exe"));
        assert_eq!(
            (plain.app_name.as_str(), plus.app_name.as_str()),
            ("Notepad", "notepad++")
        );
        let both = [plain.clone(), plus];
        assert_eq!(resolve_window("Notepad++", &both).unwrap().id, 2);
        assert_eq!(resolve_window("Notepad", &both).unwrap().id, 1);
        assert!(matches!(
            resolve_window("Notepad++", &[plain]),
            Err(SwitchError::NotFound(_))
        ));
    }

    #[test]
    fn missing_window_is_not_found() {
        let fake = FakeWindowSwitcher::with_defaults();
        assert!(matches!(
            fake.focus("Calculator"),
            Err(SwitchError::NotFound(_))
        ));
    }
}
