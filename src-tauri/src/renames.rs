//! Renames Orbiter has queued and Orbiter Link has not applied yet.
//!
//! Orbiter records the instruction. The person's own browser applies it and reports what happened.
//! Nothing in this module opens a page or talks to a provider.

use crate::providers;
use crate::store;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS renames (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL,
    url TEXT NOT NULL,
    provider TEXT NOT NULL,
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS renames_one_open ON renames(item_id)
    WHERE status IN ('queued', 'running', 'waiting_for_user');
";

pub const STATUSES: &[&str] = &[
    "queued",
    "running",
    "waiting_for_user",
    "applied",
    "skipped",
    "failed",
    "stopped",
];

#[derive(Debug)]
pub struct Fail {
    pub status: u16,
    pub message: String,
}

impl Fail {
    fn bad(message: impl Into<String>) -> Self {
        Self {
            status: 400,
            message: message.into(),
        }
    }
    fn conflict(message: impl Into<String>) -> Self {
        Self {
            status: 409,
            message: message.into(),
        }
    }
    fn missing(message: impl Into<String>) -> Self {
        Self {
            status: 404,
            message: message.into(),
        }
    }
}

#[derive(Debug)]
pub struct Reported {
    pub rename: Value,
    /// The index row after an applied rename, so the window can show the new title.
    pub item: Option<Value>,
}

pub fn ensure(conn: &Connection) -> Result<(), Fail> {
    conn.execute_batch(SCHEMA)
        .map_err(|e| Fail::bad(format!("Orbiter could not prepare the rename queue: {e}")))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn row_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "itemId": row.get::<_, String>(1)?,
        "url": row.get::<_, String>(2)?,
        "provider": row.get::<_, String>(3)?,
        "title": row.get::<_, String>(4)?,
        "status": row.get::<_, String>(5)?,
        "reason": row.get::<_, String>(6)?,
        "created": row.get::<_, i64>(7)?,
        "updated": row.get::<_, i64>(8)?,
    }))
}

const SELECT: &str =
    "SELECT id, item_id, url, provider, title, status, reason, created, updated FROM renames";

fn load_id(conn: &Connection, id: &str) -> Result<Value, Fail> {
    conn.query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_json)
        .optional()
        .map_err(|e| Fail::bad(e.to_string()))?
        .ok_or_else(|| Fail::missing(format!("No rename has id '{id}'.")))
}

pub struct Request {
    pub item_id: String,
    pub url: String,
    pub provider: String,
    pub title: String,
}

/// Checks the whole batch, then writes it. One bad instruction queues nothing.
pub fn queue(conn: &Connection, requests: &[Request]) -> Result<Vec<Value>, Fail> {
    ensure(conn)?;
    if requests.is_empty() {
        return Err(Fail::bad(
            "No rename was included. Each one needs an item id, a url, a provider, and a new title.",
        ));
    }
    if requests.len() > 40 {
        return Err(Fail::bad(
            "At most 40 renames can be queued at once. Split the list and send it again.",
        ));
    }
    let document = store::load_value(conn).map_err(Fail::bad)?;
    let items = document["items"].as_array().cloned().unwrap_or_default();
    let mut prepared = Vec::with_capacity(requests.len());
    let mut seen = std::collections::HashSet::<String>::new();
    for (index, request) in requests.iter().enumerate() {
        let place = index + 1;
        if !seen.insert(request.item_id.clone()) {
            return Err(Fail::bad(format!(
                "Rename {place} repeats '{}'. A chat can only be queued once.",
                request.item_id
            )));
        }
        let item = items
            .iter()
            .find(|item| item["id"].as_str() == Some(request.item_id.as_str()))
            .ok_or_else(|| {
                Fail::bad(format!(
                    "Rename {place} names '{id}', and Orbiter has no saved chat with that id.",
                    id = request.item_id
                ))
            })?;
        if !matches!(request.provider.as_str(), "claude" | "chatgpt" | "grok") {
            return Err(Fail::bad(format!(
                "Rename {place} is for '{}'. Renames are applied in the browser on claude.ai, chatgpt.com, and grok.com.",
                request.provider
            )));
        }
        if item["provider"].as_str() != Some(request.provider.as_str()) {
            return Err(Fail::bad(format!(
                "Rename {place} says '{}', but '{}' is saved as '{}'.",
                request.provider,
                request.item_id,
                item["provider"].as_str().unwrap_or("")
            )));
        }
        let url =
            providers::validate_chat_url(&request.url, &request.provider).map_err(|reason| {
                Fail::bad(format!(
                    "Rename {place} has a link Orbiter will not queue: {reason}"
                ))
            })?;
        let stored = item["url"].as_str().unwrap_or("");
        let stored_url = providers::validate_chat_url(stored, &request.provider).map_err(|_| {
            Fail::bad(format!(
                "Rename {place} cannot be queued because the saved link for '{}' is not an official one.",
                request.item_id
            ))
        })?;
        if url != stored_url {
            return Err(Fail::bad(format!(
                "Rename {place} names a different link from the one saved for '{}'.",
                request.item_id
            )));
        }
        let title = request.title.trim();
        if title.is_empty() {
            return Err(Fail::bad(format!("Rename {place} has an empty title.")));
        }
        if title.chars().count() > 120 {
            return Err(Fail::bad(format!(
                "Rename {place} has a title longer than 120 characters."
            )));
        }
        if item["title"].as_str() == Some(title) {
            return Err(Fail::bad(format!(
                "'{}' is already called '{title}', so nothing was queued.",
                request.item_id
            )));
        }
        let open: Option<String> = conn
            .query_row(
                "SELECT status FROM renames WHERE item_id = ?1 AND status IN ('queued', 'running', 'waiting_for_user')",
                [request.item_id.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| Fail::bad(e.to_string()))?;
        if let Some(status) = open {
            return Err(Fail::conflict(format!(
                "A rename for '{}' is already {status}. Wait for it, or report a result, before queueing another.",
                request.item_id
            )));
        }
        prepared.push((
            request.item_id.clone(),
            url.to_string(),
            request.provider.clone(),
            title.to_string(),
        ));
    }

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| Fail::bad(e.to_string()))?;
    let mut queued = Vec::with_capacity(prepared.len());
    let at = now_ms();
    for (item_id, url, provider, title) in prepared {
        let id: String = tx
            .query_row("SELECT 'rn-' || lower(hex(randomblob(8)))", [], |row| {
                row.get(0)
            })
            .map_err(|e| Fail::bad(e.to_string()))?;
        tx.execute(
            "INSERT INTO renames (id, item_id, url, provider, title, status, reason, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', '', ?6, ?6)",
            params![id, item_id, url, provider, title, at],
        )
        .map_err(|e| {
            if matches!(
                e,
                rusqlite::Error::SqliteFailure(err, _)
                    if err.code == rusqlite::ErrorCode::ConstraintViolation
            ) {
                Fail::conflict(format!(
                    "A rename for '{item_id}' is already open, so this one was not queued."
                ))
            } else {
                Fail::bad(e.to_string())
            }
        })?;
        queued.push(load_id(&tx, &id)?);
    }
    tx.commit().map_err(|e| Fail::bad(e.to_string()))?;
    Ok(queued)
}

pub fn list(conn: &Connection, status: Option<&str>) -> Result<Vec<Value>, Fail> {
    ensure(conn)?;
    if let Some(status) = status {
        if !STATUSES.contains(&status) {
            return Err(Fail::bad(format!(
                "Unknown rename status '{status}'. Orbiter uses {}.",
                STATUSES.join(", ")
            )));
        }
    }
    let mut statement = match status {
        Some(_) => conn
            .prepare(&format!("{SELECT} WHERE status = ?1 ORDER BY created, id"))
            .map_err(|e| Fail::bad(e.to_string()))?,
        None => conn
            .prepare(&format!("{SELECT} ORDER BY created, id"))
            .map_err(|e| Fail::bad(e.to_string()))?,
    };
    let rows = match status {
        Some(status) => statement.query_map([status], row_json),
        None => statement.query_map([], row_json),
    }
    .map_err(|e| Fail::bad(e.to_string()))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| Fail::bad(e.to_string()))
}

pub fn claim(conn: &Connection, id: &str) -> Result<Value, Fail> {
    ensure(conn)?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| Fail::bad(e.to_string()))?;
    let current = load_id(&tx, id)?;
    let status = current["status"].as_str().unwrap_or("");
    if status != "queued" {
        return Err(Fail::conflict(format!(
            "Rename '{id}' is {status}, so it was not claimed. Only a queued rename can be claimed."
        )));
    }
    let at = now_ms();
    // The status check in the UPDATE is what makes two claims unable to both win.
    let changed = tx
        .execute(
            "UPDATE renames SET status = 'running', updated = ?1 WHERE id = ?2 AND status = 'queued'",
            params![at, id],
        )
        .map_err(|e| Fail::bad(e.to_string()))?;
    if changed == 0 {
        let status = load_id(&tx, id)?["status"]
            .as_str()
            .unwrap_or("gone")
            .to_string();
        return Err(Fail::conflict(format!(
            "Rename '{id}' is {status}, so it was not claimed."
        )));
    }
    let rename = load_id(&tx, id)?;
    tx.commit().map_err(|e| Fail::bad(e.to_string()))?;
    Ok(rename)
}

pub fn report(conn: &Connection, id: &str, status: &str, reason: &str) -> Result<Reported, Fail> {
    ensure(conn)?;
    // Migrate before the write transaction. Doing it inside would try to open a second one.
    store::migrate(conn).map_err(Fail::bad)?;
    if !STATUSES.contains(&status) || status == "queued" {
        return Err(Fail::bad(format!(
            "Cannot report status '{status}'. Use running, waiting_for_user, applied, skipped, failed, or stopped."
        )));
    }
    let reason = reason.trim();
    if matches!(
        status,
        "failed" | "skipped" | "waiting_for_user" | "stopped"
    ) && reason.is_empty()
    {
        return Err(Fail::bad(format!(
            "A rename reported as {status} needs a reason."
        )));
    }
    if reason.chars().count() > 240 {
        return Err(Fail::bad(
            "That reason is longer than 240 characters.".to_string(),
        ));
    }
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| Fail::bad(e.to_string()))?;
    let current = load_id(&tx, id)?;
    let now_status = current["status"].as_str().unwrap_or("");
    if matches!(now_status, "applied" | "skipped" | "failed" | "stopped") {
        if now_status == status {
            return Ok(Reported {
                rename: current,
                item: None,
            });
        }
        return Err(Fail::conflict(format!(
            "Rename '{id}' is already {now_status}, so it was not changed to {status}."
        )));
    }
    if !matches!(now_status, "running" | "waiting_for_user") {
        return Err(Fail::conflict(format!(
            "Rename '{id}' is {now_status}. Claim it before reporting a result."
        )));
    }
    let at = now_ms();
    tx.execute(
        "UPDATE renames SET status = ?1, reason = ?2, updated = ?3 WHERE id = ?4",
        params![status, reason, at, id],
    )
    .map_err(|e| Fail::bad(e.to_string()))?;
    let mut item = None;
    if status == "applied" {
        let title = current["title"].as_str().unwrap_or("");
        let item_id = current["itemId"].as_str().unwrap_or("");
        item = Some(store::set_provider_title(&tx, item_id, title).map_err(Fail::bad)?);
    }
    let rename = load_id(&tx, id)?;
    tx.commit().map_err(|e| Fail::bad(e.to_string()))?;
    Ok(Reported { rename, item })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;
    use serde_json::json;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {
                        "id": "c1",
                        "type": "chat",
                        "title": "Old title",
                        "provider": "chatgpt",
                        "url": "https://chatgpt.com/c/c1",
                        "updated": 5
                    },
                    {
                        "id": "k1",
                        "type": "chat",
                        "title": "Claude chat",
                        "provider": "claude",
                        "url": "https://claude.ai/chat/k1",
                        "updated": 5
                    }
                ]
            }),
            &[],
        )
        .unwrap();
        conn
    }

    fn ask(id: &str, url: &str, provider: &str, title: &str) -> Request {
        Request {
            item_id: id.into(),
            url: url.into(),
            provider: provider.into(),
            title: title.into(),
        }
    }

    #[test]
    fn a_rename_is_queued_claimed_and_applied_onto_the_index() {
        let conn = conn();
        let queued = queue(
            &conn,
            &[ask("c1", "https://chatgpt.com/c/c1", "chatgpt", "Demo one")],
        )
        .unwrap();
        assert_eq!(queued[0]["status"], "queued");
        assert_eq!(queued[0]["title"], "Demo one");
        let id = queued[0]["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("rn-"));

        let running = claim(&conn, &id).unwrap();
        assert_eq!(running["status"], "running");
        let again = claim(&conn, &id).unwrap_err();
        assert_eq!(again.status, 409);

        let reported = report(&conn, &id, "applied", "").unwrap();
        assert_eq!(reported.rename["status"], "applied");
        assert_eq!(reported.item.unwrap()["title"], "Demo one");
        let stored = store::load_value(&conn).unwrap();
        let item = stored["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c1")
            .unwrap();
        assert_eq!(item["title"], "Demo one");

        // The same result again is the same row, not a second write.
        let repeat = report(&conn, &id, "applied", "").unwrap();
        assert_eq!(repeat.rename["status"], "applied");
        let changed = report(&conn, &id, "failed", "too late").unwrap_err();
        assert_eq!(changed.status, 409);
    }

    #[test]
    fn a_bad_link_or_a_mismatch_queues_nothing() {
        let conn = conn();
        let err = queue(
            &conn,
            &[
                ask("c1", "https://chatgpt.com/c/c1", "chatgpt", "Ok"),
                ask("k1", "https://evil.example/x", "claude", "No"),
            ],
        )
        .unwrap_err();
        assert!(err.message.contains("will not queue"), "{}", err.message);
        assert!(list(&conn, None).unwrap().is_empty());

        let err = queue(
            &conn,
            &[ask(
                "c1",
                "https://chatgpt.com/c/other",
                "chatgpt",
                "Different",
            )],
        )
        .unwrap_err();
        assert!(err.message.contains("different link"), "{}", err.message);

        let err = queue(
            &conn,
            &[ask(
                "c1",
                "https://chatgpt.com/c/c1",
                "claude",
                "Wrong service",
            )],
        )
        .unwrap_err();
        assert!(err.message.contains("saved as"), "{}", err.message);
    }

    #[test]
    fn waiting_for_the_person_needs_a_reason_and_can_finish_later() {
        let conn = conn();
        let id = queue(
            &conn,
            &[ask(
                "k1",
                "https://claude.ai/chat/k1",
                "claude",
                "After login",
            )],
        )
        .unwrap()[0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let early = report(&conn, &id, "applied", "").unwrap_err();
        assert!(early.message.contains("Claim"), "{}", early.message);
        claim(&conn, &id).unwrap();
        let missing = report(&conn, &id, "waiting_for_user", "").unwrap_err();
        assert!(missing.message.contains("reason"), "{}", missing.message);
        let paused = report(&conn, &id, "waiting_for_user", "Login page is showing.").unwrap();
        assert_eq!(paused.rename["status"], "waiting_for_user");
        let done = report(&conn, &id, "skipped", "The person skipped it.").unwrap();
        assert_eq!(done.rename["status"], "skipped");
        // The open-rename index lets another rename start once this one is finished.
        queue(
            &conn,
            &[ask(
                "k1",
                "https://claude.ai/chat/k1",
                "claude",
                "A later name",
            )],
        )
        .unwrap();
        assert!(done.item.is_none());
        let stored = store::load_value(&conn).unwrap();
        assert_eq!(
            stored["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["id"] == "k1")
                .unwrap()["title"],
            "Claude chat"
        );
    }
}
