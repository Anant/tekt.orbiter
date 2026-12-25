//! L0 index export and JSON restore.
//!
//! Markdown, CSV and JSON carry titles, links, notes, tags, pins and accounts. Message text
//! is not in the workspace document, so it cannot leave with a backup. Restore merges by id,
//! then by provider, URL and account. A row the backup does not mention stays. Two accounts
//! that share a URL stay two rows.

use crate::store;
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const FORMAT: &str = "orbiter-backup";
const VERSION: i64 = 1;

#[cfg(test)]
fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

fn account_of(item: &Value) -> String {
    store::account_key(&item["accountId"])
}

fn tags_of(item: &Value) -> Vec<String> {
    item.get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn items_of(document: &Value) -> Vec<Value> {
    document
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn csv_cell(value: &str) -> String {
    // A spreadsheet runs a cell that opens like a formula, and a title can come from a shared project.
    let guarded;
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        guarded = format!("'{value}");
        guarded.as_str()
    } else {
        value
    };
    if value.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn markdown_text(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if matches!(
            ch,
            '\\' | '`'
                | '*'
                | '_'
                | '{'
                | '}'
                | '['
                | ']'
                | '('
                | ')'
                | '#'
                | '+'
                | '-'
                | '.'
                | '!'
                | '|'
                | '<'
                | '>'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn iso(updated: i64) -> String {
    if updated <= 0 {
        return String::new();
    }
    // Keep the stamp numeric in tests that do not care about the calendar; ISO is for people.
    let secs = updated / 1000;
    let millis = updated % 1000;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Days since Unix epoch to a civil date. From Howard Hinnant's public-domain algorithm.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

fn portable_item(item: &Value) -> Value {
    let mut row = json!({
        "id": text(&item["id"]),
        "type": if item["type"] == "project" { "project" } else { "chat" },
        "title": text(&item["title"]),
        "provider": text(&item["provider"]),
        "url": text(&item["url"]),
        "folder": text(&item["folder"]),
        "note": text(&item["note"]),
        "pinned": item["pinned"].as_bool().unwrap_or(false),
        "updated": item["updated"].as_i64().unwrap_or(0),
        "projectId": text(&item["projectId"]),
        "tags": tags_of(item),
        "accountId": account_of(item),
    });
    if let Some(origin) = item["origin"].as_str().filter(|origin| !origin.is_empty()) {
        row["origin"] = json!(origin);
    }
    if item["titleEditedByUser"].as_bool() == Some(true) {
        row["titleEditedByUser"] = json!(true);
    }
    if let Some(missing) = item["missingSince"].as_i64() {
        row["missingSince"] = json!(missing);
    }
    row
}

pub fn export_json(document: &Value, exported_at: i64) -> Result<String, String> {
    let items: Vec<Value> = items_of(document).iter().map(portable_item).collect();
    let settings = document
        .get("settings")
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    serde_json::to_string_pretty(&json!({
        "format": FORMAT,
        "version": VERSION,
        "exportedAt": exported_at,
        "items": items,
        "settings": settings,
    }))
    .map(|body| format!("{body}\n"))
    .map_err(|e| e.to_string())
}

pub fn export_csv(document: &Value) -> String {
    let mut lines = vec![
        "id,type,title,provider,url,folder,note,pinned,updated,updatedIso,projectId,accountId,tags"
            .to_string(),
    ];
    for item in items_of(document) {
        let updated = item["updated"].as_i64().unwrap_or(0);
        lines.push(
            [
                csv_cell(&text(&item["id"])),
                csv_cell(if item["type"] == "project" {
                    "project"
                } else {
                    "chat"
                }),
                csv_cell(&text(&item["title"])),
                csv_cell(&text(&item["provider"])),
                csv_cell(&text(&item["url"])),
                csv_cell(&text(&item["folder"])),
                csv_cell(&text(&item["note"])),
                csv_cell(if item["pinned"].as_bool().unwrap_or(false) {
                    "true"
                } else {
                    "false"
                }),
                csv_cell(&updated.to_string()),
                csv_cell(&iso(updated)),
                csv_cell(&text(&item["projectId"])),
                csv_cell(&account_of(&item)),
                csv_cell(&tags_of(&item).join("|")),
            ]
            .join(","),
        );
    }
    format!("{}\n", lines.join("\n"))
}

pub fn export_markdown(document: &Value, exported_at: i64) -> String {
    let items = items_of(document);
    let mut projects: HashMap<String, String> = HashMap::new();
    for item in &items {
        if item["type"] == "project" {
            projects.insert(text(&item["id"]), text(&item["title"]));
        }
    }
    let mut providers: Vec<String> = items
        .iter()
        .map(|item| {
            let provider = text(&item["provider"]);
            if provider.is_empty() {
                "unknown".into()
            } else {
                provider
            }
        })
        .collect();
    providers.sort();
    providers.dedup();
    let stamp = iso(exported_at);
    let mut lines = vec![
        "# Orbiter index".into(),
        String::new(),
        format!(
            "Exported {}. Titles, links, notes and tags. Message text is not included.",
            if stamp.is_empty() {
                exported_at.to_string()
            } else {
                stamp
            }
        ),
        String::new(),
    ];
    if items.is_empty() {
        lines.push("No saved chats or projects.".into());
        lines.push(String::new());
        return lines.join("\n");
    }
    for provider in providers {
        lines.push(format!("## {}", markdown_text(&provider)));
        lines.push(String::new());
        for kind in ["project", "chat"] {
            let group: Vec<&Value> = items
                .iter()
                .filter(|item| {
                    let item_kind = if item["type"] == "project" {
                        "project"
                    } else {
                        "chat"
                    };
                    let item_provider = {
                        let value = text(&item["provider"]);
                        if value.is_empty() {
                            "unknown".into()
                        } else {
                            value
                        }
                    };
                    item_kind == kind && item_provider == provider
                })
                .collect();
            if group.is_empty() {
                continue;
            }
            lines.push(format!(
                "### {}",
                if kind == "project" {
                    "Projects"
                } else {
                    "Chats"
                }
            ));
            lines.push(String::new());
            for item in group {
                let title = markdown_text(&text(&item["title"]));
                let title = if title.is_empty() {
                    text(&item["id"])
                } else {
                    title
                };
                let url = text(&item["url"]);
                let link = if url.is_empty() {
                    title
                } else {
                    format!("[{title}]({})", url.replace('(', "%28").replace(')', "%29"))
                };
                let mut bits = vec![link];
                if item["pinned"].as_bool().unwrap_or(false) {
                    bits.push("pinned".into());
                }
                let account = account_of(item);
                if !account.is_empty() {
                    bits.push(format!("account `{account}`"));
                }
                if kind == "chat" {
                    let project_id = text(&item["projectId"]);
                    if !project_id.is_empty() {
                        let parent = projects.get(&project_id).cloned().unwrap_or(project_id);
                        bits.push(format!("project {}", markdown_text(&parent)));
                    }
                }
                let stamp = iso(item["updated"].as_i64().unwrap_or(0));
                if !stamp.is_empty() {
                    bits.push(stamp);
                }
                lines.push(format!("- {}", bits.join(" · ")));
                let note = text(&item["note"]);
                if !note.is_empty() {
                    lines.push(format!("  - Note: {}", markdown_text(&note)));
                }
                let tags = tags_of(item);
                if !tags.is_empty() {
                    lines.push(format!(
                        "  - Tags: {}",
                        tags.iter()
                            .map(|tag| markdown_text(tag))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                let folder = text(&item["folder"]);
                if !folder.is_empty() {
                    lines.push(format!("  - Folder: {}", markdown_text(&folder)));
                }
            }
            lines.push(String::new());
        }
    }
    lines.join("\n")
}

pub fn export_index(
    document: &Value,
    format: &str,
    exported_at: i64,
) -> Result<(String, String), String> {
    match format {
        "csv" => Ok(("orbiter-index.csv".into(), export_csv(document))),
        "markdown" | "md" => Ok((
            "orbiter-index.md".into(),
            export_markdown(document, exported_at),
        )),
        "json" => Ok((
            "orbiter-backup.json".into(),
            export_json(document, exported_at)?,
        )),
        _ => Err("Choose Markdown, CSV or JSON.".into()),
    }
}

pub fn parse_backup(raw: &str) -> Result<Value, String> {
    let data: Value =
        serde_json::from_str(raw).map_err(|_| "Choose an Orbiter backup.".to_string())?;
    if !data.get("items").and_then(Value::as_array).is_some() {
        return Err("Choose an Orbiter backup.".into());
    }
    if let Some(format) = data.get("format").and_then(Value::as_str) {
        if format != FORMAT {
            return Err("Choose an Orbiter backup.".into());
        }
    }
    Ok(data)
}

fn valid_item(item: &Value) -> Option<Value> {
    let id = item["id"].as_str().filter(|id| !id.is_empty())?;
    let title = item["title"].as_str()?;
    let provider = item["provider"].as_str()?;
    let url = item["url"].as_str()?;
    let kind = item["type"].as_str()?;
    if kind != "chat" && kind != "project" {
        return None;
    }
    if kind == "chat" && url.is_empty() {
        return None;
    }
    let mut tags = Vec::new();
    for tag in tags_of(item) {
        if tag.chars().count() > 40 || tag.chars().any(|c| c.is_control()) {
            continue;
        }
        if !tags.iter().any(|kept| kept == &tag) {
            tags.push(tag);
        }
    }
    Some(json!({
        "id": id,
        "type": kind,
        "title": title,
        "provider": provider,
        "url": url,
        "folder": text(&item["folder"]),
        "note": text(&item["note"]),
        "pinned": item["pinned"].as_bool().unwrap_or(false),
        "updated": item["updated"].as_i64().unwrap_or(0),
        "projectId": text(&item["projectId"]),
        "tags": tags,
        "accountId": account_of(item),
        "origin": item["origin"].as_str().unwrap_or("restore"),
        "titleEditedByUser": item["titleEditedByUser"].as_bool().unwrap_or(false),
        "missingSince": item["missingSince"].as_i64(),
    }))
}

fn same_identity(left: &Value, right: &Value) -> bool {
    if text(&left["id"]) == text(&right["id"]) && !text(&left["id"]).is_empty() {
        return true;
    }
    let left_kind = if left["type"] == "project" {
        "project"
    } else {
        "chat"
    };
    let right_kind = if right["type"] == "project" {
        "project"
    } else {
        "chat"
    };
    if left_kind != right_kind {
        return false;
    }
    if text(&left["provider"]) != text(&right["provider"]) {
        return false;
    }
    let left_url = text(&left["url"]);
    let right_url = text(&right["url"]);
    if left_url.is_empty() || left_url != right_url {
        return false;
    }
    account_of(left) == account_of(right)
}

fn load_rows(conn: &Connection) -> Result<Vec<Value>, String> {
    Ok(items_of(&store::load_value(conn)?))
}

fn write_tags(conn: &Connection, id: &str, tags: &[String]) -> Result<bool, String> {
    crate::index::ensure(conn)?;
    let mut added = false;
    for tag in tags {
        let changed = conn
            .execute(
                "INSERT INTO item_tags (item_id, tag) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                params![id, tag],
            )
            .map_err(|e| e.to_string())?;
        if changed > 0 {
            added = true;
        }
    }
    Ok(added)
}

fn insert_restored(conn: &Connection, item: &Value) -> Result<(), String> {
    let id = text(&item["id"]);
    conn.execute("DELETE FROM tombstones WHERE id = ?1", [&id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO items (
            id, type, title, provider, url, folder, note, pinned, updated, project_id,
            title_edited_by_user, missing_since, origin, account_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
            item["origin"].as_str().unwrap_or("restore"),
            account_of(item),
        ],
    )
    .map_err(|e| e.to_string())?;
    write_tags(conn, &id, &tags_of(item))?;
    crate::index::sync_item(conn, &id)
}

fn fill_existing(conn: &Connection, stored: &Value, incoming: &Value) -> Result<bool, String> {
    let id = text(&stored["id"]);
    let stored_account = account_of(stored);
    let incoming_account = account_of(incoming);
    if !stored_account.is_empty()
        && !incoming_account.is_empty()
        && stored_account != incoming_account
        && text(&stored["id"]) == text(&incoming["id"])
    {
        return Ok(false);
    }
    let note = {
        let current = text(&stored["note"]);
        if current.is_empty() {
            text(&incoming["note"])
        } else {
            current
        }
    };
    let folder = {
        let current = text(&stored["folder"]);
        if current.is_empty() {
            text(&incoming["folder"])
        } else {
            current
        }
    };
    let project = {
        let current = text(&stored["projectId"]);
        if current.is_empty() {
            text(&incoming["projectId"])
        } else {
            current
        }
    };
    let pinned = stored["pinned"].as_bool().unwrap_or(false)
        || incoming["pinned"].as_bool().unwrap_or(false);
    let account = if stored_account.is_empty() {
        incoming_account
    } else {
        stored_account
    };
    let changed = note != text(&stored["note"])
        || folder != text(&stored["folder"])
        || project != text(&stored["projectId"])
        || pinned != stored["pinned"].as_bool().unwrap_or(false)
        || account != account_of(stored);
    if changed {
        conn.execute(
            "UPDATE items SET note = ?1, folder = ?2, project_id = ?3, pinned = ?4, account_id = ?5 WHERE id = ?6",
            params![note, folder, project, pinned, account, id],
        )
        .map_err(|e| e.to_string())?;
    }
    let tags_added = write_tags(conn, &id, &tags_of(incoming))?;
    if changed || tags_added {
        crate::index::sync_item(conn, &id)?;
        return Ok(true);
    }
    Ok(false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReport {
    pub added: usize,
    pub filled: usize,
    pub kept: usize,
}

/// Validates the whole file, then merges. A refused file writes nothing.
pub fn restore(conn: &Connection, raw: &str) -> Result<RestoreReport, String> {
    let backup = parse_backup(raw)?;
    let incoming: Vec<Value> = backup["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(valid_item)
        .collect();
    if backup["items"]
        .as_array()
        .is_some_and(|items| !items.is_empty())
        && incoming.is_empty()
    {
        return Err("No valid chat or project entries were found.".into());
    }
    store::migrate(conn)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut live = load_rows(&tx)?;
    let mut remap: HashMap<String, String> = HashMap::new();
    let mut added = 0;
    let mut filled = 0;
    let apply = |tx: &Connection,
                 live: &mut Vec<Value>,
                 remap: &mut HashMap<String, String>,
                 added: &mut usize,
                 filled: &mut usize,
                 item: Value|
     -> Result<(), String> {
        // The backup's own id first: two saved chats can share a link and an account.
        let id = text(&item["id"]);
        let stored = live
            .iter()
            .find(|row| !id.is_empty() && text(&row["id"]) == id)
            .or_else(|| live.iter().find(|row| same_identity(row, &item)))
            .cloned();
        if let Some(stored) = stored {
            if item["type"] == "project" {
                remap.insert(text(&item["id"]), text(&stored["id"]));
            }
            if fill_existing(tx, &stored, &item)? {
                *filled += 1;
            }
            return Ok(());
        }
        if live.iter().any(|row| text(&row["id"]) == text(&item["id"])) {
            return Ok(());
        }
        insert_restored(tx, &item)?;
        if item["type"] == "project" {
            remap.insert(text(&item["id"]), text(&item["id"]));
        }
        live.push(item);
        *added += 1;
        Ok(())
    };
    for item in incoming.iter().filter(|item| item["type"] == "project") {
        apply(
            &tx,
            &mut live,
            &mut remap,
            &mut added,
            &mut filled,
            item.clone(),
        )?;
    }
    for item in incoming.iter().filter(|item| item["type"] != "project") {
        let mut chat = item.clone();
        let project = text(&chat["projectId"]);
        if let Some(mapped) = remap.get(&project) {
            chat["projectId"] = json!(mapped);
        }
        apply(&tx, &mut live, &mut remap, &mut added, &mut filled, chat)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    let kept = load_rows(conn)?.len().saturating_sub(added);
    Ok(RestoreReport {
        added,
        filled,
        kept,
    })
}

pub fn restore_notice(report: &RestoreReport) -> String {
    if report.added == 0 && report.filled == 0 {
        return "Restore complete. Existing entries were kept.".into();
    }
    let mut parts = Vec::new();
    if report.added > 0 {
        parts.push(format!("added {}", report.added));
    }
    if report.filled > 0 {
        parts.push(format!("filled {}", report.filled));
    }
    format!(
        "Restore complete. {}. Existing entries were kept.",
        parts.join(", ")
    )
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
        store::migrate(&conn).unwrap();
        (dir, conn)
    }

    fn chat(id: &str, account: &str, url: &str) -> Value {
        json!({
            "id": id,
            "type": "chat",
            "title": format!("Title {id}"),
            "provider": "claude",
            "url": url,
            "folder": "",
            "note": "",
            "pinned": false,
            "updated": 1_700_000_000_000i64,
            "projectId": "",
            "tags": [],
            "accountId": account,
        })
    }

    #[test]
    fn csv_and_markdown_escape_and_keep_unix_newlines() {
        let document = json!({
            "items": [{
                "id": "c1",
                "type": "chat",
                "title": "Quote \" and, comma",
                "provider": "claude",
                "url": "https://claude.ai/chat/c1",
                "folder": "",
                "note": "line\nbreak",
                "pinned": true,
                "updated": 1_700_000_000_000i64,
                "projectId": "p1",
                "tags": ["finance"],
                "accountId": "org-a",
            }, {
                "id": "p1",
                "type": "project",
                "title": "Plan *now*",
                "provider": "claude",
                "url": "https://claude.ai/project/p1",
                "folder": "/tmp/plan",
                "note": "",
                "pinned": false,
                "updated": 1_700_000_000_000i64,
                "projectId": "",
                "tags": [],
                "accountId": "org-a",
            }],
            "settings": {}
        });
        let csv = normalize_newlines(&export_csv(&document).replace('\n', "\r\n"));
        assert!(csv.contains("\"Quote \"\" and, comma\""));
        assert!(csv.contains("\"line\nbreak\""));
        assert!(csv.contains("org-a"));
        assert!(!csv.contains('\r'));
        let markdown = normalize_newlines(
            &export_markdown(&document, 1_700_000_000_000).replace('\n', "\r\n"),
        );
        assert!(markdown.contains("Plan \\*now\\*"));
        assert!(markdown.contains("account `org-a`"));
        assert!(markdown.contains("pinned"));
        assert!(!markdown.contains('\r'));
    }

    #[test]
    fn an_imported_title_is_text_in_a_spreadsheet_and_in_a_markdown_reader() {
        for opens in [
            "=HYPERLINK(\"https://x.test\")",
            "+1",
            "-1",
            "@SUM(A1)",
            "\tx",
        ] {
            assert!(csv_cell(opens).trim_start_matches('"').starts_with('\''));
        }
        assert_eq!(csv_cell("Plan = now"), "Plan = now");
        assert_eq!(csv_cell("=a,b"), "\"'=a,b\"");
        assert_eq!(markdown_text("<img src=x>"), "\\<img src=x\\>");
        let document = json!({ "items": [{
            "id": "c1", "type": "chat", "title": "Wiki", "provider": "claude",
            "url": "https://claude.ai/chat/a_(b)", "updated": 1, "tags": [],
        }], "settings": {} });
        assert!(export_markdown(&document, 1).contains("(https://claude.ai/chat/a_%28b%29)"));
    }

    #[test]
    fn json_export_keeps_account_note_tag_pin_and_time() {
        let document = json!({
            "items": [{
                "id": "c1",
                "type": "chat",
                "title": "Budget",
                "provider": "chatgpt",
                "url": "https://chatgpt.com/c/c1",
                "folder": "",
                "note": "ask later",
                "pinned": true,
                "updated": 42,
                "projectId": "p1",
                "tags": ["bot"],
                "accountId": "acct-a",
            }],
            "settings": { "grok": true }
        });
        let raw = export_json(&document, 99).unwrap();
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["format"], FORMAT);
        assert_eq!(parsed["items"][0]["note"], "ask later");
        assert_eq!(parsed["items"][0]["pinned"], true);
        assert_eq!(parsed["items"][0]["tags"][0], "bot");
        assert_eq!(parsed["items"][0]["accountId"], "acct-a");
        assert_eq!(parsed["items"][0]["updated"], 42);
        assert_eq!(parsed["settings"]["grok"], true);
        assert!(!raw.contains("message"));
    }

    #[test]
    fn restore_into_an_empty_store_reproduces_every_row() {
        let (_dir, source) = db();
        store::save_window(
            &source,
            &json!({
                "items": [
                    {
                        "id": "p1", "type": "project", "title": "Apollo", "provider": "claude",
                        "url": "https://claude.ai/project/p1", "folder": "/tmp/apollo", "note": "ship",
                        "pinned": true, "updated": 10, "projectId": "", "tags": ["work"], "accountId": "org-a"
                    },
                    {
                        "id": "c1", "type": "chat", "title": "Risks", "provider": "claude",
                        "url": "https://claude.ai/chat/c1", "folder": "", "note": "read this",
                        "pinned": true, "updated": 20, "projectId": "p1", "tags": ["finance"], "accountId": "org-a"
                    }
                ]
            }),
            &[],
        )
        .unwrap();
        let exported = export_json(&store::load_value(&source).unwrap(), 1).unwrap();
        let (_dir2, dest) = db();
        let report = restore(&dest, &exported).unwrap();
        assert_eq!(report.added, 2);
        let loaded = store::load_value(&dest).unwrap();
        let items = loaded["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        let chat = items.iter().find(|item| item["id"] == "c1").unwrap();
        assert_eq!(chat["note"], "read this");
        assert_eq!(chat["pinned"], true);
        assert_eq!(chat["tags"][0], "finance");
        assert_eq!(chat["accountId"], "org-a");
        assert_eq!(chat["projectId"], "p1");
        assert_eq!(chat["updated"], 20);
        let project = items.iter().find(|item| item["id"] == "p1").unwrap();
        assert_eq!(project["note"], "ship");
        assert_eq!(project["folder"], "/tmp/apollo");
        assert_eq!(project["tags"][0], "work");
    }

    #[test]
    fn restore_does_not_merge_the_same_url_across_accounts_or_drop_unmentioned_rows() {
        let (_dir, conn) = db();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    chat("keep", "acct-b", "https://claude.ai/chat/keep"),
                    chat("shared", "acct-a", "https://claude.ai/chat/same")
                ]
            }),
            &[],
        )
        .unwrap();
        let backup = json!({
            "format": FORMAT,
            "version": 1,
            "items": [
                {
                    "id": "other",
                    "type": "chat",
                    "title": "Same link, other account",
                    "provider": "claude",
                    "url": "https://claude.ai/chat/same",
                    "note": "from b",
                    "pinned": true,
                    "updated": 30,
                    "tags": ["b"],
                    "accountId": "acct-b"
                }
            ]
        });
        let report = restore(&conn, &backup.to_string()).unwrap();
        assert_eq!(report.added, 1);
        let loaded = store::load_value(&conn).unwrap();
        let items = loaded["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        let kept = items.iter().find(|item| item["id"] == "keep").unwrap();
        assert_eq!(kept["accountId"], "acct-b");
        let original = items.iter().find(|item| item["id"] == "shared").unwrap();
        assert_eq!(original["accountId"], "acct-a");
        assert_eq!(original["note"], "");
        let restored = items.iter().find(|item| item["id"] == "other").unwrap();
        assert_eq!(restored["accountId"], "acct-b");
        assert_eq!(restored["note"], "from b");
        assert_eq!(restored["pinned"], true);
    }

    #[test]
    fn restore_fills_empty_note_tag_and_pin_and_refuses_a_bad_file_without_writing() {
        let (_dir, conn) = db();
        store::save_window(
            &conn,
            &json!({ "items": [chat("c1", "org-a", "https://claude.ai/chat/c1")] }),
            &[],
        )
        .unwrap();
        let before = store::load_json(&conn).unwrap();
        assert!(restore(&conn, "{\"nope\":true}").is_err());
        assert_eq!(store::load_json(&conn).unwrap(), before);
        let backup = json!({
            "items": [{
                "id": "c1",
                "type": "chat",
                "title": "Title c1",
                "provider": "claude",
                "url": "https://claude.ai/chat/c1",
                "note": "restored",
                "pinned": true,
                "updated": 50,
                "tags": ["finance"],
                "accountId": "org-a"
            }]
        });
        let report = restore(&conn, &backup.to_string()).unwrap();
        assert_eq!(report.filled, 1);
        let loaded = store::load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["note"], "restored");
        assert_eq!(loaded["items"][0]["pinned"], true);
        assert_eq!(loaded["items"][0]["tags"][0], "finance");
        assert_eq!(loaded["items"][0]["accountId"], "org-a");
    }

    #[test]
    fn restore_fills_the_chat_with_the_backups_id_when_two_share_a_link() {
        let (_dir, conn) = db();
        let link = "https://claude.ai/chat/same";
        store::save_window(
            &conn,
            &json!({ "items": [chat("first", "org-a", link), chat("second", "org-a", link)] }),
            &[],
        )
        .unwrap();
        let backup = json!({
            "items": [{
                "id": "second",
                "type": "chat",
                "title": "Title second",
                "provider": "claude",
                "url": link,
                "note": "for the second",
                "updated": 50,
                "tags": [],
                "accountId": "org-a"
            }]
        });
        assert_eq!(restore(&conn, &backup.to_string()).unwrap().filled, 1);
        let loaded = store::load_value(&conn).unwrap();
        let note = |id: &str| {
            let items = loaded["items"].as_array().unwrap();
            items.iter().find(|item| item["id"] == id).unwrap()["note"].clone()
        };
        assert_eq!(
            (note("first"), note("second")),
            (json!(""), json!("for the second"))
        );
    }

    #[test]
    fn a_legacy_backup_without_format_still_restores() {
        let (_dir, conn) = db();
        let raw = json!({
            "items": [chat("legacy", "", "https://claude.ai/chat/legacy")],
            "settings": { "grok": true }
        })
        .to_string();
        restore(&conn, &raw).unwrap();
        let loaded = store::load_value(&conn).unwrap();
        assert_eq!(loaded["items"][0]["id"], "legacy");
    }
}
