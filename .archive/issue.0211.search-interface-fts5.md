---
issue: 211
title: "[W7-0.7] Search interface and SQLite FTS5 over items"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/211
owner: github
arkitype: [02, 03, 04]
prerequisites: [issue.0206.content-indexing-decision.md]
---

# Search interface and SQLite FTS5 over items

GitHub issue 211 is the request. Phase 1 indexes L0 metadata only, as
`.knowledge/content.indexing.md` decided under #206.

## What

One interface, `index::search(SearchQuery) -> Vec<Hit>`, replaces the substring
search MCP used and the all-words find the popup used. The window, `GET /search`,
MCP, and a later voice caller all go through it.

`items_fts` holds `id UNINDEXED`, `title`, `url`, `provider`, `note`, and `tags`.
A write to `items` or `item_tags` updates that table in the same transaction.
Startup uses a versioned schema and an integrity check of the indexed text, not a
row-count comparison: a rename leaves the count unchanged.

Ranking is BM25 with title above tags above note, then URL and provider, then
pinned, then most recently updated. If FTS returns nothing, or the query is
substring-only, the previous scan still runs so URL, provider, title, notes, tags,
and the existing filters keep the coverage they have today.

`sqlite-vec` can sit behind the same interface later. This change does not add
that dependency.

## Why it matters

Find, the popup, and MCP each scanned titles in a different function. A ranked
index is what voice search will call, and it has to stay inside the L0 boundary:
no message bodies, no transcripts.

## Ruled out

- Indexing T2 message bodies or transcripts in `items_fts`.
- Rebuilding the FTS table only when the row count differs.
- Passing the typed query through to FTS `MATCH` unchanged.
- A Lunr index in the window. It cannot serve Rust, HTTP, or voice.
- Adding `sqlite-vec` in this change.
- Changing the L0/L1/L2 decision in `.knowledge/content.indexing.md`.

## Done when

- A unit test shows FTS5 is compiled into the bundled SQLite.
- Parity tests cover URL, provider, title, notes, tags, substring, and filters.
- BM25 order is title, then tags, then note, then pinned, then most recent.
- Rename, reimport, delete, tag update, backup restore, and malformed queries
  leave search consistent and do not panic.
- Benchmarks at 1,000 / 10,000 / 100,000 indexed threads are recorded.
