//! Windows `Hotkey` on `tauri-plugin-global-shortcut`. Written fresh for #215.
//!
//! The plugin registers with `RegisterHotKey` (key-down, no auto-repeat) and, on Windows, polls
//! the key until it comes up, so this adapter reports release. Mapping and conflict checks compile
//! on every target; registration talks to the plugin and is only constructed on Windows.

use super::super::{Chord, Edge, EdgeGate, Hotkey, HotkeyError, HotkeyEvent, HotkeyId, Sink};
use crate::ptt::{self, PttError};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn shortcut_from_chord(chord: &Chord) -> Result<Shortcut, HotkeyError> {
    ptt::validate_chord(chord).map_err(hotkey_error)?;
    let code = Code::from_str(&chord.code).map_err(|_| {
        HotkeyError::Invalid(format!(
            "{} is not a key this shortcut API can register",
            chord.code
        ))
    })?;
    let mut mods = Modifiers::empty();
    if chord.ctrl {
        mods |= Modifiers::CONTROL;
    }
    if chord.alt {
        mods |= Modifiers::ALT;
    }
    if chord.shift {
        mods |= Modifiers::SHIFT;
    }
    if chord.meta {
        mods |= Modifiers::SUPER;
    }
    Ok(Shortcut::new((!mods.is_empty()).then_some(mods), code))
}

fn hotkey_error(error: PttError) -> HotkeyError {
    match error {
        PttError::Conflict { with, .. } => HotkeyError::Reserved { with },
        PttError::InvalidChord(reason) => HotkeyError::Invalid(reason),
        PttError::Storage(reason) => HotkeyError::Backend(reason),
        PttError::Hotkey(error) => error,
    }
}

fn plugin_error(error: tauri_plugin_global_shortcut::Error) -> HotkeyError {
    let text = error.to_string();
    let lower = text.to_ascii_lowercase();
    if lower.contains("already registered") || lower.contains("alreadyregistered") {
        HotkeyError::Conflict
    } else {
        HotkeyError::Backend(text)
    }
}

struct Slot {
    chord: Chord,
    shortcut: Shortcut,
}

/// Registers chords through the Tauri plugin already used for summon and move.
pub struct PluginHotkey {
    app: tauri::AppHandle,
    next_id: u32,
    slots: HashMap<HotkeyId, Slot>,
}

impl PluginHotkey {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self {
            app,
            next_id: 1,
            slots: HashMap::new(),
        }
    }
}

impl Hotkey for PluginHotkey {
    fn supports_release(&self) -> bool {
        // global-hotkey 0.8.0 on Windows polls GetAsyncKeyState after WM_HOTKEY and emits Released.
        true
    }

    fn register(
        &mut self,
        chord: &Chord,
        events: Sink<HotkeyEvent>,
    ) -> Result<HotkeyId, HotkeyError> {
        let shortcut = shortcut_from_chord(chord)?;
        if self.slots.values().any(|slot| slot.chord == *chord) {
            return Err(HotkeyError::Conflict);
        }
        if self.app.global_shortcut().is_registered(shortcut) {
            return Err(HotkeyError::Conflict);
        }
        let id = HotkeyId(self.next_id);
        self.next_id += 1;
        let gate = Arc::new(Mutex::new(EdgeGate::default()));
        self.app
            .global_shortcut()
            .on_shortcut(shortcut, move |_app, _shortcut, event| {
                let edge = if event.state == ShortcutState::Pressed {
                    Edge::Pressed
                } else {
                    Edge::Released
                };
                let accepted = gate.lock().unwrap_or_else(|e| e.into_inner()).accept(edge);
                if let Some(edge) = accepted {
                    events(HotkeyEvent { id, edge });
                }
            })
            .map_err(plugin_error)?;
        self.slots.insert(
            id,
            Slot {
                chord: chord.clone(),
                shortcut,
            },
        );
        Ok(id)
    }

    fn unregister(&mut self, id: HotkeyId) {
        if let Some(slot) = self.slots.remove(&id) {
            let _ = self.app.global_shortcut().unregister(slot.shortcut);
        }
    }
}

/// The Windows adapter, or `None` on any other OS so this module still compiles everywhere.
pub fn plugin_hotkey(app: &tauri::AppHandle) -> Option<Box<dyn Hotkey>> {
    cfg!(target_os = "windows").then(|| Box::new(PluginHotkey::new(app.clone())) as Box<dyn Hotkey>)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(ctrl: bool, alt: bool, shift: bool, code: &str) -> Chord {
        Chord {
            ctrl,
            alt,
            shift,
            meta: false,
            code: code.into(),
        }
    }

    #[test]
    fn a_valid_chord_maps_to_the_plugin_shortcut() {
        let shortcut = shortcut_from_chord(&chord(true, true, false, "Space")).unwrap();
        assert_eq!(shortcut.key, Code::Space);
        assert!(shortcut.mods.contains(Modifiers::CONTROL));
        assert!(shortcut.mods.contains(Modifiers::ALT));
        assert!(!shortcut.mods.contains(Modifiers::SHIFT));
    }

    #[test]
    fn the_summon_chord_is_refused_before_the_plugin_sees_it() {
        assert_eq!(
            shortcut_from_chord(&chord(true, false, true, "Space")),
            Err(HotkeyError::Reserved { with: "summon" })
        );
    }

    #[test]
    fn an_unknown_key_is_invalid() {
        assert!(matches!(
            shortcut_from_chord(&chord(true, false, false, "NotAKey")),
            Err(HotkeyError::Invalid(_))
        ));
    }
}
