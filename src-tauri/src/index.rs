//! The index as MCP, the window, HTTP search, and a later voice caller are allowed to see it.
//!
//! Titles, links, notes and tags. A field that is not on that list is dropped on the way out,
//! which is what keeps a chat body, a cookie or a key from leaving with a tool result even if
//! one was ever stored beside an entry.
//!
//! Ranked search is `search(SearchQuery) -> Vec<Hit>`. sqlite-vec can sit behind that same
//! interface later; this module does not depend on it.

use crate::store;
use rusqlite::{params, Connection, OptionalExtension};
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

/// Bumped when `items_fts` columns or the integrity rule change. A count of rows is not enough:
/// a rename keeps the count and leaves the old title in the index.
const FTS_VERSION: &str = "2";

const FTS_SCHEMA: &str = "
CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
    id UNINDEXED,
    title,
    url,
    provider,
    note,
    tags,
    tokenize = 'unicode61'
);
CREATE TABLE IF NOT EXISTS items_fts_map (
    id TEXT PRIMARY KEY,
    fts_rowid INTEGER NOT NULL
);
";

/// BM25 column weights. `id` is unindexed. Title outranks tags, tags outrank notes; URL and
/// provider sit between tags and notes so a link or a service name still ranks.
const BM25_WEIGHTS: &str = "0.0, 10.0, 2.0, 2.0, 1.0, 5.0";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    /// Every whitespace-separated word appears somewhere in the L0 fields. Find and the window.
    #[default]
    AllWords,
    /// The whole query is one substring. MCP `index_search` kept this rule.
    Substring,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Recent,
    Alpha,
}

#[derive(Clone, Debug)]
pub struct SearchQuery {
    pub text: String,
    pub provider: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<usize>,
    pub mode: MatchMode,
    pub sort: Sort,
    /// The window still matches a project's local folder. HTTP and MCP never did.
    pub include_folder: bool,
    /// The window's Projects list leaves bots out. HTTP `type=project` still includes them.
    pub exclude_bots: bool,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            provider: None,
            kind: None,
            limit: None,
            mode: MatchMode::AllWords,
            sort: Sort::Recent,
            include_folder: false,
            exclude_bots: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub id: String,
    pub item: Value,
    /// BM25 score when FTS ranked the row. Absent on a substring fallback hit.
    pub score: Option<f64>,
}

pub fn ensure(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(TAGS).map_err(|e| e.to_string())
}

/// Creates the FTS tables and rebuilds when the schema version is missing. No text compare.
/// Called from `store::migrate`, so this must not call `migrate` itself.
pub fn ensure_fts_schema(conn: &Connection) -> Result<(), String> {
    ensure(conn)?;
    conn.execute_batch(FTS_SCHEMA).map_err(|e| {
        format!("SQLite FTS5 is required for search and is not available in this build: {e}")
    })?;
    let version: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'fts'", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    if version.as_deref() != Some(FTS_VERSION) {
        rebuild_fts(conn)?;
    }
    Ok(())
}

/// Creates `items_fts` and rebuilds it when the version or the indexed text is wrong.
/// Called from `store::migrate`, so this must not call `migrate` itself.
pub fn ensure_search(conn: &Connection) -> Result<(), String> {
    ensure_fts_schema(conn)?;
    if fts_ready(conn)? {
        return Ok(());
    }
    rebuild_fts(conn)?;
    conn.execute_batch("CREATE TEMP TABLE IF NOT EXISTS fts_checked (ok INTEGER NOT NULL);")
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes one item into `items_fts` from the current `items` and `item_tags` rows.
pub fn sync_item(conn: &Connection, id: &str) -> Result<(), String> {
    ensure_fts_schema(conn)?;
    drop_item(conn, id)?;
    let row = conn
        .query_row(
            "SELECT title, url, provider, note FROM items WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((title, url, provider, note)) = row else {
        return Ok(());
    };
    let tags = tags_joined(conn, id)?;
    conn.execute(
        "INSERT INTO items_fts (id, title, url, provider, note, tags)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, title, url, provider, note, tags],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO items_fts_map (id, fts_rowid) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET fts_rowid = excluded.fts_rowid",
        params![id, conn.last_insert_rowid()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn drop_item(conn: &Connection, id: &str) -> Result<(), String> {
    ensure_fts_schema(conn)?;
    let mapped: Option<i64> = conn
        .query_row(
            "SELECT fts_rowid FROM items_fts_map WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(rowid) = mapped else {
        return Ok(());
    };
    // `id` is UNINDEXED, so DELETE WHERE id scans the whole FTS table. The map stores the rowid.
    conn.execute("DELETE FROM items_fts WHERE rowid = ?1", [rowid])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM items_fts_map WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn fts_ready(conn: &Connection) -> Result<bool, String> {
    let version: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'fts'", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    if version.as_deref() != Some(FTS_VERSION) {
        return Ok(false);
    }
    if conn
        .execute_batch("INSERT INTO items_fts(items_fts) VALUES('integrity-check')")
        .is_err()
    {
        return Ok(false);
    }
    // Compare indexed text once per connection. A later popup open must not rescan the
    // whole history; a new process starts with an empty temp table and checks again.
    let checked: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_temp_master WHERE type = 'table' AND name = 'fts_checked'",
            [],
            |_| Ok(true),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(false);
    if checked {
        return Ok(true);
    }
    if !fts_matches_items(conn)? {
        return Ok(false);
    }
    conn.execute_batch("CREATE TEMP TABLE IF NOT EXISTS fts_checked (ok INTEGER NOT NULL);")
        .map_err(|e| e.to_string())?;
    Ok(true)
}

fn fts_matches_items(conn: &Connection) -> Result<bool, String> {
    let tags = tags_for(conn)?;
    let mut items = conn
        .prepare("SELECT id, title, url, provider, note FROM items")
        .map_err(|e| e.to_string())?;
    let rows = items
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut expected = std::collections::HashMap::new();
    for row in rows {
        let (id, title, url, provider, note) = row.map_err(|e| e.to_string())?;
        let joined = tags.get(&id).map(|tags| tags.join(" ")).unwrap_or_default();
        expected.insert(id, (title, url, provider, note, joined));
    }
    // A JOIN against items_fts cannot use the unindexed id, so compare in memory after one scan.
    let mut fts = conn
        .prepare("SELECT id, title, url, provider, note, tags FROM items_fts")
        .map_err(|e| e.to_string())?;
    let fts_rows = fts
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut seen = 0usize;
    for row in fts_rows {
        let (id, title, url, provider, note, tags) = row.map_err(|e| e.to_string())?;
        seen += 1;
        match expected.get(&id) {
            Some(want) if want == &(title, url, provider, note, tags) => {}
            _ => return Ok(false),
        }
    }
    Ok(seen == expected.len())
}

fn rebuild_fts(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM items_fts", [])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO items_fts (id, title, url, provider, note, tags)
         SELECT i.id, i.title, i.url, i.provider, i.note, IFNULL(t.tags, '')
         FROM items i
         LEFT JOIN (
           SELECT item_id, GROUP_CONCAT(tag, ' ') AS tags
           FROM (SELECT item_id, tag FROM item_tags ORDER BY tag)
           GROUP BY item_id
         ) t ON t.item_id = i.id",
        [],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM items_fts_map", [])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO items_fts_map (id, fts_rowid) SELECT id, rowid FROM items_fts",
        [],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('fts', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [FTS_VERSION],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn tags_joined(conn: &Connection, id: &str) -> Result<String, String> {
    Ok(tag_list(conn, id)?.join(" "))
}

fn tag_list(conn: &Connection, id: &str) -> Result<Vec<String>, String> {
    let mut statement = conn
        .prepare("SELECT tag FROM item_tags WHERE item_id = ?1 ORDER BY tag")
        .map_err(|e| e.to_string())?;
    let tags = statement
        .query_map([id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(tags)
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
    Ok(raw_items(conn)?
        .into_iter()
        .map(|item| {
            let tags = item["tags"]
                .as_array()
                .map(|tags| {
                    tags.iter()
                        .filter_map(|tag| tag.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            public_item(&item, &tags)
        })
        .collect())
}

fn raw_items(conn: &Connection) -> Result<Vec<Value>, String> {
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
            let mut item = item.clone();
            item["tags"] = Value::from(tags.to_vec());
            item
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

/// MCP substring search. Kept so a caller that still passes a needle gets the same hits.
pub fn search_text(
    conn: &Connection,
    query: &str,
    provider: Option<&str>,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let hits = search(
        conn,
        &SearchQuery {
            text: query.to_string(),
            provider: provider.map(str::to_string),
            limit: Some(limit),
            mode: MatchMode::Substring,
            ..SearchQuery::default()
        },
    )?;
    Ok(hits.into_iter().map(|hit| hit.item).collect())
}

/// Ranked L0 search. UI, HTTP, MCP, and a later voice caller all use this.
pub fn search(conn: &Connection, query: &SearchQuery) -> Result<Vec<Hit>, String> {
    store::migrate(conn)?;
    let text = query.text.trim();
    if text.is_empty() {
        return list_hits(conn, query);
    }
    ensure_search(conn)?;
    let fts = fts_hits(conn, query, text).unwrap_or_default();
    // Prefix hits stay first. A mid-word fragment or a folder match still belongs in the list.
    let mut hits = if fts.is_empty() || substring_only(text) {
        scan_hits(conn, query, text)?
    } else {
        union_hits(fts, scan_hits(conn, query, text)?)
    };
    if query.sort == Sort::Alpha {
        hits.sort_by(|a, b| pin_then(&a.item, &b.item, Sort::Alpha));
    }
    Ok(apply_limit(hits, query.limit))
}

/// Counts for the filters of Link's full-page search (#395). Each group is counted with the other
/// filter applied and its own left open, so the number on a chip is what choosing it would list.
/// `project` counts bots too, as `type=project` returns them. This walks every match, so the
/// popup, which has a budget, does not ask for it.
pub fn facets(
    conn: &Connection,
    text: &str,
    provider: Option<&str>,
    kind: Option<&str>,
) -> Result<Value, String> {
    let hits = search(
        conn,
        &SearchQuery {
            text: text.to_string(),
            ..SearchQuery::default()
        },
    )?;
    let of_kind = SearchQuery {
        kind: kind.map(str::to_string),
        ..SearchQuery::default()
    };
    let mut types = [("all", 0u64), ("chat", 0), ("project", 0), ("bot", 0)];
    let mut providers = std::collections::BTreeMap::<String, u64>::new();
    let mut every_provider = 0u64;
    for Hit { item, .. } in &hits {
        let from = item["provider"].as_str().unwrap_or_default();
        if provider.is_none_or(|wanted| wanted == from) {
            for (name, count) in &mut types {
                let query = SearchQuery {
                    kind: Some((*name).to_string()),
                    ..SearchQuery::default()
                };
                *count += u64::from(keeps(item, &query));
            }
        }
        if keeps(item, &of_kind) {
            every_provider += 1;
            *providers.entry(from.to_string()).or_default() += 1;
        }
    }
    providers.insert("all".to_string(), every_provider);
    Ok(serde_json::json!({
        "type": types.into_iter().collect::<std::collections::BTreeMap<_, _>>(),
        "provider": providers,
    }))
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
    let hits = search(
        conn,
        &SearchQuery {
            text: query.to_string(),
            provider: provider.map(str::to_string),
            kind: kind.map(str::to_string),
            limit: Some(limit),
            mode: MatchMode::AllWords,
            ..SearchQuery::default()
        },
    )?;
    Ok(hits.into_iter().map(|hit| hit.item).collect())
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

/// One saved entry as the public index shows it.
pub fn public_row(conn: &Connection, id: &str) -> Result<Option<Value>, String> {
    let row = conn
        .query_row(
            "SELECT type, title, provider, url, note, pinned, updated, project_id
             FROM items WHERE id = ?1",
            [id],
            |row| {
                Ok(serde_json::json!({
                    "id": id,
                    "type": row.get::<_, String>(0)?,
                    "title": row.get::<_, String>(1)?,
                    "provider": row.get::<_, String>(2)?,
                    "url": row.get::<_, String>(3)?,
                    "note": row.get::<_, String>(4)?,
                    "pinned": row.get::<_, bool>(5)?,
                    "updated": row.get::<_, i64>(6)?,
                    "projectId": row.get::<_, String>(7)?,
                }))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    row.map(|item| Ok(public_item(&item, &tag_list(conn, id)?)))
        .transpose()
}

fn list_hits(conn: &Connection, query: &SearchQuery) -> Result<Vec<Hit>, String> {
    let kind = query.kind.as_deref().unwrap_or("");
    if query.sort == Sort::Recent && kind != "bot" && !query.exclude_bots {
        let limit = query.limit.unwrap_or(i64::MAX as usize);
        let rows = recent(
            conn,
            query.provider.as_deref(),
            if kind.is_empty() || kind == "all" {
                None
            } else {
                Some(kind)
            },
            limit,
        )?;
        return Ok(rows
            .into_iter()
            .map(|item| Hit {
                id: item["id"].as_str().unwrap_or_default().to_string(),
                item,
                score: None,
            })
            .collect());
    }
    let mut rows = items(conn)?;
    rows.retain(|item| keeps(item, query));
    sort_plain(&mut rows, query.sort);
    if let Some(limit) = query.limit {
        rows.truncate(limit);
    }
    Ok(rows
        .into_iter()
        .map(|item| Hit {
            id: item["id"].as_str().unwrap_or_default().to_string(),
            item,
            score: None,
        })
        .collect())
}

fn fts_hits(conn: &Connection, query: &SearchQuery, text: &str) -> Result<Vec<Hit>, String> {
    let Some(matched) = fts_match(text) else {
        return Ok(Vec::new());
    };
    let tags = tags_for(conn)?;
    let sql = format!(
        "SELECT i.id, i.type, i.title, i.provider, i.url, i.folder, i.note, i.pinned, i.updated,
                i.project_id, bm25(items_fts, {BM25_WEIGHTS}) AS rank
         FROM items_fts
         JOIN items i ON i.id = items_fts.id
         WHERE items_fts MATCH ?1
         ORDER BY rank ASC, i.pinned DESC, i.updated DESC, i.id ASC"
    );
    let mut statement = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([&matched], |row| {
            let id: String = row.get(0)?;
            let empty = Vec::new();
            let tags = tags.get(&id).unwrap_or(&empty);
            let item = serde_json::json!({
                "id": id,
                "type": row.get::<_, String>(1)?,
                "title": row.get::<_, String>(2)?,
                "provider": row.get::<_, String>(3)?,
                "url": row.get::<_, String>(4)?,
                "folder": row.get::<_, String>(5)?,
                "note": row.get::<_, String>(6)?,
                "pinned": row.get::<_, bool>(7)?,
                "updated": row.get::<_, i64>(8)?,
                "projectId": row.get::<_, String>(9)?,
                "tags": tags,
            });
            Ok((item, row.get::<_, f64>(10)?))
        })
        .map_err(|e| e.to_string())?;
    let mut hits = Vec::new();
    for row in rows {
        let (item, score) = row.map_err(|e| e.to_string())?;
        if !keeps(&item, query) {
            continue;
        }
        if !matches_text_in(&item, text, query, None) {
            continue;
        }
        let tags = item["tags"]
            .as_array()
            .map(|tags| {
                tags.iter()
                    .filter_map(|tag| tag.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let item = public_item(&item, &tags);
        hits.push(Hit {
            id: item["id"].as_str().unwrap_or_default().to_string(),
            item,
            score: Some(score),
        });
    }
    Ok(hits)
}

fn scan_hits(conn: &Connection, query: &SearchQuery, text: &str) -> Result<Vec<Hit>, String> {
    let tags = tags_for(conn)?;
    let mut statement = conn
        .prepare(
            "SELECT id, type, title, provider, url, folder, note, pinned, updated, project_id
             FROM items",
        )
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let empty = Vec::new();
            let item_tags = tags.get(&id).unwrap_or(&empty);
            Ok(serde_json::json!({
                "id": id,
                "type": row.get::<_, String>(1)?,
                "title": row.get::<_, String>(2)?,
                "provider": row.get::<_, String>(3)?,
                "url": row.get::<_, String>(4)?,
                "folder": row.get::<_, String>(5)?,
                "note": row.get::<_, String>(6)?,
                "pinned": row.get::<_, bool>(7)?,
                "updated": row.get::<_, i64>(8)?,
                "projectId": row.get::<_, String>(9)?,
                "tags": item_tags,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut loaded = Vec::new();
    for row in rows {
        loaded.push(row.map_err(|e| e.to_string())?);
    }
    let projects = project_titles(&loaded);
    let mut kept = Vec::new();
    for item in loaded {
        if keeps(&item, query) && matches_text_in(&item, text, query, Some(&projects)) {
            kept.push(item);
        }
    }
    sort_ranked(&mut kept, query, &std::collections::HashMap::new());
    Ok(kept
        .into_iter()
        .map(|item| {
            let item_tags = item["tags"]
                .as_array()
                .map(|tags| {
                    tags.iter()
                        .filter_map(|tag| tag.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let item = public_item(&item, &item_tags);
            Hit {
                id: item["id"].as_str().unwrap_or_default().to_string(),
                item,
                score: None,
            }
        })
        .collect())
}

fn union_hits(fts: Vec<Hit>, scanned: Vec<Hit>) -> Vec<Hit> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for hit in fts {
        seen.insert(hit.id.clone());
        out.push(hit);
    }
    for hit in scanned {
        if seen.insert(hit.id.clone()) {
            out.push(hit);
        }
    }
    out
}

fn apply_limit(mut hits: Vec<Hit>, limit: Option<usize>) -> Vec<Hit> {
    if let Some(limit) = limit {
        hits.truncate(limit);
    }
    hits
}

fn keeps(item: &Value, query: &SearchQuery) -> bool {
    if let Some(provider) = query.provider.as_deref() {
        if item["provider"].as_str() != Some(provider) {
            return false;
        }
    }
    let bot = is_bot(item);
    match query.kind.as_deref() {
        None | Some("") | Some("all") => true,
        Some("bot") => item["type"].as_str() == Some("project") && bot,
        Some("project") if query.exclude_bots => item["type"].as_str() == Some("project") && !bot,
        Some(kind) => item["type"].as_str() == Some(kind),
    }
}

fn is_bot(item: &Value) -> bool {
    item["tags"]
        .as_array()
        .is_some_and(|tags| tags.iter().any(|tag| tag.as_str() == Some("bot")))
}

fn matches_text_in(
    item: &Value,
    text: &str,
    query: &SearchQuery,
    projects: Option<&std::collections::HashMap<String, String>>,
) -> bool {
    let hay = haystack_in(item, query.include_folder, projects);
    match query.mode {
        MatchMode::Substring => hay.contains(&text.to_lowercase()),
        MatchMode::AllWords => text
            .split_whitespace()
            .map(str::to_lowercase)
            .all(|word| hay.contains(&word)),
    }
}

/// Shelf key for virtual projects (#34). Same rules as `browser-extension/virtual-projects.js`.
pub fn canonical_key(title: &str) -> String {
    let trimmed = title.trim().to_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut slashed = String::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' {
            while slashed.ends_with(' ') {
                slashed.pop();
            }
            slashed.push('/');
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        slashed.push(chars[i]);
        i += 1;
    }
    slashed.split_whitespace().collect::<Vec<_>>().join("-")
}

fn project_titles(rows: &[Value]) -> std::collections::HashMap<String, String> {
    let mut titles = std::collections::HashMap::new();
    for item in rows {
        if item["type"].as_str() != Some("project") {
            continue;
        }
        if let Some(id) = item["id"].as_str() {
            titles.insert(
                id.to_string(),
                item["title"].as_str().unwrap_or("").to_string(),
            );
        }
    }
    titles
}

fn substring_only(text: &str) -> bool {
    fts_tokens(text).is_empty()
}

pub(crate) fn fts_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Quoted prefix terms. User punctuation never reaches MATCH, so `"`, `*`, `-`, `:`, and
/// `AND` cannot become FTS syntax.
pub(crate) fn fts_match(text: &str) -> Option<String> {
    let tokens = fts_tokens(text);
    if tokens.is_empty() {
        return None;
    }
    Some(
        tokens
            .into_iter()
            .map(|token| format!("\"{}\"*", token.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND "),
    )
}

fn sort_plain(rows: &mut [Value], sort: Sort) {
    rows.sort_by(|a, b| pin_then(a, b, sort));
}

fn sort_ranked(
    rows: &mut [Value],
    query: &SearchQuery,
    scores: &std::collections::HashMap<String, f64>,
) {
    rows.sort_by(|a, b| {
        let id = |item: &Value| item["id"].as_str().unwrap_or("").to_string();
        let score = |item: &Value| scores.get(&id(item)).copied();
        match (score(a), score(b)) {
            (Some(left), Some(right)) => left
                .partial_cmp(&right)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| pin_then(a, b, query.sort)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => pin_then(a, b, query.sort),
        }
    });
}

fn pin_then(a: &Value, b: &Value, sort: Sort) -> std::cmp::Ordering {
    let pinned = |item: &Value| item["pinned"].as_bool().unwrap_or(false);
    pinned(b).cmp(&pinned(a)).then_with(|| match sort {
        Sort::Alpha => fold_title(a["title"].as_str().unwrap_or(""))
            .cmp(&fold_title(b["title"].as_str().unwrap_or("")))
            .then_with(|| {
                a["title"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .cmp(&b["title"].as_str().unwrap_or("").to_lowercase())
            })
            .then_with(|| {
                b["updated"]
                    .as_i64()
                    .unwrap_or(0)
                    .cmp(&a["updated"].as_i64().unwrap_or(0))
            }),
        Sort::Recent => b["updated"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["updated"].as_i64().unwrap_or(0)),
    })
}

/// Dictionary order for titles. Code-unit order puts “Éclair” after “Zebra”; folding the
/// accent keeps it with E, matching the window collator.
fn fold_title(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => {
                'a'
            }
            'Ç' | 'ç' => 'c',
            'È' | 'É' | 'Ê' | 'Ë' | 'è' | 'é' | 'ê' | 'ë' => 'e',
            'Ì' | 'Í' | 'Î' | 'Ï' | 'ì' | 'í' | 'î' | 'ï' => 'i',
            'Ñ' | 'ñ' => 'n',
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => {
                'o'
            }
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'ù' | 'ú' | 'û' | 'ü' => 'u',
            'Ý' | 'ý' | 'ÿ' => 'y',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}

fn haystack_in(
    item: &Value,
    include_folder: bool,
    projects: Option<&std::collections::HashMap<String, String>>,
) -> String {
    let tags = item["tags"]
        .as_array()
        .map(|tags| {
            tags.iter()
                .filter_map(|tag| tag.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let folder = if include_folder {
        item["folder"].as_str().unwrap_or_default()
    } else {
        ""
    };
    let title = item["title"].as_str().unwrap_or_default();
    let mut shelf = String::new();
    if item["type"].as_str() == Some("project") {
        let key = canonical_key(title);
        if !key.is_empty() {
            shelf.push(' ');
            shelf.push_str(&key);
        }
    } else if let Some(projects) = projects {
        if let Some(project_id) = item["projectId"].as_str() {
            if let Some(project_title) = projects.get(project_id) {
                shelf.push(' ');
                shelf.push_str(project_title);
                let key = canonical_key(project_title);
                if !key.is_empty() {
                    shelf.push(' ');
                    shelf.push_str(&key);
                }
            }
        }
    }
    format!(
        "{} {} {} {} {} {} {}",
        title,
        item["note"].as_str().unwrap_or_default(),
        item["url"].as_str().unwrap_or_default(),
        item["provider"].as_str().unwrap_or_default(),
        tags,
        folder,
        shelf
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
    sync_item(&tx, item_id)?;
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

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|hit| hit.id.as_str()).collect()
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.into(),
            limit: Some(20),
            ..SearchQuery::default()
        }
    }

    fn query_plan(conn: &Connection, sql: &str) -> String {
        let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        statement
            .query_map([], |row| row.get::<_, String>(3))
            .unwrap()
            .map(|row| row.unwrap())
            .collect::<Vec<_>>()
            .join(" | ")
    }

    fn fts_checked(conn: &Connection) -> bool {
        conn.query_row(
            "SELECT 1 FROM sqlite_temp_master WHERE type = 'table' AND name = 'fts_checked'",
            [],
            |_| Ok(true),
        )
        .optional()
        .unwrap()
        .unwrap_or(false)
    }

    /// The recent list `find("")` reads. Bound parameters are inlined so the plan helper can run it.
    const EMPTY_FIND_SQL: &str =
        "SELECT id, type, title, provider, url, note, pinned, updated, project_id
         FROM items
         WHERE ('' = '' OR provider = '') AND ('' = '' OR type = '')
         ORDER BY pinned DESC, updated DESC, id ASC
         LIMIT 30";

    /// First test: FTS5 has to be in the bundled SQLite `rusqlite` ships, or nothing below can run.
    #[test]
    fn fts5_is_compiled_into_the_bundled_sqlite() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE VIRTUAL TABLE fts5_probe USING fts5(body);")
            .expect("FTS5 is not compiled into the bundled SQLite");
        conn.execute("INSERT INTO fts5_probe (body) VALUES ('orbiter')", [])
            .unwrap();
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM fts5_probe WHERE fts5_probe MATCH 'orbiter'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, 1);
    }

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
        assert_eq!(search_text(&conn, "camera", None, 10).unwrap().len(), 1);
        assert_eq!(search_text(&conn, "lens", None, 10).unwrap().len(), 1);
        assert_eq!(search_text(&conn, "follow-up", None, 10).unwrap().len(), 1);
        assert!(search_text(&conn, "session=nope", None, 10)
            .unwrap()
            .is_empty());
        assert!(search_text(&conn, "secret transcript", None, 10)
            .unwrap()
            .is_empty());
        assert!(search_text(&conn, "secret/checkout", None, 10)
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
        // #396: what Link's Bots chip asks for. A bot is a project tagged `bot`, with or without words.
        assert!(find(&conn, "", None, Some("bot"), 30).unwrap().is_empty());
        tag(&conn, "b", &["bot".into()], "add").unwrap();
        for text in ["", "robot"] {
            let bots = find(&conn, text, None, Some("bot"), 30).unwrap();
            assert_eq!(bots.len(), 1, "bots for {text:?}");
            assert_eq!(bots[0]["id"], "b");
        }
        // The route's Projects still lists a bot; only the window's own list leaves it out.
        assert_eq!(find(&conn, "", None, Some("project"), 30).unwrap().len(), 1);
        // #395: a chip's number is what choosing it lists, with the other filter still applied.
        let open = facets(&conn, "", None, None).unwrap();
        assert_eq!(
            open["type"],
            json!({"all": 3, "chat": 2, "project": 1, "bot": 1})
        );
        assert_eq!(
            open["provider"],
            json!({"all": 3, "chatgpt": 1, "claude": 1, "grok": 1})
        );
        let narrowed = facets(&conn, "robot", Some("claude"), Some("project")).unwrap();
        assert_eq!(
            narrowed["type"],
            json!({"all": 1, "chat": 1, "project": 0, "bot": 0})
        );
        assert_eq!(narrowed["provider"], json!({"all": 1, "chatgpt": 1}));
    }

    /// What the popup asks for on every open: an empty query, thirty rows. The old path built the
    /// whole index first. Timing is printed; the plan is what stops a full scan from returning.
    #[test]
    fn an_empty_search_of_a_long_history_stays_within_the_popup_budget() {
        use std::time::Instant;
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &json!({ "items": [], "settings": {} }), &[]).unwrap();
        let count: i64 = 10_000;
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
        ensure_search(&conn).unwrap();

        let plan = query_plan(&conn, EMPTY_FIND_SQL);
        assert!(
            !plan.contains("items_fts"),
            "empty find of a long history planned as {plan}"
        );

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
        // macOS Intel CI has taken 122ms for this find. 2000ms still fails a rebuild of items_fts.
        assert!(
            open_ms < 2_000,
            "empty find of {count} chats took {open_ms}ms; the popup waits on this before it can draw"
        );
    }

    fn seed_search(conn: &Connection) {
        store::save_window(
            conn,
            &json!({
                "items": [
                    {"id":"url","type":"chat","title":"Link only","provider":"claude","url":"https://claude.ai/chat/unique-url-token","note":"","pinned":false,"updated":1},
                    {"id":"prov","type":"chat","title":"Service only","provider":"grok","url":"https://grok.com/c/prov","note":"","pinned":false,"updated":2},
                    {"id":"title","type":"chat","title":"Orbital camera","provider":"chatgpt","url":"https://chatgpt.com/c/title","note":"","pinned":false,"updated":3},
                    {"id":"note","type":"chat","title":"Notes row","provider":"gemini","url":"https://gemini.google.com/app/note","note":"lens choice","pinned":false,"updated":4},
                    {"id":"tag","type":"chat","title":"Tagged row","provider":"copilot","url":"https://copilot.com/chat/tag","note":"","pinned":false,"updated":5},
                    {"id":"sub","type":"chat","title":"Firmware","provider":"claude","url":"https://claude.ai/chat/sub","note":"","pinned":false,"updated":6},
                    {"id":"claude-chat","type":"chat","title":"Robot Camera","provider":"claude","url":"https://claude.ai/chat/claude-chat","note":"Panoramic","pinned":false,"updated":7},
                    {"id":"codex-project","type":"project","title":"Robot firmware","provider":"codex","url":"","note":"Camera driver","pinned":true,"updated":8,"folder":"/tmp/robot-lab"}
                ]
            }),
            &[],
        )
        .unwrap();
        tag(conn, "tag", &["follow-up".into()], "add").unwrap();
    }

    #[test]
    fn search_covers_url_provider_title_notes_tags_substring_and_filters() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        seed_search(&conn);

        assert_eq!(
            ids(&search(&conn, &query("unique-url-token")).unwrap()),
            ["url"]
        );
        assert_eq!(ids(&search(&conn, &query("grok")).unwrap()), ["prov"]);
        assert_eq!(ids(&search(&conn, &query("orbital")).unwrap()), ["title"]);
        assert_eq!(ids(&search(&conn, &query("lens")).unwrap()), ["note"]);
        assert_eq!(ids(&search(&conn, &query("follow-up")).unwrap()), ["tag"]);
        assert_eq!(
            ids(&search(&conn, &query("noram")).unwrap()),
            ["claude-chat"]
        );

        let claude = search(
            &conn,
            &SearchQuery {
                text: "robot".into(),
                provider: Some("claude".into()),
                kind: Some("chat".into()),
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        assert_eq!(ids(&claude), ["claude-chat"]);

        let folder = search(
            &conn,
            &SearchQuery {
                text: "robot-lab".into(),
                include_folder: true,
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        assert_eq!(ids(&folder), ["codex-project"]);
        assert!(search(&conn, &query("robot-lab")).unwrap().is_empty());

        let substring = search(
            &conn,
            &SearchQuery {
                text: "robot camera".into(),
                mode: MatchMode::Substring,
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        assert_eq!(ids(&substring), ["claude-chat"]);
        let found = search(&conn, &query("robot camera")).unwrap();
        let mut words = ids(&found);
        words.sort();
        assert_eq!(words, ["claude-chat", "codex-project"]);
    }

    #[test]
    fn bm25_ranks_title_then_tags_then_note_then_pinned_then_recent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"note","type":"chat","title":"Plain note","provider":"claude","url":"https://claude.ai/chat/note","note":"zephyr notes","pinned":false,"updated":30},
                    {"id":"tag","type":"chat","title":"Plain tag","provider":"claude","url":"https://claude.ai/chat/tag","note":"","pinned":false,"updated":20},
                    {"id":"title","type":"chat","title":"Zephyr title","provider":"claude","url":"https://claude.ai/chat/title","note":"","pinned":false,"updated":10},
                    {"id":"older","type":"chat","title":"Zephyr","provider":"claude","url":"https://claude.ai/chat/older","note":"","pinned":false,"updated":1},
                    {"id":"newer","type":"chat","title":"Zephyr","provider":"claude","url":"https://claude.ai/chat/newer","note":"","pinned":false,"updated":40},
                    {"id":"pin","type":"chat","title":"Zephyr","provider":"claude","url":"https://claude.ai/chat/pin","note":"","pinned":true,"updated":2}
                ]
            }),
            &[],
        )
        .unwrap();
        tag(&conn, "tag", &["zephyr".into()], "add").unwrap();

        let ranked = search(&conn, &query("zephyr")).unwrap();
        let order = ids(&ranked);
        let title = order.iter().position(|id| *id == "title").unwrap();
        let tag = order.iter().position(|id| *id == "tag").unwrap();
        let note = order.iter().position(|id| *id == "note").unwrap();
        assert!(title < tag && tag < note, "{order:?}");
        let score = |id: &str| {
            ranked
                .iter()
                .find(|hit| hit.id == id)
                .and_then(|hit| hit.score)
                .unwrap()
        };
        assert!(score("title") < score("tag") && score("tag") < score("note"));

        let titled: Vec<_> = ranked
            .iter()
            .filter(|hit| matches!(hit.id.as_str(), "title" | "older" | "newer" | "pin"))
            .map(|hit| hit.id.as_str())
            .collect();
        assert_eq!(titled[0], "pin", "{titled:?}");
        let newer = titled.iter().position(|id| *id == "newer").unwrap();
        let older = titled.iter().position(|id| *id == "older").unwrap();
        assert!(newer < older, "{titled:?}");
    }

    #[test]
    fn rename_reimport_delete_tag_restore_and_malformed_queries_stay_consistent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [{
                    "id": "one",
                    "type": "chat",
                    "title": "Old name",
                    "provider": "claude",
                    "url": "https://claude.ai/chat/one",
                    "note": "",
                    "pinned": false,
                    "updated": 10
                }]
            }),
            &[],
        )
        .unwrap();
        assert_eq!(ids(&search(&conn, &query("Old")).unwrap()), ["one"]);

        store::set_provider_title(&conn, "one", "Renamed title").unwrap();
        assert!(search(&conn, &query("Old")).unwrap().is_empty());
        assert_eq!(ids(&search(&conn, &query("Renamed")).unwrap()), ["one"]);

        store::save_import(
            &conn,
            &[json!({
                "id": "one",
                "type": "chat",
                "title": "Imported again",
                "provider": "claude",
                "url": "https://claude.ai/chat/one",
                "updated": 9_999_999_999_999i64
            })],
            &[],
        )
        .unwrap();
        assert!(search(&conn, &query("Renamed")).unwrap().is_empty());
        assert_eq!(ids(&search(&conn, &query("Imported")).unwrap()), ["one"]);

        tag(&conn, "one", &["later".into()], "add").unwrap();
        assert_eq!(ids(&search(&conn, &query("later")).unwrap()), ["one"]);
        tag(&conn, "one", &["later".into()], "remove").unwrap();
        assert!(search(&conn, &query("later")).unwrap().is_empty());

        store::save_window(&conn, &json!({ "items": [] }), &["one".into()]).unwrap();
        assert!(search(&conn, &query("Imported")).unwrap().is_empty());

        store::save_window(
            &conn,
            &json!({
                "items": [{
                    "id": "restored",
                    "type": "chat",
                    "title": "Backup restore",
                    "provider": "claude",
                    "url": "https://claude.ai/chat/restored",
                    "note": "kept locally",
                    "tags": ["archive"],
                    "pinned": false,
                    "updated": 30
                }]
            }),
            &[],
        )
        .unwrap();
        assert_eq!(ids(&search(&conn, &query("Backup")).unwrap()), ["restored"]);
        assert_eq!(
            ids(&search(&conn, &query("archive")).unwrap()),
            ["restored"]
        );

        conn.execute(
            "UPDATE items SET title = 'Drifted title' WHERE id = 'restored'",
            [],
        )
        .unwrap();
        // A rename that never reached items_fts is invisible to a row count. Dropping the
        // per-connection check forces the next search to compare indexed text and rebuild.
        conn.execute_batch("DROP TABLE IF EXISTS fts_checked")
            .unwrap();
        assert_eq!(
            ids(&search(&conn, &query("Drifted")).unwrap()),
            ["restored"]
        );
        assert!(search(&conn, &query("Backup")).unwrap().is_empty());

        for bad in ["\"", "AND", "*", "-", ":", "\"AND\" * - :"] {
            search(&conn, &query(bad)).unwrap();
            search(
                &conn,
                &SearchQuery {
                    text: bad.into(),
                    mode: MatchMode::Substring,
                    limit: Some(20),
                    ..SearchQuery::default()
                },
            )
            .unwrap();
        }
    }

    /// Run with `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored --nocapture benchmark_fts`.
    #[test]
    #[ignore]
    fn benchmark_fts_search_at_1k_10k_100k() {
        use std::time::Instant;
        for count in [1_000i64, 10_000, 100_000] {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(
                "CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);",
            )
            .unwrap();
            store::save_window(&conn, &json!({ "items": [], "settings": {} }), &[]).unwrap();
            let tx = conn.unchecked_transaction().unwrap();
            for index in 0..count {
                tx.execute(
                    "INSERT INTO items (
                        id, type, title, provider, url, folder, note, pinned, updated, project_id,
                        title_edited_by_user, missing_since, origin
                     ) VALUES (?1, 'chat', ?2, 'claude', ?3, '', ?4, 0, ?5, '', 0, NULL, 'import')",
                    params![
                        format!("id-{index}"),
                        if index % 50 == 0 {
                            format!("Thread {index} camera")
                        } else {
                            format!("Thread {index}")
                        },
                        format!("https://claude.ai/chat/{index}"),
                        format!("note {index}"),
                        index,
                    ],
                )
                .unwrap();
            }
            tx.commit().unwrap();
            let built = Instant::now();
            ensure_search(&conn).unwrap();
            let build_ms = built.elapsed().as_millis();
            let _ = search(&conn, &query("camera")).unwrap();
            let started = Instant::now();
            let hits = search(&conn, &query("camera")).unwrap();
            let ms = started.elapsed().as_millis();
            assert_eq!(hits.len(), 20.min((count as usize).div_ceil(50)));
            eprintln!(
                "fts search {count} threads: {ms}ms, hits {}, rebuild {build_ms}ms",
                hits.len()
            );
        }
    }

    #[test]
    fn bulk_import_does_not_scan_fts_for_each_new_row() {
        use std::time::Instant;
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &json!({ "items": [], "settings": {} }), &[]).unwrap();
        let seeded: Vec<Value> = (0..200)
            .map(|index| {
                json!({
                    "id": format!("seed-{index}"),
                    "type": "chat",
                    "title": format!("Seed {index}"),
                    "provider": "claude",
                    "url": format!("https://claude.ai/chat/seed-{index}"),
                    "note": "",
                    "pinned": false,
                    "updated": index + 1
                })
            })
            .collect();
        store::save_import(&conn, &seeded, &[]).unwrap();
        let fts_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_before, 200);

        // `id` is UNINDEXED. A missing drop looks the id up in the map and leaves items_fts alone.
        let map_plan = query_plan(
            &conn,
            "SELECT fts_rowid FROM items_fts_map WHERE id = 'missing-0'",
        );
        assert!(
            map_plan.contains("SEARCH items_fts_map") && !map_plan.contains("SCAN items_fts"),
            "missing-id lookup did not use the FTS map: {map_plan}"
        );
        let started = Instant::now();
        for index in 0..2_000 {
            drop_item(&conn, &format!("missing-{index}")).unwrap();
        }
        let missing_ms = started.elapsed().as_millis();
        let fts_after_missing: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        let map_after_missing: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts_map", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_after_missing, fts_before);
        assert_eq!(map_after_missing, fts_before);
        // macOS Intel CI has taken 389ms for this loop. 2000ms still fails an O(n²) FTS scan.
        assert!(
            missing_ms < 2_000,
            "dropping 2000 ids that are not in the FTS map took {missing_ms}ms"
        );

        let items: Vec<Value> = (0..2_000)
            .map(|index| {
                json!({
                    "id": format!("bulk-{index}"),
                    "type": "chat",
                    "title": format!("Bulk {index}"),
                    "provider": "claude",
                    "url": format!("https://claude.ai/chat/bulk-{index}"),
                    "note": "",
                    "pinned": false,
                    "updated": index + 1
                })
            })
            .collect();
        store::save_import(&conn, &items, &[]).unwrap();
        let fts_after_import: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        let map_after_import: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts_map", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_after_import, 2_200);
        assert_eq!(map_after_import, 2_200);
        assert_eq!(
            ids(&search(&conn, &query("Bulk 1999")).unwrap()),
            ["bulk-1999"]
        );
        store::save_import(&conn, &[], &["bulk-1999".into()]).unwrap();
        assert!(search(&conn, &query("Bulk 1999")).unwrap().is_empty());
        let fts_after_drop: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_after_drop, 2_199);
    }

    #[test]
    fn prefix_hits_keep_substring_and_folder_matches() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"prefix","type":"chat","title":"mera","provider":"claude","url":"https://claude.ai/chat/prefix","note":"","pinned":false,"updated":2},
                    {"id":"mid","type":"chat","title":"XcameraY","provider":"claude","url":"https://claude.ai/chat/mid","note":"","pinned":false,"updated":1},
                    {"id":"folder","type":"project","title":"Unrelated","provider":"codex","url":"","folder":"/tmp/robot-lab","note":"","pinned":false,"updated":3},
                    {"id":"named","type":"chat","title":"robot-lab notes","provider":"claude","url":"https://claude.ai/chat/named","note":"","pinned":false,"updated":4}
                ]
            }),
            &[],
        )
        .unwrap();
        let mid_hits = search(&conn, &query("mera")).unwrap();
        let mut mid = ids(&mid_hits);
        mid.sort();
        assert_eq!(mid, ["mid", "prefix"]);
        let folder = search(
            &conn,
            &SearchQuery {
                text: "robot-lab".into(),
                include_folder: true,
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        let mut folder_ids = ids(&folder);
        folder_ids.sort();
        assert_eq!(folder_ids, ["folder", "named"]);
    }

    #[test]
    fn empty_find_does_not_recheck_the_fts_index() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(&conn, &json!({ "items": [], "settings": {} }), &[]).unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        for index in 0..10_000 {
            tx.execute(
                "INSERT INTO items (
                    id, type, title, provider, url, folder, note, pinned, updated, project_id,
                    title_edited_by_user, missing_since, origin
                 ) VALUES (?1, 'chat', ?2, 'claude', ?3, '', '', 0, ?4, '', 0, NULL, 'import')",
                params![
                    format!("id-{index}"),
                    format!("Chat {index}"),
                    format!("https://claude.ai/chat/{index}"),
                    index,
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        ensure_search(&conn).unwrap();
        let fts_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_before, 10_000);

        let plan = query_plan(&conn, EMPTY_FIND_SQL);
        assert!(
            !plan.contains("items_fts"),
            "empty find planned against the FTS index: {plan}"
        );

        // Drop the per-connection mark so a recheck would compare indexed text, then drift a
        // title that never reached items_fts. Empty find reads `items` and must leave FTS stale.
        conn.execute_batch("DROP TABLE IF EXISTS fts_checked")
            .unwrap();
        conn.execute(
            "UPDATE items SET title = 'Drifted empty find' WHERE id = 'id-9999'",
            [],
        )
        .unwrap();

        let found = find(&conn, "", None, None, 30).unwrap();
        assert_eq!(found.len(), 30);
        assert_eq!(found[0]["id"], "id-9999");
        assert_eq!(found[0]["title"], "Drifted empty find");
        let fts_title: String = conn
            .query_row(
                "SELECT title FROM items_fts WHERE id = 'id-9999'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            fts_title, "Chat 9999",
            "empty find rechecked or rebuilt the FTS index"
        );
        assert!(
            !fts_checked(&conn),
            "empty find ran the FTS integrity check and marked the connection"
        );
        let fts_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM items_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts_after, fts_before);
        assert_eq!(super::count(&conn).unwrap(), 10_000);
    }

    #[test]
    fn alphabetical_sort_applies_to_ranked_hits() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"zebra","type":"chat","title":"Zebra camera","provider":"claude","url":"https://claude.ai/chat/zebra","note":"","pinned":false,"updated":20},
                    {"id":"alpha","type":"chat","title":"Alpha camera","provider":"claude","url":"https://claude.ai/chat/alpha","note":"","pinned":false,"updated":10}
                ]
            }),
            &[],
        )
        .unwrap();
        let recent = search(&conn, &query("camera")).unwrap();
        assert_eq!(ids(&recent), ["zebra", "alpha"]);
        let alpha = search(
            &conn,
            &SearchQuery {
                text: "camera".into(),
                sort: Sort::Alpha,
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        assert_eq!(ids(&alpha), ["alpha", "zebra"]);
    }

    #[test]
    fn alphabetical_sort_keeps_accents_with_their_letter() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"zebra","type":"chat","title":"Zebra","provider":"claude","url":"https://claude.ai/chat/zebra","note":"","pinned":false,"updated":1},
                    {"id":"eclair","type":"chat","title":"Éclair","provider":"claude","url":"https://claude.ai/chat/eclair","note":"","pinned":false,"updated":2},
                    {"id":"echo","type":"chat","title":"echo","provider":"claude","url":"https://claude.ai/chat/echo","note":"","pinned":false,"updated":3}
                ]
            }),
            &[],
        )
        .unwrap();
        let alpha = search(
            &conn,
            &SearchQuery {
                text: String::new(),
                sort: Sort::Alpha,
                limit: Some(20),
                ..SearchQuery::default()
            },
        )
        .unwrap();
        let titles: Vec<_> = alpha
            .iter()
            .map(|hit| hit.item["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["echo", "Éclair", "Zebra"]);
    }

    #[test]
    fn canonical_key_keeps_leading_dot_shelves_and_slash_paths() {
        assert_eq!(canonical_key("  .Inbox  "), ".inbox");
        assert_eq!(canonical_key(".inbox"), ".inbox");
        assert_eq!(canonical_key("Inbox"), "inbox");
        assert_eq!(canonical_key("RD / Tekt / Arkitype"), "rd/tekt/arkitype");
        assert_eq!(canonical_key("rd/tekt/arkitype"), "rd/tekt/arkitype");
        assert_eq!(canonical_key("Mini bot firmware"), "mini-bot-firmware");
        assert_eq!(canonical_key(""), "");
    }

    #[test]
    fn find_lists_chats_filed_under_a_matching_project_name() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"claude-inbox","type":"project","title":".inbox","provider":"claude","url":"https://claude.ai/project/inbox","note":"","pinned":false,"updated":2},
                    {"id":"chatgpt-inbox","type":"project","title":".Inbox","provider":"chatgpt","url":"https://chatgpt.com/g/g-p-inbox/project","note":"","pinned":false,"updated":3},
                    {"id":"plain-inbox","type":"project","title":"Inbox","provider":"claude","url":"https://claude.ai/project/plain","note":"","pinned":false,"updated":1},
                    {"id":"c1","type":"chat","title":"Standup notes","provider":"claude","url":"https://claude.ai/chat/c1","note":"","pinned":false,"updated":4,"projectId":"claude-inbox"},
                    {"id":"c2","type":"chat","title":"Vendor mail","provider":"chatgpt","url":"https://chatgpt.com/c/c2","note":"","pinned":false,"updated":5,"projectId":"chatgpt-inbox"},
                    {"id":"c3","type":"chat","title":"Unrelated","provider":"claude","url":"https://claude.ai/chat/c3","note":"","pinned":false,"updated":6,"projectId":"plain-inbox"}
                ]
            }),
            &[],
        )
        .unwrap();
        let found = find(&conn, ".inbox", None, None, 30).unwrap();
        let ids: Vec<_> = found
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert!(ids.contains(&"claude-inbox"), "{ids:?}");
        assert!(ids.contains(&"chatgpt-inbox"), "{ids:?}");
        assert!(ids.contains(&"c1"), "{ids:?}");
        assert!(ids.contains(&"c2"), "{ids:?}");
        assert!(
            !ids.contains(&"c3"),
            "Inbox must not pull .inbox chats: {ids:?}"
        );
        assert!(!ids.contains(&"plain-inbox"), "{ids:?}");
        let chats = find(&conn, ".inbox", None, Some("chat"), 30).unwrap();
        let chat_ids: Vec<_> = chats
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(chat_ids.len(), 2, "{chat_ids:?}");
        assert!(chat_ids.contains(&"c1") && chat_ids.contains(&"c2"));
    }
}
