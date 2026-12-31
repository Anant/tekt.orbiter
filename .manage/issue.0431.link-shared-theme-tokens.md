---
issue: 431
title: Link: unify dark and light themes across side panel, popup, and search; improve search filters and results
state: in-progress
opened: 2026-12-30
closed:
github: https://github.com/Anant/tekt.orbiter/issues/431
owner: github
arkitype: [04]
prerequisites: []
---

# Shared dark and light theme tokens for Orbiter Link

GitHub issue #431. This file is our reading of part 1: one token file so the side panel, popup
and full search page can share a palette. Filter controls and result rows stay with later work.

## What

`browser-extension/theme.css` defines `--ol-*` colours, type, space and radius on `:root`. Light
is the default. Dark follows `prefers-color-scheme`. `[data-theme=light]` and `[data-theme=dark]`
override the OS. `panel.html`, `popup.html` and `search.html` load that file before their own CSS.
The Vite extension build and `package-extension.mjs` both ship `theme.css`. After #424, the same
`search.html` is the resume home and the new tab, and it loads the shared tokens too.

## Why it matters

The three surfaces currently keep separate palettes, so a light popup can open over a dark panel.
Later restyles need one set of names.

## Ruled out

- Restyling panel, popup or search components in this change. Other work is rewriting those
  files against the `--ol-*` names.
- Changing `rail.css`. The desktop imports that file; a light rail there would change the app.
- Painting the side panel body with light `--ol-text` while the rail still uses dark
  `--rail-panel` surfaces. That pairing is unreadable, so the panel keeps the rail palette
  until its components move together.
- Putting the tokens in `src/ui/tokens.css`. That file is dark-only and shared with the desktop
  window.

## Done when

- [x] `theme.css` defines every listed variable in light, dark, and both `data-theme` overrides.
- [x] Text and button-label pairs meet WCAG AA in both modes.
- [x] The three pages load `theme.css` first, and the packaged extension contains it.
