//! Insert-only dictation: paced Unicode, clipboard saved and restored, never Enter.
//!
//! The host traits keep this file compilable on every CI target. The real Win32 host is in
//! `native.rs` and is built only on Windows. Tests drive `FakeHost`.

use super::super::{FocusTarget, InsertError, InsertText};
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

/// A saved clipboard. `text` is Unicode when the clipboard held some; `sequence` is the OS
/// generation so a restore can tell whether we (or anyone) changed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub text: Option<String>,
    pub sequence: u32,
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
    fn save_clipboard(&mut self) -> Result<ClipboardSnapshot, InsertError>;
    fn restore_clipboard(&mut self, snapshot: &ClipboardSnapshot) -> Result<(), InsertError>;
    fn type_unicode(&mut self, unit: u16) -> Result<(), InsertError>;
    fn pace(&mut self);
    /// Recorded by fakes; the real host returns an empty list.
    fn typed(&self) -> Vec<Typed> {
        Vec::new()
    }
}

/// Inserts `text` into `target`. Revalidates focus and the focused field before the first unit
/// and again before every later one, so a tab into another control or a password field stops
/// the rest of the string. Clipboard is restored even when insertion fails.
pub fn insert_paced(
    host: &mut dyn InsertHost,
    target: &FocusTarget,
    text: &InsertText,
) -> Result<(), InsertError> {
    revalidate(host, target)?;
    refuse_unless_text(host)?;

    let snapshot = host.save_clipboard()?;
    let typed = type_paced(host, target, text);
    let restored = host.restore_clipboard(&snapshot);
    typed?;
    restored
}

fn type_paced(
    host: &mut dyn InsertHost,
    target: &FocusTarget,
    text: &InsertText,
) -> Result<(), InsertError> {
    for (i, unit) in text.as_str().encode_utf16().enumerate() {
        if i > 0 {
            host.pace();
        }
        revalidate(host, target)?;
        refuse_unless_text(host)?;
        // InsertText already rejects line breaks; this is the last gate before a key is posted.
        if unit == b'\r' as u16 || unit == b'\n' as u16 {
            return Err(InsertError::WouldSubmit);
        }
        host.type_unicode(unit)?;
    }
    Ok(())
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

/// Stand-in for the Win32 host. Tests move focus, flip the field to password, and read back
/// every unit that would have been typed and whether the clipboard came back.
#[cfg(test)]
pub struct FakeHost {
    pub focus: FocusTarget,
    pub field: FieldKind,
    pub clipboard: Option<String>,
    pub sequence: u32,
    typed: Vec<Typed>,
    paced: usize,
    saved: Option<ClipboardSnapshot>,
    restored: Option<ClipboardSnapshot>,
    /// After this many successful units, focus jumps to `moved_to`.
    pub move_after: Option<(usize, FocusTarget)>,
    /// After this many successful units, the field becomes a password.
    pub password_after: Option<usize>,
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
            saved: None,
            restored: None,
            move_after: None,
            password_after: None,
        }
    }

    pub fn paced(&self) -> usize {
        self.paced
    }

    pub fn saved(&self) -> Option<&ClipboardSnapshot> {
        self.saved.as_ref()
    }

    pub fn restored(&self) -> Option<&ClipboardSnapshot> {
        self.restored.as_ref()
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

    fn save_clipboard(&mut self) -> Result<ClipboardSnapshot, InsertError> {
        let snapshot = ClipboardSnapshot {
            text: self.clipboard.clone(),
            sequence: self.sequence,
        };
        self.saved = Some(snapshot.clone());
        Ok(snapshot)
    }

    fn restore_clipboard(&mut self, snapshot: &ClipboardSnapshot) -> Result<(), InsertError> {
        self.clipboard = snapshot.text.clone();
        self.sequence = snapshot.sequence;
        self.restored = Some(snapshot.clone());
        Ok(())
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

    fn target() -> FocusTarget {
        FocusTarget {
            app_id: "notepad.exe".into(),
            pid: 42,
            window: 100,
            control: 200,
        }
    }

    fn text(s: &str) -> InsertText {
        InsertText::new(s).unwrap()
    }

    #[test]
    fn paced_insert_types_each_unit_with_a_pause_between() {
        let mut host = FakeHost::ready(target());
        insert_paced(&mut host, &target(), &text("Hi!")).unwrap();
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
    fn clipboard_is_saved_and_restored_after_insert() {
        let mut host = FakeHost::ready(target());
        host.clipboard = Some("keep me".into());
        insert_paced(&mut host, &target(), &text("dictated")).unwrap();
        assert_eq!(
            host.saved().map(|s| s.text.clone()),
            Some(Some("keep me".into()))
        );
        assert_eq!(
            host.restored().map(|s| s.text.clone()),
            Some(Some("keep me".into()))
        );
        assert_eq!(host.clipboard.as_deref(), Some("keep me"));
    }

    #[test]
    fn clipboard_is_restored_even_when_insert_aborts() {
        let mut host = FakeHost::ready(target());
        host.clipboard = Some("keep me".into());
        host.field = FieldKind::Password;
        let err = insert_paced(&mut host, &target(), &text("secret")).unwrap_err();
        assert!(matches!(err, InsertError::Refused(_)));
        // Password is refused before the clipboard is touched.
        assert!(host.saved().is_none());
        assert_eq!(host.clipboard.as_deref(), Some("keep me"));

        let mut host = FakeHost::ready(target());
        host.clipboard = Some("keep me".into());
        host.move_after = Some((
            1,
            FocusTarget {
                window: 101,
                ..target()
            },
        ));
        assert_eq!(
            insert_paced(&mut host, &target(), &text("ab")),
            Err(InsertError::FocusMoved)
        );
        assert_eq!(host.clipboard.as_deref(), Some("keep me"));
        assert!(host.restored().is_some());
    }

    #[test]
    fn insert_never_presses_enter() {
        assert_eq!(InsertText::new("send\n"), Err(InsertError::WouldSubmit));
        assert_eq!(InsertText::new("send\r"), Err(InsertError::WouldSubmit));
        let mut host = FakeHost::ready(target());
        insert_paced(&mut host, &target(), &text("no submit")).unwrap();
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
            insert_paced(&mut host, &target(), &text("hunter2")),
            Err(InsertError::Refused(_))
        ));
        assert!(host.typed().is_empty());

        let mut host = FakeHost::ready(target());
        host.field = FieldKind::Unknown;
        assert!(matches!(
            insert_paced(&mut host, &target(), &text("maybe")),
            Err(InsertError::Refused(_))
        ));
        assert!(host.typed().is_empty());
    }

    #[test]
    fn a_tab_into_a_password_field_mid_insert_stops_the_rest() {
        let mut host = FakeHost::ready(target());
        host.password_after = Some(1);
        assert!(matches!(
            insert_paced(&mut host, &target(), &text("ab")),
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
            insert_paced(&mut host, &target(), &text("hello")),
            Err(InsertError::FocusMoved)
        );
        assert!(host.typed().is_empty());
        assert!(host.saved().is_none());
    }

    #[test]
    fn a_control_change_is_a_focus_move() {
        let mut host = FakeHost::ready(target());
        host.focus = FocusTarget {
            control: 201,
            ..target()
        };
        assert_eq!(
            insert_paced(&mut host, &target(), &text("hello")),
            Err(InsertError::FocusMoved)
        );
        assert!(host.typed().is_empty());
    }
}
