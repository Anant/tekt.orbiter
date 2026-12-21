//! Insert-only dictation: paced Unicode, never Enter, clipboard left alone.
//!
//! The host traits keep this file compilable on every CI target. The real Win32 host is in
//! `native.rs` and is built only on Windows. Tests drive `FakeHost`.

use super::super::{CancelFlag, FocusTarget, InsertError, InsertText};
use std::time::Duration;

/// Pause between UTF-16 units so a composer that drops a burst of keys still receives every one.
pub const PACE: Duration = Duration::from_millis(8);

/// What the focused control is, as far as insertion is concerned. Unknown is refused: inserting
/// into a field we could not inspect is how a password would be typed in the clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Password,
    Unknown,
}

/// One synthetic key the host was asked to emit. Dictation only ever produces `Unicode`.
/// `Enter` exists so a test can prove the insert path never asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Unicode(u16),
    Enter,
}

pub trait InsertHost {
    fn current_focus(&self) -> Result<FocusTarget, InsertError>;
    fn field_kind(&self) -> Result<FieldKind, InsertError>;
    fn type_unicode(&mut self, unit: u16) -> Result<(), InsertError>;
    fn pace(&mut self);
    /// Recorded by fakes; the real host returns an empty list.
    fn typed(&self) -> Vec<Typed> {
        Vec::new()
    }
}

/// Inserts `text` into `target`. Revalidates focus, the focused field, and cancellation before
/// the first unit and again before every later one. The Unicode path never touches the clipboard.
pub fn insert_paced(
    host: &mut dyn InsertHost,
    target: &FocusTarget,
    text: &InsertText,
    cancel: &dyn CancelFlag,
) -> Result<(), InsertError> {
    check_cancel(cancel)?;
    revalidate(host, target)?;
    refuse_unless_text(host)?;
    type_paced(host, target, text, cancel)
}

fn type_paced(
    host: &mut dyn InsertHost,
    target: &FocusTarget,
    text: &InsertText,
    cancel: &dyn CancelFlag,
) -> Result<(), InsertError> {
    for (i, unit) in text.as_str().encode_utf16().enumerate() {
        if i > 0 {
            host.pace();
        }
        check_cancel(cancel)?;
        revalidate(host, target)?;
        refuse_unless_text(host)?;
        check_cancel(cancel)?;
        // InsertText already rejects line breaks; this is the last gate before a key is posted.
        if unit == b'\r' as u16 || unit == b'\n' as u16 {
            return Err(InsertError::WouldSubmit);
        }
        host.type_unicode(unit)?;
    }
    Ok(())
}

fn check_cancel(cancel: &dyn CancelFlag) -> Result<(), InsertError> {
    if cancel.is_cancelled() {
        Err(InsertError::Cancelled)
    } else {
        Ok(())
    }
}

fn revalidate(host: &dyn InsertHost, target: &FocusTarget) -> Result<(), InsertError> {
    let now = host.current_focus()?;
    if now != *target {
        return Err(InsertError::FocusMoved);
    }
    Ok(())
}

fn refuse_unless_text(host: &dyn InsertHost) -> Result<(), InsertError> {
    match host.field_kind()? {
        FieldKind::Text => Ok(()),
        FieldKind::Password => Err(InsertError::Refused(
            "the focused field is a password or secure field".into(),
        )),
        FieldKind::Unknown => Err(InsertError::Refused(
            "could not tell whether the focused field is secure".into(),
        )),
    }
}

/// Stand-in for the Win32 host. Tests move focus, flip the field to password, change the
/// clipboard, and trip stop after a unit.
#[cfg(test)]
pub struct FakeHost {
    pub focus: FocusTarget,
    pub field: FieldKind,
    pub clipboard: Option<String>,
    pub sequence: u32,
    typed: Vec<Typed>,
    paced: usize,
    /// After this many successful units, focus jumps to `moved_to`.
    pub move_after: Option<(usize, FocusTarget)>,
    /// After this many successful units, the field becomes a password.
    pub password_after: Option<usize>,
    /// After this many successful units, the clipboard is replaced as if the user copied.
    pub clipboard_after: Option<(usize, String)>,
    /// After this many successful units, `cancel_flag` is set.
    pub cancel_after: Option<(usize, std::sync::Arc<std::sync::atomic::AtomicBool>)>,
}

#[cfg(test)]
impl FakeHost {
    pub fn ready(focus: FocusTarget) -> Self {
        Self {
            focus,
            field: FieldKind::Text,
            clipboard: Some("user clipboard".into()),
            sequence: 1,
            typed: Vec::new(),
            paced: 0,
            move_after: None,
            password_after: None,
            clipboard_after: None,
            cancel_after: None,
        }
    }

    pub fn paced(&self) -> usize {
        self.paced
    }

    fn typed_count(&self) -> usize {
        self.typed
            .iter()
            .filter(|t| matches!(t, Typed::Unicode(_)))
            .count()
    }
}

#[cfg(test)]
impl InsertHost for FakeHost {
    fn current_focus(&self) -> Result<FocusTarget, InsertError> {
        Ok(self.focus.clone())
    }

    fn field_kind(&self) -> Result<FieldKind, InsertError> {
        Ok(self.field)
    }

    fn type_unicode(&mut self, unit: u16) -> Result<(), InsertError> {
        if unit == b'\r' as u16 || unit == b'\n' as u16 {
            self.typed.push(Typed::Enter);
            return Err(InsertError::WouldSubmit);
        }
        self.typed.push(Typed::Unicode(unit));
        let n = self.typed_count();
        if let Some((after, ref next)) = self.move_after {
            if n >= after {
                self.focus = next.clone();
            }
        }
        if self.password_after.is_some_and(|after| n >= after) {
            self.field = FieldKind::Password;
        }
        if let Some((after, ref text)) = self.clipboard_after {
            if n == after {
                self.clipboard = Some(text.clone());
                self.sequence = self.sequence.wrapping_add(1);
            }
        }
        if let Some((after, ref flag)) = self.cancel_after {
            if n >= after {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        Ok(())
    }

    fn pace(&mut self) {
        self.paced += 1;
    }

    fn typed(&self) -> Vec<Typed> {
        self.typed.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    struct NeverCancel;
    impl CancelFlag for NeverCancel {
        fn is_cancelled(&self) -> bool {
            false
        }
    }

    fn go(host: &mut FakeHost, target: &FocusTarget, text: &InsertText) -> Result<(), InsertError> {
        insert_paced(host, target, text, &NeverCancel)
    }

    fn target() -> FocusTarget {
        FocusTarget {
            app_id: "notepad.exe".into(),
            pid: 42,
            window: 100,
            control: 200,
            element: 300,
        }
    }

    fn text(s: &str) -> InsertText {
        InsertText::new(s).unwrap()
    }

    #[test]
    fn paced_insert_types_each_unit_with_a_pause_between() {
        let mut host = FakeHost::ready(target());
        go(&mut host, &target(), &text("Hi!")).unwrap();
        assert_eq!(
            host.typed(),
            vec![
                Typed::Unicode(b'H' as u16),
                Typed::Unicode(b'i' as u16),
                Typed::Unicode(b'!' as u16),
            ]
        );
        assert_eq!(host.paced(), 2, "three units need two pauses");
        assert!(!host.typed().iter().any(|t| matches!(t, Typed::Enter)));
    }

    #[test]
    fn sendinput_leaves_the_clipboard_untouched() {
        let mut host = FakeHost::ready(target());
        host.clipboard = Some("keep me".into());
        go(&mut host, &target(), &text("dictated")).unwrap();
        assert_eq!(host.clipboard.as_deref(), Some("keep me"));
        assert_eq!(host.sequence, 1);
    }

    #[test]
    fn a_copy_during_insert_survives_on_the_clipboard() {
        let mut host = FakeHost::ready(target());
        host.clipboard = Some("old url".into());
        host.clipboard_after = Some((1, "user copied this".into()));
        go(&mut host, &target(), &text("ab")).unwrap();
        assert_eq!(host.clipboard.as_deref(), Some("user copied this"));
        assert_eq!(host.sequence, 2);
        assert_eq!(
            host.typed(),
            vec![Typed::Unicode(b'a' as u16), Typed::Unicode(b'b' as u16)]
        );
    }

    #[test]
    fn a_copy_during_an_aborted_insert_still_survives() {
        let mut host = FakeHost::ready(target());
        host.clipboard = Some("old url".into());
        host.clipboard_after = Some((1, "user copied this".into()));
        host.move_after = Some((
            1,
            FocusTarget {
                window: 101,
                ..target()
            },
        ));
        assert_eq!(
            go(&mut host, &target(), &text("ab")),
            Err(InsertError::FocusMoved)
        );
        assert_eq!(host.clipboard.as_deref(), Some("user copied this"));
        assert_eq!(host.sequence, 2);
    }

    #[test]
    fn insert_never_presses_enter() {
        assert_eq!(InsertText::new("send\n"), Err(InsertError::WouldSubmit));
        assert_eq!(InsertText::new("send\r"), Err(InsertError::WouldSubmit));
        let mut host = FakeHost::ready(target());
        go(&mut host, &target(), &text("no submit")).unwrap();
        assert!(
            host.typed().iter().all(|t| matches!(t, Typed::Unicode(_))),
            "a non-unicode key was posted: {:?}",
            host.typed()
        );
        assert!(!host.typed().contains(&Typed::Enter));
        assert!(!host
            .typed()
            .iter()
            .any(|t| matches!(t, Typed::Unicode(u) if *u == b'\r' as u16 || *u == b'\n' as u16)));
    }

    #[test]
    fn password_and_unknown_fields_are_refused() {
        let mut host = FakeHost::ready(target());
        host.field = FieldKind::Password;
        assert!(matches!(
            go(&mut host, &target(), &text("hunter2")),
            Err(InsertError::Refused(_))
        ));
        assert!(host.typed().is_empty());

        let mut host = FakeHost::ready(target());
        host.field = FieldKind::Unknown;
        assert!(matches!(
            go(&mut host, &target(), &text("maybe")),
            Err(InsertError::Refused(_))
        ));
        assert!(host.typed().is_empty());
    }

    #[test]
    fn a_tab_into_a_password_field_mid_insert_stops_the_rest() {
        let mut host = FakeHost::ready(target());
        host.password_after = Some(1);
        assert!(matches!(
            go(&mut host, &target(), &text("ab")),
            Err(InsertError::Refused(_))
        ));
        assert_eq!(host.typed(), vec![Typed::Unicode(b'a' as u16)]);
    }

    #[test]
    fn focus_change_between_start_and_insert_aborts() {
        let mut host = FakeHost::ready(target());
        host.focus = FocusTarget {
            window: 999,
            ..target()
        };
        assert_eq!(
            go(&mut host, &target(), &text("hello")),
            Err(InsertError::FocusMoved)
        );
        assert!(host.typed().is_empty());
    }

    #[test]
    fn a_control_change_is_a_focus_move() {
        let mut host = FakeHost::ready(target());
        host.focus = FocusTarget {
            control: 201,
            ..target()
        };
        assert_eq!(
            go(&mut host, &target(), &text("hello")),
            Err(InsertError::FocusMoved)
        );
        assert!(host.typed().is_empty());
    }

    #[test]
    fn two_browser_fields_under_one_hwnd_are_a_focus_move() {
        let mut host = FakeHost::ready(target());
        host.focus = FocusTarget {
            element: 301,
            ..target()
        };
        assert_eq!(
            go(&mut host, &target(), &text("hello")),
            Err(InsertError::FocusMoved)
        );
        assert!(host.typed().is_empty());
        assert_eq!(host.focus.window, target().window);
        assert_eq!(host.focus.control, target().control);
    }

    #[test]
    fn stop_after_the_first_unit_emits_nothing_further() {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut host = FakeHost::ready(target());
        host.cancel_after = Some((1, cancel.clone()));
        assert_eq!(
            insert_paced(&mut host, &target(), &text("abcd"), cancel.as_ref()),
            Err(InsertError::Cancelled)
        );
        assert_eq!(host.typed(), vec![Typed::Unicode(b'a' as u16)]);
        assert_eq!(host.focus, target(), "focus did not move");
    }
}
