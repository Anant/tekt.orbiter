//! Voice search and dictation (Phase 1A, R8 and R9). The push-to-talk flow and the dictation
//! insert path are wired against the `os` traits and the session controller. Consent lives here
//! so the microphone cannot open without it.
//!
//! The one voice grammar (`find`, `open`, `ask`, `new chat`) lives in `intent` and makes no model
//! call (#217, #331). It sees saved items only through `intent::MemoryIndex`, which `memory`
//! implements over SQLite. Optional AI classification of unresolved speech lives in `route` and runs
//! only after the user opts in (#234). Default settings never call a model.
//!
//! This module names no desktop-shell type and no platform: it sees the microphone, the hotkey
//! and the focused window only through `crate::os` traits.

// Host wiring lands in `voice_host`; some helpers are still reached from tests first.
#![allow(dead_code)]

pub mod consent;
pub mod cpal_audio;
pub mod deadline;
mod dictation;
pub mod endpoint;
pub mod intent;
pub mod live;
pub mod memory;
pub mod os;
pub mod os_intent;
pub mod partial;
pub mod route;

pub use dictation::{insert_dictation, Aim};
#[allow(unused_imports)]
pub use dictation::{Dictation, DictationStep};
#[allow(unused_imports)]
pub use os::{chosen_audio, default_audio, Audio};

use crate::os::{AudioError, AudioIn, Edge, InsertError};
use crate::ptt::TalkMode;
use crate::session::{
    CancelToken, Controller, FocusCheck, Outcome, Phase, Session, SessionKind, StopReason, Worker,
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Speech to text over 16 kHz mono samples. Local by default (principle 3); the audio and the
/// text it returns are never persisted or logged (principle 2).
pub trait Transcriber: Send + Sync {
    fn local_preview(&self) -> bool {
        false
    }
    /// Loads whatever the first call would otherwise wait for.
    fn prepare(&self, _: &CancelToken) -> Result<(), SttError> {
        Ok(())
    }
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
    /// Another session holds the controller. A press during transcription is only this.
    Busy,
    /// The capture worker did not start. The session is already stopped with the cause.
    /// Not [`Busy`]: the controller was free, and this failure must stay visible.
    Spawn(String),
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
    preview: Option<partial::Preview>,
    session: Session,
    end_of_utterance: Arc<AtomicBool>,
    capture: Worker<Result<Vec<i16>, AudioError>>,
    /// The engine chosen when listening started. A later settings change must not
    /// send this recording to a different recipient.
    stt: Arc<dyn Transcriber>,
}

/// What one hotkey edge did.
pub enum Step {
    Listening(Session),
    Transcribing(Utterance),
    Ignored,
}

/// Quietest level the meter reports. Silence and an empty frame read as this, not as -inf.
pub const SILENCE_DBFS: f32 = -100.0;

/// RMS of one frame in dBFS, for the listening glow (#276). The samples themselves stay in the
/// capture worker.
pub fn frame_dbfs(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return SILENCE_DBFS;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let rms = (sum / samples.len() as f64).sqrt() / 32_768.0;
    if rms <= 0.0 {
        return SILENCE_DBFS;
    }
    ((20.0 * rms.log10()) as f32).max(SILENCE_DBFS)
}

/// The latest frame's level, shared with whoever paints it. Stored as f32 bits.
#[derive(Clone)]
pub struct Meter(Arc<AtomicU32>);

impl Default for Meter {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(SILENCE_DBFS.to_bits())))
    }
}

impl Meter {
    pub fn dbfs(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, dbfs: f32) {
        self.0.store(dbfs.to_bits(), Ordering::Relaxed);
    }
}

/// An utterance being transcribed.
pub struct Utterance {
    controller: Controller,
    pub session: Session,
    /// How long the user spoke. The wait for a transcript scales with it.
    pub recorded: Duration,
    stt: Worker<Result<String, SttError>>,
}

impl Utterance {
    /// The recognised text without ending the session. Dispatch still has to see a live
    /// session so a cancel or a focus check can refuse the result.
    pub fn take(&self, timeout: Duration) -> Result<Option<String>, VoiceError> {
        match self.stt.join(timeout) {
            Outcome::Done(Ok(text)) => Ok(Some(text)),
            Outcome::Done(Err(e)) => Err(VoiceError::Stt(e)),
            Outcome::Cancelled => Err(VoiceError::Stopped),
            Outcome::Pending => Ok(None),
        }
    }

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
    pub preview_sink: Option<partial::Sink>,
    controller: Controller,
    audio: Box<dyn AudioIn>,
    stt: Arc<dyn Transcriber>,
    toggle: bool,
    recording: Option<Recording>,
    meter: Meter,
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
            preview_sink: None,
            toggle: mode.effective(supports_release) == TalkMode::Toggle,
            recording: None,
            meter: Meter::default(),
        }
    }

    pub fn meter(&self) -> Meter {
        self.meter.clone()
    }

    /// The next capture uses this engine. A recording already open keeps the engine it started with.
    pub fn set_transcriber(&mut self, stt: Arc<dyn Transcriber>) {
        self.stt = stt;
    }

    /// The next capture opens this input. One already open keeps the stream it has.
    pub fn set_audio(&mut self, audio: Box<dyn AudioIn>) {
        self.audio = audio;
    }

    pub fn fell_back(&self) -> bool {
        self.audio.fell_back()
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
        let meter = self.meter.clone();
        meter.set(SILENCE_DBFS);
        let (frames, preview) = self
            .preview_sink
            .clone()
            .filter(|_| {
                let state = self.controller.snapshot();
                self.stt.local_preview() && state.workers_in_flight + 2 <= state.worker_limit
            })
            .and_then(|sink| {
                partial::Preview::start(
                    &self.controller,
                    &session,
                    self.stt.clone(),
                    sink,
                    end.clone(),
                )
            })
            .unzip();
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
                        Ok(Some(frame)) => {
                            meter.set(frame_dbfs(&frame.samples));
                            samples.extend_from_slice(&frame.samples);
                            if !ending {
                                if let Some(frames) = &frames {
                                    frames.offer(&frame.samples);
                                }
                            }
                        }
                        Ok(None) if ending => break,
                        Ok(None) => {}
                        Err(AudioError::Closed) => break,
                        Err(e) => return Err(e),
                    }
                }
                drop(stream);
                meter.set(SILENCE_DBFS);
                Ok(samples)
            });
        let capture = match capture {
            Ok(w) => w,
            Err(e) => {
                self.controller.end(
                    &session,
                    StopReason::Failed(format!("capture worker: {e:?}")),
                );
                // A failed spawn is this session's own failure. Busy is only "another
                // session still holds the controller", so a later transcript can drop a
                // press that was refused while it was still running.
                return Err(VoiceError::Spawn(format!("{e:?}")));
            }
        };
        self.recording = Some(Recording {
            session: session.clone(),
            end_of_utterance,
            capture,
            preview,
            stt: self.stt.clone(),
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
        let stt = rec.stt;
        let recorded = deadline::recorded(samples.len());
        let worker = self
            .controller
            .spawn(&rec.session, move |cancel: &CancelToken| {
                match rec.preview {
                    Some(preview) => preview.finish(stt.as_ref(), &samples, cancel),
                    None => partial::transcribe(stt.as_ref(), &samples, cancel),
                }
            })
            .map_err(|_| VoiceError::Stopped)?;
        Ok(Step::Transcribing(Utterance {
            controller: self.controller.clone(),
            session: rec.session,
            recorded,
            stt: worker,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{FakeAudioIn, FakeFocus, FakeHotkey, FakeKillSwitch, FakeTextInput};
    use crate::os::{
        Chord, Focus, FocusTarget, Hotkey, HotkeyEvent, InsertError, KillSwitch, ObservedKey,
    };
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

    #[test]
    fn the_meter_reads_frame_loudness_in_dbfs() {
        assert_eq!(frame_dbfs(&[]), SILENCE_DBFS);
        assert_eq!(frame_dbfs(&[0; 160]), SILENCE_DBFS);
        let full = frame_dbfs(&[i16::MAX, i16::MIN, i16::MAX, i16::MIN]);
        assert!(full > -0.1 && full <= 0.0, "{full}");
        let tenth = frame_dbfs(&[3277, -3277, 3277, -3277]);
        assert!((tenth + 20.0).abs() < 0.1, "{tenth}");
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
            control: 20,
            element: 30,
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
