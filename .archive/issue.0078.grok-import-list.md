---
issue: 78
title: Grok chats are never imported: Orbit Link has no grok.com scanner
state: done
opened: 2026-12-06
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/78
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Grok chats are never imported

## What is wrong

On v0.3.0-alpha.2, ChatGPT and Claude chats are indexed and Grok chats are not.

Orbit Link's history import only walks Claude and ChatGPT. `SCAN_ORIGINS` and the extension's optional host permissions were `https://claude.ai/*` and `https://chatgpt.com/*`. `SCANNERS` had no Grok entry. The companion will store a single grok.com link if you save the open tab, but **Import existing chats** never asks grok.com for a list.

That matched the old note in `.knowledge/provider.web.endpoints.md`: no Grok list endpoint had been recorded, so none was called. This is not a Windows installer bug and not a filter hiding Grok after it was saved.

## The list

`GET https://grok.com/rest/app-chat/conversations?pageSize=60`, then `pageToken` from `nextPageToken`. Each row that is kept is `conversationId`, `title`, `modifyTime` / `createTime`. The link is `https://grok.com/c/<conversationId>`.

Documented from xAI's grok-build client and current browser clients. Not yet confirmed on a live Orbit import. Message endpoints stay unread. x.com/i/grok has no observed list, so that host is not requested.

## Ruled out

- An xAI API key. Principle 1.
- Calling `load-responses` or a response node. Those are message bodies.
- Guessing an x.com list endpoint. Principle 6.
- Sweeping Grok chats. The list is cursor-paged, so a chat can be missed mid-walk.

## Done when

A paired Orbit Link import, with grok.com permission granted and a signed-in grok.com session, stores Grok chats as `provider: grok` with `https://grok.com/c/...` links, and a test walks a two-page fixture without reading a message field.
