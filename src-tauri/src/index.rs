//! The index as MCP and the rename queue are allowed to see it.
//!
//! Titles, links, notes and tags. A field that is not on that list is dropped on the way out,
//! which is what keeps a chat body, a cookie or a key from leaving with a tool result even if
//! one was ever stored beside an entry.

use crate::store;
use rusqlite::{params, Connection};
use serde_json::{Map, Value};

const TAGS: &str = "
CREATE TABLE IF NOT EXISTS item_tags (
    item_id TEXT NOT NULL,
    tag TEXT NOT NULL,
    PRIMARY KEY (item_id, tag)
);
";

const PUBLIC_KEYS: &[&str] = &[
    "id",
    "type",
    "title",
    "provider",
    "url",
    "note",
    "pinned",
    "updated",
    "projectId",
    "tags",
];

pub fn ensure(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(TAGS).map_err(|e| e.to_string())
}

fn tags_for(conn: &Connection) -> Result<std::collections::HashMap<String, Vec<String>>, String> {
    ensure(conn)?;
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
    Ok(tags)
}

/// Drops every key that is not part of the public index. `extra` is how a test proves a smuggled
/// field does not survive.
pub fn public_item(item: &Value, tags: &[String]) -> Value {
    let mut out = Map::new();
    for key in PUBLIC_KEYS {
        if *key == "tags" {
            continue;
        }
        if let Some(value) = item.get(*key) {
            out.insert((*key).to_string(), value.clone());
        }
    }
    out.insert("tags".to_string(), Value::from(tags.to_vec()));
    Value::Object(out)
}

fn items(conn: &Connection) -> Result<Vec<Value>, String> {
    let tags = tags_for(conn)?;
    let document = store::load_value(conn)?;
    let Some(rows) = document.get("items").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(rows
        .iter()
        .map(|item| {
            let id = item["id"].as_str().unwrap_or_default();
            let empty = Vec::new();
            let tags = tags.get(id).unwrap_or(&empty);
            public_item(item, tags)
        })
        .collect())
}

pub fn list(
    conn: &Connection,
    provider: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let mut rows = items(conn)?;
    if let Some(provider) = provider {
        rows.retain(|item| item["provider"].as_str() == Some(provider));
    }
    if let Some(kind) = kind {
        rows.retain(|item| item["type"].as_str() == Some(kind));
    }
    rows.truncate(limit);
    Ok(rows)
}

pub fn search(
    conn: &Connection,
    query: &str,
    provider: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let needle = query.to_lowercase();
    let mut rows = items(conn)?;
    if let Some(provider) = provider {
        rows.retain(|item| item["provider"].as_str() == Some(provider));
    }
    rows.retain(|item| haystack(item).contains(&needle));
    rows.truncate(limit);
    Ok(rows)
}

/// How many saved entries there are. The popup says this while a refresh is still in flight.
pub fn count(conn: &Connection) -> Result<i64, String> {
    store::migrate(conn)?;
    conn.query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
        .map_err(|e| e.to_string())
}

/// Every word, on the public fields. Used by the extension popup. An empty query is the recent list.
///
/// The recent list is what the popup asks for on every open. It has to come back without building
/// the whole index: after the import cap was lifted a history is thousands of rows, and the popup
/// was waiting on that build before it drew anything.
pub fn find(
    conn: &Connection,
    query: &str,
    provider: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return recent(conn, provider, kind, limit);
    }
    let mut rows = items(conn)?;
    if let Some(provider) = provider {
        rows.retain(|item| item["provider"].as_str() == Some(provider));
    }
    if let Some(kind) = kind {
        rows.retain(|item| item["type"].as_str() == Some(kind));
    }
    rows.retain(|item| {
        let hay = haystack(item);
        words.iter().all(|word| hay.contains(word))
    });
    rows.sort_by(|a, b| {
        let pinned = |item: &Value| item["pinned"].as_bool().unwrap_or(false);
        pinned(b).cmp(&pinned(a)).then_with(|| {
            b["updated"]
                .as_i64()
                .unwrap_or(0)
                .cmp(&a["updated"].as_i64().unwrap_or(0))
        })
    });
    rows.truncate(limit);
    Ok(rows)
}

/// Pinned first, then most recently updated. `ORDER BY` stops at `limit`, so a long history does
/// not become a document in memory just to throw it away.
fn recent(
    conn: &Connection,
    provider: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    store::migrate(conn)?;
    let tags = tags_for(conn)?;
    let provider = provider.unwrap_or("");
    let kind = kind.unwrap_or("");
    let mut statement = conn
        .prepare(
            "SELECT id, type, title, provider, url, note, pinned, updated, project_id
             FROM items
             WHERE (?1 = '' OR provider = ?1) AND (?2 = '' OR type = ?2)
             ORDER BY pinned DESC, updated DESC, id ASC
             LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(params![provider, kind, limit as i64], |row| {
            let id: String = row.get(0)?;
            let empty = Vec::new();
            let tags = tags.get(&id).unwrap_or(&empty);
            Ok(public_item(
                &serde_json::json!({
                    "id": id,
                    "type": row.get::<_, String>(1)?,
                    "title": row.get::<_, String>(2)?,
                    "provider": row.get::<_, String>(3)?,
                    "url": row.get::<_, String>(4)?,
                    "note": row.get::<_, String>(5)?,
                    "pinned": row.get::<_, bool>(6)?,
                    "updated": row.get::<_, i64>(7)?,
                    "projectId": row.get::<_, String>(8)?,
                }),
                tags,
            ))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn haystack(item: &Value) -> String {
    let tags = item["tags"]
        .as_array()
        .map(|tags| {
            tags.iter()
                .filter_map(|tag| tag.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    format!(
        "{} {} {} {} {}",
        item["title"].as_str().unwrap_or_default(),
        item["note"].as_str().unwrap_or_default(),
        item["url"].as_str().unwrap_or_default(),
        item["provider"].as_str().unwrap_or_default(),
        tags
    )
    .to_lowercase()
}

fn known_item(conn: &Connection, id: &str) -> Result<Value, String> {
    let document = store::load_value(conn)?;
    document["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(id)))
        .cloned()
        .ok_or_else(|| format!("No saved chat has id '{id}'."))
}

fn clean_tag(raw: &str) -> Result<String, String> {
    let tag = raw.trim();
    if tag.is_empty() {
        return Err("A tag needs text.".into());
    }
    if tag.chars().count() > 40 {
        return Err(format!("The tag '{tag}' is longer than 40 characters."));
    }
    if tag.chars().any(|c| c.is_control()) {
        return Err(format!("The tag '{tag}' contains a control character."));
    }
    Ok(tag.to_string())
}

/// `action` is `add` (default), `remove`, or `set`.
pub fn tag(
    conn: &Connection,
    item_id: &str,
    tags: &[String],
    action: &str,
) -> Result<Value, String> {
    ensure(conn)?;
    known_item(conn, item_id)?;
    if tags.is_empty() {
        return Err("Name the tag to change.".into());
    }
    if tags.len() > 8 {
        return Err("At most 8 tags can be changed at once.".into());
    }
    let tags: Vec<String> = tags
        .iter()
        .map(|tag| clean_tag(tag))
        .collect::<Result<_, _>>()?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    match action {
        "add" => {
            for tag in &tags {
                let count: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM item_tags WHERE item_id = ?1",
                        [item_id],
                        |row| row.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                let exists: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM item_tags WHERE item_id = ?1 AND tag = ?2",
                        params![item_id, tag],
                        |row| row.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if exists == 0 && count >= 12 {
                    return Err(format!(
                        "'{item_id}' already has 12 tags. Remove one before adding '{tag}'."
                    ));
                }
                tx.execute(
                    "INSERT INTO item_tags (item_id, tag) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                    params![item_id, tag],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        "remove" => {
            for tag in &tags {
                let changed = tx
                    .execute(
                        "DELETE FROM item_tags WHERE item_id = ?1 AND tag = ?2",
                        params![item_id, tag],
                    )
                    .map_err(|e| e.to_string())?;
                if changed == 0 {
                    return Err(format!("'{item_id}' has no tag '{tag}'."));
                }
            }
        }
        "set" => {
            tx.execute("DELETE FROM item_tags WHERE item_id = ?1", [item_id])
                .map_err(|e| e.to_string())?;
            for tag in &tags {
                tx.execute(
                    "INSERT INTO item_tags (item_id, tag) VALUES (?1, ?2)",
                    params![item_id, tag],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        other => {
            return Err(format!(
                "Unknown tag action '{other}'. Use add, remove, or set."
            ));
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    let stored = known_item(conn, item_id)?;
    let applied = tags_for(conn)?;
    let empty = Vec::new();
    Ok(public_item(&stored, applied.get(item_id).unwrap_or(&empty)))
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
                "items": [{
                    "id": "one",
                    "type": "chat",
                    "title": "Robot camera",
                    "provider": "claude",
                    "url": "https://claude.ai/chat/one",
                    "folder": "/home/secret/checkout",
                    "note": "lens choice",
                    "pinned": false,
                    "updated": 10,
                    "projectId": "",
                    "cookies": "session=nope",
                    "messages": ["secret transcript"],
                    "token": "should-not-leak"
                }]
            }),
            &[],
        )
        .unwrap();
        conn
    }

    #[test]
    fn a_public_item_keeps_the_index_and_drops_everything_else() {
        let item = public_item(
            &json!({
                "id": "one",
                "type": "chat",
                "title": "T",
                "provider": "claude",
                "url": "https://claude.ai/chat/one",
                "folder": "",
                "note": "n",
                "pinned": false,
                "updated": 1,
                "projectId": "",
                "cookies": "a=b",
                "messages": ["hello"],
                "content": "transcript",
                "token": "sekret",
                "apiKey": "sk-nope",
                "password": "nope",
                "origin": "import"
            }),
            &["later".into()],
        );
        let keys: Vec<_> = item.as_object().unwrap().keys().cloned().collect();
        for key in [
            "cookies", "messages", "content", "token", "apiKey", "password", "origin",
        ] {
            assert!(!keys.iter().any(|k| k == key), "{key} leaked");
        }
        assert!(!keys.iter().any(|k| k == "folder"));
        assert_eq!(item["tags"][0], "later");
        assert_eq!(item["title"], "T");
    }

    #[test]
    fn search_matches_title_note_and_tag_and_not_a_dropped_field() {
        let conn = conn();
        tag(&conn, "one", &["follow-up".into()], "add").unwrap();
        assert_eq!(search(&conn, "camera", None, 10).unwrap().len(), 1);
        assert_eq!(search(&conn, "lens", None, 10).unwrap().len(), 1);
        assert_eq!(search(&conn, "follow-up", None, 10).unwrap().len(), 1);
        assert!(search(&conn, "session=nope", None, 10).unwrap().is_empty());
        assert!(search(&conn, "secret transcript", None, 10)
            .unwrap()
            .is_empty());
        assert!(search(&conn, "secret/checkout", None, 10)
            .unwrap()
            .is_empty());
        let listed = list(&conn, Some("claude"), Some("chat"), 10).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].get("folder").is_none());
        assert!(list(&conn, Some("chatgpt"), None, 10).unwrap().is_empty());
    }

    #[test]
    fn find_matches_every_word_keeps_grok_and_drops_a_folder() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"a","type":"chat","title":"Robot arm","provider":"claude","url":"https://claude.ai/chat/a","note":"firmware","pinned":false,"updated":2,"folder":"/secret"},
                    {"id":"b","type":"project","title":"Robot arm","provider":"chatgpt","url":"https://chatgpt.com/g/g-p-b/project","note":"","pinned":true,"updated":1},
                    {"id":"g","type":"chat","title":"Grok sketch","provider":"grok","url":"https://grok.com/c/g","note":"","pinned":false,"updated":3,"messages":["do not leave"]}
                ]
            }),
            &[],
        )
        .unwrap();
        let found = find(&conn, "robot firmware", None, None, 30).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["id"], "a");
        assert!(found[0].get("folder").is_none());
        assert!(found[0].get("messages").is_none());
        tag(&conn, "g", &["sketch".into()], "add").unwrap();
        let grok = find(&conn, "", Some("grok"), Some("chat"), 30).unwrap();
        assert_eq!(grok.len(), 1);
        assert_eq!(grok[0]["url"], "https://grok.com/c/g");
        assert_eq!(grok[0]["tags"][0], "sketch");
        let capped = find(&conn, "", None, None, 2).unwrap();
        assert_eq!(capped.len(), 2);
        assert_eq!(capped[0]["id"], "b");
    }

    /// What the popup asks for on every open: an empty query, thirty rows. The old path built the
    /// whole index first. This prints both costs; the assertion is the one the popup can afford.
    #[test]
    fn an_empty_search_of_a_long_history_stays_within_the_popup_budget() {
        use std::time::Instant;
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &json!({ "items": [], "settings": {} }), &[]).unwrap();
        let count: i64 = 8_000;
        let tx = conn.unchecked_transaction().unwrap();
        for index in 0..count {
            tx.execute(
                "INSERT INTO items (
                    id, type, title, provider, url, folder, note, pinned, updated, project_id,
                    title_edited_by_user, missing_since, origin
                 ) VALUES (?1, 'chat', ?2, 'claude', ?3, '', '', ?4, ?5, '', 0, NULL, 'import')",
                params![
                    format!("id-{index}"),
                    format!("Chat {index}"),
                    format!("https://claude.ai/chat/{index}"),
                    index == 0,
                    index,
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        tag(&conn, "id-0", &["kept".into()], "add").unwrap();

        let started = Instant::now();
        let everything = list(&conn, None, None, count as usize).unwrap();
        let full_ms = started.elapsed().as_millis();
        assert_eq!(everything.len(), count as usize);

        let started = Instant::now();
        let found = find(&conn, "", None, None, 30).unwrap();
        let open_ms = started.elapsed().as_millis();
        assert_eq!(found.len(), 30);
        assert_eq!(found[0]["id"], "id-0");
        assert_eq!(found[0]["tags"][0], "kept");
        assert_eq!(found[1]["id"], format!("id-{}", count - 1));
        assert!(found[0].get("folder").is_none());
        assert_eq!(super::count(&conn).unwrap(), count);
        eprintln!("index open path: full scan of {count} rows {full_ms}ms, empty find {open_ms}ms");
        assert!(
            open_ms < 200,
            "empty find of {count} chats took {open_ms}ms; the popup waits on this before it can draw"
        );
    }
}
