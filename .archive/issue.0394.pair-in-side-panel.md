---
issue: 394
title: Pair a browser needs to be in side panel
state: done
opened: 2026-12-27
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/394
owner: github
arkitype: [04]
prerequisites: []
---

# Pair a browser needs to be in side panel

## What

The toolbar icon opens the side panel by default since #367. A browser that is not paired showed
a warning in the panel and little else a new person would press but "Open full search". That page
offered "Pair this browser", which tried to open the popup, and with the panel as the toolbar's
surface there is no popup. The page then said to open the popup. Nobody new got past it.

## What changed

- The panel's Settings opens with a Connection section: the state in words, Allow Orbiter access,
  Pair this browser with how to start pairing in the Orbiter app, Retry, Allow access to all chat
  sites, and Pair voice commands. They press the same handlers as the controls in the view.
- A panel that needs access or pairing opens Settings by itself, once, and closes it again when
  pairing succeeds. Pressing the gear takes that over: it is not reopened or closed for the person
  after that.
- "Pair this browser" on the full search page opens the side panel on Settings. It falls back to
  the popup only where the browser has no panel.

## Ruled out

- Moving the controls out of the view and into Settings only. The view's own Pair button is the
  shortest path for someone who is already looking at it, and both press one handler.
- Pairing from the search page itself. One place that pairs is the point of the issue.
- Reopening Settings every time the panel repaints while unpaired. Someone who closes it meant to.

## Done when

On a browser that has never been paired, with the toolbar opening the side panel: the panel shows
what to press, pairing works from Settings without the popup, and the search page's Pair button
leads there. Covered by `tests/panel-setup.test.mjs`. Not yet done by hand in Chrome, Edge and
Firefox.
