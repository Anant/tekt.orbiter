//! Channel-aware update check. The JS plugin's `check()` only reads the endpoints in
//! tauri.conf.json, which stay on the stable feed. A Dev choice has to name the other
//! address here, then hand the plugin's Update resource back so `downloadAndInstall`
//! still installs in place.

use crate::update_manifest::{endpoint_for_channel, DEFAULT_TIMEOUT_MS};
use serde::Serialize;
use std::time::Duration;
use tauri::{Manager, Runtime, Webview};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelUpdate {
    rid: tauri::ResourceId,
    current_version: String,
    version: String,
    date: Option<String>,
    body: Option<String>,
    raw_json: serde_json::Value,
}

#[tauri::command]
pub async fn check_channel_update<R: Runtime>(
    webview: Webview<R>,
    channel: String,
    timeout_ms: Option<u64>,
) -> Result<Option<ChannelUpdate>, String> {
    let endpoint = endpoint_for_channel(&channel)?;
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
    let updater = webview
        .updater_builder()
        .endpoints(vec![endpoint
            .parse()
            .map_err(|error| format!("{error}"))?])
        .map_err(|error| error.to_string())?
        .timeout(timeout)
        .build()
        .map_err(|error| error.to_string())?;
    let update = updater.check().await.map_err(|error| error.to_string())?;
    let Some(update) = update else {
        return Ok(None);
    };
    Ok(Some(ChannelUpdate {
        current_version: update.current_version.clone(),
        version: update.version.clone(),
        date: None,
        body: update.body.clone(),
        raw_json: update.raw_json.clone(),
        rid: webview.resources_table().add(update),
    }))
}
