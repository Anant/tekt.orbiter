//! L1: the text of requests and replies, opt-in per provider (#329).
//!
//! Its own consent table, text table and FTS5 index. `index.rs` never reads any of them, and MCP
//! and the companion service only speak `index.rs`, so turning text on here does not turn it on
//! there. A row in `message_text_providers` is the consent: no row means off, which is what a new
//! install, a restored backup and an unknown provider all are.
//!
//! No error or log line in this file may carry the text it was handed.

use crate::index::{self, MatchMode, SearchQuery};
use crate::{providers, store};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// The trigger is the backstop. `replace_chat` asks first and answers in words, but a writer
/// added later that forgets to ask is refused by the database itself.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS message_text_providers (
    provider TEXT PRIMARY KEY,
    enabled_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS message_text_purges (
    provider TEXT PRIMARY KEY
);
CREATE TABLE IF NOT EXISTS message_text (
    id INTEGER PRIMARY KEY,
    item_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    role TEXT NOT NULL,
    body TEXT NOT NULL,
    UNIQUE (item_id, ordinal)
);
CREATE INDEX IF NOT EXISTS message_text_provider ON message_text(provider);
CREATE TRIGGER IF NOT EXISTS message_text_needs_consent
BEFORE INSERT ON message_text
WHEN NOT EXISTS (SELECT 1 FROM message_text_providers WHERE provider = NEW.provider)
BEGIN
    SELECT RAISE(ABORT, 'message text is off for this provider');
END;
CREATE VIRTUAL TABLE IF NOT EXISTS message_text_fts USING fts5(
    body,
    content = 'message_text',
    content_rowid = 'id',
    tokenize = 'unicode61'
);
";

/// How many source chats an answer cites when the caller does not say.
pub const RECALL_LIMIT: usize = 10;
const SNIPPET_WORDS: u32 = 24;
const SNIPPETS_PER_CHAT: usize = 3;

/// Dropped from a question so "What did I decide about pricing?" looks for "pricing". A keyword
/// search keeps every word. "us" is not here: "US taxes" typed in lower case is not a pronoun.
const QUESTION_WORDS: &str =
    "a about an and are chat chats decide decided did didn discuss discussed do does for from \
    had have how i in is it ll me my of on or our re recall remember s said say t tell that \
    the to ve was we were what when where which who why with";
/// What makes a search a question when it has no question mark.
const QUESTION_OPENERS: &str = "what when where which who why how did do does tell recall remember";

#[derive(Debug)]
pub struct Fail {
    pub status: u16,
    pub message: String,
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Self {
            status: 500,
            message,
        }
    }
}

impl From<rusqlite::Error> for Fail {
    fn from(error: rusqlite::Error) -> Self {
        error.to_string().into()
    }
}

fn refuse<T>(status: u16, message: String) -> Result<T, Fail> {
    Err(Fail { status, message })
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderText {
    pub provider: String,
    pub on: bool,
    /// Epoch ms. Absent while off.
    pub enabled_at: Option<i64>,
    /// Saved chats from this provider, with text or without.
    pub chats: i64,
    pub chats_with_text: i64,
    pub messages: i64,
    /// Off, and its rows are gone, but the write-ahead log could not be cleared. Only a retry of
    /// the deletion ends this; turning the provider on is refused until it does.
    pub purge_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

pub struct Message {
    pub role: Role,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Snippet {
    pub role: String,
    pub text: String,
}

/// One source chat. `item` is the public L0 row, so every answer carries its title and link.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub item: Value,
    /// "text", "title", or both. "title" covers every L0 field: title, link, note and tags.
    pub matched_in: Vec<&'static str>,
    pub snippets: Vec<Snippet>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Recall {
    pub query: String,
    /// The words that were looked for, once the question around them was dropped.
    pub terms: Vec<String>,
    pub sources: Vec<Source>,
    /// True when no message text was searched at all.
    pub titles_only: bool,
    /// What was and was not searched, in a sentence a person or a voice can repeat.
    pub note: String,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn ensure(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())
}

/// Freed pages are zeroed from here on. Without it a deleted message stays readable in the file
/// until something happens to reuse the page.
fn scrub_deletes(conn: &Connection) -> Result<(), String> {
    conn.query_row("PRAGMA secure_delete = ON", [], |_| Ok(()))
        .map_err(|e| e.to_string())
}

fn known(provider: &str) -> Result<(), Fail> {
    if providers::PROVIDER_HOSTS
        .iter()
        .any(|(id, _)| *id == provider)
    {
        return Ok(());
    }
    refuse(
        400,
        format!(
            "Unknown service '{provider}'. Orbiter knows {}.",
            providers::known_services()
        ),
    )
}

fn is_on(conn: &Connection, provider: &str) -> Result<bool, String> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM message_text_providers WHERE provider = ?1",
            [provider],
            |_| Ok(()),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .is_some())
}

pub fn status(conn: &Connection) -> Result<Vec<ProviderText>, String> {
    store::migrate(conn)?;
    ensure(conn)?;
    let mut statement = conn
        .prepare(
            "SELECT (SELECT enabled_at FROM message_text_providers WHERE provider = ?1),
                    (SELECT COUNT(*) FROM items WHERE provider = ?1 AND type = 'chat'),
                    (SELECT COUNT(DISTINCT item_id) FROM message_text WHERE provider = ?1),
                    (SELECT COUNT(*) FROM message_text WHERE provider = ?1),
                    EXISTS (SELECT 1 FROM message_text_purges WHERE provider = ?1)",
        )
        .map_err(|e| e.to_string())?;
    providers::PROVIDER_HOSTS
        .iter()
        .map(|(id, _)| {
            statement
                .query_row([id], |row| {
                    let enabled_at: Option<i64> = row.get(0)?;
                    Ok(ProviderText {
                        provider: (*id).to_string(),
                        on: enabled_at.is_some(),
                        enabled_at,
                        chats: row.get(1)?,
                        chats_with_text: row.get(2)?,
                        messages: row.get(3)?,
                        purge_pending: row.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())
        })
        .collect()
}

/// Turns one provider on, or turns it off and deletes its text. The saved chats stay either way.
pub fn set_provider(
    conn: &Connection,
    provider: &str,
    on: bool,
) -> Result<Vec<ProviderText>, Fail> {
    known(provider)?;
    store::migrate(conn)?;
    ensure(conn)?;
    if on {
        // Consent given over an unfinished deletion would read as "keep it".
        let pending: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM message_text_purges WHERE provider = ?1)",
            [provider],
            |row| row.get(0),
        )?;
        if pending {
            clear_log(conn, provider)?;
        }
        // Kept in the FTS table's own config, so a later delete removes the words themselves
        // rather than leaving them in a segment beside a delete marker.
        conn.execute(
            "INSERT INTO message_text_fts(message_text_fts, rank) VALUES('secure-delete', 1)",
            [],
        )?;
        conn.execute(
            "INSERT INTO message_text_providers (provider, enabled_at) VALUES (?1, ?2)
             ON CONFLICT(provider) DO NOTHING",
            params![provider, now_ms()],
        )?;
    } else {
        forget_provider(conn, provider)?;
    }
    Ok(status(conn)?)
}

/// Runs even when the provider is already off, so a scrub that could not finish can be retried.
fn forget_provider(conn: &Connection, provider: &str) -> Result<(), Fail> {
    scrub_deletes(conn)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM message_text_providers WHERE provider = ?1",
        [provider],
    )?;
    let gone = tx.execute("DELETE FROM message_text WHERE provider = ?1", [provider])?;
    if gone > 0 {
        // Rebuilt from what is left. Removing a whole provider word by word is far slower.
        tx.execute(
            "INSERT INTO message_text_fts(message_text_fts) VALUES('rebuild')",
            [],
        )?;
    }
    tx.execute(
        "INSERT INTO message_text_purges (provider) VALUES (?1) ON CONFLICT(provider) DO NOTHING",
        [provider],
    )?;
    tx.commit()?;
    clear_log(conn, provider)
}

/// The write-ahead log still holds the pages as they were when the text was saved.
fn clear_log(conn: &Connection, provider: &str) -> Result<(), Fail> {
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
    if busy != 0 {
        return refuse(
            503,
            format!("Message text for {provider} is off and deleted, but another Orbiter process was reading, so copies may remain in the database's write-ahead log. Retry the deletion to clear them."),
        );
    }
    // The log is one file, so clearing it finished every provider's deletion.
    conn.execute("DELETE FROM message_text_purges", [])?;
    Ok(())
}

/// Reads the messages a caller sent. The reason names the position, never the text.
pub fn parse_messages(raw: &Value) -> Result<Vec<Message>, Fail> {
    let Some(rows) = raw.as_array() else {
        return refuse(
            400,
            "messages must be a list of { role, text }.".to_string(),
        );
    };
    rows.iter()
        .enumerate()
        .map(|(at, row)| {
            let place = at + 1;
            let Some(role) = row["role"].as_str().and_then(Role::parse) else {
                return refuse(
                    400,
                    format!("Message {place} needs a role of user or assistant."),
                );
            };
            match row["text"].as_str().filter(|text| !text.trim().is_empty()) {
                Some(text) => Ok(Message {
                    role,
                    text: text.to_string(),
                }),
                None => refuse(400, format!("Message {place} has no text.")),
            }
        })
        .collect()
}

/// Replaces the text of one saved chat. The provider is the saved row's, not the caller's claim.
pub fn replace_chat(conn: &Connection, item_id: &str, messages: &[Message]) -> Result<usize, Fail> {
    store::migrate(conn)?;
    ensure(conn)?;
    // Before the first write: merging FTS segments frees pages that held words too.
    scrub_deletes(conn)?;
    let tx = conn.unchecked_transaction()?;
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT type, provider FROM items WHERE id = ?1",
            [item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((kind, provider)) = row else {
        return refuse(
            404,
            "No saved chat has that id, so its message text was not saved.".to_string(),
        );
    };
    if kind != "chat" {
        return refuse(
            400,
            "Message text belongs to a chat, and that id is a project.".to_string(),
        );
    }
    if !is_on(&tx, &provider)? {
        return refuse(
            403,
            format!("Message text is off for {provider}, so nothing was saved. Turn it on in Settings, Providers & Sync."),
        );
    }
    forget_chat(&tx, item_id)?;
    for (ordinal, message) in messages.iter().enumerate() {
        tx.execute(
            "INSERT INTO message_text (item_id, provider, ordinal, role, body)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                item_id,
                provider,
                ordinal as i64,
                message.role.id(),
                message.text
            ],
        )?;
        tx.execute(
            "INSERT INTO message_text_fts (rowid, body) VALUES (?1, ?2)",
            params![tx.last_insert_rowid(), message.text],
        )?;
    }
    tx.commit()?;
    Ok(messages.len())
}

/// Deletes one chat's text. `store::bury` calls this, so text never outlives its saved entry.
pub fn forget_chat(conn: &Connection, item_id: &str) -> Result<(), String> {
    ensure(conn)?;
    let held: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM message_text WHERE item_id = ?1)",
            [item_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !held {
        return Ok(());
    }
    scrub_deletes(conn)?;
    // An external-content index has to be told the old text before the row holding it goes.
    conn.execute(
        "INSERT INTO message_text_fts(message_text_fts, rowid, body)
         SELECT 'delete', id, body FROM message_text WHERE item_id = ?1",
        [item_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM message_text WHERE item_id = ?1", [item_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn listed(words: &str, word: &str) -> bool {
    words.split(' ').any(|listed| listed == word)
}

/// The words to look for, each once. An acronym in mixed-case text is a subject, so "US", "IT"
/// and "WHO" stay even in a question.
fn terms_of(query: &str) -> Vec<String> {
    let shouted = !query.chars().any(char::is_lowercase);
    let acronym =
        |word: &str| !shouted && word.chars().count() > 1 && word.chars().all(|c| c.is_uppercase());
    let words: Vec<(String, bool)> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| (word.to_lowercase(), acronym(word)))
        .collect();
    let question = query.trim_end().ends_with('?')
        || words
            .first()
            .is_some_and(|(word, acronym)| !acronym && listed(QUESTION_OPENERS, word));
    let framing =
        |(word, acronym): &&(String, bool)| question && !acronym && listed(QUESTION_WORDS, word);
    let only_framing = words.iter().all(|word| framing(&word));
    let mut terms: Vec<String> = Vec::new();
    for word in words.iter().filter(|word| only_framing || !framing(word)) {
        if !terms.contains(&word.0) {
            terms.push(word.0.clone());
        }
    }
    terms
}

/// Answers a question with the saved chats it came from. Text matches come first, then titles.
pub fn recall(
    conn: &Connection,
    query: &str,
    provider: Option<&str>,
    limit: usize,
) -> Result<Recall, Fail> {
    if let Some(provider) = provider {
        known(provider)?;
    }
    let terms = terms_of(query);
    if terms.is_empty() {
        return refuse(400, "Recall needs something to look for.".to_string());
    }
    let scope: Vec<ProviderText> = status(conn)?
        .into_iter()
        .filter(|row| provider.is_none_or(|provider| provider == row.provider))
        .collect();
    let mut sources = text_sources(conn, &terms, provider, limit)?;
    let titled = index::search(
        conn,
        &SearchQuery {
            text: terms.join(" "),
            provider: provider.map(str::to_string),
            kind: Some("chat".into()),
            limit: Some(limit),
            mode: MatchMode::AllWords,
            ..SearchQuery::default()
        },
    )?;
    for hit in titled {
        if let Some(at) = cited(&sources, &hit.id) {
            sources[at].matched_in.push("title");
        } else if sources.len() < limit {
            sources.push(Source {
                item: hit.item,
                matched_in: vec!["title"],
                snippets: Vec::new(),
            });
        }
    }
    Ok(Recall {
        query: query.trim().to_string(),
        terms,
        sources,
        titles_only: scope.iter().all(|row| row.chats_with_text == 0),
        note: coverage(&scope),
    })
}

fn cited(sources: &[Source], id: &str) -> Option<usize> {
    sources
        .iter()
        .position(|source| source.item["id"].as_str() == Some(id))
}

/// One message, and which of the terms it holds.
struct Found {
    id: i64,
    role: String,
    terms: Vec<usize>,
    score: f64,
}

/// A chat matches when its messages hold every term between them. FTS5 answers for one message,
/// so each term is asked alone and the answers are put together per chat.
fn text_sources(
    conn: &Connection,
    terms: &[String],
    provider: Option<&str>,
    limit: usize,
) -> Result<Vec<Source>, Fail> {
    // Consent is read again here: text whose provider is off is not an answer, whatever a
    // crash or an older build left behind.
    let mut holding = conn.prepare(
        "SELECT m.id, m.item_id, m.role, bm25(message_text_fts)
         FROM message_text_fts
         JOIN message_text m ON m.id = message_text_fts.rowid
         JOIN message_text_providers p ON p.provider = m.provider
         WHERE message_text_fts MATCH ?1 AND (?2 = '' OR m.provider = ?2)",
    )?;
    let mut chats: HashMap<String, HashMap<i64, Found>> = HashMap::new();
    for (at, term) in terms.iter().enumerate() {
        let mut rows = holding.query(params![index::fts_match(term), provider.unwrap_or("")])?;
        let mut held: HashSet<String> = HashSet::new();
        while let Some(row) = rows.next()? {
            let item_id: String = row.get(1)?;
            // A chat that missed an earlier term cannot match any more.
            if at > 0 && !chats.contains_key(&item_id) {
                continue;
            }
            let id: i64 = row.get(0)?;
            let role: String = row.get(2)?;
            let score: f64 = row.get(3)?;
            let found = chats
                .entry(item_id.clone())
                .or_default()
                .entry(id)
                .or_insert(Found {
                    id,
                    role,
                    terms: Vec::new(),
                    score: 0.0,
                });
            found.terms.push(at);
            found.score += score;
            held.insert(item_id);
        }
        chats.retain(|item_id, _| held.contains(item_id));
    }

    let mut ranked: Vec<(String, Vec<Found>)> = chats
        .into_iter()
        .map(|(item_id, found)| {
            let mut found: Vec<Found> = found.into_values().collect();
            found.sort_by(closest);
            (item_id, found)
        })
        .collect();
    // The chat whose best message says the most of the question comes first.
    ranked.sort_by(|(a_id, a), (b_id, b)| closest(&a[0], &b[0]).then_with(|| a_id.cmp(b_id)));

    let mut snippet = conn.prepare(&format!(
        "SELECT snippet(message_text_fts, 0, '', '', '…', {SNIPPET_WORDS})
         FROM message_text_fts WHERE message_text_fts MATCH ?1 AND rowid = ?2"
    ))?;
    let mut sources: Vec<Source> = Vec::new();
    for (item_id, found) in ranked {
        if sources.len() == limit {
            break;
        }
        let Some(item) = index::public_row(conn, &item_id)? else {
            continue;
        };
        let mut snippets = Vec::new();
        for message in quoted(&found) {
            let any = message
                .terms
                .iter()
                .filter_map(|at| index::fts_match(&terms[*at]))
                .collect::<Vec<_>>()
                .join(" OR ");
            snippets.push(Snippet {
                role: message.role.clone(),
                text: snippet.query_row(params![any, message.id], |row| row.get(0))?,
            });
        }
        sources.push(Source {
            item,
            matched_in: vec!["text"],
            snippets,
        });
    }
    Ok(sources)
}

/// More of the terms first, then the better score. bm25 is lower when it is better.
fn closest(a: &Found, b: &Found) -> Ordering {
    b.terms
        .len()
        .cmp(&a.terms.len())
        .then_with(|| a.score.total_cmp(&b.score))
        .then_with(|| a.id.cmp(&b.id))
}

/// The messages to quote: first the ones that add a term not quoted yet, then the next closest.
fn quoted(found: &[Found]) -> Vec<&Found> {
    let mut shown: HashSet<usize> = HashSet::new();
    let (adding, rest): (Vec<&Found>, Vec<&Found>) = found.iter().partition(|message| {
        let adds = message.terms.iter().any(|term| !shown.contains(term));
        shown.extend(&message.terms);
        adds
    });
    adding
        .into_iter()
        .chain(rest)
        .take(SNIPPETS_PER_CHAT)
        .collect()
}

fn coverage(scope: &[ProviderText]) -> String {
    let chats: i64 = scope.iter().map(|row| row.chats).sum();
    let with_text: i64 = scope.iter().map(|row| row.chats_with_text).sum();
    let named = |keep: fn(&ProviderText) -> bool| {
        scope
            .iter()
            .filter(|row| keep(row))
            .map(|row| row.provider.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if with_text > 0 {
        let read = named(|row| row.chats_with_text > 0);
        if with_text >= chats {
            return format!("Searched message text in every saved chat ({read}).");
        }
        return format!(
            "Searched message text in {with_text} of {chats} saved chats ({read}). The rest were searched by title, link, note and tags only."
        );
    }
    let waiting = named(|row| row.on);
    if waiting.is_empty() {
        "Only titles, links, notes and tags were searched. Message text is off.".into()
    } else {
        format!("Only titles, links, notes and tags were searched. Message text is on for {waiting}, but none has been saved yet.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A word nothing else in the app writes, so finding its bytes anywhere is a leak.
    const CANARY: &str = "zxqvcanary";

    /// On disk and in WAL, as the app runs, because the promise is about what reaches the disk.
    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join("orbit.sqlite")).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);",
        )
        .unwrap();
        (dir, conn)
    }

    fn chat(id: &str, provider: &str, title: &str) -> Value {
        let url = match provider {
            "chatgpt" => format!("https://chatgpt.com/c/{id}"),
            _ => format!("https://claude.ai/chat/{id}"),
        };
        json!({ "id": id, "type": "chat", "title": title, "provider": provider, "url": url, "updated": 4 })
    }

    fn save(conn: &Connection, items: Vec<Value>) {
        store::save_window(conn, &json!({ "items": items }), &[]).unwrap();
    }

    fn said(role: Role, text: &str) -> Message {
        Message {
            role,
            text: text.into(),
        }
    }

    fn files_holding(dir: &tempfile::TempDir, word: &str) -> Vec<String> {
        std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                std::fs::read(path)
                    .unwrap()
                    .windows(word.len())
                    .any(|window| window.eq_ignore_ascii_case(word.as_bytes()))
            })
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn row<'a>(rows: &'a [ProviderText], provider: &str) -> &'a ProviderText {
        rows.iter().find(|row| row.provider == provider).unwrap()
    }

    fn ids(answer: &Recall) -> Vec<&str> {
        answer
            .sources
            .iter()
            .map(|source| source.item["id"].as_str().unwrap())
            .collect()
    }

    fn mcp(conn: &Connection, name: &str, arguments: Value) -> String {
        crate::mcp::handle(
            conn,
            &json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            }),
        )
        .unwrap()
        .to_string()
    }

    #[test]
    fn every_provider_starts_off_and_turning_one_on_leaves_the_rest_off() {
        let (_dir, conn) = db();
        let rows = status(&conn).unwrap();
        assert_eq!(rows.len(), providers::PROVIDER_HOSTS.len());
        assert!(rows.iter().all(|row| !row.on && row.enabled_at.is_none()));
        let rows = set_provider(&conn, "chatgpt", true).unwrap();
        for row in &rows {
            assert_eq!(row.on, row.provider == "chatgpt", "{}", row.provider);
        }
        for made_up in ["all", "", "*", "ChatGPT"] {
            assert_eq!(set_provider(&conn, made_up, true).unwrap_err().status, 400);
        }
    }

    /// #329: "with it off, no message text reaches disk, logs or MCP. A test proves it."
    #[test]
    fn while_text_is_off_no_message_text_reaches_disk_or_mcp() {
        let (dir, conn) = db();
        let body = format!("we settled on {CANARY} pricing");
        let mut smuggled = chat("c1", "claude", "Budget");
        smuggled["messages"] = json!([{ "role": "user", "text": body }]);
        smuggled["content"] = json!(body);
        smuggled["body"] = json!(body);
        save(&conn, vec![smuggled.clone()]);

        // A browser import carrying a transcript.
        let mut workspace = store::load_value(&conn).unwrap();
        smuggled["id"] = json!("c2");
        smuggled["url"] = json!("https://claude.ai/chat/c2");
        crate::service::merge_chats(&mut workspace, &[smuggled]);
        let merged = workspace["items"].as_array().unwrap().clone();
        assert!(merged.iter().any(|item| item["id"] == "c2"));
        store::save_import(&conn, &merged, &[]).unwrap();

        // The one door text has. Another provider being on does not open it.
        set_provider(&conn, "chatgpt", true).unwrap();
        let refused = replace_chat(&conn, "c1", &[said(Role::User, &body)]).unwrap_err();
        assert_eq!(refused.status, 403);
        assert!(!refused.message.contains(CANARY), "{}", refused.message);

        // A writer that forgets to ask is stopped by the database.
        let forgot = conn
            .execute(
                "INSERT INTO message_text (item_id, provider, ordinal, role, body)
                 VALUES ('c1', 'claude', 0, 'user', ?1)",
                [&body],
            )
            .unwrap_err()
            .to_string();
        assert!(forgot.contains("message text is off"), "{forgot}");
        assert!(!forgot.contains(CANARY));

        for (tool, arguments) in [
            ("index_list", json!({})),
            ("index_search", json!({ "query": "Budget" })),
        ] {
            assert!(!mcp(&conn, tool, arguments).contains(CANARY));
        }
        assert_eq!(files_holding(&dir, CANARY), Vec::<String>::new());
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        assert_eq!(files_holding(&dir, CANARY), Vec::<String>::new());
    }

    #[test]
    fn turning_a_provider_off_deletes_its_text_from_disk_and_keeps_the_rest() {
        let (dir, conn) = db();
        save(
            &conn,
            vec![
                chat("c1", "claude", "Budget"),
                chat("g1", "chatgpt", "Launch"),
            ],
        );
        set_provider(&conn, "claude", true).unwrap();
        set_provider(&conn, "chatgpt", true).unwrap();
        // Enough rows, and enough rewrites, that FTS merges segments and frees pages.
        for round in 0..6 {
            let long: Vec<Message> = (0..60)
                .map(|n| {
                    said(
                        Role::Assistant,
                        &format!("{CANARY} {round} {n} {}", "filler words ".repeat(40)),
                    )
                })
                .collect();
            replace_chat(&conn, "c1", &long).unwrap();
        }
        replace_chat(
            &conn,
            "g1",
            &[said(Role::User, "ship the wombat release friday")],
        )
        .unwrap();
        assert!(
            !files_holding(&dir, CANARY).is_empty(),
            "the scan must be able to find text that was saved"
        );

        let rows = set_provider(&conn, "claude", false).unwrap();
        assert!(!row(&rows, "claude").on);
        assert_eq!(row(&rows, "claude").messages, 0);
        assert_eq!(row(&rows, "claude").chats, 1, "the saved chat stays");
        assert_eq!(row(&rows, "chatgpt").messages, 1);
        assert_eq!(files_holding(&dir, CANARY), Vec::<String>::new());

        assert_eq!(ids(&recall(&conn, "wombat", None, 10).unwrap()), ["g1"]);
        assert!(recall(&conn, CANARY, None, 10).unwrap().sources.is_empty());
        assert_eq!(ids(&recall(&conn, "Budget", None, 10).unwrap()), ["c1"]);

        // Turning it back on is a new, empty start.
        let rows = set_provider(&conn, "claude", true).unwrap();
        assert_eq!(row(&rows, "claude").messages, 0);
    }

    #[test]
    fn a_reader_holding_the_log_is_reported_and_the_retry_clears_it() {
        let (dir, conn) = db();
        save(&conn, vec![chat("c1", "claude", "Budget")]);
        set_provider(&conn, "claude", true).unwrap();
        replace_chat(&conn, "c1", &[said(Role::User, CANARY)]).unwrap();
        conn.busy_timeout(std::time::Duration::from_millis(20))
            .unwrap();
        let reader = Connection::open(dir.path().join("orbit.sqlite")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM message_text;")
            .unwrap();
        let stuck = set_provider(&conn, "claude", false).unwrap_err();
        assert_eq!(stuck.status, 503);
        assert!(stuck.message.contains("Retry the deletion"));
        let pending = |conn: &Connection| {
            let rows = status(conn).unwrap();
            assert!(!row(&rows, "claude").on, "a blocked purge leaves it off");
            assert!(!row(&rows, "chatgpt").purge_pending);
            row(&rows, "claude").purge_pending
        };
        assert!(pending(&conn));
        // Turning it on is not a way past the deletion that was asked for.
        assert_eq!(set_provider(&conn, "claude", true).unwrap_err().status, 503);
        assert!(pending(&conn));
        reader.execute_batch("COMMIT;").unwrap();
        let rows = set_provider(&conn, "claude", false).unwrap();
        assert!(!row(&rows, "claude").on && !row(&rows, "claude").purge_pending);
        assert_eq!(files_holding(&dir, CANARY), Vec::<String>::new());
    }

    #[test]
    fn text_that_is_on_stays_out_of_mcp_find_and_backups() {
        let (_dir, conn) = db();
        save(&conn, vec![chat("c1", "claude", "Budget")]);
        set_provider(&conn, "claude", true).unwrap();
        replace_chat(&conn, "c1", &[said(Role::User, CANARY)]).unwrap();
        assert_eq!(ids(&recall(&conn, CANARY, None, 10).unwrap()), ["c1"]);

        let query = SearchQuery {
            text: CANARY.into(),
            ..SearchQuery::default()
        };
        assert!(index::search(&conn, &query).unwrap().is_empty());
        let answer = mcp(&conn, "index_search", json!({ "query": CANARY }));
        assert!(!answer.contains("claude.ai/chat/c1"), "{answer}");
        assert!(!mcp(&conn, "index_list", json!({})).contains(CANARY));
        // The document the window reads is also what a backup exports.
        let document = store::load_json(&conn).unwrap();
        assert!(!document.contains(CANARY));
        assert!(!document.contains("message_text"));
    }

    #[test]
    fn deleting_a_saved_chat_deletes_its_text() {
        let (_dir, conn) = db();
        save(
            &conn,
            vec![chat("c1", "claude", "Budget"), chat("c2", "claude", "Plan")],
        );
        set_provider(&conn, "claude", true).unwrap();
        for id in ["c1", "c2"] {
            replace_chat(&conn, id, &[said(Role::User, CANARY)]).unwrap();
        }
        store::save_window(
            &conn,
            &json!({ "items": [chat("c2", "claude", "Plan")] }),
            &["c1".into()],
        )
        .unwrap();
        assert_eq!(row(&status(&conn).unwrap(), "claude").messages, 1);
        assert_eq!(ids(&recall(&conn, CANARY, None, 10).unwrap()), ["c2"]);
        // An external-content index that drifted from its table fails this check.
        conn.execute(
            "INSERT INTO message_text_fts(message_text_fts, rank) VALUES('integrity-check', 1)",
            [],
        )
        .unwrap();
    }

    #[test]
    fn saving_a_chat_again_replaces_its_text() {
        let (_dir, conn) = db();
        let mut project = chat("p1", "claude", "Site");
        project["type"] = json!("project");
        project["url"] = json!("https://claude.ai/project/p1");
        save(&conn, vec![chat("c1", "claude", "Budget"), project]);
        set_provider(&conn, "claude", true).unwrap();
        replace_chat(&conn, "c1", &[said(Role::User, "walrus")]).unwrap();
        replace_chat(&conn, "c1", &[said(Role::User, "narwhal")]).unwrap();
        assert!(recall(&conn, "walrus", None, 10)
            .unwrap()
            .sources
            .is_empty());
        assert_eq!(ids(&recall(&conn, "narwhal", None, 10).unwrap()), ["c1"]);
        replace_chat(&conn, "c1", &[]).unwrap();
        assert_eq!(row(&status(&conn).unwrap(), "claude").messages, 0);

        let status_of = |id: &str| {
            replace_chat(&conn, id, &[said(Role::User, "x")])
                .unwrap_err()
                .status
        };
        assert_eq!(status_of("nope"), 404);
        assert_eq!(status_of("p1"), 400);
    }

    #[test]
    fn recall_cites_its_sources_and_says_what_it_searched() {
        let (_dir, conn) = db();
        save(
            &conn,
            vec![
                chat("c1", "claude", "Tuesday notes"),
                chat("c2", "claude", "Pricing page"),
                chat("g1", "chatgpt", "Lunch"),
            ],
        );
        let ask = "What did I decide about pricing?";
        let answer = recall(&conn, ask, None, 10).unwrap();
        assert_eq!(answer.terms, ["pricing"]);
        assert_eq!(ids(&answer), ["c2"]);
        assert_eq!(answer.sources[0].matched_in, ["title"]);
        assert!(answer.titles_only);
        assert!(answer.note.starts_with("Only titles"), "{}", answer.note);
        assert!(answer.note.contains("is off"), "{}", answer.note);

        set_provider(&conn, "claude", true).unwrap();
        let answer = recall(&conn, ask, None, 10).unwrap();
        assert!(answer.titles_only, "on, but nothing has been saved");
        assert!(
            answer.note.contains("none has been saved"),
            "{}",
            answer.note
        );

        replace_chat(
            &conn,
            "c1",
            &[
                said(Role::User, "hello"),
                said(Role::Assistant, "Pricing stays at nine dollars a month"),
            ],
        )
        .unwrap();
        let answer = recall(&conn, ask, None, 10).unwrap();
        assert_eq!(ids(&answer), ["c1", "c2"], "text first, then titles");
        assert_eq!(answer.sources[0].matched_in, ["text"]);
        assert_eq!(answer.sources[0].item["url"], "https://claude.ai/chat/c1");
        assert_eq!(answer.sources[0].snippets[0].role, "assistant");
        assert!(answer.sources[0].snippets[0].text.contains("nine dollars"));
        assert!(!answer.titles_only);
        assert!(
            answer.note.contains("1 of 3 saved chats"),
            "{}",
            answer.note
        );

        // Asked about a provider with no text, the answer does not borrow Claude's coverage.
        assert!(recall(&conn, ask, Some("chatgpt"), 10).unwrap().titles_only);
        assert_eq!(recall(&conn, ask, None, 1).unwrap().sources.len(), 1);
        assert_eq!(
            recall(&conn, ask, Some("nobody"), 10).unwrap_err().status,
            400
        );
        assert_eq!(recall(&conn, " ?! ", None, 10).unwrap_err().status, 400);
        // Punctuation is not FTS syntax.
        recall(&conn, "pricing\" OR body:* -(", None, 10).unwrap();
        // A question made only of framing words still looks for something.
        assert_eq!(terms_of("what did we say"), ["what", "did", "we", "say"]);
    }

    #[test]
    fn a_keyword_search_keeps_every_word_and_a_question_keeps_its_acronyms() {
        for (query, terms) in [
            ("US taxes", vec!["us", "taxes"]),
            ("us taxes", vec!["us", "taxes"]),
            ("IT budget", vec!["it", "budget"]),
            ("chat history", vec!["chat", "history"]),
            ("WHO guidelines", vec!["who", "guidelines"]),
            ("What did I decide about US taxes?", vec!["us", "taxes"]),
            ("what did we decide about us taxes", vec!["us", "taxes"]),
            ("Did IT approve it?", vec!["it", "approve"]),
            ("WHAT DID I DECIDE ABOUT PRICING?", vec!["pricing"]),
            ("pricing pricing", vec!["pricing"]),
        ] {
            assert_eq!(terms_of(query), terms, "{query}");
        }
        let (_dir, conn) = db();
        save(
            &conn,
            vec![
                chat("c1", "claude", "US taxes"),
                chat("c2", "claude", "UK taxes"),
            ],
        );
        for query in ["US taxes", "What did I decide about US taxes?"] {
            assert_eq!(ids(&recall(&conn, query, None, 10).unwrap()), ["c1"]);
        }
    }

    #[test]
    fn terms_may_be_spread_over_one_chats_messages_but_not_over_two_chats() {
        let (_dir, conn) = db();
        save(
            &conn,
            ["c1", "c2", "c3", "c4"]
                .iter()
                .map(|id| chat(id, "claude", "Tuesday"))
                .collect(),
        );
        set_provider(&conn, "claude", true).unwrap();
        replace_chat(
            &conn,
            "c1",
            &[
                said(Role::User, "Did we settle the renewal?"),
                said(Role::User, "The renewal again."),
                said(Role::User, "And the renewal once more."),
                said(Role::User, "Renewal!"),
                said(Role::Assistant, "The invoice is due Friday."),
            ],
        )
        .unwrap();
        replace_chat(&conn, "c2", &[said(Role::User, "renewal only")]).unwrap();
        replace_chat(&conn, "c3", &[said(Role::User, "invoice only")]).unwrap();
        let answer = recall(&conn, "renewal invoice", None, 10).unwrap();
        assert_eq!(ids(&answer), ["c1"]);
        assert_eq!(answer.sources[0].matched_in, ["text"]);
        let snippets = &answer.sources[0].snippets;
        assert_eq!(snippets.len(), SNIPPETS_PER_CHAT);
        for term in ["renewal", "invoice"] {
            assert!(
                snippets
                    .iter()
                    .any(|snippet| snippet.text.to_lowercase().contains(term)),
                "the answer quotes no message with {term}"
            );
        }

        // Ranked before the limit: one message that says it all beats two that share it.
        replace_chat(
            &conn,
            "c4",
            &[said(Role::User, "the renewal invoice is paid")],
        )
        .unwrap();
        let answer = recall(&conn, "renewal invoice", None, 10).unwrap();
        assert_eq!(ids(&answer), ["c4", "c1"]);
        let answer = recall(&conn, "renewal invoice", None, 1).unwrap();
        assert_eq!(ids(&answer), ["c4"]);
        assert!(recall(&conn, "renewal walrus", None, 10)
            .unwrap()
            .sources
            .is_empty());
    }

    #[test]
    fn a_message_it_cannot_read_is_named_by_position_only() {
        for (raw, place) in [
            (json!([{ "role": "system", "text": CANARY }]), "Message 1"),
            (
                json!([{ "role": "user", "text": "a" }, { "role": "user", "text": " " }]),
                "Message 2",
            ),
            (json!({ "text": CANARY }), "messages must be"),
        ] {
            let Err(refused) = parse_messages(&raw) else {
                panic!("accepted {raw}");
            };
            assert_eq!(refused.status, 400);
            assert!(refused.message.contains(place), "{}", refused.message);
            assert!(!refused.message.contains(CANARY));
        }
    }
}
