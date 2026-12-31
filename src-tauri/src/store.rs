//! Per-item workspace storage.
//!
//! The window and the companion service both write here. A row remembers when it changed, and a
//! tombstone remembers a deletion, so one writer can no longer replace the whole workspace and
//! drop what the other just saved. The JSON document the rest of the app speaks is assembled from
//! the rows; it is not what is stored.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS items (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL,
    title TEXT NOT NULL,
    provider TEXT NOT NULL,
    url TEXT NOT NULL,
    folder TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL DEFAULT 0,
    project_id TEXT NOT NULL DEFAULT '',
    title_edited_by_user INTEGER NOT NULL DEFAULT 0,
    missing_since INTEGER,
    origin TEXT NOT NULL DEFAULT '',
    account_id TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS tombstones (
    id TEXT PRIMARY KEY,
    deleted_at INTEGER NOT NULL,
    reason TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS items_provider ON items(provider);
CREATE INDEX IF NOT EXISTS items_type ON items(type);
CREATE INDEX IF NOT EXISTS items_project ON items(project_id);
CREATE INDEX IF NOT EXISTS items_updated ON items(updated);
";

fn ensure_account_column(conn: &Connection) -> Result<(), String> {
    let has_account = {
        let mut statement = conn
            .prepare("PRAGMA table_info(items)")
            .map_err(|e| e.to_string())?;
        let names: Vec<String> = statement
            .query_map([], |row| row.get(1))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        names.iter().any(|name| name == "account_id")
    };
    if !has_account {
        conn.execute(
            "ALTER TABLE items ADD COLUMN account_id TEXT NOT NULL DEFAULT ''",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    conn.execute_batch("CREATE INDEX IF NOT EXISTS items_account ON items(provider, account_id);")
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// An account key Orbiter will store. Emails are refused.
pub fn account_key(value: &Value) -> String {
    value
        .as_str()
        .map(str::trim)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && !id.contains('@')
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .unwrap_or("")
        .to_string()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn database_file(conn: &Connection) -> Result<PathBuf, String> {
    let path: String = conn
        .query_row(
            "SELECT file FROM pragma_database_list WHERE name = 'main'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if path.is_empty() {
        return Err("Orbiter's database has no file, so a backup cannot be written.".into());
    }
    Ok(PathBuf::from(path))
}

// Match only the old scanner's id and direct URL together. Real projects use g-p-*.
const RETIRED_GPTS: &str = "SELECT id FROM items
    WHERE id GLOB 'chatgpt-g-?*' AND id NOT GLOB 'chatgpt-g-p-*'
      AND provider = 'chatgpt' AND type = 'project'
      AND url = 'https://chatgpt.com/g/' || substr(id, 9)";

fn retire_gpts(conn: &Connection) -> Result<(), String> {
    let mut query = conn.prepare(RETIRED_GPTS).map_err(|e| e.to_string())?;
    let ids = query
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if ids.is_empty() {
        return Ok(());
    }
    // Keep personal annotations recoverable locally, outside the index and without dead URLs.
    ensure_tags(conn)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS retired_gpt_annotations (
            item_id TEXT, account_id TEXT, title TEXT, folder TEXT, note TEXT, pinned INTEGER,
            tags TEXT, retired_at INTEGER
        )",
    )
    .map_err(|e| e.to_string())?;
    let at = now_ms();
    for id in ids {
        conn.execute(
            "INSERT INTO retired_gpt_annotations
             SELECT id, account_id, title, folder, note, pinned,
                    (SELECT json_group_array(tag) FROM item_tags WHERE item_id = ?1 AND tag != 'bot'), ?2
             FROM items WHERE id = ?1 AND (note != '' OR folder != '' OR pinned OR title_edited_by_user
                 OR EXISTS (SELECT 1 FROM item_tags WHERE item_id = ?1 AND tag != 'bot'))",
            params![id, at],
        ).map_err(|e| e.to_string())?;
        bury(conn, &id, "retired", at)?;
    }
    Ok(())
}

/// Creates the row tables and, once, copies the old JSON document into them.
/// The backup file is written before any row is inserted. A second call does nothing.
pub fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    ensure_account_column(conn)?;
    let version: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'storage'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if version.as_deref() == Some("2")
        && !conn
            .prepare_cached(RETIRED_GPTS)
            .and_then(|mut query| query.exists([]))
            .map_err(|e| e.to_string())?
    {
        return crate::index::ensure_fts_schema(conn);
    }
    // Take the write lock before reading the old document. Otherwise the desktop and the stdio
    // process can both copy it, and the slower one writes the old titles back over the first.
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| e.to_string())?;
    let locked = (|| {
        let version: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'storage'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if version.as_deref() == Some("2") {
            crate::index::ensure_fts_schema(conn)?;
            return retire_gpts(conn);
        }
        let blob: Option<String> = conn
            .query_row("SELECT json FROM workspace WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?
            .filter(|raw: &String| !raw.is_empty());
        let document = match &blob {
            Some(raw) => serde_json::from_str::<Value>(raw).map_err(|e| {
                format!("The saved workspace is not readable, so it was not migrated: {e}")
            })?,
            None => Value::Object(Map::new()),
        };
        if let Some(raw) = &blob {
            let path = database_file(conn)?;
            let backup = path.with_file_name(format!("workspace-backup-{}.json", now_ms()));
            fs::write(&backup, raw)
                .map_err(|e| format!("Could not write the workspace backup: {e}"))?;
        }
        if let Some(items) = document.get("items").and_then(Value::as_array) {
            for item in items {
                let id = item["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or_else(|| {
                        "A saved entry has no id, so the workspace was not migrated.".to_string()
                    })?;
                insert_item(conn, item, id, "migrated")?;
            }
        }
        if let Some(settings) = document.get("settings").and_then(Value::as_object) {
            for (key, value) in settings {
                conn.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value.to_string()],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('storage', '2')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        )
        .map_err(|e| e.to_string())?;
        crate::index::ensure_fts_schema(conn)?;
        retire_gpts(conn)
    })();
    if let Err(error) = locked {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(error);
    }
    if let Err(error) = conn.execute_batch("COMMIT") {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(error.to_string());
    }
    crate::index::ensure_fts_schema(conn)
}

fn insert_item(conn: &Connection, item: &Value, id: &str, origin: &str) -> Result<(), String> {
    let existed: bool = conn
        .query_row("SELECT 1 FROM items WHERE id = ?1", [id], |_| Ok(0))
        .optional()
        .map_err(|e| e.to_string())?
        .is_some();
    conn.execute(
        "INSERT INTO items (
            id, type, title, provider, url, folder, note, pinned, updated, project_id,
            title_edited_by_user, missing_since, origin, account_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(id) DO UPDATE SET
            type = excluded.type,
            title = excluded.title,
            provider = excluded.provider,
            url = excluded.url,
            folder = excluded.folder,
            note = excluded.note,
            pinned = excluded.pinned,
            updated = excluded.updated,
            project_id = excluded.project_id,
            title_edited_by_user = excluded.title_edited_by_user,
            missing_since = excluded.missing_since,
            account_id = CASE
                WHEN excluded.account_id != '' THEN excluded.account_id
                ELSE items.account_id
            END",
        params![
            id,
            item["type"].as_str().unwrap_or("chat"),
            item["title"].as_str().unwrap_or(""),
            item["provider"].as_str().unwrap_or(""),
            item["url"].as_str().unwrap_or(""),
            item["folder"].as_str().unwrap_or(""),
            item["note"].as_str().unwrap_or(""),
            item["pinned"].as_bool().unwrap_or(false),
            item["updated"].as_i64().unwrap_or(0),
            item["projectId"].as_str().unwrap_or(""),
            item["titleEditedByUser"].as_bool().unwrap_or(false),
            item["missingSince"].as_i64(),
            origin,
            account_key(&item["accountId"]),
        ],
    )
    .map_err(|e| e.to_string())?;
    // A backup of a new row carries its tags. An ordinary save of a row that already exists
    // does not: the window's copy can still list a tag that item_tag has since removed.
    if existed {
        return crate::index::sync_item(conn, id);
    }
    sync_tags(conn, id, item)?;
    crate::index::sync_item(conn, id)
}

const TAGS: &str = "
CREATE TABLE IF NOT EXISTS item_tags (
    item_id TEXT NOT NULL,
    tag TEXT NOT NULL,
    PRIMARY KEY (item_id, tag)
);
";

fn ensure_tags(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(TAGS).map_err(|e| e.to_string())
}

fn sync_tags(conn: &Connection, id: &str, item: &Value) -> Result<(), String> {
    let Some(tags) = item.get("tags").and_then(Value::as_array) else {
        return Ok(());
    };
    ensure_tags(conn)?;
    for tag in tags {
        let Some(raw) = tag.as_str() else {
            return Err(format!(
                "A tag on '{id}' is not text, so the save was not written."
            ));
        };
        let tag = raw.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > 40 || tag.chars().any(|c| c.is_control()) {
            return Err(format!("The tag '{tag}' on '{id}' cannot be saved."));
        }
        conn.execute(
            "INSERT INTO item_tags (item_id, tag) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![id, tag],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn attach_tags(conn: &Connection, items: &mut [Value]) -> Result<(), String> {
    ensure_tags(conn)?;
    let mut statement = conn
        .prepare("SELECT item_id, tag FROM item_tags ORDER BY tag")
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut tags: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for row in rows {
        let (id, tag) = row.map_err(|e| e.to_string())?;
        tags.entry(id).or_default().push(tag);
    }
    for item in items.iter_mut() {
        let id = item["id"].as_str().unwrap_or_default();
        let mine = tags.get(id).cloned().unwrap_or_default();
        item["tags"] = Value::from(mine);
    }
    Ok(())
}

fn tombstone_at(conn: &Connection, id: &str) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT deleted_at FROM tombstones WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn bury(conn: &Connection, id: &str, reason: &str, at: i64) -> Result<(), String> {
    conn.execute(
        "INSERT INTO tombstones (id, deleted_at, reason) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET deleted_at = excluded.deleted_at, reason = excluded.reason",
        params![id, at, reason],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM items WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    // A chat filed under a project that has just gone would otherwise point at nothing.
    // The chat's own revision stays. Moving it would either go backwards or leave the window
    // unable to save a later pin. `project_is_live` refuses the dead link on the next write.
    ensure_tags(conn)?;
    conn.execute("DELETE FROM item_tags WHERE item_id = ?1", [id])
        .map_err(|e| e.to_string())?;
    crate::index::drop_item(conn, id)?;
    crate::message_text::forget_chat(conn, id)?;
    conn.execute(
        "UPDATE items SET project_id = '' WHERE project_id = ?1",
        [id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn row_updated(conn: &Connection, id: &str) -> Result<Option<i64>, String> {
    conn.query_row("SELECT updated FROM items WHERE id = ?1", [id], |row| {
        row.get(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}

/// The window's picture of one item. A newer row, or a newer tombstone, is left alone.
fn write_window_item(conn: &Connection, item: &Value) -> Result<(), String> {
    let Some(id) = item["id"].as_str().filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let updated = item["updated"].as_i64().unwrap_or(0);
    if tombstone_at(conn, id)?.is_some_and(|deleted| deleted > updated) {
        return Ok(());
    }
    if row_updated(conn, id)?.is_some_and(|stored| stored > updated) {
        return Ok(());
    }
    conn.execute("DELETE FROM tombstones WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    let origin = item["origin"]
        .as_str()
        .filter(|origin| !origin.is_empty())
        .unwrap_or("window");
    // Opening a chat stamps `updated` without the window having seen a rename that landed
    // since it loaded. The provider title stays unless this row is one the person edited.
    let mut item = item.clone();
    if let Some((stored_title, edited, stored_project, stored_updated)) = stored_row(conn, id)? {
        let window_edited = item["titleEditedByUser"].as_bool().unwrap_or(false);
        if !edited && !window_edited {
            item["title"] = Value::String(stored_title);
        }
        // A pin does not move `updated`. The same revision is not proof the window has seen a
        // link the service cleared, so that link stays cleared until a newer edit sets it.
        if updated <= stored_updated {
            item["projectId"] = Value::String(stored_project);
        }
    }
    // The window does not edit the account key. A save that omitted it must not wipe one
    // the import already wrote, or the next sweep cannot tell two accounts apart.
    if account_key(&item["accountId"]).is_empty() {
        if let Some(stored) = stored_account(conn, id)? {
            if !stored.is_empty() {
                item["accountId"] = Value::String(stored);
            }
        }
    }
    let project = item["projectId"].as_str().unwrap_or("").to_string();
    if !project.is_empty() && !project_is_live(conn, &project)? {
        item["projectId"] = Value::String(String::new());
    }
    insert_item(conn, &item, id, origin)
}

fn stored_account(conn: &Connection, id: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT account_id FROM items WHERE id = ?1", [id], |row| {
        row.get(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}

fn stored_row(conn: &Connection, id: &str) -> Result<Option<(String, bool, String, i64)>, String> {
    conn.query_row(
        "SELECT title, title_edited_by_user, project_id, updated FROM items WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn project_is_live(conn: &Connection, id: &str) -> Result<bool, String> {
    if tombstone_at(conn, id)?.is_some() {
        return Ok(false);
    }
    let kind: Option<String> = conn
        .query_row("SELECT type FROM items WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(kind.as_deref() == Some("project"))
}

/// What an import is allowed to change on a row that already exists: the provider's title, a
/// project link the row does not have yet, and a newer activity time. A pin, a note and a folder
/// belong to the person.
fn write_import_item(conn: &Connection, item: &Value) -> Result<bool, String> {
    let Some(id) = item["id"].as_str().filter(|id| !id.is_empty()) else {
        return Ok(false);
    };
    let sent = item["updated"].as_i64().filter(|value| *value > 0);
    let updated = sent.unwrap_or_else(now_ms);
    if tombstone_at(conn, id)?.is_some_and(|deleted| deleted > updated) {
        return Ok(false);
    }
    let existing = conn
        .query_row(
            "SELECT title, project_id, updated, pinned, title_edited_by_user, account_id FROM items WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((stored_title, stored_project, stored_updated, _pinned, edited, stored_account)) =
        existing
    else {
        conn.execute("DELETE FROM tombstones WHERE id = ?1", [id])
            .map_err(|e| e.to_string())?;
        insert_item(conn, item, id, "import")?;
        return Ok(true);
    };
    let incoming_account = account_key(&item["accountId"]);
    let account_id = if stored_account.is_empty() && !incoming_account.is_empty() {
        incoming_account
    } else {
        stored_account.clone()
    };
    // The row was written more recently than this import. Leave the title, but still fill an
    // empty account key: without it a later sweep cannot tell this row from another account.
    if stored_updated > updated {
        if account_id == stored_account {
            return Ok(false);
        }
        conn.execute(
            "UPDATE items SET account_id = ?1 WHERE id = ?2",
            params![account_id, id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(true);
    }
    let incoming_title = item["title"].as_str().unwrap_or(&stored_title);
    let incoming_project = item["projectId"].as_str().unwrap_or("");
    let title = if edited {
        stored_title.clone()
    } else {
        incoming_title.to_string()
    };
    let project_id = if stored_project.is_empty() && !incoming_project.is_empty() {
        incoming_project.to_string()
    } else {
        stored_project.clone()
    };
    let retitled = title != stored_title;
    // An entry that names no time has not said it is newer, so on its own it moves nothing.
    let newer = sent.is_some_and(|sent| sent > stored_updated);
    if !retitled && !newer && project_id == stored_project && account_id == stored_account {
        return Ok(false);
    }
    conn.execute(
        "UPDATE items SET title = ?1, project_id = ?2, updated = ?3, account_id = ?4 WHERE id = ?5",
        params![title, project_id, updated, account_id, id],
    )
    .map_err(|e| e.to_string())?;
    // Search does not index the time, the project or the account.
    if retitled {
        crate::index::sync_item(conn, id)?;
    }
    Ok(true)
}

fn write_settings(conn: &Connection, settings: &Value) -> Result<(), String> {
    let Some(settings) = settings.as_object() else {
        return Ok(());
    };
    for (key, value) in settings {
        if key == "storage" {
            continue;
        }
        // Voice and model rows are written by their own commands. A workspace snapshot
        // that has not seen a consent or a key confirmation must not put the old copy back.
        if key == crate::voice_settings::VOICE_SETTINGS_KEY
            || key == crate::voice_settings::MODEL_SETTINGS_KEY
        {
            continue;
        }
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Saves the window's workspace. Rows it does not mention are kept. `removed` are buried.
pub fn save_window(conn: &Connection, document: &Value, removed: &[String]) -> Result<(), String> {
    migrate(conn)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for id in removed {
        bury(&tx, id, "user", now_ms())?;
    }
    if let Some(items) = document.get("items").and_then(Value::as_array) {
        // Projects first. A chat earlier in the same save can name a project that has not
        // been inserted yet; checking the database alone would drop that link.
        let mut items = items.clone();
        items.sort_by_key(|item| if item["type"] == "project" { 0 } else { 1 });
        for item in &items {
            write_window_item(&tx, item)?;
        }
    }
    if let Some(settings) = document.get("settings") {
        write_settings(&tx, settings)?;
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Applies an import. Only the entries the merge changed are written, so a row this import did
/// not see is left as the window saved it. `removed` are the ids a sweep dropped.
pub fn save_import(
    conn: &Connection,
    changed: &[Value],
    removed: &[String],
) -> Result<Vec<Value>, String> {
    migrate(conn)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut wrote = Vec::new();
    for item in changed {
        if write_import_item(&tx, item)? {
            wrote.push(item.clone());
        }
    }
    for id in removed {
        bury(&tx, id, "upstream", now_ms())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(wrote)
}

fn item_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let missing: Option<i64> = row.get(11)?;
    let mut item = serde_json::json!({
        "id": row.get::<_, String>(0)?,
        "type": row.get::<_, String>(1)?,
        "title": row.get::<_, String>(2)?,
        "provider": row.get::<_, String>(3)?,
        "url": row.get::<_, String>(4)?,
        "folder": row.get::<_, String>(5)?,
        "note": row.get::<_, String>(6)?,
        "pinned": row.get::<_, bool>(7)?,
        "updated": row.get::<_, i64>(8)?,
        "projectId": row.get::<_, String>(9)?,
        "titleEditedByUser": row.get::<_, bool>(10)?,
        "origin": row.get::<_, String>(12)?,
        "accountId": row.get::<_, String>(13).unwrap_or_default(),
    });
    if let Some(missing) = missing {
        item["missingSince"] = Value::from(missing);
    }
    Ok(item)
}

fn read_settings(conn: &Connection) -> Result<Map<String, Value>, String> {
    let mut settings_statement = conn
        .prepare("SELECT key, value FROM settings WHERE key != 'storage'")
        .map_err(|e| e.to_string())?;
    let mut settings = Map::new();
    let rows = settings_statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (key, raw) = row.map_err(|e| e.to_string())?;
        let value = serde_json::from_str(&raw).unwrap_or(Value::String(raw));
        settings.insert(key, value);
    }
    Ok(settings)
}

/// Settings only. The apps route used to load every chat to answer which launchers are on.
pub fn load_settings(conn: &Connection) -> Result<Value, String> {
    migrate(conn)?;
    Ok(Value::Object(read_settings(conn)?))
}

pub fn load_value(conn: &Connection) -> Result<Value, String> {
    migrate(conn)?;
    let mut statement = conn
        .prepare(
            "SELECT id, type, title, provider, url, folder, note, pinned, updated, project_id,
                    title_edited_by_user, missing_since, origin, account_id
             FROM items ORDER BY updated DESC, id",
        )
        .map_err(|e| e.to_string())?;
    let mut items = statement
        .query_map([], item_json)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    attach_tags(conn, &mut items)?;
    let settings = read_settings(conn)?;
    Ok(serde_json::json!({ "items": items, "settings": settings }))
}

pub fn load_json(conn: &Connection) -> Result<String, String> {
    Ok(load_value(conn)?.to_string())
}

#[derive(Serialize)]
pub struct IndexStatus {
    pub chats: i64,
    pub projects: i64,
    /// When Orbiter Link last posted a list. Absent until that has happened.
    pub last_import: Option<i64>,
}

/// Counts what is indexed, and when a browser import last landed.
pub fn index_status(conn: &Connection) -> Result<IndexStatus, String> {
    migrate(conn)?;
    let (chats, projects): (i64, i64) = conn
        .query_row(
            "SELECT
               COALESCE(SUM(CASE WHEN type = 'chat' THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN type = 'project' THEN 1 ELSE 0 END), 0)
             FROM items",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    Ok(IndexStatus {
        chats,
        projects,
        last_import: setting_i64(conn, "last_import")?,
    })
}

/// A sweep is a finished provider list. Saving one chat uses the same route and is not one.
pub fn records_last_import(has_sweep: bool) -> bool {
    has_sweep
}

/// Records that a browser import was accepted. A window save does not write this key.
pub fn note_import(conn: &Connection, at: i64) -> Result<(), String> {
    migrate(conn)?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('last_import', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [at.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn setting_i64(conn: &Connection, key: &str) -> Result<Option<i64>, String> {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    let number = serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|value| value.as_i64())
        .or_else(|| raw.parse().ok());
    Ok(number.filter(|value| *value > 0))
}

/// The title on the provider changed because a queued rename was applied in the browser.
///
/// `updated` moves to now, and `title_edited_by_user` is cleared, so an older picture from the
/// window does not put the previous title back, while a later read of the provider still can.
/// A newer tombstone wins: a deleted chat is not resurrected by a late result.
pub fn set_provider_title(conn: &Connection, id: &str, title: &str) -> Result<Value, String> {
    migrate(conn)?;
    let stored = row_updated(conn, id)?.unwrap_or(0);
    // A clock behind the stored row must not move the revision backward, or the window's
    // older snapshot of the previous title would pass the freshness check.
    let updated = now_ms().max(stored.saturating_add(1));
    if tombstone_at(conn, id)?.is_some_and(|deleted| deleted >= updated) {
        return Err(format!(
            "'{id}' was deleted, so Orbiter did not change its title."
        ));
    }
    let changed = conn
        .execute(
            "UPDATE items SET title = ?1, updated = ?2, title_edited_by_user = 0 WHERE id = ?3",
            params![title, updated, id],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err(format!(
            "No saved chat has id '{id}', so Orbiter did not change a title."
        ));
    }
    crate::index::sync_item(conn, id)?;
    conn.query_row(
        "SELECT id, type, title, provider, url, folder, note, pinned, updated, project_id,
                title_edited_by_user, missing_since, origin, account_id
         FROM items WHERE id = ?1",
        [id],
        item_json,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join("orbit.sqlite")).unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        (dir, conn)
    }

    fn entry(id: &str, kind: &str, project: &str, updated: i64) -> Value {
        json!({
            "id": id,
            "type": kind,
            "title": format!("Title {id}"),
            "provider": "claude",
            "url": if kind == "project" {
                format!("https://claude.ai/project/{id}")
            } else {
                format!("https://claude.ai/chat/{id}")
            },
            "folder": "",
            "note": "",
            "pinned": false,
            "updated": updated,
            "projectId": project,
        })
    }

    #[test]
    fn a_json_workspace_migrates_once_with_a_backup_and_keeps_project_links() {
        let (dir, conn) = db();
        let mut items = Vec::new();
        for index in 0..28 {
            items.push(entry(
                &format!("claude-project-{index}"),
                "project",
                "",
                index,
            ));
        }
        for index in 0..1053 {
            items.push(entry(
                &format!("claude-{index}"),
                "chat",
                "claude-project-0",
                1000 + index,
            ));
        }
        assert_eq!(items.len(), 1081);
        let document = json!({ "items": items, "settings": { "grok": true, "robot": false } });
        conn.execute(
            "INSERT INTO workspace (id, json) VALUES (1, ?1)",
            [document.to_string()],
        )
        .unwrap();
        migrate(&conn).unwrap();
        let backups: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("workspace-backup-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        let backed = fs::read_to_string(backups[0].path()).unwrap();
        assert!(backed.contains("claude-project-0"));
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"].as_array().unwrap().len(), 1081);
        let chat = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "claude-1")
            .unwrap();
        assert_eq!(chat["projectId"], "claude-project-0");
        assert_eq!(loaded["settings"]["grok"], true);
        assert_eq!(loaded["settings"]["robot"], false);
        migrate(&conn).unwrap();
        let again = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("workspace-backup-")
            })
            .count();
        assert_eq!(again, 1);
    }

    #[test]
    fn index_status_counts_rows_and_a_window_save_keeps_the_import_stamp() {
        let (_dir, conn) = db();
        save_import(
            &conn,
            &[entry("a", "chat", "", 10), entry("b", "project", "", 10)],
            &[],
        )
        .unwrap();
        let before = index_status(&conn).unwrap();
        assert_eq!(before.chats, 1);
        assert_eq!(before.projects, 1);
        assert_eq!(before.last_import, None);
        note_import(&conn, 50).unwrap();
        assert_eq!(index_status(&conn).unwrap().last_import, Some(50));
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 12)], "settings": { "grok": true } }),
            &[],
        )
        .unwrap();
        let after = index_status(&conn).unwrap();
        assert_eq!(after.last_import, Some(50));
        assert_eq!(after.chats, 1);
        assert_eq!(after.projects, 1);
        assert!(!records_last_import(false));
        assert!(records_last_import(true));
    }

    #[test]
    fn loading_retires_only_legacy_gpts_and_detaches_their_chats() {
        let (_dir, conn) = db();
        let mut bot = entry("chatgpt-g-abc", "project", "", 10);
        bot["provider"] = json!("chatgpt");
        bot["url"] = json!("https://chatgpt.com/g/g-abc");
        bot["tags"] = json!(["bot", "tax-work"]);
        bot["note"] = json!("Keep this");
        let mut chat = entry("chatgpt-c1", "chat", "chatgpt-g-abc", 11);
        chat["provider"] = json!("chatgpt");
        chat["url"] = json!("https://chatgpt.com/c/c1");
        let mut project = entry("chatgpt-g-p-live", "project", "", 12);
        project["provider"] = json!("chatgpt");
        project["url"] = json!("https://chatgpt.com/g/g-p-live/project");
        let mut other = entry("other", "project", "", 13);
        other["tags"] = json!(["bot"]);
        save_import(&conn, &[bot, chat, project, other], &[]).unwrap();
        for _ in 0..2 {
            let loaded = load_value(&conn).unwrap();
            let items = loaded["items"].as_array().unwrap();
            assert_eq!(items.len(), 3);
            assert_eq!(items[0]["tags"], json!(["bot"]));
            assert_eq!(items[1]["id"], "chatgpt-g-p-live");
            assert_eq!(items[2]["url"], "https://chatgpt.com/c/c1");
            assert_eq!(items[2]["projectId"], "");
        }
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM retired_gpt_annotations WHERE item_id = 'chatgpt-g-abc'
             AND note = 'Keep this' AND tags = ?1",
                [json!(["tax-work"]).to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn a_window_save_keeps_an_unseen_row_and_a_deletion_stays_deleted() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 10), entry("b", "chat", "", 10)], "settings": { "grok": false } }),
            &[],
        )
        .unwrap();
        save_import(&conn, &[entry("imported", "chat", "", 11)], &[]).unwrap();
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 12)], "settings": { "grok": false } }),
            &["b".to_string()],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        let ids: Vec<_> = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_string())
            .collect();
        assert!(ids.contains(&"a".to_string()));
        assert!(ids.contains(&"imported".to_string()));
        assert!(!ids.contains(&"b".to_string()));
        // An older copy of the deleted chat does not come back.
        save_window(&conn, &json!({ "items": [entry("b", "chat", "", 1)] }), &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert!(loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != "b"));
    }

    #[test]
    fn an_import_renames_and_files_without_clearing_a_pin() {
        let (_dir, conn) = db();
        let mut pinned = entry("a", "chat", "", 10);
        pinned["pinned"] = json!(true);
        pinned["note"] = json!("keep me");
        save_window(&conn, &json!({ "items": [pinned] }), &[]).unwrap();
        let mut imported = entry("a", "chat", "claude-project-1", 20);
        imported["title"] = json!("Renamed upstream");
        save_import(&conn, &[imported], &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        let item = &loaded["items"][0];
        assert_eq!(item["title"], "Renamed upstream");
        assert_eq!(item["projectId"], "claude-project-1");
        assert_eq!(item["pinned"], true);
        assert_eq!(item["note"], "keep me");
    }

    #[test]
    fn a_newer_import_moves_an_unchanged_row_up_and_an_older_one_does_not_move_it_back() {
        let (_dir, conn) = db();
        let mut active = entry("active", "chat", "", 10);
        active["pinned"] = json!(true);
        active["note"] = json!("keep me");
        active["folder"] = json!("Work");
        save_window(
            &conn,
            &json!({ "items": [active, entry("quiet", "chat", "", 20)] }),
            &[],
        )
        .unwrap();
        let order = || -> Vec<(String, i64)> {
            let mut statement = conn
                .prepare("SELECT id, updated FROM items ORDER BY updated DESC, id")
                .unwrap();
            let rows = statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap();
            rows.map(Result::unwrap).collect()
        };
        assert_eq!(order(), [("quiet".into(), 20), ("active".into(), 10)]);

        let newer = entry("active", "chat", "", 30);
        assert_eq!(save_import(&conn, &[newer], &[]).unwrap().len(), 1);
        assert_eq!(order(), [("active".into(), 30), ("quiet".into(), 20)]);

        for updated in [30, 5] {
            let again = entry("active", "chat", "", updated);
            assert!(save_import(&conn, &[again], &[]).unwrap().is_empty());
        }
        let mut untimed = entry("active", "chat", "", 0);
        untimed.as_object_mut().unwrap().remove("updated");
        assert!(save_import(&conn, &[untimed], &[]).unwrap().is_empty());
        assert_eq!(order(), [("active".into(), 30), ("quiet".into(), 20)]);

        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["pinned"], true);
        assert_eq!(loaded["items"][0]["note"], "keep me");
        assert_eq!(loaded["items"][0]["folder"], "Work");
    }

    #[test]
    fn an_import_keeps_a_title_edited_here_and_still_refreshes_its_time() {
        let (_dir, conn) = db();
        let mut edited = entry("a", "chat", "", 10);
        edited["title"] = json!("Mine");
        edited["titleEditedByUser"] = json!(true);
        save_window(&conn, &json!({ "items": [edited] }), &[]).unwrap();
        let mut imported = entry("a", "chat", "", 20);
        imported["title"] = json!("Renamed upstream");
        save_import(&conn, &[imported], &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["title"], "Mine");
        assert_eq!(loaded["items"][0]["updated"], 20);
    }

    #[test]
    fn newer_activity_older_than_the_deletion_does_not_bring_a_chat_back() {
        let (_dir, conn) = db();
        save_import(&conn, &[entry("a", "chat", "", 10)], &[]).unwrap();
        save_window(&conn, &json!({ "items": [] }), &["a".into()]).unwrap();
        assert!(save_import(&conn, &[entry("a", "chat", "", 20)], &[])
            .unwrap()
            .is_empty());
        assert!(load_value(&conn).unwrap()["items"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_newer_window_edit_is_not_overwritten_by_an_older_import() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 50)] }),
            &[],
        )
        .unwrap();
        let mut stale = entry("a", "chat", "", 10);
        stale["title"] = json!("Stale title");
        save_import(&conn, &[stale], &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["updated"].as_i64().unwrap() >= 50, true);
        assert_eq!(loaded["items"][0]["title"], "Title a");
    }

    #[test]
    fn an_applied_rename_survives_an_older_window_save() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 50)] }),
            &[],
        )
        .unwrap();
        let updated = set_provider_title(&conn, "a", "Named by the browser").unwrap();
        assert_eq!(updated["title"], "Named by the browser");
        assert_eq!(updated["titleEditedByUser"], false);
        // The window still holds the picture from before the rename and saves it.
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 50)] }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["title"], "Named by the browser");
        let err = set_provider_title(&conn, "missing", "Nope").unwrap_err();
        assert!(err.contains("missing"), "{err}");
    }

    #[test]
    fn deleting_a_project_clears_its_links_and_a_window_cannot_put_them_back() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({
                "items": [
                    entry("p", "project", "", 10),
                    entry("c", "chat", "p", 10)
                ]
            }),
            &[],
        )
        .unwrap();
        save_import(&conn, &[], &["p".to_string()]).unwrap();
        let loaded = load_value(&conn).unwrap();
        let chat = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c")
            .unwrap();
        assert_eq!(chat["projectId"], "");
        assert_eq!(chat["updated"], 10);
        // The window still has the chat filed under the project, at the old revision.
        save_window(
            &conn,
            &json!({ "items": [entry("c", "chat", "p", 10)] }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        let chat = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c")
            .unwrap();
        assert_eq!(chat["projectId"], "");
        // A newer edit of the chat still must not point at a project that is gone.
        save_window(
            &conn,
            &json!({ "items": [entry("c", "chat", "p", 9_000_000_000_000)] }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(
            loaded["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["id"] == "c")
                .unwrap()["projectId"],
            ""
        );
    }

    #[test]
    fn tags_survive_a_backup_round_trip_and_an_unseen_save() {
        let (_dir, conn) = db();
        let mut item = entry("a", "chat", "", 10);
        item["tags"] = json!(["finance"]);
        save_window(&conn, &json!({ "items": [item] }), &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["tags"][0], "finance");
        // A save that never mentions tags keeps the ones it has not seen.
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 20)] }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["tags"][0], "finance");
        // Removing the tag, then saving the window's old copy of it, must not put it back.
        conn.execute(
            "DELETE FROM item_tags WHERE item_id = 'a' AND tag = 'finance'",
            [],
        )
        .unwrap();
        let mut stale = entry("a", "chat", "", 40);
        stale["tags"] = json!(["finance"]);
        save_window(&conn, &json!({ "items": [stale] }), &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert!(loaded["items"][0]["tags"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_chat_keeps_its_link_when_the_project_is_later_in_the_same_save() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({
                "items": [
                    entry("c", "chat", "p", 50),
                    entry("p", "project", "", 10)
                ]
            }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        let chat = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c")
            .unwrap();
        assert_eq!(chat["projectId"], "p");
    }

    #[test]
    fn a_window_title_edit_is_kept_when_the_stored_flag_is_still_false() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({ "items": [entry("a", "chat", "", 10)] }),
            &[],
        )
        .unwrap();
        let mut edited = entry("a", "chat", "", 40);
        edited["title"] = json!("Chosen here");
        edited["titleEditedByUser"] = json!(true);
        save_window(&conn, &json!({ "items": [edited] }), &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["title"], "Chosen here");
        assert_eq!(loaded["items"][0]["titleEditedByUser"], true);
    }

    #[test]
    fn a_project_that_returns_does_not_revive_a_link_the_window_has_not_seen_cleared() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({
                "items": [
                    entry("p", "project", "", 10),
                    entry("c", "chat", "p", 10)
                ]
            }),
            &[],
        )
        .unwrap();
        save_import(&conn, &[], &["p".to_string()]).unwrap();
        save_window(
            &conn,
            &json!({ "items": [entry("p", "project", "", 9_000_000_000_000)] }),
            &[],
        )
        .unwrap();
        let mut pinned = entry("c", "chat", "p", 10);
        pinned["pinned"] = json!(true);
        save_window(&conn, &json!({ "items": [pinned] }), &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        let chat = loaded["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "c")
            .unwrap();
        assert_eq!(chat["projectId"], "");
        assert_eq!(chat["pinned"], true);
    }

    #[test]
    fn a_default_browser_is_kept_until_a_save_clears_it() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({ "items": [], "settings": { "grok": true, "defaultBrowser": "Firefox" } }),
            &[],
        )
        .unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["settings"]["defaultBrowser"], "Firefox");
        // A save that does not mention the choice must not wipe it. The window and the
        // service write the same storage, and each one only knows the keys it sent.
        save_window(
            &conn,
            &json!({ "items": [], "settings": { "grok": false } }),
            &[],
        )
        .unwrap();
        let kept = load_value(&conn).unwrap();
        assert_eq!(kept["settings"]["defaultBrowser"], "Firefox");
        assert_eq!(kept["settings"]["grok"], false);
        save_window(
            &conn,
            &json!({ "items": [], "settings": { "defaultBrowser": "" } }),
            &[],
        )
        .unwrap();
        let cleared = load_value(&conn).unwrap();
        assert_eq!(cleared["settings"]["defaultBrowser"], "");
        assert_eq!(cleared["settings"]["grok"], false);
    }

    #[test]
    fn a_provider_browser_is_kept_until_that_provider_is_cleared() {
        let (_dir, conn) = db();
        save_window(
            &conn,
            &json!({
                "items": [],
                "settings": {
                    "defaultBrowser": "Firefox",
                    "providerBrowsers": { "chatgpt": "Chrome", "grok": "" }
                }
            }),
            &[],
        )
        .unwrap();
        save_window(
            &conn,
            &json!({ "items": [], "settings": { "grok": false } }),
            &[],
        )
        .unwrap();
        let kept = load_value(&conn).unwrap();
        assert_eq!(kept["settings"]["providerBrowsers"]["chatgpt"], "Chrome");
        assert_eq!(kept["settings"]["providerBrowsers"]["grok"], "");
        assert_eq!(kept["settings"]["defaultBrowser"], "Firefox");
        save_window(
            &conn,
            &json!({ "items": [], "settings": { "providerBrowsers": { "grok": "" } } }),
            &[],
        )
        .unwrap();
        let cleared = load_value(&conn).unwrap();
        assert!(cleared["settings"]["providerBrowsers"]
            .get("chatgpt")
            .is_none());
        assert_eq!(cleared["settings"]["providerBrowsers"]["grok"], "");
        assert_eq!(cleared["settings"]["defaultBrowser"], "Firefox");
    }

    #[test]
    fn an_import_persists_the_account_key_and_a_window_save_does_not_wipe_it() {
        let (_dir, conn) = db();
        let mut imported = entry("a", "chat", "", 10);
        imported["accountId"] = json!("acct-a");
        save_import(&conn, &[imported], &[]).unwrap();
        let loaded = load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["accountId"], "acct-a");

        let mut window = entry("a", "chat", "", 20);
        window["pinned"] = json!(true);
        save_window(&conn, &json!({ "items": [window] }), &[]).unwrap();
        let kept = load_value(&conn).unwrap();
        assert_eq!(kept["items"][0]["accountId"], "acct-a");
        assert_eq!(kept["items"][0]["pinned"], true);

        let mut email = entry("b", "chat", "", 11);
        email["accountId"] = json!("owner@example.com");
        save_import(&conn, &[email], &[]).unwrap();
        let again = load_value(&conn).unwrap();
        let row = again["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "b")
            .unwrap();
        assert_eq!(row["accountId"], "");
    }
}
