//! What Orbiter needs from the operating system for voice, dictation and (Phase 1B) assist, as
//! traits that `voice/`, `assist/` and `session` program against, plus fakes that stand in for a
//! device in tests.
//!
//! The rule that keeps this portable: `#[cfg(target_os)]` and OS crates appear only under
//! `os/<platform>/`. This file and everything outside `os/` name no platform. Each platform module
//! is compiled on every target and answers `None` off its own OS, so its capability table is
//! type-checked and tested on all four CI jobs, not only the one it describes.
//!
//! Written fresh for #209; nothing here is taken from `opendive` (principle 9, #205).

// The contracts land before their first caller (W7-1.x); until then only the tests use them.
#![allow(dead_code)]

pub mod capture;
pub mod fake;
pub mod linux;
pub mod macos;
pub mod pcm;
pub mod windows;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Events from an adapter's own thread (a hook, an audio callback) arrive through one of these.
/// The receiver must return quickly: a keyboard hook that blocks delays every key on the system.
pub type Sink<T> = Arc<dyn Fn(T) + Send + Sync>;

// ---------------------------------------------------------------------------------------------
// Capability report

/// The five states PRD §9 lets a capability report. Nothing claims `Available` until an adapter
/// has actually opened the device or registered the hook on this machine.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CapabilityState {
    Available,
    Missing,
    Unsupported,
    Denied,
    Unknown,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct CapabilityStatus {
    pub state: CapabilityState,
    /// Why, in words the preferences panel can show as they are.
    pub reason: &'static str,
    /// The OS mechanism an adapter will use, so a report names what is missing rather than only
    /// that something is.
    pub backend: &'static str,
    /// What the user can do instead. `None` only when the capability is available.
    pub fallback: Option<&'static str>,
}

impl CapabilityStatus {
    pub fn available(reason: &'static str, backend: &'static str) -> Self {
        Self {
            state: CapabilityState::Available,
            reason,
            backend,
            fallback: None,
        }
    }

    pub fn missing(reason: &'static str, backend: &'static str, fallback: &'static str) -> Self {
        Self {
            state: CapabilityState::Missing,
            reason,
            backend,
            fallback: Some(fallback),
        }
    }

    pub fn denied(reason: &'static str, backend: &'static str, fallback: &'static str) -> Self {
        Self {
            state: CapabilityState::Denied,
            reason,
            backend,
            fallback: Some(fallback),
        }
    }

    pub fn unsupported(
        reason: &'static str,
        backend: &'static str,
        fallback: &'static str,
    ) -> Self {
        Self {
            state: CapabilityState::Unsupported,
            reason,
            backend,
            fallback: Some(fallback),
        }
    }

    pub fn unknown(reason: &'static str, backend: &'static str, fallback: &'static str) -> Self {
        Self {
            state: CapabilityState::Unknown,
            reason,
            backend,
            fallback: Some(fallback),
        }
    }

    pub fn is_available(&self) -> bool {
        self.state == CapabilityState::Available
    }
}

/// One row per capability the voice and assist features depend on.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub os: &'static str,
    /// Linux: `x11`, `wayland` or `unknown`; elsewhere `native`.
    pub session: &'static str,
    pub audio_in: CapabilityStatus,
    pub hotkey: CapabilityStatus,
    /// Whether key-up reaches us. Without it push-to-talk degrades to press-to-toggle.
    pub hotkey_release: CapabilityStatus,
    pub text_input: CapabilityStatus,
    pub focus: CapabilityStatus,
    pub kill_switch: CapabilityStatus,
    /// Phase 1B only. Phase 1A never requests screen-capture permission (principle 8).
    pub capture: CapabilityStatus,
}

impl Capabilities {
    pub fn rows(&self) -> [(&'static str, &CapabilityStatus); 7] {
        [
            ("audio_in", &self.audio_in),
            ("hotkey", &self.hotkey),
            ("hotkey_release", &self.hotkey_release),
            ("text_input", &self.text_input),
            ("focus", &self.focus),
            ("kill_switch", &self.kill_switch),
            ("capture", &self.capture),
        ]
    }

    pub fn unavailable(&self) -> Vec<(&'static str, &CapabilityStatus)> {
        self.rows()
            .into_iter()
            .filter(|(_, s)| !s.is_available())
            .collect()
    }
}

/// The report for the OS this binary was built for.
pub fn report() -> Capabilities {
    windows::report()
        .or_else(linux::report)
        .or_else(macos::report)
        .unwrap_or_else(other_os)
}

fn other_os() -> Capabilities {
    let none = || {
        CapabilityStatus::unsupported(
            "Orbiter has no adapters for this operating system",
            "none",
            "typed Find and copy to clipboard",
        )
    };
    Capabilities {
        os: std::env::consts::OS,
        session: "unknown",
        audio_in: none(),
        hotkey: none(),
        hotkey_release: none(),
        text_input: none(),
        focus: none(),
        kill_switch: none(),
        capture: none(),
    }
}

// ---------------------------------------------------------------------------------------------
// Audio

/// Every adapter resamples and downmixes to this before a frame leaves it, so STT never sees the
/// device's own format.
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// A run of 16 kHz mono signed 16-bit samples.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioFrame {
    /// Index of `samples[0]` since the stream opened, so a dropped buffer shows as a gap.
    pub first_sample: u64,
    pub samples: Vec<i16>,
}

impl AudioFrame {
    pub fn duration(&self) -> Duration {
        Duration::from_micros(self.samples.len() as u64 * 1_000_000 / SAMPLE_RATE_HZ as u64)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    /// No input device at all.
    NoDevice,
    /// The OS privacy setting or a portal refused the microphone.
    PermissionDenied,
    /// Another application holds the device exclusively.
    Busy,
    /// The device went away mid-stream (unplugged, Bluetooth dropped, sleep).
    DeviceLost,
    /// The device cannot be brought to 16 kHz mono by this adapter.
    Format(String),
    /// The stream has ended and will yield nothing more.
    Closed,
    Backend(String),
}

/// Opens the microphone. Each call to `open` is one listening session.
pub trait AudioIn: Send {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError>;
}

/// A live microphone. Dropping it releases the device; nothing else is required to stop
/// listening, so a cancelled session cannot leave the microphone open (principle 9).
pub trait AudioStream: Send {
    /// Waits up to `timeout`. `Ok(None)` means nothing arrived yet, not end of stream.
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError>;
}

// ---------------------------------------------------------------------------------------------
// Hotkey

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Cmd on macOS, the Windows key elsewhere.
    pub meta: bool,
    /// A W3C `KeyboardEvent.code` name such as `Space` or `KeyV`, the same names the webview uses.
    pub code: String,
}

impl Chord {
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.meta {
            parts.push("Meta");
        }
        parts.push(self.code.as_str());
        parts.join(" + ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HotkeyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Pressed,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub id: HotkeyId,
    pub edge: Edge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// Another application or the OS already owns the chord; preferences offer another.
    Conflict,
    /// The chord is already one of Orbiter's own shortcuts. `with` names which one.
    Reserved {
        with: &'static str,
    },
    /// The chord cannot be expressed on this platform (for example a portal that refuses it).
    Invalid(String),
    PermissionDenied,
    Unsupported,
    Backend(String),
}

/// A held key must yield one `Pressed`. Extra presses before release, and a release with no
/// press, are dropped.
#[derive(Clone, Debug, Default)]
pub struct EdgeGate {
    down: bool,
}

impl EdgeGate {
    pub fn accept(&mut self, edge: Edge) -> Option<Edge> {
        match (edge, self.down) {
            (Edge::Pressed, false) => {
                self.down = true;
                Some(Edge::Pressed)
            }
            (Edge::Released, true) => {
                self.down = false;
                Some(Edge::Released)
            }
            _ => None,
        }
    }
}

/// A global hotkey. Auto-repeat is the adapter's problem: a held key yields one `Pressed`.
pub trait Hotkey: Send {
    /// False where only key-down reaches us (some portals, `RegisterHotKey`), and push-to-talk
    /// then works as press-to-start, press-to-stop.
    fn supports_release(&self) -> bool;
    fn register(
        &mut self,
        chord: &Chord,
        events: Sink<HotkeyEvent>,
    ) -> Result<HotkeyId, HotkeyError>;
    fn unregister(&mut self, id: HotkeyId);
}

// ---------------------------------------------------------------------------------------------
// Focus

/// The window text will go into, captured when dictation starts and checked again before every
/// insertion. Deliberately carries no window title: titles hold message and document text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FocusTarget {
    /// Bundle id on macOS, executable file name on Windows, `WM_CLASS` or app id on Linux.
    pub app_id: String,
    pub pid: u32,
    /// The platform's window handle, opaque outside the adapter.
    pub window: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusError {
    /// The platform will not say which window is focused (Wayland without a helper).
    Unknowable,
    /// Focus is on Orbiter itself or the desktop; there is nothing to insert into.
    NoTarget,
    Backend(String),
}

pub trait Focus: Send {
    fn current(&self) -> Result<FocusTarget, FocusError>;
}

// ---------------------------------------------------------------------------------------------
// Text input

/// Text that is safe to insert: no line breaks and no control characters, so inserting it can
/// never press Enter and send a composer (R9: dictation never submits). The only way to build one
/// is `InsertText::new`, and `TextInput` takes nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertText(String);

impl InsertText {
    pub fn new(text: impl Into<String>) -> Result<Self, InsertError> {
        let text = text.into();
        if text
            .chars()
            .any(|c| c == '\r' || c == '\n' || c == '\u{2028}' || c == '\u{2029}')
        {
            return Err(InsertError::WouldSubmit);
        }
        if text.chars().any(|c| c.is_control() && c != '\t') {
            return Err(InsertError::ControlCharacter);
        }
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertError {
    /// A line break would act as Enter in most composers.
    WouldSubmit,
    ControlCharacter,
    /// The user excluded this application (principle 8).
    Excluded(String),
    /// Focus is no longer the window dictation was bound to.
    FocusMoved,
    /// Elevated windows on Windows, secure input on macOS, Wayland without a permitted path.
    Refused(String),
    PermissionDenied,
    Unsupported,
    Backend(String),
}

/// Inserts text into the focused application. Phase 1 is insertion only: there is deliberately no
/// method for key presses, shortcuts or a send action, so none can be added without a new trait.
pub trait TextInput: Send {
    fn insert(&mut self, target: &FocusTarget, text: &InsertText) -> Result<(), InsertError>;
}

// ---------------------------------------------------------------------------------------------
// Capture (Phase 1B)

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    Window(u64),
    /// Index into the platform's monitor list, from 0, the primary monitor first.
    Display(u32),
}

/// Tightly packed 8-bit BGRA, top row first.
///
/// Lives in memory only: no `Serialize`, and `Debug` prints the size, never the pixels, so a frame
/// that reaches a log line leaves nothing of the screen in it. Nothing writes one to disk, the
/// workspace or sync; `os::tests::capture_frames_never_reach_disk_or_logs` holds that.
#[derive(Clone, PartialEq, Eq)]
pub struct CaptureFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl fmt::Debug for CaptureFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CaptureFrame {{ {}x{}, {} bytes }}",
            self.width,
            self.height,
            self.bgra.len()
        )
    }
}

/// Every way a capture can fail. A failure is always one of these and never a frame: not an older
/// frame, not a blank one, not the whole display in place of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// Assist is off. Nothing reached the OS capture API, so nothing asked for permission
    /// (principle 8: no screen-capture prompt outside Phase 1B assist).
    AssistOff,
    /// The target was not granted to this assist session.
    NotPermitted,
    PermissionDenied,
    /// The frame would show this excluded application.
    Excluded(String),
    /// Whether the frame would show an excluded application could not be decided, so nothing was
    /// captured.
    ExclusionUnknown(String),
    TargetGone,
    /// The OS capture API is not available here: Windows Graphics Capture before Windows 10 1903,
    /// in session 0, without a display driver, or off by policy.
    ApiUnavailable(String),
    /// Windows 10 composes no frames for a minimized window or while the desktop is locked.
    Background(String),
    /// The capture ran on a GPU other than the one driving the display (hybrid, dual-GPU laptops),
    /// or the GPU was switched or reset during it.
    GpuMismatch(String),
    /// No frame arrived in time, or it came back malformed.
    NoFrame(String),
    Unsupported,
    Backend(String),
}

/// Implemented on Windows (#225) behind `capture::AssistCapture`, which is the only way to reach
/// a platform backend: it refuses everything until the user turns assist on, captures only the
/// targets that session was granted, and fails closed on per-app exclusions. Nothing in Phase 1A
/// may request screen-capture permission. `screen.rs` covers pointer placement and is unrelated.
pub trait Capture: Send {
    fn capture(&mut self, target: &CaptureTarget) -> Result<CaptureFrame, CaptureError>;
}

// ---------------------------------------------------------------------------------------------
// Kill switch

/// What a keyboard hook saw. Only Escape is named: the detector needs nothing else, and a hook
/// that records which other keys were pressed would be a keylogger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservedKey {
    Escape,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyObservation {
    pub key: ObservedKey,
    pub edge: Edge,
    /// Monotonic time from any fixed origin; only differences are used.
    pub at: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KillTrip {
    pub at: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KillSwitchError {
    /// macOS Input Monitoring, or a Linux session that does not allow observing keys.
    PermissionDenied,
    Unsupported,
    Backend(String),
}

/// `Esc` pressed twice, quickly, anywhere, stops every session (principle 9).
///
/// `tauri-plugin-global-shortcut` cannot do this: registering Escape as a global shortcut takes
/// it away from every other application. So the switch is a low-level hook that **observes and
/// forwards every key and consumes none** — `WH_KEYBOARD_LL` returning `CallNextHookEx` on
/// Windows, a listen-only `CGEventTap` on macOS, XRecord (not a grab) on X11. A single Esc still
/// reaches the application that has focus; so do both presses of a double Esc. Implementations
/// feed what they see to `EscEscDetector` and call `on_trip` from the hook thread.
pub trait KillSwitch: Send {
    fn arm(&mut self, on_trip: Sink<KillTrip>) -> Result<(), KillSwitchError>;
    fn disarm(&mut self);
}

/// The double-Esc rule, kept apart from any hook so every platform trips on exactly the same
/// sequences and the rule is testable without a keyboard.
///
/// Trips when Escape goes down within `window` of the previous Escape coming up, with no other key
/// pressed between. Auto-repeat of a held Escape is not a second press: the key has to come up.
#[derive(Clone, Debug)]
pub struct EscEscDetector {
    window: Duration,
    esc_down: bool,
    last_release: Option<Duration>,
    /// The Escape that tripped is still down; its release must not start a new pair.
    tripped_press: bool,
}

impl EscEscDetector {
    pub const DEFAULT_WINDOW: Duration = Duration::from_millis(400);

    pub fn new(window: Duration) -> Self {
        Self {
            window,
            esc_down: false,
            last_release: None,
            tripped_press: false,
        }
    }

    pub fn observe(&mut self, key: KeyObservation) -> Option<KillTrip> {
        match (key.key, key.edge) {
            (ObservedKey::Other, Edge::Pressed) => self.last_release = None,
            (ObservedKey::Other, Edge::Released) => {}
            (ObservedKey::Escape, Edge::Pressed) => {
                if self.esc_down {
                    return None;
                }
                self.esc_down = true;
                if let Some(prev) = self.last_release.take() {
                    if key.at.saturating_sub(prev) <= self.window {
                        self.tripped_press = true;
                        return Some(KillTrip { at: key.at });
                    }
                }
            }
            (ObservedKey::Escape, Edge::Released) => {
                self.esc_down = false;
                if std::mem::take(&mut self.tripped_press) {
                    self.last_release = None;
                } else {
                    self.last_release = Some(key.at);
                }
            }
        }
        None
    }
}

impl Default for EscEscDetector {
    fn default() -> Self {
        Self::new(Self::DEFAULT_WINDOW)
    }
}

// ---------------------------------------------------------------------------------------------

macro_rules! display_via_debug {
    ($($t:ty),*) => {$(
        impl fmt::Display for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(self, f)
            }
        }
        impl std::error::Error for $t {}
    )*};
}

display_via_debug!(
    AudioError,
    HotkeyError,
    FocusError,
    InsertError,
    CaptureError,
    KillSwitchError
);

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(key: ObservedKey, edge: Edge, ms: u64) -> KeyObservation {
        KeyObservation {
            key,
            edge,
            at: Duration::from_millis(ms),
        }
    }

    fn run(events: &[(ObservedKey, Edge, u64)]) -> Vec<u64> {
        let mut d = EscEscDetector::default();
        events
            .iter()
            .filter_map(|&(k, e, ms)| d.observe(obs(k, e, ms)))
            .map(|t| t.at.as_millis() as u64)
            .collect()
    }

    use Edge::{Pressed as D, Released as U};
    use ObservedKey::{Escape as Esc, Other};

    #[test]
    fn a_quick_double_escape_trips_once() {
        assert_eq!(
            run(&[(Esc, D, 0), (Esc, U, 60), (Esc, D, 250), (Esc, U, 300)]),
            vec![250]
        );
    }

    #[test]
    fn a_single_escape_never_trips() {
        assert!(run(&[(Esc, D, 0), (Esc, U, 60)]).is_empty());
    }

    #[test]
    fn a_slow_pair_does_not_trip() {
        assert!(run(&[(Esc, D, 0), (Esc, U, 60), (Esc, D, 900), (Esc, U, 950)]).is_empty());
    }

    #[test]
    fn a_held_escape_is_not_a_double_press() {
        assert!(run(&[(Esc, D, 0), (Esc, D, 30), (Esc, D, 60), (Esc, U, 90)]).is_empty());
    }

    #[test]
    fn another_key_between_breaks_the_pair() {
        assert!(run(&[
            (Esc, D, 0),
            (Esc, U, 40),
            (Other, D, 80),
            (Other, U, 90),
            (Esc, D, 120)
        ])
        .is_empty());
    }

    #[test]
    fn a_triple_escape_trips_once_and_a_fourth_starts_over() {
        let esc = |d, u| [(Esc, D, d), (Esc, U, u)];
        let seq: Vec<_> = [esc(0, 20), esc(100, 120), esc(200, 220), esc(300, 320)]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(run(&seq), vec![100, 300]);
    }

    #[test]
    fn a_held_key_yields_one_press_and_one_release() {
        let mut gate = EdgeGate::default();
        assert_eq!(gate.accept(Edge::Pressed), Some(Edge::Pressed));
        assert_eq!(gate.accept(Edge::Pressed), None);
        assert_eq!(gate.accept(Edge::Released), Some(Edge::Released));
        assert_eq!(gate.accept(Edge::Released), None);
        assert_eq!(gate.accept(Edge::Pressed), Some(Edge::Pressed));
    }

    #[test]
    fn insert_text_cannot_carry_enter() {
        assert_eq!(InsertText::new("hello\n"), Err(InsertError::WouldSubmit));
        assert_eq!(InsertText::new("a\rb"), Err(InsertError::WouldSubmit));
        assert_eq!(InsertText::new("x\u{2028}"), Err(InsertError::WouldSubmit));
        assert_eq!(
            InsertText::new("\u{1b}[A"),
            Err(InsertError::ControlCharacter)
        );
        assert_eq!(
            InsertText::new("tabs\tare fine").unwrap().as_str(),
            "tabs\tare fine"
        );
    }

    #[test]
    fn every_platform_reports_what_is_unavailable_with_a_reason_and_a_fallback() {
        let reports = [
            windows::capabilities(),
            macos::capabilities(),
            linux::capabilities(linux::Session::X11),
            linux::capabilities(linux::Session::Wayland),
            linux::capabilities(linux::Session::Unknown),
            other_os(),
        ];
        for caps in &reports {
            assert!(
                !caps.unavailable().is_empty(),
                "{} claims everything works",
                caps.os
            );
            for (name, status) in caps.unavailable() {
                assert!(
                    !status.reason.is_empty(),
                    "{}/{name} has no reason",
                    caps.os
                );
                assert!(
                    status.fallback.is_some(),
                    "{}/{name} has no fallback",
                    caps.os
                );
            }
            // Phase 1A reports capture without probing it, so nothing can claim it works.
            assert!(
                matches!(
                    caps.capture.state,
                    CapabilityState::Unsupported | CapabilityState::Unknown
                ),
                "{}: capture is 1B and never probed by the report",
                caps.os
            );
        }
    }

    #[test]
    fn exactly_one_platform_answers_for_this_build() {
        let answers = [
            windows::report().is_some(),
            linux::report().is_some(),
            macos::report().is_some(),
        ];
        assert!(answers.iter().filter(|a| **a).count() <= 1);
        let caps = report();
        assert_eq!(caps.os, std::env::consts::OS);
        let json = serde_json::to_value(&caps).unwrap();
        assert_ne!(json["capture"]["state"], "available");
    }

    /// Frames stay in memory (#225): outside `os/`, no file that names a frame may also touch the
    /// filesystem, serialize, or print; inside `os/`, the files that make frames do none of it.
    #[test]
    fn capture_frames_never_reach_disk_or_logs() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src.clone()];
        let mut checked = 0;
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if p.extension().is_none_or(|e| e != "rs") || p.ends_with("os/mod.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap();
            if !code.contains("CaptureFrame") {
                continue;
            }
            checked += 1;
            for bad in [
                "std::fs",
                "File::",
                "OpenOptions",
                "Serialize",
                "serde_json",
                "println!",
                "eprintln!",
                "dbg!",
                "log::",
                "tauri",
            ] {
                assert!(
                    !code.contains(bad),
                    "{} names CaptureFrame and {bad}",
                    p.display()
                );
            }
        }
        assert!(
            checked >= 3,
            "expected the capture files to be scanned, saw {checked}"
        );
    }

    fn assert_audio_in_contract(audio: &mut dyn AudioIn) {
        match audio.open() {
            Ok(mut stream) => {
                let _ = stream.next_frame(Duration::from_millis(10));
                drop(stream);
            }
            Err(
                AudioError::NoDevice
                | AudioError::PermissionDenied
                | AudioError::Busy
                | AudioError::DeviceLost
                | AudioError::Format(_)
                | AudioError::Backend(_),
            ) => {}
            Err(AudioError::Closed) => panic!("open() returned Closed"),
        }
    }

    fn assert_hotkey_contract(hk: &mut dyn Hotkey, expect_release: bool) {
        assert_eq!(hk.supports_release(), expect_release);
        let chord = Chord {
            ctrl: true,
            alt: true,
            shift: true,
            meta: false,
            code: "F12".into(),
        };
        let sink: Sink<HotkeyEvent> = Arc::new(|_| {});
        match hk.register(&chord, sink.clone()) {
            Ok(id) => {
                assert_eq!(hk.register(&chord, sink), Err(HotkeyError::Conflict));
                hk.unregister(id);
            }
            Err(
                HotkeyError::Unsupported
                | HotkeyError::PermissionDenied
                | HotkeyError::Conflict
                | HotkeyError::Reserved { .. }
                | HotkeyError::Invalid(_)
                | HotkeyError::Backend(_),
            ) => {}
        }
    }

    fn assert_text_input_contract(ti: &mut dyn TextInput) {
        let target = FocusTarget {
            app_id: "orbiter-test".into(),
            pid: 0,
            window: 0,
        };
        let text = InsertText::new("hello").unwrap();
        match ti.insert(&target, &text) {
            Ok(())
            | Err(
                InsertError::Unsupported
                | InsertError::PermissionDenied
                | InsertError::FocusMoved
                | InsertError::Refused(_)
                | InsertError::Backend(_),
            ) => {}
            Err(other) => panic!("unexpected insert error for valid InsertText: {other:?}"),
        }
    }

    fn assert_focus_contract(focus: &dyn Focus) {
        match focus.current() {
            Ok(target) => assert!(!target.app_id.is_empty()),
            Err(FocusError::Unknowable | FocusError::NoTarget | FocusError::Backend(_)) => {}
        }
    }

    fn assert_kill_switch_contract(ks: &mut dyn KillSwitch) {
        let sink: Sink<KillTrip> = Arc::new(|_| {});
        match ks.arm(sink) {
            Ok(()) => ks.disarm(),
            Err(
                KillSwitchError::Unsupported
                | KillSwitchError::PermissionDenied
                | KillSwitchError::Backend(_),
            ) => {}
        }
    }

    #[test]
    fn shared_trait_contract_passes_for_fakes_x11_wayland_and_macos() {
        // Fakes
        assert_audio_in_contract(&mut fake::FakeAudioIn::tones(1, 160));
        assert_hotkey_contract(&mut fake::FakeHotkey::new(true), true);
        assert_hotkey_contract(&mut fake::FakeHotkey::new(false), false);
        assert_focus_contract(&fake::FakeFocus::default());
        assert_text_input_contract(&mut fake::FakeTextInput::default());
        assert_kill_switch_contract(&mut fake::FakeKillSwitch::default());

        // Linux Wayland: must cleanly report unavailable capabilities
        assert_audio_in_contract(&mut linux::audio::LinuxAudioIn::new());
        let mut wl_hk = linux::hotkey::LinuxHotkey::new(linux::Session::Wayland);
        assert_hotkey_contract(&mut wl_hk, false);
        assert_focus_contract(&linux::focus::LinuxFocus::new(linux::Session::Wayland));
        let mut wl_ti = linux::text_input::LinuxTextInput::new(linux::Session::Wayland);
        assert_text_input_contract(&mut wl_ti);
        let mut wl_ks = linux::kill_switch::LinuxKillSwitch::new(linux::Session::Wayland);
        assert_kill_switch_contract(&mut wl_ks);

        // Linux X11
        let mut x11_hk = linux::hotkey::LinuxHotkey::new(linux::Session::X11);
        assert_hotkey_contract(&mut x11_hk, true);
        assert_focus_contract(&linux::focus::LinuxFocus::new(linux::Session::X11));
        let mut x11_ti = linux::text_input::LinuxTextInput::new(linux::Session::X11);
        assert_text_input_contract(&mut x11_ti);
        let mut x11_ks = linux::kill_switch::LinuxKillSwitch::new(linux::Session::X11);
        assert_kill_switch_contract(&mut x11_ks);

        // macOS
        assert_audio_in_contract(&mut macos::audio::MacAudioIn::new());
        let mut mac_hk = macos::hotkey::MacHotkey::new();
        assert_hotkey_contract(&mut mac_hk, true);
        assert_focus_contract(&macos::focus::MacFocus::new());
        let mut mac_ti = macos::text_input::MacTextInput::new();
        assert_text_input_contract(&mut mac_ti);
        let mut mac_ks = macos::kill_switch::MacKillSwitch::new();
        assert_kill_switch_contract(&mut mac_ks);
    }

    /// The portability rule, enforced: platform conditionals and OS crates live only under
    /// `os/<platform>/`, and `voice/` and `assist/` name no Tauri or OS type.
    #[test]
    fn platform_code_stays_under_os_platform_dirs() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let read = |p: std::path::PathBuf| -> Vec<(std::path::PathBuf, String)> {
            let mut out = Vec::new();
            let mut stack = vec![p];
            while let Some(p) = stack.pop() {
                if p.is_dir() {
                    stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
                } else if p.extension().is_some_and(|e| e == "rs") {
                    out.push((p.clone(), std::fs::read_to_string(&p).unwrap()));
                }
            }
            out
        };
        let os_crates = [
            "windows_sys",
            "windows::",
            "objc",
            "core_foundation",
            "x11",
            "libc::",
        ];
        let cfg = ["target_os", "#[cfg(windows)]", "#[cfg(unix)]"];
        for (path, text) in read(src.join("voice"))
            .into_iter()
            .chain(read(src.join("assist")))
        {
            for bad in [
                "tauri",
                "crate::os::windows",
                "crate::os::linux",
                "crate::os::macos",
            ]
            .iter()
            .chain(os_crates.iter())
            {
                assert!(!text.contains(bad), "{} mentions {bad}", path.display());
            }
            for bad in &cfg {
                assert!(!text.contains(bad), "{} has {bad}", path.display());
            }
        }
        let shared = ["mod.rs", "fake.rs", "capture.rs", "pcm.rs"].map(|f| src.join("os").join(f));
        for path in shared
            .iter()
            .chain(std::iter::once(&src.join("session.rs")))
        {
            let text = std::fs::read_to_string(path).unwrap();
            let code: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            // This test's own string literals are the only allowed mention.
            let code = code
                .split("fn platform_code_stays_under_os_platform_dirs")
                .next()
                .unwrap();
            assert!(
                !code.contains("cfg(target_os") && !code.contains("cfg!(target_os"),
                "{} branches on the platform",
                path.display()
            );
        }
    }
}
