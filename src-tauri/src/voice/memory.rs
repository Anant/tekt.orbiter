//! The saved index behind `intent::MemoryIndex` (#331). This is the only file in `voice/` that
//! knows the index is SQLite, so the grammar and a build with no index never open one.

use crate::voice::intent::{Hit, MemoryIndex, Scope, SearchQuery};
use rusqlite::Connection;
use std::sync::{Mutex, PoisonError};

pub fn search(conn: &Connection, query: &SearchQuery) -> Result<Vec<Hit>, String> {
    let hits = crate::index::search(
        conn,
        &crate::index::SearchQuery {
            text: query.text.clone(),
            provider: query.provider.clone(),
            kind: match query.scope {
                Scope::All => None,
                scope => Some(scope.word().to_string()),
            },
            // The window's Projects list leaves bots out, and a spoken "project" means that list.
            exclude_bots: query.scope == Scope::Project,
            limit: Some(query.limit),
            ..crate::index::SearchQuery::default()
        },
    )?;
    Ok(hits
        .iter()
        .filter_map(|hit| Hit::from_public_item(&hit.item))
        .collect())
}

pub fn lookup_url(conn: &Connection, url: &str) -> Result<Vec<Hit>, String> {
    let rows = crate::index::list(conn, None, None, usize::MAX)?;
    Ok(rows
        .iter()
        .filter_map(Hit::from_public_item)
        .filter(|hit| hit.url == url)
        .collect())
}

/// Owns its connection, so a voice search never waits on the window's database lock.
pub struct SavedIndex(Mutex<Connection>);

impl SavedIndex {
    pub fn new(conn: Connection) -> Self {
        Self(Mutex::new(conn))
    }
}

impl MemoryIndex for SavedIndex {
    fn search(&self, query: &SearchQuery) -> Result<Vec<Hit>, String> {
        search(
            &self.0.lock().unwrap_or_else(PoisonError::into_inner),
            query,
        )
    }

    fn lookup_url(&self, url: &str) -> Result<Vec<Hit>, String> {
        lookup_url(&self.0.lock().unwrap_or_else(PoisonError::into_inner), url)
    }
}
