//! Stand-ins for every `os` trait, so voice, dictation and the session controller are tested with
//! no microphone, keyboard or window. Compiled into the binary as well as tests: a later "demo
//! mode" or a headless CI smoke run can drive the real controller with them.

use super::*;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

// ---------------------------------------------------------------------------------------------

/// Plays back scripted frames, then reports `Closed`. Counts open streams so a test can prove the
/// microphone was released.
pub struct FakeAudioIn {
    frames: Vec<AudioFrame>,
    open_error: Option<AudioError>,
    live: Arc<AtomicUsize>,
}

impl FakeAudioIn {
    /// `frames` of `frame_len` samples each, every sample set to its frame's index.
    pub fn tones(frames: usize, frame_len: usize) -> Self {
        let frames = (0..frames)
            .map(|i| AudioFrame {
                first_sample: (i * frame_len) as u64,
                samples: vec![i as i16; frame_len],
            })
            .collect();
        Self {
            frames,
            open_error: None,
            live: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn failing(error: AudioError) -> Self {
        Self {
            frames: Vec::new(),
            open_error: Some(error),
            live: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// How many streams are open right now.
    pub fn live_streams(&self) -> Arc<AtomicUsize> {
        self.live.clone()
    }
}

impl AudioIn for FakeAudioIn {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError> {
        if let Some(e) = &self.open_error {
            return Err(e.clone());
        }
        self.live.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeStream {
            frames: self.frames.clone().into(),
            live: self.live.clone(),
        }))
    }
}

struct FakeStream {
    frames: VecDeque<AudioFrame>,
    live: Arc<AtomicUsize>,
}

impl AudioStream for FakeStream {
    fn next_frame(&mut self, _timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        self.frames.pop_front().map(Some).ok_or(AudioError::Closed)
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------------------------

type Registrations = Arc<Mutex<Vec<(HotkeyId, Chord, Sink<HotkeyEvent>)>>>;

/// A hotkey you press from the test. With `supports_release` false, `release` delivers nothing,
/// as on platforms that only see key-down.
#[derive(Clone)]
pub struct FakeHotkey {
    supports_release: bool,
    registered: Registrations,
}

impl FakeHotkey {
    pub fn new(supports_release: bool) -> Self {
        Self {
            supports_release,
            registered: Arc::default(),
        }
    }

    fn emit(&self, id: HotkeyId, edge: Edge) {
        let sink = self
            .registered
            .lock()
            .unwrap()
            .iter()
            .find(|(i, _, _)| *i == id)
            .map(|(_, _, s)| s.clone());
        if let Some(sink) = sink {
            sink(HotkeyEvent { id, edge });
        }
    }

    pub fn press(&self, id: HotkeyId) {
        self.emit(id, Edge::Pressed);
    }

    pub fn release(&self, id: HotkeyId) {
        if self.supports_release {
            self.emit(id, Edge::Released);
        }
    }

    pub fn registered_chords(&self) -> Vec<Chord> {
        self.registered
            .lock()
            .unwrap()
            .iter()
            .map(|(_, chord, _)| chord.clone())
            .collect()
    }
}

impl Hotkey for FakeHotkey {
    fn supports_release(&self) -> bool {
        self.supports_release
    }

    fn register(
        &mut self,
        chord: &Chord,
        events: Sink<HotkeyEvent>,
    ) -> Result<HotkeyId, HotkeyError> {
        let mut reg = self.registered.lock().unwrap();
        if reg.iter().any(|(_, c, _)| c == chord) {
            return Err(HotkeyError::Conflict);
        }
        let id = HotkeyId(reg.len() as u32 + 1);
        reg.push((id, chord.clone(), events));
        Ok(id)
    }

    fn unregister(&mut self, id: HotkeyId) {
        self.registered.lock().unwrap().retain(|(i, _, _)| *i != id);
    }
}

// ---------------------------------------------------------------------------------------------

/// Focus that the test moves by hand.
#[derive(Clone, Default)]
pub struct FakeFocus(Arc<Mutex<Option<FocusTarget>>>);

impl FakeFocus {
    pub fn set(&self, target: Option<FocusTarget>) {
        *self.0.lock().unwrap() = target;
    }
}

impl Focus for FakeFocus {
    fn current(&self) -> Result<FocusTarget, FocusError> {
        self.0.lock().unwrap().clone().ok_or(FocusError::NoTarget)
    }
}

/// Records what would have been typed, and where. Optionally watches a `FakeFocus` and a
/// password flag so dictation tests can refuse a secure field or a moved target.
#[derive(Clone, Default)]
pub struct FakeTextInput {
    inserted: Arc<Mutex<Vec<(FocusTarget, String)>>>,
    focus: Option<FakeFocus>,
    password: Arc<Mutex<bool>>,
    enter: Arc<Mutex<bool>>,
}

impl FakeTextInput {
    pub fn watching(focus: FakeFocus) -> Self {
        Self {
            focus: Some(focus),
            ..Self::default()
        }
    }

    pub fn inserted(&self) -> Vec<(FocusTarget, String)> {
        self.inserted.lock().unwrap().clone()
    }

    pub fn set_password(&self, password: bool) {
        *self.password.lock().unwrap() = password;
    }

    /// True if anything asked this fake to submit. The insert path has no such method, so this
    /// stays false unless a test itself sets it.
    pub fn pressed_enter(&self) -> bool {
        *self.enter.lock().unwrap()
    }
}

impl TextInput for FakeTextInput {
    fn insert(
        &mut self,
        target: &FocusTarget,
        text: &InsertText,
        cancel: &dyn crate::os::CancelFlag,
    ) -> Result<(), InsertError> {
        if cancel.is_cancelled() {
            return Err(InsertError::Cancelled);
        }
        if *self.password.lock().unwrap() {
            return Err(InsertError::Refused(
                "the focused field is a password or secure field".into(),
            ));
        }
        if let Some(focus) = &self.focus {
            match focus.current() {
                Ok(now) if now == *target => {}
                _ => return Err(InsertError::FocusMoved),
            }
        }
        if text.as_str().contains('\n') || text.as_str().contains('\r') {
            *self.enter.lock().unwrap() = true;
            return Err(InsertError::WouldSubmit);
        }
        self.inserted
            .lock()
            .unwrap()
            .push((target.clone(), text.as_str().to_string()));
        Ok(())
    }
}

/// Returns a solid frame. Exists so Phase 1B code has something to test against; nothing in
/// Phase 1A constructs it.
pub struct FakeCapture {
    pub width: u32,
    pub height: u32,
}

impl Capture for FakeCapture {
    fn capture(&mut self, _target: &CaptureTarget) -> Result<CaptureFrame, CaptureError> {
        let len = (self.width * self.height * 4) as usize;
        Ok(CaptureFrame {
            width: self.width,
            height: self.height,
            bgra: vec![0x80; len],
        })
    }
}

// ---------------------------------------------------------------------------------------------

/// A kill switch fed by hand, standing in for the OS hook. It runs the real `EscEscDetector` and,
/// like the real hooks, forwards every key it sees: `forwarded` is what other applications got.
#[derive(Clone)]
pub struct FakeKillSwitch {
    state: Arc<Mutex<FakeKillState>>,
}

struct FakeKillState {
    detector: EscEscDetector,
    on_trip: Option<Sink<KillTrip>>,
    forwarded: Vec<KeyObservation>,
}

impl Default for FakeKillSwitch {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeKillState {
                detector: EscEscDetector::default(),
                on_trip: None,
                forwarded: Vec::new(),
            })),
        }
    }
}

impl FakeKillSwitch {
    /// What the hook callback does on every key: observe, maybe trip, always pass it on.
    pub fn key(&self, key: ObservedKey, edge: Edge, at_ms: u64) {
        let observation = KeyObservation {
            key,
            edge,
            at: Duration::from_millis(at_ms),
        };
        let (trip, sink) = {
            let mut s = self.state.lock().unwrap();
            s.forwarded.push(observation);
            let trip = s
                .on_trip
                .is_some()
                .then(|| s.detector.observe(observation))
                .flatten();
            (trip, s.on_trip.clone())
        };
        // Outside the lock: the sink stops a session, which must not wait on the hook.
        if let (Some(trip), Some(sink)) = (trip, sink) {
            sink(trip);
        }
    }

    pub fn forwarded(&self) -> Vec<KeyObservation> {
        self.state.lock().unwrap().forwarded.clone()
    }
}

impl KillSwitch for FakeKillSwitch {
    fn arm(&mut self, on_trip: Sink<KillTrip>) -> Result<(), KillSwitchError> {
        let mut s = self.state.lock().unwrap();
        s.detector = EscEscDetector::default();
        s.on_trip = Some(on_trip);
        Ok(())
    }

    fn disarm(&mut self) {
        self.state.lock().unwrap().on_trip = None;
    }
}

// ---------------------------------------------------------------------------------------------

/// Records Guide cues. Never opens a window, never takes a click, never captures the screen.
#[derive(Clone, Default)]
pub struct FakeGuideOverlay {
    state: Arc<Mutex<FakeOverlayState>>,
}

#[derive(Default)]
struct FakeOverlayState {
    excluded: Vec<String>,
    visible: bool,
    cue: Option<GuideCue>,
    shown: Vec<GuideCue>,
}

impl FakeGuideOverlay {
    pub fn shown(&self) -> Vec<GuideCue> {
        self.state.lock().unwrap().shown.clone()
    }
}

impl GuideOverlay for FakeGuideOverlay {
    fn set_excluded(&mut self, apps: &[String]) {
        let mut s = self.state.lock().unwrap();
        s.excluded = apps.to_vec();
        if s.cue
            .as_ref()
            .is_some_and(|c| s.excluded.iter().any(|a| a == &c.app_id))
        {
            s.visible = false;
            s.cue = None;
        }
    }

    fn show(&mut self, cue: &GuideCue, permitted: &PermittedCapture) -> Result<(), OverlayError> {
        let excluded: HashSet<String> = self
            .state
            .lock()
            .unwrap()
            .excluded
            .iter()
            .cloned()
            .collect();
        validate_guide_cue(cue, permitted, &excluded)?;
        let mut s = self.state.lock().unwrap();
        s.visible = true;
        s.cue = Some(cue.clone());
        s.shown.push(cue.clone());
        Ok(())
    }

    fn hide(&mut self) {
        let mut s = self.state.lock().unwrap();
        s.visible = false;
        s.cue = None;
    }

    fn is_visible(&self) -> bool {
        self.state.lock().unwrap().visible
    }

    fn is_click_through(&self) -> bool {
        true
    }

    fn native_window_created(&self) -> bool {
        false
    }

    fn dismiss_on_kill_switch(&mut self, kill: &mut dyn KillSwitch) -> Result<(), KillSwitchError> {
        let state = self.state.clone();
        kill.arm(Arc::new(move |_| {
            let mut s = state.lock().unwrap();
            s.visible = false;
            s.cue = None;
        }))
    }
}
