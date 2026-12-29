---
issue: 343
title: "[N24] Context from the index, with preview and per-use approval"
state: in-progress
opened: 2026-12-22
closed:
github: https://github.com/Anant/tekt.orbiter/issues/343
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Context from the index, with preview and per-use approval

The GitHub issue is the request. This file is the reading used while building it.

## What

A prompt can carry titles, links and notes from other saved items into a chat. Before any of
that leaves this computer, Orbiter shows every title, link and note, names the recipient, and
waits for approval of that one use. The composer is filled and left. Nothing is sent.

L0 only: title, link, note. Message text stays out (principle 2).

## Why it matters

The index is useful across providers only if a person can see what would leave, and to whom,
before it does. A silent paste of another provider's titles into a chat is the leak principle 8
exists to stop.

## Ruled out

- **Sending.** Principle 5. Approval places text in the composer. The person still presses Enter.
- **A remembered approval.** Consent for one use is not consent for the next, or for another
  recipient (principle 8).
- **Message text, tags, folders, account ids.** The preview lists title, link and note. Anything
  else would leave without being named.
- **A model call to summarise the context.** Principle 1. The items go as they are stored.
- **Skipping the preview when the destination is the same provider.** The data still leaves this
  computer.
- **#330's save path.** This reads the index. It does not change how chats are saved.

## Done when

The preview lists every title, link and note that would leave, and the recipient. Nothing that
carries index context is placed without per-use approval. The path is unit-tested on the desktop
and in Orbiter Link. A live pass on a signed-in composer is still owed, the same as #11.
