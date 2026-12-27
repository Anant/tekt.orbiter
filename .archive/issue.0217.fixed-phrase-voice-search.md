---
issue: 217
title: "[W7-1.4a] Fixed-phrase voice search (deterministic intent grammar, no model call)"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/217
owner: github
arkitype: [03]
prerequisites: []
---

# Fixed-phrase voice search

GitHub issue #217 (`W7-1.4a`). This file is our reading of it, and a record of how it was built.

## What

A deterministic grammar in `src-tauri/src/voice/intent.rs` that turns a recognised utterance into
one of three intents and runs it against a local search index:

- `find <query>` — search Orbiter
- `open <target>` — search, then open the top hit's saved link
- `search <query> in <provider>` — the same search, scoped to one provider

The grammar talks to a `SearchIndex` trait. Today's adapter is `CurrentIndex`, which calls
`index::find`. When #211 lands, FTS5 implements the same trait and the grammar does not change.

Default install: zero model calls. Unmatched speech is `Unresolved`, not a silent model route
(#234). A URL on an `Open` result is copied from the index hit. Zero hits is a typed
`Outcome::ZeroHits` with a message that names the query.

## Why it matters

Principle 1: a fresh install never calls a model. Principle 6: no hits has to say so. Voice
search is how Phase 1A finds a saved thread without typing; if the grammar invented a provider
URL, or asked a model by default, both of those rules would already be broken.

## Ruled out

- **A model call on the default path.** AI intent routing is #234, opt-in, and depends on this
  issue. The grammar API takes no model client.
- **Inventing a URL** from the utterance, a provider host, or a guessed path. `open` of a URL
  that is not on an index item is zero hits.
- **Treating unmatched speech as a find.** #234 needs those utterances to stay unresolved.
- **Bare `search <query>`** without `in <provider>`. The fixed phrase is the scoped form; find
  is the unscoped one. *Superseded by #331: the verb is the action, so bare `search` is a find.*
- **Importing Tauri or OS types** into `voice/`. Opening the saved link is the caller's job,
  after this module has returned the hit.
- **Waiting on #211.** The trait is the seam; the current substring/`find` path is enough to
  resolve intents until FTS5 merges.
- **Any code from `opendive`.** Written fresh (#205, decision 2).

## Done when

The PR merges to `dev` with the grammar tests green: find, open, provider-scoped search, zero
hits, no invented URLs, and no model client invoked.
