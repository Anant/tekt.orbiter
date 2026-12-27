use serde::Serialize;
use std::time::Duration;

pub const UPDATE_ENDPOINT: &str =
    "https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json";
pub const DEV_UPDATE_ENDPOINT: &str =
    "https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json";
pub const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const MIN_TIMEOUT_MS: u64 = 100;
const MAX_TIMEOUT_MS: u64 = 60_000;

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ManifestResponse {
    pub status: u16,
    pub url: String,
    pub body: String,
}

fn format_reqwest_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        format!("operation timed out: {error}")
    } else {
        error.to_string()
    }
}

pub fn allowed_feed(url: &str) -> bool {
    url == UPDATE_ENDPOINT || url == DEV_UPDATE_ENDPOINT
}

pub fn endpoint_for_channel(channel: &str) -> Result<&'static str, String> {
    match channel {
        "dev" => Ok(DEV_UPDATE_ENDPOINT),
        "stable" | "" => Ok(UPDATE_ENDPOINT),
        other => Err(format!("Unknown update channel: {other}")),
    }
}

/// Fetches latest.json outside the webview so GitHub's 302 to release-assets.githubusercontent.com
/// is not blocked by CORS.
pub async fn fetch_from(url: &str, timeout_ms: u64) -> Result<ManifestResponse, String> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let clamped = timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(clamped))
        .user_agent(format!("Orbiter/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(format_reqwest_error)?;
    let response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-store")
        .send()
        .await
        .map_err(format_reqwest_error)?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return Ok(ManifestResponse {
            status,
            url: url.to_string(),
            body: String::new(),
        });
    }
    let body = response.text().await.map_err(format_reqwest_error)?;
    Ok(ManifestResponse {
        status,
        url: url.to_string(),
        body,
    })
}

#[tauri::command]
pub async fn fetch_update_manifest(
    timeout_ms: Option<u64>,
    url: Option<String>,
) -> Result<ManifestResponse, String> {
    let feed = url.as_deref().unwrap_or(UPDATE_ENDPOINT);
    if !allowed_feed(feed) {
        return Err(format!(
            "The update feed must be {UPDATE_ENDPOINT} or {DEV_UPDATE_ENDPOINT}, not {feed}."
        ));
    }
    fetch_from(feed, timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn follows_redirect_and_returns_manifest_body() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let final_url = format!("http://{addr}/asset/latest.json");
        let redirect_target = final_url.clone();
        let handle = thread::spawn(move || {
            for _ in 0..2 {
                let req = server.recv().unwrap();
                if req.url() == "/latest.json" {
                    let header =
                        tiny_http::Header::from_bytes("Location", redirect_target.as_bytes())
                            .unwrap();
                    let resp = tiny_http::Response::empty(302).with_header(header);
                    let _ = req.respond(resp);
                } else {
                    let resp = tiny_http::Response::from_string(
                        r#"{"version":"0.3.0-alpha.7","extensionVersion":"0.3.6"}"#,
                    );
                    let _ = req.respond(resp);
                }
            }
        });

        let url = format!("http://{addr}/latest.json");
        let reply = tauri::async_runtime::block_on(fetch_from(&url, 5_000)).unwrap();
        handle.join().unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.url, url);
        assert!(reply.body.contains("0.3.0-alpha.7"));
        assert!(reply.body.contains("0.3.6"));
    }

    #[test]
    fn returns_non_2xx_status_without_error() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let handle = thread::spawn(move || {
            let req = server.recv().unwrap();
            let _ =
                req.respond(tiny_http::Response::from_string("unavailable").with_status_code(503));
        });

        let url = format!("http://{addr}/latest.json");
        let reply = tauri::async_runtime::block_on(fetch_from(&url, 5_000)).unwrap();
        handle.join().unwrap();
        assert_eq!(reply.status, 503);
        assert_eq!(reply.url, url);
        assert!(reply.body.is_empty());
    }

    #[test]
    fn reports_timeout_when_server_hangs() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            thread::sleep(Duration::from_millis(600));
        });

        let url = format!("http://{addr}/latest.json");
        let err = tauri::async_runtime::block_on(fetch_from(&url, 150)).unwrap_err();
        let _ = handle.join();
        assert!(
            err.to_lowercase().contains("timed out"),
            "expected timeout message, got: {err}"
        );
    }

    #[test]
    fn only_the_two_standing_feeds_are_allowed() {
        assert!(allowed_feed(UPDATE_ENDPOINT));
        assert!(allowed_feed(DEV_UPDATE_ENDPOINT));
        assert!(!allowed_feed(
            "https://github.com/Anant/tekt.orbiter/releases/latest/download/latest.json"
        ));
        assert_eq!(endpoint_for_channel("stable").unwrap(), UPDATE_ENDPOINT);
        assert_eq!(endpoint_for_channel("dev").unwrap(), DEV_UPDATE_ENDPOINT);
        assert_eq!(endpoint_for_channel("").unwrap(), UPDATE_ENDPOINT);
        assert!(endpoint_for_channel("nightly").is_err());
    }

    #[test]
    fn reports_connection_error_when_port_is_closed() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let url = format!("http://{addr}/latest.json");
        let err = tauri::async_runtime::block_on(fetch_from(&url, 2_000)).unwrap_err();
        assert!(!err.is_empty());
    }
}
