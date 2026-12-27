---
issue: 170
title: Copilot indexing still not working in Orbiter Link 0.3.5
state: done
opened: 2026-12-13
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/170
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Copilot indexing still not working

Rahul, Dec 12: Copilot is still not indexed. The import report on #171 never reached a Copilot section. The scanner only read `GET /c/api/conversations` on `copilot.microsoft.com`. Public clients dated 2026-11-03 say that consumer history moved to `POST /resources/app-shell-action` on `copilot.com`, and Microsoft 365 chat titles are `POST /chat` on `m365.cloud.microsoft`. The host permission for M365 was already requested and nothing called it.

## Found on a signed-in session, 2026-12-23

- `copilot.microsoft.com` answers 301 to `copilot.com`. The in-page retry opened the retired host first and then skipped the copilot.com history, because it compared hosts with the one it had asked for and not the one the tab landed on.
- Signed out, both sites redirect to `/login`, and the POST comes back as a 411. The report showed that number and never said to sign in.
- **Save current tab** knew only `copilot.microsoft.com`.
- Gemini failed in the same import: `batchEnvelope` compared a frame length with UTF-16 units, so one title with a dash, accent or emoji lost the list. The parser now treats the length as a hint. See `.knowledge/provider.web.endpoints.md`.

## Ruled out

- Trusting any single reading of the Gemini frame length. The session above says UTF-8 bytes and a public client says UTF-16 units plus newlines. Each is wrong for the other's body.
- Opening a tab on `copilot.microsoft.com`. It lands on copilot.com, which has its own tab.
- Treating one Copilot roster as proof the other was read. The two sign-ins have separate cookies, so each is retried on its own.
- Reading 411 as signed out for every provider. It is a Copilot redirect, not a general rule.
- `enableLastMessage` and `GET /chat/conversation/{id}` (`direction=`, `x-streaming`). Those are the transcript.
- Echoing `messages` or `lastMessage` back on the next page.
- Fetching `syncState` as a URL, or putting it in the query string.
- Pages and notebooks.
- Calling a missing agent list a sign-in failure. `/c/api/agents` and `/c/api/customgpts` are now asked on all three hosts, which reverses the earlier decision to keep them on the retired one: that host redirects, so there was nothing left to ask. Whether the other two answer is still a guess, so a 404 or a page of HTML is reported as no list.

## Done when

A shape-only fixture indexes copilot.com and Microsoft 365 chats without a message field, the retired list still indexes when it answers, and a signed-in check of the requests in `.knowledge/provider.web.endpoints.md` is still owed.
