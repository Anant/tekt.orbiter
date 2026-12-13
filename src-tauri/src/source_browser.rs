//! Which browser indexed an item.
//!
//! The row lives in `source_browsers`, not on the item. The item table is owned
//! elsewhere, and a chat saved before this field existed has no row here. Reading
//! it is [`SourceRecord::Unknown`]. The user agent is not a substitute, and neither
//! is the browser Orbiter Link reports for itself (`browser` on the Link query,
//! stored on the paired row). A missing `sourceBrowser` stays unknown.

use crate::browsers;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS source_browsers (
    item_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    profile TEXT NOT NULL DEFAULT '',
    recorded_at INTEGER NOT NULL
);
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceRecord {
    Known { name: String, profile: String },
    Unknown,
}

#[derive(Debug)]
pub struct NoteError {
    pub status: u16,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    name: String,
    profile: String,
}

#[derive(Debug)]
pub struct Pending {
    rows: Vec<(String, String, String)>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Write each source onto the id the index kept.
    ///
    /// `placed` is `(incoming id, stored id)` for a chat this save kept, including a
    /// URL match whose incoming id was new. An incoming id that was not placed was
    /// rejected or stale, so it is dropped. A sweep id is not an incoming item: it
    /// stays only when that row is still in the workspace and was already saved or
    /// just persisted. A tombstone the store refused is in neither set.
    pub fn align(
        &mut self,
        placed: &[(String, String)],
        incoming_ids: &std::collections::HashSet<String>,
        workspace: &Value,
        before: &std::collections::HashSet<String>,
        persisted: &std::collections::HashSet<String>,
    ) {
        let mut live = std::collections::HashSet::new();
        if let Some(items) = workspace.get("items").and_then(Value::as_array) {
            for item in items {
                let Some(id) = item.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if persisted.contains(id) || before.contains(id) {
                    live.insert(id.to_string());
                }
            }
        }
        let placed_at: std::collections::HashMap<&str, &str> = placed
            .iter()
            .map(|(incoming, stored)| (incoming.as_str(), stored.as_str()))
            .collect();
        let mut chosen = std::collections::BTreeMap::new();
        for (id, name, profile) in &self.rows {
            let stored = placed_at.get(id.as_str()).copied().unwrap_or(id.as_str());
            let kept = if placed_at.contains_key(id.as_str()) {
                live.contains(stored)
            } else {
                !incoming_ids.contains(id) && live.contains(id)
            };
            if kept {
                chosen.insert(stored.to_string(), (name.clone(), profile.clone()));
            }
        }
        self.rows = chosen
            .into_iter()
            .map(|(id, (name, profile))| (id, name, profile))
            .collect();
    }
}

/// One indexed item. Pairing keys are not included: they are not chats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedSource {
    pub id: String,
    pub name: String,
    pub profile: String,
}

/// `sourceBrowser` on a pairing query. Absent is `Ok(None)`. A present field that
/// is not a browser name is a 400, naming the field.
pub fn pairing_source(query: &str) -> Result<Option<(String, String)>, NoteError> {
    let raw = query_value(query, "sourceBrowser");
    if raw.is_empty() {
        return Ok(None);
    }
    let value = if raw.starts_with('{') || raw.starts_with('[') || raw.starts_with('"') {
        serde_json::from_str::<Value>(&raw)
            .map_err(|_| field("The sourceBrowser field on pairing is not readable JSON."))?
    } else {
        Value::String(raw)
    };
    Ok(source_from_value(&value)?.map(|source| (source.name, source.profile)))
}

/// Checks an import body before any chat is written. An absent field is an empty
/// pending list. A present field with nowhere to put it is a 400.
pub fn prepare_import(body: &Value) -> Result<Pending, NoteError> {
    let batch = optional_source(body.get("sourceBrowser"))?;
    let items = item_refs(body);
    let mut rows = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for item in &items {
        let own = optional_source(item.get("sourceBrowser"))?;
        let id = strict_id(item.get("id"));
        match (&own, id) {
            (Some(_), None) => {
                return Err(field(
                    "The sourceBrowser field was sent on an item with no id Orbiter can store.",
                ));
            }
            (Some(source), Some(id)) => push_row(&mut rows, &mut seen, id, source),
            (None, Some(id)) => {
                if let Some(source) = &batch {
                    push_row(&mut rows, &mut seen, id, source);
                }
            }
            (None, None) => {}
        }
    }
    if let Some(source) = &batch {
        if let Some(ids) = body
            .get("sweep")
            .and_then(|sweep| sweep.get("ids"))
            .and_then(Value::as_array)
        {
            for id in ids {
                if let Some(id) = strict_id(Some(id)) {
                    push_row(&mut rows, &mut seen, id, source);
                }
            }
        }
    }
    let sent = field_present(body.get("sourceBrowser"))
        || items
            .iter()
            .any(|item| field_present(item.get("sourceBrowser")));
    if sent && rows.is_empty() {
        return Err(field(
            "The sourceBrowser field was sent, but no indexed item had an id Orbiter can store.",
        ));
    }
    Ok(Pending { rows })
}

pub fn store(db: &Connection, pending: &Pending) -> Result<(), NoteError> {
    if pending.rows.is_empty() {
        return Ok(());
    }
    ensure(db)?;
    db.execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| storage(format!("Could not record the source browser: {error}")))?;
    let wrote = (|| {
        for (id, name, profile) in &pending.rows {
            write_row(db, id, name, profile)?;
        }
        Ok(())
    })();
    match wrote {
        Ok(()) => db
            .execute_batch("COMMIT")
            .map_err(|error| storage(format!("Could not record the source browser: {error}"))),
        Err(error) => {
            let _ = db.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub fn remember(
    db: &Connection,
    item_id: &str,
    name: &str,
    profile: &str,
) -> Result<(), NoteError> {
    if item_id.is_empty() || item_id.chars().count() > 200 {
        return Err(field(
            "Orbiter could not record the source browser without an id.",
        ));
    }
    ensure(db)?;
    write_row(db, item_id, name, profile)
}

/// Item rows for the index. A pairing key is not a chat. A database from before
/// this table exists is an empty list, and reading it does not create the table.
/// A row with no name is left out: that is unknown, not a blank icon.
pub fn list_items(db: &Connection) -> Result<Vec<ListedSource>, String> {
    if !table_exists(db)? {
        return Ok(Vec::new());
    }
    let mut statement = db
        .prepare("SELECT item_id, name, profile FROM source_browsers ORDER BY item_id")
        .map_err(|error| format!("Could not read the source browsers: {error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| format!("Could not read the source browsers: {error}"))?;
    let mut listed = Vec::new();
    for row in rows {
        let (id, name, profile) =
            row.map_err(|error| format!("Could not read the source browsers: {error}"))?;
        if strict_id_str(&id).is_none() || name.trim().is_empty() {
            continue;
        }
        listed.push(ListedSource { id, name, profile });
    }
    Ok(listed)
}

/// A chat with no row is unknown. Pairing keys are not item ids, so they do not
/// answer an item read. A database from before this table exists is unknown too,
/// and reading it does not create the table.
pub fn read_item(db: &Connection, item_id: &str) -> Result<SourceRecord, String> {
    if strict_id_str(item_id).is_none() {
        return Ok(SourceRecord::Unknown);
    }
    if !table_exists(db)? {
        return Ok(SourceRecord::Unknown);
    }
    let found = db
        .query_row(
            "SELECT name, profile FROM source_browsers WHERE item_id = ?1",
            [item_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|error| format!("Could not read the source browser for {item_id}: {error}"))?;
    Ok(match found {
        Some((name, profile)) => SourceRecord::Known { name, profile },
        None => SourceRecord::Unknown,
    })
}

fn push_row(
    rows: &mut Vec<(String, String, String)>,
    seen: &mut std::collections::BTreeSet<String>,
    id: String,
    source: &Source,
) {
    if seen.insert(id.clone()) {
        rows.push((id, source.name.clone(), source.profile.clone()));
    }
}

fn item_refs(body: &Value) -> Vec<&Value> {
    if let Some(items) = body.get("items").and_then(Value::as_array) {
        return items.iter().collect();
    }
    if body.get("sweep").is_some() {
        return Vec::new();
    }
    if body.get("id").is_some() {
        return vec![body];
    }
    Vec::new()
}

fn optional_source(value: Option<&Value>) -> Result<Option<Source>, NoteError> {
    match value {
        None => Ok(None),
        Some(value) => source_from_value(value),
    }
}

fn source_from_value(value: &Value) -> Result<Option<Source>, NoteError> {
    if value.is_null() {
        return Ok(None);
    }
    match value {
        Value::String(name) => parse_parts(name, ""),
        Value::Object(map) => {
            let name = map
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.trim().is_empty())
                .or_else(|| map.get("browser").and_then(Value::as_str))
                .unwrap_or("");
            if name.trim().is_empty() {
                return Err(field("The sourceBrowser field needs a browser name."));
            }
            let profile = match map.get("profile") {
                None | Some(Value::Null) => "",
                Some(Value::String(profile)) => profile.as_str(),
                Some(_) => return Err(field("The sourceBrowser profile must be text.")),
            };
            parse_parts(name, profile)
        }
        _ => Err(field(
            "The sourceBrowser field must be a browser name or { name, profile }.",
        )),
    }
}

fn parse_parts(name: &str, profile: &str) -> Result<Option<Source>, NoteError> {
    let name = browsers::canonical_name(name)
        .map_err(|message| field(format!("The sourceBrowser field was refused: {message}")))?;
    let profile = profile.trim();
    if !profile.is_empty() {
        browsers::check_profile(profile)
            .map_err(|message| field(format!("The sourceBrowser field was refused: {message}")))?;
    }
    Ok(Some(Source {
        name,
        profile: profile.to_string(),
    }))
}

fn field_present(value: Option<&Value>) -> bool {
    value.is_some_and(|value| !value.is_null())
}

fn strict_id(value: Option<&Value>) -> Option<String> {
    strict_id_str(value.and_then(Value::as_str).unwrap_or(""))
}

/// The same shape the companion stores. A source row cannot point at a key the index would refuse.
fn strict_id_str(id: &str) -> Option<String> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        Some(id.to_string())
    } else {
        None
    }
}

fn query_value(query: &str, name: &str) -> String {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

fn ensure(db: &Connection) -> Result<(), NoteError> {
    db.execute_batch(SCHEMA).map_err(|error| {
        storage(format!(
            "Could not prepare the source browser table: {error}"
        ))
    })
}

fn table_exists(db: &Connection) -> Result<bool, String> {
    let count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'source_browsers'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| format!("Could not read the source browser table: {error}"))?;
    Ok(count > 0)
}

fn write_row(db: &Connection, item_id: &str, name: &str, profile: &str) -> Result<(), NoteError> {
    db.execute(
        "INSERT INTO source_browsers (item_id, name, profile, recorded_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(item_id) DO UPDATE SET name = excluded.name, profile = excluded.profile, recorded_at = excluded.recorded_at",
        rusqlite::params![item_id, name, profile, now_ms()],
    )
    .map(|_| ())
    .map_err(|error| storage(format!("Could not record the source browser for {item_id}: {error}")))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn field(message: impl Into<String>) -> NoteError {
    NoteError {
        status: 400,
        message: message.into(),
    }
}

fn storage(message: impl Into<String>) -> NoteError {
    NoteError {
        status: 500,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn memory() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    #[test]
    fn an_older_database_without_the_table_reads_as_unknown() {
        let db = memory();
        db.execute_batch(
            "CREATE TABLE items (id TEXT PRIMARY KEY);
             INSERT INTO items (id) VALUES ('chatgpt-1');",
        )
        .unwrap();
        assert_eq!(read_item(&db, "chatgpt-1").unwrap(), SourceRecord::Unknown);
        let tables: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'source_browsers'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
    }

    #[test]
    fn an_import_without_a_source_browser_reads_as_unknown() {
        let db = memory();
        let pending = prepare_import(&json!({"items": [{"id": "chatgpt-1"}]})).unwrap();
        assert!(pending.rows.is_empty());
        store(&db, &pending).unwrap();
        assert_eq!(read_item(&db, "chatgpt-1").unwrap(), SourceRecord::Unknown);
        assert!(list_items(&db).unwrap().is_empty());
    }

    #[test]
    fn a_repeat_save_is_written_on_the_stored_id_and_a_rejected_id_is_dropped() {
        let body = json!({
            "sourceBrowser": {"name": "Firefox"},
            "items": [
                {"id": "11111111-2222-3333-4444-555555555555"},
                {"id": "rejected-id"}
            ],
            "sweep": {"ids": ["chatgpt-9", "gone-id"]}
        });
        let mut pending = prepare_import(&body).unwrap();
        let workspace = json!({
            "items": [
                {"id": "chatgpt-1", "type": "chat", "url": "https://chatgpt.com/c/abc"},
                {"id": "chatgpt-9", "type": "chat", "url": "https://chatgpt.com/c/keep"}
            ]
        });
        let mut before = std::collections::HashSet::new();
        before.insert("chatgpt-1".to_string());
        before.insert("chatgpt-9".to_string());
        let mut incoming = std::collections::HashSet::new();
        incoming.insert("11111111-2222-3333-4444-555555555555".to_string());
        incoming.insert("rejected-id".to_string());
        let persisted = std::collections::HashSet::new();
        let placed = vec![(
            "11111111-2222-3333-4444-555555555555".to_string(),
            "chatgpt-1".to_string(),
        )];
        pending.align(&placed, &incoming, &workspace, &before, &persisted);
        assert_eq!(
            pending.rows,
            vec![
                ("chatgpt-1".into(), "Firefox".into(), "".into()),
                ("chatgpt-9".into(), "Firefox".into(), "".into()),
            ]
        );
    }

    #[test]
    fn the_window_list_is_item_rows_and_not_a_pairing_key() {
        let db = memory();
        assert!(list_items(&db).unwrap().is_empty());
        let tables: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'source_browsers'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let pending = prepare_import(&json!({
            "sourceBrowser": {"name": "Firefox", "profile": "default-release"},
            "items": [{"id": "chatgpt-1"}]
        }))
        .unwrap();
        store(&db, &pending).unwrap();
        remember(&db, "paired:browser:firefox", "Firefox", "").unwrap();
        assert_eq!(
            list_items(&db).unwrap(),
            vec![ListedSource {
                id: "chatgpt-1".into(),
                name: "Firefox".into(),
                profile: "default-release".into(),
            }]
        );
    }

    #[test]
    fn a_source_browser_is_stored_with_its_profile_and_can_be_replaced() {
        let db = memory();
        let body = json!({
            "sourceBrowser": {"name": "firefox", "profile": "default-release"},
            "items": [
                {"id": "chatgpt-1"},
                {"id": "claude-chat-2", "sourceBrowser": {"browser": "Google Chrome", "profile": "Profile 1"}}
            ]
        });
        let pending = prepare_import(&body).unwrap();
        store(&db, &pending).unwrap();
        assert_eq!(
            read_item(&db, "chatgpt-1").unwrap(),
            SourceRecord::Known {
                name: "Firefox".into(),
                profile: "default-release".into(),
            }
        );
        assert_eq!(
            read_item(&db, "claude-chat-2").unwrap(),
            SourceRecord::Known {
                name: "Chrome".into(),
                profile: "Profile 1".into(),
            }
        );

        let again = prepare_import(&json!({
            "items": [{"id": "chatgpt-1", "sourceBrowser": "Edge"}]
        }))
        .unwrap();
        store(&db, &again).unwrap();
        assert_eq!(
            read_item(&db, "chatgpt-1").unwrap(),
            SourceRecord::Known {
                name: "Edge".into(),
                profile: "".into(),
            }
        );
    }

    #[test]
    fn a_sweep_stamps_the_ids_it_lists_and_skips_one_that_cannot_be_stored() {
        let db = memory();
        let pending = prepare_import(&json!({
            "sourceBrowser": {"name": "Firefox Web Browser"},
            "sweep": {"ids": ["chatgpt-9", "not an id!"]}
        }))
        .unwrap();
        store(&db, &pending).unwrap();
        assert_eq!(
            read_item(&db, "chatgpt-9").unwrap(),
            SourceRecord::Known {
                name: "Firefox".into(),
                profile: "".into(),
            }
        );
        assert_eq!(read_item(&db, "not an id!").unwrap(), SourceRecord::Unknown);
    }

    #[test]
    fn a_broken_source_browser_field_names_itself() {
        let missing = prepare_import(&json!({
            "sourceBrowser": {"profile": "default-release"},
            "items": [{"id": "chatgpt-1"}]
        }))
        .unwrap_err();
        assert_eq!(missing.status, 400);
        assert!(missing.message.contains("sourceBrowser"));

        let hostile = prepare_import(&json!({
            "sourceBrowser": {"name": "Firefox", "profile": "a;rm"},
            "items": [{"id": "chatgpt-1"}]
        }))
        .unwrap_err();
        assert!(hostile.message.contains("sourceBrowser"));

        let nowhere = prepare_import(&json!({"sourceBrowser": "Firefox"})).unwrap_err();
        assert!(nowhere.message.contains("no indexed item"));
    }

    #[test]
    fn pairing_stores_the_browser_and_does_not_mark_an_item() {
        let db = memory();
        let query = "sourceBrowser=%7B%22name%22%3A%22Firefox%22%2C%22profile%22%3A%22default-release%22%7D";
        let (name, profile) = pairing_source(query).unwrap().unwrap();
        assert_eq!(name, "Firefox");
        assert_eq!(profile, "default-release");
        remember(&db, "paired:browser:firefox", &name, &profile).unwrap();
        assert_eq!(read_item(&db, "chatgpt-1").unwrap(), SourceRecord::Unknown);
        assert_eq!(
            read_item(&db, "paired:browser:firefox").unwrap(),
            SourceRecord::Unknown
        );
        let stored: (String, String) = db
            .query_row(
                "SELECT name, profile FROM source_browsers WHERE item_id = 'paired:browser:firefox'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(stored, ("Firefox".into(), "default-release".into()));
        assert!(pairing_source("").unwrap().is_none());
        assert!(pairing_source("sourceBrowser=").unwrap().is_none());
        assert_eq!(
            pairing_source("sourceBrowser=%7B%7D").unwrap_err().status,
            400
        );
    }
}
