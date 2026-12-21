//! STT model catalog and download commands (#216).
//!
//! `stt_models` only reads the pinned catalog and the local model directory.
//! Bytes move only when the user calls `stt_model_download`.

use super::models::{self, DownloadProgress, SttModelStatus};
use super::sherpa;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct SttCatalog {
    /// `sherpa-onnx` when this build linked the engine, otherwise `unlinked`.
    pub engine: &'static str,
    pub models: Vec<SttModelStatus>,
}

fn jobs() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static JOBS: std::sync::LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    &JOBS
}

pub(crate) fn models_root(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Orbiter could not find its app data directory: {e}"))?;
    Ok(data.join("models").join("stt"))
}

fn begin_download(id: &str) -> Result<Arc<AtomicBool>, String> {
    let mut jobs = jobs().lock().unwrap_or_else(|poison| poison.into_inner());
    if jobs.contains_key(id) {
        return Err(format!("download of {id} is already running"));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    jobs.insert(id.to_string(), cancel.clone());
    Ok(cancel)
}

fn finish_download(id: &str, cancel: &Arc<AtomicBool>) {
    let mut jobs = jobs().lock().unwrap_or_else(|poison| poison.into_inner());
    if jobs
        .get(id)
        .is_some_and(|current| Arc::ptr_eq(current, cancel))
    {
        jobs.remove(id);
    }
}

fn signal_cancel(id: &str) -> bool {
    let jobs = jobs().lock().unwrap_or_else(|poison| poison.into_inner());
    match jobs.get(id) {
        Some(cancel) => {
            cancel.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

#[tauri::command]
pub fn stt_models(app: AppHandle) -> Result<SttCatalog, String> {
    let root = models_root(&app)?;
    Ok(SttCatalog {
        engine: if sherpa::feature_enabled() {
            "sherpa-onnx"
        } else {
            "unlinked"
        },
        models: models::list_status(&root)?,
    })
}

#[tauri::command]
pub async fn stt_model_download(app: AppHandle, id: String) -> Result<SttModelStatus, String> {
    let root = models_root(&app)?;
    let cancel = begin_download(&id)?;
    let cancel_for_finish = cancel.clone();
    let emit_app = app.clone();
    let task_id = id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        models::download_model(&root, &task_id, &cancel, |progress: DownloadProgress| {
            let _ = emit_app.emit(models::PROGRESS_EVENT, &progress);
        })
    })
    .await
    .map_err(|e| format!("download of {id} stopped: {e}"));
    finish_download(&id, &cancel_for_finish);
    let status = result??;
    crate::voice_host::refresh_from_store(&app);
    Ok(status)
}

#[tauri::command]
pub fn stt_model_cancel(id: String) -> Result<(), String> {
    if signal_cancel(&id) {
        Ok(())
    } else {
        Err(format!("no download of {id} is running"))
    }
}

#[tauri::command]
pub async fn stt_model_remove(app: AppHandle, id: String) -> Result<SttModelStatus, String> {
    let root = models_root(&app)?;
    signal_cancel(&id);
    let task_id = id.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || models::remove_model(&root, &task_id))
            .await
            .map_err(|e| format!("remove of {id} stopped: {e}"))?;
    let status = result?;
    crate::voice_host::refresh_from_store(&app);
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_without_a_download_says_so() {
        let err = signal_cancel("moonshine-tiny-en");
        assert!(!err);
    }

    #[test]
    fn finishing_one_download_does_not_clear_a_newer_registration() {
        let id = format!("moonshine-tiny-en-{}", std::process::id());
        let first = begin_download(&id).unwrap();
        let unrelated = Arc::new(AtomicBool::new(false));
        finish_download(&id, &unrelated);
        assert!(signal_cancel(&id));
        finish_download(&id, &first);
        assert!(!signal_cancel(&id));
    }
}
