//! STT model catalog and download commands. L0 returns `unsupported`.

use crate::model_commands::{unsupported, Unsupported};

#[tauri::command]
pub fn stt_models() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn stt_model_download() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn stt_model_cancel() -> Unsupported {
    unsupported()
}

#[tauri::command]
pub fn stt_model_remove() -> Unsupported {
    unsupported()
}
