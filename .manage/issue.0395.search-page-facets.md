---
issue: 395
title: Faceted search on the full-page results
state: in-progress
opened: 2026-12-27
closed:
github: https://github.com/Anant/tekt.orbiter/issues/395
arkitype: [03, 04]
prerequisites: []
---

# Faceted search on the full-page results

## What

Orbiter Link's full page (`search.html`) gets two filter rows under the field: what to search
(All, Chats, Projects, Bots) and provider. Each chip carries the number it would list. The count
line says how many the page of forty left out ("Showing 40 of 213 results"). Advanced Search
from #268 keeps those chips, plus pinned and tags, behind the Filters toggle.

`/search?facets=1` adds `facets: { type: {...}, provider: {...} }` to the answer. Each group is
counted with the other filter applied and its own left open, in `index::facets`.

The same page is also the resume home. Empty query: a Continue strip of the three most recent
threads, then one tile per connected provider (Chats and Projects, four rows, relative times), a
collapsed Not connected row, Hide titles, and the keyboard hints. Typing swaps the tiles for the
ranked list the filters already narrow. Owner approval of that layout: 2026-12-29, Rahul.

Owner decision, 2026-12-30, Rahul: the new tab is part of Orbiter Link. There is one add-on.
`chrome_url_overrides.newtab` is `search.html` in Link's own manifest, for Chrome, Edge and
Firefox. The store listing says that installing Link replaces the browser new tab. The browser
home page is not overridden. Open full search still opens `search.html` as a normal page
(`full=1`), and rows there open in a new tab. Rows on the browser new tab open in that tab.
The page reads the index through Link's own pairing. Nothing is handed to another add-on.

## Why it matters

The page showed forty rows and no way to narrow them or to know there were more. After that, it
still did not look like a place to land, which is what the issue asked for next.

## New tab mechanism

Chrome and Firefox cannot make `chrome_url_overrides.newtab` conditional. Declaring it takes every
new tab. Firefox MV3 accepts the same `chrome_url_overrides` key as Chrome.

Chosen, 2026-12-30: put the override on Orbiter Link itself. A second add-on meant a second
install, a bridge that could hand the pairing token across, and a Chromium manifest that named a
Firefox id. One add-on reads its own storage and runs Open + paste through its own worker.

## Ruled out

- Counting in the extension from the rows it has. The page is capped at forty, so the numbers
  would be wrong exactly when filters matter.
- Sending facets on every `/search`. Counting walks every match; the popup opens on an empty
  query against thousands of rows and has a budget (see `find`).
- Remembering the filters across reloads. The query is a draft worth keeping; a forgotten filter
  that silently hides results is worse than choosing it again.
- Tag and pinned facets as always-visible chips. #268 put pinned and tags in Advanced Search.
- A companion add-on, Orbiter Link New Tab. Ruled out on 2026-12-30: one add-on, and the
  companion is deleted. The earlier reason for the companion was that an optional override
  cannot live inside one manifest. The owner chose the override on Link instead.
- A setting that claims to turn the new tab off while the manifest still declares the override.
  The browser would keep opening Link. Removing the extension is what restores the browser tab.
- A lightweight override page that hands the tab back when a setting is off. Chrome can be sent
  to `chrome://new-tab-page/`; Firefox refuses `about:newtab`.
- Overriding the browser home page (`chrome_settings_overrides.homepage`). The owner ruled that
  out. Only the new tab is replaced.
- Last-message snippets on the Continue strip. That is conversation text. The strip uses title,
  note, tags, provider and time, which the L0 index already stores.
- Recency order for the tiles. Spatial memory beats freshness on a page opened many times a day.
  Continue carries cross-provider recency. Tile order is the person's, and it is saved.

## Not in this change

- A visual pass in Chrome, Edge and Firefox on a real signed-in profile.
- Store screenshots of the new tab.

## Done when

- [x] Type and provider chips with counts; a zero cannot be chosen.
- [x] Choosing a chip narrows the search and the other row's counts.
- [x] An Orbiter without facets still shows chips, without numbers; one without `type=bot` says so.
- [ ] Empty query shows Continue, provider tiles, not-connected, signed-out and indexing states.
- [ ] Typing restores the ranked list and the existing chips.
- [ ] Keyboard: `/`, arrows, Enter, Ctrl/Cmd+Enter, Esc, 1–6.
- [ ] Orbiter Link's manifest replaces the new tab with `search.html`; Open full search stays a normal page.
- [ ] Hand check in Chrome, Edge and Firefox.
