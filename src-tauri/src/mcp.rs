//! MCP for the local index. stdio for Claude Desktop, and the same JSON-RPC for loopback HTTP.
//!
//! Tool results are built by [`crate::index`], which keeps an allowlist of fields. This module
//! also refuses argument names that would only exist to carry a transcript, a cookie, or a key.

use crate::index;
use crate::providers;
use crate::renames::{self, Request};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const BANNED_KEYS: &[&str] = &[
    "messages",
    "message",
    "content",
    "body",
    "cookies",
    "cookie",
    "token",
    "password",
    "apiKey",
    "api_key",
    "authorization",
    "secret",
];

/// Protocol versions this server will speak. A client that asks for one of these gets it back.
/// Anything else is answered with [`LATEST_PROTOCOL`], which is the newest version implemented
/// here — the specification says to answer with the latest supported version, not the oldest.
pub const PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

pub const LATEST_PROTOCOL: &str = "2025-11-25";

const INSTRUCTIONS: &str =
    "Orbiter stores titles, links, notes and tags for the person's own chats. \
It never returns chat messages, cookies, or keys. \
propose_renames and queue_renames only queue a rename; they do not change the provider. \
Orbiter Link, in the person's browser, applies the queue. \
A useful request is: organize my chats and propose renames.";

pub fn handle(conn: &Connection, message: &Value) -> Option<Value> {
    if !message.is_object() {
        return Some(error(
            Value::Null,
            -32600,
            "MCP messages must be JSON objects.",
        ));
    }
    let method = message["method"].as_str().unwrap_or("");
    let id = message.get("id").cloned();
    if id.is_none() {
        // A notification, including `notifications/initialized`. There is no reply.
        return None;
    }
    let id = id.unwrap();
    if method.is_empty() {
        return Some(error(id, -32600, "The MCP message has no method."));
    }
    let result = match method {
        "initialize" => Ok(initialize(&message["params"])),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => call_tool(conn, &message["params"]),
        other => Err(format!(
            "Orbiter has no MCP method '{other}'. It implements initialize, ping, tools/list, and tools/call."
        )),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => error(id, -32601, &message),
    })
}

fn initialize(params: &Value) -> Value {
    let requested = params["protocolVersion"]
        .as_str()
        .unwrap_or(LATEST_PROTOCOL);
    let version = if PROTOCOL_VERSIONS.contains(&requested) {
        requested
    } else {
        LATEST_PROTOCOL
    };
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "Orbiter", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "index_list",
            "description": "List saved chats and projects. Returns titles, links, notes and tags only. Never message content, cookies, or keys.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string", "description": "claude, chatgpt, codex, claude-code, grok, gemini, or copilot" },
                    "type": { "type": "string", "enum": ["chat", "project"] },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "index_search",
            "description": "Search titles, links, notes and tags. Message text is never searched here, even when the person has turned it on in Orbiter.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "provider": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "additionalProperties": false
            }
        },
        tool_rename("propose_renames", "Queue renames for the person's browser to apply. Does not rename anything itself. Same operation as queue_renames."),
        tool_rename("queue_renames", "Queue renames for the person's browser to apply. Same operation as propose_renames. Each item needs itemId, url, provider, and title (or newTitle)."),
        {
            "name": "rename_status",
            "description": "Show queued, running and finished renames. Statuses: queued, running, waiting_for_user, applied, skipped, failed, stopped.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "status": { "type": "string" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "item_tag",
            "description": "Add, remove, or replace tags on one saved item. Tags are labels, not chat content.",
            "inputSchema": {
                "type": "object",
                "required": ["itemId"],
                "properties": {
                    "itemId": { "type": "string" },
                    "tag": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "action": { "type": "string", "enum": ["add", "remove", "set"] }
                },
                "additionalProperties": false
            }
        }
    ])
}

fn tool_rename(name: &str, description: &str) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "required": ["renames"],
            "properties": {
                "renames": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["itemId", "url", "provider"],
                        "properties": {
                            "itemId": { "type": "string" },
                            "url": { "type": "string" },
                            "provider": { "type": "string", "enum": ["claude", "chatgpt", "grok"] },
                            "title": { "type": "string", "description": "The new title" },
                            "newTitle": { "type": "string", "description": "Alias of title" }
                        },
                        "additionalProperties": false
                    }
                }
            },
            "additionalProperties": false
        }
    })
}

fn call_tool(conn: &Connection, params: &Value) -> Result<Value, String> {
    let name = params["name"].as_str().unwrap_or("");
    if name.is_empty() {
        return Ok(tool_error("tools/call needs a tool name."));
    }
    let arguments = if params.get("arguments").is_none() || params["arguments"].is_null() {
        Value::Object(Default::default())
    } else {
        params["arguments"].clone()
    };
    if let Err(reason) = banned_keys(&arguments) {
        return Ok(tool_error(&reason));
    }
    let outcome = match name {
        "index_list" => index_list(conn, &arguments),
        "index_search" => index_search(conn, &arguments),
        "propose_renames" | "queue_renames" => queue_renames(conn, &arguments),
        "rename_status" => rename_status(conn, &arguments),
        "item_tag" => item_tag(conn, &arguments),
        other => Err(format!(
            "Orbiter has no tool '{other}'. It has index_list, index_search, propose_renames, queue_renames, rename_status, and item_tag."
        )),
    };
    Ok(match outcome {
        Ok(value) => tool_ok(&value),
        Err(message) => tool_error(&message),
    })
}

fn tool_ok(value: &Value) -> Value {
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()) }],
        "isError": false
    })
}

fn tool_error(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true
    })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn banned_keys(value: &Value) -> Result<(), String> {
    let mut found = Vec::new();
    walk_keys(value, &mut found);
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Orbiter refused the field '{}'. Tools take titles, links, ids, notes and tags, and never chat content, cookies, or keys.",
            found.join(", ")
        ))
    }
}

fn walk_keys(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if BANNED_KEYS.iter().any(|banned| banned == &key) {
                    found.push(key.clone());
                }
                walk_keys(child, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_keys(item, found);
            }
        }
        _ => {}
    }
}

fn limit_of(arguments: &Value) -> Result<usize, String> {
    match arguments.get("limit") {
        None | Some(Value::Null) => Ok(50),
        Some(value) => {
            let limit = value
                .as_u64()
                .ok_or("limit must be a number from 1 to 200.")?;
            if !(1..=200).contains(&limit) {
                return Err("limit must be a number from 1 to 200.".into());
            }
            Ok(limit as usize)
        }
    }
}

fn provider_of(arguments: &Value) -> Result<Option<String>, String> {
    match arguments.get("provider").and_then(Value::as_str) {
        None => Ok(None),
        Some(provider) => {
            if providers::PROVIDER_HOSTS
                .iter()
                .any(|(id, _)| *id == provider)
            {
                Ok(Some(provider.to_string()))
            } else {
                Err(format!(
                    "Unknown service '{provider}'. Orbiter knows {}.",
                    crate::providers::known_services()
                ))
            }
        }
    }
}

fn kind_of(arguments: &Value) -> Result<Option<&str>, String> {
    match arguments.get("type").and_then(Value::as_str) {
        None => Ok(None),
        Some(kind @ ("chat" | "project")) => Ok(Some(kind)),
        Some(kind) => Err(format!("Unknown type '{kind}'. Use chat or project.")),
    }
}

fn index_list(conn: &Connection, arguments: &Value) -> Result<Value, String> {
    let provider = provider_of(arguments)?;
    let kind = kind_of(arguments)?;
    let rows = index::list(conn, provider.as_deref(), kind, limit_of(arguments)?)?;
    Ok(json!({ "items": rows }))
}

fn index_search(conn: &Connection, arguments: &Value) -> Result<Value, String> {
    let query = arguments["query"].as_str().unwrap_or("").trim();
    if query.is_empty() {
        return Err("index_search needs a query.".into());
    }
    let provider = provider_of(arguments)?;
    let hits = index::search(
        conn,
        &index::SearchQuery {
            text: query.to_string(),
            provider,
            limit: Some(limit_of(arguments)?),
            mode: index::MatchMode::Substring,
            ..index::SearchQuery::default()
        },
    )?;
    Ok(json!({ "items": hits.into_iter().map(|hit| hit.item).collect::<Vec<_>>() }))
}

fn queue_renames(conn: &Connection, arguments: &Value) -> Result<Value, String> {
    let rows = arguments["renames"].as_array().ok_or(
        "propose_renames needs a renames list. Each entry has itemId, url, provider, and title.",
    )?;
    let mut requests = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let place = index + 1;
        let item_id = row["itemId"].as_str().unwrap_or("").trim();
        if item_id.is_empty() {
            return Err(format!("Rename {place} has no itemId."));
        }
        let url = row["url"].as_str().unwrap_or("").trim();
        if url.is_empty() {
            return Err(format!("Rename {place} has no url."));
        }
        let provider = row["provider"].as_str().unwrap_or("").trim();
        if provider.is_empty() {
            return Err(format!("Rename {place} has no provider."));
        }
        let title = row["title"]
            .as_str()
            .or_else(|| row["newTitle"].as_str())
            .unwrap_or("")
            .trim();
        if title.is_empty() {
            return Err(format!(
                "Rename {place} has no title. Send title or newTitle."
            ));
        }
        requests.push(Request {
            item_id: item_id.to_string(),
            url: url.to_string(),
            provider: provider.to_string(),
            title: title.to_string(),
        });
    }
    let queued = renames::queue(conn, &requests).map_err(|fail| fail.message)?;
    Ok(json!({ "queued": queued }))
}

fn rename_status(conn: &Connection, arguments: &Value) -> Result<Value, String> {
    let status = arguments.get("status").and_then(Value::as_str);
    let mut rows = renames::list(conn, status).map_err(|fail| fail.message)?;
    if let Some(id) = arguments.get("id").and_then(Value::as_str) {
        rows.retain(|row| row["id"].as_str() == Some(id));
        if rows.is_empty() {
            return Err(format!("No rename has id '{id}'."));
        }
    }
    Ok(json!({ "renames": rows }))
}

fn item_tag(conn: &Connection, arguments: &Value) -> Result<Value, String> {
    let item_id = arguments["itemId"].as_str().unwrap_or("").trim();
    if item_id.is_empty() {
        return Err("item_tag needs an itemId.".into());
    }
    let action = arguments
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("add");
    let mut tags = Vec::new();
    match (arguments.get("tag"), arguments.get("tags")) {
        (Some(_), Some(_)) => {
            return Err("Pass tag or tags, not both.".into());
        }
        (Some(tag), None) => {
            let tag = tag.as_str().ok_or("tag must be text.")?;
            tags.push(tag.to_string());
        }
        (None, Some(list)) => {
            let list = list.as_array().ok_or("tags must be a list of text.")?;
            for tag in list {
                tags.push(tag.as_str().ok_or("Each tag must be text.")?.to_string());
            }
        }
        (None, None) => return Err("item_tag needs a tag or a tags list.".into()),
    }
    let item = index::tag(conn, item_id, &tags, action)?;
    Ok(json!({ "item": item }))
}

enum Framing {
    Headers,
    Lines,
}

/// Speaks MCP on stdin/stdout. Logs go to stderr: stdout is the protocol.
pub fn serve(conn: &Connection) -> i32 {
    let mut input = std::io::BufReader::new(std::io::stdin());
    let mut output = std::io::stdout();
    let mut framing = None;
    loop {
        let message = match read_message(&mut input, &mut framing) {
            Ok(Some(message)) => message,
            Ok(None) => return 0,
            Err(error) => {
                eprintln!("Orbiter stopped reading MCP: {error}");
                return 1;
            }
        };
        if let Some(reply) = handle(conn, &message) {
            if let Err(error) = write_message(&mut output, &reply, framing.as_ref()) {
                eprintln!("Orbiter could not write an MCP reply: {error}");
                return 1;
            }
        }
    }
}

fn read_message(
    input: &mut impl BufRead,
    framing: &mut Option<Framing>,
) -> Result<Option<Value>, String> {
    let mut line = String::new();
    loop {
        line.clear();
        let read = input
            .read_line(&mut line)
            .map_err(|e| format!("Could not read MCP input: {e}"))?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(length) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("Content-Length:"))
        {
            let length: usize = length.trim().parse().map_err(|_| {
                format!("Orbiter could not read the MCP Content-Length '{trimmed}'.")
            })?;
            if length > 1024 * 1024 {
                return Err(
                    "That MCP message is larger than 1 MB, so Orbiter did not read it.".into(),
                );
            }
            loop {
                line.clear();
                input
                    .read_line(&mut line)
                    .map_err(|e| format!("Could not read MCP headers: {e}"))?;
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            input
                .read_exact(&mut body)
                .map_err(|e| format!("The MCP message ended early: {e}"))?;
            *framing = Some(Framing::Headers);
            return serde_json::from_slice(&body)
                .map(Some)
                .map_err(|e| format!("The MCP message was not JSON: {e}"));
        }
        if trimmed.starts_with('{') {
            *framing = Some(Framing::Lines);
            return serde_json::from_str(trimmed)
                .map(Some)
                .map_err(|e| format!("The MCP message was not JSON: {e}"));
        }
        return Err(format!(
            "Orbiter could not read that MCP message. It expects one JSON object per line, or Content-Length framing. It got: {trimmed}"
        ));
    }
}

fn write_message(
    output: &mut impl Write,
    message: &Value,
    framing: Option<&Framing>,
) -> Result<(), String> {
    let body = serde_json::to_vec(message).map_err(|e| e.to_string())?;
    match framing {
        Some(Framing::Lines) => {
            output.write_all(&body).map_err(|e| e.to_string())?;
            output.write_all(b"\n").map_err(|e| e.to_string())?;
        }
        _ => {
            // Claude Desktop speaks Content-Length. A client that has not sent a message yet
            // still gets that framing, which is the older and more common stdio shape.
            write!(output, "Content-Length: {}\r\n\r\n", body.len()).map_err(|e| e.to_string())?;
            output.write_all(&body).map_err(|e| e.to_string())?;
        }
    }
    output.flush().map_err(|e| e.to_string())
}

pub fn cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("install") => match crate::claude_desktop::install_cli(&args[1..]) {
            Ok(message) => {
                println!("{message}");
                0
            }
            Err(error) => {
                eprintln!("{error}");
                1
            }
        },
        Some(other) => {
            eprintln!(
                "Unknown Orbiter command 'mcp {other}'. Use 'orbiter mcp' for the server, or 'orbiter mcp install' to connect Claude Desktop."
            );
            2
        }
        None => match crate::paths::open_orbit_database() {
            Ok(conn) => serve(&conn),
            Err(error) => {
                eprintln!("{error}");
                1
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::save_window(
            &conn,
            &json!({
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
        conn
    }

    fn call(conn: &Connection, name: &str, arguments: Value) -> Value {
        let reply = handle(
            conn,
            &json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            }),
        )
        .unwrap();
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(reply["result"]["isError"], false, "{text}");
        serde_json::from_str(text).unwrap()
    }

    fn keys(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    found.push(key.clone());
                    keys(child, found);
                }
            }
            Value::Array(items) => {
                for item in items {
                    keys(item, found);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn tools_list_and_search_without_secret_fields() {
        let conn = conn();
        let init = handle(
            &conn,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}),
        )
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init["result"]["serverInfo"]["name"], "Orbiter");
        let newest = handle(
            &conn,
            &json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2099-01-01","clientInfo":{"name":"url-client","version":"1"}}}),
        )
        .unwrap();
        assert_eq!(newest["result"]["protocolVersion"], LATEST_PROTOCOL);
        assert!(init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("never"));
        assert!(handle(
            &conn,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none());

        let listed = call(&conn, "index_list", json!({}));
        let mut found = Vec::new();
        keys(&listed, &mut found);
        for banned in [
            "cookies", "cookie", "messages", "token", "apiKey", "password", "content",
        ] {
            assert!(!found.iter().any(|key| key == banned), "{banned}");
        }
        assert_eq!(listed["items"][0]["title"], "Budget draft");
        let found = call(&conn, "index_search", json!({"query": "q3"}));
        assert_eq!(found["items"].as_array().unwrap().len(), 1);
        let missing = call(&conn, "index_search", json!({"query": "no such chat"}));
        assert!(missing["items"].as_array().unwrap().is_empty());
    }

    #[test]
    fn propose_renames_accepts_new_title_and_refuses_a_transcript() {
        let conn = conn();
        let queued = call(
            &conn,
            "propose_renames",
            json!({
                "renames": [{
                    "itemId": "c1",
                    "url": "https://chatgpt.com/c/c1",
                    "provider": "chatgpt",
                    "newTitle": "Q3 budget"
                }]
            }),
        );
        assert_eq!(queued["queued"][0]["status"], "queued");
        assert_eq!(queued["queued"][0]["title"], "Q3 budget");
        let id = queued["queued"][0]["id"].as_str().unwrap();
        let status = call(&conn, "rename_status", json!({"id": id}));
        assert_eq!(status["renames"][0]["itemId"], "c1");

        let reply = handle(
            &conn,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "queue_renames",
                    "arguments": { "renames": [], "messages": ["the whole chat"] }
                }
            }),
        )
        .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("messages"), "{text}");
    }

    #[test]
    fn item_tag_round_trips_and_a_blank_search_fails_loudly() {
        let conn = conn();
        let tagged = call(
            &conn,
            "item_tag",
            json!({"itemId": "c1", "tag": "finance", "action": "add"}),
        );
        assert_eq!(tagged["item"]["tags"][0], "finance");
        let reply = handle(
            &conn,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "index_search", "arguments": { "query": "  " } }
            }),
        )
        .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("needs a query"));
    }

    #[test]
    fn line_and_header_framing_both_read() {
        let mut lines =
            std::io::Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n");
        let mut mode = None;
        let message = read_message(&mut lines, &mut mode).unwrap().unwrap();
        assert_eq!(message["method"], "ping");
        assert!(matches!(mode, Some(Framing::Lines)));

        let body = br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
        let raw = format!("Content-Length: {}\r\n\r\n", body.len());
        let mut bytes = raw.into_bytes();
        bytes.extend_from_slice(body);
        let mut headers = std::io::Cursor::new(bytes);
        let mut mode = None;
        let message = read_message(&mut headers, &mut mode).unwrap().unwrap();
        assert_eq!(message["id"], 2);
        assert!(matches!(mode, Some(Framing::Headers)));
    }
}
