//! The gates every platform capture backend sits behind (Phase 1B, #225). Platform code answers two
//! questions through `CaptureSource` — whose pixels would this frame hold, and grab it — and
//! everything that decides whether a frame may leave is here, once, tested on every OS:
//!
//! - **Assist only.** `AssistCapture` opens no backend until `enable_assist`, which the window's
//!   assist toggle calls. Until then every capture is `AssistOff` and the OS capture API, with any
//!   permission prompt it brings, is never reached (principle 8; locked decision 3 of #205).
//! - **Permitted targets only.** A target is captured only after the session was granted it.
//! - **Exclusions fail closed.** The owners of the frame are read before the grab and again after
//!   it, and checked against the user's exclusion list both times. An unloaded list, an owner whose
//!   application cannot be named, or a backend that cannot list owners is `ExclusionUnknown`: no
//!   frame. A window that changed hands during the grab is `TargetGone`: no frame.
//! - **Frames in memory only.** A frame is returned to the caller and dropped; nothing here keeps,
//!   logs or writes one. Disabling assist drops the backend and with it every OS capture session.

use super::{switcher, Capture, CaptureError, CaptureFrame, CaptureTarget};
use crate::session::CancelToken;
use std::collections::BTreeSet;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

const FRAME_POLL: Duration = Duration::from_millis(10);

/// An application whose pixels a frame would hold.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppIdentity {
    /// Same meaning as `FocusTarget::app_id`: executable file name on Windows, bundle id on macOS,
    /// `WM_CLASS` or app id on Linux. Empty when the platform could not tell.
    pub app_id: String,
    pub pid: u32,
}

/// The form exclusions are compared in: last path component, lower case, without `.exe`, so
/// `C:\Program Files\1Password\1Password.exe`, `1password.exe` and `1Password` are one app.
pub fn normalize_app_id(raw: &str) -> String {
    let name = raw.trim().rsplit(['\\', '/']).next().unwrap_or("").trim();
    let lower = name.to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

#[derive(Clone, Debug)]
enum ExclusionState {
    /// Not read yet. Refuses, like `Unavailable`: an empty list is a list, a missing one is not.
    Unloaded,
    Loaded(BTreeSet<String>),
    Unavailable(String),
}

/// The user's excluded applications, shared between the preferences that edit them and the capture
/// that obeys them. Starts unloaded, so a capture before the list is read is refused.
#[derive(Clone, Debug)]
pub struct Exclusions(Arc<RwLock<ExclusionState>>);

impl Default for Exclusions {
    fn default() -> Self {
        Self(Arc::new(RwLock::new(ExclusionState::Unloaded)))
    }
}

impl Exclusions {
    pub fn set<I, S>(&self, apps: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let list = apps
            .into_iter()
            .map(|a| normalize_app_id(a.as_ref()))
            .filter(|a| !a.is_empty())
            .collect();
        if let Ok(mut s) = self.0.write() {
            *s = ExclusionState::Loaded(list);
        }
    }

    /// The list could not be read (storage error, corrupt preference). Capture stops until `set`.
    pub fn unavailable(&self, why: impl Into<String>) {
        if let Ok(mut s) = self.0.write() {
            *s = ExclusionState::Unavailable(why.into());
        }
    }

    /// `Ok` only when the list is loaded, every owner is named, and none of them is excluded.
    pub fn check(&self, owners: &[AppIdentity]) -> Result<(), CaptureError> {
        let state = self.0.read().map_err(|_| {
            CaptureError::ExclusionUnknown("the exclusion list lock was poisoned".into())
        })?;
        let list = match &*state {
            ExclusionState::Loaded(list) => list,
            ExclusionState::Unloaded => {
                return Err(CaptureError::ExclusionUnknown(
                    "the exclusion list has not been loaded".into(),
                ))
            }
            ExclusionState::Unavailable(why) => {
                return Err(CaptureError::ExclusionUnknown(format!(
                    "the exclusion list could not be read: {why}"
                )))
            }
        };
        if owners.is_empty() {
            return Err(CaptureError::ExclusionUnknown(
                "no application could be identified in the frame".into(),
            ));
        }
        for owner in owners {
            let id = normalize_app_id(&owner.app_id);
            if id.is_empty() {
                return Err(CaptureError::ExclusionUnknown(format!(
                    "could not tell which application owns pid {}",
                    owner.pid
                )));
            }
            // The user may have written the name Orbiter shows, such as "Google Chrome".
            let shown = normalize_app_id(&switcher::display_name_for_app_id(&owner.app_id));
            if list.contains(&id) || list.contains(&shown) {
                return Err(CaptureError::Excluded(owner.app_id.clone()));
            }
        }
        Ok(())
    }
}

/// What a platform provides. Implementations decide nothing about consent or exclusions.
pub trait CaptureSource: Send {
    /// Every application whose pixels `grab(target)` would put in the frame: for a window, its own
    /// process and those of its child windows; for a display, every on-screen window on it.
    /// `Err` when that cannot be determined — never a partial list.
    fn owners(&mut self, target: &CaptureTarget) -> Result<Vec<AppIdentity>, CaptureError>;
    /// One fresh frame, or an error. Never a cached or substituted frame. A source that waits for
    /// one waits on `cancel`, and closes its OS session on that path too.
    fn grab(
        &mut self,
        target: &CaptureTarget,
        cancel: &CancelToken,
    ) -> Result<CaptureFrame, CaptureError>;
}

/// Asks `next` until it has a frame. `Ok(None)` when none came within `wait`, and `Cancelled` as
/// soon as the user stops, so the caller can close its OS session then and not at the deadline.
pub fn first_frame(
    wait: Duration,
    cancel: &CancelToken,
    mut next: impl FnMut() -> Result<Option<CaptureFrame>, CaptureError>,
) -> Result<Option<CaptureFrame>, CaptureError> {
    let deadline = Instant::now() + wait;
    loop {
        if let Some(frame) = next()? {
            return Ok(Some(frame));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        cancel
            .wait(FRAME_POLL)
            .map_err(|_| CaptureError::Cancelled)?;
    }
}

/// Opens the platform backend: the one call that may make the OS show a capture prompt.
pub type OpenSource = Box<dyn FnMut() -> Result<Box<dyn CaptureSource>, CaptureError> + Send>;

pub struct AssistCapture {
    open: OpenSource,
    source: Option<Box<dyn CaptureSource>>,
    exclusions: Exclusions,
    permitted: Vec<CaptureTarget>,
}

impl AssistCapture {
    /// Opens nothing. Building this at startup asks the OS for nothing.
    pub fn new(open: OpenSource, exclusions: Exclusions) -> Self {
        Self {
            open,
            source: None,
            exclusions,
            permitted: Vec::new(),
        }
    }

    pub fn assist_enabled(&self) -> bool {
        self.source.is_some()
    }

    /// Called from the user turning assist on in the Orbiter window, and from nowhere else: not at
    /// startup, not from the companion service, MCP or the extension (03 D2). This is the only
    /// place a backend is opened, so it is the only place a screen-capture prompt can come from.
    pub fn enable_assist(&mut self) -> Result<(), CaptureError> {
        if self.source.is_none() {
            self.source = Some((self.open)()?);
        }
        Ok(())
    }

    /// Drops the backend, ending every OS capture session, and forgets every granted target.
    pub fn disable_assist(&mut self) {
        self.source = None;
        self.permitted.clear();
    }

    pub fn permit(&mut self, target: CaptureTarget) {
        if !self.permitted.contains(&target) {
            self.permitted.push(target);
        }
    }

    pub fn revoke(&mut self, target: &CaptureTarget) {
        self.permitted.retain(|t| t != target);
    }
}

/// A backend that cannot list owners has not shown the frame is safe; only a vanished target keeps
/// its own name.
fn owners_unknown(e: CaptureError) -> CaptureError {
    match e {
        CaptureError::TargetGone | CaptureError::ExclusionUnknown(_) => e,
        other => {
            CaptureError::ExclusionUnknown(format!("could not list the frame's owners: {other}"))
        }
    }
}

fn same_owners(a: &[AppIdentity], b: &[AppIdentity]) -> bool {
    a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

/// A frame whose buffer does not match its size is not a frame.
pub fn validate(frame: CaptureFrame) -> Result<CaptureFrame, CaptureError> {
    let expected = frame.width as usize * frame.height as usize * 4;
    if frame.width == 0 || frame.height == 0 || frame.bgra.len() != expected {
        return Err(CaptureError::NoFrame(format!(
            "malformed frame: {}x{} with {} bytes",
            frame.width,
            frame.height,
            frame.bgra.len()
        )));
    }
    Ok(frame)
}

impl Capture for AssistCapture {
    fn capture(
        &mut self,
        target: &CaptureTarget,
        cancel: &CancelToken,
    ) -> Result<CaptureFrame, CaptureError> {
        let Some(source) = self.source.as_mut() else {
            return Err(CaptureError::AssistOff);
        };
        if !self.permitted.contains(target) {
            return Err(CaptureError::NotPermitted);
        }
        let before = source.owners(target).map_err(owners_unknown)?;
        self.exclusions.check(&before)?;
        cancel.check().map_err(|_| CaptureError::Cancelled)?;
        let frame = source.grab(target, cancel)?;
        cancel.check().map_err(|_| CaptureError::Cancelled)?;
        // Read again after the grab: a window can change hands, an excluded app can open on the
        // display, or the user can add an exclusion while the frame was being taken. The frame
        // is dropped on every path but the last.
        let after = source.owners(target).map_err(owners_unknown)?;
        self.exclusions.check(&after)?;
        if matches!(target, CaptureTarget::Window(_)) && !same_owners(&before, &after) {
            return Err(CaptureError::TargetGone);
        }
        validate(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::FakeCaptureSource;

    fn app(id: &str, pid: u32) -> AppIdentity {
        AppIdentity {
            app_id: id.into(),
            pid,
        }
    }

    fn loaded(apps: &[&str]) -> Exclusions {
        let e = Exclusions::default();
        e.set(apps.iter().copied());
        e
    }

    fn assist(source: &FakeCaptureSource, exclusions: Exclusions) -> AssistCapture {
        let s = source.clone();
        AssistCapture::new(Box::new(move || s.open()), exclusions)
    }

    const W: CaptureTarget = CaptureTarget::Window(42);
    const D: CaptureTarget = CaptureTarget::Display(0);

    #[test]
    fn app_ids_compare_by_file_name_without_case_or_exe() {
        for raw in [
            r"C:\Program Files\1Password\1Password.EXE",
            "1password.exe",
            " 1Password ",
            "/opt/1password/1password",
        ] {
            assert_eq!(normalize_app_id(raw), "1password", "{raw}");
        }
        assert_eq!(
            normalize_app_id("com.agilebits.onepassword7"),
            "com.agilebits.onepassword7"
        );
        assert_eq!(normalize_app_id(r"C:\dir\"), "");
        assert_eq!(normalize_app_id(""), "");
    }

    #[test]
    fn phase_1a_never_opens_a_backend_so_never_prompts() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.permit(W);
        for target in [&W, &D] {
            assert_eq!(
                cap.capture(target, &CancelToken::new()),
                Err(CaptureError::AssistOff)
            );
        }
        assert_eq!(
            source.opens(),
            0,
            "nothing may reach the OS before assist is enabled"
        );
        assert_eq!(source.grabs(), 0);
        assert!(!cap.assist_enabled());
    }

    #[test]
    fn enabling_assist_opens_once_and_disabling_ends_it() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.enable_assist().unwrap();
        assert_eq!(source.opens(), 1);
        cap.permit(W);
        assert!(cap.capture(&W, &CancelToken::new()).is_ok());
        cap.disable_assist();
        assert_eq!(source.live(), 0, "the backend and its OS sessions are gone");
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::AssistOff)
        );
        cap.enable_assist().unwrap();
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::NotPermitted),
            "grants do not survive"
        );
    }

    #[test]
    fn a_refused_permission_leaves_assist_off() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        source.fail_open(CaptureError::PermissionDenied);
        let mut cap = assist(&source, loaded(&[]));
        assert_eq!(cap.enable_assist(), Err(CaptureError::PermissionDenied));
        assert!(!cap.assist_enabled());
        cap.permit(W);
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::AssistOff)
        );
    }

    #[test]
    fn only_granted_targets_are_captured() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        assert_eq!(
            cap.capture(&D, &CancelToken::new()),
            Err(CaptureError::NotPermitted)
        );
        assert_eq!(
            cap.capture(&CaptureTarget::Window(43), &CancelToken::new()),
            Err(CaptureError::NotPermitted)
        );
        assert!(cap.capture(&W, &CancelToken::new()).is_ok());
        cap.revoke(&W);
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::NotPermitted)
        );
        assert_eq!(source.grabs(), 1);
    }

    #[test]
    fn an_excluded_app_is_never_grabbed() {
        let source = FakeCaptureSource::new(vec![app("explorer.exe", 2), app("1Password.exe", 9)]);
        let mut cap = assist(&source, loaded(&["1password"]));
        cap.enable_assist().unwrap();
        cap.permit(D);
        assert_eq!(
            cap.capture(&D, &CancelToken::new()),
            Err(CaptureError::Excluded("1Password.exe".into()))
        );
        assert_eq!(
            source.grabs(),
            0,
            "refused before the OS was asked for pixels"
        );
    }

    #[test]
    fn exclusions_fail_closed_whenever_they_cannot_be_evaluated() {
        let unknown = |cap: &mut AssistCapture, source: &FakeCaptureSource| {
            let r = cap.capture(&W, &CancelToken::new());
            assert!(matches!(r, Err(CaptureError::ExclusionUnknown(_))), "{r:?}");
            assert_eq!(source.grabs(), 0);
        };

        // List never loaded.
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        let mut cap = assist(&source, Exclusions::default());
        cap.enable_assist().unwrap();
        cap.permit(W);
        unknown(&mut cap, &source);

        // List failed to load.
        let ex = loaded(&[]);
        ex.unavailable("preferences.json is corrupt");
        let mut cap = assist(&source, ex);
        cap.enable_assist().unwrap();
        cap.permit(W);
        unknown(&mut cap, &source);

        // An owner the platform could not name.
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1), app("", 77)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        unknown(&mut cap, &source);

        // No owners at all.
        let source = FakeCaptureSource::new(vec![]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        unknown(&mut cap, &source);

        // The backend could not enumerate.
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        source.fail_owners(CaptureError::Backend("EnumWindows failed".into()));
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        unknown(&mut cap, &source);
    }

    #[test]
    fn a_frame_taken_while_an_excluded_app_appeared_is_dropped() {
        let source = FakeCaptureSource::new(vec![app("explorer.exe", 2)]);
        source.owners_after_grab(vec![app("explorer.exe", 2), app("KeePass.exe", 5)]);
        let mut cap = assist(&source, loaded(&["keepass.exe"]));
        cap.enable_assist().unwrap();
        cap.permit(D);
        assert_eq!(
            cap.capture(&D, &CancelToken::new()),
            Err(CaptureError::Excluded("KeePass.exe".into()))
        );
        assert_eq!(source.grabs(), 1, "grabbed, then thrown away");
    }

    #[test]
    fn an_exclusion_added_during_the_grab_drops_the_frame() {
        let source = FakeCaptureSource::new(vec![app("bank.exe", 3)]);
        let ex = loaded(&[]);
        source.during_grab({
            let ex = ex.clone();
            move || ex.set(["bank.exe"])
        });
        let mut cap = assist(&source, ex);
        cap.enable_assist().unwrap();
        cap.permit(W);
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::Excluded("bank.exe".into()))
        );
    }

    #[test]
    fn a_window_that_changed_hands_during_the_grab_is_gone() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        source.owners_after_grab(vec![app("notepad.exe", 2)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::TargetGone)
        );
    }

    #[test]
    fn a_failed_or_malformed_grab_is_an_error_never_a_frame() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        source.fail_grab(CaptureError::GpuMismatch("cross-adapter".into()));
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::GpuMismatch("cross-adapter".into()))
        );
        source.grab_frame(CaptureFrame {
            width: 4,
            height: 4,
            bgra: vec![0; 10],
        });
        assert!(matches!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::NoFrame(_))
        ));
        source.grab_frame(CaptureFrame {
            width: 0,
            height: 0,
            bgra: vec![],
        });
        assert!(matches!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::NoFrame(_))
        ));
    }

    #[test]
    fn a_vanished_target_keeps_its_name() {
        let source = FakeCaptureSource::new(vec![app("notepad.exe", 1)]);
        source.fail_owners(CaptureError::TargetGone);
        let mut cap = assist(&source, loaded(&[]));
        cap.enable_assist().unwrap();
        cap.permit(W);
        assert_eq!(
            cap.capture(&W, &CancelToken::new()),
            Err(CaptureError::TargetGone)
        );
    }

    #[test]
    fn a_frame_debug_print_holds_no_pixels() {
        let f = CaptureFrame {
            width: 2,
            height: 1,
            bgra: vec![0xAB; 8],
        };
        let s = format!("{f:?}");
        assert_eq!(s, "CaptureFrame { 2x1, 8 bytes }");
        assert!(!s.contains("171") && !s.to_lowercase().contains("ab,"));
    }
}
