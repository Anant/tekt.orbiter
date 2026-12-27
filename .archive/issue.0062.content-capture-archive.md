---
issue: 62
title: Content capture and archive: decision record
state: done
opened: 2026-12-05
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/62
owner: github
arkitype: [00, 02]
prerequisites: []
---

# Content capture and archive

GitHub issue 62 is the request. Indexing is decided in
`.knowledge/content.indexing.md` (#206). Archive target, capture mechanism,
retention against a provider delete, and the browsable map stay open here for
v0.6. This issue stays open.

## What

Decide whether, how and where Orbiter saves full chat content and archives
everything the person has organised.

## Decided (indexing)

Phase 1 indexes L0 only: titles, names, URLs, notes and tags. L1 (request/reply
text, opt-in per provider, local, encrypted when synced) and L2 (model-made
compacted chats) are deferred to v0.6, in a separate table and FTS index. See
`.knowledge/content.indexing.md`, principle 2 (#205), and #211.

## Still open

- Capture mechanism (extension, browser control, or provider exports).
- Archive target and format.
- Retention when a chat is deleted at the provider (#9).
- Whether the browsable map belongs here or in its own issue.
- Move-chat as a transient exception (D3), which is not L1 storage.

## Ruled out

- Closing this issue from the #206 record.
- Storing T2 content in Phase 1.
- Mixing L1/L2 into the L0 index.

## Done when

#62 is re-scoped to v0.6 with a link to the merged record, and the remaining
archive questions have their own decisions. Do not close without Rahul's OK.
