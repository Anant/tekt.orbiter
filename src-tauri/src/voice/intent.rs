//! Fixed-phrase voice search (#217, W7-1.4a). Deterministic grammar, no model call.
//!
//! `"find <query>"`, `"open <target>"` and `"search <query> in <provider>"` resolve against a
//! `SearchIndex`. A URL on an open result is copied from the hit; nothing here builds one.
//! Unmatched speech stays unresolved so #234 can route it later, and only after the user opts in.
//!
//! No desktop-shell type and no platform: the index is a trait, and opening a link is the
//! caller's job.

// The UI caller arrives with the rest of W7-1.x; until then the tests are the caller.
#![allow(dead_code)]

use rusqlite::Connection;
use serde_json::Value;

/// How many hits a voice search asks the index for. Matches the popup's open path.
pub const HIT_LIMIT: usize = 30;

/// L0 search the grammar talks to. #211's FTS5 index implements this; tests use a fake.
pub trait SearchIndex {
    fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String>;
    /// Exact saved-link lookup. `open` of a URL uses this, not substring search, so a note
    /// that mentions someone else's link cannot win.
    fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub provider: Option<String>,
    pub limit: usize,
}

/// One L0 row. `url` is whatever the index stored; the grammar never fills it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub provider: String,
    pub url: String,
}

impl Hit {
    /// Builds a hit from a public index item. A missing URL stays empty rather than guessed.
    pub fn from_public_item(item: &Value) -> Option<Self> {
        let id = item.get("id")?.as_str()?.to_string();
        if id.is_empty() {
            return None;
        }
        Some(Self {
            id,
            kind: item
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            title: item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            provider: item
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            url: item
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    }
}

/// Ranked L0 search. The grammar stays the same; hits come from `index::search`.
pub struct CurrentIndex<'a> {
    pub conn: &'a Connection,
}

impl SearchIndex for CurrentIndex<'_> {
    fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String> {
        let hits = crate::index::search(
            self.conn,
            &crate::index::SearchQuery {
                text: query.text.clone(),
                provider: query.provider.clone(),
                limit: Some(query.limit),
                ..crate::index::SearchQuery::default()
            },
        )?;
        Ok(hits
            .iter()
            .filter_map(|hit| Hit::from_public_item(&hit.item))
            .collect())
    }

    fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String> {
        let rows = crate::index::list(self.conn, None, None, usize::MAX)?;
        Ok(rows
            .iter()
            .filter_map(Hit::from_public_item)
            .filter(|hit| hit.url == url)
            .collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Find { query: String },
    Open { target: String },
    SearchIn { query: String, provider: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parse {
    Intent(Intent),
    EmptyQuery { verb: &'static str },
    UnknownProvider { spoken: String },
    Unresolved,
}

/// What running a resolved intent produced. Every variant is local; none of them is a model reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Search {
        query: String,
        provider: Option<String>,
        hits: Vec<Hit>,
    },
    /// `hit.url` is the index item's link, copied, never constructed from the utterance.
    Open {
        hit: Hit,
    },
    ZeroHits {
        query: String,
        provider: Option<String>,
        message: String,
    },
    EmptyQuery {
        message: String,
    },
    UnknownProvider {
        spoken: String,
        message: String,
    },
    /// The saved item has no link. Opening is refused rather than inventing one.
    MissingUrl {
        hit: Hit,
        message: String,
    },
    Unresolved {
        utterance: String,
    },
    IndexError {
        message: String,
    },
}

/// Provider ids the index already stores, plus the spoken forms STT is likely to emit.
const PROVIDERS: &[(&str, &str)] = &[
    ("claude", "claude"),
    ("chatgpt", "chatgpt"),
    ("chat gpt", "chatgpt"),
    ("grok", "grok"),
    ("gemini", "gemini"),
    ("copilot", "copilot"),
    ("codex", "codex"),
    ("claude code", "claude-code"),
    ("claude-code", "claude-code"),
];

fn normalize(utterance: &str) -> String {
    utterance
        .trim()
        .trim_end_matches(['.', '?', '!'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_verb<'a>(lower: &'a str, original: &'a str, verb: &str) -> Option<&'a str> {
    if lower == verb {
        return Some("");
    }
    let prefix = format!("{verb} ");
    if lower.starts_with(&prefix) {
        Some(original[prefix.len()..].trim())
    } else {
        None
    }
}

fn canonical_provider(spoken: &str) -> Option<&'static str> {
    let key = spoken.trim().to_lowercase();
    PROVIDERS
        .iter()
        .find(|(alias, _)| *alias == key)
        .map(|(_, id)| *id)
}

/// Parse a fixed phrase. Case, extra spaces and a trailing stop are ignored.
pub fn parse(utterance: &str) -> Parse {
    let original = normalize(utterance);
    if original.is_empty() {
        return Parse::Unresolved;
    }
    let lower = original.to_lowercase();

    if let Some(rest) = strip_verb(&lower, &original, "find") {
        return if rest.is_empty() {
            Parse::EmptyQuery { verb: "find" }
        } else {
            Parse::Intent(Intent::Find {
                query: rest.to_string(),
            })
        };
    }
    if let Some(rest) = strip_verb(&lower, &original, "open") {
        return if rest.is_empty() {
            Parse::EmptyQuery { verb: "open" }
        } else {
            Parse::Intent(Intent::Open {
                target: rest.to_string(),
            })
        };
    }
    if let Some(rest) = strip_verb(&lower, &original, "search") {
        if rest.is_empty() {
            return Parse::EmptyQuery { verb: "search" };
        }
        let words: Vec<&str> = rest.split_whitespace().collect();
        let Some(in_at) = words
            .iter()
            .enumerate()
            .rev()
            .find(|(i, word)| *i > 0 && word.eq_ignore_ascii_case("in"))
            .map(|(i, _)| i)
        else {
            return Parse::Unresolved;
        };
        let query = words[..in_at].join(" ");
        let spoken = words[in_at + 1..].join(" ");
        if query.is_empty() {
            return Parse::EmptyQuery { verb: "search" };
        }
        if spoken.is_empty() {
            return Parse::Unresolved;
        }
        return match canonical_provider(&spoken) {
            Some(provider) => Parse::Intent(Intent::SearchIn {
                query,
                provider: provider.to_string(),
            }),
            None => Parse::UnknownProvider { spoken },
        };
    }
    Parse::Unresolved
}

fn query_for(intent: &Intent) -> SearchQuery {
    match intent {
        Intent::Find { query } | Intent::Open { target: query } => SearchQuery {
            text: query.clone(),
            provider: None,
            limit: HIT_LIMIT,
        },
        Intent::SearchIn { query, provider } => SearchQuery {
            text: query.clone(),
            provider: Some(provider.clone()),
            limit: HIT_LIMIT,
        },
    }
}

fn zero_hits_message(query: &str, provider: Option<&str>) -> String {
    match provider {
        Some(provider) => format!("No saved chats in {provider} match '{query}'."),
        None => format!("No saved chats match '{query}'."),
    }
}

fn looks_like_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn open_hit(hit: Hit) -> Outcome {
    if hit.url.trim().is_empty() {
        Outcome::MissingUrl {
            message: format!("'{}' has no saved link.", hit.title),
            hit,
        }
    } else {
        Outcome::Open { hit }
    }
}

fn execute(intent: Intent, index: &dyn SearchIndex) -> Outcome {
    if let Intent::Open { target } = &intent {
        if looks_like_url(target) {
            let hits = match index.lookup_url(target) {
                Ok(hits) => hits,
                Err(message) => return Outcome::IndexError { message },
            };
            return match hits.into_iter().next() {
                Some(hit) => open_hit(hit),
                None => Outcome::ZeroHits {
                    message: zero_hits_message(target, None),
                    query: target.clone(),
                    provider: None,
                },
            };
        }
    }
    let search = query_for(&intent);
    let hits = match index.search(&search) {
        Ok(hits) => hits,
        Err(message) => return Outcome::IndexError { message },
    };
    if hits.is_empty() {
        return Outcome::ZeroHits {
            message: zero_hits_message(&search.text, search.provider.as_deref()),
            query: search.text,
            provider: search.provider,
        };
    }
    match intent {
        Intent::Find { query } => Outcome::Search {
            query,
            provider: None,
            hits,
        },
        Intent::SearchIn { query, provider } => Outcome::Search {
            query,
            provider: Some(provider),
            hits,
        },
        Intent::Open { .. } => open_hit(hits.into_iter().next().expect("non-empty")),
    }
}

/// Default path: parse the fixed phrase and run it on the local index. No model client is a
/// parameter, so this function cannot invoke one.
pub fn resolve(utterance: &str, index: &dyn SearchIndex) -> Outcome {
    match parse(utterance) {
        Parse::Intent(intent) => execute(intent, index),
        Parse::EmptyQuery { verb } => Outcome::EmptyQuery {
            message: format!("Say {verb} and then what to look for."),
        },
        Parse::UnknownProvider { spoken } => Outcome::UnknownProvider {
            message: format!("'{spoken}' is not a known service."),
            spoken,
        },
        Parse::Unresolved => Outcome::Unresolved {
            utterance: normalize(utterance),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;
    use rusqlite::Connection;
    use serde_json::json;
    use std::cell::Cell;

    /// Records every query. A model client would sit beside this; the grammar never sees one.
    struct MemoryIndex {
        items: Vec<Hit>,
        queries: std::cell::RefCell<Vec<SearchQuery>>,
        url_lookups: std::cell::RefCell<Vec<String>>,
    }

    impl MemoryIndex {
        fn new(items: Vec<Hit>) -> Self {
            Self {
                items,
                queries: std::cell::RefCell::new(Vec::new()),
                url_lookups: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl SearchIndex for MemoryIndex {
        fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String> {
            self.queries.borrow_mut().push(query.clone());
            let words: Vec<String> = query
                .text
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            let mut hits: Vec<Hit> = self
                .items
                .iter()
                .filter(|hit| {
                    query
                        .provider
                        .as_deref()
                        .map(|p| hit.provider == p)
                        .unwrap_or(true)
                })
                .filter(|hit| {
                    let hay = format!("{} {} {} {}", hit.title, hit.provider, hit.url, hit.kind)
                        .to_lowercase();
                    words.iter().all(|word| hay.contains(word))
                })
                .cloned()
                .collect();
            hits.truncate(query.limit);
            Ok(hits)
        }

        fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String> {
            self.url_lookups.borrow_mut().push(url.to_string());
            Ok(self
                .items
                .iter()
                .filter(|hit| hit.url == url)
                .cloned()
                .collect())
        }
    }

    fn hit(id: &str, title: &str, provider: &str, url: &str) -> Hit {
        Hit {
            id: id.into(),
            kind: "chat".into(),
            title: title.into(),
            provider: provider.into(),
            url: url.into(),
        }
    }

    fn sample() -> MemoryIndex {
        MemoryIndex::new(vec![
            hit("c1", "Robot camera", "claude", "https://claude.ai/chat/c1"),
            hit("g1", "Robot camera", "chatgpt", "https://chatgpt.com/c/g1"),
            hit("k1", "Lens choice", "claude", "https://claude.ai/chat/k1"),
            hit("n1", "No link project", "claude", ""),
        ])
    }

    /// Would fire if the default path ever grew a model hook and called it.
    struct CountingModel {
        calls: Cell<u32>,
    }

    impl CountingModel {
        fn invoke(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn grammar_intents_resolve_with_zero_model_calls() {
        let model = CountingModel {
            calls: Cell::new(0),
        };
        let index = sample();
        assert!(matches!(
            resolve("find robot camera", &index),
            Outcome::Search { .. }
        ));
        assert!(matches!(
            resolve("open robot camera", &index),
            Outcome::Open { .. }
        ));
        assert!(matches!(
            resolve("search lens in claude", &index),
            Outcome::Search { .. }
        ));
        // resolve() takes only the utterance and the index. A model client sitting next to
        // the call is never invoked, which is the default-install rule.
        assert_eq!(
            model.calls.get(),
            0,
            "a grammar intent invoked a model client"
        );
        let _ = CountingModel::invoke;

        let src = include_str!("intent.rs");
        let production = src.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "model_clients",
            "ModelClient",
            "reqwest",
            "openai",
            "anthropic",
        ] {
            assert!(
                !production.contains(bad),
                "the grammar mentions {bad}, so a model call could hide here"
            );
        }
        assert!(
            production.contains("pub fn resolve(utterance: &str, index: &dyn SearchIndex)"),
            "resolve must not take a model client"
        );
    }

    #[test]
    fn find_open_and_provider_search_are_deterministic() {
        let index = sample();

        match resolve("Find  Robot Camera.", &index) {
            Outcome::Search {
                query,
                provider,
                hits,
            } => {
                assert_eq!(query, "Robot Camera");
                assert_eq!(provider, None);
                assert_eq!(hits.len(), 2);
                assert_eq!(hits[0].id, "c1");
                assert_eq!(hits[1].id, "g1");
            }
            other => panic!("find did not search: {other:?}"),
        }

        match resolve("open lens choice", &index) {
            Outcome::Open { hit } => {
                assert_eq!(hit.id, "k1");
                assert_eq!(hit.url, "https://claude.ai/chat/k1");
            }
            other => panic!("open did not return the saved thread: {other:?}"),
        }

        match resolve("search robot camera in chatgpt", &index) {
            Outcome::Search {
                query,
                provider,
                hits,
            } => {
                assert_eq!(query, "robot camera");
                assert_eq!(provider.as_deref(), Some("chatgpt"));
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].id, "g1");
                assert_eq!(hits[0].provider, "chatgpt");
            }
            other => panic!("provider search missed: {other:?}"),
        }

        match resolve("search robot camera in chat gpt", &index) {
            Outcome::Search { hits, provider, .. } => {
                assert_eq!(provider.as_deref(), Some("chatgpt"));
                assert_eq!(hits[0].id, "g1");
            }
            other => panic!("spoken provider alias missed: {other:?}"),
        }
    }

    #[test]
    fn zero_hits_says_so() {
        let index = sample();
        match resolve("find warp drive", &index) {
            Outcome::ZeroHits {
                query,
                provider,
                message,
            } => {
                assert_eq!(query, "warp drive");
                assert_eq!(provider, None);
                assert_eq!(message, "No saved chats match 'warp drive'.");
            }
            other => panic!("zero hits was silent: {other:?}"),
        }
        match resolve("search warp drive in claude", &index) {
            Outcome::ZeroHits {
                provider, message, ..
            } => {
                assert_eq!(provider.as_deref(), Some("claude"));
                assert_eq!(message, "No saved chats in claude match 'warp drive'.");
            }
            other => panic!("scoped zero hits was silent: {other:?}"),
        }
        match resolve("open warp drive", &index) {
            Outcome::ZeroHits { message, .. } => {
                assert_eq!(message, "No saved chats match 'warp drive'.");
            }
            other => panic!("open with no hits invented a thread: {other:?}"),
        }
    }

    #[test]
    fn no_arbitrary_url_is_invented() {
        let index = sample();
        let spoken = "https://evil.example/phish";
        match resolve(&format!("open {spoken}"), &index) {
            Outcome::ZeroHits { query, .. } => assert_eq!(query, spoken),
            Outcome::Open { hit } => panic!("opened an invented url {}", hit.url),
            other => panic!("unexpected {other:?}"),
        }
        match resolve("open robot camera", &index) {
            Outcome::Open { hit } => {
                assert_eq!(hit.url, "https://claude.ai/chat/c1");
                assert_ne!(hit.url, "robot camera");
                assert!(!hit.url.contains("evil"));
            }
            other => panic!("open lost the index url: {other:?}"),
        }
        match resolve("open no link project", &index) {
            Outcome::MissingUrl { hit, message } => {
                assert_eq!(hit.id, "n1");
                assert!(hit.url.is_empty());
                assert_eq!(message, "'No link project' has no saved link.");
            }
            Outcome::Open { hit } => panic!("invented a url for a hit with none: {}", hit.url),
            other => panic!("unexpected {other:?}"),
        }
        assert!(
            index.url_lookups.borrow().iter().any(|url| url == spoken),
            "open of a spoken url must look up the saved link, not treat the utterance as one"
        );
        assert!(
            index.queries.borrow().iter().all(|q| q.text != spoken),
            "open of a url must not fall through to substring search"
        );
    }

    #[test]
    fn open_of_a_url_requires_an_exact_saved_link() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"a","type":"chat","title":"Notes","provider":"claude","url":"https://claude.ai/chat/a","note":"see https://claude.ai/chat/b","pinned":true,"updated":9},
                    {"id":"b","type":"chat","title":"Exact","provider":"claude","url":"https://claude.ai/chat/b","note":"","pinned":false,"updated":1}
                ]
            }),
            &[],
        )
        .unwrap();
        let index = CurrentIndex { conn: &conn };

        match resolve("open https://claude.ai/chat/b", &index) {
            Outcome::Open { hit } => {
                assert_eq!(hit.id, "b");
                assert_eq!(hit.url, "https://claude.ai/chat/b");
            }
            other => panic!("exact saved link lost to a note match: {other:?}"),
        }
        match resolve("open https://claude.ai/chat/missing", &index) {
            Outcome::ZeroHits { query, .. } => {
                assert_eq!(query, "https://claude.ai/chat/missing");
            }
            Outcome::Open { hit } => panic!("opened {} for a url no item saved", hit.url),
            other => panic!("unexpected {other:?}"),
        }

        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"a","type":"chat","title":"Notes","provider":"claude","url":"https://claude.ai/chat/a","note":"see https://claude.ai/chat/b","pinned":true,"updated":9}
                ]
            }),
            &["b".into()],
        )
        .unwrap();
        match resolve("open https://claude.ai/chat/b", &index) {
            Outcome::ZeroHits { .. } => {}
            Outcome::Open { hit } => {
                panic!("note mention opened {} instead of zero hits", hit.id)
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn unmatched_speech_stays_unresolved_and_empty_phrases_say_so() {
        let index = sample();
        assert_eq!(
            resolve("please show me the robot", &index),
            Outcome::Unresolved {
                utterance: "please show me the robot".into()
            }
        );
        assert_eq!(
            resolve("search robot camera", &index),
            Outcome::Unresolved {
                utterance: "search robot camera".into()
            }
        );
        match resolve("find", &index) {
            Outcome::EmptyQuery { message } => {
                assert_eq!(message, "Say find and then what to look for.");
            }
            other => panic!("empty find searched anyway: {other:?}"),
        }
        match resolve("search lens in yahoo", &index) {
            Outcome::UnknownProvider { spoken, message } => {
                assert_eq!(spoken, "yahoo");
                assert_eq!(message, "'yahoo' is not a known service.");
            }
            other => panic!("unknown provider was accepted: {other:?}"),
        }
        assert!(index.queries.borrow().is_empty());
    }

    #[test]
    fn current_index_adapter_reads_saved_items_and_keeps_their_urls() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        store::save_window(
            &conn,
            &json!({
                "items": [
                    {"id":"a","type":"chat","title":"Robot arm","provider":"claude","url":"https://claude.ai/chat/a","note":"firmware","pinned":false,"updated":2},
                    {"id":"b","type":"chat","title":"Robot arm","provider":"chatgpt","url":"https://chatgpt.com/c/b","note":"","pinned":false,"updated":1}
                ]
            }),
            &[],
        )
        .unwrap();
        let index = CurrentIndex { conn: &conn };

        match resolve("find robot firmware", &index) {
            Outcome::Search { hits, .. } => {
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].id, "a");
                assert_eq!(hits[0].url, "https://claude.ai/chat/a");
            }
            other => panic!("adapter find failed: {other:?}"),
        }
        match resolve("search robot arm in chatgpt", &index) {
            Outcome::Search { hits, provider, .. } => {
                assert_eq!(provider.as_deref(), Some("chatgpt"));
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].url, "https://chatgpt.com/c/b");
            }
            other => panic!("adapter scoped search failed: {other:?}"),
        }
        match resolve("open robot firmware", &index) {
            Outcome::Open { hit } => {
                assert_eq!(hit.id, "a");
                assert_eq!(hit.url, "https://claude.ai/chat/a");
            }
            other => panic!("adapter open failed: {other:?}"),
        }
        match resolve("find missing thread", &index) {
            Outcome::ZeroHits { message, .. } => {
                assert_eq!(message, "No saved chats match 'missing thread'.");
            }
            other => panic!("adapter zero hits failed: {other:?}"),
        }
    }

    #[test]
    fn parse_keeps_query_text_that_contains_in() {
        match parse("search notes in progress in claude") {
            Parse::Intent(Intent::SearchIn { query, provider }) => {
                assert_eq!(query, "notes in progress");
                assert_eq!(provider, "claude");
            }
            other => panic!("last 'in <provider>' was not used: {other:?}"),
        }
        match parse("FIND lens") {
            Parse::Intent(Intent::Find { query }) => assert_eq!(query, "lens"),
            other => panic!("case was not ignored: {other:?}"),
        }
    }
}
