---
issue: 396
title: Orbiter Link has no Bots filter
state: open
opened: 2026-12-27
closed:
github: https://github.com/Anant/tekt.orbiter/issues/396
arkitype: []
prerequisites: []
---

# Orbiter Link has no Bots filter

## What

The side panel and the popup get the scope row the desktop's Find has: All, Chats, Projects, Bots.
`/search` takes `type=bot` and answers with projects tagged `bot`, through the same `index::search`
the window uses.

In the rail, Projects is already a tab, so the Projects chip selects that tab and any other chip
on that tab goes back to Find. One scope, two ways to reach it, never two states.

## Why it matters

A saved bot could be found in the window and not in the browser, where it is opened.

## Ruled out

- Filtering on the `bot` tag in the extension. The page is capped at `limit`, so a filter after the
  fact returns a short or empty list while bots exist further down.
- Making HTTP `type=project` leave bots out, as the window's Projects list does. Callers of the
  route already rely on bots being in it (`exclude_bots` is the window's own flag).
- A fifth rail tab for Bots. The rail is four wide at its narrowest and the chips cost no width.
- MCP `type=bot`. Not asked for; `kind_of` in `mcp.rs` still says chat or project.

## Done when

- [x] Bots chip lists saved bots, in panel and popup.
- [x] Chats chip lists chats only.
- [x] `/search?type=bot` returns only bot-tagged projects; unknown types still fail with 400.
- [ ] Hand check in Chrome against a real index with bots in it.
