//! Push-to-talk chord and hold/toggle mode: validation, reserved-shortcut conflicts, and
//! persistence. The Windows adapter registers the chord; this module decides whether it may.
//!
//! Settings live under the SQLite key `pushToTalk`. The window's save writes only the keys it
//! sends, so a native write here is not dropped by the next workspace save.

use crate::os::{Chord, Edge, Hotkey, HotkeyError, HotkeyEvent, HotkeyId, Sink};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SETTINGS_KEY: &str = "pushToTalk";

/// How a press and a release (or a second press) start and end listening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TalkMode {
    /// Hold to talk, release to send. Falls back to [`TalkMode::Toggle`] when release is missing.
    Hold,
    /// Press to start, press again to stop.
    Toggle,
}

impl TalkMode {
    /// Hold needs key-up. Without it, the only mode that can end an utterance is Toggle.
    pub fn effective(self, supports_release: bool) -> Self {
        match self {
            Self::Hold if !supports_release => Self::Toggle,
            other => other,
        }
    }
}

/// A press shorter than this locks listening on instead of sending (#276).
pub const TAP_LOCK_MS: u64 = 250;

/// What one edge of the chord or the mic button means, after hold and tap-to-lock are told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureStep {
    /// Open the microphone.
    Start,
    /// Close the microphone and transcribe what was heard.
    Send,
    /// A short tap: keep listening until the next tap, Enter, or a stop.
    Lock,
    Ignore,
}

/// Hold to talk (release sends) and tap to lock (a press under [`TAP_LOCK_MS`] keeps listening;
/// the next press sends). Toggle, and Hold on a hotkey without key-up, is press to start and
/// press again to send. The caller resets it whenever the session ends somewhere else, so a stale
/// lock never turns the next press into a send.
#[derive(Clone, Debug)]
pub struct Gesture {
    mode: TalkMode,
    down_at: Option<u64>,
    held: bool,
    active: bool,
    locked: bool,
    /// The press that sent a locked capture; its release is not a second gesture.
    swallow_release: bool,
}

impl Gesture {
    pub fn new(mode: TalkMode) -> Self {
        Self {
            mode,
            down_at: None,
            held: false,
            active: false,
            locked: false,
            swallow_release: false,
        }
    }

    pub fn set_mode(&mut self, mode: TalkMode) {
        if self.mode != mode {
            *self = Self::new(mode);
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.mode);
    }

    pub fn locked(&self) -> bool {
        self.active && (self.locked || self.mode == TalkMode::Toggle)
    }

    pub fn on_edge(&mut self, edge: Edge, at_ms: u64) -> GestureStep {
        match edge {
            Edge::Pressed if self.held => GestureStep::Ignore,
            Edge::Pressed => {
                self.held = true;
                if self.active {
                    self.swallow_release = true;
                    self.active = false;
                    self.locked = false;
                    return GestureStep::Send;
                }
                self.active = true;
                self.down_at = Some(at_ms);
                GestureStep::Start
            }
            Edge::Released if !self.held => GestureStep::Ignore,
            Edge::Released => {
                self.held = false;
                if std::mem::take(&mut self.swallow_release)
                    || !self.active
                    || self.mode == TalkMode::Toggle
                {
                    return GestureStep::Ignore;
                }
                let held_for = at_ms.saturating_sub(self.down_at.take().unwrap_or(at_ms));
                if held_for < TAP_LOCK_MS {
                    self.locked = true;
                    return GestureStep::Lock;
                }
                self.active = false;
                GestureStep::Send
            }
        }
    }

    /// Enter, or the window's send, while a locked capture is open.
    pub fn send(&mut self) -> GestureStep {
        if !self.active {
            return GestureStep::Ignore;
        }
        self.active = false;
        self.locked = false;
        self.swallow_release = self.held;
        GestureStep::Send
    }
}

/// The mic button's tooltip, from the saved chord and the mode the gesture actually uses.
/// Hold: "Hold Ctrl Alt Space to talk · tap to lock". Toggle, including Hold on a hotkey
/// that cannot report key-up: "Press Ctrl Alt Space to talk · press again to send".
pub fn talk_hint(chord: &Chord, mode: TalkMode) -> String {
    let mut keys: Vec<&str> = chord.label_parts();
    if let Some(last) = keys.last_mut() {
        *last = last
            .strip_prefix("Key")
            .or_else(|| last.strip_prefix("Digit"))
            .unwrap_or(last);
    }
    let keys = keys.join(" ");
    match mode {
        TalkMode::Hold => format!("Hold {keys} to talk · tap to lock"),
        TalkMode::Toggle => format!("Press {keys} to talk · press again to send"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushToTalkSettings {
    /// Principle 8: the global hotkey stays off until the user turns it on.
    #[serde(default)]
    pub enabled: bool,
    pub chord: Chord,
    pub mode: TalkMode,
}

impl Default for PushToTalkSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            // Ctrl+Alt+Space: not the summon chord, not the move chord, not an in-window search chord.
            chord: Chord {
                ctrl: true,
                alt: true,
                shift: false,
                meta: false,
                code: "Space".into(),
            },
            mode: TalkMode::Hold,
        }
    }
}

/// The live registration, if the user has opted in and the adapter accepted the chord.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveBinding {
    pub id: Option<HotkeyId>,
    pub chord: Option<Chord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PttError {
    /// The chord is already used by Orbiter. `with` is the shortcut's name, for preferences.
    Conflict {
        with: &'static str,
        chord: String,
    },
    InvalidChord(String),
    Storage(String),
    /// The OS or another application refused the chord. The previous binding is unchanged.
    Hotkey(HotkeyError),
}

impl fmt::Display for PttError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { with, chord } => {
                write!(
                    f,
                    "the push-to-talk chord {chord} clashes with the {with} shortcut"
                )
            }
            Self::InvalidChord(reason) => write!(f, "the push-to-talk chord is invalid: {reason}"),
            Self::Storage(reason) => {
                write!(f, "push-to-talk settings could not be saved: {reason}")
            }
            Self::Hotkey(error) => {
                write!(
                    f,
                    "the push-to-talk chord could not be registered: {error:?}"
                )
            }
        }
    }
}

impl std::error::Error for PttError {}

struct Reserved {
    name: &'static str,
    chord: Chord,
}

fn reserved() -> [Reserved; 12] {
    let chord = |ctrl, alt, shift, meta, code: &str| Chord {
        ctrl,
        alt,
        shift,
        meta,
        code: code.into(),
    };
    [
        Reserved {
            name: "summon",
            chord: chord(true, false, true, false, "Space"),
        },
        Reserved {
            name: "summon",
            chord: chord(false, false, true, true, "Space"),
        },
        Reserved {
            name: "move",
            chord: chord(true, true, true, false, "KeyM"),
        },
        Reserved {
            name: "move",
            chord: chord(false, true, true, true, "KeyM"),
        },
        Reserved {
            name: "Find",
            chord: chord(true, false, false, false, "KeyK"),
        },
        Reserved {
            name: "Find",
            chord: chord(false, false, false, true, "KeyK"),
        },
        Reserved {
            name: "search chats",
            chord: chord(true, false, true, false, "KeyC"),
        },
        Reserved {
            name: "search chats",
            chord: chord(false, false, true, true, "KeyC"),
        },
        Reserved {
            name: "search projects",
            chord: chord(true, false, true, false, "KeyP"),
        },
        Reserved {
            name: "search projects",
            chord: chord(false, false, true, true, "KeyP"),
        },
        Reserved {
            name: "search bots",
            chord: chord(true, false, true, false, "KeyB"),
        },
        Reserved {
            name: "search bots",
            chord: chord(false, false, true, true, "KeyB"),
        },
    ]
}

/// Which Orbiter shortcut this chord would steal, if any.
///
/// These are the same exact chords the in-window handlers match: Find is Ctrl/Cmd+K with no
/// Shift or Alt, and the search scopes are Ctrl/Cmd+Shift+C/P/B with no Alt. Extra modifiers
/// are a different chord, and the handlers ignore them.
pub fn reserved_clash(chord: &Chord) -> Option<&'static str> {
    reserved()
        .into_iter()
        .find(|r| r.chord == *chord)
        .map(|r| r.name)
}

pub fn parse_chord(raw: &str) -> Result<Chord, PttError> {
    let tokens: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err(PttError::InvalidChord("the chord is empty".into()));
    }
    let mut chord = Chord {
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
        code: String::new(),
    };
    for (i, token) in tokens.iter().enumerate() {
        let last = i + 1 == tokens.len();
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "ctrlkey" => chord.ctrl = true,
            "alt" | "option" | "altkey" => chord.alt = true,
            "shift" | "shiftkey" => chord.shift = true,
            "meta" | "cmd" | "command" | "win" | "super" | "windows" | "metakey" => {
                chord.meta = true
            }
            _ if last => chord.code = normalize_code(token)?,
            other => {
                return Err(PttError::InvalidChord(format!(
                    "{other} is not a modifier and is not the last key"
                )))
            }
        }
    }
    validate_chord(&chord)?;
    Ok(chord)
}

fn normalize_code(token: &str) -> Result<String, PttError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(PttError::InvalidChord("the chord has no key".into()));
    }
    if trimmed.len() == 1 {
        let c = trimmed.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Ok(format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Ok(format!("Digit{c}"));
        }
    }
    if trimmed.len() >= 4 && trimmed.as_bytes()[..3].eq_ignore_ascii_case(b"key") {
        let letter = trimmed.chars().nth(3).unwrap_or(' ');
        if trimmed.chars().count() == 4 && letter.is_ascii_alphabetic() {
            return canonical_code(&format!("Key{}", letter.to_ascii_uppercase()));
        }
    }
    canonical_code(trimmed)
}

/// KeyboardEvent.code names the shortcut plugin can register. Unknown spellings, including
/// localized key names, are refused here so a typo is never written to SQLite.
fn canonical_code(token: &str) -> Result<String, PttError> {
    KNOWN_CODES
        .iter()
        .find(|code| code.eq_ignore_ascii_case(token))
        .map(|code| (*code).to_string())
        .ok_or_else(|| {
            PttError::InvalidChord(format!("{token} is not a key this shortcut can use"))
        })
}

const KNOWN_CODES: &[&str] = &[
    "Backquote",
    "Backslash",
    "BracketLeft",
    "BracketRight",
    "Comma",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "Equal",
    "IntlBackslash",
    "IntlRo",
    "IntlYen",
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "Minus",
    "Period",
    "Quote",
    "Semicolon",
    "Slash",
    "Backspace",
    "CapsLock",
    "ContextMenu",
    "Enter",
    "Space",
    "Tab",
    "Convert",
    "KanaMode",
    "NonConvert",
    "Delete",
    "End",
    "Help",
    "Home",
    "Insert",
    "PageDown",
    "PageUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "NumLock",
    "Numpad0",
    "Numpad1",
    "Numpad2",
    "Numpad3",
    "Numpad4",
    "Numpad5",
    "Numpad6",
    "Numpad7",
    "Numpad8",
    "Numpad9",
    "NumpadAdd",
    "NumpadDecimal",
    "NumpadDivide",
    "NumpadEnter",
    "NumpadEqual",
    "NumpadMultiply",
    "NumpadSubtract",
    "Escape",
    "PrintScreen",
    "ScrollLock",
    "Pause",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
];

pub fn validate_chord(chord: &Chord) -> Result<(), PttError> {
    if chord.code.is_empty() {
        return Err(PttError::InvalidChord("the chord has no key".into()));
    }
    let mut chord = chord.clone();
    chord.code = canonical_code(&chord.code)?;
    if chord.code == "Escape" {
        return Err(PttError::InvalidChord(
            "Escape cannot be a global shortcut; it would be taken from every other application"
                .into(),
        ));
    }
    if !(chord.ctrl || chord.alt || chord.shift || chord.meta) {
        return Err(PttError::InvalidChord(
            "a global chord needs at least one modifier, or it would steal ordinary typing".into(),
        ));
    }
    if let Some(with) = reserved_clash(&chord) {
        return Err(PttError::Conflict {
            with,
            chord: chord.label(),
        });
    }
    Ok(())
}

pub fn validate(settings: &PushToTalkSettings) -> Result<(), PttError> {
    validate_chord(&settings.chord)
}

pub fn load(conn: &Connection) -> Result<PushToTalkSettings, PttError> {
    crate::store::migrate(conn).map_err(PttError::Storage)?;
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [SETTINGS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| PttError::Storage(e.to_string()))?;
    let Some(raw) = raw else {
        return Ok(PushToTalkSettings::default());
    };
    let mut settings: PushToTalkSettings = serde_json::from_str(&raw).map_err(|e| {
        PttError::Storage(format!(
            "the saved push-to-talk settings are not readable: {e}"
        ))
    })?;
    settings.chord.code = canonical_code(&settings.chord.code)?;
    validate(&settings)?;
    Ok(settings)
}

pub fn save(conn: &Connection, settings: &PushToTalkSettings) -> Result<(), PttError> {
    validate(settings)?;
    crate::store::migrate(conn).map_err(PttError::Storage)?;
    let json = serde_json::to_string(settings).map_err(|e| PttError::Storage(e.to_string()))?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![SETTINGS_KEY, json],
    )
    .map_err(|e| PttError::Storage(e.to_string()))?;
    Ok(())
}

/// Apply `next` without dropping a working binding.
///
/// The previous chord stays registered until the replacement registers and the settings write
/// succeeds. A refused registration leaves SQLite and the live binding alone. A failed write
/// unregisters the replacement and keeps the previous binding. A mode-only change, with the
/// same chord and the same enabled state, does not touch the registration.
pub fn commit(
    hotkey: Option<&mut dyn Hotkey>,
    live: &mut LiveBinding,
    current: &PushToTalkSettings,
    next: &PushToTalkSettings,
    events: Sink<HotkeyEvent>,
    persist: impl FnOnce(&PushToTalkSettings) -> Result<(), PttError>,
) -> Result<(), PttError> {
    validate(next)?;
    let same_registration = current.enabled == next.enabled && current.chord == next.chord;
    if same_registration {
        persist(next)?;
        return Ok(());
    }
    let Some(hotkey) = hotkey else {
        persist(next)?;
        live.id = None;
        live.chord = None;
        return Ok(());
    };
    if !next.enabled {
        persist(next)?;
        if let Some(id) = live.id.take() {
            hotkey.unregister(id);
        }
        live.chord = None;
        return Ok(());
    }
    let new_id = hotkey
        .register(&next.chord, events)
        .map_err(PttError::Hotkey)?;
    if let Err(error) = persist(next) {
        hotkey.unregister(new_id);
        return Err(error);
    }
    if let Some(old) = live.id.replace(new_id) {
        hotkey.unregister(old);
    }
    live.chord = Some(next.chord.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::sync::Arc;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::migrate(&conn).unwrap();
        conn
    }

    fn chord(ctrl: bool, alt: bool, shift: bool, meta: bool, code: &str) -> Chord {
        Chord {
            ctrl,
            alt,
            shift,
            meta,
            code: code.into(),
        }
    }

    #[test]
    fn a_long_hold_sends_on_release() {
        let mut g = Gesture::new(TalkMode::Hold);
        assert_eq!(g.on_edge(Edge::Pressed, 0), GestureStep::Start);
        assert_eq!(g.on_edge(Edge::Pressed, 40), GestureStep::Ignore);
        assert!(!g.locked());
        assert_eq!(g.on_edge(Edge::Released, TAP_LOCK_MS), GestureStep::Send);
        assert!(!g.locked());
    }

    #[test]
    fn a_short_tap_locks_and_the_next_tap_sends() {
        let mut g = Gesture::new(TalkMode::Hold);
        assert_eq!(g.on_edge(Edge::Pressed, 1_000), GestureStep::Start);
        assert_eq!(
            g.on_edge(Edge::Released, 1_000 + TAP_LOCK_MS - 1),
            GestureStep::Lock
        );
        assert!(g.locked());
        assert_eq!(g.on_edge(Edge::Pressed, 3_000), GestureStep::Send);
        assert_eq!(g.on_edge(Edge::Released, 3_050), GestureStep::Ignore);
        assert!(!g.locked());
        assert_eq!(g.on_edge(Edge::Pressed, 4_000), GestureStep::Start);
    }

    #[test]
    fn enter_sends_a_locked_capture_once() {
        let mut g = Gesture::new(TalkMode::Hold);
        g.on_edge(Edge::Pressed, 0);
        g.on_edge(Edge::Released, 100);
        assert_eq!(g.send(), GestureStep::Send);
        assert_eq!(g.send(), GestureStep::Ignore);
        assert_eq!(g.on_edge(Edge::Released, 200), GestureStep::Ignore);
    }

    #[test]
    fn toggle_is_press_to_start_and_press_to_send() {
        let mut g = Gesture::new(TalkMode::Toggle);
        assert_eq!(g.on_edge(Edge::Pressed, 0), GestureStep::Start);
        assert!(g.locked());
        assert_eq!(g.on_edge(Edge::Released, 900), GestureStep::Ignore);
        assert_eq!(g.on_edge(Edge::Pressed, 2_000), GestureStep::Send);
        assert_eq!(g.on_edge(Edge::Released, 2_100), GestureStep::Ignore);
    }

    #[test]
    fn a_reset_forgets_a_lock_left_by_a_stop_elsewhere() {
        let mut g = Gesture::new(TalkMode::Hold);
        g.on_edge(Edge::Pressed, 0);
        g.on_edge(Edge::Released, 50);
        g.reset();
        assert!(!g.locked());
        assert_eq!(g.on_edge(Edge::Pressed, 500), GestureStep::Start);
    }

    #[test]
    fn the_hint_reads_the_saved_chord_and_the_effective_mode() {
        let saved = PushToTalkSettings::default().chord;
        assert_eq!(
            talk_hint(&saved, TalkMode::Hold),
            "Hold Ctrl Alt Space to talk · tap to lock"
        );
        assert_eq!(
            talk_hint(&saved, TalkMode::Toggle),
            "Press Ctrl Alt Space to talk · press again to send"
        );
        // Hold with no key-up is Toggle for the person holding the key.
        assert_eq!(
            talk_hint(&saved, TalkMode::Hold.effective(false)),
            "Press Ctrl Alt Space to talk · press again to send"
        );
        assert_eq!(
            talk_hint(&chord(true, false, true, false, "KeyV"), TalkMode::Hold),
            "Hold Ctrl Shift V to talk · tap to lock"
        );
    }

    #[test]
    fn default_settings_do_not_clash_with_summon() {
        let settings = PushToTalkSettings::default();
        validate(&settings).unwrap();
        assert_ne!(settings.chord, chord(true, false, true, false, "Space"));
        assert_eq!(settings.mode, TalkMode::Hold);
    }

    #[test]
    fn hold_falls_back_to_toggle_when_release_is_unsupported() {
        assert_eq!(TalkMode::Hold.effective(true), TalkMode::Hold);
        assert_eq!(TalkMode::Hold.effective(false), TalkMode::Toggle);
        assert_eq!(TalkMode::Toggle.effective(true), TalkMode::Toggle);
        assert_eq!(TalkMode::Toggle.effective(false), TalkMode::Toggle);
    }

    #[test]
    fn the_summon_chord_is_refused_by_name() {
        let err = validate_chord(&chord(true, false, true, false, "Space")).unwrap_err();
        assert_eq!(
            err,
            PttError::Conflict {
                with: "summon",
                chord: "Ctrl + Shift + Space".into(),
            }
        );
        assert!(err.to_string().contains("summon"));
        let mac = validate_chord(&chord(false, false, true, true, "Space")).unwrap_err();
        assert!(matches!(mac, PttError::Conflict { with: "summon", .. }));
    }

    #[test]
    fn the_move_and_search_chords_are_refused_by_name() {
        assert!(matches!(
            validate_chord(&chord(true, true, true, false, "KeyM")),
            Err(PttError::Conflict { with: "move", .. })
        ));
        assert!(matches!(
            validate_chord(&chord(true, false, false, false, "KeyK")),
            Err(PttError::Conflict { with: "Find", .. })
        ));
        assert!(matches!(
            validate_chord(&chord(true, false, true, false, "KeyC")),
            Err(PttError::Conflict {
                with: "search chats",
                ..
            })
        ));
    }

    #[test]
    fn escape_and_a_bare_key_are_refused() {
        assert!(matches!(
            validate_chord(&chord(true, false, false, false, "Escape")),
            Err(PttError::InvalidChord(_))
        ));
        assert!(matches!(
            validate_chord(&chord(false, false, false, false, "KeyV")),
            Err(PttError::InvalidChord(_))
        ));
    }

    #[test]
    fn parse_accepts_common_spellings_and_rejects_summon() {
        let parsed = parse_chord("Ctrl + Alt + Space").unwrap();
        assert_eq!(parsed, PushToTalkSettings::default().chord);
        assert_eq!(parse_chord("control+alt+space").unwrap(), parsed);
        assert_eq!(
            parse_chord("Ctrl+Shift+V").unwrap(),
            chord(true, false, true, false, "KeyV")
        );
        let clash = parse_chord("Ctrl+Shift+Space").unwrap_err();
        assert!(matches!(clash, PttError::Conflict { with: "summon", .. }));
    }

    #[test]
    fn settings_round_trip_chord_and_mode() {
        let conn = db();
        assert_eq!(load(&conn).unwrap(), PushToTalkSettings::default());

        assert!(!PushToTalkSettings::default().enabled);

        let hold = PushToTalkSettings {
            enabled: true,
            chord: chord(true, false, true, false, "KeyV"),
            mode: TalkMode::Hold,
        };
        save(&conn, &hold).unwrap();
        assert_eq!(load(&conn).unwrap(), hold);

        let toggle = PushToTalkSettings {
            enabled: true,
            chord: chord(true, true, false, false, "Space"),
            mode: TalkMode::Toggle,
        };
        save(&conn, &toggle).unwrap();
        assert_eq!(load(&conn).unwrap(), toggle);
    }

    #[test]
    fn save_refuses_a_clashing_chord_and_leaves_the_previous_settings() {
        let conn = db();
        let kept = PushToTalkSettings::default();
        save(&conn, &kept).unwrap();
        let clash = PushToTalkSettings {
            enabled: true,
            chord: chord(true, false, true, false, "Space"),
            mode: TalkMode::Hold,
        };
        let err = save(&conn, &clash).unwrap_err();
        assert!(matches!(err, PttError::Conflict { with: "summon", .. }));
        assert_eq!(load(&conn).unwrap(), kept);
    }

    #[test]
    fn a_window_save_does_not_drop_push_to_talk_settings() {
        let conn = db();
        let stored = PushToTalkSettings {
            enabled: false,
            chord: chord(true, true, false, false, "KeyV"),
            mode: TalkMode::Toggle,
        };
        save(&conn, &stored).unwrap();
        crate::store::save_window(
            &conn,
            &serde_json::json!({ "items": [], "settings": { "robot": true } }),
            &[],
        )
        .unwrap();
        assert_eq!(load(&conn).unwrap(), stored);
    }

    #[test]
    fn a_saved_row_without_enabled_loads_as_opted_out() {
        let conn = db();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                SETTINGS_KEY,
                r#"{"chord":{"ctrl":true,"alt":true,"shift":false,"meta":false,"code":"Space"},"mode":"hold"}"#
            ],
        )
        .unwrap();
        let loaded = load(&conn).unwrap();
        assert!(!loaded.enabled);
        assert_eq!(loaded.mode, TalkMode::Hold);
    }

    #[test]
    fn extra_modifiers_are_not_the_find_or_search_chords() {
        assert_eq!(
            reserved_clash(&chord(true, false, false, false, "KeyK")),
            Some("Find")
        );
        assert_eq!(
            reserved_clash(&chord(true, false, true, false, "KeyK")),
            None
        );
        assert_eq!(
            reserved_clash(&chord(true, true, false, false, "KeyK")),
            None
        );
        assert_eq!(
            reserved_clash(&chord(true, false, true, false, "KeyC")),
            Some("search chats")
        );
        parse_chord("Ctrl+Shift+K").unwrap();
    }

    #[test]
    fn unknown_and_localized_key_names_are_refused_without_panicking() {
        assert!(matches!(
            parse_chord("Ctrl + Spcae"),
            Err(PttError::InvalidChord(_))
        ));
        assert!(matches!(
            parse_chord("Ctrl + Flèche gauche"),
            Err(PttError::InvalidChord(_))
        ));
        assert_eq!(parse_chord("Ctrl + Alt + Space").unwrap().code, "Space");
        assert_eq!(parse_chord("ctrl+v").unwrap().code, "KeyV");
        let conn = db();
        let bad = PushToTalkSettings {
            enabled: true,
            chord: chord(true, false, false, false, "Spcae"),
            mode: TalkMode::Hold,
        };
        assert!(matches!(save(&conn, &bad), Err(PttError::InvalidChord(_))));
        assert_eq!(load(&conn).unwrap(), PushToTalkSettings::default());
    }

    fn sink() -> Sink<HotkeyEvent> {
        Arc::new(|_| {})
    }

    fn settings(enabled: bool, code: &str, mode: TalkMode) -> PushToTalkSettings {
        PushToTalkSettings {
            enabled,
            chord: chord(true, true, false, false, code),
            mode,
        }
    }

    #[test]
    fn a_rejected_replacement_keeps_the_saved_chord_and_the_live_binding() {
        let conn = db();
        let mut hotkey = crate::os::fake::FakeHotkey::new(true);
        let current = settings(true, "Space", TalkMode::Hold);
        save(&conn, &current).unwrap();
        let mut live = LiveBinding::default();
        commit(
            Some(&mut hotkey),
            &mut live,
            &PushToTalkSettings::default(),
            &current,
            sink(),
            |s| save(&conn, s),
        )
        .unwrap();
        let kept_id = live.id;
        // Another registration already owns the replacement chord.
        hotkey
            .register(&chord(true, true, false, false, "KeyV"), sink())
            .unwrap();
        let next = settings(true, "KeyV", TalkMode::Hold);
        let err = commit(Some(&mut hotkey), &mut live, &current, &next, sink(), |s| {
            save(&conn, s)
        })
        .unwrap_err();
        assert!(matches!(err, PttError::Hotkey(HotkeyError::Conflict)));
        assert_eq!(load(&conn).unwrap(), current);
        assert_eq!(live.id, kept_id);
        assert_eq!(live.chord.as_ref(), Some(&current.chord));
        assert!(hotkey.registered_chords().contains(&current.chord));
    }

    #[test]
    fn a_failed_save_rolls_the_replacement_binding_back() {
        let conn = db();
        let mut hotkey = crate::os::fake::FakeHotkey::new(true);
        let current = settings(true, "Space", TalkMode::Hold);
        save(&conn, &current).unwrap();
        let mut live = LiveBinding::default();
        commit(
            Some(&mut hotkey),
            &mut live,
            &PushToTalkSettings::default(),
            &current,
            sink(),
            |s| save(&conn, s),
        )
        .unwrap();
        let next = settings(true, "KeyV", TalkMode::Hold);
        let err = commit(
            Some(&mut hotkey),
            &mut live,
            &current,
            &next,
            sink(),
            |_| Err(PttError::Storage("disk full".into())),
        )
        .unwrap_err();
        assert!(matches!(err, PttError::Storage(_)));
        assert_eq!(load(&conn).unwrap(), current);
        assert_eq!(live.chord.as_ref(), Some(&current.chord));
        assert!(hotkey.registered_chords().contains(&current.chord));
        assert!(!hotkey
            .registered_chords()
            .contains(&chord(true, true, false, false, "KeyV")));
    }

    #[test]
    fn a_mode_only_change_does_not_register_again() {
        let conn = db();
        let mut hotkey = crate::os::fake::FakeHotkey::new(true);
        let current = settings(true, "Space", TalkMode::Hold);
        let mut live = LiveBinding::default();
        commit(
            Some(&mut hotkey),
            &mut live,
            &PushToTalkSettings::default(),
            &current,
            sink(),
            |s| save(&conn, s),
        )
        .unwrap();
        let id = live.id;
        let next = settings(true, "Space", TalkMode::Toggle);
        commit(Some(&mut hotkey), &mut live, &current, &next, sink(), |s| {
            save(&conn, s)
        })
        .unwrap();
        assert_eq!(live.id, id);
        assert_eq!(hotkey.registered_chords(), vec![current.chord.clone()]);
        assert_eq!(load(&conn).unwrap().mode, TalkMode::Toggle);
    }

    #[test]
    fn opt_in_registers_and_opt_out_unregisters_without_forgetting_the_chord() {
        let conn = db();
        let mut hotkey = crate::os::fake::FakeHotkey::new(true);
        let mut live = LiveBinding::default();
        let off = PushToTalkSettings::default();
        assert!(hotkey.registered_chords().is_empty());
        let on = PushToTalkSettings {
            enabled: true,
            ..off.clone()
        };
        commit(Some(&mut hotkey), &mut live, &off, &on, sink(), |s| {
            save(&conn, s)
        })
        .unwrap();
        assert_eq!(hotkey.registered_chords(), vec![on.chord.clone()]);
        commit(Some(&mut hotkey), &mut live, &on, &off, sink(), |s| {
            save(&conn, s)
        })
        .unwrap();
        assert!(hotkey.registered_chords().is_empty());
        let stored = load(&conn).unwrap();
        assert!(!stored.enabled);
        assert_eq!(stored.chord, off.chord);
        assert_eq!(stored.mode, off.mode);
    }
}
