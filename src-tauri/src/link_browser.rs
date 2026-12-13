//! The browser Orbiter Link says it is running in.
//!
//! The extension sends one query field, `browser`, whose value is JSON
//! `{ "name": "Brave" }` (a plain name is accepted too). `name` is the only
//! field. There is no profile: Link cannot see which profile it is in, and a
//! blank profile would look like "the current one" to a later launch. There is
//! no user agent and no brand list. L11's default-browser setting reads
//! `paired.kind`, which is this name. A rename changes `paired.label` only.
//!
//! Two Chromium browsers can share one extension id (the same unpacked folder,
//! or the same store id). The paired origin is then `{origin} browser:{name}`
//! so each one is its own row. L11 should read `kind`, not that suffix.
//!
//! A missing field is not a guess. Pairing keeps the coarse label it already
//! had (`Chrome or Edge`, or the user-agent name Firefox sends when it omits
//! `Origin`). This report does not write `source_browsers`.

use crate::browsers;
use rusqlite::{Connection, OptionalExtension};

#[derive(Debug)]
pub struct ReportError {
    pub status: u16,
    pub message: String,
}

/// `browser` on a Link query. Absent is `Ok(None)`. A present field that is
/// not a browser name is a 400, and the message names the field.
pub fn parse_query(query: &str) -> Result<Option<String>, ReportError> {
    let raw = form_value(query, "browser");
    if raw.is_empty() {
        return Ok(None);
    }
    let name = if raw.starts_with('{') || raw.starts_with('[') || raw.starts_with('"') {
        let value: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|_| field("The browser field on the Link report is not readable JSON."))?;
        match value {
            serde_json::Value::String(name) => name,
            serde_json::Value::Object(map) => map
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            _ => {
                return Err(field(
                    "The browser field must be a browser name or { \"name\": \"Chrome\" }.",
                ))
            }
        }
    } else {
        raw
    };
    if name.trim().is_empty() {
        return Err(field("The browser field needs a browser name."));
    }
    browsers::canonical_name(&name)
        .map(Some)
        .map_err(|message| field(format!("The browser field was refused: {message}")))
}

/// Stores the report on the paired row and returns the origin key last_seen uses.
///
/// `extension_origin` is the `Origin` header when the caller sent one, and
/// `None` for Firefox, which sends none. `refresh_paired_at` is for a new
/// pairing. A later Link call only moves `last_seen`.
///
/// A label the person renamed (it no longer matches `kind`, and it is not one
/// of the coarse names) is left as they wrote it. `kind` still becomes `name`.
pub fn record(
    db: &Connection,
    extension_origin: Option<&str>,
    name: &str,
    now: i64,
    refresh_paired_at: bool,
) -> Result<String, String> {
    let name = browsers::canonical_name(name)
        .map_err(|message| format!("Could not record the browser Link reported: {message}"))?;
    let key = storage_key(extension_origin, &name);
    if read_pair(db, &key)?.is_some() {
        write_existing(db, &key, &name, now, refresh_paired_at)?;
        return Ok(key);
    }
    if let Some(origin) = extension_origin.filter(|origin| !origin.is_empty()) {
        if origin != key {
            if let Some((label, kind)) = read_pair(db, origin)? {
                if migrate_legacy(&kind, &name) {
                    let label = next_label(&label, &kind, &name);
                    move_row(db, origin, &key, &label, &name, now, refresh_paired_at)?;
                    return Ok(key);
                }
            }
        }
    } else if let Some(legacy) = legacy_firefox_fork(db, &name)? {
        let (label, kind) = legacy;
        let label = next_label(&label, &kind, &name);
        move_row(db, FIREFOX_KEY, &key, &label, &name, now, refresh_paired_at)?;
        return Ok(key);
    }
    db.execute(
        "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES (?1, ?2, ?2, ?3, ?3)",
        rusqlite::params![key, name, now],
    )
    .map_err(|error| format!("Could not record the browser Link reported ({name}): {error}"))?;
    Ok(key)
}

const FIREFOX_KEY: &str = "browser:firefox";

/// LibreWolf and Waterfox used to be stored as Firefox: their user agent
/// contains `Firefox/`, and a request with no Origin was keyed from that
/// label. One such row is that installation. Another `browser:` row means a
/// second headless browser is already distinct, and `browser:firefox` may be
/// a real Firefox, so the fork is inserted beside it.
fn legacy_firefox_fork(db: &Connection, name: &str) -> Result<Option<(String, String)>, String> {
    if !matches!(name, "LibreWolf" | "Waterfox") {
        return Ok(None);
    }
    let Some(row) = read_pair(db, FIREFOX_KEY)? else {
        return Ok(None);
    };
    let others: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM paired WHERE origin LIKE 'browser:%' AND origin != ?1",
            [FIREFOX_KEY],
            |row| row.get(0),
        )
        .map_err(|error| format!("Could not read the paired browsers: {error}"))?;
    if others > 0 {
        return Ok(None);
    }
    Ok(Some(row))
}

fn storage_key(extension_origin: Option<&str>, name: &str) -> String {
    match extension_origin
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
    {
        // The space is not part of an extension id, so the suffix cannot collide
        // with a real origin. Two Chromium browsers then do not share a row.
        Some(origin) => format!("{origin} browser:{name}"),
        None => format!("browser:{}", name.to_lowercase()),
    }
}

fn next_label(label: &str, kind: &str, name: &str) -> String {
    if label_is_automatic(label, kind) {
        name.to_string()
    } else {
        label.to_string()
    }
}

/// `label == kind` is what pairing wrote. A rename makes them differ.
/// A custom name that was copied into `kind` before this column existed
/// (`Work laptop` / `Work laptop`) is not a browser we detected.
fn label_is_automatic(label: &str, kind: &str) -> bool {
    if !kind.is_empty() && label != kind {
        return false;
    }
    label == "Chrome or Edge" || label == "A browser" || browsers::known_browser(label).is_some()
}

/// The pre-report row is one browser. Move it onto the reported key unless it
/// is already a different browser we know by name — that one stays, and the
/// report is inserted beside it.
fn migrate_legacy(kind: &str, name: &str) -> bool {
    if kind.is_empty() || kind == name || kind == "Chrome or Edge" || kind == "A browser" {
        return true;
    }
    match browsers::known_browser(kind) {
        Some(known) if known != name => false,
        _ => true,
    }
}

fn write_existing(
    db: &Connection,
    key: &str,
    name: &str,
    now: i64,
    refresh_paired_at: bool,
) -> Result<(), String> {
    let (label, kind) = read_pair(db, key)?.ok_or_else(|| {
        format!("Could not record the browser Link reported ({name}): the paired row disappeared.")
    })?;
    let label = next_label(&label, &kind, name);
    let changed = if refresh_paired_at {
        db.execute(
            "UPDATE paired SET label = ?1, kind = ?2, last_seen = ?3, paired_at = ?3 WHERE origin = ?4",
            rusqlite::params![label, name, now, key],
        )
    } else {
        db.execute(
            "UPDATE paired SET label = ?1, kind = ?2, last_seen = ?3 WHERE origin = ?4",
            rusqlite::params![label, name, now, key],
        )
    }
    .map_err(|error| format!("Could not record the browser Link reported ({name}): {error}"))?;
    if changed == 0 {
        return Err(format!(
            "Could not record the browser Link reported ({name}): no paired row was updated."
        ));
    }
    Ok(())
}

fn move_row(
    db: &Connection,
    from: &str,
    to: &str,
    label: &str,
    name: &str,
    now: i64,
    refresh_paired_at: bool,
) -> Result<(), String> {
    let changed = if refresh_paired_at {
        db.execute(
            "UPDATE paired SET origin = ?1, label = ?2, kind = ?3, last_seen = ?4, paired_at = ?4 WHERE origin = ?5",
            rusqlite::params![to, label, name, now, from],
        )
    } else {
        db.execute(
            "UPDATE paired SET origin = ?1, label = ?2, kind = ?3, last_seen = ?4 WHERE origin = ?5",
            rusqlite::params![to, label, name, now, from],
        )
    }
    .map_err(|error| format!("Could not record the browser Link reported ({name}): {error}"))?;
    if changed == 0 {
        return Err(format!(
            "Could not record the browser Link reported ({name}): the previous paired row was not there."
        ));
    }
    Ok(())
}

fn read_pair(db: &Connection, origin: &str) -> Result<Option<(String, String)>, String> {
    db.query_row(
        "SELECT label, kind FROM paired WHERE origin = ?1",
        [origin],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(|error| format!("Could not read the paired browser: {error}"))
}

fn form_value(query: &str, name: &str) -> String {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

fn field(message: impl Into<String>) -> ReportError {
    ReportError {
        status: 400,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";

    fn memory() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        crate::service::prepare(&db).unwrap();
        db
    }

    fn pair(db: &Connection, origin: &str, label: &str, kind: &str) {
        db.execute(
            "INSERT INTO paired (origin, label, kind, paired_at, last_seen) VALUES (?1, ?2, ?3, 1, 1)",
            rusqlite::params![origin, label, kind],
        )
        .unwrap();
    }

    fn row(db: &Connection, origin: &str) -> (String, String, i64) {
        db.query_row(
            "SELECT label, kind, last_seen FROM paired WHERE origin = ?1",
            [origin],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    }

    #[test]
    fn a_link_report_names_the_browser_and_nothing_else() {
        let encoded = "q=budget&browser=%7B%22name%22%3A%22microsoft%20edge%22%7D";
        assert_eq!(parse_query(encoded).unwrap().as_deref(), Some("Edge"));
        assert_eq!(
            parse_query("browser=Brave").unwrap().as_deref(),
            Some("Brave")
        );
        assert_eq!(
            parse_query("browser=%22Arc%22").unwrap().as_deref(),
            Some("Arc")
        );
        assert!(parse_query("q=budget").unwrap().is_none());
        assert!(parse_query("").unwrap().is_none());
    }

    #[test]
    fn a_broken_browser_field_names_itself() {
        let broken = parse_query("browser=%7B%7D").unwrap_err();
        assert_eq!(broken.status, 400);
        assert!(broken.message.contains("browser"));
        let hostile = parse_query("browser=%7B%22name%22%3A%22a%3Brm%22%7D").unwrap_err();
        assert!(hostile.message.contains("browser"));
        let junk = parse_query("browser=%5B%5D").unwrap_err();
        assert!(junk.message.contains("browser"));
        let unreadable = parse_query("browser=%7B").unwrap_err();
        assert!(unreadable.message.contains("not readable JSON"));
    }

    #[test]
    fn the_report_is_stored_and_shown_as_the_connected_browser() {
        let db = memory();
        pair(&db, CHROME, "Chrome or Edge", "Chrome or Edge");
        let name = parse_query("browser=%7B%22name%22%3A%22Brave%22%7D")
            .unwrap()
            .unwrap();
        let key = record(&db, Some(CHROME), &name, 50, true).unwrap();
        assert_eq!(key, format!("{CHROME} browser:Brave"));
        assert_eq!(row(&db, &key), ("Brave".into(), "Brave".into(), 50));
        assert!(read_pair(&db, CHROME).unwrap().is_none());
    }

    #[test]
    fn a_second_browser_on_the_same_extension_id_stays_its_own_row() {
        let db = memory();
        let brave = record(&db, Some(CHROME), "Brave", 10, true).unwrap();
        let edge = record(&db, Some(CHROME), "Edge", 20, true).unwrap();
        assert_ne!(brave, edge);
        assert_eq!(row(&db, &brave).0, "Brave");
        assert_eq!(row(&db, &edge), ("Edge".into(), "Edge".into(), 20));
        let again = record(&db, Some(CHROME), "Brave", 30, false).unwrap();
        assert_eq!(again, brave);
        let (label, kind, seen) = row(&db, &brave);
        assert_eq!((label, kind), ("Brave".into(), "Brave".into()));
        assert_eq!(seen, 30);
        let paired_at: i64 = db
            .query_row(
                "SELECT paired_at FROM paired WHERE origin = ?1",
                [&brave],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(paired_at, 10);
    }

    #[test]
    fn a_renamed_browser_keeps_its_label_and_takes_the_reported_kind() {
        let db = memory();
        pair(&db, CHROME, "Work laptop", "Chrome or Edge");
        let key = record(&db, Some(CHROME), "Firefox", 8, false).unwrap();
        assert_eq!(row(&db, &key), ("Work laptop".into(), "Firefox".into(), 8));
        let custom = format!("{CHROME} browser:Firefox");
        pair(
            &db,
            &format!("{CHROME} browser:Edge"),
            "Work laptop",
            "Work laptop",
        );
        let kept = record(&db, Some(CHROME), "Edge", 9, false).unwrap();
        assert_eq!(row(&db, &kept), ("Work laptop".into(), "Edge".into(), 9));
        assert_ne!(kept, custom);
    }

    #[test]
    fn firefox_with_no_origin_is_stored_under_the_reported_name() {
        let db = memory();
        pair(&db, "browser:firefox", "Firefox", "Firefox");
        let key = record(&db, None, "Firefox", 4, false).unwrap();
        assert_eq!(key, "browser:firefox");
        assert_eq!(row(&db, &key).1, "Firefox");
    }

    #[test]
    fn a_firefox_fork_keeps_the_renamed_pairing_instead_of_a_second_row() {
        let db = memory();
        pair(&db, "browser:firefox", "Work", "Firefox");
        let key = record(&db, None, "LibreWolf", 9, false).unwrap();
        assert_eq!(key, "browser:librewolf");
        assert_eq!(row(&db, &key), ("Work".into(), "LibreWolf".into(), 9));
        assert!(read_pair(&db, "browser:firefox").unwrap().is_none());
        let paired_at: i64 = db
            .query_row("SELECT paired_at FROM paired", [], |row| row.get(0))
            .unwrap();
        assert_eq!(paired_at, 1);
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM paired", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn a_real_firefox_stays_when_another_headless_browser_is_already_distinct() {
        let db = memory();
        pair(&db, "browser:firefox", "Work", "Firefox");
        pair(&db, "browser:edge", "Edge", "Edge");
        let key = record(&db, None, "LibreWolf", 6, false).unwrap();
        assert_eq!(key, "browser:librewolf");
        assert_eq!(
            row(&db, "browser:firefox"),
            ("Work".into(), "Firefox".into(), 1)
        );
        assert_eq!(row(&db, &key).0, "LibreWolf");
    }
}
