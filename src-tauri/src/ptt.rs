//! Push-to-talk chord and hold/toggle mode: validation, reserved-shortcut conflicts, and
//! persistence. The Windows adapter registers the chord; this module decides whether it may.
//!
//! Settings live under the SQLite key `pushToTalk`. The window's save writes only the keys it
//! sends, so a native write here is not dropped by the next workspace save.

use crate::os::Chord;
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushToTalkSettings {
    pub chord: Chord,
    pub mode: TalkMode,
}

impl Default for PushToTalkSettings {
    fn default() -> Self {
        Self {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PttError {
    /// The chord is already used by Orbiter. `with` is the shortcut's name, for preferences.
    Conflict {
        with: &'static str,
        chord: String,
    },
    InvalidChord(String),
    Storage(String),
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
    let mut chars = trimmed.chars();
    let first = chars.next().unwrap().to_ascii_uppercase();
    let rest: String = chars.collect();
    // KeyboardEvent.code names are Space, KeyV, Digit1, F8 — keep the stored form canonical.
    if trimmed.eq_ignore_ascii_case("space") {
        return Ok("Space".into());
    }
    if trimmed.len() >= 4 && trimmed.as_bytes()[..3].eq_ignore_ascii_case(b"key") {
        let letter = trimmed.chars().nth(3).unwrap_or(' ');
        if trimmed.len() == 4 && letter.is_ascii_alphabetic() {
            return Ok(format!("Key{}", letter.to_ascii_uppercase()));
        }
    }
    Ok(format!("{first}{rest}"))
}

pub fn validate_chord(chord: &Chord) -> Result<(), PttError> {
    if chord.code.is_empty() {
        return Err(PttError::InvalidChord("the chord has no key".into()));
    }
    if chord.code.eq_ignore_ascii_case("Escape") {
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
    if let Some(with) = reserved_clash(chord) {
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
    let settings: PushToTalkSettings = serde_json::from_str(&raw).map_err(|e| {
        PttError::Storage(format!(
            "the saved push-to-talk settings are not readable: {e}"
        ))
    })?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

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

        let hold = PushToTalkSettings {
            chord: chord(true, false, true, false, "KeyV"),
            mode: TalkMode::Hold,
        };
        save(&conn, &hold).unwrap();
        assert_eq!(load(&conn).unwrap(), hold);

        let toggle = PushToTalkSettings {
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
}
