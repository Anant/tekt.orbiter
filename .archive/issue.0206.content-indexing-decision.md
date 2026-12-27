---
issue: 206
title: "[W7-0.2] #62 decision record: content indexing stays deferred to v0.6"
state: done
opened: 2026-12-20
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/206
owner: github
arkitype: [00, 02]
prerequisites: [issue.0205.principles-prd-voice-assist.md]
---

# #62 decision record: content indexing stays deferred to v0.6

GitHub issue 206 is the request. This file is the reading used while writing the
record. The record itself is `.knowledge/content.indexing.md`.

Depends on #205 (merged to `dev` in PR #238). Sets the L0 metadata boundary #211
FTS5 search depends on.

## What

Write the #62 decision record aligned with principle 2:

- **L0 (Phase 1):** titles, names, URLs, notes and tags only, for ranked search.
- **L1/L2 (deferred to v0.6, opt-in, not permanently ruled out):** L1 request/reply
  text, opt-in per provider, local, encrypted when synced; L2 model-made compacted
  chats. Own table and FTS index so either can be deleted whole.

Phase 1 voice search and dictation index titles, notes and tags only (plus the rest
of L0). Code and tests still forbid storing provider conversation content (T2).

## Why it matters

#211 cannot choose FTS columns until L0 is a written boundary. #62 cannot be
re-scoped to v0.6 until the stepped plan is a record rather than a sentence in
principle 2.

## Ruled out

- Message text in Phase 1.
- L1/L2 in the L0 tables or the L0 FTS index.
- L1 enabled for every provider at once.
- Treating deferral as a permanent ban.
- Closing #62, or any other issue, from this change.
- Commenting the #62 re-scope before the record is merged.

## Done when

- `.knowledge/content.indexing.md` is on `dev`, cross-linked to #62, #205 and #211.
- Existing tests still show T2 content is not stored.
- After merge: a comment on #62 re-scopes it to v0.6 and links the record. #62 stays
  open.
