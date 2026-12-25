//! Platform-neutral dictation: bind the focused window and control when listening starts,
//! transcribe, then insert only into that same target. Never submits.
//!
//! This module sees the OS only through `crate::os` traits.

use super::{SttError, Transcriber, VoiceError};
use crate::os::{
    AudioError, AudioIn, Edge, Focus, FocusError, FocusTarget, InsertError, InsertText, TextInput,
};
use crate::session::{
    CancelToken, Controller, FocusCheck, Outcome, Phase, Session, SessionKind, StopReason, Worker,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CAPTURE_HANDOVER: Duration = Duration::from_secs(2);
const FRAME_POLL: Duration = Duration::from_millis(20);

struct Recording {
    session: Session,
    end_of_utterance: Arc<AtomicBool>,
    capture: Worker<Result<Vec<i16>, AudioError>>,
}

/// What one dictation hotkey edge did.
pub enum DictationStep {
    Listening(Session),
    Inserted { session: Session, text: String },
    Ignored,
}

/// Push-to-talk dictation. Press binds focus and opens the microphone; release transcribes and
/// inserts into the bound target. A focus change, a password field, or a line break aborts
/// insertion and never presses Enter.
pub struct Dictation {
    controller: Controller,
    audio: Box<dyn AudioIn>,
    stt: Arc<dyn Transcriber>,
    focus: Arc<dyn Focus>,
    input: Box<dyn TextInput>,
    toggle: bool,
    recording: Option<Recording>,
}

impl Dictation {
    pub fn new(
        controller: Controller,
        audio: Box<dyn AudioIn>,
        stt: Arc<dyn Transcriber>,
        focus: Arc<dyn Focus>,
        input: Box<dyn TextInput>,
        supports_release: bool,
    ) -> Self {
        Self {
            controller,
            audio,
            stt,
            focus,
            input,
            toggle: !supports_release,
            recording: None,
        }
    }

    pub fn on_hotkey(&mut self, edge: Edge) -> Result<DictationStep, VoiceError> {
        if self
            .recording
            .as_ref()
            .is_some_and(|r| !self.controller.is_live(&r.session))
        {
            self.recording = None;
        }
        match (edge, self.recording.is_some()) {
            (Edge::Pressed, false) => self.start(),
            (Edge::Pressed, true) if self.toggle => self.finish(),
            (Edge::Released, true) if !self.toggle => self.finish(),
            _ => Ok(DictationStep::Ignored),
        }
    }

    fn start(&mut self) -> Result<DictationStep, VoiceError> {
        let session = self
            .controller
            .begin(SessionKind::Dictation)
            .map_err(|_| VoiceError::Busy)?;
        let Some(aim) = Aim::take(self.focus.as_ref()) else {
            self.controller
                .end(&session, StopReason::Failed("nothing to type into".into()));
            return Err(VoiceError::Focus(FocusCheck::Unbound));
        };
        if let Err(check) = aim.bind(&self.controller, &session) {
            self.controller.end(
                &session,
                StopReason::Failed(format!("bind focus: {check:?}")),
            );
            return Err(VoiceError::Focus(check));
        }
        let mut stream = match self.audio.open() {
            Ok(s) => s,
            Err(e) => {
                self.controller
                    .end(&session, StopReason::Failed(format!("microphone: {e:?}")));
                return Err(VoiceError::Audio(e));
            }
        };
        let end_of_utterance = Arc::new(AtomicBool::new(false));
        let end = end_of_utterance.clone();
        let capture = self
            .controller
            .spawn(&session, move |cancel: &CancelToken| {
                let mut samples = Vec::new();
                while !cancel.is_cancelled() {
                    let ending = end.load(Ordering::SeqCst);
                    let wait = if ending { Duration::ZERO } else { FRAME_POLL };
                    match stream.next_frame(wait) {
                        Ok(Some(frame)) => samples.extend_from_slice(&frame.samples),
                        Ok(None) if ending => break,
                        Ok(None) => {}
                        Err(AudioError::Closed) => break,
                        Err(e) => return Err(e),
                    }
                }
                drop(stream);
                Ok(samples)
            });
        let capture = match capture {
            Ok(w) => w,
            Err(e) => {
                self.controller.end(
                    &session,
                    StopReason::Failed(format!("capture worker: {e:?}")),
                );
                return Err(VoiceError::Spawn(format!("{e:?}")));
            }
        };
        self.recording = Some(Recording {
            session: session.clone(),
            end_of_utterance,
            capture,
        });
        Ok(DictationStep::Listening(session))
    }

    fn finish(&mut self) -> Result<DictationStep, VoiceError> {
        let Some(rec) = self.recording.take() else {
            return Ok(DictationStep::Ignored);
        };
        rec.end_of_utterance.store(true, Ordering::SeqCst);
        let samples = match rec.capture.join(CAPTURE_HANDOVER) {
            Outcome::Done(Ok(samples)) => samples,
            Outcome::Done(Err(e)) => {
                self.controller.end(
                    &rec.session,
                    StopReason::Failed(format!("microphone: {e:?}")),
                );
                return Err(VoiceError::Audio(e));
            }
            Outcome::Cancelled => return Err(VoiceError::Stopped),
            Outcome::Pending => {
                self.controller.end(
                    &rec.session,
                    StopReason::Failed("microphone did not close".into()),
                );
                return Err(VoiceError::Stuck);
            }
        };
        self.controller.set_phase(&rec.session, Phase::Working);
        let stt = self.stt.clone();
        let worker = self
            .controller
            .spawn(&rec.session, move |cancel: &CancelToken| {
                stt.transcribe(&samples, cancel)
            })
            .map_err(|_| VoiceError::Stopped)?;
        let text = match worker.join(Duration::from_secs(30)) {
            Outcome::Done(Ok(text)) => text,
            Outcome::Done(Err(e)) => {
                self.controller
                    .end(&rec.session, StopReason::Failed(format!("{e:?}")));
                return Err(VoiceError::Stt(e));
            }
            Outcome::Cancelled => return Err(VoiceError::Stopped),
            Outcome::Pending => {
                self.controller.end(
                    &rec.session,
                    StopReason::Failed("transcription did not finish".into()),
                );
                return Err(VoiceError::Stt(SttError::Engine(
                    "transcription did not finish".into(),
                )));
            }
        };
        if let Err(e) = super::insert_dictation(
            &self.controller,
            &rec.session,
            self.focus.as_ref(),
            self.input.as_mut(),
            &text,
        ) {
            if self.controller.is_live(&rec.session) {
                self.controller
                    .end(&rec.session, StopReason::Failed(format!("{e:?}")));
            }
            return Err(e);
        }
        self.controller.end(&rec.session, StopReason::Finished);
        Ok(DictationStep::Inserted {
            session: rec.session,
            text,
        })
    }
}

/// What a press found to type into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    Field(FocusTarget),
    /// Orbiter was in front, so this is the window that was in front before it.
    Window(FocusTarget),
}

impl Aim {
    /// Read before the microphone opens, because Orbiter then shows and raises its own window.
    /// Never Orbiter's own: `None` when there is no other window to type into.
    pub fn take(focus: &dyn Focus) -> Option<Self> {
        match outside(focus) {
            Ok(field) => Some(Self::Field(field)),
            Err(FocusError::NoTarget) => focus
                .previous()
                .filter(|w| !is_orbiter(w))
                .map(Self::Window),
            Err(_) => None,
        }
    }

    pub fn bind(self, controller: &Controller, session: &Session) -> Result<(), FocusCheck> {
        match self {
            Self::Field(field) => controller.bind_focus(session, field),
            Self::Window(window) => controller.bind_window(session, window),
        }
    }
}

fn is_orbiter(target: &FocusTarget) -> bool {
    target.pid == std::process::id()
}

/// What has focus outside Orbiter. Not every adapter knows its own process.
fn outside(focus: &dyn Focus) -> Result<FocusTarget, FocusError> {
    match focus.current() {
        Ok(target) if is_orbiter(&target) => Err(FocusError::NoTarget),
        other => other,
    }
}

/// A session bound to a window gets its field here, once the words are ready. Not at the press: the
/// button or key in Orbiter that is still held would lose its release. A user who has gone back to
/// that window meanwhile is left where they are, and one who went elsewhere has moved focus.
fn return_to_window(
    controller: &Controller,
    session: &Session,
    focus: &dyn Focus,
) -> Result<(), VoiceError> {
    let Some(window) = controller.bound_window(session) else {
        return Ok(());
    };
    let field = match outside(focus) {
        Err(FocusError::NoTarget) => focus.hand_back(&window),
        other => other,
    };
    match field {
        Ok(field) if (field.window, field.pid) == (window.window, window.pid) => controller
            .bind_focus(session, field)
            .map_err(VoiceError::Focus),
        _ => Err(VoiceError::Focus(FocusCheck::Moved)),
    }
}

/// Inserts dictated text into the window the session was bound to, after checking focus has not
/// moved. Line breaks are refused, not translated: dictation never submits.
pub fn insert_dictation(
    controller: &Controller,
    session: &Session,
    focus: &dyn Focus,
    input: &mut dyn TextInput,
    text: &str,
) -> Result<(), VoiceError> {
    let text = InsertText::new(text).map_err(VoiceError::Insert)?;
    return_to_window(controller, session, focus)?;
    let now = match outside(focus) {
        Ok(now) => now,
        Err(_) if !controller.is_live(session) => return Err(VoiceError::Focus(FocusCheck::Stale)),
        Err(_) if !controller.is_bound(session) => {
            return Err(VoiceError::Focus(FocusCheck::Unbound))
        }
        Err(_) => return Err(VoiceError::Insert(InsertError::FocusMoved)),
    };
    let target = controller
        .revalidate_focus(session, &now)
        .map_err(VoiceError::Focus)?;
    if session.token.is_cancelled() {
        return Err(VoiceError::Stopped);
    }
    controller.set_phase(session, Phase::Inserting);
    match input.insert(&target, &text, &session.token) {
        Err(InsertError::Cancelled) => Err(VoiceError::Stopped),
        other => other.map_err(VoiceError::Insert),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{FakeAudioIn, FakeFocus, FakeTextInput};
    use crate::os::FocusTarget;
    use crate::session::CancelToken;

    struct FixedStt(String);

    impl Transcriber for FixedStt {
        fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            cancel.check().map_err(|_| SttError::Cancelled)?;
            Ok(self.0.clone())
        }
    }

    fn editor() -> FocusTarget {
        FocusTarget {
            app_id: "notepad.exe".into(),
            pid: 1,
            window: 10,
            control: 20,
            element: 30,
        }
    }

    fn ready(focus: FakeFocus, input: FakeTextInput, transcript: &str) -> Dictation {
        Dictation::new(
            Controller::default(),
            Box::new(FakeAudioIn::tones(2, 160)),
            Arc::new(FixedStt(transcript.into())),
            Arc::new(focus),
            Box::new(input),
            true,
        )
    }

    #[test]
    fn dictation_binds_focus_at_start_and_inserts_into_that_field() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let mut d = ready(focus.clone(), input.clone(), "hello world");
        assert!(matches!(
            d.on_hotkey(Edge::Pressed).unwrap(),
            DictationStep::Listening(_)
        ));
        match d.on_hotkey(Edge::Released).unwrap() {
            DictationStep::Inserted { text, .. } => assert_eq!(text, "hello world"),
            _ => panic!("release did not insert"),
        }
        assert_eq!(
            input.inserted(),
            vec![(editor(), "hello world".to_string())]
        );
        assert!(!input.pressed_enter());
    }

    #[test]
    fn dictation_never_presses_enter_or_submits() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let mut d = ready(focus, input.clone(), "send this\n");
        d.on_hotkey(Edge::Pressed).unwrap();
        assert_eq!(
            d.on_hotkey(Edge::Released).err(),
            Some(VoiceError::Insert(InsertError::WouldSubmit))
        );
        assert!(input.inserted().is_empty());
        assert!(!input.pressed_enter());
    }

    #[test]
    fn password_field_is_refused() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        input.set_password(true);
        focus.set(Some(editor()));
        let mut d = ready(focus, input.clone(), "hunter2");
        d.on_hotkey(Edge::Pressed).unwrap();
        assert!(matches!(
            d.on_hotkey(Edge::Released).err(),
            Some(VoiceError::Insert(InsertError::Refused(_)))
        ));
        assert!(input.inserted().is_empty());
        assert!(!input.pressed_enter());
    }

    #[test]
    fn focus_change_between_start_and_insert_aborts() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let mut d = ready(focus.clone(), input.clone(), "hello");
        d.on_hotkey(Edge::Pressed).unwrap();
        focus.set(Some(FocusTarget {
            window: 11,
            ..editor()
        }));
        assert_eq!(
            d.on_hotkey(Edge::Released).err(),
            Some(VoiceError::Focus(FocusCheck::Moved))
        );
        assert!(input.inserted().is_empty());
    }

    #[test]
    fn a_control_change_between_start_and_insert_aborts() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let mut d = ready(focus.clone(), input.clone(), "hello");
        d.on_hotkey(Edge::Pressed).unwrap();
        focus.set(Some(FocusTarget {
            control: 21,
            ..editor()
        }));
        assert_eq!(
            d.on_hotkey(Edge::Released).err(),
            Some(VoiceError::Focus(FocusCheck::Moved))
        );
        assert!(input.inserted().is_empty());
    }

    #[test]
    fn two_browser_fields_under_one_hwnd_abort_insertion() {
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let mut d = ready(focus.clone(), input.clone(), "hello");
        d.on_hotkey(Edge::Pressed).unwrap();
        focus.set(Some(FocusTarget {
            element: 31,
            ..editor()
        }));
        assert_eq!(
            d.on_hotkey(Edge::Released).err(),
            Some(VoiceError::Focus(FocusCheck::Moved))
        );
        assert!(input.inserted().is_empty());
    }

    #[test]
    fn stop_during_insert_does_not_type_the_rest() {
        let controller = Controller::default();
        let focus = FakeFocus::default();
        let input = FakeTextInput::watching(focus.clone());
        focus.set(Some(editor()));
        let s = controller.begin(SessionKind::Dictation).unwrap();
        controller.bind_focus(&s, editor()).unwrap();
        controller.stop(StopReason::KillSwitch);
        let mut input = input;
        assert_eq!(
            insert_dictation(&controller, &s, &focus, &mut input, "hello"),
            Err(VoiceError::Focus(FocusCheck::Stale))
        );
        assert!(input.inserted().is_empty());
    }

    fn orbiter() -> FocusTarget {
        FocusTarget {
            app_id: "orbit".into(),
            pid: std::process::id(),
            window: 99,
            control: 1,
            element: 1,
        }
    }

    #[test]
    fn orbiter_is_never_what_a_press_binds_to() {
        let focus = FakeFocus::default();
        // Windows names no target while Orbiter is in front; the others name Orbiter.
        for in_front in [None, Some(orbiter())] {
            focus.set(in_front);
            focus.set_previous(None);
            assert_eq!(Aim::take(&focus), None);
            focus.set_previous(Some(orbiter()));
            assert_eq!(Aim::take(&focus), None);
            focus.set_previous(Some(editor()));
            match Aim::take(&focus) {
                Some(Aim::Window(window)) => assert_eq!((window.pid, window.window), (1, 10)),
                other => panic!("expected the window used before Orbiter, got {other:?}"),
            }
        }
        focus.set(Some(editor()));
        assert_eq!(Aim::take(&focus), Some(Aim::Field(editor())));
    }

    #[test]
    fn dictation_started_in_orbiter_goes_to_the_window_used_before_it() {
        for in_front in [None, Some(orbiter())] {
            let focus = FakeFocus::default();
            let input = FakeTextInput::watching(focus.clone());
            focus.set(in_front);
            focus.set_previous(Some(editor()));
            let mut d = ready(focus.clone(), input.clone(), "hello");
            d.on_hotkey(Edge::Pressed).unwrap();
            assert_ne!(
                focus.current().ok(),
                Some(editor()),
                "the keyboard left Orbiter before the words were ready"
            );
            d.on_hotkey(Edge::Released).unwrap();
            assert_eq!(input.inserted(), vec![(editor(), "hello".to_string())]);
            assert!(!input.pressed_enter());
        }
    }

    #[test]
    fn a_window_that_closed_or_a_third_app_is_not_typed_into() {
        let third = FocusTarget {
            pid: 3,
            window: 30,
            ..editor()
        };
        for (now, previous) in [(None, None), (Some(third), Some(editor()))] {
            let focus = FakeFocus::default();
            let input = FakeTextInput::watching(focus.clone());
            focus.set_previous(Some(editor()));
            let mut d = ready(focus.clone(), input.clone(), "hello");
            d.on_hotkey(Edge::Pressed).unwrap();
            focus.set(now);
            focus.set_previous(previous);
            assert_eq!(
                d.on_hotkey(Edge::Released).err(),
                Some(VoiceError::Focus(FocusCheck::Moved))
            );
            assert!(input.inserted().is_empty());
        }
    }
}
