---
issue: 120
title: Grok projects and custom bots don't import or show in Orbiter
state: in-progress
opened: 2026-12-09
closed:
github: https://github.com/Anant/tekt.orbiter/issues/120
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Grok projects and custom bots

The GitHub issue is the report. This file records what was ruled in and out while building it.

## What was confirmed

A signed-in grok.com session (keys and types only) and the public page bundle agree on the list
the sidebar uses:

- `GET /rest/workspaces?pageSize=50&orderBy=ORDER_BY_LAST_USE_TIME&kind=WORKSPACE_KIND_ALL`
  returns `{ workspaces }`. A `nextPageToken` is followed when it is present. A full page with
  no token is read again at page size 200, because a short page (11 rows, no token) is the end
  and a full page might be a cap.
- `GET /rest/workspaces/shared` is the same shape. The session's shared list was empty.
- `GET /rest/app-chat/conversations?workspaceId=` pages that project's chats with `pageToken`.
  The open links are `https://grok.com/project/{workspaceId}` and `https://grok.com/c/{conversationId}`.
- Cookies only. No Authorization header. A failed read is retried once with `x-xai-request-id`.

## Ruled out

- Marking a workspace as a bot. The session found no field that splits the sidebar's Bots and
  Projects sections. `conversationStarters`, `isPublic`, and `kind` do not do it (`kind` was
  `WORKSPACE_KIND_UNIFIED` on every row). The bundle's Bots section is a websocket `listAgents`
  command, not a key on this list. Guessing `/bot/{id}` for a row would open the wrong page.
- `POST /rest/system-prompt/list`. The bundle names it, and the response carries prompt text.
  It is not this list.
- Calling `GET /rest/workspaces/{id}` for `isReadonly`, or any message endpoint.
- Storing `conversationStarters`. They can be prompt text.
- Sweeping Grok projects or Grok chats. The row does not record the account, so a
  sweep of one signed-in session would delete another account's rows, including a
  chat that appears only inside a workspace. Imports still add and file what they read.

## Done when

Workspaces import as projects, their chats are filed under them, and a test walks the recorded
shape without keeping a message field. Bots stay unmarked until a row says which they are.
