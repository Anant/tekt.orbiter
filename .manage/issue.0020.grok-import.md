---
issue: 20
title: Grok beyond opening the website — backlog, potential
state: open
opened: 2026-10-23
closed:
github: https://github.com/Anant/tekt.orbiter/issues/20
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Grok beyond opening the website

## What

A potential provider extension, held in the backlog. It is not scheduled: the focus is ChatGPT and
Claude.

Grok already opens from New chat behind the **Show Grok** setting, and its links validate. It
is imported from the grok.com conversation list recorded in
`.knowledge/provider.web.endpoints.md` (issue 78). This file stays the backlog for everything
beyond that list: a live confirmation on the owner's own session, and anything on x.com/i/grok.

## Why it matters

Without import, Grok chats exist in Orbit only if saved one at a time, so Find is blind to most of
them. It matters only to someone who uses Grok heavily, which is why it waits.

## Ruled out

- An xAI API key or the xAI API. Principle 1.
- A Grok bot, or anything that acts inside Grok for the user. Principle 5; dropped in conversation.
- Building an importer against a guessed endpoint. Principle 6.
- Scheduling it ahead of the ChatGPT and Claude work.

## Done when

A list endpoint has been observed from the user's own session and recorded, the scanner reads it
with the same loud failures as the others, and Grok chats import with working links.

---

**Scope update Dec 7, 2026 (Rahul): cross-provider per #90**

The original intent stays: Grok conversations imported and saved like Claude and ChatGPT chats. Grok is no longer backlog. Claude, ChatGPT, Grok and Grok Bot are all first-class providers.

- Grok chat import shipped in v0.3.0-alpha.3 (PR #79, issue #78 closed).
- Still open here: Grok projects (#83) and Grok Bot, which #83 tracks as a project with a `bot:` prefix or a bot icon.
- The ruled-out line about scheduling Grok ahead of ChatGPT and Claude no longer applies: Grok is scheduled alongside them in roadmap chunk C.
- Check progress against the #90 provider × feature checklist.

## Gap recorded 2026-12-09, narrowed the same day

Grok chat import is in the extension. Grok workspaces now import as projects (#120): the list is
`GET /rest/workspaces`, confirmed on a signed-in session, and chats inside a workspace are filed
from `workspaceId`. The same list holds the rows the sidebar shows as bots, and no key separates
them, so they are saved as projects with no bot tag. `POST /rest/system-prompt/list` is not
called; it carries prompt text. A guessed `/bot/` link for a row that does not say it is a bot
is ruled out.
