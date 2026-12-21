//! Voice, model-picker and disclosure commands. L0 registers the names and returns
//! `unsupported` so later lanes can fill each command without renaming the IPC.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub code: &'static str,
    pub message: &'static str,
}

pub fn unsupported() -> Unsupported {
    Unsupported {
        code: "unsupported",
        message: "Not available in this build yet.",
    }
}

#[tauri::command]
pub fn voice_settings_get() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn voice_settings_save() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn voice_consent_set() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn model_list() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn model_test() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn disclosure_lines() -> Unsupported {
    unsupported()
}
