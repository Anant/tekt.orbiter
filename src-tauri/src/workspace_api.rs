//! The workspace's read and write operations, once, over HTTP on loopback.
//!
//! The desktop window and the browser preview both speak this. It is a different surface from the
//! companion service: that one is write-only and will only talk to a paired extension. This one
//! answers the app itself. A page that is not on this machine gets no `Access-Control-Allow-Origin`,
//! so a website cannot read the response. Nothing here is a pairing token.

use crate::Database;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tiny_http::{Header, Method, Request, Response, Server};

pub const PORTS: &[u16] = &[41489, 41490, 41491, 41492, 41493];
const LIMIT: usize = 2_000_000;

pub struct Api {
    pub port: u16,
}

pub fn read_document(conn: &Connection) -> Result<String, String> {
    conn.query_row("SELECT json FROM workspace WHERE id = 1", [], |row| {
        row.get(0)
    })
    .optional()
    .map(|value: Option<String>| value.unwrap_or_default())
    .map_err(|e| e.to_string())
}

/// Writes the window's document without discarding rows it has not seen.
pub fn write_document(conn: &Connection, json: &str, removed: &[String]) -> Result<(), String> {
    if json.len() > LIMIT {
        return Err("Workspace exceeds the 2 MB limit. Export and archive older entries.".into());
    }
    let mut value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if !value["items"].is_array() {
        return Err("Invalid workspace data".into());
    }
    let stored: Option<String> = conn
        .query_row("SELECT json FROM workspace WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()
        .unwrap_or(None);
    let kept = unseen_items(&value, stored.as_deref(), removed);
    if !kept.is_empty() {
        let items = value["items"].as_array_mut().expect("items array");
        items.extend(kept);
    }
    let merged = value.to_string();
    if merged.len() > LIMIT {
        return Err("Workspace exceeds the 2 MB limit. Export and archive older entries.".into());
    }
    conn.execute(
        "INSERT INTO workspace (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = excluded.json",
        [merged],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Stored entries the incoming workspace does not mention and the caller did not remove.
pub fn unseen_items(incoming: &Value, stored: Option<&str>, removed: &[String]) -> Vec<Value> {
    let Some(previous) = stored
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
    else {
        return Vec::new();
    };
    let sent: std::collections::HashSet<&str> = incoming["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str())
                .collect()
        })
        .unwrap_or_default();
    previous["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item["id"].as_str().is_some_and(|id| {
                        !sent.contains(id) && !removed.iter().any(|gone| gone == id)
                    })
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Only the app itself, and a page being served from this machine, may read the response.
pub fn allowed_origin(origin: Option<&str>) -> Option<&str> {
    let origin = origin?;
    let local = origin == "tauri://localhost"
        || origin == "http://tauri.localhost"
        || origin == "https://tauri.localhost"
        || origin == "http://127.0.0.1"
        || origin == "http://localhost"
        || origin.starts_with("http://127.0.0.1:")
        || origin.starts_with("http://localhost:");
    local.then_some(origin)
}

pub fn start(app: &AppHandle) -> Result<Arc<Api>, String> {
    let (server, port) = PORTS
        .iter()
        .find_map(|port| {
            Server::http(("127.0.0.1", *port))
                .ok()
                .map(|server| (server, *port))
        })
        .ok_or("Every workspace port is already in use.")?;
    let api = Arc::new(Api { port });
    let handle = app.clone();
    std::thread::Builder::new()
        .name("orbit-workspace".into())
        .spawn(move || loop {
            match server.recv() {
                Ok(request) => respond(&handle, request),
                Err(error) => {
                    eprintln!("Workspace service stopped: {error}");
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(api)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn reply(
    status: u16,
    body: String,
    content_type: &str,
    origin: Option<&str>,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut response = Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", content_type))
        .with_header(header("Cache-Control", "no-store"));
    if let Some(origin) = origin {
        response = response
            .with_header(header("Access-Control-Allow-Origin", origin))
            .with_header(header("Vary", "Origin"));
    }
    response
}

fn respond(app: &AppHandle, mut request: Request) {
    let method = request.method().clone();
    let raw = request.url().to_string();
    let path = raw.split('?').next().unwrap_or(raw.as_str());
    let origin = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Origin"))
        .map(|header| header.value.to_string());
    let allowed = allowed_origin(origin.as_deref());
    if method == Method::Options {
        let response = Response::from_string(String::new())
            .with_status_code(204)
            .with_header(header(
                "Access-Control-Allow-Origin",
                allowed.unwrap_or("null"),
            ))
            .with_header(header("Access-Control-Allow-Methods", "GET, PUT, OPTIONS"))
            .with_header(header("Access-Control-Allow-Headers", "Content-Type"))
            .with_header(header("Vary", "Origin"));
        let _ = request.respond(response);
        return;
    }
    let response = match (&method, path) {
        (Method::Get, "/health") => reply(
            200,
            serde_json::json!({ "workspace": true }).to_string(),
            "application/json; charset=utf-8",
            allowed,
        ),
        (Method::Get, "/workspace") => match with_db(app, read_document) {
            Ok(document) => reply(
                200,
                if document.is_empty() {
                    "{\"items\":[],\"settings\":{}}".into()
                } else {
                    document
                },
                "application/json; charset=utf-8",
                allowed,
            ),
            Err(reason) => reply(
                500,
                serde_json::json!({ "error": reason }).to_string(),
                "application/json; charset=utf-8",
                allowed,
            ),
        },
        (Method::Put, "/workspace") => {
            let mut body = String::new();
            let failed = request
                .as_reader()
                .take(LIMIT as u64 + 1)
                .read_to_string(&mut body)
                .is_err()
                || body.len() > LIMIT;
            if failed {
                reply(
                    400,
                    serde_json::json!({ "error": "Could not read that workspace." }).to_string(),
                    "application/json; charset=utf-8",
                    allowed,
                )
            } else {
                match put_workspace(app, &body) {
                    Ok(()) => reply(204, String::new(), "text/plain", allowed),
                    Err(reason) => reply(
                        400,
                        serde_json::json!({ "error": reason }).to_string(),
                        "application/json; charset=utf-8",
                        allowed,
                    ),
                }
            }
        }
        _ => reply(
            404,
            serde_json::json!({ "error": "Not found." }).to_string(),
            "application/json; charset=utf-8",
            allowed,
        ),
    };
    let _ = request.respond(response);
}

fn with_db(
    app: &AppHandle,
    read: fn(&Connection) -> Result<String, String>,
) -> Result<String, String> {
    let state: State<Database> = app.state();
    let db = state.0.lock().map_err(|e| e.to_string())?;
    read(&db)
}

fn put_workspace(app: &AppHandle, body: &str) -> Result<(), String> {
    let mut value: Value =
        serde_json::from_str(body).map_err(|_| "Could not read that workspace.".to_string())?;
    let removed = value
        .get("removed")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if let Some(object) = value.as_object_mut() {
        object.remove("removed");
    }
    let state: State<Database> = app.state();
    let db = state.0.lock().map_err(|e| e.to_string())?;
    write_document(&db, &value.to_string(), &removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        conn
    }

    #[test]
    fn a_write_keeps_what_it_has_not_seen_and_a_deletion_does_not() {
        let conn = db();
        write_document(
            &conn,
            r#"{"items":[{"id":"a"},{"id":"b"},{"id":"imported"}],"settings":{}}"#,
            &[],
        )
        .unwrap();
        write_document(
            &conn,
            r#"{"items":[{"id":"a"},{"id":"b"}],"settings":{}}"#,
            &[],
        )
        .unwrap();
        let kept = read_document(&conn).unwrap();
        assert!(kept.contains("imported"));
        write_document(
            &conn,
            r#"{"items":[{"id":"a"}],"settings":{}}"#,
            &["b".to_string()],
        )
        .unwrap();
        let kept = read_document(&conn).unwrap();
        assert!(!kept.contains("\"b\""));
        assert!(kept.contains("imported"));
    }

    #[test]
    fn a_public_page_is_not_given_the_response_and_the_body_has_no_token() {
        assert_eq!(allowed_origin(Some("https://example.com")), None);
        assert_eq!(
            allowed_origin(Some("http://127.0.0.1:1420")),
            Some("http://127.0.0.1:1420")
        );
        assert_eq!(
            allowed_origin(Some("http://tauri.localhost")),
            Some("http://tauri.localhost")
        );
        assert_eq!(allowed_origin(None), None);
        let conn = db();
        write_document(&conn, r#"{"items":[],"settings":{"grok":false}}"#, &[]).unwrap();
        let document = read_document(&conn).unwrap();
        assert!(!document.to_lowercase().contains("token"));
        assert!(!document.contains("Bearer"));
    }

    #[test]
    fn nothing_is_invented_from_empty_or_unreadable_storage() {
        let incoming = serde_json::json!({ "items": [{ "id": "a" }] });
        for stored in [None, Some(""), Some("not json")] {
            assert!(unseen_items(&incoming, stored, &[]).is_empty());
        }
    }
}
