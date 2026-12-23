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
    let update = match updater.check().await {
        Ok(update) => update,
        Err(error) => {
            let message = error.to_string();
            if missing_dev_platform(&channel, &message) {
                return Ok(None);
            }
            return Err(message);
        }
    };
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

/// Tauri 2.14.1 reports a missing download target when latest.json has no key for
/// this machine. On the Dev channel that is an unpublished Mac build, not a broken feed.
pub fn missing_dev_platform(channel: &str, error: &str) -> bool {
    if channel != "dev" {
        return false;
    }
    error.contains("was not found in the response `platforms` object")
        || error.contains("were found in the response `platforms` object")
}

#[cfg(test)]
mod tests {
    use super::missing_dev_platform;

    #[test]
    fn a_partial_dev_feed_is_no_mac_build_and_a_malformed_feed_is_not() {
        let missing =
            "the platform `darwin-aarch64` was not found in the response `platforms` object";
        let fallback = "None of the fallback platforms `[\"darwin-aarch64\", \"darwin-aarch64-app\"]` were found in the response `platforms` object";
        assert!(missing_dev_platform("dev", missing));
        assert!(missing_dev_platform("dev", fallback));
        assert!(!missing_dev_platform("stable", missing));
        assert!(!missing_dev_platform(
            "dev",
            "missing field `platforms` at line 1 column 42"
        ));
        assert!(!missing_dev_platform(
            "dev",
            "error decoding response body for url (https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json)"
        ));
        assert!(!missing_dev_platform(
            "dev",
            "The signature verification failed"
        ));
    }
}
