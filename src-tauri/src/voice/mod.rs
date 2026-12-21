//! Voice search and dictation (Phase 1A, R8 and R9). Placeholder for #209: the push-to-talk flow
//! and the dictation insert path are wired against the `os` traits and the session controller so
//! they can be tested with fakes; the real STT engine and the UI arrive in W7-1.x.
//!
//! Fixed-phrase intent (`find`, `open`, `search … in <provider>`) lives in `intent` and makes no
//! model call (#217). Optional AI classification of unresolved speech lives in `route` and runs
//! only after the user opts in (#234). Default settings never call a model.
//!
//! This module names no desktop-shell type and no platform: it sees the microphone, the hotkey
//! and the focused window only through `crate::os` traits.

// The contracts land before their first caller (W7-1.x); until then only the tests use them.
#![allow(dead_code)]

pub mod intent;
pub mod route;

use crate::os::{AudioError, AudioIn, Edge, Focus, FocusError, InsertError, InsertText, TextInput};
use crate::ptt::TalkMode;
use crate::session::{
    CancelToken, Controller, FocusCheck, Outcome, Phase, Session, SessionKind, StopReason, Worker,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Speech to text over 16 kHz mono samples. Local by default (principle 3); the audio and the
/// text it returns are never persisted or logged (principle 2).
pub trait Transcriber: Send + Sync {
    fn transcribe(&self, samples: &[i16], cancel: &CancelToken) -> Result<String, SttError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SttError {
    Cancelled,
    NoSpeech,
    /// No model or engine installed; the UI offers to fetch one and keeps typed Find working.
    Missing(String),
    Engine(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceError {
    Audio(AudioError),
    Stt(SttError),
    Insert(InsertError),
    Focus(FocusCheck),
    /// Another session holds the controller.
    Busy,
    /// Stopped by the user before a result; nothing is applied.
    Stopped,
    /// The microphone did not close when asked; the session has been stopped regardless.
    Stuck,
}

/// How long `release` waits for the capture worker to hand over its samples. The capture loop
/// polls in 20 ms steps, so this is generous.
const CAPTURE_HANDOVER: Duration = Duration::from_secs(2);
const FRAME_POLL: Duration = Duration::from_millis(20);

struct Recording {
    session: Session,
    end_of_utterance: Arc<AtomicBool>,
    capture: Worker<Result<Vec<i16>, AudioError>>,
}

/// What one hotkey edge did.
pub enum Step {
    Listening(Session),
    Transcribing(Utterance),
    Ignored,
}

/// An utterance being transcribed.
pub struct Utterance {
    controller: Controller,
    pub session: Session,
    stt: Worker<Result<String, SttError>>,
}

impl Utterance {
    /// The recognised text, or why there is none. Ends the session either way, except on
    /// `Ok(None)` (still running at the deadline).
    pub fn wait(&self, timeout: Duration) -> Result<Option<String>, VoiceError> {
        match self.stt.join(timeout) {
            Outcome::Done(Ok(text)) => {
                self.controller.end(&self.session, StopReason::Finished);
                Ok(Some(text))
            }
            Outcome::Done(Err(e)) => {
                self.controller
                    .end(&self.session, StopReason::Failed(format!("{e:?}")));
                Err(VoiceError::Stt(e))
            }
            Outcome::Cancelled => Err(VoiceError::Stopped),
            Outcome::Pending => Ok(None),
        }
    }
}

/// Push-to-talk: press opens the microphone, release closes it and starts STT. Toggle mode, and
/// Hold when the hotkey cannot report release, ends the utterance on a second press.
pub struct PushToTalk {
    controller: Controller,
    audio: Box<dyn AudioIn>,
    stt: Arc<dyn Transcriber>,
    toggle: bool,
    recording: Option<Recording>,
}

impl PushToTalk {
    pub fn new(
        controller: Controller,
        audio: Box<dyn AudioIn>,
        stt: Arc<dyn Transcriber>,
        supports_release: bool,
    ) -> Self {
        Self::with_mode(controller, audio, stt, TalkMode::Hold, supports_release)
    }

    pub fn with_mode(
        controller: Controller,
        audio: Box<dyn AudioIn>,
        stt: Arc<dyn Transcriber>,
        mode: TalkMode,
        supports_release: bool,
    ) -> Self {
        Self {
            controller,
            audio,
            stt,
            toggle: mode.effective(supports_release) == TalkMode::Toggle,
            recording: None,
        }
    }

    pub fn on_hotkey(&mut self, edge: Edge) -> Result<Step, VoiceError> {
        // A stop from anywhere else (kill switch, indicator, focus) leaves a dead recording here;
        // forget it, so neither the release nor the next press picks it back up.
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
            _ => Ok(Step::Ignored),
        }
    }

    fn start(&mut self) -> Result<Step, VoiceError> {
        let session = self
            .controller
            .begin(SessionKind::VoiceSearch)
            .map_err(|_| VoiceError::Busy)?;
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
                // After release, keep reading without waiting until the buffer is empty: the
                // last words are already captured and must not be cut off.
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
                return Err(VoiceError::Busy);
            }
        };
        self.recording = Some(Recording {
            session: session.clone(),
            end_of_utterance,
            capture,
        });
        Ok(Step::Listening(session))
    }

    fn finish(&mut self) -> Result<Step, VoiceError> {
        let Some(rec) = self.recording.take() else {
            return Ok(Step::Ignored);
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
        Ok(Step::Transcribing(Utterance {
            controller: self.controller.clone(),
            session: rec.session,
            stt: worker,
        }))
    }
}

/// Inserts dictated text into the window the session was bound to, after checking focus has not
/// moved. Line breaks are refused, not translated: R9 never submits.
pub fn insert_dictation(
    controller: &Controller,
    session: &Session,
    focus: &dyn Focus,
    input: &mut dyn TextInput,
    text: &str,
) -> Result<(), VoiceError> {
    let text = InsertText::new(text).map_err(VoiceError::Insert)?;
    let now = focus.current().map_err(|e| match e {
        FocusError::NoTarget | FocusError::Unknowable | FocusError::Backend(_) => {
            VoiceError::Insert(InsertError::FocusMoved)
        }
    })?;
    let target = controller
        .revalidate_focus(session, &now)
        .map_err(VoiceError::Focus)?;
    controller.set_phase(session, Phase::Inserting);
    input.insert(&target, &text).map_err(VoiceError::Insert)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{FakeAudioIn, FakeFocus, FakeHotkey, FakeKillSwitch, FakeTextInput};
    use crate::os::{Chord, FocusTarget, Hotkey, HotkeyEvent, KillSwitch, ObservedKey};
    use std::sync::mpsc;
    use std::time::Instant;

    /// Reports how many samples it heard, so the test can see the whole utterance arrived.
    struct CountingStt;

    impl Transcriber for CountingStt {
        fn transcribe(&self, samples: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            cancel.check().map_err(|_| SttError::Cancelled)?;
            Ok(format!("{} samples", samples.len()))
        }
    }

    /// A model that would take a minute, unless cancelled.
    struct SlowStt;

    impl Transcriber for SlowStt {
        fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            cancel
                .wait(Duration::from_secs(60))
                .map_err(|_| SttError::Cancelled)?;
            Ok("too late".into())
        }
    }

    fn chord() -> Chord {
        Chord {
            ctrl: true,
            alt: false,
            shift: true,
            meta: false,
            code: "Space".into(),
        }
    }

    /// Wires a fake hotkey to a channel, the way the real controller thread will receive edges.
    fn hotkey(
        supports_release: bool,
    ) -> (FakeHotkey, crate::os::HotkeyId, mpsc::Receiver<HotkeyEvent>) {
        let mut hk = FakeHotkey::new(supports_release);
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let id = hk
            .register(
                &chord(),
                Arc::new(move |e| tx.lock().unwrap().send(e).unwrap()),
            )
            .unwrap();
        (hk, id, rx)
    }

    fn drive(ptt: &mut PushToTalk, rx: &mpsc::Receiver<HotkeyEvent>) -> Vec<Step> {
        rx.try_iter()
            .map(|e| ptt.on_hotkey(e.edge).unwrap())
            .collect()
    }

    #[test]
    fn push_to_talk_runs_end_to_end_with_no_device() {
        let controller = Controller::default();
        let audio = FakeAudioIn::tones(5, 320);
        let live = audio.live_streams();
        let (hk, id, rx) = hotkey(true);
        let mut ptt = PushToTalk::new(
            controller.clone(),
            Box::new(audio),
            Arc::new(CountingStt),
            hk.supports_release(),
        );

        hk.press(id);
        assert!(matches!(
            drive(&mut ptt, &rx).as_slice(),
            [Step::Listening(_)]
        ));
        assert_eq!(
            controller.snapshot().active.map(|a| a.2),
            Some(Phase::Listening)
        );

        hk.release(id);
        let mut steps = drive(&mut ptt, &rx);
        let Some(Step::Transcribing(utterance)) = steps.pop() else {
            panic!("release did not start STT")
        };
        assert_eq!(
            live.load(Ordering::SeqCst),
            0,
            "the microphone is still open after release"
        );

        assert_eq!(
            utterance.wait(Duration::from_secs(5)),
            Ok(Some("1600 samples".into()))
        );
        let snap = controller.snapshot();
        assert_eq!(snap.active, None);
        assert_eq!(
            snap.last_stop,
            Some((utterance.session.id, StopReason::Finished))
        );
    }

    #[test]
    fn without_release_a_second_press_ends_the_utterance() {
        let controller = Controller::default();
        let (hk, id, rx) = hotkey(false);
        let mut ptt = PushToTalk::new(
            controller,
            Box::new(FakeAudioIn::tones(2, 160)),
            Arc::new(CountingStt),
            hk.supports_release(),
        );
        hk.press(id);
        hk.release(id); // never delivered
        assert!(matches!(
            drive(&mut ptt, &rx).as_slice(),
            [Step::Listening(_)]
        ));
        hk.press(id);
        let mut steps = drive(&mut ptt, &rx);
        let Some(Step::Transcribing(u)) = steps.pop() else {
            panic!("second press did not end the utterance")
        };
        assert_eq!(
            u.wait(Duration::from_secs(5)),
            Ok(Some("320 samples".into()))
        );
    }

    #[test]
    fn hold_mode_starts_on_press_and_sends_on_release() {
        let controller = Controller::default();
        let (hk, id, rx) = hotkey(true);
        let mut ptt = PushToTalk::with_mode(
            controller.clone(),
            Box::new(FakeAudioIn::tones(4, 80)),
            Arc::new(CountingStt),
            TalkMode::Hold,
            hk.supports_release(),
        );
        hk.press(id);
        assert!(matches!(
            drive(&mut ptt, &rx).as_slice(),
            [Step::Listening(_)]
        ));
        hk.release(id);
        let mut steps = drive(&mut ptt, &rx);
        let Some(Step::Transcribing(u)) = steps.pop() else {
            panic!("release did not send")
        };
        assert_eq!(
            u.wait(Duration::from_secs(5)),
            Ok(Some("320 samples".into()))
        );
        assert_eq!(controller.snapshot().active, None);
    }

    #[test]
    fn toggle_mode_ignores_release_and_stops_on_the_second_press() {
        let controller = Controller::default();
        let (hk, id, rx) = hotkey(true);
        let mut ptt = PushToTalk::with_mode(
            controller,
            Box::new(FakeAudioIn::tones(3, 80)),
            Arc::new(CountingStt),
            TalkMode::Toggle,
            hk.supports_release(),
        );
        hk.press(id);
        hk.release(id);
        assert!(matches!(
            drive(&mut ptt, &rx).as_slice(),
            [Step::Listening(_), Step::Ignored]
        ));
        hk.press(id);
        let mut steps = drive(&mut ptt, &rx);
        let Some(Step::Transcribing(u)) = steps.pop() else {
            panic!("second press did not end the utterance")
        };
        assert_eq!(
            u.wait(Duration::from_secs(5)),
            Ok(Some("240 samples".into()))
        );
    }

    #[test]
    fn hold_falls_back_to_toggle_when_the_hotkey_cannot_report_release() {
        let controller = Controller::default();
        let (hk, id, rx) = hotkey(false);
        let mut ptt = PushToTalk::with_mode(
            controller,
            Box::new(FakeAudioIn::tones(2, 160)),
            Arc::new(CountingStt),
            TalkMode::Hold,
            hk.supports_release(),
        );
        hk.press(id);
        hk.release(id);
        assert!(matches!(
            drive(&mut ptt, &rx).as_slice(),
            [Step::Listening(_)]
        ));
        hk.press(id);
        let mut steps = drive(&mut ptt, &rx);
        let Some(Step::Transcribing(u)) = steps.pop() else {
            panic!("fallback toggle did not end on the second press")
        };
        assert_eq!(
            u.wait(Duration::from_secs(5)),
            Ok(Some("320 samples".into()))
        );
    }

    #[test]
    fn esc_esc_cancels_transcription_and_both_escapes_still_reach_other_apps() {
        let controller = Controller::default();
        let mut kill = FakeKillSwitch::default();
        let stop = controller.clone();
        kill.arm(Arc::new(move |_| {
            stop.stop(StopReason::KillSwitch);
        }))
        .unwrap();

        let mut ptt = PushToTalk::new(
            controller.clone(),
            Box::new(FakeAudioIn::tones(3, 160)),
            Arc::new(SlowStt),
            true,
        );
        ptt.on_hotkey(Edge::Pressed).unwrap();
        let Step::Transcribing(u) = ptt.on_hotkey(Edge::Released).unwrap() else {
            panic!("no utterance")
        };
        assert_eq!(
            u.wait(Duration::from_millis(10)),
            Ok(None),
            "the slow model should still be running"
        );

        // One Esc alone is just an Esc for whoever has focus.
        kill.key(ObservedKey::Escape, Edge::Pressed, 0);
        kill.key(ObservedKey::Escape, Edge::Released, 50);
        assert!(controller.is_live(&u.session));

        let started = Instant::now();
        kill.key(ObservedKey::Escape, Edge::Pressed, 200);
        kill.key(ObservedKey::Escape, Edge::Released, 250);
        assert_eq!(u.wait(Duration::from_secs(5)), Err(VoiceError::Stopped));
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "stop waited behind the model"
        );
        assert_eq!(
            controller.snapshot().last_stop,
            Some((u.session.id, StopReason::KillSwitch))
        );
        assert_eq!(kill.forwarded().len(), 4, "the kill switch swallowed a key");
    }

    #[test]
    fn a_release_after_a_stop_does_not_transcribe() {
        let controller = Controller::default();
        let mut ptt = PushToTalk::new(
            controller.clone(),
            Box::new(FakeAudioIn::tones(3, 160)),
            Arc::new(CountingStt),
            true,
        );
        ptt.on_hotkey(Edge::Pressed).unwrap();
        controller.stop(StopReason::Indicator);
        assert!(matches!(
            ptt.on_hotkey(Edge::Released).unwrap(),
            Step::Ignored
        ));
        assert_eq!(controller.snapshot().active, None);
    }

    #[test]
    fn a_refused_microphone_is_reported_and_leaves_nothing_running() {
        let controller = Controller::default();
        let mut ptt = PushToTalk::new(
            controller.clone(),
            Box::new(FakeAudioIn::failing(AudioError::PermissionDenied)),
            Arc::new(CountingStt),
            true,
        );
        assert_eq!(
            ptt.on_hotkey(Edge::Pressed).err(),
            Some(VoiceError::Audio(AudioError::PermissionDenied))
        );
        assert_eq!(controller.snapshot().active, None);
    }

    #[test]
    fn dictation_inserts_only_into_the_bound_window_and_never_submits() {
        let controller = Controller::default();
        let focus = FakeFocus::default();
        let mut input = FakeTextInput::default();
        let editor = FocusTarget {
            app_id: "code".into(),
            pid: 1,
            window: 10,
        };
        focus.set(Some(editor.clone()));

        let s = controller.begin(SessionKind::Dictation).unwrap();
        controller.bind_focus(&s, focus.current().unwrap()).unwrap();
        insert_dictation(&controller, &s, &focus, &mut input, "hello world").unwrap();
        assert_eq!(
            insert_dictation(&controller, &s, &focus, &mut input, "and send\n"),
            Err(VoiceError::Insert(InsertError::WouldSubmit))
        );

        focus.set(Some(FocusTarget {
            window: 11,
            ..editor.clone()
        }));
        assert_eq!(
            insert_dictation(&controller, &s, &focus, &mut input, "elsewhere"),
            Err(VoiceError::Focus(FocusCheck::Moved))
        );
        assert_eq!(input.inserted(), vec![(editor, "hello world".to_string())]);
        assert!(!controller.is_live(&s));
    }
}
