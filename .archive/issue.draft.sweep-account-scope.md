---
issue: draft
title: sweep account scope
state: done
opened: 2026-12-22
closed: 2026-12-30
github:
owner: file
arkitype: [02, 03]
prerequisites: [issue.0031.accounts-and-chat-types.md]
---

# Stop a workspace sweep from deleting another account's chats

Child of #31. Wave 1 Lane 1, P0 data safety (N1a + N1b).

## What

Imported rows currently carry no account identifier. When a user imports Account A
for Claude or ChatGPT, rows from Account B look deleted upstream and
`sweep_workspace` deletes them, including pinned rows and rows with notes.
Tombstones then block re-import.

## Why it matters

A second sign-in on the same provider is enough to wipe the first account's
index. That is data loss, not a stale row.

## What this change does

- N1a: a sweep deletes nothing when the incoming list or a stored row has no
  verified account identifier. A sweep never auto-deletes a pinned row or a row
  with a user note.
- N1b: each provider stamps a stable `accountId` on the import payload when it
  can read one (Claude organization uuid, ChatGPT `account.id` / `user.id`, Grok
  `userId`, Gemini Gaia id, Copilot user id). The store keeps `account_id`. A
  sweep is scoped to `(provider, account_id)` when both sides have a matching
  non-empty value.

## Ruled out

- Storing an email address as the account identifier. Issue 31 already ruled
  that out; the id is the provider's own key.
- Sweeping Grok, Gemini, or Copilot lists in this change. Those scanners still
  do not claim a complete list. Stamping the account is what makes a later
  sweep safe.
- Find and Projects filters by account. That remains #31.
- Deleting a pinned or noted row because the provider list omitted it. The
  person marked that row; an import does not overrule them.

## Done when

Importing Account A leaves Account B's chats, pins, and notes in place. An
import with no account identifier deletes nothing. A Rust regression covers
500 Account A chats plus 100 Account B chats.
