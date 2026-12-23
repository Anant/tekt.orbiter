---
issue: 329
title: "[N10] Opt-in message-text index per provider"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/329
owner: github
arkitype: [02, 03, 04]
prerequisites: []
---

# Opt-in message-text index per provider

GitHub issue 329 is the request. This file is the reading used while building it. It carries the
index half of the closed #62, and is the L1 step of `.knowledge/content.indexing.md`. Rahul pulled
it ahead of the roadmap on 2026-12-22, for voice recall.

## What

- `src-tauri/src/message_text.rs` holds a consent table, a text table and an FTS5 index of its own.
  A consent row is what "on" means. No row is off.
- Workspace API: `GET` and `PUT /message-text`, `PUT /message-text/chat`, `GET /recall`. All four
  need the pairing token. The window uses its own commands, so no page is given the token.
- Settings → Providers & Sync has one switch per provider, and a Recall box.
- Recall returns the saved chats an answer came from, and a sentence saying what was searched. A
  chat matches when its messages hold every term between them.

## What is not here

- **Nothing captures message text yet.** Orbiter Link reads lists, not conversations. The API can
  accept text; no shipped reader sends it. Until one does, a provider that is on stays empty, and
  Settings says so.
- **Voice does not call recall yet.** The phrase grammar belongs to N12 (#331).

## Open, for Rahul

- **Encryption.** The roadmap says to *require* encryption before message text, and the issue says
  not to block on it. Those conflict. This lands with the text in plain SQLite and says so in
  Settings. Turning a provider on is the only way to be exposed to it.
- **One token opens everything.** The message-text routes need the pairing token, ahead of N4
  (#323) asking for it on the whole workspace API. A copied MCP connection holds that same token.
  The MCP tools never return text, but an agent that can also make its own HTTP requests could
  call `/recall` with it, or turn a provider on. A token of its own for message text would close
  that.

## Ruled out

- Keeping consent in workspace `settings`. A stale window save, a restored backup or another
  window's merge could turn it on.
- One switch for every provider, or `all` as a provider name.
- Adding text to `items_fts`, `index::search`, `Hit` or the workspace document. Find, MCP, the
  companion service and backups read those.
- Letting the caller name the provider when it sends text. The saved row's provider decides.
- A plain `DELETE` when turning off. The words stay in freed pages, FTS segments and the
  write-ahead log. Off scrubs all three, and says so when another process stops it finishing.
- Offering the switch after a deletion that could not finish. The provider already reads as off, so
  the switch would turn it back on. `purgePending` offers a retry, and on is refused until it works.
- Dropping question words from a keyword search. "US taxes" is not a question about "taxes".
- Message-text calls from a browser page over HTTP. It would need the token, so it is told to use
  the desktop app.
- An answer that only lists titles without saying that only titles were searched.
- Guessing at undocumented provider conversation endpoints to have something to store.

## Done when

- Every provider starts off, and turning one on leaves the rest off.
- With text off, a marker word sent through a window save, a browser import and the text route is
  in no database file, no error and no MCP answer.
- Turning a provider off leaves none of its text in any database file, and keeps its saved chats.
