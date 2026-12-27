---
issue: 125
title: Import Microsoft Copilot chats into Orbiter
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/125
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Import Microsoft Copilot chats

Consumer Copilot at copilot.microsoft.com should import the way Claude, ChatGPT, Grok, and Gemini do: titles, ids, and links, through the signed-in browser.

Related: #83 named Copilot as a provider to add. This issue is that import.

## What was used

Public clients, not a signed-in session.

- `GET /c/api/conversations?api-version=2` returns `{ results, next }`. `next` is followed only when it stays on `https://copilot.microsoft.com/c/api/conversations`.
- A chat opens at `https://copilot.microsoft.com/chats/{id}`.
- Cookies only. No bearer is scraped from the page.

The params, the shape, and the requests that still need a live check are in `.knowledge/provider.web.endpoints.md`.

## Ruled out

- Sweeping. A row does not record which Microsoft account it came from. An unfinished list is marked incomplete so a later sweep cannot delete what this read did not see.
- `POST /c/api/start`. That creates a conversation.
- `GET /c/api/conversations/{id}/history`. That carries the message body.
- Copilot Pages and notebooks. They are SharePoint Embedded storage, not a chat list. #170 reads Microsoft 365 chat titles from `POST /chat` and consumer titles from `copilot.com`, and still does not request those Pages or notebooks, or the transcript stream.

## Done when

Settings can turn Copilot on or off, New chat and Find show it, and an import stores chats from the shape above without a message field. A signed-in check of the requests named in the endpoints note is still owed.
