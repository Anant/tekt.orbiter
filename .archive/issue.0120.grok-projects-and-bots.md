---
issue: 120
title: Grok projects and custom bots don't import or show in Orbiter
state: done
opened: 2026-12-09
closed: 2026-12-27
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
  `WORKSPACE_KIND_UNIFIED` on every row). The bundle's workspace kinds are `UNSPECIFIED`,
  `IMAGINE`, `IMAGINE_ALL`, `UNIFIED`, and `ALL`. None of them is a bot. Guessing `/bot/{id}`
  for a workspace would open the wrong page.
- `listAgents` as the import. The same socket serves it, and those rows carry
  `lastMessagePreview`. The sidebar's list is `bot.roster`, whose rows are an id, a name, and
  a time.
- `listTeamAgents`. That is the team directory, not the Bots section.
- `POST /rest/system-prompt/list`. The bundle names it, and the response carries prompt text.
  It is not this list.
- Calling `GET /rest/workspaces/{id}` for `isReadonly`, or any message endpoint.
- Storing `conversationStarters`. They can be prompt text.
- A Grok Bot switch in Settings. Bots import with Grok. A second switch would disagree with that one.
- Sweeping Grok projects, Grok bots, or Grok chats. The row does not record the account, so a
  sweep of one signed-in session would delete another account's rows, including a
  chat that appears only inside a workspace. Imports still add and file what they read.

## How a bot is told from a project

The public `cdn.grok.com` bundle (2026-12-09) builds `/project/{workspaceId}` for a workspace
and `/bot/{agentId}` for a bot. The Bots section loads `bot.roster` on `wss://grok.com/ws/bot/`
after a hello frame `{protocol_version, kind: bot_client}`. A conversation is filed under that
bot when the row's `botAgentId` is one the roster returned. `kind=CONVERSATION_KIND_BOT` is
read as well, because the history view drops that kind from the main chat list.

## Done when

Workspaces import as projects, bots import as projects tagged `bot` and open at `/bot/{id}`,
their chats are filed under them, and a test walks the recorded shape without keeping a message
field. A browser that already holds a pairing token gets that Grok import without pairing again.
