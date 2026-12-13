---
issue: 170
title: Copilot indexing still not working in Orbiter Link 0.3.5
state: in-progress
opened: 2026-12-13
closed:
github: https://github.com/Anant/tekt.orbiter/issues/170
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Copilot indexing still not working

Rahul, Dec 12: Copilot is still not indexed. The import report on #171 never reached a Copilot section. The scanner only read `GET /c/api/conversations` on `copilot.microsoft.com`. Public clients dated 2026-11-03 say that consumer history moved to `POST /resources/app-shell-action` on `copilot.com`, and Microsoft 365 chat titles are `POST /chat` on `m365.cloud.microsoft`. The host permission for M365 was already requested and nothing called it.

## Ruled out

- `enableLastMessage` and `GET /chat/conversation/{id}` (`direction=`, `x-streaming`). Those are the transcript.
- Echoing `messages` or `lastMessage` back on the next page.
- Fetching `syncState` as a URL, or putting it in the query string.
- Pages and notebooks.
- A guessed agent roster on `copilot.com` or `m365.cloud.microsoft`. None was documented as titles and links only. `/c/api/agents` and `/c/api/customgpts` stay on the retired host.

## Done when

A shape-only fixture indexes copilot.com and Microsoft 365 chats without a message field, the retired list still indexes when it answers, and a signed-in check of the requests in `.knowledge/provider.web.endpoints.md` is still owed.
