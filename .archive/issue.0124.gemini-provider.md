---
issue: 124
title: Import Gemini chats and Gems into Orbiter
state: done
opened: 2026-12-09
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/124
owner: file
arkitype: [03, 04]
prerequisites: []
---

# Import Gemini chats and Gems

Orbiter Link should read gemini.google.com the way it reads Claude, ChatGPT, and Grok: titles, ids, and links only, through the signed-in browser.

## What was used

Public clients, not a signed-in session. The list calls are batchexecute RPCs on `/_/BardChatUi/data/batchexecute`.

- `MaZiqc` lists chats. The regular category is `[20, null, [0, null, 1]]`, then `[20, cursor, [0, null, 1]]`. Pinned chats are a second category, `[20, null, [1, null, 1]]`. If the first regular response is not a list, one fallback `[200]` is tried. The browser path drops a leading `c_` from the list id.
- `CNgdBe` lists gems. Kind `2` is custom gems, then kind `1`. Kind `3` (Google's preset catalog) is not requested.
- The page `GET /app` supplies `SNlM0e` (`at`), `cfb2h` (`bl`), and `FdrFJe` (`f.sid`).
- A chat opens at `https://gemini.google.com/app/{id}`. A gem opens at `https://gemini.google.com/gem/{id}` and is stored as a project with the `bot` tag.

The exact params, the expected shape, and the requests that still need a live check are in `.knowledge/provider.web.endpoints.md`.

## Ruled out

- Sweeping Gemini chats or gems. A row does not record which Google account it came from, and `/u/N/` is a different account. An unfinished list is marked incomplete so a later sweep cannot delete what this read did not see.
- `hNvQHb`, which reads one chat and carries the message body. Gem instructions on the gem row are not stored.
- Guessing a project list. No public client documented one. Tasks mixed into the sidebar payload are not requested separately.
- Calling kind `3` or `6`. Those are Google's preset gems, not bots the person made.
- Following a gem-list cursor. A string at index 1 is reported and the list is left unfinished, because no client documented the next payload.

## Done when

Settings can turn Gemini on or off, New chat and Find show it, and an import stores chats and custom gems from the shapes above without a message field. A signed-in check of the requests named in the endpoints note is still owed.
