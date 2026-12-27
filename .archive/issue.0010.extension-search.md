---
issue: 10
title: Search Orbit, and start a chat, from the extension popup
state: done
opened: 2026-10-23
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/10
owner: file
arkitype: [03, 04]
prerequisites: [issue.0007.workspace-api.md]
---

# Find and start from the browser

## What

The popup can save and import. It cannot search what you have saved, browse projects, or start a
new chat. All three belong there — the browser is where the conversations are.

## Why the read half is the interesting half

`GET /search` is the read. It uses the row store, the same public fields as the MCP index
(title, link, note, tags — not a folder, a message, or a token), and the pairing token on
127.0.0.1. A web-page Origin is refused. Grok is one of the providers the popup can filter and
open. The extension does not download the workspace.

Starting a new chat is trivial by comparison: the provider URLs are already in `providers.js`, and
it is a link.

## Ruled out

Giving the extension the whole workspace to filter locally. A query route that returns matches
keeps the amount of data leaving the app proportional to what was asked for.

## Done when

The popup searches saved chats and projects, filters by provider, opens one, and starts a new chat
in any provider — with the read route refused to a web-page caller and without a token.
