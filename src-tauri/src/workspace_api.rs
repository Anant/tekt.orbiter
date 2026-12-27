//! The workspace's read and write, once, over HTTP on loopback.
//!
//! The desktop window and the browser preview both speak this. It is a different listener from
//! the companion service: that one is write-only and will only talk to a paired extension. This
//! one answers the app itself. A page that is not the app is refused before any read or write,
//! and it is not given `Access-Control-Allow-Origin`.
//!
//! Being on this computer is not enough either: everything but `/health` and `/proof` needs a
//! bearer token. The window has one of its own, made at each launch and handed over by a Tauri
//! command. The browser preview has the pairing token but cannot know who is listening, so it asks
//! for a proof and then presents a key derived from that token. Any other client presents the
//! pairing token itself. No response carries any of them.

use crate::message_text::{self, Fail};
use crate::store;
use crate::Database;
use serde::Serialize;
use serde_json::Value;
use std::io::Read;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Header, Method, Request, Response, Server};
use url::Url;

pub const PORTS: &[u16] = &[41489, 41490, 41491, 41492, 41493];
const BIND_HOST: &str = "127.0.0.1";
/// A transport ceiling, not the old 2 MB cell. The row store has no document limit; this only
/// stops one request from reading without end.
const BODY_LIMIT: usize = 16 * 1024 * 1024;

pub struct Api {
    launch: Launch,
}

/// What this run of the service is, to the clients that can tell it from another program.
struct Launch {
    /// The port that was really bound. A proof names it, so a program on another port cannot pass
    /// a question on to Orbiter and use the answer as its own.
    port: u16,
    /// Opens `/workspace` for this run's window. It is not the pairing token, so the window is
    /// never given that one and Forget pairing does not cut the window off.
    window_token: String,
    /// Public. It ends a derived key with the launch it was made for.
    id: String,
}

impl Launch {
    fn new(port: u16) -> Result<Self, String> {
        Ok(Self {
            port,
            window_token: new_token()?,
            id: new_token()?,
        })
    }

    /// Only a holder of the pairing token can answer a nonce it has not seen before.
    fn proof(&self, pairing: &str, nonce: &str) -> String {
        keyed(
            pairing,
            &format!(
                "orbiter-workspace-proof\n{}\n{}\n{nonce}",
                self.port, self.id
            ),
        )
    }

    /// What the preview presents in place of the pairing token. Whoever takes this port after
    /// Orbiter quits can be sent this, and it opens nothing at the next launch.
    fn session(&self, pairing: &str) -> String {
        keyed(
            pairing,
            &format!("orbiter-workspace-session\n{}\n{}", self.port, self.id),
        )
    }
}

/// The first line of each message says what it is for, so a proof is never a session key.
fn keyed(pairing: &str, message: &str) -> String {
    use ring::hmac;
    let key = hmac::Key::new(hmac::HMAC_SHA256, pairing.as_bytes());
    hmac::sign(&key, message.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What the window needs to use this API. Only a Tauri command returns it, never a response.
#[derive(Serialize)]
pub struct Access {
    port: u16,
    token: String,
}

impl Api {
    pub fn access(&self) -> Access {
        Access {
            port: self.launch.port,
            token: self.launch.window_token.clone(),
        }
    }
}

enum Admission {
    /// No `Origin`. A browser always sends one on a cross-origin fetch, so this is a local program.
    Local,
    /// The app itself. The origin is echoed, not `*`.
    App(String),
}

pub fn start(app: &AppHandle) -> Result<Arc<Api>, String> {
    let (server, port) = bind_ports()?;
    let api = Arc::new(Api {
        launch: Launch::new(port)?,
    });
    let (handle, served) = (app.clone(), api.clone());
    std::thread::Builder::new()
        .name("orbit-workspace".into())
        .spawn(move || loop {
            match server.recv() {
                Ok(request) => respond_app(&handle, &served.launch, request),
                Err(error) => {
                    eprintln!("Workspace service stopped: {error}");
                    break;
                }
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(api)
}

impl Api {
    pub fn port(&self) -> u16 {
        self.launch.port
    }
}

/// SQLite seeds its PRNG from the OS, as it does for the pairing token.
fn new_token() -> Result<String, String> {
    rusqlite::Connection::open_in_memory()
        .and_then(|db| {
            db.query_row("SELECT lower(hex(randomblob(32)))", [], |row| {
                row.get::<_, String>(0)
            })
        })
        .map_err(|error| format!("Could not make a token: {error}"))
}

fn bind_ports() -> Result<(Server, u16), String> {
    PORTS
        .iter()
        .find_map(|port| {
            Server::http((BIND_HOST, *port))
                .ok()
                .map(|server| (server, *port))
        })
        .ok_or_else(|| "Every workspace port is already in use.".into())
}

fn respond_app(app: &AppHandle, launch: &Launch, request: Request) {
    let state: State<Database> = app.state();
    respond(
        &state.0,
        launch,
        &|document, write| {
            let _ = app.emit("workspace-changed", &Changed { write, document });
            crate::voice_host::sync_consent_from_store(app);
        },
        request,
    );
}

fn respond<N>(db: &Mutex<rusqlite::Connection>, launch: &Launch, notify: &N, mut request: Request)
where
    N: Fn(Value, Option<String>),
{
    let method = request.method().clone();
    let raw = request.url().to_string();
    let path = raw.split('?').next().unwrap_or(raw.as_str());
    let origin = header_value(request.headers(), "Origin");
    let host = header_value(request.headers(), "Host");
    let write =
        header_value(request.headers(), "X-Orbiter-Write").and_then(|value| write_id(&value));
    let Some(admission) = admit(origin.as_deref(), host.as_deref()) else {
        // A public page, including a sandboxed frame whose origin is the string "null", is
        // refused here. The body is discarded, not applied, and no CORS header is written.
        discard(&mut request);
        let _ = request.respond(denied());
        return;
    };
    if method == Method::Options {
        let _ = request.respond(preflight(&admission, path));
        return;
    }
    let caller = Caller {
        launch,
        authorization: header_value(request.headers(), "Authorization"),
        message_text: is_message_text(path),
    };
    // Ahead of the route, so a path added later is refused until it is named here. `/health` says
    // only that something is on this port, and `/proof` that it is Orbiter. A client asks both
    // before it presents anything.
    if !matches!(path, "/health" | "/proof") {
        if let Err(refusal) = open(db, &caller).map(drop) {
            discard(&mut request);
            let _ = request.respond(answer::<()>(Err(refusal), &admission));
            return;
        }
    }
    let response = match (&method, path) {
        (Method::Get, "/health") => reply(
            200,
            serde_json::json!({ "workspace": true }).to_string(),
            "application/json; charset=utf-8",
            &admission,
        ),
        (Method::Get, "/proof") => answer(prove(db, launch, &raw), &admission),
        (Method::Get, "/workspace") => {
            match open(db, &caller).and_then(|db| Ok(store::load_json(&db)?)) {
                Ok(document) => reply(
                    200,
                    if document.is_empty() {
                        "{\"items\":[],\"settings\":{}}".into()
                    } else {
                        document
                    },
                    "application/json; charset=utf-8",
                    &admission,
                ),
                Err(fail) => answer::<()>(Err(fail), &admission),
            }
        }
        (Method::Put, "/workspace") => {
            match put_workspace(db, &caller, &mut request, notify, write) {
                Ok(()) => reply(204, String::new(), "text/plain", &admission),
                Err(fail) => answer::<()>(Err(fail), &admission),
            }
        }
        (Method::Get, "/message-text") => answer(
            open(db, &caller).and_then(|db| Ok(message_text::status(&db)?)),
            &admission,
        ),
        (Method::Put, "/message-text") => answer(
            put_message_text_choice(db, &caller, &mut request),
            &admission,
        ),
        (Method::Put, "/message-text/chat") => {
            answer(put_chat_text(db, &caller, &mut request), &admission)
        }
        (Method::Get, "/recall") => answer(get_recall(db, &caller, &raw), &admission),
        _ => reply(
            404,
            serde_json::json!({ "error": "Not found." }).to_string(),
            "application/json; charset=utf-8",
            &admission,
        ),
    };
    let _ = request.respond(response);
}

fn is_message_text(path: &str) -> bool {
    path == "/recall" || path.starts_with("/message-text")
}

struct Caller<'a> {
    launch: &'a Launch,
    authorization: Option<String>,
    message_text: bool,
}

impl Caller<'_> {
    /// The window's token and a derived key open the workspace and nothing else. Message text, and
    /// the choice to keep it, need the pairing token: a list of titles is not a transcript, and the
    /// window has its own commands for the text.
    fn check(&self, db: &rusqlite::Connection) -> Result<(), Fail> {
        let presented = self.authorization.as_deref();
        let matches = |expected: &str| crate::service::bearer_matches(expected, presented);
        if !self.message_text && matches(&self.launch.window_token) {
            return Ok(());
        }
        if presented.is_some() {
            let pairing = crate::service::stored_token(db)?;
            if matches(&pairing) || (!self.message_text && matches(&self.launch.session(&pairing)))
            {
                return Ok(());
            }
        }
        Err(Fail {
            status: 401,
            message: if self.message_text {
                "Message text needs Orbiter's pairing token."
            } else {
                "The workspace needs Orbiter's token."
            }
            .into(),
        })
    }
}

/// The only way to the storage for a caller. Forget pairing replaces the token under this lock, so
/// a request it overtook, while its body was still arriving, is refused here and commits nothing.
fn open<'a>(
    db: &'a Mutex<rusqlite::Connection>,
    caller: &Caller,
) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, Fail> {
    let db = lock(db)?;
    caller.check(&db)?;
    Ok(db)
}

/// `GET /proof?nonce=`. Answers anyone: the answer is no use without the pairing token to check it.
fn prove(db: &Mutex<rusqlite::Connection>, launch: &Launch, raw: &str) -> Result<Value, Fail> {
    let nonce = raw
        .split_once("?nonce=")
        .map(|(_, nonce)| nonce)
        .filter(|nonce| {
            nonce.len() == 64
                && nonce
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
        .ok_or_else(|| bad("Send a nonce of 32 random bytes in lowercase hex."))?;
    let pairing = crate::service::stored_token(&*lock(db)?)?;
    if pairing.is_empty() {
        return Err("Orbiter has no pairing token to prove.".to_string().into());
    }
    Ok(serde_json::json!({ "launch": launch.id, "proof": launch.proof(&pairing, nonce) }))
}

fn answer<T: Serialize>(
    outcome: Result<T, Fail>,
    admission: &Admission,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let (status, body) = match outcome {
        Ok(value) => (200, serde_json::json!(value)),
        Err(fail) => (fail.status, serde_json::json!({ "error": fail.message })),
    };
    reply(
        status,
        body.to_string(),
        "application/json; charset=utf-8",
        admission,
    )
}

fn bad(message: &str) -> Fail {
    Fail {
        status: 400,
        message: message.into(),
    }
}

/// The reason never quotes the body: it can be a conversation.
fn read_body(request: &mut Request) -> Result<Value, Fail> {
    let mut body = String::new();
    let read = request
        .as_reader()
        .take(BODY_LIMIT as u64 + 1)
        .read_to_string(&mut body);
    if body.len() > BODY_LIMIT {
        return Err(Fail {
            status: 413,
            message: "That is too much data for one request.".into(),
        });
    }
    read.map_err(|_| bad("Could not read that request."))?;
    serde_json::from_str(&body).map_err(|_| bad("Could not read that request as JSON."))
}

/// `{ provider, on }`. One provider per request: there is no switch for all of them.
fn put_message_text_choice(
    db: &Mutex<rusqlite::Connection>,
    caller: &Caller,
    request: &mut Request,
) -> Result<Vec<message_text::ProviderText>, Fail> {
    let body = read_body(request)?;
    let (Some(provider), Some(on)) = (body["provider"].as_str(), body["on"].as_bool()) else {
        return Err(bad("Send one provider, and on as true or false."));
    };
    let db = open(db, caller)?;
    message_text::set_provider(&db, provider, on)
}

/// `{ itemId, messages: [{ role, text }] }`. Replaces that chat's text; an empty list deletes it.
fn put_chat_text(
    db: &Mutex<rusqlite::Connection>,
    caller: &Caller,
    request: &mut Request,
) -> Result<Value, Fail> {
    let body = read_body(request)?;
    let item_id = body["itemId"]
        .as_str()
        .ok_or_else(|| bad("Send the itemId of a saved chat."))?;
    let messages = message_text::parse_messages(&body["messages"])?;
    let db = open(db, caller)?;
    let saved = message_text::replace_chat(&db, item_id, &messages)?;
    Ok(serde_json::json!({ "saved": saved }))
}

fn get_recall(
    db: &Mutex<rusqlite::Connection>,
    caller: &Caller,
    raw: &str,
) -> Result<message_text::Recall, Fail> {
    let query = raw.split_once('?').map(|(_, query)| query).unwrap_or("");
    let param = |name: &str| {
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
            .filter(|value| !value.is_empty())
    };
    let provider = param("provider").filter(|provider| provider != "all");
    let limit = match param("limit") {
        None => message_text::RECALL_LIMIT,
        Some(raw) => raw
            .parse::<usize>()
            .ok()
            .filter(|limit| (1..=40).contains(limit))
            .ok_or_else(|| bad("limit must be a number from 1 to 40."))?,
    };
    let db = open(db, caller)?;
    message_text::recall(
        &db,
        &param("q").unwrap_or_default(),
        provider.as_deref(),
        limit,
    )
}

fn lock(
    db: &Mutex<rusqlite::Connection>,
) -> Result<std::sync::MutexGuard<'_, rusqlite::Connection>, String> {
    db.lock()
        .map_err(|_| "Orbiter could not reach its own storage.".to_string())
}

const LAUNCH: &[&str] = &["claude", "chatgpt", "grok", "gemini", "copilot"];

/// What this window changed, laid over the workspace held under the write lock.
fn merge_document(baseline: &Value, local: &Value, fresh: &Value, removed: &[String]) -> Value {
    let gone: std::collections::HashSet<&str> = removed.iter().map(String::as_str).collect();
    let mut items = Vec::new();
    if let Some(local_items) = local.get("items").and_then(Value::as_array) {
        for item in local_items {
            let Some(id) = item
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            if gone.contains(id) {
                continue;
            }
            let base = find_item(baseline, id);
            match find_item(fresh, id) {
                None => {
                    if base.is_none() {
                        items.push(item.clone());
                    }
                }
                Some(server) => {
                    if base.is_some_and(|base| base == item) {
                        continue;
                    }
                    items.push(match base {
                        Some(base) => overlay(base, item, server),
                        None => item.clone(),
                    });
                }
            }
        }
    }
    serde_json::json!({
        "items": items,
        "settings": merge_settings(baseline.get("settings"), local.get("settings"), fresh.get("settings")),
    })
}

fn find_item<'a>(document: &'a Value, id: &str) -> Option<&'a Value> {
    document
        .get("items")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
}

fn overlay(base: &Value, local: &Value, server: &Value) -> Value {
    let mut next = server.clone();
    let Some(object) = next.as_object_mut() else {
        return local.clone();
    };
    let mut keys: Vec<String> = base
        .as_object()
        .map(|entries| entries.keys().cloned().collect())
        .unwrap_or_default();
    if let Some(entries) = local.as_object() {
        for key in entries.keys() {
            if !keys.iter().any(|have| have == key) {
                keys.push(key.clone());
            }
        }
    }
    for key in keys {
        if key == "id" {
            continue;
        }
        let local_value = local.get(&key);
        if local_value != base.get(&key) {
            match local_value {
                Some(value) => {
                    object.insert(key, value.clone());
                }
                None => {
                    object.remove(&key);
                }
            }
        }
    }
    next
}

fn launcher_choice(settings: Option<&Value>) -> Value {
    let empty = Value::Null;
    let settings = settings.unwrap_or(&empty);
    let stored = settings.get("apps").and_then(Value::as_object);
    let mut apps = serde_json::Map::new();
    for id in LAUNCH {
        let on = match stored {
            Some(stored) => !matches!(stored.get(*id), Some(Value::Bool(false))),
            None => true,
        };
        apps.insert((*id).to_string(), Value::Bool(on));
    }
    if LAUNCH.iter().all(|id| apps[*id] == Value::Bool(false)) {
        apps.insert("claude".into(), Value::Bool(true));
    }
    let requested = settings
        .get("defaultApp")
        .and_then(Value::as_str)
        .unwrap_or("");
    let default_app = if LAUNCH.contains(&requested) && apps[requested] == Value::Bool(true) {
        requested
    } else {
        ""
    };
    serde_json::json!({
        "apps": apps,
        "defaultApp": default_app,
        "grok": apps["grok"] == Value::Bool(true),
    })
}

fn merge_settings(base: Option<&Value>, local: Option<&Value>, fresh: Option<&Value>) -> Value {
    let empty = Value::Object(serde_json::Map::new());
    let base = base.unwrap_or(&empty);
    let local = local.unwrap_or(&empty);
    let fresh = fresh.unwrap_or(&empty);
    let mut settings = serde_json::Map::new();
    if let Some(local_object) = local.as_object() {
        for (key, local_value) in local_object {
            if matches!(key.as_str(), "apps" | "defaultApp" | "grok" | "storage") {
                continue;
            }
            let base_value = base.get(key);
            if Some(local_value) == base_value {
                continue;
            }
            if let (Some(local_children), Some(base_children)) = (
                local_value.as_object(),
                base_value.and_then(Value::as_object),
            ) {
                let mut merged = fresh
                    .get(key)
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let mut changed = false;
                let mut children: Vec<String> = local_children.keys().cloned().collect();
                for child in base_children.keys() {
                    if !children.iter().any(|have| have == child) {
                        children.push(child.clone());
                    }
                }
                for child in children {
                    let local_child = local_children.get(&child);
                    if local_child != base_children.get(&child) {
                        changed = true;
                        match local_child {
                            Some(value) => {
                                merged.insert(child, value.clone());
                            }
                            None => {
                                merged.remove(&child);
                            }
                        }
                    }
                }
                if changed {
                    settings.insert(key.clone(), Value::Object(merged));
                }
            } else {
                settings.insert(key.clone(), local_value.clone());
            }
        }
    }
    let base_choice = launcher_choice(Some(base));
    let local_choice = launcher_choice(Some(local));
    let fresh_choice = launcher_choice(Some(fresh));
    let mut apps = fresh_choice["apps"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut touched = false;
    for id in LAUNCH {
        if local_choice["apps"][*id] != base_choice["apps"][*id] {
            apps.insert((*id).into(), local_choice["apps"][*id].clone());
            touched = true;
        }
    }
    if LAUNCH.iter().all(|id| apps[*id] == Value::Bool(false)) {
        apps.insert("claude".into(), Value::Bool(true));
    }
    let local_default = local_choice["defaultApp"].as_str().unwrap_or("");
    let base_default = base_choice["defaultApp"].as_str().unwrap_or("");
    let fresh_default = fresh_choice["defaultApp"].as_str().unwrap_or("");
    if local_default != base_default {
        touched = true;
    }
    let picked = if local_default != base_default {
        local_default
    } else {
        fresh_default
    };
    let default_app = if apps.get(picked).is_some_and(|on| *on == Value::Bool(true)) {
        picked
    } else {
        ""
    };
    let grok = apps.get("grok") == Some(&Value::Bool(true));
    let next = serde_json::json!({ "apps": apps, "defaultApp": default_app, "grok": grok });
    if touched && next != fresh_choice {
        settings.insert("apps".into(), next["apps"].clone());
        settings.insert("defaultApp".into(), next["defaultApp"].clone());
        settings.insert("grok".into(), next["grok"].clone());
    }
    Value::Object(settings)
}

/// Writes, then drops the database lock, then tells the window. The window's own read must not
/// wait on this request, and this request must not wait on the window.
fn put_workspace<N>(
    db: &Mutex<rusqlite::Connection>,
    caller: &Caller,
    request: &mut Request,
    notify: &N,
    write: Option<String>,
) -> Result<(), Fail>
where
    N: Fn(Value, Option<String>),
{
    let mut body = String::new();
    let failed = request
        .as_reader()
        .take(BODY_LIMIT as u64 + 1)
        .read_to_string(&mut body)
        .is_err()
        || body.len() > BODY_LIMIT;
    if failed {
        return Err(bad("Could not read that workspace."));
    }
    let mut value: Value =
        serde_json::from_str(&body).map_err(|_| bad("Could not read that workspace."))?;
    let merged = value
        .get("local")
        .filter(|local| local["items"].is_array())
        .cloned();
    if merged.is_none() && !value["items"].is_array() {
        return Err(bad("Invalid workspace data"));
    }
    let baseline = value
        .get("baseline")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({ "items": [], "settings": {} }));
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
        object.remove("baseline");
        object.remove("local");
    }
    let changed = {
        let db = open(db, caller)?;
        let before = store::load_value(&db)?;
        // The client's picture of the row can already be stale. Merge against the row this
        // lock is holding, then write, before any other save can land in between.
        let document = match &merged {
            Some(local) => merge_document(&baseline, local, &before, &removed),
            None => value,
        };
        store::save_window(&db, &document, &removed)?;
        let after = store::load_value(&db)?;
        (before != after).then_some(after)
    };
    if let Some(document) = changed {
        notify(document, write);
    }
    Ok(())
}

#[derive(Serialize)]
struct Changed {
    #[serde(skip_serializing_if = "Option::is_none")]
    write: Option<String>,
    document: Value,
}

/// Only the app's own pages. A public host, a suffix of `localhost`, and the origin `null` are not.
pub fn app_origin(origin: &str) -> bool {
    if origin
        .bytes()
        .any(|byte| byte.is_ascii_whitespace() || byte == b'\r' || byte == b'\n')
    {
        return false;
    }
    if matches!(
        origin,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    let Ok(url) = Url::parse(origin) else {
        return false;
    };
    if url.scheme() != "http" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.query().is_some() || url.fragment().is_some() {
        return false;
    }
    if url.path() != "/" && !url.path().is_empty() {
        return false;
    }
    matches!(url.host_str(), Some("127.0.0.1") | Some("localhost"))
}

fn admit(origin: Option<&str>, host: Option<&str>) -> Option<Admission> {
    if !loopback_host(host) {
        return None;
    }
    match origin {
        None => Some(Admission::Local),
        Some(origin) if app_origin(origin) => Some(Admission::App(origin.to_string())),
        Some(_) => None,
    }
}

/// A DNS name pointed at loopback still arrives with that name in `Host`.
fn loopback_host(value: Option<&str>) -> bool {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let host = match value.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|byte| byte.is_ascii_digit()) => host,
        _ => value,
    };
    let host = host.trim_matches(|c| c == '[' || c == ']');
    host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost")
}

/// The id of this write, so the window that saved can ignore its own notice. A pairing token
/// does not match, and is not copied into the notice.
fn write_id(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return None;
    }
    let groups = [8, 4, 4, 4, 12];
    let mut offset = 0;
    for (index, length) in groups.iter().enumerate() {
        if index > 0 {
            if bytes.get(offset) != Some(&b'-') {
                return None;
            }
            offset += 1;
        }
        if !bytes
            .get(offset..offset + length)?
            .iter()
            .all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
        offset += length;
    }
    Some(value.to_ascii_lowercase())
}

fn header_value(headers: &[Header], name: &'static str) -> Option<String> {
    headers
        .iter()
        .find(|header| header.field.equiv(name))
        .map(|header| header.value.as_str().trim().to_string())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn reply(
    status: u16,
    body: String,
    content_type: &str,
    admission: &Admission,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut response = Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", content_type))
        .with_header(header("Cache-Control", "no-store"));
    if let Admission::App(origin) = admission {
        response = response
            .with_header(header("Access-Control-Allow-Origin", origin))
            .with_header(header("Vary", "Origin"));
    }
    response
}

fn discard(request: &mut Request) {
    let Some(mut left) = request.body_length() else {
        return;
    };
    let mut sink = [0u8; 4096];
    let reader = request.as_reader();
    while left > 0 {
        let want = left.min(sink.len());
        match reader.read(&mut sink[..want]) {
            Ok(0) | Err(_) => break,
            Ok(read) => left -= read,
        }
    }
}

fn denied() -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(
        serde_json::json!({ "error": "Orbiter only answers its own window." }).to_string(),
    )
    .with_status_code(403)
    .with_header(header("Content-Type", "application/json; charset=utf-8"))
    .with_header(header("Cache-Control", "no-store"))
}

/// The window and the preview are pages, and present a key for the workspace, so that header is
/// allowed there. It is not on the message-text routes, even for a page holding the pairing token.
fn preflight(admission: &Admission, path: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    match admission {
        Admission::App(origin) => Response::from_string(String::new())
            .with_status_code(204)
            .with_header(header("Access-Control-Allow-Origin", origin))
            .with_header(header("Access-Control-Allow-Methods", "GET, PUT, OPTIONS"))
            .with_header(header(
                "Access-Control-Allow-Headers",
                if is_message_text(path) {
                    "Content-Type, X-Orbiter-Write"
                } else {
                    "Authorization, Content-Type, X-Orbiter-Write"
                },
            ))
            .with_header(header("Access-Control-Max-Age", "600"))
            .with_header(header("Vary", "Origin")),
        Admission::Local => Response::from_string(String::new()).with_status_code(204),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn an_app_origin_is_the_page_itself() {
        assert!(app_origin("tauri://localhost"));
        assert!(app_origin("http://tauri.localhost"));
        assert!(app_origin("https://tauri.localhost"));
        assert!(app_origin("http://127.0.0.1:1420"));
        assert!(app_origin("http://localhost:1420"));
        assert!(app_origin("http://127.0.0.1"));
        assert!(!app_origin("null"));
        assert!(!app_origin("https://example.com"));
        assert!(!app_origin("http://127.0.0.1.evil.com"));
        assert!(!app_origin("http://localhost.evil.com"));
        assert!(!app_origin("http://evil.com"));
        assert!(!app_origin("https://tauri.localhost.evil.com"));
        assert!(!app_origin("http://user:secret@127.0.0.1:1420"));
        assert!(!app_origin("http://127.0.0.1:1420/workspace"));
    }

    #[test]
    fn an_open_keeps_a_newer_pin_and_does_not_restore_a_deleted_chat() {
        let item = |id: &str, pinned: bool, updated: i64, title: &str| {
            serde_json::json!({
                "id": id,
                "type": "chat",
                "title": title,
                "provider": "claude",
                "url": format!("https://claude.ai/chat/{id}"),
                "pinned": pinned,
                "updated": updated,
                "note": "",
                "folder": ""
            })
        };
        let apps = serde_json::json!({
            "claude": true, "chatgpt": true, "grok": true, "gemini": true, "copilot": true
        });
        let baseline = serde_json::json!({
            "items": [item("c1", false, 4, "Budget"), item("gone", false, 4, "Old")],
            "settings": { "apps": apps, "defaultApp": "", "grok": true, "robot": true }
        });
        let mut local_apps = apps.clone();
        local_apps["gemini"] = serde_json::json!(false);
        let local = serde_json::json!({
            "items": [item("c1", false, 50, "Budget"), item("gone", false, 80, "Renamed")],
            "settings": { "apps": local_apps, "defaultApp": "", "grok": true, "robot": true }
        });
        let mut fresh_apps = apps.clone();
        fresh_apps["copilot"] = serde_json::json!(false);
        let mut pinned = item("c1", true, 4, "Budget");
        pinned["note"] = serde_json::json!("keep");
        let fresh = serde_json::json!({
            "items": [pinned],
            "settings": { "apps": fresh_apps, "defaultApp": "copilot", "grok": true, "robot": true }
        });
        let merged = merge_document(&baseline, &local, &fresh, &[]);
        assert_eq!(merged["items"].as_array().unwrap().len(), 1);
        assert_eq!(merged["items"][0]["id"], "c1");
        assert_eq!(merged["items"][0]["pinned"], true);
        assert_eq!(merged["items"][0]["updated"], 50);
        assert_eq!(merged["items"][0]["note"], "keep");
        assert_eq!(merged["settings"]["apps"]["gemini"], false);
        assert_eq!(merged["settings"]["apps"]["copilot"], false);
        assert_eq!(merged["settings"]["apps"]["claude"], true);
        assert_eq!(merged["settings"]["defaultApp"], "");
        assert_eq!(merged["settings"]["grok"], true);
        assert!(merged["settings"].get("robot").is_none());

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &fresh, &[]).unwrap();
        store::save_window(&conn, &merged, &[]).unwrap();
        let stored = store::load_value(&conn).unwrap();
        assert_eq!(stored["items"][0]["pinned"], true);
        assert_eq!(stored["items"][0]["updated"], 50);
        assert!(stored["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != "gone"));
    }

    #[test]
    fn a_provider_browser_change_keeps_the_ones_this_window_did_not_touch() {
        let baseline = serde_json::json!({
            "items": [],
            "settings": {
                "providerBrowsers": { "chatgpt": "Chrome", "grok": "Firefox" },
                "robot": true
            }
        });
        let local = serde_json::json!({
            "items": [],
            "settings": {
                "providerBrowsers": { "grok": "Firefox" },
                "robot": true
            }
        });
        let fresh = serde_json::json!({
            "items": [],
            "settings": {
                "providerBrowsers": { "chatgpt": "Chrome", "grok": "Firefox", "gemini": "Safari" },
                "robot": true
            }
        });
        let merged = merge_document(&baseline, &local, &fresh, &[]);
        assert!(merged["settings"]["providerBrowsers"]
            .get("chatgpt")
            .is_none());
        assert_eq!(merged["settings"]["providerBrowsers"]["grok"], "Firefox");
        assert_eq!(merged["settings"]["providerBrowsers"]["gemini"], "Safari");
        assert!(merged["settings"].get("robot").is_none());
    }

    #[test]
    fn a_pairing_token_is_not_a_write_id() {
        let token = "ab".repeat(32);
        assert_eq!(token.len(), 64);
        assert!(write_id(&token).is_none());
        assert_eq!(
            write_id("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee").as_deref(),
            Some("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
        );
    }

    #[test]
    fn the_workspace_api_refuses_a_public_page_and_keeps_the_token_out() {
        let token = "cd".repeat(32);
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE service (id INTEGER PRIMARY KEY, token TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute("INSERT INTO service (id, token) VALUES (1, ?1)", [&token])
            .unwrap();
        let db = Arc::new(Mutex::new(conn));
        let (server, port) = {
            let server = Server::http(format!("{BIND_HOST}:0")).expect("bind");
            let bound = server.server_addr().to_ip().expect("loopback");
            assert!(bound.ip().is_loopback());
            (server, bound.port())
        };
        let (tx, rx) = mpsc::channel();
        let notified = db.clone();
        let thread = std::thread::spawn(move || {
            for _ in 0..8 {
                let request = server
                    .recv_timeout(Duration::from_secs(5))
                    .expect("recv")
                    .expect("request");
                let tx = tx.clone();
                let notified = notified.clone();
                let guard = Arc::clone(&notified);
                respond(
                    &notified,
                    &launch(port),
                    &move |document, write| {
                        let free = guard.try_lock().is_ok();
                        let _ = tx.send((free, write, document));
                    },
                    request,
                );
            }
        });

        let (status, headers, body) =
            exchange(port, "GET", "/health", None, None, None, None, None);
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["workspace"],
            true
        );
        assert!(!headers
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"));
        assert!(!body.contains(&token), "{body}");

        let write = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let created = serde_json::json!({
            "items": [{
                "id": "c1",
                "type": "chat",
                "title": "Budget",
                "provider": "claude",
                "url": "https://claude.ai/chat/c1",
                "pinned": false,
                "updated": 4
            }],
            "settings": { "robot": true },
            "removed": []
        })
        .to_string();
        let (status, headers, body) = exchange(
            port,
            "PUT",
            "/workspace",
            Some("http://127.0.0.1:1420"),
            None,
            Some(write),
            Some(&token),
            Some(&created),
        );
        assert_eq!(status, 204, "{body}");
        assert!(headers.contains("access-control-allow-origin: http://127.0.0.1:1420"));
        assert!(!headers.contains("access-control-allow-origin: *"));
        assert!(!body.contains(&token));
        let (free, echoed, document) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(free, "the notice waited on the database lock");
        assert_eq!(echoed.as_deref(), Some(write));
        assert_eq!(document["items"][0]["id"], "c1");
        assert!(!document.to_string().contains(&token));

        let pinned = serde_json::json!({
            "items": [{
                "id": "c1",
                "type": "chat",
                "title": "Budget",
                "provider": "claude",
                "url": "https://claude.ai/chat/c1",
                "pinned": true,
                "note": "keep",
                "updated": 4
            }],
            "settings": {}
        })
        .to_string();
        let (status, headers, body) = exchange(
            port,
            "PUT",
            "/workspace",
            Some("null"),
            None,
            None,
            Some(&token),
            Some(&pinned),
        );
        assert_eq!(status, 403, "{body}");
        assert!(
            !headers
                .to_ascii_lowercase()
                .contains("access-control-allow-origin"),
            "{headers}"
        );
        assert!(!body.contains(&token), "{body}");
        let stored = {
            let db = db.lock().unwrap();
            store::load_value(&db).unwrap()
        };
        assert_eq!(
            stored["items"][0]["pinned"], false,
            "a refused origin still wrote"
        );
        assert_eq!(stored["items"][0]["note"], "");

        let (status, headers, _) = exchange(
            port,
            "OPTIONS",
            "/workspace",
            Some("null"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(status, 403, "Origin null must not pass the preflight");
        assert!(!headers
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"));

        let (status, headers, _) = exchange(
            port,
            "OPTIONS",
            "/workspace",
            Some("http://localhost:1420"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(status, 204);
        assert!(headers.contains("access-control-allow-origin: http://localhost:1420"));
        assert!(!headers.contains("access-control-allow-origin: null"));
        assert!(!headers.contains("access-control-allow-origin: *"));

        let (status, headers, _) = exchange(
            port,
            "GET",
            "/workspace",
            Some("https://example.com"),
            None,
            None,
            Some(&token),
            None,
        );
        assert_eq!(status, 403);
        assert!(!headers
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"));

        let intruder = serde_json::json!({
            "items": [{
                "id": "c2",
                "type": "chat",
                "title": "Intruder",
                "provider": "claude",
                "url": "https://claude.ai/chat/c2",
                "updated": 9
            }],
            "settings": {}
        })
        .to_string();
        let (status, headers, body) = exchange(
            port,
            "PUT",
            "/workspace",
            Some("http://127.0.0.1:1420"),
            Some("evil.example"),
            None,
            Some(&token),
            Some(&intruder),
        );
        assert_eq!(status, 403, "{body}");
        assert!(
            !headers.contains("access-control-allow-origin"),
            "{headers}"
        );
        let stored = {
            let db = db.lock().unwrap();
            store::load_value(&db).unwrap()
        };
        assert_eq!(stored["items"].as_array().unwrap().len(), 1);
        assert_eq!(stored["items"][0]["id"], "c1");

        let (status, headers, body) = exchange(
            port,
            "GET",
            "/workspace",
            None,
            None,
            None,
            Some(&token),
            None,
        );
        assert_eq!(status, 200, "{body}");
        assert!(!body.contains(&token), "{body}");
        assert!(!headers.contains(&token), "{headers}");

        thread.join().unwrap();
    }

    #[test]
    fn message_text_needs_the_token_and_one_provider_turned_on() {
        const PAGE: Option<&str> = Some("http://127.0.0.1:1420");
        const CANARY: &str = "zxqvcanary";
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let token = "ab".repeat(32);
        conn.execute_batch(
            "CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE service (id INTEGER PRIMARY KEY, token TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute("INSERT INTO service (id, token) VALUES (1, ?1)", [&token])
            .unwrap();
        store::save_window(
            &conn,
            &serde_json::json!({ "items": [{
                "id": "c1", "type": "chat", "title": "Tuesday", "provider": "claude",
                "url": "https://claude.ai/chat/c1", "updated": 4
            }] }),
            &[],
        )
        .unwrap();
        let db = Arc::new(Mutex::new(conn));
        let server = Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let port = server.server_addr().to_ip().expect("loopback").port();
        let served = db.clone();
        std::thread::spawn(move || {
            while let Ok(request) = server.recv() {
                respond(
                    &served,
                    &launch(port),
                    &|_, _| panic!("message text must not be broadcast"),
                    request,
                );
            }
        });
        let ask = |method: &str, path: &str, origin: Option<&str>, body: Option<&str>| {
            let (status, _, body) =
                exchange(port, method, path, origin, None, None, Some(&token), body);
            (status, serde_json::from_str(&body).unwrap_or(Value::Null))
        };
        let claude = |rows: &Value| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|row| row["provider"] == "claude")
                .unwrap()
                .clone()
        };
        let text = serde_json::json!({
            "itemId": "c1",
            "messages": [{ "role": "assistant", "text": format!("The answer is {CANARY}.") }]
        })
        .to_string();

        let (status, rows) = ask("GET", "/message-text", PAGE, None);
        assert_eq!(status, 200);
        assert!(rows
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["on"] == false));

        let (status, refused) = ask("PUT", "/message-text/chat", PAGE, Some(&text));
        assert_eq!(status, 403);
        assert!(!refused.to_string().contains(CANARY), "{refused}");

        // One provider, one real boolean. A list or a truthy string is not consent.
        for vague in [
            r#"{"on":true}"#,
            r#"{"provider":["claude"],"on":true}"#,
            r#"{"provider":"claude","on":"true"}"#,
            r#"{"provider":"all","on":true}"#,
            "not json",
        ] {
            assert_eq!(ask("PUT", "/message-text", PAGE, Some(vague)).0, 400);
        }
        let on = r#"{"provider":"claude","on":true}"#;
        for origin in [Some("null"), Some("https://example.com")] {
            assert_eq!(ask("PUT", "/message-text", origin, Some(on)).0, 403);
            assert_eq!(ask("GET", "/recall?q=answer", origin, None).0, 403);
        }
        assert_eq!(
            claude(&ask("GET", "/message-text", PAGE, None).1)["on"],
            false
        );

        let (status, rows) = ask("PUT", "/message-text", PAGE, Some(on));
        assert_eq!(status, 200);
        assert_eq!(claude(&rows)["on"], true);
        let (status, saved) = ask("PUT", "/message-text/chat", PAGE, Some(&text));
        assert_eq!((status, &saved["saved"]), (200, &Value::from(1)));

        let (status, answer) = ask("GET", &format!("/recall?q=what+is+{CANARY}"), PAGE, None);
        assert_eq!(status, 200);
        assert_eq!(answer["sources"][0]["item"]["id"], "c1");
        assert_eq!(answer["sources"][0]["matchedIn"][0], "text");
        assert_eq!(answer["titlesOnly"], false);
        let (_, answer) = ask(
            "GET",
            &format!("/recall?q={CANARY}&provider=grok"),
            PAGE,
            None,
        );
        assert_eq!(answer["sources"], serde_json::json!([]));
        assert_eq!(answer["titlesOnly"], true);
        for wrong in [
            "/recall",
            "/recall?q=",
            "/recall?q=a&limit=0",
            "/recall?q=a&limit=41",
            "/recall?q=a&limit=many",
        ] {
            assert_eq!(ask("GET", wrong, PAGE, None).0, 400, "{wrong}");
        }

        // Text is stored and the provider is on, and still nobody without the token gets in.
        let off = r#"{"provider":"claude","on":false}"#;
        let erase = r#"{"itemId":"c1","messages":[]}"#;
        let wrong = "cd".repeat(32);
        // The window's own token opens the workspace, not this.
        let window = "ee".repeat(32);
        let session = launch(port).session(&token);
        for bearer in [
            None,
            Some(""),
            Some("ab"),
            Some(wrong.as_str()),
            Some(window.as_str()),
            Some(session.as_str()),
        ] {
            for origin in [None, PAGE] {
                for (method, path, body) in [
                    ("GET", "/recall?q=zxqvcanary", None),
                    ("GET", "/message-text", None),
                    ("PUT", "/message-text", Some(off)),
                    ("PUT", "/message-text/chat", Some(erase)),
                ] {
                    let (status, _, body) =
                        exchange(port, method, path, origin, None, None, bearer, body);
                    assert_eq!(status, 401, "{method} {path}");
                    assert!(!body.contains(CANARY) && !body.contains(&token), "{body}");
                }
            }
        }
        let kept = claude(&ask("GET", "/message-text", PAGE, None).1);
        assert_eq!((&kept["on"], &kept["messages"]), (&true.into(), &1.into()));
        // A page served from localhost is not allowed to send the header at all.
        let (_, headers, _) = exchange(port, "OPTIONS", "/recall", PAGE, None, None, None, None);
        assert!(!headers.contains("authorization"), "{headers}");
        assert!(!ask("GET", "/workspace", PAGE, None)
            .1
            .to_string()
            .contains(CANARY));

        let (status, rows) = ask("PUT", "/message-text", PAGE, Some(off));
        assert_eq!(status, 200);
        assert_eq!(claude(&rows)["messages"], 0);
        assert_eq!(claude(&rows)["chats"], 1);
    }

    #[test]
    fn the_workspace_needs_a_token_and_takes_the_window_s_or_the_pairing_one() {
        const PAGE: Option<&str> = Some("http://127.0.0.1:1420");
        let (pairing, window) = ("ab".repeat(32), "ee".repeat(32));
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE service (id INTEGER PRIMARY KEY, token TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute("INSERT INTO service (id, token) VALUES (1, ?1)", [&pairing])
            .unwrap();
        // A note, because a window's save does not change a provider's title.
        let workspace = |note: &str| {
            serde_json::json!({ "items": [{
                "id": "c1", "type": "chat", "title": "Budget", "provider": "claude",
                "url": "https://claude.ai/chat/c1", "updated": 4, "note": note
            }] })
        };
        store::save_window(&conn, &workspace("mine"), &[]).unwrap();
        let db = Arc::new(Mutex::new(conn));
        let server = Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let port = server.server_addr().to_ip().expect("loopback").port();
        let (tx, rx) = mpsc::channel();
        let served = db.clone();
        std::thread::spawn(move || {
            while let Ok(request) = server.recv() {
                respond(
                    &served,
                    &launch(port),
                    &|document, _| drop(tx.send(document)),
                    request,
                );
            }
        });
        let note = || {
            store::load_value(&db.lock().unwrap()).unwrap()["items"][0]["note"]
                .as_str()
                .unwrap()
                .to_string()
        };

        let intruder = workspace("Intruder").to_string();
        let wrong = "cd".repeat(32);
        let longer = format!("{window}ee");
        for bearer in [
            None,
            Some(""),
            Some("ab"),
            Some(wrong.as_str()),
            Some(longer.as_str()),
        ] {
            for origin in [None, PAGE, Some("tauri://localhost")] {
                for (method, path, body) in [
                    ("GET", "/workspace", None),
                    ("GET", "/workspace?token=ee", None),
                    ("PUT", "/workspace", Some(intruder.as_str())),
                    ("GET", "/not-a-route", None),
                ] {
                    let (status, _, body) =
                        exchange(port, method, path, origin, None, None, bearer, body);
                    assert_eq!(status, 401, "{method} {path} {origin:?} {bearer:?}");
                    for secret in ["Budget", pairing.as_str(), window.as_str()] {
                        assert!(!body.contains(secret), "{body}");
                    }
                }
            }
        }
        assert_eq!(note(), "mine", "a refused write still landed");
        assert!(rx.try_recv().is_err(), "a refused write was announced");

        for (bearer, origin, name) in [
            (&window, Some("tauri://localhost"), "From the window"),
            (&window, PAGE, "From the dev window"),
            (&pairing, PAGE, "From the preview"),
            (&pairing, None, "From a local client"),
        ] {
            let put = workspace(name).to_string();
            let (status, _, body) = exchange(
                port,
                "PUT",
                "/workspace",
                origin,
                None,
                None,
                Some(bearer),
                Some(&put),
            );
            assert_eq!(status, 204, "{name}: {body}");
            let announced = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(announced["items"][0]["note"], name);
            let (status, headers, body) = exchange(
                port,
                "GET",
                "/workspace",
                origin,
                None,
                None,
                Some(bearer),
                None,
            );
            assert_eq!(status, 200, "{name}: {body}");
            assert!(body.contains(name), "{body}");
            for secret in [&pairing, &window] {
                assert!(!body.contains(secret.as_str()) && !headers.contains(secret.as_str()));
            }
        }

        // Forget pairing: the copied token stops at once, and the window does not notice.
        let next = "12".repeat(32);
        db.lock()
            .unwrap()
            .execute("UPDATE service SET token = ?1 WHERE id = 1", [&next])
            .unwrap();
        for (bearer, expected) in [(&pairing, 401), (&next, 200), (&window, 200)] {
            let (status, _, _) = exchange(
                port,
                "GET",
                "/workspace",
                None,
                None,
                None,
                Some(bearer),
                None,
            );
            assert_eq!(status, expected);
        }

        // The page may present a token for the workspace, and still not for message text.
        for (path, allowed) in [("/workspace", true), ("/recall", false)] {
            let (status, headers, _) =
                exchange(port, "OPTIONS", path, PAGE, None, None, None, None);
            assert_eq!(status, 204);
            assert_eq!(headers.contains("authorization"), allowed, "{headers}");
        }
    }

    fn launch(port: u16) -> Launch {
        Launch {
            port,
            window_token: "ee".repeat(32),
            id: "12".repeat(32),
        }
    }

    fn paired_db(pairing: &str) -> Arc<Mutex<rusqlite::Connection>> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE service (id INTEGER PRIMARY KEY, token TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute("INSERT INTO service (id, token) VALUES (1, ?1)", [pairing])
            .unwrap();
        store::save_window(
            &conn,
            &serde_json::json!({ "items": [{
                "id": "c1", "type": "chat", "title": "Budget", "provider": "claude",
                "url": "https://claude.ai/chat/c1", "updated": 4, "note": "mine"
            }] }),
            &[],
        )
        .unwrap();
        Arc::new(Mutex::new(conn))
    }

    /// Serves until the test ends, and passes on every notice.
    fn serve(db: &Arc<Mutex<rusqlite::Connection>>) -> (u16, mpsc::Receiver<Value>) {
        let server = Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let port = server.server_addr().to_ip().expect("loopback").port();
        let (tx, rx) = mpsc::channel();
        let served = db.clone();
        std::thread::spawn(move || {
            while let Ok(request) = server.recv() {
                respond(
                    &served,
                    &launch(port),
                    &|document, _| drop(tx.send(document)),
                    request,
                );
            }
        });
        (port, rx)
    }

    fn forget_pairing(db: &Mutex<rusqlite::Connection>) {
        db.lock()
            .unwrap()
            .execute(
                "UPDATE service SET token = ?1 WHERE id = 1",
                ["34".repeat(32)],
            )
            .unwrap();
    }

    #[test]
    fn the_proof_and_the_key_are_the_ones_the_preview_computes() {
        let shared: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/workspace-proof.json"))
                .unwrap();
        let text = |key: &str| shared[key].as_str().unwrap();
        let launch = Launch {
            port: shared["port"].as_u64().unwrap() as u16,
            window_token: String::new(),
            id: text("launch").into(),
        };
        assert_eq!(launch.proof(text("token"), text("nonce")), text("proof"));
        assert_eq!(launch.session(text("token")), text("session"));
    }

    #[test]
    fn a_proof_needs_no_token_and_the_key_it_leads_to_opens_only_this_launch() {
        const PAGE: Option<&str> = Some("http://127.0.0.1:1420");
        let pairing = "ab".repeat(32);
        let db = paired_db(&pairing);
        let (port, _rx) = serve(&db);
        let get = |path: &str, bearer: Option<&str>| {
            let (status, headers, body) =
                exchange(port, "GET", path, PAGE, None, None, bearer, None);
            (status, format!("{headers}{body}"), body)
        };

        let nonce = "cd".repeat(32);
        let (status, whole, body) = get(&format!("/proof?nonce={nonce}"), None);
        assert_eq!(status, 200, "{body}");
        let answer: Value = serde_json::from_str(&body).unwrap();
        // The port is the one that was bound, whatever `Host` says, so an answer fetched through
        // a program on another port does not pass for that program's own.
        assert_eq!(answer["proof"], launch(port).proof(&pairing, &nonce));
        assert_ne!(answer["proof"], launch(port ^ 1).proof(&pairing, &nonce));
        let session = launch(port).session(&pairing);
        for secret in [&pairing, &session, &"ee".repeat(32)] {
            assert!(!whole.contains(secret.as_str()), "{whole}");
        }
        for wrong in [
            "/proof".to_string(),
            "/proof?nonce=".into(),
            "/proof?nonce=cd".into(),
            format!("/proof?nonce={}", "CD".repeat(32)),
            format!("/proof?nonce={nonce}0a"),
            format!("/proof?nonce={}%0A", "cd".repeat(31)),
        ] {
            assert_eq!(get(&wrong, None).0, 400, "{wrong}");
        }
        assert_eq!(get("/health", None).2, r#"{"workspace":true}"#);

        let mut relaunched = launch(port);
        relaunched.id = "56".repeat(32);
        assert_eq!(get("/workspace", Some(&session)).0, 200);
        for dead in [
            relaunched.session(&pairing),
            launch(port ^ 1).session(&pairing),
            launch(port).session(&"34".repeat(32)),
            launch(port).proof(&pairing, &nonce),
        ] {
            assert_eq!(get("/workspace", Some(&dead)).0, 401);
        }
        forget_pairing(&db);
        assert_eq!(get("/workspace", Some(&session)).0, 401);
    }

    /// Sends the head of a write and waits for `100 Continue`, which tiny_http sends when the
    /// handler starts on the body. The token has been accepted by then and nothing is stored.
    fn begin(port: u16, path: &str, bearer: &str, body: &str) -> std::net::TcpStream {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "PUT {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nExpect: 100-continue\r\n\
             Content-Type: application/json\r\nAuthorization: Bearer {bearer}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            std::io::Read::read_exact(&mut stream, &mut byte).expect("100 Continue");
            head.push(byte[0]);
        }
        assert!(
            head.starts_with(b"HTTP/1.1 100"),
            "{}",
            String::from_utf8_lossy(&head)
        );
        stream
    }

    #[test]
    fn a_write_that_forget_pairing_overtakes_is_refused() {
        let pairing = "ab".repeat(32);
        let workspace = serde_json::json!({ "items": [{
            "id": "c1", "type": "chat", "title": "Budget", "provider": "claude",
            "url": "https://claude.ai/chat/c1", "updated": 4, "note": "late"
        }] })
        .to_string();
        let text = r#"{"itemId":"c1","messages":[{"role":"user","text":"late"}]}"#;
        let off = r#"{"provider":"claude","on":false}"#;
        let window = "ee".repeat(32);
        for (path, body, derived, kept) in [
            ("/workspace", workspace.as_str(), false, 204),
            ("/workspace", workspace.as_str(), true, 204),
            ("/message-text/chat", text, false, 200),
            ("/message-text", off, false, 200),
        ] {
            for overtaken in [false, true] {
                let db = paired_db(&pairing);
                let state = || {
                    let db = db.lock().unwrap();
                    let row = message_text::status(&db)
                        .unwrap()
                        .into_iter()
                        .find(|row| row.provider == "claude");
                    (
                        store::load_value(&db).unwrap()["items"].clone(),
                        serde_json::json!(row),
                    )
                };
                message_text::set_provider(&db.lock().unwrap(), "claude", true).unwrap();
                let (port, rx) = serve(&db);
                let before = state();
                let bearer = if derived {
                    launch(port).session(&pairing)
                } else {
                    pairing.clone()
                };
                let mut stream = begin(port, path, &bearer, body);
                if overtaken {
                    forget_pairing(&db);
                }
                stream.write_all(body.as_bytes()).unwrap();
                let (status, _, answer) = read_http(stream);
                if overtaken {
                    assert_eq!(status, 401, "{path}: {answer}");
                    assert_eq!(state(), before, "{path} committed after Forget pairing");
                    assert!(rx.try_recv().is_err(), "{path} was announced");
                } else {
                    assert_eq!(status, kept, "{path}: {answer}");
                    assert_ne!(state(), before, "{path} did not write at all");
                }
            }
        }

        // The window is not a paired client. Its save goes through.
        let db = paired_db(&pairing);
        let (port, _rx) = serve(&db);
        let mut stream = begin(port, "/workspace", &window, &workspace);
        forget_pairing(&db);
        stream.write_all(workspace.as_bytes()).unwrap();
        assert_eq!(read_http(stream).0, 204);
    }

    #[test]
    fn each_launch_makes_its_own_window_token() {
        let (one, two) = (Launch::new(1).unwrap(), Launch::new(1).unwrap());
        assert_ne!(one.id, two.id);
        assert_ne!(one.id, one.window_token, "the public id is not the token");
        let (one, two) = (one.window_token, two.window_token);
        for token in [&one, &two] {
            assert_eq!(token.len(), 64);
            assert!(token.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }
        assert_ne!(one, two);
        // An empty expected token must not be opened by an empty or missing one.
        for presented in [None, Some(""), Some("Bearer "), Some("Bearer x")] {
            assert!(!crate::service::bearer_matches("", presented));
        }
    }

    fn exchange(
        port: u16,
        method: &str,
        path: &str,
        origin: Option<&str>,
        host: Option<&str>,
        write: Option<&str>,
        authorization: Option<&str>,
        body: Option<&str>,
    ) -> (u16, String, String) {
        let body = body.unwrap_or("");
        let host = host.unwrap_or("127.0.0.1");
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(origin) = origin {
            head.push_str(&format!("Origin: {origin}\r\n"));
        }
        if method == "PUT" {
            head.push_str("Content-Type: application/json\r\n");
        }
        if let Some(write) = write {
            head.push_str(&format!("X-Orbiter-Write: {write}\r\n"));
        }
        if let Some(authorization) = authorization {
            head.push_str(&format!("Authorization: Bearer {authorization}\r\n"));
        }
        head.push_str("\r\n");
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body.as_bytes()).unwrap();
        read_http(stream)
    }

    fn read_http(mut stream: std::net::TcpStream) -> (u16, String, String) {
        use std::io::Read;
        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        let mut header_end = None;
        while header_end.is_none() {
            let read = stream.read(&mut tmp).expect("read headers");
            assert_ne!(read, 0, "the server closed before the headers");
            buf.extend_from_slice(&tmp[..read]);
            header_end = buf
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .map(|pos| pos + 4);
        }
        let header_end = header_end.unwrap();
        let headers = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
        let status: u16 = headers
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let length = headers.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        });
        if let Some(length) = length {
            while buf.len() < header_end + length {
                let read = stream.read(&mut tmp).expect("read body");
                if read == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..read]);
            }
        }
        let body = String::from_utf8_lossy(&buf[header_end..]).to_string();
        (status, headers, body)
    }
}
