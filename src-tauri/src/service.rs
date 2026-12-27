//! Loopback companion service. The browser extension posts saved conversations straight into Orbiter,
//! and a local MCP client reads the index and queues renames on the same port.
//!
//! URL clients speak Streamable HTTP: one JSON-RPC object per `POST /mcp`, answered as JSON.
//! `GET /mcp` is 405. There is no event stream. The address is `http://127.0.0.1:<port>/mcp`.
//!
//! The process binds `127.0.0.1` only. Writes, search, MCP, and the rename queue need the pairing token.
//! A web-page `Origin` is refused even with that token, so a page that discovers the port cannot
//! use it. `GET /pair` hands the token out only during a short window the user opens from
//! Preferences. Firefox's extension requests often arrive with no `Origin`; the token is what
//! authorises them, which is also how Claude Desktop's HTTP client is authorised.

use crate::handoff::{Handoffs, Placed, Queued};
use crate::index;
use crate::install_page;
use crate::providers;
use crate::Database;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Header, Method, Request, Response, Server};

/// The first free port is used. The extension probes the same list, so the two stay in step.
pub const PORTS: &[u16] = &[41479, 41480, 41481, 41482, 41483];
/// Not `0.0.0.0` and not the LAN address. MCP and the rename queue are local.
pub const BIND_HOST: &str = "127.0.0.1";
/// How long `GET /pair` will hand out the token after the user asks for it.
const PAIRING_WINDOW: Duration = Duration::from_secs(60);
/// A finished import may name every id it read in one sweep. The extension stops at 200 pages of
/// 100. `chatgpt-<uuid>` plus JSON quoting is 47 bytes, and 20_000 of those are 940_065. One
/// mebibyte covers that list. The old 256 KiB cap rejected a 6_000-chat sweep and left deletions
/// unapplied.
const MAX_BODY: usize = 1024 * 1024;

pub struct Service {
    pub port: u16,
    token: Mutex<String>,
    pair_until: Mutex<Option<Instant>>,
    voice: bridge::Bridge,
    handoffs: Handoffs,
}

#[derive(Serialize, Clone)]
pub struct PairedClient {
    origin: String,
    label: String,
    /// The browser Orbiter Link reported (`{ "name" }` on the `browser` query).
    /// A rename changes `label` only. Before a report arrives this is the coarse
    /// name pairing used (`Chrome or Edge`, or a user-agent guess).
    kind: String,
    paired_at: i64,
    /// The last extension call from this browser, or the pairing time when none has followed.
    last_seen: i64,
}

#[derive(Serialize)]
pub struct ServiceInfo {
    port: u16,
    /// Seconds left in the pairing window; 0 when it is closed.
    pairing_seconds: u64,
    paired: Vec<PairedClient>,
}

type Reply = Response<std::io::Cursor<Vec<u8>>>;

/// Creates the service tables and returns this installation's token, generating it on first run.
pub fn prepare(db: &Connection) -> rusqlite::Result<String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS service (id INTEGER PRIMARY KEY CHECK (id = 1), token TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS paired (origin TEXT PRIMARY KEY, label TEXT NOT NULL, paired_at INTEGER NOT NULL, last_seen INTEGER NOT NULL DEFAULT 0);",
    )?;
    ensure_paired_kind(db)?;
    ensure_paired_last_seen(db)?;
    if let Some(token) = db
        .query_row("SELECT token FROM service WHERE id = 1", [], |row| {
            row.get::<_, String>(0)
        })
        .optional()?
    {
        return Ok(token);
    }
    // SQLite seeds its PRNG from the OS, so the token needs no extra random-number dependency.
    let token: String = db.query_row("SELECT lower(hex(randomblob(32)))", [], |row| row.get(0))?;
    db.execute("INSERT INTO service (id, token) VALUES (1, ?1)", [&token])?;
    Ok(token)
}

/// Older databases stored only the display label. `kind` is the detected browser and stays put
/// when the label is renamed.
fn ensure_paired_kind(db: &Connection) -> rusqlite::Result<()> {
    let has_kind = {
        let mut statement = db.prepare("PRAGMA table_info(paired)")?;
        let names: Vec<String> = statement
            .query_map([], |row| row.get(1))?
            .filter_map(Result::ok)
            .collect();
        names.iter().any(|name| name == "kind")
    };
    if !has_kind {
        db.execute(
            "ALTER TABLE paired ADD COLUMN kind TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    db.execute("UPDATE paired SET kind = label WHERE kind = ''", [])?;
    Ok(())
}

/// Older databases recorded only when a browser paired. `last_seen` starts as that time, and
/// moves when that browser calls again. A zero is not a real sighting.
fn ensure_paired_last_seen(db: &Connection) -> rusqlite::Result<()> {
    let has_seen = {
        let mut statement = db.prepare("PRAGMA table_info(paired)")?;
        let names: Vec<String> = statement
            .query_map([], |row| row.get(1))?
            .filter_map(Result::ok)
            .collect();
        names.iter().any(|name| name == "last_seen")
    };
    if !has_seen {
        db.execute(
            "ALTER TABLE paired ADD COLUMN last_seen INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    db.execute(
        "UPDATE paired SET last_seen = paired_at WHERE last_seen = 0 AND paired_at > 0",
        [],
    )?;
    Ok(())
}

/// The name shown in Preferences. It does not grant access; the pairing token does.
pub fn rename_paired(db: &Connection, origin: &str, label: &str) -> Result<(), String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 40 {
        return Err("Name the browser with 1 to 40 characters.".into());
    }
    if label.chars().any(char::is_control) {
        return Err("That name has a character a browser name cannot use.".into());
    }
    let changed = db
        .execute(
            "UPDATE paired SET label = ?1 WHERE origin = ?2",
            rusqlite::params![label, origin],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("That browser is not paired.".into());
    }
    Ok(())
}

/// Binds the first free port in [`PORTS`] and serves it on its own thread.
pub fn start(app: &AppHandle, token: String) -> Result<Arc<Service>, String> {
    let (server, port) = PORTS
        .iter()
        .find_map(|port| Server::http((BIND_HOST, *port)).ok().map(|s| (s, *port)))
        .ok_or("Every port in the Orbiter range is already in use.")?;
    let service = Arc::new(Service {
        port,
        token: Mutex::new(token),
        pair_until: Mutex::new(None),
        voice: Default::default(),
        handoffs: Default::default(),
    });
    let handle = app.clone();
    let shared = service.clone();
    serve(
        Arc::new(server),
        service.clone(),
        move |request, generation| respond(&handle, &shared, request, generation),
    )?;
    Ok(service)
}

const LANE_CAPACITY: usize = 32;

const RESPONSE_WORKERS: usize = 4;
const RESPONSE_CAPACITY: usize = 8;

struct ResponseWorker {
    tx: std::sync::mpsc::SyncSender<(Request, Reply)>,
    pending: Arc<std::sync::atomic::AtomicUsize>,
    peer: Option<std::net::SocketAddr>,
}

/// Keep stop and overload writes separate. A pipelined connection should wait
/// on only one writer, leaving other writers free for independent clients.
struct Responders(Vec<ResponseWorker>);

impl Responders {
    fn start(name: &str) -> Result<Self, String> {
        let mut workers = Vec::new();
        for i in 0..RESPONSE_WORKERS {
            let (tx, rx) = std::sync::mpsc::sync_channel::<(Request, Reply)>(RESPONSE_CAPACITY);
            let pending = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let outstanding = pending.clone();
            std::thread::Builder::new()
                .name(format!("{name}-{i}"))
                .spawn(move || {
                    for (request, reply) in rx {
                        let _ = request.respond(reply);
                        outstanding.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                    }
                })
                .map_err(|e| e.to_string())?;
            workers.push(ResponseWorker {
                tx,
                pending,
                peer: None,
            });
        }
        Ok(Self(workers))
    }

    fn submit(&mut self, request: Request, reply: Reply) {
        use std::sync::atomic::Ordering::Relaxed;
        use std::sync::mpsc::TrySendError::{Disconnected, Full};
        let peer = request.remote_addr().copied();
        let worker = self
            .0
            .iter_mut()
            .min_by_key(|worker| {
                let n = worker.pending.load(Relaxed);
                if n > 0 && worker.peer == peer {
                    0
                } else {
                    n + 1
                }
            })
            .expect("fixed response pool");
        worker.peer = peer;
        worker.pending.fetch_add(1, Relaxed);
        if let Err(Full((request, _)) | Disconnected((request, _))) =
            worker.tx.try_send((request, reply))
        {
            worker.pending.fetch_sub(1, Relaxed);
            // Preserve the request's position in the HTTP/1.1 pipeline. Dropping
            // the writer would let the next reply masquerade as this one.
            // tiny_http filters Connection from Response::add_header, so write
            // the terminal response directly, only at the pool's hard limit.
            use std::io::Write;
            let mut writer = request.into_writer();
            let _ = writer.write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\nCache-Control: no-store\r\n\r\n",
            ).and_then(|()| writer.flush());
        }
    }
}

fn serve(
    server: Arc<Server>,
    service: Arc<Service>,
    respond: impl Fn(&mut Request, u64) -> Reply + Send + Clone + 'static,
) -> Result<(), String> {
    // Keep body reads, native dialogs and index work off the accept and stop paths.
    let lane = |name: &str, mut writers: Option<Responders>| {
        let (tx, rx) = std::sync::mpsc::sync_channel(LANE_CAPACITY);
        let respond = respond.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                for (mut request, generation) in rx {
                    let reply = respond(&mut request, generation);
                    if let Some(pool) = &mut writers {
                        pool.submit(request, reply);
                    } else {
                        let _ = request.respond(reply);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(tx)
    };
    let ordinary = lane("orbit-index", None)?;
    let pairing = lane("orbit-pair", None)?;
    let voice = lane("orbit-voice", None)?;
    let stop = lane("orbit-stop", Some(Responders::start("orbit-stop-write")?))?;
    let mut reject = Responders::start("orbit-reject")?;
    std::thread::Builder::new()
        .name("orbit-service".into())
        .spawn(move || loop {
            match server.recv() {
                Ok(request) => {
                    let path = request.url().split('?').next().unwrap_or_default();
                    let lane = match path {
                        "/pair" => &pairing,
                        "/voice/stop"
                            if matches!(request.method(), Method::Post | Method::Options) =>
                        {
                            &stop
                        }
                        p if p.starts_with("/voice/") => &voice,
                        _ => &ordinary,
                    };
                    // A queued listen or intent must not restart a stopped session.
                    let generation = service.voice.generation();
                    if let Err(failure) = lane.try_send((request, generation)) {
                        use std::sync::mpsc::TrySendError::{Disconnected, Full};
                        let (Full((request, _)) | Disconnected((request, _))) = failure;
                        reject.submit(request, error(503, "Service busy.", None));
                    }
                }
                Err(error) => {
                    eprintln!("Companion service stopped: {error}");
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn pairing_window() -> Duration {
    // The E2E harness opens pairing at launch and then starts Chrome. Sixty seconds is
    // the user-facing window; the harness is allowed a longer one so a slow runner
    // does not close pairing before Link asks.
    if std::env::var("ORBITER_E2E_PAIR").ok().as_deref() == Some("1") {
        Duration::from_secs(300)
    } else {
        PAIRING_WINDOW
    }
}

pub fn open_pairing(service: &Service) -> u64 {
    let window = pairing_window();
    *service
        .pair_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + window);
    window.as_secs()
}

pub fn close_pairing(service: &Service) {
    *service
        .pair_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
}

fn pairing_seconds(service: &Service) -> u64 {
    service
        .pair_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .and_then(|until| until.checked_duration_since(Instant::now()))
        .map(|left| left.as_secs() + 1)
        .unwrap_or(0)
}

pub fn info(app: &AppHandle, service: &Service) -> ServiceInfo {
    ServiceInfo {
        port: service.port,
        pairing_seconds: pairing_seconds(service),
        paired: paired_clients(app),
    }
}

/// The loopback MCP address a URL client pastes. The pairing token is not part of it.
pub fn mcp_url(port: u16) -> Result<String, String> {
    if !PORTS.contains(&port) {
        return Err(format!(
            "Orbiter has no companion on port {port}, so there is no MCP URL to copy."
        ));
    }
    Ok(format!("http://{BIND_HOST}:{port}/mcp"))
}

#[derive(Serialize)]
pub struct McpLink {
    url: String,
    /// `mcpServers` JSON for a Streamable HTTP client. The pairing token is in the
    /// `Authorization` header because the user asked to copy the connection. Nothing writes this
    /// string to a file.
    connection: String,
}

/// What Preferences copies. The URL has no token. The connection JSON has the bearer token,
/// and only because this is the explicit copy.
pub fn mcp_link(service: &Service) -> Result<McpLink, String> {
    let url = mcp_url(service.port)?;
    let token = service
        .token
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    Ok(McpLink {
        url: url.clone(),
        connection: connection_json(&url, &token)?,
    })
}

fn connection_json(url: &str, token: &str) -> Result<String, String> {
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Orbiter's pairing token is missing, so the connection was not copied.".into());
    }
    if url.contains(token) {
        return Err(
            "The MCP URL would have contained the pairing token, so it was not copied.".into(),
        );
    }
    // The port is whichever companion is listening now. A client that keeps this JSON after
    // Orbiter moves to another port sends the token to whatever answers the old one. The URL is
    // copied again from Preferences; it is not stored here.
    let value = serde_json::json!({
        "mcpServers": {
            "Orbiter": {
                "url": url,
                "headers": { "Authorization": format!("Bearer {token}") }
            }
        }
    });
    serde_json::to_string_pretty(&value)
        .map_err(|error| format!("Could not build the MCP connection: {error}"))
}

fn paired_clients(app: &AppHandle) -> Vec<PairedClient> {
    let state: State<Database> = app.state();
    let Ok(db) = state.0.lock() else {
        return Vec::new();
    };
    let mut statement = match db.prepare(
        "SELECT origin, label, kind, paired_at, last_seen FROM paired ORDER BY paired_at DESC",
    ) {
        Ok(statement) => statement,
        Err(_) => return Vec::new(),
    };
    let rows = statement.query_map([], |row| {
        Ok(PairedClient {
            origin: row.get(0)?,
            label: row.get(1)?,
            kind: row.get(2)?,
            paired_at: row.get(3)?,
            last_seen: row.get(4)?,
        })
    });
    rows.map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// Rotating the token is how a user revokes a browser, or a copied MCP connection, they no
/// longer trust: every holder of the old token stops until it pairs or copies again.
pub fn rotate_token(app: &AppHandle) -> Result<(), String> {
    // The token lock is taken before the database, which is the same order pairing uses.
    // MCP must not invert it: auth runs before the database lock, in `prepare_mcp`.
    // Closing the window while the lock is held means a pairing request cannot observe an open
    // window and then read the token this rotation is about to install.
    let held: State<Option<Arc<Service>>> = app.state();
    let service = held.inner().as_ref().cloned();
    let mut token_guard = service
        .as_ref()
        .map(|service| service.token.lock().unwrap_or_else(PoisonError::into_inner));
    if let Some(service) = service.as_ref() {
        close_pairing(service);
    }
    let state: State<Database> = app.state();
    let db = state.0.lock().map_err(|e| e.to_string())?;
    let token: String = db
        .query_row("SELECT lower(hex(randomblob(32)))", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    db.execute("UPDATE service SET token = ?1 WHERE id = 1", [&token])
        .map_err(|e| e.to_string())?;
    db.execute("DELETE FROM paired", [])
        .map_err(|e| e.to_string())?;
    drop(db);
    if let Some(guard) = token_guard.as_mut() {
        **guard = token;
        if let Some(service) = service.as_ref() {
            service.voice.revoke(app);
            service.handoffs.clear();
        }
    }
    Ok(())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

/// Only a browser extension may talk to the service. Chrome ids are lowercase letters; Firefox
/// uses a UUID, optionally brace-wrapped.
fn is_extension_origin(origin: &str) -> bool {
    let id = match origin
        .strip_prefix("chrome-extension://")
        .or_else(|| origin.strip_prefix("moz-extension://"))
    {
        Some(id) => id,
        None => return false,
    };
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '{' | '}'))
}

/// Who is on the other end.
///
/// A web page cannot suppress its `Origin`: browsers always set one on a cross-origin fetch. A
/// browser extension holding the host permission is the opposite case — Firefox treats its requests
/// as privileged and sends no `Origin` at all. So a missing header is the extension's normal shape,
/// while a present one that is not an extension is a page that has no business here.
enum Caller {
    Extension(String),
    /// No `Origin`: an extension with host permission, or a local program. The token is what
    /// authorises it; `GET /pair` is additionally gated on the window the user opened.
    Headless,
    Web,
}

fn caller_of(origin: Option<String>) -> Caller {
    match origin {
        None => Caller::Headless,
        Some(origin) if is_extension_origin(&origin) => Caller::Extension(origin),
        Some(_) => Caller::Web,
    }
}

impl Caller {
    /// The origin to echo back. Nothing is echoed to a caller that sent none, because no browser
    /// CORS check is running for it.
    fn cors(&self) -> Option<&str> {
        match self {
            Caller::Extension(origin) => Some(origin),
            _ => None,
        }
    }
}

fn label_for(origin: &str) -> &'static str {
    if origin.starts_with("moz-extension://") {
        "Firefox"
    } else {
        "Chrome or Edge"
    }
}

/// Only ever used to name a paired browser in Preferences, never to decide access.
fn label_from_agent(agent: Option<&str>) -> &'static str {
    match agent {
        Some(agent) if agent.contains("Edg") => "Edge",
        Some(agent) if agent.contains("Firefox") => "Firefox",
        Some(agent) if agent.contains("Chrome") => "Chrome",
        _ => "A browser",
    }
}

fn json(status: u16, body: String, origin: Option<&str>) -> Reply {
    let mut reply = Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    if let Some(origin) = origin {
        reply = reply
            .with_header(header("Access-Control-Allow-Origin", origin))
            .with_header(header("Vary", "Origin"));
    }
    reply
}

fn html(body: String) -> Reply {
    Response::from_string(body)
        .with_status_code(200)
        .with_header(header("Content-Type", "text/html; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"))
        // Any loopback caller may read this page. It has no token and no workspace content.
        .with_header(header("Access-Control-Allow-Origin", "*"))
}

fn error(status: u16, message: &str, origin: Option<&str>) -> Reply {
    json(
        status,
        serde_json::json!({ "error": message }).to_string(),
        origin,
    )
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or_default()
}

fn respond(
    app: &AppHandle,
    service: &Arc<Service>,
    request: &mut Request,
    generation: u64,
) -> Reply {
    let method = request.method().clone();
    let raw_url = request.url().to_string();
    let (path, query) = match raw_url.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (raw_url, String::new()),
    };
    let value_of = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|header| header.field.equiv(name))
            .map(|header| header.value.as_str().to_string())
    };
    let authorization = value_of("Authorization");
    let agent = value_of("User-Agent");
    let host = value_of("Host");
    let caller = caller_of(value_of("Origin"));
    let allowed = caller.cors().map(str::to_string);
    let origin = allowed.as_deref();

    if method == Method::Options
        && path.starts_with("/voice/")
        && !service.voice.preflight(request, service.port)
    {
        error(403, "Voice pairing required.", None)
    } else if method == Method::Options {
        Response::from_string(String::new())
            .with_status_code(204)
            .with_header(header(
                "Access-Control-Allow-Origin",
                origin.unwrap_or("null"),
            ))
            .with_header(header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"))
            .with_header(header(
                "Access-Control-Allow-Headers",
                "Authorization, Content-Type, Accept, X-Orbiter-Nonce",
            ))
            .with_header(header("Access-Control-Max-Age", "600"))
            .with_header(header("Vary", "Origin"))
    } else {
        let route = route_for(&method, &path);
        if extension_route(&route) && authorized(service, authorization.as_deref()) {
            // `authorized` releases the token lock. Forget pairing takes that lock,
            // then the database, and deletes every paired row. The sighting below
            // holds the database across a fresh token read and the write, so a
            // forget that already committed does not have its row put back.
            let noted = match &caller {
                Caller::Extension(origin) => {
                    note_seen(app, Some(origin), None, &query, authorization.as_deref())
                }
                Caller::Headless => note_seen(
                    app,
                    None,
                    agent.as_deref(),
                    &query,
                    authorization.as_deref(),
                ),
                Caller::Web => Ok(()),
            };
            if let Err(fail) = noted {
                return error(fail.status, &fail.message, origin);
            }
        }
        match route {
            Route::Page => {
                let clients = paired_clients(app);
                let paired = clients.iter().any(|client| {
                    let kind = if client.kind.is_empty() {
                        client.label.as_str()
                    } else {
                        client.kind.as_str()
                    };
                    install_page::matches_paired_label(agent.as_deref(), kind)
                });
                html(install_page::render(agent.as_deref(), paired))
            }
            Route::Health => json(
                200,
                serde_json::json!({ "orbit": true, "version": env!("CARGO_PKG_VERSION") })
                    .to_string(),
                origin,
            ),
            Route::Pair if form_value(&query, "voice") == "1" => {
                bridge::pair(app, service, request, &caller, agent.as_deref(), &query)
            }
            Route::Pair if method == Method::Post => error(400, "Voice pairing required.", origin),
            Route::Pair => match caller {
                Caller::Web => error(403, "A web page cannot pair with Orbiter.", None),
                _ if pairing_seconds(service) == 0 => error(
                    403,
                    "Open Orbiter, go to Preferences and choose Pair a browser, then try again.",
                    origin,
                ),
                ref caller => {
                    // Held across the window check and the token read. Unpairing takes the same
                    // lock before it closes the window and rotates the token, so this request
                    // either returns the token that rotation will revoke, or finds the window
                    // already closed.
                    let token = service.token.lock().unwrap_or_else(PoisonError::into_inner);
                    if pairing_seconds(service) == 0 {
                        error(
                            403,
                            "Open Orbiter, go to Preferences and choose Pair a browser, then try again.",
                            origin,
                        )
                    } else {
                        match remember_paired(app, caller, agent.as_deref(), &query) {
                            Err(fail) => error(fail.status, &fail.message, origin),
                            Ok(()) => json(
                                200,
                                serde_json::json!({ "token": token.clone() }).to_string(),
                                origin,
                            ),
                        }
                    }
                }
            },
            Route::Search => {
                if !loopback_host(host.as_deref()) {
                    error(403, "Orbiter only answers search on 127.0.0.1.", None)
                } else {
                    match caller {
                        Caller::Web => error(403, "A web page cannot read Orbiter.", None),
                        _ if !authorized(service, authorization.as_deref()) => {
                            error(401, "Pair this browser with Orbiter first.", origin)
                        }
                        _ => search_chats(app, &query, origin),
                    }
                }
            }
            Route::VoiceStatus | Route::VoiceStop | Route::Voice(_) => {
                bridge::reply(app, service, route, request, generation)
            }
            Route::Apps => {
                if !loopback_host(host.as_deref()) {
                    error(403, "Orbiter only answers on 127.0.0.1.", None)
                } else {
                    match caller {
                        Caller::Web => error(403, "A web page cannot read Orbiter.", None),
                        _ if !authorized(service, authorization.as_deref()) => {
                            error(401, "Pair this browser with Orbiter first.", origin)
                        }
                        _ => apps_reply(app, origin),
                    }
                }
            }
            Route::Handle => match gate(
                &caller,
                service,
                authorization.as_deref(),
                host.as_deref(),
                origin,
            ) {
                Err(reply) => reply,
                Ok(()) => browser_handle(app, request, &query, origin),
            },
            Route::Chats => match caller {
                Caller::Web => error(403, "A web page cannot save to Orbiter.", None),
                _ if !authorized(service, authorization.as_deref()) => {
                    error(401, "Pair this browser with Orbiter first.", origin)
                }
                _ => save_chats(app, request, origin),
            },
            Route::McpGet | Route::McpPost => {
                let state: State<Database> = app.state();
                // Auth takes the token lock. Rotation takes that lock and then the database,
                // so the database is acquired only after auth has released the token.
                respond_mcp(service, &state.0, request)
            }
            Route::Renames => match gate(
                &caller,
                service,
                authorization.as_deref(),
                host.as_deref(),
                origin,
            ) {
                Err(reply) => reply,
                Ok(()) => list_renames(app, &request.url().to_string(), origin),
            },
            Route::RenamesClaim => match gate(
                &caller,
                service,
                authorization.as_deref(),
                host.as_deref(),
                origin,
            ) {
                Err(reply) => reply,
                Ok(()) => claim_rename(app, request, origin),
            },
            Route::RenamesResult => match gate(
                &caller,
                service,
                authorization.as_deref(),
                host.as_deref(),
                origin,
            ) {
                Err(reply) => reply,
                Ok(()) => report_rename(app, request, origin),
            },
            Route::PrimesClaim | Route::PrimesResult => {
                let (reply, placed) = respond_prime(
                    service,
                    matches!(route, Route::PrimesClaim),
                    &caller,
                    authorization.as_deref(),
                    host.as_deref(),
                    request,
                );
                if let Some(placed) = placed {
                    let _ = app.emit("prime-result", &placed);
                }
                reply
            }
            Route::Missing => error(404, "Not found.", origin),
        }
    }
}

mod bridge {
    use super::*;
    use crate::session::{Controller, Phase, Session, SessionKind, StopReason};
    use crate::voice::intent::{self, Hit, MemoryIndex, SearchQuery};
    use crate::voice_host::{window_link, VoiceHost};
    use serde::Deserialize;
    use serde_json::{json, Value};

    // v1 uses one command per session. GET /voice/commands is a snapshot.
    // Claim with {version, session_id, command_id} before acting, then POST
    // the same fields plus ok to /result. A lost response is never retried.
    const TTL: Duration = Duration::from_secs(10);
    const GRACE: Duration = Duration::from_millis(800);
    const LISTEN: Duration = Duration::from_secs(15);

    pub(super) enum Action {
        Intent,
        Listen,
        Events,
        Commands,
        Claim,
        Result,
    }

    #[derive(Default)]
    pub(super) struct Bridge {
        state: Mutex<StateData>,
        // Acquire before state. Only desktop dispatch, stop and revocation use
        // this gate, so polling, inference and the listener never wait on launch.
        launch: Mutex<()>,
    }

    struct Grant {
        origin: String,
        bearer: String,
        response_key: String,
    }

    #[derive(Default)]
    struct StateData {
        grant: Option<Grant>,
        generation: u64,
        command: Option<Command>,
        listening: Option<u64>,
    }

    impl Bridge {
        pub(super) fn preflight(&self, request: &Request, port: u16) -> bool {
            identity(request, port).is_some_and(|origin| {
                self.lock()
                    .grant
                    .as_ref()
                    .is_some_and(|grant| grant.origin == origin)
            })
        }
        pub(super) fn generation(&self) -> u64 {
            self.lock().generation
        }
        fn lock(&self) -> std::sync::MutexGuard<'_, StateData> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }
        fn launch_guard(&self) -> std::sync::MutexGuard<'_, ()> {
            self.launch.lock().unwrap_or_else(PoisonError::into_inner)
        }

        pub(super) fn revoke(&self, app: &AppHandle) {
            let _launch = self.launch_guard();
            let mut state = self.lock();
            state.grant = None;
            state.generation += 1;
            if let Some(host) = app.try_state::<VoiceHost>() {
                if let Some(cmd) = state.command.take() {
                    host.controller.end(&cmd.session, StopReason::UserInput);
                }
                if state
                    .listening
                    .take()
                    .is_some_and(|id| listening(&host, id))
                {
                    host.stop(StopReason::UserInput);
                }
            }
        }
    }

    /// The window's own connection. Refuses rather than waiting on a save in progress.
    struct WindowIndex(AppHandle);

    impl WindowIndex {
        fn with<T>(
            &self,
            read: impl FnOnce(&Connection) -> Result<T, String>,
        ) -> Result<T, String> {
            let db = self.0.state::<Database>();
            let conn = db.0.try_lock().map_err(|_| "The index is busy.")?;
            read(&conn)
        }
    }

    impl MemoryIndex for WindowIndex {
        fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String> {
            self.with(|conn| crate::voice::memory::search(conn, query))
        }

        fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String> {
            self.with(|conn| crate::voice::memory::lookup_url(conn, url))
        }
    }

    fn confirm(message: String) -> bool {
        rfd::MessageDialog::new()
            .set_title("Orbiter voice")
            .set_description(message)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }

    fn unique<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
        let mut values = request.headers().iter().filter(|h| h.field.equiv(name));
        let value = values.next()?.value.as_str();
        values.next().is_none().then_some(value)
    }

    fn identity(request: &Request, port: u16) -> Option<&str> {
        let origin = unique(request, "Origin")?;
        (is_extension_origin(origin)
            && unique(request, "Host") == Some(format!("{BIND_HOST}:{port}").as_str())
            && request.remote_addr()?.ip().is_loopback())
        .then_some(origin)
    }

    // POST /pair?voice=1 (legacy GET), only inside the native pairing window. The voice bearer is
    // process-local, bound to one extension and independent of the shared index token.
    pub(super) fn pair(
        app: &AppHandle,
        service: &Service,
        request: &Request,
        caller: &Caller,
        agent: Option<&str>,
        query: &str,
    ) -> Reply {
        let Some(origin) = identity(request, service.port) else {
            return error(403, "Extension required.", None);
        };
        let prompt = format!(
            "Allow {origin} to control voice, search and receive browser commands? \
             Orbiter may open unclaimed service links on the desktop after 800 ms. \
             This replaces any previous voice pairing. Listening requires separate approval."
        );
        if pairing_seconds(service) == 0 || !confirm(prompt) {
            return error(403, "Voice pairing denied.", Some(origin));
        }
        let token = service.token.lock().unwrap_or_else(PoisonError::into_inner);
        if pairing_seconds(service) == 0 {
            return error(403, "Pairing closed.", Some(origin));
        }
        if let Err(fail) = remember_paired(app, caller, agent, query) {
            return error(fail.status, &fail.message, Some(origin));
        }
        let Ok((secret, response_key)) = Connection::open_in_memory().and_then(|db| {
            db.query_row(
                "SELECT lower(hex(randomblob(32))), lower(hex(randomblob(32)))",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
        }) else {
            return error(503, "Voice pairing unavailable.", Some(origin));
        };
        service.voice.revoke(app);
        service.voice.lock().grant = Some(Grant {
            origin: origin.to_owned(),
            bearer: secret.clone(),
            response_key: response_key.clone(),
        });
        json(
            200,
            json!({"token":*token,"voice_token":secret,"response_key":response_key,"version":1})
                .to_string(),
            Some(origin),
        )
    }

    #[derive(Serialize, Deserialize, Clone)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Payload {
        #[serde(rename = "open_item", alias = "open")]
        Open {
            url: String,
        },
        #[serde(rename = "focus_item", alias = "focus")]
        Focus {
            url: String,
        },
        ShowResults {
            ids: Vec<String>,
        },
        // The requesting extension retains the text under this opaque reference.
        // Neither a transcript nor a submit flag can enter the queue.
        InsertText {
            ref_id: u64,
        },
    }

    impl Payload {
        fn desktop_url(&self) -> Option<&str> {
            match self {
                Self::Open { url } | Self::Focus { url } => Some(url),
                Self::InsertText { .. } | Self::ShowResults { .. } => None,
            }
        }
        fn valid(&self) -> bool {
            if let Self::ShowResults { ids } = self {
                return ids.len() <= intent::HIT_LIMIT
                    && ids.iter().all(|id| {
                        !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
                    });
            }
            self.desktop_url().is_none_or(|url| {
                url.len() <= 2048
                    && url.trim() == url
                    && !url.chars().any(char::is_control)
                    && providers::validate_official_url(url).is_ok()
            })
        }
    }

    #[derive(PartialEq, Eq, Debug, Clone, Copy)]
    enum Owner {
        Extension,
        Desktop,
    }

    struct Command {
        session: Session,
        created: Instant,
        payload: Payload,
        owner: Option<Owner>,
    }

    impl Command {
        fn live(&self, id: u64, now: Instant) -> bool {
            self.session.id.0 == id
                && !self.session.token.is_cancelled()
                && now.duration_since(self.created) < TTL
        }
        fn wire(&self) -> Value {
            let id = self.session.id.0;
            json!({
                "version":1, "session_id":id, "command_id":id,
                "payload":self.payload, "submit":false,
                "expires_in_ms":TTL.saturating_sub(self.created.elapsed()).as_millis()
            })
        }
        // Called only under Bridge's lock. Ownership is terminal even on lost replies.
        fn claim(&mut self, id: u64, owner: Owner, now: Instant) -> bool {
            if !self.live(id, now) || self.owner.is_some() {
                return false;
            }
            if owner == Owner::Desktop
                && (now.duration_since(self.created) < GRACE
                    || self.payload.desktop_url().is_none())
            {
                return false;
            }
            self.owner = Some(owner);
            true
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Receipt {
        version: u8,
        session_id: u64,
        command_id: u64,
        ok: Option<bool>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Intent {
        version: u8,
        text: Option<String>,
        command: Option<Payload>,
    }

    fn body<T: serde::de::DeserializeOwned>(request: &mut Request) -> Option<T> {
        let len = request.body_length().filter(|n| *n > 0 && *n <= 8192)?;
        let mut bytes = vec![0; len];
        request.as_reader().read_exact(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    // If stop wins, the command is gone. If launch wins, stop cannot acknowledge
    // cancellation until the OS dispatch has returned. Never hold state across I/O.
    fn launch_desktop(
        bridge: &Bridge,
        id: u64,
        open: impl FnOnce(String) -> Result<(), String>,
    ) -> Option<StopReason> {
        let _launch = bridge.launch_guard();
        let url = {
            let mut state = bridge.lock();
            let cmd = state.command.as_mut()?;
            if !cmd.claim(id, Owner::Desktop, Instant::now()) {
                return None;
            }
            cmd.payload.desktop_url()?.to_owned()
        };
        Some(match open(url) {
            Ok(()) => StopReason::Finished,
            Err(_) => StopReason::Failed("Desktop open failed.".into()),
        })
    }

    fn enqueue(
        service: Arc<Service>,
        controller: Controller,
        session: Session,
        payload: Payload,
        generation: u64,
    ) -> Result<Value, u16> {
        if !payload.valid() {
            return Err(400);
        }
        let cmd = Command {
            session: session.clone(),
            created: Instant::now(),
            payload,
            owner: None,
        };
        let id = session.id.0;
        let mut state = service.voice.lock();
        if state.generation != generation || !controller.is_live(&session) {
            return Err(410);
        }
        state.command = Some(cmd);
        drop(state);
        let worker_controller = controller.clone();
        let current = session.clone();
        controller
            .spawn(&session, move |cancel| {
                if cancel.wait(GRACE).is_err() {
                    return;
                }
                let reason =
                    if let Some(reason) = launch_desktop(&service.voice, id, crate::open_url) {
                        reason
                    } else {
                        let remaining = {
                            let state = service.voice.lock();
                            let Some(cmd) = state.command.as_ref().filter(|c| c.session.id.0 == id)
                            else {
                                return;
                            };
                            TTL.saturating_sub(cmd.created.elapsed())
                        };
                        if cancel.wait(remaining).is_err() {
                            return;
                        }
                        StopReason::Failed("Command expired.".into())
                    };
                let mut state = service.voice.lock();
                if state.command.as_ref().is_some_and(|c| c.session.id.0 == id) {
                    state.command = None;
                    worker_controller.end(&current, reason);
                }
            })
            .map_err(|_| 503u16)?;
        Ok(json!({"version":1,"session_id":id,"command_id":id}))
    }

    fn intent_reply(
        app: &AppHandle,
        service: &Arc<Service>,
        controller: &Controller,
        generation: u64,
        input: Intent,
    ) -> Result<(u16, Value), u16> {
        let kind = match &input.command {
            Some(Payload::InsertText { .. }) => SessionKind::Dictation,
            _ => SessionKind::VoiceSearch,
        };
        let session = {
            let state = service.voice.lock();
            if state.generation != generation {
                return Err(410);
            }
            controller.begin(kind).map_err(|_| 409u16)?
        };
        controller.set_phase(&session, Phase::Working);
        let resolve = || {
            let payload = match (input.command, input.text) {
                (Some(command), None) => command,
                (None, Some(text)) if text.len() <= 2048 && !text.trim().is_empty() => {
                    let handle = app.clone();
                    let worker = controller
                        .spawn(&session, move |cancel| {
                            cancel.check().ok()?;
                            // The paired browser cannot open Drive, so it never unlocks the screen.
                            let host = intent::Host {
                                memory: Some(Arc::new(WindowIndex(handle))),
                                drive: false,
                            };
                            Some(intent::resolve(&text, &host))
                        })
                        .map_err(|_| 503u16)?;
                    use crate::session::Outcome;
                    match worker.join(Duration::from_secs(2)) {
                        Outcome::Done(Some(intent::Outcome::Open { hit, browser: None })) => {
                            Payload::Open { url: hit.url }
                        }
                        Outcome::Done(Some(intent::Outcome::Search {
                            hits,
                            prompt,
                            browser: None,
                            ..
                        })) if prompt.is_empty() => Payload::ShowResults {
                            ids: hits
                                .into_iter()
                                .take(intent::HIT_LIMIT)
                                .map(|hit| hit.id)
                                .collect(),
                        },
                        Outcome::Done(Some(
                            intent::Outcome::ZeroHits { .. } | intent::Outcome::NoSavedChats { .. },
                        )) => Payload::ShowResults { ids: vec![] },
                        Outcome::Cancelled => return Err(410),
                        Outcome::Pending
                        | Outcome::Done(None)
                        | Outcome::Done(Some(intent::Outcome::IndexError { .. })) => {
                            return Err(503)
                        }
                        // Anything with a prompt lands here too. The queue carries no text, and
                        // opening the page without the prompt would look like it was typed. So does
                        // a named browser: whichever browser claims the command opens it.
                        _ => return Err(422),
                    }
                }
                _ => return Err(400),
            };
            enqueue(
                service.clone(),
                controller.clone(),
                session.clone(),
                payload,
                generation,
            )
            .map(|value| (202, value))
        };
        let result = resolve();
        if result.is_err() {
            controller.end(&session, StopReason::Failed("Voice intent failed.".into()));
        }
        result
    }

    fn authorize_listen(
        bridge: &Bridge,
        host: &VoiceHost,
        generation: u64,
        confirm: impl FnOnce() -> bool,
    ) -> Result<(), u16> {
        if host.controller.snapshot().active.is_some() {
            return Err(409);
        }
        if !host.consent().allows_mic() || !confirm() || !host.consent().allows_mic() {
            return Err(403);
        }
        // A native prompt can outlive the pairing or a concurrent stop.
        if bridge.generation() != generation {
            return Err(410);
        }
        if host.controller.snapshot().active.is_some() {
            return Err(409);
        }
        Ok(())
    }

    fn listen(
        app: &AppHandle,
        service: &Arc<Service>,
        host: &VoiceHost,
        origin: &str,
        generation: u64,
    ) -> Result<(u16, Value), u16> {
        authorize_listen(&service.voice, host, generation, || {
            confirm(format!(
                "Allow {origin} to start the microphone now for up to 15 seconds?"
            ))
        })?;
        let link = window_link(app);
        let start = Instant::now();
        let status = host.edge(crate::os::Edge::Pressed, &link).map_err(|_| {
            if host.controller.snapshot().active.is_some() {
                409u16
            } else {
                503u16
            }
        })?;
        let id = status.session.filter(|_| status.listening).ok_or(410u16)?;
        {
            let mut state = service.voice.lock();
            if state.generation != generation {
                if listening(host, id) {
                    host.stop(StopReason::UserInput);
                }
                return Err(410);
            }
            state.listening = Some(id);
        }
        let handle = app.clone();
        let shared = service.clone();
        if std::thread::Builder::new()
            .name("orbit-listen-cap".into())
            .spawn(move || {
                let host = handle.state::<VoiceHost>();
                while listening(&host, id) && start.elapsed() < LISTEN {
                    std::thread::sleep(
                        Duration::from_millis(50).min(LISTEN.saturating_sub(start.elapsed())),
                    );
                }
                let mut state = shared.voice.lock();
                if state.listening == Some(id) {
                    state.listening = None;
                    if listening(&host, id) {
                        host.stop(StopReason::Indicator);
                        drop(state);
                        window_link(&handle).status(host.status());
                    }
                }
            })
            .is_err()
        {
            if listening(host, id) {
                host.stop(StopReason::Indicator);
            }
            return Err(503);
        }
        link.status(host.status());
        Ok((202, json!({"version":1,"session_id":id})))
    }

    fn listening(host: &VoiceHost, id: u64) -> bool {
        matches!(host.controller.snapshot().active,Some((sid,_,Phase::Listening)) if sid.0==id)
    }

    fn authenticate(bridge: &Bridge, request: &Request, port: u16) -> Result<(u64, String), u16> {
        let origin = identity(request, port).ok_or(403u16)?;
        let bearer = presented_bearer(unique(request, "Authorization")).ok_or(401u16)?;
        let state = bridge.lock();
        let grant = state
            .grant
            .as_ref()
            .filter(|g| g.origin == origin)
            .ok_or(403u16)?;
        if !token_matches(grant.bearer.as_bytes(), bearer.as_bytes()) {
            return Err(401);
        }
        Ok((state.generation, grant.response_key.clone()))
    }

    // The bearer goes over loopback on every request. Only the pairing response
    // shares this independent key. Bind the exact JSON to a fresh client challenge.
    fn response_proof(key: &str, path: &str, nonce: &str, body: &str) -> String {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use ring::hmac;
        let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
        let message = format!("{path}\n{nonce}\n{body}");
        STANDARD.encode(hmac::sign(&key, message.as_bytes()).as_ref())
    }

    fn stop(bridge: &Bridge, host: &VoiceHost, generation: u64) -> Result<(u16, Value), u16> {
        let _launch = bridge.launch_guard();
        let mut state = bridge.lock();
        if state.generation != generation {
            return Err(410);
        }
        state.generation += 1;
        state.command = None;
        state.listening = None;
        let id = host.stop(StopReason::Hotkey);
        Ok((200, json!({"version":1,"stopped":true,"session_id":id})))
    }

    fn receipt(
        bridge: &Bridge,
        controller: &Controller,
        generation: u64,
        input: Receipt,
        claim: bool,
    ) -> Result<(u16, Value), u16> {
        if input.version != 1 || input.session_id != input.command_id || claim == input.ok.is_some()
        {
            return Err(400);
        }
        let mut state = bridge.lock();
        if state.generation != generation {
            return Err(410);
        }
        let cmd = state.command.as_mut().ok_or(410u16)?;
        let now = Instant::now();
        if claim {
            if !cmd.claim(input.session_id, Owner::Extension, now) {
                return Err(410);
            }
            return Ok((200, cmd.wire()));
        }
        if !cmd.live(input.session_id, now) || cmd.owner != Some(Owner::Extension) {
            return Err(410);
        }
        let reason = if input.ok == Some(true) {
            StopReason::Finished
        } else {
            StopReason::Failed("Browser command failed.".into())
        };
        controller.end(&cmd.session, reason);
        state.command = None;
        Ok((200, json!({"ok":true})))
    }

    #[cfg(test)]
    mod tests;

    fn dispatch(
        app: &AppHandle,
        service: &Arc<Service>,
        route: Route,
        request: &mut Request,
        origin: &str,
        generation: u64,
    ) -> Result<(u16, Value), u16> {
        let host = app.try_state::<VoiceHost>().ok_or(503u16)?;
        match route {
            Route::VoiceStop => {
                let stopped = stop(&service.voice, &host, generation)?;
                if let Some(models) = app.try_state::<crate::model_clients::InFlight>() {
                    models.cancel_all();
                }
                window_link(app).status(host.status());
                Ok(stopped)
            }
            Route::VoiceStatus => {
                let status = crate::voice_host::without_speech(host.status());
                let mut value = serde_json::to_value(status).map_err(|_| 503u16)?;
                value["version"] = json!(1);
                value["session_id"] = value["session"].clone();
                Ok((200, value))
            }
            Route::Voice(Action::Events) => {
                let snapshot = crate::voice_host::without_speech(host.status()).snapshot;
                let event = json!({
                    "version":1,
                    "session_id":snapshot.active.map(|a|a.0),
                    "phase":snapshot.active.map(|a|a.2),
                    "listening":snapshot.active.is_some_and(|a|a.2==Phase::Listening),
                    "last_session_id":snapshot.last_stop.as_ref().map(|a|a.0),
                    "last_stop":snapshot.last_stop.map(|(_,reason)|reason),
                });
                Ok((200, json!({"version":1,"events":[event]})))
            }
            Route::Voice(Action::Listen) => listen(app, service, &host, origin, generation),
            Route::Voice(Action::Intent) => {
                let input: Intent = body(request).ok_or(400u16)?;
                if input.version != 1 {
                    return Err(400);
                }
                intent_reply(app, service, &host.controller, generation, input)
            }
            Route::Voice(Action::Commands) => {
                let state = service.voice.lock();
                if state.generation != generation {
                    return Err(410);
                }
                let commands: Vec<_> = state
                    .command
                    .iter()
                    .filter(|c| c.live(c.session.id.0, Instant::now()) && c.owner.is_none())
                    .map(Command::wire)
                    .collect();
                Ok((200, json!({"version":1,"commands":commands})))
            }
            Route::Voice(Action::Claim | Action::Result) => {
                let input: Receipt = body(request).ok_or(400u16)?;
                receipt(
                    &service.voice,
                    &host.controller,
                    generation,
                    input,
                    matches!(route, Route::Voice(Action::Claim)),
                )
            }
            _ => Err(404),
        }
    }

    pub(super) fn reply(
        app: &AppHandle,
        service: &Arc<Service>,
        route: Route,
        request: &mut Request,
        queued: u64,
    ) -> Reply {
        let origin = identity(request, service.port).map(str::to_owned);
        let origin = origin.as_deref();
        let result =
            authenticate(&service.voice, request, service.port).and_then(|(generation, key)| {
                if queued != generation && !matches!(route, Route::VoiceStop) {
                    return Err(410);
                }
                dispatch(
                    app,
                    service,
                    route,
                    request,
                    origin.unwrap_or_default(),
                    generation,
                )
                .map(|(status, value)| (status, value, key))
            });
        match result {
            Ok((status, value, key)) => {
                let body = value.to_string();
                let Some(nonce) = unique(request, "X-Orbiter-Nonce") else {
                    return json(status, body, origin);
                };
                let path = request.url().split('?').next().unwrap_or_default();
                let proof = response_proof(&key, path, nonce, &body);
                json(status, body, origin)
                    .with_header(header("X-Orbiter-Proof", &proof))
                    .with_header(header("Access-Control-Expose-Headers", "X-Orbiter-Proof"))
            }
            Err(status) => error(
                status,
                match status {
                    400 => "Invalid voice v1 request.",
                    401 => "Voice bearer required.",
                    403 => "Voice permission denied.",
                    409 => "Voice is busy.",
                    410 => "Voice session or command no longer available.",
                    422 => "Unresolved voice intent.",
                    _ => "Voice service unavailable.",
                },
                origin,
            ),
        }
    }
}

enum Route {
    Page,
    Health,
    Pair,
    Chats,
    Search,
    Apps,
    Handle,
    McpGet,
    McpPost,
    Renames,
    RenamesClaim,
    RenamesResult,
    PrimesClaim,
    PrimesResult,
    VoiceStatus,
    VoiceStop,
    Voice(bridge::Action),
    Missing,
}

fn route_for(method: &Method, path: &str) -> Route {
    match (method, path) {
        (Method::Get, "/") | (Method::Get, "") => Route::Page,
        (Method::Get, "/health") => Route::Health,
        (Method::Get | Method::Post, "/pair") => Route::Pair,
        (Method::Post, "/chats") => Route::Chats,
        (Method::Get, "/search") => Route::Search,
        (Method::Get, "/apps") => Route::Apps,
        (Method::Post, "/handle") => Route::Handle,
        (Method::Get, "/mcp") => Route::McpGet,
        (Method::Post, "/mcp") => Route::McpPost,
        (Method::Get, "/renames") => Route::Renames,
        (Method::Post, "/renames/claim") => Route::RenamesClaim,
        (Method::Post, "/renames/result") => Route::RenamesResult,
        (Method::Post, "/primes/claim") => Route::PrimesClaim,
        (Method::Post, "/primes/result") => Route::PrimesResult,
        (Method::Get, "/voice/status") => Route::VoiceStatus,
        (Method::Post, "/voice/stop") => Route::VoiceStop,
        (Method::Post, "/voice/intent") => Route::Voice(bridge::Action::Intent),
        (Method::Post, "/voice/listen") => Route::Voice(bridge::Action::Listen),
        (Method::Get, "/voice/events") => Route::Voice(bridge::Action::Events),
        (Method::Get | Method::Post, "/voice/commands") => Route::Voice(bridge::Action::Commands),
        (Method::Post, "/voice/commands/claim") => Route::Voice(bridge::Action::Claim),
        (Method::Post, "/voice/commands/result") => Route::Voice(bridge::Action::Result),
        _ => Route::Missing,
    }
}

/// A DNS name pointed at loopback still arrives with that name in `Host`. MCP and the rename
/// queue refuse it. The install page and `/health` stay as they were: they carry no token.
fn loopback_host(value: Option<&str>) -> bool {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let host = match value.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => value,
    };
    let host = host.trim_matches(|c| c == '[' || c == ']');
    host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost")
}

fn gate(
    caller: &Caller,
    service: &Service,
    authorization: Option<&str>,
    host: Option<&str>,
    origin: Option<&str>,
) -> Result<(), Reply> {
    if !loopback_host(host) {
        return Err(error(
            403,
            "Orbiter only answers MCP and the rename queue on 127.0.0.1.",
            None,
        ));
    }
    match caller {
        Caller::Web => Err(error(
            403,
            "A web page cannot use Orbiter's MCP or rename queue.",
            None,
        )),
        _ if !authorized(service, authorization) => Err(error(
            401,
            "This call needs Orbiter's pairing token. Pair a browser from Preferences, or use `orbiter mcp`, which reads the token locally.",
            origin,
        )),
        _ => Ok(()),
    }
}

/// The address Preferences may open for the install page, and no other loopback URL.
pub fn install_page_url(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw).ok()?;
    if parsed.scheme() != "http" || parsed.host_str() != Some(BIND_HOST) {
        return None;
    }
    let port = parsed.port()?;
    if !PORTS.contains(&port) || parsed.query().is_some() || parsed.fragment().is_some() {
        return None;
    }
    if parsed.path() != "/" && parsed.path() != "" {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(format!("http://{BIND_HOST}:{port}/"))
}

fn read_json(request: &mut Request, origin: Option<&str>) -> Result<serde_json::Value, Reply> {
    if request.body_length().unwrap_or(0) > MAX_BODY {
        return Err(error(413, "That is too much data for one request.", origin));
    }
    let mut body = String::new();
    if request
        .as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_string(&mut body)
        .is_err()
        || body.len() > MAX_BODY
    {
        return Err(error(400, "Could not read that request.", origin));
    }
    serde_json::from_str(&body)
        .map_err(|_| error(400, "Could not read that request as JSON.", origin))
}

fn with_db<T>(
    app: &AppHandle,
    origin: Option<&str>,
    body: impl FnOnce(&rusqlite::Connection) -> Result<T, crate::renames::Fail>,
) -> Result<T, Reply> {
    let state: State<Database> = app.state();
    let db = state
        .0
        .lock()
        .map_err(|_| error(500, "Orbiter could not reach its own storage.", origin))?;
    body(&db).map_err(|fail| error(fail.status, &fail.message, origin))
}

enum PreparedMcp {
    Done(Reply),
    Call {
        message: serde_json::Value,
        origin: Option<String>,
        protocol: Option<String>,
    },
}

/// Checks the caller and the bearer token, and reads the body, before any database lock.
/// `rotate_token` holds the token lock and then waits for the database. Taking the database
/// first and then the token deadlocks the window and the companion.
fn prepare_mcp(service: &Service, request: &mut Request) -> PreparedMcp {
    let method = request.method().clone();
    let raw_url = request.url().to_string();
    let path = raw_url
        .split_once('?')
        .map(|(path, _)| path.to_string())
        .unwrap_or(raw_url);
    let value_of = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|header| header.field.equiv(name))
            .map(|header| header.value.as_str().to_string())
    };
    let host = value_of("Host");
    let authorization = value_of("Authorization");
    let accept = value_of("Accept");
    let protocol = value_of("MCP-Protocol-Version");
    let caller = caller_of(value_of("Origin"));
    let origin = caller.cors().map(str::to_string);
    let origin_ref = origin.as_deref();
    if path != "/mcp" {
        return PreparedMcp::Done(error(404, "Not found.", origin_ref));
    }
    if let Err(reply) = gate(
        &caller,
        service,
        authorization.as_deref(),
        host.as_deref(),
        origin_ref,
    ) {
        return PreparedMcp::Done(reply);
    }
    if method != Method::Post {
        return PreparedMcp::Done(mcp_method_not_allowed(origin_ref));
    }
    if !accepts_mcp_json(accept.as_deref()) {
        return PreparedMcp::Done(error(
            406,
            "Orbiter answers MCP as one JSON object. It does not open an event stream. Send Accept: application/json, text/event-stream.",
            origin_ref,
        ));
    }
    let message = match read_json(request, origin_ref) {
        Ok(message) => message,
        Err(reply) => return PreparedMcp::Done(reply),
    };
    if !message.is_object() {
        return PreparedMcp::Done(error(
            400,
            "Send one JSON-RPC object. Orbiter does not accept a batch.",
            origin_ref,
        ));
    }
    // A notification has no result and does not touch storage. The token lock is already gone.
    if message.get("id").is_none() {
        return PreparedMcp::Done(mcp_accepted(protocol.as_deref()));
    }
    PreparedMcp::Call {
        message,
        origin,
        protocol,
    }
}

fn finish_mcp(
    db: &rusqlite::Connection,
    message: &serde_json::Value,
    origin: Option<&str>,
    protocol: Option<&str>,
) -> Reply {
    match crate::mcp::handle(db, message) {
        None => mcp_accepted(protocol),
        Some(reply) => mcp_json(200, reply.to_string(), origin, protocol),
    }
}

/// Streamable HTTP for `/mcp`. Auth finishes before the database lock is taken. The running
/// app and the loopback tests both come through here.
fn respond_mcp(
    service: &Service,
    db: &Mutex<rusqlite::Connection>,
    request: &mut Request,
) -> Reply {
    match prepare_mcp(service, request) {
        PreparedMcp::Done(reply) => reply,
        PreparedMcp::Call {
            message,
            origin,
            protocol,
        } => {
            let Ok(guard) = db.lock() else {
                return error(
                    500,
                    "Orbiter could not reach its own storage.",
                    origin.as_deref(),
                );
            };
            finish_mcp(&guard, &message, origin.as_deref(), protocol.as_deref())
        }
    }
}

fn accepts_mcp_json(accept: Option<&str>) -> bool {
    let Some(accept) = accept.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    accept.split(',').any(|part| {
        let media = part.split(';').next().unwrap_or("").trim();
        media.eq_ignore_ascii_case("application/json")
            || media.eq_ignore_ascii_case("*/*")
            || media.eq_ignore_ascii_case("application/*")
    })
}

fn mcp_method_not_allowed(origin: Option<&str>) -> Reply {
    error(
        405,
        "Orbiter MCP accepts one JSON-RPC object per POST on 127.0.0.1. There is no event stream. Paste the MCP URL into a Streamable HTTP client, or run `orbiter mcp` for Claude Desktop.",
        origin,
    )
    .with_header(header("Allow", "POST"))
}

fn mcp_accepted(protocol: Option<&str>) -> Reply {
    let mut reply = Response::from_string(String::new()).with_status_code(202);
    if let Some(header) = protocol_header(protocol) {
        reply = reply.with_header(header);
    }
    reply
}

fn mcp_json(status: u16, body: String, origin: Option<&str>, protocol: Option<&str>) -> Reply {
    let mut reply = json(status, body, origin);
    if let Some(header) = protocol_header(protocol) {
        reply = reply.with_header(header);
    }
    reply
}

fn protocol_header(version: Option<&str>) -> Option<Header> {
    let version = version
        .map(str::trim)
        .filter(|version| crate::mcp::PROTOCOL_VERSIONS.contains(version))?;
    Some(header("MCP-Protocol-Version", version))
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == name {
            return Some(value.to_string());
        }
    }
    None
}

fn list_renames(app: &AppHandle, url: &str, origin: Option<&str>) -> Reply {
    let status = query_param(url, "status").filter(|status| !status.is_empty());
    match with_db(app, origin, |db| {
        crate::renames::list(db, status.as_deref())
            .map(|renames| serde_json::json!({ "renames": renames }))
    }) {
        Ok(body) => json(200, body.to_string(), origin),
        Err(reply) => reply,
    }
}

fn claim_rename(app: &AppHandle, request: &mut Request, origin: Option<&str>) -> Reply {
    let body = match read_json(request, origin) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let Some(id) = body["id"].as_str().filter(|id| !id.is_empty()) else {
        return error(400, "Claim needs the rename id.", origin);
    };
    let id = id.to_string();
    match with_db(app, origin, |db| crate::renames::claim(db, &id)) {
        Ok(rename) => json(
            200,
            serde_json::json!({ "rename": rename }).to_string(),
            origin,
        ),
        Err(reply) => reply,
    }
}

fn report_rename(app: &AppHandle, request: &mut Request, origin: Option<&str>) -> Reply {
    let body = match read_json(request, origin) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let Some(id) = body["id"].as_str().filter(|id| !id.is_empty()) else {
        return error(400, "A rename result needs the rename id.", origin);
    };
    let Some(status) = body["status"].as_str().filter(|status| !status.is_empty()) else {
        return error(
            400,
            "A rename result needs a status: applied, skipped, failed, waiting_for_user, or stopped.",
            origin,
        );
    };
    let id = id.to_string();
    let status = status.to_string();
    let reason = body["reason"].as_str().unwrap_or("").to_string();
    let state: State<Database> = app.state();
    let reported = {
        let Ok(db) = state.0.lock() else {
            return error(500, "Orbiter could not reach its own storage.", origin);
        };
        match crate::renames::report(&db, &id, &status, &reason) {
            Ok(reported) => reported,
            Err(fail) => return error(fail.status, &fail.message, origin),
        }
    };
    if let Some(item) = &reported.item {
        let _ = app.emit("chats-added", &vec![item.clone()]);
    }
    json(
        200,
        serde_json::json!({ "rename": reported.rename }).to_string(),
        origin,
    )
}

/// Holds a prompt for Orbiter Link and returns the link that names it. With no paired browser
/// nobody could claim it, so the window is told that instead of waiting.
pub fn hand_off(
    app: &AppHandle,
    service: &Service,
    provider: &str,
    url: &str,
    prompt: &str,
) -> Result<Queued, String> {
    if paired_clients(app).is_empty() {
        return Err("No browser is paired with Orbiter.".into());
    }
    let id: String = {
        let state: State<Database> = app.state();
        let db = state.0.lock().map_err(|e| e.to_string())?;
        db.query_row("SELECT 'ph-' || lower(hex(randomblob(16)))", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?
    };
    service
        .handoffs
        .queue(id, provider, url, prompt, Instant::now())
}

pub fn withdraw_hand_off(service: &Service, id: &str) -> &'static str {
    service.handoffs.withdraw(id, Instant::now())
}

fn respond_prime(
    service: &Service,
    claim: bool,
    caller: &Caller,
    authorization: Option<&str>,
    host: Option<&str>,
    request: &mut Request,
) -> (Reply, Option<Placed>) {
    let origin = caller.cors();
    let refused = |status, message: &str, origin| (error(status, message, origin), None);
    if !loopback_host(host) {
        return refused(403, "Orbiter only hands over a prompt on 127.0.0.1.", None);
    }
    if matches!(caller, Caller::Web) {
        return refused(403, "A web page cannot read a prompt from Orbiter.", None);
    }
    if !authorized(service, authorization) {
        return refused(401, "Pair this browser with Orbiter first.", origin);
    }
    let body = match read_json(request, origin) {
        Ok(body) => body,
        Err(reply) => return (reply, None),
    };
    let Some(id) = body["id"].as_str().filter(|id| !id.is_empty()) else {
        return refused(400, "A prompt handoff needs its id.", origin);
    };
    let now = Instant::now();
    if claim {
        return match service.handoffs.claim(id, now) {
            Some(prime) => (
                json(
                    200,
                    serde_json::json!({ "prime": prime }).to_string(),
                    origin,
                ),
                None,
            ),
            None => refused(404, "That prompt is no longer waiting.", origin),
        };
    }
    let (Some(ok), Some(report)) = (
        body["ok"].as_bool(),
        body["report"].as_str().filter(|text| !text.is_empty()),
    ) else {
        return refused(400, "A prompt result needs ok and a report.", origin);
    };
    match service.handoffs.report(id, ok, report, now) {
        Some(placed) => (json(200, "{}".into(), origin), Some(placed)),
        None => refused(409, "Claim that prompt before reporting on it.", origin),
    }
}

fn presented_bearer(authorization: Option<&str>) -> Option<&str> {
    authorization
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Compared without an early exit so a wrong token leaks nothing through timing.
fn token_matches(expected: &[u8], presented: &[u8]) -> bool {
    presented.len() == expected.len()
        && presented
            .iter()
            .zip(expected)
            .fold(0u8, |differences, (a, b)| differences | (a ^ b))
            == 0
}

fn authorized(service: &Service, authorization: Option<&str>) -> bool {
    let Some(presented) = presented_bearer(authorization) else {
        return false;
    };
    let expected = service.token.lock().unwrap_or_else(PoisonError::into_inner);
    token_matches(expected.as_bytes(), presented.as_bytes())
}

/// A missing header, or an empty expected token, matches nothing.
pub(crate) fn bearer_matches(expected: &str, authorization: Option<&str>) -> bool {
    !expected.is_empty()
        && presented_bearer(authorization)
            .is_some_and(|presented| token_matches(expected.as_bytes(), presented.as_bytes()))
}

fn stored_token_matches(db: &Connection, authorization: Option<&str>) -> Result<bool, String> {
    if presented_bearer(authorization).is_none() {
        return Ok(false);
    }
    Ok(bearer_matches(&stored_token(db)?, authorization))
}

pub(crate) fn stored_token(db: &Connection) -> Result<String, String> {
    db.query_row("SELECT token FROM service WHERE id = 1", [], |row| {
        row.get(0)
    })
    .map_err(|error| format!("Could not read the pairing token: {error}"))
}

fn link_note(error: crate::link_browser::ReportError) -> crate::source_browser::NoteError {
    crate::source_browser::NoteError {
        status: error.status,
        message: error.message,
    }
}

fn storage_note(message: String) -> crate::source_browser::NoteError {
    crate::source_browser::NoteError {
        status: 500,
        message,
    }
}

fn remember_paired(
    app: &AppHandle,
    caller: &Caller,
    agent: Option<&str>,
    query: &str,
) -> Result<(), crate::source_browser::NoteError> {
    // Firefox sends no origin, so without a Link report the browser is named from its user
    // agent. That name is cosmetic: the token, not this row, is what grants access.
    // `browser` is the report Link sends for itself. `sourceBrowser` is a different field
    // and is not inferred: a missing one leaves indexed items unknown.
    let reported = crate::link_browser::parse_query(query).map_err(link_note)?;
    let source = crate::source_browser::pairing_source(query)?;
    let (origin, label) = match caller {
        Caller::Extension(origin) => (origin.clone(), label_for(origin)),
        _ => {
            let label = label_from_agent(agent);
            (format!("browser:{}", label.to_lowercase()), label)
        }
    };
    let state: State<Database> = app.state();
    let locked = state.0.lock();
    let Ok(db) = locked else {
        return if source.is_some() || reported.is_some() {
            Err(storage_note(
                "Orbiter could not record which browser paired.".into(),
            ))
        } else {
            Ok(())
        };
    };
    let stored_origin = if let Some(name) = reported.as_deref() {
        let extension_origin = match caller {
            Caller::Extension(origin) => Some(origin.as_str()),
            _ => None,
        };
        crate::link_browser::record(&db, extension_origin, name, now_ms(), true)
            .map_err(storage_note)?
    } else {
        let _ = db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES (?1, ?2, ?2, ?3, ?3)
             ON CONFLICT(origin) DO UPDATE SET paired_at = excluded.paired_at, last_seen = excluded.last_seen",
            rusqlite::params![origin, label, now_ms()],
        );
        origin
    };
    if let Some((name, profile)) = source {
        crate::source_browser::remember(&db, &format!("paired:{stored_origin}"), &name, &profile)?;
    }
    Ok(())
}

/// A Chromium extension sends its origin. Firefox does not, and neither does an MCP client.
/// Only the extension's own routes move `last_seen`, so a copied MCP connection is not a
/// sighting of the paired browser.
/// Orbiter Link has its own edge handle in sight in this tab, or no longer does (#368). The desktop's
/// stands down while that browser is in front. A tab number means nothing outside its browser, and the
/// page is not named.
fn browser_handle(
    app: &AppHandle,
    request: &mut Request,
    query: &str,
    origin: Option<&str>,
) -> Reply {
    let browser = match crate::link_browser::parse_query(query) {
        Ok(browser) => browser.unwrap_or_default(),
        Err(fail) => return error(fail.status, &fail.message, origin),
    };
    let body = match read_json(request, origin) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let (Some(tab), Some(up)) = (body["tab"].as_i64(), body["up"].as_bool()) else {
        return error(400, "Say which tab, and whether its handle is up.", origin);
    };
    crate::sliver::browser_handle(app, &browser, tab, up);
    json(200, "{}".into(), origin)
}

fn extension_route(route: &Route) -> bool {
    matches!(
        route,
        Route::Search
            | Route::Apps
            | Route::Chats
            | Route::Renames
            | Route::RenamesClaim
            | Route::RenamesResult
            | Route::PrimesClaim
            | Route::PrimesResult
    )
}

pub fn touch_seen(db: &Connection, origin: &str) -> Result<(), String> {
    db.execute(
        "UPDATE paired SET last_seen = ?1 WHERE origin = ?2",
        rusqlite::params![now_ms(), origin],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Firefox sends no origin. The user agent is the same name `remember_paired` stored, so a call
/// from one browser does not mark the others as just seen.
pub fn touch_headless(db: &Connection, agent: Option<&str>) -> Result<(), String> {
    let origin = format!("browser:{}", label_from_agent(agent).to_lowercase());
    touch_seen(db, &origin)
}

fn note_seen(
    app: &AppHandle,
    origin: Option<&str>,
    agent: Option<&str>,
    query: &str,
    authorization: Option<&str>,
) -> Result<(), crate::source_browser::NoteError> {
    let reported = crate::link_browser::parse_query(query).map_err(link_note)?;
    let state: State<Database> = app.state();
    let Ok(db) = state.0.lock() else {
        return if reported.is_some() {
            Err(storage_note(
                "Orbiter could not record which browser connected.".into(),
            ))
        } else {
            Ok(())
        };
    };
    // The lock is the one `rotate_token` takes after the token lock. The row
    // write below sees the token Forget pairing stored, not the one `authorized`
    // checked before it released that lock.
    record_sighting(&db, authorization, origin, agent, reported)
}

fn record_sighting(
    db: &Connection,
    authorization: Option<&str>,
    origin: Option<&str>,
    agent: Option<&str>,
    reported: Option<String>,
) -> Result<(), crate::source_browser::NoteError> {
    let current = stored_token_matches(db, authorization).map_err(storage_note)?;
    if !current {
        return Ok(());
    }
    if let Some(name) = reported {
        crate::link_browser::record(db, origin, &name, now_ms(), false).map_err(storage_note)?;
    } else {
        let _ = match origin {
            Some(origin) => touch_seen(db, origin),
            None => touch_headless(db, agent),
        };
    }
    Ok(())
}

/// Normalises one posted conversation or project into a workspace item, rejecting anything the
/// window itself would not accept.
fn workspace_item(raw: &serde_json::Value) -> Result<serde_json::Value, String> {
    let kind = match raw["type"].as_str().unwrap_or("chat") {
        "chat" => "chat",
        "project" => "project",
        _ => return Err("Only conversations and projects can be saved from a browser.".into()),
    };
    let provider = raw["provider"].as_str().unwrap_or_default();
    let url = providers::validate_chat_url(raw["url"].as_str().unwrap_or_default(), provider)?;
    let title = match trimmed(&raw["title"], 120) {
        title if title.is_empty() && kind == "project" => "Project".to_string(),
        title if title.is_empty() => "Saved conversation".to_string(),
        title => title,
    };
    let id = identifier(&raw["id"]).unwrap_or_else(|| format!("ext-{:x}", now_ms()));
    // Only a chat is filed under a project, and only one that turns out to exist: `merge_chats`
    // clears a link that names nothing, so a browser cannot invent a project by referring to it.
    let project_id = match kind {
        "chat" => identifier(&raw["projectId"]).unwrap_or_default(),
        _ => String::new(),
    };
    let updated = raw["updated"].as_i64().filter(|value| *value > 0);
    let mut item = serde_json::json!({
        "id": id,
        "type": kind,
        "title": title,
        "provider": provider,
        "url": url.as_str(),
        "note": trimmed(&raw["note"], 240),
        "folder": "",
        "projectId": project_id,
        "pinned": false,
        "updated": updated.unwrap_or_else(now_ms),
        "accountId": crate::store::account_key(&raw["accountId"]),
    });
    // The only tag a browser may set. A custom bot is a project carrying `bot`; anything else
    // would let an import invent labels the person did not ask for.
    if raw["tags"]
        .as_array()
        .is_some_and(|tags| tags.iter().any(|tag| tag.as_str() == Some("bot")))
    {
        item["tags"] = serde_json::json!(["bot"]);
    }
    Ok(item)
}

/// An id Orbiter will store: short, and only the characters its own ids use.
fn identifier(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        .map(str::to_string)
}

fn trimmed(value: &serde_json::Value, limit: usize) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(limit)
        .collect()
}

/// What one merge did: the entries saved, the ones already saved that gained a project link or a
/// new title, how many changed nothing, and why anything was refused.
pub struct Merged {
    pub added: Vec<serde_json::Value>,
    pub linked: Vec<serde_json::Value>,
    pub renamed: Vec<serde_json::Value>,
    pub skipped: usize,
    pub rejected: Vec<String>,
    /// `(incoming id, stored id)` for a row this merge kept. A URL match keeps the
    /// stored id. A stale save and a rejected payload are absent, so their source
    /// browser is not written onto a row the index did not keep.
    pub placed: Vec<(String, String)>,
    /// Rows that only gained an account key. The title and project link did not move.
    pub stamped: Vec<serde_json::Value>,
    /// Rows whose activity time moved forward and nothing else. Still counted in `skipped`.
    pub refreshed: Vec<serde_json::Value>,
}

impl Merged {
    /// Every row the store has to write.
    fn changed(&self) -> Vec<serde_json::Value> {
        self.added
            .iter()
            .chain(self.linked.iter())
            .chain(self.renamed.iter())
            .chain(self.stamped.iter())
            .chain(self.refreshed.iter())
            .cloned()
            .collect()
    }
}

/// Merges posted conversations and projects into the workspace, keeping the dedupe rule the
/// window's own import uses: same id, or the same link already saved as the same kind of entry.
pub fn merge_chats(workspace: &mut serde_json::Value, incoming: &[serde_json::Value]) -> Merged {
    if !workspace["items"].is_array() {
        workspace["items"] = serde_json::json!([]);
    }
    let items = workspace["items"].as_array_mut().expect("items array");
    let mut merged = Merged {
        added: Vec::new(),
        linked: Vec::new(),
        renamed: Vec::new(),
        skipped: 0,
        rejected: Vec::new(),
        placed: Vec::new(),
        stamped: Vec::new(),
        refreshed: Vec::new(),
    };
    for raw in incoming {
        match workspace_item(raw) {
            Err(reason) => merged.rejected.push(reason),
            Ok(mut item) => {
                let incoming_id = item["id"].as_str().unwrap_or("").to_string();
                // A link is kept only when the project is really there — already saved, or arriving
                // in this same batch, since each service's projects are read before its chats.
                let project = item["projectId"].as_str().unwrap_or_default().to_string();
                let known = !project.is_empty()
                    && items
                        .iter()
                        .any(|existing| existing["type"] == "project" && existing["id"] == project);
                if !known {
                    item["projectId"] = serde_json::json!("");
                }
                let seen = items.iter().position(|existing| {
                    existing["id"] == item["id"]
                        || (existing["type"] == item["type"] && existing["url"] == item["url"])
                });
                if let Some(at) = seen {
                    let stored_id = items[at]["id"].as_str().unwrap_or("").to_string();
                    let incoming_account = item["accountId"].as_str().unwrap_or("").to_string();
                    let stored_account = items[at]["accountId"].as_str().unwrap_or("").to_string();
                    let stamped_account = stored_account.is_empty() && !incoming_account.is_empty();
                    if stamped_account {
                        items[at]["accountId"] = serde_json::json!(incoming_account);
                    }
                    // Already saved, so nothing is overwritten — except a project link it does not
                    // have yet. A chat saved before its project was imported would otherwise stay
                    // loose no matter how often the import ran.
                    let fills_a_gap = known
                        && items[at]["type"] == "chat"
                        && items[at]["projectId"]
                            .as_str()
                            .unwrap_or_default()
                            .is_empty();
                    // Orbiter shows what is there now, not what was there: a title the provider has
                    // changed is the provider's to change, so the stored one follows it. One the
                    // person typed here is theirs.
                    let edited = items[at]["titleEditedByUser"].as_bool().unwrap_or(false);
                    let renamed = !edited && items[at]["title"] != item["title"];
                    let incoming_updated = item["updated"].as_i64().unwrap_or(0);
                    let stored_updated = items[at]["updated"].as_i64().unwrap_or(0);
                    // A read older than the row is not a new title. Opening a saved chat stamps
                    // `updated` without the provider having renamed it, so that stamp must not
                    // also block filing the chat under a project it does not have yet.
                    let stale = incoming_updated < stored_updated;
                    if renamed && stale && !fills_a_gap {
                        if stamped_account {
                            merged.stamped.push(items[at].clone());
                        }
                        merged.skipped += 1;
                        continue;
                    }
                    if !renamed && !fills_a_gap {
                        // The same chat, saved again from this browser. The row keeps its id.
                        // A stale copy does not move the browser: it is older than the row.
                        if !stale && !incoming_id.is_empty() && !stored_id.is_empty() {
                            merged.placed.push((incoming_id, stored_id));
                        }
                        // `workspace_item` fills a missing time with now. That is not activity,
                        // and would lift the row to the top on every import.
                        let timed = raw["updated"].as_i64().is_some_and(|value| value > 0);
                        if timed && incoming_updated > stored_updated {
                            items[at]["updated"] = serde_json::json!(incoming_updated);
                            merged.refreshed.push(items[at].clone());
                        } else if stamped_account {
                            merged.stamped.push(items[at].clone());
                        }
                        merged.skipped += 1;
                        continue;
                    }
                    if !incoming_id.is_empty() && !stored_id.is_empty() {
                        merged.placed.push((incoming_id.clone(), stored_id));
                    }
                    if renamed && !stale {
                        items[at]["title"] = item["title"].clone();
                    }
                    if fills_a_gap {
                        items[at]["projectId"] = serde_json::json!(project);
                    }
                    // Same revision as the row, but the title or link moved. Step past it so a
                    // window still holding this revision cannot write the previous values back.
                    let revision = if incoming_updated > stored_updated {
                        incoming_updated
                    } else {
                        now_ms().max(stored_updated.saturating_add(1))
                    };
                    items[at]["updated"] = serde_json::json!(revision);
                    if fills_a_gap {
                        merged.linked.push(items[at].clone());
                    } else {
                        merged.renamed.push(items[at].clone());
                    }
                    continue;
                }
                if !incoming_id.is_empty() {
                    merged
                        .placed
                        .push((incoming_id, item["id"].as_str().unwrap_or("").to_string()));
                }
                items.push(item.clone());
                merged.added.push(item);
            }
        }
    }
    merged
}

/// A sweep that would take out more than this share of one provider's entries of one kind is
/// refused rather than applied. An import reads undocumented endpoints: an organization that
/// answers 403 for a moment, or a list that pages short, would otherwise read as "the user deleted
/// everything". Losing the index is far worse than keeping a stale row for one more import.
const SWEEP_CEILING: f64 = 0.34;
/// Below this many entries a share is meaningless, so a small list may be swept down to nothing.
const SWEEP_FLOOR: usize = 8;

/// Removes the entries of one provider and kind that the provider no longer lists, so the index
/// shows what is there rather than what was there. `present` is the complete set of ids the
/// provider just gave for that pair.
///
/// Returns the removed entries, or a sentence naming why the sweep was refused.
///
/// A missing account key on the incoming list, or on a stored row, deletes nothing for that
/// row. Two accounts of one provider otherwise look like one list, and the other account's
/// chats read as deleted upstream. A pin or a note is the person's; a sweep does not take it.
pub fn sweep_workspace(
    workspace: &mut serde_json::Value,
    provider: &str,
    kind: &str,
    present: &[String],
    accounts: &[String],
    urls: &[String],
) -> Result<Vec<serde_json::Value>, String> {
    let Some(items) = workspace["items"].as_array_mut() else {
        return Ok(Vec::new());
    };
    let accounts: Vec<String> = accounts
        .iter()
        .map(|id| crate::store::account_key(&serde_json::json!(id)))
        .filter(|id| !id.is_empty())
        .collect();
    // No verified account on the incoming list: deleting would treat every other account of
    // this provider as gone.
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let account_of = |item: &serde_json::Value| crate::store::account_key(&item["accountId"]);
    // A project made in Orbiter has no provider link. The import never listed it, so its
    // absence from this list is not a deletion. A row with no account key, a different
    // account, a pin, or a note is kept.
    let listed = |item: &serde_json::Value| {
        item["provider"] == provider
            && item["type"] == kind
            && !(item["type"] == "project" && item["url"].as_str().unwrap_or("").is_empty())
            && accounts.iter().any(|id| account_of(item) == *id)
    };
    // A manually saved chat keeps its local UUID when the import matches by URL.
    // The scan lists the provider id, so the keep-set also names the URLs still upstream.
    let listed_now = |item: &serde_json::Value| {
        present.iter().any(|id| item["id"] == id.as_str())
            || urls
                .iter()
                .any(|url| !url.is_empty() && item["url"] == url.as_str())
    };
    let doomed: Vec<serde_json::Value> = items
        .iter()
        .filter(|item| {
            listed(item)
                && !listed_now(item)
                && !item["pinned"].as_bool().unwrap_or(false)
                && item["note"].as_str().unwrap_or("").trim().is_empty()
        })
        .cloned()
        .collect();
    if doomed.is_empty() {
        return Ok(Vec::new());
    }
    let mine = items.iter().filter(|item| listed(item)).count();
    if mine > SWEEP_FLOOR && (doomed.len() as f64) / (mine as f64) > SWEEP_CEILING {
        return Err(format!(
            "{} of your {mine} {provider} {kind} entries are missing from that list, which looks \
             like a short read rather than a deletion. Nothing was removed.",
            doomed.len()
        ));
    }
    let gone: Vec<String> = doomed
        .iter()
        .map(|item| item["id"].as_str().unwrap_or_default().to_string())
        .collect();
    items.retain(|item| !gone.iter().any(|id| item["id"] == id.as_str()));
    // A chat filed under a project that has just gone would otherwise point at nothing.
    for item in items.iter_mut() {
        if gone
            .iter()
            .any(|id| item["projectId"] == id.as_str() && !id.is_empty())
        {
            item["projectId"] = serde_json::json!("");
        }
    }
    Ok(doomed)
}

/// Account keys and listed URLs on a sweep. `Map` indexing panics on a missing key, so
/// every optional field is read with `get`. A current client sends `accountIds` and no
/// `accountId`; an older client sends neither.
fn sweep_accounts(request: &serde_json::Map<String, serde_json::Value>) -> Vec<String> {
    let mut accounts: Vec<String> = request
        .get("accountIds")
        .and_then(serde_json::Value::as_array)
        .map(|ids| {
            ids.iter()
                .map(crate::store::account_key)
                .filter(|id| !id.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if let Some(value) = request.get("accountId") {
        let one = crate::store::account_key(value);
        if !one.is_empty() && !accounts.iter().any(|id| id == &one) {
            accounts.push(one);
        }
    }
    accounts
}

fn sweep_strings(request: &serde_json::Map<String, serde_json::Value>, key: &str) -> Vec<String> {
    request
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_sweep(
    request: &serde_json::Map<String, serde_json::Value>,
) -> (String, String, Vec<String>, Vec<String>, Vec<String>) {
    (
        request
            .get("provider")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string(),
        request
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string(),
        sweep_strings(request, "ids"),
        sweep_accounts(request),
        sweep_strings(request, "urls"),
    )
}

fn form_value(query: &str, name: &str) -> String {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

fn known_provider(provider: &str) -> bool {
    provider.is_empty()
        || provider == "all"
        || providers::PROVIDER_HOSTS
            .iter()
            .any(|(id, _)| *id == provider)
}

/// Which apps are on, so an import can skip one the person turned off. A web page never reaches this.
fn apps_reply(app: &AppHandle, origin: Option<&str>) -> Reply {
    let state: State<Database> = app.state();
    let Ok(db) = state.0.lock() else {
        return error(500, "Orbiter could not reach its own storage.", origin);
    };
    let settings = match crate::store::load_settings(&db) {
        Ok(settings) => settings,
        Err(fail) => {
            return error(
                500,
                &format!("Orbiter could not read which apps are on: {fail}"),
                origin,
            );
        }
    };
    json(200, providers::launch_apps(&settings).to_string(), origin)
}

/// Titles, links, notes and tags from the row store. A web page never reaches this.
fn search_chats(app: &AppHandle, query: &str, origin: Option<&str>) -> Reply {
    let text = form_value(query, "q");
    let provider_name = form_value(query, "provider");
    let kind_name = form_value(query, "type");
    if !known_provider(&provider_name) {
        return error(
            400,
            &format!(
                "Unknown service '{provider_name}'. Orbiter knows {}.",
                providers::known_services()
            ),
            origin,
        );
    }
    if !matches!(kind_name.as_str(), "" | "all" | "chat" | "project" | "bot") {
        return error(
            400,
            &format!("Unknown type '{kind_name}'. Use chat, project or bot."),
            origin,
        );
    }
    let limit = form_value(query, "limit")
        .parse::<usize>()
        .unwrap_or(30)
        .clamp(1, 40);
    let provider = if provider_name.is_empty() || provider_name == "all" {
        None
    } else {
        Some(provider_name)
    };
    let kind = if kind_name.is_empty() || kind_name == "all" {
        None
    } else {
        Some(kind_name)
    };
    let state: State<Database> = app.state();
    let Ok(db) = state.0.lock() else {
        return error(500, "Orbiter could not reach its own storage.", origin);
    };
    match index::find(&db, &text, provider.as_deref(), kind.as_deref(), limit) {
        Ok(mut matches) => {
            // Link needs only the browser name. Keep profiles private and older rows unknown.
            for item in &mut matches {
                if let Some(id) = item["id"].as_str() {
                    if let Ok(crate::source_browser::SourceRecord::Known { name, .. }) =
                        crate::source_browser::read_item(&db, id)
                    {
                        item["sourceBrowser"] = serde_json::Value::String(name);
                    }
                }
            }
            // `total` is the whole index, so the popup can say "Loading 1,240 chats…" without
            // waiting for those rows. A count that fails still returns the matches.
            let total = index::count(&db).unwrap_or(matches.len() as i64);
            let mut body = serde_json::json!({ "matches": matches, "total": total });
            // Only the full page asks. Counting walks every match and the popup has a budget.
            if form_value(query, "facets") == "1" {
                match index::facets(&db, &text, provider.as_deref(), kind.as_deref()) {
                    Ok(facets) => body["facets"] = facets,
                    Err(message) => return error(500, &message, origin),
                }
            }
            json(200, body.to_string(), origin)
        }
        Err(message) => error(500, &message, origin),
    }
}

fn save_chats(app: &AppHandle, request: &mut Request, origin: Option<&str>) -> Reply {
    if request.body_length().unwrap_or(0) > MAX_BODY {
        return error(413, "That is too much data for one save.", origin);
    }
    let mut body = String::new();
    if request
        .as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_string(&mut body)
        .is_err()
        || body.len() > MAX_BODY
    {
        return error(400, "Could not read that request.", origin);
    }
    let parsed: serde_json::Value = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(_) => return error(400, "Could not read that request.", origin),
    };
    // A sweep arrives on its own, after the batches it belongs to: the complete set of ids one
    // provider just listed for one kind of entry, which is what lets Orbiter drop the rest.
    let sweep = parsed["sweep"].as_object().map(parse_sweep);
    let incoming = match parsed["items"].as_array() {
        Some(items) => items.clone(),
        None if sweep.is_some() => Vec::new(),
        // The body is still needed for sourceBrowser, so this arm copies it instead of taking it.
        None => vec![parsed.clone()],
    };
    if incoming.is_empty() && sweep.is_none() {
        return error(400, "No conversation was included.", origin);
    }
    if let Some((provider, kind, ids, _, _)) = sweep.as_ref() {
        if !matches!(kind.as_str(), "chat" | "project")
            || provider.is_empty()
            || !providers::PROVIDER_HOSTS
                .iter()
                .any(|(id, _)| *id == provider)
        {
            return error(400, "That is not a list Orbiter can sweep.", origin);
        }
        if ids.is_empty() {
            // A sweep with nothing in it is the shape a failed read takes, never a real empty list.
            return error(
                400,
                "That sweep listed nothing, so nothing was removed.",
                origin,
            );
        }
    }
    let mut pending = match crate::source_browser::prepare_import(&parsed) {
        Ok(pending) => pending,
        Err(fail) => return error(fail.status, &fail.message, origin),
    };

    let state: State<Database> = app.state();
    let Ok(db) = state.0.lock() else {
        return error(500, "Orbiter could not reach its own storage.", origin);
    };
    let mut workspace = match crate::store::load_value(&db) {
        Ok(workspace) => workspace,
        Err(reason) => return error(500, &reason, origin),
    };

    let before_ids: std::collections::HashSet<String> = workspace["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let incoming_ids: std::collections::HashSet<String> = incoming
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_string))
        .collect();
    let merged = merge_chats(&mut workspace, &incoming);
    let mut removed = Vec::new();
    let mut refused: Option<String> = None;
    if let Some((provider, kind, ids, accounts, urls)) = sweep.as_ref() {
        match sweep_workspace(&mut workspace, provider, kind, ids, accounts, urls) {
            Ok(gone) => removed = gone,
            Err(reason) => refused = Some(reason),
        }
    }
    let changed = merged.changed();
    let removed_ids: Vec<String> = removed
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_string))
        .collect();
    let touched = !changed.is_empty() || !removed_ids.is_empty();
    let persisted = if touched {
        match crate::store::save_import(&db, &changed, &removed_ids) {
            Ok(rows) => rows,
            Err(reason) => return error(500, &reason, origin),
        }
    } else {
        Vec::new()
    };
    let persisted_ids: std::collections::HashSet<String> = persisted
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_string))
        .collect();
    // The browser follows the row the index kept. A new id that only matched by URL
    // is written on the stored id. A rejected payload, a stale copy, and a tombstone
    // the store refused do not get a row.
    pending.align(
        &merged.placed,
        &incoming_ids,
        &workspace,
        &before_ids,
        &persisted_ids,
    );
    if let Err(fail) = crate::source_browser::store(&db, &pending) {
        return error(fail.status, &fail.message, origin);
    }
    let sources_changed = !pending.is_empty();
    let kept = |item: &serde_json::Value| persisted.iter().any(|saved| saved["id"] == item["id"]);
    let added = merged.added.iter().filter(|item| kept(item)).count();
    let linked = merged.linked.iter().filter(|item| kept(item)).count();
    let renamed = merged.renamed.iter().filter(|item| kept(item)).count();
    // One saved chat posts here too. Only a sweep is a finished provider list, so only that
    // moves "last sync". A save, or a queue of saves, leaves the stamp where it was.
    let stamped = if crate::store::records_last_import(sweep.is_some()) {
        crate::store::note_import(&db, now_ms())
    } else {
        Ok(())
    };
    // Released before the window is told, so the UI's own read does not wait on this request.
    drop(db);
    if sources_changed {
        let _ = app.emit("source-browsers-changed", ());
    }

    if !persisted.is_empty() {
        // Only rows the store kept. A tombstone can refuse a scan that merge_chats accepted.
        let _ = app.emit("chats-added", &persisted);
    }
    if let Err(reason) = stamped {
        return error(500, &reason, origin);
    }
    json(
        200,
        serde_json::json!({
            "added": added,
            "linked": linked,
            "renamed": renamed,
            "removed": removed.len(),
            "refused": refused,
            "skipped": merged.skipped,
            "rejected": merged.rejected,
        })
        .to_string(),
        origin,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn a_forgotten_pairing_is_not_recreated_by_a_report_that_already_passed_auth() {
        let db = Connection::open_in_memory().unwrap();
        let token = prepare(&db).unwrap();
        let origin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
        db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES (?1, 'Brave', 'Brave', 1, 1)",
            [origin],
        )
        .unwrap();
        // Forget pairing: a new token, and every paired row is gone. The request
        // still holds the token `authorized` accepted before that lock was released.
        let next = "ab".repeat(32);
        db.execute("UPDATE service SET token = ?1 WHERE id = 1", [&next])
            .unwrap();
        db.execute("DELETE FROM paired", []).unwrap();
        let reported =
            crate::link_browser::parse_query("browser=%7B%22name%22%3A%22Brave%22%7D").unwrap();
        record_sighting(
            &db,
            Some(&format!("Bearer {token}")),
            Some(origin),
            None,
            reported.clone(),
        )
        .unwrap();
        let gone: i64 = db
            .query_row("SELECT COUNT(*) FROM paired", [], |row| row.get(0))
            .unwrap();
        assert_eq!(gone, 0);
        record_sighting(
            &db,
            Some(&format!("Bearer {next}")),
            Some(origin),
            None,
            reported,
        )
        .unwrap();
        let (label, kind): (String, String) = db
            .query_row(
                "SELECT label, kind FROM paired WHERE origin LIKE '%browser:Brave'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((label, kind), ("Brave".into(), "Brave".into()));
    }

    #[test]
    fn a_renamed_browser_keeps_the_kind_pairing_was_detected_as() {
        let db = Connection::open_in_memory().unwrap();
        prepare(&db).unwrap();
        db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at) VALUES ('chrome-extension://abcdefghijklmnopabcdefghijklmnop', 'Chrome', 'Chrome', 1)",
            [],
        )
        .unwrap();
        rename_paired(
            &db,
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
            "Work laptop",
        )
        .unwrap();
        let (label, kind): (String, String) = db
            .query_row("SELECT label, kind FROM paired", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(label, "Work laptop");
        assert_eq!(kind, "Chrome");
        assert!(rename_paired(&db, "missing", "Nope").is_err());
        assert!(rename_paired(
            &db,
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
            "  "
        )
        .is_err());
    }

    #[test]
    fn an_old_paired_table_learns_its_kind_from_the_label() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE paired (origin TEXT PRIMARY KEY, label TEXT NOT NULL, paired_at INTEGER NOT NULL);
             INSERT INTO paired (origin, label, paired_at) VALUES ('browser:firefox', 'Firefox', 1);",
        )
        .unwrap();
        prepare(&db).unwrap();
        let (kind, seen): (String, i64) = db
            .query_row("SELECT kind, last_seen FROM paired", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(kind, "Firefox");
        assert_eq!(seen, 1);
    }

    #[test]
    fn a_later_call_from_that_browser_moves_last_seen_and_leaves_the_others() {
        let db = Connection::open_in_memory().unwrap();
        prepare(&db).unwrap();
        db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES
             ('chrome-extension://abcdefghijklmnopabcdefghijklmnop', 'Chrome', 'Chrome', 1, 1),
             ('browser:firefox', 'Firefox', 'Firefox', 1, 1)",
            [],
        )
        .unwrap();
        touch_seen(&db, "chrome-extension://abcdefghijklmnopabcdefghijklmnop").unwrap();
        let chrome: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE origin LIKE 'chrome-extension:%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let firefox: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE origin = 'browser:firefox'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(chrome > 1);
        assert_eq!(firefox, 1);
        touch_seen(&db, "chrome-extension://not-paired").unwrap();
        let still: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE origin LIKE 'chrome-extension:%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(still, chrome);
    }

    #[test]
    fn a_headless_extension_call_moves_only_browsers_that_sent_no_origin() {
        let db = Connection::open_in_memory().unwrap();
        prepare(&db).unwrap();
        db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES
             ('chrome-extension://abcdefghijklmnopabcdefghijklmnop', 'Chrome', 'Chrome', 1, 1),
             ('browser:firefox', 'Firefox', 'Firefox', 1, 1),
             ('browser:edge', 'Edge', 'Edge', 1, 1)",
            [],
        )
        .unwrap();
        touch_headless(
            &db,
            Some("Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0"),
        )
        .unwrap();
        let chrome: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE label = 'Chrome'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let firefox: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE label = 'Firefox'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let edge: i64 = db
            .query_row(
                "SELECT last_seen FROM paired WHERE label = 'Edge'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(chrome, 1);
        assert_eq!(edge, 1);
        assert!(firefox > 1);
    }

    /// The provider follows the link's host, so a helper call is never a mismatch by accident.
    fn chat(id: &str, url: &str) -> serde_json::Value {
        let provider = if url.contains("chatgpt.com") {
            "chatgpt"
        } else if url.contains("grok.com") {
            "grok"
        } else {
            "claude"
        };
        serde_json::json!({ "id": id, "type": "chat", "title": "A chat", "provider": provider, "url": url })
    }

    #[test]
    fn accepts_only_extension_origins() {
        assert!(is_extension_origin(
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
        ));
        assert!(is_extension_origin(
            "moz-extension://47039d97-4e36-4416-bbd3-aed5b8470741"
        ));
        assert!(!is_extension_origin("https://evil.example"));
        assert!(!is_extension_origin("http://127.0.0.1:41479"));
        assert!(!is_extension_origin("moz-extension://"));
        assert!(!is_extension_origin("moz-extension://abc/../.."));
        assert!(!is_extension_origin("null"));
    }

    #[test]
    fn a_missing_origin_is_not_treated_as_a_web_page() {
        // Firefox sends no Origin for a permitted extension request; a page always sends one.
        assert!(matches!(caller_of(None), Caller::Headless));
        assert!(matches!(
            caller_of(Some(
                "moz-extension://47039d97-4e36-4416-bbd3-aed5b8470741".into()
            )),
            Caller::Extension(_)
        ));
        assert!(matches!(
            caller_of(Some(
                "chrome-extension://abcdefghijklmnopabcdefghijklmnop".into()
            )),
            Caller::Extension(_)
        ));
        assert!(matches!(
            caller_of(Some("https://evil.example".into())),
            Caller::Web
        ));
        assert!(matches!(caller_of(Some("null".into())), Caller::Web));
        // Only an extension origin is echoed back; nothing else gets CORS headers.
        assert!(caller_of(None).cors().is_none());
        assert!(caller_of(Some("https://evil.example".into()))
            .cors()
            .is_none());
    }

    #[test]
    fn browsers_are_named_from_their_user_agent_when_no_origin_arrives() {
        assert_eq!(
            label_from_agent(Some("Mozilla/5.0 Firefox/142.0")),
            "Firefox"
        );
        assert_eq!(
            label_from_agent(Some("Mozilla/5.0 Chrome/141 Edg/141")),
            "Edge"
        );
        assert_eq!(
            label_from_agent(Some("Mozilla/5.0 Chrome/141 Safari/537")),
            "Chrome"
        );
        assert_eq!(label_from_agent(None), "A browser");
    }

    #[test]
    fn only_the_exact_bearer_token_is_accepted() {
        let service = Service {
            port: 0,
            token: Mutex::new("a".repeat(64)),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        assert!(authorized(
            &service,
            Some(&format!("Bearer {}", "a".repeat(64)))
        ));
        assert!(!authorized(
            &service,
            Some(&format!("Bearer {}", "a".repeat(63)))
        ));
        assert!(!authorized(
            &service,
            Some(&format!("Bearer {}", "b".repeat(64)))
        ));
        assert!(!authorized(&service, Some("Bearer")));
        assert!(!authorized(&service, Some(&"a".repeat(64))));
        assert!(!authorized(&service, None));
    }

    #[test]
    fn pairing_window_opens_and_closes() {
        let service = Service {
            port: 0,
            token: Mutex::new(String::new()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        assert_eq!(pairing_seconds(&service), 0);
        assert_eq!(open_pairing(&service), PAIRING_WINDOW.as_secs());
        assert!(pairing_seconds(&service) > 0);
        close_pairing(&service);
        assert_eq!(pairing_seconds(&service), 0);
    }

    #[test]
    fn merges_new_chats_and_skips_duplicates() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        let merged = merge_chats(
            &mut workspace,
            &[
                chat("one", "https://claude.ai/chat/1"),
                chat("two", "https://chatgpt.com/c/2"),
            ],
        );
        assert_eq!(
            (merged.added.len(), merged.skipped, merged.rejected.len()),
            (2, 0, 0)
        );

        // Same id, then the same link under a new id: both are already saved.
        let merged = merge_chats(
            &mut workspace,
            &[
                chat("one", "https://claude.ai/chat/1"),
                chat("three", "https://claude.ai/chat/1"),
            ],
        );
        assert_eq!((merged.added.len(), merged.skipped), (0, 2));
        assert_eq!(workspace["items"].as_array().unwrap().len(), 2);
        assert_eq!(
            merged.placed,
            vec![("one".into(), "one".into()), ("three".into(), "one".into()),]
        );
    }

    #[test]
    fn a_new_title_from_another_id_stays_on_the_stored_row_and_a_stale_copy_does_not() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(
            &mut workspace,
            &[chat("chatgpt-1", "https://chatgpt.com/c/abc")],
        );
        let stored_updated = workspace["items"][0]["updated"].as_i64().unwrap();
        let mut again = chat(
            "11111111-2222-3333-4444-555555555555",
            "https://chatgpt.com/c/abc",
        );
        again["title"] = serde_json::json!("Updated budget");
        again["updated"] = serde_json::json!(stored_updated + 10);
        let merged = merge_chats(&mut workspace, &[again]);
        assert_eq!(merged.renamed.len(), 1);
        assert_eq!(
            merged.placed,
            vec![(
                "11111111-2222-3333-4444-555555555555".into(),
                "chatgpt-1".into()
            )]
        );
        assert_eq!(workspace["items"][0]["id"], "chatgpt-1");
        assert_eq!(workspace["items"][0]["title"], "Updated budget");

        let mut older = chat(
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "https://chatgpt.com/c/abc",
        );
        older["title"] = serde_json::json!("Old title");
        older["updated"] = serde_json::json!(1);
        let stale = merge_chats(&mut workspace, &[older]);
        assert!(stale.placed.is_empty());
        assert_eq!(workspace["items"][0]["title"], "Updated budget");
    }

    #[test]
    fn a_title_the_provider_changed_replaces_the_stored_one() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(&mut workspace, &[chat("one", "https://claude.ai/chat/1")]);

        let mut later = chat("one", "https://claude.ai/chat/1");
        later["title"] = serde_json::json!("Renamed upstream");
        let merged = merge_chats(&mut workspace, &[later]);
        assert_eq!(
            (merged.added.len(), merged.renamed.len(), merged.skipped),
            (0, 1, 0)
        );
        assert_eq!(workspace["items"][0]["title"], "Renamed upstream");
        assert!(workspace["items"][0]["updated"].as_i64().unwrap() > 0);

        let mut older = chat("one", "https://claude.ai/chat/1");
        older["title"] = serde_json::json!("Stale title");
        older["updated"] = serde_json::json!(1);
        let stale = merge_chats(&mut workspace, &[older]);
        assert_eq!((stale.renamed.len(), stale.skipped), (0, 1));
        assert_eq!(workspace["items"][0]["title"], "Renamed upstream");

        // An unchanged title is not a rename, so a re-import of the same list reports nothing.
        let merged = merge_chats(
            &mut workspace,
            &[{
                let mut same = chat("one", "https://claude.ai/chat/1");
                same["title"] = serde_json::json!("Renamed upstream");
                same
            }],
        );
        assert_eq!((merged.renamed.len(), merged.skipped), (0, 1));
    }

    /// What `save_chats` does with a posted batch, without the window.
    fn import(conn: &Connection, incoming: &[serde_json::Value]) -> Merged {
        let mut workspace = crate::store::load_value(conn).unwrap();
        let merged = merge_chats(&mut workspace, incoming);
        crate::store::save_import(conn, &merged.changed(), &[]).unwrap();
        merged
    }

    fn index_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        conn
    }

    fn at(id: &str, updated: i64) -> serde_json::Value {
        let mut item = chat(id, &format!("https://claude.ai/chat/{id}"));
        item["updated"] = serde_json::json!(updated);
        item
    }

    fn rows(conn: &Connection) -> Vec<(String, i64)> {
        crate::store::load_value(conn).unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["id"].as_str().unwrap().to_string(),
                    item["updated"].as_i64().unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn a_reimport_with_newer_activity_moves_an_unchanged_chat_up() {
        let conn = index_db();
        import(&conn, &[at("active", 10), at("quiet", 20)]);
        assert_eq!(rows(&conn), [("quiet".into(), 20), ("active".into(), 10)]);

        let merged = import(&conn, &[at("active", 30), at("quiet", 20)]);
        assert_eq!(rows(&conn), [("active".into(), 30), ("quiet".into(), 20)]);
        // The report still says these were already saved.
        assert_eq!((merged.renamed.len(), merged.linked.len()), (0, 0));
        assert_eq!((merged.refreshed.len(), merged.skipped), (1, 2));

        let merged = import(&conn, &[at("active", 5)]);
        assert!(merged.changed().is_empty());
        assert_eq!(rows(&conn), [("active".into(), 30), ("quiet".into(), 20)]);
    }

    #[test]
    fn a_reimport_without_a_time_does_not_move_a_chat() {
        let conn = index_db();
        import(&conn, &[at("untimed", 10), at("quiet", 20)]);
        let again = chat("untimed", "https://claude.ai/chat/untimed");
        assert!(import(&conn, &[again]).changed().is_empty());
        assert_eq!(rows(&conn), [("quiet".into(), 20), ("untimed".into(), 10)]);
    }

    #[test]
    fn a_reimport_refreshes_a_row_without_moving_it_to_another_account() {
        let conn = index_db();
        let mut first = at("shared", 10);
        first["accountId"] = serde_json::json!("acct-a");
        import(&conn, &[first]);
        let mut other = at("shared", 30);
        other["accountId"] = serde_json::json!("acct-b");
        import(&conn, &[other]);
        let item = crate::store::load_value(&conn).unwrap()["items"][0].clone();
        assert_eq!(item["updated"], 30);
        assert_eq!(item["accountId"], "acct-a");
    }

    #[test]
    fn a_provider_rename_reaches_search_and_a_title_edited_here_does_not_change() {
        let conn = index_db();
        let mut edited = at("mine", 10);
        edited["title"] = serde_json::json!("Mine");
        edited["titleEditedByUser"] = serde_json::json!(true);
        crate::store::save_window(&conn, &serde_json::json!({ "items": [edited] }), &[]).unwrap();
        let mut before = at("theirs", 10);
        before["title"] = serde_json::json!("Budget");
        import(&conn, &[before]);

        let renamed = |id: &str| {
            let mut item = at(id, 20);
            item["title"] = serde_json::json!("Forecast");
            item
        };
        let merged = import(&conn, &[renamed("theirs"), renamed("mine")]);
        // An edited title is not counted as renamed, and still moves with its activity.
        assert_eq!((merged.renamed.len(), merged.refreshed.len()), (1, 1));
        assert_eq!(merged.refreshed[0]["title"], "Mine");
        let found = |text: &str| -> Vec<String> {
            index::find(&conn, text, None, None, 30)
                .unwrap()
                .iter()
                .map(|item| item["id"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(found("Forecast"), ["theirs"]);
        assert!(found("Budget").is_empty());
        assert_eq!(found("Mine"), ["mine"]);
        assert!(rows(&conn).iter().all(|(_, updated)| *updated == 20));
    }

    #[test]
    fn a_project_that_gains_a_link_and_a_new_title_is_reported_once() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(
            &mut workspace,
            &[
                serde_json::json!({ "id": "p", "type": "project", "title": "Old", "provider": "claude", "url": "https://claude.ai/project/p" }),
                chat("c", "https://claude.ai/chat/c"),
            ],
        );
        let mut again = chat("c", "https://claude.ai/chat/c");
        again["title"] = serde_json::json!("New name");
        again["projectId"] = serde_json::json!("p");
        let merged = merge_chats(&mut workspace, &[again]);
        assert_eq!(
            (merged.linked.len(), merged.renamed.len(), merged.skipped),
            (1, 0, 0)
        );
        let chat_item = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c")
            .unwrap();
        assert_eq!(chat_item["title"], "New name");
        assert_eq!(chat_item["projectId"], "p");
    }

    #[test]
    fn a_finished_import_sweep_fits_in_one_request() {
        let id = format!("chatgpt-{}", "12345678-1234-1234-1234-123456789abc");
        let ids: Vec<String> = (0..20_000).map(|_| id.clone()).collect();
        let body = serde_json::json!({
            "items": [],
            "sweep": { "provider": "chatgpt", "type": "chat", "ids": ids }
        })
        .to_string();
        assert!(
            body.len() <= MAX_BODY,
            "sweep of {} bytes exceeds the {} byte request cap",
            body.len(),
            MAX_BODY
        );
    }

    #[test]
    fn a_sweep_removes_what_the_provider_no_longer_lists() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        let projects: Vec<serde_json::Value> = (0..10)
            .map(|n| {
                serde_json::json!({ "id": format!("p{n}"), "type": "project", "title": format!("P{n}"),
                                    "provider": "claude", "url": format!("https://claude.ai/project/{n}"),
                                    "accountId": "org-a" })
            })
            .collect();
        merge_chats(&mut workspace, &projects);
        let mut filed = chat("c", "https://claude.ai/chat/c");
        filed["projectId"] = serde_json::json!("p9");
        merge_chats(&mut workspace, &[filed]);

        let present: Vec<String> = (0..9).map(|n| format!("p{n}")).collect();
        let removed = sweep_workspace(
            &mut workspace,
            "claude",
            "project",
            &present,
            &["org-a".into()],
            &[],
        )
        .unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0]["id"], "p9");
        let items = workspace["items"].as_array().unwrap();
        assert!(items.iter().all(|item| item["id"] != "p9"));
        // The chat stays, but is no longer filed under a project that has gone.
        let kept = items.iter().find(|item| item["id"] == "c").unwrap();
        assert_eq!(kept["projectId"], "");
    }

    #[test]
    fn a_local_project_is_not_swept_and_an_opened_chat_still_gains_its_project() {
        // The local project is already in the workspace: the window saved it, and it has no
        // provider link. The chat was opened, so its revision is newer than the provider's.
        let mut workspace = serde_json::json!({
            "items": [
                { "id": "chatgpt-g-p-1", "type": "project", "title": "Upstream", "provider": "chatgpt", "url": "https://chatgpt.com/g/g-p-1/project", "accountId": "acct-a" },
                { "id": "local", "type": "project", "title": "Research", "provider": "chatgpt", "url": "" },
                { "id": "chatgpt-c2", "type": "chat", "title": "A chat", "provider": "chatgpt", "url": "https://chatgpt.com/c/c2", "projectId": "", "updated": 9_000_000_000_000i64 }
            ],
            "settings": {}
        });
        let removed = sweep_workspace(
            &mut workspace,
            "chatgpt",
            "project",
            &["chatgpt-g-p-1".to_string()],
            &["acct-a".into()],
            &[],
        )
        .unwrap();
        assert!(removed.is_empty());
        assert!(workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "local"));

        let mut filing = chat("chatgpt-c2", "https://chatgpt.com/c/c2");
        filing["updated"] = serde_json::json!(1);
        filing["projectId"] = serde_json::json!("chatgpt-g-p-1");
        let merged = merge_chats(&mut workspace, &[filing]);
        assert_eq!(merged.linked.len(), 1);
        let chat_item = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "chatgpt-c2")
            .unwrap();
        assert_eq!(chat_item["projectId"], "chatgpt-g-p-1");
        assert_eq!(chat_item["title"], "A chat");
    }

    #[test]
    fn a_sweep_leaves_other_providers_and_kinds_alone() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(
            &mut workspace,
            &[
                serde_json::json!({ "id": "cp", "type": "project", "title": "C", "provider": "claude", "url": "https://claude.ai/project/cp", "accountId": "org-a" }),
                serde_json::json!({ "id": "gp", "type": "project", "title": "G", "provider": "chatgpt", "url": "https://chatgpt.com/g/gp/project" }),
                chat("cc", "https://claude.ai/chat/cc"),
            ],
        );
        // A sweep of Claude projects that lists none of them: only "cp" is in scope, and a list
        // this small is allowed to empty out.
        let removed = sweep_workspace(
            &mut workspace,
            "claude",
            "project",
            &["other".to_string()],
            &["org-a".into()],
            &[],
        )
        .unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0]["id"], "cp");
        let items = workspace["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|item| item["id"] == "gp"));
        assert!(items.iter().any(|item| item["id"] == "cc"));
    }

    #[test]
    fn a_sweep_that_would_take_too_much_is_refused_whole() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        let projects: Vec<serde_json::Value> = (0..20)
            .map(|n| {
                serde_json::json!({ "id": format!("p{n}"), "type": "project", "title": format!("P{n}"),
                                    "provider": "claude", "url": format!("https://claude.ai/project/{n}"),
                                    "accountId": "org-a" })
            })
            .collect();
        merge_chats(&mut workspace, &projects);

        // Half the list missing reads as a short response, not twenty deletions.
        let present: Vec<String> = (0..10).map(|n| format!("p{n}")).collect();
        let refusal = sweep_workspace(
            &mut workspace,
            "claude",
            "project",
            &present,
            &["org-a".into()],
            &[],
        )
        .unwrap_err();
        assert!(refusal.contains("10 of your 20"), "{refusal}");
        assert_eq!(workspace["items"].as_array().unwrap().len(), 20);

        // A third of it is within reach, so that one does apply.
        let present: Vec<String> = (0..14).map(|n| format!("p{n}")).collect();
        assert_eq!(
            sweep_workspace(
                &mut workspace,
                "claude",
                "project",
                &present,
                &["org-a".into()],
                &[],
            )
            .unwrap()
            .len(),
            6
        );
        assert_eq!(workspace["items"].as_array().unwrap().len(), 14);
    }

    /// What automatic import posts: one page from the signed-in account, and no sweep (#327).
    #[test]
    fn a_page_from_one_account_adds_its_new_chat_and_leaves_another_accounts_rows() {
        let row = |id: &str, account: &str| {
            serde_json::json!({
                "id": format!("chatgpt-{id}"),
                "type": "chat",
                "title": id,
                "provider": "chatgpt",
                "url": format!("https://chatgpt.com/c/{id}"),
                "updated": 1_000,
                "accountId": account,
            })
        };
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(
            &mut workspace,
            &[row("shared", "acct-b"), row("b", "acct-b")],
        );

        let page = [row("new", "acct-a"), row("shared", "acct-a")];
        let merged = merge_chats(&mut workspace, &page);
        assert_eq!((merged.added.len(), merged.skipped), (1, 1));
        let accounts: Vec<_> = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["id"].as_str().unwrap(),
                    item["accountId"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            accounts,
            [
                ("chatgpt-shared", "acct-b"),
                ("chatgpt-b", "acct-b"),
                ("chatgpt-new", "acct-a")
            ]
        );
        // The same page again: nothing new, which is what tells Orbiter Link to stop.
        assert!(merge_chats(&mut workspace, &page).added.is_empty());
    }

    #[test]
    fn importing_one_account_does_not_sweep_another_accounts_chats() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        let mut incoming = Vec::new();
        for n in 0..500 {
            incoming.push(serde_json::json!({
                "id": format!("chatgpt-a-{n}"),
                "type": "chat",
                "title": format!("A {n}"),
                "provider": "chatgpt",
                "url": format!("https://chatgpt.com/c/a-{n}"),
                "accountId": "acct-a",
            }));
        }
        for n in 0..100 {
            let mut row = serde_json::json!({
                "id": format!("chatgpt-b-{n}"),
                "type": "chat",
                "title": format!("B {n}"),
                "provider": "chatgpt",
                "url": format!("https://chatgpt.com/c/b-{n}"),
                "accountId": "acct-b",
            });
            if n == 0 {
                row["pinned"] = serde_json::json!(true);
            }
            if n == 1 {
                row["note"] = serde_json::json!("keep this");
            }
            incoming.push(row);
        }
        merge_chats(&mut workspace, &incoming);
        // Pins and notes belong to the person. merge_chats writes the import defaults, so
        // put them back the way the window would have saved them.
        for item in workspace["items"].as_array_mut().unwrap() {
            if item["id"] == "chatgpt-b-0" {
                item["pinned"] = serde_json::json!(true);
            }
            if item["id"] == "chatgpt-b-1" {
                item["note"] = serde_json::json!("keep this");
            }
        }
        assert_eq!(workspace["items"].as_array().unwrap().len(), 600);

        let present: Vec<String> = (0..500).map(|n| format!("chatgpt-a-{n}")).collect();
        let removed = sweep_workspace(
            &mut workspace,
            "chatgpt",
            "chat",
            &present,
            &["acct-a".into()],
            &[],
        )
        .unwrap();
        assert!(removed.is_empty(), "Account B must not look deleted");
        let items = workspace["items"].as_array().unwrap();
        assert_eq!(items.len(), 600);
        assert_eq!(
            items
                .iter()
                .filter(|item| item["accountId"] == "acct-b")
                .count(),
            100
        );
        let pinned = items
            .iter()
            .find(|item| item["id"] == "chatgpt-b-0")
            .unwrap();
        assert_eq!(pinned["pinned"], true);
        let noted = items
            .iter()
            .find(|item| item["id"] == "chatgpt-b-1")
            .unwrap();
        assert_eq!(noted["note"], "keep this");

        // A missing account id on the incoming sweep deletes nothing, even of Account A.
        let none = sweep_workspace(&mut workspace, "chatgpt", "chat", &present, &[], &[]).unwrap();
        assert!(none.is_empty());
        assert_eq!(workspace["items"].as_array().unwrap().len(), 600);

        // A stored row with no account key is also left alone.
        workspace["items"][0]["accountId"] = serde_json::json!("");
        let present_without_first: Vec<String> =
            (1..500).map(|n| format!("chatgpt-a-{n}")).collect();
        let kept = sweep_workspace(
            &mut workspace,
            "chatgpt",
            "chat",
            &present_without_first,
            &["acct-a".into()],
            &[],
        )
        .unwrap();
        assert!(kept.is_empty());
        assert!(workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "chatgpt-a-0"));
    }

    #[test]
    fn a_sweep_does_not_take_a_pinned_row_or_a_row_with_a_note() {
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        merge_chats(
            &mut workspace,
            &[
                serde_json::json!({ "id": "chatgpt-gone", "type": "chat", "title": "Gone", "provider": "chatgpt", "url": "https://chatgpt.com/c/gone", "accountId": "acct-a" }),
                serde_json::json!({ "id": "chatgpt-pin", "type": "chat", "title": "Pin", "provider": "chatgpt", "url": "https://chatgpt.com/c/pin", "accountId": "acct-a" }),
                serde_json::json!({ "id": "chatgpt-note", "type": "chat", "title": "Note", "provider": "chatgpt", "url": "https://chatgpt.com/c/note", "accountId": "acct-a" }),
                serde_json::json!({ "id": "chatgpt-keep", "type": "chat", "title": "Keep", "provider": "chatgpt", "url": "https://chatgpt.com/c/keep", "accountId": "acct-a" }),
            ],
        );
        for item in workspace["items"].as_array_mut().unwrap() {
            if item["id"] == "chatgpt-pin" {
                item["pinned"] = serde_json::json!(true);
            }
            if item["id"] == "chatgpt-note" {
                item["note"] = serde_json::json!("mine");
            }
        }
        let removed = sweep_workspace(
            &mut workspace,
            "chatgpt",
            "chat",
            &["chatgpt-keep".into()],
            &["acct-a".into()],
            &[],
        )
        .unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0]["id"], "chatgpt-gone");
        let ids: Vec<&str> = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert!(ids.contains(&"chatgpt-pin"));
        assert!(ids.contains(&"chatgpt-note"));
        assert!(ids.contains(&"chatgpt-keep"));
    }

    #[test]
    fn a_sweep_request_reads_account_keys_without_panicking() {
        let plural = serde_json::json!({
            "provider": "claude",
            "type": "chat",
            "ids": ["claude-a"],
            "accountIds": ["org-a"]
        });
        let (_, _, _, accounts, _) = parse_sweep(plural.as_object().unwrap());
        assert_eq!(accounts, vec!["org-a".to_string()]);

        let singular = serde_json::json!({
            "provider": "chatgpt",
            "type": "chat",
            "ids": ["chatgpt-a"],
            "accountId": "acct-a"
        });
        let (_, _, _, accounts, _) = parse_sweep(singular.as_object().unwrap());
        assert_eq!(accounts, vec!["acct-a".to_string()]);

        let legacy = serde_json::json!({
            "provider": "claude",
            "type": "project",
            "ids": ["p1"]
        });
        let (_, _, ids, accounts, urls) = parse_sweep(legacy.as_object().unwrap());
        assert_eq!(ids, vec!["p1".to_string()]);
        assert!(accounts.is_empty());
        assert!(urls.is_empty());
    }

    #[test]
    fn a_manually_saved_chat_survives_a_sweep_that_lists_its_url() {
        let mut workspace = serde_json::json!({
            "items": [{
                "id": "11111111-2222-4333-8444-555555555555",
                "type": "chat",
                "title": "Saved by hand",
                "provider": "chatgpt",
                "url": "https://chatgpt.com/c/listed",
                "note": "",
                "pinned": false,
                "updated": 1
            }],
            "settings": {}
        });
        merge_chats(
            &mut workspace,
            &[
                serde_json::json!({
                    "id": "chatgpt-listed",
                    "type": "chat",
                    "title": "Saved by hand",
                    "provider": "chatgpt",
                    "url": "https://chatgpt.com/c/listed",
                    "accountId": "acct-a"
                }),
                serde_json::json!({
                    "id": "chatgpt-new",
                    "type": "chat",
                    "title": "New upstream",
                    "provider": "chatgpt",
                    "url": "https://chatgpt.com/c/new",
                    "accountId": "acct-a"
                }),
            ],
        );
        let stored = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["url"] == "https://chatgpt.com/c/listed")
            .unwrap();
        assert_eq!(stored["id"], "11111111-2222-4333-8444-555555555555");
        assert_eq!(stored["accountId"], "acct-a");

        let removed = sweep_workspace(
            &mut workspace,
            "chatgpt",
            "chat",
            &["chatgpt-listed".into(), "chatgpt-new".into()],
            &["acct-a".into()],
            &[
                "https://chatgpt.com/c/listed".into(),
                "https://chatgpt.com/c/new".into(),
            ],
        )
        .unwrap();
        assert!(removed.is_empty());
        let ids: Vec<&str> = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert!(ids.contains(&"11111111-2222-4333-8444-555555555555"));
        assert!(ids.contains(&"chatgpt-new"));
    }

    #[test]
    fn rejects_hostile_and_mismatched_payloads() {
        let mut workspace = serde_json::json!({ "items": [] });
        let merged = merge_chats(
            &mut workspace,
            &[
                chat("a", "http://claude.ai/chat/1"),
                chat("b", "https://evil.example/chat/1"),
                chat("c", "https://user:pass@claude.ai/chat/1"),
                serde_json::json!({ "id": "d", "type": "note", "title": "p", "provider": "claude", "url": "https://claude.ai/chat/1" }),
                serde_json::json!({ "id": "e", "type": "chat", "title": "x", "provider": "pirate", "url": "https://claude.ai/chat/1" }),
            ],
        );
        assert!(merged.added.is_empty());
        assert_eq!(merged.rejected.len(), 5);
    }

    #[test]
    fn imports_projects_as_well_as_chats() {
        let project = |id: &str, url: &str| serde_json::json!({ "id": id, "type": "project", "title": "A project", "provider": "claude", "url": url });
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });
        let merged = merge_chats(
            &mut workspace,
            &[
                project("claude-project-1", "https://claude.ai/project/1"),
                chat("claude-2", "https://claude.ai/chat/2"),
            ],
        );
        assert_eq!(
            (merged.added.len(), merged.skipped, merged.rejected.len()),
            (2, 0, 0)
        );
        assert_eq!(merged.added[0]["type"], "project");
        assert_eq!(merged.added[0]["url"], "https://claude.ai/project/1");
        // A project keeps the window's own defaults, so it lands unpinned and unfiled.
        assert_eq!(merged.added[0]["pinned"], false);
        assert_eq!(merged.added[0]["projectId"], "");

        // Importing again changes nothing, even when the id was rewritten on the way in.
        let again = merge_chats(
            &mut workspace,
            &[project("claude-project-1", "https://claude.ai/project/1")],
        );
        assert_eq!((again.added.len(), again.skipped), (0, 1));

        // A chat and a project may share a link without hiding each other.
        let mixed = merge_chats(
            &mut workspace,
            &[chat("claude-3", "https://claude.ai/project/1")],
        );
        assert_eq!(mixed.added.len(), 1);
    }

    #[test]
    fn chats_are_filed_under_a_project_that_exists() {
        let filed = |id: &str, url: &str, project: &str| {
            serde_json::json!({
                "id": id, "type": "chat", "title": "A chat", "provider": "claude",
                "url": url, "projectId": project,
            })
        };
        let project = serde_json::json!({
            "id": "claude-project-1", "type": "project", "title": "A project",
            "provider": "claude", "url": "https://claude.ai/project/1",
        });
        let mut workspace = serde_json::json!({ "items": [], "settings": {} });

        // The project and its chat arrive together, projects first, as the scanners send them.
        let merged = merge_chats(
            &mut workspace,
            &[
                project,
                filed("claude-2", "https://claude.ai/chat/2", "claude-project-1"),
                filed("claude-3", "https://claude.ai/chat/3", "claude-project-404"),
            ],
        );
        assert!(merged.rejected.is_empty());
        assert_eq!(merged.added[1]["projectId"], "claude-project-1");
        // A link to a project nobody has is dropped, so the chat is still saved, just unfiled.
        assert_eq!(merged.added[2]["projectId"], "");

        // A chat arriving in a later batch still finds the project already in the workspace.
        let later = merge_chats(
            &mut workspace,
            &[filed(
                "claude-4",
                "https://claude.ai/chat/4",
                "claude-project-1",
            )],
        );
        assert_eq!(later.added[0]["projectId"], "claude-project-1");

        // The chat already saved without a link is the one this has to reach: an import that only
        // ever skipped duplicates would leave every earlier chat loose for good.
        let refiled = merge_chats(
            &mut workspace,
            &[filed(
                "claude-3",
                "https://claude.ai/chat/3",
                "claude-project-1",
            )],
        );
        assert_eq!(
            (refiled.added.len(), refiled.linked.len(), refiled.skipped),
            (0, 1, 0)
        );
        assert_eq!(refiled.linked[0]["projectId"], "claude-project-1");
        // Running it a third time has nothing left to do.
        let settled = merge_chats(
            &mut workspace,
            &[filed(
                "claude-3",
                "https://claude.ai/chat/3",
                "claude-project-1",
            )],
        );
        assert_eq!((settled.linked.len(), settled.skipped), (0, 1));
        // A link already in place is never moved by a later import.
        let moved = merge_chats(
            &mut workspace,
            &[filed(
                "claude-3",
                "https://claude.ai/chat/3",
                "claude-project-2",
            )],
        );
        assert_eq!(moved.skipped, 1);
        let stored = workspace["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "claude-3")
            .unwrap()
            .clone();
        assert_eq!(stored["projectId"], "claude-project-1");
        // A chat cannot be filed under another chat.
        let sneaky = merge_chats(
            &mut workspace,
            &[filed("claude-5", "https://claude.ai/chat/5", "claude-2")],
        );
        assert_eq!(sneaky.added[0]["projectId"], "");
    }

    #[test]
    fn untitled_projects_are_named_as_projects() {
        let item = workspace_item(&serde_json::json!({
            "id": "p", "type": "project", "provider": "claude", "url": "https://claude.ai/project/9"
        }))
        .expect("project");
        assert_eq!(item["title"], "Project");
    }

    #[test]
    fn normalises_titles_notes_and_flags() {
        let item = workspace_item(&serde_json::json!({
            "id": "x",
            "title": format!("  {}  ", "t".repeat(400)),
            "provider": "claude",
            "url": "https://claude.ai/chat/1",
            "note": "  a note  ",
            "pinned": true,
            "folder": "/etc",
            "projectId": "injected",
        }))
        .expect("valid chat");
        assert_eq!(item["title"].as_str().unwrap().chars().count(), 120);
        assert_eq!(item["note"], "a note");
        // A browser cannot pin an entry or attach a local folder.
        assert_eq!(item["pinned"], false);
        assert_eq!(item["folder"], "");
        assert!(item["updated"].as_i64().unwrap() > 0);

        // A project link is carried this far as a plain token; whether it names a real project is
        // settled in `merge_chats`, which has the workspace to check it against.
        assert_eq!(item["projectId"], "injected");
        for hostile in ["../../etc", "a b", "", &"p".repeat(65)] {
            let item = workspace_item(&serde_json::json!({
                "id": "y", "title": "t", "provider": "claude",
                "url": "https://claude.ai/chat/1", "projectId": hostile,
            }))
            .expect("valid chat");
            assert_eq!(item["projectId"], "", "{hostile}");
        }
        // A project is never filed inside another project.
        let nested = workspace_item(&serde_json::json!({
            "id": "n", "type": "project", "title": "t", "provider": "claude",
            "url": "https://claude.ai/project/1", "projectId": "claude-project-other",
        }))
        .expect("valid project");
        assert_eq!(nested["projectId"], "");

        let untitled = workspace_item(&serde_json::json!({
            "id": "z", "type": "chat", "provider": "grok", "url": "https://grok.com/c/1"
        }))
        .expect("valid chat");
        assert_eq!(untitled["title"], "Saved conversation");
        assert_eq!(untitled["provider"], "grok");

        let tagged = workspace_item(&serde_json::json!({
            "id": "chatgpt-g-abc",
            "type": "project",
            "title": "A custom GPT",
            "provider": "chatgpt",
            "url": "https://chatgpt.com/g/g-abc",
            "tags": ["bot", "secret"],
        }))
        .expect("bot");
        assert_eq!(tagged["tags"], serde_json::json!(["bot"]));
        let plain = workspace_item(&serde_json::json!({
            "id": "chatgpt-g-nope",
            "type": "project",
            "title": "Not a bot",
            "provider": "chatgpt",
            "url": "https://chatgpt.com/g/g-nope",
            "tags": ["secret"],
        }))
        .expect("project");
        assert!(plain.get("tags").is_none());

        // An id the extension did not supply, or one that is not a plain token, is replaced.
        let generated = workspace_item(&serde_json::json!({
            "type": "chat", "title": "t", "provider": "claude", "url": "https://claude.ai/chat/1"
        }))
        .expect("valid chat");
        assert!(generated["id"].as_str().unwrap().starts_with("ext-"));
    }

    #[test]
    fn mcp_and_the_rename_queue_have_routes_and_the_install_page_is_the_only_loopback_url() {
        assert!(matches!(route_for(&Method::Get, "/search"), Route::Search));
        assert!(matches!(route_for(&Method::Get, "/apps"), Route::Apps));
        assert!(matches!(route_for(&Method::Post, "/handle"), Route::Handle));
        assert!(matches!(route_for(&Method::Get, "/handle"), Route::Missing));
        assert!(matches!(route_for(&Method::Post, "/mcp"), Route::McpPost));
        assert!(matches!(route_for(&Method::Get, "/mcp"), Route::McpGet));
        assert!(matches!(
            route_for(&Method::Get, "/renames"),
            Route::Renames
        ));
        assert!(matches!(
            route_for(&Method::Post, "/renames/claim"),
            Route::RenamesClaim
        ));
        assert!(matches!(
            route_for(&Method::Post, "/renames/result"),
            Route::RenamesResult
        ));
        assert!(matches!(
            route_for(&Method::Post, "/renames"),
            Route::Missing
        ));
        assert!(matches!(
            route_for(&Method::Post, "/primes/claim"),
            Route::PrimesClaim
        ));
        assert!(matches!(
            route_for(&Method::Post, "/primes/result"),
            Route::PrimesResult
        ));
        // Nothing lists the waiting prompts. The id in the tab is the only way to one.
        assert!(matches!(route_for(&Method::Get, "/primes"), Route::Missing));
        assert!(matches!(
            route_for(&Method::Get, "/voice/status"),
            Route::VoiceStatus
        ));
        assert!(matches!(
            route_for(&Method::Post, "/voice/stop"),
            Route::VoiceStop
        ));
        assert!(matches!(
            route_for(&Method::Get, "/voice/stop"),
            Route::Missing
        ));
        assert_eq!(BIND_HOST, "127.0.0.1");
        assert!(loopback_host(Some("127.0.0.1:41479")));
        assert!(loopback_host(None));
        assert!(!loopback_host(Some("evil.example")));
        assert!(!loopback_host(Some("evil.example:41479")));
        assert_eq!(
            install_page_url("http://127.0.0.1:41479/").as_deref(),
            Some("http://127.0.0.1:41479/")
        );
        assert!(install_page_url("http://127.0.0.1:41479/mcp").is_none());
        assert!(install_page_url("http://127.0.0.1:80/").is_none());
        assert!(install_page_url("http://localhost:41479/").is_none());
        assert!(install_page_url("https://claude.ai/new").is_none());
        let service = Service {
            port: 0,
            token: Mutex::new("a".repeat(64)),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        let token = format!("Bearer {}", "a".repeat(64));
        assert!(gate(
            &Caller::Web,
            &service,
            Some(&token),
            Some("127.0.0.1:41479"),
            None
        )
        .is_err());
        assert!(gate(
            &Caller::Headless,
            &service,
            Some(&token),
            Some("rebind.example"),
            None
        )
        .is_err());
        assert!(gate(
            &Caller::Headless,
            &service,
            Some(&token),
            Some("127.0.0.1:41479"),
            None
        )
        .is_ok());
        assert!(gate(&Caller::Headless, &service, None, Some("127.0.0.1"), None).is_err());
    }

    #[test]
    fn the_copied_mcp_link_keeps_the_token_out_of_the_url() {
        let token = "ab".repeat(32);
        let service = Service {
            port: 41479,
            token: Mutex::new(token.clone()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        let link = mcp_link(&service).expect("link");
        assert_eq!(link.url, "http://127.0.0.1:41479/mcp");
        assert!(!link.url.contains(&token));
        assert!(!link.url.contains('?'));
        let parsed: serde_json::Value = serde_json::from_str(&link.connection).unwrap();
        assert_eq!(parsed["mcpServers"]["Orbiter"]["url"], link.url);
        assert_eq!(
            parsed["mcpServers"]["Orbiter"]["headers"]["Authorization"],
            format!("Bearer {token}")
        );
        assert!(parsed["mcpServers"]["Orbiter"].get("command").is_none());
        assert!(mcp_url(80).is_err());
        let broken = Service {
            port: 41479,
            token: Mutex::new("not-a-token".into()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        assert!(mcp_link(&broken).is_err());
    }

    /// A Streamable HTTP client — the transport Cursor, ChatGPT desktop, and Grok Build use —
    /// completes a read-only index search on 127.0.0.1, and the same socket still refuses a web
    /// page, a non-loopback Host, a missing token, and a token stuffed into the query string.
    #[test]
    fn a_url_client_searches_the_index_on_loopback() {
        let token = "cd".repeat(32);
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::save_window(
            &conn,
            &serde_json::json!({
                "items": [{
                    "id": "c1",
                    "type": "chat",
                    "title": "Budget draft",
                    "provider": "chatgpt",
                    "url": "https://chatgpt.com/c/c1",
                    "note": "q3",
                    "updated": 4
                }]
            }),
            &[],
        )
        .unwrap();
        let db = Mutex::new(conn);
        let service = Service {
            port: 41479,
            token: Mutex::new(token.clone()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        let server = tiny_http::Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let bound = server.server_addr().to_ip().expect("loopback address");
        assert!(bound.ip().is_loopback(), "{bound}");
        let port = bound.port();
        assert_ne!(port, 0);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            ready_tx.send(port).unwrap();
            for _ in 0..9 {
                let mut request = server
                    .recv_timeout(Duration::from_secs(5))
                    .expect("recv")
                    .expect("a client request");
                let reply = respond_mcp(&service, &db, &mut request);
                let _ = request.respond(reply);
            }
        });
        assert_eq!(ready_rx.recv_timeout(Duration::from_secs(5)).unwrap(), port);

        let accept = "application/json, text/event-stream";
        let init = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "url-client", "version": "1" }
            }
        })
        .to_string();
        let (status, headers, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            None,
            None,
            Some(accept),
            Some("2025-06-18"),
            Some(&init),
        );
        assert_eq!(status, 200, "{body}");
        assert!(headers
            .to_ascii_lowercase()
            .contains("mcp-protocol-version: 2025-06-18"));
        let init: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "Orbiter");
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            None,
            None,
            Some(accept),
            Some("2025-06-18"),
            Some(note),
        );
        assert_eq!(status, 202, "{body}");
        assert!(body.is_empty());

        let search = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "index_search", "arguments": { "query": "budget" } }
        })
        .to_string();
        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            None,
            None,
            Some(accept),
            Some("2025-06-18"),
            Some(&search),
        );
        assert_eq!(status, 200, "{body}");
        assert!(
            !body.contains(&token),
            "the index reply must not carry the pairing token"
        );
        let reply: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(reply["result"]["isError"], false);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        let found: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(found["items"][0]["title"], "Budget draft");
        assert!(found["items"][0].get("messages").is_none());

        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            None,
            None,
            None,
            Some(accept),
            None,
            Some(&search),
        );
        assert_eq!(status, 401, "{body}");

        let (status, _, body) = exchange(
            port,
            "POST",
            &format!("/mcp?token={token}"),
            None,
            None,
            None,
            Some(accept),
            None,
            Some(&search),
        );
        assert_eq!(status, 401, "{body}");

        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            Some("https://example.com"),
            None,
            Some(accept),
            None,
            Some(&search),
        );
        assert_eq!(status, 403, "{body}");

        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            None,
            Some("evil.example"),
            Some(accept),
            None,
            Some(&search),
        );
        assert_eq!(status, 403, "{body}");

        let (status, _, body) = exchange(
            port,
            "GET",
            "/mcp",
            Some(&token),
            None,
            None,
            Some(accept),
            None,
            None,
        );
        assert_eq!(status, 405, "{body}");
        assert!(body.contains("event stream"), "{body}");

        let (status, _, body) = exchange(
            port,
            "POST",
            "/mcp",
            Some(&token),
            None,
            None,
            Some("text/event-stream"),
            None,
            Some(&search),
        );
        assert_eq!(status, 406, "{body}");

        thread.join().unwrap();
    }

    /// Rotation holds the token lock, then the database. An MCP request that took the database
    /// first and then waited for the token would freeze both. Auth has to finish before the
    /// database lock, which is what leaves the database free while this holds the token.
    #[test]
    fn an_mcp_request_does_not_hold_the_database_while_rotation_holds_the_token() {
        let token = "ef".repeat(32);
        let db = Mutex::new(rusqlite::Connection::open_in_memory().unwrap());
        let service = Service {
            port: 41479,
            token: Mutex::new(token.clone()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        let server = tiny_http::Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let port = server.server_addr().to_ip().expect("loopback").port();
        let token_guard = service.token.lock().unwrap_or_else(PoisonError::into_inner);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let database_free = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut request = server
                    .recv_timeout(Duration::from_secs(5))
                    .expect("recv")
                    .expect("request");
                started_tx.send(()).unwrap();
                let reply = respond_mcp(&service, &db, &mut request);
                let _ = request.respond(reply);
            });
            scope.spawn(|| {
                let (status, _, body) = exchange(
                    port,
                    "POST",
                    "/mcp",
                    Some(&token),
                    None,
                    None,
                    Some("application/json"),
                    None,
                    Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
                );
                assert_eq!(status, 200, "{body}");
            });
            started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            std::thread::sleep(Duration::from_millis(40));
            let database_free = db.try_lock().is_ok();
            drop(token_guard);
            database_free
        });
        assert!(
            database_free,
            "MCP held the database while waiting for the token lock rotation already holds"
        );
    }

    /// A prompt from desktop Find goes to the paired extension once, and only to it (#354).
    #[test]
    fn a_find_prompt_is_claimed_over_loopback_by_the_paired_browser_only() {
        const LINK: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
        let token = "ab".repeat(32);
        let service = Service {
            port: 41479,
            token: Mutex::new(token.clone()),
            pair_until: Mutex::new(None),
            voice: Default::default(),
            handoffs: Default::default(),
        };
        let chat = "https://chatgpt.com/c/abc";
        let link = service
            .handoffs
            .queue("ph-1".into(), "chatgpt", chat, "update", Instant::now())
            .unwrap();
        assert_eq!(link.url, format!("{chat}#orbiter-prime=ph-1"));

        let server = tiny_http::Server::http(format!("{BIND_HOST}:0")).expect("bind");
        let port = server.server_addr().to_ip().expect("loopback").port();
        let call =
            |path: &str, token: Option<&str>, origin: &str, host: Option<&str>, body: &str| {
                std::thread::scope(|scope| {
                    let served = scope.spawn(|| {
                        let mut request = server
                            .recv_timeout(Duration::from_secs(5))
                            .expect("recv")
                            .expect("request");
                        let value = |name: &'static str| {
                            request
                                .headers()
                                .iter()
                                .find(|header| header.field.equiv(name))
                                .map(|header| header.value.to_string())
                        };
                        let (auth, host) = (value("Authorization"), value("Host"));
                        let caller = caller_of(value("Origin"));
                        let claim = request.url() == "/primes/claim";
                        let (reply, placed) = respond_prime(
                            &service,
                            claim,
                            &caller,
                            auth.as_deref(),
                            host.as_deref(),
                            &mut request,
                        );
                        let _ = request.respond(reply);
                        placed
                    });
                    let (status, _, body) = exchange(
                        port,
                        "POST",
                        path,
                        token,
                        Some(origin),
                        host,
                        None,
                        None,
                        Some(body),
                    );
                    (status, body, served.join().unwrap())
                })
            };

        let id = r#"{"id":"ph-1"}"#;
        let paired = Some(token.as_str());
        for (token, origin, host, expected) in [
            (None, LINK, None, 401),
            (Some("wrong"), LINK, None, 401),
            (paired, "https://chatgpt.com", None, 403),
            (paired, LINK, Some("rebind.example"), 403),
        ] {
            let (status, body, _) = call("/primes/claim", token, origin, host, id);
            assert_eq!(status, expected, "{body}");
            assert!(!body.contains("update"), "{body}");
        }

        let done = r#"{"id":"ph-1","ok":true,"report":"The prompt is in the composer."}"#;
        let early = call("/primes/result", paired, LINK, None, done);
        assert_eq!((early.0, early.2), (409, None));
        let (status, body, _) = call("/primes/claim", paired, LINK, None, id);
        assert_eq!(status, 200, "{body}");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["prime"]["prompt"], "update");
        assert_eq!(body["prime"]["url"], chat);
        assert_eq!(body["prime"]["provider"], "chatgpt");
        assert_eq!(call("/primes/claim", paired, LINK, None, id).0, 404);
        assert_eq!(call("/primes/result", paired, LINK, None, id).0, 400);

        let (status, _, placed) = call("/primes/result", paired, LINK, None, done);
        assert_eq!(status, 200);
        let placed = placed.expect("the window is told");
        assert!(placed.ok);
        assert_eq!(placed.report, "The prompt is in the composer.");
    }

    fn exchange(
        port: u16,
        method: &str,
        path: &str,
        token: Option<&str>,
        origin: Option<&str>,
        host: Option<&str>,
        accept: Option<&str>,
        protocol: Option<&str>,
        body: Option<&str>,
    ) -> (u16, String, String) {
        use std::io::Write;
        let body = body.unwrap_or("");
        let host = host
            .map(str::to_string)
            .unwrap_or_else(|| format!("127.0.0.1:{port}"));
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(token) = token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        if let Some(origin) = origin {
            head.push_str(&format!("Origin: {origin}\r\n"));
        }
        if let Some(accept) = accept {
            head.push_str(&format!("Accept: {accept}\r\n"));
        }
        if let Some(protocol) = protocol {
            head.push_str(&format!("MCP-Protocol-Version: {protocol}\r\n"));
        }
        if method == "POST" {
            head.push_str("Content-Type: application/json\r\n");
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
        let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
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

    /// The rows the Grok scanner emits, posted the way Orbiter Link posts them: projects, then
    /// bots, then chats. Search and the project list are the companion's own index.
    #[test]
    fn a_grok_session_reaches_search_and_the_project_list() {
        let scanned: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/grok.scanned.json"))
                .expect("scanned fixture");
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        for key in ["projects", "bots", "chats"] {
            let items = scanned[key].as_array().expect(key);
            let mut workspace = crate::store::load_value(&conn).unwrap();
            let merged = merge_chats(&mut workspace, items);
            assert!(
                merged.rejected.is_empty(),
                "{} rejected {:?}",
                key,
                merged.rejected
            );
            let changed: Vec<serde_json::Value> = merged
                .added
                .iter()
                .chain(merged.linked.iter())
                .chain(merged.renamed.iter())
                .chain(merged.stamped.iter())
                .cloned()
                .collect();
            assert_eq!(changed.len(), items.len(), "{key}");
            crate::store::save_import(&conn, &changed, &[]).unwrap();
        }
        let projects = index::find(&conn, "", Some("grok"), Some("project"), 30).unwrap();
        let titles: Vec<&str> = projects
            .iter()
            .filter_map(|item| item["title"].as_str())
            .collect();
        assert!(titles.contains(&"Field notes"));
        assert!(titles.contains(&"Same shape as a bot"));
        assert!(titles.contains(&"Field bot"));
        let bot = projects
            .iter()
            .find(|item| item["title"] == "Field bot")
            .expect("bot");
        assert_eq!(bot["type"], "project");
        assert_eq!(bot["tags"], serde_json::json!(["bot"]));
        assert_eq!(
            bot["url"],
            "https://grok.com/bot/b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0"
        );
        let notes = index::find(&conn, "Field notes", Some("grok"), None, 30).unwrap();
        assert_eq!(notes[0]["title"], "Field notes");
        assert_eq!(notes[0]["type"], "project");
        let inside =
            index::find(&conn, "Inside the project", Some("grok"), Some("chat"), 30).unwrap();
        assert_eq!(
            inside[0]["projectId"],
            "grok-project-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"
        );
        let with_bot = index::find(&conn, "With the bot", Some("grok"), Some("chat"), 30).unwrap();
        assert_eq!(
            with_bot[0]["projectId"],
            "grok-bot-b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0"
        );
        let only = index::find(
            &conn,
            "Only on the bot list",
            Some("grok"),
            Some("chat"),
            30,
        )
        .unwrap();
        assert_eq!(only[0]["projectId"], with_bot[0]["projectId"]);
        let loose =
            index::find(&conn, "Unlisted bot chat", Some("grok"), Some("chat"), 30).unwrap();
        assert_eq!(loose[0]["projectId"], "");
        let all = index::find(&conn, "", Some("grok"), None, 40).unwrap();
        let blob = serde_json::to_string(&all).unwrap();
        assert!(!blob.contains("the words"));
        assert!(!blob.contains("do not store"));
        assert!(!blob.contains("conversationStarters"));
    }
}
