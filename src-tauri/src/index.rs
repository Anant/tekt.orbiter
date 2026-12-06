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

/// Every word, on the public fields. Used by the extension popup. An empty query is the recent list.
pub fn find(
    conn: &Connection,
    query: &str,
    provider: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut rows = items(conn)?;
    if let Some(provider) = provider {
        rows.retain(|item| item["provider"].as_str() == Some(provider));
    }
    if let Some(kind) = kind {
        rows.retain(|item| item["type"].as_str() == Some(kind));
    }
    if !words.is_empty() {
        rows.retain(|item| {
            let hay = haystack(item);
            words.iter().all(|word| hay.contains(word))
        });
    }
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
        let grok = find(&conn, "", Some("grok"), Some("chat"), 30).unwrap();
        assert_eq!(grok.len(), 1);
        assert_eq!(grok[0]["url"], "https://grok.com/c/g");
        let capped = find(&conn, "", None, None, 2).unwrap();
        assert_eq!(capped.len(), 2);
        assert_eq!(capped[0]["id"], "b");
    }
}
