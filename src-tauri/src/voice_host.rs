//! Desktop glue for voice: consent, the session controller, the kill switch and the commands
//! the window calls. `voice/` itself names no Tauri type.

pub mod drive;
pub mod guide;
use crate::os::capture::Exclusions;
use crate::os::{
    self, AudioIn, Clipboard, Edge, Focus, InsertError, KillSwitch, KillTrip, TextInput,
};
use crate::ptt::{Gesture, GestureStep, TalkMode};
use crate::session::{
    CancelToken, Controller, FocusCheck, Phase, Session, SessionId, SessionKind, Snapshot,
    StopReason,
};
use crate::voice::consent::{refuse_reason, MicConsent};
use crate::voice::deadline::transcribe_timeout;
use crate::voice::intent::{self, Command, MemoryIndex, Scope};
use crate::voice::memory::SavedIndex;
use crate::voice::os_intent::{self, NativeApps, Saved};
use crate::voice::{Aim, Meter, PushToTalk, Step, SttError, Transcriber, VoiceError};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const STATUS_EVENT: &str = "voice-status";
pub const LEVEL_EVENT: &str = "voice-level";
/// The glow follows the microphone at 30 Hz (#276).
pub const LEVEL_PERIOD: Duration = Duration::from_millis(33);
/// A locked capture ends itself after this much quiet, or at `LOCK_MAX` whatever is heard.
pub const LOCK_SILENCE: Duration = Duration::from_millis(2_500);
pub const LOCK_MAX: Duration = Duration::from_secs(120);
/// Below this the room counts as quiet: the bottom of the -50..-10 dBFS range the glow maps.
pub const QUIET_DBFS: f32 = -50.0;

/// Where the host reports to: the window, or a test.
pub trait Link: Send + Sync {
    fn status(&self, status: VoiceStatus);
    fn level(&self, level: Level);
    /// A locked capture went quiet or ran out of time: send it as if tapped again.
    fn auto_send(&self);
    /// The microphone has just opened, or has just closed for whatever reason.
    fn microphone(&self) {}
    /// Route `text` while `session` is still live. The default does nothing, so a test
    /// that only checks the transcript never calls a model.
    fn deliver(
        &self,
        _session: &Session,
        _text: &str,
        _controller: &Controller,
    ) -> Result<(), String> {
        Ok(())
    }
}

/// Voice is saved as off. The microphone stays closed and nothing is sent for recognition.
const VOICE_OFF: &str = "Voice is turned off. Turn it on in Preferences to use the microphone.";
/// Dispatch noticed a stop. The stop already painted itself; this is not an error toast.
const STOPPED_DELIVERY: &str = "stopped";
const HANDOFF_NONE: u8 = 0;
const HANDOFF_STARTING: u8 = 1;
const HANDOFF_STOPPED: u8 = 2;

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The session this reading belongs to, so a late reading cannot light a finished capture.
    pub session: u64,
    pub dbfs: f32,
}

pub struct VoiceHost {
    pub controller: Controller,
    consent: Mutex<MicConsent>,
    /// `None` until saved voice settings have been applied. `Some(false)` is voice turned off:
    /// the microphone stays closed. Tests leave this `None` and gate on microphone consent only.
    voice_gate: Mutex<Option<bool>>,
    dictation: Mutex<bool>,
    db_path: Mutex<PathBuf>,
    /// The window says whether Drive is open. Off until it does, so the screen stays shut.
    drive: AtomicBool,
    /// A Drive that voice asked for and that has no session yet: `HANDOFF_STARTING`, then
    /// `HANDOFF_STOPPED` if Stop came first. The panel shows Stop before the session exists.
    handoff: AtomicU8,
    models_root: Mutex<PathBuf>,
    kill: Mutex<Box<dyn KillSwitch>>,
    kill_armed: Mutex<KillHolds>,
    ptt: Mutex<PushToTalk>,
    gesture: Arc<Mutex<Gesture>>,
    meter: Meter,
    epoch: Instant,
    last_error: Arc<Mutex<Option<String>>>,
    /// The picked microphone's name. `None` is the system default.
    microphone: Mutex<Option<String>>,
    /// Said while a capture runs on another microphone than the picked one.
    notice: Mutex<Option<String>>,
    /// The final text of the last finished capture, held in memory only for the ready flash.
    transcript: Arc<Mutex<Option<(SessionId, String)>>>,
    /// Shared with the worker that hears a spoken stop.
    guide: Arc<guide::Desk>,
    /// What Guide never looks at. A capture in progress reads it too, so an app added now counts now.
    guide_excluded: Exclusions,
    /// Serializes store reads with applying them, so a slower refresh cannot restore an older row.
    refresh: Mutex<()>,
    /// Stop ends a spoken routine between steps. Principle 9.
    routine_cancel: AtomicBool,
}

/// Who needs the Esc-Esc hook. It observes keys everywhere, so it is on while voice is, or while a
/// Drive approval or a Guide turn the user started is open, and at no other time (principle 8).
#[derive(Default)]
struct KillHolds {
    armed: bool,
    voice: bool,
    turns: usize,
}

/// Keeps the hook for one Drive session, or for one Guide turn and its pointer.
pub struct EscapeHold {
    app: AppHandle,
    /// False where the platform cannot observe keys outside Orbiter's own window.
    pub armed: bool,
}

impl EscapeHold {
    pub fn hold(app: &AppHandle) -> Self {
        let armed = app
            .state::<VoiceHost>()
            .hold_kill_switch(|holds| holds.turns += 1, trip(app.clone()));
        Self {
            app: app.clone(),
            armed,
        }
    }
}

impl Drop for EscapeHold {
    fn drop(&mut self) {
        self.app
            .state::<VoiceHost>()
            .release_kill_switch(|holds| holds.turns = holds.turns.saturating_sub(1));
    }
}

fn trip(host: AppHandle) -> os::Sink<KillTrip> {
    Arc::new(move |_trip: KillTrip| {
        if let Some(state) = host.try_state::<VoiceHost>() {
            // Stop first. Emitting UI is not allowed to delay the cancel.
            state.stop(StopReason::KillSwitch);
            if let Some(models) = host.try_state::<crate::model_clients::InFlight>() {
                models.cancel_all();
            }
            let status = state.status();
            let emit_app = host.clone();
            let _ = std::thread::Builder::new()
                .name("orbit-kill-ui".into())
                .spawn(move || {
                    let _ = emit_app.emit(STATUS_EVENT, status);
                });
        }
    })
}

#[derive(Serialize, Clone, Debug)]
pub struct VoiceStatus {
    pub consent: MicConsent,
    pub microphone: bool,
    pub listening: bool,
    pub phase: Option<Phase>,
    pub kind: Option<SessionKind>,
    pub last_stop: Option<StopReason>,
    pub kill_switch: bool,
    pub error: Option<String>,
    /// The picked microphone is gone and this capture uses the system default.
    pub notice: Option<String>,
    /// The live session, or else the one that ended last.
    pub session: Option<u64>,
    /// Tap-to-lock or Toggle: listening continues after the key is let go.
    pub locked: bool,
    /// Final text of `session`, once it finished.
    pub transcript: Option<String>,
    pub snapshot: Snapshot,
}

struct MissingStt;

impl Transcriber for MissingStt {
    fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        Err(SttError::Missing(
            "speech recognition is not installed yet".into(),
        ))
    }
}

impl VoiceHost {
    pub fn new() -> Self {
        Self::with_devices(
            crate::voice::default_audio(),
            Arc::new(crate::stt::UnconfiguredStt),
        )
    }

    pub fn with_devices(audio: Box<dyn AudioIn>, stt: Arc<dyn Transcriber>) -> Self {
        let controller = Controller::default();
        // The gesture decides hold, tap-to-lock and toggle; the recorder only sees hold edges.
        let ptt = PushToTalk::new(controller.clone(), audio, stt, true);
        Self {
            meter: ptt.meter(),
            ptt: Mutex::new(ptt),
            gesture: Arc::new(Mutex::new(Gesture::new(TalkMode::Hold))),
            epoch: Instant::now(),
            controller,
            consent: Mutex::new(MicConsent::Unset),
            voice_gate: Mutex::new(None),
            dictation: Mutex::new(false),
            db_path: Mutex::new(PathBuf::new()),
            drive: AtomicBool::new(false),
            handoff: AtomicU8::new(HANDOFF_NONE),
            models_root: Mutex::new(PathBuf::new()),
            kill: Mutex::new(os::kill_switch()),
            kill_armed: Mutex::default(),
            last_error: Arc::new(Mutex::new(None)),
            microphone: Mutex::new(None),
            notice: Mutex::new(None),
            transcript: Arc::new(Mutex::new(None)),
            guide: Arc::default(),
            guide_excluded: Exclusions::default(),
            refresh: Mutex::new(()),
            routine_cancel: AtomicBool::new(false),
        }
    }

    pub fn set_store_paths(&self, db_path: PathBuf, models_root: PathBuf) {
        *lock(&self.db_path) = db_path;
        *lock(&self.models_root) = models_root;
    }

    fn stream_to(&self, app: AppHandle) {
        lock(&self.ptt).preview_sink = Some(Arc::new(move |event| {
            let _ = app.emit_to("main", "voice:partial-transcript", event);
        }));
    }

    pub fn set_transcriber(&self, stt: Arc<dyn Transcriber>) {
        lock(&self.ptt).set_transcriber(stt);
    }

    /// The next capture opens `audio`, which is the picked microphone of this name.
    fn set_microphone(&self, name: Option<String>, audio: Box<dyn AudioIn>) {
        *lock(&self.microphone) = name;
        lock(&self.ptt).set_audio(audio);
    }

    /// Apply the saved voice row. A fresh install, or voice turned off, closes the microphone
    /// and installs no engine that can call a provider. Switching engines does not restart the app.
    pub fn apply_saved(
        &self,
        app: &AppHandle,
        voice: &crate::voice_settings::VoiceSettings,
        root: &std::path::Path,
    ) {
        self.stream_to(app.clone());
        let ready = voice.enabled && crate::voice_settings::consent_is_current(&voice.consent);
        *lock(&self.voice_gate) = Some(ready);
        *lock(&self.dictation) = ready && voice.dictation;
        let settings = if ready {
            voice.stt.clone()
        } else {
            crate::voice_settings::SttSettings {
                engine: crate::voice_settings::SttEngine::None,
                confirmed_recipient: None,
                ..voice.stt.clone()
            }
        };
        self.set_transcriber(crate::stt::select_transcriber(
            &settings,
            root,
            crate::stt::upload_guard(&app.state::<crate::Database>(), voice),
        ));
        let picked = voice.microphone.clone();
        self.set_microphone(
            picked.as_ref().map(|mic| mic.name.clone()),
            crate::voice::chosen_audio(picked.map(|mic| mic.id)),
        );
        if !voice.guide {
            self.stop_guide();
        }
        if ready {
            if self.consent() != MicConsent::Granted {
                self.set_consent(MicConsent::Granted);
            }
            self.arm_kill_switch(app.clone());
        } else {
            self.stop_listening();
            // An explicit refusal stays denied. Turning it back into Unset reopens the prompt.
            if self.consent() == MicConsent::Granted {
                self.set_consent(MicConsent::Unset);
            }
            self.disarm_kill_switch();
        }
        let _ = app.emit(STATUS_EVENT, self.status());
    }

    /// The saved mode, after a hotkey without key-up has turned Hold into Toggle.
    pub fn set_mode(&self, mode: TalkMode) {
        lock(&self.gesture).set_mode(mode);
    }

    pub fn load_consent(&self, raw: Option<&str>) {
        let consent = raw.map(MicConsent::parse).unwrap_or(MicConsent::Unset);
        *self.consent.lock().unwrap_or_else(|e| e.into_inner()) = consent;
    }

    pub fn set_consent(&self, consent: MicConsent) {
        *self.consent.lock().unwrap_or_else(|e| e.into_inner()) = consent;
        if !consent.allows_mic() {
            self.stop_listening();
            self.disarm_kill_switch();
        }
    }

    pub fn consent(&self) -> MicConsent {
        *self.consent.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn arm_kill_switch(&self, app: AppHandle) {
        self.hold_kill_switch(|holds| holds.voice = true, trip(app));
    }

    pub fn disarm_kill_switch(&self) {
        self.release_kill_switch(|holds| holds.voice = false);
    }

    /// The `kill` lock spans the whole change. `kill_armed` never does: the hook thread reads it
    /// for the status, and disarming waits for that thread.
    fn hold_kill_switch(
        &self,
        hold: impl FnOnce(&mut KillHolds),
        trip: os::Sink<KillTrip>,
    ) -> bool {
        let mut kill = lock(&self.kill);
        hold(&mut lock(&self.kill_armed));
        if lock(&self.kill_armed).armed {
            return true;
        }
        let armed = kill
            .arm(trip)
            .inspect_err(|error| eprintln!("Esc-Esc kill switch unavailable: {error}"))
            .is_ok();
        lock(&self.kill_armed).armed = armed;
        armed
    }

    fn release_kill_switch(&self, release: impl FnOnce(&mut KillHolds)) {
        let mut kill = lock(&self.kill);
        let wanted = {
            let mut holds = lock(&self.kill_armed);
            release(&mut holds);
            holds.voice || holds.turns > 0
        };
        if !wanted {
            kill.disarm();
            lock(&self.kill_armed).armed = false;
        }
    }

    /// Cancels every worker of the live session and returns at once.
    pub fn stop(&self, reason: StopReason) -> Option<crate::session::SessionId> {
        self.clear_error();
        lock(&self.gesture).reset();
        // The pointer outlives its turn, so the session alone does not reach it.
        self.guide.clear();
        // A Drive on its way has no session to cancel yet. It reads this when it has one.
        let _ = self.handoff.compare_exchange(
            HANDOFF_STARTING,
            HANDOFF_STOPPED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        self.routine_cancel.store(true, Ordering::SeqCst);
        self.controller.stop(reason)
    }

    fn handoff_starts(&self) {
        self.handoff.store(HANDOFF_STARTING, Ordering::SeqCst);
    }

    /// Ends the handoff and says whether Stop was pressed while it had no session.
    pub(crate) fn handoff_stopped(&self) -> bool {
        self.handoff.swap(HANDOFF_NONE, Ordering::SeqCst) == HANDOFF_STOPPED
    }

    /// The microphone was turned off. Guide does not use it, so its turn and its pointer go on.
    fn stop_listening(&self) {
        self.clear_error();
        lock(&self.gesture).reset();
        if !matches!(
            self.controller.snapshot().active,
            Some((_, SessionKind::Guide, _))
        ) {
            self.controller.stop(StopReason::Indicator);
        }
    }

    /// Takes Guide's pointer down and stops its turn. A voice or Drive session goes on.
    fn stop_guide(&self) {
        self.guide.clear();
        if let Some((_, SessionKind::Guide, _)) = self.controller.snapshot().active {
            self.controller.stop(StopReason::Indicator);
        }
    }

    /// One edge of the chord or the mic button, timed by the host's clock.
    pub fn edge(&self, edge: Edge, link: &Arc<dyn Link>) -> Result<VoiceStatus, String> {
        let at = self.epoch.elapsed().as_millis() as u64;
        self.edge_at(edge, at, link)
    }

    pub fn edge_at(
        &self,
        edge: Edge,
        at_ms: u64,
        link: &Arc<dyn Link>,
    ) -> Result<VoiceStatus, String> {
        let step = {
            let mut gesture = lock(&self.gesture);
            // A stop, an error or a finished utterance elsewhere ends the gesture too.
            if self.controller.snapshot().active.is_none() {
                gesture.reset();
            }
            gesture.on_edge(edge, at_ms)
        };
        self.apply(step, link)
    }

    /// Enter, or the auto-end of a quiet locked capture.
    pub fn send(&self, link: &Arc<dyn Link>) -> Result<VoiceStatus, String> {
        let step = lock(&self.gesture).send();
        self.apply(step, link)
    }

    /// Hold-only shorthand, for callers without a link.
    pub fn ptt(&self, pressed: bool) -> Result<VoiceStatus, String> {
        let link: Arc<dyn Link> = Arc::new(Silent);
        let edge = if pressed {
            Edge::Pressed
        } else {
            Edge::Released
        };
        self.edge(edge, &link)
    }

    fn apply(&self, step: GestureStep, link: &Arc<dyn Link>) -> Result<VoiceStatus, String> {
        let edge = match step {
            GestureStep::Start => {
                if let Some(reason) = refuse_reason(self.consent()) {
                    lock(&self.gesture).reset();
                    self.set_error(reason);
                    return Err(reason.into());
                }
                if lock(&self.voice_gate).as_ref() == Some(&false) {
                    lock(&self.gesture).reset();
                    self.set_error(VOICE_OFF);
                    return Err(VOICE_OFF.into());
                }
                os::Edge::Pressed
            }
            GestureStep::Send => os::Edge::Released,
            GestureStep::Lock | GestureStep::Ignore => return Ok(self.status()),
        };
        // Before the microphone opens: from then on Orbiter shows and raises its own window. With
        // nothing to type into it still listens, since the words may be a command for Orbiter.
        let aim = (edge == Edge::Pressed && *lock(&self.dictation))
            .then(os::focus)
            .flatten()
            .and_then(|focus| Aim::take(focus.as_ref()));
        let step = lock(&self.ptt).on_hotkey(edge);
        match step {
            Ok(Step::Listening(session)) => {
                self.clear_error();
                let fell_back = lock(&self.ptt).fell_back();
                *lock(&self.notice) = lock(&self.microphone)
                    .as_ref()
                    .filter(|_| fell_back)
                    .map(|name| format!("{name} is not connected. Using the system default."));
                *lock(&self.transcript) = None;
                if let Some(aim) = aim {
                    let _ = aim.bind(&self.controller, &session);
                }
                self.watch_level(session.id, link.clone());
                Ok(self.status())
            }
            Ok(Step::Transcribing(utterance)) => {
                self.clear_error();
                let status = self.status();
                let controller = self.controller.clone();
                let guide = self.guide.clone();
                let errors = self.last_error.clone();
                let transcript = self.transcript.clone();
                let link = link.clone();
                let consent = self.consent();
                let kill_switch = lock(&self.kill_armed).armed;
                let _ = std::thread::Builder::new()
                    .name("orbit-stt-wait".into())
                    .spawn(move || {
                        let limit = transcribe_timeout(utterance.recorded);
                        match utterance.take(limit) {
                            Ok(Some(text)) if text.trim().is_empty() => {
                                if controller.is_live(&utterance.session) {
                                    controller.end(&utterance.session, StopReason::Spoken);
                                }
                            }
                            // `end` refuses an utterance that is no longer the live one. The pointer
                            // belongs to no session, so it has to be told.
                            Ok(Some(text)) if spoken_stop(&text) => {
                                if controller.end(&utterance.session, StopReason::Spoken) {
                                    guide.clear();
                                }
                            }
                            Ok(Some(text)) => {
                                // Dispatch while the session is still live, so cancel and focus
                                // checks can still refuse it. The finished status is emitted after.
                                match link.deliver(&utterance.session, &text, &controller) {
                                    Ok(()) => {
                                        if controller.is_live(&utterance.session) {
                                            controller
                                                .end(&utterance.session, StopReason::Finished);
                                        }
                                        if finished_cleanly(&controller, utterance.session.id) {
                                            *lock(&transcript) = Some((utterance.session.id, text));
                                            let mut error = lock(&errors);
                                            if error.as_deref() == Some(BUSY_REFUSAL) {
                                                *error = None;
                                            }
                                        }
                                    }
                                    Err(message) if message == STOPPED_DELIVERY => return,
                                    Err(message) => {
                                        if controller.is_live(&utterance.session) {
                                            controller.end(
                                                &utterance.session,
                                                StopReason::Failed(message.clone()),
                                            );
                                        }
                                        *lock(&errors) = Some(message);
                                    }
                                }
                            }
                            Ok(None) => {
                                controller.end(
                                    &utterance.session,
                                    StopReason::Failed("transcribing timed out".into()),
                                );
                                *lock(&errors) = Some(format!(
                                    "transcribing took longer than {} s",
                                    limit.as_secs()
                                ));
                            }
                            // A stop is not an error; it already painted itself.
                            Err(VoiceError::Stopped) => return,
                            Err(VoiceError::Stt(SttError::NoSpeech)) => {
                                if controller.is_live(&utterance.session) {
                                    controller.end(&utterance.session, StopReason::Spoken);
                                }
                            }
                            Err(error) => {
                                if controller.is_live(&utterance.session) {
                                    controller.end(
                                        &utterance.session,
                                        StopReason::Failed(format!("{error:?}")),
                                    );
                                }
                                *lock(&errors) = Some(error_line(&error));
                            }
                        }
                        link.status(status_of(
                            &controller,
                            consent,
                            kill_switch,
                            lock(&errors).clone(),
                            lock(&transcript).clone(),
                            false,
                        ));
                    });
                Ok(status)
            }
            Ok(Step::Ignored) => Ok(self.status()),
            Err(error) => {
                lock(&self.gesture).reset();
                let message = error_line(&error);
                self.set_error(&message);
                Err(message)
            }
        }
    }

    /// Streams the meter at 30 Hz while `session` listens, and ends a locked capture on quiet.
    fn watch_level(&self, session: SessionId, link: Arc<dyn Link>) {
        let controller = self.controller.clone();
        let meter = self.meter.clone();
        let gesture = self.gesture.clone();
        let _ = std::thread::Builder::new()
            .name("orbit-voice-level".into())
            .spawn(move || {
                let started = Instant::now();
                let mut heard = started;
                link.microphone();
                loop {
                    std::thread::sleep(LEVEL_PERIOD);
                    match controller.snapshot().active {
                        Some((id, _, Phase::Listening)) if id == session => {}
                        _ => break,
                    }
                    let now = Instant::now();
                    let dbfs = meter.dbfs();
                    if dbfs > QUIET_DBFS {
                        heard = now;
                    }
                    link.level(Level {
                        session: session.0,
                        dbfs,
                    });
                    let locked = lock(&gesture).locked();
                    if locked && lock_ends(now - started, now - heard) {
                        link.auto_send();
                        break;
                    }
                }
                link.microphone();
            });
    }

    pub fn status(&self) -> VoiceStatus {
        let mut status = status_of(
            &self.controller,
            self.consent(),
            lock(&self.kill_armed).armed,
            lock(&self.last_error).clone(),
            lock(&self.transcript).clone(),
            lock(&self.gesture).locked(),
        );
        if status.listening {
            status.notice = lock(&self.notice).clone();
        }
        status
    }

    fn set_error(&self, message: &str) {
        *lock(&self.last_error) = Some(message.to_string());
    }

    fn clear_error(&self) {
        *lock(&self.last_error) = None;
    }
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a locked capture has listened long enough: quiet for `LOCK_SILENCE`, or open `LOCK_MAX`.
pub fn lock_ends(open_for: Duration, quiet_for: Duration) -> bool {
    open_for >= LOCK_MAX || quiet_for >= LOCK_SILENCE
}

/// The error as the window shows it underneath its plain sentence. Names what failed, since
/// the adapters sit on platform APIs that move.
fn error_line(error: &VoiceError) -> String {
    match error {
        VoiceError::Stt(SttError::NoSpeech) => "no speech was heard".into(),
        VoiceError::Stt(SttError::Missing(why)) => format!("speech recognition: {why}"),
        VoiceError::Stt(SttError::Engine(why)) => format!("speech recognition failed: {why}"),
        VoiceError::Audio(why) => format!("microphone: {why:?}"),
        VoiceError::Busy => BUSY_REFUSAL.into(),
        VoiceError::Spawn(why) => format!("capture worker: {why}"),
        VoiceError::Insert(why) => insert_line(why),
        VoiceError::Focus(why) => focus_line(why),
        other => format!("{other:?}"),
    }
}

fn insert_line(why: &InsertError) -> String {
    match why {
        InsertError::WouldSubmit => {
            "The dictation had a line break in it, which can press Enter, so it was not typed."
                .into()
        }
        InsertError::ControlCharacter => {
            "The dictation had a character in it that is not text, so it was not typed.".into()
        }
        InsertError::Excluded(app) => focus_line(&FocusCheck::Excluded(app.clone())),
        InsertError::FocusMoved => focus_line(&FocusCheck::Moved),
        InsertError::Refused(why) => format!("The dictation was not typed: {why}."),
        InsertError::PermissionDenied => {
            "Orbiter is not allowed to type into other apps, so the dictation was not typed.".into()
        }
        InsertError::Unsupported => {
            "Orbiter cannot type into other apps on this system, so the dictation was not typed."
                .into()
        }
        InsertError::Backend(why) => format!("The dictation could not be typed: {why}."),
        InsertError::Cancelled => "Dictation was stopped.".into(),
    }
}

fn focus_line(why: &FocusCheck) -> String {
    match why {
        FocusCheck::Moved => format!("{FOCUS_MOVED}, so the dictation was not typed."),
        FocusCheck::Unbound => format!("{NO_TARGET}, so it was not typed."),
        FocusCheck::Excluded(app) => {
            format!("Orbiter is set to stay out of {app}, so the dictation was not typed.")
        }
        FocusCheck::Stale => "Dictation was stopped.".into(),
    }
}

const FOCUS_MOVED: &str = "Focus moved";
const NO_TARGET: &str = "There was no other app to type the dictation into";

/// A press while another utterance still holds the controller. Cleared when that
/// utterance's transcript arrives. A capture-worker failure does not use this string.
const BUSY_REFUSAL: &str = "another voice session is running";

/// A lone "stop" is a cancellation, not dictation and not a search (principle 9).
fn spoken_stop(text: &str) -> bool {
    let trimmed = text.trim().trim_end_matches(['.', '?', '!']);
    trimmed.eq_ignore_ascii_case("stop")
}

fn finished_cleanly(controller: &Controller, session: SessionId) -> bool {
    controller
        .snapshot()
        .last_stop
        .as_ref()
        .is_some_and(|(id, reason)| *id == session && *reason == StopReason::Finished)
}

fn status_of(
    controller: &Controller,
    consent: MicConsent,
    kill_switch: bool,
    error: Option<String>,
    transcript: Option<(SessionId, String)>,
    locked: bool,
) -> VoiceStatus {
    let snapshot = controller.snapshot();
    let (phase, kind) = snapshot
        .active
        .as_ref()
        .map(|(_, kind, phase)| (Some(*phase), Some(*kind)))
        .unwrap_or((None, None));
    let last_stop = snapshot
        .last_stop
        .as_ref()
        .map(|(_, reason)| reason.clone());
    let session = snapshot
        .active
        .as_ref()
        .map(|(id, _, _)| *id)
        .or_else(|| snapshot.last_stop.as_ref().map(|(id, _)| *id));
    let transcript = transcript
        .filter(|(id, _)| Some(*id) == session && phase.is_none())
        .map(|(_, text)| text);
    // The refusal was about the press, not about this finished dictation. Drop it
    // here too, in case it landed after the wait thread already cleared the slot.
    let error = match (&transcript, error) {
        (Some(_), Some(message)) if message == BUSY_REFUSAL => None,
        (_, kept) => kept,
    };
    VoiceStatus {
        consent,
        microphone: consent.allows_mic(),
        listening: phase == Some(Phase::Listening),
        phase,
        kind,
        last_stop,
        kill_switch,
        error,
        notice: None,
        session: session.map(|id| id.0),
        locked: locked && phase == Some(Phase::Listening),
        transcript,
        snapshot,
    }
}

/// Paired callers may stop voice and read phase. Speech stays on this machine:
/// the transcript, the failure text, and any stop reason that quoted what was said. So does the
/// name of a microphone.
pub fn without_speech(mut status: VoiceStatus) -> VoiceStatus {
    status.transcript = None;
    status.error = None;
    status.notice = None;
    let scrub = |reason: StopReason| match reason {
        StopReason::Failed(_) => {
            StopReason::Failed("Voice could not finish that utterance.".into())
        }
        other => other,
    };
    status.last_stop = status.last_stop.map(scrub);
    if let Some((id, reason)) = status.snapshot.last_stop {
        status.snapshot.last_stop = Some((id, scrub(reason)));
    }
    status
}

struct Silent;

impl Link for Silent {
    fn status(&self, _: VoiceStatus) {}
    fn level(&self, _: Level) {}
    fn auto_send(&self) {}
}

/// Reports to the window. `auto_send` goes back through the managed host, as the kill switch does.
pub struct WindowLink(pub AppHandle);

impl Link for WindowLink {
    fn status(&self, status: VoiceStatus) {
        let _ = self.0.emit(STATUS_EVENT, status);
    }

    fn level(&self, level: Level) {
        let _ = self.0.emit(LEVEL_EVENT, level);
    }

    fn auto_send(&self) {
        let app = self.0.clone();
        if let Some(host) = app.try_state::<VoiceHost>() {
            let link = window_link(&app);
            let _ = host.send(&link);
            link.status(host.status());
        }
    }

    fn microphone(&self) {
        crate::hold_indicator(&self.0);
    }

    fn deliver(
        &self,
        session: &Session,
        text: &str,
        controller: &Controller,
    ) -> Result<(), String> {
        dispatch_transcript(&self.0, session, text, controller)
    }
}

pub fn window_link(app: &AppHandle) -> Arc<dyn Link> {
    Arc::new(WindowLink(app.clone()))
}

pub fn consent_from_settings(settings: &serde_json::Value) -> Option<String> {
    settings
        .get("microphoneConsent")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Re-read voice settings after any save. The saved voice row, not the workspace mirror,
/// decides whether the microphone may open and which engine the next utterance uses.
pub fn sync_consent_from_store(app: &AppHandle) {
    refresh_from_store(app);
}

/// Rebuild the transcriber and the voice gate from the rows the voice commands wrote.
pub fn refresh_from_store(app: &AppHandle) {
    let Some(host) = app.try_state::<VoiceHost>() else {
        return;
    };
    let Some(db) = app.try_state::<crate::Database>() else {
        return;
    };
    // Hold this across the read and the apply. Releasing after the read lets a later
    // disable land first, then this older enabled snapshot turns the microphone back on.
    let _refresh = lock(&host.refresh);
    let voice = db.0.lock().ok().and_then(|conn| {
        let voice = crate::voice_settings::load_voice(&conn).ok()?;
        guide::exclude(&host, &voice);
        Some(voice)
    });
    let Some(voice) = voice else {
        return;
    };
    let root = host
        .models_root
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    host.apply_saved(app, &voice, &root);
    crate::settings_snapshot::refresh(app);
    let _ = app.emit("voice-settings", ());
}

#[derive(Serialize, Clone)]
struct VoiceFind {
    query: String,
    provider: Option<String>,
    scope: Scope,
    /// Apart from `query`, because a saved title may contain the ">" that splits a typed one.
    prompt: String,
    /// The browser `open` named. Choosing one of the matches opens it there.
    browser: Option<String>,
    /// The rows to show when searching for `query` would not find them. Empty: search.
    ids: Vec<String>,
}

/// What Find shows for an outcome. `None`: it is not Find's to answer.
fn find_for(outcome: &intent::Outcome) -> Option<VoiceFind> {
    use crate::voice::intent::Outcome;
    let ids = |hits: &[intent::Hit]| hits.iter().map(|hit| hit.id.clone()).collect();
    Some(match outcome {
        Outcome::Search {
            query,
            provider,
            scope,
            prompt,
            browser,
            by_name,
            hits,
        } => VoiceFind {
            query: query.clone(),
            provider: provider.clone(),
            scope: *scope,
            prompt: prompt.clone(),
            browser: browser.clone(),
            ids: if *by_name { ids(hits) } else { Vec::new() },
        },
        Outcome::ZeroHits {
            query,
            provider,
            scope,
            prompt,
            ..
        } => VoiceFind {
            query: query.clone(),
            provider: provider.clone(),
            scope: *scope,
            prompt: prompt.clone(),
            browser: None,
            ids: Vec::new(),
        },
        // A project kept only in Orbiter has no page to open. Show it, and say why.
        Outcome::MissingUrl { hit, prompt, .. } => VoiceFind {
            query: hit.title.clone(),
            provider: None,
            scope: Scope::All,
            prompt: prompt.clone(),
            browser: None,
            ids: vec![hit.id.clone()],
        },
        Outcome::NoSavedChats { query, prompt, .. } if !prompt.is_empty() => VoiceFind {
            query: query.clone(),
            provider: None,
            scope: Scope::All,
            prompt: prompt.clone(),
            browser: None,
            ids: Vec::new(),
        },
        _ => return None,
    })
}

fn live_edges() -> crate::model_clients::Edges<'static> {
    crate::model_clients::Edges {
        keys: &crate::model_clients::OsKeychain,
        http: &crate::model_clients::ReqwestHttp,
        cli: &crate::model_clients::SystemCli,
    }
}

/// Speech for the widget rather than the focused field. "Orbital" and "or bit" also start
/// ordinary sentences, so while dictation is on they count only in front of a real command.
fn orbiter_command(text: &str, dictating: bool) -> Option<&str> {
    let address = intent::address(text)?;
    let meant =
        address.certain || !dictating || intent::parse(address.command) != Command::Unresolved;
    meant.then_some(address.command)
}

#[test]
fn dictation_keeps_a_sentence_that_only_sounds_like_the_prefix() {
    for dictating in [false, true] {
        assert_eq!(orbiter_command("Orbiter!", dictating), Some(""));
        assert_eq!(
            orbiter_command(" ORBITER, find GTM.", dictating),
            Some("find GTM.")
        );
        assert_eq!(
            orbiter_command("hey orbit, roadmap", dictating),
            Some("roadmap")
        );
        assert_eq!(
            orbiter_command("Or bit, open .inbox in Claude.", dictating),
            Some("open .inbox in Claude.")
        );
        assert_eq!(orbiter_command("Orbiters", dictating), None);
        assert_eq!(orbiter_command("send Orbiter", dictating), None);
    }
    let sentence = "Orbital mechanics is hard";
    assert_eq!(orbiter_command(sentence, true), None);
    assert_eq!(orbiter_command(sentence, false), Some("mechanics is hard"));
}

/// Where a transcript goes.
#[derive(Debug, PartialEq, Eq)]
enum Destination<'a> {
    /// Orbiter's name and nothing after it.
    Nowhere,
    /// Asks for an application.
    Drive(&'a str),
    /// Addressed to Orbiter: the window routes it.
    Window(&'a str),
    /// Dictation, for the focused field.
    Field,
    Grammar,
}

/// A request for an application is looked for first, so dictation does not type it out. `for_app`
/// is told whether the words are typed otherwise, because then a wrong yes costs the user the words.
fn destination<'a>(
    text: &'a str,
    dictating: bool,
    for_app: impl Fn(&str, bool) -> bool,
) -> Destination<'a> {
    match orbiter_command(text, dictating) {
        Some("") => Destination::Nowhere,
        Some(command) if for_app(command, false) => Destination::Drive(command),
        Some(command) => Destination::Window(command),
        None if for_app(text, dictating) => Destination::Drive(text),
        None if dictating => Destination::Field,
        None => Destination::Grammar,
    }
}

#[test]
fn a_request_for_an_app_is_found_before_dictation_and_nothing_else_moves() {
    let apps = os_intent::fake::Names(&["Notepad", "Blender"]);
    let none = os_intent::fake::Names(&[]);
    let sent = |text, dictating| {
        destination(text, dictating, |said, _| {
            os_intent::local(said, &apps, &none).is_some()
        })
    };
    for dictating in [false, true] {
        for text in [
            "open Notepad to write a list",
            "launch Blender",
            "switch to Notepad",
        ] {
            assert_eq!(sent(text, dictating), Destination::Drive(text));
        }
        assert_eq!(
            sent("Orbiter, open Blender and add a cube.", dictating),
            Destination::Drive("open Blender and add a cube.")
        );
        assert_eq!(
            sent("Orbiter, open my GTM chat", dictating),
            Destination::Window("open my GTM chat")
        );
        assert_eq!(sent("Orbiter.", dictating), Destination::Nowhere);
    }
    for text in ["open my GTM chat", "The report is late.", "find Notepad"] {
        assert_eq!(sent(text, true), Destination::Field, "{text}");
        assert_eq!(sent(text, false), Destination::Grammar, "{text}");
    }
    // Only words that would otherwise be typed are held to the stricter match.
    for (text, dictating, strict) in [
        ("open x", true, true),
        ("open x", false, false),
        ("Orbiter, open x", true, false),
    ] {
        destination(text, dictating, |_, typed| {
            assert_eq!(typed, strict, "{text}");
            false
        });
    }
}

/// Whether the words ask for an application this computer has. A store that will not open answers
/// no: the path the words take instead is the one that reports it.
fn asks_for_an_app(app: &AppHandle, text: &str, typed_otherwise: bool) -> bool {
    if !os_intent::starts_like_one(text) {
        return false;
    }
    let Ok(host) = command_host(app) else {
        return false;
    };
    let apps = if typed_otherwise {
        NativeApps::while_dictating(text)
    } else {
        NativeApps::default()
    };
    os_intent::local(text, &apps, &Saved(host.memory)).is_some()
}

/// The voice session is over once its words are Drive's: Drive needs a session of its own, and only
/// one runs at a time. A stop that got in first wins, and Drive does not start (principle 9).
fn release_for_drive(controller: &Controller, session: &Session) -> Result<(), String> {
    if controller.end(session, StopReason::Finished) {
        Ok(())
    } else {
        Err(STOPPED_DELIVERY.into())
    }
}

#[test]
fn drive_gets_the_session_from_speech_unless_it_was_stopped() {
    let controller = Controller::default();
    let spoken = controller.begin(SessionKind::VoiceSearch).unwrap();
    assert!(controller.begin(SessionKind::Drive).is_err());
    release_for_drive(&controller, &spoken).unwrap();
    assert!(finished_cleanly(&controller, spoken.id));
    let drive = controller.begin(SessionKind::Drive).unwrap();
    controller.end(&drive, StopReason::Finished);

    let stopped = controller.begin(SessionKind::VoiceSearch).unwrap();
    controller.stop(StopReason::KillSwitch);
    assert_eq!(
        release_for_drive(&controller, &stopped),
        Err(STOPPED_DELIVERY.into())
    );
}

/// How a request that did not come from the Start Drive button ended. `message` is the same list of
/// steps, or refusal, that the button gets.
#[derive(Serialize, Clone)]
struct DriveEnded {
    ok: bool,
    message: String,
}

/// Starts Drive on `text` as if it had been typed in the panel and Start Drive pressed. Returns at
/// once; the panel shows the steps, the Stop, and how it ended.
fn hand_to_drive(app: &AppHandle, text: &str) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("The companion window is not open, so Drive was not started.")?;
    let request = os_intent::request(text).to_string();
    reveal_for_voice(app);
    // Before the panel shows Stop, so a Stop that beats the session is still kept.
    app.state::<VoiceHost>().handoff_starts();
    app.emit_to("main", "drive:asked", &request)
        .map_err(|error| error.to_string())?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = drive::drive_start(window, app.clone(), request).await;
        // A start refused before it had a session leaves the mark behind.
        app.state::<VoiceHost>().handoff_stopped();
        let ok = result.is_ok();
        let message = result.unwrap_or_else(|refusal| refusal);
        if let Err(error) = app.emit_to("main", "drive:ended", DriveEnded { ok, message }) {
            eprintln!("Voice could not report how Drive ended: {error}");
        }
    });
    Ok(())
}

fn speech_to_drive(
    app: &AppHandle,
    controller: &Controller,
    session: &Session,
    text: &str,
) -> Result<(), String> {
    release_for_drive(controller, session)?;
    hand_to_drive(app, text)
}

fn dispatch_transcript(
    app: &AppHandle,
    session: &Session,
    text: &str,
    controller: &Controller,
) -> Result<(), String> {
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    let Some(host) = app.try_state::<VoiceHost>() else {
        return Ok(());
    };
    if lock(&host.voice_gate).as_ref() == Some(&false) {
        return Ok(());
    }
    drop(host);
    let Some(db) = app.try_state::<crate::Database>() else {
        return Ok(());
    };
    let (voice, models) = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        (
            crate::voice_settings::load_voice(&conn)?,
            crate::voice_settings::load_models(&conn)?,
        )
    };
    if !voice.enabled || !crate::voice_settings::consent_is_current(&voice.consent) {
        return Ok(());
    }
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    // Only a request for an app and addressed speech leave the focused input. Other dictation stays
    // in it, phrases starting with "find" or "open" included.
    let for_app = |said: &str, typed: bool| asks_for_an_app(app, said, typed);
    match destination(text, voice.dictation, for_app) {
        Destination::Nowhere => return Ok(()),
        Destination::Drive(request) => return speech_to_drive(app, controller, session, request),
        Destination::Window(command) => {
            if let Some(selection) = models.intent {
                if model_hears_an_app(app, session, command, controller, selection)? {
                    return speech_to_drive(app, controller, session, command);
                }
            }
            reveal_for_voice(app);
            return app
                .emit_to("main", "voice-command", command)
                .map_err(|error| error.to_string());
        }
        Destination::Field => return insert_transcript(controller, session, text),
        Destination::Grammar => {}
    }
    let command = intent::parse(text);
    match (&command, models.intent) {
        (Command::Unresolved, None) => return Err(intent::NOT_A_COMMAND.into()),
        // `route` keeps the grammar's answer for a screen verb that names no app.
        (Command::Unresolved | Command::Screen, Some(selection)) => {
            return classify_unresolved(app, session, text, controller, selection)
        }
        _ => {}
    }
    let outcome = intent::execute(command, text, &command_host(app)?);
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    publish_outcome(app, outcome)
}

/// What a spoken command may reach right now. No store path means there is no index, which the
/// grammar answers for. A store that exists and will not open is an error, not an empty index.
fn command_host(app: &AppHandle) -> Result<intent::Host, String> {
    let host = app
        .try_state::<VoiceHost>()
        .ok_or("Voice is not running, so nothing was searched.")?;
    let db_path = lock(&host.db_path).clone();
    Ok(intent::Host {
        memory: open_index(&db_path)?,
        drive: host.drive.load(Ordering::SeqCst),
    })
}

fn open_index(db_path: &std::path::Path) -> Result<Option<Arc<dyn MemoryIndex>>, String> {
    if db_path.as_os_str().is_empty() {
        return Ok(None);
    }
    let conn = rusqlite::Connection::open(db_path)
        .map_err(|e| format!("Orbiter could not open its index: {e}"))?;
    Ok(Some(Arc::new(SavedIndex::new(conn))))
}

/// The window routes speech addressed to Orbiter. It hands back `open`, `ask` and `new chat`,
/// because only the index knows whether there is a clear winner. `true` hands "open Gmail in
/// Chrome" back for the Drive panel, because nothing saved has that name and no installed app does.
///
/// Off the main thread: finding out whether the words name an app reads the list of installed ones.
#[tauri::command(async)]
pub fn voice_run(
    window: tauri::WebviewWindow,
    app: AppHandle,
    text: String,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("Voice is available in the companion only.".into());
    }
    if asks_for_an_app(&app, &text, false) {
        // Checked before the panel is told, so a refusal cannot wipe the log of a running Drive.
        let controller = app.state::<VoiceHost>().controller.clone();
        if controller.snapshot().active.is_some() {
            return Err("Orbiter is busy. Stop what is running, then ask again.".into());
        }
        // Drive is already started and the panel is told by `drive:asked`, so the window opens nothing.
        return hand_to_drive(&app, &text).map(|()| false);
    }
    let command = intent::parse(&text);
    let opens = matches!(command, Command::Open { .. });
    match intent::execute(command, &text, &command_host(&app)?) {
        intent::Outcome::Handoff { .. } if opens => Ok(true),
        // The window sent this here because it was not for the window. Sending it back would loop.
        intent::Outcome::Handoff { utterance } => Err(format!(
            "The window and the voice grammar disagree about '{utterance}'. Nothing was run."
        )),
        outcome => publish_outcome(&app, outcome).map(|()| false),
    }
}

fn routines_file(app: &AppHandle) -> Result<PathBuf, String> {
    let host = app
        .try_state::<VoiceHost>()
        .ok_or("Voice is not running, so saved prompts cannot be read.")?;
    let db_path = lock(&host.db_path).clone();
    if db_path.as_os_str().is_empty() {
        return Err("Orbiter has no data folder yet, so saved prompts cannot be read.".into());
    }
    Ok(crate::routines::book_path(&db_path))
}

fn companion_or_settings(window: &tauri::WebviewWindow) -> Result<(), String> {
    match window.label() {
        "main" | "settings" => Ok(()),
        _ => Err("Saved prompts are available in Orbiter only.".into()),
    }
}

#[tauri::command]
pub fn routines_load(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> Result<crate::routines::Book, String> {
    companion_or_settings(&window)?;
    crate::routines::load(&routines_file(&app)?)
}

#[tauri::command]
pub fn routines_save(
    window: tauri::WebviewWindow,
    app: AppHandle,
    book: crate::routines::Book,
) -> Result<crate::routines::Book, String> {
    companion_or_settings(&window)?;
    crate::routines::save(&routines_file(&app)?, book)
}

#[tauri::command]
pub fn routines_path(window: tauri::WebviewWindow, app: AppHandle) -> Result<String, String> {
    companion_or_settings(&window)?;
    Ok(routines_file(&app)?.display().to_string())
}

/// Runs each step as if it had been said. Stops on Stop, a miss, several matches, or Drive.
#[tauri::command(async)]
pub fn routines_run(
    window: tauri::WebviewWindow,
    app: AppHandle,
    name: String,
) -> Result<String, String> {
    companion_or_settings(&window)?;
    let host = app.state::<VoiceHost>();
    host.routine_cancel.store(false, Ordering::SeqCst);
    let book = crate::routines::load(&routines_file(&app)?)?;
    let routine = crate::routines::find_routine(&book, &name)?;
    let total = routine.steps.len();
    for (at, step) in routine.steps.iter().enumerate() {
        if host.routine_cancel.load(Ordering::SeqCst) {
            return Ok(format!(
                "Routine {} stopped. {} of {total} steps ran.",
                routine.name, at
            ));
        }
        let remaining = total - at - 1;
        let command = intent::parse(step);
        if matches!(command, Command::Routine { .. }) {
            return Err("A routine cannot run another routine.".into());
        }
        if asks_for_an_app(&app, step, false) {
            if host.controller.snapshot().active.is_some() {
                return Err("Orbiter is busy. Stop what is running, then ask again.".into());
            }
            hand_to_drive(&app, step)?;
            return Ok(crate::routines::remaining_line(
                &format!("Routine {} paused at Drive.", routine.name),
                remaining,
            ));
        }
        match intent::execute(command, step, &command_host(&app)?) {
            intent::Outcome::Search {
                query,
                provider,
                scope,
                prompt,
                browser,
                by_name,
                hits,
            } => {
                let count = hits.len();
                publish_outcome(
                    &app,
                    intent::Outcome::Search {
                        query,
                        provider,
                        scope,
                        prompt,
                        browser,
                        by_name,
                        hits,
                    },
                )?;
                match crate::routines::gate_after_search(count, remaining) {
                    crate::routines::StepGate::Continue => {}
                    crate::routines::StepGate::Stop { message } => {
                        return Ok(format!("Routine {}. {message}", routine.name));
                    }
                }
            }
            intent::Outcome::Handoff { utterance } => {
                publish_outcome(&app, intent::Outcome::Handoff { utterance })?;
                return Ok(crate::routines::remaining_line(
                    &format!("Routine {} paused for Guide or Drive.", routine.name),
                    remaining,
                ));
            }
            intent::Outcome::ZeroHits { .. } | intent::Outcome::NoSavedChats { .. } => {
                return Ok(crate::routines::remaining_line(
                    &format!(
                        "Routine {} stopped: nothing saved matched that step.",
                        routine.name
                    ),
                    remaining,
                ));
            }
            outcome => publish_outcome(&app, outcome)?,
        }
    }
    Ok(format!(
        "Routine {} finished. {total} step{} ran. Nothing was sent.",
        routine.name,
        if total == 1 { "" } else { "s" }
    ))
}

/// The window reports whether its Drive panel is open.
#[tauri::command]
pub fn set_drive_open(
    window: tauri::WebviewWindow,
    host: tauri::State<VoiceHost>,
    open: bool,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Drive is available in the companion only.".into());
    }
    host.drive.store(open, Ordering::SeqCst);
    Ok(())
}

fn insert_transcript(controller: &Controller, session: &Session, text: &str) -> Result<(), String> {
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    let focus = os::focus().ok_or_else(|| {
        "Text insertion is not available on this system, so the dictated text was not typed."
            .to_string()
    })?;
    let mut input = os::text_input().ok_or_else(|| {
        "Text insertion is not available on this system, so the dictated text was not typed."
            .to_string()
    })?;
    type_or_copy(
        controller,
        session,
        focus.as_ref(),
        input.as_mut(),
        os::clipboard(),
        text,
    )
}

/// Types the dictation into its target. A target that is gone does not cost the user the words:
/// they go to the clipboard, and the message says so. A field Orbiter refuses to type into, such as
/// a password, gets neither, and a stop drops everything.
fn type_or_copy(
    controller: &Controller,
    session: &Session,
    focus: &dyn Focus,
    input: &mut dyn TextInput,
    clipboard: Option<Box<dyn Clipboard>>,
    text: &str,
) -> Result<(), String> {
    let error = match crate::voice::insert_dictation(controller, session, focus, input, text) {
        Ok(()) => return Ok(()),
        Err(VoiceError::Stopped | VoiceError::Focus(FocusCheck::Stale)) => {
            return Err(STOPPED_DELIVERY.into())
        }
        Err(error) => error,
    };
    // Focus moving also ends the session. Any other end is a stop that got in first.
    if let Some((id, reason)) = controller.snapshot().last_stop {
        if id == session.id && reason != StopReason::FocusMoved {
            return Err(STOPPED_DELIVERY.into());
        }
    }
    let lost = match &error {
        VoiceError::Focus(FocusCheck::Moved) | VoiceError::Insert(InsertError::FocusMoved) => {
            FOCUS_MOVED
        }
        VoiceError::Focus(FocusCheck::Unbound) => NO_TARGET,
        _ => return Err(error_line(&error)),
    };
    let it = if lost == NO_TARGET {
        "it"
    } else {
        "the dictation"
    };
    let copied = match clipboard {
        Some(mut clipboard) => clipboard.copy(text).map(|()| clipboard.paste_keys()),
        None => Err("Orbiter cannot copy on this system".into()),
    };
    Err(match copied {
        Ok(keys) => format!("{lost}, so {it} was copied. Paste it with {keys}."),
        Err(why) => format!("{lost}, and {it} could not be copied: {why}."),
    })
}

/// One call to the model the user chose for commands, on the path they confirmed.
fn ask_the_model(
    app: &AppHandle,
    session: &Session,
    text: &str,
    controller: &Controller,
    selection: crate::model_clients::Selection,
) -> Result<crate::voice::route::Routed, String> {
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    let settings = crate::voice::route::RoutingSettings {
        ai_intent: true,
        selection: Some(selection.clone()),
    };
    let edges = live_edges();
    let classifier = crate::voice::route::ClientsClassifier {
        edges,
        selection,
        timeout_ms: Some(8_000),
    };
    let host = command_host(app)?;
    let routed = crate::voice::route::route(
        text,
        &settings,
        &host,
        &NativeApps::default(),
        Some(&classifier),
        &session.token,
    );
    if session.token.is_cancelled() || !controller.is_live(session) {
        return Err(STOPPED_DELIVERY.into());
    }
    Ok(routed)
}

fn classify_unresolved(
    app: &AppHandle,
    session: &Session,
    text: &str,
    controller: &Controller,
    selection: crate::model_clients::Selection,
) -> Result<(), String> {
    match ask_the_model(app, session, text, controller, selection)? {
        crate::voice::route::Routed::Os(_) => speech_to_drive(app, controller, session, text),
        routed => publish_routed(app, routed),
    }
}

/// Speech addressed to Orbiter that no verb claims: "Orbiter, add these up in <app>". The window
/// would search for it by name, so the model is asked only when nothing saved would be found, and
/// only an application counts. Everything else is still the window's.
fn model_hears_an_app(
    app: &AppHandle,
    session: &Session,
    command: &str,
    controller: &Controller,
    selection: crate::model_clients::Selection,
) -> Result<bool, String> {
    use crate::voice::route::{is_confirmed, Routed};
    let unclaimed = match intent::parse(command) {
        Command::Unresolved => !anything_saved_matches(&command_host(app)?, command),
        Command::Screen => true,
        _ => false,
    };
    if !unclaimed || !is_confirmed(&selection) {
        return Ok(false);
    }
    match ask_the_model(app, session, command, controller, selection)? {
        Routed::Os(_) => Ok(true),
        Routed::ModelUnavailable { message } => Err(message),
        _ => Ok(false),
    }
}

/// An index that cannot be read counts as a match, so the window's own search answers for it.
fn anything_saved_matches(host: &intent::Host, words: &str) -> bool {
    let Some(index) = &host.memory else {
        return false;
    };
    let found = |text: &str, provider: Option<String>| {
        let query = intent::SearchQuery {
            text: text.to_string(),
            provider,
            scope: Scope::All,
            limit: 1,
        };
        index.search(&query).map_or(true, |hits| !hits.is_empty())
    };
    // The window reads "Roadmap in Claude" as Roadmap among Claude's, so that search counts too.
    found(words, None)
        || match intent::parse(&format!("find {words}")) {
            Command::Find {
                query,
                provider: Some(provider),
                ..
            } => found(&query, Some(provider)),
            _ => false,
        }
}

#[test]
fn a_saved_name_is_never_sent_to_the_model_as_a_request() {
    use crate::voice::intent::fake::{host, item, FakeIndex};
    let link = "https://claude.ai/chat/r";
    let saved = host(&FakeIndex::new(vec![item(
        "chat",
        "r",
        "Roadmap Helper",
        "claude",
        link,
    )]));
    assert!(anything_saved_matches(&saved, "roadmap helper"));
    assert!(anything_saved_matches(&saved, "Roadmap Helper in Claude"));
    assert!(!anything_saved_matches(&saved, "Roadmap Helper in ChatGPT"));
    assert!(!anything_saved_matches(&saved, "add these up in Excel"));
    assert!(!anything_saved_matches(&intent::Host::default(), "roadmap"));
}

fn publish_outcome(app: &AppHandle, outcome: intent::Outcome) -> Result<(), String> {
    use crate::voice::intent::Outcome;
    if let Some(found) = find_for(&outcome) {
        emit_find(app, found);
    }
    match outcome {
        Outcome::Open { hit, browser } => emit_open(app, &hit, "", browser.as_deref()),
        Outcome::Prime { hit, prompt } => emit_open(app, &hit, &prompt, None),
        Outcome::NewChat { provider, prompt } => {
            reveal_for_voice(app);
            app.emit_to(
                "main",
                "voice-new-chat",
                serde_json::json!({ "provider": provider, "prompt": prompt }),
            )
            .map_err(|error| error.to_string())
        }
        Outcome::Handoff { utterance } => {
            reveal_for_voice(app);
            app.emit_to("main", "voice-command", utterance)
                .map_err(|error| error.to_string())
        }
        Outcome::EmptyQuery { message }
        | Outcome::MissingUrl { message, .. }
        | Outcome::UnknownProvider { message, .. }
        | Outcome::NoSavedChats { message, .. }
        | Outcome::ScreenControlOff { message }
        | Outcome::IndexError { message } => Err(message),
        Outcome::Unresolved { .. } => Err(intent::NOT_A_COMMAND.into()),
        Outcome::Search { .. } | Outcome::ZeroHits { .. } => Ok(()),
    }
}

fn publish_routed(app: &AppHandle, routed: crate::voice::route::Routed) -> Result<(), String> {
    use crate::voice::route::Routed;
    match routed {
        Routed::Search {
            query,
            provider,
            scope,
            by_name,
            hits,
            ..
        } => publish_outcome(
            app,
            intent::Outcome::Search {
                query,
                provider,
                scope,
                prompt: String::new(),
                browser: None,
                by_name,
                hits,
            },
        ),
        Routed::ZeroHits {
            query,
            provider,
            scope,
            message,
            ..
        } => publish_outcome(
            app,
            intent::Outcome::ZeroHits {
                query,
                provider,
                scope,
                prompt: String::new(),
                message,
            },
        ),
        Routed::Open { hit, .. } | Routed::Focus { hit, .. } => emit_open(app, &hit, "", None),
        Routed::Command(outcome) => publish_outcome(app, outcome),
        // Both callers hand this to Drive, which needs the voice session to end first.
        Routed::Os(_) => Err("Orbiter heard a request for an app but did not start Drive.".into()),
        Routed::EmptyQuery { message }
        | Routed::UnknownProvider { message, .. }
        | Routed::MissingUrl { message, .. }
        | Routed::IndexError { message }
        | Routed::ModelUnavailable { message }
        | Routed::RecipientNotConfirmed { message, .. } => Err(message),
        Routed::Unresolved { .. } => Err(intent::NOT_A_COMMAND.into()),
        Routed::Cancelled => Err(STOPPED_DELIVERY.into()),
    }
}

/// On the main thread, where the rail is docked, so that the show and the docking cannot overlap.
fn reveal_for_voice(app: &AppHandle) {
    let handle = app.clone();
    let shown = app.run_on_main_thread(move || {
        if let Err(error) = crate::show_quietly(&handle) {
            eprintln!("Voice could not show the window: {error}");
        }
    });
    if let Err(error) = shown {
        eprintln!("Voice could not show the window: {error}");
    }
}

/// Whether the microphone is open now.
pub fn listening(app: &AppHandle) -> bool {
    app.try_state::<VoiceHost>()
        .is_some_and(|host| host.status().listening)
}

/// Ends a live capture because the window showing it is going away. Nothing live, nothing to do.
pub fn stop_capture(app: &AppHandle) {
    let Some(host) = app.try_state::<VoiceHost>() else {
        return;
    };
    if !host.status().listening {
        return;
    }
    host.stop(StopReason::Indicator);
    let _ = app.emit(STATUS_EVENT, host.status());
}

fn emit_find(app: &AppHandle, found: VoiceFind) {
    reveal_for_voice(app);
    let _ = app.emit("voice-find", found);
}

/// The window knows which browser indexed the item, so `browser` is only the one that was named.
fn emit_open(
    app: &AppHandle,
    hit: &intent::Hit,
    prompt: &str,
    browser: Option<&str>,
) -> Result<(), String> {
    if hit.url.is_empty() {
        return Err("That saved item has no link, so it was not opened.".into());
    }
    reveal_for_voice(app);
    let _ = app.emit(
        "voice-open",
        serde_json::json!({ "id": hit.id, "url": hit.url, "prompt": prompt, "browser": browser }),
    );
    Ok(())
}

#[tauri::command]
pub fn voice_status(host: tauri::State<VoiceHost>) -> VoiceStatus {
    host.status()
}

#[tauri::command]
pub fn voice_stop(host: tauri::State<VoiceHost>, app: AppHandle) -> VoiceStatus {
    host.stop(StopReason::Indicator);
    if let Some(models) = app.try_state::<crate::model_clients::InFlight>() {
        models.cancel_all();
    }
    let status = host.status();
    let _ = app.emit(STATUS_EVENT, status.clone());
    status
}

#[tauri::command]
pub fn set_microphone_consent(
    granted: bool,
    host: tauri::State<VoiceHost>,
    app: AppHandle,
) -> VoiceStatus {
    if let Some(db) = app.try_state::<crate::Database>() {
        if let Ok(conn) = db.0.lock() {
            if let Err(message) = crate::voice_settings::persist_microphone_choice(&conn, granted) {
                host.set_error(&message);
            }
        }
    }
    refresh_from_store(&app);
    if !granted {
        host.set_consent(MicConsent::Denied);
        host.disarm_kill_switch();
        if let Some(models) = app.try_state::<crate::model_clients::InFlight>() {
            models.cancel_all();
        }
    }
    let status = host.status();
    let _ = app.emit(STATUS_EVENT, status.clone());
    status
}

/// The mic button: the same hold and tap-to-lock gesture as the global chord.
#[tauri::command]
pub fn voice_ptt(
    pressed: bool,
    host: tauri::State<VoiceHost>,
    app: AppHandle,
) -> Result<VoiceStatus, String> {
    let link = window_link(&app);
    let edge = if pressed {
        Edge::Pressed
    } else {
        Edge::Released
    };
    let result = host.edge(edge, &link);
    link.status(host.status());
    result
}

/// Enter while a locked capture is open.
#[tauri::command]
pub fn voice_send(host: tauri::State<VoiceHost>, app: AppHandle) -> Result<VoiceStatus, String> {
    let link = window_link(&app);
    let result = host.send(&link);
    link.status(host.status());
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{FakeAudioIn, FakeClipboard, FakeFocus, FakeKillSwitch, FakeTextInput};
    use crate::os::{Edge, FocusTarget, KillSwitch, ObservedKey};
    use crate::session::{Phase, Session, SessionKind};
    use std::sync::mpsc;
    use std::time::Instant;

    /// The event the window gets for a sentence, against bots and a chat with a ">" in it.
    fn find_event(said: &str) -> serde_json::Value {
        use crate::voice::intent::fake::{host, item, FakeIndex};
        let index = FakeIndex::new(vec![
            item(
                "bot",
                "b1",
                "Go To Market GPT",
                "chatgpt",
                "https://chatgpt.com/g/b1",
            ),
            item(
                "bot",
                "b2",
                "Go To Market GPT",
                "chatgpt",
                "https://chatgpt.com/g/b2",
            ),
            item("chat", "a", "Apollo", "claude", "https://claude.ai/chat/a"),
            item("project", "n", "Latency > 100ms", "claude", ""),
        ]);
        let outcome = intent::resolve(said, &host(&index));
        serde_json::to_value(find_for(&outcome).expect(said)).unwrap()
    }

    #[test]
    fn find_gets_the_bots_that_share_an_alias() {
        assert_eq!(
            find_event("Ask GTM to list the launch risks"),
            serde_json::json!({"query": "GTM", "provider": null, "scope": "bot",
                "prompt": "list the launch risks", "browser": null, "ids": ["b1", "b2"]})
        );
        assert_eq!(
            find_event("open GTM")["ids"],
            serde_json::json!(["b1", "b2"])
        );
        assert_eq!(find_event("open GTM in Firefox")["browser"], "Firefox");
        // Ordinary words are searched live, so the list is not cut at `HIT_LIMIT`.
        assert_eq!(find_event("find market")["ids"], serde_json::json!([]));
    }

    /// Find selects the tab this names, so every kind has to be sent, "all" included.
    #[test]
    fn find_is_told_which_tab_to_select() {
        for (said, query, scope) in [
            ("look for market in bots", "market", "bot"),
            ("look for apollo in chats", "apollo", "chat"),
            ("look for latency in projects", "latency", "project"),
            ("look for gtd in projects", "gtd", "project"),
            ("look for apollo", "apollo", "all"),
        ] {
            let event = find_event(said);
            assert_eq!(event["query"], query, "{said}");
            assert_eq!(event["scope"], scope, "{said}");
        }
    }

    #[test]
    fn a_miss_shows_the_kind_that_was_asked_for() {
        let missed = find_event("open project Apollo");
        assert_eq!(
            (&missed["query"], &missed["scope"]),
            (&serde_json::json!("Apollo"), &serde_json::json!("project"))
        );
    }

    #[test]
    fn a_prompt_reaches_find_apart_from_the_title_and_after_a_miss() {
        assert_eq!(
            find_event("ask latency to explain the spike"),
            serde_json::json!({"query": "Latency > 100ms", "provider": null, "scope": "all",
                "prompt": "explain the spike", "browser": null, "ids": ["n"]})
        );
        let missed = find_event("ask Zebra to summarize the week");
        assert_eq!(missed["query"], "Zebra");
        assert_eq!(missed["prompt"], "summarize the week");
        let empty = |said| find_for(&intent::resolve(said, &intent::Host::default()));
        assert_eq!(empty("ask Zebra to plan").unwrap().prompt, "plan");
        assert!(empty("open Zebra").is_none());
    }

    /// Blocks in `transcribe` until the test sends, so a press can land while the
    /// previous utterance is still transcribing.
    struct HoldStt {
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl Transcriber for HoldStt {
        fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            let rx = self.release.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                cancel.check().map_err(|_| SttError::Cancelled)?;
                match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Ok("the dictated line".into());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        }
    }

    struct SlowStt;
    impl Transcriber for SlowStt {
        fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            cancel
                .wait(Duration::from_secs(60))
                .map_err(|_| SttError::Cancelled)?;
            Ok("too late".into())
        }
    }

    #[derive(Default)]
    struct Recorder {
        statuses: Mutex<Vec<VoiceStatus>>,
        levels: Mutex<Vec<Level>>,
        microphone: std::sync::atomic::AtomicUsize,
    }

    impl Link for Recorder {
        fn status(&self, status: VoiceStatus) {
            self.statuses.lock().unwrap().push(status);
        }
        fn level(&self, level: Level) {
            self.levels.lock().unwrap().push(level);
        }
        fn auto_send(&self) {}
        fn microphone(&self) {
            self.microphone.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct EchoStt;
    impl Transcriber for EchoStt {
        fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
            Ok(format!("{} samples", samples.len()))
        }
    }

    fn granted(stt: Arc<dyn Transcriber>) -> VoiceHost {
        let host = VoiceHost::with_devices(Box::new(FakeAudioIn::tones(4, 160)), stt);
        host.set_consent(MicConsent::Granted);
        host
    }

    fn wait_for(recorder: &Recorder, done: impl Fn(&VoiceStatus) -> bool) -> VoiceStatus {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            if let Some(found) = recorder.statuses.lock().unwrap().iter().find(|s| done(s)) {
                return found.clone();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no matching voice status arrived");
    }

    #[test]
    fn a_tap_locks_listening_and_a_second_tap_sends_with_the_transcript() {
        let host = granted(Arc::new(EchoStt));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        let locked = host.edge_at(Edge::Released, 120, &link).unwrap();
        assert!(locked.listening);
        assert!(locked.locked);
        let session = locked.session.unwrap();
        let sent = host.edge_at(Edge::Pressed, 2_000, &link).unwrap();
        assert!(!sent.locked);
        host.edge_at(Edge::Released, 2_050, &link).unwrap();
        let done = wait_for(&recorder, |s| s.phase.is_none());
        assert_eq!(done.session, Some(session));
        assert_eq!(done.last_stop, Some(StopReason::Finished));
        assert!(done.transcript.unwrap().ends_with("samples"));
        assert_eq!(done.error, None);
    }

    #[test]
    fn a_hold_sends_on_release_and_enter_sends_a_lock() {
        let host = granted(Arc::new(EchoStt));
        let link: Arc<dyn Link> = Arc::new(Silent);
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        let held = host.edge_at(Edge::Released, 600, &link).unwrap();
        assert!(!held.listening);
        let started = Instant::now();
        while host.controller.snapshot().active.is_some() {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        host.edge_at(Edge::Pressed, 1_000, &link).unwrap();
        assert!(host.edge_at(Edge::Released, 1_050, &link).unwrap().locked);
        assert!(!host.send(&link).unwrap().listening);
    }

    #[test]
    fn a_stop_before_drive_has_a_session_is_kept_for_it() {
        let host = VoiceHost::new();
        assert!(!host.handoff_stopped());
        // No handoff under way: Stop marks nothing, so a Drive started from the panel later runs.
        host.stop(StopReason::Indicator);
        assert!(!host.handoff_stopped());
        host.handoff_starts();
        assert_eq!(host.stop(StopReason::Indicator), None);
        assert!(host.handoff_stopped());
        // Read once: the next Drive is not stopped by the last one's Stop.
        assert!(!host.handoff_stopped());
        host.handoff_starts();
        assert!(!host.handoff_stopped());
    }

    #[test]
    fn a_failed_transcription_reports_an_error_and_names_it() {
        let host = granted(Arc::new(MissingStt));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        host.edge_at(Edge::Released, 500, &link).unwrap();
        let done = wait_for(&recorder, |s| s.error.is_some());
        assert!(done.error.unwrap().contains("speech recognition"));
        assert!(matches!(done.last_stop, Some(StopReason::Failed(_))));
        assert_eq!(done.transcript, None);
    }

    #[test]
    fn a_press_during_transcription_keeps_the_finished_transcript() {
        let (release, rx) = mpsc::channel();
        let host = granted(Arc::new(HoldStt {
            release: Mutex::new(rx),
        }));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        let sent = host.edge_at(Edge::Released, 400, &link).unwrap();
        assert_eq!(sent.phase, Some(Phase::Working));
        let refused = host.edge_at(Edge::Pressed, 800, &link).unwrap_err();
        assert!(
            refused.contains(BUSY_REFUSAL),
            "the press during transcription was not the busy refusal: {refused}"
        );
        assert_eq!(host.status().error.as_deref(), Some(BUSY_REFUSAL));
        release.send(()).unwrap();
        let done = wait_for(&recorder, |s| s.phase.is_none() && s.transcript.is_some());
        assert_eq!(done.last_stop, Some(StopReason::Finished));
        assert_eq!(done.transcript.as_deref(), Some("the dictated line"));
        assert_eq!(done.error, None);
        assert_eq!(host.status().error, None);
    }

    #[test]
    fn the_level_streams_with_its_session_while_listening() {
        let host = granted(Arc::new(EchoStt));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        let status = host.edge_at(Edge::Pressed, 0, &link).unwrap();
        std::thread::sleep(LEVEL_PERIOD * 4);
        host.stop(StopReason::Indicator);
        let levels = recorder.levels.lock().unwrap().clone();
        assert!(!levels.is_empty());
        assert!(levels.iter().all(|l| Some(l.session) == status.session));
        assert!(!host.status().locked);
    }

    /// Nothing reports a status when a capture is stopped from outside, and the window is still
    /// held on top until it hears the microphone closed.
    #[test]
    fn the_window_hears_the_microphone_open_and_close_however_it_ends() {
        let host = granted(Arc::new(EchoStt));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        let heard = |count: usize| {
            let started = Instant::now();
            while recorder.microphone.load(Ordering::SeqCst) != count {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "never heard {count}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        assert!(host.edge_at(Edge::Released, 120, &link).unwrap().locked);
        heard(1);
        std::thread::sleep(LEVEL_PERIOD * 4);
        assert_eq!(
            recorder.microphone.load(Ordering::SeqCst),
            1,
            "a locked microphone is still open"
        );
        host.stop(StopReason::KillSwitch);
        assert!(!host.status().listening);
        heard(2);
        assert!(recorder.statuses.lock().unwrap().is_empty());
    }

    #[test]
    fn a_locked_capture_ends_on_quiet_or_at_the_limit() {
        assert!(!lock_ends(
            Duration::from_secs(1),
            Duration::from_millis(2_499)
        ));
        assert!(lock_ends(Duration::from_secs(3), LOCK_SILENCE));
        assert!(lock_ends(LOCK_MAX, Duration::ZERO));
        assert_eq!(LEVEL_PERIOD.as_millis(), 33);
    }

    #[test]
    fn listening_is_refused_until_consent_is_granted() {
        let host =
            VoiceHost::with_devices(Box::new(FakeAudioIn::tones(2, 160)), Arc::new(MissingStt));
        assert_eq!(host.consent(), MicConsent::Unset);
        assert!(host.ptt(true).unwrap_err().contains("consent"));
        assert_eq!(host.controller.snapshot().active, None);
        host.set_consent(MicConsent::Granted);
        host.ptt(true).unwrap();
        assert_eq!(
            host.controller.snapshot().active.map(|a| a.2),
            Some(Phase::Listening)
        );
        host.stop(StopReason::Indicator);
        assert_eq!(host.controller.snapshot().active, None);
        assert_eq!(host.status().error, None);
    }

    #[test]
    fn nothing_opens_the_microphone_before_the_first_press() {
        let opened = Arc::default();
        let audio = || Box::new(FakeAudioIn::tones(400, 160).counted(&opened));
        let host = VoiceHost::with_devices(audio(), Arc::new(EchoStt));
        // Launch, setup, a pick in Settings, and consent.
        host.load_consent(None);
        host.set_microphone(Some("USB microphone".into()), audio());
        host.status();
        assert!(host.ptt(true).is_err());
        host.set_consent(MicConsent::Granted);
        assert_eq!(opened.load(Ordering::SeqCst), 0);
        host.ptt(true).unwrap();
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        host.stop(StopReason::Indicator);
    }

    #[test]
    fn a_capture_on_another_microphone_than_the_picked_one_says_so() {
        let present = || FakeAudioIn::tones(400, 160);
        let listen = |audio| {
            let host = VoiceHost::with_devices(Box::new(present()), Arc::new(EchoStt));
            host.set_consent(MicConsent::Granted);
            host.set_microphone(Some("USB microphone".into()), Box::new(audio));
            let status = host.ptt(true).unwrap();
            host.stop(StopReason::Indicator);
            assert!(host.status().notice.is_none());
            assert!(without_speech(status.clone()).notice.is_none());
            status.notice
        };
        assert_eq!(listen(present()), None);
        assert_eq!(
            listen(present().standing_in()).unwrap(),
            "USB microphone is not connected. Using the system default."
        );
    }

    #[test]
    fn stop_clears_a_microphone_error() {
        let host = VoiceHost::with_devices(
            Box::new(crate::os::UnavailableAudio {
                reason: crate::os::AudioError::Backend("no microphone".into()),
            }),
            Arc::new(MissingStt),
        );
        host.set_consent(MicConsent::Granted);
        assert!(host.ptt(true).is_err());
        assert!(host.status().error.is_some());
        host.stop(StopReason::Indicator);
        assert_eq!(host.status().error, None);
        assert!(!host.status().listening);
    }

    #[test]
    fn saved_consent_updates_the_running_controller() {
        let host = VoiceHost::new();
        host.load_consent(Some("granted"));
        assert!(host.consent().allows_mic());
        host.load_consent(Some("denied"));
        host.set_consent(MicConsent::Denied);
        assert!(!host.consent().allows_mic());
        assert!(!host.status().kill_switch);
    }

    #[test]
    fn stop_cancels_stt_search_and_model_workers_without_waiting() {
        let host = VoiceHost::new();
        host.set_consent(MicConsent::Granted);
        let session = host.controller.begin(SessionKind::VoiceSearch).unwrap();
        host.controller.set_phase(&session, Phase::Working);
        let workers: Vec<_> = ["stt", "search", "model"]
            .into_iter()
            .map(|name| {
                host.controller
                    .spawn(&session, move |cancel: &CancelToken| {
                        let _ = name;
                        cancel.wait(Duration::from_secs(60))
                    })
                    .unwrap()
            })
            .collect();
        let started = Instant::now();
        host.stop(StopReason::KillSwitch);
        // Workers wait 60s. 2s still fails a stop that joined them.
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "stop waited behind a worker"
        );
        for worker in &workers {
            assert_eq!(
                worker.join(Duration::from_secs(5)),
                crate::session::Outcome::Cancelled
            );
        }
        assert_eq!(host.controller.snapshot().active, None);
    }

    struct QuietStt;
    impl Transcriber for QuietStt {
        fn transcribe(&self, _: &[i16], _: &CancelToken) -> Result<String, SttError> {
            Err(SttError::NoSpeech)
        }
    }

    struct OrderLink {
        live: Mutex<Option<bool>>,
    }

    impl Link for OrderLink {
        fn status(&self, _: VoiceStatus) {}
        fn level(&self, _: Level) {}
        fn auto_send(&self) {}
        fn deliver(
            &self,
            session: &Session,
            text: &str,
            controller: &Controller,
        ) -> Result<(), String> {
            assert!(!text.is_empty());
            *self.live.lock().unwrap() = Some(controller.is_live(session));
            assert!(
                controller.is_live(session),
                "dispatch ran after the session ended"
            );
            Ok(())
        }
    }

    struct SaysStop;
    impl Transcriber for SaysStop {
        fn transcribe(&self, _: &[i16], _: &CancelToken) -> Result<String, SttError> {
            Ok("Stop.".into())
        }
    }

    #[test]
    fn a_spoken_stop_takes_the_guide_pointer_down() {
        let host = granted(Arc::new(SaysStop));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        let (pointer, _asked) = host.guide.raise(1);
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        assert!(!pointer.is_cancelled());
        host.edge_at(Edge::Released, 400, &link).unwrap();
        let done = wait_for(&recorder, |s| s.phase.is_none());
        assert_eq!(done.last_stop, Some(StopReason::Spoken));
        assert!(pointer.is_cancelled());
    }

    /// The transcript arrives after its utterance was replaced.
    struct StopsLate(Mutex<std::sync::mpsc::Receiver<()>>);
    impl Transcriber for StopsLate {
        fn transcribe(&self, _: &[i16], _: &CancelToken) -> Result<String, SttError> {
            let _ = self.0.lock().unwrap().recv_timeout(Duration::from_secs(5));
            Ok("stop".into())
        }
    }

    #[test]
    fn a_stop_heard_from_a_finished_utterance_leaves_a_newer_pointer_up() {
        let (release, held) = std::sync::mpsc::channel();
        let host = granted(Arc::new(StopsLate(Mutex::new(held))));
        let link: Arc<dyn Link> = Arc::new(Silent);
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        host.edge_at(Edge::Released, 400, &link).unwrap();
        host.stop(StopReason::Indicator);
        let (pointer, _asked) = host.guide.raise(2);
        release.send(()).unwrap();
        assert!(pointer.wait(Duration::from_millis(300)).is_ok());
    }

    #[test]
    fn silence_is_not_an_error_toast() {
        let host = granted(Arc::new(QuietStt));
        let recorder = Arc::new(Recorder::default());
        let link: Arc<dyn Link> = recorder.clone();
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        host.edge_at(Edge::Released, 400, &link).unwrap();
        let done = wait_for(&recorder, |s| s.phase.is_none());
        assert_eq!(done.error, None);
        assert_eq!(done.transcript, None);
        assert_eq!(done.last_stop, Some(StopReason::Spoken));
    }

    #[test]
    fn dispatch_runs_before_the_session_is_finished() {
        let host = granted(Arc::new(EchoStt));
        let order = Arc::new(OrderLink {
            live: Mutex::new(None),
        });
        let link: Arc<dyn Link> = order.clone();
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        host.edge_at(Edge::Released, 400, &link).unwrap();
        let started = Instant::now();
        while order.live.lock().unwrap().is_none() {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(*order.live.lock().unwrap(), Some(true));
        let started = Instant::now();
        while host.controller.snapshot().active.is_some() {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            host.controller
                .snapshot()
                .last_stop
                .map(|(_, reason)| reason),
            Some(StopReason::Finished)
        );
    }

    #[test]
    fn voice_turned_off_does_not_open_the_microphone() {
        let host = granted(Arc::new(EchoStt));
        *lock(&host.voice_gate) = Some(false);
        let err = host.ptt(true).unwrap_err();
        assert!(err.contains("turned off"), "{err}");
        assert_eq!(host.controller.snapshot().active, None);
    }

    #[test]
    fn drive_holds_the_escape_hook_without_microphone_consent_and_gives_it_back() {
        let host = VoiceHost::with_devices(Box::new(FakeAudioIn::tones(2, 160)), Arc::new(EchoStt));
        let kill = FakeKillSwitch::default();
        *lock(&host.kill) = Box::new(kill.clone());
        assert!(!host.consent().allows_mic());
        let trip = || -> crate::os::Sink<KillTrip> {
            let controller = host.controller.clone();
            Arc::new(move |_| {
                controller.stop(StopReason::KillSwitch);
            })
        };
        let double_escape = |from: u64| {
            for (edge, at) in [
                (Edge::Pressed, 0),
                (Edge::Released, 40),
                (Edge::Pressed, 180),
                (Edge::Released, 220),
            ] {
                kill.key(ObservedKey::Escape, edge, from + at);
            }
        };
        let session = host
            .controller
            .begin(crate::session::SessionKind::Drive)
            .unwrap();
        assert!(host.hold_kill_switch(|holds| holds.turns += 1, trip()));
        double_escape(0);
        assert!(session.token.is_cancelled());

        // Voice turned on during the approval keeps the hook when Drive ends, and Drive keeps it
        // when voice is turned off.
        host.hold_kill_switch(|holds| holds.voice = true, trip());
        host.release_kill_switch(|holds| holds.turns -= 1);
        assert!(host.status().kill_switch);
        host.hold_kill_switch(|holds| holds.turns += 1, trip());
        host.disarm_kill_switch();
        assert!(host.status().kill_switch);
        host.release_kill_switch(|holds| holds.turns -= 1);
        assert!(!host.status().kill_switch);
        let session = host
            .controller
            .begin(crate::session::SessionKind::Drive)
            .unwrap();
        double_escape(5_000);
        assert!(!session.token.is_cancelled());
    }

    #[test]
    fn esc_esc_stops_a_working_session_and_forwards_every_key() {
        let host = VoiceHost::with_devices(Box::new(FakeAudioIn::tones(2, 160)), Arc::new(SlowStt));
        host.set_consent(MicConsent::Granted);
        let mut kill = FakeKillSwitch::default();
        let stop = host.controller.clone();
        kill.arm(Arc::new(move |_| {
            stop.stop(StopReason::KillSwitch);
        }))
        .unwrap();
        let link: Arc<dyn Link> = Arc::new(Silent);
        host.edge_at(Edge::Pressed, 0, &link).unwrap();
        host.edge_at(Edge::Released, 400, &link).unwrap();
        assert_eq!(
            host.controller.snapshot().active.map(|a| a.2),
            Some(Phase::Working)
        );
        kill.key(ObservedKey::Escape, Edge::Pressed, 0);
        kill.key(ObservedKey::Escape, Edge::Released, 40);
        assert!(host.controller.snapshot().active.is_some());
        let started = Instant::now();
        kill.key(ObservedKey::Escape, Edge::Pressed, 180);
        kill.key(ObservedKey::Escape, Edge::Released, 220);
        // SlowStt stays in the model until cancel. 2s still fails a stop that waited on it.
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(host.controller.snapshot().active, None);
        assert_eq!(kill.forwarded().len(), 4);
    }

    #[test]
    fn paired_status_drops_speech_and_keeps_the_stop() {
        let host = granted(Arc::new(EchoStt));
        host.controller
            .begin(SessionKind::VoiceSearch)
            .expect("session");
        host.stop(StopReason::Failed(
            "'my private diagnosis' is not a known service.".into(),
        ));
        host.set_error("'my private diagnosis' is not a known service.");
        let shown = host.status();
        assert!(shown
            .error
            .as_deref()
            .is_some_and(|line| line.contains("private diagnosis")));
        let paired = without_speech(shown);
        assert_eq!(paired.transcript, None);
        assert_eq!(paired.error, None);
        assert_eq!(
            paired.last_stop,
            Some(StopReason::Failed(
                "Voice could not finish that utterance.".into()
            ))
        );
        let json = serde_json::to_string(&paired).unwrap();
        assert!(!json.contains("private diagnosis"), "{json}");
    }

    fn field(pid: u32, window: u64) -> FocusTarget {
        FocusTarget {
            app_id: "editor".into(),
            pid,
            window,
            control: 1,
            element: 1,
        }
    }

    /// A dictation bound at the press as the host binds it, then delivered once `then` has
    /// happened. Says what the user is told, what was typed and what is on the clipboard.
    fn dictated(
        focus: &FakeFocus,
        broken: bool,
        then: impl FnOnce(&Controller, &Session, &FakeTextInput),
    ) -> (Result<(), String>, usize, Option<String>) {
        let controller = Controller::default();
        let session = controller.begin(SessionKind::Dictation).unwrap();
        if let Some(aim) = Aim::take(focus) {
            aim.bind(&controller, &session).unwrap();
        }
        let mut input = FakeTextInput::watching(focus.clone());
        let clipboard = FakeClipboard {
            broken,
            ..FakeClipboard::default()
        };
        *clipboard.text.lock().unwrap() = Some("what the user had copied".into());
        then(&controller, &session, &input);
        let told = type_or_copy(
            &controller,
            &session,
            focus,
            &mut input,
            Some(Box::new(clipboard.clone())),
            "the dictated line",
        );
        assert!(!input.pressed_enter());
        let copied = clipboard.text.lock().unwrap().clone();
        (told, input.inserted().len(), copied)
    }

    const COPIED: &str = "Focus moved, so the dictation was copied. Paste it with Ctrl+V.";

    #[test]
    fn focus_taken_during_a_capture_leaves_the_dictation_on_the_clipboard() {
        let said = Some("the dictated line".to_string());
        // Orbiter as Windows reports it, Orbiter as the others do, another app, another window.
        for taken in [
            None,
            Some(field(std::process::id(), 99)),
            Some(field(8, 80)),
            Some(field(7, 71)),
        ] {
            let focus = FakeFocus::default();
            focus.set(Some(field(7, 70)));
            let told = dictated(&focus, false, |_, _, _| focus.set(taken));
            assert_eq!(told, (Err(COPIED.into()), 0, said.clone()));
        }
        let focus = FakeFocus::default();
        focus.set(Some(field(7, 70)));
        assert_eq!(
            dictated(&focus, true, |_, _, _| focus.set(None)).0,
            Err("Focus moved, and the dictation could not be copied: another app is holding the clipboard.".into())
        );
    }

    #[test]
    fn dictation_with_no_other_app_says_so_and_is_copied() {
        let focus = FakeFocus::default();
        for in_front in [None, Some(field(std::process::id(), 99))] {
            focus.set(in_front);
            let (told, typed, copied) = dictated(&focus, false, |_, _, _| {});
            assert_eq!(
                told.unwrap_err(),
                "There was no other app to type the dictation into, so it was copied. Paste it with Ctrl+V."
            );
            assert_eq!((typed, copied.as_deref()), (0, Some("the dictated line")));
        }
    }

    #[test]
    fn the_clipboard_is_left_alone_when_typing_works_is_refused_or_is_stopped() {
        let kept = Some("what the user had copied".to_string());
        let focus = FakeFocus::default();
        focus.set(Some(field(7, 70)));
        assert_eq!(
            dictated(&focus, false, |_, _, _| {}),
            (Ok(()), 1, kept.clone())
        );
        let (told, typed, copied) = dictated(&focus, false, |_, _, input| input.set_password(true));
        assert_eq!(
            told.unwrap_err(),
            "The dictation was not typed: the focused field is a password or secure field."
        );
        assert_eq!((typed, copied), (0, kept.clone()));
        let stopped = dictated(&focus, false, |controller, _, _| {
            controller.stop(StopReason::KillSwitch);
            focus.set(None);
        });
        assert_eq!(stopped, (Err(STOPPED_DELIVERY.into()), 0, kept));
    }

    #[test]
    fn nothing_the_user_reads_about_dictation_is_a_debug_name() {
        let whys = [
            VoiceError::Insert(InsertError::WouldSubmit),
            VoiceError::Insert(InsertError::ControlCharacter),
            VoiceError::Insert(InsertError::Excluded("code.exe".into())),
            VoiceError::Insert(InsertError::FocusMoved),
            VoiceError::Insert(InsertError::Refused("the window is elevated".into())),
            VoiceError::Insert(InsertError::PermissionDenied),
            VoiceError::Insert(InsertError::Unsupported),
            VoiceError::Insert(InsertError::Backend("X11 connect failed".into())),
            VoiceError::Insert(InsertError::Cancelled),
            VoiceError::Focus(FocusCheck::Stale),
            VoiceError::Focus(FocusCheck::Unbound),
            VoiceError::Focus(FocusCheck::Excluded("code.exe".into())),
            VoiceError::Focus(FocusCheck::Moved),
        ];
        for why in whys {
            let line = error_line(&why);
            // The window shows a line as written only when it opens like a sentence (`plainError`).
            assert!(line.starts_with(char::is_uppercase) && line.ends_with('.'));
            for name in [
                "FocusMoved",
                "WouldSubmit",
                "ControlCharacter",
                "PermissionDenied",
                "Unbound",
                "Stale",
                "Refused(",
                "Backend(",
                "Excluded(",
                "\"",
            ] {
                assert!(!line.contains(name), "{line}");
            }
        }
    }
}
